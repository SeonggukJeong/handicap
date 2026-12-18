---
name: live-verify
description: Scaffold and tear down the handicap pre-merge live-verification stack — worktree-relative controller/worker binaries + a latency-configurable HTTP responder + an isolated SQLite DB + scenario/run creation — so Playwright or curl can exercise a UI/engine slice end-to-end against a real backend. Use before merging any slice that touches run creation, report parsing, or the load engine (the S-D gap: RTL fixtures give absent-not-null and miss server response-path bugs). Invoke via /live-verify or when a slice's plan reaches its live-verification step.
model: sonnet
---

# live-verify — 슬라이스 머지 전 라이브 검증 스택

> **모델: Sonnet 고정** (frontmatter `model: sonnet` — 해당 턴만 적용, 다음 프롬프트에 세션 모델로 복귀). 이 검증은 `browser_evaluate`/`browser_snapshot`·curl로 DOM/JSON을 **텍스트로 추출해 assertion**하는 절차적 작업이라 vision·고난도 추론이 없다(Sonnet이 thrash 안 함). Opus 주간 캡 절약용. **예외**: 렌더 결과를 *눈으로* 판정해야 하는 슬라이스(차트 렌더·레이아웃 깨짐, `browser_take_screenshot` 사용)에서만 그 검증 스텝을 Opus로.

RTL/`tsc -b`는 서버가 실제 보내는 `null`·응답 경로를 못 잡는다(S-D 함정: fixture가 `null`이 아니라 *absent*를 줌). 그래서 run 생성·리포트 파싱·엔진을 건드린 슬라이스는 **머지 전 실제 백엔드로 1회** 돌려야 한다. 이 스킬은 그 셋업/정리를 함정까지 포함해 표준화한다.

## 함정 요약 (이 스킬이 자동으로 피하는 것)
- **워크트리 자체 바이너리로** — 메인 체크아웃의 `…/handicap/target/debug/controller`는 다른 브랜치 stale일 수 있다. 워크트리 root에서 빌드 후 **상대경로** `./target/debug/controller`로(spawn되는 `target/debug/worker`도 cwd-상대).
- **응답 지연 ≥ ~50 ms responder** — localhost sub-ms면 `p50_ms==0`이라 사이징/phase/측정 경로가 0-가드에 걸려 폴백(Slice-5 함정). 50 ms sleep이 `p50>0` 보장.
- **응답기 모드** — 기본 keep-alive(`responder.py <port> <delay>`) = 일반·고RPS·성능 측정, 3번째 인자 `close`(`responder.py <port> <delay> close`) = 매 요청 새 연결(connection-timing·`reuse_ratio` 점검). `--body-bytes N`(본문 N바이트, 기본 `ok` 2바이트) · `--body-spread-ms M`(본문을 4조각으로 M ms에 걸쳐 씀 — 헤더는 먼저 보내므로 「헤더까지」≈지연, 「본문까지」≥지연+M; 둘 다 안 주면 지금과 바이트 동일) · `--body-file F`(파일 내용을 본문으로 — 여러 번 주면 요청마다 차례로 돌려 준다, `GET /__counts`가 파일별로 준 횟수를 JSON으로 답한다 — 그 요청은 세지 않음; 본문 검사 run의 오류 수를 응답기 기록과 대조할 때) · `--content-type T`(기본 `text/plain`).
- **HTTP/1.0(매 요청 새 연결) 응답기는 초당 1천여 건부터(1440 req/s에서 오류 1.2%·p99 14.7 s 실측) 연결 수립 병목으로 거짓 포화(오류·p99 폭증)를 만든다 — 성능 측정은 keep-alive로.**
- **격리 DB** `/tmp/<slug>.db` — 메인/다른 워크트리 DB에 안 붙게.
- **생성 응답을 파싱하지 말 것** — `POST /api/scenarios`·`/api/runs` 응답엔 멀티라인 `scenario_yaml`이 박혀 셸/`jq`/`python json`이 raw 개행으로 깨진다. **id는 `GET /api/scenarios/{id}/runs` 목록에서 재조회**하거나 curl→python 직결.
- **정리** — `.playwright-mcp/`와 repo 루트 png는 gitignore 안 됨 → 머지 전 삭제.

**US-anchored 척추 (user-path 슬라이스 필수)**: 검증 체크리스트는 spec의 `사용자 스토리 (US)` 블록을 척추로 구성 — 행마다 `US | 절차(클릭·curl·와이어) | 통과 신호`. "동작함"(200/렌더)이 아니라 **사용자 작업 재현**을 증명한다. 집계 리포트가 못 보는 것(실제 전송 헤더/폼, DOM 상태)은 와이어/DOM 실측으로(editor-dataset-testrun US1–4 선례). `US: N/A`·재현-블록 슬라이스는 해당 없음. 규약: `docs/dev/user-story-spine.md`.

## 1) 빌드 + 기동 (워크트리 root에서)
```bash
WT=/Users/sgj/develop/handicap/.claude/worktrees/<slug>   # 현재 워크트리
cd "$WT"
cargo build -p handicap-worker --bin worker && cargo build -p handicap-controller --bin controller
( [ -f ui/dist/index.html ] || (cd ui && pnpm build) )    # UI 슬라이스면 dist 최신화

rm -f /tmp/<slug>.db
python3 .claude/skills/live-verify/responder.py 9999 50 > /tmp/<slug>-responder.log 2>&1 &   # 포트 9999, 50ms
./target/debug/controller --db /tmp/<slug>.db --ui-dir ui/dist > /tmp/<slug>-controller.log 2>&1 &
sleep 2
curl -s -o /dev/null -w 'responder %{http_code}\n' http://127.0.0.1:9999/
curl -s -o /dev/null -w 'controller %{http_code}\n' http://127.0.0.1:8080/api/scenarios
```
> 포트가 안 비었으면 `lsof -nP -iTCP:8080 -sTCP:LISTEN`으로 리스너 PID → `lsof -a -p <PID> -d cwd -Fn`으로 어느 워크트리인지 본다(**macOS는 `ps -o cwd=` 미지원** — 조용히 오판). 이 repo 것이 아니면(예: 사용자의 `llama-server`) 죽이지 말고 `--rest 127.0.0.1:8099 --grpc 127.0.0.1:8098`로 옮긴다(`dev-doctor` 참조). 백엔드 검증 함정 전체(curl 응답 파싱·echo 타깃·RPS 판독·포트 고갈) → `docs/dev/live-verify-backend.md`.

## 2) 시나리오 + 완료 run 준비 (앵커·리포트가 필요하면)
```bash
printf 'version: 1\nname: lv\nsteps:\n  - id: 0123456789ABCDEFGHJKMNPQRS\n    type: http\n    name: ping\n    request:\n      method: GET\n      url: http://127.0.0.1:9999/\n' > /tmp/<slug>-scn.yaml
SID=$(jq -Rs '{yaml:.}' /tmp/<slug>-scn.yaml | curl -s -XPOST http://127.0.0.1:8080/api/scenarios -H 'content-type: application/json' -d @- | python3 -c 'import sys,json;print(json.load(sys.stdin)["id"])')
curl -s -XPOST http://127.0.0.1:8080/api/runs -H 'content-type: application/json' -d "{\"scenario_id\":\"$SID\",\"profile\":{\"vus\":5,\"duration_seconds\":5},\"env\":{}}" >/dev/null
# 완료 폴링 + 리포트(요청 id는 목록에서 재조회 — 생성 응답 파싱 금지)
RID=$(curl -s "http://127.0.0.1:8080/api/scenarios/$SID/runs" | python3 -c 'import sys,json;print(json.load(sys.stdin)["runs"][0]["id"])')
for i in $(seq 1 12); do S=$(curl -s "http://127.0.0.1:8080/api/runs/$RID" | python3 -c 'import sys,json;print(json.load(sys.stdin)["status"])'); echo "poll $i $S"; [ "$S" = completed ] && break; sleep 1; done
curl -s "http://127.0.0.1:8080/api/runs/$RID/report" | python3 -c 'import sys,json;s=json.load(sys.stdin)["summary"];print("rps",round(s["rps"],1),"p50",s["p50_ms"])'
```
> 페이로드 키: closed-loop=`profile:{vus,duration_seconds}`, open-loop=`{target_rps,max_in_flight,duration_seconds}`(vus 생략 가능), 곡선=`{vu_stages|stages,duration_seconds:0}`. summary 키=`count/errors/rps/p50_ms/p95_ms/p99_ms`.

## 3) Playwright (인라인 evaluate — 저장-경로 의존 회피)
- `http://127.0.0.1:8080`로 navigate. **`filename` 없는 `browser_evaluate`/`browser_snapshot`**으로 상태를 텍스트로 직접 추출(저장 png/yml은 고정-cwd로 가 ENOENT/잔류).
- React controlled input은 native setter: `Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,v); el.dispatchEvent(new Event('input',{bubbles:true}))`. **click과 단언은 별도 evaluate**(React 18 batching).
- 끝에 `browser_console_messages({level:'error'})`로 Zod 0 확인.
- **추가 Playwright-MCP 도구 함정** → `docs/dev/live-verify-playwright.md`: 스크린샷 cwd 고정(MCP temp 절대경로 저장 후 `Read`)·`browser_file_upload` repo-루트 제한·트랜지언트('복사됨' 류) 상태 단일-`browser_evaluate`·목업 PNG 대조. (`ui/CLAUDE.md`에서 이주 — UI 슬라이스 시각 검증 시 읽을 것.)

## 4) 정리 (머지 전 필수)
```bash
pkill -f "target/debug/controller --db /tmp/<slug>.db"; pkill -f "live-verify/responder.py 9999"   # 내가 띄운 것만 — `kill $(lsof -ti …)`는 클라이언트·브라우저 탭까지 죽인다
rm -f /tmp/<slug>.db /tmp/<slug>-*.log /tmp/<slug>-scn.yaml
rm -rf "$WT/.playwright-mcp"; rm -f "$WT"/*.png 2>/dev/null
git -C "$WT" status --porcelain   # 잔류 untracked 0 확인
```

워커가 느려졌는지(요청당 CPU, 기준 ref 대비)는 이 스킬이 아니라 `/perf-ab`.

`responder.py`는 이 스킬 디렉토리에 번들됨(`/perf-ab`도 이 파일을 쓴다 — 옮기거나 인자를 바꾸면 `perf-ab/perf_ab.py`도)(`python3 .claude/skills/live-verify/responder.py <port> <delay_ms> [close] [--body-bytes N] [--body-spread-ms M] [--body-file F …] [--content-type T]`).
