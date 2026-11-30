# 측정 검증 결과 보관

`handicap-verify`(정답 서버 대조)를 돌려 얻은 결과 보고서와 원자료를 날짜·환경별 폴더로 둔다. 쓰는 법과 허용 폭의 근거는 [`docs/dev/measurement-verification.md`](../dev/measurement-verification.md).

`report.html`은 한 파일로 닫혀 있다(외부 자원 없음) — 내려받아 브라우저로 열거나 인쇄한다. `raw.json`은 같은 결과의 원자료다(항목마다 정답 서버 값·Handicap 값·한계·판정).

| 폴더 | 언제 | 환경 | 묶음 | 결과 | 코드 |
|---|---|---|---|---|---|
| [`2026-11-30-macos/`](2026-11-30-macos/) | 2026-11-30 07:10 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 8개, 216초) | 138 / 138 항목 일치, 실행 실패 0건 | `3016c71c` (v0.18.0 뒤, 릴리즈 전) |
| [`2026-11-30-macos-body/`](2026-11-30-macos-body/) | 2026-11-30 14:17 UTC | macOS, Apple Silicon, 논리 코어 12, 릴리즈 빌드 | 전체 판(시험 8개, 216초), 두 기준(본문까지·헤더까지) | 238 / 238 항목 일치, 실행 실패 0건 | 브랜치 `worktree-body-timing`의 본문까지 행 커밋(`f636600c` 다음) |

## 새 결과를 더할 때

1. `just verify-measurement --out /tmp/<폴더>` (전체 판). 종료 코드 0 = 모든 항목 일치.
2. `report.html`과 `raw.json`만 `docs/measurement/<날짜>-<환경>/`에 넣는다. `--dump-requests`의 요청 기록 CSV는 넣지 않는다(크다).
3. 넣기 전에 식별 값이 없는지 본다 — 이 저장소는 공개다: `grep -c -i '/Users\|/home\|127\.0\.0\.1\|192\.168' report.html raw.json`이 0이어야 한다.
4. 위 표에 한 줄을 더한다.

불일치가 난 결과도 지우지 않는다 — 원인(Handicap 결함인지 정의 차이인지)을 재현해 적은 뒤 함께 둔다.
