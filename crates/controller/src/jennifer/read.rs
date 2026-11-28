use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use super::client::{MAX_BODY_BYTES, gunzip_capped};
use crate::store::jennifer::SampleRow;

/// (Jennifer 응답의 칸 이름, API의 칸 이름) — 이 순서가 `PodSeries.series`의 순서.
pub const METRICS: [(&str, &str); 8] = [
    ("tps", "tps"),
    ("procCPU", "proc_cpu"),
    ("procMemory", "proc_memory"),
    ("heapUsed", "heap_used"),
    ("heapCommitted", "heap_committed"),
    ("responseTime", "response_time"),
    ("concurrentUser", "concurrent_user"),
    ("activeService", "active_service"),
];

/// 한 도메인의 시계열이 가질 수 있는 서로 다른 pod 이름 수의 상한.
/// 한 응답이 이 수를 넘는 pod를 담거나, 한 자리가 더해 이 수를 넘기면 그 자리는 실패 자리다.
pub const MAX_PODS_PER_DOMAIN: usize = 512;

pub struct PodValues {
    pub name: String,
    pub values: [Option<f64>; 8],
}

/// gzip 풀기·JSON 읽기·`result` 배열 찾기 중 하나라도 실패하면 `None`.
pub fn decode_body(gz: &[u8]) -> Option<Vec<PodValues>> {
    let raw = gunzip_capped(gz, MAX_BODY_BYTES)?;
    let v: Value = serde_json::from_slice(&raw).ok()?;
    let items = v.get("result")?.as_array()?;
    let mut pods: Vec<PodValues> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for item in items {
        let Some(name) = item.get("instanceName").and_then(Value::as_str) else {
            continue;
        };
        if !seen.insert(name) {
            continue;
        }
        if seen.len() > MAX_PODS_PER_DOMAIN {
            return None;
        }
        let mut values = [None; 8];
        for (slot, (key, _)) in values.iter_mut().zip(METRICS.iter()) {
            *slot = item
                .get(*key)
                .and_then(Value::as_f64)
                .filter(|f| f.is_finite());
        }
        pods.push(PodValues {
            name: name.to_string(),
            values,
        });
    }
    Some(pods)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PodMetricSeries {
    pub tps: Vec<Option<f64>>,
    pub proc_cpu: Vec<Option<f64>>,
    pub proc_memory: Vec<Option<f64>>,
    pub heap_used: Vec<Option<f64>>,
    pub heap_committed: Vec<Option<f64>>,
    pub response_time: Vec<Option<f64>>,
    pub concurrent_user: Vec<Option<f64>>,
    pub active_service: Vec<Option<f64>>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PodSeries {
    pub name: String,
    pub first_index: usize,
    pub last_index: usize,
    pub series: PodMetricSeries,
}

#[derive(Debug, PartialEq)]
pub struct DomainSeries {
    pub t_ms: Vec<i64>,
    pub ok: Vec<bool>,
    /// 성공한 요청의 (sent_ms, recv_ms).
    pub sent_recv_ok: Vec<(i64, i64)>,
    pub pods: Vec<PodSeries>,
}

struct PodAcc {
    name: String,
    first: usize,
    last: usize,
    cols: [Vec<Option<f64>>; 8],
}

/// 한 도메인의 표본(seq 순)을 시계열로. `t_ms[i] = recv_ms − t0_ms`.
/// 풀어 놓은 본문은 한 행씩 쓰고 버린다.
pub fn build_domain(rows: Vec<SampleRow>, t0_ms: i64) -> DomainSeries {
    let n = rows.len();
    let mut t_ms = Vec::with_capacity(n);
    let mut ok = Vec::with_capacity(n);
    let mut sent_recv_ok = Vec::new();
    let mut accs: Vec<PodAcc> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();

    for (i, row) in rows.into_iter().enumerate() {
        t_ms.push(row.recv_ms - t0_ms);
        let decoded = if row.ok {
            row.body_gz.as_deref().and_then(decode_body)
        } else {
            None
        };
        let pods = decoded.filter(|pods| {
            let new = pods.iter().filter(|p| !index.contains_key(&p.name)).count();
            index.len() + new <= MAX_PODS_PER_DOMAIN
        });
        ok.push(pods.is_some());
        let Some(pods) = pods else {
            continue;
        };
        sent_recv_ok.push((row.sent_ms, row.recv_ms));
        for p in pods {
            let slot = match index.get(&p.name) {
                Some(&slot) => slot,
                None => {
                    let slot = accs.len();
                    index.insert(p.name.clone(), slot);
                    accs.push(PodAcc {
                        name: p.name,
                        first: i,
                        last: i,
                        cols: std::array::from_fn(|_| vec![None; i]),
                    });
                    slot
                }
            };
            let acc = &mut accs[slot];
            acc.last = i;
            for (col, v) in acc.cols.iter_mut().zip(p.values) {
                col.resize(i, None);
                col.push(v);
            }
        }
    }

    let pods = accs
        .into_iter()
        .map(|mut a| {
            for col in a.cols.iter_mut() {
                col.resize(n, None);
            }
            let [
                tps,
                proc_cpu,
                proc_memory,
                heap_used,
                heap_committed,
                response_time,
                concurrent_user,
                active_service,
            ] = a.cols;
            PodSeries {
                name: a.name,
                first_index: a.first,
                last_index: a.last,
                series: PodMetricSeries {
                    tps,
                    proc_cpu,
                    proc_memory,
                    heap_used,
                    heap_committed,
                    response_time,
                    concurrent_user,
                    active_service,
                },
            }
        })
        .collect();

    DomainSeries {
        t_ms,
        ok,
        sent_recv_ok,
        pods,
    }
}

/// 성공한 자리마다 (그 자리 번호, 값이 있는 pod의 tps 합). 값이 있는 pod가 없으면 그 자리는 뺀다.
pub fn tps_sum(d: &DomainSeries) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for (i, &ok) in d.ok.iter().enumerate() {
        if !ok {
            continue;
        }
        let mut sum = 0.0;
        let mut any = false;
        for p in &d.pods {
            if let Some(v) = p.series.tps.get(i).copied().flatten() {
                sum += v;
                any = true;
            }
        }
        if any {
            out.push((i, sum));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jennifer::client::gzip;
    use crate::store::jennifer::SampleRow;

    fn gz(json: &str) -> Vec<u8> {
        gzip(json.as_bytes())
    }

    fn pod(name: &str, tps: f64) -> String {
        format!(
            r#"{{"instanceName":"{name}","tps":{tps},"procCPU":0.5,"procMemory":100.0,"heapUsed":10.0,"heapCommitted":20.0,"responseTime":3.0,"concurrentUser":1.0,"activeService":2}}"#
        )
    }

    fn body(pods: &[(&str, f64)]) -> Vec<u8> {
        let items: Vec<String> = pods.iter().map(|(n, t)| pod(n, *t)).collect();
        gz(&format!(r#"{{"result":[{}]}}"#, items.join(",")))
    }

    fn row(seq: i64, recv_ms: i64, ok: bool, body_gz: Option<Vec<u8>>) -> SampleRow {
        SampleRow {
            seq,
            sent_ms: recv_ms - 100,
            recv_ms,
            ok,
            body_gz,
        }
    }

    #[test]
    fn decode_reads_eight_values() {
        let g = gz(
            r#"{"result":[{"instanceName":"auth-api-a","tps":0.2,"procCPU":0.127,"procMemory":2255.6,"heapUsed":1115.0,"heapCommitted":1570.0,"responseTime":0.0,"concurrentUser":0.99,"activeService":0,"arrivalRate":9.9}]}"#,
        );
        let pods = decode_body(&g).unwrap();
        assert_eq!(pods.len(), 1);
        assert_eq!(pods[0].name, "auth-api-a");
        assert_eq!(
            pods[0].values,
            [
                Some(0.2),
                Some(0.127),
                Some(2255.6),
                Some(1115.0),
                Some(1570.0),
                Some(0.0),
                Some(0.99),
                Some(0.0)
            ]
        );
    }

    #[test]
    fn decode_bad_inputs_are_none() {
        assert!(decode_body(b"not gzip").is_none());
        assert!(decode_body(&gz("not json")).is_none());
        assert!(decode_body(&gz(r#"{"result":5}"#)).is_none());
        assert!(decode_body(&gz("[1]")).is_none());
    }

    #[test]
    fn decode_non_numeric_and_missing_are_none_values() {
        let g = gz(
            r#"{"result":[{"instanceName":"a","tps":"NaN","procCPU":null,"procMemory":2.0,"heapCommitted":3.0,"responseTime":4.0,"concurrentUser":5.0,"activeService":6}]}"#,
        );
        let pods = decode_body(&g).unwrap();
        assert_eq!(
            pods[0].values,
            [
                None,
                None,
                Some(2.0),
                None,
                Some(3.0),
                Some(4.0),
                Some(5.0),
                Some(6.0)
            ]
        );
    }

    #[test]
    fn decode_duplicate_name_keeps_first() {
        let g = body(&[("a", 1.0), ("a", 2.0)]);
        let pods = decode_body(&g).unwrap();
        assert_eq!(pods.len(), 1);
        assert_eq!(pods[0].values[0], Some(1.0));
    }

    #[test]
    fn decode_drops_items_without_string_name() {
        let g = gz(
            r#"{"result":[{"instanceName":5,"tps":1.0},{"tps":2.0},{"instanceName":"a","tps":3.0}]}"#,
        );
        let pods = decode_body(&g).unwrap();
        assert_eq!(pods.len(), 1);
        assert_eq!(pods[0].name, "a");
    }

    fn sample_series() -> DomainSeries {
        let rows = vec![
            row(0, 3100, true, Some(body(&[("a", 1.5), ("b", 2.0)]))),
            row(1, 8103, false, None),
            row(2, 13101, true, Some(body(&[("b", 4.0), ("c", 0.25)]))),
            row(3, 18000, true, Some(gz("not json"))),
        ];
        build_domain(rows, 1000)
    }

    #[test]
    fn build_series_with_failure_and_pod_change() {
        let d = sample_series();
        assert_eq!(d.t_ms, vec![2100, 7103, 12101, 17000]);
        assert_eq!(d.ok, vec![true, false, true, false]);
        let names: Vec<&str> = d.pods.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        let (a, b, c) = (&d.pods[0], &d.pods[1], &d.pods[2]);
        assert_eq!((a.first_index, a.last_index), (0, 0));
        assert_eq!(a.series.tps, vec![Some(1.5), None, None, None]);
        assert_eq!((b.first_index, b.last_index), (0, 2));
        assert_eq!(b.series.tps, vec![Some(2.0), None, Some(4.0), None]);
        assert_eq!((c.first_index, c.last_index), (2, 2));
        assert_eq!(c.series.tps, vec![None, None, Some(0.25), None]);
        assert_eq!(c.series.active_service, vec![None, None, Some(2.0), None]);
        assert_eq!(d.sent_recv_ok, vec![(3000, 3100), (13001, 13101)]);
    }

    #[test]
    fn build_negative_t_ms_is_kept() {
        let d = build_domain(vec![row(0, 4000, true, Some(body(&[("a", 1.0)])))], 5000);
        assert_eq!(d.t_ms, vec![-1000]);
    }

    fn many_pods_body(names: std::ops::Range<usize>) -> Vec<u8> {
        let items: Vec<String> = names.map(|i| pod(&format!("p{i}"), 1.0)).collect();
        gz(&format!(r#"{{"result":[{}]}}"#, items.join(",")))
    }

    #[test]
    fn decode_many_distinct_names_with_one_duplicate_keeps_first() {
        let mut items: Vec<String> = (0..500).map(|i| pod(&format!("p{i}"), 1.0)).collect();
        items.push(pod("p0", 9.0));
        let g = gz(&format!(r#"{{"result":[{}]}}"#, items.join(",")));
        let pods = decode_body(&g).unwrap();
        assert_eq!(pods.len(), 500);
        assert_eq!(pods[0].values[0], Some(1.0));
    }

    #[test]
    fn decode_too_many_pods_is_none() {
        assert!(decode_body(&many_pods_body(0..513)).is_none());
        assert_eq!(decode_body(&many_pods_body(0..512)).unwrap().len(), 512);
    }

    #[test]
    fn build_over_pod_cap_slot_fails() {
        let rows = vec![
            row(0, 1000, true, Some(many_pods_body(0..512))),
            row(1, 2000, true, Some(body(&[("p0", 7.0), ("new", 8.0)]))),
            row(2, 3000, true, Some(body(&[("p0", 5.0)]))),
        ];
        let d = build_domain(rows, 0);
        assert_eq!(d.ok, vec![true, false, true]);
        assert_eq!(d.pods.len(), 512);
        assert_eq!(d.pods[0].series.tps, vec![Some(1.0), None, Some(5.0)]);
        assert_eq!(d.sent_recv_ok.len(), 2);
        assert!(d.pods.iter().all(|p| p.name != "new"));
    }

    #[test]
    fn metric_api_names_match_serialized_keys() {
        let empty = PodMetricSeries {
            tps: vec![],
            proc_cpu: vec![],
            proc_memory: vec![],
            heap_used: vec![],
            heap_committed: vec![],
            response_time: vec![],
            concurrent_user: vec![],
            active_service: vec![],
        };
        let expected = METRICS
            .iter()
            .map(|m| format!(r#""{}":[]"#, m.1))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            format!("{{{expected}}}")
        );
    }

    #[test]
    fn empty_result_array_is_ok_slot_without_pods() {
        let g = gz(r#"{"result":[]}"#);
        assert_eq!(decode_body(&g).map(|v| v.len()), Some(0));
        let d = build_domain(vec![row(0, 1000, true, Some(g))], 0);
        assert_eq!(d.ok, vec![true]);
        assert!(d.pods.is_empty());
        assert!(tps_sum(&d).is_empty());
    }

    #[test]
    fn out_of_range_number_makes_whole_body_none() {
        let g = gz(r#"{"result":[{"instanceName":"a","tps":1e400,"procCPU":1.0}]}"#);
        assert!(decode_body(&g).is_none());
    }

    #[test]
    fn tps_sum_tolerates_short_series() {
        let mut d = sample_series();
        d.pods[0].series.tps.clear();
        assert_eq!(tps_sum(&d), vec![(0, 2.0), (2, 4.25)]);
    }

    #[test]
    fn tps_sum_skips_failed() {
        assert_eq!(tps_sum(&sample_series()), vec![(0, 3.5), (2, 4.25)]);
    }
}
