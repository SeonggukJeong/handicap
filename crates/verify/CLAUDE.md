# crates/verify — `handicap-verify` (측정 검증, 정답 서버 대조)

쓰는 법·허용 폭 근거 → `docs/dev/measurement-verification.md`. 판단·연기 → `docs/roadmap.md` §B108.

- **이 크레이트는 `handicap-*`·`hyper`·`hdrhistogram`에 기대지 않는다** — 정답 쪽이 Handicap과 같은 코드를 쓰면 같은 버그로 「일치」가 난다. `tests/deps_test.rs`와 `just verify-measurement-deps`(`cargo tree`)가 지킨다. 그래서 컨트롤러를 띄우는 짧은 판 테스트는 `crates/controller/tests/measurement_truth_test.rs`에 있다(여기 두면 `cargo tree`에 컨트롤러가 잡힌다). (measurement-truth)
- **허용 폭(`tolerance.rs`)과 시험 조건(`cases.rs`)은 실측으로만 바꾼다** — 건수가 어긋나거나 응답 시간이 허용 폭을 넘으면 숫자를 올려 덮지 말고 멈춰서 재현(`--dump-requests`)과 함께 사용자에게 보고. 다시 재는 법은 문서의 명령 + `scripts/measurement-tolerances.py`. (measurement-truth)
- **「판정한 항목이 모두 일치」 ≠ 「판정할 것을 다 판정했다」** — 리포트에 통계가 통째로 없으면 응답 시간 행이 하나도 안 생긴다. 빠진 입력은 건너뛰지 말고 「불일치」 행(값 없음 = NaN)으로 낸다. (measurement-truth 최종 리뷰)
- **값이 어디서 왔는지는 `Item`의 `reference`·`measured_by`에 싣는다** — 보고서는 그 칸으로 「기대값」·「Handicap 요청 수」·「해당 없음」을 그린다. 라벨 글자로 행을 찾지 말 것. (measurement-truth 최종 리뷰)
- **띄운 컨트롤러 확인은 `REST listening` 로그 줄에 기댄다** — 자식의 `RUST_LOG`를 `controller_rust_log`로 고정한다(부른 쪽이 `warn`이면 줄이 없어 멀쩡한 컨트롤러를 버렸다). 컨트롤러는 이 줄을 묶기 **전에** 찍으므로 줄 뒤에 살아 있는지를 두 번 본다. (measurement-truth 재검토)
- **보고서·`raw.json`에 호스트 이름·사용자 이름·IP·경로를 넣지 않는다**(리포가 공개이고 보고서는 남에게 건넨다) — 실패 사유 글도 `rest_error_text`를 거친다. 대상이 준 글을 터미널에 찍을 때는 `echo_text`. (measurement-truth 보안 리뷰)
- **붙기 방식은 남의 Handicap에 run을 만든다** — 루프백이 아닌 주소·풀 모드는 플래그 없이는 거부, 응답 본문은 `MAX_BODY`까지만, 리다이렉트는 따라가지 않는다(클라이언트는 `client_with_timeout` 한 곳에서만 만든다). (measurement-truth 보안 리뷰)
- **구조 시험의 리포트 값은 `step_id`로 찾고, 띠(아래–위 한계)는 넓히지 않는다** — 띠의 두 한계는 정답 서버 기록에서 센 값이라 실측 상수가 아니다. 값이 띠 밖이면 멈춰 보고한다. 리포트에 블록이 통째로 없으면 NaN, 블록은 있는데 그 열쇠의 줄이 없을 때만 0, 같은 열쇠의 줄이 둘이면 모두 더한다. 빈 줄의 합은 `fold(0.0, add)`로(`sum::<f64>()`은 -0.0을 내 `raw.json`에 찍힌다). (verify-structure)
- **지연이 다른 스텝을 섞는 시험은 run 전체 백분위의 순번이 무리 경계에 놓이지 않게 조건을 정한다** — `parallel`의 5ms 스텝이 요청의 절반이던 때, 네 스텝 건수가 같은 실행에서 p50 순번이 5ms 무리의 최댓값에 떨어져 5.7ms 어긋났다(11번에 1번). 판정하는 백분위(p50·p95·p99)마다 순번이 어느 무리 안인지 따진다. (verify-structure)
- **불일치가 나면 그 시험의 「깨어남 지연」부터 본다** — PC의 CPU가 밀리면 건수는 맞고 Handicap의 위쪽 백분위만 커진다(CPU를 태운 전체 판 483 / 506). `wake.rs`의 값은 판정에 쓰지 않고 싣기만 한다. 「바빴다」 기준(`busy_p999_us`)도 실측으로만 바꾸고, 실측 없는 운영체제는 None으로 둔다. (verify-pc-load)
- **짧은 판 `fanout_vu`에는 조용한 PC에서도 「PC가 바빴다」 표시가 찍힌다(10번에 3번, 깨어남 지연 p99.9 1,386–2,084µs)** — 원인은 확인 못 함(3초 시험·디버그 부하기 세 대). 판정은 그대로이고 기준(`busy_p999_us`)은 바꾸지 않았다. 이 시험의 표시만 보고 판을 버리지 말 것. (verify-structure B)
- **설정을 바꾸는 호출은 `with_setting` 한 곳, 띄우기 방식에서만** — 붙기 방식은 `precheck`가 먼저 「돌리지 않음」으로 돌린다. 새로 설정에 기대는 시험을 더하면 `Prep`에 갈래를 더하고 묶음의 맨 뒤에 둔다(되돌리지 못해도 다른 시험이 그 설정으로 돌지 않게). 위쪽을 판정하지 않는 시험을 더하면 `scripts/measurement-tolerances.py`의 `NO_UPPER_CASES`에도 넣는다. (verify-structure B)
- 보고서 모양의 기준은 목업 `docs/superpowers/mockups/2026-11-30-measurement-truth-report.html` 「합친 안」. 모양 확인은 `VERIFY_SAMPLE_OUT=<폴더> cargo test -p handicap-verify --test report_test -- --ignored`로 만든 표본을 인쇄 폭(718px)에서 넘침을 재서 한다. (measurement-truth)
