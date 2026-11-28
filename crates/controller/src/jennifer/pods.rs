use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde::Serialize;
use serde::de::{
    DeserializeSeed, Deserializer, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde_json::value::RawValue;
use std::borrow::Cow;

use super::client::{MAX_BODY_BYTES, gunzip_capped};
use super::read::{Field, Number, ResultSeed, skip_seq};
use crate::store::jennifer::SampleRow;

pub const MAX_PODS: usize = 10_000;
pub const MAX_POD_NAME_BYTES: usize = 512;
pub const SPARK_BUCKETS: usize = 40;

const TOP_COUNT: usize = 3;

#[derive(Debug, Serialize, PartialEq)]
pub struct PodStat {
    pub name: String,
    pub cpu_max: Option<f64>,
    pub cpu_avg: Option<f64>,
    pub heap_max: Option<f64>,
    pub mem_max: Option<f64>,
    pub tps_avg: Option<f64>,
    pub first_ms: i64,
    pub last_ms: i64,
    pub appeared: bool,
    pub gone: bool,
    pub cpu_spark: Vec<Option<f64>>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PodTop {
    pub proc_cpu: Vec<String>,
    pub heap_used: Vec<String>,
    pub proc_memory: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PodSummary {
    pub slots: usize,
    pub truncated: bool,
    pub pods: Vec<PodStat>,
    pub top: PodTop,
}

/// B = min(40, max(1, floor((end_ms + 1) / (poll_seconds × 1000)))) — R62.
pub fn spark_buckets(end_ms: i64, poll_seconds: u32) -> usize {
    let step = i64::from(poll_seconds.max(1)) * 1000;
    let n = (end_ms.saturating_add(1).max(0) / step) as usize;
    n.clamp(1, SPARK_BUCKETS)
}

/// k = floor(t_ms × buckets / (end_ms + 1)), 0 ≤ t_ms ≤ end_ms일 때.
pub fn spark_bucket_of(t_ms: i64, end_ms: i64, buckets: usize) -> usize {
    let span = i128::from(end_ms) + 1;
    let k = i128::from(t_ms) * buckets as i128 / span.max(1);
    (k.max(0) as usize).min(buckets.saturating_sub(1))
}

/// 응답 한 항목에서 읽은 값. 이름이 512바이트를 넘으면 `name: None, too_long: true`.
pub(crate) struct PodValues<'a> {
    pub name: Option<&'a str>,
    pub too_long: bool,
    pub tps: Option<f64>,
    pub proc_cpu: Option<f64>,
    pub heap_used: Option<f64>,
    pub proc_memory: Option<f64>,
    pub response_time: Option<f64>,
}

enum NameState {
    Absent,
    TooLong,
    Set,
}

/// 이스케이프 하나(`\uXXXX` 6바이트)가 복호하면 가장 짧아져 1바이트가 된다.
const MAX_ESCAPE_EXPANSION: usize = 6;

/// `instanceName` 값: 원문을 풀기 전에 길이부터 보고, 512바이트 이하일 때만 재사용 버퍼에 복사한다.
struct NameSeed<'a> {
    buf: &'a mut String,
}

impl<'de> DeserializeSeed<'de> for NameSeed<'_> {
    type Value = NameState;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<NameState, D::Error> {
        let raw: &'de RawValue = <&RawValue>::deserialize(d)?;
        let text = raw.get();
        let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else {
            return Ok(NameState::Absent);
        };
        if inner.len() > MAX_POD_NAME_BYTES * MAX_ESCAPE_EXPANSION {
            return Ok(NameState::TooLong);
        }
        let decoded: Cow<'_, str> = serde_json::from_str(text).map_err(D::Error::custom)?;
        if decoded.len() > MAX_POD_NAME_BYTES {
            return Ok(NameState::TooLong);
        }
        self.buf.clear();
        self.buf.push_str(&decoded);
        Ok(NameState::Set)
    }
}

/// `result` 배열의 항목 하나. 객체가 아니거나 이름이 글자가 아니면 콜백 없이 버린다.
struct ItemSeed<'a> {
    buf: &'a mut String,
    f: &'a mut dyn FnMut(PodValues<'_>),
}

impl<'de> DeserializeSeed<'de> for ItemSeed<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ItemSeed<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON 값")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut state = NameState::Absent;
        let (mut tps, mut cpu, mut heap, mut mem, mut rt) = (None, None, None, None, None);
        while let Some(key) = map.next_key::<Field>()? {
            match key {
                Field::InstanceName => {
                    state = map.next_value_seed(NameSeed {
                        buf: &mut *self.buf,
                    })?;
                }
                Field::Tps => tps = map.next_value::<Number>()?.0,
                Field::ProcCpu => cpu = map.next_value::<Number>()?.0,
                Field::HeapUsed => heap = map.next_value::<Number>()?.0,
                Field::ProcMemory => mem = map.next_value::<Number>()?.0,
                Field::ResponseTime => rt = map.next_value::<Number>()?.0,
                Field::ConcurrentUser => {
                    map.next_value::<Number>()?;
                }
                Field::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let (name, too_long) = match state {
            NameState::Absent => return Ok(()),
            NameState::TooLong => (None, true),
            NameState::Set => (Some(self.buf.as_str()), false),
        };
        (self.f)(PodValues {
            name,
            too_long,
            tps,
            proc_cpu: cpu,
            heap_used: heap,
            proc_memory: mem,
            response_time: rt,
        });
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        skip_seq(seq)
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

struct ItemsSeed<'a> {
    buf: &'a mut String,
    f: &'a mut dyn FnMut(PodValues<'_>),
}

impl<'de> DeserializeSeed<'de> for ItemsSeed<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ItemsSeed<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON 배열")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq
            .next_element_seed(ItemSeed {
                buf: &mut *self.buf,
                f: &mut *self.f,
            })?
            .is_some()
        {}
        Ok(())
    }
}

/// 풀어 놓은 본문을 읽으며 항목을 하나씩 `f`에 넘긴다. 읽기 규칙 실패는 `None`(콜백은 그 전에 불렸을 수 있다).
fn for_each_pod_raw(raw: &[u8], buf: &mut String, f: &mut dyn FnMut(PodValues<'_>)) -> Option<()> {
    let mut de = serde_json::Deserializer::from_slice(raw);
    ResultSeed(ItemsSeed { buf, f }).deserialize(&mut de).ok()?;
    de.end().ok()?;
    Some(())
}

/// 한 응답의 항목을 하나씩 `f`에 넘긴다. 풀기·본문 규칙 실패는 `None`.
fn for_each_pod(gz: &[u8], buf: &mut String, f: &mut dyn FnMut(PodValues<'_>)) -> Option<()> {
    let raw = gunzip_capped(gz, MAX_BODY_BYTES)?;
    for_each_pod_raw(&raw, buf, f)
}

/// 고른 pod(이름 1–3개) 하나하나의 자리별 값. 값이 없거나 읽지 못한 자리는 `None`.
#[derive(Debug, Serialize, PartialEq)]
pub struct PodSeries {
    pub proc_cpu: Vec<Option<f64>>,
    pub heap_used: Vec<Option<f64>>,
    pub proc_memory: Vec<Option<f64>>,
    pub response_time: Vec<Option<f64>>,
}

impl PodSeries {
    fn new() -> Self {
        Self {
            proc_cpu: Vec::new(),
            heap_used: Vec::new(),
            proc_memory: Vec::new(),
            response_time: Vec::new(),
        }
    }

    fn push_empty(&mut self) {
        self.proc_cpu.push(None);
        self.heap_used.push(None);
        self.proc_memory.push(None);
        self.response_time.push(None);
    }

    fn set(&mut self, slot: usize, v: &PodValues<'_>) {
        self.proc_cpu[slot] = v.proc_cpu;
        self.heap_used[slot] = v.heap_used;
        self.proc_memory[slot] = v.proc_memory;
        self.response_time[slot] = v.response_time.filter(|_| v.tps.is_some_and(|t| t > 0.0));
    }

    fn clear(&mut self, slot: usize) {
        self.proc_cpu[slot] = None;
        self.heap_used[slot] = None;
        self.proc_memory[slot] = None;
        self.response_time[slot] = None;
    }
}

pub struct PodSeriesBuilder {
    names: Vec<String>,
    series: Vec<PodSeries>,
    seen: Vec<bool>,
    name_buf: String,
    slots: usize,
}

impl PodSeriesBuilder {
    /// `names`: 1–3개, 겹치지 않음(호출하는 쪽이 검증한다).
    pub fn new(names: &[String]) -> Self {
        Self {
            names: names.to_vec(),
            series: names.iter().map(|_| PodSeries::new()).collect(),
            seen: vec![false; names.len()],
            name_buf: String::new(),
            slots: 0,
        }
    }

    pub fn push(&mut self, row: SampleRow) {
        let slot = self.slots;
        self.slots += 1;
        for s in &mut self.series {
            s.push_empty();
        }
        if !row.ok {
            return;
        }
        let Some(gz) = row.body_gz.as_deref() else {
            return;
        };
        self.seen.fill(false);
        let ok = for_each_pod(gz, &mut self.name_buf, &mut |v| {
            let Some(name) = v.name else { return };
            let Some(i) = self.names.iter().position(|n| n == name) else {
                return;
            };
            if !self.seen[i] {
                self.seen[i] = true;
                self.series[i].set(slot, &v);
            }
        });
        if ok.is_none() {
            for s in &mut self.series {
                s.clear(slot);
            }
        }
    }

    /// (자리 수, 이름 → 선). 준 이름은 한 번도 없었어도 모두 `None`인 배열로 들어 있다.
    pub fn finish(self) -> (usize, BTreeMap<String, PodSeries>) {
        (
            self.slots,
            self.names.into_iter().zip(self.series).collect(),
        )
    }
}

struct PodAcc {
    cpu_max: Option<f64>,
    cpu_sum: f64,
    cpu_n: usize,
    heap_max: Option<f64>,
    mem_max: Option<f64>,
    tps_sum: f64,
    tps_n: usize,
    first_slot: usize,
    last_slot: usize,
    first_ms: i64,
    last_ms: i64,
    spark: Vec<Option<f64>>,
}

fn max_opt(cur: Option<f64>, v: Option<f64>) -> Option<f64> {
    match (cur, v) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

pub struct PodSummaryBuilder {
    t0_ms: i64,
    end_ms: i64,
    buckets: usize,
    slots: usize,
    truncated: bool,
    first_ok: Option<usize>,
    last_ok: Option<usize>,
    name_buf: String,
    pods: HashMap<Box<str>, PodAcc>,
}

impl PodSummaryBuilder {
    pub fn new(t0_ms: i64, end_ms: i64, poll_seconds: u32) -> Self {
        Self {
            t0_ms,
            end_ms,
            buckets: spark_buckets(end_ms, poll_seconds),
            slots: 0,
            truncated: false,
            first_ok: None,
            last_ok: None,
            name_buf: String::new(),
            pods: HashMap::new(),
        }
    }

    pub fn push(&mut self, row: SampleRow) {
        let slot = self.slots;
        self.slots += 1;
        let t_ms = row.recv_ms.saturating_sub(self.t0_ms);
        if !row.ok || t_ms < 0 || t_ms > self.end_ms {
            return;
        }
        let Some(raw) = row
            .body_gz
            .as_deref()
            .and_then(|g| gunzip_capped(g, MAX_BODY_BYTES))
        else {
            return;
        };
        let mut buf = std::mem::take(&mut self.name_buf);
        let valid = for_each_pod_raw(&raw, &mut buf, &mut |_| {}).is_some();
        if valid {
            self.first_ok.get_or_insert(slot);
            self.last_ok = Some(slot);
            let bucket = spark_bucket_of(t_ms, self.end_ms, self.buckets);
            let applied = for_each_pod_raw(&raw, &mut buf, &mut |v| {
                self.add(slot, t_ms, bucket, v);
            });
            debug_assert!(
                applied.is_some(),
                "검사 때와 같은 본문은 다시 읽어도 성공한다"
            );
        }
        self.name_buf = buf;
    }

    fn add(&mut self, slot: usize, t_ms: i64, bucket: usize, v: PodValues<'_>) {
        let Some(name) = v.name else {
            if v.too_long {
                self.truncated = true;
            }
            return;
        };
        let p = match self.pods.get_mut(name) {
            Some(p) => p,
            None => {
                if self.pods.len() >= MAX_PODS {
                    self.truncated = true;
                    return;
                }
                self.pods.entry(name.into()).or_insert(PodAcc {
                    cpu_max: None,
                    cpu_sum: 0.0,
                    cpu_n: 0,
                    heap_max: None,
                    mem_max: None,
                    tps_sum: 0.0,
                    tps_n: 0,
                    first_slot: slot,
                    last_slot: usize::MAX,
                    first_ms: t_ms,
                    last_ms: t_ms,
                    spark: vec![None; self.buckets],
                })
            }
        };
        if p.last_slot == slot {
            return;
        }
        p.last_slot = slot;
        p.last_ms = t_ms;
        if let Some(c) = v.proc_cpu {
            p.cpu_max = max_opt(p.cpu_max, Some(c));
            p.cpu_sum += c;
            p.cpu_n += 1;
            p.spark[bucket] = max_opt(p.spark[bucket], Some(c));
        }
        p.heap_max = max_opt(p.heap_max, v.heap_used);
        p.mem_max = max_opt(p.mem_max, v.proc_memory);
        if let Some(t) = v.tps {
            p.tps_sum += t;
            p.tps_n += 1;
        }
    }

    pub fn finish(self) -> PodSummary {
        let (first_ok, last_ok) = (self.first_ok, self.last_ok);
        let mut pods: Vec<PodStat> = self
            .pods
            .into_iter()
            .map(|(name, p)| PodStat {
                name: name.into_string(),
                cpu_max: p.cpu_max,
                cpu_avg: (p.cpu_n > 0).then(|| p.cpu_sum / p.cpu_n as f64),
                heap_max: p.heap_max,
                mem_max: p.mem_max,
                tps_avg: (p.tps_n > 0).then(|| p.tps_sum / p.tps_n as f64),
                first_ms: p.first_ms,
                last_ms: p.last_ms,
                appeared: first_ok.is_some_and(|f| p.first_slot > f),
                gone: last_ok.is_some_and(|l| p.last_slot < l),
                cpu_spark: p.spark,
            })
            .collect();
        pods.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
        let top = PodTop {
            proc_cpu: top_by(&pods, |p| p.cpu_max),
            heap_used: top_by(&pods, |p| p.heap_max),
            proc_memory: top_by(&pods, |p| p.mem_max),
        };
        PodSummary {
            slots: self.slots,
            truncated: self.truncated,
            pods,
            top,
        }
    }
}

fn top_by(pods: &[PodStat], key: fn(&PodStat) -> Option<f64>) -> Vec<String> {
    let mut v: Vec<(f64, &str)> = pods
        .iter()
        .filter_map(|p| key(p).map(|x| (x, p.name.as_str())))
        .collect();
    v.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.1.as_bytes().cmp(b.1.as_bytes()))
    });
    v.into_iter()
        .take(TOP_COUNT)
        .map(|(_, n)| n.to_owned())
        .collect()
}
