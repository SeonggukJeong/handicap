import type { Report, Run, ScenarioTrace } from "../../api/schemas";
import {
  findMix,
  isConditionalLoop,
  loopPassesForEstimate,
  type Step,
  type ThinkTime,
} from "../../scenario/model";
import { formatDurationKo } from "../../i18n/duration";
import { ko } from "../../i18n/ko";
import { fixedTarget } from "./loadModel";

/** RunDialog 닫힌 루프 사이징 헬퍼의 순수 계산. React 의존 없음 — 단위 테스트 대상.
 *  Little's Law: closed-loop에서 목표 RPS를 내려면 VU ≈ 목표RPS ÷ (VU당 RPS). */

export type ThroughputSource =
  | { kind: "prior"; priorVus: number; priorRps: number }
  | { kind: "measured"; reqPerIter: number; iterMs: number }
  | { kind: "estimate"; reqPerIter: number; iterMs: number };

export type SizingResult = {
  recommendedVus: number;
  rpsPerVu: number;
  basis: ThroughputSource["kind"];
};

/** 목표 도착률(초당 반복) 유효 범위 = loadModelErrors의 targetRps와 동일(정수 1..=1_000_000). */
export function targetRpsValid(targetRps: number): boolean {
  return Number.isInteger(targetRps) && targetRps >= 1 && targetRps <= 1_000_000;
}

function rpsPerVuOf(src: ThroughputSource): number {
  if (src.kind === "prior") return src.priorRps / src.priorVus;
  return src.reqPerIter / (src.iterMs / 1000);
}

/** 목표 RPS + 처리량 출처 → 권장 VU(하한). 계산 불가(목표 무효/처리량 0·NaN·Inf)면 null. */
export function recommendVus(targetRps: number, src: ThroughputSource): SizingResult | null {
  if (!targetRpsValid(targetRps)) return null;
  const rpsPerVu = rpsPerVuOf(src);
  if (!Number.isFinite(rpsPerVu) || rpsPerVu <= 0) return null;
  const recommendedVus = Math.max(1, Math.ceil(targetRps / rpsPerVu));
  return { recommendedVus, rpsPerVu, basis: src.kind };
}

/** 가장 최근 종료(completed)된 균등-VU(closed+fixed) run.
 *  open-loop·VU곡선은 profile.vus==0이라(loadModel.ts:54 build, api/runs.rs:215 validate)
 *  vus>0 한 조건이 둘 다 제외해 단일-VU 권장에 적합한 앵커만 남긴다. 없으면 null. */
export function pickLatestClosedRun(runs: Run[]): Run | null {
  let best: Run | null = null;
  for (const r of runs) {
    if (r.status !== "completed") continue;
    if (r.profile.vus <= 0) continue;
    if (best === null || r.created_at > best.created_at) best = r;
  }
  return best;
}

const SIZE_PRESET_MULTIPLIERS = [0.5, 1, 2] as const;

/** "빠른 입력" 크기 칩 3개. anchor 있으면 그 VU·duration의 0.5×/1×/2×(최소 1 클램프,
 *  반올림)로 계산 — 계산된 (vus,durationSeconds) 쌍이 배수 순서상 이전 항목과 완전히
 *  같으면 그 칩은 건너뛴다(예: anchor.vus=1이면 0.5×/1× 모두 1로 collapse). anchor
 *  없으면 ko.ts 고정 3개(spread 복사 — `ko`가 `as const`라 원본은 readonly tuple,
 *  그대로 반환하면 mutable 반환타입과 안 맞아 tsc -b가 거부한다). */
export function sizePresetsFor(
  anchor: { vus: number; durationSeconds: number } | null,
): { label: string; vus: number; durationSeconds: number }[] {
  if (anchor === null) return [...ko.loadModel.sizePresets];
  const seen = new Set<string>();
  const presets: { label: string; vus: number; durationSeconds: number }[] = [];
  for (const m of SIZE_PRESET_MULTIPLIERS) {
    const vus = Math.max(1, Math.round(anchor.vus * m));
    const durationSeconds = Math.max(1, Math.round(anchor.durationSeconds * m));
    const key = `${vus}:${durationSeconds}`;
    if (seen.has(key)) continue;
    seen.add(key);
    presets.push({
      label: `${vus}명 · ${formatDurationKo(durationSeconds)}`,
      vus,
      durationSeconds,
    });
  }
  return presets;
}

/** 열린 루프 슬롯(max_in_flight) 사이징의 순수 계산. Little's Law: 동시 슬롯 ≈ 도착률 × **반복 1회
 *  점유시간**. post-hoc `load_gen_saturated` 인사이트의 `recommended = ceil(target_eff × M ÷
 *  achieved_arrival_rate)`(M=max_in_flight)와 같은 Little's law — 사후는 실측(hold = M ÷ achieved),
 *  사전(이 함수)은 `iterationHoldMs` 추정. 컨트롤러: crates/controller/src/insights.rs. */

/** 리포트에서 `iterationHoldMs`에 넣는 스텝별 응답 시간. 요청을 하나도 보내지 않은 스텝도 리포트에는
 *  0ms로 오므로 뺀다 — 기록이 없는 스텝으로 센다. */
export function recordedStepTimes(
  steps: ReadonlyArray<Pick<Report["steps"][number], "step_id" | "p50_ms" | "count" | "not_sent">>,
): Map<string, number> {
  return new Map(
    steps.filter((s) => s.count > (s.not_sent ?? 0)).map((s) => [s.step_id, s.p50_ms]),
  );
}

/** 반복 1회 점유시간(ms) 추정 — iterationTimeUpperBoundSeconds(openLoopChecks.ts:27) 구조 미러.
 *  용도가 다르다: 그쪽은 상한(스텝 timeout·think max, inert_slots 경고용), 이쪽은 추정
 *  (관측 p50 ?? fallback + think 평균 (min+max)/2, 슬롯 권장용). http leaf 0개면 0(호출부 skip).
 *  ADR-0046 R7. */
export function iterationHoldMs(
  steps: ReadonlyArray<Step>,
  perStepP50: ReadonlyMap<string, number>,
  fallbackMs: number,
  /** 시나리오 기본 think time — 스텝이 자기 think_time을 안 가지면 이걸 쓴다.
   *  parallel 분기 재귀엔 **넘기지 않는다**(엔진 R4 규칙 미러). */
  defaultThink?: ThinkTime,
  /** think time을 평균·최댓값·0 중 무엇으로 셀지. */
  think: ThinkCount = "mean",
): number {
  const hold = (list: ReadonlyArray<Step>, tt = defaultThink, count = think) =>
    iterationHoldMs(list, perStepP50, fallbackMs, tt, count);
  let total = 0;
  for (const s of steps) {
    if (s.type === "http") {
      const lat = perStepP50.get(s.id) ?? fallbackMs;
      total += lat + thinkMs(s.think_time ?? defaultThink, think);
    } else if (s.type === "loop") {
      // think time을 끈 실행에서도 keep_think인 조건 반복 안에서는 그대로 쉰다.
      const kept = isConditionalLoop(s) && s.keep_think !== false;
      total +=
        loopPassesForEstimate(s, "lower") *
        hold(s.do, defaultThink, think === "none" && kept ? "max" : think);
    } else if (s.type === "parallel") {
      // 시나리오 기본값은 분기 서브트리에 적용되지 않는다(엔진 runner/trace의 Parallel arm이
      // 분기 재귀에 None을 넘김 — spec R4). 분기 스텝의 명시 think_time은 위 http arm이 반영.
      let mx = 0;
      for (const b of s.branches) {
        mx = Math.max(mx, iterationHoldMs(b.steps, perStepP50, fallbackMs, undefined, think));
      }
      total += mx;
    } else if (s.type === "mix") {
      // 반복 한 번은 흐름 하나만 지난다 → 가장 긴 흐름.
      total += Math.max(...s.flows.map((f) => hold(f.steps)));
    } else {
      // if — 단일 분기만 실행 → max 분기 (iterationTimeUpperBoundSeconds와 동일 정책)
      const branches = [s.then, ...s.elif.map((e) => e.then), s.else];
      total += Math.max(...branches.map((b) => hold(b)));
    }
  }
  return total;
}

type ThinkCount = "mean" | "max" | "none";

function thinkMs(tt: ThinkTime | undefined, count: ThinkCount): number {
  if (tt === undefined || count === "none") return 0;
  return count === "max" ? tt.max_ms : (tt.min_ms + tt.max_ms) / 2;
}

/** 흐름마다 한 번 도는 스텝 목록(앞 스텝 → 흐름 → 뒤 스텝). 흐름 나누기가 없으면 하나. */
export function flowPasses(steps: ReadonlyArray<Step>): Step[][] {
  const mix = findMix(steps);
  if (mix === null) return [[...steps]];
  return mix.flows.map((f) => steps.flatMap((s) => (s === mix ? f.steps : [s])));
}

export type RequestRange = { min: number; max: number };

/** 반복 1회가 발사하는 HTTP 요청 수 범위 — iterationHoldMs(위)와 동형 재귀지만 집계 축이 다르다:
 *  시간은 parallel=분기 max(동시 실행)지만 **요청 수는 parallel=분기 합**(전 분기 모두 실행).
 *  mix는 흐름 하나만 → 흐름들의 최소–최대.
 *  if는 정확히 한 분기만 실행 → [분기별 min의 최소, 분기별 max의 최대](else 부재=빈 배열=0건).
 *  loop = repeat ×. http leaf 0개면 {min:0,max:0} → 호출부 skip(환산 힌트 미표시).
 *  ADR-0046 슬라이스 ② — "≈ 초당 요청 N건" 환산의 반복당 요청 수. */
export function iterationRequestRange(steps: ReadonlyArray<Step>): RequestRange {
  let min = 0;
  let max = 0;
  for (const s of steps) {
    if (s.type === "http") {
      min += 1;
      max += 1;
    } else if (s.type === "loop") {
      const r = iterationRequestRange(s.do);
      min += loopPassesForEstimate(s, "lower") * r.min;
      max += loopPassesForEstimate(s, "upper") * r.max;
    } else if (s.type === "parallel") {
      for (const b of s.branches) {
        const r = iterationRequestRange(b.steps);
        min += r.min;
        max += r.max;
      }
    } else if (s.type === "mix") {
      // 반복 한 번은 흐름 하나만 지난다.
      const ranges = s.flows.map((f) => iterationRequestRange(f.steps));
      min += Math.min(...ranges.map((r) => r.min));
      max += Math.max(...ranges.map((r) => r.max));
    } else {
      // if — 단일 분기 실행: then / elif[].then / else 전체에서 min/max
      const branches = [s.then, ...s.elif.map((e) => e.then), s.else];
      let bmin = Infinity;
      let bmax = 0;
      for (const b of branches) {
        const r = iterationRequestRange(b);
        bmin = Math.min(bmin, r.min);
        bmax = Math.max(bmax, r.max);
      }
      min += bmin;
      max += bmax;
    }
  }
  return { min, max };
}

/** 어느 스텝부터 목록 끝까지 가장 적게 나가는 요청 수를, 그 목록 뒤에 남은 수 `rest`의 함수
 *  `min(through + rest, cut)`로 적은 것. `cut`은 조건 반복에서 반복이 끝나 뒤를 보내지 않는 길 중
 *  가장 적은 수(그런 길이 없으면 Infinity). */
type MinTail = { through: number; cut: number };

function minTail(steps: ReadonlyArray<Step>): MinTail {
  let through = 0;
  let cut = Infinity;
  const append = (next: MinTail) => {
    cut = Math.min(cut, through + next.cut);
    through += next.through;
  };
  for (const s of steps) {
    if (s.type === "http") {
      append({ through: 1, cut: Infinity });
    } else if (s.type === "loop") {
      const body = minTail(s.do);
      // 조건 반복은 최대 횟수까지 풀리지 않으면 그 자리에서 반복이 끝난다(엔진 `ended_by_loop`)
      // → 첫 회차까지만 보낸다고 센다.
      if (isConditionalLoop(s)) {
        append({ through: Infinity, cut: Math.min(body.through, body.cut) });
      } else {
        append({ through: loopPassesForEstimate(s, "lower") * body.through, cut: body.cut });
      }
    } else if (s.type === "if") {
      const tails = [s.then, ...s.elif.map((e) => e.then), s.else].map(minTail);
      append({
        through: Math.min(...tails.map((t) => t.through)),
        cut: Math.min(...tails.map((t) => t.cut)),
      });
    } else if (s.type === "parallel") {
      for (const b of s.branches) append(minTail(b.steps));
    }
  }
  return { through, cut };
}

function hasConditionalLoop(steps: ReadonlyArray<Step>): boolean {
  return steps.some((s) => {
    if (s.type === "loop") return isConditionalLoop(s) || hasConditionalLoop(s.do);
    if (s.type === "if")
      return [s.then, ...s.elif.map((e) => e.then), s.else].some(hasConditionalLoop);
    return false;
  });
}

/** 미리 실행 1회가 본 스텝에서 보내는 요청 수(준비 제외). 흐름마다 앞 스텝 → 흐름 → 뒤 스텝을 한
 *  번씩 돈다. `min`은 흐름마다 가장 적게 나가는 수의 합이고, `exact`는 조건에 따라 달라지지 않아
 *  `min`이 곧 보내는 수일 때 참이다. 요청이 실패하는 경우는 따지지 않는다. */
export function testRunRequestRange(steps: ReadonlyArray<Step>): { min: number; exact: boolean } {
  let min = 0;
  let exact = true;
  for (const pass of flowPasses(steps)) {
    const tail = minTail(pass);
    min += Math.min(tail.through, tail.cut);
    const range = iterationRequestRange(pass);
    if (hasConditionalLoop(pass) || range.min !== range.max) exact = false;
  }
  return { min, exact };
}

/** test-run trace에서 반복 1회 측정값 — 준비 구간(행·시간)은 뺀다. 잘렸거나 준비가 실패한
 *  trace는 측정이 아니므로 null. 흐름 나누기의 미리 실행은 흐름마다 한 번씩이고 반복은 한 흐름만
 *  돌므로 `requests`·`holdMs`는 흐름 평균, `maxHoldMs`는 가장 긴 흐름이다(`flows` = 흐름 수,
 *  흐름 나누기가 없으면 0). */
export function measuredIteration(
  trace: ScenarioTrace,
): { requests: number; holdMs: number; maxHoldMs: number; flows: number } | null {
  if (trace.truncated || trace.setup_failed) return null;
  const requests = trace.steps.filter((s) => s.section !== "setup" && s.response !== null).length;
  const flows = trace.flows ?? [];
  if (flows.length === 0) {
    const holdMs = Math.max(0, trace.total_ms - (trace.setup_ms ?? 0));
    return { requests, holdMs, maxHoldMs: holdMs, flows: 0 };
  }
  return {
    requests: requests / flows.length,
    holdMs: flows.reduce((sum, f) => sum + f.total_ms, 0) / flows.length,
    maxHoldMs: Math.max(...flows.map((f) => f.total_ms)),
    flows: flows.length,
  };
}

export type SlotSizingResult = { recommendedSlots: number };

/** 목표 도착률 + 반복 1회 점유시간(ms, `iterationHoldMs`/실측/수동입력) → 권장 max_in_flight(하한).
 *  구현식은 무변경(`ceil(target × ms/1000)`) — 2번째 인자의 *의미*만 "요청당 지연"에서 "반복
 *  점유시간"으로 바뀐다(ADR-0046 R6). 계산 불가(목표 무효 / 점유시간 0·음수·NaN·Inf)면 null. */
export function recommendSlots(targetRps: number, holdMs: number): SlotSizingResult | null {
  if (!targetRpsValid(targetRps)) return null;
  if (!Number.isFinite(holdMs) || holdMs <= 0) return null;
  // ceil(target * (hold/1000)), 최소 1 — insights.rs 사후 recommended와 같은 Little's law.
  const recommendedSlots = Math.max(1, Math.ceil(targetRps * (holdMs / 1000)));
  return { recommendedSlots };
}

/** 요청별 목표 run의 권장 슬롯(하한). `starts[시점][흐름]` = 초당 시작 횟수, `holdMs[흐름]` = 한 번의
 *  시간. 시점마다 「시작 횟수 × 한 번의 시간」을 흐름끼리 더해 가장 큰 시점을 쓴다. 부하기마다 몫을
 *  올림하므로 부하기 수만큼 더한다. 셀 수 없으면 null. */
export function recommendMixSlots(
  starts: number[][],
  holdMs: number[],
  workers: number,
): { slots: number; point: number } | null {
  if (starts.length === 0) return null;
  const loads = starts.map((point) =>
    point.reduce((sum, perSecond, flow) => sum + (perSecond * holdMs[flow]) / 1000, 0),
  );
  const most = Math.max(...loads);
  if (!Number.isFinite(most)) return null;
  const count = Number.isInteger(workers) && workers >= 1 ? workers : 1;
  // 1e-6 = 더하면서 생긴 계산 끝자리. 그것 때문에 하나 더 올리지 않는다.
  return { slots: Math.ceil(most - 1e-6) + count, point: loads.indexOf(most) };
}

/** 가장 최근 종료(completed)된 도착률 run — 고정(`fixedTarget(profile) != null`)·곡선·계단(stages)·
 *  요청별 목표(request_mix). max_in_flight는 판별자로 쓰지 않는다(closed+fixed가 stray
 *  max_in_flight를 달 수 있음 — spec §5.1). closed+fixed(vus>0)·VU곡선(vu_stages)은 제외.
 *  없으면 null. */
export function pickLatestOpenRun(runs: Run[]): Run | null {
  let best: Run | null = null;
  for (const r of runs) {
    if (r.status !== "completed") continue;
    const p = r.profile;
    const isOpen =
      fixedTarget(p) != null || (p.stages != null && p.stages.length > 0) || p.request_mix != null;
    if (!isOpen) continue;
    if (best === null || r.created_at > best.created_at) best = r;
  }
  return best;
}

/** 워커 앵커용: 가장 최근 종료된 '고정 rate' open-loop run(`fixedTarget(profile) != null` —
 *  `target_rps` 또는 `steady.target`)만.
 *  곡선 prior는 달성 도착률 산출에 stages 적분이 필요해 제외(ADR-0046 §7 연기). */
export function pickLatestFixedOpenRun(runs: Run[]): Run | null {
  let best: Run | null = null;
  for (const r of runs) {
    if (r.status !== "completed") continue;
    if (fixedTarget(r.profile) == null) continue;
    if (best === null || r.created_at > best.created_at) best = r;
  }
  return best;
}

/** open+curve(stages)에서 권장 슬롯 기준이 되는 '최고 단계 목표'(peak).
 *  max_in_flight는 run 전체 단일값이라 도착률이 가장 높은 단계 기준으로 사이징해야
 *  어느 단계에서도 drop이 없다. 사후 load_gen_saturated의 곡선 유효목표 도출
 *  (controller report.rs:616-621 `stages.iter().map(|st| st.target).max()`)과 동일 수식.
 *  stages는 문자열 드래프트라 유효 정수(targetRpsValid, 1..=1_000_000)만 후보; 없으면 null. */
export function peakStageTarget(stages: { target: string }[]): number | null {
  let peak: number | null = null;
  for (const s of stages) {
    const n = Number(s.target);
    if (!targetRpsValid(n)) continue;
    if (peak === null || n > peak) peak = n;
  }
  return peak;
}

/** Proportionally scale a VU curve so its peak == achievable (capacity clamp).
 * Each stage.target *= achievable/peak, rounded; the largest stage is floored at
 * >=1 so the curve never collapses to all-zero (engine rejects no-positive-stage).
 * Strings in/out (RunDialog stage rows are string-draft). */
export function scaleVuStages(
  stages: { target: string; duration_seconds: string }[],
  achievable: number,
  peak: number,
): { target: string; duration_seconds: string }[] {
  const factor = peak > 0 ? achievable / peak : 0;
  return stages.map((s) => {
    const t = Number(s.target);
    const scaled = Number.isFinite(t) ? Math.round(t * factor) : 0;
    // peak stage floor: the stage equal to peak must stay >=1.
    const floored = t === peak ? Math.max(scaled, 1) : scaled;
    return { target: String(floored), duration_seconds: s.duration_seconds };
  });
}

/** 열린 루프 워커 수(worker_count) create-time 사이징의 순수 계산. (ADR-0038 멀티워커 fan-out,
 *  ADR-0046 R10 단위 통일) 워커당 도착률 천장은 워커를 포화시켰을 때만 관측되므로, prior 고정
 *  rate open-loop run의 **달성 도착률**(관측 요청-peak 아님 — 구 request-peak 혼용 제거)/워커수로
 *  외삽한다. `pickLatestFixedOpenRun`로 곡선 prior는 앵커에서 제외(§7 연기). */

export type WorkerSizingResult = { recommendedWorkers: number };

/** report.windows(초별 (ts,step) count 행 — A3b 워커 머지 후)에서 초별 throughput(요청/초) 천장.
 *  초별 Σcount의 최대. ADR-0046(R10)으로 워커 앵커가 달성 도착률 기반이 되며 소비처가 없어졌지만
 *  표시용 관측 peak 후보로 유지(슬라이스 ① 결정 — 삭제 아님).
 *  insights.rs load_gen_saturated arm의 by_sec와 동형(라인 고정 참조는 두지 않는다 — drift). */
export function peakThroughput(windows: { ts_second: number; count: number }[]): number {
  const bySec = new Map<number, number>();
  for (const w of windows) {
    bySec.set(w.ts_second, (bySec.get(w.ts_second) ?? 0) + w.count);
  }
  let peak = 0;
  for (const v of bySec.values()) if (v > peak) peak = v;
  return peak;
}

/** 목표 도착률(반복/초) + prior run **달성 도착률**·워커수 → 권장 worker_count(하한). (ADR-0046 R10
 *  — 2번째 인자 의미 교체: 구 관측 요청-peak → 달성 도착률, 단위 혼용 제거)
 *  N = max(1, ceil(target × prior_wc / achieved)). 각 워커에 prior가 증명한 속도(achieved/wc)
 *  이하만 요구하므로 엔진 drop 측면 항상 안전(포화면 tight, 비포화면 보수적 상한). m>wc 발사
 *  가드는 사후 전용(현재 wc 대비 증설 제안)이라 create-time엔 없다 — 복원 금지.
 *  무효(목표 무효 / achieved<=0·NaN·Inf / wc<1·비정수)면 null. */
export function recommendWorkers(
  target: number,
  priorAchievedPerSec: number,
  priorWorkerCount: number,
): WorkerSizingResult | null {
  if (!targetRpsValid(target)) return null;
  if (!Number.isFinite(priorAchievedPerSec) || priorAchievedPerSec <= 0) return null;
  if (!Number.isInteger(priorWorkerCount) || priorWorkerCount < 1) return null;
  const recommendedWorkers = Math.max(
    1,
    Math.ceil((target * priorWorkerCount) / priorAchievedPerSec),
  );
  return { recommendedWorkers };
}
