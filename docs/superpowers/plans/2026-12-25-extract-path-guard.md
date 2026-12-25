# 추출 경로 때문에 앱이 멈추거나 죽지 않게 하기 (extract-path-guard) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

REVIEW-GATE: APPROVED

**Goal:** 어떤 추출 경로(`path`·`claim`)를 적어도 컨트롤러와 부하기가 멈추거나 죽지 않고, 쓸 수 없는 경로는 이유와 함께 실패한다. `match`·`search`는 배열 항목마다 정규식을 새로 준비하지 않는다.

**Architecture:** 글자를 한 번 훑는 검사기를 통과한 경로만 `serde_json_path`에 넘긴다. 경로는 `ExtractPath` 타입이 처음 쓸 때 한 번 준비해 모든 VU가 나눠 쓴다. `match`·`search`는 스레드마다 준비된 정규식 표를 쓰는 함수로 다시 등록한다. 실행기는 평가 뒤에 허용되지 않는 경로가 있으면 스텝 오류를 그 이유로 바꾼다. 와이어·DB·YAML 글자·화면은 그대로다.

**Tech Stack:** Rust, `serde_json_path` 0.7.2, `serde_json_path_macros` 0.1.6(이미 간접 의존), `regex`.

**Spec:** `docs/superpowers/specs/2026-12-25-extract-path-guard-design.md`(US1–US4, R1–R10). 이 plan과 spec이 다르면 spec이 맞다.

## Global Constraints

- 코드는 `docs/superpowers/specs/2026-12-25-extract-path-guard-tools/engine.patch`에 있다. 저장소 사본에서 clippy(`--workspace --all-targets -D warnings`)와 워크스페이스 nextest를 통과했고, 고친 줄을 되돌리면 RED가 되는 것을 확인한 글이다(아래 「되돌려 확인」 표). `git apply`가 실패하면 손으로 옮기되 단언의 값은 바꾸지 않는다.
- 기존 테스트에서 고치는 것은 **타입 맞추기뿐**이다(`.into()`·`as_str()`·`as_ref()`): `extract.rs`의 `mod reference`·`mod tests`, `scenario.rs`의 테스트 도우미, `tests/proptests.rs`. 다른 기존 테스트가 깨지면 고치지 말고 멈춰 보고한다.
- 이유 글은 spec §5의 표와 글자까지 같다. 받은 값·적힌 경로·라이브러리 오류 글을 싣지 않는다(R9).
- 코드와 도메인 노트에서는 「허용되지 않는 추출 경로」라고 쓴다. 엔진의 「막힌 경로」는 빈 변수 때문에 요청을 보내지 않는 갈래라는 다른 뜻이다.
- 결함을 변호하는 주석을 달지 않는다. 주석은 지금 코드의 사실만 적고 이 작업의 경위를 적지 않는다.
- 앱이 죽는 재현 방법이 문서·도구에 있다. 고친 코드 없이 push하지 않는다. push는 사용자가 말할 때만.
- task마다 커밋 하나, FOREGROUND 단일 호출(600000 ms), 파이프·`--no-verify` 금지. 커밋 뒤 `git log -1 --oneline`.
- 추출은 요청 경로라 Task 1의 code-quality 리뷰는 `model: opus`. 마지막에 `handicap-reviewer`와 `security-reviewer`(요청 실행·미리 실행 화면에 닿음) 둘 다 `APPROVED`.

## Review Focus

1. 기본값이 있는 추출만 허용되지 않고 나머지는 멀쩡한 스텝 — 스텝은 오류지만 이웃 값은 뽑힌 그대로다(Task 1 `refused_path_is_an_error_and_neighbours_do_not_change`).
2. 앞 항목이 먼저 실패하거나 본문이 JSON이 아닌 **첫** 요청 — 준비되지 않은 칸 때문에 다른 이유가 나오지 않는다(Task 1 `first_request_shows_…` 셋).
3. 저장된 시나리오에 허용되지 않는 경로가 있음 — 읽기·쓰기·run 만들기는 되고 YAML 글자가 그대로다(Task 1 `yaml_round_trip_keeps_a_refused_path`, Task 3 US3·US4).
4. 읽을 수 없는 경로(`$[`) — 이유 글과 기본값 동작이 전과 같다(Task 1 `unreadable_paths_keep_the_old_messages`).
5. 등록이 빠진 실행 파일 — 결과가 같아 조용히 느려지므로 직접 확인한다(Task 1 `regex_functions_are_linked_into_this_binary`, Task 3 로그 확인).

## 파일 구조

| 파일 | 맡는 일 |
|---|---|
| `crates/engine/src/extract_path.rs`(새) | 검사기(`check`), 이유(`Refusal`), 읽기(`parse_allowed`), `ExtractPath`, `refused_item`·`refused_path` |
| `crates/engine/src/extract_regex.rs`(새) | `match`·`search` 등록, 컴파일, 스레드별 표(32개) |
| `crates/engine/src/extract.rs` | 평가 함수가 `ExtractPath`를 쓴다. `jsonpath_first`·`jsonpath_is_valid`는 `parse_allowed`를 거친다 |
| `crates/engine/src/executor.rs` | 두 실행 경로에서 `refused_path` 확인, `ExtractMode` 설명 |
| `crates/engine/src/scenario.rs` | `Extract`의 `path`·`claim` 타입 |
| `crates/engine/src/checks/cmp.rs` | `path_first`가 `parse_allowed`를 거친다 |
| `crates/engine/tests/extract_path_guard.rs`(새) | 두 실행 경로 × 세 방식, 준비 스텝, 조건 반복, 등록 확인, 시간(손으로) |
| ADR-0075·`crates/engine/CLAUDE.md`·루트 `CLAUDE.md` 인덱스 | 결정과 함정 |

---

### Task 0: 구현 전에 사용자에게 확인 (코드 없음)

승인된 안과 달라진 것이 둘 있다. working-rules §13에 따라 구현 전에 답을 받는다. **받았다** — 새 세션은 다시 묻지 않고 Task 1부터 시작한다.

- [x] ① 허용되지 않는 추출 경로는 기본값이 있어도 스텝 오류(처음 안: 기본값을 쓴다) — 답: 제안대로. 사용자 2026-12-25 「그래 일단 제안대로 가보자.」
- [x] ② 상한과 규칙(1,000자·조건 5겹·괄호 32겹·고르기 16개와 그 뒤에는 이름·번호만·값끼리 비교 4번·정규식 4개) — 답: 제안대로(같은 답).

「일단」이라고 했으므로 써 보고 바꿀 수 있다. §B161에 이 답을 옮겨 적는다.

---

### Task 1: 엔진 — 허용 문법, 한 번만 준비, 이유 있는 오류 (R1–R10)

검사와 실행기의 오류를 한 커밋에 넣는다. 나누면 그 사이 커밋에서 기본값이 있는 추출이 이유 없이 기본값만 보낸다.

**Files:**
- Create: `crates/engine/src/extract_path.rs`, `crates/engine/src/extract_regex.rs`, `crates/engine/tests/extract_path_guard.rs`
- Modify: `Cargo.toml`, `Cargo.lock`, `crates/engine/Cargo.toml`, `crates/engine/src/{lib,extract,executor,scenario}.rs`, `crates/engine/src/checks/cmp.rs`, `crates/engine/tests/proptests.rs`

**Interfaces:**
- Produces (크레이트 밖): `handicap_engine::ExtractPath`(`as_str`, `From<&str>`·`From<String>`, `PartialEq<str>`·`PartialEq<&str>`, `Display`), `handicap_engine::extract_path::regex_functions_linked() -> bool`.
- Produces (크레이트 안): `parse_allowed(&str) -> Result<JsonPath, PathError>`, `ExtractPath::parsed(&self) -> Result<&JsonPath, PathError>`, `refused_item(&Extract) -> Option<EngineError>`, `refused_path(&[Extract]) -> Option<EngineError>`.
- `evaluate_extracts`·`evaluate_with_defaults`·`evaluate_lenient`의 시그니처는 그대로다.

- [x] **Step 1: 테스트 파일만 먼저 넣고 RED를 본다**

```bash
git apply --include='crates/engine/tests/extract_path_guard.rs' docs/superpowers/specs/2026-12-25-extract-path-guard-tools/engine.patch
cargo test -p handicap-engine --test extract_path_guard --no-run
```

Expected: 컴파일 실패(`could not find extract_path in handicap_engine`). 지금 코드의 동작도 보려면 맨 끝 테스트 `regex_functions_are_linked_into_this_binary`를 잠깐 지우고 돌린다. Expected: `refused_path_is_…`·`first_request_shows_…`·`setup_step_…`·`loop_body_…`가 이유 글이 달라 FAIL. 지운 테스트를 되돌린다.

- [x] **Step 2: 나머지를 넣는다**

```bash
git apply --exclude='crates/engine/tests/extract_path_guard.rs' docs/superpowers/specs/2026-12-25-extract-path-guard-tools/engine.patch
git status --short
```

Expected: 위 Files 목록의 12개 파일. 패치가 하는 일을 읽고 확인한다:
  - `read`가 `check` → `JsonPath::parse` → 정규식 컴파일 순서다. 라이브러리가 못 읽는 경로는 정규식이 잘못됐어도 「읽을 수 없음」으로 남아 옛 글을 쓴다.
  - 실행기 두 곳의 `refused_path`는 `match mode` **뒤**, 부하용은 `error_class = Some(ErrorClass::Extract)` **앞**이다.
  - `strict_item`은 맨 앞에서 `refused_item`을 보고, 너그러운 쪽은 `parsed()`의 `Err`를 「못 뽑음」으로 넘긴다.

- [x] **Step 3: GREEN**

```bash
cargo build --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run -p handicap-engine
```

Expected: `extract_path`·`extract_regex`·`extract_path_guard` 테스트 22개가 PASS(손으로 돌리는 2개는 skipped), 실패 0. `cargo build --workspace`를 빼면 워커를 띄우는 컨트롤러 테스트가 옛 워커로 돈다.

- [x] **Step 4: 전수 확인(R1)**

```bash
grep -rn 'JsonPath::parse(' crates --include='*.rs'
```

Expected: `mod tests`·`mod reference` 밖의 호출은 `extract_path.rs`의 `read`와 `checks/mod.rs`의 `compile_check_path` 둘뿐이다.

- [x] **Step 5: 되돌려 확인**

아래에서 넷을 골라 손으로 되돌려 RED를 보고 원복한다(나머지는 저장소 사본에서 확인했다). 보고에 두 출력의 Summary 줄을 적는다.

| 되돌리는 것 | RED가 되는 테스트 |
|---|---|
| 부하용 `refused_path` 확인을 지움 | `refused_path_is_…`, `first_request_shows_…` 셋 |
| 미리 실행용 확인을 지움 | 위 넷 + `loop_body_with_a_refused_path_…` |
| `refusal`이 준비된 칸만 읽음(`self.prepared.get()?`) | `first_request_shows_…` 셋, `each_rule_…` |
| `strict_item` 앞의 `refused_item`을 지움 | `evaluators_called_directly_…` |
| `Clone`이 새 칸을 만듦 | `clones_share_one_preparation` |
| `match`나 `search`의 등록 줄을 지움(하나씩) | `regex_functions_are_linked_…`, `one_compile_for_a_whole_array` |
| `size_limit`을 지움 | `size_limit_applies` |
| 안쪽 고르기도 `after_list`로 셈(`b.list \|\| self.listed`) | `each_rule_refuses_and_allows` |
| 상한 상수 여섯을 하나씩 1 늘림 / 거부 규칙 열을 하나씩 끔 | `each_rule_refuses_and_allows` |

- [x] **Step 6: 게이트 밖 확인(release)**

```bash
cargo test -p handicap-engine --release --lib -- --ignored --nocapture checker_reads_what_the_library_reads_long
cargo test -p handicap-engine --release --test extract_path_guard -- --ignored --nocapture
cargo test -p handicap-engine --release --test nested_json_perf -- --ignored --nocapture --test-threads=1
cargo test -p handicap-engine --release --test nested_json_depth
```

Expected: 넷 다 통과. 첫째는 R3의 「머지 전 길게 한 번」이다(씨앗 넷 × 5,000,000개, 저장소 사본에서 4.74초, 라이브러리가 읽는데 「읽을 수 없음」인 것 0). 둘째는 `search`와 `plain`의 차이가 1 ms 미만(저장소 사본에서 85.584 µs).

- [x] **Step 7: 커밋**

메시지: `fix(engine): 추출 경로를 허용 문법으로 확인한 뒤에만 읽고, match·search는 정규식을 한 번만 준비`

---

### Task 2: 결정 기록과 함정 노트 (spec §9)

**Files:**
- Create: `docs/adr/0075-extract-path-grammar.md`
- Modify: `crates/engine/CLAUDE.md`(28행의 「사용자 글로 비싼 일」 노트, 132–134행 뒤), `CLAUDE.md`(결정 인덱스 한 줄)

- [x] **Step 1: ADR-0075** — MADR 모양은 `docs/adr/0074-connection-mode.md`를 따른다. 담을 것:
  - Context: spec §1의 표 다섯 줄(재현 글자는 옮기지 않고 spec을 가리킨다).
  - Decision: ① 추출 `path`·`claim`은 허용 문법(spec §4의 표를 그대로)을 통과한 것만 읽는다 ② 실행할 때만 막고 저장·읽기는 막지 않는다 ③ 허용되지 않는 경로는 기본값·조건 반복과 상관없이 스텝 오류(`extract`)이고 같은 스텝의 다른 추출은 그대로다 ④ `match`·`search`를 같은 이름으로 다시 등록한다 ⑤ 경로 준비는 항목마다 한 번이다.
  - 기각: spec §2의 B–E.
  - Consequences: 전에 되던 경로 일부가 실패한다(spec §4 오른쪽 칸 가운데 `$`를 비교에 쓴 `$..x`·`$.*`·`$[0:1]`은 원래도 못 읽던 것이라 따로 적는다, §5) · 옛 부하기가 섞인 풀에서는 부하기마다 결과가 갈린다 · 받아들인 최악 시간(값 찾기 4.74 s, 정규식 하나 2.17 s, spec 비용 표) · 상한은 넓히기만 한다(좁히면 되던 시나리오가 깨진다).
- [x] **Step 2: `crates/engine/CLAUDE.md` 28행** — 「`jsonpath_is_simple` 통과분만 `JsonPath::parse`」 뒤에 잇는다: 「추출 `path`·`claim`은 더 넓은 허용 문법 `extract_path::parse_allowed`(조건·고르기·정규식까지, ADR-0075). 제품 코드에서 `JsonPath::parse`를 부르는 자리는 그 안의 `read`와 `checks::compile_check_path` 둘뿐 — 새 자리를 만들지 말 것 (extract-path-guard)」
- [x] **Step 3: 같은 파일 134행 뒤에 새 줄 둘**
  - 「**허용되지 않는 추출 경로는 어느 방식에서도 스텝 오류다 — 기본값이 있어도, 조건 반복 안이어도.** 실행기 두 곳이 평가 뒤에 `refused_path`로 오류를 바꾼다(위의 「막힌 경로」 = 빈 변수로 보내지 않는 갈래와 다른 것). 이웃 추출 값은 그 항목이 응답에 없는 값일 때와 같다. `ExtractPath`는 일찍 끝난 평가 뒤에 준비되지 않은 칸이 남을 수 있어 `refused_path`가 그 자리에서 준비한다 (extract-path-guard)」
  - 「**`match`·`search`는 `extract_regex.rs`가 같은 이름으로 다시 등록한 것이다** — 등록(`inventory`)이 실행 파일에서 빠지면 라이브러리의 느린 함수가 조용히 쓰인다. 결과가 같아 값 테스트로는 안 보이므로 `regex_functions_linked`로 확인한다. 매크로가 만드는 코드가 `v`를 쓰므로 인자 이름에 `v`를 쓰지 말 것 (extract-path-guard)」
- [x] **Step 4: 루트 `CLAUDE.md` 결정 인덱스** 0074 다음 줄: `- **0075** 추출 경로 허용 문법: 글자 검사를 통과한 JSON 경로만 읽음 + 허용되지 않으면 기본값이 있어도 스텝 오류 + `match`·`search` 다시 등록`
- [x] **Step 5: 확인·커밋** — `just doc-budget; echo exit=$?`(격리 세션이면 단독 호출). 메시지: `docs: ADR-0075 추출 경로 허용 문법과 엔진 함정 노트`

---

### Task 3: 성능과 라이브 확인 (orchestrator가 직접, 커밋 없음)

- [x] **Step 1: `/perf-ab master`** — 셋을 따로 돌린다. 동시에 돌리면 서로의 CPU 값을 흐리므로 차례로 한다.
  1. 추출 없는 기본 시나리오(`--scenario` 없음).
  2. `$.data.token`·`$..id`·`$.items[0].id`·`$.items[?@.type=='A' && @.on==true].id` 네 추출(US3). 추출이 든 시나리오 파일을 **`--scenario <yaml>`로 꼭 넘긴다**(주소는 `{RESPONDER}`; 빼면 추출 없는 기본 시나리오가 돌아 「차이 없음」이 나온다). 응답기는 `--responder-args "--body-file <파일> --content-type application/json"`, 본문은 `{"data":{"token":"t"},"items":[{"id":1,"type":"A","on":true}]}`.
  3. 상품 1,300개 본문에 `$.items[?search(@.name,'할인')].id`(US2). 2와 같이 `--scenario`와 `--responder-args`를 함께 넘긴다.

  통과: 1·2에서 요청당 부하기 CPU가 master보다 늘지 않는다(스킬의 판정 기준), 3에서 준다. 1·2가 늘면 멈추고 원인을 찾는다.
- [x] **Step 2: 라이브 — `/live-verify`**, 컨트롤러·부하기는 release, 임시 DB. 포트가 비었는지 `lsof`로 먼저 본다.

| US | 절차 | 통과 신호 |
|---|---|---|
| US1 | 부하 run을 돌리면서 조건 25겹(`$` + `[?@` 25번 + `]` 25번)·괄호 2,000겹(`$[?` + `(` 2,000번 + `@.a` + `)` 2,000번 + `]`) 경로를 화면의 미리 실행으로 보낸다. 기본값을 적은 추출로도 한 번 | 1초 안에 끝나고 이유 글이 보임, 컨트롤러가 살아 있음, run이 `completed`·오류 0. `reproduce_app.py`(개발용 빌드)는 네 경우 모두 `alive` |
| US2 | 1,300개 본문에 `search` 추출로 master·이 브랜치 각각 run 하나, 미리 실행 하나씩 | 뽑힌 id가 같음. 컨트롤러·부하기 로그에 `slow built-in functions` 0줄 |
| US3 | US3의 네 경로가 든 시나리오를 master 컨트롤러로 저장 → 같은 DB를 이 브랜치로 열어 미리 실행·run | 뽑힌 값 같음, `GET /api/scenarios/{id}`의 `yaml` 바이트 같음 |
| US4 | 본문 `{"items":[{"id":1,"price":{"discount":10}},{"id":2,"price":{}}]}`. `$.items[?@..discount].id`가 든 시나리오를 master에서 저장해 미리 실행(값 `1`) → 같은 DB를 이 브랜치로 열어 저장 → 미리 실행 → `$.items[?@.price.discount].id`로 고쳐 저장·미리 실행 | master에서는 값이 뽑힘, 이 브랜치에서 열리고 저장됨, 「조건 안에서는 `..`를 쓸 수 없습니다」가 보임, 고친 뒤 값 `1`이 뽑힘 |

- [x] **Step 3: 정리** — 띄운 프로세스와 임시 DB만 지운다. `git status --porcelain` 빈 출력.
- [x] **Step 4: 최종 리뷰** — `handicap-reviewer`와 `security-reviewer`. 둘 다 `APPROVED`.
- [x] **Step 5: 마무리는 `/finish-slice`** — roadmap §B142 (2) 해소 표시와 새 §B161(아래), build-log, 상태 줄. 머지는 사용자가 말할 때.
  - 다음 작업은 에디터에서 바로 안내하기다(사용자 결정 2026-12-25, `docs/roadmap-status.md` 「추출 경로」 행). 두 작업을 같은 릴리즈에 넣는다.
  - §B161에 적을 것: Task 0의 답 · 본문 검사 `matches`도 1 MiB 정규식 하나로 100 KB 글자에 초 단위가 들 수 있음(선재) · Windows에서 등록 확인은 못 함(빠지면 경고 로그) · 풀에 옛 부하기가 섞이면 결과가 갈림 · 추출 항목 수에 상한이 없음 · `desktop/src-tauri/Cargo.lock`은 엔진의 새 직접 의존 한 줄이 빠져 있고 `just bump-version`이 채움 · 릴리즈 노트 줄(spec §9).
