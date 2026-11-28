use std::collections::{HashMap, HashSet};

use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::client::{MAX_BODY_BYTES, gunzip_capped};
use super::config::{Baselines, TargetMode};
use crate::store::jennifer::SampleRow;

/// `run_jennifer.snapshot_json`에서 읽는 칸(수집기의 `Snapshot`이 쓴다). 모르는 칸 `domain_ids`는 무시한다.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredSnapshot {
    pub connection_id: i64,
    pub connection_name: String,
    pub poll_seconds: u32,
    pub node_cores: Option<u32>,
    pub mode: TargetMode,
    pub baselines: Baselines,
    pub workers_local: bool,
}

/// 한 자리의 pod 평균·최소·최대.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stat {
    pub mean: f64,
    pub lo: f64,
    pub hi: f64,
}

/// 한 응답(한 자리)의 도메인 값. `pods` = 이름이 문자열인 항목 수(같은 이름은 한 번).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotValues {
    pub pods: usize,
    pub tps: Option<f64>,
    pub concurrent_user: Option<f64>,
    pub proc_cpu: Option<Stat>,
    pub heap_used: Option<Stat>,
    pub proc_memory: Option<Stat>,
    pub response_time: Option<Stat>,
}

/// 응답 한 항목에서 읽는 일곱 칸. `name`이 없으면(문자열이 아니면) 항목은 버린다.
#[derive(Default)]
struct PodItem {
    name: Option<String>,
    tps: Option<f64>,
    concurrent_user: Option<f64>,
    proc_cpu: Option<f64>,
    heap_used: Option<f64>,
    proc_memory: Option<f64>,
    response_time: Option<f64>,
}

/// 항목의 키. 글자를 만들지 않고 `visit_str`/`visit_bytes`로 바로 가른다.
pub(super) enum Field {
    InstanceName,
    Tps,
    ConcurrentUser,
    ProcCpu,
    HeapUsed,
    ProcMemory,
    ResponseTime,
    Other,
}

impl Field {
    fn of(s: &str) -> Self {
        match s {
            "instanceName" => Self::InstanceName,
            "tps" => Self::Tps,
            "concurrentUser" => Self::ConcurrentUser,
            "procCPU" => Self::ProcCpu,
            "heapUsed" => Self::HeapUsed,
            "procMemory" => Self::ProcMemory,
            "responseTime" => Self::ResponseTime,
            _ => Self::Other,
        }
    }
}

impl<'de> serde::Deserialize<'de> for Field {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Field;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("키 글자")
            }
            fn visit_str<E>(self, s: &str) -> Result<Field, E> {
                Ok(Field::of(s))
            }
            fn visit_bytes<E>(self, b: &[u8]) -> Result<Field, E> {
                Ok(std::str::from_utf8(b).map_or(Field::Other, Field::of))
            }
        }
        d.deserialize_identifier(V)
    }
}

/// 배열·객체 값을 `IgnoredAny`로 끝까지 읽어 버린다(값을 만들지 않는다).
pub(super) fn skip_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

pub(super) fn skip_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// JSON 숫자이고 유한하면 `Some`. 다른 값(글자·참거짓·null·배열·객체)은 건너뛰고 `None`.
pub(super) struct Number(pub(super) Option<f64>);

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Number;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON 값")
            }
            fn visit_f64<E>(self, v: f64) -> Result<Number, E> {
                Ok(Number(Some(v).filter(|f| f.is_finite())))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Number, E> {
                Ok(Number(Some(v as f64)))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Number, E> {
                Ok(Number(Some(v as f64)))
            }
            fn visit_str<E>(self, _: &str) -> Result<Number, E> {
                Ok(Number(None))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Number, E> {
                Ok(Number(None))
            }
            fn visit_unit<E>(self) -> Result<Number, E> {
                Ok(Number(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Number, A::Error> {
                skip_seq(seq).map(|()| Number(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Number, A::Error> {
                skip_map(map).map(|()| Number(None))
            }
        }
        d.deserialize_any(V)
    }
}

/// 이름 원문 한 글자가 복호하면 가장 짧아지는 경우(`\uXXXX`)의 원문 바이트 수.
pub(super) const MAX_RAW_BYTES_PER_DECODED_BYTE: usize = 6;

/// `instanceName` 값의 원문. 글자(JSON 문자열)가 아니면 만들어지지 않는다.
/// pod 요약·선과 B1이 이름을 읽는 규칙은 이것 하나다.
pub(super) struct NameRaw<'a> {
    /// 따옴표를 포함한 원문.
    text: &'a str,
    /// 따옴표 안쪽 원문.
    inner: &'a str,
    escaped: bool,
}

impl<'de> NameRaw<'de> {
    /// 값 하나를 풀지 않고 원문으로 잡는다. 문법·제어 문자·UTF-8은 이 단계에서 검사된다.
    pub(super) fn read<D: serde::Deserializer<'de>>(d: D) -> Result<Option<Self>, D::Error> {
        let raw: &'de RawValue = <&RawValue>::deserialize(d)?;
        let text = raw.get();
        Ok(text
            .strip_prefix('"')
            .and_then(|t| t.strip_suffix('"'))
            .map(|inner| Self {
                text,
                inner,
                escaped: inner.contains('\\'),
            }))
    }

    /// 이스케이프를 푼 글자.
    pub(super) fn to_decoded(&self) -> Result<String, serde_json::Error> {
        if self.escaped {
            serde_json::from_str(self.text)
        } else {
            Ok(self.inner.to_owned())
        }
    }

    /// 푼 글자가 `max` 바이트 이하이면 `buf`에 복사하고 `true`. 넘으면 `false`(`buf`는 비운다).
    /// 이름이 길면 풀지 않고 원문 길이로 가른다 — 풀 수 있는지는 짝 맞지 않는 서로게이트로만 갈린다.
    pub(super) fn copy_if_fits(
        &self,
        buf: &mut String,
        max: usize,
    ) -> Result<bool, serde_json::Error> {
        buf.clear();
        if !self.escaped {
            if self.inner.len() > max {
                return Ok(false);
            }
            buf.push_str(self.inner);
            return Ok(true);
        }
        if self.inner.len() > max.saturating_mul(MAX_RAW_BYTES_PER_DECODED_BYTE) {
            return if surrogates_paired(self.inner.as_bytes()) {
                Ok(false)
            } else {
                Err(<serde_json::Error as serde::de::Error>::custom(
                    "짝이 맞지 않는 서로게이트",
                ))
            };
        }
        serde::Deserializer::deserialize_str(
            &mut serde_json::Deserializer::from_str(self.text),
            CopyIfFits { buf, max },
        )
    }
}

struct CopyIfFits<'a> {
    buf: &'a mut String,
    max: usize,
}

impl Visitor<'_> for CopyIfFits<'_> {
    type Value = bool;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("글자")
    }
    fn visit_str<E>(self, s: &str) -> Result<bool, E> {
        if s.len() > self.max {
            return Ok(false);
        }
        self.buf.push_str(s);
        Ok(true)
    }
}

/// 문법이 이미 맞는 원문에서, 높은 서로게이트 `\uD800`–`\uDBFF` 바로 뒤에 낮은 서로게이트
/// `\uDC00`–`\uDFFF`가 오고 낮은 서로게이트가 홀로 없는지. 글자로 푸는 쪽의 규칙과 같다.
fn surrogates_paired(s: &[u8]) -> bool {
    fn hex4(b: &[u8]) -> Option<u32> {
        let t = std::str::from_utf8(b.get(..4)?).ok()?;
        u32::from_str_radix(t, 16).ok()
    }
    let mut i = 0;
    while i < s.len() {
        if s[i] != b'\\' {
            i += 1;
            continue;
        }
        if s.get(i + 1) != Some(&b'u') {
            i += 2;
            continue;
        }
        let Some(n) = s.get(i + 2..).and_then(hex4) else {
            return false;
        };
        i += 6;
        match n {
            0xD800..=0xDBFF => {
                let low = (s.get(i..i + 2) == Some(br"\u"))
                    .then(|| s.get(i + 2..).and_then(hex4))
                    .flatten();
                if !low.is_some_and(|l| (0xDC00..=0xDFFF).contains(&l)) {
                    return false;
                }
                i += 6;
            }
            0xDC00..=0xDFFF => return false,
            _ => {}
        }
    }
    true
}

/// JSON 글자면 `Some`(이스케이프를 푼 글자). 다른 값은 건너뛰고 `None`.
struct Name(Option<String>);

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        NameRaw::read(d)?
            .map(|n| n.to_decoded().map_err(D::Error::custom))
            .transpose()
            .map(Name)
    }
}

fn number<'de, A: MapAccess<'de>>(map: &mut A) -> Result<Option<f64>, A::Error> {
    map.next_value::<Number>().map(|n| n.0)
}

impl<'de> serde::Deserialize<'de> for PodItem {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = PodItem;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON 값")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<PodItem, A::Error> {
                let mut item = PodItem::default();
                while let Some(key) = map.next_key::<Field>()? {
                    match key {
                        Field::InstanceName => item.name = map.next_value::<Name>()?.0,
                        Field::Tps => item.tps = number(&mut map)?,
                        Field::ConcurrentUser => item.concurrent_user = number(&mut map)?,
                        Field::ProcCpu => item.proc_cpu = number(&mut map)?,
                        Field::HeapUsed => item.heap_used = number(&mut map)?,
                        Field::ProcMemory => item.proc_memory = number(&mut map)?,
                        Field::ResponseTime => item.response_time = number(&mut map)?,
                        Field::Other => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(item)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<PodItem, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(PodItem::default())
            }
            fn visit_bool<E>(self, _: bool) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
            fn visit_i64<E>(self, _: i64) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
            fn visit_u64<E>(self, _: u64) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
            fn visit_f64<E>(self, _: f64) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
            fn visit_str<E>(self, _: &str) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
            fn visit_unit<E>(self) -> Result<PodItem, E> {
                Ok(PodItem::default())
            }
        }
        d.deserialize_any(V)
    }
}

/// 값이 있는 pod의 평균·최소·최대를 모으는 누적기.
#[derive(Default)]
struct StatAcc {
    sum: f64,
    n: usize,
    lo: f64,
    hi: f64,
}

impl StatAcc {
    fn add(&mut self, v: f64) {
        if self.n == 0 {
            self.lo = v;
            self.hi = v;
        } else {
            self.lo = self.lo.min(v);
            self.hi = self.hi.max(v);
        }
        self.sum += v;
        self.n += 1;
    }

    fn add_opt(&mut self, v: Option<f64>) {
        if let Some(v) = v {
            self.add(v);
        }
    }

    fn finish(&self) -> Option<Stat> {
        (self.n > 0).then(|| Stat {
            mean: self.sum / self.n as f64,
            lo: self.lo,
            hi: self.hi,
        })
    }
}

/// gzip 풀기(8 MiB 상한)·JSON 읽기·`result` 배열 찾기 중 하나라도 실패하면 `None`.
pub fn decode_slot(gz: &[u8]) -> Option<SlotValues> {
    decode_slot_with_hint(gz, 0)
}

/// 이름 집합의 처음 크기 상한(집합은 그 뒤 필요한 만큼 자란다).
const NAME_SET_HINT_MAX: usize = 4096;

/// 한 응답의 pod 값을 항목 하나씩 받아 모은다.
struct SlotAcc {
    seen: HashSet<Box<str>>,
    tps: f64,
    tps_any: bool,
    cu: f64,
    cu_any: bool,
    cpu: StatAcc,
    heap: StatAcc,
    mem: StatAcc,
    rt: StatAcc,
    weighted: f64,
    weight: f64,
}

impl SlotAcc {
    fn new(pods_hint: usize) -> Self {
        Self {
            seen: HashSet::with_capacity(pods_hint.min(NAME_SET_HINT_MAX)),
            tps: 0.0,
            tps_any: false,
            cu: 0.0,
            cu_any: false,
            cpu: StatAcc::default(),
            heap: StatAcc::default(),
            mem: StatAcc::default(),
            rt: StatAcc::default(),
            weighted: 0.0,
            weight: 0.0,
        }
    }

    fn add(&mut self, item: PodItem) {
        let Some(name) = item.name else {
            return;
        };
        if !self.seen.insert(name.into_boxed_str()) {
            return;
        }
        if let Some(v) = item.tps {
            self.tps += v;
            self.tps_any = true;
        }
        if let Some(v) = item.concurrent_user {
            self.cu += v;
            self.cu_any = true;
        }
        self.cpu.add_opt(item.proc_cpu);
        self.heap.add_opt(item.heap_used);
        self.mem.add_opt(item.proc_memory);
        if let (Some(t), Some(r)) = (item.tps, item.response_time)
            && t > 0.0
        {
            self.rt.add(r);
            self.weighted += t * r;
            self.weight += t;
        }
    }

    fn finish(self) -> SlotValues {
        let (weighted, weight) = (self.weighted, self.weight);
        SlotValues {
            pods: self.seen.len(),
            tps: self.tps_any.then_some(self.tps),
            concurrent_user: self.cu_any.then_some(self.cu),
            proc_cpu: self.cpu.finish(),
            heap_used: self.heap.finish(),
            proc_memory: self.mem.finish(),
            response_time: self.rt.finish().map(|s| Stat {
                mean: weighted / weight,
                ..s
            }),
        }
    }
}

/// 본문 맨 위: `result` 값을 `S`에 넘기는 JSON 객체(다른 키는 건너뛴다). `result`가 없거나 둘이면 실패.
pub(super) struct ResultSeed<S>(pub(super) S);

impl<'de, S: DeserializeSeed<'de, Value = ()>> DeserializeSeed<'de> for ResultSeed<S> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de, S: DeserializeSeed<'de, Value = ()>> Visitor<'de> for ResultSeed<S> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("`result` 배열을 가진 JSON 객체")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut seed = Some(self.0);
        let mut done = false;
        while let Some(key) = map.next_key::<TopKey>()? {
            match key {
                TopKey::Result => {
                    let Some(s) = seed.take() else {
                        return Err(serde::de::Error::duplicate_field("result"));
                    };
                    map.next_value_seed(s)?;
                    done = true;
                }
                TopKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        if done {
            Ok(())
        } else {
            Err(serde::de::Error::missing_field("result"))
        }
    }
}

/// 맨 위 객체의 키. 글자를 만들지 않고 가른다.
pub(super) enum TopKey {
    Result,
    Other,
}

impl<'de> Deserialize<'de> for TopKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = TopKey;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("키 글자")
            }
            fn visit_str<E>(self, s: &str) -> Result<TopKey, E> {
                Ok(if s == "result" {
                    TopKey::Result
                } else {
                    TopKey::Other
                })
            }
            fn visit_bytes<E>(self, b: &[u8]) -> Result<TopKey, E> {
                Ok(if b == b"result" {
                    TopKey::Result
                } else {
                    TopKey::Other
                })
            }
        }
        d.deserialize_identifier(V)
    }
}

/// `result` 배열: 항목을 하나씩 읽어 곧바로 `SlotAcc`에 더한다(살아 있는 `PodItem`은 하나뿐).
/// `SlotAcc`는 배열이 시작될 때 `pods_hint`로 만들어 `out`에 둔다.
struct ItemsSeed<'a> {
    pods_hint: usize,
    out: &'a mut Option<SlotAcc>,
}

impl<'de> DeserializeSeed<'de> for ItemsSeed<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ItemsSeed<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON 배열")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let acc = self.out.insert(SlotAcc::new(self.pods_hint));
        while let Some(item) = seq.next_element::<PodItem>()? {
            acc.add(item);
        }
        Ok(())
    }
}

/// `pods_hint` = 이름 집합의 처음 크기(지금까지 본 가장 큰 pod 수, `NAME_SET_HINT_MAX`까지).
fn decode_slot_with_hint(gz: &[u8], pods_hint: usize) -> Option<SlotValues> {
    let raw = gunzip_capped(gz, MAX_BODY_BYTES)?;
    let mut de = serde_json::Deserializer::from_slice(&raw);
    let mut acc = None;
    ResultSeed(ItemsSeed {
        pods_hint,
        out: &mut acc,
    })
    .deserialize(&mut de)
    .ok()?;
    de.end().ok()?;
    acc.map(SlotAcc::finish)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct SumSeries {
    pub sum: Vec<Option<f64>>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct BandSeries {
    pub mean: Vec<Option<f64>>,
    pub lo: Vec<Option<f64>>,
    pub hi: Vec<Option<f64>>,
}

/// 직렬화한 칸 이름·순서 = tps, concurrent_user, proc_cpu, heap_used, proc_memory, response_time.
#[derive(Debug, Serialize, PartialEq)]
pub struct DomainMetrics {
    pub tps: SumSeries,
    pub concurrent_user: SumSeries,
    pub proc_cpu: BandSeries,
    pub heap_used: BandSeries,
    pub proc_memory: BandSeries,
    pub response_time: BandSeries,
}

#[derive(Debug, PartialEq)]
pub struct DomainSeries {
    pub t_ms: Vec<i64>,
    pub ok: Vec<bool>,
    /// 성공한 요청의 (sent_ms, recv_ms).
    pub sent_recv_ok: Vec<(i64, i64)>,
    /// 성공한 자리 가운데 한 응답에 든 pod 수의 최댓값.
    pub pod_count: usize,
    pub metrics: DomainMetrics,
}

impl BandSeries {
    fn new() -> Self {
        Self {
            mean: Vec::new(),
            lo: Vec::new(),
            hi: Vec::new(),
        }
    }

    fn push(&mut self, s: Option<Stat>) {
        self.mean.push(s.map(|s| s.mean));
        self.lo.push(s.map(|s| s.lo));
        self.hi.push(s.map(|s| s.hi));
    }
}

/// 한 행씩 받아 도메인 시계열을 만든다. 한 행의 풀어 놓은 본문과 pod 값은 `push`가 끝나면 남지 않는다.
pub struct DomainBuilder {
    t0_ms: i64,
    d: DomainSeries,
}

impl DomainBuilder {
    pub fn new(t0_ms: i64) -> Self {
        Self {
            t0_ms,
            d: DomainSeries {
                t_ms: Vec::new(),
                ok: Vec::new(),
                sent_recv_ok: Vec::new(),
                pod_count: 0,
                metrics: DomainMetrics {
                    tps: SumSeries { sum: Vec::new() },
                    concurrent_user: SumSeries { sum: Vec::new() },
                    proc_cpu: BandSeries::new(),
                    heap_used: BandSeries::new(),
                    proc_memory: BandSeries::new(),
                    response_time: BandSeries::new(),
                },
            },
        }
    }

    pub fn push(&mut self, row: SampleRow) {
        let d = &mut self.d;
        d.t_ms.push(row.recv_ms.saturating_sub(self.t0_ms));
        let slot = if row.ok {
            let hint = d.pod_count;
            row.body_gz
                .as_deref()
                .and_then(|g| decode_slot_with_hint(g, hint))
        } else {
            None
        };
        d.ok.push(slot.is_some());
        let m = &mut d.metrics;
        match slot {
            Some(v) => {
                d.sent_recv_ok.push((row.sent_ms, row.recv_ms));
                d.pod_count = d.pod_count.max(v.pods);
                m.tps.sum.push(v.tps);
                m.concurrent_user.sum.push(v.concurrent_user);
                m.proc_cpu.push(v.proc_cpu);
                m.heap_used.push(v.heap_used);
                m.proc_memory.push(v.proc_memory);
                m.response_time.push(v.response_time);
            }
            None => {
                m.tps.sum.push(None);
                m.concurrent_user.sum.push(None);
                m.proc_cpu.push(None);
                m.heap_used.push(None);
                m.proc_memory.push(None);
                m.response_time.push(None);
            }
        }
    }

    pub fn finish(self) -> DomainSeries {
        self.d
    }
}

/// 한 도메인의 표본(seq 순)을 시계열로. `t_ms[i] = recv_ms − t0_ms`(i64 범위에서 포화). 모든 배열 길이 = 행 수.
pub fn build_domain(rows: Vec<SampleRow>, t0_ms: i64) -> DomainSeries {
    let mut b = DomainBuilder::new(t0_ms);
    for row in rows {
        b.push(row);
    }
    b.finish()
}

/// `metrics.tps.sum`이 None이 아닌 자리마다 (자리 번호, 값).
pub fn tps_sum(d: &DomainSeries) -> Vec<(usize, f64)> {
    d.metrics
        .tps
        .sum
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|v| (i, v)))
        .collect()
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Elapsed {
    pub min: i64,
    pub median: i64,
    pub max: i64,
}

/// 성공한 요청의 `recv − sent`. 비었으면 None. 중앙 = 정렬한 뒤 `(n − 1) / 2`번째(짝수면 가운데 둘 중 작은 값).
pub fn elapsed(sent_recv_ok: &[(i64, i64)]) -> Option<Elapsed> {
    let mut v: Vec<i64> = sent_recv_ok
        .iter()
        .map(|(s, r)| r.saturating_sub(*s))
        .collect();
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(Elapsed {
        min: v[0],
        median: v[(v.len() - 1) / 2],
        max: v[v.len() - 1],
    })
}

/// 수집이 아직 이어지는 중인가. `run_ended_at`은 runs.ended_at(ms).
/// 끝난 run은 `2 × poll_seconds + 10`초 동안만 이어지는 것으로 본다.
pub fn collecting(
    jennifer_ended_ms: Option<i64>,
    run_terminal: bool,
    run_ended_at: Option<i64>,
    poll_seconds: u32,
    now_ms: i64,
) -> bool {
    if jennifer_ended_ms.is_some() {
        return false;
    }
    if !run_terminal {
        return true;
    }
    match run_ended_at {
        Some(end) => now_ms.saturating_sub(end) < (2 * i64::from(poll_seconds) + 10) * 1000,
        None => false,
    }
}

pub const LAG_MAX_SECONDS: u32 = 30;
pub const LAG_MIN_POINTS: usize = 12;
pub const LAG_MIN_CORRELATION: f64 = 0.5;

/// `load`는 초마다 한 항목(같은 초가 둘이면 뒤의 것이 앞의 것을 덮는다).
/// `load` = (run 시작 기준 초, 그 초의 요청 수), `jennifer` = (run 시작 기준 초, 그 도메인 tps 합).
/// `h(s)` = 초 `s−4 … s`의 요청 수 합 ÷ 5. `L = 0..=LAG_MAX_SECONDS`마다 `(v_k, h(t_k − L))`의
/// 피어슨 상관이 가장 큰 `L`(같으면 작은 `L`). 점이 모자라거나 분산이 0이거나 상관이 낮으면 None.
pub fn lag_seconds(load: &[(i64, i64)], jennifer: &[(i64, f64)]) -> Option<u32> {
    if jennifer.len() < LAG_MIN_POINTS {
        return None;
    }
    let first = jennifer[0].1;
    if jennifer.iter().all(|&(_, v)| v == first) {
        return None;
    }
    let per_second: HashMap<i64, i64> = load.iter().copied().collect();
    let h = |s: i64| -> f64 {
        let sum: i64 = (s - 4..=s).filter_map(|x| per_second.get(&x)).sum();
        sum as f64 / 5.0
    };
    let n = jennifer.len() as f64;
    let mean_v = jennifer.iter().map(|&(_, v)| v).sum::<f64>() / n;
    let var_v: f64 = jennifer.iter().map(|&(_, v)| (v - mean_v).powi(2)).sum();

    let mut best: Option<(u32, f64)> = None;
    for lag in 0..=LAG_MAX_SECONDS {
        let hs: Vec<f64> = jennifer
            .iter()
            .map(|&(t, _)| h(t - i64::from(lag)))
            .collect();
        if hs.iter().all(|&x| x == hs[0]) {
            continue;
        }
        let mean_h = hs.iter().sum::<f64>() / n;
        let var_h: f64 = hs.iter().map(|&x| (x - mean_h).powi(2)).sum();
        let cov: f64 = jennifer
            .iter()
            .zip(&hs)
            .map(|(&(_, v), &x)| (v - mean_v) * (x - mean_h))
            .sum();
        let r = cov / (var_v * var_h).sqrt();
        if best.is_none_or(|(_, b)| r > b) {
            best = Some((lag, r));
        }
    }
    best.filter(|&(_, r)| r >= LAG_MIN_CORRELATION)
        .map(|(lag, _)| lag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jennifer::client::gzip;
    use crate::store::jennifer::SampleRow;

    fn gz(json: &str) -> Vec<u8> {
        gzip(json.as_bytes())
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
    fn elapsed_even_takes_lower_middle() {
        let e = elapsed(&[(0, 1500), (0, 1237), (0, 1855), (0, 1600)]).unwrap();
        assert_eq!(
            e,
            Elapsed {
                min: 1237,
                median: 1500,
                max: 1855
            }
        );
        assert_eq!(elapsed(&[]), None);
        assert_eq!(
            elapsed(&[(10, 30)]),
            Some(Elapsed {
                min: 20,
                median: 20,
                max: 20
            })
        );
    }

    #[test]
    fn collecting_cases() {
        assert!(!collecting(Some(1), false, None, 5, 0));
        assert!(collecting(None, false, None, 5, 0));
        assert!(collecting(None, true, Some(1_000_000), 5, 1_019_999));
        assert!(!collecting(None, true, Some(1_000_000), 5, 1_020_000));
        assert!(!collecting(None, true, None, 5, 0));
    }

    #[test]
    fn collecting_saturates_on_extreme_clock_values() {
        assert!(!collecting(None, true, Some(i64::MIN), 5, i64::MAX));
    }

    fn step_load() -> Vec<(i64, i64)> {
        (0..=119).map(|s| (s, 100 * (s / 40 + 1))).collect()
    }

    fn h(load: &[(i64, i64)], s: i64) -> f64 {
        let sum: i64 = load
            .iter()
            .filter(|(t, _)| *t >= s - 4 && *t <= s)
            .map(|(_, n)| n)
            .sum();
        sum as f64 / 5.0
    }

    fn jennifer_times() -> Vec<i64> {
        (0..22).map(|i| 10 + 5 * i).collect()
    }

    #[test]
    fn lag_recovers_known_shift() {
        let load = step_load();
        let jen: Vec<(i64, f64)> = jennifer_times()
            .into_iter()
            .map(|t| (t, h(&load, t - 7)))
            .collect();
        assert_eq!(lag_seconds(&load, &jen), Some(7));
    }

    #[test]
    fn lag_zero_when_aligned() {
        let load = step_load();
        let jen: Vec<(i64, f64)> = jennifer_times()
            .into_iter()
            .map(|t| (t, h(&load, t)))
            .collect();
        assert_eq!(lag_seconds(&load, &jen), Some(0));
    }

    #[test]
    fn lag_skips_lags_whose_load_side_is_flat() {
        // 계단 부하: 초 40..=79는 200. t = 44..=77이면 L = 0의 창(40..=77)이 전부 200이라 h가 평평하다.
        // 값 = h(t − 30). L = 1..=30은 계단을 지나므로 상관이 있고 L = 30이 1.0(L = 29는 0.990011).
        let load = step_load();
        let jen: Vec<(i64, f64)> = (0..12)
            .map(|i| 44 + 3 * i)
            .map(|t| (t, h(&load, t - 30)))
            .collect();
        assert_eq!(lag_seconds(&load, &jen), Some(30));
    }

    #[test]
    fn lag_tie_takes_smaller_lag() {
        // 주기 10의 부하(0..5초 100, 5..10초 300)라 h의 주기도 10 — L = 0, 10, 20, 30이 같은 열을 만든다.
        let load: Vec<(i64, i64)> = (0..120)
            .map(|s| (s, if s % 10 < 5 { 100 } else { 300 }))
            .collect();
        let jen: Vec<(i64, f64)> = (0..12)
            .map(|i| 40 + 3 * i)
            .map(|t| (t, h(&load, t)))
            .collect();
        assert_eq!(lag_seconds(&load, &jen), Some(0));
    }

    #[test]
    fn lag_counts_missing_seconds_as_zero() {
        // 짝수 초에만 요청 100건. 창 5초에 짝수 초가 3개(끝 초가 짝수)면 h = 60, 2개면 h = 40.
        // 값은 그 숫자를 그대로 쓴다. 없는 초를 세지 않고 있는 초로 나누면 h가 늘 100이라 후보가 없다.
        let load: Vec<(i64, i64)> = (0..=60).step_by(2).map(|s| (s, 100)).collect();
        let jen: Vec<(i64, f64)> = (40..52)
            .map(|t| (t, if t % 2 == 0 { 60.0 } else { 40.0 }))
            .collect();
        assert_eq!(lag_seconds(&load, &jen), Some(0));
    }

    #[test]
    fn lag_at_exactly_min_points() {
        let load = step_load();
        let jen: Vec<(i64, f64)> = (0..LAG_MIN_POINTS as i64)
            .map(|i| 10 + 5 * i)
            .map(|t| (t, h(&load, t - 7)))
            .collect();
        assert_eq!(jen.len(), 12);
        assert_eq!(lag_seconds(&load, &jen), Some(7));
    }

    #[test]
    fn lag_none_cases() {
        let load = step_load();
        let few: Vec<(i64, f64)> = jennifer_times()
            .into_iter()
            .take(11)
            .map(|t| (t, h(&load, t)))
            .collect();
        assert_eq!(lag_seconds(&load, &few), None);

        let flat: Vec<(i64, f64)> = jennifer_times().into_iter().map(|t| (t, 0.1)).collect();
        assert_eq!(lag_seconds(&load, &flat), None);

        let const_load: Vec<(i64, i64)> = (0..=119).map(|s| (s, 100)).collect();
        let varied: Vec<(i64, f64)> = (0..22).map(|i| (40 + 5 * i, i as f64)).collect();
        assert_eq!(lag_seconds(&const_load, &varied), None);

        let alternating: Vec<(i64, f64)> = jennifer_times()
            .into_iter()
            .enumerate()
            .map(|(i, t)| (t, if i % 2 == 0 { 1.0 } else { -1.0 }))
            .collect();
        assert_eq!(lag_seconds(&load, &alternating), None);
    }

    #[test]
    fn build_negative_t_ms_is_kept() {
        let d = build_domain(
            vec![row(
                0,
                4000,
                true,
                Some(slot_body(&[pj("a", r#""tps":1"#)])),
            )],
            5000,
        );
        assert_eq!(d.t_ms, vec![-1000]);
    }

    fn pj(name: &str, fields: &str) -> String {
        format!(r#"{{"instanceName":"{name}",{fields}}}"#)
    }

    fn slot_body(items: &[String]) -> Vec<u8> {
        gz(&format!(r#"{{"result":[{}]}}"#, items.join(",")))
    }

    fn stat(mean: f64, lo: f64, hi: f64) -> Option<Stat> {
        Some(Stat { mean, lo, hi })
    }

    #[test]
    fn slot_values_exact() {
        let g = slot_body(&[
            pj(
                "A",
                r#""tps":3,"responseTime":100,"procCPU":0.25,"heapUsed":1100,"procMemory":2200,"concurrentUser":1"#,
            ),
            pj(
                "B",
                r#""tps":1,"responseTime":200,"procCPU":0.5,"heapUsed":1130,"procMemory":2300,"concurrentUser":2"#,
            ),
            pj(
                "C",
                r#""tps":0,"responseTime":999,"procCPU":0.75,"heapUsed":1115,"procMemory":2250,"concurrentUser":0.5"#,
            ),
        ]);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 3);
        assert_eq!(v.tps, Some(4.0));
        assert_eq!(v.concurrent_user, Some(3.5));
        assert_eq!(v.proc_cpu, stat(0.5, 0.25, 0.75));
        assert_eq!(v.heap_used, stat(1115.0, 1100.0, 1130.0));
        assert_eq!(v.proc_memory, stat(2250.0, 2200.0, 2300.0));
        assert_eq!(v.response_time, stat(125.0, 100.0, 200.0));
    }

    #[test]
    fn slot_response_time_none_when_no_pod_has_tps() {
        let g = slot_body(&[
            pj("a", r#""tps":0,"responseTime":5"#),
            pj("b", r#""tps":0,"responseTime":7"#),
        ]);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.response_time, None);
        assert_eq!(v.tps, Some(0.0));

        let g = slot_body(&[
            pj("a", r#""responseTime":999"#),
            pj("b", r#""tps":2,"responseTime":50"#),
        ]);
        assert_eq!(
            decode_slot(&g).unwrap().response_time,
            stat(50.0, 50.0, 50.0)
        );
    }

    #[test]
    fn slot_bad_inputs_are_none() {
        assert!(decode_slot(b"not gzip").is_none());
        assert!(decode_slot(&gz("not json")).is_none());
        assert!(decode_slot(&gz(r#"{"result":5}"#)).is_none());
        assert!(decode_slot(&gz("[1]")).is_none());
        assert!(decode_slot(&gz("[[]]")).is_none());
    }

    #[test]
    fn slot_name_with_json_escape() {
        let g = gz(r#"{"result":[{"instanceName":"a\"b","tps":1},{"instanceName":"aA","tps":2}]}"#);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 2);
        assert_eq!(v.tps, Some(3.0));
    }

    #[test]
    fn slot_over_cap_is_none() {
        let at = |pad: usize| {
            let json = format!(r#"{{"result":[],"pad":"{}"}}"#, "a".repeat(pad));
            assert!(serde_json::from_str::<serde_json::Value>(&json).is_ok());
            json
        };
        let over = at(8_388_587);
        assert_eq!(over.len(), MAX_BODY_BYTES + 1);
        assert!(decode_slot(&gz(&over)).is_none());
        let exact = at(8_388_586);
        assert_eq!(exact.len(), MAX_BODY_BYTES);
        assert_eq!(decode_slot(&gz(&exact)).unwrap().pods, 0);
    }

    #[test]
    fn slot_non_numeric_and_missing_are_skipped() {
        let g = slot_body(&[
            pj("A", r#""tps":"NaN","procCPU":null"#),
            pj("B", r#""tps":2,"procCPU":0.5,"heapUsed":1000"#),
        ]);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 2);
        assert_eq!(v.tps, Some(2.0));
        assert_eq!(v.proc_cpu, stat(0.5, 0.5, 0.5));
        assert_eq!(v.heap_used, stat(1000.0, 1000.0, 1000.0));
    }

    #[test]
    fn slot_duplicate_name_counts_once() {
        let g = slot_body(&[pj("a", r#""tps":1.0"#), pj("a", r#""tps":2.0"#)]);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 1);
        assert_eq!(v.tps, Some(1.0));
    }

    #[test]
    fn slot_drops_items_without_string_name() {
        let g = gz(r#"{"result":[{"instanceName":5,"tps":9},{"instanceName":"a","tps":1}]}"#);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 1);
        assert_eq!(v.tps, Some(1.0));
    }

    #[test]
    fn slot_empty_result_is_some_with_no_values() {
        let v = decode_slot(&gz(r#"{"result":[]}"#)).unwrap();
        assert_eq!(v.pods, 0);
        assert_eq!(v.tps, None);
        assert_eq!(v.concurrent_user, None);
        assert_eq!(v.proc_cpu, None);
        assert_eq!(v.heap_used, None);
        assert_eq!(v.proc_memory, None);
        assert_eq!(v.response_time, None);
    }

    #[test]
    fn slot_out_of_range_number_fails_whole_body() {
        let g = gz(r#"{"result":[{"instanceName":"a","tps":1e400}]}"#);
        assert!(decode_slot(&g).is_none());
    }

    #[test]
    fn slot_thousand_pods_no_cap() {
        let items: Vec<String> = (0..1000)
            .map(|i| pj(&format!("p{i}"), r#""tps":1"#))
            .collect();
        let v = decode_slot(&slot_body(&items)).unwrap();
        assert_eq!(v.pods, 1000);
        assert_eq!(v.tps, Some(1000.0));
    }

    fn failure_series() -> DomainSeries {
        let rows = vec![
            row(
                0,
                3100,
                true,
                Some(slot_body(&[
                    pj("a", r#""tps":1,"procCPU":0.25"#),
                    pj("b", r#""tps":2,"procCPU":0.75"#),
                ])),
            ),
            row(1, 8103, false, None),
            row(
                2,
                13101,
                true,
                Some(slot_body(&[
                    pj("a", r#""tps":1,"procCPU":0.5"#),
                    pj("b", r#""tps":1,"procCPU":0.5"#),
                    pj("c", r#""tps":2,"procCPU":0.5"#),
                ])),
            ),
            row(3, 18000, true, Some(b"junk".to_vec())),
        ];
        build_domain(rows, 1000)
    }

    #[test]
    fn build_series_with_failures() {
        let d = failure_series();
        assert_eq!(d.t_ms, vec![2100, 7103, 12101, 17000]);
        assert_eq!(d.ok, vec![true, false, true, false]);
        let m = &d.metrics;
        assert_eq!(m.tps.sum, vec![Some(3.0), None, Some(4.0), None]);
        assert_eq!(m.proc_cpu.mean, vec![Some(0.5), None, Some(0.5), None]);
        assert_eq!(m.proc_cpu.lo, vec![Some(0.25), None, Some(0.5), None]);
        assert_eq!(m.proc_cpu.hi, vec![Some(0.75), None, Some(0.5), None]);
        let lens = [
            m.concurrent_user.sum.len(),
            m.proc_cpu.mean.len(),
            m.proc_cpu.lo.len(),
            m.proc_cpu.hi.len(),
            m.heap_used.mean.len(),
            m.heap_used.lo.len(),
            m.heap_used.hi.len(),
            m.proc_memory.mean.len(),
            m.proc_memory.lo.len(),
            m.proc_memory.hi.len(),
            m.response_time.mean.len(),
            m.response_time.lo.len(),
            m.response_time.hi.len(),
        ];
        assert!(lens.iter().all(|&n| n == 4));
        assert_eq!(m.response_time.mean[1], None);
        assert_eq!(m.response_time.mean[3], None);
        assert_eq!(m.concurrent_user.sum[1], None);
        assert_eq!(m.proc_cpu.hi[3], None);
        assert_eq!(d.pod_count, 3);
        assert_eq!(d.sent_recv_ok, vec![(3000, 3100), (13001, 13101)]);
    }

    #[test]
    fn build_pod_count_is_max_not_last_or_distinct() {
        let rows = vec![
            row(
                0,
                1000,
                true,
                Some(slot_body(&[
                    pj("a", r#""tps":1"#),
                    pj("b", r#""tps":1"#),
                    pj("c", r#""tps":1"#),
                ])),
            ),
            row(
                1,
                2000,
                true,
                Some(slot_body(&[pj("d", r#""tps":1"#), pj("e", r#""tps":1"#)])),
            ),
        ];
        let d = build_domain(rows, 0);
        assert_eq!(d.ok, vec![true, true]);
        assert_eq!(d.pod_count, 3);
    }

    #[test]
    fn slot_drops_non_object_items() {
        let g = gz(r#"{"result":[5,-1,null,[1],"x",true,1.5,{"instanceName":"a","tps":1}]}"#);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 1);
        assert_eq!(v.tps, Some(1.0));
    }

    #[test]
    fn slot_second_result_key_is_none() {
        let g = gz(r#"{"result":[{"instanceName":"a","tps":1}],"result":[]}"#);
        assert!(decode_slot(&g).is_none());
        let g = gz(r#"{"result":[],"x":1,"result":[{"instanceName":"a","tps":1}]}"#);
        assert!(decode_slot(&g).is_none());
    }

    #[test]
    fn slot_non_number_fields_are_skipped_without_building_them() {
        let g = gz(
            r#"{"result":[{"tps":[1,2,3],"procCPU":{"a":1},"heapUsed":"x","instanceName":"a"}]}"#,
        );
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 1);
        assert_eq!(v.tps, None);
        assert_eq!(v.proc_cpu, None);
        assert_eq!(v.heap_used, None);
    }

    #[test]
    fn slot_result_key_order_and_other_keys() {
        let g = gz(r#"{"x":{"result":5},"result":[{"instanceName":"a","tps":-2}],"y":[1]}"#);
        let v = decode_slot(&g).unwrap();
        assert_eq!(v.pods, 1);
        assert_eq!(v.tps, Some(-2.0));
        assert!(decode_slot(&gz(r#"{"x":1}"#)).is_none());
        assert!(decode_slot(&gz(r#"{"result":{"instanceName":"a"}}"#)).is_none());
        assert!(decode_slot(&gz(r#"{"result":[]} x"#)).is_none());
    }

    #[test]
    fn slot_after_large_row_decodes_small_row() {
        let items: Vec<String> = (0..10_000)
            .map(|i| pj(&format!("p{i}"), r#""tps":1"#))
            .collect();
        let small = slot_body(&[pj("a", r#""tps":1"#)]);
        let d = build_domain(
            vec![
                row(0, 1000, true, Some(slot_body(&items))),
                row(1, 2000, true, Some(small.clone())),
            ],
            0,
        );
        assert_eq!(d.ok, vec![true, true]);
        assert_eq!(d.metrics.tps.sum, vec![Some(10_000.0), Some(1.0)]);
        assert_eq!(d.pod_count, 10_000);
        assert_eq!(decode_slot_with_hint(&small, 10_000).unwrap().pods, 1);
        assert_eq!(decode_slot_with_hint(&small, usize::MAX).unwrap().pods, 1);
    }

    #[test]
    fn build_extreme_timestamps_do_not_panic() {
        let d = build_domain(
            vec![row(
                0,
                i64::MAX,
                true,
                Some(slot_body(&[pj("a", r#""tps":1"#)])),
            )],
            i64::MIN,
        );
        assert_eq!(d.t_ms, vec![i64::MAX]);
        assert_eq!(
            elapsed(&[(i64::MIN, i64::MAX)]),
            Some(Elapsed {
                min: i64::MAX,
                median: i64::MAX,
                max: i64::MAX
            })
        );
    }

    #[test]
    fn build_empty_rows() {
        let d = build_domain(vec![], 0);
        assert!(d.t_ms.is_empty());
        assert!(d.ok.is_empty());
        assert!(d.sent_recv_ok.is_empty());
        assert!(d.metrics.tps.sum.is_empty());
        assert!(d.metrics.response_time.hi.is_empty());
        assert_eq!(d.pod_count, 0);
    }

    #[test]
    fn tps_sum_skips_null_slots() {
        assert_eq!(tps_sum(&failure_series()), vec![(0, 3.0), (2, 4.0)]);
    }

    #[test]
    fn metrics_serialize_names_in_order() {
        let empty_sum = || SumSeries { sum: vec![] };
        let empty_band = || BandSeries {
            mean: vec![],
            lo: vec![],
            hi: vec![],
        };
        let m = DomainMetrics {
            tps: empty_sum(),
            concurrent_user: empty_sum(),
            proc_cpu: empty_band(),
            heap_used: empty_band(),
            proc_memory: empty_band(),
            response_time: empty_band(),
        };
        assert_eq!(
            serde_json::to_string(&m).unwrap(),
            r#"{"tps":{"sum":[]},"concurrent_user":{"sum":[]},"proc_cpu":{"mean":[],"lo":[],"hi":[]},"heap_used":{"mean":[],"lo":[],"hi":[]},"proc_memory":{"mean":[],"lo":[],"hi":[]},"response_time":{"mean":[],"lo":[],"hi":[]}}"#
        );
    }
}
