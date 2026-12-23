# 요청별로 양을 다르게 보내기 D — 리포트 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 요청별 목표로 실행한 run의 리포트에 「요청별 목표와 실제」 절을 더한다. 요청마다 목표와 실제를 한 시간 그림에 겹쳐 보고, 구간별 표와 목표와 다른 까닭을 보고, 같은 내용을 인쇄하고 파일로 받는다.

**Architecture:** 숫자는 A3이 이미 리포트 JSON `request_mix`에 싣는다. 화면은 그것을 읽는 순수 모델(`mixReport.ts`·`mixBins.ts`) 하나를 만들고, 화면 절과 인쇄 절이 그 모델과 SVG 그림 컴포넌트 하나를 함께 쓴다. 서버는 내보내기(XLSX 시트 둘, CSV 하나)만 더한다.

REVIEW-GATE: APPROVED

**Tech Stack:** TypeScript·React·Tailwind·Vitest, 손으로 그리는 SVG. Rust는 `export.rs`·`api/runs.rs`·`app.rs`. 엔진·proto·migration·리포트 JSON 모양은 바뀌지 않는다.

**Spec:** `docs/superpowers/specs/2026-12-22-request-mix-design.md` — D = **R10의 화면·인쇄·내보내기**. 모니터(E)와 비교 화면에 목표를 겹치는 것은 범위 밖.

**시각 기준:** `docs/superpowers/mockups/2026-12-24-mix-report.html`(탭 7개, 실제 run 다섯 개의 값). 문구·색·간격·칸 폭은 이 파일이 정한다. 아래 「plan이 정한 것」에 적은 것만 다르다.

## 사용자 스토리 (US) — spec에서 그대로, D가 맡는 부분

- **US5**: QA가 실행이 끝난 뒤 급증한 순간에 서버가 버텼는지 확인하려고 리포트를 열면 — 성공하면 요청별 목표와 실제 초당 횟수가 한 시간 그림에 겹쳐 보이고, 그 순간의 응답 시간과 오류도 본다.

## Global Constraints

- **다른 방식의 run은 그대로**: `request_mix`도 `flow_starts`도 없는 run의 화면·인쇄·CSV·XLSX는 바뀌지 않는다. 비교 화면과 비교 내보내기도 그대로다.
- **네 숫자의 뜻**: `target` 목표 → `planned` 나갈 수 → `started` 시작한 흐름 × 횟수 → `sent` 보냄. 구간에는 `started`가 없다. 흐름 줄은 run 전체 수만 있다(초별·구간별 없음). 흐름 줄과 시작 줄에는 오류·응답 시간이 없고 **합계에 넣지 않는다**. `errors`는 보낸 것 가운데 오류다.
- **백분위는 화면에서 합치거나 평균 내지 않는다.** 「모든 요청」 줄에는 p95가 없고, 묶은 칸의 p95는 「그 사이 가장 느린 초의 p95」다.
- **원인을 더 추측하지 않는다**(R10). 까닭은 세 차이와 run에 기록된 사실(멈춘 때, 상한, 버린 수)만.
- **값은 정확하게**: 서버 값으로 셈하고 보일 때만 반올림한다. 화면의 목표·나갈 수는 정수로 반올림한 뒤 뺀다(보이는 숫자끼리 뺄셈이 맞게).
- **문구는 `ko.ts`의 새 묶음 `mixReport`**(aria 포함, 인쇄는 `print.mix`). 낱말: 「목표」(「받은」 금지) · 「흐름」(「갈래」 금지) · 「반복」 · 「모든 요청」(「전체 요청」 금지. 표 머리의 「전체」는 실행 전체라는 뜻) · 「로그인」·「≈」 금지. 조사는 `josa()`. 문장은 `i18n/lineParts.ts`의 `LinePart[]`로 만든다(굵은 자리가 있다).
- **이름은 끝까지 볼 수 있다**: 줄이는 자리는 `truncate` + `title`, 문장·표 이름은 `word-break: keep-all` + `overflow-wrap: anywhere`. 이름을 객체 키로 쓰지 않는다(배열·`Map`).
- **응답 시간 글자**: `latencyUnitText(latencyShown(Math.floor(us / 1000), us))` — 「60 ms」, 1ms 미만은 µs, 60초 칸은 「≥ 60,000 ms」. 값이 없으면 「–」. 인쇄는 `print/format.ts`의 `fmtMs(us / 1000)` — 다른 인쇄 표와 같은 꼴이라 210,000µs가 「0.21초」다(목업의 「210ms」와 다르다).
- **큰 배열에 `Math.max(...arr)`·`push(...arr)` 금지**: 초별 줄은 하루 run이면 요청마다 86,400개다. 반복문으로 센다.
- 색: 요청은 `run/mix/mixPlan.ts`의 `MIX_COLORS` 7개와 `MIX_OTHER_COLOR`, 목표 점선 `#0f172a`, 오류 막대 `#dc2626`. 색이 붙는 요청은 `shownRows(요청 줄, 줄별 목표)`로 고른다(실행 창과 같은 규칙). 나머지는 토큰 클래스. 그림은 인쇄도 쓰므로 Tailwind 클래스가 아니라 SVG 속성으로 칠한다.
- 변명 주석 금지(working-rules §7).
- **코드 편집은 Edit·Write 도구로 한다.** `tdd-guard` 때문에 **테스트 편집이 먼저**다.
- **커밋·게이트**: 루트 CLAUDE.md(파이프 금지 · `--no-verify` 금지 · 메시지는 `-F` · 커밋 전 `git diff --cached --name-only`, 뒤 `git log -1`). task마다 `cd ui && pnpm lint && pnpm test && pnpm build`가 녹색인 커밋 하나. Rust를 고친 task는 cargo 게이트도(커밋 훅이 돈다, 600000ms). 커밋 메시지 끝 두 줄은 세션의 attribution 안내대로.
- 회귀를 막는 테스트는 되돌려 확인한다(고의로 되돌림 → 실패 → 원복 → 통과). 아래에 「되돌려 확인」으로 표시했다.

## 사용자가 정한 것 (2026-12-24, 목업을 보고)

1. 그림은 「하나씩 크게」와 「모두 작게」를 **둘 다** 둔다(전환 단추, 처음은 「하나씩 크게」).
2. 구간이 5개를 넘으면 전체·가장 몰린 구간·오류가 가장 많은 구간만 보이고 단추로 모두 편다.
3. 인쇄에 싣는 것: 문장 + 요청별 표 + 구간별 합 표 + 작은 그림 여섯 + (5% 넘게 다르면) 까닭 표. 요약본은 문장만.
4. 내려받기: XLSX 시트 둘 + 「요청별 목표 CSV」.

## 목업에서 정하지 않아 plan이 정한 것 (마무리 때 §B (0) 확인 대기)

- **실제 선이 끝나는 곳**은 마지막 응답이 아니라 실행이 끝난 때다. `total` = 한 번의 길이 × 반복, `last` = 기록이 있는 마지막 초 + 1, `ran` = `ceil((ended_at − started_at_ms) / 1000)`. `end` = `max(last, min(total, ran))`. 그 앞의 기록 없는 초는 0이다. 끝난 모양과 상관없이 `ran ≥ total`이거나, `completed`이고 `ran ≥ total − 5`면 끝까지 돈 run(`full`)으로 보고 `end = max(last, total)`.  `ended_at`이 없으면 `ran = total`.
- **끝난 모양** `ending`: `full`(위) · `aborted` · `failed` · `early`(완료됐지만 5초 넘게 일찍 — 데이터 소진 등). 글이 다르다(아래 문구).
- **부하가 시작되지 않은 run**(`started_at_ms`가 없음)은 `loadStarted` 거짓, `end` 0, `reached` 거짓이다. 문장이 따로 있고(아래 문구), 까닭의 멈춘 때 글을 붙이지 않고, 그림은 화면에도 인쇄에도 없다. 요청 줄이 하나도 없는 run은 부하가 시작되지 않았어도 아래의 시작 횟수 문장을 쓴다(M = 0).
- **「이르기 전에」 문장**은 `end`가 그 구간의 첫 시작 이하일 때만 쓴다. 이르렀는데 하나도 못 보냈으면 보통 문장에서 응답 시간 절을 뺀다. 통과한 요청이 없어 p95가 없을 때도 응답 시간 절만 뺀다.
- **묶은 칸의 목표도 그 칸의 평균**이다(시점 사이 넓이를 정확히 적분). 순간 최고값으로 그리면 좁은 봉우리에서 다 보낸 run이 모자라 보인다. 한 칸이 1초일 때만 시점을 잇는 꺾은선을 그린다. 읽는 줄의 목표는 언제나 그 칸의 평균이다.
- **칸은 `total`과 `end`에서도 끊는다**: `total` 뒤에 온 응답은 따로 칸을 이루고 목표가 없다(「끝난 뒤 도착한 응답」). 폭 5초·`end` 13·`total` 20이면 `[0,5) [5,10) [10,13) [13,15) [15,20)`이고, 앞 셋은 목표와 실제가, 뒤 둘은 목표만 있다(「멈춘 뒤」). 그래서 가리킨 시각의 칸은 폭으로 나누지 않고 `from`·`to`로 찾는다.
- **칸 폭 목록**은 `1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 3600, 7200, 21600, 43200, 86400`초. 상한 2,678,400초를 가장 좁은 그림(작은 그림 300px, 가로 246칸)에 그려도 21,600초에서 멈춘다.
- **옅게 보는 다른 요청**은 목표가 큰 12개까지. 다른 요청이 12개를 넘으면 글자를 「목표가 큰 요청 12개도 옅게 보기」로 바꾼다.
- **시점 세로선**: 반복 하나가 24px보다 좁으면 시점 선과 이름을 그리지 않고 반복 경계만, 반복 경계 사이가 6px보다 좁으면 경계도 그리지 않는다. 몇 번째 반복인지는 읽는 줄이 말한다.
- **홀로 남은 p95**(앞뒤 칸에 값이 없음)는 칸 폭만큼의 선분으로 그린다. 길이 0인 선은 PDF에서 사라진다. 실제 선도 같다.
- **볼 시각 슬라이더**는 초가 아니라 칸 번호로 움직이고(화살표 한 번 = 칸 하나) `aria-valuetext`가 읽는 줄의 글이다.
- **응답 시간 표본을 바꾸면**(실패한 요청만 등) p95도 그 표본이다. 제목 옆에 다른 절과 같은 `SampleTag`를 달고 p95 안내 글의 앞 문장을 바꾼다.
- **요청 줄이 하나도 없는 run**(흐름 줄·시작 줄만): 그림과 합계 줄이 없다. 문장은 「목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 N번 가운데 M번 시작했습니다.」
- **비율 글자**는 새 함수 `shareText`: 0이면 「0%」, 0.1% 미만이면 「0.1% 미만」, 반올림하면 100%지만 모두는 아니면 「99.9% 초과」, 그 밖은 소수 한 자리(뒤 0은 버림). 목업의 「0.1% 미만」을 따르되, 다른 표의 `<0.1%`는 그대로 둔다.
- **요청 이름**은 첫 스텝 이름. 합친 줄은 표에 「스텝 N개를 합침」, 그 밖의 한 줄 자리(칩·문장·까닭·인쇄·파일)에서는 「이름 외 N개」. 이름이 같은 줄이 둘 이상이면 문장·칩에서는 주소를 괄호로 덧붙인다.
- **주소**는 화면에서는 `stepMeta`의 것(환경 값이 채워진 주소), 인쇄에서는 단계별 표의 `requestLine`(가린 주소), 파일에서는 실행 설정에 적힌 주소(변수가 든 채)다. 찾지 못하면 비운다.
- **넓은 표**(줄 × (구간 + 1) > 400칸)는 실행 창의 `useGridWindow`로 보이는 칸만 그린다. 이름 칸과 「전체」 칸은 모든 줄에 늘 그린다 — 줄 높이가 거기서 정해져 스크롤 위치가 튀지 않는다(요청 줄의 칸은 어느 구간이나 네 줄이다).
- **차이 글자**는 목업의 `sg`처럼 늘면 `+`, 줄면 U+2212 `−`, 천 단위 쉼표.
- **흐름별 시작 횟수**는 요청별 목표가 없는 흐름 run에서도 같은 자리에 접힌 한 줄로 보인다. 인쇄에는 싣지 않는다.
- **파일**: 흐름 줄·시작 줄은 요청 줄 뒤에 이름 끝 「 (시작 횟수)」로 넣고 `url`·오류·응답 시간 칸을 비운다. 흐름 줄은 구간별 `sent`도 빈칸이다. 시점 이름이 없으면 「시점 N」. 새 시트에는 행 한도 가드를 두지 않는다 — 줄은 저장할 때 200 × 100으로 묶이고(`MAX_ROWS`·`MAX_POINTS`) 부하기 입력에 비례하지 않는다.
- **인쇄 순서**: 단계별 결과의 안내 뒤, 통계 절 앞(번호 3). 요약본은 지표 칸(계단 run이면 계단 문장) 뒤에 문장 하나.
- **인쇄 숫자 검사기**(`just verify-print`)는 새 절을 검사하지 않는다. 검사하지 않는 것의 목록에 적는다.

## 문구 (`ko.mixReport`, byte-exact — 목업에 있는 글은 목업대로, 여기 있는 것이 우선)

| 자리 | 글 |
|---|---|
| 제목 | `요청별 목표와 실제` |
| 구간 이름 | `시작 → {뒤}` · `{앞} → {뒤}` · `처음부터 끝까지` (이름 없는 시점은 기존 `ko.mixRun.pointName(n)`) |
| 문장, 보통 | `요청이 가장 몰린 구간은 「{구간}」입니다. 이 구간에서 목표 {T}번 가운데 {N}번을 보냈고 오류는 {e}번({비율})입니다.` / 오류 0 → `… 보냈고 오류는 없습니다.` 구간이 하나면 앞 문장과 「이 구간에서 」를 뺀다 |
| 문장, 응답 시간 | ` 응답이 가장 느린 요청은 「{이름}」이고 p95는 {값}입니다.` |
| 문장, 다른 구간의 오류(전체 오류 > 이 구간 오류일 때만) | `mostErrors`가 있으면 ` 실행 전체의 오류는 {A}번이고, 「{구간}」 구간에 {M}번으로 가장 많습니다.`, 그 구간이 전부면 ` 실행 전체의 오류는 {A}번이고, 모두 「{구간}」 구간에서 났습니다.` · `mostErrors`가 null이면 ` 실행 전체의 오류는 {A}번입니다.` |
| 문장, 이르지 못함 | `요청이 가장 몰리는 구간 「{구간}」에 이르기 전에 실행이 멈췄습니다. 전체 목표 {T}번 가운데 {N}번을 보냈습니다.` (`early`면 `멈췄습니다` → `끝났습니다`) |
| 문장, 부하가 시작되지 않음 | `부하가 시작되기 전에 실행이 끝났습니다. 목표 {T}번 가운데 0번을 보냈습니다.` |
| 그림 읽는 줄 | `{r}번째 반복 · {시각}`(반복 1이면 시각만) · `목표 초당 {v}번` · `실제 초당 {v}번` · `오류 초당 {v}번` · `p95 {값}` · `멈춘 뒤`(`early`면 `끝난 뒤`) · `끝난 뒤 도착한 응답` |
| 까닭, 멈춘 때 | aborted ` 실행을 {시각}에 중단해서 그 뒤의 몫도 여기 들어 있습니다.` · failed ` 실행이 {시각}에 실패로 끝나서 그 뒤의 몫도 여기 들어 있습니다.` · early ` 실행이 {시각}에 일찍 끝나서 그 뒤의 몫도 여기 들어 있습니다.` |
| p95 안내 앞 문장 | `p95는 통과한 요청의 응답 시간입니다.` · `p95는 실패한 요청의 응답 시간입니다.` · `p95는 모든 요청의 응답 시간입니다.` |
| 시작 줄 묶음 | `요청 수를 셀 수 없는 시나리오` / `합계에 넣지 않습니다.` |
| 내려받기 | `요청별 목표 CSV` / 도움말 `요청마다 구간마다의 목표·보낸 수·오류·p95. XLSX에는 요청마다 한 줄인 시트도 함께 들어갑니다.` |

## Review Focus

1. **하루 넘게 돈 run**: 요청마다 초별 줄이 86,400개라 화면이 멈추거나 「Maximum call stack」으로 하얘진다 → Task 2 `a_day_of_seconds_is_binned`.
2. **부하가 시작되기 전에 끝난 run**(시작 시각 없음, 초별 줄 없음, 모두 0): `NaN`·`Infinity`·「−0」이 보인다 → Task 2 `nothing_was_sent`, Task 3 `a_run_that_never_started_shows_zeros`.
3. **목표가 0인 요청이나 구간**: 0으로 나눠 비율이 깨지거나 모든 차이가 노랗게 된다 → Task 2 `zero_target_has_no_ratio`.
4. **이름이 같은 요청 둘, 빈칸 없는 긴 이름**: 문장이 어느 요청인지 말하지 못하고 표가 옆으로 터진다 → Task 2 `same_names_are_told_apart`, 폭은 Task 7 라이브.
5. **다른 run의 리포트로 옮기거나 응답 시간 표본을 바꿀 때**: 앞 run에서 고른 줄 번호·펼침이 남아 없는 줄을 읽는다 → Task 3 `another_run_starts_fresh`, Task 4 `changing_the_sample_keeps_the_chosen_request`.

---

## 파일 지도

| 파일 | 할 일 | task |
|---|---|---|
| `crates/controller/src/api/runs.rs` · `app.rs` | `BasisBlock::NameAndMix`, CSV 경로 | 1 |
| `crates/controller/src/export.rs` | 시트 둘, CSV | 1 |
| `ui/src/report/mixReport.ts`(새) | 줄·구간·문장·까닭 — 화면과 인쇄가 함께 읽는 모델 | 2 |
| `ui/src/report/mixBins.ts`(새) | 시간 칸, 목표 넓이, 시점 선 | 2 |
| `ui/src/components/report/mix/{MixReportSection,MixResultTable,MixReasons,MixFlowStarts}.tsx`(새) | 절·표·까닭·흐름별 시작 횟수 | 3 |
| `ui/src/components/report/ReportView.tsx` · `ui/src/api/client.ts` | 절 앉히기, 내려받기 항목 | 3 |
| `ui/src/components/report/mix/{MixPicture,MixRequestChart}.tsx`(새) | 그림(크게) | 4 |
| `ui/src/components/report/mix/MixSmallCharts.tsx`(새) | 그림(모두 작게)과 전환 | 5 |
| `ui/src/print/mixPrint.ts` · `print/components/MixPrint.tsx`(새) · `buildPrintDoc.ts` · `PrintDocument.tsx` · `print.css` · `scripts/verify-print/src/report.mjs` | 인쇄 | 6 |
| `ui/src/i18n/ko.ts` | 문구 | 2–6 |

`ui/src/report/`는 화면과 인쇄가 함께 쓰는 순수 모듈의 자리다(`sampleView.ts`). 기존 `components/run/mix/MixChart.tsx`는 `MixDraft`에 묶여 있어 다시 쓰지 않는다.

**테스트가 함께 쓰는 리포트** `ui/src/report/__tests__/mixFixture.ts`(Task 2가 만든다): `mixReportFixture(over?)`.

- 시점 `평상시` 0초 `[10, 1]` · `오픈` 10초 `[10, 5]` · `마감` 20초 `[10, 21]`, 길이 20초, 반복 1, `started_at_ms` 1,000,000, `ended_at` 1,020,000, `completed`.
- 줄 0 「목록 조회」(스텝 하나): 목표·나갈 수 200, 시작 200, 보냄 200, 오류 0, p95 40,000µs. 초별: 20초 모두 보냄 10, p95 40,000.
- 줄 1 「구매하기」(스텝 하나): 목표·나갈 수 160, 시작 155, 보냄 150, 오류 6, p95 210,000µs. 초별: 0초는 기록 없음 · 1–6초 보냄 3 · 7–9초 보냄 4(1–9초 p95 90,000) · 10–19초 보냄 12, p95 210,000 · 14–19초에 오류 1씩.
- 구간 `0→1`(0–10초): 목표 100·30, 보냄 100·30, 오류 0·0, p95 40,000·90,000. 구간 `1→2`(10–20초): 목표 100·130, 보냄 100·120, 오류 0·6, p95 40,000·210,000.
- 도우미 `stoppedAt(fixture, 초, status, ranMs)`: 두 줄의 초별 줄을 그 초 앞까지만 남기고 `ended_at`을 `started_at_ms + ranMs`로 바꾼다. 줄·구간의 합은 테스트가 필요하면 직접 준다.

---

### Task 1: 서버 내보내기

**Files:** Modify `crates/controller/src/{export.rs,app.rs}`, `crates/controller/src/api/runs.rs`(`BasisBlock` 2087, `match block` 2130, 붙이는 조건 2447, `report_xlsx` 2692, 새 핸들러는 `report_stairs_csv` 2719 뒤). Test `export.rs` 인라인, `tests/export_routes_test.rs`, `tests/report_test.rs`.

**Interfaces — Produces:** `GET /api/runs/{id}/report-request-mix.csv`(파일 이름 `run-{id}-request-mix.csv`, `request_mix`가 없는 run은 404, 끝나지 않은 run은 계단 CSV와 같은 거절).

```rust
// api/runs.rs — 기준 이름과 request_mix만 붙인다. report_xlsx와 새 CSV만 쓴다.
BasisBlock::NameAndMix
// export.rs
pub fn report_to_request_mix_csv(report: &ReportJson) -> Option<Vec<u8>>;
fn write_request_mix_sheets(wb: &mut Workbook, report: &ReportJson, mix: &MixReport); // Stairs 뒤, 반대 기준 시트 앞
```

열: 「Request mix」 = `request,url,target,planned,started,sent,errors,mean_ms,p50_ms,p95_ms,p99_ms` · 「Request mix segments」와 CSV = `request,segment,start_s,end_s,target,planned,sent,errors,p95_ms`. CSV와 둘째 시트는 같은 함수가 만든 줄을 쓴다. 목표·나갈 수는 소수 셋째 자리로 반올림(뒤 0 없음), 시간은 `ms3`. 주소는 `report.run.profile["request_mix"]["rows"][k]["steps"][0]["url"]`(스냅샷의 줄은 설정의 줄과 순서가 같다 — `crates/engine/src/request_mix/plan.rs`가 `kinds` 순서로 만든다). 사용자 글자는 `csv_text`·`put_text`로. CSV 끝에 계단 CSV처럼 `append_latency_basis_block`.

- [ ] **Step 1: 실패 테스트**
  - `request_mix_csv_rows`(export 인라인): 줄 = 요청 「=odds」(스텝 둘을 합침)와 흐름 줄 「보기만」. 구간 둘(`from` 없음 → `to` 0 이름 「마감」, `0 → 1` 이름 없음). 단언: 머리 줄이 위 열과 같다 · 첫 구간의 요청 칸(목표 100.12345, 나갈 수 99.5, 보냄 97, 오류 3, p95 1,500µs)이 `'=odds 외 1개,시작 → 마감,0,10,100.123,99.5,97,3,<ms3(1500)>` · 둘째 구간 이름 `마감 → 시점 2` · 흐름 줄은 `보기만 (시작 횟수)`이고 `sent`·`errors`·`p95_ms`가 빈칸.
  - `request_mix_sheets`(export 인라인, calamine): 두 시트가 있고 순서가 Stairs 자리 뒤 · 첫 시트의 `url`이 실행 설정의 것 · 통계 네 칸이 ms · `request_mix`가 없으면 두 시트가 없고 시트 이름 목록이 전과 같다.
  - `request_mix_csv_route`(`export_routes_test.rs`): 요청별 run 200·파일 이름·첫 줄, 보통 run 404, 실행 중 run은 계단 CSV와 같은 상태 코드.
  - `name_and_mix_attaches_only_the_mix`(`report_test.rs`): `NameAndMix`면 `request_mix`는 `Attach`와 같고 `latency_basis`는 `NameOnly`와 같고 `worker_health`는 `None`. 기존 `request_mix_block_only_on_the_report_screen_path`의 `NameOnly`·`Skip` 단언은 그대로 통과해야 한다(이름은 `request_mix_block_skips_paths_that_do_not_show_it`으로).
- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-controller request_mix`
- [ ] **Step 3: 구현** — `BasisBlock`의 설명 주석도 맞춘다. `report_xlsx`만 `NameAndMix`로 바꾼다(CSV·인사이트·계단·비교는 `NameOnly` 그대로).
- [ ] **Step 4: 통과 + 되돌려 확인** — `report_xlsx`를 `NameOnly`로 되돌리면 경로 테스트가 실패해야 한다. `request_mix_csv_route`에 XLSX 응답이 「Request mix」 시트를 갖는다는 단언을 함께 둔다.
- [ ] **Step 5: 커밋** — `feat(controller): 요청별 목표를 XLSX와 CSV로 내려받기 (request-mix D)`

---

### Task 2: 읽기 모델

**Files:** Create `ui/src/report/mixReport.ts`, `ui/src/report/mixBins.ts`, `ui/src/report/__tests__/{mixFixture.ts,mixReport.test.ts,mixBins.test.ts}`. Modify `ui/src/i18n/ko.ts`.

**Interfaces — Produces:**

```ts
// mixReport.ts
export type MixNumbers = {
  target: number; planned: number;
  sent: number | null;              // null = 세지 않음(흐름 줄의 구간)
  errors: number | null;            // null = 흐름 줄·시작 줄
  p95Us: number | null;
};
export type MixRowView = MixNumbers & {
  index: number;                    // request_mix.rows의 번호. 색·고르기의 열쇠
  kind: "request" | "flow" | "start";
  name: string;                     // 첫 스텝 이름 · 흐름 이름 · 「시나리오 시작」
  label: string;                    // 한 줄 자리의 이름(「외 N개」, 이름이 같으면 주소를 덧붙임)
  merged: number;                   // 합친 스텝 수(아니면 1)
  address: string | null;
  started: number;
};
export type MixSegmentView = { index: number; name: string; start: number; end: number; cells: MixNumbers[] }; // cells[row.index]
export type MixEnding = "full" | "aborted" | "failed" | "early";
export type MixReportModel = {
  rows: MixRowView[]; requests: MixRowView[]; others: MixRowView[];   // others = 흐름 줄 + 시작 줄
  segments: MixSegmentView[];
  busiest: number;                  // 초당 목표 합이 가장 큰 구간(같으면 앞). 요청 줄이 없으면 0
  mostErrors: number | null;        // busiest보다 오류가 많은 구간 가운데 가장 많은 것(같으면 앞). 없으면 null
  loadStarted: boolean;             // request_mix.started_at_ms가 있나
  reached: boolean;                 // busiest에 이르렀나
  total: number; end: number; ending: MixEnding; repeat: number; length: number;
  dropped: number;
  slots: number | null;             // run.profile(unknown)의 max_in_flight — 숫자일 때만. ProfileSchema.parse 금지(던진다)
};
export type MixSource = Pick<Report, "request_mix" | "run" | "dropped">;
/** request_mix가 없거나 줄·구간이 비면 null. */
export function mixReportModel(report: MixSource, addressOf: (stepId: string) => string | null): MixReportModel | null;
export function sumCells(cells: MixNumbers[]): { target: number; sent: number; errors: number };
export function shareText(part: number, whole: number): string;
export const difference = (n: { target: number; sent: number }): number => n.sent - Math.round(n.target);
export const isFar = (diff: number, target: number): boolean => diff !== 0 && Math.abs(diff) > target * 0.05;
export function leadParts(m: MixReportModel, latencyText: (us: number) => string): LinePart[]; // 화면과 인쇄의 응답 시간 꼴이 다르다
export type MixReason = { row: MixRowView; target: number; unmatched: number; notStarted: number; cut: number | null };
/** |보냄 − 목표| > 1 또는 |나갈 수 − 목표| > 1인 줄, 줄 순서. cut은 흐름 줄·시작 줄이면 null. */
export function mixReasons(m: MixReportModel): MixReason[];
export const anyFar = (reasons: MixReason[]): boolean; // isFar(보냄 차이) 또는 isFar(unmatched)
export function reasonNotes(m: MixReportModel, reasons: MixReason[]): { title: string; text: string }[];

// mixBins.ts
export type MixBin = { from: number; to: number; target: number | null; sent: number | null; errors: number | null; p95Us: number | null };
export type MixBins = { width: number; bins: MixBin[] };
/** 줄 하나의 [from, to)초 목표 넓이. 반복을 넘어가도 정확하다. total 밖은 0. */
export function targetArea(mix: ReportRequestMix, row: number, from: number, to: number): number;
/** total ÷ 폭이 columns를 넘지 않는 가장 좁은 폭. end·total에서 끊기는 칸은 세지 않는다. */
export function binWidth(total: number, columns: number): number;
export function mixBins(mix: ReportRequestMix, m: MixReportModel, row: number, columns: number): MixBins;
export function binAt(b: MixBins, t: number): number; // t가 든 칸 번호, 밖이면 가까운 끝
/** 한 칸이 1초일 때의 목표 꺾은선. 반복 경계는 같은 시각의 점 둘. */
export function targetCorners(mix: ReportRequestMix, row: number): { t: number; v: number }[];
export type MixMark = { t: number; kind: "repeat" | "peak" | "point"; label: string | null };
export function mixMarks(mix: ReportRequestMix, m: MixReportModel, plotWidth: number, small: boolean): MixMark[];
```

- [ ] **Step 1: 실패 테스트 `mixReport.test.ts`**(문장은 `partsText`로 견주고 `latencyText`는 화면 것을 넘긴다)
  - `lead_of_the_busiest_segment`: 픽스처 → `요청이 가장 몰린 구간은 「오픈 → 마감」입니다. 이 구간에서 목표 230번 가운데 220번을 보냈고 오류는 6번(2.7%)입니다. 응답이 가장 느린 요청은 「구매하기」이고 p95는 210 ms입니다.`
  - `lead_mentions_errors_elsewhere`: 앞 구간 오류 9(줄 1 전체 15) → 끝에 ` 실행 전체의 오류는 15번이고, 「평상시 → 오픈」 구간에 9번으로 가장 많습니다.` · 뒤 구간 오류 0, 앞 9(전체 9) → `… 오류는 없습니다. …`와 ` 실행 전체의 오류는 9번이고, 모두 「평상시 → 오픈」 구간에서 났습니다.` · 앞 구간 오류 2(전체 8) → `mostErrors` null, 끝에 ` 실행 전체의 오류는 8번입니다.` · 앞 구간도 6(전체 12) → `mostErrors` null
  - `lead_before_the_busiest_segment`: `aborted`, `ended_at` 1,008,000, 초별 줄 8개, 보냄 80·20 → `요청이 가장 몰리는 구간 「오픈 → 마감」에 이르기 전에 실행이 멈췄습니다. 전체 목표 360번 가운데 100번을 보냈습니다.` `ended_at` 1,010,000이면 여전히 이 문장(끝 = 시작), 1,010,001이면 보통 문장.
  - `one_segment_lead`: 시점 하나 → `목표 …`로 시작. `only_starts_lead`: 시작 줄 하나(목표 20, 시작 18)만 → `목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 20번 가운데 18번 시작했습니다.` 같은 run이 `started_at_ms` 없이 시작 0이면 `… 목표 20번 가운데 0번 시작했습니다.`(「부하가 시작되기 전에」 문장이 아니다).
  - `ending_and_end`: `stoppedAt(14, completed, 15_000)` → `full`, `end` 20 · `(14, completed, 14_900)`(올림 15) → `full` · `(14, completed, 14_000)` → `early`, `end` 14 · `(13, aborted, 12_300)` → `aborted`, `end` 13 · `(12, failed, 12_300)`(마지막 초에 기록 없음) → `end` 13 · `(20, aborted, 20_000)` → `full` · 자리 22인 초에 기록이 있는 끝까지 돈 run → `end` 23.
  - `reasons_add_up`: 픽스처 줄 1 → `{ target: 160, unmatched: 0, notStarted: -5, cut: -5 }`, 합이 `150 − 160`. 줄 0은 없다. 나갈 수 159.6·시작 160·보냄 160이면 목록에 없다(차이 1 이하).
  - `reason_notes_follow_the_facts`: 버린 수 0이면 상한 문장이 없다 · 버린 수 5·상한 60이면 ` 동시 요청 상한(60개)이 모두 쓰이고 있어 시작하지 못한 것이 5번입니다.` · `ending`마다 멈춘 때 문장.
  - `zero_target_has_no_ratio`: 목표 0·보냄 0 → 차이 0(`Object.is(d, -0)`이 거짓), `isFar` 거짓, `shareText(0, 0)` = `0%` · 목표 0·보냄 3 → `isFar` 참.
  - `share_text`: `(6, 220)` `2.7%` · `(1, 5000)` `0.1% 미만` · `(4999, 5000)` `99.9% 초과` · `(5000, 5000)` `100%` · `(1, 10)` `10%`.
  - `same_names_are_told_apart`: 두 줄 이름이 「조회」, 주소 `GET /a`·`GET /b` → `label`이 `조회 (GET /a)`·`조회 (GET /b)`, `name`은 그대로. 합친 줄(스텝 셋)은 `조회 외 2개`.
  - `nothing_was_sent`: `started_at_ms` 없음, 모든 보낸 수·시작 수 0, 초별 줄 없음, `failed` → 문장이 `부하가 시작되기 전에 실행이 끝났습니다. 목표 360번 가운데 0번을 보냈습니다.`, 까닭 설명에 「실패로 끝나서」가 없다, 모델에 `NaN`·`Infinity`가 없다(모델을 훑는 도우미로, `JSON.stringify` 글자 검색으로 하지 않는다). `rows: []`면 null.
- [ ] **Step 2: 실패 테스트 `mixBins.test.ts`**
  - `target_area_is_exact`: 줄 1의 `[0,10)` 30 · `[10,20)` 130 · `[5,15)` 65 · 반복 2에서 `[15,25)` 95 · `[20,30)` 30 · `[40,50)` 0 · 시점이 하나면 값 × 초 · 첫 시점이 5초(값 4)면 `[0,5)` 20.
  - `bin_width_steps`: `(1200, 1018)` 2 · `(20, 1018)` 1 · `(1300, 258)` 10 · `(2_678_400, 246)` 21600.
  - `full_run_bins`: 폭 1, 20칸, 줄 1의 9번 칸 목표가 4.8, 기록 없는 0번 칸은 `sent` 0·`p95Us` null.
  - `spike_fully_sent_is_not_short`: 폭 5가 되는 길이, 3초짜리 봉우리에서 초마다 목표 넓이만큼 보냄 → 모든 칸에서 `target`과 `sent`의 차이가 1e-9 이하. 되돌려 확인: 목표를 칸 가운데 순간값으로 바꾸면 실패.
  - `stopped_run_bins`: `stoppedAt(13, aborted, 12_300)`, 폭 5가 되는 칸 수(4) → 칸의 `from`·`to`가 위의 다섯과 같고, `[10,13)`은 목표 22.2 ÷ 3·`sent` 12, 뒤 둘은 `sent` null·`target` 있음.
  - `late_answers_have_their_own_bin`: `end` 23, `total` 20 → 20에서 끊기고 뒤 칸은 `target` null.
  - `p95_of_a_bin_is_the_slowest_second`: `[90_000, 없음, 210_000]` → 210,000.
  - `a_day_of_seconds_is_binned`: 길이 200초 × 반복 1,000, 초별 줄 200,000개(초마다 10), 1,018칸 → 던지지 않고 폭 300, 칸 667개, `sent × (to − from)`의 합이 2,000,000.
  - `marks_thin_out`: 너비 1000·반복 1 → 시점 셋 모두 이름이 있고 합이 가장 큰 「마감」이 `peak` · 이름이 겹치는 자리는 `label` null · 반복 100(한 번 10px) → `repeat`만 99개 · 반복 1,000 → 빈 배열 · `small`이면 `peak`과 `repeat`만, 이름 없음.
- [ ] **Step 3: 실패 확인** — `cd ui && pnpm test mixReport mixBins`
- [ ] **Step 4: 구현** — `targetArea`는 한 번의 넓이를 시점까지 누적해 두고 `몇 번 × 한 번의 넓이 + 나머지`로 셈한다(반복 수에 비례하지 않게). 초의 자리 = `ts_second − floor(started_at_ms / 1000)`, 음수면 0번 초에 넣는다. 이름 폭은 목업 `vl()`의 어림(넓은 글자 12.5, 좁은 글자 7)을 쓴다.
- [ ] **Step 5: 통과 + UI 게이트 + 커밋** — `feat(ui): 요청별 목표 리포트의 읽기 모델 (request-mix D)`

---

### Task 3: 절·표·까닭·내려받기

**Files:** Create `ui/src/components/report/mix/{MixReportSection,MixResultTable,MixReasons,MixFlowStarts}.tsx`, `ui/src/components/report/mix/__tests__/MixReportSection.test.tsx`. Modify `ReportView.tsx`(`StairResultSection` 줄 323의 위, 내려받기 262–297), `ui/src/api/client.ts`(359 뒤), `ko.ts`. Test `ReportView.test.tsx`, `ui/src/api/__tests__/schemas.requestMixReport.test.ts` 옆의 주소 테스트.

**Interfaces — Consumes:** Task 2 전부. **Produces:**

```tsx
export function MixReportSection(p: {
  report: Report;
  stepMeta: Map<string, { id: string; name: string; method: string; url: string }>;
  scenario: Scenario | null;      // 목표 없는 요청의 이름을 찾는 데만. 읽지 못하면 null
}): JSX.Element | null;           // request_mix 모델도 flow_starts도 없으면 null
export function MixResultTable(p: {
  model: MixReportModel; selected: number | null; onSelect: (row: number) => void;
  sampleHint: string; uncounted: string[]; colorOf: (row: number) => string;
}): JSX.Element;
api.reportRequestMixCsvUrl(runId: string): string;
```

`ReportView`는 `<MixReportSection key={report.run.id} …/>`로 앉힌다. 고른 줄 번호는 `MixReportSection`이 든다(처음 값: 오류가 가장 많은 요청, 없으면 `|차이|`가 가장 큰 요청, 같으면 앞). Task 4 전에는 이름을 눌러도 표의 줄만 바뀐다. 목표 없는 요청 = `mixTable(scenario).steps` 가운데 `uncounted`가 `if`·`while`이고 어느 `steps` 줄에도 없는 것(`never`는 넣지 않는다 — 나가지 않는 요청이다).

- [ ] **Step 1: 실패 테스트**
  - `shows_target_and_sent_per_segment`: 픽스처 → 「구매하기」 줄의 「오픈 → 마감」 칸에 `120번`·`목표 130 · −10`·`오류 6 (5%)`·`p95 210 ms`, 노란 클래스가 있다. 「목록 조회」의 같은 칸은 `목표 100`만(차이 글자 없음). 「모든 요청」 줄의 전체 칸 `350번`·`목표 360 · −10`이고 노랗지 않다.
  - `many_segments_start_folded`: 구간 11개, 몰리지 않은 구간 하나에 오류가 가장 많음 → 머리 칸 넷(요청·전체·몰린 구간·오류 구간), 「모든 구간 보기 (11개)」를 누르면 13, 단추는 「구간 줄여 보기」와 `aria-expanded="true"`. 오류가 몰린 구간에 가장 많으면 머리 칸 셋. 구간 5개면 단추가 없다.
  - `one_segment_has_no_segment_columns`: 제목 「요청별 결과」, 머리 칸 둘.
  - `flow_rows_stay_out_of_the_sum`: 흐름 줄이 있으면 묶음 줄 문구, 구간 칸은 목표만, 합계는 요청 줄만. 되돌려 확인.
  - `uncounted_requests_are_named`: `if` 안의 http 스텝 하나 → 목표가 없는 요청 문장에 그 이름. 시나리오를 읽지 못하면 문장이 없다.
  - `reasons_open_only_when_far`: 픽스처(−10은 160의 5% 초과) → 펼쳐져 있고 칸이 `160`·`–`·`−5`·`−5`·`150` · 차이를 −3으로 바꾸면 접힌 단추 `목표와 다른 까닭 · 가장 큰 차이는 구매하기 −3번` · 모두 같으면 `모든 요청이 목표만큼 나갔습니다(차이 1번 이하).`
  - `many_reasons_show_five`: 7줄(차이 −2 −30 −4 −50 −6 −7 −80) → 차이가 큰 순서로 −80 −50 −30 −7 −6인 요청 다섯과 「모두 보기 (7개)」. 누르면 일곱을 줄 순서로, 단추는 「차이가 큰 5개만 보기」.
  - `flow_starts_without_targets`: `flow_starts`만 있는 run → 접힌 한 줄 `흐름별 시작 횟수 · 흐름 2개, 모두 40번`만 있고 「요청별 목표와 실제」 제목이 없다. 펼치면 비율.
  - `a_run_that_never_started_shows_zeros`: Task 2의 `nothing_was_sent` 리포트 → `NaN`·`Infinity`·`undefined` 글자가 없다.
  - `another_run_starts_fresh`: 줄 12개 run에서 마지막 줄을 고르고 구간을 편 뒤 `ReportView`를 줄 2개인 다른 run으로 다시 그림 → 던지지 않고 처음 상태. 되돌려 확인: `key`를 빼면 실패.
  - `empty_block_is_silent`: 기존 `ReportView.test.tsx` 376의 `rows: []` 리포트에서 절이 없다.
  - `download_menu_has_the_csv`(`ReportView.test.tsx`): 요청별 run에만 「요청별 목표 CSV」와 도움말 줄이 있고 누르면 `…/report-request-mix.csv`를 부른다. 주소는 run id를 인코딩한다.
- [ ] **Step 2: 실패 확인** — `cd ui && pnpm test MixReportSection ReportView`
- [ ] **Step 3: 구현** — 표는 목업의 `.g`(첫 열 230px, 상자 760px 이하면 150px, 붙박이, 상자 높이 640px). `줄 × (구간 + 1) > 400`이면 `useGridWindow`·`drawn`·`withGaps`를 `MixTargetTable.tsx`와 같은 방식으로 쓴다(열 폭 140px, `tr[data-pos]`, 「전체」는 0번 열로 `drawn`의 `keep`에). 스크롤 상자는 `tabIndex={0}`. 이름 단추는 `title="그림에서 보기"`가 아니라 접근성 이름에 이름이 먼저 온다(WCAG 2.5.3).
- [ ] **Step 4: 통과 + 목업 대조** — 첫 화면이 나오면 목업 탭 1·2·3·4와 나란히 놓고 폭·간격·색·글자를 맞춘다.
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 리포트에 요청별 목표와 실제 표를 보임 (request-mix D)`

---

### Task 4: 그림 — 하나씩 크게

**Files:** Create `ui/src/components/report/mix/{MixPicture,MixRequestChart}.tsx`, `__tests__/{MixPicture,MixRequestChart}.test.tsx`. Modify `MixReportSection.tsx`, `ko.ts`.

**Interfaces — Produces:**

```tsx
/** 상태 없는 SVG. 화면(크게·작게)과 인쇄가 함께 쓴다. */
export function MixRequestChart(p: {
  mix: ReportRequestMix; model: MixReportModel; row: number;
  width: number; heights: [number, number, number];   // 요청 수 · p95 · 오류
  small: boolean; color: string;
  context?: { row: number; color: string }[];          // 옅게 겹칠 요청
  cursor?: number | null;                              // 칸 번호
  onPoint?: (bin: number) => void;
}): JSX.Element;
export const plotColumns = (width: number, small: boolean): number; // 그림 안 가로 칸 수 — 읽는 줄과 같은 칸을 쓰려고
export function MixPicture(p: { mix; model; selected: number; onSelect: (row: number) => void; colorOf; sampleTag: string | null }): JSX.Element;
```

- [ ] **Step 1: 실패 테스트**
  - `target_is_dashed_and_actual_is_solid`: 요청 수 칸에 점선 하나(`#0f172a`)와 실선 하나(그 요청의 색), `role="img"`에 이름이 든 라벨.
  - `no_error_panel_without_errors`: 오류 0인 요청은 칸이 둘이고 안내 「이 요청에는 오류가 없습니다.」, 있으면 셋이고 막대.
  - `a_lonely_second_is_still_drawn`: p95가 한 칸에만 → 그 칸 폭의 선분(길이 > 0). 되돌려 확인.
  - `actual_line_stops_where_the_run_stopped`: `stoppedAt(13, aborted, 12_300)` → 실선의 마지막 x < 목표선의 마지막 x, 13초 뒤에 0으로 떨어지는 선이 없다.
  - `readout_follows_the_slider`: 슬라이더를 칸 15로 → 읽는 줄이 `15초`·`목표 초당 13.8번`·`실제 초당 12번`·`오류 초당 1번`·`p95 210 ms`, `aria-valuetext`가 같은 글. 반복 2에서 25초 칸 → `2번째 반복 · 5초`. 멈춘 뒤 칸 → `멈춘 뒤`. 늦은 응답 칸 → `끝난 뒤 도착한 응답`이고 목표가 없다.
  - `first_view_is_the_worst_request_near_the_peak`: 픽스처 → 「구매하기」, 칸 19(구간 `10–20`의 90%). 가장 몰린 구간에 이르지 못한 run은 마지막으로 돈 칸. 구간이 하나면 한가운데.
  - `more_than_seven_requests`: 12개 → 칩 7개와 선택 칸 「그 밖 5개」, 선택 칸에서 고르면 그림이 그 요청으로. 옅은 선은 11개. 14개면 옅은 선 12개와 바뀐 글자. 체크를 끄면 0개.
  - `table_name_opens_it_in_the_picture`: 표의 이름을 누르면 칩의 `aria-pressed`와 그림이 바뀐다.
  - `changing_the_sample_keeps_the_chosen_request`: 같은 run의 다른 표본 리포트로 다시 그림 → 고른 요청이 그대로, `SampleTag`가 보인다.
  - `wide_bins_say_so`: 20분 run을 좁은 폭에 → `실행이 길어 {폭}씩 묶어 그렸습니다. …`, 1초 칸이면 없다.
  - `no_picture_without_a_start`: `started_at_ms` 없음, 또는 요청 줄 없음 → 그림 상자가 없다.
- [ ] **Step 2: 실패 확인** — `cd ui && pnpm test MixPicture MixRequestChart`
- [ ] **Step 3: 구현** — 상자 폭은 `ResizeObserver`로 재어 320–1080, 잴 수 없으면(jsdom) 1080. 칸 계산은 요청·폭마다 `useMemo`, 마우스 이동은 그 자리 선과 읽는 줄만 다시 그린다. 세로 눈금은 목업의 `nice`(1·2·2.5·5·10 × 10ⁿ), 큰 값은 그려진 것에서만 고른다. 세로 그래프가 위로 넘지 않는다. 시점 이름은 그림 데이터 위에 배경색 테두리로 그린다.
- [ ] **Step 4: 통과 + 되돌려 확인 + 목업 대조**(탭 1·2·5, 1440px와 390px)
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 요청별 목표와 실제를 한 시간 그림에 겹쳐 보임 (request-mix D)`

---

### Task 5: 그림 — 모두 작게와 전환

**Files:** Create `ui/src/components/report/mix/MixSmallCharts.tsx`, `__tests__/MixSmallCharts.test.tsx`. Modify `MixPicture.tsx`, `MixReportSection.tsx`, `ko.ts`.

**Interfaces — Consumes:** `MixRequestChart`(`small`, 높이 `[92, 56, 34]`, 폭 300–520). **Produces:** `export type MixView = "big" | "small"` — `MixReportSection`이 든다.

- [ ] **Step 1: 실패 테스트**
  - `switches_between_views`: 「그림 보기」 묶음(`role="group"`)의 단추 둘, 처음 「하나씩 크게」가 `aria-pressed="true"`. 「모두 작게」 → 요청마다 그림 하나, 칩·슬라이더·체크 칸이 없고 안내 `세로 눈금은 요청마다 다릅니다. 이름을 누르면 크게 봅니다.` 다시 돌아오면 고른 요청과 시각이 그대로.
  - `name_opens_big`: 작은 그림의 이름을 누르면 큰 보기로 그 요청이 열리고 초점이 그 요청의 칩에 있다(초점이 `<body>`로 떨어지지 않는다). 칩이 없는 요청이면 선택 칸에.
  - `twelve_first`: 요청 14개 → 목표가 큰 12개가 줄 순서대로, 「나머지 2개도 그리기」를 누르면 14개.
  - `small_view_from_the_table`: 작은 보기에서 표의 이름을 누르면 큰 보기로 바뀐다.
- [ ] **Step 2: 실패 확인 → Step 3: 구현**(2열, 상자 760px 이하면 1열) **→ Step 4: 통과 + 목업 대조**(탭 1·3)
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 요청별 그림을 모두 작게도 보임 (request-mix D)`

---

### Task 6: 인쇄

**Files:** Create `ui/src/print/mixPrint.ts`, `ui/src/print/components/MixPrint.tsx`, `ui/src/print/__tests__/{mixPrint.test.ts,MixPrint.test.tsx}`. Modify `buildPrintDoc.ts`(`PrintDoc` 69, `sectionNumbers` 329, `MEASURE_IDS` 349, `standardBlocks` 387, `summaryBlocks` 485), `PrintDocument.tsx`(`AtomicContent` 74, `MeasureSheet` 177, `PageBody` 310), `print.css`, `ko.ts`(`print.section`·`print.mix`), `scripts/verify-print/src/report.mjs`(95 근처의 검사하지 않는 것 목록), `__tests__/buildPrintDoc.test.ts`.

**Interfaces — Produces:**

```ts
export type MixPrintModel = {
  model: MixReportModel; mix: ReportRequestMix; lead: LinePart[];
  charts: [number, number | null][];   // 목표가 큰 6개까지를 줄 순서로, 둘씩
  reasons: MixReason[];                // anyFar일 때만, 아니면 []
};
export function mixPrintModel(report: Report, stepRows: StepRow[]): MixPrintModel | null; // 주소 = StepRow.requestLine
sectionNumbers(a: { mix: boolean; stats: boolean; setup: boolean; speed: boolean }): SectionNo; // SectionNo.mix: string | null
```

블록(상세본, 단계별 결과의 안내 뒤·통계 앞): 표 `mix`(제목 + 문장, 이어진 쪽에서는 문장을 뺀다) → 표 `mixseg`(구간이 둘 이상일 때) → 표 `mixcharts`(부하가 시작된 run만, 머리 0, 한 줄 = 그림 둘) → 표 `mixwhy`(까닭이 있을 때, 끝에 설명 줄을 담은 낱개 블록 `mix:whynotes`). 요청 줄이 없으면 낱개 블록 `mix:only`(제목 + 문장)만. 요약본은 낱개 블록 `mix:summary`(문장만). **새 표 id는 `MeasureSheet`와 `PageBody` 두 곳 모두에** 잇는다(빠지면 단계별 표로 그려진다).

- [ ] **Step 1: 실패 테스트**
  - `section_numbers_with_mix`: `mix`만 참 → `3. 요청별 목표와 실제`, 그림 절 4. 모두 참 → 통계 4·준비 5·속도 6. 기존 호출의 기대 번호는 그대로(`mix: false`).
  - `standard_blocks_order`: 픽스처 → 블록 id에 `mix`·`mixseg`·`mixcharts`·`mixwhy`·`mix:whynotes`가 이 순서로 `stats` 앞에. 차이가 5% 이하면 `mixwhy`와 설명이 없다. 구간이 하나면 `mixseg`가 없다. 부하가 시작되지 않은 run은 `mixcharts`가 없다. `request_mix`가 없으면 블록 목록이 전과 같다.
  - `summary_has_only_the_sentence`: `mix:summary` 하나.
  - `every_new_table_is_measured_and_paged`(`MixPrint.test.tsx`): 측정 시트의 `data-measure` id가 블록이 읽는 id와 모두 짝을 이루고, 쪽에 표마다 제목이 있다. 되돌려 확인: `PageBody`의 가지 하나를 빼면 실패.
  - `print_address_is_redacted`: 주소에 `https://user:SECRET@h/a?token=SECRET2`가 든 스텝 → 인쇄 글자에 `SECRET`이 없다.
  - `print_lead_uses_print_latency`: 픽스처 → 문장이 `… 「구매하기」이고 p95는 0.21초입니다.`로 끝난다.
  - `segment_row_names_the_slowest`: `구매하기 · 0.21초`, p95가 없으면 「–」.
  - `chart_pairs`: 요청 7개 → 쌍 셋(여섯 개), 줄 순서. 3개 → `[[0, 1], [2, null]]`.
- [ ] **Step 2: 실패 확인** — `cd ui && pnpm test mixPrint MixPrint buildPrintDoc`
- [ ] **Step 3: 구현** — 열 폭은 목업 탭 6. 그림은 `MixRequestChart`(`small`, 폭 470, 높이 `[84, 50, 30]`)를 88mm 칸에. 이름 칸은 `keep-all` + `overflow-wrap: anywhere`, 숫자 칸 머리는 `keep-all`.
- [ ] **Step 4: 통과 + `just verify-print-test`** → 모두 통과
- [ ] **Step 5: UI 게이트 + 커밋** — `feat(ui): 인쇄 보고서에 요청별 목표와 실제를 실음 (request-mix D)`

---

### Task 7: 라이브 검증 (orchestrator)

리포트를 읽는 길을 건드리므로 필수다(`/live-verify`, 워크트리 자신의 바이너리). 재는 동안 다른 부하 시험을 함께 돌리지 않는다.

- [ ] **run 다섯 개를 API로 만든다**: 급증(흐름 둘, 반복 2, 빠르게 몰리면 느려지고 503을 주는 응답기) · 만들 수 없는 숫자 + 낮은 상한(버린 수 > 0) · 요청 12개 × 시점 12개 × 반복 3 · 시점 하나 · 가장 몰리는 구간 전에 중단. 흐름만 나눈 run과 보통 run도 하나씩.
- [ ] **US5**: 급증 run의 리포트에서 문장·그림·표만 보고 급증한 구간의 목표·실제·응답 시간·오류를 말할 수 있다. 그림의 칸 하나, 표의 칸 하나, 「모든 요청」의 합을 `GET /api/runs/{id}/report` 값에서 스크립트로 셈해 화면 글자와 맞춘다. 응답기가 센 요청 수와 「보냄」도 맞춘다.
- [ ] **두 보기 전환·표본 바꾸기·run 옮겨 다니기**에서 콘솔 오류가 없다.
- [ ] **극단값**: 이름 60자(빈칸 없음) 요청, 요청 200 × 시점 100(DB의 스냅샷을 고쳐 만든 큰 리포트), 24시간 × 요청 12개의 초별 줄(같은 방법). 첫 그리기와 구간 모두 펴기의 시간을 재어 1초를 넘으면 멈추고 보고한다. 1440px·390px에서 문서가 가로로 넘치지 않고 표 칸 글자가 겹치지 않는다(rect로 잰다).
- [ ] **인쇄**: 상세본·요약본을 헤드리스 Chrome으로 PDF로 만들어 쪽 수 = 화면의 `.p-page` 수, 쪽마다 본문 한계 안, 요약본은 1쪽. 홀로 남은 p95 칸이 둘 이상인 run에서 PDF를 확대해 선분이 보인다. 고정 폭 칸은 `letter-spacing: 0.12em`을 넣고 다시 잰다. 인쇄 숫자 검사기를 급증 run과 보통 run에 돌린다: `node scripts/verify-print/run.mjs --controller http://127.0.0.1:<포트> --run <급증 run id> --run <보통 run id>`(먼저 `scripts/verify-print`에서 `pnpm install --frozen-lockfile`과 `pnpm exec playwright install chromium`. `just verify-print`는 띄워 둔 컨트롤러에 붙지 못한다).
- [ ] **내려받기**: XLSX를 열어 시트 둘의 합이 화면과 같고, CSV가 둘째 시트와 같다. 보통 run의 XLSX 시트 이름 목록이 master와 같고, 비교 CSV·XLSX가 master와 같다.
- [ ] 띄운 것을 모두 내린다. 결과는 build-log에, 확인 대기(「plan이 정한 것」)는 roadmap §B (0)에.

**최종 리뷰**: `handicap-reviewer`(초점: `BasisBlock` 새 값이 다른 경로에 번지지 않음, 다른 방식의 run의 화면·인쇄 0 변화, 초별 배열의 크기). 보안 표면은 `finish-slice` §0의 grep이 정한다 — 파일에 싣는 주소와 사용자 글자(수식 머리), 인쇄의 주소 가림을 `security-reviewer`에 넘긴다.
