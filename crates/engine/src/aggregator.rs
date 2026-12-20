use std::collections::{BTreeMap, HashMap};

use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};

use crate::error::{EngineError, Result};
use crate::error_kind::ErrorKind;
use crate::failure_fields::{
    FailureFieldLimits, FailureFieldValue, FieldDicts, FieldsObs, WindowFields,
};
use crate::latency_basis::LatencyBasis;
use crate::run_clock::RunClock;

/// Overflow bucket key: any loop_index >= cap is folded here.
pub const LOOP_OVERFLOW: u32 = u32::MAX;

/// A per-(step_id, loop_index) request/error delta since the last drain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopStat {
    pub step_id: String,
    pub loop_index: u32, // LOOP_OVERFLOW = aggregated ">= cap" bucket
    pub count: u64,
    pub error_count: u64,
}

#[derive(Debug, Default, Clone, Copy)]
struct LoopCount {
    count: u64,
    error_count: u64,
}

/// A per-(if_id, branch) decision-count delta since the last drain. Branch metrics
/// are **decision counts** (which branch an `if` selected), not request counts — a
/// decision has no request and no error, so there is deliberately no `error_count`
/// here (contrast `LoopStat`). The `none` branch (no match + empty/absent else) is the
/// whole reason this is a dedicated counter: it has no http leaf to attach to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchStat {
    pub step_id: String, // the `if` node's id
    pub branch: String,  // "then" | "elif_0".. | "else" | "none"
    pub count: u64,
}

/// A per-(step_id, kind) transport-send-failure count delta since the last drain
/// (spec 2026-08-01 §3.3). counts-only, `branch_counts` 동형 — no cap (kind set is
/// finite: the fixed `ErrorKind` variants plus `other_os_<n>`, n in 1..=99,999).
#[derive(Debug, Clone)]
pub struct ErrorKindStat {
    pub step_id: String,
    pub kind: ErrorKind,
    pub count: u64,
}

/// 조건 반복(`while` loop) 진입 한 번이 끝난 회차 칸의 상한. 21 이상은 한 칸
/// (`LOOP_EXIT_PASS_CAP + 1`)으로 합친다. run 설정 `loop_breakdown_cap`과 무관한 고정 상수.
pub const LOOP_EXIT_PASS_CAP: u32 = 20;

/// 조건 반복 회차 하나에서 갈래 판정 전까지 쥐고 있을 응답 표본 상한(엔진 메모리 한도). 넘는 응답은 갈래에 넣지 않는다(스텝 행 숫자는 그대로).
pub const LOOP_SPLIT_PASS_SAMPLE_CAP: usize = 1024;
pub const PHASE_LOOP_FINAL: &str = "loop_final";
pub const PHASE_LOOP_RETRY: &str = "loop_retry";
pub const PHASE_LOOP_CUT: &str = "loop_cut";
pub const PHASE_LOOP_FINAL_ERR: &str = "loop_final_err";
pub const PHASE_LOOP_RETRY_ERR: &str = "loop_retry_err";
pub const PHASE_LOOP_CUT_ERR: &str = "loop_cut_err";

/// 조건 반복 본문 응답이 속한 갈래.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopSplitClass {
    Ended,
    Continued,
    Cut,
}

impl LoopSplitClass {
    pub fn phase(self) -> &'static str {
        match self {
            Self::Ended => PHASE_LOOP_FINAL,
            Self::Continued => PHASE_LOOP_RETRY,
            Self::Cut => PHASE_LOOP_CUT,
        }
    }

    pub fn err_phase(self) -> &'static str {
        match self {
            Self::Ended => PHASE_LOOP_FINAL_ERR,
            Self::Continued => PHASE_LOOP_RETRY_ERR,
            Self::Cut => PHASE_LOOP_CUT_ERR,
        }
    }
}

/// 조건 반복 진입이 끝난 방식 (spec 2026-11-14-loop-while-report §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoopExitOutcome {
    /// 조건이 거짓이 되어 끝남.
    Completed,
    /// 최대 횟수까지 조건이 참 — `EndIteration`.
    Exhausted,
    /// 스스로 끝나기 전에 밖에서 끊김(deadline·취소·본문의 비-`Continue` 흐름·`Err`), 또는
    /// 요청 없이 막히기만 한 회차로 끝남(blank-var-url-guard — 흐름은 `Exhausted`처럼
    /// `EndIteration`: 반복 뒤 스텝으로 가지 않는다).
    Truncated,
}

impl LoopExitOutcome {
    /// proto·DB 와이어 값. 0 완료 · 1 중단 · 2 마치지 못함.
    pub fn as_wire(self) -> u32 {
        match self {
            LoopExitOutcome::Completed => 0,
            LoopExitOutcome::Exhausted => 1,
            LoopExitOutcome::Truncated => 2,
        }
    }
}

/// A per-(loop_id, pass_bucket, outcome) delta since the last drain. counts-only.
/// `pass_sum`은 칸으로 합치기 전의 실제 회차 수 합이다(재시도 = pass_sum − count).
#[derive(Debug, Clone)]
pub struct LoopExitStat {
    pub step_id: String,
    pub pass_bucket: u32, // 1..=LOOP_EXIT_PASS_CAP, 또는 LOOP_EXIT_PASS_CAP + 1 = "그 이상"
    pub outcome: LoopExitOutcome,
    pub count: u64,
    pub pass_sum: u64,
}

/// One per-second active-VU gauge sample (ADR-0037 follow-up). `desired` = the VU
/// curve's commanded count for that second; `actual` = VUs in their active loop at
/// the sample instant. Run-level (not per-step), curve-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveVuSample {
    pub ts_second: i64,
    pub desired: u32,
    pub actual: u32,
}

/// A per-(parallel_step_id, branch) group latency delta since the last drain — branch="" is the
/// page-load (whole concurrent block), else that branch's wall-clock. HDR (not
/// counts) — group latency is a distribution merged by the controller via
/// `Histogram::add` (delta-merge), unlike `LoopStat`/`BranchStat` count-sum. The
/// histogram is carried live; the worker serializes it at forward time (like StepWindow).
#[derive(Debug)]
pub struct GroupStat {
    pub step_id: String, // the `parallel` node's id
    pub branch: String,  // "" = page (whole block), else the branch name
    pub histogram: Histogram<u64>,
    pub count: u64,
}

impl GroupStat {
    pub fn serialize_histogram(&self) -> Result<Vec<u8>> {
        let mut buf = Vec::new();
        let mut ser = V2Serializer::new();
        ser.serialize(&self.histogram, &mut buf)
            .map_err(|e| EngineError::Histogram(e.to_string()))?;
        Ok(buf)
    }
}

/// A per-(step_id, phase) latency delta since the last drain. HDR (not counts) —
/// merged by the controller via `Histogram::add` (like `GroupStat`). v1 only ever
/// records phase = "download" (response-body download time); the `phase` key leaves
/// room for DNS/TCP/TLS/total later with no schema change (spec §4.2).
#[derive(Debug)]
pub struct PhaseStat {
    pub step_id: String,
    pub phase: String,
    pub histogram: Histogram<u64>,
    pub count: u64,
}

impl PhaseStat {
    pub fn serialize_histogram(&self) -> Result<Vec<u8>> {
        let mut buf = Vec::new();
        let mut ser = V2Serializer::new();
        ser.serialize(&self.histogram, &mut buf)
            .map_err(|e| EngineError::Histogram(e.to_string()))?;
        Ok(buf)
    }
}

/// One 1-second bucket of metrics for one step.
#[derive(Debug)]
pub struct StepWindow {
    pub step_id: String,
    pub ts_second: i64,
    pub count: u64,
    pub error_count: u64,
    pub status_counts: HashMap<u16, u64>,
    pub histogram: Histogram<u64>,
    /// 실패한 요청(`is_error`)의 응답 시간만 모은 분포. 실패가 없으면 `None`.
    pub failed_histogram: Option<Histogram<u64>>,
    /// 보내기 시작부터 본문을 다 받거나 실패할 때까지의 응답 시간 분포(`histogram`과 같은
    /// 요청 집합). 본문이 끊긴 요청은 실패한 시각까지가 기록된다.
    pub body_histogram: Histogram<u64>,
    /// 실패한 요청의 본문까지 응답 시간 분포. 실패가 없으면 `None`.
    pub body_failed_histogram: Option<Histogram<u64>>,
    /// 실패 낱말별 건수. 항상 `Σ == error_count`(`error_count`를 올리는 길은 낱말을 함께 센다).
    /// 실패가 없는 창은 빈 맵(할당 없음).
    pub failure_kinds: HashMap<&'static str, u64>,
    /// 실패 응답 칸을 고른 스텝의 코드 번호·갈래 건수. 그 창의 첫 실패 때 만든다 —
    /// 실패 없는 창·칸 없는 스텝은 `None`(`failed_histogram`과 같은 규칙).
    pub failure_fields: Option<Box<WindowFields>>,
}

impl StepWindow {
    fn new(step_id: String, ts_second: i64) -> Self {
        // 1 microsecond to 60 seconds, 3 significant digits — covers all realistic web latencies.
        let h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds");
        Self {
            step_id,
            ts_second,
            count: 0,
            error_count: 0,
            status_counts: HashMap::new(),
            histogram: h.clone(),
            failed_histogram: None,
            body_histogram: h,
            body_failed_histogram: None,
            failure_kinds: HashMap::new(),
            failure_fields: None,
        }
    }

    /// `failure`가 `Some(낱말)`이면 실패한 요청 — `error_count`와 그 낱말 건수를 함께 올린다.
    pub fn record(
        &mut self,
        header_us: u64,
        body_us: u64,
        status: u16,
        failure: Option<&'static str>,
    ) {
        let v = header_us.clamp(1, 60_000_000);
        let b = body_us.clamp(1, 60_000_000);
        let _ = self.histogram.record(v);
        let _ = self.body_histogram.record(b);
        self.count += 1;
        if let Some(word) = failure {
            self.error_count += 1;
            *self.failure_kinds.entry(word).or_insert(0) += 1;
            let f = self.failed_histogram.get_or_insert_with(|| {
                Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds")
            });
            let _ = f.record(v);
            let bf = self.body_failed_histogram.get_or_insert_with(|| {
                Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds")
            });
            let _ = bf.record(b);
        }
        *self.status_counts.entry(status).or_insert(0) += 1;
    }

    /// 보내지 않은 요청: 건수·에러만 +1 (표본·status 없음).
    pub fn record_not_sent(&mut self) {
        self.count += 1;
        self.error_count += 1;
        *self
            .failure_kinds
            .entry(ErrorKind::BlankVar.as_str())
            .or_insert(0) += 1;
    }

    fn serialize_v2(h: &Histogram<u64>) -> Result<Vec<u8>> {
        let mut buf = Vec::new();
        V2Serializer::new()
            .serialize(h, &mut buf)
            .map_err(|e| EngineError::Histogram(e.to_string()))?;
        Ok(buf)
    }

    pub fn serialize_histogram(&self) -> Result<Vec<u8>> {
        Self::serialize_v2(&self.histogram)
    }

    /// 실패한 요청의 분포 V2 직렬화. 실패가 없으면 빈 벡터.
    pub fn serialize_failed_histogram(&self) -> Result<Vec<u8>> {
        self.failed_histogram
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), Self::serialize_v2)
    }

    /// 본문까지 응답 시간 분포 V2 직렬화.
    pub fn serialize_body_histogram(&self) -> Result<Vec<u8>> {
        Self::serialize_v2(&self.body_histogram)
    }

    /// 실패한 요청의 본문까지 분포 V2 직렬화. 실패가 없으면 빈 벡터.
    pub fn serialize_body_failed_histogram(&self) -> Result<Vec<u8>> {
        self.body_failed_histogram
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), Self::serialize_v2)
    }
}

/// Accumulator keyed by (step_id, ts_second). Flush returns and drains all windows
/// whose ts_second is strictly less than `up_to_second` so the most recent (live)
/// bucket keeps accumulating.
#[derive(Debug, Default)]
pub struct Aggregator {
    windows: HashMap<(String, i64), StepWindow>,
    loop_counts: HashMap<(String, u32), LoopCount>,
    loop_cap: u32,
    branch_counts: HashMap<(String, String), u64>,
    /// per-(step_id, kind) transport-send-failure count deltas (spec 2026-08-01 §3.3).
    error_kind_counts: HashMap<(String, ErrorKind), u64>,
    /// per-(loop_id, pass_bucket, outcome) 조건 반복 진입 종료 델타: (건수, 회차 합).
    loop_exit_counts: HashMap<(String, u32, LoopExitOutcome), (u64, u64)>,
    /// per-parallel-node accumulating page-load latency + sample count (A2-2);
    /// keyed by (step_id, branch) — branch = "" is the page (whole concurrent block),
    /// branch = <name> is one parallel branch's wall-clock (per-branch breakdown).
    group_hists: HashMap<(String, String), (Histogram<u64>, u64)>,
    /// per-(step_id, phase) accumulating latency-phase HDR + sample count (B7-C).
    phase_hists: HashMap<(String, String), (Histogram<u64>, u64)>,
    /// per-second active-VU gauge samples (curve only): ts_second -> (desired, actual).
    /// One entry per second; BTreeMap keeps drain order by ts_second.
    active_vu: BTreeMap<i64, (u32, u32)>,
    /// `record`가 돌려주는 값을 고르는 응답 시간 기준.
    basis: LatencyBasis,
    /// 초 창·활성 VU 표본의 시각 출처(run 하나가 한 시계).
    clock: RunClock,
    /// 실패 응답 칸 값 사전(스텝·슬롯마다 K개까지) + 아직 내보내지 않은 새 항목.
    failure_dicts: FieldDicts,
}

impl Aggregator {
    pub fn new(loop_breakdown_cap: u32) -> Self {
        Self::with_basis(
            loop_breakdown_cap,
            LatencyBasis::Header,
            RunClock::default(),
        )
    }

    pub fn with_basis(loop_breakdown_cap: u32, basis: LatencyBasis, clock: RunClock) -> Self {
        Self {
            basis,
            clock,
            windows: HashMap::new(),
            loop_counts: HashMap::new(),
            loop_cap: loop_breakdown_cap,
            branch_counts: HashMap::new(),
            error_kind_counts: HashMap::new(),
            loop_exit_counts: HashMap::new(),
            group_hists: HashMap::new(),
            phase_hists: HashMap::new(),
            active_vu: BTreeMap::new(),
            failure_dicts: FieldDicts::default(),
        }
    }

    /// 실패 응답 칸 상한(기본 [`FailureFieldLimits::DEFAULT`]).
    pub fn with_failure_field_limits(mut self, l: FailureFieldLimits) -> Self {
        self.failure_dicts.limits = l;
        self
    }

    pub fn record(
        &mut self,
        step_id: &str,
        header_us: u64,
        body_us: u64,
        status: u16,
        failure: Option<&'static str>,
        loop_index: Option<u32>,
    ) -> u64 {
        self.record_observed(
            step_id, header_us, body_us, status, failure, loop_index, None,
        )
    }

    /// [`Aggregator::record`] + 실패 응답 칸 관찰. `fields`는 실패한 요청(`failure.is_some()`)일 때만
    /// 센다 — 같은 창의 `error_count`와 함께 올려 창마다 칸 합이 `error_count`와 같다.
    #[allow(clippy::too_many_arguments)]
    pub fn record_observed(
        &mut self,
        step_id: &str,
        header_us: u64,
        body_us: u64,
        status: u16,
        failure: Option<&'static str>,
        loop_index: Option<u32>,
        fields: Option<FieldsObs<'_>>,
    ) -> u64 {
        let ts = self.clock.now_s();
        let key = (step_id.to_string(), ts);
        let w = self
            .windows
            .entry(key)
            .or_insert_with(|| StepWindow::new(step_id.to_string(), ts));
        w.record(header_us, body_us, status, failure);
        if failure.is_some() {
            if let Some(obs) = fields {
                let wf = w.failure_fields.get_or_insert_with(Default::default);
                self.failure_dicts.count(step_id, obs, wf);
            }
        }
        self.count_loop(step_id, loop_index, failure.is_some());
        self.basis.pick(header_us, body_us)
    }

    /// 보내지 않은 요청 1건(비워진 값 주소 차단): 현재 초 창에 count+1·error_count+1,
    /// loop_index가 있으면 `record`와 같은 규칙으로 loop_counts도 +1.
    /// 히스토그램·status_counts는 건드리지 않는다.
    pub fn record_not_sent(&mut self, step_id: &str, loop_index: Option<u32>) {
        self.record_not_sent_observed(step_id, loop_index, None);
    }

    /// [`Aggregator::record_not_sent`] + 실패 응답 칸 관찰(보내지 않음 = 본문 없음).
    pub fn record_not_sent_observed(
        &mut self,
        step_id: &str,
        loop_index: Option<u32>,
        fields: Option<FieldsObs<'_>>,
    ) {
        let ts = self.clock.now_s();
        let w = self
            .windows
            .entry((step_id.to_string(), ts))
            .or_insert_with(|| StepWindow::new(step_id.to_string(), ts));
        w.record_not_sent();
        if let Some(obs) = fields {
            let wf = w.failure_fields.get_or_insert_with(Default::default);
            self.failure_dicts.count(step_id, obs, wf);
        }
        self.count_loop(step_id, loop_index, true);
    }

    /// 사전에 새로 들어간 값을 전부 꺼낸다(마지막 flush).
    pub fn drain_failure_field_values(&mut self) -> Vec<FailureFieldValue> {
        self.failure_dicts.take_pending()
    }

    /// 주기 flush: 사전 항목은 끝난 창과 함께만 내보낸다. `windows`가 비면 빈 벡터를 돌려주고
    /// 쌓인 항목은 다음 flush로 남긴다 — 항목은 그것을 처음 쓰는 끝난 창과 같이 가므로, 500 ms 주기
    /// flusher가 끝난 창이 없는 틱마다 사전 항목만 든 메시지를 따로 내지 않게 된다(송신 가드의 사전 항목
    /// 조건은 방어용이다).
    pub fn take_values_with(&mut self, windows: &[StepWindow]) -> Vec<FailureFieldValue> {
        if windows.is_empty() {
            Vec::new()
        } else {
            self.drain_failure_field_values()
        }
    }

    fn count_loop(&mut self, step_id: &str, loop_index: Option<u32>, is_error: bool) {
        if self.loop_cap > 0 {
            if let Some(i) = loop_index {
                let bucket = if i < self.loop_cap { i } else { LOOP_OVERFLOW };
                let c = self
                    .loop_counts
                    .entry((step_id.to_string(), bucket))
                    .or_default();
                c.count += 1;
                if is_error {
                    c.error_count += 1;
                }
            }
        }
    }

    /// Take and reset the accumulated per-(step_id, loop_index) deltas.
    pub fn drain_loop_deltas(&mut self) -> Vec<LoopStat> {
        std::mem::take(&mut self.loop_counts)
            .into_iter()
            .map(|((step_id, loop_index), c)| LoopStat {
                step_id,
                loop_index,
                count: c.count,
                error_count: c.error_count,
            })
            .collect()
    }

    /// Record one branch decision for an `if` node. Unconditional (no cap): the branch
    /// set per `if` node is finite (then + #elif + else/none), unlike `loop_index`.
    pub fn record_branch(&mut self, step_id: &str, branch: &str) {
        *self
            .branch_counts
            .entry((step_id.to_string(), branch.to_string()))
            .or_default() += 1;
    }

    /// Take and reset the accumulated per-(if_id, branch) decision deltas.
    pub fn drain_branch_deltas(&mut self) -> Vec<BranchStat> {
        std::mem::take(&mut self.branch_counts)
            .into_iter()
            .map(|((step_id, branch), count)| BranchStat {
                step_id,
                branch,
                count,
            })
            .collect()
    }

    /// spec 2026-08-01 §3.3 — send-실패 kind 카운트(delta). branch_counts 동형.
    pub fn record_error_kind(&mut self, step_id: &str, kind: ErrorKind) {
        *self
            .error_kind_counts
            .entry((step_id.to_string(), kind))
            .or_default() += 1;
    }

    pub fn drain_error_kind_deltas(&mut self) -> Vec<ErrorKindStat> {
        std::mem::take(&mut self.error_kind_counts)
            .into_iter()
            .map(|((step_id, kind), count)| ErrorKindStat {
                step_id,
                kind,
                count,
            })
            .collect()
    }

    /// 조건 반복 진입 한 번의 종료를 센다. `passes` = 시작한 본문 회차 수.
    /// 0이면(본문 시작 전에 끊김) 아무것도 세지 않는다.
    pub fn record_loop_exit(&mut self, loop_id: &str, passes: u32, outcome: LoopExitOutcome) {
        if passes == 0 {
            return;
        }
        let bucket = passes.min(LOOP_EXIT_PASS_CAP + 1);
        let e = self
            .loop_exit_counts
            .entry((loop_id.to_string(), bucket, outcome))
            .or_default();
        e.0 += 1;
        e.1 += u64::from(passes);
    }

    pub fn drain_loop_exit_deltas(&mut self) -> Vec<LoopExitStat> {
        std::mem::take(&mut self.loop_exit_counts)
            .into_iter()
            .map(
                |((step_id, pass_bucket, outcome), (count, pass_sum))| LoopExitStat {
                    step_id,
                    pass_bucket,
                    outcome,
                    count,
                    pass_sum,
                },
            )
            .collect()
    }

    /// Record one parallel-node latency sample (µs). HDR-accumulating, unconditional
    /// (no cap). branch = "" → page (whole concurrent block); branch = <name> → that
    /// branch's wall-clock. One sample per (node, branch) per clean iteration.
    pub fn record_group(&mut self, step_id: &str, branch: &str, latency_us: u64) {
        let v = latency_us.clamp(1, 60_000_000);
        let e = self
            .group_hists
            .entry((step_id.to_string(), branch.to_string()))
            .or_insert_with(|| {
                (
                    Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds"),
                    0,
                )
            });
        let _ = e.0.record(v);
        e.1 += 1;
    }

    /// Take and reset the accumulated per-(parallel_step_id, branch) page-load histograms
    /// as deltas (the controller merges them via Histogram::add). Histograms returned live.
    pub fn drain_group_deltas(&mut self) -> Vec<GroupStat> {
        std::mem::take(&mut self.group_hists)
            .into_iter()
            .map(|((step_id, branch), (histogram, count))| GroupStat {
                step_id,
                branch,
                histogram,
                count,
            })
            .collect()
    }

    /// 조건 반복 본문 응답 한 건을 갈래 구간에 기록한다. 에러면 *_err 구간에도 한 번 더.
    pub fn record_loop_split(
        &mut self,
        step_id: &str,
        class: LoopSplitClass,
        latency_us: u64,
        is_error: bool,
    ) {
        self.record_phase(step_id, class.phase(), latency_us);
        if is_error {
            self.record_phase(step_id, class.err_phase(), latency_us);
        }
    }

    /// Record one latency-phase sample (µs) for (step_id, phase). HDR-accumulating,
    /// unconditional (no cap). The runner gates the download/wait/dns/connect calls
    /// on `measure_phases`; the loop-split classes (`record_loop_split`) are recorded
    /// regardless of that switch.
    pub fn record_phase(&mut self, step_id: &str, phase: &str, latency_us: u64) {
        let v = latency_us.clamp(1, 60_000_000);
        let e = self
            .phase_hists
            .entry((step_id.to_string(), phase.to_string()))
            .or_insert_with(|| {
                (
                    Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds"),
                    0,
                )
            });
        let _ = e.0.record(v);
        e.1 += 1;
    }

    /// Record the active-VU gauge for one wall-clock second (keep-last; the supervisor
    /// records each second once). `desired` = commanded curve count, `actual` = live VUs.
    pub fn record_active_vu(&mut self, ts_second: i64, desired: u32, actual: u32) {
        self.active_vu.insert(ts_second, (desired, actual));
    }

    /// Drain active-VU samples for seconds strictly before `up_to_second` (the current
    /// second). Mirrors `drain_completed` for StepWindows: the current second's keep-last
    /// entry stays in the map until the next second or final drain, ensuring each second
    /// appears exactly once across all periodic + final flush calls.
    pub fn drain_active_vu_completed(&mut self, up_to_second: i64) -> Vec<ActiveVuSample> {
        let keys: Vec<i64> = self
            .active_vu
            .keys()
            .filter(|ts| **ts < up_to_second)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|ts| {
                self.active_vu
                    .remove(&ts)
                    .map(|(desired, actual)| ActiveVuSample {
                        ts_second: ts,
                        desired,
                        actual,
                    })
            })
            .collect()
    }

    /// Take and reset ALL accumulated per-second active-VU samples (ascending ts_second).
    /// Use only at final flush (after the run ends) — periodic flushers call
    /// `drain_active_vu_completed` to avoid splitting a second across flush batches.
    pub fn drain_active_vu(&mut self) -> Vec<ActiveVuSample> {
        std::mem::take(&mut self.active_vu)
            .into_iter()
            .map(|(ts_second, (desired, actual))| ActiveVuSample {
                ts_second,
                desired,
                actual,
            })
            .collect()
    }

    /// Take and reset the accumulated per-(step_id, phase) histograms as deltas
    /// (the controller merges them via Histogram::add). Histograms returned live.
    pub fn drain_phase_deltas(&mut self) -> Vec<PhaseStat> {
        std::mem::take(&mut self.phase_hists)
            .into_iter()
            .map(|((step_id, phase), (histogram, count))| PhaseStat {
                step_id,
                phase,
                histogram,
                count,
            })
            .collect()
    }

    pub fn drain_completed(&mut self, up_to_second: i64) -> Vec<StepWindow> {
        let keys: Vec<_> = self
            .windows
            .keys()
            .filter(|(_, ts)| *ts < up_to_second)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|k| self.windows.remove(&k))
            .collect()
    }

    pub fn drain_all(&mut self) -> Vec<StepWindow> {
        std::mem::take(&mut self.windows).into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_records_both_bases_with_equal_counts() {
        let mut a = Aggregator::new(0);
        a.record("s", 10_000, 310_000, 200, None, None);
        a.record("s", 12_000, 12_500, 500, Some("http_status"), None);
        a.record("s", 11_000, 200_000, 0, Some("connect_refused"), None);
        a.record_not_sent("s", None);
        let ws = a.drain_all();
        assert_eq!(ws.iter().map(|w| w.count).sum::<u64>(), 4);
        assert_eq!(ws.iter().map(|w| w.histogram.len()).sum::<u64>(), 3);
        assert_eq!(ws.iter().map(|w| w.body_histogram.len()).sum::<u64>(), 3);
        let failed_len = |f: &Option<Histogram<u64>>| f.as_ref().map_or(0, |h| h.len());
        assert_eq!(
            ws.iter()
                .map(|w| failed_len(&w.failed_histogram))
                .sum::<u64>(),
            2
        );
        assert_eq!(
            ws.iter()
                .map(|w| failed_len(&w.body_failed_histogram))
                .sum::<u64>(),
            2
        );
        assert!(ws.iter().map(|w| w.body_histogram.max()).max().unwrap() >= 309_000);
        assert!(ws.iter().map(|w| w.histogram.max()).max().unwrap() < 13_000);
    }

    #[test]
    fn window_counts_failure_words() {
        let mut a = Aggregator::new(0);
        a.record("s", 1_000, 1_000, 200, None, None);
        a.record("s", 1_000, 1_000, 500, Some("http_status"), None);
        a.record("s", 1_000, 1_000, 200, Some("body_check"), None);
        a.record_not_sent("s", None);
        let ws = a.drain_all();
        // 초 경계를 넘으면 창이 둘일 수 있다 — 전 창을 합쳐 본다.
        let mut kinds: HashMap<&'static str, u64> = HashMap::new();
        for w in &ws {
            for (k, v) in &w.failure_kinds {
                *kinds.entry(k).or_insert(0) += v;
            }
        }
        assert_eq!(ws.iter().map(|w| w.error_count).sum::<u64>(), 3);
        let want: HashMap<&'static str, u64> =
            [("http_status", 1), ("body_check", 1), ("blank_var", 1)].into();
        assert_eq!(kinds, want);
    }

    #[test]
    fn window_without_failures_has_empty_kinds() {
        let mut a = Aggregator::new(0);
        a.record("s", 1_000, 1_000, 200, None, None);
        let ws = a.drain_all();
        assert!(!ws.is_empty());
        assert!(ws.iter().all(|w| w.failure_kinds.is_empty()));
    }

    #[test]
    fn body_failed_histogram_absent_without_failures() {
        let mut a = Aggregator::new(0);
        a.record("s", 10_000, 20_000, 200, None, None);
        let ws = a.drain_all();
        assert!(!ws.is_empty());
        for w in &ws {
            assert!(w.body_failed_histogram.is_none());
            assert!(w.serialize_body_failed_histogram().unwrap().is_empty());
            assert!(!w.serialize_body_histogram().unwrap().is_empty());
        }
    }

    #[test]
    fn four_serializers_round_trip_counts() {
        use hdrhistogram::serialization::Deserializer;
        let mut w = StepWindow::new("s".into(), 1);
        w.record(1_000, 5_000, 200, None);
        w.record(2_000, 6_000, 500, Some("http_status"));
        w.record(3_000, 7_000, 500, Some("http_status"));
        let len = |b: Vec<u8>| -> u64 {
            Deserializer::new()
                .deserialize::<u64, _>(&mut b.as_slice())
                .unwrap()
                .len()
        };
        assert_eq!(len(w.serialize_histogram().unwrap()), 3);
        assert_eq!(len(w.serialize_failed_histogram().unwrap()), 2);
        assert_eq!(len(w.serialize_body_histogram().unwrap()), 3);
        assert_eq!(len(w.serialize_body_failed_histogram().unwrap()), 2);
    }

    #[test]
    fn record_returns_value_of_the_basis() {
        let mut h = Aggregator::with_basis(0, LatencyBasis::Header, RunClock::default());
        let mut b = Aggregator::with_basis(0, LatencyBasis::Body, RunClock::default());
        assert_eq!(h.record("s", 10, 99, 200, None, None), 10);
        assert_eq!(b.record("s", 10, 99, 200, None, None), 99);
    }

    #[test]
    fn failed_histogram_absent_when_no_errors() {
        let mut w = StepWindow::new("s".into(), 1);
        w.record(1_000, 1_000, 200, None);
        w.record(2_000, 2_000, 200, None);
        assert!(w.failed_histogram.is_none());
        assert_eq!(w.serialize_failed_histogram().unwrap(), Vec::<u8>::new());
        assert_eq!(w.histogram.len(), 2);
    }

    #[test]
    fn failed_histogram_holds_only_error_samples() {
        let mut w = StepWindow::new("s".into(), 1);
        w.record(40_000, 40_000, 200, None);
        w.record(2_000, 2_000, 500, Some("http_status"));
        w.record(90_000_000, 90_000_000, 0, Some("connect_refused")); // 60초로 잘린다
        w.record_not_sent(); // 표본 없음
        let f = w.failed_histogram.as_ref().expect("first error creates it");
        assert_eq!(f.len(), 2);
        assert_eq!(w.histogram.len(), 3); // 전체 분포는 지금과 같다
        assert_eq!(w.error_count, 3); // 보내지 않음 포함
        assert!(f.max() >= 59_998_208); // 같은 값(자른 값)이 들어간다
        assert!(!w.serialize_failed_histogram().unwrap().is_empty());
    }

    #[test]
    fn records_and_serializes() {
        let mut a = Aggregator::new(256);
        a.record("step1", 1_000, 1_000, 200, None, None);
        a.record("step1", 2_000, 2_000, 200, None, None);
        a.record("step1", 50_000, 50_000, 500, Some("http_status"), None);
        let mut all = a.drain_all();
        assert_eq!(all.len(), 1);
        let w = all.pop().unwrap();
        assert_eq!(w.step_id, "step1");
        assert_eq!(w.count, 3);
        assert_eq!(w.error_count, 1);
        assert_eq!(w.status_counts.get(&200), Some(&2));
        assert_eq!(w.status_counts.get(&500), Some(&1));
        let bytes = w.serialize_histogram().expect("serializes");
        assert!(!bytes.is_empty(), "histogram bytes should be non-empty");
    }

    #[test]
    fn drain_completed_keeps_current_second() {
        let mut a = Aggregator::new(256);
        // Manually insert two windows at different seconds to be deterministic.
        let mut old = StepWindow::new("s".into(), 1_000);
        old.record(500, 500, 200, None);
        let mut new_w = StepWindow::new("s".into(), 1_001);
        new_w.record(500, 500, 200, None);
        a.windows.insert(("s".into(), 1_000), old);
        a.windows.insert(("s".into(), 1_001), new_w);

        let drained = a.drain_completed(1_001);
        assert_eq!(drained.len(), 1, "only ts<1001 should drain");
        assert_eq!(drained[0].ts_second, 1_000);
        assert!(a.windows.contains_key(&("s".into(), 1_001)));
    }

    #[test]
    fn not_sent_counts_without_sample_or_status() {
        let mut a = Aggregator::new(8);
        a.record_not_sent("s", None);
        a.record_not_sent("s", None);
        let ws = a.drain_all();
        // 1초 경계를 넘나들 수 있어 창 합계로 단언한다.
        assert_eq!(ws.iter().map(|w| w.count).sum::<u64>(), 2);
        assert_eq!(ws.iter().map(|w| w.error_count).sum::<u64>(), 2);
        assert!(ws.iter().all(|w| w.status_counts.is_empty()));
        assert!(ws.iter().all(|w| w.histogram.is_empty()));
    }

    #[test]
    fn not_sent_updates_loop_counts() {
        let mut a = Aggregator::new(8);
        a.record_not_sent("s", Some(3));
        let d = a.drain_loop_deltas();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].step_id.as_str(), d[0].loop_index), ("s", 3));
        assert_eq!((d[0].count, d[0].error_count), (1, 1));
    }

    #[test]
    fn not_sent_loop_counts_respect_cap_overflow() {
        let mut a = Aggregator::new(4);
        a.record_not_sent("s", Some(99));
        let d = a.drain_loop_deltas();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].loop_index, u32::MAX);
    }

    #[test]
    fn not_sent_mixed_with_real() {
        let mut a = Aggregator::new(8);
        a.record("s", 5_000, 5_000, 200, None, None);
        a.record_not_sent("s", None);
        let ws = a.drain_all();
        assert_eq!(ws.iter().map(|w| w.count).sum::<u64>(), 2);
        let s200: u64 = ws
            .iter()
            .map(|w| w.status_counts.get(&200).copied().unwrap_or(0))
            .sum();
        assert_eq!(s200, 1);
        assert!(ws.iter().all(|w| w.status_counts.len() <= 1));
        assert_eq!(ws.iter().map(|w| w.histogram.len()).sum::<u64>(), 1);
    }

    #[test]
    fn loop_counts_by_index_within_cap() {
        let mut a = Aggregator::new(256);
        a.record("s", 1_000, 1_000, 200, None, Some(0));
        a.record("s", 1_000, 1_000, 200, None, Some(0));
        a.record("s", 1_000, 1_000, 500, Some("http_status"), Some(1));
        let deltas = a.drain_loop_deltas();
        let mut m: std::collections::HashMap<(String, u32), (u64, u64)> = Default::default();
        for d in deltas {
            m.insert((d.step_id, d.loop_index), (d.count, d.error_count));
        }
        assert_eq!(m.get(&("s".to_string(), 0)), Some(&(2, 0)));
        assert_eq!(m.get(&("s".to_string(), 1)), Some(&(1, 1)));
    }

    #[test]
    fn loop_index_at_or_above_cap_folds_into_overflow_sentinel() {
        let mut a = Aggregator::new(4);
        a.record("s", 1_000, 1_000, 200, None, Some(4)); // == cap -> overflow
        a.record("s", 1_000, 1_000, 200, None, Some(99)); // > cap  -> overflow
        a.record("s", 1_000, 1_000, 200, None, Some(3)); // < cap  -> own bucket
        let deltas = a.drain_loop_deltas();
        let by: std::collections::HashMap<u32, u64> = deltas
            .into_iter()
            .map(|d| (d.loop_index, d.count))
            .collect();
        assert_eq!(by.get(&3), Some(&1));
        assert_eq!(by.get(&u32::MAX), Some(&2), "overflow bucket = u32::MAX");
    }

    #[test]
    fn cap_zero_disables_breakdown() {
        let mut a = Aggregator::new(0);
        a.record("s", 1_000, 1_000, 200, None, Some(0));
        a.record("s", 1_000, 1_000, 200, None, Some(5));
        assert!(
            a.drain_loop_deltas().is_empty(),
            "cap=0 records no loop stats"
        );
    }

    #[test]
    fn none_loop_index_records_no_breakdown() {
        let mut a = Aggregator::new(256);
        a.record("s", 1_000, 1_000, 200, None, None);
        assert!(a.drain_loop_deltas().is_empty());
    }

    #[test]
    fn drain_loop_deltas_resets_between_drains() {
        let mut a = Aggregator::new(256);
        a.record("s", 1_000, 1_000, 200, None, Some(0));
        assert_eq!(a.drain_loop_deltas().len(), 1);
        assert!(
            a.drain_loop_deltas().is_empty(),
            "second drain empty (delta reset)"
        );
    }

    #[test]
    fn branch_counts_accumulate_per_if_and_branch() {
        // cap is irrelevant to branch counting — pass 0 to prove independence.
        let mut a = Aggregator::new(0);
        a.record_branch("if1", "then");
        a.record_branch("if1", "then");
        a.record_branch("if1", "elif_0");
        a.record_branch("if2", "none");
        let m: std::collections::HashMap<(String, String), u64> = a
            .drain_branch_deltas()
            .into_iter()
            .map(|b| ((b.step_id, b.branch), b.count))
            .collect();
        assert_eq!(m.get(&("if1".into(), "then".into())), Some(&2));
        assert_eq!(m.get(&("if1".into(), "elif_0".into())), Some(&1));
        assert_eq!(m.get(&("if2".into(), "none".into())), Some(&1));
    }

    #[test]
    fn drain_branch_deltas_resets_between_drains() {
        let mut a = Aggregator::new(0);
        a.record_branch("if1", "then");
        assert_eq!(a.drain_branch_deltas().len(), 1);
        assert!(
            a.drain_branch_deltas().is_empty(),
            "second drain empty (delta reset)"
        );
    }

    #[test]
    fn records_and_drains_error_kinds() {
        use crate::error_kind::ErrorKind;
        let mut a = Aggregator::new(0);
        a.record_error_kind("s1", ErrorKind::ConnectRefused);
        a.record_error_kind("s1", ErrorKind::ConnectRefused);
        a.record_error_kind("s2", ErrorKind::Timeout);
        let mut v = a.drain_error_kind_deltas();
        v.sort_by(|a, b| (&a.step_id, a.kind).cmp(&(&b.step_id, b.kind)));
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].step_id.as_str(), v[0].kind, v[0].count),
            ("s1", ErrorKind::ConnectRefused, 2)
        );
        assert_eq!(
            (v[1].step_id.as_str(), v[1].kind, v[1].count),
            ("s2", ErrorKind::Timeout, 1)
        );
        assert!(a.drain_error_kind_deltas().is_empty(), "drain resets");
    }

    #[test]
    fn loop_exit_buckets_cap_at_21_and_keep_real_pass_sum() {
        let mut a = Aggregator::new(0); // loop_breakdown_cap과 무관함을 0으로 보인다
        a.record_loop_exit("l1", 20, LoopExitOutcome::Completed);
        a.record_loop_exit("l1", 21, LoopExitOutcome::Completed);
        a.record_loop_exit("l1", 500, LoopExitOutcome::Completed);
        a.record_loop_exit("l1", 3, LoopExitOutcome::Exhausted);
        a.record_loop_exit("l1", 3, LoopExitOutcome::Exhausted);
        a.record_loop_exit("l1", 2, LoopExitOutcome::Truncated);
        a.record_loop_exit("l1", 0, LoopExitOutcome::Truncated); // 본문 시작 전 — 기록 없음
        let mut v: Vec<_> = a
            .drain_loop_exit_deltas()
            .into_iter()
            .map(|s| {
                (
                    s.step_id,
                    s.pass_bucket,
                    s.outcome.as_wire(),
                    s.count,
                    s.pass_sum,
                )
            })
            .collect();
        v.sort();
        assert_eq!(
            v,
            vec![
                ("l1".to_string(), 2, 2, 1, 2),
                ("l1".to_string(), 3, 1, 2, 6),
                ("l1".to_string(), 20, 0, 1, 20),
                ("l1".to_string(), 21, 0, 2, 521),
            ]
        );
        assert!(a.drain_loop_exit_deltas().is_empty(), "drain resets");
    }

    #[test]
    fn record_group_accumulates_and_drains_as_delta() {
        let mut a = Aggregator::new(0); // cap irrelevant to group latency
        a.record_group("p1", "", 100_000); // page 100 ms
        a.record_group("p1", "", 300_000); // page 300 ms
        a.record_group("p1", "a", 100_000); // branch a
        a.record_group("p2", "", 50_000); // page
        let mut by: std::collections::HashMap<(String, String), (u64, u64)> = Default::default();
        for g in a.drain_group_deltas() {
            by.insert(
                (g.step_id.clone(), g.branch.clone()),
                (g.count, g.histogram.max()),
            );
        }
        assert_eq!(
            by.get(&("p1".into(), "".into())).map(|x| x.0),
            Some(2),
            "p1 page 2 samples"
        );
        assert_eq!(
            by.get(&("p1".into(), "a".into())).map(|x| x.0),
            Some(1),
            "p1 branch a 1 sample"
        );
        assert_eq!(
            by.get(&("p2".into(), "".into())).map(|x| x.0),
            Some(1),
            "p2 page 1 sample"
        );
        assert!(
            by[&("p1".into(), "".into())].1 >= 290_000,
            "p1 page max ~= 300ms"
        );
        assert!(
            a.drain_group_deltas().is_empty(),
            "drain resets group hists"
        );
    }

    #[test]
    fn group_stat_serializes_histogram() {
        let mut a = Aggregator::new(0);
        a.record_group("p1", "", 12_345);
        let g = a.drain_group_deltas().pop().expect("one group stat");
        let bytes = g.serialize_histogram().expect("serializes");
        assert!(!bytes.is_empty(), "group histogram bytes non-empty");
        let back = crate::percentiles::decode_hdr(&bytes)
            .expect("decodes")
            .expect("non-empty");
        assert_eq!(back.len(), 1);
        assert!(back.equivalent(back.max(), 12_345));
    }

    #[test]
    fn loop_split_records_class_and_error_phases() {
        let mut a = Aggregator::new(0);
        a.record_loop_split("s1", LoopSplitClass::Ended, 180_000, false);
        a.record_loop_split("s1", LoopSplitClass::Continued, 12_000, false);
        a.record_loop_split("s1", LoopSplitClass::Continued, 13_000, true);
        a.record_loop_split("s1", LoopSplitClass::Cut, 14_000, true);
        let got: std::collections::BTreeMap<String, u64> = a
            .drain_phase_deltas()
            .into_iter()
            .map(|p| {
                assert_eq!(p.step_id, "s1");
                assert_eq!(p.histogram.len(), p.count);
                (p.phase, p.count)
            })
            .collect();
        let want: std::collections::BTreeMap<String, u64> = [
            ("loop_final", 1),
            ("loop_retry", 2),
            ("loop_retry_err", 1),
            ("loop_cut", 1),
            ("loop_cut_err", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(got, want);
        assert_eq!(LOOP_SPLIT_PASS_SAMPLE_CAP, 1024);
        assert_eq!(LoopSplitClass::Ended.err_phase(), "loop_final_err");
    }

    #[test]
    fn record_phase_accumulates_and_drains_as_delta() {
        let mut a = Aggregator::new(0); // cap irrelevant to phase latency
        a.record_phase("s1", "download", 100_000); // 100 ms
        a.record_phase("s1", "download", 300_000); // 300 ms
        a.record_phase("s2", "download", 50_000);
        let mut by: std::collections::HashMap<(String, String), (u64, u64)> = Default::default();
        for p in a.drain_phase_deltas() {
            by.insert(
                (p.step_id.clone(), p.phase.clone()),
                (p.count, p.histogram.max()),
            );
        }
        assert_eq!(
            by.get(&("s1".into(), "download".into())).map(|x| x.0),
            Some(2)
        );
        assert_eq!(
            by.get(&("s2".into(), "download".into())).map(|x| x.0),
            Some(1)
        );
        assert!(by[&("s1".into(), "download".into())].1 >= 290_000);
        assert!(
            a.drain_phase_deltas().is_empty(),
            "drain resets phase hists"
        );
    }

    #[test]
    fn phase_stat_serializes_histogram() {
        let mut a = Aggregator::new(0);
        a.record_phase("s1", "download", 12_345);
        let p = a.drain_phase_deltas().pop().expect("one phase stat");
        let bytes = p.serialize_histogram().expect("serializes");
        let back = crate::percentiles::decode_hdr(&bytes)
            .expect("decodes")
            .expect("non-empty");
        assert_eq!(back.len(), 1);
        assert!(back.equivalent(back.max(), 12_345));
    }

    #[test]
    fn active_vu_record_and_drain_orders_and_resets() {
        let mut agg = Aggregator::new(256);
        agg.record_active_vu(100, 3, 2);
        agg.record_active_vu(101, 5, 5);
        agg.record_active_vu(100, 4, 4); // same second overwrites (keep-last)
        let mut out = agg.drain_active_vu();
        out.sort_by_key(|s| s.ts_second);
        assert_eq!(
            out,
            vec![
                ActiveVuSample {
                    ts_second: 100,
                    desired: 4,
                    actual: 4
                },
                ActiveVuSample {
                    ts_second: 101,
                    desired: 5,
                    actual: 5
                },
            ]
        );
        // drain resets
        assert!(agg.drain_active_vu().is_empty());
    }

    #[test]
    fn drain_active_vu_completed_keeps_current_second() {
        let mut agg = Aggregator::new(256);
        agg.record_active_vu(100, 3, 2);
        agg.record_active_vu(101, 5, 4);
        agg.record_active_vu(102, 6, 6);

        // drain only seconds strictly before 102; current second stays
        let mut out = agg.drain_active_vu_completed(102);
        out.sort_by_key(|s| s.ts_second);
        assert_eq!(
            out,
            vec![
                ActiveVuSample {
                    ts_second: 100,
                    desired: 3,
                    actual: 2
                },
                ActiveVuSample {
                    ts_second: 101,
                    desired: 5,
                    actual: 4
                },
            ]
        );

        // current second (102) remained; full drain returns it
        let rest = agg.drain_active_vu();
        assert_eq!(
            rest,
            vec![ActiveVuSample {
                ts_second: 102,
                desired: 6,
                actual: 6
            }]
        );
    }

    mod failure_fields {
        use super::*;
        use crate::failure_fields::{CodeObs, FieldText, MsgObs, MsgRef, Slot};

        fn t(text: &str) -> FieldText<'_> {
            FieldText {
                text,
                truncated: false,
            }
        }

        fn code(text: &str) -> FieldsObs<'_> {
            FieldsObs {
                code: CodeObs::Value(t(text)),
                message: MsgObs::NotChosen,
            }
        }

        fn code_msg<'a>(c: &'a str, m: Option<&'a str>) -> FieldsObs<'a> {
            FieldsObs {
                code: CodeObs::Value(t(c)),
                message: match m {
                    Some(m) => MsgObs::Value(t(m)),
                    None => MsgObs::NoMessage,
                },
            }
        }

        fn branch(c: CodeObs<'static>) -> FieldsObs<'static> {
            FieldsObs {
                code: c,
                message: MsgObs::NotChosen,
            }
        }

        fn fail(a: &mut Aggregator, step: &str, obs: FieldsObs<'_>) {
            a.record_observed(
                step,
                1_000,
                1_000,
                500,
                Some("http_status"),
                None,
                Some(obs),
            );
        }

        fn limits(k: u32) -> Aggregator {
            Aggregator::new(0).with_failure_field_limits(FailureFieldLimits {
                max_values: k,
                max_chars: 200,
            })
        }

        /// 그 스텝의 창 전부를 꺼낸다(실시계 초 경계를 넘으면 둘 이상 — 합쳐 보거나 개수를 확인할 것).
        fn step_windows(a: &mut Aggregator, step: &str) -> Vec<StepWindow> {
            a.drain_all()
                .into_iter()
                .filter(|w| w.step_id == step)
                .collect()
        }

        fn sum(f: &WindowFields) -> u64 {
            f.codes.values().map(|c| c.count).sum::<u64>()
                + f.no_body
                + f.not_json
                + f.missing
                + f.not_scalar
                + f.other
        }

        #[test]
        fn limits_default_is_100_200() {
            assert_eq!(
                FailureFieldLimits::default(),
                FailureFieldLimits {
                    max_values: 100,
                    max_chars: 200
                }
            );
            assert_eq!(FailureFieldLimits::DEFAULT, FailureFieldLimits::default());
            // Aggregator::default()도 같은 상한 — 0이면 첫 값부터 「그 밖의 값」이 된다.
            let mut a = Aggregator::default();
            fail(&mut a, "s", code("E1"));
            assert_eq!(a.drain_failure_field_values().len(), 1);
        }

        #[test]
        fn values_wait_for_completed_window() {
            let mut a = Aggregator::new(0);
            fail(&mut a, "s", code("E1"));
            let none = a.drain_completed(i64::MIN);
            assert!(none.is_empty());
            assert!(a.take_values_with(&none).is_empty());
            let done = a.drain_completed(i64::MAX);
            assert!(!done.is_empty());
            let v = a.take_values_with(&done);
            assert_eq!(v.len(), 1);
            assert_eq!(
                (v[0].step_id.as_str(), v[0].slot, v[0].id),
                ("s", Slot::Code, 0)
            );
            assert_eq!(&*v[0].text, "E1");
            assert!(a.drain_failure_field_values().is_empty());
        }

        #[test]
        fn window_fields_sum_to_error_count() {
            let mut a = limits(3);
            fail(&mut a, "s", code("a"));
            fail(&mut a, "s", code("b"));
            fail(&mut a, "s", code("b"));
            fail(&mut a, "s", code("b"));
            fail(&mut a, "s", branch(CodeObs::NoBody));
            fail(&mut a, "s", branch(CodeObs::NotJson));
            fail(&mut a, "s", branch(CodeObs::Missing));
            fail(&mut a, "s", branch(CodeObs::NotScalar));
            fail(&mut a, "s", code("c"));
            fail(&mut a, "s", code("d")); // 사전 참 → 그 밖의 값
            a.record_not_sent_observed("s", None, Some(crate::failure_fields::not_sent_obs()));
            a.record("s", 1_000, 1_000, 200, None, None); // 성공
            // 칸 없는 스텝의 실패.
            a.record("plain", 1_000, 1_000, 500, Some("http_status"), None);
            let ws = a.drain_all();
            let mut total_err = 0;
            let mut total_fields = 0;
            let (mut no_body, mut other, mut codes, mut unparsed) = (0, 0, 0, [0u64; 3]);
            for w in &ws {
                if w.step_id == "plain" {
                    assert!(w.failure_fields.is_none());
                    continue;
                }
                total_err += w.error_count;
                if let Some(f) = &w.failure_fields {
                    assert_eq!(sum(f), w.error_count);
                    total_fields += sum(f);
                    no_body += f.no_body;
                    other += f.other;
                    codes += f.codes.values().map(|c| c.count).sum::<u64>();
                    for (u, n) in unparsed
                        .iter_mut()
                        .zip([f.not_json, f.missing, f.not_scalar])
                    {
                        *u += n;
                    }
                }
            }
            assert_eq!(total_err, 11);
            assert_eq!(total_fields, 11);
            assert_eq!((no_body, other, codes, unparsed), (2, 1, 5, [1, 1, 1]));
        }

        #[test]
        fn success_creates_no_window_fields() {
            let mut a = Aggregator::new(0);
            a.record_observed("s", 1_000, 1_000, 200, None, None, Some(code("E1")));
            let ws = a.drain_all();
            assert!(!ws.is_empty());
            assert!(ws.iter().all(|w| w.failure_fields.is_none()));
            assert!(a.drain_failure_field_values().is_empty());
        }

        #[test]
        fn dictionary_first_come_bounded() {
            let mut a = limits(2);
            for v in ["a", "b", "c", "a"] {
                fail(&mut a, "s", code(v));
            }
            let mut counts: BTreeMap<u32, u64> = BTreeMap::new();
            let mut other = 0;
            for w in step_windows(&mut a, "s") {
                let f = w.failure_fields.unwrap();
                other += f.other;
                for (id, c) in &f.codes {
                    *counts.entry(*id).or_default() += c.count;
                }
            }
            assert_eq!(other, 1);
            assert_eq!(counts, BTreeMap::from([(0, 2), (1, 1)]));
            let v = a.drain_failure_field_values();
            let got: Vec<(u32, &str)> = v.iter().map(|x| (x.id, &*x.text)).collect();
            assert_eq!(got, [(0, "a"), (1, "b")]);
            assert!(a.drain_failure_field_values().is_empty());
            // 같은 값 a는 다시 사전에 들지 않는다.
            fail(&mut a, "s", code("a"));
            assert!(a.drain_failure_field_values().is_empty());
            // 스텝마다 따로.
            fail(&mut a, "t", code("c"));
            assert_eq!(a.drain_failure_field_values().len(), 1);
        }

        #[test]
        fn truncated_and_exact_are_distinct() {
            let mut a = Aggregator::new(0);
            fail(
                &mut a,
                "s",
                FieldsObs {
                    code: CodeObs::Value(FieldText {
                        text: "abc",
                        truncated: false,
                    }),
                    message: MsgObs::NotChosen,
                },
            );
            fail(
                &mut a,
                "s",
                FieldsObs {
                    code: CodeObs::Value(FieldText {
                        text: "abc",
                        truncated: true,
                    }),
                    message: MsgObs::NotChosen,
                },
            );
            let v = a.drain_failure_field_values();
            let got: Vec<(u32, &str, bool)> =
                v.iter().map(|x| (x.id, &*x.text, x.truncated)).collect();
            assert_eq!(got, [(0, "abc", false), (1, "abc", true)]);
        }

        /// 같은 코드 두 번(메시지 `m1`, `m2`; `None` = 메시지 없음)을 한 창에 기록하고 그 칸을 본다.
        /// 실시계 초 경계가 둘을 갈라 놓으면 다시 기록한다(사전은 그대로라 결과가 같다).
        fn pair(
            a: &mut Aggregator,
            step: &str,
            m1: Option<&str>,
            m2: Option<&str>,
        ) -> (Option<MsgRef>, bool, u64) {
            loop {
                fail(a, step, code_msg("E", m1));
                fail(a, step, code_msg("E", m2));
                let ws = step_windows(a, step);
                if ws.len() == 1 {
                    let f = ws.into_iter().next().unwrap().failure_fields.unwrap();
                    let c = &f.codes[&0];
                    return (c.first_message, c.varies, c.count);
                }
            }
        }

        #[test]
        fn message_first_and_varies() {
            let mut a = Aggregator::new(0);
            let x = Some("x");
            assert_eq!(pair(&mut a, "s", x, x), (Some(MsgRef::Id(0)), false, 2));
            assert_eq!(
                pair(&mut a, "s", x, Some("y")),
                (Some(MsgRef::Id(0)), true, 2)
            );
            assert_eq!(pair(&mut a, "s", x, None), (Some(MsgRef::Id(0)), true, 2));
            assert_eq!(
                pair(&mut a, "s", None, None),
                (Some(MsgRef::NoMessage), false, 2)
            );
            assert_eq!(
                pair(&mut a, "s", None, x),
                (Some(MsgRef::NoMessage), true, 2)
            );
            // 메시지 칸을 고르지 않은 스텝.
            loop {
                fail(&mut a, "n", code("E"));
                fail(&mut a, "n", code("E"));
                let ws = step_windows(&mut a, "n");
                if ws.len() == 1 {
                    let f = ws.into_iter().next().unwrap().failure_fields.unwrap();
                    let c = &f.codes[&0];
                    assert_eq!((c.first_message, c.varies, c.count), (None, false, 2));
                    break;
                }
            }
        }

        #[test]
        fn unrecorded_message_compared_by_text_in_window() {
            let mut a = limits(1);
            fail(&mut a, "s", code_msg("E", Some("x")));
            a.drain_all();
            let (x, y, z) = (Some("x"), Some("y"), Some("z"));
            let u = Some(MsgRef::Unrecorded);
            // 메시지 사전 = {x}. 새 창에서 y,y → 기록 못 함·같음.
            assert_eq!(pair(&mut a, "s", y, y), (u, false, 2));
            // y,z → 다름(글자 비교).
            assert_eq!(pair(&mut a, "s", y, z), (u, true, 2));
            // 기록 못 함 ↔ 사전 번호·메시지 없음은 늘 다름.
            assert_eq!(pair(&mut a, "s", y, x), (u, true, 2));
            assert_eq!(pair(&mut a, "s", x, y), (Some(MsgRef::Id(0)), true, 2));
            assert_eq!(pair(&mut a, "s", y, None), (u, true, 2));
            assert_eq!(
                pair(&mut a, "s", None, y),
                (Some(MsgRef::NoMessage), true, 2)
            );
            // 처음 기록 못 한 글자는 창이 비워지면 버린다 — 다음 창의 z,z는 같음.
            assert_eq!(pair(&mut a, "s", z, z), (u, false, 2));
            // 사전 키 = (잘린 글자, 잘림 여부): 정확히 "abc"와 잘려서 "abc"는 다른 메시지다.
            let msg = |truncated: bool| FieldsObs {
                code: CodeObs::Value(t("E")),
                message: MsgObs::Value(FieldText {
                    text: "abc",
                    truncated,
                }),
            };
            for (first, second, varies) in [
                (false, true, true),
                (true, false, true),
                (true, true, false),
            ] {
                loop {
                    fail(&mut a, "s", msg(first));
                    fail(&mut a, "s", msg(second));
                    let ws = step_windows(&mut a, "s");
                    if ws.len() == 1 {
                        let f = ws.into_iter().next().unwrap().failure_fields.unwrap();
                        let c = &f.codes[&0];
                        assert_eq!(
                            (c.first_message, c.varies, c.count),
                            (u, varies, 2),
                            "잘림 {first} → {second}"
                        );
                        break;
                    }
                }
            }
        }

        #[test]
        fn unrecorded_text_not_in_drained_values() {
            let mut a = limits(1);
            fail(&mut a, "s", code_msg("E", Some("x")));
            fail(&mut a, "s", code_msg("E", Some("SECRET-unrecorded")));
            let v = a.drain_failure_field_values();
            assert_eq!(v.len(), 2);
            assert!(v.iter().all(|x| &*x.text != "SECRET-unrecorded"));
            let ws = a.drain_all();
            assert!(ws.iter().all(|w| !format!("{w:?}").contains("SECRET")));
        }

        #[test]
        fn debug_hides_values() {
            let secret = "SECRET-4471";
            let mut a = limits(1);
            fail(&mut a, "s", code_msg(secret, Some(secret)));
            fail(&mut a, "s", code_msg(secret, Some("SECRET-other")));
            let dbg = format!("{a:?}");
            assert!(!dbg.contains("SECRET"), "{dbg}");
            let v = a.drain_failure_field_values();
            let dbg = format!("{v:?}");
            assert!(!dbg.contains("SECRET"), "{dbg}");
            let ws = a.drain_all();
            let dbg = format!("{ws:?}");
            assert!(!dbg.contains("SECRET"), "{dbg}");
        }
    }
}
