# open-loop-memory 구현 계획

- spec: `docs/superpowers/specs/2026-12-02-open-loop-memory-design.md`
- 워크트리: `/Users/sgj/develop/handicap/.claude/worktrees/open-loop-memory` (브랜치 `worktree-open-loop-memory`, 바탕 `bd3af73b`)
- task 하나짜리 plan — task 리뷰와 최종 리뷰를 한 번으로 합친다(리뷰 BASE = Task 1 디스패치 직전 커밋).
- 이미 커밋된 것(이 plan과 같은 커밋): spec · 이 plan · `scripts/open-loop-mem.sh` · `#[ignore]`가 붙은 `crates/engine/tests/open_loop_memory.rs`. 무관한 roadmap §A21 추가는 따로 커밋했다. 디스패치 전 `git status --porcelain`이 비어 있는지 확인한다.
- 디스패치 때 brief에 붙일 것: 이 plan의 Global Constraints·Review Focus, spec의 `사용자 스토리 (US)` 블록과 R1–R4(`task-brief`는 Task 절만 자른다).

## Global Constraints

- 고치는 production 코드는 `crates/engine/src/runner.rs`의 `run_scenario_open_loop` 안뿐이다. `run_scenario`·`run_scenario_vu_curve`·`executor.rs`·워커·컨트롤러·proto·UI는 건드리지 않는다.
- 커밋·게이트에 `| tail`/`| head` 금지, `--no-verify` 금지. 커밋은 단일 foreground 호출(600000ms).
- 숫자는 실측으로만 적는다. 실측이 spec의 기대와 어긋나면 덮지 말고 멈춰 보고한다.
- 훅: `runner.rs`는 `#[cfg(test)]`가 든 파일이라 `tdd-guard`가 막지 않는다(`grep -c '#\[cfg(test)\]' crates/engine/src/runner.rs` = 5). `spec-review-guard`는 이 plan의 `REVIEW-GATE: APPROVED` 줄을 본다.

## Review Focus

- 거두는 코드가 루프의 모든 바퀴에서 도는가(잠들었다 깬 바퀴 포함), 루프 뒤 `join_next` 대기는 그대로인가.
- `JoinSet`에서 꺼낸 `Err`를 삼키지 않는가(경고 문구 동일).
- 테스트가 헛통과하지 않는가 — 되돌려 확인 결과가 리포트에 숫자로 있는가.
- 고정 VU·VU 곡선 경로 diff 0.

### Task 1: 끝난 도착 태스크를 run 도중에 거두기 + 회귀 테스트 켜기

**파일**: `crates/engine/src/runner.rs`, `crates/engine/tests/open_loop_memory.rs`

- [x] **1. 실패를 먼저 본다.** `crates/engine/tests/open_loop_memory.rs`에서 `#[ignore = "…"]` 줄을 지운다. `cargo test -p handicap-engine --test open_loop_memory -- --nocapture`를 돌려 실패와 `per_arrival=` 값을 적는다(저작 시점 실측: 184 · 184 · 179 · 186 · 183, 상한 60).
- [x] **2. 고친다.** `run_scenario_open_loop`의 스케줄러 `loop {`(`grep -n "let mut next = match schedule.as_mut()" crates/engine/src/runner.rs`로 찾은 줄 아래 첫 `loop {`) 바로 안, 첫 종료 조건 검사(`if cancel.is_cancelled() || exhausted.load(…`) 앞에 넣는다:

  ```rust
  // 끝난 도착 태스크를 그때그때 거둔다. `JoinSet`은 join할 때까지 끝난 태스크의 칸을 쥐고
  // 있어, 여기서 거두지 않으면 메모리가 지금까지 시작한 도착 수만큼 는다.
  while let Some(res) = set.try_join_next() {
      if let Err(e) = res {
          warn!(error = %e, "arrival join error");
      }
  }
  ```

  루프 뒤의 `while let Some(res) = set.join_next().await { … }`는 그대로 둔다.
- [x] **3. 통과를 본다.** 같은 테스트를 5회 돌려 `per_arrival=` 다섯 값을 적는다.
- [x] **4. 값을 판정하고 주석에 적는다.** 3의 다섯 값이 모두 30 이하여야 한다(상한 60의 절반). 넘는 값이 있으면 **멈추고 보고** — 그 값이 13.9의 배수 근처인지(초별 집계 창 하나 = 278,528바이트 ÷ 20,000) 함께 적는다. 상한 60은 바꾸지 않는다. `GROWTH_LIMIT_BYTES_PER_ARRIVAL` 위 문서 주석의 마지막 줄(「…plan Task 1에서 여기에 적는다.」)을 고치기 전 다섯 값(184 · 184 · 179 · 186 · 183)과 고친 뒤 다섯 값으로 바꾼다.
- [x] **5. 되돌려 확인.** 2에서 넣은 `while let` 묶음을 주석 처리 → 테스트 실패 확인(`per_arrival` 값 기록) → 원복 → 통과 확인. 네 결과를 리포트에 숫자로 적는다.
- [x] **6. 엔진 전체.** `cargo fmt --check` · `cargo clippy -p handicap-engine --all-targets -- -D warnings` · `cargo nextest run -p handicap-engine` 통과(기존 `open_loop`·`think_time`·`setup` 계열 포함).
- [x] **7. 커밋.** `git add crates/engine/src/runner.rs crates/engine/tests/open_loop_memory.rs` → `git diff --cached --name-only`로 두 파일 확인 → 커밋(메시지 파일 `-F`): `fix(engine): 도착률 run에서 끝난 도착 태스크를 그때그때 거둔다`. 커밋 뒤 `git log -1`.

**acceptance**: 테스트가 `#[ignore]` 없이 통과 · 되돌려 확인 RED/GREEN 숫자 · `runner.rs` diff가 2의 묶음뿐(`git diff HEAD~1 -- crates/engine/src/runner.rs`) · 엔진 테스트 전부 통과.

## 마무리 (orchestrator — subagent task 아님)

- [x] **리뷰**: `handicap-reviewer`(task 리뷰 겸 최종 리뷰, `model: opus` — 엔진·동시성 경로). 초점에 「루프 뒤 대기·flush 순서에 기대던 타 크레이트 소비자(워커 `flush_to_batch`, 컨트롤러 시작 감시)가 있는가」를 명시.
- [x] **보안 표면**: `finish-slice` §0 grep을 직접 돌린다. 매치가 없어도 판단으로 한 번 본다(값이 새 자리로 옮겨지지 않는다 — 경고 문구는 기존 것 그대로).
- [x] **라이브 US1**: `cargo build --release -p handicap-worker --bin worker -p handicap-controller --bin controller` → 포트 8099·8098·9997이 빈 것을 `lsof -nP -iTCP:<포트> -sTCP:LISTEN` 출력으로 확인 → `zsh scripts/open-loop-mem.sh a 2000 200 120`. 통과 신호: 105초 `worker_rss_kb` < 5초 값 × 2 · `count` 240,000 안팎 · `errors 0`. 2배 이상이면 멈추고 보고.
- [x] **라이브 US2 — 숫자**: `just verify-measurement` 238 / 238.
- [x] **라이브 US2 — CPU**: 고친 빌드와 `target/open-loop-mem-base`(고치기 전)를 번갈아 3회씩 `zsh scripts/open-loop-mem.sh <이름표> 2000 200 120 [target/open-loop-mem-base]`, 105초 시점 `worker_cpu`를 비교(spec 「검증」과 같은 조건). 두 범위가 겹치거나 고친 쪽이 낮으면 통과. 고친 쪽이 범위 밖으로 높으면 멈추고 보고 — 이때 고치기 전 빌드는 거두는 비용이 run 끝으로 밀려 105초 값에 안 들어 있다는 점을 함께 적는다. (`/perf-ab`는 고정 VU만 재므로 이 변경을 못 본다.)
- [x] **큰 상한 확인(극단값)**: `zsh scripts/open-loop-mem.sh b 2000 5000 120` — 상한이 커도 RSS가 「처음 모든 슬롯을 한 번씩 쓸 때까지」만 늘고 그 뒤 평평한지 본다(spec 범위 밖 3의 효과와 누수를 가른다). 결과를 §B112에 숫자로.
- [x] **기록**(`/finish-slice`): build-log 단락(증명된 US 포함) · roadmap §B112(spec 「범위 밖」 넷 + 사용자 run의 실패 메시지 확인 대기 + Windows 실측 없음) · 상태 줄 · 엔진 `CLAUDE.md` 「오픈루프」에 한 줄(「도착 태스크는 루프 머리에서 거둔다 — `JoinSet`은 join 전까지 끝난 태스크 칸을 쥔다」) · 메모리.
- [ ] **머지**: 사용자 승인 뒤 ff-merge.

REVIEW-GATE: APPROVED
