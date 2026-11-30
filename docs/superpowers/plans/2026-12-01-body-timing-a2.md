# 응답 시간 기준 — 조각 A2(화면) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** QA가 실행 창·스케줄 폼에서 run마다 응답 시간 기준(「본문 다 받을 때까지」·「헤더까지」)을 고르고, 설정 화면에서 새 run의 기본값을 바꾸고, 리포트에서 그 run의 기준 이름과 스텝별 두 값(막대)을 본다. 기준을 모르는 지금 화면이 새 run의 리포트를 열지 못하는 문제(roadmap §B109 (3))도 여기서 닫는다.

**Architecture:** 서버는 조각 A1에서 끝났다(`profile.latency_basis`, 리포트 `latency_basis` 블록). 화면 쪽은 ① Zod 스키마가 새 칸을 받고 버리지 않게 하고 ② 「설정 기본값」(서버가 읽지 않는 정수 설정 하나, C2)을 실행 창·스케줄 폼이 읽어 늘 기준을 적어 보내며 ③ 리포트에 표지 줄과 접힌 막대 절을 더한다. 새 run의 값은 「사용자가 고르기 전까지 설정 기본값을 따른다」(설정을 늦게 읽어도 맞는 값), 저장된 것(run·프리셋·스케줄)은 「적힌 값, 없으면 헤더까지」(C2).

**Tech Stack:** TypeScript/React(Vite·Zod 3·React Query 5·vitest/RTL), Rust 컨트롤러 설정 등록부 한 줄(Task 1).

**Spec:** `docs/superpowers/specs/2026-11-30-body-timing-design.md` §5 「조각 A2」 — R12, R16, R17, R18, R19, R21, R21-1, US1–US4(US4의 비교 안내는 plan B). 목업(시각 기준): `docs/superpowers/mockups/2026-11-30-body-timing.html` ①「안 가」·②·③. 대응표는 맨 끝.

REVIEW-GATE: APPROVED

## Global Constraints

- **목업이 시각 기준이다**(working-rules §4). 아래 「목업 값 표」의 클래스·크기·색을 그대로 쓴다. 「참고용」이 아니다. 화면을 처음 그리는 task(3·4·5·6)는 끝에 목업 대조 step이 있다.
- **글은 모두 `ko.ts`를 거친다**(aria-label 포함). 낱말: 「응답 시간 기준」·「헤더까지」·「본문 다 받을 때까지」(좁은 자리 「본문까지」). 「집계 기준」(유지/전체 구간)과 섞지 않는다. 글자는 아래 「공용 글 표」 그대로(byte-exact).
- **새 선택 절은 기본 접힘**(실행 창·스케줄 폼의 기준 절, 리포트 막대 절).
- **Zod**: 서버가 `skip_serializing_if`로 빼는 칸은 `.optional()`, 늘 싣되 `null`일 수 있는 칸은 `.nullable()`(아래 F2·F3). `ProfileSchema.latency_basis`에 `.default()` 금지(spec R16 — 칸을 빠뜨리면 Zod가 키를 버리고, 기본값을 채우면 옛 run이 「헤더까지」가 아닌 값으로 다시 실행된다).
- **기준 값 규칙**(C2): 저장된 설정(run·프리셋·스케줄)에 기준이 없으면 「헤더까지」. 새 실행·새 스케줄은 설정 기본값, 설정을 아직 못 읽었거나 실패하면 「본문까지」(`FALLBACK_LATENCY_BASIS`, 등록부 기본값 1과 같은 값 — Task 1·2 테스트가 둘을 묶는다). 실행 창·스케줄 폼·「즉시 재실행」은 늘 `latency_basis`를 적어 보낸다.
- **tdd-guard**: 모든 task의 첫 편집은 테스트 파일이다(`__tests__/` 또는 `crates/controller/tests/`). 회귀 테스트는 「되돌려 확인」(고친 줄을 일부러 되돌려 RED → 원복 GREEN)을 하고 보고에 적는다.
- **게이트**: 커밋 전 `cd /Users/sgj/develop/handicap/.claude/worktrees/body-timing/ui && pnpm lint && pnpm test && pnpm build`(마지막 `pnpm build` = `tsc -b && vite build`가 최종 게이트). Task 1은 cargo 게이트도 탄다(커밋 수 분). 커밋은 task마다 하나, 단일 FOREGROUND(600000ms), `| tail` 금지, `--no-verify` 금지, 뒤에 `git log -1 --oneline`.
- **기존 테스트의 연쇄**: 실행 창·스케줄 폼이 `/api/settings`를 새로 읽고 기준을 늘 싣게 되므로, 기존 테스트가 (a) 모든 URL에 같은 응답을 주는 fetch 목 → 설정 읽기 실패 → 「본문까지」, (b) 기준 없는 prefill → 「헤더까지」 ≠ 기본값 → 자세히 보기·적용 요약 +1 로 바뀐다. 고칠 때 **테스트의 뜻을 지킨다**: 「기본값과 같은 prefill」을 뜻한 픽스처는 `latency_basis: "body"`를 더하고(기대값을 바꾸지 않는다), 정확한 payload 골든은 기준 칸을 더한다. 고친 테스트를 이름으로 보고에 나열한다. fetch 호출 수를 세는 테스트는 URL 필터로 고친다(새 fetch를 빼지 않는다).
- 결함을 변호하는 주석 금지(working-rules §7). 줄번호는 이 문서의 숫자를 믿지 말고 각 task의 `grep -n`으로 다시 확정한다.

## 확인한 사실 (명령과 함께 — 디스패치 전 다시 돌린다)

| # | 사실 | 명령 |
|---|---|---|
| F1 | UI에 `latency_basis`가 한 곳도 없다 | `grep -rn 'latency_basis' ui/src \| wc -l` → 0 |
| F2 | 리포트 블록: `selected`는 늘, `steps`는 `skip_serializing_if`(없으면 키 없음), 스텝의 `header`·`body`는 plain `Option`(`null`). 통계 칸 = `LatencyStats` 아홉 칸(`min_us`·`mean_us`·`max_us`·`stdev_us`·`p50_us`·`p90_us`·`p95_us`·`p99_us`·`capped`, 늘 직렬화) + `count`(`BasisStats`가 `#[serde(flatten)]`). roadmap §B109 (3)의 「통계 일곱 + count」는 부정확하다 — 이 plan은 실제 모양(아홉 + `count`)을 쓴다 | `sed -n 55,78p crates/controller/src/latency_basis.rs`, `grep -n 'pub struct LatencyStats' -A11 crates/controller/src/latency_stats.rs`, `grep -n 'contains_key("steps")' crates/controller/tests/latency_basis_report_test.rs` |
| F3 | `ReportJson.latency_basis`는 `skip_serializing_if` → 옛 run은 키 없음. `Profile.latency_basis`도 `skip_serializing_if` | `grep -n 'latency_basis' crates/controller/src/report.rs crates/controller/src/store/runs.rs` → `report.rs:81-82`, `runs.rs:214-215` |
| F4 | `ReportSchema`는 `.strict()`라 새 키를 거부한다. `ProfileSchema`는 `z.object` 그대로(`.passthrough` 없음)라 모르는 키를 버린다 | `grep -n '^export const ReportSchema' -A37 ui/src/api/schemas.ts`(끝 `.strict()`), `grep -c 'passthrough' ui/src/api/schemas.ts` → 0 |
| F5 | `ProfileSchema`를 쓰는 곳: `RunSchema.profile`(465)·`ScheduleSchema.profile`(421)·`PresetSchema.profile`(`presets.ts:20`)·`normalizeProfile`(`runPrefill.ts:33`)·인쇄 셋(`buildPrintDoc.ts:150`·`conditions.ts:70`·`compare/runModel.ts:41`)·비교 화면(`ScenarioComparePage.tsx:200`). 나머지 매치는 import·타입 별칭·주석 | `grep -rn 'ProfileSchema' ui/src --include='*.ts' --include='*.tsx' \| grep -v __tests__ \| grep -v 'export const ProfileSchema'` |
| F6 | 스케줄 켜기/끄기(`toggleEnabled`)는 받은 `full.profile`을 그대로 PUT한다 → A1이 서버에 기준을 들인 뒤로, A2 스키마 수정 전에는 본문까지 스케줄을 껐다 켜면 기준이 조용히 빠진다(A1의 결과 — A1 전에는 빠질 칸이 없었다) | `grep -n 'const toggleEnabled\|profile: full.profile' ui/src/pages/SchedulesPage.tsx` → 126·136 |
| F7 | 실행 창을 거치지 않고 run을 만드는 단추 둘: `ScenarioRunsPage.tsx` 「즉시 재실행」(글 515, `profile: normalised` 505), `RunDetailPage.tsx` 「동일 설정 즉시 재실행」(글 239, `normalizeProfile(r.profile)` 229). 「다시 실행」이라고 적힌 단추(`ScenarioRunsPage.tsx:497`, `RunDetailPage.tsx:245`)는 실행 창을 연다(prefill). **spec F8·R16의 「「다시 실행」 단추 둘」은 「즉시 재실행」·「동일 설정 즉시 재실행」으로 정정할 글이다**(마무리 때 spec에 정정 사유 한 줄) | `grep -n '즉시 재실행\|다시 실행' ui/src/pages/ScenarioRunsPage.tsx ui/src/pages/RunDetailPage.tsx`, `grep -n 'profile: normalised,\|const normalised' ui/src/pages/ScenarioRunsPage.tsx`, `grep -n 'profile: normalizeProfile(r.profile)' ui/src/pages/RunDetailPage.tsx`, `grep -rn 'useCreateRun()\|createRun(' ui/src \| grep -v __tests__` |
| F8 | 실행 창: `opensDetailed`(225)는 mount(264)와 `loadPreset`(318, 398)에서만 쓴다. 간단 보기의 「적용 요약」 = `appliedDetail(detailedAppliedCount)`(480, 1268). 측정 Section `index={4}`(972) | `grep -n 'function opensDetailed\|opensDetailed(\|async function loadPreset\|const detailedAppliedCount\|appliedDetail(detailedAppliedCount)\|index={4}' ui/src/components/run/RunDialog.tsx` |
| F9 | 실행 창·스케줄 폼은 `profileForm.buildProfile`(284, 입력 타입 262)을 함께 쓴다. 스케줄 폼 `init`(95)·「진단/고급」 절(497)·`buildProfile`(285) | `grep -n 'export type ProfileFormInput\|export function buildProfile' ui/src/components/run/profileForm.ts`, `grep -n 'const init = \|title="진단/고급 (선택)"\|function buildProfile' ui/src/components/run/ScheduleForm.tsx` |
| F10 | 설정 등록부는 정수만(`min`·`max`·`default`), `Group`은 `Limits`·`TestRun`·`Scheduler`(snake_case). UI `SettingSchema.group`은 그 셋의 `z.enum`이고 `.strict()`. `Setting` 타입을 쓰는 파일은 둘이고 어느 쪽도 `.group`을 읽지 않는다(`SettingsPage.tsx`의 `group: "limits"`는 화면 전용 읽기전용 행의 리터럴) | `grep -n 'pub enum Group' -A4 crates/controller/src/settings.rs`, `grep -n 'group' ui/src/api/settings.ts`, `grep -rlw 'Setting' ui/src --include='*.ts' --include='*.tsx' \| grep -v __tests__` → `settings.ts`·`SettingsPage.tsx`, `grep -n '\.group\b' ui/src/api/settings.ts ui/src/pages/SettingsPage.tsx \| wc -l` → 0 |
| F11 | 설정 화면은 가변 행을 모두 숫자 칸으로 그린다(`const mutable = settings?.filter((s) => s.mutable)` 150) | `grep -n 'const mutable = ' ui/src/pages/SettingsPage.tsx` |
| F12 | 리포트의 스텝 이름은 `ReportView`의 `stepMeta`(`m?.name ?? s.step_id`, method, `resolveForDisplay`한 url)다. 서버의 `report.steps`와 `latency_basis.steps`는 둘 다 `step_id` 순(`BTreeMap`) | `grep -n 'const stepMeta' -A14 ui/src/components/report/ReportView.tsx`, `grep -n 'm?.name ?? s.step_id' ui/src/components/report/StepStatsTable.tsx`, `grep -n 'let mut per_step' crates/controller/src/report.rs`, `grep -n 'type StepAcc' crates/controller/src/latency_basis.rs` |
| F13 | 리포트 순서: `SampleBar`(195) → … → `StepPhaseBreakdown`(408) → `report.setup && SetupSection`(418) | `grep -n '<SampleBar\|<StepPhaseBreakdown\|{report.setup && (' ui/src/components/report/ReportView.tsx` |
| F14 | 「응답 시간 기준」이 이미 다른 뜻(판정의 응답 시간 한계)으로 쓰인 ko.ts 글 5곳: 2302·2304(비교 판정 규칙 안내), 3115·3759·3761(인쇄 속도 구간). A2는 이 글을 바꾸지 않는다(맨 끝 「plan B로 넘김」). `ui/src/monitor/reasons.ts:12` 「응답 시간 기준 스텝 없음」은 화면 글이 아니라 서버 상수 `REASON_LATENCY_STEP_MISSING`(`crates/controller/src/monitor/check.rs:31`)의 거울이다 | `grep -rn '응답 시간 기준' ui/src --include='*.ts' --include='*.tsx' \| grep -v __tests__`, `grep -n 'REASON_LATENCY_STEP_MISSING' crates/controller/src/monitor/check.rs` |
| F15 | 실행 창 테스트의 POST payload 정확 골든은 하나다(`DEFAULT_SIMPLE_PROFILE`, 모든 URL에 run JSON을 돌려주는 목) | `grep -rn 'profile).toEqual' ui/src`, `grep -n 'DEFAULT_SIMPLE_PROFILE' ui/src/components/run/__tests__/RunDialog.test.tsx` |
| F16 | spec R21-1의 grep은 89줄이고, 응답 시간의 뜻을 말하는 줄은 Task 9 표의 것뿐이다(나머지는 HTTP 헤더·UI 머리·문서 머리의 「헤더」) | `grep -rn '헤더\|TTFB\|본문을 받' ui/src/i18n/ko.ts README.md docs/dev .claude/skills \| wc -l` → 89, 파일별 `\| awk -F: '{print $1}' \| sort \| uniq -c` |

## 공용 글 표 (`ko.latencyBasis` — Task 3이 통째로 더한다, byte-exact)

```ts
latencyBasis: {
  title: "응답 시간 기준",
  name: { header: "헤더까지", body: "본문 다 받을 때까지" },
  short: { header: "헤더까지", body: "본문까지" },
  changed: "기본값에서 바꿈",
  fieldHint:
    "요약·그래프·판정에 쓸 응답 시간입니다. 다른 쪽 값도 스텝별로 함께 남습니다. 실행한 뒤에는 바꿀 수 없습니다.",
  reportHint: {
    body: "요청을 보낸 뒤 응답 본문을 끝까지 받은 시각까지 잰 값입니다. 요약·그래프·판정이 이 값을 씁니다.",
    header: "응답 헤더를 받은 시각까지 잰 값입니다(본문을 받는 시간 제외). 요약·그래프·판정이 이 값을 씁니다.",
  },
  settingSection: "새 run의 기본값",
  settingLabel: "응답 시간 기준 (새 run의 기본값)",
  settingHint: "실행 창과 새 스케줄이 이 값으로 열립니다. 이미 끝난 run과 저장된 프리셋·스케줄은 바뀌지 않습니다.",
  compareTitle: "헤더까지 · 본문까지 비교",
  percentileAria: "비교할 백분위",
  legendSelected: (name: string) => `${name} (이 run의 기준)`,
  sameScope: (sample: string) => `두 값 모두 위 스텝 표와 같은 집계 구간·같은 표본(${sample})으로 계산합니다.`,
  noValue: "없음",
  noValueNote: "없음: 이 표본에 든 요청이 없거나 기록을 읽지 못해 값을 낼 수 없습니다.",
},
```

목업 글과 다른 세 곳: 헤더까지 표지의 「옛 run이거나 …이렇게 보입니다」는 목업 설명이라 빼고 「요약·그래프·판정이 이 값을 씁니다」를 붙였다 · 설정 안내는 스케줄 폼도 이 값으로 열리므로(C2) 「실행 창과 새 스케줄이」 · 막대 절 끝 줄의 「(통과한 요청)」은 표본에 따라 다르므로 괄호 안에 `sampleName(report 표본)`(「통과한 요청」·「실패한 요청」·「모든 요청」 — `ko.report.sample.passed`·`failed`·`allShort`)을 넣는다(문장은 목업 그대로).

## 목업 값 표 (Tailwind로 옮긴 값)

| 목업 | 쓰는 곳 | 클래스 |
|---|---|---|
| `.bar`(①위) | `LatencyBasisBar` 상자 | `mb-3 flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-slate-200 bg-slate-50 px-3 py-2` |
| `.bar .lbl` | 「응답 시간 기준」 | `text-[13px] font-medium text-slate-600` |
| `.badge`(본문) / `.badge.neutral`(헤더) | 기준 이름 | `inline-block rounded-full px-2.5 py-px text-xs font-medium` + `bg-accent-50 text-accent-800` / `bg-slate-100 text-slate-600` |
| `.hint` | 안내 | `text-xs text-slate-500` |
| `.disc` / `.hd` / `.hd .r` / `.bd` | 기준 절(②)·막대 절(①) | `rounded-md border border-slate-200` / `flex items-center gap-2 px-3 py-2.5 text-[13px] font-medium text-slate-900` / `ml-auto font-normal text-slate-500` / `flex flex-col gap-2 border-t border-slate-200 p-3` |
| `.legend` / `.sw` | 막대 범례 | `mb-2.5 flex gap-4 text-xs text-slate-500` / `mr-[5px] inline-block h-2.5 w-2.5 rounded-sm align-[-1px]` |
| `.pair` | 스텝 격자 | `grid grid-cols-[minmax(120px,1.1fr)_minmax(0,3fr)] items-center gap-x-4 gap-y-1.5` |
| `.nm` / `.nm small` | 이름 / `METHOD url` | `min-w-0 font-medium text-slate-900 [overflow-wrap:anywhere]` / `block font-mono text-[11.5px] font-normal text-slate-500 [overflow-wrap:anywhere]` |
| `.tracks` / `.track` | 막대 두 줄 | `flex min-w-0 flex-col gap-[3px]` / `grid grid-cols-[64px_minmax(0,1fr)_84px] items-center gap-2 text-xs` |
| `.k` / `.v` | 줄 이름 / 값 | `text-slate-500` / `text-right tabular-nums text-slate-900` |
| `.rail` / `i` | 막대 바탕 / 채움 | `h-2.5 overflow-hidden rounded-[3px] bg-slate-100` / `block h-full rounded-[3px]` + 기준 쪽 `bg-accent-600`(#4f46e5) · 다른 쪽 `bg-slate-400`(#94a3b8), 폭은 `style={{ width: \`${pct}%\` }}` |
| `.sep` | 스텝 사이 | `col-span-full my-1 border-t border-slate-100` |
| `.seg` | 고르기 | 기존 `Segmented` 프리미티브(백분위는 `size="sm"`) — 프리미티브는 고치지 않는다 |
| `.field label` / `.hint`(③) | 설정 칸 | `text-[13px] font-medium text-slate-900` / `text-xs text-slate-500` |

## Review Focus

1. **서버 `null`과 「키 없음」**: 스텝의 한쪽이 `null`(표본 없음), `steps` 없음(옛 부하기가 섞인 run), 블록 없음(옛 run)이 각각 파싱되고 각각 다르게 그려져야 한다 → Task 2 스키마 테스트, Task 3·4 화면 테스트.
2. **설정을 못 읽거나 늦게 읽음**: 실패면 「본문까지」, mount 뒤에 「헤더까지」 기본값이 도착하면 손대지 않은 새 실행 창이 그 값을 따라야 하고, 본문까지 run을 prefill한 창은 그때 자세히 보기로 바뀌어야 한다(`useSettings`를 부르는 곳이 설정 화면뿐이라 실행 창이 열릴 때 대개 아직 읽지 않았다) → Task 2 훅 테스트(`ready`), Task 6 테스트 3·10.
3. **기준 없는 옛 프리셋·옛 run prefill**: 「헤더까지 · 기본값에서 바꿈」 + 자세히 보기 + 적용 요약 +1, 보내는 값 `header` → Task 6 테스트 5·7.
4. **기준이 조용히 빠지는 길**: 스케줄 켜기/끄기 재PUT(F6)·프리셋·「즉시 재실행」 → Task 2 테스트 4, Task 8.
5. **스텝 50개·긴 이름·긴 주소**: 막대 절이 넘치거나 겹치지 않아야 한다 → Task 4 클래스 단언 + Task 10 rect 실측.

---

## 파일 구조

| 파일 | 일 |
|---|---|
| `crates/controller/src/settings.rs` | 등록부 한 줄 `default_latency_basis`, `Group::RunDefaults` |
| `ui/src/api/settings.ts` | `SettingSchema.group`에 `"run_defaults"` |
| `ui/src/api/schemas.ts` | `ProfileSchema.latency_basis`, `ReportSchema.latency_basis`와 그 스키마 |
| `ui/src/api/latencyBasis.ts` (새) | 기준 타입·상수·순수 함수 |
| `ui/src/api/hooks.ts` | `useDefaultLatencyBasis` |
| `ui/src/components/report/LatencyBasisBar.tsx` (새) | 리포트 표지 줄(R18) |
| `ui/src/components/report/latencyBasisView.ts`·`LatencyBasisCompare.tsx` (새) | 막대 절(R19) |
| `ui/src/pages/SettingsPage.tsx` | 설정 칸(R17) |
| `ui/src/components/run/LatencyBasisField.tsx` (새), `profileForm.ts`, `RunDialog.tsx`, `ScheduleForm.tsx` | 실행 창·스케줄 폼(R16) |
| `ui/src/pages/ScenarioRunsPage.tsx`·`RunDetailPage.tsx` | 즉시 재실행(R16) |
| `ui/src/i18n/ko.ts`, `StepStatsTable.tsx`·`StepPhaseBreakdown.tsx`, `.claude/skills/perf-ab/SKILL.md` | 글(R21·R21-1) |

---

### Task 1: 설정 값 — 등록부 한 줄(R12)

**결정**: `SETTINGS`에 정수 설정 `default_latency_basis`(0 = 헤더까지, 1 = 본문까지 — 와이어 `pb::Profile.latency_basis`와 같은 수, `LatencyBasis::to_wire`), 기본 1, 가변, 범위 0–1, 새 그룹 `Group::RunDefaults`(`"run_defaults"`). 근거: 서버 `settings` 표에 남아 브라우저·데스크톱이 같은 값을 보고 재배포 없이 바뀌며(R12), GET/PUT/DELETE·범위 검사·DB 저장을 그대로 쓴다(새 표·API·마이그레이션 0). **서버는 이 값을 읽지 않는다**(C2 — 접근자를 만들지 않는다). 기각: 브라우저 저장소(사람·기기마다 다름 — 「설정」이 아니다), 글자 값 전용 표·API(한 비트에 마이그레이션 하나). `Limits`를 쓰지 않는 이유: 응답 `group`이 「운영 상한」으로 읽힌다 — 새 값은 UI `SettingSchema` 열거와 같은 커밋에 넣어야 설정 화면 파싱이 깨지지 않는다(F10).

**Files:**
- Test: `crates/controller/tests/settings_api_test.rs`, `crates/controller/tests/latency_basis_api_test.rs`(테스트 하나 추가), `crates/controller/src/settings.rs`의 tests, `ui/src/api/__tests__/settingsSchema.test.ts`(새)
- Modify: `crates/controller/src/settings.rs`(`Group`, `SETTINGS`), `ui/src/api/settings.ts`

**Interfaces:**
- Produces: 설정 행 `{ key: "default_latency_basis", label: "새 run의 기본 응답 시간 기준", group: "run_defaults", min: 0, max: 1, unit: "", mutable: true, default: 1 }`.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `settings_api_test.rs`(파일의 `make_app`·`send`를 쓴다):

```rust
// default_latency_basis_row: GET /api/settings → key "default_latency_basis" 행: value 1, default 1, min 0, max 1,
//   mutable true, group "run_defaults", source "default".
// default_latency_basis_put_range: PUT {value:0} → 200, GET value 0 · source "override"; PUT {value:2} → 400.
```

`latency_basis_api_test.rs`(그 파일의 `setup`·`send`·`create_run`·`stored_profile_json`을 쓰고 `run_without_basis_stores_no_key`를 본뜬다): `default_latency_basis_not_applied_by_server`(C2) — `PUT /api/settings/default_latency_basis {value:0}` 뒤 `create_run(&app, &sid, None)` → 201, 저장된 profile JSON 객체에 `"latency_basis"` 키가 없다(`as_object().contains_key` — `Value` Index는 없는 키도 `Null`이라 공허). `{value:1}` 뒤 한 번 더. **앞날을 지키는 테스트라 되돌려 확인을 할 수 없다**(되돌릴 서버 코드가 없다 — 서버는 이 값을 읽지 않는다). 보고에 그렇게 적는다.

`settings.rs` tests: `default_latency_basis_default_is_body_wire` — `def("default_latency_basis")`의 `default == i64::from(crate::latency_basis::LatencyBasis::Body.to_wire())`, `min == 0`, `max == 1`, `mutable`. `ui/src/api/__tests__/settingsSchema.test.ts`: `SettingSchema.parse`가 `group: "run_defaults"`인 행을 받는다.

- [ ] **Step 2: 실패를 확인한다** — `cargo test -p handicap-controller --test settings_api_test default_latency` → 행 없음으로 FAIL. `cargo test -p handicap-controller --test latency_basis_api_test default_latency_basis_not_applied` → PUT 400(키 없음)으로 FAIL. `cd ui && pnpm test settingsSchema` → FAIL(enum).
- [ ] **Step 3: 구현한다** — `Group`에 `RunDefaults`, `SETTINGS` 끝(읽기전용 행 앞이 아니라 가변 행 묶음 끝 — `run_backstop_grace_seconds` 다음)에 행 하나. UI `z.enum(["limits", "test_run", "scheduler", "run_defaults"])`.
- [ ] **Step 4: 통과·되돌려 확인** — 위 세 명령 + `cargo test -p handicap-controller settings`. 되돌려 확인: UI 열거에서 `"run_defaults"`를 빼면 `settingsSchema` RED.
- [ ] **Step 5: 커밋** — cargo·UI 게이트 둘 다. `feat(settings): 새 run의 기본 응답 시간 기준 설정 값`

---

### Task 2: API 층 — 스키마·기준 함수·기본값 훅

새 run의 리포트가 화면에서 열리지 않는 지금 상태(§B109 (3))를 여기서 닫는다.

**Files:**
- Test: `ui/src/api/__tests__/latencyBasis.test.ts`(새), `ui/src/api/__tests__/reportLatencyBasis.test.ts`(새 — 최소 리포트는 `reportLatency.test.ts`의 `base`를 본뜬다), `ui/src/api/__tests__/useDefaultLatencyBasis.test.tsx`(새), `ui/src/pages/__tests__/SchedulesPage.test.tsx`(테스트 하나 추가)
- Create: `ui/src/api/latencyBasis.ts`
- Modify: `ui/src/api/schemas.ts`, `ui/src/api/hooks.ts`

**Interfaces:**
- Produces(`schemas.ts`):
  - `LatencyBasisNameSchema = z.enum(["header", "body"])`, `ProfileSchema.latency_basis: LatencyBasisNameSchema.optional()`(F3 — 서버가 키를 뺀다. `.default()` 금지).
  - `BasisStatsSchema = LatencyStatsSchema.extend({ count: z.number().int().nonnegative() }).strict()`, `LatencyBasisStepSchema = z.object({ step_id: z.string(), header: BasisStatsSchema.nullable(), body: BasisStatsSchema.nullable() }).strict()`, `LatencyBasisBlockSchema = z.object({ selected: LatencyBasisNameSchema, steps: z.array(LatencyBasisStepSchema).optional() }).strict()`, `ReportSchema.latency_basis: LatencyBasisBlockSchema.optional()`. 타입 `LatencyBasisBlock`·`LatencyBasisStep`·`BasisStats`.
- Produces(`latencyBasis.ts`):
  - `export type LatencyBasis = "header" | "body"`, `LATENCY_BASIS_SETTING_KEY = "default_latency_basis"`, `FALLBACK_LATENCY_BASIS: LatencyBasis = "body"`.
  - `basisFromSettingValue(v: number | undefined): LatencyBasis` — 0 → header, 1 → body, 그 밖·없음 → `FALLBACK_LATENCY_BASIS`. `settingValueOf(b: LatencyBasis): 0 | 1`.
  - `profileBasis(p: { latency_basis?: LatencyBasis }): LatencyBasis` — 없음 → `"header"`(C2).
  - `withExplicitBasis<T extends { latency_basis?: LatencyBasis }>(p: T): T & { latency_basis: LatencyBasis }`.
  - `reportLatencyBasis(r: Pick<Report, "latency_basis">): LatencyBasis` — 블록 없음 → `"header"`(이름에 `Latency` — 같은 리포트의 `report.basis`는 유지/전체 구간 「집계 기준」이다).
- Produces(`hooks.ts`): `useDefaultLatencyBasis(): { basis: LatencyBasis; ready: boolean }` — `basis` = `useSettings()`의 `LATENCY_BASIS_SETTING_KEY` 행 값을 `basisFromSettingValue`로(읽는 중·실패·행 없음 → `FALLBACK_LATENCY_BASIS`). `ready` = 설정 읽기가 끝났다(성공이든 실패든 — `!query.isPending`). 지금 `useSettings`를 부르는 곳은 설정 화면뿐이라(`grep -rn 'useSettings' ui/src | grep -v __tests__` → `hooks.ts:539` 정의·`SettingsPage.tsx:2,123`) 실행 창이 열릴 때 대개 아직 읽지 않았다 — `ready`가 Task 6의 늦은 기본값 처리에 쓰인다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  1. `reportLatencyBasis.test.ts`: (a) 블록 `{selected:"body", steps:[{step_id:"s1", header:{…아홉 칸, count:3}, body:{…, count:3}}]}`이 든 리포트를 `ReportSchema.parse`가 받고 값이 그대로다. (b) 한쪽 `null`(`header: null`)을 받는다. (c) `steps` 없는 블록을 받고 `r.latency_basis?.steps`가 `undefined`. (d) 블록 없는 리포트 → `r.latency_basis === undefined`. (e) `selected: "ttfb"` → 실패. (f) 통계에 모르는 칸 → 실패(strict).
  2. `latencyBasis.test.ts`: `basisFromSettingValue` 0/1/2/undefined, `settingValueOf("body") === 1`(Task 1의 등록부 기본값 1과 짝), `FALLBACK_LATENCY_BASIS === "body"`, `profileBasis({})` = header, `withExplicitBasis({vus:1})`가 `latency_basis: "header"`, `withExplicitBasis({latency_basis:"body"})`는 그대로, `reportLatencyBasis({})` = header. `ProfileSchema.parse({vus:1,duration_seconds:1,latency_basis:"body"}).latency_basis === "body"`, 기준 없으면 `"latency_basis" in parsed === false`(기본값이 채워지지 않는다), `RunSchema`·`ScheduleSchema`·`PresetSchema`(`presets.ts`)가 `profile.latency_basis`를 지킨다, `normalizeProfile`도.
  3. `useDefaultLatencyBasis.test.tsx`(`QueryClient({ defaultOptions: { queries: { retry: false } } })`, `fetch` 목): 설정 행 값 0 → `{basis:"header", ready:true}`, 1 → `{basis:"body", ready:true}`, 500 응답 → `{basis:"body", ready:true}`, 행 없음 → `{basis:"body", ready:true}`, 응답 전(첫 렌더) → `{basis:"body", ready:false}`.
  4. `SchedulesPage.test.tsx`: `latency_basis: "body"`인 스케줄의 켜기/끄기 단추(`ko.schedule.toggleEnabledAria(name)`)를 누르면 PUT `/api/schedules/{id}` 본문의 `profile.latency_basis === "body"`(F6).
- [ ] **Step 2: 실패를 확인한다** — `pnpm test latencyBasis`, `pnpm test reportLatencyBasis`, `pnpm test useDefaultLatencyBasis`, `pnpm test SchedulesPage` → FAIL.
- [ ] **Step 3: 구현한다.**
- [ ] **Step 4: 통과·되돌려 확인** — 되돌려 확인 둘: `ProfileSchema.latency_basis` 줄을 지우면 2의 보존 단언과 4가 RED · `ReportSchema.latency_basis` 줄을 지우면 1(a)가 RED. 전체 `pnpm test`(기존 픽스처는 블록이 없어 그대로여야 한다).
- [ ] **Step 5: 커밋** — `feat(ui): 응답 시간 기준 스키마와 설정 기본값 훅`

---

### Task 3: 리포트 표지 줄(R18) — 첫 화면 task

**Files:**
- Test: `ui/src/components/report/__tests__/LatencyBasisBar.test.tsx`(새), `ReportView.test.tsx`(테스트 하나 추가)
- Create: `ui/src/components/report/LatencyBasisBar.tsx`
- Modify: `ui/src/i18n/ko.ts`(공용 글 표를 통째로), `ui/src/components/report/ReportView.tsx`(`<SampleBar …/>` 바로 뒤)

**Interfaces:**
- Produces: `LatencyBasisBar({ report }: { report: Pick<Report, "latency_basis" | "windows"> })` — `report.windows.length === 0`이면 `null`(`SampleBar`와 같은 조건 — 응답 시간이 없는 run). 상자 = 목업 값 표 `.bar`. 이름 칸은 단추가 아닌 `<span>`(목업: 「끝난 run의 기준은 바꿀 수 없어서 표지」).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — (a) `selected:"body"` → 「응답 시간 기준」, 「본문 다 받을 때까지」(그 span이 `bg-accent-50`·`text-accent-800`·`rounded-full`), `reportHint.body`. (b) `selected:"header"` → 「헤더까지」(`bg-slate-100`), `reportHint.header`. (c) 블록 없음(옛 run) → (b)와 같은 글. (d) `steps` 없는 블록 `{selected:"body"}` → (a)와 같은 글(막대 절과 무관하게 표지는 있다). (e) `windows: []` → 아무것도 그리지 않는다. (f) `queryByRole("button", { name: /본문 다 받을 때까지/ })`가 없다. `ReportView.test.tsx`: `FIXTURE`에 블록을 넣은 렌더에서 표지 줄 글이 표본 줄(`ko.report.sample.barLabel`) 뒤에 온다(`compareDocumentPosition` & `DOCUMENT_POSITION_FOLLOWING`).
- [ ] **Step 2: 실패 확인 → Step 3: 구현** — 기준은 `reportLatencyBasis(report)`.
- [ ] **Step 4: 통과·되돌려 확인** — `LatencyBasisBar`에서 header·body 갈래를 맞바꾸면 (a)(b) RED. 전체 `pnpm test`.
- [ ] **Step 5: 커밋** — `feat(report): 응답 시간 기준 표지 줄`
- [ ] **Step 6: 목업 대조(orchestrator가 한다 — 화면이 처음 그려지는 task)** — `/live-verify` 1)로 이 워크트리 바이너리·`ui/dist`(`pnpm build` 뒤)를 띄우고, 응답기 `python3 .claude/skills/live-verify/responder.py 9999 50 --body-bytes 1048576 --body-spread-ms 300`, curl로 run 둘(`"latency_basis":"body"`·`"header"`)을 만들어 리포트 위쪽 스크린샷과 목업 ① 위쪽 두 줄 스크린샷을 나란히 본다(Opus — 눈으로 판정). 맨 끝 「사용자 확인 대상 — 목업과 다르게 그린 것」의 항목을 스크린샷에서 짚어 보고에 적는다(고치지 않는다).

---

### Task 4: 리포트 막대 절(R19)

**Files:**
- Test: `ui/src/components/report/__tests__/latencyBasisView.test.ts`(새), `LatencyBasisCompare.test.tsx`(새), `ReportView.test.tsx`(테스트 하나 추가)
- Create: `ui/src/components/report/latencyBasisView.ts`, `ui/src/components/report/LatencyBasisCompare.tsx`
- Modify: `ui/src/components/report/ReportView.tsx`(`<StepPhaseBreakdown …/>` 바로 뒤, `report.setup` 앞)

**Interfaces:**
- Produces(`latencyBasisView.ts`):
  - `type Pct = "p50" | "p95" | "p99"`, `type BasisRow = { stepId: string; header: number | null; body: number | null }`(µs, 그 백분위의 `<pct>_us`, 그 쪽이 `null`이면 `null`).
  - `basisRows(block: LatencyBasisBlock, reportSteps: { step_id: string }[], pct: Pct): BasisRow[]` — 순서는 `reportSteps`의 순서, 거기 없는 `step_id`는 서버 순서대로 뒤에(F12).
  - `barPct(us: number | null, max: number): number` — `null`·`max === 0` → 0, 그 밖 `Math.min(us, CAP_US) / max * 100`. `scaleMax(rows): number` = 두 쪽 모든 값(`CAP_US`로 자름)의 최댓값, 값이 없으면 0.
  - `basisValueText(us: number): string` = `latencyUnitText(latencyShown(Math.floor(us / 1000), us))`(`format.ts`의 기존 함수 둘 — 새 글자 규칙을 만들지 않는다). 그래서 스텝 표 칸과 같은 수가 나온다: 백분위 내림, 쉼표 없음(`1240 ms` — 스텝 표 칸 `1240`과 같은 수), 1ms 미만 µs(`850 µs`), 60초 칸 `≥ 60,000 ms`. 목업의 「1,240 ms」 쉼표는 따르지 않는다(사용자 확인 항목 — 맨 끝).
- Produces(`LatencyBasisCompare.tsx`): `LatencyBasisCompare({ block, reportSteps, stepMeta, sample })` — `block?.steps`가 없거나 빈 배열이면 `null`. `<section aria-label={compareTitle}>` + 목업 `.disc`. 머리: `<button aria-expanded>`(▸/▾ `aria-hidden` + `compareTitle`), 펼쳤을 때만 오른쪽에 `Segmented size="sm" ariaLabel={percentileAria}`(p50·p95·p99, 기본 p50 — 단추 밖 형제). 기본 접힘(`useState(false)`), 접히면 본문·고르기 없음. 본문: 범례(헤더까지 → 본문 다 받을 때까지, 그 run의 기준 쪽만 `legendSelected`) → 스텝마다 이름(`m?.name ?? step_id`) + `METHOD url`(작은 글, `stepMeta`, 둘 다 없으면 작은 글 없음) → 막대 두 줄(줄 이름 `short.header`·`short.body`, 기준 쪽 채움 `bg-accent-600`, 다른 쪽 `bg-slate-400`, 값 `basisValueText`, `null`이면 값 `noValue`·채움 없음) → 스텝 사이 `.sep` → 끝 줄 `sameScope(sampleName(sample))`, `null`이 하나라도 있으면 그 아래 `noValueNote`. ReportView는 `block={report.latency_basis}`·`reportSteps={report.steps}`·`stepMeta`·`sample={reportSample(report).selected}`를 넘긴다.

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `latencyBasisView.test.ts`: 순서(`reportSteps` [b,a] + 블록 [a,b,c] → b,a,c), 백분위 고르기(p95면 `p95_us`), 한쪽 `null`, `scaleMax`(60초 넘는 값은 `CAP_US`로), `barPct(500, 1000) === 50`, `barPct(x, 0) === 0`, `basisValueText`: `850` → `"850 µs"`, `12_000` → `"12 ms"`, `1_240_900` → `"1240 ms"`, `60_000_000` → `` `${ko.report.stats.capped} ms` ``.
  - `LatencyBasisCompare.test.tsx`: (a) 블록 없음·`steps` 없음·`steps: []` → 절 없음(`queryByRole("region", { name: compareTitle })` null). (b) 기본 접힘: 머리 단추 `aria-expanded="false"`, 백분위 `radiogroup` 없음, 스텝 이름 없음. (c) 펼치면 스텝마다 이름·`GET /x`·줄 이름 둘·값 글자. (d) `selected:"body"`면 본문 줄 채움이 `bg-accent-600`, 헤더 줄 `bg-slate-400`, 범례 「본문 다 받을 때까지 (이 run의 기준)」; `selected:"header"`면 반대. (e) p95를 누르면 값이 p95 값으로. (f) `header: null` → 그 줄 값 「없음」, 채움 요소 없음, `noValueNote` 보임; `null`이 없으면 `noValueNote` 없음. (g) `sample:"failed"`면 끝 줄에 「실패한 요청」. (h) 스텝 50개 → 이름 50개; 이름 요소에 `[overflow-wrap:anywhere]`·`min-w-0`, 격자에 `grid-cols-[minmax(120px,1.1fr)_minmax(0,3fr)]`(jsdom은 넘침을 못 재므로 클래스로 잠그고 넘침은 Task 10에서 잰다). (i) 채움 폭 `toHaveStyle({ width: "50%" })`(값 500·최대 1000).
  - `ReportView.test.tsx`: 블록이 있는 `FIXTURE`에서 절이 스텝 표 구역(`ko.report.perStepStatsLabel` 또는 표) 뒤에 온다.
- [ ] **Step 2: 실패 확인 → Step 3: 구현.**
- [ ] **Step 4: 통과·되돌려 확인** — 색 갈래를 맞바꾸면 (d) RED · `steps` 없음 검사를 빼면 (a) RED. 전체 `pnpm test`.
- [ ] **Step 5: 커밋** — `feat(report): 헤더까지·본문까지 비교 막대 절`
- [ ] **Step 6: 목업 대조(orchestrator)** — Task 3 Step 6의 스택에서 본문까지 run의 절을 펼친 스크린샷을 목업 ① 「안 가」와 나란히 본다(색·간격·글자 크기·범례). 맨 끝 「사용자 확인 대상」의 막대 절 항목(「p50」 글자·쉼표·`Segmented`)을 스크린샷에서 짚는다.

---

### Task 5: 설정 화면 칸(R17)

**Files:**
- Test: `ui/src/pages/__tests__/SettingsPage.latencyBasis.test.tsx`(새 — 픽스처·렌더는 `SettingsPage.test.tsx`를 본뜬다)
- Modify: `ui/src/pages/SettingsPage.tsx`

**Interfaces:**
- Consumes: Task 2 `LATENCY_BASIS_SETTING_KEY`·`basisFromSettingValue`·`settingValueOf`, `usePutSetting`.
- Produces: 「운영 상한」 절 **앞**에 `<section aria-label={settingSection}>` + `<h3>`(같은 클래스 `text-md font-semibold text-slate-700 mb-3`) + 흰 카드(`border border-slate-200 rounded-md bg-white px-4 py-4`) 안에 목업 ③ `.field`: 라벨 `settingLabel`, `Segmented ariaLabel={settingLabel}`(본문 다 받을 때까지 → 헤더까지 순서), 안내 `settingHint`. 누르면 바로 PUT(`busy`는 저장 중), 실패는 그 아래 `<p role="alert" className="text-xs text-red-600">`. 설정 목록에 그 행이 없으면(옛 컨트롤러) 절을 그리지 않는다. 숫자 칸 목록(F11)에서 그 키를 뺀다. 「변경됨」 배지는 없다(목업 ③에 없음 — 맨 끝 「사용자 확인 대상」).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — (a) 행 값 1 → 절·라벨·안내가 보이고 radiogroup에서 「본문 다 받을 때까지」가 `aria-checked="true"`. (b) 숫자 칸 `#setting-default_latency_basis`가 없다. (c) 「헤더까지」를 누르면 PUT `/api/settings/default_latency_basis` 본문 `{"value":0}`. (d) PUT 400 → `role="alert"`에 서버 글. (e) 행 없는 목록 → 절 없음.
- [ ] **Step 2: 실패 확인 → Step 3: 구현.**
- [ ] **Step 4: 통과·되돌려 확인** — 숫자 칸 목록에서 키 빼기를 되돌리면 (b) RED. 전체 `pnpm test`(기존 `SettingsPage.test.tsx` 그대로).
- [ ] **Step 5: 커밋** — `feat(settings): 새 run의 기본 응답 시간 기준 고르기`
- [ ] **Step 6: 목업 대조(orchestrator)** — 설정 화면 스크린샷을 목업 ③과 나란히 본다. 「헤더까지」로 바꾼 뒤 새로 고쳐도 남는지(서버 저장) 확인하고 「본문까지」로 되돌린다.

---

### Task 6: 실행 창(R16) — 공용 기준 절

**Files:**
- Test: `ui/src/components/run/__tests__/RunDialog.latencyBasis.test.tsx`(새 — 렌더·fetch 라우팅은 `RunDialog.test.tsx`의 `renderDialog`와 「바인딩 있는 프리셋 로드 → 간단이었어도 상세로 전환됨 (Fix-1b)」을 본뜨고 `/api/settings`는 `{settings:[행]}`), `LatencyBasisField.test.tsx`(새), `profileForm.test.ts`(테스트 추가), 연쇄로 깨지는 기존 실행 창 테스트(Global 「기존 테스트의 연쇄」 — 적어도 `DEFAULT_SIMPLE_PROFILE`에 `latency_basis: "body"`)
- Create: `ui/src/components/run/LatencyBasisField.tsx`
- Modify: `ui/src/components/run/profileForm.ts`, `ui/src/components/run/RunDialog.tsx`

**Interfaces:**
- Produces:
  - `ProfileFormInput.latencyBasis?: LatencyBasis` → `buildProfile`가 `...(i.latencyBasis ? { latency_basis: i.latencyBasis } : {})`(조건부 spread — 주지 않은 호출은 지금과 같은 객체).
  - `LatencyBasisField({ value, defaultBasis, onChange }: { value: LatencyBasis; defaultBasis: LatencyBasis; onChange: (v: LatencyBasis) => void })` — 목업 ② `.disc`. 머리 `<button aria-expanded>` 접근 이름 = `title`만(▸/▾ `aria-hidden`), 오른쪽 형제 `<span>` = `name[value]` + (`value !== defaultBasis`면 ` · ${changed}`). 기본 접힘(값이 달라도 접힘 — 머리에 값이 보인다). 펼치면 `Segmented ariaLabel={title}`(본문 다 받을 때까지 → 헤더까지) + `fieldHint`.
  - 실행 창 state: `const { basis: defaultBasis, ready: defaultReady } = useDefaultLatencyBasis()`, `const [basisChoice, setBasisChoice] = useState<LatencyBasis | null>(initial ? profileBasis(initial.profile) : null)`, `const latencyBasis = basisChoice ?? defaultBasis`(손대지 않은 새 실행은 늦게 온 기본값도 따른다). `opensDetailed`에 `|| profileBasis(profile) !== defaultBasis`.
  - **늦게 온 기본값과 자세히 보기**(R16 「값이 설정 기본값과 다르면 자세히 보기로 열린다」): `opensDetailed`는 mount 때 한 번만 보므로(F8), 설정이 mount 뒤에 오면 prefill 값과 진짜 기본값을 견주지 못한다. 한 번만 도는 effect를 둔다 — `defaultReady`가 처음 참이 될 때, `initial`이 있고 `profileBasis(initial.profile) !== defaultBasis`면 `setMode("detailed")`(단방향 — 간단으로 되돌리지 않는다, 지금 규칙과 같다). 한 번만: `useRef(false)` 표지. mount 때 이미 `defaultReady`면 effect가 같은 판단을 한 번 더 할 뿐이다(이미 자세히 보기면 그대로). `detailedAppliedCount`에 `(latencyBasis !== defaultBasis ? 1 : 0)`. `loadPreset`은 `opensDetailed` 검사 전에 `setBasisChoice(profileBasis(prof))`. `buildProfile()`은 `latencyBasis`를 넘긴다. 절은 측정 Section(`index={4}`, 자세히 보기 전용) 안, 단계 분해 스위치 상자 다음(`mt-3`) — 새 번호 Section을 만들지 않는다(5·6·7 번호 불변).

- [ ] **Step 1: 실패하는 테스트를 쓴다**
  - `profileForm.test.ts`: `latencyBasis` 없이 → 결과에 `latency_basis` 키 없음, `"header"` → `latency_basis: "header"`.
  - `LatencyBasisField.test.tsx`: 기본 접힘(`radiogroup` 없음), 머리 단추 이름이 정확히 「응답 시간 기준」, 값 = 기본값이면 오른쪽 「본문 다 받을 때까지」만, 다르면 「헤더까지 · 기본값에서 바꿈」, 펼치면 `fieldHint`(「실행한 뒤에는 바꿀 수 없습니다」 포함), 고르면 `onChange("header")`.
  - `RunDialog.latencyBasis.test.tsx`(설정 행 값을 테스트마다 정한다):
    1. 새 실행·기본 0 → 간단 보기로 열리고 실행하면 POST `profile.latency_basis === "header"`.
    2. 새 실행·`/api/settings` 500 → `"body"`.
    3. 새 실행·설정 응답을 붙잡아 둔 채 렌더 → 자세히 보기로 바꾼 머리 「본문 다 받을 때까지」 → 값 0 응답을 풀면 머리 「헤더까지」(「기본값에서 바꿈」 없음) → 실행하면 `"header"`.
    4. 기본 1에서 자세히 보기 → 절을 펴고 「헤더까지」 → 머리 「헤더까지 · 기본값에서 바꿈」 → 간단 보기 → 칩 「상세 설정 1개 적용됨」 → 실행 `"header"`.
    5. prefill `initial.profile`에 기준 없음(옛 run)·기본 1 → 「상세」 radio `aria-checked="true"`, 머리 「헤더까지 · 기본값에서 바꿈」, 실행 `"header"`.
    6. prefill `latency_basis: "body"`·다른 상세 설정 없음·기본 1 → 「간단」으로 열리고 칩 「상세 설정 0개 적용됨」, 실행 `"body"`.
    7. 간단 보기에서 기준 없는 프리셋을 불러오면(GET `/api/presets/{id}`) → 「상세」로 바뀌고 머리 「헤더까지 · 기본값에서 바꿈」, 실행 `"header"`.
    8. 간단 보기에는 「응답 시간 기준」 단추가 없다.
    9. 실행 창에서 저장한 프리셋(POST `/api/scenarios/S1/presets`) 본문의 `profile.latency_basis`가 지금 값.
    10. prefill `latency_basis: "body"`·다른 상세 설정 없음·설정 응답을 붙잡아 둔 채 렌더 → 「간단」으로 열림 → 값 0 응답을 풀면 「상세」 radio `aria-checked="true"`, 머리 「본문 다 받을 때까지 · 기본값에서 바꿈」, 실행 `"body"`.
- [ ] **Step 2: 실패 확인 → Step 3: 구현 → 기존 테스트 연쇄 고치기**(Global 규칙, 고친 테스트를 보고에 이름으로).
- [ ] **Step 4: 통과·되돌려 확인** — `opensDetailed`의 새 절을 빼면 5·7 RED · 적용 요약 항을 빼면 4 RED · `basisChoice`를 새 실행에서 `useState(defaultBasis)`로 바꾸면 3 RED · 늦은 기본값 effect를 지우면 10 RED. 전체 `pnpm test`.
- [ ] **Step 5: 커밋** — `feat(run): 실행 창의 응답 시간 기준 절`
- [ ] **Step 6: 목업 대조(orchestrator)** — 실행 창 자세히 보기의 절(펼침·접힘, 「기본값에서 바꿈」) 스크린샷을 목업 ② 왼쪽과 나란히 본다. 400px 폭에서 `documentElement.scrollWidth === clientWidth`.

---

### Task 7: 스케줄 폼(R16)

**Files:**
- Test: `ui/src/components/run/__tests__/ScheduleForm.latencyBasis.test.tsx`(새 — 렌더·제출은 `ScheduleForm.test.tsx`의 「저장」 단추 테스트를 본뜬다), 연쇄로 깨지는 기존 스케줄 테스트
- Modify: `ui/src/components/run/ScheduleForm.tsx`

**Interfaces:**
- Consumes: Task 6 `LatencyBasisField`, `ProfileFormInput.latencyBasis`, Task 2 훅·`profileBasis`.
- Produces: `const { basis: defaultBasis } = useDefaultLatencyBasis()`, `basisChoice = useState(initial ? profileBasis(init) : null)`, `latencyBasis = basisChoice ?? defaultBasis`, `buildProfile`에 넘김(스케줄 폼은 보기가 하나라 늦은 기본값 effect가 필요 없다 — 머리 글은 렌더마다 다시 계산된다). 절은 「진단/고급 (선택)」 Section 다음, 환경 앞에 `<div className="mb-4">`로.

- [ ] **Step 1: 실패하는 테스트를 쓴다** — (1) 새 스케줄·기본 0 → `onSubmit` 인자의 `profile.latency_basis === "header"`. (2) 새 스케줄·설정 500 → `"body"`. (3) 편집 `initial.profile` 기준 없음·기본 1 → 머리 「헤더까지 · 기본값에서 바꿈」, 제출 `"header"`. (4) 편집 `latency_basis: "body"` → 제출 `"body"`. (5) 절은 기본 접힘.
- [ ] **Step 2: 실패 확인 → Step 3: 구현.**
- [ ] **Step 4: 통과·되돌려 확인** — 편집 seed를 `init?.latency_basis ?? defaultBasis`로 바꾸면 (3) RED. 전체 `pnpm test`.
- [ ] **Step 5: 커밋** — `feat(schedule): 스케줄 폼의 응답 시간 기준 절`

---

### Task 8: 즉시 재실행 두 단추(R16)

**Files:**
- Test: `ui/src/pages/__tests__/ScenarioRunsPage.test.tsx`, `ui/src/pages/__tests__/RunDetailPage.test.tsx`(각 테스트 둘 추가 — 기존 「'즉시 재실행' POSTs createRun …」·「'동일 설정 즉시 재실행' POSTs …」를 본뜬다)
- Modify: `ui/src/pages/ScenarioRunsPage.tsx`(즉시 재실행의 `profile`), `ui/src/pages/RunDetailPage.tsx`(동일 설정 즉시 재실행의 `profile`)

**Interfaces:** 두 자리 모두 `profile: withExplicitBasis(<지금 값>)`. 실행 창 prefill(「다시 실행」)·「프리셋으로 저장」은 바꾸지 않는다(실행 창이 늘 적어 보내고, 기준 없는 프리셋은 C2대로 헤더까지로 읽힌다).

- [ ] **Step 1: 실패하는 테스트를 쓴다** — 페이지마다: 기준 없는 run → POST `/api/runs` 본문 `profile.latency_basis === "header"`, `latency_basis: "body"`인 run → `"body"`.
- [ ] **Step 2: 실패 확인 → Step 3: 구현 → Step 4: 통과·되돌려 확인**(`withExplicitBasis`를 빼면 첫 단언 RED — POST 본문에 키가 없다).
- [ ] **Step 5: 커밋** — `feat(run): 즉시 재실행이 응답 시간 기준을 적어 보낸다`

---

### Task 9: 글 고치기(R21·R21-1)

R21-1 grep(F16)의 89줄을 모두 보았다. 응답 시간의 뜻을 말하는 줄과 판단:

| 자리 | 지금 | 판단 |
|---|---|---|
| `ko.ts` `report.phaseCaveat`(1646) | 「응답(TTFB)=요청~헤더, 다운로드=본문 수신. 합 ≠ 전체(퍼센타일 비가산).」 | 본문까지 run에서 틀린다 → 함수 `phaseCaveat(basis)`: header = 「응답 시간(헤더까지) = 요청~헤더, 다운로드 = 본문 수신. 합 ≠ 전체(퍼센타일 비가산).」, body = 「응답 시간(본문까지) = 요청~본문 끝이라 다운로드를 포함합니다. 다운로드 = 본문 수신. 퍼센타일은 더할 수 없습니다.」 |
| `ko.ts` `runDialog.measureHelp`(203) | 네 단계 설명 | 끝에 한 문장 더함: 「응답 시간 기준이 「헤더까지」인 run은 다운로드가 응답 시간에 들어 있지 않고, 「본문 다 받을 때까지」인 run은 들어 있습니다.」 |
| `.claude/skills/perf-ab/SKILL.md:8` | 「부하 run의 지연(p50 등)은 본문을 받기 *전*에 재므로 …」 | 「부하 run의 응답 시간(p50 등)은 「헤더까지」든 「본문 다 받을 때까지」든 추출·판정·집계 *전*에 재므로 …」(나머지 그대로) |
| `README.md:98` | 두 기준 맞대기 결과 | A1에서 고침 — 그대로 |
| `README.md:166` | 「서버 대기(TTFB) / 다운로드」 | 단계 이름 — 맞다, 그대로 |
| `docs/dev/measurement-verification.md`(20줄) | 두 기준 정의·허용 폭 | A1에서 고침 — 그대로 |
| `.claude/skills/live-verify/SKILL.md:16` | `--body-spread-ms`의 헤더까지/본문까지 | A1에서 고침 — 그대로 |
| 그 밖 `ko.ts` 30줄·`docs/dev` 나머지 | HTTP 헤더, 화면·문서의 「머리」 | 응답 시간 뜻 아님 — 그대로 |

grep 밖에서 찾은 낱말 겹침(F14): A2는 「응답 시간 기준」을 새 자리에만 더하고 **기존 다섯 글(판정 한계 뜻)은 바꾸지 않는다** — 셋(3115·3759·3761)은 인쇄 글이라 옛 run의 인쇄 산출물이 바뀌고(spec R22 「블록이 없는 run의 산출물은 바이트가 같다」), 낱말은 사용자가 정한다. 맨 끝 「plan B로 넘김 + 사용자 확인 대상」에 적었다. grep 밖의 `ScheduleForm.tsx` 「측정: 레이턴시 단계 분해(TTFB/다운로드)」·`TestRunPanel.tsx` 「TTFB …」는 단계 이름·test-run(헤더까지 그대로, D2)이라 맞다.

**Files:**
- Test: `StepStatsTable.test.tsx`(추가), `RunDialog.test.tsx`의 measureHelp 테스트(추가 단언)
- Modify: `ui/src/i18n/ko.ts`, `ui/src/components/report/StepStatsTable.tsx`(`latencyBasis?: LatencyBasis` 기본 `"header"`), `StepPhaseBreakdown.tsx`(통과), `ReportView.tsx`(`latencyBasis={reportLatencyBasis(report)}`), `.claude/skills/perf-ab/SKILL.md`

- [ ] **Step 1: 실패하는 테스트를 쓴다** — `StepStatsTable`: `download`가 있는 스텝 + `latencyBasis="body"` → body 문장, 주지 않으면 header 문장. measureHelp에 「들어 있지 않고」(더한 문장은 `measureHelp`의 마지막 `+ "…"` 한 줄로 따로 둔다).
- [ ] **Step 2: 실패 확인 → Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — 전체 `pnpm test`. `grep -rn '응답 시간 기준' ui/src --include='*.ts' --include='*.tsx' | grep -v __tests__` → 정확히 9줄: `ko.ts`의 바꾸지 않은 다섯 줄(`latencyRuleNotice`·`bothRulesNotice`·인쇄 `speed.warn`·`noteDefault`·`noteDefaultMixed` — 줄번호는 앞에 더한 줄만큼 밀린다), `ko.ts`의 새 셋(`latencyBasis.title`·`latencyBasis.settingLabel`·`measureHelp`에 더한 문장), `ui/src/monitor/reasons.ts:12`. `git diff --stat` 에 `ui/src/print`가 없다(인쇄 글자 불변).
- [ ] **Step 5: 커밋** — `docs(ui): 응답 시간 기준에 맞춰 단계 분해 안내 고치기`

---

### Task 10: 라이브 검증(`/live-verify`, orchestrator — 필수: run 생성·리포트 파싱을 바꿨다)

스택: `/live-verify` 1)대로 이 워크트리 바이너리, `ui/dist` 새로 빌드, 격리 DB `/tmp/body-timing-a2.db`, 응답기 `python3 .claude/skills/live-verify/responder.py 9999 50 --body-bytes 1048576 --body-spread-ms 300`. 눈으로 판정하는 단계(스크린샷)는 Opus.

**옛 run 만들기**: 로컬에는 기능 전 DB가 없다. 서버가 옛 run에 쓰는 길은 「`profile_json`에 기준 없음 + `run_metrics_body` 행 0」이므로(`attach_latency_basis`의 첫 검사 — `grep -n 'profile.latency_basis.is_none() && coverage == BodyCoverage::None' crates/controller/src/api/runs.rs`) 그 상태를 직접 만든다: 기준 없이 curl로 run을 만들고 끝난 뒤 `sqlite3 /tmp/body-timing-a2.db "DELETE FROM run_metrics_body WHERE run_id='<id>'"` → `GET /api/runs/{id}/report`에 `"latency_basis"` 키가 없음을 python으로 확인. 같은 방법으로 「기준은 있고 `steps`는 없는」 run: 기준 `header` run의 `run_metrics_body` 행 일부만 지운다(`… WHERE run_id='<id>' AND ts_second = (SELECT MIN(ts_second) FROM run_metrics_body WHERE run_id='<id>')`). 옛 프리셋·옛 스케줄: curl로 기준 없는 profile을 `POST /api/scenarios/{id}/presets`·`POST /api/schedules`로 넣는다. 기능 전 컨트롤러가 직접 만든 행은 보이지 못한다(master 빌드를 돌리지 않음) — RTL(Task 2 (d)·Task 3 (c))과 위 행 조작이 그 자리를 덮는다고 보고에 적는다.

| US | 절차 | 통과 신호 |
|---|---|---|
| US1 | 설정 기본값 그대로 새 실행 창(간단 보기)으로 run → 리포트 | POST 본문 `latency_basis:"body"`(네트워크), 표지 「본문 다 받을 때까지」, 요약 p50 ≥ 350 ms |
| US2 | 그 리포트의 막대 절을 펴고 p50·p95·p99를 바꿔 본다 | 헤더까지 50 ms 이상 100 ms 미만·본문까지 ≥ 350 ms 막대, 본문 쪽 진한 색, 값이 스텝 표 같은 백분위 값과 같다(본문 쪽), 끝 줄 표본 이름 = 표본 줄 |
| US3 | (a) 설정에서 「헤더까지」 → 새 실행 창(접힌 머리 「헤더까지」, 「바꿈」 없음) → 자세히 보기에서 SLO p95 ≤ 200 ms를 걸고 run. (b) 설정을 「본문까지」로 되돌리고 실행 창에서 「헤더까지」를 골라(머리 「헤더까지 · 기본값에서 바꿈」, 간단 보기 칩 +1) 같은 p95 ≤ 200 ms로 run. (c) 실행 창을 다시 열어 기준을 「본문 다 받을 때까지」 그대로 두고 같은 p95 ≤ 200 ms로 run | (a)(b) POST `header`·표지 「헤더까지」·요약 p50이 50 ms 이상 100 ms 미만·판정 통과, (c) POST `body`·표지 「본문 다 받을 때까지」·요약 p95 ≥ 350 ms·판정 미달(같은 기준 값에서 판정이 기준을 따른다) |
| US4(앞 절반) | 위 「옛 run」의 리포트, 「다시 실행」(prefill)·「즉시 재실행」 둘 | 표지 「헤더까지」, 막대 절 없음, prefill 창은 자세히 보기·「헤더까지 · 기본값에서 바꿈」, 즉시 재실행 두 단추의 POST `header`. 뒤 절반(비교 안내)은 plan B |

모든 진입 화면: 새 실행 창 · 프리셋 불러오기(옛 프리셋·이 창에서 저장한 프리셋) · run에서 채우기(옛 run·본문 run의 「다시 실행」 — 목록 행과 상세 화면 `?retry=`) · 새 스케줄·옛 스케줄 편집·스케줄 켜기/끄기 뒤 `GET /api/schedules/{id}`의 기준 · 즉시 재실행 둘 · 설정 바꾼 뒤 실행 창 다시 열기 · 리포트(본문 run / 헤더 run / 옛 run / `steps` 없는 run).

극단값: 스텝 50개(이름 200자, 주소 `http://127.0.0.1:9999/` + 공백 없는 300자) 시나리오로 run(VU 2·20초)을 만들고 막대 절을 편 채 폭 1440·1024·768에서 `browser_evaluate`로 잰다 — 스텝마다 이름 상자 `right` ≤ 막대 묶음 `left`, 값 칸 `scrollWidth <= clientWidth`, 절 `scrollWidth <= clientWidth`, `documentElement.scrollWidth === clientWidth`. 84px 값 칸에 「≥ 60,000 ms」가 들어가는지는 그 칸에 글자를 넣은 탐침 요소로 잰다(60초 응답은 만들지 않는다). DOM 있음만으로 통과시키지 않는다.

마무리: `browser_console_messages({level:"error"})` 0건(Zod 오류 없음), 목업 ①②③과 최종 스크린샷 나란히, `/live-verify` 4) 정리. 결과는 orchestrator가 SDD ledger에 적고, 막힌 것·고치지 않은 것은 roadmap §B에 비용·해소법과 함께(마무리 때).

---

## 이 plan이 끝난 뒤

- plan B(비교 안내·내보내기·인쇄, R20·R22)를 쓰고 검토를 통과한 뒤 구현한다. B가 이어받을 것: 비교 내보내기의 블록(§B109 (2)) · 내보내기 파일명 고정 · README 검증 보고서 그림 다시 찍기(§B109 (1)).
- 머지는 A1·A2·B가 모두 끝난 뒤.
- spec 글 정정(마무리 때, 정정 사유 「버튼 이름이 실제와 다름」): F8·R16의 「「다시 실행」 단추 둘」 → 「즉시 재실행」(`ScenarioRunsPage.tsx:515`)·「동일 설정 즉시 재실행」(`RunDetailPage.tsx:239`). 「다시 실행」이라고 적힌 단추(`ScenarioRunsPage.tsx:497`, `RunDetailPage.tsx:245`)는 실행 창을 연다. 명령: `grep -n '즉시 재실행\|다시 실행' ui/src/pages/ScenarioRunsPage.tsx ui/src/pages/RunDetailPage.tsx`.

### plan B로 넘김 + 사용자 확인 대상 — 「응답 시간 기준」의 옛 뜻

- 지금 「응답 시간 기준」이 판정의 응답 시간 한계(SLO 기준값) 뜻으로 쓰인 글 다섯: `ui/src/i18n/ko.ts:2302`(`compare.latencyRuleNotice`)·`2304`(`compare.bothRulesNotice`)·`3115`(인쇄 비교 `speed.warn` 「두 측정의 응답 시간 기준이 달라 구간을 그대로 비교할 수 없습니다」)·`3759`(인쇄 `noteDefault`)·`3761`(인쇄 `noteDefaultMixed`). 명령: `grep -rn '응답 시간 기준' ui/src --include='*.ts' --include='*.tsx' | grep -v __tests__`(A2 전 6줄 — 이 다섯 + `reasons.ts:12`).
- 제안: 다섯을 「응답 시간 판정 기준」으로. 특히 3115는 plan B의 비교 안내 「응답 시간 기준이 다릅니다」(목업 ④)와 거의 같은 말이 다른 뜻이 된다.
- 걸림: 3115·3759·3761은 인쇄 글이라 바꾸면 블록 없는 옛 run의 인쇄 산출물이 달라진다 — spec R22 「`latency_basis` 블록이 없는 run의 산출물은 바이트가 같다」와 부딪친다. 바꿀지·R22를 어떻게 읽을지는 사용자가 정한다(낱말도).
- `ui/src/monitor/reasons.ts:12` 「응답 시간 기준 스텝 없음」은 화면 글이 아니라 서버 상수 `REASON_LATENCY_STEP_MISSING`(`crates/controller/src/monitor/check.rs:31`)을 그대로 비추는 와이어 값이다(`reasons.ts` 머리 주석 「wire values, not UI copy」). 바꾸려면 서버 상수와 함께 — 모니터는 D2로 이번 범위 밖.

### 사용자 확인 대상 — 목업과 다르게 그린 것(목업 대조 때 함께 본다)

- 기준 고르기·백분위 고르기는 목업 `.seg` 대신 기존 `Segmented` 프리미티브(Task 4·5·6).
- 표지 줄 배지: 목업 모양(`rounded-full`, 글자 `accent-800`)을 따른다 — 같은 화면 표본 줄 배지(`Badge` 프리미티브: `rounded`, 글자 `accent-700`)와 모양·글자색이 다르다(Task 3).
- 막대 절 머리의 「p50」 글자를 뺐다(고르기와 같은 값이 두 번 — Task 4).
- 막대 값 글자는 스텝 표와 같은 수(쉼표 없음, `1240 ms`) — 목업 「1,240 ms」와 다르다(Task 4).
- 설정 칸에 「변경됨」 배지 없음(목업 ③에 없음 — 다른 설정 행과는 다르다, Task 5).

## 요구사항 대응

| 요구 | Task |
|---|---|
| R12 설정의 기본 기준 | 1(저장), 2(읽기 훅), 5(화면) |
| R16 실행 창·스케줄 폼·다시 실행 | 2(스키마 — 프리셋·run·스케줄·켜기/끄기 보존), 6(실행 창: 새·prefill·프리셋·자세히 보기·적용 요약), 7(스케줄 폼), 8(즉시 재실행 둘) |
| R17 설정 화면 칸 | 5 |
| R18 리포트 표지 | 2(리포트 파싱), 3 |
| R19 막대 절 | 4 |
| R21 글은 `ko.ts`·낱말 | 3(공용 글 표), 9 — 옛 뜻 다섯 글은 plan B·사용자 확인(맨 끝) |
| R21-1 「응답 시간 = 헤더까지」 글 고치기 | 9 |
| US1 | 2, 3, 6, 10 |
| US2 | 4, 10 |
| US3 | 1, 5, 6, 7, 10 |
| US4(옛 run 표시) | 2, 3, 8, 10 — 비교 안내는 plan B |
