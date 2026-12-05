# 전송 실패 「기타」 나누기 + 연결 제한 시간 기본값 — 설계

- 날짜: 2026-12-05
- 슬라이스: `error-kind-detail` (워크트리 `error-kind-detail`, 브랜치 `worktree-error-kind-detail`)
- 상태: 구현·리뷰·보안 리뷰·라이브 끝(2026-12-05, 코드 `9aff9955`..`403231db`). 판단·연기는 roadmap §B113. 안내 글 문구는 plan의 것에서 「HTTP 타임아웃보다 작아야 합니다」를 되살린 것으로 바뀌었다(§B113 (0)).
- 발단: roadmap §B112 (0) — 실제 계단 run 둘이 「전송 실패(연결 단계)」로 자동 정지했는데, 한 run의 전송 실패 3,000건 가운데 2,000건이 「기타」라 원인을 가르지 못했다. 또 연결 제한 시간이 없어 막힌 연결 시도가 약 20초 동안 슬롯을 쥐었고 「보내지 않음」이 먼저 쌓였다.
- 관련 결정: ADR-0050(전송 실패 분류 와이어 계약 — 이 슬라이스가 종류를 더한다), 영역 E3(`connect_timeout_seconds` 옵션).
- 구성: 두 묶음은 서로 기대지 않는다. **A(종류 더하기)** = 엔진·컨트롤러 필터·화면 라벨, **B(연결 제한 시간 기본값)** = 화면만. plan은 task 묶음과 라이브 검증을 따로 둔다.

## 사용자 스토리 (US)

사용자 승인(2026-12-05).

- **US1** (QA): 전송 실패가 「기타」로 뭉쳐 있을 때, 그 안이 무엇이었는지(예: 이미 맺은 연결이 끊김, 연결 중단)를 리포트에서 종류별 건수로 본다.
- **US2** (QA): 분류표에 없는 실패가 나와도, 리포트에 그 실패의 운영체제 오류 종류와 건수가 남아 다음에 원인을 좁힐 수 있다. 주소·본문 같은 값은 남기지 않는다.
- **US3** (QA): 대상이 연결 요청에 답하지 않을 때, 연결 시도가 기본 연결 제한 시간에 끝나 슬롯을 오래 쥐지 않고 「연결 수립 타임아웃」으로 일찍 드러난다.
- **US4** (QA): 기존 프리셋·스케줄·옛 run의 「다시 실행」은 이전과 같은 동작을 유지한다(연결 제한 시간이 없던 것은 없는 채로).

사용자 결정(다시 묻지 않는다): 새 run의 연결 제한 시간 기본값 = 10초 · 새 run에만 적용.

## 지금 동작 (확인한 것과 명령)

1. 분류는 `crates/engine/src/error_kind.rs` `classify_send_error` 한 곳. 규칙 1은 에러 체인의 io 오류 종류 넷(`AddrNotAvailable`·`ConnectionRefused`·`ConnectionReset`·`BrokenPipe`)만 잡고 나머지 io 종류는 지나친다(`_ => {}`, 59행). 어느 규칙에도 안 걸리면 `ErrorKind::Other`(117행).
2. 종류는 단위 변형 9개(`error_kinds!` 매크로, 8–43행 — 단위 변형만 받는다)이고 와이어 글자는 `as_str() -> &'static str`. 준비 구간 통계는 이 `&'static str`을 그대로 든다(`crates/engine/src/section.rs` 56·151·339행, `crates/engine/src/error.rs` 34행 `SetupFailed { kind: &'static str }`).
3. 종류 글자는 컨트롤러·리포트·화면을 문자열로 지난다 — 본 스텝 수신은 거르지 않고(`crates/controller/src/grpc/coordinator.rs` 2686–2699행), 준비 구간 수신만 `handicap_engine::is_section_failure_kind`로 거른다(2385행, 정의 `section.rs` 266행). 화면 스키마는 `kind: z.string()`(`ui/src/api/schemas.ts` 667행).
4. 종류 글자를 직접 적어 뜻을 주는 운영 코드: `crates/controller/src/insights.rs` 363–371행(`dominant_error_kind`의 인정 목록 넷 + `blank_var` 제외)·519행(포트 고갈 인사이트), `crates/controller/src/report.rs` 921행(`blank_var`), `ui/src/components/report/InsightPanel.tsx` 127–133행(종류별 안내), `ui/src/i18n/ko.ts` 라벨. 새 종류는 이 어디에도 없으므로 서버 `dominant_error_kind`는 지금의 `other`처럼 「지배 종류 없음」을 낸다.
   - 확인 명령: `grep -rnE '"(connect_refused|connection_reset|connect_timeout|timeout|dns|tls|local_port_exhaustion|other|blank_var)"' crates/controller/src crates/worker/src crates/verify/src crates/tui/src ui/src --include="*.rs" --include="*.ts" --include="*.tsx" | grep -v "__tests__\|/tests/"` — plan에서 다시 돌려 위 목록 밖의 운영 코드가 있는지 본다(테스트 모듈 줄은 눈으로 뺀다).
5. 화면에서 종류 라벨을 얻는 곳은 넷: `ErrorKindTable.tsx` 30행·`print/stepStatus.ts` 262행(`labels[kind] ?? kind`), `SetupSection.tsx` 20–21행·`print/setupTable.ts` 78행(`Object.hasOwn`).
6. Rust 표준 라이브러리가 Windows 소켓 오류에 붙이는 io 종류(고정된 툴체인 1.99.1의 `library/std/src/sys/io/error/windows.rs` 73–91행): `WSAEACCES → PermissionDenied`, `WSAECONNABORTED → ConnectionAborted`, `WSAENOTCONN → NotConnected`, `WSAETIMEDOUT → TimedOut`, `WSAEHOSTUNREACH → HostUnreachable`, `WSAENETDOWN → NetworkDown`, `WSAENETUNREACH → NetworkUnreachable`, `WSAEMFILE → TooManyOpenFiles`, `WSAESHUTDOWN → BrokenPipe`. 이 표에 없는 소켓 오류(예: `WSAENOBUFS` 10055)는 이름 없는 종류다. `TooManyOpenFiles`는 불안정 변형이라(`library/core/src/io/error.rs` 968–969행 `#[unstable]`) 이름으로 매치할 수 없다.
7. `reqwest::Error::is_timeout()`은 체인의 io `TimedOut`도 참으로 본다(reqwest 0.12 `src/error.rs` 116–138행). 그래서 운영체제가 연결 시도를 포기한 경우는 지금도 `connect_timeout`으로 분류된다.
8. 이미 `tls`로 분류되는 io `UnexpectedEof`가 있다 — tokio-rustls 0.26 `common/mod.rs` 175행 `io::Error::new(UnexpectedEof, "tls handshake eof")`. hyper-util 0.1.20은 시도할 주소가 없을 때 `io::Error::new(NotConnected, "Network unreachable")`를 만든다(`client/legacy/connect/http.rs` 788행). 그래서 이 두 io 종류에는 새 이름을 붙이지 않는다(§A1).
9. hyper의 취소는 `operation was canceled`(hyper 1.9 `error.rs` 502행), hyper-util의 취소는 `client error (Canceled)`(hyper-util `client/legacy/client.rs` `Display` — `write!(f, "client error ({:?})", self.kind)`)로 찍힌다. hyper-util의 취소에는 원인이 붙은 것(330행)과 없는 것(508행)이 있다. 앞선 분류 spec(`docs/superpowers/specs/2026-08-01-error-taxonomy-design.md` 71행, N5)은 원인 없는 취소가 `other`로 간다고 적었다.
10. 엔진은 `connect_timeout`이 `None`이면 reqwest에 연결 제한 시간을 설치하지 않는다(`crates/engine/src/executor.rs` 42–53행). 막힌 연결 시도는 요청 제한 시간(기본 30초)이나 운영체제 한계 가운데 먼저 오는 쪽까지 간다.
11. 화면 실행 창은 연결 제한 시간 칸을 「빈칸 = 미설정」으로 시작한다(`ui/src/components/run/RunDialog.tsx` 162–167행). 빈칸이면 요청에 키를 싣지 않는다(`ui/src/components/run/profileForm.ts` 304–306행). 서버는 `1..=600`과 「요청 제한 시간보다 작다」를 검사한다(`crates/controller/src/api/runs.rs` 520–532행).
12. 연결 제한 시간이 있는 run은 리포트에 「적용 타임아웃」 줄이 나온다(`ui/src/api/runPrefill.ts` 74–82행 `appliedTimeoutKnobs`의 `show: connect != null || …`, 렌더 `ReportView.tsx` 316행 부근), run 상세 설정 줄(`RunDetailPage.tsx` 443행), 비교 인쇄 조건 대조(`ui/src/print/compare/fairness.ts` 133·169행).

## 설계 A — 전송 실패 종류 더하기 (US1·US2)

### A1. 이름 붙는 종류 다섯

| 변형 | 와이어 글자 | 무엇으로 잡나 | 화면 라벨 |
|---|---|---|---|
| `ConnectionAborted` | `connection_aborted` | io 종류 `ConnectionAborted` | 연결 중단(abort) |
| `NetworkUnreachable` | `network_unreachable` | io 종류 `HostUnreachable`·`NetworkUnreachable`·`NetworkDown` | 네트워크 도달 불가 |
| `PermissionDenied` | `permission_denied` | io 종류 `PermissionDenied` | 연결 차단됨(권한) |
| `TooManyOpenFiles` | `too_many_open_files` | 운영체제 오류 번호 — unix 23·24(`ENFILE`·`EMFILE`), Windows 10024(`WSAEMFILE`) | 테스터 파일 핸들 부족 |
| `Canceled` | `canceled` | 체인 링크 글자 `operation was canceled` 또는 `client error (Canceled)` | 요청 취소됨(연결 닫힘) |

- 붙이지 않는 것: io `UnexpectedEof`(지금 `tls`로 가는 핸드셰이크 종료가 옮겨 간다 — 지금 동작 8)·io `NotConnected`(hyper-util이 「주소 없음」에 쓴다 — 라벨이 거짓이 된다). 둘은 지금처럼 뒤 규칙으로 흘러가고, 운영체제 번호가 있으면 A2로 남는다.
- Windows 10055(`WSAENOBUFS`) 같은 번호는 이름을 붙이지 않고 `other_os_10055`로 둔다 — 그 번호가 이 도구에서 실제로 무엇을 뜻하는지 확인한 적이 없다. 포트 고갈 인사이트(`insights.rs` 519행)는 `local_port_exhaustion`만 보는 그대로다.

### A2. 이름 없는 io 오류는 운영체제 오류 번호로

어느 규칙에도 안 걸렸을 때, 체인을 걸어 `raw_os_error()`가 `1..=99_999`인 첫 io 오류의 번호 `n`으로 `ErrorKind::OtherOs(n)`, 와이어 글자 `other_os_<n>`(예: `other_os_10055`). 없으면 지금처럼 `other`.

- 번호는 부하기 운영체제가 준 정수다. 주소·본문·서버가 보낸 바이트는 담기지 않는다(US2).
- 준비 구간 수신 필터가 값이 열린 글자를 받게 되므로, 신뢰할 수 없는 부하기는 준비 구간 행 하나에 종류 키를 최대 99,999개까지 넣을 수 있다(지금은 고정 16개). 본 스텝 수신은 지금도 거르지 않아 새 부류의 위험은 아니다 — 보안 리뷰에서 확인할 항목.
- 체인 걷기는 규칙 1과 같은 `source()` 걷기다. 운영체제 오류를 다른 io 오류가 감싼 꼴(`io::Error::other(os_err)`)은 std의 `source()` 위임 때문에 안쪽이 걸어지지 않아 `other`로 남는다(`crates/engine/CLAUDE.md` 「합성 io::Error 체인 테스트 함정」) — 테스트로 못박는다.
- 화면 라벨: `기타 (운영체제 오류 <n>)`. 번호 뜻풀이 표는 두지 않는다(범위 밖).

### A3. 규칙 순서

1. io 종류 스캔 — 지금 넷 + `ConnectionAborted`·`HostUnreachable`/`NetworkUnreachable`/`NetworkDown`·`PermissionDenied`, 그리고 같은 스캔에서 운영체제 번호가 A1의 파일 핸들 번호인 io 오류 → `too_many_open_files`. 「첫 매핑되는 io 오류」 원칙 그대로.
2. 타임아웃(그대로) → 3. DNS(그대로) → 4. 조기 종료(그대로) → 5. TLS(그대로)
6. 운영체제 번호(A2) → 7. 취소(A1 `canceled`) → 8. `other`

새 규칙 6·7은 지금 규칙 2–5 **뒤**에 둔다 — 지금 `timeout`·`dns`·`connection_reset`·`tls`로 분류되는 입력은 그대로다. 바뀌는 것은 ① 지금 `other`인 입력 ② 규칙 1에 새로 걸리는 io 종류가 체인에 있으면서 지금은 규칙 2–5에 걸리던 입력(예: 체인에 `ConnectionAborted`가 있는 타임아웃) — ②는 지금 넷과 같은 우선순위 원칙이다. 알려진 예: 이름 풀이(`getaddrinfo`)가 파일 핸들 부족으로 실패하면 체인에 운영체제 오류 24가 실려 지금은 규칙 3으로 `dns`, 뒤에는 규칙 1로 `too_many_open_files`(더 정확한 쪽으로 바뀌는 것 — 테스트로 못박는다).

**`canceled`가 실제로 나오는지 잰 결과**(2026-12-05, 맥, 임시 테스트 — 실제 reqwest 0.12 클라이언트로 로컬 리스너에 POST, `e.source()`부터 체인 글자를 셈):

- 서버가 연결을 받자마자 닫음(40회): `client error (Canceled) | operation was canceled | connection was not ready` 2회 — 지금 `other`, 이 설계로 `canceled`. `client error (Canceled) | operation was canceled | connection closed before message completed` 14회 — 지금도 뒤에도 규칙 4(`connection_reset`). 나머지 24회는 `client error (SendRequest) | connection closed before message completed`(규칙 4).
- 첫 응답 뒤 0–2.1ms에 서버가 유휴 연결을 닫음(정상 종료·RST 각 600회): `connection error | Connection reset by peer`(io `ConnectionReset`) 230·223회, `error writing a body to connection | Broken pipe` 13회, `connection closed before message completed` 8회 — 모두 지금 규칙으로 `connection_reset`. 취소는 안 나왔다.
- 유휴 연결에 쓰레기 바이트를 쓰고 닫음(600회): `client error (SendRequest) | invalid HTTP version parsed` 235회 — 지금도 뒤에도 `other`(서버가 HTTP가 아닌 것을 보낸 경우로, 이 슬라이스가 다루지 않는다).

따라서 `canceled`는 실제로 나오는 종류이고 글자는 `operation was canceled`로 걸린다. `client error (Canceled)`만 있고 원인이 없는 꼴은 이 측정에서 나오지 않았다 — 그 글자도 받되 합성 체인 테스트로만 증명한다. 통합 테스트는 「받자마자 닫는 리스너」를 `canceled`가 한 번 나올 때까지 되풀이하는 꼴이 되므로(40회 중 2회) 횟수 상한과 「안 나오면 실패」가 flaky하지 않은지 plan에서 실측으로 정하고, 불안정하면 통합 테스트 없이 합성 체인만 둔다.

### A4. 타입 모양 — `as_str`는 그대로

`ErrorKind`에 데이터 변형 `OtherOs(u32)`가 생긴다. `as_str() -> &'static str`은 **유지**한다 — `OtherOs`의 글자는 프로세스 전역 표(`Mutex<BTreeMap<u32, &'static str>>`)에 번호마다 한 번만 만들어 둔다(`Box::leak`). 번호는 `1..=99_999`로 묶여 있고 실제로는 한 run에 몇 개라 표 크기가 정해져 있다(최악 99,999개 — 글자·할당·맵 오버헤드를 합쳐 수 MB). 잠금이 오염돼도 분류가 멈추지 않게 오염된 잠금의 안쪽을 그대로 쓴다(`PoisonError::into_inner`).

- 그래서 준비 구간의 `&'static str` 타입들(지금 동작 2)과 워커의 proto 변환(`as_str().to_string()`)은 고치지 않는다.
- `error_kinds!` 매크로는 단위 변형 목록을 만드는 그대로 두고, `OtherOs`를 받도록 매크로 호출 형태를 고친다(단위 변형 목록 + 따로 적는 데이터 변형). 구체 모양은 plan에서.
- `ErrorKind::ALL`은 단위 변형만(주석: 「고정 종류 전부 — `OtherOs`는 값이 열려 있어 목록에 없다」).
- `ErrorKind`는 `Copy + Eq + Hash + Ord` 그대로(집계 맵 키 — `crates/engine/src/aggregator.rs` 283행). `as_str`는 실패 경로와 flush 드레인에서만 불린다 — 성공 요청 경로에 새 일 없음.
- 준비 구간 수신 필터 `is_section_failure_kind`는 `other_os_` + `1..=99_999`(앞자리 0 없음)도 받는다. 판정 함수 `is_other_os_wire`를 `error_kind.rs`에 두고 필터가 부른다.

### A5. 화면

종류 라벨을 한 함수 `errorKindLabel(kind)`(`ui/src/report/errorKindLabel.ts`)로 모은다: `Object.hasOwn(labels, kind)`면 그 라벨, `other_os_<n>` 꼴이면 `기타 (운영체제 오류 <n>)`, 아니면 글자 그대로. 지금 동작 5의 네 곳이 이 함수를 쓴다. 새 다섯 라벨은 `ko.report.errorKinds.labels`에.

인사이트는 그대로다 — 새 종류가 가장 많아도 서버 `dominant_error_kind`는 「지배 종류 없음」, 화면은 일반 안내(범위 밖 §).

### A6. 옛 판과 섞일 때

종류 글자는 문자열로 지난다. 새 부하기 + 옛 컨트롤러: 본 스텝 종류는 그대로 저장되고 화면은 글자를 그대로 보인다, 준비 구간은 옛 컨트롤러가 모르는 종류를 버린다(지금도 그렇다). 옛 부하기 + 새 컨트롤러: 옛 종류만 온다. proto·DB 스키마 변경 없음.

## 설계 B — 연결 제한 시간 기본값 (US3·US4)

### B1. 어디에 두나

서버·엔진은 그대로(키 없음 = 미설치). 기본값은 화면의 **실행 창과 스케줄 만들기 창이 새로 열릴 때** 싣는다. 그 밖에 run을 만드는 길은 저장된 프로필을 그대로 보내거나 화면을 거치지 않으므로 바뀌지 않는다(US4):

- 즉시 다시 실행 — `ui/src/pages/ScenarioRunsPage.tsx` 500–512행, `ui/src/pages/RunDetailPage.tsx` 227행(run의 프로필 그대로)
- 저장된 스케줄의 발사(서버가 저장된 프로필로)
- 측정 검증 도구 — `crates/verify/src/driver.rs` 676행
- API 직접 호출

plan에서 `grep -rn "createRun\|/api/runs\"" ui/src crates desktop/src-tauri/src`로 이 목록을 다시 확인한다.

### B2. 값

`min(10, 요청 제한 시간 − 1)`초. 요청 제한 시간 칸이 2 미만이거나 숫자가 아니면 기본값은 「없음」(키를 싣지 않는다 — 서버 규칙 「요청 제한 시간보다 작다」를 어길 수 없다).

### B3. 실행 창 동작

상태는 `사용자가 고른 값 | 따름`(응답 시간 기준의 `basisChoice ?? defaultBasis`와 같은 모양, `RunDialog.tsx` 230행).

- **새 run(프리필 없음)** = 「따름」. 칸에 계산된 기본값이 보이고 요청 제한 시간을 바꾸면 따라 바뀐다. 기본값이 「없음」이면 칸이 빈다.
- **프리필(다시 실행·프리셋 불러오기)** = 프로필의 값을 「고른 값」으로. 키가 없으면 「미설정을 고른 것」(빈칸, 키 없음).
- 사용자가 칸을 고치면 그때부터 「고른 값」이고 요청 제한 시간을 따라 바뀌지 않는다. 고른 값이 요청 제한 시간 이상이면 지금처럼 검증 오류를 보인다. 「따름」으로 돌아가는 조작은 두지 않는다(창을 다시 열면 된다).
- 칸을 비우면 「미설정」(키 없음). 칸 아래 안내 글(`ko.ts` 355–357행 「비워두면 미설정」 계열)을 「비워두면 미설정 — 요청 제한 시간이나 운영체제 한계까지 기다립니다. 새 run의 기본값은 10초입니다」 뜻으로 고친다(문구는 plan에서 확정).
- 간단 모드에서도 같은 값이 실린다(칸은 상세 모드에만 보인다).
- 「상세 설정 N개 적용됨」 셈과 상세 모드·고급 절 자동 펼침(`advancedPrefill`, `RunDialog.tsx` 209–224·249행) 판정은 **기본값과 다를 때만** 센다. 프리필된 「미설정」은 기본값과 다르므로 세고 펼친다 — 숨은 채 조용히 실리지 않게. 옛 프리셋·옛 run은 응답 시간 기준 때문에 이미 상세로 열린다.
- 새 스케줄 만들기(`ScheduleForm`, 151행)도 같은 규칙. 기존 스케줄 편집은 저장된 값.

### B4. 새 run에서 달라져 보이는 것 (의도)

새 run은 이제 `connect_timeout_seconds`를 싣는다. 그래서 전송 실패가 없어도:

- 리포트에 「적용 타임아웃」 줄이 나온다(지금 동작 12 — 지금까지는 값을 바꾼 run에만 나왔다).
- run 상세 설정 줄에 `connect_timeout = 10s`.
- 옛 run과 새 run을 비교하면 조건 대조에 「연결 제한 시간」이 다름으로 찍힌다.

### B5. HTTPS에서의 부작용 (결정 기록)

짧은 연결 제한 시간이 TLS 핸드셰이크 도중 끊으면 수립된 소켓이 버려져 부하기 쪽 `TIME_WAIT`가 쌓일 수 있다(`crates/engine/CLAUDE.md` 「짧은 `connect_timeout`을 TLS 핸드셰이크 중 멈추는 HTTPS 타겟에…」). 지금까지는 사용자가 값을 적은 run에만 해당했고 이제 새 run 전부에 해당한다. 10초는 그 함정이 말하는 「짧은」 값이 아니고 핸드셰이크가 10초 걸리는 대상은 이미 정체 상태라, 기본값은 10초로 두고 이 사실을 roadmap §B에 적는다. 칸을 비우면 예전 동작이다.

## 요구사항

- **R1** 규칙 1이 A1의 io 종류 셋(`ConnectionAborted`·도달 불가 셋·`PermissionDenied`)과 파일 핸들 번호를 표의 변형으로 분류한다. 지금 넷의 분류는 그대로다 — 단 「첫 매핑되는 io 오류」 원칙이라 체인에서 새로 매핑되는 io 오류가 더 앞에 있으면 그쪽이 이긴다(A3 ②).
- **R2** 규칙 순서는 A3. 지금 규칙 2–5에 걸리는 입력 가운데 체인에 R1의 io 종류·파일 핸들 번호가 없는 것은 분류가 그대로다(예: tokio-rustls의 `UnexpectedEof` 핸드셰이크 종료 → `tls`).
- **R3** 어느 규칙에도 안 걸리고 체인에 `raw_os_error()`가 `1..=99_999`인 io 오류가 있으면 `OtherOs(n)`, 와이어 `other_os_<n>`. 범위 밖 번호·감싸인 운영체제 오류는 `other`.
- **R4** 최상위 `reqwest::Error`의 `Display`/`Debug`는 여전히 쓰지 않는다(ADR-0050). 새 분류는 io 종류·운영체제 번호·체인 링크의 고정 글자만 본다.
- **R5** 불변식 「status `0` 건수 = `blank_var`를 뺀 분류 건수 합」은 그대로.
- **R6** 준비 구간 수신 필터가 새 다섯 글자와 `other_os_<n>`을 받고, `other_os_`·`other_os_0`·`other_os_012`·`other_os_100000`·`other_os_1x`는 버린다.
- **R7** 화면 네 곳이 `errorKindLabel` 하나를 쓴다. `other_os_10055` → 「기타 (운영체제 오류 10055)」, 모르는 글자·`__proto__` 같은 키는 글자 그대로.
- **R8** 새 run(프리필 없음)의 요청에 `connect_timeout_seconds: min(10, 요청 제한 시간 − 1)`이 실린다. 요청 제한 시간이 2 미만이면 키가 없다(1은 제출되고 키 없음, 0 이하는 지금처럼 제출이 막힌다).
- **R9** 프리필(다시 실행·프리셋·스케줄 편집)은 프로필의 값을 그대로 — 키가 없으면 요청에도 키가 없다.
- **R10** 칸을 고치면 그 값, 비우면 키 없음.
- **R11** 「상세 설정 적용됨」 셈·상세 모드·고급 절 펼침은 연결 제한 시간이 기본값과 다를 때만 센다.
- **R12** 전송 실패가 없는 run의 **메트릭·리포트 숫자**는 이전과 같다. 달라지는 것은 B4의 세 가지(의도)뿐이다.
- **R13** B1의 네 길은 요청 본문이 이전과 같다.

## 테스트

- 엔진 단위(`error_kind.rs`): A1의 io 종류마다 합성 체인 분류 · 파일 핸들 번호(플랫폼별 `cfg`) · `OtherOs` 범위 경계(0·1·99,999·100,000) · 감싸인 운영체제 오류 → `other` · 규칙 순서(tokio-rustls 꼴 `UnexpectedEof` + 글자 `tls handshake eof` → `tls`, 운영체제 번호 있는 io + TLS 글자 → `tls`, 타임아웃이 `OtherOs`보다 먼저, 취소 글자 + TLS 글자 → `tls`, 측정에서 나온 두 꼴 — `client error (Canceled)` › `operation was canceled` › `connection was not ready` → `canceled`, 같은 체인의 끝이 `connection closed before message completed` → `connection_reset`) · `as_str` 표가 같은 번호에 같은 포인터를 돌려주는지 · 와이어 글자 고정 목록에 다섯 줄 · `is_other_os_wire` 경계.
- 엔진 통합: A3 측정대로 받자마자 닫는 리스너로 `canceled`가 나올 때까지 되풀이 — 횟수 상한·안정성은 plan에서 실측으로 정하고, 불안정하면 두지 않는다(합성 체인으로 대신).
- 컨트롤러: `ingest_accepts_every_kind_the_engine_can_produce`에 `other_os_10055` 받기와 R6 거부 글자.
- 화면: `errorKindLabel` 단위(R7) · 실행 창 — 요청 본문 리터럴 층(`client.ts`)에서 새 run `connect_timeout_seconds: 10` · 요청 제한 시간 5 → 4 · 1 → 키 없음 · 프리필 키 없음 → 키 없음 · 칸 비우기 → 키 없음 · 셈(R11) · 스케줄 만들기 같은 규칙.
- 의도적으로 바뀌는 기존 테스트: `ui/src/components/run/__tests__/RunDialog.test.tsx` 94–133행의 `toEqual(DEFAULT_SIMPLE_PROFILE)`에 `connect_timeout_seconds: 10`이 든다. 같은 꼴의 `ScheduleForm` 정확 일치 테스트도. 실행 창을 띄우는 페이지 테스트(`ScenarioRunsPage`·`RunDetailPage` 등)도 요청 본문을 정확히 견주면 같이 바뀐다 — plan에서 `grep -rn "connect_timeout_seconds\|toEqual(\|toStrictEqual(" ui/src --include="*.test.ts" --include="*.test.tsx"`로 훑고 여러 줄 본문은 눈으로 확인한 뒤, 기본값을 넣은 채 `pnpm test` 전체를 돌려 실패 목록으로 확정한다.
- 되돌려 확인: 새 규칙·기본값 주입을 지우면 해당 단언이 RED인지 구현 중 실증.

## 라이브 검증

- A: `/live-verify`로 닫힌 포트·끊는 응답기를 써서 리포트 분류표가 예전처럼 나오는지(회귀), `just verify-measurement` 건수 일치. `OtherOs`·Windows 전용 종류는 맥에서 실제 소켓으로 만들 수 없다 — 합성 체인 테스트까지가 이 슬라이스의 증명이고, 실제 Windows run에서 무엇이 찍히는지는 사용자의 다음 측정에서 확인한다(§B 「사용자 확인 대기」).
- B: 화면에서 새 run을 만들어 run 상세에 `connect_timeout = 10s`, 리포트 「적용 타임아웃」 줄, 리포트 파싱까지. 「다시 실행」으로 연 옛 run은 칸이 비고 요청에 키가 없는지(네트워크 요청 본문으로). 비라우팅 주소로 10초에 「연결 수립 타임아웃」이 나오는지 — 네트워크에 따라 다른 종류가 나오면 그 사실을 기록한다.
- 실행 창이 뜨는 모든 진입 화면(새 run·다시 실행·프리셋·`?retry=`)과 스케줄 만들기·편집에서 본다.

## 범위 밖

- 새 종류별 인사이트·안내 문구, `too_many_open_files`를 부하기 쪽 한계로 다루는 유효성 판정(지금 `local_port_exhaustion`이 받는 대우) — roadmap §B에 후보로.
- 운영체제 오류 번호의 뜻풀이 표, Windows 10055 등에 이름 붙이기.
- 리포트의 엇갈린 안내(roadmap §B112 (0) ②) · 용량 경고(같은 곳 ④).
- test-run·운영 모니터의 연결 제한 시간(trace 클라이언트는 요청 제한 30초 고정).
- 서버 쪽 기본값(키 없는 요청에 서버가 10초를 넣는 것) — US4와 충돌.

## 문서

- ADR-0050에 종류 추가 단락(다섯 + `other_os_<n>`, 값이 열린 종류라는 점, 번호만 싣는 이유, 붙이지 않은 둘과 이유).
- `crates/engine/CLAUDE.md`: `error_kind_stats` 줄에 `OtherOs`·전역 글자 표 한 줄.
- roadmap §B에 판단·연기 기록(B5 포함), build-log 한 단락, 릴리즈 노트 줄 「새 run의 연결 제한 시간 기본 10초」.
