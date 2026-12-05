# transport send-실패 분류(taxonomy): 고정 14종 + `other_os_<n>` kind 와이어 계약(send-실패 13종 + 보내지 않음 `blank_var`) + counts-only 운반

- Status: accepted
- Date: 2026-08-01
- Slice: error-taxonomy E1 (머지 `2a154db0`), spec `docs/superpowers/specs/2026-08-01-error-taxonomy-design.md`

## Context and Problem Statement

부하 중 transport 실패는 리포트에서 status=0 한 버킷으로 뭉개져 "타임아웃·503 급증"의 정체(수신측 소켓 고갈? DNS? 테스터 자신의 포트 고갈?)를 말하지 못했다. 앵커 사고(2026-08-01 사용자): 수신측 소켓 부족이 원인이었는데 테스터엔 타임아웃·503만 보여 원인 파악이 과도하게 오래 걸렸다. 어디서 분류하고, 무엇을 운반하며, 에러 원문은 어떻게 다루나?

## Decision

- **분류 지점 단일화**: 엔진 executor의 send-Err arm 한 곳에서 `classify_send_error(&reqwest::Error)` → `ExecOutcome.error_kind`, runner의 유일 기록 지점에서 Aggregator 누적. 불변식: send-실패 1건 = 윈도 status "0" 1건 = error_kind 1건.
- **kind 고정 14종 + `other_os_<n>` 와이어 계약(snake_case verbatim)**: `connect_refused` `connection_reset` `connect_timeout` `timeout` `dns` `tls` `local_port_exhaustion` `other` `connection_aborted` `network_unreachable` `permission_denied` `too_many_open_files` `canceled` + `blank_var`(전송 실패 아님 — 아래 항목, blank-var-url-guard) + 값이 열린 `other_os_<n>`(`n` = 1..=99,999) — proto·DB·report JSON·UI Zod 전 레이어에서 동일 문자열.
- **분류 규칙 8단(best-effort)**: ① 에러 체인의 첫 *매핑되는* io::ErrorKind(AddrNotAvailable→port_exhaustion / ConnectionRefused / ConnectionReset|BrokenPipe / ConnectionAborted / HostUnreachable|NetworkUnreachable|NetworkDown→network_unreachable / PermissionDenied — 비매핑 kind는 fall-through로 계속 walk)와 운영체제 번호가 파일 핸들 고갈(unix 23·24, windows 10024)인 io 오류→too_many_open_files ② `is_timeout()`(±`is_connect()`로 connect_timeout 분리) ③ `"dns error"` 문자열(is_connect 한정) ④ `"connection closed before message completed"`(keep-alive 조기 종료 → connection_reset) ⑤ tls/certificate/handshake(소문자) ⑥ 체인의 첫 io 오류 중 `raw_os_error()`가 1..=99,999인 것 → `other_os_<n>` ⑦ `"operation was canceled"`·`"client error (Canceled)"` → canceled ⑧ `Other` 안전 폴백(오분류보다 미분류). 규칙 1·2·4는 실-reqwest 통합 테스트로 핀 고정.
- **`other_os_<n>`: 값이 열린 종류(error-kind-detail)**: 이름 없는 실패의 원인을 좁히도록 운영체제 오류 번호만 싣는다 — 번호는 주소·본문 같은 값이 아니라 길이·내용이 고정된 정수라 새 정보 누출이 없다. `ErrorKind::OtherOs(u32)`는 `ALL`에 없고 `as_str`가 번호마다 한 번 만든 글자를 전역 표에서 돌려준다(범위 밖은 `other`). io `UnexpectedEof`(tokio-rustls 핸드셰이크 종료가 `tls`로 간다)·`NotConnected`(hyper-util이 「주소 없음」에 쓴다 — 라벨이 거짓이 된다)에는 이름을 붙이지 않는다. 규칙 ⑥·⑦은 기존 규칙 ①–⑤ 뒤라 지금까지 분류되던 실패는 옮겨 가지 않는다(단 체인에 새 io 종류·파일 핸들 번호가 있으면 규칙 ①이 먼저 잡는다). 준비 구간 수신 필터는 `is_other_os_wire`(`other_os_` + 앞자리 0 없는 1–5자리)로 받는다.
- **counts-only 델타 운반**: `MetricFlush.error_kind_stats`(6드레인/5가드 + 워커 빈-배치 스킵 가드 신항) → proto `MetricBatch.error_kind_stats = 10` → `run_error_kind_metrics` UPSERT 가산(PK `run_id,step_id,kind` — delta형이라 멀티워커 fan-out 머지 무료, `delete_cascade` 7번째 테이블) → `build_report` run-level 롤업(count desc → kind asc) → `ReportJson.error_kinds`(**비면 키 생략**) → UI 분류표(비면 미렌더). transport 에러 0인 run은 전 레이어 byte-identical.
- **에러 원문 비운반**: 최상위 `reqwest::Error`의 `Display`/`Debug`는 URL(크레덴셜 포함 가능)을 렌더 — 분류·테스트 진단 출력에서 금지, 체인은 `e.source()`부터 각 링크의 개별 `to_string()`만. 원문 문자열은 어떤 신규 sink(DB/report/UI)에도 싣지 않는다.
- **9번째 종류 `blank_var`(blank-var-url-guard, ADR-0056)**: 비워진 값이 주소에 쓰여 *보내지 않은* 요청의 분류다 — 전송 실패가 아니고 status `0`에 들어가지 않으며(`record_not_sent`는 요청 수·에러 수·loop 건수만 올리고 히스토그램·status 분포는 건드리지 않음) 같은 락 안에서 `blank_var` 1건을 기록한다. 따라서 위 불변식은 "send-실패 1건 = 윈도 status `0` 1건 = error_kind 1건"이 아니라 **status `0` 건수 = `blank_var`를 뺀 분류 건수 합**이다. 리포트는 `ReportStep.not_sent`(0이면 생략)로 따로 보이고 `dominant_error_kind`는 `blank_var`를 무시하며 연결 지표(`requests_total`·`reuse_ratio`)는 보내지 않은 요청을 뺀다.
- **비율 분모 = 분류 합**(status=0 총합 아님): 구/신 워커 혼합 fan-out에서도 표가 자기일관(합 100%). E1 단독 run에선 두 값이 항등 — 단 `blank_var`가 생긴 뒤로는 `blank_var`를 뺀 분류 합만 status=0 총합과 항등이다(분모인 분류 합에는 `blank_var`도 든다).

## Considered Options

- rustls/hyper/socket2 직접 의존 다운캐스트 분류 — **기각**(신규 의존 0 원칙, 문자열 best-effort + Other 폴백으로 충분).
- 에러 원문 문자열 영속/표면화 — **기각**(크레덴셜 표면; kind만 운반).
- trace/test-run(에디터) 표면 동시 확장 — **E1 연기**(분류는 부하 경로 전용, `HttpTrace` 무변경).

## Consequences

- proto field 10 additive + 빈 벡터 스킵이라 신/구 워커·컨트롤러 혼합에 안전.
- E2(onset·원인 후보 인사이트)·E3(connect_timeout 노브)가 이 계약 위에 쌓인다. E1 연기 항목(특히 `e.without_url()` 2곳 fold — pre-existing 시크릿 표면)은 `docs/roadmap.md` §B27.
