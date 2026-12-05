# error-kind-detail Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 전송 실패 「기타」를 이름 붙는 종류 다섯과 운영체제 오류 번호(`other_os_<n>`)로 나누고, 화면에서 만드는 새 run에 연결 제한 시간 기본값 `min(10, 요청 제한 시간 − 1)`초를 싣는다.

**Architecture:** 분류는 엔진 `error_kind.rs` 한 곳에서 넓힌다 — 종류 글자는 이미 문자열로 proto·DB·리포트를 지나므로 그 층들은 고치지 않고, 준비 구간 수신 필터와 화면 라벨만 맞춘다. 연결 제한 시간 기본값은 서버·엔진을 건드리지 않고 화면의 실행 창·스케줄 폼이 「따름 | 고른 값」 상태로 싣는다.

**Tech Stack:** Rust(engine·controller 테스트), TypeScript/React(Vitest·RTL).

**Spec:** `docs/superpowers/specs/2026-12-05-error-kind-detail-design.md` — 모든 task가 이 문서의 절 번호(A1–A6, B1–B5, R1–R13)를 가리킨다. 구현자는 spec을 함께 읽는다.

## Global Constraints

- 최상위 `reqwest::Error`의 `Display`/`Debug`는 쓰지 않는다(테스트 진단 출력 포함). 체인은 `e.source()`부터, 링크마다 개별 `to_string()`만 (R4, ADR-0050).
- 와이어 글자(정확히): `connection_aborted` `network_unreachable` `permission_denied` `too_many_open_files` `canceled` `other_os_<n>`(`n` = `1..=99_999`, 앞자리 0 없음).
- 화면 라벨(정확히): 「연결 중단(abort)」 「네트워크 도달 불가」 「연결 차단됨(권한)」 「테스터 파일 핸들 부족」 「요청 취소됨(연결 닫힘)」 「기타 (운영체제 오류 <n>)」.
- 규칙 순서(A3): 1 io 스캔 → 2 타임아웃 → 3 DNS → 4 조기 종료 → 5 TLS → 6 운영체제 번호 → 7 취소 → 8 `other`.
- 파일 핸들 번호: `cfg(unix)` 23·24, `cfg(windows)` 10024, 그 밖 플랫폼 없음.
- 연결 제한 시간 기본값: 요청 제한 시간이 유한한 수이고 2 이상이면 `min(10, 요청 제한 시간 − 1)`, 아니면 없음(키를 싣지 않음).
- proto·DB 마이그레이션·서버 검증·엔진 `executor.rs`는 고치지 않는다.
- 화면 문구는 `ui/src/i18n/ko.ts` 경유(ADR-0035). UI 커밋 전 `pnpm lint && pnpm test && pnpm build`.
- 커밋·게이트 명령에 `| tail`/`| head` 금지, `--no-verify` 금지. 커밋 메시지는 `-F <파일>`.
- `tdd-guard`(`.claude/hooks/tdd-guard.sh`): `#[cfg(test)]`가 이미 든 `.rs` 파일은 언제나 고칠 수 있다(63–65행) — `error_kind.rs`·`section.rs`·`coordinator.rs`가 그렇다. 그런 표시가 없는 운영 파일(`crates/engine/src/lib.rs`, `ui/src`의 운영 파일)은 테스트 경로 파일(`/tests/*.rs`·`__tests__`·`.test.ts(x)`)의 변경이 먼저 있어야 한다. 그래서 Task 1은 `lib.rs`를 건드리지 않고(`pub mod error_kind`로 이미 닿는다), Task 2·3은 Step 1이 테스트 파일이다.

## Review Focus

1. **지금 분류되는 실패가 다른 종류로 옮겨 가는 것** — tokio-rustls 핸드셰이크 종료(`UnexpectedEof` + 글자 `tls handshake eof`)는 `tls` 그대로여야 한다. Task 1 Step 2의 `order_*` 테스트.
2. **범위 밖 운영체제 번호가 전역 글자 표를 키우는 것** — `ErrorKind::OtherOs(u32)`는 공개 변형이라 누가 큰 값을 넣어도 `as_str`가 표에 넣지 않고 `"other"`를 돌려줘야 한다. Task 1 Step 2 `as_str_clamps_out_of_range`.
3. **요청 제한 시간 칸이 비정상일 때 연결 제한 시간 칸** — 0·음수·빈칸(NaN)에서 기본값이 「없음」이고 칸이 비어야 한다(0 이하 값이 칸에 보이면 안 된다). Task 3 Step 1 `defaultConnectTimeout` 표.
4. **옛 프리셋·다시 실행이 조용히 10초를 얻는 것** — 프리필된 「키 없음」은 요청에도 키가 없어야 한다(US4). Task 3 Step 2 `prefill_without_key_sends_no_key`·`preset_without_key_sends_no_key`.
5. **`__proto__` 같은 종류 글자** — 라벨 조회가 원형 객체를 돌려주면 렌더가 깨진다. Task 2 Step 1 `errorKindLabel("__proto__")`.

---

### Task 1: 엔진 — 종류 다섯 + `OtherOs` + 준비 구간 필터 + 문서

**Files:**
- Modify: `crates/engine/src/error_kind.rs`
- Modify: `crates/engine/src/section.rs:266-268` (`is_section_failure_kind`)
- Modify(주석만): `crates/engine/src/aggregator.rs:43`, `crates/worker/src/lib.rs:991`
- Modify(인덱스 한 줄): 루트 `CLAUDE.md`
- Test: `crates/controller/src/grpc/coordinator.rs`의 `ingest_accepts_every_kind_the_engine_can_produce`(4268행 부근)
- Modify: `docs/adr/0050-transport-error-taxonomy.md`, `crates/engine/CLAUDE.md`

**Interfaces:**
- Produces:
  - `ErrorKind`의 새 단위 변형 `ConnectionAborted`·`NetworkUnreachable`·`PermissionDenied`·`TooManyOpenFiles`·`Canceled`(`ALL`의 끝, `BlankVar` 뒤에 이 순서로)와 데이터 변형 `OtherOs(u32)`(`ALL`에 없음).
  - `ErrorKind::other_os(n: i32) -> Option<ErrorKind>` — `1..=99_999`만 `Some(OtherOs(n as u32))`.
  - `ErrorKind::as_str(&self) -> &'static str` — 시그니처 그대로. `OtherOs(n)`은 범위 안이면 `other_os_<n>`(전역 표에 번호마다 한 번), 범위 밖이면 `"other"`.
  - `pub fn is_other_os_wire(s: &str) -> bool` (`error_kind.rs` — `lib.rs`는 고치지 않는다, `crate::error_kind::is_other_os_wire`로 부른다). `other_os_` 뒤가 ASCII 숫자만 1–5자이고 첫 글자가 `1`–`9`일 때만 참(`parse::<u32>()`는 `+1`을 받으므로 쓰지 않는다 — 화면 정규식 `^other_os_([1-9][0-9]{0,4})$`와 같은 집합).
  - `classify_send_error`·`io_kind_class` 시그니처 그대로.

- [ ] **Step 1: 컨트롤러 수신 테스트를 먼저 고친다(RED)** — `ingest_accepts_every_kind_the_engine_can_produce`의 `sent`에 `("other_os_10055", 1)`을 더하고 거부 글자 `"other_os_"`, `"other_os_0"`, `"other_os_012"`, `"other_os_100000"`, `"other_os_1x"`, `"other_os_+1"`을 `"not-a-kind"`와 같은 자리에 더한다. 단언: 저장된 `failure_kinds`에 `other_os_10055`가 있고 거부 글자 여섯은 없다. 실행 `cargo nextest run -p handicap-controller ingest_accepts_every_kind` → FAIL(`other_os_10055` 없음).

- [ ] **Step 2: `error_kind.rs` 단위 테스트를 쓴다(RED)** — 기존 `Node`·`io_node` 도우미를 쓴다. 운영체제 번호가 든 io 오류는 `std::io::Error::from_raw_os_error(n)`. 테스트 이름과 단언:
  - `io_kind_maps_new_named_kinds`: `ConnectionAborted → ConnectionAborted`, `HostUnreachable`·`NetworkUnreachable`·`NetworkDown → NetworkUnreachable`, `PermissionDenied → PermissionDenied`.
  - `fd_exhaustion_codes_map`(`#[cfg(unix)]`): `from_raw_os_error(24)`·`(23)` → `Some(TooManyOpenFiles)`. `#[cfg(windows)]` 짝: `10024`.
  - `first_mapped_io_wins`: `io::Error::new(ConnectionAborted, Node("x", Some(Box::new(io::Error::from(ConnectionReset)))))` — 두 io 오류 사이에 `Node`를 끼운다(io 오류 안에 io 오류를 바로 넣으면 std `source()` 위임이 안쪽을 건너뛰어 「첫 것이 이긴다」를 보지 못한다) → `ConnectionAborted`. 짝: 순서를 뒤집은 체인 → `ConnectionReset`(A3 ②).
  - `os_code_rule`: 분류 합성 함수(아래 Step 3의 `classify_chain`)에 `Node("boom", Some(Box::new(from_raw_os_error(N))))` → `OtherOs(N)`. `N`은 그 플랫폼에서 규칙 1에 안 걸리는 번호 — unix는 `ENOBUFS`(리눅스 105·맥 55)를 `cfg(target_os)`로, 그리고 경계 `os_code_bounds`: `ErrorKind::other_os(0) == None`, `other_os(1) == Some(OtherOs(1))`, `other_os(99_999) == Some(..)`, `other_os(100_000) == None`, `other_os(-1) == None`.
  - `wrapped_os_error_is_other`: `std::io::Error::other(from_raw_os_error(N))` 한 덩이 → `Other`(std `source()` 위임으로 안쪽이 안 걸어진다). 한계를 못박는 테스트라 규칙 6이 없어도 통과한다 — 규칙 6 자체는 `os_code_rule`이 지킨다.
  - `dns_shaped_fd_exhaustion`(`#[cfg(unix)]`): 체인 `Node("dns error", Some(from_raw_os_error(24)))`, `is_connect = true` → `TooManyOpenFiles`(지금은 규칙 3으로 `dns` — spec A3 ②가 못박으라고 한 예).
  - `order_tls_eof_stays_tls`: `io::Error::new(UnexpectedEof, "tls handshake eof")` → `Tls`. `order_os_code_with_tls_text_stays_tls`: `Node("tls handshake failed", Some(from_raw_os_error(N)))` → `Tls`.
  - `order_timeout_before_os_code`: 체인 `Node("boom", Some(from_raw_os_error(N)))`(운영체제 번호가 든 io 오류가 체인에 **있어야** 한다)에 `is_timeout = true`, `is_connect = false` → `Timeout`; `is_connect = true` → `ConnectTimeout`.
  - `canceled_measured_shapes`: 글자 체인 `["client error (Canceled)", "operation was canceled", "connection was not ready"]` → `Canceled`; 끝이 `"connection closed before message completed"`면 → `ConnectionReset`; `["client error (Canceled)"]`만 → `Canceled`; `["client error (Canceled)", "tls handshake"]` → `Tls`.
  - `as_str_interns_once`: `OtherOs(10055).as_str() == "other_os_10055"`이고 두 번 부른 포인터가 같다(`std::ptr::eq`). `as_str_clamps_out_of_range`: `OtherOs(0).as_str() == "other"`, `OtherOs(100_000).as_str() == "other"`.
  - `is_other_os_wire_bounds`: 참 = `other_os_1`·`other_os_99999`·`other_os_10055`; 거짓 = `other_os_`·`other_os_0`·`other_os_012`·`other_os_100000`·`other_os_1x`·`other`·`other_os_-1`·`other_os_+1`·`other_os_ 1`·`OTHER_OS_1`.
  - `all_and_wire_strings_are_pinned`에 다섯 줄을 `BlankVar` 뒤에 더한다.
  실행 `cargo nextest run -p handicap-engine error_kind` → 컴파일 실패(RED).

- [ ] **Step 3: 구현** (`error_kind.rs`)
  - `error_kinds!` 매크로가 단위 변형 목록 뒤에 `OtherOs(u32)`를 넣은 열거형을 만들게 고친다. `ALL`은 단위 변형만(주석: 「고정 종류 전부 — `OtherOs`는 값이 열려 있어 목록에 없다」). `derive`는 그대로(`Copy, Eq, Ord, Hash`).
  - 전역 표: `static OTHER_OS: LazyLock<Mutex<BTreeMap<u32, &'static str>>>`. 잠금은 `lock().unwrap_or_else(PoisonError::into_inner)`. 범위 밖 번호는 표에 넣지 않고 `"other"`.
  - `io_kind_class`에 새 io 종류와, 같은 걷기에서 `raw_os_error()`가 파일 핸들 번호인 io 오류 → `TooManyOpenFiles`.
  - 분류 본체를 테스트할 수 있게 가른다: `fn classify_chain(src: Option<&(dyn Error + 'static)>, is_timeout: bool, is_connect: bool) -> ErrorKind`가 규칙 1–8을 돌고, `classify_send_error(e)`는 `classify_chain(e.source(), e.is_timeout(), e.is_connect())`만 부른다. 기존 동작(규칙 1–5·`None` 원천 → `Other`)은 그대로.
  - 규칙 6: 같은 `source()` 걷기에서 `raw_os_error()`가 `ErrorKind::other_os`로 `Some`인 첫 io 오류.
  - 규칙 7: 링크 글자에 `operation was canceled` 또는 `client error (Canceled)`가 든 것.
  - `section.rs` `is_section_failure_kind`에 `|| crate::error_kind::is_other_os_wire(k)`.

- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-engine` 전체, `cargo nextest run -p handicap-controller ingest_accepts_every_kind` → PASS. `cargo clippy --workspace --all-targets -- -D warnings` 통과.

- [ ] **Step 5: 되돌려 확인** — ① 규칙 6을 규칙 5 앞으로 옮기면 `order_os_code_with_tls_text_stays_tls`가 RED ② 규칙 7을 규칙 4 앞으로 옮기면 `canceled_measured_shapes`의 둘째 단언이 RED ③ `as_str`의 범위 검사를 지우면 `as_str_clamps_out_of_range`가 RED ④ `is_section_failure_kind`의 새 항을 지우면 Step 1 테스트가 RED ⑤ 규칙 1에 `UnexpectedEof`를 넣으면 `order_tls_eof_stays_tls`가 RED ⑥ 규칙 6을 규칙 2 앞으로 옮기면 `order_timeout_before_os_code`가 RED ⑦ 파일 핸들 번호 검사를 규칙 3 뒤로 옮기면(또는 지우면) `dns_shaped_fd_exhaustion`이 RED. 일곱 모두 확인하고 원복한다. 결과를 보고서에 적는다.

- [ ] **Step 6: 실제 reqwest 통합 테스트는 두지 않는다(결정)** — spec A3의 측정(맥, 받자마자 닫는 리스너 40회 중 2회)은 확률적이고, CI는 `ubuntu-latest`뿐이라(`.github/workflows/ci.yml` 12·39·65행) 리눅스에서 `canceled`가 나오는 비율을 저작 시점에 잴 수 없다. 나오지 않으면 CI가 매번 실패하므로 spec A3 끝 문장대로 합성 체인(`canceled_measured_shapes`)으로만 증명한다. 대신 `crates/engine/tests/error_kind.rs`의 기존 실제-reqwest 테스트가 전부 그대로 통과하는지 확인한다(`cargo nextest run -p handicap-engine --test error_kind`) — 지금 분류되는 실패가 옮겨 가지 않았다는 실물 증거(R1·R2). 실제로 `canceled`가 찍히는지는 Task 4 라이브에서 받자마자 닫는 응답기로 본다(나오지 않으면 「맥 측정에서만 확인」으로 §B에 적는다).

- [ ] **Step 7: 문서** — ADR-0050 Decision에 불릿 하나: 종류 다섯 + `other_os_<n>`(값이 열린 종류, 번호만 싣는 이유, `UnexpectedEof`·`NotConnected`에 이름을 붙이지 않은 이유, 규칙 순서 6·7이 기존 규칙 뒤라는 점). 제목 줄의 「9종」, 14행 「kind 9종 와이어 계약」 불릿, 15행 「분류 규칙 5단」 불릿을 지금 것(고정 14종 + `other_os_<n>`, 규칙 8단)으로 고친다. 같이 낡는 주석 둘도 고친다: `crates/engine/src/aggregator.rs:43`(「the 8-variant」), `crates/worker/src/lib.rs:991`(「9-way」) — 주석만 바뀌는 `.rs`다. 루트 `CLAUDE.md` 결정 인덱스 0050 줄의 「send-실패 8종 kind」도 「send-실패 kind」로(숫자를 빼 다시 낡지 않게). `crates/engine/CLAUDE.md` 오픈루프 절 `error_kind_stats` 줄 뒤에 한 줄: `OtherOs`는 `ALL`에 없고 `as_str`가 전역 표로 글자를 돌려준다, 새 고정 종류를 더하면 `is_section_failure_kind`는 `ALL`로 따라오지만 화면 라벨(`ko.report.errorKinds.labels`)은 따로 (error-kind-detail).

- [ ] **Step 8: 커밋** — `git add crates/engine crates/controller crates/worker/src/lib.rs docs/adr/0050-transport-error-taxonomy.md CLAUDE.md`, 메시지 `feat(engine): 전송 실패 종류 다섯 + 운영체제 오류 번호(other_os_<n>)`. 단일 FOREGROUND 호출(600000ms).

---

### Task 2: 화면 — 종류 라벨 한 곳으로

**Files:**
- Create: `ui/src/report/errorKindLabel.ts`
- Test: `ui/src/report/__tests__/errorKindLabel.test.ts`
- Modify: `ui/src/i18n/ko.ts`(`report.errorKinds.labels` + `otherOs`), `ui/src/components/report/ErrorKindTable.tsx:30`, `ui/src/components/report/SetupSection.tsx:20-21`, `ui/src/print/stepStatus.ts:262`, `ui/src/print/setupTable.ts:74-78`

**Interfaces:**
- Produces: `export function errorKindLabel(kind: string): string`.

- [ ] **Step 1: 테스트(RED)** — `errorKindLabel.test.ts`:
  - 새 다섯 글자 → Global Constraints의 라벨 글자 그대로(리터럴로 적는다 — `ko`를 다시 부르지 않는다).
  - `"other_os_10055"` → `"기타 (운영체제 오류 10055)"`.
  - `"connect_timeout"` → `"연결 수립 타임아웃"`, `"other"` → `"기타"`.
  - `"mystery_kind"` → `"mystery_kind"`, `"__proto__"` → `"__proto__"`, `"constructor"` → `"constructor"`, `"other_os_0"` → `"other_os_0"`, `"other_os_1x"` → `"other_os_1x"`.
  실행 `pnpm test errorKindLabel` → FAIL.

- [ ] **Step 2: 구현** — `ko.report.errorKinds.labels`에 다섯 키, `ko.report.errorKinds.otherOs: (n: string) => \`기타 (운영체제 오류 ${n})\``. `errorKindLabel`: `Object.hasOwn(labels, kind)`면 라벨, `/^other_os_([1-9][0-9]{0,4})$/`면 `otherOs`, 아니면 `kind`. 네 곳이 이 함수를 쓰게 바꾼다(각 파일의 `labels` 지역 변수가 다른 데 안 쓰이면 지운다).

- [ ] **Step 3: 네 곳 배선 테스트** — 각 소비처의 기존 테스트 파일(`ErrorKindTable`·`SetupSection`·`stepStatus`·`setupTable`의 `__tests__`)에 `other_os_10055` 한 건을 넣은 케이스를 더해 「기타 (운영체제 오류 10055)」가 렌더·문자열에 나오는지 단언. 되돌려 확인: 한 곳을 옛 `labels[kind] ?? kind`로 되돌리면 그 케이스가 RED.

- [ ] **Step 4: 게이트** — `cd ui && pnpm lint && pnpm test && pnpm build`. `grep -rn "labels\[" ui/src/components/report ui/src/print ui/src/report --include="*.ts" --include="*.tsx" | grep -v __tests__`에 종류 라벨 조회가 `errorKindLabel.ts` 말고 남아 있지 않아야 한다(baseline에서는 `ErrorKindTable.tsx:30`의 `t.labels[k.kind]`·`stepStatus.ts:262`·`setupTable.ts`·`SetupSection.tsx` 네 곳이 걸린다 — `ErrorKindTable`은 `t = ko.report.errorKinds` 별칭이라 `errorKinds.labels` 글자로는 안 잡힌다. 다른 종류의 `labels[` 줄이 섞여 나오면 눈으로 가른다).

- [ ] **Step 5: 커밋** — 메시지 `feat(ui): 전송 실패 종류 라벨을 errorKindLabel 하나로 + 새 종류 라벨`.

---

### Task 3: 화면 — 연결 제한 시간 기본값

**Files:**
- Modify: `ui/src/components/run/profileForm.ts` (도우미 추가)
- Modify: `ui/src/components/run/RunDialog.tsx` (163–167, 209–225, 354–356, 378–387, 486–516, 1141행 부근)
- Modify: `ui/src/components/run/ScheduleForm.tsx` (150–152, 421–424행 부근)
- Modify: `ui/src/i18n/ko.ts` (`loadModel.connectTimeoutHint`·`connectTimeoutPlaceholder`)
- Test: `ui/src/components/run/__tests__/profileForm.test.ts`, `RunDialog.test.tsx`, `ScheduleForm.test.tsx`

**Interfaces:**
- Produces (`profileForm.ts`):
  - `export function defaultConnectTimeout(httpTimeout: number): string` — 유한하고 2 이상이면 `String(Math.min(10, Math.floor(httpTimeout) - 1))`, 아니면 `""`.
  - `export function connectDiffersFromDefault(draft: string, httpTimeout: number): boolean` — `draft.trim() !== defaultConnectTimeout(httpTimeout)`.
- 상태 모양(두 폼 공통): `const [connectChoice, setConnectChoice] = useState<string | null>(…)`, `const connectTimeout = connectChoice ?? defaultConnectTimeout(httpTimeout)`. 아래로 내려가는 `connectTimeout` 이름·`buildProfile` 입력은 그대로.

- [ ] **Step 1: 도우미 테스트(RED)** — `profileForm.test.ts`에 표: `defaultConnectTimeout(30) === "10"`, `(11) === "10"`, `(10) === "9"`, `(5) === "4"`, `(2) === "1"`, `(1) === ""`, `(0) === ""`, `(-3) === ""`, `(NaN) === ""`, `(600) === "10"`. `connectDiffersFromDefault("", 30) === true`, `("10", 30) === false`, `(" 10 ", 30) === false`, `("5", 30) === true`, `("", 1) === false`.

- [ ] **Step 2: 실행 창 테스트(RED)** — `RunDialog.test.tsx`. 요청 본문은 기존 테스트가 쓰는 방식(fetch 호출의 본문 JSON)으로 읽는다.
  - 골든 `DEFAULT_SIMPLE_PROFILE`(94행)에 `connect_timeout_seconds: 10`을 더한다.
  - `new_run_follows_http_timeout`: 상세 모드에서 요청 제한 시간을 5로 → 연결 제한 시간 칸 값 `4`, 제출 본문 `connect_timeout_seconds === 4`.
  - `new_run_http_1_sends_no_key`: 요청 제한 시간 1 → 칸이 비고 본문에 키가 없다(`not.toHaveProperty`).
  - `cleared_field_sends_no_key`: 칸을 비우고 제출 → 키 없음. 그 뒤 요청 제한 시간을 바꿔도 칸은 빈 채.
  - `typed_value_does_not_track`: 칸에 7을 적고 요청 제한 시간을 20으로 → 칸 `7`, 본문 `7`.
  - `prefill_without_key_sends_no_key`: `initial` 프로필에 `connect_timeout_seconds` 없음 → 상세 모드로 열리고 고급 절이 펼쳐져 있으며 칸이 비고, 제출 본문에 키 없음.
  - `prefill_with_key_keeps_value`: `initial`에 3 → 칸 `3`, 본문 `3`.
  - `preset_without_key_sends_no_key`: 키 없는 프리셋을 불러오면 칸이 비고 본문에 키 없음, 상세 모드.
  - `default_is_not_counted`: 새 run 간단 모드의 칩 글자가 정확히 「상세 설정 0개 적용됨」(`ko.runDialog.appliedDetail`, `RunDialog.tsx` 1289–1296행 — 칩은 늘 그려진다). 상세 모드로 가서 「판정·고급」을 접은 상태에서 그 절에 「N개 설정됨」 힌트가 없다(`collapseHintCount`, 1040행). 그다음 순서대로: 「판정·고급」을 편다 → 연결 제한 시간 칸을 비운다 → 다시 접는다(힌트는 접힌 동안에만 그려진다 — `ui/src/components/ui/Section.tsx:38` `!open && hint != null`) → 힌트가 정확히 「1개 설정됨」(`ko.runDialog.advancedSetHint(1)`) → 간단 모드로 돌아가면 칩이 정확히 「상세 설정 1개 적용됨」.
  기존 테스트 가운데 「빈칸으로 시작한다」를 전제한 것은 실행해서 찾아 뜻에 맞게 고친다(Step 5).

- [ ] **Step 3: 스케줄 폼 테스트(RED)** — `ScheduleForm.test.tsx`: 새 스케줄(`init` 없음)의 저장 본문 프로필에 `connect_timeout_seconds: 10`; 기존 스케줄 편집(`init`에 키 없음) → 키 없음; `init`에 3 → 3; 새 스케줄에서 HTTP 타임아웃을 5로 → 칸 `4`·본문 `4`; 새 스케줄에서 칸을 비우면 키 없음(spec B3 — 실행 창과 같은 규칙).

- [ ] **Step 4: 구현**
  - `profileForm.ts`에 두 도우미.
  - `RunDialog.tsx`: 163–167행 상태를 `connectChoice`로(`initial`이 있으면 프로필 값 글자 또는 `""`, 없으면 `null`), `connectTimeout` 파생. `loadPreset`(354행)은 `setConnectChoice(값 글자 또는 "")`. 입력 `onChange`는 `setConnectChoice(e.target.value)`. `advancedPrefill`(220행)의 연결 항을 `init != null && connectDiffersFromDefault(프로필 값 글자 또는 "", init.profile.http_timeout_seconds ?? DEFAULT_HTTP_TIMEOUT_SECONDS)`로. `loadPreset`의 펼침 조건(383행)도 같은 술어로. `collapseHintCount`(497행)·`detailedAppliedCount`(504행)의 `connectTimeout.trim() !== ""`를 `connectDiffersFromDefault(connectTimeout, httpTimeout)`로. 497행 위 주석(「opt-in·기본 빈칸이라…」)은 사실이 아니게 되므로 지금 규칙으로 고친다.
  - `ScheduleForm.tsx`: 같은 상태 모양(`init`이 있으면 고른 값, 없으면 `null`).
  - `ko.ts`: `connectTimeoutHint` = `"처음 값은 10초(HTTP 타임아웃이 10초 이하면 그보다 1초 짧게) · 비워두면 미설정 — HTTP 타임아웃이나 운영체제 한계까지 기다립니다 · connect 단계 정지를 HTTP 타임아웃과 구분해 분류합니다"`(실행 창·스케줄 폼이 같은 글자를 쓴다 — 프리필된 값이 있을 때도 거짓이 아닌 문장). `connectTimeoutPlaceholder`는 `"미설정"`.

- [ ] **Step 5: 전체 테스트로 영향 확정** — `cd ui && pnpm test`(전체). 실패한 기존 테스트를 하나씩 읽어, 새 run이 `connect_timeout_seconds: 10`을 싣는 것이 원인이면 기대값을 고친다(요청 본문 정확 일치·「적용 타임아웃」 줄·셈). 다른 원인이면 멈추고 보고한다. 고친 테스트 목록을 보고서에 적는다.

- [ ] **Step 6: 되돌려 확인** — ① `connectChoice` 초기값을 프리필에서도 `null`로 바꾸면 `prefill_without_key_sends_no_key`가 RED ② `defaultConnectTimeout`의 `>= 2` 검사를 지우면 Step 1의 `(1)`·`(0)` 줄이 RED ③ `detailedAppliedCount`의 술어를 옛 것으로 되돌리면 `default_is_not_counted`의 칩 단언이 RED ④ `collapseHintCount`의 술어를 옛 것으로 되돌리면 같은 테스트의 힌트 단언이 RED. 확인 뒤 원복.

- [ ] **Step 7: 게이트·커밋** — `pnpm lint && pnpm test && pnpm build`. 메시지 `feat(ui): 새 run의 연결 수립 타임아웃 기본 10초(따름/고른 값)`.

---

### Task 4: 최종 리뷰 · 보안 리뷰 · 라이브 검증 · 마무리

- [ ] **Step 1:** `handicap-reviewer`로 브랜치 전체 리뷰(BASE = `git merge-base master HEAD`). 초점: 규칙 순서 회귀, 와이어 글자 1:1(엔진 ↔ 필터 ↔ 화면 라벨), 옛 동작의 부수효과에 기대던 소비자(`dominant_error_kind`·포트 고갈 인사이트·유효성·export·인쇄).
- [ ] **Step 2:** `/finish-slice` §0 보안 표면 grep을 직접 돌리고, 매치하면 `security-reviewer`. 넘길 항목: 준비 구간 필터가 값이 열린 글자를 받는 것(spec A2 끝 불릿), 전역 글자 표의 크기 상한, 운영체제 번호 말고 다른 것이 글자에 실리지 않는지.
- [ ] **Step 3:** 라이브 검증(spec 「라이브 검증」 절 그대로) — A: 닫힌 포트·끊는 응답기로 분류표 회귀 + `just verify-measurement`. 받자마자 닫는 응답기로 `canceled`(「요청 취소됨(연결 닫힘)」)가 리포트에 실제로 찍히는지 본다(Task 1 Step 6에서 넘어온 것 — 확률적이라 수백 번 보낸다). B: 새 run·다시 실행·프리셋·`?retry=`·스케줄 만들기/편집에서 칸과 요청 본문, run 상세·리포트 「적용 타임아웃」 줄, 비라우팅 주소 10초.
- [ ] **Step 4:** `/finish-slice` — build-log, roadmap §B(`canceled`가 라이브에서 안 찍혔으면 「맥 측정에서만 확인, 합성 체인으로 증명」·새 run 창에서 저장한 프리셋에도 10초가 담김·B5 결정·Windows 실제 종류는 사용자 확인 대기·범위 밖 후보·릴리즈 노트 줄), 상태 줄, 메모리.

## Self-Review 메모

- Spec 대조: A1–A3 → Task 1 Step 2–3 · A4 → Task 1 Step 3 · A5 → Task 2 · A6 → 변경 없음(코드 없음) · B1(다른 길은 그대로) → Task 3은 두 폼만 고침, Task 4 라이브에서 확인 · B2 → Task 3 Step 1 · B3 → Task 3 Step 2–4 · B4 → Task 3 Step 5 + Task 4 라이브 · B5 → Task 4 Step 4 · R1–R6 → Task 1 · R7 → Task 2 · R8–R11 → Task 3 · R12·R13 → Task 4 라이브(`verify-measurement`, 요청 본문).
- spec B1의 「창을 거치지 않고 run을 만드는 길」 다시 확인(저작 시점에 돌린 명령 둘, 테스트 파일 제외). 화면: `grep -rn "useCreateRun()" ui/src --include="*.ts" --include="*.tsx"` → `RunDialog.tsx:433`(창), `ScenarioRunsPage.tsx:64`(503행에서 `createRun.mutate` — 목록의 다시 실행), `RunDetailPage.tsx:59`(227행에서 `createRun.mutate` — 상세의 다시 실행). 서버 밖 호출: `grep -rn "api/runs\"" crates desktop/src-tauri/src --include="*.rs"` → `crates/verify/src/driver.rs:676`, `crates/controller/src/bin/e2e_kind_driver.rs:83`, 테스트 안의 `desktop/src-tauri/src/role.rs:1414`. 스케줄 발사는 컨트롤러 안 `spawn_run`이라 이 명령에 안 걸린다(spec B1에 적힌 대로). 이 plan은 창 말고는 어느 것도 고치지 않는다(R13). 구현자는 Task 3을 시작하기 전에 두 명령을 다시 돌려 목록이 같은지 본다.
- spec B4에 없는 보이는 변화 하나: 새 run 창에서 저장한 프리셋에도 `connect_timeout_seconds: 10`이 담긴다(프리셋은 창의 프로필을 그대로 저장) — Task 4 Step 4에서 roadmap §B에 적는다.
- 구현 중 실측으로 확정하는 것: Task 3 Step 5(바뀌는 기존 테스트 목록), Task 4 라이브에서 `canceled`가 실제로 찍히는지, 플랫폼별 `ENOBUFS` 번호(맥 55는 `python3 -c "import errno; print(errno.ENOBUFS)"`로 확인했다. 리눅스 105는 libc 0.2.191 소스(`src/unix/linux_like/linux/gnu/b32/x86/mod.rs:354`)에서 읽었고 실행해 보지는 않았다 — 엔진에 `libc` 의존성이 없으므로 테스트는 번호를 `cfg(target_os)`로 적되, 리눅스 값이 틀려 규칙 1에 걸리는 번호였다면 CI에서 `os_code_rule`이 실패한다. 실패 = 멈추고 보고).

REVIEW-GATE: APPROVED
