# 사용 중 발견한 문제 조각 2a — 부하기 시계 차이 재고 보여 주기 (usage-fixes 2a)

- 날짜: 2026-12-16 · 워크트리 `usage-fixes-2` · 유형: `correctness-bug`(진단) + `user-path`
- 상태: **2a 구현·리뷰·라이브 끝**(코드 `10d76515`..`94e45206`, roadmap §B136 — spec과 다르게 한 넷은 §B136 (0)) · **2b 구현·리뷰·라이브 끝**(코드 `ed47369f`..`f9b64f4f`, §B137, spec `2026-12-16-usage-fixes-2b-design.md`) · 2c 남음
- 출처: 사용자 사용 피드백(2026-12-15) 3번 「실행 중 RPS 그래프 오른쪽 끝이 떨어진다」. 방향은 사용자 결정(2026-12-15): 부하기 시계를 컨트롤러 시계에 맞추기 + 「모든 부하기가 보고를 마친 초」까지만 그리기, 엔진·proto 정식 절차.
- 이 세션의 사용자 결정(2026-12-16):
  - ① 시계 맞춤은 **저장되는 모든 초**에(실행 중 표시만이 아님 — A안).
  - ② 늦는 부하기는 **3초까지만 기다리고**, 넘으면 도착한 것만으로 옅게 그리고 「보고 늦음」 표시(가안 — 늦음은 특별한 예외로 본다: 사용자가 원하는 수준의 부하에서 부하기 PC에 무리가 없음을 확인함).
  - ③ 시계 차이는 **왕복을 여러 번 재서 보정**(2안 — 가장 빨리 돌아온 왕복을 쓰고 오차 상한을 남긴다).
  - ④ spec 리뷰(범위가 세 하위 시스템) 뒤 **셋으로 나눠 2a → 2b → 2c를 이어서 진행**, 중간에 운영 부하 테스트 일정이 잡히면 그 시점까지로 릴리즈를 만든다(운영 부하 테스트는 아무 때나 할 수 없다).
- **이 문서의 범위 = 2a**. 2b·2c는 아래 「후속 조각」에 결정·넘길 지적만 적는다(각자 spec을 따로 쓴다).
- 새 ADR: **ADR-0069**(부하기 시계 맞춤 + 보고 완료 경계) — 2a에서 쓰고 2b·2c가 고쳐 쓴다.
- 목업: `docs/superpowers/mockups/2026-12-16-clock-offset.html` **「안 A」가 시각 기준**(사용자 결정 2026-12-16 — 안 B는 비교용). 2a의 화면 변화는 리포트 「부하기 상태」 절에 **새로 생기는 부하기별 목록**(지금 그 절엔 부하기마다 한 줄을 그리는 곳이 없다 — R6). 2c의 옅은 구간·「보고 늦음」 목업은 2c에서.

## 사용자 스토리 (US)

- **US1**: QA·운영자가 여러 PC 부하기(풀 모드)로 run을 돌린 뒤 리포트 「부하기 상태」를 보면 — 성공하면 부하기마다 「시계 차이 +2.31초 (±3 ms)」처럼 그 PC 시계가 컨트롤러보다 얼마나 앞서거나 늦는지와 그 값의 오차 상한이 보이고, 잴 수 없었던 부하기(옛 버전)는 「모름」으로 보인다.
- **US2**: QA가 실행 중 그래프 오른쪽 끝 하강의 원인을 가리려 하면 — 성공하면 같은 자리에 보이는 **「부하기 사이 최대 차이」**(값을 잰 부하기들의 offset 최댓값 − 최솟값)로 「부하기끼리 시계가 어긋나 있었는가」를 run마다 확인할 수 있다. 하강을 만드는 것은 컨트롤러와의 차이가 아니라 **부하기 사이의 차이**다 — 실행 중 그래프는 창에 있는 가장 큰 초를 기준으로 자르므로(`liveSeries.ts:22`) 모든 부하기가 똑같이 +2초면 빠지는 몫이 없다. 판단 띠(최대 차이 기준): `≥ 500 ms` → 가능한 원인(1초 묶음 + 1초 잘라냄에서 반 초 넘는 엇갈림은 최근 초에서 한 부하기 몫을 빠뜨릴 수 있다) → 2b·2c로 고침, `< 100 ms` → 다른 원인을 찾아야 함, 그 사이 또는 **「모름」 부하기가 하나라도 있으면** → 판단 보류하고 사용자에게 수치를 보임(재지 못한 PC가 어긋난 것일 수 있다). 컨트롤러와의 차이(각 부하기 offset)는 리포트 시각 맞춤(2b — `started_at`·유지 구간·Jennifer 등 컨트롤러 시각과의 비교)의 몫이다.

### 재현 / 기대 / 실측 (2a가 하는 몫)

- 사용자가 본 하강은 아직 재현하지 못했다. 원인 추정(부하기 시계 차이 → 최근 1–2초에 일부 부하기 몫만 들어감 → 화면은 1초만 잘라냄)은 가설이다.
- **대조 실험(2a 라이브)**: 이 맥에서 풀 모드 부하기 3대(시계를 밀지 않음 — 모두 같은 시계)로 고정 VU run을 돌리며 실행 중 그래프의 마지막 점을 앞 10초 평균과 비교한다(1초 폴링마다 비율 기록, 60초). **수치(최소·중앙값·0.9 미만 폴링 수)는 결과와 상관없이 사용자에게 보인다.** 비율 0.9 미만 폴링이 **3번 이상**이면 하강으로 보고, 시계 차이만이 원인이 아니다 → 2b 착수 전에 사용자에게 보고하고 원인을 다시 본다. 안 나오면 가설과 맞는다(증명은 아님).
  - 이 대조가 가르는 것: 한 맥·네트워크 지연 없음이라 **flush 위상 엇갈림·로컬 전달 지연**만 배제한다. 회사처럼 LAN 너머 여러 PC의 네트워크 지연은 배제하지 못한다(그것은 현장 확인의 몫).
- **현장 확인**: 2a가 들어간 버전으로 운영 부하 테스트를 하면 「시계 차이」가 회사 PC들의 실제 어긋남을 보여 준다(사용자 일정에 따름 — 2b·2c를 막지 않는다, 결정 ④).

## 지금 동작 (코드로 확인)

- **Ping/Pong 내용은 아무도 안 본다.** `Ping { nonce }`·`Pong { nonce }`(proto `coordinator.proto` — 둘 다 필드 1만). 컨트롤러가 보내는 곳 둘: 풀 심장박동(`grpc/coordinator.rs:790`, 풀 항목 중 송신 통로가 있는 것 모두 — 유휴·바쁨 모두, 간격은 실행 시 설정 `pool_heartbeat_interval_seconds` 1–3600초, 기본 10초 `in_process.rs:45`)과 수락 Ping(`:2148`, 유휴 등록 직후 1번). 부하기가 답하는 곳 둘: 할당 뒤 늘 도는 수신 펌프(`worker-core/src/client.rs:138` `forward_inbound` — 데이터셋 읽기·run 중)와 할당 대기 루프(`:294`). 컨트롤러는 받은 Pong을 버린다(`coordinator.rs:2307` `Pong(_) => {}`).
- **run마다 띄우는 부하기(로컬 subprocess·K8s)는 Ping을 받지 않는다** — 심장박동은 풀 항목에만 간다. 이 부하기는 `Register{run_id}` 직후 같은 스트림 처리기에서 할당을 받는다(`coordinator.rs:2090`부터, `assignment_for` `:1229` — `RunAssignment` 조립은 `:1264`). 같은 Register 갈래 안에서 할당을 보낸 뒤 `set_status`와 바인딩마다 `stream_dataset`까지 끝내야 다음 수신을 읽는다(`:2235-2279`, 스트리밍 루프 `:2275`) — 그동안 도착한 Pong은 늦게 읽힌다.
- 컨트롤러의 Ping은 모두 `nonce: 0`이고 심장박동은 `try_send`로 보낸다(`:792` — 송신 통로는 bounded라 막히면 처리기가 멈춘다).
- 리포트 run이 끝나면 UI는 리포트를 **한 번만** 받는다(`staleTime: Infinity`, controller CLAUDE.md 「`/report` 폴링 금지」) — run을 끝내는 상태 기록(`record_phase`, RunStatus 갈래 `:2297-2304`) 뒤에 쓴 값은 그 화면에 보이지 않을 수 있다(UI의 한 번 받기가 쓰기보다 먼저 오면).
- **풀 부하기는 run마다 다시 연결·등록한다**(새 스트림, 수락 Ping부터 다시).
- **run 참여 부하기 행**: `run_workers`(migration 0033: `run_id, worker_id, reports_health, hostname, cpu_count, total_mem_bytes`, PK `(run_id, worker_id)`)는 할당 때 모든 부하기에 대해 `note_run_member`(`coordinator.rs:670` → `insert_run_worker`, INSERT OR IGNORE)로 만들어진다. 리포트 JSON의 「부하기 상태」(`worker_health.rs:152` `WorkerHealthWorker`, `:167` `WorkerHealthReport`)는 그 행들로 부하기마다 한 항목을 낸다. **화면은 부하기마다 한 줄을 그리지 않는다** — `ui/src/components/workerHealth/reportView.ts` `sectionView`의 네 상태: `none`(옛 run 또는 모든 부하기가 옛 버전 — 안내 문구만), `noSeconds`(문구만), `ok`(최댓값 요약 + 접힌 부하기 고르기 `SecondsCharts`), `overloaded`(과부하 구간마다 한 줄 `IntervalTable`) — `WorkerHealthSection.tsx:91-140`. UI 스키마 `WorkerHealthWorkerSchema`는 `.strict()`(`ui/src/api/schemas.ts:1018`).
- 지금은 부하기 시계와 컨트롤러 시계의 차이를 어디서도 재지 않는다.

## 요구사항 (2a)

- **R1 와이어(proto)** — `Ping`에 `int64 sent_ms = 2`(컨트롤러 벽시계 ms, Ping을 보내는 순간). `Pong`에 `int64 ping_sent_ms = 2`(받은 Ping의 `sent_ms` 그대로)·`int64 recv_ms = 3`(부하기가 그 Ping을 받은 순간의 부하기 벽시계 ms)·`int64 send_ms = 4`(Pong을 보내는 순간). 0 = 없음(옛 쪽). 컨트롤러의 Ping 두 곳(`:790`·`:2148`)과 R3의 새 Ping이 `sent_ms`를 채우고, 부하기의 Pong 두 곳(`client.rs:138`·`:294`)이 세 칸을 채운다. **Pong 시각은 늘 부하기 PC의 날 벽시계**(SystemTime)로 찍는다 — 2b가 run 시계를 들여와도 Pong은 바꾸지 않는다(바꾸면 차이가 0으로 읽혀 다음 측정을 망친다).
- **R2 계산** — 컨트롤러가 Pong을 받은 순간 `t3`(컨트롤러 벽시계 ms), `t0 = ping_sent_ms`, `t1 = recv_ms`, `t2 = send_ms`:
  - `rtt = (t3 − t0) − (t2 − t1)`, `offset = ((t1 − t0) + (t2 − t3)) / 2`(= 부하기 − 컨트롤러, ms, 0 쪽으로 버림), 오차 상한 `err = ceil(rtt / 2) + 1`(+1 = 네 시각을 ms로 버린 몫 — 서로 다른 시계라 1 ms까지 참값이 벗어날 수 있다).
  - **버림**: 세 칸 중 하나라도 0 · `rtt < 0` · `t2 < t1` · `rtt > 10,000` · `|offset| > 86,400,000`(하루 — 리포트 타당성 창과 같은 크기) · 산술 넘침. 모든 뺄셈·덧셈은 **checked**(넘치면 버림) — 와이어의 i64는 아무 값이나 올 수 있다.
  - 표본은 **스트림마다**(그 스트림 처리기의 지역 상태 — 공유 저장소 없음, 풀·runs 잠금과 무관) 최근 **8개**를 둔다. 「최선」 = rtt가 가장 작은 표본(같으면 나중 것).
- **R3 언제 재나** — **사슬** = 처리기가 Ping을 `nonce = 1..=5`로 하나씩 보내고, 그 nonce의 Pong을 받으면 다음 nonce를 보낸다(타이머 없음, 「5」는 보낸 Ping 수). 사슬 Ping은 `try_send`(심장박동과 같은 이유 — 막히면 그 Ping만 건너뛰고 사슬을 끝냄). 심장박동·수락 Ping은 `nonce = 0` 그대로 — `nonce = 0`의 Pong은 표본만 쌓고 사슬을 움직이지 않는다. 사슬은 **Pong 시각 칸이 0일 때(옛 부하기)만** 끊는다 — 다른 이유로 버린 표본(rtt 10초 초과 등)은 다음 nonce를 그대로 보낸다.
  - **사슬을 시작하는 때** = 처리기가 이 스트림의 run을 아는 순간: run마다 띄운 부하기는 할당을 보내고 **데이터셋 스트리밍까지 끝낸 뒤**(`:2275`의 `for ws in &streams` 루프 뒤 — 그 전에 보낸 Ping의 Pong은 스트리밍 시간만큼 늦게 읽혀 rtt가 부풀거나 버려진다), 풀 부하기는 그 스트림에서 run id를 처음 본 순간(첫 `WorkerHealth.run_id`·`MetricBatch.run_id`·`RunStatus.run_id` 가운데 먼저 온 것 — 처리기가 이미 보는 것; 부하기 상태를 보내는 부하기는 엔진 시작 전부터 초마다 `WorkerHealth`를 보내므로(`coordinator.rs:2308-2313`) 요청을 못 끝내는 부하기도 일찍 알려진다). 풀은 그 전에도 수락·심장박동 Ping으로 표본이 쌓인다.
  - **할당을 늦추지 않는다**(2a는 표시만 하므로 할당 전에 알 필요가 없다; 할당 전 측정은 2b 몫).
- **R4 저장** — `run_workers`에 `clock_offset_ms INTEGER`·`clock_error_ms INTEGER`(NULL = 모름) — migration **0034**(`/new-migration`, Rust-guarded ALTER 멱등).
  - **쓰는 값** = 처리기가 run을 안 순간, 표본 중 **최근 10분 안**의 최선을 쓰고(없으면 그때는 쓰지 않음), 그 뒤로 새 표본이 오면 **아직 쓴 값이 없거나, 쓴 값보다 rtt가 작을 때** 쓴다(쓴 값의 rtt는 처리기 메모리에 둔다 — 열에는 `err`만 있다). run마다 띄운 부하기는 run을 아는 순간(Register) 표본이 하나도 없으므로 첫 사슬 표본이 「아직 쓴 값 없음」 갈래로 써진다 — 단위 테스트로 지킨다. 저장값은 나빠지지 않는다(8개 고리에서 깨끗한 사슬 표본이 밀려나도 run 중 부하 걸린 표본으로 덮지 않음). 즉 열의 뜻 = 「그 run이 시작될 무렵부터 스트림이 닫힐 때까지 잰 것 중 가장 정확한 값」.
  - `UPDATE`만 한다(행은 `note_run_member`가 할당 때 만든다; 행이 없으면 아무 일도 안 함 — 새 행을 만들지 않는다).
  - **RunStatus 갈래에서는 `record_phase` 앞에서** 쓴다(마지막 안전망) — 지금 부하기는 늘 부하기 상태를 보내므로(`worker-core/src/client.rs:189` `reports_health: true`, 컨트롤러 `wants_health: true` `coordinator.rs:1306`, 상태 스레드는 엔진보다 먼저 시작해 1초 안에 첫 메시지) 보통은 `WorkerHealth`로 일찍 알려진다. 안전망이 필요한 경우 = run id를 실은 첫 메시지가 RunStatus인 스트림(첫 상태 메시지보다 짧은 run, 상태 스레드 시작 실패 — `worker/src/health/mod.rs:155-156`은 경고만 남기고 계속). 그 상태가 run을 끝내면 UI는 리포트를 다시 받지 않는다.
  - 이 순서는 **컨트롤러 수준 테스트**로 지킨다: Health·MetricBatch 없이 손으로 만든 스트림(`crates/controller/tests/pool_register_ping_test.rs` 방식 — 풀 유휴 Register → Pong들 → RunStatus)에서 run이 끝난 상태가 되기 전에 행이 써졌음을 단언하고, 순서를 뒤집어 RED → 원복 → GREEN.
  - 측정용으로 알게 된 run은 **별도 지역 변수**(예: `measured_run`)에 둔다 — 처리기의 기존 `run_id`(run마다 띄운 스트림만 Some, Health 걸러내기 `:2311`·끝난 뒤 `worker_disconnected` 갈래 `:2343-2349`에 쓰임)의 뜻은 바꾸지 않는다.
  - DB 쓰기는 `runs`/`pool` 잠금을 쥔 채 하지 않는다(`note_run_member`와 같은 규칙). 쓰기 실패는 `warn!`만(측정은 부가 정보 — run을 실패시키지 않는다).
- **R5 리포트 JSON** — `WorkerHealthWorker`에 `clock_offset_ms: Option<i64>`·`clock_error_ms: Option<i64>`, **값이 없어도 키는 `null`로 늘 낸다**(UI `.strict()` 스키마에 `.nullable()`로 같은 커밋에서 더하고, 엄격 fixture 전부 갱신).
- **R6 화면** — 리포트 「부하기 상태」 절에 **부하기별 「시계 차이」 목록을 새로 둔다**(부하기 이름 + 값 한 줄씩) + 값을 잰 부하기가 둘 이상이면 **「부하기 사이 최대 차이」**(최대 offset − 최소 offset, 오차 상한은 그 두 부하기의 `err` 합, 서식은 아래 값과 같되 부호 없음 — US2)를 보인다. 자리·덧말 변형·「빠짐」 덧말은 아래 「모양」. `±`는 화면에 보인 두 부하기 쌍의 오차다 — 오차가 더 큰 셋째 부하기가 실제 끝값일 수 있어 참 최대 차이는 `max(oᵢ − oⱼ + errᵢ + errⱼ)`까지 될 수 있다(LAN에서 오차 수 ms라 판단 띠를 바꾸지 않음) — ADR에만 적는다(화면 뜻 안내 글은 ±의 정의만). `sectionView`의 **네 상태 모두에서** 보인다 — 단 `none`의 `oldRun`(옛 run — 리포트에 부하기 목록 자체가 없음)은 제외. 모든 부하기가 옛 버전인 run(`none`·`oldWorker`)에서도 목록이 나와 모두 「모름」으로 보인다(US1). 부하기 이름은 기존 「부하기 상태」가 쓰는 이름 규칙 `workerLabel(index, hostname)`(`부하기 N · <hostname>`, `ui/src/components/workerHealth/format.ts:58-61`)을 그대로 쓴다 — 부하기 상태를 보낸 적 없는 부하기(옛 버전)는 호스트 이름이 없어(`run_workers.hostname`은 부하기 상태 메시지로만 채워짐) `부하기 N`만. `workers`가 빈 목록이면(`worker_health`는 있으나 참여 행 없음 — `noSeconds`로 떨어지는 경우) 목록을 그리지 않는다. 값: `|offset| ≥ 1000`이면 초(소수 둘째 자리, 부호 늘 표시 — `+2.31초`·`−1.05초`), 아니면 ms(`+4 ms`·`−12 ms`·`0 ms`), 뒤에 `(±3 ms)`(오차 상한은 늘 ms). 없으면 「모름」. 뜻 안내는 HelpTip이 아니라 펼친 안 맨 위의 **글 한 줄**(아래 「모양」). 인쇄 보고서·CSV/XLSX에는 넣지 않는다(비목표).
  - **모양 = 목업 안 A**(사용자 결정 2026-12-16): 절 맨 아래(「초마다 부하기 상태」 상자 뒤, 없으면 상태 내용 뒤)에 **기본 접힌** 상자 하나 — 기존 `DETAILS`·`SUMMARY`·`SUMMARY_SUB`(`ui/src/components/workerHealth/styles.ts`) 모양. 제목 「부하기 시계 차이」(`<summary>` 안에는 글만 — **HelpTip 등 버튼을 넣지 않는다**: `<summary>` 자체가 토글이라 안의 버튼은 중첩 상호작용이 되고 접근 이름이 섞인다, `ui/CLAUDE.md` U3 규칙과 같은 이유), 제목 줄 덧말(`SUMMARY_SUB`) = 「부하기 사이 최대 …」(값 있는 부하기 2대 이상) / 「부하기 1대 · <값>」(값 있는 부하기 1대) / 「모두 모름 — 옛 버전 부하기」(값 있는 부하기 0대), 어느 변형이든 「모름」이 섞이면(0대 변형 제외) 덧말 뒤에 「 · 잴 수 없는 부하기 N대는 빠짐」. 펼친 안은 `SecondsCharts`의 펼친 안과 같은 틀(`flex flex-col gap-2.5 px-3 pb-3`, `SecondsCharts.tsx:209`)이고, 맨 위에 뜻 안내 글 — 글자 모양은 `WorkerHealthSection.tsx:15`의 파일 지역 `NOTE`(`mt-2 text-[13px] text-slate-600`)에서 여백을 뺀 `NOTE_TEXT = "text-[13px] text-slate-600"`을 `styles.ts`로 옮겨 내보내고(기존 `NOTE`는 `mt-2 ${NOTE_TEXT}`로 같은 값 유지), 간격은 틀의 `gap`이 맡는다 — 「PC 시계가 컨트롤러 시계보다 앞선(+)·늦은(−) 정도입니다. 괄호는 잰 값의 최대 오차입니다. 부하기 사이 최대 차이는 가장 앞선 부하기와 가장 늦은 부하기의 차이이고, ±는 그 두 부하기의 오차를 더한 값입니다.」, 그 아래 2열 표(부하기 · 시계 차이), 이름 칸은 한 줄 말줄임 + `title` 전체(과부하 구간 표 `IntervalTable`의 `max-w-[220px] truncate`와 같은 방식), 값 칸 줄바꿈 없음, 「모름」 줄은 「모름 — 옛 버전 부하기」 회색.
  - **0.5초 안내**(사용자 결정 2026-12-16): 부하기 사이 최대 차이가 **500 ms 이상**이면 제목 줄 덧말을 주황으로 — `SUMMARY_SUB`에 색 클래스를 덧붙이지 말고(이미 `text-slate-500`이라 두 글자색이 겹치고, Tailwind는 class 속성 순서가 아니라 빌드된 CSS의 규칙 순서로 이긴다) 별도 상수 `SUMMARY_SUB_WARN = "ml-1.5 font-normal text-amber-700"`(amber-700 = 흰 바탕 대비 약 5:1, AA; amber-600 금지) — 펼친 안 뜻 안내 글 아래·표 위에 주황 안내 한 줄 「부하기끼리 시계가 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다.」 — US2의 `≥ 500 ms` 띠와 같은 기준(최대 차이 값 자체로 판단, ±는 판단에 넣지 않음). 500 ms 미만이면 덧말 회색·안내 없음.
- **R7 시험용 시계 밀기** — 환경 변수 `HANDICAP_DEBUG_CLOCK_SKEW_MS`(i64 ms, 없거나 못 읽으면 0): **2a에서는 Pong의 `recv_ms`·`send_ms`만** 그만큼 민다(라이브에서 「+2.00초」를 만들기 위함). 0이면 지금과 같은 동작. 2b가 엔진 기록 시계까지 넓힌다.
  - 시각 찍기는 순수 함수(`pong_stamp(now_ms, skew_ms)` 같은)로, 환경 변수 읽기는 `worker-core`의 한 가장자리에서 프로세스당 한 번 — 단위 테스트는 순수 함수를, 통합 테스트는 부하기 바이너리를 `Command::env`로 띄워 본다(edition 2024에서 `std::env::set_var`는 `unsafe`, 테스트 프로세스 안에서 값을 바꾸지 않는다).
  - 값이 0이 아니면 **한 번 `warn!`** 로그(「시험용 시계 밀기 N ms가 켜져 있음 — 시계 차이 값이 실제와 다름」) — 현장 PC에 남은 변수가 리포트 값을 조용히 틀리게 하지 않게.
  - CLI 옵션이 아닌 이유(내 판단): `WorkerArgs`는 `Default`가 없고 전체 리터럴로 쓰인다 — 데스크톱 `desktop/src-tauri/src/role.rs:504`(커밋 게이트 밖 별도 workspace라 깨지면 릴리즈 CI에서야 드러남)와 테스트 리터럴들(`crates/controller/tests/in_process_pool_rejoin_test.rs:67`·`pool_control_across_runs_test.rs:59`·`crates/worker/src/lib.rs` 안). 환경 변수는 이 리터럴을 건드리지 않고, 도움말·데스크톱 화면에 나오지 않으며, 부하기 바이너리와 컨트롤러 멀티콜(`controller worker …`) 모두에 같이 듣는다. 읽기 전용 프로세스 설정이라 「run 상태를 전역에 두지 않는다」(2b)와 부딪히지 않는다.

## 호환

- 옛 부하기 + 새 컨트롤러: Pong 시각 칸 0 → 표본 버림 → 「모름」. 사슬은 첫 Pong에서 끊긴다(Ping 하나 더 보내지 않음).
- 새 부하기 + 옛 컨트롤러: Ping `sent_ms` 0 → Pong `ping_sent_ms` 0(부하기는 그래도 `recv_ms`·`send_ms`를 채움 — 옛 컨트롤러는 모르는 칸을 무시).
- 옛 run: 열이 NULL → 「모름」. 숫자·그래프는 그대로.

## 비목표 (2a)

- 기록하는 초를 바꾸는 것(2b) · 보고 완료 경계·3초 기다림·화면 옅은 구간(2c).
- 오차 상한이 클 때 값을 「믿을 수 없음」으로 바꾸는 기준 — 2a는 오차를 그대로 보인다(2b가 보정에 쓸 때 기준을 정한다).
- 인쇄 보고서·CSV/XLSX·비교 화면의 시계 차이 · 터미널 모니터(TUI — 리포트 「부하기 상태」 없음).

## 검증 (2a)

- **단위(컨트롤러)**: R2 — 대칭 지연(정확), 비대칭 지연(참값이 `offset ± err` 안 — 참값을 ms 아래 자리까지 둔 입력 포함), `rtt < 0`·`t2 < t1`·0 칸·`rtt > 10,000`·`|offset| > 하루`·i64 극단값(넘침) 버림, 최소 rtt 선택(같으면 나중), 8개 초과 시 오래된 것부터 버림. R4 쓰기 판단 — 아직 쓴 값 없음 → 씀(첫 쓰기), 더 작은 rtt → 씀, 같거나 큰 rtt → 안 씀, run을 안 순간 10분 넘은 표본만 → 안 씀. R6 서식 함수 — `+2.31초`·`−1.05초`·`+999 ms`·`+1.00초`(경계 1000)·`0 ms`·「모름」, 최대 차이 함수.
- **통합(컨트롤러 + 부하기)**: run마다 띄운 부하기(데이터셋 바인딩 있는 run 포함)·풀 부하기 각각 run 뒤 `run_workers`에 두 열이 채워짐(로컬이라 `|offset| ≤ err`), 옛 Pong(시각 0) 흉내 → NULL·사슬 정지, `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000` 부하기 → `offset`이 `2000 ± err`, 요청을 하나도 못 끝내는 풀 부하기(몫 0)도 `WorkerHealth`로 run을 알아 값이 쓰임, Health·MetricBatch 없는 손 스트림에서 RunStatus 갈래 순서(R4 — 컨트롤러 수준), 사슬 Pong과 심장박동 Pong(`nonce 0`)이 섞여도 사슬 Ping이 5개를 넘지 않음.
- **RTL**: 「시계 차이」 목록 — 기본 접힘은 `details.open === false`로 단언(jsdom에선 닫힌 `<details>` 안 글도 DOM에 있어 글 존재로는 못 가린다)·덧말 세 모양(최대 차이·1대·모두 모름)과 「빠짐」 덧말(최대 차이 변형·1대 변형 모두), 499 ms → `SUMMARY_SUB`·안내 없음 / 500 ms → `SUMMARY_SUB_WARN`·안내 있음(경계 — 클래스로 단언), `<summary>` 안에 버튼 없음, 값 세 모양(초·ms·모름), 네 상태(`none`·`oldWorker`, `noSeconds`, `ok`, `overloaded`)에서 모두 보이고 `oldRun`·빈 `workers`에서는 없음, 「부하기 사이 최대 차이」(값 있는 부하기 2대 이상일 때만, 최대−최소·오차 합, 「모름」 부하기는 셈에서 빠짐), strict 스키마가 새 키를 받음.
- **되돌려 확인**: R2 버림 조건·최소 rtt 선택·R4 「저장값보다 나을 때만 쓴다」·RunStatus 갈래 순서 테스트는 고의 회귀 → RED → 원복 → GREEN.
- **데스크톱 빌드**: 환경 변수 방식이라 `WorkerArgs`는 그대로지만, `worker-core`를 바꾸므로 task 수용 기준에 데스크톱 `cargo build`(별도 workspace, 게이트 밖)를 한 번 넣는다.
- **라이브(필수 — 와이어·run 경로)**: 풀 모드 컨트롤러 + 부하기 3대(1대 `HANDICAP_DEBUG_CLOCK_SKEW_MS=2000`, 다른 run에서 `-2000`), 그리고 로컬 subprocess 모드 run 1개.
  - US1: 리포트 「부하기 상태」에 밀린 부하기 `+2.00초 (±N ms)`(실측 offset이 `2000 ± err` 안), 나머지 둘 `±err` 안의 ms 값; subprocess run도 값이 채워짐.
  - US2·대조 실험: 위 「재현 / 기대 / 실측」의 시계를 밀지 않은 3대 run — 실행 중 그래프 마지막 점 / 앞 10초 평균 비율을 60초 동안 폴링마다 기록하고 최소·중앙값을 남긴다.
  - 극단값: 옛 부하기 흉내(가능하면 master 부하기 바이너리를 풀에 붙여) → 「모름」; 부하기 9대 × 끊을 데 없는 255자 호스트 이름(저장 상한 `HOSTNAME_MAX_CHARS = 255`, `crates/controller/src/grpc/coordinator/worker_health.rs:20`) · 360px 폭에서 「시계 차이」 목록 넘침 0(rect 실측) — 네 상태 각각에서 **접힘·펼침 둘 다**(가장 긴 덧말은 실제 run으로 만들 수 없어 `run_workers`를 직접 고쳐 만든다 — 최대 차이 변형 「부하기 사이 최대 172800.00초 (±10002 ms) · 잴 수 없는 부하기 7대는 빠짐」(9대 중 2대 ±86,400,000·err 5001, 7대 모름), 1대 변형 「부하기 1대 · +86400.00초 (±5001 ms) · 잴 수 없는 부하기 8대는 빠짐」 — 접힌 줄, 말줄임·`title`은 펼친 표)(진입 화면은 리포트 화면 하나 — `ReportView`는 `RunDetailPage`에서만 마운트).

## 후속 조각 (각자 spec을 따로 쓴다 — 결정과 넘길 지적)

### 2b. 맞춘 시계로 기록 (사용자 결정 ① A안)

- **자체 spec**: `docs/superpowers/specs/2026-12-16-usage-fixes-2b-design.md`(2026-12-16) — 아래는 2a 때 적은 넘길 지적(원문 보존).

- 엔진에 run 시계: 할당을 받은 순간 `base_ms = 벽시계 − clock_offset_ms`, 이후 `base_ms + 단조 경과`(run 중 PC 시계 변경에 초가 뛰지 않음). 오프셋 없으면 지금 벽시계 그대로(바이트 동일).
- 쓰는 곳 전부: 창 기록(`aggregator.rs:328`·`:343`·`current_second` `:591`), 세 플러셔(`runner.rs:235`·`:1408`·`:2102`), `started_at_ms`(`:192`·`:2030`), 활성 VU 표본(`:1566`), 도착률 계수(`open_loop_counters.rs:58`), `end_scheduler`(`runner.rs:2355`), 준비 구간(`section.rs:408`), 부하기 상태(`worker/src/health/mod.rs:216`·`:230`·`:243`·`:252`). 요청 내용의 시각(`genvars.rs`·`reqgen.rs:131`)은 그대로.
- 와이어: `RunAssignment`에 `optional int64 clock_offset_ms = 12`. **할당 전에 오프셋이 있어야 한다** — run마다 띄운 부하기는 할당 전 왕복(처리기 안 중첩 읽기 루프; 닫힘·중단·Disconnect는 기존 `worker_disconnected` 경로로, 시간 초과만 「모름」, 전체 상한이 개별 상한을 이김), 풀은 할당 때 표본이 있어야 하는데 2a의 표본은 스트림 처리기 지역 상태라 `assign_pool_workers`(`spawn_run` 쪽 task)가 읽을 수 없다 → 공유 상태(아마 `PoolEntry`)로 내놓아야 하고, 그러면 1회차 지적 13이 돌아온다: 표본의 수명·키(등록 세대 — `awaiting_reregister` 재등록에서는 유지, 새 프로세스면 버림; 고정 `--worker-id`가 다른 PC로 옮겨 온 경우), 나이 상한(10분 또는 심장박동 간격×2 중 큰 것 — 심장박동이 600초를 넘게 설정될 수 있음). 풀·runs 잠금 동시 보유 금지 — 표본을 `assignment_for` 전에 읽기. **열의 뜻도 바뀐다**: 2a의 `run_workers.clock_offset_ms` = 「run 무렵부터 잰 최선」, 2b 뒤엔 「할당에 실어 보정에 쓴 값」이 되어야 하므로 2b spec이 열의 뜻(또는 새 열)을 정한다.
- 넘길 리뷰 지적(2a spec 리뷰 1회차): 전역 상태 금지 → 시계 전달 수단을 먼저 정함(`RunPlan` 필드 + `Default`/생성자로 78개 리터럴 변경 회피) · 시험용 시계 밀기를 엔진 기록 시계까지 넓히는 것을 첫 task로(고치기 전 하강 재현 — 단 대조 실험 결과와 함께 읽는다) · 오차 상한이 클 때(예: 500 ms 넘음) 보정에 쓸지 기준 — 2a의 US2처럼 **부하기 사이 차이 + 두 오차**로 따질 것(실행 중 하강은 부하기 사이 차이에서, 리포트 시각 맞춤은 컨트롤러와의 차이에서 온다) · `/perf-ab`(요청마다 시계 읽음) · ADR에 영향받는 소비자 열거: `ui/src/api/runStall.ts:42`(최대 초 vs 브라우저 시각), Jennifer 표본(컨트롤러 시계, `jennifer/collector.rs`), 부하기 상태 타당성(`worker_health.rs`), 계단 감시(`stair_monitor.rs`), 유지 구간 창(ADR-0061), 타당성 창(`plausible_second` ±1일·`plausible_start` −30일..+1일 — `windows`에는 적용 안 됨).

### 2c. 보고 완료 경계 + 3초 기다림 (사용자 결정 ②)

- **자체 spec**: `docs/superpowers/specs/2026-12-17-usage-fixes-2c-design.md`(2026-12-17 — 신호는 `MetricBatch` 칸이 아니라 따로 된 메시지로 바뀜) — 아래는 2a 때 적은 넘길 지적(원문 보존).

- `MetricBatch.reported_through_second`(16) + `Register.reports_through`(10 — 9는 2b의 `applies_clock_offset`). 컨트롤러가 run 중 부하기마다 신호 최고 초·끝남을 들고 `GET /api/runs/{id}/metrics`에 `live_edge { complete_through, shown_through, late_workers }`; 화면은 진하게/옅게/숨김 + 「부하기 N대 보고 늦음」, 없으면 지금처럼 1초 잘라냄. 상수 `LATE_WAIT_S = 3`(사용자 결정).
- 넘길 리뷰 지적(2a spec 리뷰 1회차): 빈 flush는 **엔진이 먼저 버린다** — `MetricFlush` 새 칸(`runner.rs:124`, 리터럴 6곳 + `worker/src/lib.rs:1083`)과 엔진 송신 가드 5곳(`runner.rs:261-269`·`:421-429`·`:1436` 외 open-loop·곡선 끝)·워커 가드(`lib.rs:967`) 모두 · 신호만 든 배치가 시작 감시 G1a(`coordinator.rs:2605` 첫 배치에 `first_load` 취소)를 무력화 → 신호만 든 배치는 취소하지 않거나 할당 깃발(`wants_reported_through`)로 보낼지 결정 · `/metrics`는 **`live_edge`를 먼저 찍고 행을 읽는다**(사이에 쓰인 행이 진하게 그려지는 것 방지)와 행 쓰기 실패 시 신호를 올릴지 · 늦음 판정의 시작은 할당 시각이 아니라 엔진 시작(데이터셋 읽기 5초 넘으면 거짓 「늦음」) · `complete_through`/`shown_through` null 조합의 화면 규칙과 「늦은 부하기 0인데 옅은 구간」 금지 · `NORMAL_LAG_S` 근거(0.5초 flush + 전송 + `now_s − 1`, 폴링 무관) · US 성공 조건은 실측 수치·허용 폭으로(끝 지연 N초, 마지막 점이 10초 평균의 ±X%).

## 사실 주장 원장 (디스패치 전 재실행)

- Ping/Pong 필드: `grep -n "message Ping\|message Pong" -A3 crates/proto/proto/coordinator.proto`.
- 컨트롤러 Ping 두 곳: `grep -n "ServerPayload::Ping(pb::Ping" crates/controller/src/grpc/coordinator.rs`(테스트 제외 `:790`·`:2148`).
- 부하기 Pong 두 곳: `grep -n "WorkerPayload::Pong(Pong" crates/worker-core/src/client.rs`.
- Pong 버림: `grep -n "Pong(_)" crates/controller/src/grpc/coordinator.rs`.
- 심장박동 기본 10초: `grep -n "pool_heartbeat_interval_seconds: 10" crates/controller/src/in_process.rs`.
- run 참여 행: `grep -n "fn note_run_member" -A12 crates/controller/src/grpc/coordinator.rs`, 0033 열: `cat crates/controller/src/store/migrations/0033_run_worker_health.sql`.
- 마지막 migration 0033·마지막 ADR 0068: `ls crates/controller/src/store/migrations | tail -1`, `ls docs/adr | tail -2`.
- strict 스키마: `sed -n '1018,1032p' ui/src/api/schemas.ts`.
- TUI에 「부하기 상태」 없음: `grep -rln "worker_health\|run_workers\|/report" crates/tui/src` → 0건(2026-12-16 실행. `clock`은 `view/monitor.rs:591` 시각 표시 함수에 걸려 쓰지 않는다).
