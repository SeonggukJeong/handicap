<div align="center">

# 🏇 Handicap

**QA는 드래그-드롭으로, 개발자는 YAML로 — 팀이 함께 만드는 오픈소스 부하 테스트 도구**

경마에서 *핸디캡*은 말마다 부담을 조정해 실력을 겨루게 하는 제도입니다.
Handicap도 시스템에 부하를 더해, 성능의 한계와 장애 징후를 확인합니다.

[![Release](https://img.shields.io/github/v/release/SeonggukJeong/handicap)](https://github.com/SeonggukJeong/handicap/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20ARM64%20%7C%20Ubuntu%20GUI%20%7C%20Linux%20%7C%20K8s-blue)
![Engine](https://img.shields.io/badge/engine-Rust-orange)
![UI](https://img.shields.io/badge/UI-TypeScript%20%2B%20React-3178c6)

[**⬇ 다운로드**](https://github.com/SeonggukJeong/handicap/releases/latest) ·
[특장점](#-다른-도구와-무엇이-다른가) ·
[환경별 설치](#-시작하기--환경별-설치-절차) ·
[5분 튜토리얼](#-5분-튜토리얼--첫-부하-테스트) ·
[공공기관 도입 체크리스트](#-공공기관사내망-도입-체크리스트)

</div>

![시나리오 목록 — 「경주 관전」·「회원·결제」 그룹으로 묶은 경마 서비스 시나리오와 이름·그룹 검색](docs/images/home.png)

---

## 왜 만들었나

부하 테스트는 시스템 오픈 전 반드시 거쳐야 하지만, 도구의 비용과 학습 곡선이 또 다른 장벽이 되곤 합니다.
Handicap은 경마에서 출발한 이름처럼, 실제 트래픽에 가까운 부하를 얹어 시스템이 감당할 수 있는 범위를 확인하도록 만들었습니다.

Handicap의 목표는 하나입니다 — **부하 테스트를 담당자 한 사람의 고통에서, 팀 전체의 일상적인 업무로 바꾸는 것.**

- **QA·운영 담당자**는 코드를 한 줄도 몰라도 화면에서 시나리오를 조립하고 실행합니다.
- **개발자**는 같은 시나리오를 YAML로 열어 편집하고, git으로 리뷰·버전 관리합니다.
- **기관**은 라이선스 비용 없이, 폐쇄망 안에서, PC 한 대로 시작해 필요한 만큼 확장합니다.

같은 고민을 하는 다른 조직·공공기관에도 도움이 되길 바라며 공개합니다.

> 설치 파일과 버전별 변경 내역은 [최신 릴리즈](https://github.com/SeonggukJeong/handicap/releases/latest) 페이지에 있습니다.

---

## ✨ 다른 도구와 무엇이 다른가

### 1. 하나의 시나리오, 두 개의 편집기 (양방향 동기화)

Handicap의 핵심 설계입니다. 시나리오는 하나의 모델이고, 두 가지 뷰로 편집합니다.

- **GUI 에디터** — 스텝을 드래그-드롭으로 배치하고, 폼으로 요청·검증·변수 추출을 편집합니다. 코드 지식이 필요 없습니다.
- **YAML 뷰** — 같은 시나리오가 사람이 읽을 수 있는 YAML로 표현됩니다. 개발자는 익숙한 방식으로 편집하고, git에 커밋해 코드 리뷰와 이력 관리를 합니다.

두 뷰는 **실시간 양방향 동기화**됩니다. QA가 화면에서 스텝을 추가하면 YAML에 반영되고, 개발자가 YAML을 고치면 화면이 갱신됩니다. "QA용 도구 따로, 개발자용 도구 따로"가 아니라 **한 팀이 한 시나리오를 공유**합니다.

![시나리오 에디터 — 준비 스텝(회원 로그인)과 본 스텝(경주 편성·출전마·배당률 조회), 배당률 조회 스텝의 상태 코드·본문 검사·실패 응답에서 모을 칸·응답 글자 인코딩 설정](docs/images/editor.png)

![경마 시나리오 YAML — 준비 스텝(setup)의 로그인과 토큰 추출, 경주 편성 조회 스텝](docs/images/yaml-view.png)

> 기존 도구와 비교하면 — 상용 도구의 스크립트 언어는 학습 장벽이 높고, JMeter는 GUI가 있지만 산출물(XML)을 사람이 읽기 어렵고, k6·Locust·Gatling은 처음부터 코드 작성이 기본입니다. GUI와 코드가 **같은 파일을 두고 왕복**하는 도구는 드뭅니다.

### 2. 설치 장벽이 사실상 없음

- **Windows / macOS / Ubuntu 데스크톱**: [릴리즈 페이지](https://github.com/SeonggukJeong/handicap/releases/latest)에서 설치 파일을 받아 실행하면 됩니다. 네이티브 앱 하나가 컨트롤러·워커·UI·DB를 전부 품고 있습니다.
- **서버(Linux)**: 바이너리 2개 + 정적 UI 폴더 1개. JVM도, Node도, 외부 DB도, 에이전트 설치도 필요 없습니다. DB는 SQLite가 내장되어 첫 실행 시 자동 생성·마이그레이션됩니다.
- 단일 실행 파일(portable exe)로도 빌드할 수 있어 **USB에 담아 옮기는 것**도 가능합니다.

### 3. 처음부터 한국어

UI 기본 언어는 한국어입니다. 번역기를 돌린 게 아니라 **한국어 사용자를 1차 사용자로 설계**했습니다(메시지 카탈로그 일원화, 입력 검증 오류까지 한국어 매핑, 전문 용어는 원어 병기 + 도움말 툴팁). 지표명·프로토콜명은 국제 표기를 유지해 부하 테스트를 처음 맡은 담당자도 문맥을 따라갈 수 있게 합니다.

### 4. Rust 엔진 — 가볍고, 정확하게 잰다

부하 생성 엔진은 Rust + 비동기 런타임(tokio)으로 작성됐습니다. 가상 사용자(VU)마다 OS 스레드를 만들지 않아 메모리 사용이 낮고, 레이턴시는 HDR 히스토그램으로 정밀 집계합니다.

실측 예 (v0.20.0, 2026-12-27, Apple M4 Pro, 1 KB 응답, 200 VU, 15초씩 세 번, 같은 PC의 지연 없는 응답 서버, 릴리즈 빌드 — [측정 절차와 조건](docs/dev/perf-bench.md)):

| 항목 | 수치 |
|---|---|
| 부하기 한 대 처리량 | **초당 90,667–91,020건** |
| 부하기 메모리 | 최대 37 MB |
| 컨트롤러 메모리 | 21–22 MB |

실제 처리량은 응답 크기, HTTPS 여부, 대상 서버의 응답 시간에 따라 달라집니다. 수 GB 힙 튜닝 없이, 사무용 PC 한 대로도 유의미한 부하를 만들 수 있습니다.

#### 그 숫자를 어떻게 믿나 — 측정 검증

부하 도구가 낸 숫자를 믿으려면 그 도구가 아닌 쪽의 기록이 있어야 합니다. `handicap-verify`는 Handicap의 집계 코드를 쓰지 않는 **정답 서버**를 따로 띄워 요청 하나하나를 직접 기록하고, Handicap 리포트의 값과 항목별로 맞댄 결과 보고서를 만듭니다.

- **건수는 차이 0일 때만 「일치」** — 요청 수·상태 코드별 수·오류 수·응답 시간 표본 수
- **응답 시간**(최소·평균·p50·p90·p95·p99)은 실측으로 정한 허용 폭 안일 때 「일치」. 허용 폭을 어떤 실측으로 정했는지, 판정하지 않는 칸이 무엇이고 왜인지도 보고서와 문서에 적습니다
- 시험 24개 — 고정·섞인 지연, 오류 응답, 큰 본문, 초당 도착 수 고정, 1ms 미만과 60초를 넘는 응답, 타임아웃, 반복·분기·동시 분기·준비 스텝이 든 시나리오, 리다이렉트, 부하기 여러 대, 유지 구간 기준, run 비교
- **내려받은 파일도 맞댑니다** — CSV·XLSX(비교 포함)의 숫자가 리포트와 같은지 봅니다
- 짧은 판은 CI마다, 그리고 Rust 코드를 고친 커밋마다 돌아 숫자가 틀어지면 그 자리에서 실패합니다

![측정 검증 결과 보고서 — 1282 / 1282 항목 일치, 시험별 조건·비교 항목 수·건수 차이·응답 시간 최대 차이·판정](docs/images/verify-report.png)

가장 최근 결과는 v0.20.0을 2026-12-26에 macOS(Apple Silicon)에서 돌린 것으로, 1,282개 항목이 모두 일치했습니다(위 화면). 예를 들어 고정 지연 시험은 요청 26,060건이 양쪽에서 같았고, 본문까지 p50은 정답 서버 22.111 ms · Handicap 22.735 ms였습니다(Handicap은 요청을 보내고 응답이 돌아오는 시간까지 재므로 조금 큽니다). **[보고서 원본](docs/measurement/2026-12-26-macos-v0.20.0/report.html)(내려받아 브라우저로 엽니다)과 [원자료](docs/measurement/2026-12-26-macos-v0.20.0/raw.json)를 저장소에 두었고**, 릴리즈마다 그 판의 `report.html`을 함께 올립니다. 같은 검사를 직접 다시 돌릴 수 있습니다:

```bash
just verify-measurement        # 릴리즈 빌드 + 전체 판(10분 안팎) → verify-report/<시각>/report.html
```

Windows에서는 릴리즈의 `handicap-verify_<버전>_windows-x86_64.zip`을 받아 같은 PC에서 돌고 있는 Handicap에 붙일 수 있습니다(허용 폭은 macOS에서 정한 값입니다). `just verify-tools`는 k6·JMeter도 같은 정답 서버에 돌려 함께 견줍니다. 무엇을 맞대고 무엇은 판정하지 않는지는 [측정 검증 문서](docs/dev/measurement-verification.md)에 있습니다.

### 5. 전문 도구 수준의 부하 모델

"동시 사용자 N명"만으로는 표현할 수 없는 시험을 GUI에서 설정합니다.

- **Closed-loop (VU 모델)** — 동시 사용자 수 고정 + 상승 시간. 여기에 **VU 곡선(단계별 증감)**으로 점진 증가·피크·감소를 설계할 수 있습니다.
- **Open-loop (도착률 모델)** — 초당 시나리오 반복 수(iter/s) 목표 또는 단계별 도착률 곡선을 지정합니다. 누적 도착 시각으로 요청을 스케줄링해 저레이트 램프도 실제 도착률에 맞게 유지하며, 동시 in-flight 상한과 드롭 수를 함께 확인합니다.
- **계단 시험 (포화점 찾기)** — 목표 부하를 `100 → 150 → 200 …`처럼 계단으로 올리며 **어느 부하에서 시스템이 무너지는지** 찾습니다. 목록은 도우미가 만들어 주고, 리포트가 계단마다 달성·지연·오류를 표로 정리해 포화 계단과 마지막 정상 계단을 판정합니다. 포화가 확인되거나 오류율·p99가 기준을 넘으면 **스스로 멈춥니다** — 운영에 가까운 환경을 시험할 때 무너진 시스템을 계속 두드리지 않습니다.
- **요청별로 양을 다르게 (흐름 나누기)** — 「목록만 보는 사용자」와 「구매까지 하는 사용자」처럼 시나리오를 여러 흐름으로 나누고, **요청마다 초당 몇 번 보낼지**를 시점별로 적습니다. 전체 RPS와 비율로 적어도 됩니다. 함께 만들 수 없는 숫자면 까닭을 알려 주고, 리포트가 요청마다 목표와 실제를 겹쳐 보여 줍니다.
- **유지 구간 기준 측정** — 고정 부하에 **상승 시간·앞부분 버림**을 두면 리포트와 SLO 판정을 부하가 다 올라온 뒤의 유지 구간만으로 냅니다(전체 구간 기준으로 바꿔 볼 수 있고, 그래프에 상승·버림 구간이 띠로 표시됩니다).
- **연결 방식** — 서버끼리 부르는 API라면 「연결 이어 쓰기」, 사용자가 브라우저나 앱으로 직접 붙는 서비스라면 「반복마다 새 연결」을 고릅니다. 실제로 새로 맺은 연결 수가 리포트에 나오고, 부하 PC의 포트가 모자랄 설정이면 실행 전에 알려 줍니다.
- **응답 시간 기준** — 「본문 다 받을 때까지」(기본)와 「헤더까지」를 함께 기록하고, 어느 쪽으로 요약·판정할지 run마다 고릅니다.
- **Think time** — 사용자 사고 시간을 run 전체 또는 스텝별로, 고정값/범위(시드 고정 재현 가능)로 부여.
- **타임아웃** — run 전역 + 스텝별 오버라이드, 연결(connect) 단계 전용 타임아웃 별도 설정(새 run은 기본 10초).
- **VU 사이징 도우미** — "목표 RPS를 내려면 VU가 몇 개 필요한가"를 직전 실행의 실측 RPS 기준으로 다이얼로그가 직접 권장합니다. 감이 아니라 측정으로 크기를 정합니다.

![실행 설정 — 동시 사용자·도착률 모델, 직전 실행 기준 크기 칩, 상승 시간·앞부분 버림, VU 사이징 도우미](docs/images/run-dialog.png)

요청별 목표 — 「발매 시작」부터 「경주 끝」까지 네 요청의 초당 횟수를 시점별로 적은 예입니다:

![실행 설정의 요청별 목표 — 시간에 따라 쌓인 요청별 초당 횟수 그림과, 시점마다 요청별 횟수를 적는 표](docs/images/run-mix.png)

계단 시험 리포트 — 300 iter/s까지 정상, 350 iter/s에서 포화를 확인하고 400 iter/s 계단 뒤 자동 정지한 예입니다. 계단 표는 CSV·XLSX·인쇄로도 내보냅니다:

![계단 시험 리포트 — 자동 정지 줄, 포화 계단 350 iter/s 판정, 계단 곡선과 계단별 달성·지연 표, 1초 계단 띠](docs/images/stair-report.png)

실행 중에는 「계단 진행」 패널이 지금 몇 계단째인지, 어느 계단이 왜 실패했는지, 다음 계단이 실패하면 멈춘다는 예고를 보여 줍니다:

![실행 중 계단 진행 패널 — 1–5 정상, 6계단 실패 이유(달성 92.2%, p99 56.4×)와 자동 정지 예고, 부하기 상태 줄](docs/images/stair-live.png)

### 6. 실무 시나리오를 그대로 옮기는 표현력

로그인 → 토큰 추출 → 인증 API 호출 같은 실제 업무 흐름을 그대로 만듭니다.

- **준비 스텝**: 로그인처럼 **본 스텝보다 먼저** 해 둘 요청을 준비 스텝에 둡니다. 실행 창에서 VU·슬롯마다 한 번씩, run 전체에서 한 번만, 데이터 한 행에 한 번씩 중에서 고릅니다. 같은 값으로 되풀이하게 되는 설정이면 줄이는 쪽이 미리 골라져 있습니다. 본 스텝만 반복되고, 준비 스텝은 리포트 요약·판정에서 빠져 따로 집계됩니다 — 「로그인 응답 시간이 섞여 평균이 흐려지는」 문제가 없습니다
- **응답 검증**: 검사를 적지 않으면 **400 이상(4xx·5xx)은 오류**로 셉니다. 기대하는 코드가 따로 있으면 「적은 코드만 통과」(`status: [200, 401]`), 상태 코드를 보지 않으려면 「보지 않음」(`status: any`)를 고릅니다
- **본문 검사**: 상태 코드가 200이어도 **본문 내용이 틀리면 실패**로 셉니다. JSON 경로의 값이나 본문 전체를 같음·포함·목록·정규식·크다/작다로 보고, 응답 글자가 UTF-8인지 EUC-KR인지는 자동으로 알아냅니다
- **실패 응답 코드 모으기**: 실패한 응답에서 코드와 메시지 칸을 골라 두면 리포트가 「E409 147건 — 발매가 마감된 경주입니다」처럼 코드별로 셉니다
- **변수 추출**: 응답 본문(JSONPath)·헤더·쿠키·상태코드에서 값을 뽑아 다음 스텝에 주입 (`{{token}}`)
- **추출 보조**: base64·JWT로 감싼 값은 풀어서 꺼내고, **문자열로 감싼 JSON**(`{"data":"{\"id\":7}"}`) 안쪽 경로(`$.data.id`)도 그대로 찾습니다. 응답에 값이 없을 때 쓸 **기본값**을 정해 둘 수 있습니다. 쓸 수 없는 JSON 경로는 적는 자리에서 바로 알려 줍니다
- **생성 변수**: 날짜(±오프셋·서식)·랜덤 정수·UUID·랜덤 문자열·**선택 배열**(목록에서 몇 개를 골라 JSON 배열로)을 반복마다, 또는 **요청마다** 새로 만들어 주입 — 에디터가 예시 값을 미리 보여줍니다
- **환경 분리**: `${BASE_URL}` 같은 환경 변수 세트를 dev/스테이징/운영별로 저장해 같은 시나리오를 재사용
- **제어 흐름**: 반복(loop) · **조건 반복**(「처리 중」 응답이면 잠시 쉬었다가 다시 보내기, 최대 횟수 지정) · 조건 분기(if/elif/else) · **동시 실행(parallel)** — 분기별 실행 횟수와 재시도 회차 분포까지 리포트에 집계 · **흐름 나누기(mix)** — 사용자마다 다른 일을 하게 하기
- **데이터 주입**: CSV/엑셀(XLSX) 업로드 → VU별 고정 / 순차 / 랜덤 / **1회성(unique, 중복 소비 방지)** 4가지 정책으로 바인딩. 계정 1만 개로 로그인 부하 테스트 같은 시나리오가 바로 됩니다.
- **세션 자동 관리**: VU마다 독립 쿠키 저장소 — 세션 인증도 토큰 인증도 별도 설정 없이 동작
- **HAR 가져오기**: 브라우저 개발자도구로 녹화한 트래픽(HAR)을 시나리오로 변환 — 녹화된 호스트를 환경 변수로 바꾸도록 안내까지
- **스텝 템플릿**: 자주 쓰는 스텝(예: 사내 SSO 로그인)을 템플릿으로 등록해 복사-삽입
- **공유 메모**: "이 시나리오는 스테이징 전용" 같은 주의점을 시나리오에 메모로 남겨 팀원에게 전달 — YAML에 함께 저장됩니다
- **시나리오 디버깅**: 에디터에서 **단발 테스트 실행** — 부하 없이 1회 실행해 실제 요청/응답 본문과 추출된 변수를 확인한 뒤 본 시험에 들어갑니다. 응답 값 줄을 누르면 그 값의 추출·조건이 바로 추가됩니다. 데이터셋 행을 물린 채로도 실행됩니다.

### 7. 시험 자체를 의심한다 — 신뢰도 점검 내장

부하 테스트에서 가장 위험한 것은 실패한 시험이 아니라 **믿으면 안 되는 결과를 믿는 것**입니다. Handicap은 이를 도구 차원에서 막습니다.

- **실행 전 preflight** — 공급되지 않는 변수, 응답 검증(assert) 부재 같은 "결과를 오염시키는 상태"를 에디터가 상시 신뢰도 칩으로 등급화하고, 문제가 있으면 실행 다이얼로그가 고칠 곳을 짚어줍니다.
- **해석 가능성 표시** — SLO 기준 없이 돌렸거나 결과를 그대로 믿기 어려운 run은 리포트에 그 사실이 함께 표시됩니다. 검사를 적지 않은 스텝도 4xx·5xx는 오류로 세므로, "에러 0"이 검증이 없어서 0인 경우가 생기지 않습니다.
- **응답 시간은 통과한 요청 기준** — 실패한 요청은 대개 빨리 끝나서, 섞어 계산하면 장애 중인 시스템이 오히려 빨라 보입니다. Handicap은 p50·p95·p99·평균을 통과한 요청만으로 계산하고, 실패한 요청·모든 요청 기준은 단추로 바꿔 볼 수 있게 합니다. 요청이 전부 실패한 run은 응답 시간 판정 기준을 통과시키지 않습니다.
- **부하 정직성** — 설정한 부하와 다르게 발사될 상황(워커 용량 부족 등)에서는 조용히 진행하지 않고, 실제 부하가 어떻게 달라지는지 설명한 뒤 확인을 받습니다.
- **부하기 상태** — 부하를 내는 PC의 처리 지연·CPU·메모리를 초마다 재서, 부하 PC가 버거웠던 구간이 있으면 실행 화면과 리포트에 알려 줍니다. 그 구간에 느려진 응답은 대상 서버가 아니라 부하 PC 탓일 수 있기 때문입니다. 여러 PC로 부하를 낼 때는 PC마다 다른 시계도 맞춰 기록하고, 보고가 늦은 PC가 있으면 표시합니다.
- **못 보낸 요청의 원인 구분** — 목표한 부하를 다 걸지 못했을 때, 그것이 **부하기의 동시 실행 한도(슬롯) 부족**인지, **대상 서버가 가끔 멈춘 것**인지, **시스템이 실제로 포화된 것**인지 리포트가 나눠 알려 줍니다. 부하기 탓인 버림을 시스템 포화로 오해하지 않게 합니다.

### 8. 리포트가 곧 결과 보고서

시험이 *도는 동안*에는 라이브 궤적(초당 요청·에러 흐름)으로 진행 상황을 확인합니다:

![경주 API 부하 테스트 실행 중 — VU·요청 수·RPS와 라이브 요청·에러 궤적](docs/images/live-run.png)

시험 종료 후 브라우저에서 바로 보는 리포트에 담기는 것:

- 1초 단위 시계열(RPS·에러·활성 VU, 평균·p95 응답 시간 — 스텝별 작은 그래프로도), HTTP 상태코드 분포
- **응답 시간 통계** — p50/p95/p99에 더해 최소·평균·최대·표준편차·p90을 스텝별·전체로. 1ms 미만은 µs로, 60초를 넘긴 응답은 「≥ 60,000」으로 정직하게 표시
- **요청 단계 분해** — DNS / 연결 / 서버 대기(TTFB) / 다운로드 구간별 시간 → "느린 게 네트워크인가 서버인가"를 리포트에서 판별
- **SLO 자동 판정** — "p95 ≤ 300 ms, 에러율 ≤ 1%" 같은 기준을 run에 걸어두면 결과에 **합격/불합격 배지**가 자동으로 붙습니다. 평균·최대 응답 시간과 p90·p99.9 같은 임의 백분위, 스텝별 기준도 걸 수 있고, 경계는 µs까지 정확히 비교합니다
- **한국어 핵심 인사이트** — "5xx가 응답의 1.5%", "에러의 64%가 특정 스텝에 몰림" 같은 요지를 리포트가 문장으로 요약합니다. 전송 실패는 연결 거부·연결 끊김·타임아웃·DNS 실패·TLS 실패·포트 고갈 등으로 **나눠 세고** 발생 시점 분석으로 원인 후보까지 짚습니다. 조언은 실질적일 때만 — 정상이면 조용합니다.
- **실패의 종류와 코드** — 스텝마다 본문 검사 실패·상태 코드 오류·타임아웃을 나눠 세고, 골라 둔 응답 코드별 건수와 메시지를 표로 보여 줍니다
- **요청별 목표와 실제** — 흐름을 나눈 시험이라면 요청마다 목표·실제·p95·오류를 한 시간축에 겹쳐 보고, 구간별 표와 목표와 달라진 까닭을 봅니다
- **계단 결과** — 계단 시험이라면 포화 계단 판정·계단 곡선·계단별 표·1초 계단 띠, 자동 정지했다면 언제 왜 멈췄는지가 맨 위에 한 줄로
- **Run 간 비교** — 개선 전/후 두 run을 나란히 비교. 화살표는 값이 늘었는지 줄었는지, 색은 좋아졌는지 나빠졌는지를 뜻합니다. 스텝별 통계까지 펼쳐 볼 수 있습니다
- **CSV/XLSX 내보내기** — 응답 시간 통계(ms 소수 3자리)와 비교 결과까지 엑셀로 받아 보고서에 첨부
- **A4 인쇄 보고서** — 종합 판정·단계별 표·응답 시간 통계·응답 속도 구간·그래프를 A4 쪽 단위로 정리해 바로 인쇄하거나 PDF로 저장. **이전·이후 비교 보고서**(표준판·요약판 1장)도 인쇄합니다 — 나아졌는지의 답, 핵심 지표 변화, 조건이 같은지 점검
- 전 기능이 **JSON API**로도 제공 — CI 파이프라인에서 판정 결과로 배포 게이트를 걸 수 있습니다

> 아래 라이브·리포트·비교 화면은 경주 API 예시를 로컬 mock 서버에 실행한 기능 소개용 캡처입니다. 처리량 벤치마크는 [별도 측정 절차](docs/dev/perf-bench.md)를 참고하세요.

![경주 API 실행 리포트 — 응답 시간 표본 단추, SLO 합격 판정(평균·p95·에러율·RPS), 핵심 인사이트, 연결 방식과 부하기 상태](docs/images/report.png)

요청별로 양을 다르게 보낸 시험은 요청마다 목표와 실제를 견줍니다:

![요청별 목표와 실제 — 마권 구매 요청의 목표·실제 초당 횟수, p95, 오류 막대와 요청별·구간별 결과 표](docs/images/mix-report.png)

실패한 요청은 무엇 때문에 실패했는지까지 나눠 봅니다:

![리포트의 스텝 표 — 본문 검사 실패와 상태 코드 검증 실패 건수, 실패 응답 코드별 건수와 메시지](docs/images/failure-codes.png)

서버를 튜닝한 뒤 같은 시험을 다시 돌리면, 비교 화면이 개선 폭을 색으로 보여줍니다:

![경주 API run 비교 — 두 실행의 p50·p90·p95·p99·평균·최소·최대·표준편차·RPS·에러율 차이와 스텝별 값](docs/images/compare.png)

같은 비교를 보고용 A4 문서로 인쇄하거나 PDF로 저장할 수 있습니다:

<img src="docs/images/print-compare.png" alt="이전·이후 비교 보고서 첫 쪽 — 비교 결과 「개선」, 조건이 같은지 점검, 핵심 지표별 변화와 막대" width="620">

#### 서버 쪽 지표도 같은 리포트에 — Jennifer 연동

부하를 건 쪽의 숫자만으로는 "그때 서버는 어땠나"를 답할 수 없습니다. 쿠버네티스용 Jennifer(APM)를 쓰고 있다면 「설정」에 주소와 토큰을 한 번 등록해 두고, 실행할 때 볼 도메인을 고르면 됩니다. Handicap이 run이 도는 동안 Jennifer Open API를 주기적으로 불러 원문을 run과 함께 저장하고, 리포트의 「Jennifer 지표」 절에 그립니다.

- 도메인별 **TPS·응답 시간·동시 사용자·CPU·힙·메모리** — Handicap이 보낸 초당 요청 수와 같은 시간축에 나란히
- **pod별 보기** — 합계·pod 평균선·최소–최대 띠에 더해, 가장 높은 pod 3개의 선이 자동으로 겹쳐지고 「pod 목록」에서 보고 싶은 pod를 직접 고릅니다
- **requests·limits 기준선** — 적어 둔 값이 점선으로 그려지고, 최고값이 limits의 몇 %였는지 숫자로 나옵니다
- APM 쪽 기록이 지워져도 시험 때의 서버 지표가 run 결과와 함께 남습니다. 연결을 등록하지 않으면 이 기능은 화면에 나타나지 않습니다

![리포트의 Jennifer 지표 절 — Handicap의 초당 요청 수 아래에 도메인의 TPS·CPU·힙·메모리 그래프, 튀는 pod 3개의 선, requests·limits 점선과 「limits의 76%」, pod 목록](docs/images/jennifer-report.png)

> 위 화면은 저장소의 가짜 Jennifer 서버(`scripts/fake-jennifer.py`)에 연결해 찍은 기능 소개용 캡처입니다. 도메인·pod 이름과 값은 실제 서비스의 것이 아닙니다.

> 본격 실시간 분석 대시보드는 의도적으로 뺐습니다 — 시험 *중* 깊은 관찰은 이미 쓰고 계신 APM이 더 잘합니다. Handicap은 실행 중엔 가벼운 라이브 궤적(과 계단 시험의 「계단 진행」 패널)까지만 보여주고, 시험 *후* 판정과 보고에 집중합니다.

### 9. PC 한 대에서 시작해, 필요한 만큼 확장

같은 시나리오 그대로, 배포 형태만 바꿉니다.

```
① 데스크톱 앱 / 단일 exe        →  담당자 PC 한 대 (에이전트·서버 불필요)
② LAN 분산 워커 풀              →  사무실 유휴 PC 여러 대를 묶어 부하 분산 (앱 버튼만으로도 구성)
③ Kubernetes (Helm 차트)        →  클러스터에서 멀티 워커 fan-out
```

**데스크톱 앱만으로 여러 PC 묶기** — 명령줄 없이 앱 버튼으로 분산 환경을 만듭니다. 서버로 쓸 PC에서 「모드 전환」 → **「서버로 열기」** 를 누르고 접속 코드를 복사한 뒤, 다른 PC의 앱에서 **「부하기로 접속」** 에 붙여넣으면 그 PC가 부하를 나눠 냅니다. 부하기 화면에서 연결 상태와 지금 실행 중인 시험을 보고, 「접속 끊기」로 언제든 빠질 수 있습니다.

<table>
<tr>
<td width="50%"><img src="docs/images/desktop-server.png" alt="서버 PC — 「서버로 열기」 뒤 부하기 PC 접속 코드와 이 PC도 부하 내기"></td>
<td width="50%"><img src="docs/images/desktop-worker.png" alt="부하기 PC — 접속 코드로 합류해 서버가 보낸 시험을 실행 중"></td>
</tr>
<tr>
<td align="center">서버 PC: 접속 코드 복사</td>
<td align="center">부하기 PC: 붙여넣고 접속 → 테스트 실행 중</td>
</tr>
</table>

LAN 풀은 워커 바이너리 **한 개**만 각 PC에 복사해 실행해도 자동 등록됩니다. 워커가 컨트롤러 쪽으로 접속하는 구조라 **워커 PC에 방화벽 인바운드를 열 필요가 없고**, 공유 토큰 인증·워커 대시보드(상태/용량/비우기/제외)·하트비트 기반 유령 워커 정리·**용량 초과 시 확인**(요청 부하가 워커 풀 용량을 넘으면 바로 실행하지 않고 줄여 진행할지, 그대로 실행할지, 부하기 용량을 바꿀지 묻기)까지 운영 기능이 갖춰져 있습니다.

### 10. 폐쇄망(air-gapped)에서 완결

공공기관·금융권의 망분리 환경을 처음부터 고려했습니다.

- 런타임 외부 의존이 **0** — 폐쇄망 반입물은 `controller` + `worker` 바이너리와 정적 UI 폴더뿐. Rust/Node/패키지 저장소가 폐쇄망 안에 필요 없습니다.
- CDN·외부 폰트·업데이트 체크·**텔레메트리 없음** — 외부로 아무것도 전송하지 않습니다. 모든 데이터는 로컬 SQLite 파일 하나에 저장됩니다.
- TLS는 rustls 내장 — 시스템 OpenSSL 설치도 불필요합니다.
- 트래픽 방향이 폐쇄망 친화적 — 부하는 아웃바운드, 워커→컨트롤러도 아웃바운드(다이얼), 기본 바인드는 `127.0.0.1`이라 웹 콘솔은 SSH 터널로 접근하면 **인바운드 방화벽 룰이 하나도 필요 없습니다**.

→ 상세 절차: [RHEL 폐쇄망 설치 매뉴얼](docs/dev/install-rhel-airgapped.md)

### 11. 반복 운영을 위한 장치들

- **시나리오 그룹** — 시나리오가 늘어나면 서비스·업무별 그룹으로 묶고, 이름·그룹으로 검색합니다. 여러 개를 체크해 한 번에 그룹을 정하고, 스케줄·모니터의 시나리오 선택 칸도 그룹별로 묶입니다
- **Run 프리셋** — 자주 쓰는 부하 설정(VU/시간/SLO)을 시나리오별로 저장
- **스케줄러 내장** — cron 표현식(+ 시간대 지정)으로 야간·주말 정기 부하 테스트를 자동 실행
- **Run 감시** — 시작 후 무진행/예상 종료 초과 run을 자동 실패 처리(stall 배지), 워커 이상 종료 시 사유가 run에 기록
- **운영 모니터 모드** — 부하 시험이 아니라 *평상시 감시*용입니다. 시나리오를 칸마다 주기적으로 한 번씩 실행해 정상·느림·실패를 상황판에 띄웁니다. 응답 조건(본문 값·상태 코드)으로 판정하고, 응답에서 고른 값(접속자 수 등)을 칸에 함께 보여 주며, 막대를 누르면 그 회차의 요청·응답 기록을 엽니다. 보드는 파일 하나로 내보내고 가져옵니다.
- **터미널 모니터 `handicap-tui`** — 같은 보드를 GUI 없이 터미널에서 띄웁니다. 브라우저를 새로 깔기 어려운 구형 Linux(glibc 2.27+)·Windows 상황실 PC용이고, 터미널 안에서 실패 원인 보기·칸 설정 고치기·지금 점검까지 됩니다. → [운영 매뉴얼](docs/dev/tui-monitor.md)

![운영 모니터 — 경마 서비스 상황판 6칸, 정상·느림·실패와 2분간의 응답 시간 막대](docs/images/monitor-board.png)

![터미널 모니터 handicap-tui — 같은 상황판을 터미널에서](docs/images/monitor-tui.png)

### 한눈에 비교

| | 상용 도구 (LoadRunner 등) | JMeter | k6 (OSS) | **Handicap** |
|---|---|---|---|---|
| 비용 | VU 수 기반 고가 라이선스 | 무료 | 무료 (클라우드는 유료) | **무료 (MIT)** |
| 시나리오 작성 | 전용 스크립트 (학습 장벽 높음) | GUI 트리 (산출물은 XML) | JavaScript 코드 | **드래그-드롭 GUI ↔ YAML 양방향** |
| 비개발자 진입장벽 | 높음 | 중간 | 높음 (코드 필수) | **낮음 (GUI만으로 완결)** |
| 런타임 요구 | 전용 설치 | JVM | 단일 바이너리 | **인스톨러 또는 바이너리 2개** |
| 부하 생성 리소스 | — | 스레드-per-VU (대규모 시 힙 튜닝) | 가벼움 (Go) | **가벼움 (Rust·async)** |
| 한국어 UI | — | 없음 | 없음 | **기본** |
| 폐쇄망 구축 | 라이선스 서버 등 부담 | 가능 | 가능 | **산출물 반입만으로 완결** |
| SLO 판정·run 비교 | 상용 분석 도구 | 플러그인 조합 | 임계값 + 외부 연동 | **내장 (배지·비교·XLSX)** |

*(비교는 각 도구의 일반적인 OSS/기본 구성 기준이며, 버전에 따라 다를 수 있습니다.)*

---

## 🏗 아키텍처

```mermaid
flowchart LR
    subgraph 사용자
      B[브라우저 · 데스크톱 앱]
    end
    subgraph Handicap
      C["컨트롤러 (Rust)<br/>REST API · 웹 UI 서빙 · SQLite 내장"]
      W1["워커 (Rust)"]
      W2["워커 (Rust)"]
    end
    T[(대상 시스템<br/>REST API)]

    B -->|"HTTP :8080"| C
    W1 -->|"gRPC 접속(워커가 다이얼)"| C
    W2 -->|"gRPC"| C
    W1 ==>|부하 트래픽| T
    W2 ==>|부하 트래픽| T
```

- **컨트롤러**: 시나리오/run/리포트를 관리하고 웹 UI를 서빙하는 단일 바이너리. 저장소는 내장 SQLite(파일 1개), 스키마 마이그레이션은 바이너리에 임베드되어 자동 적용.
- **워커**: 부하를 실제로 생성하는 단일 바이너리. 메트릭을 1초 윈도우로 사전 집계(HDR 히스토그램)해 전송하므로 고부하에서도 수집 오버헤드가 낮습니다. 실행 형태는 3가지 — 컨트롤러가 자동으로 띄우는 **subprocess**(단일 PC), 상시 대기 **LAN 풀**, **K8s Job**.
- **UI**: React + TypeScript. 컨트롤러가 정적 파일로 서빙하므로 별도 웹 서버가 필요 없습니다.

---

## 🚀 시작하기 — 환경별 설치 절차

### 어떤 방식을 고를까

| 상황 | 추천 경로 |
|---|---|
| Windows PC에서 바로 써보고 싶다 (QA 담당자) | [A. Windows 데스크톱 앱](#a-windows--데스크톱-앱-권장) |
| 설치 없이 USB로 들고 다니고 싶다 | [B. 단일 실행 파일](#b-windows--단일-실행-파일-포터블) |
| macOS에서 쓰고 싶다 | [C. macOS](#c-macos) |
| Ubuntu 데스크톱에서 GUI 앱으로 쓰고 싶다 | [D. Ubuntu 데스크톱 앱](#d-ubuntu--데스크톱-앱) |
| 부서 공용 서버(Linux)에 상주시키고 싶다 | [E. Linux 서버](#e-linux-rhel-계열-서버) |
| 인터넷이 안 되는 폐쇄망에 설치해야 한다 | [F. 폐쇄망](#f-폐쇄망air-gapped) |
| PC 한 대로는 부하가 부족하다 | [G. LAN 분산 워커 풀](#g-lan-분산-워커-풀) |
| K8s 클러스터가 있다 | [H. Kubernetes](#h-kubernetes-helm) |
| 상황실 PC에 GUI 없이 감시 화면을 띄우고 싶다 | [터미널 모니터 매뉴얼](docs/dev/tui-monitor.md) — 릴리즈의 `handicap-tui_<버전>_linux-x86_64.tar.gz` / `_windows-x86_64.zip` |

### A. Windows — 데스크톱 앱 (권장)

가장 쉬운 경로입니다. 빌드 도구가 전혀 필요 없습니다.

1. [최신 릴리즈](https://github.com/SeonggukJeong/handicap/releases/latest)에서 `Handicap_<버전>_x64-setup.exe`(NSIS) 또는 `.msi`를 내려받습니다.
2. 실행해 설치합니다.
   - **"Windows의 PC 보호" (SmartScreen) 경고가 뜨면**: 코드 서명이 없는 배포라 나타나는 정상 경고입니다. **"추가 정보" → "실행"**을 누르세요. (사내 배포 시 백신 allowlist 등록을 권장합니다.)
3. 시작 메뉴에서 **Handicap**을 실행하면 네이티브 창에 UI가 뜹니다. 컨트롤러·워커가 앱 안에 내장되어 있어 **별도 서버 없이 즉시 사용** 가능하며, 창을 닫으면 모든 프로세스가 함께 정리됩니다.

- 요구사항: Windows 10/11 (WebView2 런타임 — 최신 Windows에 기본 탑재, 없으면 [Microsoft Evergreen Bootstrapper](https://developer.microsoft.com/microsoft-edge/webview2/)로 설치)
- 데이터 위치: `%LOCALAPPDATA%\handicap\handicap.db` — 이 파일 하나가 전부입니다 (백업 = 복사)

### B. Windows — 단일 실행 파일 (포터블)

exe **한 파일**로 설치 없이 쓰는 방식입니다.

1. [최신 릴리즈](https://github.com/SeonggukJeong/handicap/releases/latest)에서 `Handicap_<버전>_x64-portable.exe`를 내려받습니다.
2. 아무 PC에나 복사해 더블클릭하면 브라우저가 자동으로 열립니다(포트 사용 중이면 빈 포트 자동 배정, `--no-open`으로 자동 열기 해제). SmartScreen 경고는 A와 동일하게 "추가 정보" → "실행".

직접 빌드하려면 (Visual Studio Build Tools + Rust + protoc + Node 필요):

```powershell
cd ui; pnpm install; pnpm build; cd ..
cargo build --release --features bundle
copy target\release\controller.exe handicap.exe
```

단계별 상세 절차·문제 해결표: **[단일 실행 파일 빌드 가이드](docs/dev/single-exe-build.md)**

> 이 모드는 컨트롤러와 워커가 한 PC에서 돌아 라이트한 부하에 적합합니다. 고부하는 G(LAN 풀)·H(K8s)로.

### C. macOS

**Apple Silicon 데스크톱 앱 (`.dmg`)** — Windows의 A와 같은 네이티브 앱입니다.

1. [최신 릴리즈](https://github.com/SeonggukJeong/handicap/releases/latest)에서 칩에 맞는 dmg를 내려받습니다.
   - Apple Silicon(M1~): `Handicap_<버전>_aarch64.dmg`
2. dmg를 열어 **Handicap.app**을 `/Applications`로 드래그합니다.
3. **"확인되지 않은 개발자" / "손상되었기 때문에 열 수 없습니다" 경고가 뜨면**: 코드 서명·공증(notarization)이 없는 배포라 Gatekeeper가 막는 정상 경고입니다. 아래 중 하나로 해제하세요.
   - 앱 아이콘 **우클릭 → "열기"** → 대화상자에서 다시 "열기" (첫 실행 1회만)
   - 또는 터미널에서 격리 속성 제거: `xattr -dr com.apple.quarantine /Applications/Handicap.app`

- 요구사항: Apple Silicon Mac, macOS 10.15+ (Tauri v2 기준. 앱 번들이 선언하는 최소 버전은 10.13이지만 실사용 검증은 최신 macOS에서만 했습니다.) WebView는 시스템 WebKit을 쓰므로 별도 설치가 필요 없습니다. Intel Mac용 빌드는 v0.10.1까지 제공하며 이후 릴리즈는 지원하지 않습니다.
- 데이터 위치: `~/Library/Application Support/handicap/handicap.db` — 이 파일 하나가 전부입니다 (백업 = 복사)

**직접 빌드 (단일 바이너리 / 브라우저 모드)**

```bash
# 사전 준비: Xcode CLT + Rust + protoc + pnpm
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
brew install protobuf just

# 단일 바이너리 빌드 & 실행
cd ui && pnpm install && pnpm build && cd ..
cargo build --release --features bundle
./target/release/controller        # 브라우저 자동 오픈
```

- 네이티브 앱(`.app`)을 직접 빌드하려면: `cargo install tauri-cli --version "^2" --locked` 후 `cd desktop && cargo tauri build --bundles app` → [Tauri 빌드 런북](docs/dev/tauri-desktop-build.md)

### D. Ubuntu — 데스크톱 앱

Ubuntu에서 브라우저 대신 네이티브 창으로 실행하는 패키지입니다(v0.10.1부터 제공).

1. [최신 릴리즈](https://github.com/SeonggukJeong/handicap/releases/latest)에서 `Handicap_<버전>_amd64.deb`를 내려받습니다.
2. 파일을 더블클릭해 App Center에서 설치한 뒤 앱 목록에서 **Handicap**을 실행합니다. 터미널 설치는 `sudo apt install ./Handicap_<버전>_amd64.deb`를 사용합니다.
3. 설치 파일 없이 쓰려면 `Handicap_<버전>_amd64.AppImage`를 내려받아 실행 권한을 켠 뒤 더블클릭합니다. AppImage 실행에 필요한 FUSE가 없다면 `sudo apt install libfuse2`(Ubuntu 24.04에서는 `libfuse2t64`)를 설치하세요.

- 요구사항: Ubuntu 22.04 이상, 64비트 x86. `.deb`는 WebKitGTK 런타임 의존성을 설치 과정에서 처리합니다.
- 데이터 위치: `~/.local/share/handicap/handicap.db` — 이 파일 하나가 전부입니다 (백업 = 복사).

### E. Linux (RHEL 계열) 서버

부서 공용 서버에 상주시키는 구성입니다. RHEL 10 기준 전체 절차(패키지 설치 → 빌드 → systemd 등록)는 **[RHEL 설치 매뉴얼](docs/dev/install-rhel.md)**에 있습니다. 요약:

```bash
# 1) 빌드 도구: gcc/make + protoc + Rust + Node≥20/pnpm  (OpenSSL dev 불필요 — rustls 내장)
sudo dnf install -y gcc gcc-c++ make pkgconf-pkg-config curl git
# protoc: EPEL의 protobuf-compiler 또는 GitHub 릴리스 zip
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y && . "$HOME/.cargo/env"

# 2) 빌드
cargo build --release -p handicap-controller --bin controller
cargo build --release -p handicap-worker     --bin worker
cd ui && pnpm install --frozen-lockfile && pnpm build && cd ..

# 3) 실행 (기본 바인드 127.0.0.1 — 외부 노출 없이 SSH 터널로 접근 권장)
./target/release/controller \
  --db /var/lib/handicap/handicap.db \
  --worker-bin ./target/release/worker \
  --ui-dir ui/dist
```

접속은 인바운드 포트를 열지 말고 SSH 로컬 포워딩을 권장합니다:

```bash
ssh -L 8080:127.0.0.1:8080 user@server   # 이후 브라우저에서 http://127.0.0.1:8080
```

### F. 폐쇄망(air-gapped)

핵심: **연결된 머신에서 빌드하고, 산출물 3개만 반입**합니다. 폐쇄망 안에는 Rust도 Node도 필요 없습니다.

```
target/release/controller    # 컨트롤러 바이너리
target/release/worker        # 워커 바이너리
ui/dist/                     # 정적 UI
```

```bash
# 폐쇄망 머신에서
/opt/handicap/controller \
  --db /var/lib/handicap/handicap.db \
  --worker-bin /opt/handicap/worker \
  --ui-dir /opt/handicap/ui-dist
# DB·스키마는 첫 실행 시 자동 생성 — 추가 반입물 없음
```

빌드 머신은 타겟과 같은 OS major·CPU 아키텍처를 권장합니다(glibc 호환). 사내 미러(Nexus/Artifactory)로 폐쇄망 내 빌드, 완전 오프라인 vendor 빌드, K8s 이미지 반입까지 포함한 전체 절차: **[폐쇄망 설치 매뉴얼](docs/dev/install-rhel-airgapped.md)**

### G. LAN 분산 워커 풀

사무실의 유휴 PC 여러 대를 부하 생성기로 묶습니다.

**앱 버튼으로 (설치판 데스크톱 앱, v0.15.0~)** — 명령줄이 필요 없습니다.

1. 서버로 쓸 PC의 앱 상단 **「모드 전환」** → **「서버로 열기」**. 서버 PC도 부하를 냅니다(「이 PC도 부하 내기」로 끌 수 있음).
2. 같은 화면의 **「부하기 PC 접속 코드」** 를 「복사」해 부하기 PC로 전달합니다.
3. 부하기 PC의 앱에서 「모드 전환」 → **「부하기로 접속」** 에 붙여넣고, 확인 창에서 서버 주소를 확인한 뒤 「접속」.
4. 첫 실행 때 OS 방화벽 창이 뜨면 서버 PC에서 「허용」을 누릅니다.

서버와 부하기는 **같은 버전의 앱**이어야 합니다. 「모드 전환」 화면은 macOS와 Windows(같은 대역 PC 2대)에서 확인했고, Linux 데스크톱에서는 아직 확인하지 못했습니다. 화면이 동작하지 않으면 아래 명령 방식을 쓰세요.

**명령으로 (서버·포터블 exe·스크립트 환경)** — 각 워커 PC에는 `worker` 바이너리 **한 개**만 있으면 됩니다(포터블 exe·데스크톱 앱 실행 파일도 같은 옵션으로 부하기가 됩니다 — 서버 화면의 「명령으로 붙이기」가 OS별 명령을 만들어 줍니다).

```bash
# 컨트롤러 PC (두 포트 모두 LAN에 바인드 + 공유 토큰)
./controller --worker-mode pool \
  --rest 0.0.0.0:8080 --grpc 0.0.0.0:8081 \
  --worker-token <공유_비밀_키> \
  --ui-dir ui/dist --db handicap.db

# 각 워커 PC (컨트롤러 쪽으로 접속하므로 워커 PC 방화벽 개방 불필요)
./worker --controller http://<컨트롤러_IP>:8081 \
  --token <공유_비밀_키> \
  --worker-id office-pc-1 \
  --capacity-vus 500
```

run을 발사하면 컨트롤러가 유휴 워커 전원에 부하를 자동 분배합니다(워커별 선언 용량 존중, water-fill). 웹 UI의 **워커** 대시보드에서 각 워커의 상태·용량·마지막 응답을 보고, 비우기(drain)·용량 조정·제외를 즉석에서 제어할 수 있습니다. 요청 부하가 풀 용량을 넘으면 바로 실행하지 않고, 줄여서 할지 그대로 할지 용량을 바꿀지 묻습니다.

운영 상세(하트비트 튜닝, 제어 상태 영속화, 보안 한계): **[LAN 분산 워커 런북](docs/dev/lan-workers.md)**

> 참고: 워커 인증 토큰은 현재 평문 gRPC로 전송되고, 부하기는 서버가 진짜인지 확인하지 않습니다(접근 통제용 토큰). **신뢰할 수 있는 LAN 내부 전용**으로 운영하세요. mTLS는 로드맵에 있습니다.
>
> 운영 팁: 부하기 **한 대라도 끊기면 run 전체가 중단**됩니다(일부 부하기만으로 계속하지 않음). 긴 시험이라면 부하기 PC의 절전을 꺼 두세요. 버전을 올릴 때는 서버와 **모든 부하기를 함께** 올리세요 — 옛 부하기가 하나라도 붙은 도착률·계단 run과, 부하기가 모르는 새 기능을 쓰는 run은 부하를 걸기 전에 막히고 어느 부하기 때문인지 알려 줍니다.

### H. Kubernetes (Helm)

```bash
# 로컬 검증 (kind)
just deploy-kind
kubectl -n handicap port-forward svc/handicap-handicap-controller 8080:8080
# → http://127.0.0.1:8080

# 정리
just kind-down
```

운영 클러스터에는 `deploy/helm/handicap` 차트를 `helm upgrade --install`로 배포합니다. 워커는 컨트롤러가 **K8s Indexed Job**으로 필요할 때만 띄우고, run이 끝나면 사라집니다(상시 워커 리소스 점유 없음). 폐쇄망 클러스터는 이미지 반입 + `pullPolicy: IfNotPresent` — [폐쇄망 매뉴얼 §6](docs/dev/install-rhel-airgapped.md) 참고.

---

## ⏱ 5분 튜토리얼 — 첫 부하 테스트

1. **시나리오 만들기** — 시나리오를 새로 만들고 HTTP 스텝을 추가합니다. 예를 들어 경마 서비스라면 경주 편성 조회 → 출전마·기수 조회 → 배당률 조회 순으로 API 흐름을 구성합니다.
2. **미리 확인** — **단발 테스트 실행**으로 부하 없이 1회 실행해 봅니다. 실제 요청과 응답 본문, 추출된 변수 값이 그대로 보이므로 시나리오가 맞는지 즉시 확인됩니다.
3. **부하 발사** — 실행 버튼을 누르면 Run 다이얼로그가 열립니다. 간단 모드에서 크기 칩(직전 실행 대비 0.5×/1×/2×)과 시간만 고르면 되고, 상세 모드에서 상승 시간·앞부분 버림·VU 곡선·도착률·계단 시험·요청별 목표·연결 방식·think time·SLO 기준까지 조정할 수 있습니다. 실행이 시작되면 라이브 궤적 차트로 진행 상황이 보입니다.
4. **리포트 확인** — 종료되면 리포트가 생성됩니다. 시계열 그래프, 스텝별 응답 시간 통계, 상태코드 분포, SLO 합격/불합격 배지, 핵심 인사이트를 확인하고, 필요하면 CSV/XLSX로 내보내거나 A4 보고서로 인쇄합니다.
5. **개선 후 재실험** — 서버를 튜닝하고 같은 프리셋으로 다시 실행한 뒤, **비교** 화면에서 두 run의 차이를 나란히 봅니다.

### 시나리오 YAML 맛보기

GUI에서 만든 시나리오는 이런 YAML이 됩니다 (반대로 이 YAML을 붙여 넣으면 GUI에 나타납니다). 예시는 준비 스텝에서 한 번 로그인해 토큰을 받고, 경주 편성에서 경주 ID를 추출해 출전마와 배당률 조회에 재사용합니다. 실행할 때 환경 변수 `BASE_URL`에 대상 서버 주소를 넣으면 됩니다:

```yaml
version: 1
name: 가을 대상경주 관전 부하 시나리오
variables:
  race_date: '2026-11-01'
  trace_id: {gen: uuid}       # 반복마다 새 값
setup:                        # 준비 스텝 — 본 스텝보다 먼저 실행, 요약·판정에서 빠짐
  steps:
    - id: 01HX0000000000000000000000
      name: 회원 로그인
      type: http
      request:
        method: POST
        url: "${BASE_URL}/api/login"   # 환경(dev/스테이징/운영)에서 주입
        body:
          json:
            member_id: "fan${vu_id}"
            password: "pass-1234"
      extract:
        - from: body
          var: token
          path: $.access_token
      assert:
        - status: 200
steps:                        # 본 스텝 — 실행 시간 동안 반복
  - id: 01HX0000000000000000000001
    name: 오늘의 경주 편성 조회
    type: http
    request:
      method: GET
      url: "${BASE_URL}/api/races?date={{race_date}}"
      headers:
        Authorization: "Bearer {{token}}"
        X-Trace-Id: "{{trace_id}}"
    extract:
      - from: body
        var: race_id
        path: $.races[0].id
    assert:
      - status: 200
  - id: 01HX0000000000000000000002
    name: 출전마·기수 정보 조회
    type: http
    request:
      method: GET
      url: "${BASE_URL}/api/races/{{race_id}}/entrants"
    assert:
      - status: 200
  - id: 01HX0000000000000000000003
    name: 실시간 배당률 조회
    type: http
    request:
      method: GET
      url: "${BASE_URL}/api/races/{{race_id}}/odds"
    assert:
      - status: 200
      - body:                 # 상태 코드가 200이어도 본문 내용이 틀리면 실패
          path: $.code
          op: eq
          value: "0000"
    failure_fields:           # 실패한 응답에서 이 칸을 모아 리포트에 코드별로 집계
      code: $.code
      message: $.message
```

### REST API로 자동화 (CI 연동)

모든 기능은 REST API로도 사용할 수 있어, 배포 파이프라인에 성능 게이트를 넣을 수 있습니다:

```bash
# run 생성 (SLO 기준 포함) → 종료 후 판정 조회
curl -X POST http://127.0.0.1:8080/api/runs \
  -H "Content-Type: application/json" \
  -d '{"scenario_id":"<id>","profile":{"vus":50,"duration_seconds":300,"criteria":{"max_p95_ms":300,"max_error_rate":0.01}},"env":{}}'

curl http://127.0.0.1:8080/api/runs/<run_id>           # status, SLO 판정(verdict.passed)
curl http://127.0.0.1:8080/api/runs/<run_id>/report    # 끝난 뒤: summary(p50/p95/p99·rps·errors), 스텝별 값
```

---

## 🏛 공공기관·사내망 도입 체크리스트

| 관점 | Handicap |
|---|---|
| 예산 | 라이선스 비용 없음. 부하 생성기도 유휴 PC 재활용 가능 |
| 망분리·폐쇄망 | 산출물 반입만으로 설치 완결, 외부 통신 0 ([절차](docs/dev/install-rhel-airgapped.md)) |
| 데이터 주권 | 모든 데이터가 로컬 SQLite 파일 1개. 외부 전송·텔레메트리 없음 |
| 네트워크 보안 | 기본 바인드 `127.0.0.1`(비노출), 부하·워커 트래픽 모두 아웃바운드, SSH 터널 접근 권장 |
| 담당자 교체 대응 | 한국어 GUI로 인수인계 부담 최소화 + 시나리오는 YAML로 문서화·버전 관리 |
| 감사·보고 | 리포트 XLSX 내보내기·A4 인쇄 보고서, SLO 판정 기록, run 이력 DB 보존 |
| 용량 산정 | 계단 시험으로 포화 지점을 수치로 확인 — 운영 보호용 자동 정지 내장 |
| 정기 점검 | 내장 cron 스케줄러로 야간·주기 시험 자동화 |

---

## 📌 정직하게 말하는 현재 한계

- **HTTP/REST 전용** — WebSocket·gRPC 부하는 아직 지원하지 않습니다 (로드맵).
- **실시간 관찰은 라이브 궤적 차트까지** — 실행 중 화면은 RPS·에러 흐름(계단 시험은 계단별 진행 상태) 수준입니다. 본격 실시간 분석 대시보드는 설계상 제외 — APM을 병행하세요.
- **LAN 워커 채널 암호화 없음** — 공유 토큰은 접근 통제용이며 평문 전송되고, 부하기는 서버를 인증하지 않습니다. 신뢰 LAN 전용, mTLS는 후속.
- **분산 실행은 전부 아니면 중단** — 부하기 한 대가 끊기면 run 전체가 멈춥니다(나머지로 계속하는 모드는 후속). 서버와 부하기는 같은 버전으로 맞춰야 합니다.
- **흐름을 나눈 시나리오는 운영 모니터에서 쓸 수 없음** — 부하 시험과 미리 실행에서만 됩니다.
- **Windows 인스톨러 코드 서명 없음** — SmartScreen 경고가 표시됩니다.
- **단일 컨트롤러** — HA 구성 미지원 (저장소의 PostgreSQL 전환과 함께 검토 예정).

---

## 📚 문서 지도

| 문서 | 내용 |
|---|---|
| [단일 실행 파일 빌드](docs/dev/single-exe-build.md) | Windows/macOS 포터블 exe 초보자용 절차 + 문제 해결 |
| [Tauri 데스크톱 빌드·릴리즈](docs/dev/tauri-desktop-build.md) | 데스크톱 앱 빌드, CI 릴리즈 절차 |
| [RHEL 설치](docs/dev/install-rhel.md) | Linux 서버 처음부터 빌드·실행 |
| [폐쇄망 설치](docs/dev/install-rhel-airgapped.md) | air-gapped/DMZ 반입 절차 3가지 경로 |
| [LAN 분산 워커 운영](docs/dev/lan-workers.md) | 앱 「모드 전환」·풀 구성·용량 가드·대시보드 제어·하트비트 |
| [터미널 모니터 운영](docs/dev/tui-monitor.md) | `handicap-tui` 설치·자동 시작·화면 읽는 법·키 |
| [용량 계획](docs/dev/capacity-planning.md) | 부하 규모별 하드웨어 산정 |
| [성능 벤치](docs/dev/perf-bench.md) | 엔진 처리량 측정 절차·이력 |
| [측정 검증](docs/dev/measurement-verification.md) | `handicap-verify` 쓰는 법, 허용 폭의 근거 실측, 판정하지 않는 칸 |
| [부하기 상태](docs/dev/worker-health.md) | 부하기 처리 지연·CPU를 재는 법과 「과부하」 판정 기준 |
| [측정 검증 결과](docs/measurement/) | 돌려서 얻은 결과 보고서와 원자료 보관 |
| [docs/adr/](docs/adr/) | 아키텍처 결정 기록 75건 (왜 이렇게 만들었는가) |

---

## 🛠 개발자 가이드 (기여·소스 빌드)

```bash
# 요구: rustup(rust-toolchain.toml의 고정 버전을 자동 설치) + protoc + just + Node≥20/pnpm
brew install protobuf just        # macOS 기준
just install-hooks                # 클론 후 1회 — pre-commit 게이트 설치

just build && just lint && just test          # Rust 워크스페이스
just ui-install && just ui-test               # UI

# 로컬 개발 실행 (핫 리로드)
just run-controller-with-ui                   # 단일 포트 8080
# 또는: 터미널 1) just run-controller  터미널 2) just ui-dev  → http://127.0.0.1:5173
```

- 저장소 구조: `crates/engine`(부하 엔진) · `crates/controller` · `crates/worker` · `crates/proto`(gRPC 정의) · `crates/tui`(터미널 모니터) · `crates/verify`(측정 검증) · `ui/`(React) · `desktop/`(Tauri 셸) · `deploy/helm`
- 설계 문서는 `docs/superpowers/specs/`, 결정 배경은 `docs/adr/`(MADR 포맷)에 있습니다.
- 이슈·PR 환영합니다. 버그 리포트에는 run 리포트 JSON과 컨트롤러 로그를 첨부해 주세요.

---

## 🗺 로드맵

WebSocket/gRPC 프로토콜 지원, LAN 워커 mTLS, PostgreSQL 저장소(HA), 리포트 심화 등이 검토·대기 중입니다. 상세: [docs/roadmap.md](docs/roadmap.md)

## 📄 라이선스

[MIT License](LICENSE) — 상업적 이용·수정·재배포·사내 개작 모두 자유롭습니다. 저작권 고지만 유지해 주세요. 도입 관련 문의는 이슈로 남겨주시면 됩니다.

---

<div align="center">

**Handicap** — 부하 테스트를 담당자 한 사람의 고통에서, 팀의 일상으로.

</div>
