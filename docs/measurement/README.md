# 측정 검증 결과 보관

`handicap-verify`(정답 서버 대조)를 돌려 얻은 결과 보고서와 원자료를 날짜·환경별 폴더로 둔다. 쓰는 법과 허용 폭의 근거는 [`docs/dev/measurement-verification.md`](../dev/measurement-verification.md).

`report.html`은 한 파일로 닫혀 있다(외부 자원 없음) — 내려받아 브라우저로 열거나 인쇄한다. `raw.json`은 같은 결과의 원자료다(항목마다 정답 서버 값·Handicap 값·한계·판정).

| 폴더 | 언제 | 환경 | 묶음 | 결과 | 코드 |
|---|---|---|---|---|---|
| [`2026-11-30-macos/`](2026-11-30-macos/) | 2026-11-30 07:10 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 8개, 216초) | 138 / 138 항목 일치, 실행 실패 0건 | `3016c71c` (v0.18.0 뒤, 릴리즈 전) |
| [`2026-11-30-macos-body/`](2026-11-30-macos-body/) | 2026-11-30 14:17 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 8개, 216초), 두 기준(본문까지·헤더까지) | 238 / 238 항목 일치, 실행 실패 0건 | 브랜치 `worktree-body-timing`의 본문까지 행 커밋(`f636600c` 다음) |
| [`2026-12-05-macos-v0.19.0/`](2026-12-05-macos-v0.19.0/) | 2026-12-05 12:03 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 8개, 216초), 두 기준(본문까지·헤더까지) | 238 / 238 항목 일치, 실행 실패 0건 | `8fa2c17f` (v0.19.0 — 같은 `report.html`을 릴리즈에 붙임) |
| [`2026-12-06-macos-structure/`](2026-12-06-macos-structure/) | 2026-12-06 12:07 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 14개, 341초) — 구조 시험 여섯을 더함 | 506 / 506 항목 일치, 실행 실패 0건 | 브랜치 `worktree-verify-structure`의 「`parallel`의 `z`를 20ms로」 커밋 (v0.19.0 뒤, 릴리즈 전) |
| [`2026-12-06-macos-structure-mismatch-parallel/`](2026-12-06-macos-structure-mismatch-parallel/) | 2026-12-05 21:52 UTC | 같음 | 전체 판(시험 14개, 340초) | **505 / 506 — 불일치 1건**: `parallel` 「run 전체 · 본문까지 p50」(정답 서버 9,019µs · Handicap 14,687µs) | `8919f112` (`z`가 5ms이던 때) |
| [`2026-12-06-macos-structure-mismatch-arrival/`](2026-12-06-macos-structure-mismatch-arrival/) | 2026-12-06 12:00 UTC | 같음 | 전체 판(시험 14개, 340초) | **504 / 506 — 불일치 2건**: `arrival` 본문까지·헤더까지 p99(정답 서버 12,359µs · Handicap 20,607µs·19,391µs) | `8919f112` 위에 `z` 20ms만 얹은 빌드(`parallel` 상수는 옛 값) |
| [`2026-12-07-macos-fanout/`](2026-12-07-macos-fanout/) | 2026-12-06 16:48 UTC | 같음 | 전체 판(시험 17개, 392초) — 리다이렉트·부하기 여러 대 시험 셋을 더함 | 615 / 615 항목 일치, 실행 실패 0건 | `7351860d` (v0.19.0 뒤, 릴리즈 전) |
| [`2026-12-07-macos-fanout-attached/`](2026-12-07-macos-fanout-attached/) | 2026-12-06 16:55 UTC | 같음, 붙기 방식(같은 PC에 띄워 둔 같은 빌드의 Handicap) | 전체 판(시험 17개, 372초) | 565 / 565 항목 일치, 실행 실패 0건, 돌리지 않음 1건(`fanout_vu` — 대상의 설정을 바꿔야 하는 시험) | `7351860d` |
| [`2026-12-07-macos-fanout-attached-limit1/`](2026-12-07-macos-fanout-attached-limit1/) | 2026-12-06 17:01 UTC | 같음, 붙기 방식, 대상의 `max_open_loop_worker_count`를 1로 둠 | 전체 판(시험 17개, 351초) | 531 / 531 항목 일치, 실행 실패 0건, 돌리지 않음 2건(`fanout_rate`·`fanout_vu`) | `7351860d` |
| [`2026-12-07-macos-timeaxis/`](2026-12-07-macos-timeaxis/) | 2026-12-07 04:11 UTC | 같음(띄우기 방식) | 전체 판(시험 18개, 413초) — 초별 값·표준편차 시험 `spread`를 더함 | 688 / 688 항목 일치, 실행 실패 0건 | 브랜치 `worktree-verify-timeaxis`의 A6 커밋(「spread를 전체 판·짧은 판에」) |
| [`2026-12-07-macos-timeaxis-mismatch-failed-p50/`](2026-12-07-macos-timeaxis-mismatch-failed-p50/) | 2026-12-07 02:57 UTC | 같음 | `--only spread`(20초), `spread`의 처음 조건(지연 1ms 간격 · 20건 중 1건 500) | **71 / 73 — 불일치 2건**: 「실패한 요청 본문까지·헤더까지 p50」(정답 서버 7,178µs · Handicap 9,367µs·9,359µs) | A6 커밋 앞의 작업 트리(조건을 바꾸기 전) |
| [`2026-12-07-macos-timeaxis-mismatch-second-p99/`](2026-12-07-macos-timeaxis-mismatch-second-p99/) | 2026-12-07 03:46 UTC | 같음 | 전체 판(시험 18개, 413초), 초별 p99 위쪽 여유가 1ms이던 때 | **687 / 688 — 불일치 1건**: `spread` 「초별 p99: 한계를 넘은 초」 1(초 16, +5.535ms) | A6 커밋 앞의 작업 트리(초별 p99 위쪽을 판정하던 때) |
| [`2026-12-07-macos-timeaxis-mismatch-busy-p99/`](2026-12-07-macos-timeaxis-mismatch-busy-p99/) | 2026-12-07 02:42 UTC | 같음, 「PC가 바빴다」 표시(`spread`의 깨어남 지연 p99.9 6,482µs) | 전체 판(시험 18개, 413초), `spread`의 처음 조건 | **681 / 688 — 불일치 7건**: `spread`의 run 전체 p99 여섯 줄(+1.2–2.8ms) + 「초별 p99: 한계를 넘은 초」 2 | A6 커밋 앞의 작업 트리 |
| [`2026-12-26-macos-v0.20.0/`](2026-12-26-macos-v0.20.0/) | 2026-12-26 06:21 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 24개, 10분 18초) | 1,282 / 1,282 항목 일치, 실행 실패 0건 | `d2a40276` (v0.20.0 — 같은 `report.html`을 릴리즈에 붙임) |

불일치 두 건의 설명은 [`docs/dev/measurement-verification.md`](../dev/measurement-verification.md)의 「`parallel`의 `z`를 20ms로 바꾼 까닭」에 있다. `parallel` 건은 시험 조건이 p50 순번을 표본이 없는 자리에 두던 것으로 보고 조건을 바꿨다(어긋난 실행 자체의 요청 기록은 없다). `arrival` 건은 원인을 확인하지 못했다. `timeaxis` 불일치 셋의 설명은 같은 문서의 「초별 값·표준편차(verify-timeaxis 조각 A)」에 있다: `failed-p50`은 시험 조건(실패한 요청의 지연이 두 무리)이라 조건을 바꿨고, `second-p99`·`busy-p99`는 초별 p99의 위쪽을 판정하지 않기로 한 근거다(부하기 쪽 멈춤이라는 추정은 직접 확인하지 못했다).

## 새 결과를 더할 때

1. `just verify-measurement --out /tmp/<폴더>` (전체 판). 종료 코드 0 = 모든 항목 일치.
2. `report.html`과 `raw.json`만 `docs/measurement/<날짜>-<환경>/`에 넣는다. `--dump-requests`의 요청 기록 CSV는 넣지 않는다(크다).
3. 넣기 전에 식별 값이 없는지 본다 — 이 저장소는 공개다: `grep -c -i '/Users\|/home\|127\.0\.0\.1\|192\.168' report.html raw.json`이 0이어야 한다.
4. 위 표에 한 줄을 더한다.

불일치가 난 결과도 지우지 않는다 — 원인(Handicap 결함인지 정의 차이인지)을 재현해 적은 뒤 함께 둔다.
