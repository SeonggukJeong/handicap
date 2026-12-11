# verify-tools 조각 B (JMeter) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `just verify-tools`가 다섯 시험마다 Handicap·k6에 더해 JMeter로도 같은 조건의 부하를 걸고, JMeter의 정답·값·차이를 `raw.json`·터미널에 함께 낸다.

**Architecture:** JMeter에만 매인 것(계획 파일 틀 둘·실행 인자·JTL 읽기)은 새 `tools_jmeter.rs`에 둔다. `tools_run.rs`의 k6 전용 실행 함수를 도구 종류로 갈리는 한 본문으로 바꾸고, `ToolKind::JMeter`를 더한다 — 줄 만들기·표시·`raw.json`·터미널 줄은 조각 A가 도구 수에 매이지 않게 만들어 두어 손대지 않는다. `tools_proc.rs`는 도구를 끝낸 뒤 그 프로세스 묶음에 산 것이 없는지 `ps`로 확인한다(JMeter는 셸이 Java를 자식으로 띄운다).

**Tech Stack:** Rust(edition 2024), tokio(`process`). 새 크레이트 없음.

**Spec:** `docs/superpowers/specs/2026-12-10-verify-tools-design.md` — 이 계획은 그 문서의 조각 B다(§3.0). R·T·J 번호는 그 문서의 것이다. 실측 스크립트·받아 둔 JMeter 결과·계획 파일 틀은 `docs/superpowers/specs/2026-12-10-verify-tools-probe/`(결과는 그 아래 `out/`). 앞 조각의 판단은 `docs/roadmap.md` §B129.

REVIEW-GATE: APPROVED

## Global Constraints

- `crates/verify`는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다. **새 크레이트를 더하지 않는다**(`Cargo.toml` 변화 없음). `just verify-measurement-deps`가 그대로 통과해야 한다.
- 보고서·`raw.json`·터미널에 도구 실행 파일의 경로, 임시 폴더의 경로, 호스트 이름, 사용자 이름, 절대 시각을 싣지 않는다. **도구가 낸 글자(표준 출력·표준 오류·로그·JTL의 글자 칸)는 어디에도 싣지 않는다** — 이유 글은 정해 둔 상수와 종료 코드 숫자뿐이다. JTL에서 읽는 칸은 `elapsed`·`responseCode` 둘뿐이다.
- 전체 판·짧은 판·인쇄 판의 시험 목록·조건·허용 폭·보고서 글은 그대로다. `cargo nextest run -p handicap-verify`의 기존 테스트는 아래 둘 말고는 **단언을 고치지 않고** 통과해야 한다: ① 도구가 셋이 되어 바뀌는 **도는 차례**의 단언(새 차례는 Task 3의 표) ② 새 `ToolKind` 갈래 때문에 컴파일이 깨지는 `match`. 고친 단언은 파일·테스트 이름을 보고에 적는다.
- k6의 동작은 하나만 바뀐다: 시간을 넘겨 끝낸 뒤에도 묶음이 비었는지 확인한다(Task 1). 스크립트·인자·결과 읽기·사유 글은 그대로다.
- JMeter·Java·k6를 내려받거나 설치하는 코드를 넣지 않는다. 커밋 게이트·CI에서 도는 테스트는 JMeter·Java 없이 돈다(가짜 도구는 `sh` 스크립트).
- 허용 폭·시험 조건·표시의 여유(`정답 × 0.001 + 1 + 자릿수`)는 실측 결과를 보고 바꾸지 않는다. 어긋나면 멈춰 보고한다(Task 5).
- 유닉스 전용 코드는 `#[cfg(unix)]`로 가르고 Windows에서도 빌드된다. Windows에서 자식의 자식 끝내기·묶음 확인은 하지 않는다(spec §5).
- 테스트 뒷정리는 **그 테스트가 적어 둔 pid만** 끝낸다. 이름·패턴으로(`pkill`·`killall`·`pgrep` 결과로) 끝내지 않는다 — 이 PC에는 사용자의 다른 프로세스(`sleep`·`java`)가 돈다.
- 결함을 설명하거나 변호하는 주석을 쓰지 않는다(코드를 고치거나, 못 고치면 보고에 적는다).
- 화면·터미널 글은 한국어, 쉬운 말.
- 커밋은 `git commit -F <파일>` 단독 호출(파이프·`;`·`&&` 금지), `--no-verify` 금지. 커밋 메시지 끝에 세션이 주는 `Co-Authored-By`·`Claude-Session` 줄.

## Review Focus

1. **JMeter를 끝냈는데 Java가 남을 때** — 셸만 죽고 Java가 부하를 계속 걸면 다음 도구의 숫자가 섞인다. 끝낸 뒤 묶음에 산 프로세스가 있으면 「끝내지 못함」이고 뒤를 모두 돌리지 않아야 한다(Task 1의 `kill_that_does_nothing_*` 테스트, Task 3의 `jmeter_leftover_child_is_gone_after_the_run`).
2. **JTL이 깨졌거나 거대할 때** — 대상이 바로 거절하면 JTL은 1초에 MB 단위로 자란다(J13). 크기·줄 수 상한을 넘으면 읽지 않고 「실행 실패: 결과를 읽지 못함」이어야 하고 다른 도구·다음 시험은 돈다(Task 2·3).
3. **JTL의 글자 칸에 쉼표·따옴표·줄바꿈이 있을 때** — `responseMessage`는 바깥에서 온 글이다. 따옴표로 싼 칸을 CSV 규칙대로 읽지 않으면 칸이 밀려 `elapsed` 자리에 다른 값이 온다(Task 2의 `quoted_fields_do_not_shift_columns`).
4. **응답을 받지 못한 요청** — `responseCode`가 숫자가 아닌 줄은 「응답 없음」으로 세고 응답 시간 표본에 넣지 않는다. `arrival`에서는 끝에서 끊긴 요청이 늘 생길 수 있다(J12) (Task 2).
5. **JMeter만 있거나 k6만 있는 PC** — 없는 도구는 차례에서 빠질 뿐 다른 도구의 자리를 바꾸지 않고, 표시는 있는 도구하고만 견준다. 헤더까지 줄은 JMeter하고는 견주지 않는다(Task 3).

---

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/verify/src/tools_proc.rs` | 끝낸 뒤 묶음이 비었는지 확인(`group_empty`), 끝내는 명령을 바꿔 끼울 수 있는 `run_bounded_with` |
| `crates/verify/src/tools_jmeter.rs` (새) | 계획 파일 글자·실행 인자·빼는 환경 변수·JTL 읽기 |
| `crates/verify/src/jmeter_vus.jmx`·`jmeter_rate.jmx` (새) | 계획 파일 틀(실측 폴더의 같은 이름 파일을 그대로 옮긴 것) |
| `crates/verify/src/tools.rs` | `ToolKind::JMeter` |
| `crates/verify/src/tools_k6.rs` | 시험 열쇠 글자 거르기를 `safe_key`로 떼기 |
| `crates/verify/src/tools_run.rs` | 도구 종류로 갈리는 실행·판 번호 묻기, `launch_of` |
| `crates/verify/src/driver.rs` | `run_tool`의 JMeter 갈래 |
| `crates/verify/src/main.rs`·`Justfile` | `--jmeter-bin`, 도구 둘의 판 번호 묻기 |
| `crates/verify/tests/tools_jmeter_test.rs` (새) + 기존 `tools_*_test.rs`·`driver_test.rs`·`cli_test.rs`·`report_test.rs` | 테스트 |
| `crates/verify/tests/fixtures/tools/` | 실제 JTL 여섯 + 판 번호 글 |

---

### Task 1: `tools_proc.rs` — 끝낸 뒤 묶음이 비었는지 확인

**Files:**
- Modify: `crates/verify/src/tools_proc.rs`
- Test: `crates/verify/tests/tools_proc_test.rs`

**Interfaces:**
- Produces:

```rust
/// 묶음 번호가 `pgid`인 산 프로세스가 하나도 없으면 참(끝났지만 아직 거둬지지 않은 것은 산 것이 아니다).
/// `/bin/ps -A -o pgid= -o stat=`의 출력에서 첫 칸이 `pgid`이고 둘째 칸이 `Z`로 시작하지 않는 줄을 찾는다.
/// `ps`를 띄우지 못하거나 종료 코드가 0이 아니면 거짓.
#[cfg(unix)]
pub async fn group_empty(pgid: i32) -> bool;

/// `run_bounded`와 같되 묶음에 끝내기를 보낼 때 `/bin/kill` 대신 `killer`를 띄운다(인자는 같다: `-KILL -- -<pgid>`).
pub async fn run_bounded_with(l: Launch<'_>, killer: &Path) -> Finished;
// run_bounded(l) = run_bounded_with(l, Path::new("/bin/kill"))
```

- 규칙(유닉스). 「묶음이 빌 때까지 기다린다」 = `group_empty`를 100ms마다 불러 참이 되면 끝, `REAP_WAIT`(5초)를 넘기면 실패.
  - **시간 넘김**: 묶음에 끝내기를 보내고 맏이를 `REAP_WAIT`까지 기다린다(지금과 같다). 맏이가 거둬지지 않으면 `KillFailed`. 거둬졌으면 묶음이 빌 때까지 기다려 — 비면 `TimedOut`, 아니면 `KillFailed`.
  - **스스로 끝남 + `kill_leftovers` 참**: 먼저 `group_empty`를 한 번 본다. 비었으면 **끝내기를 보내지 않고**(지킴이를 푼다) `Code(c)`. 안 비었으면 끝내기를 보내고 묶음이 빌 때까지 기다려 — 비면 `Code(c)`, 아니면 `KillFailed`.
  - **스스로 끝남 + `kill_leftovers` 거짓**: 지금과 같다(지킴이를 풀고 `Code(c)`).
  - `Drop`으로 끝낼 때(future가 버려짐)는 확인하지 않는다(기다릴 수 없다).
  - `GroupGuard`는 `killer` 경로를 갖고 `fire()`가 그것을 띄운다.
- Windows(`#[cfg(not(unix))]`)는 지금과 같다 — `run_bounded_with`는 `killer`를 쓰지 않는다.

- [ ] **Step 1: 실패하는 테스트** — `tools_proc_test.rs`에 더한다. 그 파일의 기존 도우미(`write_tool`·`launch`·`read_pid`·`gone_within`·`KillOnDrop`·`SLEEP_SCRIPT`)를 쓴다. 「아무것도 하지 않는 끝내기 명령」은 `/usr/bin/true`다.

```rust
#[tokio::test] async fn group_empty_sees_live_members_only() {
    // SLEEP_SCRIPT를 limit 300초로 `tokio::spawn(run_bounded(..))` → `pid` 파일(맏이 = 묶음 번호)과 `child.pid`를 읽고 둘을 KillOnDrop에 넣는다
    // → group_empty(pid) == false · 그 태스크를 abort(= future가 버려져 묶음이 끝난다)하고 pid·child가 끝나기를 기다린 뒤 → group_empty(pid) == true
    // 없는 묶음(i32::MAX) → true
}
#[tokio::test] async fn kill_that_does_nothing_is_kill_failed_on_timeout() {
    // SLEEP_SCRIPT · limit 1초 · run_bounded_with(.., "/usr/bin/true") → Exit::KillFailed
    // (맏이는 `start_kill`로 끝나지만 자식 sleep이 묶음에 남는다) · child.pid는 살아 있다 · `read_pid`로 읽은 pid·child를 KillOnDrop에 넣어 정리
}
#[tokio::test] async fn leftover_that_survives_the_kill_is_kill_failed() {
    // 스크립트 `sleep 300 & echo $! > child.pid; exit 0` · kill_leftovers 참 · killer "/usr/bin/true" → Exit::KillFailed
    // 일부러 살려 둔 sleep은 `read_pid`로 읽어 KillOnDrop에 넣어 정리한다(남기지 않는다)
}
#[tokio::test] async fn no_leftover_means_no_kill_is_sent() {
    // 스크립트 `exit 0` · kill_leftovers 참 · killer = 테스트가 쓴 `sh` 스크립트(`touch <dir>/fired`)
    // → Exit::Code(0), <dir>/fired가 없다
}
```

  기존 `timeout_kills_the_whole_group`·`leftover_child_is_killed_after_normal_exit`·`drop_kills_group`은 고치지 않고 통과해야 한다.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-verify --test tools_proc_test` → 컴파일 오류(`group_empty`·`run_bounded_with` 없음).
- [ ] **Step 3: 구현** — 위 규칙대로. `ps`는 `tokio::process::Command`로 띄우고 표준 출력만 읽는다(표준 입력·표준 오류는 닫는다, `kill_on_drop(true)`). 「묶음이 빌 때까지 기다린다」는 고리 전체를 `tokio::time::timeout(REAP_WAIT, …)` 안에 둔다 — `ps`가 끝나지 않아도 5초에서 끊긴다.
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_proc_test`를 **세 번**(세 번 모두 통과), `cargo nextest run -p handicap-verify --test tools_run_test`, `cargo clippy -p handicap-verify --all-targets -- -D warnings`.
- [ ] **Step 5: 되돌려 확인** — ① 시간 넘김 갈래에서 묶음 확인을 빼(맏이만 거둬지면 `TimedOut`) `kill_that_does_nothing_is_kill_failed_on_timeout`이 실패하는지 ② 스스로 끝남 갈래의 「먼저 본다」를 빼(늘 끝내기를 보냄) `no_leftover_means_no_kill_is_sent`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `fix(verify-tools): 도구를 끝낸 뒤 묶음이 비었는지 확인 (verify-tools B)`

---

### Task 2: `tools_jmeter.rs` — 계획 파일·인자·JTL 읽기

**Files:**
- Create: `crates/verify/src/tools_jmeter.rs`, `crates/verify/src/jmeter_vus.jmx`, `crates/verify/src/jmeter_rate.jmx`, `crates/verify/tests/tools_jmeter_test.rs`, `crates/verify/tests/fixtures/tools/`의 `jm-slow.jtl`·`jm-fast.jtl`·`jm-err.jtl`·`jm-rate-even.jtl`·`jm-rate-random.jtl`·`jm-end-rate.jtl`·`jm-closed.jtl`·`jmeter-version.txt`
- Modify: `crates/verify/src/lib.rs`(`pub mod tools_jmeter;`), `crates/verify/src/tools_k6.rs`(`safe_key`)

**Interfaces:**
- Consumes: `tools::{Lat, Values}`, `tools_k6::{Load, UNREADABLE}`, `stats::truth_stats`, `driver::MAX_BODY`.
- Produces:

```rust
// tools_k6.rs — `script` 안의 글자 거르기를 떼어 낸 것(동작은 그대로: `[A-Za-z0-9_-]` 밖의 글자는 `_`, debug_assert 포함)
pub(crate) fn safe_key(case_key: &str) -> String;

// tools_jmeter.rs
pub const PLAN_NAME: &str = "plan.jmx";
pub const RESULT_NAME: &str = "result.jtl";
pub const LOG_NAME: &str = "jmeter.log";
pub const JMETER_ARGS: [&str; 11] = [
    "-n", "-t", PLAN_NAME, "-l", RESULT_NAME, "-j", LOG_NAME,
    "-Jjmeter.save.saveservice.output_format=csv",
    "-Jjmeter.save.saveservice.print_field_names=true",
    "-Jjmeterengine.nongui.port=0",
    "-Jjmeterengine.force.system.exit=true",
];
pub const VERSION_ARGS: [&str; 3] = ["--version", "-j", LOG_NAME];
/// 이 글자로 시작하는 이름의 환경 변수는 JMeter에 물려주지 않는다.
pub const JMETER_DROP_ENV: [&str; 10] = [
    "JMETER_", "JVM_ARGS", "HEAP", "GC_ALGO", "VERBOSE_GC", "JAVA9_OPTS", "RUN_IN_DOCKER",
    "JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS",
];
/// PATH에서 찾을 이름. Windows는 "jmeter.bat", 그 밖은 "jmeter".
pub const JMETER_NAME: &str;
/// 정답 서버의 `/t/<case_key>`를 `Load`대로 두드리는 JMeter 계획 파일.
pub fn plan(addr: SocketAddr, case_key: &str, load: Load) -> String;
pub const MAX_JTL_ROWS: usize = 2_000_000;
/// JTL(CSV) → 값 묶음. 읽지 못하면 Err(UNREADABLE).
pub fn parse_jtl(bytes: &[u8]) -> Result<Values, &'static str>;
```

- `plan`: 틀은 `include_str!("jmeter_vus.jmx")`(`Load::Vus`)·`include_str!("jmeter_rate.jmx")`(`Load::Rate`)이고 자리만 바꾼다 — `{HOST}` = `addr.ip()`, `{PORT}` = `addr.port()`, `{KEY}` = `safe_key(case_key)`, `{THREADS}` = `vus`, `{SECS}` = `secs`, `{RPS}` = `rps`. `Load::Rate`의 `slots`는 쓰지 않는다(JMeter의 도착 수 고정에는 동시 실행 수의 상한이 없다 — spec R6).
- `parse_jtl` 규칙(spec R9·R10·R22, J3·J13):
  - `bytes.len() > MAX_BODY`면 Err.
  - **바이트로 읽는다**(파일 전체를 UTF-8 글자로 바꾸지 않는다 — `responseMessage`에는 어떤 바이트든 올 수 있다. ASCII여야 하는 것은 꺼내는 두 칸뿐이다). 따옴표는 칸의 첫 바이트일 때만 따옴표로 싼 칸을 연다 — 칸 가운데의 `"`는 글자다.
  - CSV로 읽는다: 칸은 `,`, 줄은 `\n` 또는 `\r\n`, 따옴표로 싼 칸 안의 `,`·줄바꿈·`""`(따옴표 하나)를 지킨다. 따옴표가 닫히지 않은 채 끝나면 Err. 글자가 하나도 없는 줄은 건너뛴다. **줄 전체를 `Vec<String>`으로 쌓지 않는다** — 줄마다 두 칸만 꺼내고 버린다(30,000줄 × 17칸을 다 담을 까닭이 없다).
  - 첫 줄이 머리글이다. `elapsed`·`responseCode` 칸의 자리를 이름으로 찾는다(자리로 못박지 않는다). 둘 가운데 하나라도 없거나 같은 이름이 둘 이상이면 Err.
  - 머리글 뒤의 줄 수가 `MAX_JTL_ROWS`를 넘으면 Err.
  - 줄마다: 두 칸의 자리까지 칸이 없으면 Err. `elapsed`는 ASCII 숫자만으로 된 `u64`여야 하고(아니면 Err) µs = `elapsed × 1000`(넘치면 Err).
  - `responseCode`가 ASCII 숫자만으로 된 수이고 100–599면 그 코드 — 200·404·500은 제 칸, 나머지는 `그 밖` — 이고 그 줄의 µs를 응답 시간 표본에 넣는다. 그 밖의 글(빈 글·`Non HTTP response code: …`·99·600)은 `응답 없음` 칸에 더하고 표본에 넣지 않는다.
  - `requests` = 줄 수. `header` = `Lat::NotApplicable`(늘 — J5). `body` = `truth_stats(표본)`의 최소·평균·p50·p90·p95·p99·최대를 `f64`로. **표본이 0건이면 Err**(응답 시간 통계를 낼 값이 없다 — spec §3 「조각 B의 plan을 쓰며」).

- [ ] **Step 1: 파일 옮기기** — `docs/superpowers/specs/2026-12-10-verify-tools-probe/`의 `jmeter_vus.jmx`·`jmeter_rate.jmx`를 `crates/verify/src/`로, 그 아래 `out/`의 `jm-slow.jtl`·`jm-fast.jtl`·`jm-err.jtl`·`jm-rate-even.jtl`·`jm-rate-random.jtl`·`jm-end-rate.jtl`·`jm-closed.jtl`·`jmeter-version.txt`를 `crates/verify/tests/fixtures/tools/`로 **바이트 그대로** 복사한다(`cp`, 같은 이름). 복사 뒤 `cmp`로 여덟 + 둘이 원본과 같은지 보고, `grep -l '/Users\|/private\|/home\|/opt' crates/verify/tests/fixtures/tools/jm* crates/verify/src/*.jmx`의 출력이 비어 있어야 한다. 두 틀은 실제 JMeter 5.6.3에서 돈 것이다(`probe-jmeter-plan.sh`) — 글자를 고치지 않는다.

- [ ] **Step 2: 실패하는 테스트** — `tools_jmeter_test.rs`(표본은 `include_bytes!`). 기대 값은 `out/`의 파일에서 계산한 것이다(가장 가까운 순번, 평균 반올림).

```rust
fn stats(v: &Values) -> [f64; 7] { let Lat::Stats(s) = v.body.clone() else { panic!("{:?}", v.body) }; s }

#[test]
fn slow_jtl_values() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-slow.jtl")).unwrap();
    assert_eq!(v.requests, 12.0);
    assert_eq!(v.codes, [12.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(stats(&v), [344_000.0, 348_167.0, 345_000.0, 360_000.0, 360_000.0, 360_000.0, 360_000.0]);
    assert_eq!(v.header, Lat::NotApplicable);
}
#[test]
fn fast_and_even_rate_jtl_values() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-fast.jtl")).unwrap();
    assert_eq!((v.requests, stats(&v)), (171.0, [21_000.0, 22_778.0, 23_000.0, 23_000.0, 23_000.0, 32_000.0, 32_000.0]));
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-rate-even.jtl")).unwrap();
    assert_eq!((v.requests, stats(&v)), (100.0, [20_000.0, 22_350.0, 22_000.0, 23_000.0, 24_000.0, 33_000.0, 33_000.0]));
}
#[test]
fn error_responses_are_counted_and_sampled() {
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-err.jtl")).unwrap();
    assert_eq!(v.codes, [0.0, 0.0, 50.0, 0.0, 0.0]);
    assert_eq!(stats(&v), [0.0, 640.0, 0.0, 1_000.0, 1_000.0, 10_000.0, 10_000.0]);
}
#[test]
fn cut_request_is_no_response_and_not_sampled() {
    // 100줄 가운데 1줄이 끝에서 끊겼다(J12): 요청 수 100, 표본 99
    let v = parse_jtl(include_bytes!("fixtures/tools/jm-rate-random.jtl")).unwrap();
    assert_eq!((v.requests, v.codes), (100.0, [99.0, 0.0, 0.0, 1.0, 0.0]));
    assert_eq!(stats(&v), [20_000.0, 23_202.0, 23_000.0, 24_000.0, 33_000.0, 33_000.0, 33_000.0]);
}
#[test]
fn runs_without_any_response_are_unreadable() {
    for bytes in [&include_bytes!("fixtures/tools/jm-end-rate.jtl")[..], &include_bytes!("fixtures/tools/jm-closed.jtl")[..]] {
        assert_eq!(parse_jtl(bytes), Err(UNREADABLE));
    }
}
#[test]
fn codes_fold_into_five_slots() {
    // 머리글 "elapsed,responseCode" + 줄 200·404·500·302·503·99·600·(빈 글)·" 200"·"Non HTTP response code: x"
    // → requests 10, codes [1, 1, 1, 5, 2] (그 밖 = 302·503, 응답 없음 = 99·600·빈 글·" 200"·Non HTTP), 표본 5건
}
#[test]
fn columns_are_found_by_name() {
    // 머리글 "responseCode,label,elapsed" + "200,a,7" → requests 1, body 모두 7_000
}
#[test]
fn quoted_fields_do_not_shift_columns() {
    // 머리글 "timeStamp,elapsed,label,responseCode,responseMessage"
    // 줄 1: 1,20,req,200,"OK, ""fine""\nsecond line"      (따옴표 안에 쉼표·따옴표·줄바꿈)
    // 줄 2: 2,30,"a,b",500,x  (\r\n으로 끝남)
    // → requests 2, codes [1,0,1,0,0], 최소 20_000 · 최대 30_000
}
#[test]
fn other_cells_may_hold_any_bytes() {
    // 머리글 "elapsed,responseCode,responseMessage" + 줄 `5,200,` 뒤에 바이트 0xFF 0xFE + `\n` + 줄 `6,200,ab"c\n`
    // → requests 2, codes [2,0,0,0,0], 최소 5_000 · 최대 6_000
}
#[test]
fn broken_jtl_is_unreadable() {
    // 아래마다 Err(UNREADABLE): b"" · 머리글만 · 머리글에 elapsed 없음 · responseCode 없음 · elapsed가 두 번 ·
    // 칸이 모자란 줄("5") · elapsed "abc" · "-1" · "1.5" · "99999999999999999999"(u64를 넘음) · "18446744073709552"(× 1000이 u64를 넘음) ·
    // 닫히지 않은 따옴표로 끝남 · MAX_BODY + 1 바이트
}
#[test]
fn row_cap() {
    // 머리글 "elapsed,responseCode\n" + "1,200\n" × MAX_JTL_ROWS → Ok(requests 2_000_000.0) · 한 줄 더 → Err(UNREADABLE)
}
#[test]
fn version_fixture_reads_as_5_6_3() {
    assert_eq!(first_version(include_bytes!("fixtures/tools/jmeter-version.txt")).as_deref(), Some("5.6.3"));
}
#[test]
fn plan_text_for_both_loads() {
    let addr: SocketAddr = "127.0.0.1:4567".parse().unwrap();
    let p = plan(addr, "fixed-jmeter", Load::Vus { vus: 20, secs: 30 });
    for want in [
        r#"<stringProp name="ThreadGroup.num_threads">20</stringProp>"#,
        r#"<stringProp name="ThreadGroup.duration">30</stringProp>"#,
        r#"<intProp name="ThreadGroup.ramp_time">0</intProp>"#,
        r#"<intProp name="LoopController.loops">-1</intProp>"#,
        r#"<stringProp name="HTTPSampler.domain">127.0.0.1</stringProp>"#,
        r#"<stringProp name="HTTPSampler.port">4567</stringProp>"#,
        r#"<stringProp name="HTTPSampler.path">/t/fixed-jmeter</stringProp>"#,
        r#"<boolProp name="HTTPSampler.follow_redirects">false</boolProp>"#,
        r#"<boolProp name="HTTPSampler.auto_redirects">false</boolProp>"#,
        r#"<boolProp name="HTTPSampler.use_keepalive">true</boolProp>"#,
    ] { assert!(p.contains(want), "{want}\n{p}"); }
    let r = plan(addr, "arrival-jmeter", Load::Rate { rps: 200, slots: 20, secs: 30 });
    assert!(r.contains(r#"<stringProp name="OpenModelThreadGroup.schedule">rate(200/sec) even_arrivals(30 sec)</stringProp>"#), "{r}");
    assert!(r.contains(r#"<stringProp name="HTTPSampler.path">/t/arrival-jmeter</stringProp>"#), "{r}");
    for text in [&p, &r] {
        for banned in ["ResultCollector", "Timer", "Assertion", "{", "${"] { assert!(!text.contains(banned), "{banned}"); }
    }
}
#[test]
fn args_and_dropped_env() {
    assert_eq!(JMETER_ARGS.to_vec(), ["-n", "-t", "plan.jmx", "-l", "result.jtl", "-j", "jmeter.log",
        "-Jjmeter.save.saveservice.output_format=csv", "-Jjmeter.save.saveservice.print_field_names=true",
        "-Jjmeterengine.nongui.port=0", "-Jjmeterengine.force.system.exit=true"]);
    let vars = ["JVM_ARGS", "JMETER_HOME", "JMETER_OPTS", "HEAP", "GC_ALGO", "VERBOSE_GC", "JAVA_TOOL_OPTIONS",
                "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS", "JAVA_HOME", "JRE_HOME", "PATH", "HOME"]
        .map(|n| (OsString::from(n), OsString::from("x")));
    let kept: Vec<String> = kept_env(vars.into_iter(), &JMETER_DROP_ENV).into_iter().map(|(n, _)| n.to_string_lossy().into_owned()).collect();
    assert_eq!(kept, ["JAVA_HOME", "JRE_HOME", "PATH", "HOME"]);
}
```

  주석으로 적은 단언은 그 값 그대로 `assert_eq!`로 쓴다.

- [ ] **Step 3: 실패 확인** — `cargo nextest run -p handicap-verify --test tools_jmeter_test` → 컴파일 오류.
- [ ] **Step 4: 구현.**
- [ ] **Step 5: 통과 확인** — `cargo nextest run -p handicap-verify --test tools_jmeter_test --test tools_k6_test`, clippy.
- [ ] **Step 6: 되돌려 확인** — ① 따옴표 처리를 빼(줄을 `,`로만 자름) `quoted_fields_do_not_shift_columns`가 ② 「숫자가 아닌 코드는 표본에 넣지 않는다」를 빼 `cut_request_is_no_response_and_not_sampled`가 ③ 줄 수 상한을 빼 `row_cap`이 실패하는지 보고 원복.
- [ ] **Step 7: 커밋** — `feat(verify-tools): JMeter 계획 파일과 JTL 읽기 (verify-tools B)`

---

### Task 3: `ToolKind::JMeter` — 도구로 돌리기

**Files:**
- Modify: `crates/verify/src/tools.rs`, `crates/verify/src/tools_run.rs`, `crates/verify/src/driver.rs`(`run_tool`)
- Test: `crates/verify/tests/tools_test.rs`, `crates/verify/tests/tools_run_test.rs`, `crates/verify/tests/driver_test.rs`, `crates/verify/tests/report_test.rs`

**Interfaces:**
- Consumes: Task 1 `run_bounded`(확인 포함); Task 2 `plan`·`parse_jtl`·`JMETER_ARGS`·`VERSION_ARGS`·`JMETER_DROP_ENV`·`JMETER_NAME`·`PLAN_NAME`·`RESULT_NAME`.
- Produces:

```rust
// tools.rs
pub enum ToolKind { Handicap, K6, JMeter }
// name "jmeter" · title "JMeter" · resolution_us 1000.0 · case_key "{id}-jmeter"
pub const ALL_TOOLS: [ToolKind; 3] = [ToolKind::Handicap, ToolKind::K6, ToolKind::JMeter];

// tools_run.rs
/// 도구를 띄우는 법. Handicap은 None(판 루프가 따로 돌린다).
pub struct ToolLaunch {
    pub program: &'static str,                 // PATH에서 찾을 이름: "k6" · JMETER_NAME
    pub version_args: &'static [&'static str], // ["version"] · VERSION_ARGS
    pub run_args: &'static [&'static str],     // K6_ARGS · JMETER_ARGS
    pub drop_env: &'static [&'static str],     // ["K6_"] · JMETER_DROP_ENV
    pub kill_leftovers: bool,                  // 거짓 · 참
    pub result_name: &'static str,             // SUMMARY_NAME · RESULT_NAME
}
pub fn launch_of(kind: ToolKind) -> Option<ToolLaunch>;

/// 판 번호를 물어 쓸 수 있는지 본다(R4). `probe_k6`와 같은 규칙이고 도구만 다르다.
/// `kind`가 Handicap이면(`launch_of`가 None) Err(NOT_RUNNABLE).
pub async fn probe_tool(kind: ToolKind, path: Option<&Path>, cwd: &Path) -> Result<ToolBin, &'static str>;
// probe_k6(path, cwd) = probe_tool(ToolKind::K6, path, cwd) — 남긴다(기존 테스트가 부른다).

pub const LOAD_UNSUPPORTED_JMETER: &str = "이 시험의 부하 조건을 JMeter로 옮길 수 없음";
/// 도구 하나로 시험 하나를 돌린다. 도구 종류는 `bin.kind`가 아니라 **`kind`(판의 계획이 정한 것)** 를 따른다 —
/// 기존 테스트 `run_is_recorded_under_the_planned_kind`가 지킨다(§B129 (3): `ToolBin.kind`는 실행 길에서 읽지 않는다).
/// `kind`가 Handicap이면 `Failed(SPAWN_FAILED)`를 돌려준다(패닉하지 않는다).
pub async fn run_tool_case(
    kind: ToolKind, server: &TruthServer, bin: &ToolBin, spec: &CaseSpec, scratch: &ScratchDir,
    limit: Duration, os: &str, keep_records: bool,
) -> ToolRun;
// run_k6_case(..) = run_tool_case(ToolKind::K6, ..) — 남긴다(기존 테스트가 부른다).
```

- `run_tool_case`는 지금의 `run_k6_case` 본문이다. 도구로 갈리는 것은 넷뿐이다: ① 시험 폴더에 쓰는 파일(k6 — `script.js`·`config.json` / JMeter — `plan.jmx` 하나) ② `launch_of`의 값 ③ 결과 읽기(`parse_summary` / `parse_jtl`) ④ 부하 조건을 못 옮길 때의 글(`LOAD_UNSUPPORTED` / `LOAD_UNSUPPORTED_JMETER`). 판정의 순서·사유 글·`may_still_run`은 그대로다. `ToolRun::kind`·`Side::tool`·정답 서버 열쇠는 인자 `kind`에서 온다(일찍 돌려주는 `bare`도 `kind`를 받는다).
- `probe_tool`·`run_tool_case`는 `launch_of`의 값만 쓴다(인자·환경 변수·`kill_leftovers`를 따로 적지 않는다).
- `driver.rs`의 `run_tool`: `ToolKind::K6 | ToolKind::JMeter` 갈래가 `run_tool`이 받은 `kind`를 그대로 넘겨 `run_tool_case`를 부른다(제한 시간은 같다 — `duration_secs + RUN_EXTRA_SECS`).
- 도는 차례(R5) — 도구가 셋이 되어 바뀐다. 다섯 시험의 차례:

  | 시험(자리) | 셋 다 돌 때 | k6를 돌리지 않을 때 | JMeter를 돌리지 않을 때 |
  |---|---|---|---|
  | `fixed`(0) | Handicap · k6 · JMeter | Handicap · JMeter | Handicap · k6 |
  | `errors`(1) | k6 · JMeter · Handicap | JMeter · Handicap | k6 · Handicap |
  | `slow_body`(2) | JMeter · Handicap · k6 | JMeter · Handicap | Handicap · k6 |
  | `arrival`(3) | Handicap · k6 · JMeter | Handicap · JMeter | Handicap · k6 |
  | `spread`(4) | k6 · JMeter · Handicap | JMeter · Handicap | k6 · Handicap |

- [ ] **Step 1: 실패하는 테스트**
  - `tools_test.rs` — `order_rotates_by_position`의 단언을 셋으로 고치고(자리 0·3 → `[Handicap, K6, JMeter]`, 1·4 → `[K6, JMeter, Handicap]`, 2 → `[JMeter, Handicap, K6]`), 그 파일의 `side` 도우미로 아래를 더한다.

```rust
#[test] fn jmeter_names_and_key() {
    // name "jmeter" · title "JMeter" · resolution_us 1000.0 · case_key("fixed") == "fixed-jmeter"
}
#[test] fn jmeter_resolution_widens_the_latency_margin() {
    // 정답 p50 20,000µs · k6 차이 +100 · JMeter 차이 +100 → JMeter 쪽 문턱 = 100 + 20 + 1 + 1000 = 1121
    // H 차이 +1121 → 「본문까지 p50」 Some(false) · H 차이 +1122 → Some(true)
    // JMeter가 없고 k6만 있으면 H 차이 +122 → Some(true) (문턱 121)
}
#[test] fn header_rows_are_compared_with_k6_only() {
    // 세 side, JMeter의 header = NotApplicable · k6 헤더까지 차이 +100 · H 헤더까지 차이 +122
    // → 「헤더까지 p50」 Some(true), 그 줄의 JMeter 칸은 CellState::NotApplicable
    // side가 Handicap·JMeter 둘뿐이면 「헤더까지 …」 일곱 줄 모두 None, 「본문까지 …」 줄은 Some
}
#[test] fn count_mark_needs_to_beat_every_tool() {
    // 요청 수 정답 100 · H 103 · k6 101 · JMeter 103 → Some(false) · JMeter 102 → Some(true)
}
```

  - `tools_run_test.rs` — 가짜 JMeter(`sh`)는 작업 폴더(= `<scratch>/fixed-jmeter/`)에서 돈다. `ToolBin { kind: ToolKind::JMeter, path, version: "0.0.0" }`를 `run_tool_case(ToolKind::JMeter, …)`에 준다. `tools_proc_test.rs`의 `KillOnDrop`·`read_pid`·`gone_within`과 그것들이 부르는 `is_gone`·`kill_now`는 이 파일에 같은 글자로 옮겨 적는다(통합 테스트는 파일마다 따로 빌드된다). 이 파일의 `wait_for_script`는 `fixed-k6/script.js`에 못박혀 있다 — 기다릴 파일(시험 폴더·파일 이름)을 인자로 받게 고쳐 `fixed-jmeter/plan.jmx`에도 쓴다.

```rust
const JTL_3: &str = "timeStamp,elapsed,label,responseCode\n0,20,req,200\n1,20,req,200\n2,20,req,200\n";

#[tokio::test] async fn jmeter_ran_builds_a_side() {
    // 가짜: `go` 파일을 기다렸다가 JTL_3을 result.jtl에 쓴다 · 테스트는 `fixed-jmeter`로 요청 3개를 보낸 뒤 `go`를 만든다
    // → state Ran, kind JMeter, requests 3, side.tool JMeter, side.values.requests 3.0,
    //   side.values.body == Lat::Stats([20_000.0; 7]), side.values.header == Lat::NotApplicable
}
#[tokio::test] async fn jmeter_plan_file_is_written_where_the_tool_runs() {
    // 가짜: `cp plan.jmx seen.jmx; ls > files.txt; exit 1` → seen.jmx == plan(addr, "fixed-jmeter", Vus{20,30}),
    // files.txt에 script.js·config.json이 없다 · state Failed("종료 코드 1")
}
#[tokio::test] async fn jmeter_gets_its_arguments() {
    // 가짜: `printf '%s\n' "$@" > args.txt; exit 1` → args.txt의 줄 == JMETER_ARGS
}
#[tokio::test] async fn jmeter_missing_result_is_unreadable() { /* 가짜: `go` 파일을 기다렸다가 `exit 0`(result.jtl을 쓰지 않는다) · 요청 3개를 보낸 뒤 `go` → Failed(UNREADABLE) */ }
#[tokio::test] async fn jmeter_leftover_child_is_gone_after_the_run() {
    // 가짜: `sleep 300 & echo $! > child.pid; exit 0` → 실행이 끝난 뒤 child.pid의 프로세스가 2초 안에 끝난다, may_still_run 거짓
    // (child.pid는 KillOnDrop로 정리)
}
#[tokio::test] async fn jmeter_unsupported_load() { /* 곡선이 있는 profile의 spec → Failed(LOAD_UNSUPPORTED_JMETER), 정답 서버에 요청 0 */ }
#[tokio::test] async fn probe_tool_asks_jmeter_for_its_version() {
    // 가짜: `[ "$1" = "--version" ] || exit 9; cat <<'EOF' … EOF`(본문 = fixtures/tools/jmeter-version.txt의 글) → Ok(version "5.6.3", kind JMeter)
    // 가짜 `echo hello` → Err(NO_VERSION) · 없는 절대 경로 → Err(NOT_RUNNABLE) · probe_tool(ToolKind::Handicap, ..) → Err(NOT_RUNNABLE)
}
#[test] fn launch_of_each_tool() {
    // JMeter: program JMETER_NAME, version_args VERSION_ARGS, run_args JMETER_ARGS, drop_env JMETER_DROP_ENV, kill_leftovers true, result_name "result.jtl"
    // K6: program "k6", version_args ["version"], run_args K6_ARGS, drop_env ["K6_"], kill_leftovers false, result_name "summary.json"
    // Handicap: None
}
```

  - `driver_test.rs` — 그 파일의 도구 판 테스트(`tool_that_may_still_run_stops_handicap_and_every_later_case` 둘레)의 도우미(`run_stub`·`tools_bounds`·`dummy_bin`)를 읽고 같은 방식으로:

```rust
#[tokio::test(flavor = "multi_thread")] async fn three_tools_run_in_the_rotated_order() {
    // bounds.tools = [(K6, Use), (JMeter, Use)] · runner는 부른 (시험 id, 도구)를 적고 「돌림」 실행을 돌려준다
    // → 시험마다 tools.order가 위 표의 「셋 다 돌 때」 열과 같고, runner가 불린 차례가 그 order에서 Handicap을 뺀 것과 같다
    // bounds.tools = [(K6, Skip(NOT_FOUND)), (JMeter, Use)] → order가 「k6를 돌리지 않을 때」 열과 같다, SuiteResult.tools는 둘(k6 skipped · JMeter 판 번호)
}
```

  기존 `tool_order_follows_position_before_only`는 차례를 `i % 2`로 기다린다 — k6만 계획한 판이므로 위 표의 「JMeter를 돌리지 않을 때」 열대로 고친다(자리 3 → Handicap · k6, 자리 4 → k6 · Handicap). 기존 `run_is_recorded_under_the_planned_kind`(`bin.kind`를 일부러 Handicap으로 둔 가짜 k6)는 **고치지 않고** 통과해야 한다.

  - `report_test.rs` — 그 파일의 도구 판 도우미(`tools_case`·`tools_suite`·`k6_ran`) 옆에 JMeter가 든 결과를 만드는 도우미를 더해:

```rust
#[test] fn tools_line_lists_every_tool() {
    // k6 2.4.0 · JMeter 5.6.3 → "도구 견주기: k6 2.4.0, JMeter 5.6.3 · …"로 시작
    // JMeter Skip(NOT_FOUND) → "도구 견주기: k6 2.4.0, JMeter 돌리지 않음(PATH에서 찾지 못함) · …"
}
#[test] fn raw_json_carries_the_jmeter_cells() {
    // 맨 위 tools == [{"name":"k6",…},{"name":"jmeter","state":"ran","version":"5.6.3","reason":null}]
    // 「헤더까지 p50」 줄의 jmeter 칸: state "not_applicable", truth·measured·diff 모두 null
    // 「본문까지 p50」 줄의 jmeter 칸: state "value", diff == measured − truth
}
#[test] fn largest_lines_name_every_tool_with_a_value() {
    // 표시 Some(true)인 「본문까지 p99」 줄 → "  fixed · 본문까지 p99 · Handicap … · k6 … · JMeter …"
}
```

  `report.rs`는 도구 수에 매이지 않게 쓰여 있다 — 이 셋은 `ToolKind::JMeter`만 생기면 통과할 것으로 본다. 통과하지 않으면 `report.rs`를 고치고 그 사실을 보고에 적는다.

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-verify --test tools_test --test tools_run_test` → 컴파일 오류(`ToolKind::JMeter` 없음).
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`(전체), `cargo nextest run -p handicap-verify --test tools_run_test` 두 번 더, clippy, `just verify-measurement-deps`.
- [ ] **Step 5: 되돌려 확인** — ⓪ `run_tool_case`가 `kind` 대신 `bin.kind`를 쓰게 바꿔 `run_is_recorded_under_the_planned_kind`가 실패하는지 ① `launch_of(JMeter).kill_leftovers`를 거짓으로 바꿔 `jmeter_leftover_child_is_gone_after_the_run`이 ② `resolution_us`의 JMeter를 0.0으로 바꿔 `jmeter_resolution_widens_the_latency_margin`이 ③ `ALL_TOOLS`의 k6·JMeter 자리를 바꿔 `three_tools_run_in_the_rotated_order`가 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): JMeter를 도구로 돌리기 (verify-tools B)`

---

### Task 4: `--jmeter-bin` — 명령에 끼우기

**Files:**
- Modify: `crates/verify/src/main.rs`, `Justfile`
- Test: `crates/verify/tests/cli_test.rs`

**Interfaces:**
- Consumes: Task 3 `probe_tool`·`ToolKind::JMeter`.
- Produces: CLI `--jmeter-bin <경로>`.

- `main.rs`:
  - `#[arg(long)] jmeter_bin: Option<PathBuf>` — 도움말 「JMeter의 bin/jmeter(도구 견주기 판). 안 주면 PATH에서 찾는다. Java가 있어야 한다.」
  - `--jmeter-bin`을 줬는데 `--suite tools`가 아니면 `eprintln!("--jmeter-bin은 --suite tools와만 쓴다.")` 뒤 `USAGE_EXIT`(k6의 같은 검사 옆).
  - `plan_k6`를 `plan_tool(kind: ToolKind, flag: &str, given: Option<&Path>) -> Result<ToolPlan, u8>`로 바꾼다. 규칙은 같다(준 경로는 `canonicalize` → 임시 폴더에서 `probe_tool`). 사용법 오류의 글: `--{flag}으로 준 {title}를 쓸 수 없음: {사유}`(k6의 글은 지금과 글자까지 같다 — `--k6-bin으로 준 k6를 쓸 수 없음: …`, JMeter는 `--jmeter-bin으로 준 JMeter를 쓸 수 없음: …`). 경로는 찍지 않는다.
  - 판 번호는 k6 → JMeter 순서로 묻고 둘 다 끊을 수 있는 같은 `select!` 안에서 한다. 하나가 사용법 오류면 run을 만들기 전에 끝난다. `Bounds::tools = Some(vec![(ToolKind::K6, …), (ToolKind::JMeter, …)])`.
- `Justfile`: `verify-tools` 위 설명 줄을 `# 도구 견주기 판(k6·JMeter와 같은 정답으로 견주기). 도구는 쓰는 사람이 마련한다(JMeter는 --jmeter-bin <apache-jmeter>/bin/jmeter). 뒤에 붙인 인자는 handicap-verify로 넘어간다.`로 바꾼다. 명령 줄은 그대로다.

- [ ] **Step 1: 실패하는 테스트** — `cli_test.rs`(그 파일의 k6 테스트 셋을 읽고 같은 방식으로).

```rust
#[tokio::test] async fn jmeter_bin_flag_needs_tools_suite() {
    // --controller http://127.0.0.1:9 --jmeter-bin /nonexistent/jmeter → 종료 코드 2, stderr에 "--jmeter-bin은 --suite tools와만 쓴다."
}
#[tokio::test] async fn bad_jmeter_bin_is_usage_error_before_any_run() {
    // --controller http://127.0.0.1:9 --suite tools --jmeter-bin /nonexistent/jmeter
    // → 종료 코드 2, stderr에 "--jmeter-bin으로 준 JMeter를 쓸 수 없음", stderr에 "/nonexistent" 없음
}
#[cfg(unix)]
#[tokio::test] async fn relative_jmeter_bin_is_resolved_and_asked_with_its_own_arguments() {
    // 임시 폴더에 가짜 jmeter(`[ "$1" = "--version" ] || exit 9; : > jmeter.log; echo 5.6.3` — 진짜처럼 작업 폴더에 로그를 남긴다, J10)를 두고
    // 그 폴더를 작업 폴더로 `--jmeter-bin ./jmeter --suite tools --controller http://127.0.0.1:9`
    // → stderr에 "--jmeter-bin으로 준 JMeter를 쓸 수 없음"이 없다, 그 폴더에 jmeter.log가 생기지 않았다(가짜는 검증 도구의 임시 폴더에서 돌았다)
}
#[cfg(unix)]
#[tokio::test] async fn bad_jmeter_bin_does_not_hide_behind_a_good_k6() {
    // --controller http://127.0.0.1:9 --suite tools --k6-bin <가짜 k6(`echo "k6 v9.9.9"`)> --jmeter-bin /nonexistent/jmeter → 종료 코드 2, "--jmeter-bin으로 준 JMeter를 쓸 수 없음"
}
```

- [ ] **Step 2: 실패 확인** — `cargo nextest run -p handicap-verify --test cli_test` → 새 넷이 실패(모르는 인자).
- [ ] **Step 3: 구현.**
- [ ] **Step 4: 통과 확인** — `cargo nextest run -p handicap-verify`(전체), `cargo nextest run -p handicap-controller --test measurement_truth_test`, clippy, `just verify-measurement-deps`. `./target/debug/handicap-verify --help`에 `--jmeter-bin`이 보인다.
- [ ] **Step 5: 되돌려 확인** — 판 번호를 물을 때의 작업 폴더를 임시 폴더 대신 부른 자리(`.`)로 바꿔 `relative_jmeter_bin_is_resolved_and_asked_with_its_own_arguments`가 `jmeter.log`에서 실패하는지 보고 원복.
- [ ] **Step 6: 커밋** — `feat(verify-tools): --jmeter-bin (verify-tools B)`

---

### Task 5: 실측·문서·마무리 (orchestrator가 직접 — subagent에 맡기지 않는다)

**Files:**
- Modify: `docs/dev/measurement-verification.md`(§9), `crates/verify/CLAUDE.md`, `docs/roadmap.md`(새 §B 블록 — 번호는 `grep -n '^### B' docs/roadmap.md`의 마지막 + 1), `docs/build-log.md`, `docs/roadmap-status.md`, 루트 `CLAUDE.md` 상태 줄, spec(실측으로 드러난 사실)

- [ ] **Step 1: 도구 마련** — k6는 조각 A 끝에 지웠다: `brew install k6`(딸려 오는 패키지가 없는지 본다). JMeter는 `https://dlcdn.apache.org/jmeter/binaries/apache-jmeter-5.6.3.tgz`(없으면 `https://archive.apache.org/dist/jmeter/binaries/`의 같은 파일 — 느리다)를 세션 임시 폴더에 받아 SHA-256이 `f68efc17fe060f698c48a6abe2599a933927486bda2924dbe14c74895318ddde`인지 본 뒤 푼다(이미 풀어 둔 것이 있으면 그것을 쓴다). 아래에서 `<JM>` = 그 폴더의 `bin/jmeter`.
- [ ] **Step 2: 먼저 볼 것(spec §6-7)** — `just verify-tools --jmeter-bin <JM> --only fixed --dump-requests`와 `--only arrival --dump-requests`를 한 번씩. `raw.json`에서 ① JMeter의 「요청 수」 값이 그 도구의 정답 기록 수와 같은지 ② `arrival`에서 JMeter의 「응답 없음」 수와 정답의 같은 줄(끝에서 끊긴 요청, J12) ③ `fixed`의 JTL 크기는 임시 폴더가 지워져 볼 수 없으므로 `requests-fixed-jmeter.csv`의 줄 수 × 200바이트(넉넉히 잡은 값 — 이 계획의 틀로 돌린 실측 `probe-jmeter-plan.sh`의 `fixed-jmeter/result.jtl`은 25,366바이트 · 253줄 = 줄마다 101바이트 미만이었다)로 `MAX_BODY`(16,777,216) 안인지 계산한다 ④ `slow_body`도 한 번(`--only slow_body`) 돌려 JMeter의 요청 수가 정답과 같은지 — 스레드 묶음이 끝에서 진행 중인 요청을 기다린다는 J11은 `force.system.exit` 없이 잰 것이라 그 속성을 준 실행에서 다시 본다. 요청 수가 다르면 **멈춰 사용자에게 알린다**(R9의 정의를 고칠 일이다).
- [ ] **Step 3: 실측 다섯 번** — 다른 빌드·테스트를 돌리지 않는 상태에서 `just verify-tools --jmeter-bin <JM>`을 다섯 번(한 번에 140초 × 3 + 정착·띄우기). 노트북이 잠들지 않게 하고 끝난 뒤 `pmset -g log`로 잠든 구간이 걸친 실행을 가려 다시 돌린다. 번마다 적는다: Handicap 판정(`N / N 항목 일치`) · 도구 줄 · 표시가 붙은 (시험, 줄)과 세 도구의 차이 · 도구별 깨어남 지연 p99.9·「바빴다」·멈춤 · 실행 실패가 있으면 그 사유.
- [ ] **Step 4: 멈춤 규칙(spec §8)** — 다섯 번 가운데 세 번 이상 같은 (시험, 줄)에 표시가 붙었거나, 건수 줄에 한 번이라도 붙었으면 그 사실을 사용자에게 알린다. 조각 A에서 이미 걸려 알린 줄(§B129 (0) — 헤더까지 줄 · `arrival` 본문까지 줄 · 최대 줄)은 사용자가 「원인 가르기는 조각 C 전에」로 정했다 — 그 줄들만 걸리면 수를 적고 이어 간다. **새로 걸린 줄**(건수 줄 · JMeter와 견주어 새로 붙은 줄)이 있으면 마무리하지 않고 `--dump-requests` 자료와 함께 알린다. JMeter의 실행 실패가 한 번이라도 나오면 사유와 함께 알린다. Handicap의 기존 판정이 불일치인 실행도 기존 규칙대로 알린다. 여유·허용 폭·시험 조건을 고쳐 덮지 않는다. 도구가 셋이 되어 `arrival`은 k6가 Handicap 뒤에, `spread`는 앞에 돈다(조각 A에서는 반대였다) — §B129 (0)의 「k6가 뒤에 돌면 k6의 차이가 커지는지」를 조각 A의 실측과 견주어 볼 수 있으면 적는다.
- [ ] **Step 5: 도구가 없을 때** — ① k6·JMeter 모두 안 보이게(`env PATH=/usr/bin:/bin ./target/release/handicap-verify --spawn … --suite tools --only fixed`): 종료 코드 0, 두 도구 모두 「돌리지 않음(PATH에서 찾지 못함)」, 「견줄 수 없음」 ② `--jmeter-bin <JM>`만 주고 k6는 안 보이게: JMeter하고만 견준 표시가 나오고 헤더까지 줄은 따지지 않는다.
- [ ] **Step 6: 끊기** — `just verify-tools --jmeter-bin <JM> --only slow_body`(JMeter가 먼저 돈다)를 띄우고, `handicap-verify`의 pid를 적어 둔 뒤 그 **자손** 가운데 java가 뜰 때까지 기다렸다가(`pgrep -P`로 자손을 따라가 pid를 적는다 — 이름으로 찾지 않는다) Ctrl-C: 적어 둔 java pid가 없어지고, 임시 폴더에 `handicap-verify-tools-*`가 남지 않고, 작업 폴더에 `jmeter.log`가 생기지 않았는지. 같은 것을 `kill -TERM <handicap-verify의 pid>`로 한 번 더. 도는 중에 `lsof -nP -a -p <java pid> -i`로 4445 포트가 열리지 않았는지도 본다.
- [ ] **Step 7: 기존 판이 그대로인지** — `just verify-measurement` 한 번(1194줄, 기존과 같은 판정).
- [ ] **Step 8: 최종 리뷰** — `handicap-reviewer`(whole-branch, BASE = 이 plan 커밋). 보안 표면 게이트: 바깥 프로세스를 띄우고 바깥에서 온 파일을 읽는다 — `/finish-slice` §0의 grep 결과와 무관하게 `security-reviewer`를 돌린다(초점: JMeter에 물려주는 환경 변수 · 계획 파일에 들어가는 값 · JTL 읽기의 상한과 CSV 읽기 · 끝내기와 묶음 확인 · 열리는 포트 · 출력에 경로·JTL 글자가 새는 자리).
- [ ] **Step 9: 문서** — `measurement-verification.md` §9(쓰는 법에 JMeter: 내려받아 풀고 `--jmeter-bin`, Java 필요 · JMeter의 정의와 출처[J1–J19] · `arrival`의 조건 차이[요청마다 새 연결 · 동시 실행 수 상한 없음 · 끝에서 끊김] · Step 3의 실측 표), `crates/verify/CLAUDE.md`의 「바깥 도구」 줄(③을 「끝낸 뒤 `ps`로 묶음이 비었는지 본다」로 고치고, JMeter 함정을 더한다: 종료 신호 포트는 UDP `*:4445` → 실행 속성으로 끈다 · `OpenModelThreadGroup`은 60초 남는다 → `force.system.exit` · JVM 인자를 넣는 환경 변수를 뺀다 · 홈 폴더에 plist를 만든다), roadmap 새 §B 블록(spec §3 「JMeter를 넣으며」·「조각 B의 plan을 쓰며」의 결정은 사용자 승인 2026-12-11 — 확인 대기가 아니다 · 판단과 비용: JTL이 임시 폴더에서 GB까지 자랄 수 있는 것[J13, 상한은 읽을 때만 건다] · `ps`가 없는 PC에서는 JMeter의 판 번호 묻기부터 5초를 기다린 뒤 「판 번호를 읽지 못함」이 되는 것 — PATH에서 찾은 JMeter는 「돌리지 않음」, `--jmeter-bin`으로 준 JMeter는 사용법 오류(종료 코드 2)다(사유 글이 원인을 말하지 않는다) · 묶음을 떠난 자손[`setsid`]은 못 본다 · 조각 C에 넘길 것: `arrival`의 조건 차이 글 · J14의 간격 · 「실행 실패 N건」 낱말), build-log 한 단락, 현황판·상태 줄.
- [ ] **Step 10: 도구 지우기(spec §9)** — 조각 C(목업부터)를 바로 잇는지 사용자에게 묻는다. 잇지 않으면 `brew uninstall k6` → `brew cleanup -s k6` → `which k6`가 비었는지 → 세션 임시 폴더의 JMeter 폴더·압축 파일 지우기 → `~/Library/Preferences/org.apache.jmeter.plist` 지우기(J19). 지운 것을 §B 블록에 적는다.
- [ ] **Step 11: `/finish-slice`** — 머지는 사용자 승인 뒤.

---

## 자기 점검 (계획자가 채움)

- spec 조각 B의 요구사항과 task: R4(JMeter 찾기·판 번호·사용법 오류) → Task 3(`probe_tool`)·4 / R5(셋의 차례) → Task 3 / R6(틀 둘)·R7(인자·환경 변수·작업 폴더)·R8b → Task 2·3 / R9·R10(JTL에서 값) → Task 2 / R11(자릿수 1ms · 헤더까지는 k6하고만) → Task 3 / R14(JMeter의 상태) → Task 3 / R15·R16(끝내기·묶음 확인, §B129 (2)) → Task 1·3 / R17 → Task 2(`version_fixture_reads_as_5_6_3`)·3 / R19·R20(도구 수에 매이지 않는 출력) → Task 3의 `report_test` / R21(`requests-<id>-jmeter.csv`) → 조각 A의 코드가 `kind.name()`으로 이미 한다, Task 5 Step 2가 실제 파일로 본다 / R22(크기·줄 수 상한·머리글로 칸 찾기·따옴표) → Task 2 / R24 → Task 5. R18b는 조각 C다.
- spec §6: 4·5·6·8은 이 계획을 쓰기 전에 실측해 spec에 적었다(J11–J19). 7은 Task 5 Step 2.
- 실측한 것과 명령(2026-12-11, 이 맥, JMeter 5.6.3 · OpenJDK 17.0.17): `probe-jmeter.sh`·`probe-jmeter-rate.sh`·`probe-jmeter-end.sh`·`probe-jmeter-kill.sh`·`probe-jmeter-exit.sh`·`probe-jmeter-plan.sh`(모두 `sh <스크립트> <apache-jmeter 폴더> <결과 폴더>`). 테스트의 기대 값은 `out/`의 JTL에서 가장 가까운 순번·반올림 평균으로 계산했다. `/bin/ps -A -o pgid= -o stat=`·`/usr/bin/true`·`/bin/kill`은 이 맥에서 확인했다 — Linux에서는 CI의 테스트가 본다.
- 줄번호는 적지 않았다(함수·상수·테스트 이름으로 가리킨다).
