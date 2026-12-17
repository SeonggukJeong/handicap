//! 실행 중 그래프의 오른쪽 끝 계산(usage-fixes 2c, ADR-0069 「2c」) — 부하기마다 「몇 초까지
//! 보고했는가」에서 모든 부하기가 보고를 마친 초(`complete_through`)와 화면에 그릴 끝
//! (`shown_through`)을 구하는 순수 함수. 상태·DB·시계를 읽지 않는다.

/// 초가 끝난 뒤 보고를 기다리는 시간(초). 이보다 늦은 부하기를 「늦음」으로 본다.
pub const LATE_WAIT_S: i64 = 3;

/// 부하기 하나의 입력.
#[derive(Debug, Clone)]
pub struct EdgeInput {
    pub worker_id: String,
    /// 신호와 시계를 믿을 수 있는가(`reports_through` 이고 시계를 맞췄거나 같은 PC).
    pub edge_ok: bool,
    /// 지금까지 받은 가장 큰 `through_second`. 신호를 한 번도 못 받았으면 `None`.
    pub through: Option<i64>,
    /// 끝 상태를 보고했다.
    pub ended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// 보고 중인 모든 부하기가 다 보낸 마지막 초.
    pub complete_through: i64,
    /// 화면에 그릴 마지막 초(`complete_through`와 `cutoff` 중 큰 쪽).
    pub shown_through: i64,
    /// 보고 중인 모든 부하기가 `now_s − LATE_WAIT_S` 이상까지 보냈다(안내를 거두는 기준).
    pub caught_up: bool,
    /// `through < cutoff`인 부하기의 `worker_id`, 오름차순.
    pub late: Vec<String>,
}

/// `now_s` = 컨트롤러 시각의 초. 믿을 수 없는 부하기가 하나라도 있거나 보고 중인 부하기도
/// 끝난 부하기도 없으면 `None`(화면은 지금 방식).
pub fn live_edge(workers: &[EdgeInput], now_s: i64) -> Option<Edge> {
    if workers.iter().any(|w| !w.edge_ok) {
        return None;
    }
    let reporting: Vec<(&str, i64)> = workers
        .iter()
        .filter(|w| !w.ended)
        .filter_map(|w| w.through.map(|t| (w.worker_id.as_str(), t)))
        .collect();
    let complete_through = match reporting.iter().map(|(_, t)| *t).min() {
        Some(m) => m,
        None if workers.iter().any(|w| w.ended) => now_s,
        None => return None,
    };
    let cutoff = now_s.saturating_sub(1).saturating_sub(LATE_WAIT_S);
    let mut late: Vec<String> = reporting
        .iter()
        .filter(|(_, t)| *t < cutoff)
        .map(|(id, _)| (*id).to_string())
        .collect();
    late.sort();
    let caught_up_at = now_s.saturating_sub(LATE_WAIT_S);
    Some(Edge {
        complete_through,
        shown_through: complete_through.max(cutoff),
        caught_up: reporting.iter().all(|(_, t)| *t >= caught_up_at),
        late,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1000;

    fn w(id: &str, through: i64) -> EdgeInput {
        EdgeInput {
            worker_id: id.into(),
            edge_ok: true,
            through: Some(through),
            ended: false,
        }
    }

    fn edge(a: i64, b: i64) -> Edge {
        live_edge(&[w("a", a), w("b", b)], NOW).unwrap()
    }

    #[test]
    fn all_on_time() {
        let e = edge(999, 998);
        assert_eq!(
            e,
            Edge {
                complete_through: 998,
                shown_through: 998,
                caught_up: true,
                late: vec![]
            }
        );
    }

    #[test]
    fn late_boundary() {
        let e = edge(999, 996);
        assert_eq!((e.complete_through, e.shown_through), (996, 996));
        assert!(!e.caught_up);
        assert!(e.late.is_empty());
        let e = edge(999, 995);
        assert_eq!((e.complete_through, e.shown_through), (995, 996));
        assert_eq!(e.late, vec!["b".to_string()]);
    }

    #[test]
    fn caught_up_boundary() {
        assert!(edge(999, 997).caught_up);
        assert!(!edge(999, 996).caught_up);
    }

    #[test]
    fn untrusted_worker_disables() {
        let mut bad = w("b", 999);
        bad.edge_ok = false;
        assert_eq!(live_edge(&[w("a", 999), bad.clone()], NOW), None);
        bad.ended = true;
        assert_eq!(live_edge(&[w("a", 999), bad], NOW), None);
    }

    #[test]
    fn unsignalled_worker_is_excluded() {
        let none = EdgeInput {
            worker_id: "b".into(),
            edge_ok: true,
            through: None,
            ended: false,
        };
        let e = live_edge(&[w("a", 999), none.clone()], NOW).unwrap();
        assert_eq!(e.complete_through, 999);
        assert!(e.late.is_empty());
        assert_eq!(live_edge(&[none.clone(), none], NOW), None);
        assert_eq!(live_edge(&[], NOW), None);
    }

    #[test]
    fn ended_worker_is_excluded() {
        let mut done = w("a", 980);
        done.ended = true;
        let e = live_edge(&[done.clone(), w("b", 999)], NOW).unwrap();
        assert_eq!(e.complete_through, 999);
        let mut done2 = w("b", 990);
        done2.ended = true;
        let e = live_edge(&[done, done2], NOW).unwrap();
        assert_eq!(
            e,
            Edge {
                complete_through: 1000,
                shown_through: 1000,
                caught_up: true,
                late: vec![]
            }
        );
    }

    #[test]
    fn late_iff_partial() {
        for a in 990..=1000 {
            for b in 990..=1000 {
                let e = edge(a, b);
                assert_eq!(e.late.is_empty(), e.shown_through == e.complete_through);
                assert!(!(e.caught_up && !e.late.is_empty()), "{a} {b}");
            }
        }
    }
}
