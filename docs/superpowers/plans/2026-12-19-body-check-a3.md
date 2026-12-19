# 응답 본문 검사 A3 — 응답 글자 인코딩 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** EUC-KR 등 UTF-8이 아닌 응답을 본문 검사와 미리 실행 화면이 바른 글자로 읽게 한다 — 자동 판단(올바른 UTF-8 → 헤더 `charset` → HTML `<meta>` → 손실 UTF-8)과 스텝마다 「응답 글자 인코딩」 직접 지정(`response_charset: utf-8 | euc-kr`).

**Architecture:** 엔진에 `charset` 모듈 하나(고르기·풀기)를 두고, 판정 자리 둘(부하 `execute_step_with`·미리 실행 `send_rendered_trace`)이 `judge_body`에 그 스텝의 지정값·응답 헤더를 넘긴다. 미리 실행의 화면 본문 글자도 같은 모듈로 푼다(모니터 `body_text`·점검 기록은 그 글자를 그대로 쓰므로 따라온다). 값 추출은 바이트 그대로. 자동 판단이 바뀌어 A1·A2 부하기와 판정이 갈리므로 proto `Register.decodes_charset = 13`을 더하고, 본문 검사 줄이나 `response_charset`이 있는 run은 이 능력 없는 부하기를 부하 전에 막는다. 에디터 「응답 검증」 구획 맨 아래에 세 칸 단추.

**Tech Stack:** Rust(engine·proto·worker-core·controller, `encoding_rs` 0.8), TypeScript/React(Zod·`yaml` Document·vitest).

**Spec:** `docs/superpowers/specs/2026-12-18-body-check-a-design.md` (A3 = R5 + R9 「옛 부하기」의 A3 문장 + R10 인코딩 칸 + 「검증」의 A3 줄 + 라이브 표 US3 행). **목업(시각 기준 — 「참고용」 아님):** `docs/superpowers/mockups/2026-12-19-body-check-a3.html` — 사용자 고름(2026-12-19): **안 A 세 칸 단추**(① 패널 · ③ 접힌 머리 · ④ 자동 안내 글 · ⑤ 아웃라인 바꾸지 않음). 안 B(②)는 쓰지 않는다.

## 사용자 스토리 (US) — spec에서 그대로, A3 해당분

- **US3**: QA가 EUC-KR로 응답하는 JSP 화면을 시험할 때 미리 실행에서 한글이 깨져 보이면 스텝의 응답 글자 인코딩을 EUC-KR로 바꾸고 「본문에 `오류` 포함하지 않음」(필요하면 대소문자 무시) 검사를 걸면 — 성공하면 미리 실행 본문이 한글로 바로 보이고 `오류`가 든 응답만 실패로 세어진다. 헤더나 `<meta>`에 charset이 맞게 적힌 서버는 바꾸지 않아도 자동으로 맞게 읽힌다.

## Global Constraints

- **YAML 칸**: `HttpStep.response_charset: Option<ResponseCharset>`, 낱말 `utf-8` | `euc-kr`(정확히 이 글자, 대소문자 구별), 다른 낱말은 읽기 오류. `#[serde(default, skip_serializing_if = "Option::is_none")]` — 칸 없는 시나리오는 읽고 다시 쓴 YAML이 지금과 바이트 같다. 구조체의 **마지막 칸**(`think_time` 뒤).
- **`encoding_rs`**: 워크스페이스에는 이미 `encoding_rs = "0.8"`이 있다(`Cargo.toml:24`, 컨트롤러가 쓴다 — spec의 「간접 의존으로만 있다」는 틀렸다, Task 1이 spec 줄을 고친다). 엔진 `Cargo.toml`에 `encoding_rs.workspace = true`만 더한다. `euc-kr` = `encoding_rs::EUC_KR`.
- **자동 판단(칸 없음) 순서**(spec R5 — 이 순서가 계약):
  0. 본문이 UTF-16 BOM(`FF FE`·`FE FF`)으로 시작하면 그 UTF-16(BOM 떼고). UTF-8 BOM(`EF BB BF`)이면 UTF-8(BOM 글자는 지금처럼 남는다 — `from_utf8_lossy` 그대로).
  1. 본문 **전체**(잘리기 전)가 올바른 UTF-8 → UTF-8. 지금과 같은 결과.
  2. `Content-Type`(응답 헤더 이름은 소문자, 여럿이면 첫째)의 `charset` 파라미터(대소문자 무시, 따옴표 벗김) → `Encoding::for_label_no_replacement`로 알아본 인코딩.
  3. 2가 없고 `Content-Type`이 JSON이 **아니면**(본질 꼴 `…/json`·`…+json`이 아니거나 헤더 없음) 본문 앞 **1024바이트**의 `<meta`… 태그 안 `charset=` 값(`<meta charset="…">`·`<meta http-equiv="Content-Type" content="…; charset=…">` 둘 다 이 한 규칙으로 잡힌다) → `for_label_no_replacement`. `<meta>`가 UTF-16을 가리키면 UTF-8로 본다(WHATWG prescan 규칙 — ASCII로 읽힌 태그가 UTF-16일 수 없다).
  4. 그래도 없으면 손실 UTF-8(U+FFFD) — 지금 동작.
- **직접 지정**: `utf-8`이면 늘 `from_utf8_lossy`(BOM·헤더 무시 — 지금 동작 그대로), `euc-kr`이면 늘 `EUC_KR.decode_without_bom_handling`.
- **쓰는 곳 셋**: ① 본문 전체 검사 글자 ② JSON 경로 검사 — 지정이 `euc-kr`가 아니면 **먼저** 지금처럼 바이트에서 `parsed.shallow(body)`(성공하면 그 본문은 올바른 UTF-8이다: serde_json은 글자열 안의 잘못된 UTF-8·글자열 밖의 ASCII 아닌 바이트·앞 BOM을 모두 거절한다 — 스크래치 실측 `EF BB BF{…}`·`{"a":"\xB0\xA1"}` 둘 다 `is_ok()=false`. 그래서 자동이면 고른 인코딩도 UTF-8, 결과가 같다). 실패했을 때만 인코딩을 고르고, UTF-8이 아니면 푼 글자를 `BodyJson::parse`(소유)로 다시 읽는다. 지정 `euc-kr`이면 곧장 푼 글자를 `BodyJson::parse`. 경로 줄만 있는 스텝의 UTF-8 JSON 본문은 UTF-8 확인을 따로 하지 않는다(지금과 같은 비용) ③ 미리 실행 응답 본문 글자(`TracedResponse.body`). **값 추출은 바꾸지 않는다** — `ResponseFacts.body`는 바이트, 추출에 넘기는 `seed`(`ParsedBody`)는 바이트 파싱 그대로(판정이 `parsed`에 넣는 것은 바이트 파싱 결과뿐 — 푼 글자로 다시 읽은 값은 판정 안에만 둔다). 그래서 EUC-KR JSON은 경로 검사 통과·추출 「body not JSON」이 같은 스텝에서 날 수 있다(spec R5, 도움말에 적음).
- **미리 실행 화면 글자**: 인코딩은 전체 바이트로 고르고, 앞 `MAX_TRACE_BODY_BYTES`(1 MiB) 바이트만 푼다. UTF-8로 골랐으면 지금 식(`from_utf8_lossy(prefix)`) 그대로. **푼 글자는 자르지 않는다** — `body_truncated = 전체 길이 > 1 MiB`로 지금과 같다(모니터가 `body_truncated`를 「응답 본문이 너무 큼」으로 쓰므로(`monitor/check.rs:310`·`:336`·`:426`·`:656`) 1 MiB 이하 EUC-KR 본문에 참을 달면 지금 평가되던 칸이 실패로 바뀐다). 푼 글자 크기 상한은 지금과 같은 입력의 3배: 1 MiB 앞 조각을 어느 디코더로 풀어도 바이트당 많아야 UTF-8 3바이트(지금 `from_utf8_lossy`도 잘못된 바이트마다 U+FFFD 3바이트).
- **부하 경로 비용**: 본문 검사 줄이 없는 스텝은 인코딩 판단을 하지 않는다(`body_checks().next().is_some()` 안에서만). 자동 + 올바른 UTF-8 본문의 본문 전체 줄은 UTF-8 확인 **1회**(확인한 `&str`을 그대로 빌려 쓴다 — `from_utf8` 한 번, `from_utf8_lossy`를 다시 부르지 않는다).
- **`StepTrace`·`TracedResponse`에 새 칸 없음** — 고른 인코딩을 화면에 보이는 일은 비목표(spec R5).
- **옛 부하기**: proto `Register`에 `bool decodes_charset = 13;`(새 부하기 참). 스텝(준비를 컨트롤러가 나눠 실행하지 않으면 준비 스텝 포함)에 본문 검사 줄 **또는** `response_charset`이 있는 run은 이 능력 없는 부하기를 막는다 — run마다 띄우는 모드는 `reject_old_worker`, 풀은 `pool_old_worker_violation`. 본문 검사 줄이 있는 run에 A1 이전 부하기가 끼면 지금의 본문 검사 글(`old_worker_body_check_message`)이 먼저 이긴다(그 글의 처방 「본문 검사 줄을 빼고」만 따르고 `response_charset`이 남아 있으면 다음 시도에서 새 글이 한 번 더 뜬다 — 받아들임: 두 번째 글이 남은 칸을 정확히 말하고, 처방을 합치면 A1 글이 바뀌어 A1 테스트·문서가 흔들린다). `response_charset`만 있는 run도 막는 이유: 옛 부하기는 이 칸을 모르는 `deny_unknown_fields`라 시나리오를 못 읽고 사유 없는 `exit 1`로 끝난다.
- **새 실패 글**(byte-exact): `부하기 {subject} 옛 버전이라 응답 글자 인코딩을 이 버전과 같게 읽지 못합니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄과 응답 글자 인코딩을 빼고 실행하세요` (`{subject}` = `old_worker_subject`).
- **에디터 문구**(byte-exact, 목업): 칸 이름 `응답 글자 인코딩`, 단추 `자동`·`UTF-8`·`EUC-KR`, 안내 — 자동: `본문이 올바른 UTF-8이면 UTF-8로, 아니면 응답 헤더나 HTML <meta>에 적힌 인코딩으로 읽습니다. 미리 실행에서 한글이 깨져 보이면 EUC-KR로 바꿔 보세요.`(목업대로 `<meta>`만 `<code>` 요소 — ko 키를 앞 글·뒤 글 둘로 나누고 컴포넌트가 `<code>&lt;meta&gt;</code>`를 사이에 끼운다) · EUC-KR: `응답을 늘 EUC-KR로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.` · UTF-8(목업에 없음 — EUC-KR 글과 같은 꼴): `응답을 늘 UTF-8로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.` · 늘 보이는 둘째 글: `본문 검사와 미리 실행 화면에 쓰입니다. 값 추출은 늘 UTF-8로 읽어서, EUC-KR로 된 JSON에서는 값 추출이 「본문이 JSON이 아님」으로 실패할 수 있습니다.` · 접힌 머리 조각: ` · EUC-KR` / ` · UTF-8`(앞 덧글이 없으면 `EUC-KR`·`UTF-8`만), 자동이면 덧붙이지 않음, 인코딩은 늘 맨 뒤 조각.
- **미리 실행 지문**(`trustPrefs.ts` `canonStep`): `response_charset`이 있을 때만 지문 끝에 `|cs:<낱말>`을 붙인다 — 칸 없는 스텝의 지문은 바이트 그대로(모든 시나리오의 「미리 실행 확인됨」이 한꺼번에 풀리지 않게).
- 화면 문구는 `ko.ts` 경유(ADR-0035). 커밋·게이트 규칙: 루트 CLAUDE.md(파이프 금지·`--no-verify` 금지·`-F` 메시지·커밋 전 `git diff --cached --name-only`). 커밋 메시지 끝 `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `tdd-guard`: 테스트 먼저, `ui/src`를 건드리는 task는 같은 커밋에 UI 테스트.

## Review Focus

1. **Tomcat식 `charset=ISO-8859-1` 헤더 + 1 MiB를 넘는 올바른 UTF-8 한글 본문, 1 MiB 경계가 3바이트 글자 한가운데**: 미리 실행 글자가 깨지지 않고(UTF-8로 고름) 끝에만 U+FFFD 하나 → Task 2 `trace_utf8_over_cap_with_latin1_header_stays_utf8`.
2. **EUC-KR JSON 본문 + `charset=euc-kr` 헤더 + 경로 검사 + 같은 스텝 추출**: 경로 검사는 한글 값으로 통과, 추출은 지금처럼 「body not JSON」(바이트 그대로) → Task 2 `euc_kr_json_path_check_passes_extract_unchanged`.
3. **1 MiB 이하 EUC-KR 본문이 풀면 1 MiB를 넘음**(한글 2바이트 → 3바이트, 약 700 KB–1 MiB): 화면 글자 전부, `body_truncated` 거짓 — 모니터 `body` 조건이 「응답 본문이 너무 큼」으로 바뀌지 않음 → Task 2 `trace_euc_kr_under_cap_not_truncated`.
4. **헤더 charset 낱말이 엉터리(`charset=foo`)·`replacement` 계열(`iso-2022-kr`)·따옴표·대문자**: 엉터리와 replacement는 없는 것으로 보고 다음 단계로, 따옴표·대문자는 알아본다 → Task 1 `choose_table`.
5. **`response_charset`만 있고 본문 검사 줄이 없는 run + A1·A2 부하기**: 사유와 함께 부하 전에 막힘(사유 없는 `exit 1`이 아님) → Task 3 `reject_old_worker_charset_only_run`.

---

## 파일 지도

| 파일 | 책임 |
|---|---|
| `crates/engine/src/charset.rs`(새) | `ResponseCharset`, 고르기·풀기·미리 실행 앞 조각 풀기 |
| `crates/engine/src/scenario.rs` | `HttpStep.response_charset` |
| `crates/engine/src/checks/mod.rs` | `judge_body`가 푸는 방법을 받음, `steps_need_charset` |
| `crates/engine/src/executor.rs` | 판정 자리 둘 + 미리 실행 본문 글자 |
| `crates/engine/Cargo.toml`·`src/lib.rs` | 의존·모듈·재수출 |
| `crates/proto/proto/coordinator.proto` | `Register.decodes_charset = 13` |
| `crates/worker-core/src/client.rs` | 능력 알림 |
| `crates/controller/src/grpc/coordinator.rs` | `WorkerCaps`·`PoolEntry`·`PendingAssignment.decodes_charset`·`reject_old_worker`·새 글·풀 조회 |
| `crates/controller/src/api/runs.rs` | `build_launch`·`pool_old_worker_violation` |
| `crates/controller/src/monitor/check.rs` | 점검 기록 본문 EUC-KR 테스트 |
| `ui/src/scenario/{model.ts,yamlDoc.ts,trustPrefs.ts,statusMode.ts}` | 모델·읽기·지문·머리 덧글 |
| `ui/src/components/scenario/{CharsetEditor.tsx(새),AssertEditor.tsx,Inspector.tsx}`·`ui/src/i18n/ko.ts` | 안 A 화면 |
| `docs/adr/0071-response-body-check.md`·spec | A3 절 · `encoding_rs` 줄 정정 |

---

### Task 1: 엔진 — `charset` 모듈 + `response_charset` 칸 + ADR A3 절

**Files:**
- Create: `crates/engine/src/charset.rs`
- Modify: `crates/engine/Cargo.toml`(`encoding_rs.workspace = true`), `crates/engine/src/lib.rs`(`pub mod charset;` + `pub use charset::ResponseCharset;`), `crates/engine/src/scenario.rs`(`HttpStep` `:106` 마지막 칸), `HttpStep {` 구조체 리터럴 29곳(전부 테스트 코드)에 `response_charset: None`(청구 장부 — `crates/engine/tests/proptests.rs`는 `None` 대신 `prop_oneof![Just(None), Just(Some(Utf8)), Just(Some(EucKr))]`로 왕복까지 넓힌다), `docs/adr/0071-response-body-check.md`(Decision에 「A3: 응답 글자 인코딩」 절 — Global Constraints의 YAML 칸·자동 판단 순서·쓰는 곳 셋·추출 제외·옛 부하기 다섯 줄), `docs/superpowers/specs/2026-12-18-body-check-a-design.md:51`(「`encoding_rs` 0.8.35는 `Cargo.lock`에 간접 의존으로만 있다」 → 「워크스페이스 의존 `encoding_rs = "0.8"`이 이미 있다(컨트롤러), 엔진에 더한다」)·`:133`의 「워크스페이스·엔진 직접 의존으로」 → 「엔진 직접 의존으로」·`:136`의 `Encoding::for_label` → `Encoding::for_label_no_replacement`(`for_label`은 `iso-2022-kr` 등을 replacement 인코딩으로 알아봐 어떤 본문이든 U+FFFD 한 글자가 된다)·`:135` 「(BOM 있으면 BOM 우선)」 뒤에 「— UTF-16 BOM이면 UTF-16(BOM 떼고), UTF-8 BOM은 글자로 남는다」. ADR A3 절도 이 둘을 계약으로 적는다
- Test: `charset.rs` 모듈 테스트, `scenario.rs` 모듈 테스트

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum ResponseCharset { #[serde(rename = "utf-8")] Utf8, #[serde(rename = "euc-kr")] EucKr }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Choice { encoding: &'static Encoding, bom_len: usize }` + `impl Choice { pub fn is_utf8(self) -> bool; pub fn name(self) -> &'static str; pub fn decode<'b>(self, bytes: &'b [u8]) -> Cow<'b, str> }` — UTF-8이면 `String::from_utf8_lossy(bytes)`, 아니면 `bom_len`만큼 떼고 `decode_without_bom_handling(..).0`.
  - `pub fn choose(explicit: Option<ResponseCharset>, headers: &[(String, String)], body: &[u8]) -> Choice` — Global Constraints의 순서.
  - `pub fn decode_body<'b>(explicit: Option<ResponseCharset>, headers: &[(String, String)], body: &'b [u8]) -> (Cow<'b, str>, Choice)` — 판정용 전체 풀기. 자동 + 올바른 UTF-8이면 `std::str::from_utf8`의 `&str`을 `Cow::Borrowed`로(UTF-8 확인 1회), 그 밖은 고른 뒤 `decode`. `choose`와 `decode_body`는 안쪽 도우미 하나(`fn pick(explicit, headers, body, utf8_ok: bool) -> Choice`)를 나눠 써서 `from_utf8`을 한 번만 부른다(잘못된 바이트가 본문 끝에 있어도 두 번 훑지 않는다).
  - `pub fn trace_text(choice: Choice, body: &[u8], cap: usize) -> String` — 앞 `min(len, cap)` 바이트를 `choice.decode`로 푼 글자, 자르지 않는다. Global Constraints 「미리 실행 화면 글자」.
  - 안쪽 도우미(비공개, 이름은 자유): `content_type_charset(&str) -> Option<&str>`, `is_json_content_type(&str) -> bool`, `meta_charset(&[u8]) -> Option<&'static Encoding>`(앞 1024바이트만).
- [ ] **Step 1: 실패하는 테스트**(`charset.rs` 모듈 — 같은 스텝에서 `lib.rs`에 `pub mod charset;`·엔진 `Cargo.toml`에 `encoding_rs.workspace = true`를 먼저 넣는다. 안 넣으면 모듈이 컴파일되지 않아 Step 2가 테스트 0개로 「통과」한다) — 본문 도우미 `euc(s) = EUC_KR.encode(s).0`, `hdr(ct) = vec![("content-type".into(), ct.into())]`:
  - `choose_table`(한 표, 행마다 `(explicit, headers, body, 기대 이름)`): 올바른 UTF-8 `"오류"` + `text/html; charset=ISO-8859-1` → `UTF-8` · `euc("오류")` + `text/html; charset=euc-kr` → `EUC-KR` · `euc("오류")` + `text/html; Charset="EUC-KR"` → `EUC-KR` · `euc("오류")` + 헤더 없음 + 본문 앞 `<meta charset="euc-kr">` → `EUC-KR` · 같은 본문 앞 `<META http-equiv="Content-Type" content="text/html; charset=EUC-KR">` → `EUC-KR` · `euc("오류")` + `application/json` + 본문 앞 `<meta charset="euc-kr">` → `UTF-8`(JSON이면 `<meta>` 안 봄 → 손실) · `application/problem+json`도 같음 · `euc("오류")` + `charset=foo` + `<meta charset="euc-kr">` → `EUC-KR`(엉터리 낱말은 없는 것) · `euc("오류")` + `charset=iso-2022-kr` → `UTF-8`(replacement 거부 → `<meta>` 없음 → 손실) · `<meta>`가 1024바이트 뒤에만 → `UTF-8` · `<meta charset="utf-16">` + 올바르지 않은 UTF-8 → `UTF-8` · `FF FE` + UTF-16LE `"오류"` → `UTF-16LE` · `EF BB BF` + `"오류"` → `UTF-8` · 빈 본문 → `UTF-8` · 지정 `EucKr` + 올바른 UTF-8 본문 + `charset=utf-8` → `EUC-KR` · 지정 `Utf8` + `euc("오류")` + `charset=euc-kr` → `UTF-8`.
  - `decode_body_borrows_valid_utf8`: 자동 + `"오류 ok"` → `Cow::Borrowed` 그리고 글자 같음.
  - `decode_euc_kr_and_utf16`: `euc("오류가 있습니다")` + 헤더 euc-kr → 정확히 `"오류가 있습니다"`; UTF-16LE BOM 본문 → BOM 없이 `"오류"`; UTF-8 BOM 본문 → `"\u{feff}오류"`(지금 동작).
  - `trace_text_prefix`: UTF-8 고름 + 1 MiB 넘는 `"가"` 반복(경계가 글자 가운데) → 결과가 `from_utf8_lossy(&body[..cap])`와 같음; EUC-KR 고름 + `euc("가")` 400,000자(800,000바이트 < 1 MiB) → 결과 = `"가"` 400,000자(1,200,000바이트 — 1 MiB를 넘어도 자르지 않음); EUC-KR 고름 + `euc("가")` 600,000자(1,200,000바이트) + `cap = 1 MiB`(1,048,576 = 짝수라 글자 경계) → 결과 = `"가"` 524,288자.
  - `scenario.rs`: `response_charset_round_trips` — `response_charset: euc-kr` 든 스텝 YAML → `Some(EucKr)` → 다시 쓰면 `response_charset: euc-kr`; `response_charset: EUC-KR`·`shift_jis` → 읽기 오류; 칸 없는 스텝의 다시 쓴 YAML에 `response_charset` 글자 없음.
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --lib charset::` 컴파일 실패.
- [ ] **Step 3: 구현** — 위 Interfaces. `HttpStep {` 리터럴은 `cargo build --workspace --tests`가 0 오류가 될 때까지(29곳 — 청구 장부).
- [ ] **Step 4: 되돌려 확인** — `choose`에서 「1. 올바른 UTF-8이면 UTF-8」 줄을 헤더 확인 **뒤**로 옮기면 `choose_table`의 ISO-8859-1 행이 RED, 되돌리면 GREEN(커밋 메시지에 적는다).
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` · `cargo build --workspace --tests` 통과.
- [ ] **Step 6: 커밋** `feat(engine): 응답 글자 인코딩 고르기·풀기 모듈 + response_charset 칸 (A3)`

### Task 2: 엔진 — 판정 자리 둘·미리 실행 본문 글자에 배선

**Files:**
- Modify: `crates/engine/src/checks/mod.rs`(`judge_body` `:709`·`judge_line` `:784`, 새 `steps_need_charset` `:608` 옆), `crates/engine/src/lib.rs`(`pub use checks::{…}` `:44`에 `steps_need_charset`), `crates/engine/src/executor.rs`(부하 판정 `:399`–`:411`, 미리 실행 `:842`–`:866`), `checks/mod.rs`의 테스트 호출 `judge_body(` 넷(`:1554`·`:1797`·`:1827`·`:1896` — 자동·헤더 없음 `BodyText::new(None, &[])`)
- Test: `crates/engine/tests/body_check_exec.rs`·`crates/engine/tests/body_check_trace.rs`(wiremock), `executor.rs` 모듈 테스트(`:2136` 1 MiB 테스트 옆), `checks/mod.rs` 모듈 테스트

**Interfaces:**
- Consumes: Task 1의 `decode_body`·`choose`·`trace_text`·`Choice`·`ResponseCharset`
- Produces:
  - `#[derive(Clone, Copy)] pub(crate) struct BodyText<'h> { explicit: Option<ResponseCharset>, headers: &'h [(String, String)] }` + `pub(crate) fn new(explicit, headers) -> Self` (checks 모듈).
  - `pub(crate) fn judge_body<'s>(checks, body: &[u8], parsed: &ParsedBody, how: BodyText<'_>, values: CheckValues<'_>, detail: bool) -> Option<CheckFailure>` — 줄 사이에 한 번만 푼다(`OnceCell<(Cow<str>, Choice)>`). 본문 전체 줄 = 푼 글자. 경로 줄(`OnceCell<Option<BodyJson>>`) = 지정이 `EucKr`이 아니면 먼저 `parsed.shallow(body).map(BodyJson::borrowed)`; 그것이 `None`이고 지정이 없으면 인코딩을 골라(푼 글자 칸을 함께 채운다) UTF-8이 아닐 때만 `BodyJson::parse(&푼 글자)`; 지정 `EucKr`이면 곧장 `BodyJson::parse(&푼 글자)`(`BodyJson<'static>` — 공변이라 `'b` 칸에 들어간다).
  - `pub fn steps_need_charset(steps: &[Step]) -> bool` — `steps_have_body_checks`와 같은 재귀(loop·if·elif·else·parallel)에 http 스텝 조건 `h.body_checks().next().is_some() || h.response_charset.is_some()`.
- [ ] **Step 1: 실패하는 테스트**(응답기는 `ResponseTemplate::set_body_raw(bytes, "text/html; charset=euc-kr")` — `set_body_string`은 `content-type`을 `text/plain`으로 덮는다; 헤더 없는 사례는 `set_body_bytes`):
  - `body_check_exec.rs`(부하 `execute_step_with`, 응답기 wiremock): `euc_kr_header_body_check_counts_only_error_responses` — `/ok`: `euc("정상 처리")` + `text/html; charset=euc-kr`, `/bad`: `euc("오류 발생")` + 같은 헤더, 줄 `{ op: not_contains, value: "오류" }`, 지정 없음 → `/ok` 통과·`/bad` `ErrorClass::BodyCheck`. `explicit_euc_kr_beats_missing_header` — 헤더 없음·`<meta>` 없음 `euc("오류 발생")`, 지정 없음이면 통과(손실 글자에 「오류」 없음 — 지금 동작), `response_charset: Some(EucKr)`이면 실패. `latin1_header_valid_utf8_unchanged` — `"오류 발생"`(UTF-8) + `charset=ISO-8859-1` → 실패(UTF-8로 읽어 「오류」를 찾음). `euc_kr_json_path_check_passes_extract_unchanged` — `euc(r#"{"msg":"성공"}"#)` + `application/json; charset=euc-kr`, 줄 `{ path: $.msg, op: eq, value: "성공" }` + 추출 `$.msg` → 판정 통과, 추출은 `body not JSON` 오류(지금 문구 그대로) · 같은 본문을 UTF-8로 주면 추출 값 `성공`(옛 길 그대로).
  - `body_check_trace.rs`(미리 실행): `trace_body_text_decoded_from_header` — `euc("오류 발생")` + `charset=euc-kr` → `resp.body == "오류 발생"`, 줄 실패 글 `body check #1: …`. `trace_body_text_without_checks_also_decoded` — 본문 검사 줄 없는 스텝도 화면 글자가 풀린다(③은 판정과 별개).
  - `executor.rs` 모듈(`:2136` 테스트 꼴의 큰 본문): `trace_utf8_over_cap_with_latin1_header_stays_utf8` — `"가"`를 1 MiB + 1바이트가 넘도록 반복해 경계가 글자 가운데 + `charset=ISO-8859-1` → `resp.body`가 U+FFFD를 끝에만 하나(그 앞 전부 `가`), `body_truncated` 참. `trace_euc_kr_under_cap_not_truncated` — `euc("가")` 400,000자(800,000바이트) + `charset=euc-kr` → `resp.body`가 `"가"` 400,000자 전부(1,200,000바이트), `body_truncated` 거짓. 기존 `:2172` 단언(`<= MAX + 2`)은 그대로 통과.
  - `checks/mod.rs` 모듈: `steps_need_charset_walks_nested` — `steps_have_body_checks_walks_nested`(`:1503`)와 같은 꼴, 본문 줄 없이 parallel 갈래 안 스텝에만 `response_charset`이 있어도 참, 둘 다 없으면 거짓. `utf8_path_check_reuses_parsed_seed` — 자동·UTF-8 JSON에서 경로 줄 두 개 판정 뒤 `BODY_JSON_PARSES` 1(지금과 같음); 자동·EUC-KR 헤더 JSON 본문이면 1(바이트 파싱 시도 한 번 — 실패) + 경로 줄 통과; 지정 `EucKr`이면 0. `path_only_utf8_skips_validation` — 자동·UTF-8 JSON·경로 줄만: 판정이 `decode_body`를 부르지 않는다(검사용 `#[cfg(test)]` 셈 `BODY_DECODES`를 `charset.rs`에 두고 0 확인 — 되돌려 확인: 경로 줄에서 먼저 고르게 바꾸면 1).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-engine --test body_check_exec --test body_check_trace` · `cargo test -p handicap-engine --lib executor::tests::trace_` 컴파일 실패 또는 실패.
- [ ] **Step 3: 구현** — 부하 자리: `judge_body(step.body_checks(), &body_bytes, &parsed, BodyText::new(step.response_charset, &resp_headers), CheckValues::Ctx(ctx), false)`(블록 밖 할당 0 — 본문 줄 없는 스텝은 지금처럼 아무것도 안 만든다). 미리 실행: `let choice = charset::choose(step.response_charset, &resp_headers, &body_bytes); let body = charset::trace_text(choice, &body_bytes, MAX_TRACE_BODY_BYTES);`, `body_truncated` 식은 그대로, 판정은 같은 `BodyText`. `judge_body` 문서 주석(`:706`–`:708`)을 새 동작으로.
- [ ] **Step 4: 되돌려 확인** — `judge_line`의 본문 전체 갈래를 `String::from_utf8_lossy(body)`로 되돌리면 `euc_kr_header_body_check_counts_only_error_responses`가 RED, 원복 GREEN(커밋 메시지에).
- [ ] **Step 5: 확인** — `cargo test -p handicap-engine` · `cargo test -p handicap-controller --lib monitor` · `cargo build --workspace --tests` 통과.
- [ ] **Step 6: 커밋** `feat(engine): 본문 검사·미리 실행 본문 글자를 고른 인코딩으로 읽는다 (A3)`

### Task 3: 와이어·컨트롤러 — `Register.decodes_charset = 13` + 옛 부하기 막기 + 점검 기록 본문

**Files:**
- Modify: `crates/proto/proto/coordinator.proto`(`checks_body = 12` `:36` 뒤 `bool decodes_charset = 13;  // 응답 글자 인코딩 자동 판단(A3)을 안다; false = 옛 부하기`), `crates/worker-core/src/client.rs`(`:204` 옆 `decodes_charset: true`), `crates/controller/src/grpc/coordinator.rs`(`PendingAssignment` `:112` 옆 `pub decodes_charset: bool`, `WorkerCaps` `:118`–`:126`·`CURRENT` `:130`에 `decodes_charset`, `PoolEntry` `:215` 옆, `pool_register_idle_with` 분해 `:886`·항목 갱신 `:933`·`:962`, 새 `pool_workers_without_charset`(`:1227` 옆, 같은 꼴), `reject_old_worker` `:2246`–`:2276`, 등록 자리 `WorkerCaps` 채우기 `:2797`, 새 `old_worker_charset_message`(`:2600` 옆)), `crates/controller/src/api/runs.rs`(`pool_old_worker_violation` `:677`에 `decodes_charset: bool` 인자, `build_launch` `:1427` 옆 계산, `:1503` 배정에 칸, `:1640` 호출), 컴파일만: `PendingAssignment {` 리터럴 9곳·`WorkerCaps {` 줄 15곳·`Register {` 리터럴 23곳(청구 장부 — `..Default::default()` 없는 곳만 컴파일러가 가리킨다. `..Default::default()`로 만드는 `coordinator.rs:11530`·`:11712`는 `decodes_charset: false`가 되지만 기대값은 그대로다: 앞(`old_worker_register_on_bundle_run_gets_setup_reason`)은 본문 검사가 없는 벌 run이라 벌 글이 이기고, 뒤(`old_worker_register_on_body_check_run_gets_reason`)는 본문 검사 run이라 본문 검사 글이 먼저 이긴다), `crates/controller/tests/common/mod.rs`(가짜 부하기 caps `:115`·`:123`·`:174`에 `decodes_charset` — 기본 참)
- Test: `coordinator.rs` 모듈 테스트(`body_check_run` `:11593` 꼴), `crates/controller/tests/old_worker_body_check_test.rs`(풀 사례 추가), `crates/proto/tests/run_assignment_env_test.rs`(`checks_body_field_is_12` `:244` 옆), `worker-core/src/client.rs`(`register_announces_checks_body` `:1089` 옆), `crates/controller/src/monitor/check.rs`(`record_body_unchanged_on_body_check_failure` `:3210` 옆)

**Interfaces:**
- Consumes: Task 2의 `handicap_engine::steps_need_charset`
- Produces: `pub fn old_worker_charset_message(worker_ids: &[String]) -> String`(Global Constraints 글), `CoordinatorState::pool_workers_without_charset(&self, ids: &[String]) -> Vec<String>`(정렬), `PendingAssignment.decodes_charset: bool` = `steps_need_charset(&parsed.steps) || (shared.is_none() && steps_need_charset(parsed.setup_steps()))`.

- [ ] **Step 1: 실패하는 테스트**:
  - proto `decodes_charset_field_is_13` — `checks_body_field_is_12`와 같은 꼴(기본값이면 와이어에 안 나감, 칸 없는 옛 바이트는 거짓, 참이면 태그 13).
  - worker-core `register_announces_decodes_charset` — 일반·유휴 Register 둘 다 참.
  - coordinator: `reject_old_worker_charset_body_check_run` — caps `checks_body: true, decodes_charset: false` + `checks_body`·`decodes_charset` 둘 다 참인 run → run 실패·글 `old_worker_charset_message`. `reject_old_worker_charset_only_run` — 같은 caps + `checks_body: false, decodes_charset: true` run → 같은 글. `pre_a1_worker_gets_body_check_message_first` — caps 둘 다 거짓 + 둘 다 참인 run → `old_worker_body_check_message`. `old_worker_runs_scenario_without_charset_needs` — caps 둘 다 거짓 + 둘 다 거짓 run → `None`.
  - `build_launch`(runs.rs 모듈 테스트 — 지금 `checks_body` 계산의 단위 테스트는 없다(A1은 통합 테스트 `old_worker_body_check_test.rs::setup_share_body_check_only_in_setup_allows_old_worker`만), 새로 쓴다: `build_launch`는 `&AppState`를 받는 동기 함수, 모듈의 `state_with` 도우미로 상태를 만든다): `response_charset`만 든 시나리오 → `decodes_charset` 참·`checks_body` 거짓; 준비를 나눠 실행하는 run에서 준비 스텝에만 `response_charset` → 거짓.
  - 풀(`old_worker_body_check_test.rs` 꼴): `pool_old_worker_charset_rejected_before_load` — `Register { checks_body: true, decodes_charset: false, … }` 풀 부하기 + `response_charset: euc-kr`만 든 run → 400 + 글, 예약 풀림, run 행 `failed` 사유.
  - monitor `record_body_decoded_on_euc_kr_body_check_failure` — 응답기 `euc("오류 발생")` + `text/html; charset=euc-kr`, 줄 `{ op: not_contains, value: "오류" }` → 사유 「본문 검사 실패」, `build_record_body(trace, 1024)`의 응답 본문 `== "오류 발생"`, `clipped` 빔(spec R8 A3 테스트).
- [ ] **Step 2: RED 확인** — `cargo test -p handicap-controller --lib old_worker` · `cargo test -p handicap-proto` 컴파일 실패.
- [ ] **Step 3: 구현** — `reject_old_worker`: 조기 반환을 `… && caps.checks_body && caps.decodes_charset`로, 읽기 묶음에 `rw.base.decodes_charset`, 판정 사슬 끝 `else if checks && !caps.checks_body { body_check } else if decodes && !caps.decodes_charset { old_worker_charset_message(&ids) }`. `pool_old_worker_violation`: 앞 조기 반환에 `&& !decodes_charset`, `checks_body` 블록 뒤 같은 꼴의 `decodes_charset` 블록. 문서 주석(`PendingAssignment` `:109`–`:111`·`reject_old_worker` `:2236`–`:2245`·`pool_old_worker_violation` `:673`–`:676`)에 새 칸을 적는다.
- [ ] **Step 4: 확인** — `cargo build --workspace --tests` 0 오류 → `cargo test -p handicap-controller --features in-process` · `cargo test -p handicap-worker-core` · `cargo test -p handicap-proto` 통과. 먼저 `cargo build -p handicap-worker`(e2e가 워커 바이너리를 띄운다).
- [ ] **Step 5: 커밋** `feat: 인코딩 자동 판단을 모르는 옛 부하기를 부하 전에 막는다 (Register.decodes_charset)`

### Task 4: 에디터 모델 — Zod·읽기·지문·머리 덧글

**Files:**
- Modify: `ui/src/scenario/model.ts`(`HttpStepModel` `:220`–`:231`에 `response_charset: z.enum(["utf-8", "euc-kr"]).optional()` — `think_time` 뒤), `ui/src/scenario/yamlDoc.ts`(`normalizeStep` `:1104` 뒤 `...(src.response_charset != null ? { response_charset: src.response_charset } : {})`), `ui/src/scenario/trustPrefs.ts`(`canonStep` `:62`), `ui/src/scenario/statusMode.ts`(`assertHeadHint` `:60`), `ui/src/components/scenario/Inspector.tsx:199`(`assertHeadHint(step.assert, step.response_charset)`), `ui/src/i18n/ko.ts`(`assertHeadBody` `:762` 옆 `assertHeadWithCharset: (head: string, name: string) => \`${head} · ${name}\``(앞 덧글이 없으면 이름만 — 따로 키를 두지 않는다), 인코딩 화면 이름 `charsetNames: { "utf-8": "UTF-8", "euc-kr": "EUC-KR" }`)
- Test: `ui/src/scenario/__tests__/{statusMode,trustPrefs,yamlDoc,problems}.test.ts`에 추가

**Interfaces:**
- Produces: 타입 `ResponseCharset = "utf-8" | "euc-kr"`(model.ts export), `assertHeadHint(asserts: ReadonlyArray<Assertion>, charset?: ResponseCharset): { text: string; tone: "muted" | "warn" } | null` — 지금 결과에 인코딩 조각을 맨 뒤로 붙인다(지금 결과가 `null`이면 인코딩 이름만, tone `muted`; 있으면 tone 그대로).

- [ ] **Step 1: 실패하는 테스트**(먼저 — `tdd-guard`):
  - `statusMode`: `assertHeadHint([body], "euc-kr")` → `{ text: "본문 검사 1개 · EUC-KR", tone: "muted" }` · `([], "euc-kr")` → `"EUC-KR"` muted · `([any, body×32], "utf-8")` → `"상태 코드를 보지 않음 · 본문 검사 32개 · UTF-8"` warn(목업 ③ 셋째 줄 — 실제 `ko.editor.assertHeadAny` 글로 맞춘다) · `([body])`(인코딩 없음) → 지금 결과와 같음.
  - `yamlDoc`: `response_charset: euc-kr` 든 스텝 YAML → 모델 `response_charset === "euc-kr"` · `setStepField(id, ["response_charset"], "utf-8")` → YAML 줄 `response_charset: utf-8`(따옴표 없음), 다시 읽으면 같은 모델 · `setStepField(…, undefined)` → 그 줄이 사라지고 원래 YAML과 바이트 같음.
  - `problems`(실-Zod 드리프트 가드): `response_charset: EUC-KR`인 YAML을 `parseScenarioDoc`에 통과시키면 배너에 `ko.editor.gateInvalidChoiceReceived`의 한국어 글이 든다(기존 enum 갈래 — 새 갈래 없음).
  - `trustPrefs`: `response_charset` 없는 스텝의 지문 = 이 task 전 지문(픽스처 글자를 테스트에 박는다 — 바이트 그대로) · `euc-kr`을 넣으면 지문이 달라지고 끝이 `|cs:euc-kr` · `utf-8`과 `euc-kr` 지문이 서로 다름.
- [ ] **Step 2: RED 확인** — `cd ui && pnpm test statusMode` 등 실패.
- [ ] **Step 3: 구현** — 위 Files. `canonStep`: `const cs = s.response_charset === undefined ? "" : \`|cs:${s.response_charset}\`;`를 `http(...)` 닫는 괄호 **뒤**에 붙인다(앞 글자 불변).
- [ ] **Step 4: 확인** — `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 5: 커밋** `feat(ui): 응답 글자 인코딩 칸 모델·지문·머리 덧글 (A3)`

### Task 5: 에디터 화면 — 안 A 세 칸 단추

**Files:**
- Create: `ui/src/components/scenario/CharsetEditor.tsx`, `ui/src/components/scenario/__tests__/CharsetEditor.test.tsx`
- Modify: `ui/src/components/scenario/AssertEditor.tsx`(`:30` `<BodyCheckEditor />` 뒤 `<CharsetEditor step={step} />`), `ui/src/i18n/ko.ts`(Global Constraints 「에디터 문구」 — `ko.editor.charsetLabel`·`charsetAuto`·`charsetUtf8`·`charsetEucKr`·`charsetHelpAutoBefore`(`본문이 올바른 UTF-8이면 UTF-8로, 아니면 응답 헤더나 HTML `)·`charsetHelpAutoAfter`(`에 적힌 인코딩으로 읽습니다. 미리 실행에서 한글이 깨져 보이면 EUC-KR로 바꿔 보세요.`)·`charsetHelpUtf8`·`charsetHelpEucKr`·`charsetHelpScope`)
- Test: 새 테스트 + `AssertEditor.test.tsx`에 한 줄

**Interfaces:**
- Consumes: Task 4의 `ResponseCharset`·`assertHeadHint`, store `setStepField`
- Produces: `export function CharsetEditor({ step }: { step: HttpStep }): JSX.Element`

- [ ] **Step 1: 실패하는 테스트**:
  - 칸 없음 → 「자동」이 눌린 상태(`aria-checked`/선택 표시 — `Segmented`가 쓰는 속성), 안내 글 자동 + 둘째 글. 「EUC-KR」 누름 → `setStepField(step.id, ["response_charset"], "euc-kr")`, 안내 글이 EUC-KR 글로. 「자동」으로 돌아옴 → `setStepField(…, undefined)`. `response_charset: "utf-8"` 스텝 → 「UTF-8」 선택·UTF-8 안내 글.
  - `yamlError`가 있으면 세 단추 모두 비활성(`StatusEditor`의 `locked`와 같은 조건).
  - 단추 묶음 접근 이름 = 「응답 글자 인코딩」(`getByRole("radiogroup", { name: "응답 글자 인코딩" })` — `Segmented`의 실제 역할로).
  - `AssertEditor`: 구획 안에 상태 코드 → 본문 검사 → 응답 글자 인코딩 순서.
  - 접힌 머리(Inspector): `response_charset: euc-kr` + 본문 줄 1개 스텝에서 「응답 검증」을 접으면 머리에 「본문 검사 1개 · EUC-KR」.
- [ ] **Step 2: 구현** — 목업 ① 구조·클래스 그대로: 감싸개 `mt-1 flex min-w-0 flex-col gap-2 border-t border-slate-200 pt-2`, 이름 `<span className="text-xs text-slate-600">`, `Segmented` 는 `StatusEditor`(`AssertEditor.tsx:110`)와 같은 `size="sm"`·`className="w-full"`, 값 키 `"auto" | "utf-8" | "euc-kr"`(「자동」 = 칸 없음), 안내 둘 `<p className="text-xs text-slate-500">`(자동 글은 `{before}<code>&lt;meta&gt;</code>{after}` — 테스트는 `p.textContent`가 Global Constraints 글과 같음을 단언).
- [ ] **Step 3: 목업 대조**(working-rules §4): `pnpm dev` + Playwright로 인스펙터 294px·360px·넓은 화면에서 목업 ①③④와 나란히 스크린샷 — 단추 글자 한 줄(`getClientRects().length === 1`), 칸 넘침 0(`scrollWidth <= clientWidth`), 접힌 머리 셋째 줄 꼴(가장 긴 조합)이 잘리지 않고 감겨 인코딩 조각이 보임. 다르면 고치고 다시.
- [ ] **Step 4: 확인** — `cd ui && pnpm lint && pnpm test && pnpm build` 통과.
- [ ] **Step 5: 커밋** `feat(ui): 응답 검증 구획에 응답 글자 인코딩 단추 (A3 안 A)`

### Task 6: 측정·라이브 검증 (코드 변경 없음 — 결과는 finish-slice가 build-log에)

- [ ] **Step 1: 요청당 CPU** — `/perf-ab master`: ① 본문 줄 없는 시나리오 ② 본문 전체 `not_contains` 1줄 + 132 KB 한글 UTF-8 본문 ③ 경로 줄 `$.code one_of` 1줄 + 한글 UTF-8 JSON 본문(24 KB) — ①②③은 master 대비 **잡음 범위 안**이어야 한다(master도 ②에서 UTF-8 확인을 한 번 하고 ③에선 하지 않는다 — 넘으면 확인을 두 번 하는 결함이니 STOP·보고) ④ ②의 줄 + 106 KB EUC-KR 본문(`charset=euc-kr`) — 수치로만 적는다(새 기능의 비용, master는 같은 일을 하지 않는다).
- [ ] **Step 2: 라이브 검증 표**(`/live-verify`, 워크트리 바이너리 — 먼저 `cargo build -p handicap-worker -p handicap-controller`):

  | US | 절차 | 통과 신호 |
  |---|---|---|
  | US3 | 응답기 경로 셋: `/euc`(EUC-KR 본문, 헤더 charset 없음·`<meta>` 없음, 응답 절반에 「오류」) · `/euc-hdr`(같은 본문 + `charset=euc-kr`) · `/latin1`(UTF-8 본문 + `charset=ISO-8859-1`). `/euc` 스텝을 미리 실행 → 깨짐 확인 → 에디터에서 「EUC-KR」 → 「본문에 `오류` 포함하지 않음」 줄 → 미리 실행 → run | 미리 실행 본문 한글 정상, run 오류 수 = 응답기가 「오류」를 준 수(응답기 기록과 대조). `/euc-hdr`·`/latin1`은 자동 그대로 미리 실행 한글 정상 |
  | 모니터 | `/euc-hdr` 스텝 보드 칸(본문 검사 줄 또는 `body` 조건) 미리 보기·점검 기록 열기 | 미리 보기·점검 기록 응답 본문 한글 정상 |
  | 옛 부하기 | master 부하기(아래)를 풀에 붙이고 `response_charset`만 든 run | run 시작 400 + 새 글, 부하 0건 |
  | 왕복 | 「EUC-KR」 → 「자동」 | YAML이 원래 바이트와 같음(저장 뒤 `GET /api/scenarios/{id}`의 `yaml`) |

  옛 부하기 바이너리: 스크래치에 master 워크트리(`git worktree add --detach <스크래치 절대경로>/a3-old master` — `master`는 메인 체크아웃에 걸려 있어 `--detach` 없이는 거부된다) → `cargo build -p handicap-worker`를 그 안에서 `CARGO_TARGET_DIR=<스크래치 절대경로>/a3-old-target`(절대경로)로 → 그 `worker`를 풀 모드로 이 워크트리 컨트롤러에 붙인다. 끝나면 `git worktree remove`.

  극단값: 인스펙터 294px·360px에서 「응답 검증」 접힌 머리 가장 긴 조합(「상태 코드를 보지 않음 · 본문 검사 32개 · UTF-8」) — 인코딩 조각이 보이는지 rect로. `AssertEditor`를 띄우는 모든 진입 화면(`grep -rn 'AssertEditor' ui/src --include='*.tsx'`)에서 단추가 보이는지.
- [ ] **Step 3: 릴리즈 노트 줄 초안**(finish-slice가 §B144 (5)에 옮긴다): 「스텝마다 응답 글자 인코딩(자동·UTF-8·EUC-KR) — 자동은 올바른 UTF-8 → 헤더 charset → HTML `<meta>` 순서로, 본문 검사·미리 실행 화면에 쓰임(값 추출은 그대로 UTF-8)」 · 「`response_charset`이 든 시나리오·보드 파일은 옛 버전 앱·TUI가 읽지 못함」 · 「본문 검사 줄이나 응답 글자 인코딩이 든 run은 옛 부하기(A1·A2 포함)에서 시작 전에 막힘」.
- [ ] **Step 4: 보안 표면** — `finish-slice` §0 grep을 돌린다. 매치가 0이어도 판단으로 `security-reviewer`를 돌린다(spec 「보안 리뷰」: charset 디코딩 입력 — 헤더·`<meta>` 낱말 읽기, 1024바이트 창, 풀린 글자 크기 상한(`trace_text`), 부하 경로 전체 풀기의 메모리).

---

## 청구 장부 (plan이 기대는 사실과 그 명령 — 디스패치 전 다시 돌린다)

| 사실 | 명령 |
|---|---|
| 워크스페이스에 `encoding_rs = "0.8"` 있음, 엔진엔 없음(컨트롤러만) | `grep -n '^encoding_rs' Cargo.toml` · `grep -rn encoding_rs crates/*/Cargo.toml` |
| `Encoding::for_label_no_replacement`·`for_bom`·`decode_without_bom_handling`·`EUC_KR` 존재(잠긴 0.8.35) | `grep -n 'pub fn for_label_no_replacement\|pub fn for_bom\|pub fn decode_without_bom_handling<\|pub static EUC_KR:' ~/.cargo/registry/src/*/encoding_rs-0.8.35/src/lib.rs` (네 줄) |
| 판정 자리는 executor 둘뿐(`:401` 부하·`:859` 미리 실행), 나머지 `judge_body(`는 checks 모듈 테스트 넷 | `grep -rn 'judge_body(' crates --include='*.rs'` |
| 미리 실행 화면 글자 `from_utf8_lossy` `:845`, `MAX_TRACE_BODY_BYTES` `:502`, 1 MiB 테스트 `:2136`·`:2172` | `grep -n 'from_utf8_lossy\|MAX_TRACE_BODY_BYTES' crates/engine/src/executor.rs` |
| `judge_line` 본문 전체 줄 `from_utf8_lossy` `:814`, 경로 줄 `parsed.shallow(body)` | `grep -n 'from_utf8_lossy\|parsed.shallow' crates/engine/src/checks/mod.rs` |
| `BodyJson::parse(&str) -> Option<BodyJson<'static>>` | `grep -n 'pub fn parse' -A2 crates/engine/src/checks/cmp.rs` |
| `HttpStep {` 구조체 리터럴 29곳(정의·함수 반환형·`impl` 제외, 전부 테스트 코드) | `grep -rn 'HttpStep {' crates --include='*.rs' \| grep -v 'pub struct' \| grep -v -- '-> \|impl ' \| wc -l` |
| `HttpStep`는 `deny_unknown_fields`, 마지막 칸 `think_time` | `grep -n 'pub struct HttpStep' -B2 -A22 crates/engine/src/scenario.rs` |
| `steps_have_body_checks` `:608`, 재수출 `lib.rs:46` | `grep -n 'fn steps_have_body_checks' crates/engine/src/checks/mod.rs` · `grep -n 'steps_have_body_checks' crates/engine/src/lib.rs` |
| `Register` 마지막 칸 `checks_body = 12` | `grep -n 'message Register' -A14 crates/proto/proto/coordinator.proto` |
| `PendingAssignment {` 리터럴 9곳(정의·함수 반환형 제외) | `grep -rn 'PendingAssignment {' crates --include='*.rs' \| grep -v 'pub struct' \| grep -v -- '-> ' \| wc -l` |
| `Register {` 리터럴 23곳, 파일 8개(proto 테스트 둘·컨트롤러 테스트 넷·coordinator·worker-core) | `grep -rn 'Register {' crates --include='*.rs' \| grep -v 'pub struct\|-> \|impl \|RegisterIdle\|IdleRegister\|Unregister' \| wc -l` · `grep -rln 'Register {' crates --include='*.rs'` |
| serde_json `from_slice`는 앞 UTF-8 BOM·글자열 안 EUC-KR 바이트를 거절(경로 줄 「먼저 바이트 파싱」의 근거) | 스크래치 크레이트 `serde_json::from_slice::<Value>(b"\xEF\xBB\xBF{…}")`·`(b"{\"a\":\"\xB0\xA1\"}")` → 둘 다 `is_ok()=false`(2026-12-19 실행) |
| 모니터가 `body_truncated`를 「응답 본문이 너무 큼」으로 씀 | `grep -n 'body_truncated' crates/controller/src/monitor/check.rs` |
| `WorkerCaps {` 줄 15곳(정의·`impl` 제외 — `CURRENT` `:130`·분해 `:886` 포함) | `grep -rn 'WorkerCaps {' crates --include='*.rs' \| grep -v 'pub struct\|impl WorkerCaps'` |
| `reject_old_worker` 사슬(본문까지 → 벌 → 본문 검사) `:2246`–`:2276` | `grep -n 'pub async fn reject_old_worker' -A35 crates/controller/src/grpc/coordinator.rs` |
| `pool_old_worker_violation` `:677`, `build_launch`의 `checks_body` `:1427`, 호출 `:1640` | `grep -n 'checks_body' crates/controller/src/api/runs.rs` |
| 가짜 부하기 caps `tests/common/mod.rs:115`·`:123`·`:174` | `grep -n 'checks_body' crates/controller/tests/common/mod.rs` |
| 점검 기록 A1 테스트 `record_body_unchanged_on_body_check_failure` `check.rs:3210` | `grep -n 'fn record_body_unchanged_on_body_check_failure' crates/controller/src/monitor/check.rs` |
| UI `HttpStepModel` `.strict()` `:220`–`:231`, `normalizeStep` 반환 `:1095`–`:1105`, `canonStep` http 글자 `:62` | `grep -n 'export const HttpStepModel' -A12 ui/src/scenario/model.ts` · `grep -n 'think_time != null' ui/src/scenario/yamlDoc.ts` · `grep -n 'return \`http(' ui/src/scenario/trustPrefs.ts` |
| `assertHeadHint` 호출은 Inspector 하나(`:199`) | `grep -rn 'assertHeadHint(' ui/src --include='*.ts*' \| grep -v __tests__` |
| Zod enum 오류는 `problems.ts`의 기존 enum 갈래가 한국어로 바꾼다 | `grep -n 'Invalid enum value' ui/src/scenario/problems.ts` |
| `StatusEditor`의 `Segmented` 꼴(`size="sm"`·`className="w-full"`·`locked`) `AssertEditor.tsx:110` | `grep -n 'Segmented\|locked' ui/src/components/scenario/AssertEditor.tsx` |
| 다음 §B 번호 = 144 | `grep -n '^### B' docs/roadmap.md \| tail -1` |

REVIEW-GATE: APPROVED
