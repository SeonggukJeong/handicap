# jennifer-metrics — run 도는 동안 Jennifer 지표를 모아 리포트에 남기기 (roadmap §A19)

- 유형: `user-path`
- 날짜: 2026-11-28
- 상태: **조각 A(§5·§6, R1–R28) 구현 끝**(2026-11-28, 코드 `f242cdcd`..`6cae0972`, ADR-0066 — 구현 중 정한 것·spec과 달라진 것은 roadmap §B105: 「전체 도메인」 64개 상한(R22), 버튼 문구 「수정」·「수집 설정 제거」(R11·R12), 502 문구). **조각 B1(§7·§8 R29–R52·R57) 구현 끝**(2026-11-28, 코드 `2b9e6eb3`..`9082f639` — 구현 중 정한 것·spec에 없던 것은 roadmap §B106: 「값 없음」 문구, 응답 시간 값 이름표 「가중 평균」, 혼자 남은 점·좁은 단 이름표, 최고값·세로축은 그려진 범위 안만). 조각 B2(R53–R56)는 아직.
- 출처: roadmap §A19. US 다섯은 사용자 승인(2026-11-28, 「승인」). 접근(컨트롤러가 수집)도 사용자 승인(2026-11-28, 「컨트롤러 결정 잘 했어 방화벽 때매 컨트롤러 pc만 접속 가능해」).
- 시각 기준: 리포트 절 = `docs/superpowers/mockups/2026-11-28-jennifer-report.html`(사용자 동의, 조각 B 전에 §9대로 고친다). 설정 칸·실행 창 칸 = `docs/superpowers/mockups/2026-11-28-jennifer-settings-run.html`(① 안 A · ② 안 C, 사용자 선택 2026-11-28).
- 바뀌는 층: 컨트롤러(새 모듈·새 표 셋·REST), UI(설정 화면·실행 창·예약 폼·리포트). **엔진·워커·proto는 바뀌지 않는다.**
- 공개 리포: 샘플·픽스처에는 가짜 도메인 이름·pod 이름·주소·토큰만 쓴다.

## 사용자 스토리 (US)

- **US1**: QA가 부하 시험 결과를 나중에 다시 보거나 남에게 보여 줄 때, 서버 쪽 지표를 손으로 찍어 두지 않고도 확인하려 한다 — 성공하면 끝난 run의 리포트에서 도메인별 TPS·CPU·메모리·힙·응답 시간·동시 사용자 그래프를 handicap 그래프와 같은 시간축으로 본다.
- **US2**: QA가 실행 창에서 이번 시험에 볼 도메인을 정하려 한다 — 성공하면 Jennifer에서 불러온 도메인 목록에서 「수집 안 함 / 전체 / 선택」을 고르고, 그 선택이 프리셋·예약 실행에 따라가며 다음 실행 때 채워져 나오는 것을 본다.
- **US3**: QA가 도메인 안에서 어느 pod가 유독 튀는지, pod가 죽고 새로 떴는지 알려 한다 — 성공하면 도메인 그래프에서 pod 평균선과 최소~최대 띠, 튀는 pod 3개의 선을 보고, 접힌 pod 표에서 다른 pod를 눌러 그 선을 더하며, 바뀐 pod는 선이 끊기고 표 비고에 적힌 것을 본다.
- **US4**: QA가 메모리·CPU가 requests·limits에 얼마나 가까운지 판단하려 한다 — 성공하면 도메인마다 적어 둔 requests·limits가 그래프에 기준선으로 그려지고 「손으로 적은 값」이라고 표시된 것을 보며, 노드 코어 수를 적었으면 CPU가 밀리코어로 보인다.
- **US5**: 운영자가 리포트의 Jennifer 값이 handicap 값과 시각이 얼마나 어긋나는지 알려 한다 — 성공하면 리포트에서 수집 주기, 요청이 걸린 시간, 건너뛴 횟수, 부하가 오르는 순간의 지연 추정을 본다.

## 1. 왜

- 2026-11-27에 사내 Jennifer의 성능 기록이 지워져 있었다. 예전 시험의 총 TPS를 두고 기억이 갈렸다(3000 대 7000).
- 계단 시험 때 손으로 스크린샷을 찍어 자원 기록을 남기는 것이 불편하고 시각이 대략적이다.
- 결과를 남에게 보여 주기 쉬워야 한다.

## 2. 목표·비목표

**목표**

- run이 도는 동안 컨트롤러가 Jennifer를 주기적으로 불러 pod별 값을 run과 함께 저장한다.
- 끝난 run의 리포트 화면에 「Jennifer 지표」 절이 생긴다(US1·US3·US4·US5).
- 연결을 등록한 사람에게만 실행 창·예약 폼에 고르는 칸이 보인다(US2).

**비목표(이번 설계 밖)**

- run이 도는 중의 화면 표시(roadmap §A19의 「둘째 조각」).
- CSV·XLSX 내보내기, 인쇄 보고서, run 비교에 Jennifer 지표 넣기(사용자 동의 2026-11-28).
- Jennifer에서 내려받은 리포트 파일 올리기, Cocktail(Prometheus) 연동.
- 일반(쿠버네티스가 아닌) Jennifer, 판정 기준(SLO)에 Jennifer 값 쓰기.
- **Jennifer 서버 둘 이상을 등록하는 화면과 합쳐 보기.** 사용자 설명(2026-11-28): 기존 시스템은 같은 서비스를 물리 서버 2대에 나눠 올리고 Jennifer를 각각 설치했다 — 그때는 「기본은 합쳐서 보고 세부를 따로」 보고 싶다. 지금 시험할 시스템은 1대라 화면·동작은 1대 기준으로 만들고, **저장 모양만 여러 대를 받게** 해 둔다(§5). 나중 방향(roadmap에 기록): 이름이 같은 도메인은 한 카드로 합치고 펼치면 서버별, 이름이 다르면 따로.
- 시각 어긋남 자동 보정(재서 밝히기만 한다).
- run이 끝난 뒤의 회복 구간 수집, run이 시작되기 전 구간을 그래프에 그리기.
- Jennifer 서버가 값을 새로 계산하는 간격을 재거나, 지표마다 「값이 바뀐 간격」을 적기. 화면의 **「갱신 주기」는 그래프의 점 사이 시간 간격 = handicap이 Jennifer를 부르는 간격(`poll_seconds`)**을 뜻한다(사용자 2026-11-28: 「화면에서 쓰는 갱신 주기는 보통 현재 그래프의 시간 간격을 의미」, 「값이 바뀐 간격」은 「빼자 — 그걸 그래픽으로 보고 파악하라고 그래프가 있는 거니깐」). 목업 머리말의 「갱신 간격 1초(이 run에서 잰 값)」는 §9에서 「갱신 주기 N초」로 고친다. US5의 「수집 주기」와 같은 값이다.

**하면 안 되는 것**

- Jennifer가 느리거나 죽어도 run의 시작·진행·종료·판정이 달라지면 안 된다.
- 토큰이 API 응답·로그·run 기록·오류 문구에 나가면 안 된다. 토큰이 등록한 주소가 아닌 곳으로 나가면 안 된다.
- 연결을 등록하지 않았고 실행 설정에도 Jennifer 수집이 들어 있지 않은 사람에게는 실행 창·예약 폼·리포트에 Jennifer 관련 칸이 보이면 안 된다. 예외는 둘뿐이다: 설정 화면의 접힌 등록 칸, 그리고 **실행 설정에 수집이 들어 있는데 연결이 없는 경우의 안내**(R12·R17 — 설정한 것이 조용히 무시되지 않게).

## 3. 확인한 사실과 추정

사용자가 보낸 샘플(응답 5개, 1초 간격 30회 측정 `poll.txt` — 리포에는 넣지 않았다)에서 읽었다.

| 무엇 | 값 | 근거 |
|---|---|---|
| 도메인 목록 | `GET /api/domain` → `result[]`: `domainId`·`name`·`description`·`groupHierarchy[]`·`instanceCount{total,live,stopped,unlicensed}` | 샘플 `api_domain.txt` |
| pod별 값 | `GET /api/realtime/instance?domain_id=<id>` → `result[]`: pod마다 `domainId`·`instanceId`·`instanceOid`·`instanceName`(= pod 이름)과 숫자 값 | 샘플, 사용자 설명 |
| 응답에 시각 | 없음 | 샘플 |
| 응답 걸린 시간 | 30회 1,237–1,855 ms (pod 24개 도메인) | `poll.txt` |
| 응답 크기 | 20,221–20,330 바이트(pod 24개), gzip(6단계) 2,222–2,350 바이트 | 스크래치 `size.py` |
| 토큰 | `Authorization` 헤더에 토큰 글자 그대로 | 사용자 설명 |
| 도메인 안 pod의 requests·limits | 모두 같다 | 사용자 설명 |
| `responseTime`의 단위 | ms | 사용자 확인(2026-11-28) |
| Jennifer에 닿는 곳 | 컨트롤러가 도는 PC뿐(방화벽) | 사용자 설명 |

**추정(부하가 걸린 값으로 확인 전 — 화면에 추정이라고 밝히거나 사용자 확인 뒤 확정)**

- `procCPU` = 그 프로세스가 쓴 CPU 틱 ÷ 같은 동안의 노드 전체 틱 × 100. 근거: 샘플 값이 모두 `k/N × 100`(k = 0·1·2, N = 782–794) 꼴이고 노드가 8코어다. 이 추정이면 밀리코어 = `procCPU × 노드 코어 수 × 10`(재는 길이와 무관).
- `tps`는 5초 창(값이 0.2의 배수뿐), `arrivalRate`는 30초 창(1/30의 배수뿐).
- `procMemory`·`heapUsed`·`heapCommitted`·`nonHeapUsed`의 단위는 MB.

## 4. 접근

- **(가) 컨트롤러가 run 도는 동안 Jennifer를 부르고 DB에 저장 — 채택(사용자 승인).** 예약 실행·탭을 닫은 경우에도 수집된다. 방화벽 조건과 맞는다.
- (나) 브라우저가 직접 부른다 — 기각. 탭을 닫으면 끊기고, 다른 출처 요청이 막힐 수 있다.
- (다) 부하기(워커)가 부른다 — 기각. 부하기 PC는 Jennifer에 닿지 못하고, 여러 대면 값이 겹친다.
- (라) 별도 프로그램·플러그인 파일 — 기각. 단일 exe 배포를 깬다.

「필요한 사람만」은 **연결 등록 여부**로 푼다. 등록이 없으면 실행 창·예약 폼의 칸은 그려지지 않고, 리포트 절은 그 run에 수집 기록이 있을 때만 그려진다.

**조각**: 한 설계를 세 조각으로 구현한다. 사이에 릴리즈하지 않는다.

- **조각 A — 연결·고르기·수집·저장**: §5·§6. US2와, US1·US5의 「값이 저장된다」 부분.
- **조각 B1 — 읽기와 도메인 그래프**: §7(R29–R44), §8의 R45–R52. US1·US5.
- **조각 B2 — pod 보기와 기준선**: §8의 R53–R56. US3·US4.

## 5. 데이터

마이그레이션 0031 하나에 새 표 셋(`CREATE TABLE IF NOT EXISTS`).

### 5.1 연결 (`jennifer_connections`)

지금은 행을 하나만 둔다: `PUT`(R2)은 행이 없으면 만들고, 있으면 그 행을 고친다(`id` 유지 — `base_url`을 바꿔도 같은 번호라서, 그 연결을 가리키던 프리셋·예약은 새 주소의 서버를 본다). 표는 여러 행을 받는 모양이다 — 서버가 둘 이상 필요해질 때 표를 옮기지 않으려는 것이다. `run_jennifer`(§5.3)는 run당 연결 하나 모양 그대로이고, 여러 대를 만들 때 바꾼다.

| 칸 | 뜻 |
|---|---|
| `id` (PK) | `INTEGER PRIMARY KEY AUTOINCREMENT` — 지운 번호를 다시 쓰지 않는다(지우고 다시 등록하면 번호가 달라져, 옛 프리셋·예약이 새 연결을 조용히 가리키지 않는다. `AUTOINCREMENT`가 없으면 SQLite는 빈 표에서 1을 다시 준다). 실행 설정·run 기록이 이 번호로 연결을 가리킨다 |
| `name` | 연결 이름(1–40자), 기본 「Jennifer」. 지금 화면에는 보이지 않는다 |
| `base_url` | 주소(R6 검증) |
| `token` | `Authorization` 헤더에 그대로 넣을 글자. DB에는 평문(R18) |
| `node_cores` | 노드 코어 수(정수 1–1024) 또는 NULL |
| `poll_seconds` | Jennifer를 부르는 간격(정수 5–60초), 기본 5. 화면 이름은 「갱신 주기」 |
| `baselines_json` | 도메인별 기준선: `{ "<domain_id>": { mem_request_mb, mem_limit_mb, cpu_request_m, cpu_limit_m } }` — 네 값 모두 선택, 각 정수 1–10,000,000 |
| `updated_at` | 밀리초 |

기존 `settings` 표를 쓰지 않는 이유: 저장 함수가 정수만 받고(`store/settings.rs`의 `upsert(.., value: i64, ..)`), 읽을 때 정수로 못 읽은 행은 값을 그대로 경고 로그에 찍는다(`warn!(key, value = raw, …)`) — 토큰이 로그에 나간다.

### 5.2 실행 설정 (`Profile`에 선택 칸 하나)

`Profile.jennifer: Option<JenniferRunConfig>` — `#[serde(default, skip_serializing_if = "Option::is_none")]`. `runs.profile_json`·프리셋·예약이 모두 `Profile`을 그대로 저장하므로 run 표 마이그레이션이 없고 프리셋·예약에 따라간다. 칸이 없으면 지금과 바이트까지 같다. proto로는 나가지 않는다(부하기는 이 값을 모른다).

```yaml
jennifer:               # 수집 안 함 = jennifer 칸 자체가 없음
  targets:              # 지금은 정확히 1개(연결이 하나뿐이라). 연결마다 한 항목
    - connection_id: 1
      mode: all            # all | selected
      domain_ids: [10000]  # mode가 selected일 때만. 정수(i64), 1개 이상 64개 이하, 겹치지 않게
```

### 5.3 run별 수집 기록

**`run_jennifer`** — run당 한 행.

| 칸 | 뜻 |
|---|---|
| `run_id` (PK) | |
| `snapshot_json` | **수집 작업이 시작한 순간**의 연결 `id`·`name`·`poll_seconds`·`node_cores`·`mode`·`domain_ids`·연결에 저장된 기준선 전부. 그 뒤 연결을 고쳐도 바뀌지 않는다. 토큰·주소는 넣지 않는다. 연결이 없어 수집하지 못한 run은 NULL |
| `domains_json` | 수집 대상 도메인의 `domain_id`·이름. 도메인 목록을 받은 때 쓴다(그 전에는 NULL — 이름 대신 id로 보인다) |
| `started_ms`·`ended_ms` | 수집 시작·끝(끝나기 전에는 `ended_ms` NULL) |
| `skipped` | 건너뛴 차례 수(R24) |
| `note` | 수집을 못 했거나 중간에 멈춘 사유 — R17·R27의 고정 문구 가운데 하나, 없으면 NULL |

**`run_jennifer_samples`** — 요청 한 번(도메인 하나)당 한 행. 추가 전용.

| 칸 | 뜻 |
|---|---|
| `run_id`·`connection_id`·`domain_id`·`seq` (PK) | `seq` = 그 run의 차례 번호(0부터, 모든 도메인이 같은 번호를 쓴다) |
| `sent_ms`·`recv_ms` | 보낸 시각·결과를 안 시각(성공 = 본문을 다 받은 때, 실패 = 실패를 안 때). 컨트롤러 시계, 밀리초 |
| `ok` | 1 = 본문 저장됨, 0 = 실패 |
| `error_kind` | 실패 종류 고정 낱말(`timeout`·`connect`·`http_status`·`bad_body`) — 성공이면 NULL |
| `http_status` | 받은 상태 코드, 없으면 NULL |
| `body_gz` | 응답 본문 원문을 gzip으로 누른 것(실패면 NULL) |

- 「응답에 오는 값은 전부 저장」(사용자 결정)을 원문 저장으로 지킨다. Jennifer가 칸을 더하거나 이름을 바꿔도 저장은 깨지지 않는다.
- 크기: 실측 본문 하나가 gzip 뒤 2,222–2,350 바이트(pod 24개). 5초 주기 1시간 = 도메인당 720행.
- 시나리오 삭제 연쇄(`store/scenarios.rs::delete_cascade`의 표 목록)에 `run_jennifer`·`run_jennifer_samples`를 더한다.

## 6. 요구사항 — 조각 A

### 6.1 연결 API·설정 화면

- **R1** `GET /api/jennifer/connection` → 등록이 없으면 `{ "registered": false }`. 있으면 `{ registered: true, id, name, base_url, node_cores, poll_seconds, baselines }`(`node_cores`는 없으면 `null`). **토큰 글자는 어떤 응답에도 없다.**
- **R2** `PUT /api/jennifer/connection` — 본문 `{ base_url, token?, node_cores, poll_seconds }`. `node_cores`(`null` 허용)와 `poll_seconds`는 늘 보낸 값으로 바뀐다. `token`은 **처음 등록이거나 `base_url`이 저장된 값과 다르면 필수**(없으면 400), `base_url`이 같을 때만 생략할 수 있고 그러면 저장된 토큰을 둔다. 기준선은 이 요청으로 바뀌지 않는다. 검증 실패는 400(한국어 사유).
- **R3** `PUT /api/jennifer/baselines` — 본문 `{ "<domain_id>": { mem_request_mb?, mem_limit_mb?, cpu_request_m?, cpu_limit_m? } }`. 적힌 도메인의 기준선만 통째로 바꾼다(네 값이 모두 없으면 그 도메인 항목을 지운다). 적히지 않은 도메인은 그대로. 연결이 없으면 404.
- **R4** `DELETE /api/jennifer/connection` → 행을 지운다(기준선도 함께). 이미 저장된 run의 수집 기록은 남는다.
- **R5** `GET /api/jennifer/domains` — 컨트롤러가 저장된 연결로 `/api/domain`을 불러 `{ domains: [{ domain_id, name, instances_total, instances_live }] }`를 돌려준다. 등록이 없으면 404. Jennifer 호출이 실패하면 502와 고정 문구(실패 종류와 상태 코드만 — 응답 본문·주소·토큰 없음). 제한 시간 10초.
- **R6** 주소 검증: 스킴은 `http`·`https`만, 호스트 필수, 경로는 비었거나 `/`, 쿼리·조각·사용자정보 없음. 토큰 검증: 1–4096자, 보이는 ASCII(0x21–0x7E)와 빈칸(0x20)만 — 줄바꿈·제어 글자는 400.
- **R7** Jennifer로 나가는 요청(R5·수집) 공통: 주소에 고정 경로 둘(`/api/domain`, `/api/realtime/instance?domain_id=<정수>`)만 붙인다 · 리다이렉트를 따라가지 않는다 · 시스템 프록시 설정을 쓰지 않는다(토큰이 프록시로 가지 않게) · `Authorization` 헤더 값은 민감 표시를 한다.
- **R8** 메뉴와 화면 제목 「운영 상한」을 **「설정」**으로 바꾼다(사용자 결정 2026-11-28). 지금 있는 줄들은 그 안의 「운영 상한」 묶음으로 남고, 그 아래 새 묶음 「외부 연동」에 기본 접힌 칸 「Jennifer 연동」을 둔다(목업 ① 안 A — 기존 줄 모양 그대로). 주소·토큰·노드 코어 수·갱신 주기(초, `poll_seconds`)를 적는다. 토큰 칸은 입력만 되고 저장 뒤에는 값 대신 「저장됨」이 보인다. 「연결 확인」 단추가 R5를 불러 도메인 수 또는 실패 사유를 보여 준다. 등록되어 있으면 접힌 제목 옆에 「등록됨」이 보인다. 「연결 지우기」는 한 번 되묻는다.

### 6.2 실행 창·예약 폼

- **R9** 연결이 등록된 경우에만 실행 창(`RunDialog`, 「상세」 보기)과 예약 폼(`ScheduleForm`)에 기본 접힌 칸 「Jennifer 지표 수집」이 그려진다. 등록이 없고 불러온 설정에도 `jennifer`가 없으면 DOM에 없다.
- **R10** 칸 안: 「수집 안 함 / 전체 도메인 / 도메인 선택」 셋 중 하나(처음 값 = 수집 안 함). 「도메인 선택」이면 R5로 불러온 목록(이름·pod 수)에서 체크로 고른다. 목록을 못 불러오면 사유와 「다시 불러오기」를 보인다. 접힌 채 값이 있으면 제목 옆에 「전체 도메인」 또는 「도메인 N개」가 보인다. 값이 있는 설정을 열면 실행 창은 「상세」 보기로 열리고 칸이 펼쳐진다.
- **R11** (목업 ② 안 C) 고른 도메인 줄에는 기준선이 읽기 전용 요약으로 늘 보인다(예: 「메모리 2,048 / 4,096 MB · CPU 500 / 2,000 m (requests / limits)」, 없으면 흐린 「기준선 없음」). 고르지 않은 도메인 줄에는 기준선이 보이지 않는다. 「고치기」(없으면 「적기」)를 누르면 네 값(메모리 requests·limits MB, CPU requests·limits m)의 입력칸이 펼쳐진다. 목록 위에 「N개 고름 · 기준선 없는 도메인 M개」 한 줄이 있다(M이 0이면 뒤쪽은 뺀다). 처음 값은 연결에 저장된 기준선이다. **「실행」(예약 폼은 「저장」)을 누를 때** 바뀐 도메인만 R3으로 저장하고, 그 저장이 끝난 뒤 run을 만든다. 취소하면 저장하지 않는다. 프리셋 저장은 기준선을 저장하지 않는다(프리셋에는 선택만 들어간다). 기준선 저장이 실패하면 run을 만들지 않고 사유를 보인다. 비우면 그 선은 없다.
- **R12** 불러온 설정(프리셋·「다시 실행」·예약 수정)에 `jennifer`가 있는데 그 `connection_id`의 연결이 없으면, 칸 자리에 안내 한 줄과 「수집 설정 빼기」 단추만 보인다: 「이 설정에는 Jennifer 지표 수집이 들어 있지만, 연결이 등록되어 있지 않아 수집되지 않습니다.」 빼지 않으면 값은 그대로 나간다.
- **R13** 선택은 `profile.jennifer`로 나간다(§5.2). 「수집 안 함」이면 칸을 보내지 않는다. UI `ProfileSchema`에 `jennifer`를 선택 칸으로 더한다 — 더하지 않으면 `normalizeProfile`(`ProfileSchema.parse`)이 모르는 키를 지워 프리셋·「다시 실행」·예약 수정에서 값이 사라진다. 프리셋 불러오기(`loadPreset`)의 다시 채우기 목록에도 넣는다.
- **R14** 새 실행 창을 빈 채로 열면 그 브라우저에서 마지막으로 「실행」을 누른 선택이 채워져 나온다(브라우저 저장소, 키 `handicap:run:jennifer-selection:v1`, 값 = `profile.jennifer` 모양 또는 「수집 안 함」). 프리셋·「다시 실행」으로 열면 그쪽 값이 이긴다. 연결이 없거나 저장된 선택의 `connection_id`가 지금 연결과 다르면 채우지 않는다. 예약 폼은 이 기억을 쓰지 않는다. **채워진 값이 「수집 안 함」이 아니면 실행 창은 「상세」 보기로 열리고 칸이 펼쳐진다** — 보이지 않는 값이 나가지 않게, `opensDetailed`가 `jennifer`를 센다(불러온 설정이든 기억에서 채운 값이든 같다).
- **R15** 서버 검증(`validate_run_config` — run 생성·프리셋 저장·예약 저장·예약 발사가 함께 쓴다): `mode: selected`인데 `domain_ids`가 비었거나 64개를 넘거나 겹치면 400. `mode: all`인데 `domain_ids`가 있으면 400. `targets`가 정확히 1개가 아니면 400. **`connection_id`가 가리키는 연결이 없어도 거부하지 않는다**(R17).

### 6.3 수집

- **R16** 수집 작업은 `spawn_run` **안에서**, run 행을 넣은 직후 한 곳에서 띄운다(REST run 생성과 예약 발사가 `spawn_run`을 함께 쓰므로 둘 다 걸린다). `profile.jennifer`가 없으면 아무것도 하지 않는다. `spawn_run`은 수집 작업을 기다리지 않는다. 수집 작업은 자기 HTTP 클라이언트와 DB 핸들만 쥔다 — `AppState`에 칸을 더하지 않는다.
- **R17** `profile.jennifer`가 있는데 그 `connection_id`의 연결이 없으면(지웠거나, 지우고 다시 등록해 번호가 바뀌었다) run은 그대로 돌고, `run_jennifer`에 `snapshot_json` NULL과 `note` = 「Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다」, `started_ms` = `ended_ms` = 그 순간을 남긴다.
- **R18** 토큰은 DB에 평문으로 저장한다(받아들인 위험 — SQLite 파일을 읽을 수 있는 사람은 토큰을 읽는다. 환경 값·데이터셋도 같은 파일에 평문이다). 토큰은 R7의 헤더로만 나가고, 로그·`note`·`error_kind`·API 응답·`snapshot_json`에 들어가지 않는다. 토큰을 쥔 구조체는 `Debug`에서 토큰을 가린다.
- **R19** 시작: `run_jennifer` 행을 쓴다(`snapshot_json`, `started_ms`). `snapshot_json`에는 `workers_local`도 넣는다 — 부하기가 컨트롤러와 같은 PC에서 뜨는 방식(subprocess)이면 `true`, 풀·K8s면 `false`(R44가 쓴다. 나중에 컨트롤러 모드가 바뀌어도 그 run의 값은 남는다). 그다음 차례를 돈다. 차례는 `poll_seconds`마다 고정 간격이다(앞 차례가 끝난 때가 아니라 시작한 때 기준).
- **R20** 차례마다 먼저 run 상태를 DB에서 읽는다.
  - 읽기가 실패하면 수집을 멈춘다(DB가 닫힌 것 — 다시 시도하지 않는다). 멈추기 전에 `note` = 「run 상태를 읽지 못해 수집을 멈췄습니다」 쓰기를 한 번 시도한다(실패해도 그대로 멈춘다).
  - `pending`이면 이번 차례는 Jennifer를 부르지 않는다(시작 전 구간은 모으지 않는다).
  - `running`이면 부른다.
  - 끝난 상태(`completed`·`failed`·`aborted`)면: `/api/realtime/instance`를 한 번이라도 불렀다면 **마지막으로 한 차례 더 부르고** 멈춘다. 한 번도 안 불렀다면(`mode: all`에서 `running` 차례를 돌고도 목록을 못 받은 경우는 R22의 사유를 쓰고, 그 밖에는) 부르지 않고 `note` = 「run이 수집을 시작하기 전에 끝나 모은 값이 없습니다」를 쓰고 멈춘다(시작에 실패한 run, 수집 주기보다 짧게 끝난 run).
  - 멈출 때 `ended_ms`를 쓴다 — **진행 중이던 모든 요청의 결과 행이 쓰인 뒤에**(R24의 「진행 중」이 하나도 없을 때).
- **R21** 수명 상한: 수집 작업이 시작한 뒤 `예상 run 길이(run_duration_secs) + max(run_startup_grace_seconds, http_timeout_seconds + 15) + run_backstop_grace_seconds + 180`초가 지나면 상태와 무관하게 멈추고 `note` = 「수집 시간이 상한을 넘어 멈췄습니다」를 쓴다. 한계: run 감시의 실제 시작 유예에는 앞쪽 쉬는 시간·곡선의 첫 도착 시간이 더 붙을 수 있어, 그런 run이 감시 한도까지 늘어지면 수집이 run보다 먼저 멈출 수 있다(그때 위 `note`가 남는다 — 잃는 것은 그 뒤의 값뿐).
- **R22** 대상 도메인: `mode: selected`면 적힌 id. `mode: all`이면 `/api/domain`의 모든 도메인 — 목록을 받을 때까지 차례마다 다시 시도하고 그동안은 수집할 도메인이 없다. 목록을 받으면 `domains_json`에 id와 이름을 쓴다(`selected`도 이름을 얻으려고 목록을 부르되, 실패해도 id만으로 수집하고 목록을 받을 때까지 차례마다 다시 시도한다. 목록에 없는 id도 그대로 부른다). `mode: all`에서 run이 끝날 때까지 목록을 못 받으면 `note` = 「Jennifer 도메인 목록을 받지 못해 수집하지 못했습니다」.
- **R23** 한 차례에서 대상 도메인을 **동시에** 부른다. 도메인별 요청 제한 시간 = `poll_seconds − 1`초(주기보다 늘 짧다).
- **R24** 「진행 중」 = 요청을 보낸 때부터 그 결과 행을 DB에 쓴 때까지. 어떤 도메인의 앞 요청이 진행 중이면 그 도메인의 이번 차례는 보내지 않고 `skipped`를 1 올린다.
- **R25** 요청마다 결과를 한 행으로 저장한다(성공 = 본문 gzip, 실패 = `error_kind`). 2xx가 아니면 `http_status`. 본문이 JSON 객체가 아니거나 `result` 배열이 없거나 8 MiB를 넘으면 `bad_body`(넘는 순간 읽기를 멈춘다).
- **R26** 수집의 어떤 실패도 run 상태·판정·메트릭을 바꾸지 않는다. 표본 행 쓰기가 실패하면 경고 로그(토큰·주소·본문 없음)만 남기고 다음 차례로 간다.
- **R27** 차례마다 연결을 DB에서 다시 읽는다. 그 `connection_id`의 행이 없거나 `base_url`이 시작 때와 다르면 멈추고 `note` = 「수집 도중 Jennifer 연결이 바뀌어 멈췄습니다」를 쓴다. 토큰만 바뀌었으면 새 토큰으로 이어 간다. `poll_seconds`·`node_cores`·기준선의 변경은 이 run에 반영하지 않는다(시작 때 값).
- **R28** 컨트롤러가 run 도중 다시 뜨면 그 run의 수집은 이어지지 않는다(run 자체가 `failed`로 정리된다 — 지금 동작). 그 run의 `ended_ms`는 NULL로 남는다(R30이 다룬다).

## 7. 요구사항 — 조각 B1 (읽기 API와 계산)

### 7.1 읽기 API

- **R29** `GET /api/runs/{id}/jennifer`. `run_jennifer` 행이 없으면 404. 모양:

```json
{
  "collecting": false,
  "note": null,
  "snapshot": { "connection_id": 1, "connection_name": "Jennifer", "poll_seconds": 5, "node_cores": 8, "mode": "selected", "workers_local": true,
                "baselines": { "10000": { "mem_request_mb": 2048, "mem_limit_mb": 4096 } } },
  "timing": { "polls": 720, "failed": 3, "skipped": 1,
              "elapsed_ms": { "min": 1237, "median": 1500, "max": 1855 } },
  "t0_ms": 1795000000000,
  "end_ms": 3600000,
  "load": { "t_ms": [0, 1000], "rps": [120, 131] },
  "stair_bounds_ms": [0, 600000],
  "clock_note": false,
  "domains": [{
    "connection_id": 1,
    "domain_id": 10000,
    "name": "마권서비스",
    "t_ms": [2100, 7103, 12101],
    "ok": [true, true, false],
    "lag_seconds": 5,
    "pod_count": 3,
    "metrics": {
      "tps":             { "sum": [0.6, 0.6, null] },
      "concurrent_user": { "sum": [2.97, 2.97, null] },
      "proc_cpu":        { "mean": [0.127, 0.1, null], "lo": [0.1, 0.0, null], "hi": [0.15, 0.2, null] },
      "heap_used":       { "mean": [1115.0, 1117.0, null], "lo": [1100.0, 1101.0, null], "hi": [1130.0, 1133.0, null] },
      "proc_memory":     { "mean": [2255.6, 2255.6, null], "lo": [2200.0, 2200.0, null], "hi": [2300.0, 2300.0, null] },
      "response_time":   { "mean": [12.5, 14.0, null], "lo": [10.0, 11.0, null], "hi": [20.0, 22.0, null] }
    }
  }]
}
```

**정정(2026-11-28, B1 구현 중 — 사용자 결정 「안 A」)**: 처음 설계는 모든 pod의 시계열(`pods[]`)을 통째로 보내고 화면이 도메인 값을 계산했다. 사용자가 「큰 서비스는 pod가 1,000개를 넘는다」고 알려 주어, **도메인 값은 컨트롤러가 계산해 보내도록** 바꿨다 — 응답 크기와, 컨트롤러가 쥐는 결과가 pod 수와 무관하다(자리 수에만 비례). 읽는 동안에는 DB에서 받은 행 몇 개(R37)만 쥔다. pod별 값(B2의 pod 선·pod 표)은 이 응답에 없고 B2가 pod용 읽기 API를 따로 설계한다.

- **R30** `collecting` = `ended_ms`가 NULL이고, (run이 끝난 상태가 아니거나 run이 끝난 지 `2 × poll_seconds + 10`초가 안 됐다). `ended_ms`가 있으면 늘 `false`(R17의 행 포함). 끝난 run인데 `ended_at`이 없으면 `false`(화면이 끝없이 다시 받지 않게 — B1 plan에서 더함). UI는 `collecting`이 `true`인 동안 5초마다 다시 받고, `false`가 되면 더 받지 않는다(리포트 화면은 run이 끝난 뒤에만 이 API를 부른다).
- **R31** 수집하지 못한 run(R17)의 응답은 정확히 `{ "collecting": false, "note": "…", "snapshot": null, "timing": null, "t0_ms": null, "end_ms": null, "load": null, "stair_bounds_ms": [], "clock_note": false, "domains": [] }`이고 UI는 `note`만 보인다. 그 밖의 run에서 `snapshot`·`timing`은 늘 객체다. 도메인 `name`은 `domains_json`에 없으면 `null`(화면은 「도메인 <id>」).
- **R32** 시간축: `t0_ms` = run의 `started_at`, `end_ms` = `ended_at − started_at`. `started_at`이 NULL인 run은 표본이 없다(R20) → `t0_ms`·`end_ms`·`load`는 `null`, `domains`·`stair_bounds_ms`는 빈 배열, `timing`은 `{ polls: 0, failed: 0, skipped: <run_jennifer.skipped>, elapsed_ms: null }`. 표본이 하나도 없는 run은 화면이 `note`와 시각 정보 줄만 보인다. `started_at`은 있는데 `ended_at`이 NULL이면(아직 도는 run을 API로 직접 부른 경우) `end_ms` = `max(0, 가장 늦은 recv_ms − started_at)`(B1 plan에서 더함).
- **R33** 도메인마다 배열들은 **그 도메인이 시도한 모든 요청**을 `seq` 순으로 담는다. `t_ms[i]` = `recv_ms − t0_ms`. `ok[i]` = 성공 여부. 실패한 요청의 자리에서는 `metrics`의 모든 값이 `null`이다(선이 끊긴다 — 수집이 끊긴 구간을 선으로 잇지 않는다). `metrics`의 모든 배열은 길이가 자리 수와 같다.
- **R34** pod는 `instanceName`으로 구분한다(문자열이 아닌 항목은 버린다. 한 응답에 같은 이름이 둘이면 첫 번째만). 응답의 숫자 칸 가운데 여섯(`tps`·`procCPU`·`procMemory`·`heapUsed`·`responseTime`·`concurrentUser`)을 도메인 값 계산에 쓴다(값은 JSON 숫자이고 유한할 때만, 아니면 그 pod의 그 값은 없는 것으로 친다). 나머지는 DB 원문에 남아 있다. `pod_count` = 성공한 자리 가운데 한 응답에 든 pod 수의 최댓값(가장 많았을 때의 pod 수 — pod가 교체돼도 부풀지 않는다. 성공한 자리가 없으면 0). pod 수에는 상한을 두지 않는다(한 응답의 크기는 수집 때의 8 MiB 상한이 묶는다).
- **R35** `load` = handicap의 초별 요청 수(`run_metrics`를 모든 워커·스텝에 대해 `ts_second`별로 합한 값). `t_ms` = `ts_second × 1000 − t0_ms`. `stair_bounds_ms` = 계단 run이면 각 단이 시작하는 시각(가장 이른 부하기 시작 시각 `run_worker_starts.started_at_ms`의 최솟값 − `t0_ms` + 그 단의 시작 오프셋), 계단 run이 아니거나 `run_worker_starts`에 그 run의 행이 없으면 빈 배열(경계선을 그리지 않는다).
- **R36** 원문 한 행이 gzip 풀기나 JSON 읽기에 실패하면 그 자리를 실패(`ok` false)로 내고 나머지는 정상으로 낸다. 풀어 놓은 크기가 8 MiB를 넘는 행도 같다. 이런 자리는 `timing.failed`에 세고 `elapsed_ms`에는 넣지 않는다.
- **R37** 원문은 한 행씩 풀어 그 자리의 도메인 값(R38–R40)만 계산하고 버린다 — 풀어 놓은 본문도, pod별 값도 자리를 넘겨 쥐지 않는다. **DB의 행도 한꺼번에 읽지 않는다** — 한 행씩 받아 처리하고 버린다(동시에 쥐는 행은 최악 60개: 읽는 쪽과 계산하는 쪽 사이 8 + 보내려고 쥔 1 + 처리 중 1 + DB 드라이버 버퍼 50. 가짜 서버로 잰 pod 1,000개 · 720자리 한 도메인의 압축 원문 합은 52,816,551 B라 한꺼번에 읽으면 pod 수에 비례해 커진다). 그래서 남는 메모리는 자리 수에 비례하고 pod 수와 무관하다. 풀기·읽기는 비동기 실행기를 막지 않는 곳에서 한다.

### 7.2 도메인 값 계산(컨트롤러에서 — 순수 함수)

- **R38** 합계 지표(TPS·동시 사용자, `sum`): 그 자리 pod 값의 합(값이 있는 pod만). 값이 있는 pod가 없으면 `null`.
- **R39** pod별 지표(CPU·힙·메모리, `mean`·`lo`·`hi`): pod 평균(단순 평균), 최소, 최대(값이 있는 pod만). 값이 있는 pod가 없으면 셋 다 `null`.
- **R40** 응답 시간(`mean`·`lo`·`hi`): `tps > 0`이고 응답 시간이 있는 pod만 쓴다. 도메인 평균은 `tps`로 가중한 평균(`Σ tps×rt ÷ Σ tps`), 띠는 그 pod들의 최소·최대. 그런 pod가 없으면 셋 다 `null`(`tps`가 0인 pod는 가중 합에 0을 더할 뿐이라 빼도 평균이 같다).
- **R41** CPU 표기(화면에서): `snapshot.node_cores`가 있으면 밀리코어(`proc_cpu × node_cores × 10`), 없으면 「노드 대비 %」(받은 값 그대로). 밀리코어일 때 그래프 제목 옆에 「노드 N코어 기준 환산」을 적는다(§10 확인 전에는 「환산(추정)」). CPU 그래프의 세로축은 다른 지표처럼 값에 맞춰 잡는다(목업의 0–100 고정은 따르지 않는다 — 「노드 대비 %」는 0.1 안팎이다. 사용자 승인 2026-11-28). 같은 날 승인: 부하 그래프 이름 「요청 수」, 그래프를 놓인 칸의 실제 폭에 맞춰 그리기(좁은 창에서도 글자 10px).

### 7.3 시각 어긋남 정보(US5)

- **R42** `timing`: `polls` = 표본 행 수, `failed` = `ok = 0`인 행 수, `skipped` = `run_jennifer.skipped`, `elapsed_ms` = 성공한 요청의 `recv_ms − sent_ms`의 최소·중앙·최대(개수가 짝수면 가운데 둘 중 작은 값). 성공이 없으면 `elapsed_ms`는 `null`.
- **R43** `lag_seconds`(도메인별 지연 추정, 서버가 계산):
  - handicap 쪽: `load`의 초별 요청 수를 뒤쪽 5초 평균으로 고른다(그 초와 앞 4초 — Jennifer `tps`의 5초 창 추정에 맞춘다. 없는 초는 0).
  - Jennifer 쪽: `metrics.tps.sum`이 `null`이 아닌 자리마다 그 값, 시각은 `t_ms`를 초로 내림한 값.
  - 밀림 L = 0, 1, …, 30초마다 「Jennifer 값(시각 t)」과 「handicap 값(시각 t − L)」 쌍의 피어슨 상관을 구해, 상관이 가장 큰 L(같으면 작은 L).
  - 다음이면 `null`(추정 불가): 성공한 자리가 12개 미만 · Jennifer 쪽 분산이 0 · handicap 쪽 분산이 0이 아닌 밀림이 하나도 없음(분산이 0인 밀림은 후보에서 뺀다 — 상관을 정의할 수 없다) · 가장 큰 상관이 0.5 미만. (「어느 한쪽의 분산이 0」을 밀림별로 풀어 적음, B1 plan.)
  - 값을 보정하는 데 쓰지 않는다. 화면에는 「추정」이라고 적는다.
- **R44** `clock_note` = `snapshot.workers_local`이 `false`면 `true`(부하기가 다른 PC·pod에서 돌았다). handicap의 초는 부하기 PC 시계, Jennifer 값의 시각은 컨트롤러 PC 시계라서 두 PC의 시계 차이가 지연 추정에 섞인다. 화면은 `true`일 때 「부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다」를 붙인다.

## 8. 요구사항 — 리포트 화면

목업 `docs/superpowers/mockups/2026-11-28-jennifer-report.html`의 CSS·마크업이 시각 기준이다.

**조각 B1**

- **R45** 끝난 run의 리포트(`ReportView`)에 「Jennifer 지표」 절을 더한다. R29가 404면 절이 없다. **자리(목업 ① 안 B, 사용자 선택 2026-11-28)**: 활성 VU 그래프 바로 아래·워커별 분해 표 위. 처음엔 한 줄로 접혀 있고(제목 + 요약 「도메인 N개 · pod M개 · 갱신 주기 N초 · 실패 F회 · 건너뜀 S회」), 누르면 펼친다. 펼침 여부는 R52의 저장소 키에 함께 기억해 다음 리포트부터 그 상태로 나온다. `snapshot`이 `null`이면 접지 않고 제목과 `note` 안내 상자만 보인다.
- **R46** 절 머리에 시각 정보 한 줄: 「값의 시각 = handicap이 받은 시각 · 갱신 주기 N초 · 요청 걸린 시간 중앙 X ms(최소 A ~ 최대 B) · 실패 F회 · 건너뜀 S회」(`elapsed_ms`가 `null`이면 그 자리는 「요청 걸린 시간 –」). 도메인별 「지연 추정 L초」 또는 「지연 추정 불가」는 **그 도메인 카드의 제목 옆 칩**으로 적고(사용자 선택 2026-11-28 — 도메인이 많으면 머리 줄이 길어진다), 절 머리에는 설명 한 줄(「지연 추정은 도메인 제목 옆에 있습니다 …」 + R44)만 둔다. `note`가 있으면 안내 상자로 보인다.
- **R47** 맨 위에 handicap의 초당 요청 수 그래프(`load`)를 둔다. 계단 run이면 `stair_bounds_ms`로 단 경계와 「n단」 표시를 넣는다(도메인 그래프의 단 경계선도 같은 값).
- **R48** 절 안의 모든 그래프는 가로축이 `[0, end_ms]`로 같다(맨 위 handicap 그래프 포함). 범위 밖의 점(run이 끝난 뒤의 마지막 차례)은 그리지 않되, 범위 안 마지막 점에서 그 점으로 가는 선은 오른쪽 끝에서 잘려 보인다.
- **R49** 도메인마다 카드 하나: 제목(도메인 이름·id·pod 수), 요약 숫자(최고 TPS 합계·pod 최고 CPU·pod 최고 힙), 켜진 지표의 작은 그래프들, 범례. 합계 지표는 합계 선 하나, pod별 지표는 평균선 + 최소~최대 띠. **점과 점은 값을 넘어 튀지 않는 부드러운 곡선으로 잇는다** — x에 대한 단조 3차 보간(Fritsch–Carlson, d3 `curveMonotoneX`와 같은 식. `TimeSeriesChart`·`LatencyTimeSeriesChart`의 Recharts `type="monotone"`과 같은 모양). 절 안의 모든 선에 적용한다: 합계 선·평균선·띠의 위아래 가장자리·pod 선·맨 위 handicap 그래프·pod 표의 작은 선. 계단 모양으로 그리지 않는다. 선이 끊기는 것은 `null` 자리뿐이다(R33).
- **R50** 조작 줄(B1 몫): 보일 지표(TPS·CPU·힙·메모리·응답 시간·동시 사용자 — 처음엔 앞 넷) · 마우스를 올렸을 때 값(올린 그래프만 / 모든 그래프에 상자로 / 모든 그래프 아래 한 줄로). 마우스를 올리면 절 안의 모든 그래프에 같은 시각의 세로선이 생기고, 맨 위 줄에 그 시각·단·보낸 요청 수가 적힌다.
- **R51** 그래프는 목업처럼 직접 그리는 SVG로 만든다(Recharts를 쓰지 않는다). 이유: 그래프 수십 개에 같은 세로선과 값 표시 세 방식을 맞춰야 하고, 띠 그래프와 그래프 간 세로선 맞춤이 지금 UI에 없다. 직접 그리는 SVG 선례는 `ui/src/components/run/LoadShapePreview.tsx`와 `ui/src/print/`.
- **R52** 조작 줄의 선택은 브라우저 저장소 키 하나(`handicap:report:jennifer-view:v1`, JSON)에 기억한다. 문구는 모두 `ko.ts`의 새 `jennifer` 묶음을 거친다.

**조각 B2**

(R29 정정으로 B1 응답에는 pod별 값이 없다. R53–R55가 쓰는 pod별 값 — 튀는 pod 고르기, pod 표의 통계·작은 선, 나타난·사라진 자리 — 은 B2가 pod용 읽기 API를 설계해 받는다. pod가 1,000개를 넘는 도메인에서도 표와 선이 버티는 방식(통계는 서버가 계산, 선은 고른 pod만 받기 등)을 B2 plan 전 목업·설계에서 정한다.)

- **R53** 튀는 pod(US3): 조작 줄에 「튀는 pod 표시(끔 / 위에서 3개)」와 「기준(CPU 최고 / 힙 최고 / 메모리 최고)」을 더한다. 고른 기준의 run 전체 최댓값이 큰 순서로 3개(같으면 pod 이름 순)의 선을 pod별 지표 그래프에 겹친다.
- **R54** pod 목록(화면에 보이는 이름은 「pod 목록」 — 사용자 결정 2026-11-28. 목업과 이 문서의 「pod 표」는 같은 것을 가리키며, B2에서 화면 문구·목업을 「pod 목록」으로 쓴다): 기본 접힘. 칸 = pod 이름·최고 CPU·평균 CPU·최고 힙·최고 메모리·평균 TPS·CPU 흐름(작은 선)·비고. 머리 칸을 눌러 정렬(키보드 Enter·Space도). 행을 누르면 그 pod의 선이 그 도메인 그래프에 겹쳐진다(도메인마다 3개까지, 넷째를 고르면 가장 먼저 고른 것이 빠진다). 「직접 고른 pod 해제」로 되돌린다.
- **R55** (아래 `first_index`·`last_index`는 처음 설계의 이름이다 — B2의 pod용 API 설계에서 다시 적는다) pod 비고: `first_index`가 0보다 크면 「m분 s초에 나타남」(`t_ms[first_index]`), `last_index`가 그 도메인 마지막 성공 자리보다 앞이면 「m분 s초에 사라짐」(`t_ms[last_index]`).
- **R56** 기준선(US4): 메모리 그래프에 `mem_request_mb`·`mem_limit_mb`, CPU 그래프에(밀리코어일 때만) `cpu_request_m`·`cpu_limit_m`을 가로 점선으로 그리고 선 끝에 「requests 2,048 MB」처럼 적는다. 범례에 「requests·limits는 손으로 적은 값」을 적는다. 세로축은 기준선이 보이도록 잡는다.

**둘 다**

- **R57** 극단값에서 읽혀야 한다: 도메인 12개 · pod 모두 합쳐 100개 · 1시간(도메인당 720자리) · pod 이름 63자 · 좁은 창(390px)에서 겹침과 잘림이 없다. 이 크기에서 절이 처음 그려질 때까지(응답을 받은 뒤) 2,000 ms 이하(개발 맥, 라이브 검증에서 잰다). **큰 도메인(R29 정정)**: 도메인 하나 · pod 1,000개 · 720자리에서도 응답의 도메인 배열 길이가 pod 100개일 때와 같고(자리 수), 화면이 같은 기준(2,000 ms)으로 그려진다. 그 크기에서 `--release`로 빌드한 컨트롤러가 응답하는 데 걸린 시간을 라이브에서 재서 build-log에 적고, 10초를 넘으면 roadmap §B에 후속(미리 계산·캐시)으로 올린다. 그 응답을 만드는 동안 컨트롤러 RSS의 최댓값이 부르기 직전보다 32 MiB(32,768 KiB) 넘게 늘지 않아야 한다(호출 중에 여러 번 찍어 최댓값으로 잰다. 행을 한꺼번에 읽으면 압축 원문만 52,816,551 B라 넘는다).

## 9. plan 전에 할 일(목업)

작업 규칙(「새 화면을 더하는데 목업이 없으면 plan 전에 목업부터」)에 따라, 아래는 안을 그려 사용자가 고른 뒤 plan의 시각 기준으로 적는다. 조각마다 그 조각의 plan 전에 한다.

1. (조각 A) 설정 화면의 「Jennifer 연동」 칸(R8) — **끝: 안 A**(사용자 2026-11-28).
2. (조각 A) 실행 창·예약 폼의 「Jennifer 지표 수집」 칸, 기준선 입력 줄, 연결 없음 안내(R9–R12) — **끝: 안 C**(사용자 2026-11-28, 「처음 입력이 힘들긴 해도 한번 입력하고 나면 이게 더 나을 거 같다」). 칸은 실행 창 「상세」 보기에서 「판정·고급」(5번) 바로 아래 6번이고, 그 칸이 그려질 때 지금 6번인 「이 설정 저장」은 7번이 된다(목업은 「이 설정 저장」을 그리지 않았다).
   - 조각 A의 시각 기준 = `docs/superpowers/mockups/2026-11-28-jennifer-settings-run.html`(① 안 A, ② 안 C, ③ 그 밖의 상태).
3. (조각 B1) 리포트 목업 고치기: 선을 곡선으로(R49), 머리말을 시각 정보 줄로(R46 — 「갱신 간격 1초(이 run에서 잰 값)」를 「갱신 주기 N초」로), `note` 상자, 끊긴 구간, 리포트 안에서 절이 놓일 자리(R45) — **끝: 자리 = 안 B(시간 그래프 아래·처음엔 접힘), 지연 추정 = 도메인 제목 옆 칩**(사용자 2026-11-28). 목업의 조작 줄 첫 줄(「튀는 pod 표시」·「기준」)과 pod 표·pod 선은 B2 몫이라 B1 화면에는 없다.
4. (조각 B2) 리포트 목업에 기준선(R56)·밀리코어 표기(R41) 더하기.

## 10. 확인 대기·내 판단

**사용자에게 확인할 것**

- 수집이 Jennifer 서버에 주는 부담(사용자 질문 2026-11-28): 도메인 하나를 2.5초 간격으로 30번 부른 측정에서는 걸린 시간이 늘지 않았으나, 도메인 여러 개를 동시에 부르는 경우는 재지 않았다. 대비 = 주기 조절(5–60초)·건너뛰기(R24)·리포트의 걸린 시간과 건너뜀(R46). 첫 실제 시험에서 그 숫자를 본다.
- 밀리코어 환산(§3 추정)을 부하 중 값과 Cocktail 값으로 맞대어 보기. 확인 전에는 R41 문구에 「추정」을 붙인다.

**사용자가 정한 것(2026-11-28, 설계 문서를 본 뒤)**

- 화면의 「갱신 주기」 = 그래프의 점 사이 시간 간격(§2). 지표별 「값이 바뀐 간격」은 넣지 않는다. 그래프는 계단이 아니라 곡선으로 잇는다(R49).
- Jennifer 서버가 2대인 시스템은 「기본은 합쳐서, 세부는 따로」 — 지금은 1대 기준으로 만들고 저장 모양만 준비한다(§2·§5). 여러 시스템의 부하를 동시에 재는 일은 없다고 본다.

**사용자가 정한 것(2026-11-28, B1 구현 중)**

- 큰 서비스는 한 도메인의 pod가 1,000개를 넘는다 → 도메인 값은 컨트롤러가 계산해 보낸다(「안 A」, R29 정정·R37–R40). pod 수에 상한을 두지 않는다.
- 「전체 도메인」 64개 상한(조각 A, roadmap §B105 (0-1))도 같은 걱정 — 수집 때 자르므로 넘는 도메인은 저장되지 않는다. 사용자의 실제 Jennifer는 도메인 10개 안팎이라 지금 걸리지 않는다. 「내가 쓰는 것이 최우선이지만 다른 사람도 쓸 수 있게 열어 둔다」는 취지 — 동시 호출 수를 묶고 상한을 올리는 일은 roadmap 후보로 둔다(B1 바로 다음은 아니다).
- `pod_count`(요약의 「pod M개」) = 한 응답에 든 pod 수의 최댓값(R34)에 동의(같은 날) — pod가 교체될 때마다 숫자가 늘면 그만큼의 pod가 부하를 나눠 받는다고 오해한다. 교체된 pod는 부하를 받는 pod의 최댓값을 늘리지 않는다. 목업의 「pod N개」는 나타난 적 있는 pod를 모두 센 수라, pod가 교체된 run에서는 B2의 pod 표 행 수와 이 숫자가 다르다 — B2 설계에서 맞춘다(표에 「동시에 가장 많았을 때 N개」를 따로 적는 등).

**내가 정한 것(사용자가 정하지 않은 것 — 틀리면 바꾼다)**

- 여러 대 준비는 저장 모양까지만: 연결 표의 `id`·`name`, 실행 설정의 `targets[]`, 표본 표의 `connection_id`. REST 경로는 지금 단수(`/api/jennifer/connection`)로 두고 여러 대를 만들 때 바꾼다.

- 기준선은 연결 설정에 도메인별로 기억하고, 실행 창에서 「실행」을 누를 때 저장하며(R11), 수집이 시작한 때의 값을 그 run에 남긴다(§5.3).
- 「다음 실행 때 채워져 나온다」는 브라우저 저장소로 한다(R14). 다른 PC·브라우저에서는 채워지지 않는다.
- 연결이 없는데 `profile.jennifer`가 있는 run은 막지 않고 수집만 건너뛰며, 실행 창과 리포트에 그 사실을 알린다(R12·R17).
- run이 시작되기 전(`pending`)에는 모으지 않고, 끝난 뒤 한 차례만 더 받는다(R20).
- 수집 주기는 5–60초(기본 5). 하한이 5인 이유: 요청 제한 시간이 주기 − 1초인데 실측 응답이 최대 1,855 ms였다.
- 수집 도중 연결 주소가 바뀌거나 지워지면 그 run의 수집을 멈춘다(R27).
- 시스템 프록시를 쓰지 않는다(R7). 사내 Jennifer에 프록시를 거쳐야만 닿는 환경이면 동작하지 않는다.
- 저장은 응답 원문을 gzip으로(§5.3) — API는 원문에서 도메인 값만 계산해 낸다(R34·R38–R40).
- 그래프는 직접 그리는 SVG(R51).
- 조각을 셋으로 나눴다(§4).

**알려 둘 위험**

- 컨트롤러 REST API에는 인증이 없다(지금도 그렇다). API에 닿는 사람은 R5로 도메인 이름 목록을 볼 수 있고 연결을 바꾸거나 지울 수 있다. 토큰은 읽을 수 없고, 주소를 바꾸려면 토큰을 다시 넣어야 한다(R2).
- 리포트 읽기 API에는 크기 상한·간격 줄이기가 없다. 몇 시간짜리 run은 응답이 커진다(R57은 1시간까지만 본다) — 문제가 보이면 후속으로.

## 11. 검증

- **가짜 Jennifer 서버**: 사내 Jennifer에 닿을 수 없으므로 샘플 모양을 흉내 낸 로컬 서버로 구현·테스트·라이브 검증을 한다(응답 지연·실패·pod 바뀜·토큰 검사·리다이렉트 응답을 흉내 낼 수 있어야 한다). 픽스처는 가짜 이름만.
- **실제 연결 확인**은 사용자가 회사 PC에서 한다 — 못 한 검증으로 roadmap에 남긴다.
- **보안**: 이 설계는 컨트롤러가 사용자가 적은 주소로 요청을 보내고 비밀 값을 저장한다 → 조각 A의 최종 리뷰에서 `security-reviewer`를 돌린다(grep 결과와 무관하게).
- **수집 작업은 `spawn_run`에서 뜨는 백그라운드 작업**이라 라우터만 조립하는 통합 테스트로도 걸리지만, 예약 발사 경로는 실제 컨트롤러 바이너리로 한 번 라이브 확인한다.
- **US별 라이브 표**:

| US | 조각 | 절차 | 통과 신호 |
|---|---|---|---|
| US2 | A | 연결 등록 전·후 실행 창 열기, 프리셋 저장·불러오기, 예약 만들어 발사 | 등록 전 칸 없음 / 등록 뒤 칸 있음 / 프리셋·예약의 `profile.jennifer`가 같다 / 빈 창에 마지막 선택 / 예약으로 뜬 run에 표본 행이 있다 |
| US1 | B1 | 가짜 서버 + 도메인 3개로 계단 run → 리포트 | 도메인 카드 3개, 절 안 모든 그래프의 가로축 범위가 맨 위 handicap 그래프와 같다(`[0, end_ms]`) |
| US5 | B1 | 가짜 서버 응답 지연 1.5초·일부 실패·계단 부하 | 시각 정보 줄의 숫자가 DB 행에서 센 값과 같다 · 가짜 서버가 `tps`를 실제 받은 요청보다 K초 늦게 내도록 했을 때 지연 추정이 K − 5초 이상 K + 5초 이하 · 실패 구간에서 선이 끊긴다 |
| US3 | B2 | 가짜 서버가 run 중간에 pod 하나를 빼고 새 이름으로 더한다 | 선이 끊기고 표 비고에 「사라짐」·「나타남」 |
| US4 | B2 | 기준선·노드 코어 수를 적고 run | 메모리·CPU 그래프에 점선과 값, CPU 단위 m |

## 12. 사실 주장과 그 명령(claims-ledger)

| 주장 | 명령 |
|---|---|
| 다음 마이그레이션 번호는 0031 | `grep -oE 'migration [0-9]{4}' crates/controller/src/store/mod.rs \| sort -u \| tail -1` → `migration 0030`, `ls crates/controller/src/store/migrations \| tail -1` → `0027_…` |
| `Profile`은 `crates/controller/src/store/runs.rs`에 있고 선택 칸은 `serde(default, skip_serializing_if)` 패턴 | `grep -n 'pub struct Profile' crates/controller/src/store/runs.rs` |
| run 발사 공용 함수는 `spawn_run`이고 부르는 곳은 REST 생성과 예약 루프 | `grep -rn 'spawn_run(' crates/controller/src --include='*.rs'` |
| `validate_run_config`를 run 생성·프리셋·예약 저장·예약 발사가 함께 쓴다 | `grep -rn 'validate_run_config(' crates/controller/src --include='*.rs'` |
| 컨트롤러에 `reqwest`가 정식 의존성으로 있다 | `grep -n '^reqwest' crates/controller/Cargo.toml` |
| `flate2`가 잠금 파일에 이미 있다(1.1.9, 다른 크레이트의 간접 의존성) — 컨트롤러가 직접 쓰려면 워크스페이스 의존성에 한 줄을 더한다 | `grep -n -A1 '^name = "flate2"' Cargo.lock`, `grep -rn 'flate2' Cargo.toml crates/*/Cargo.toml` (결과 없음) |
| `settings` 저장 함수는 정수만 받고, 못 읽은 행은 값을 로그에 찍는다 | `grep -n 'value: i64\|value = raw' crates/controller/src/store/settings.rs` |
| `started_at`은 작업이 부하기에 넘어갈 때 쓰인다(run 생성 때가 아님) | `grep -rn 'started_at' crates/controller/src/grpc/coordinator.rs crates/controller/src/store/runs.rs` |
| UI `ProfileSchema`는 모르는 키를 지운다(`.strict()` 아님) | `grep -n 'export const ProfileSchema' -A2 ui/src/api/schemas.ts`, `grep -n 'normalizeProfile' ui/src/api/runPrefill.ts` |
| 리포트 차트는 Recharts이고 그래프 간 세로선 맞춤·띠 그래프가 없다 | `grep -rln 'syncId\|<Area' ui/src --include='*.tsx'` (결과 없음) |
| 실행 창에 「마지막 값 기억」이 없다 | `grep -rn 'localStorage' ui/src/components/run ui/src/pages/ScenarioRunsPage.tsx --exclude-dir=__tests__` (결과 없음) |
| UI에 비밀 값 입력 선례가 없다 | `grep -rn 'type="password"' ui/src` (결과 없음) |
| 응답 본문 크기·gzip 크기 | 스크래치 `size.py`(본문 30개에 `gzip.compress(x, 6)`) |
| 가짜 서버 pod 1,000개 · 720자리 한 도메인의 압축 원문 합 52,816,551 B(풀면 256,500,803 B) | 스크래치 Python — B1 plan 「사실 주장과 그 명령」 표의 같은 줄(가짜 서버 `State`를 고정 시계로 720번 불러 `gzip.compress(.., 6)` 길이를 더함) |
| DB 드라이버(sqlx-sqlite 0.8.6)의 행 버퍼 기본 50 | `grep -n 'row_channel_size' ~/.cargo/registry/src/*/sqlx-sqlite-0.8.6/src/options/mod.rs` |
