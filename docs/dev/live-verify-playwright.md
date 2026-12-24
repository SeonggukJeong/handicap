# 라이브 검증 — Playwright-MCP 운전법 (도구 메커니즘)

> 이 문서는 **`/live-verify` 할 때만** 읽으면 되는 Playwright-MCP *도구 자체의* 함정 모음이다 — UI 코드 지식과 무관한 순수 도구 메커니즘이라, `ui/` 작업마다 자동 로드되던 `ui/CLAUDE.md`에서 빼냈다(2026-06-28 최적화). UI 거동에 *결합된* 검증 노트("jsdom이 X를 못 잡으니 계약테스트 Y→Playwright Z 실측" 류)는 여전히 `ui/CLAUDE.md`에 인라인으로 남아 있다(그건 UI 짤 때 필요하므로).
>
> **참고**: 아래 "부하 페이싱·일반 라이브 검증" 섹션은 루트 `CLAUDE.md` "로컬 dev 실행 함정"에서 이주한 것(2026-06-28) — 루트엔 토픽 나열 포인터만 남겼다. 이 문서는 그 외에도 `ui/CLAUDE.md`에서 이주한 UI-슬라이스 시각 검증 함정을 담는다.

## 포트 선점 + stale dist = "마이그레이션 안 된 옛 UI 서빙" (design-system-editor 2026-07-04)

- **메인 체크아웃(`/Users/sgj/develop/handicap`)의 dev 컨트롤러가 8080을 선점하고 있으면, 내가 띄운 워크트리 컨트롤러는 bind 실패(또는 곧 죽고 그 자리를 stray가 차지)하고 브라우저는 *메인의 stale dist*를 받는다 — 마이그레이션한 컴포넌트가 옛 markup으로 렌더돼 "구현이 안 됐다"고 오진하게 된다** (포트 선점 footgun의 stale-dist 변종): 증상 = 소스·워크트리 dist는 새 코드(grep 확인)인데 브라우저 렌더는 옛 것. **결정적 진단**: `curl -s http://127.0.0.1:8080/ | grep -oE 'assets/index-[A-Za-z0-9_-]+\.js'`(서빙 중인 청크 해시) vs `grep -oE 'assets/index-…' ui/dist/index.html`(디스크 해시) — **불일치면 다른 dist를 서빙**. 누가 8080을 쥐었나: `lsof -ti :8080` → `lsof -a -p <PID> -d cwd`(cwd)·`ps -o command= -p <PID>`(args — `--db ./handicap.db` = 메인 dev; `--db /tmp/x.db` = 내 것). ⚠ `ps -o cwd= -p <PID>`는 macOS에서 헤더만 출력하는 버그 있음 → `lsof -a -p <PID> -d cwd` 사용. **회피(안전·비파괴)**: 메인 컨트롤러를 죽이지 말고 **전용 포트 + 절대 `--ui-dir`**로 내 스택을 띄운다 — `./target/debug/controller --db /tmp/x.db --rest 127.0.0.1:8090 --grpc 127.0.0.1:8091 --ui-dir "$PWD/ui/dist"` → Playwright는 `http://127.0.0.1:8090`(다른 origin이라 브라우저 캐시도 fresh). 상대 `--ui-dir ui/dist`는 컨트롤러 cwd 기준이라 드리프트 위험(위 청크 해시 불일치의 근원) → **절대경로**로 못박는다. 시나리오도 8090에 새로 만들어야(POST가 8080 stray로 가면 그 db에 생성됨).

## computed-style 실측 — live 객체 함정

- **`getComputedStyle(el)` 반환은 *live* CSSStyleDeclaration — 변수에 담아두고 포커스/상태를 바꾼 뒤 프로퍼티를 읽으면 *현재*(바뀐) 상태 값이 나온다** (design-system-variants 2026-07-16): focus ring 실측에서 `el.focus(); const cs = getComputedStyle(el); other.focus(); … cs.boxShadow`가 blur 상태 `"none"`을 반환해 거짓 FAIL. 측정 즉시 `String(getComputedStyle(el).boxShadow)`처럼 프리미티브로 고정하고, 요소 하나당 focus→읽기→blur를 한 흐름으로 끝낼 것.

## 스크린샷 경로 / MCP cwd 고정 (시각-충실도 슬라이스)

- **시각-충실도 슬라이스의 라이브 검증 스크린샷: Playwright-MCP cwd가 *삭제된* 과거 워크트리에 고정돼 상대/스크래치패드 경로가 ENOENT/access-denied** (rundialog-mockup-fidelity, 루트 "Playwright cwd 고정" 함정의 스크린샷 변형): `browser_take_screenshot`의 허용 루트는 MCP temp(`/var/folders/.../T/.playwright-mcp`)와 (죽었을 수 있는) 첫-기동 워크트리뿐 → 스크린샷은 **그 MCP temp 절대경로**로 저장 후 `Read`로 뷰. 목업 PNG 대조는 라이브 렌더 스크린샷 vs `docs/superpowers/mockups/*.png`를 둘 다 `Read`(vision)로 비교 — 의도적 잔존(번호 Section 배지·고정 footer 미니그래프·R9 사이징 도우미 카드는 목업이 단순화)은 미스매치 아님. **라이브 검증은 main dev 컨트롤러(8080) 안 죽이게 `--rest 8090 --grpc 8091`로**(소유 PID `lsof`+`ps -o cwd=` 확인 후 내 포트만 kill).

## 파일 업로드 루트 제한

- **Playwright MCP `browser_file_upload`는 repo 루트 밖 경로를 거부한다** (Slice 8c): 허용 루트는 `/Users/sgj/develop/handicap`(워크트리 포함) + `.playwright-mcp/`뿐 — `/tmp`의 파일은 `File access denied`. 브라우저 업로드 점검(데이터셋 등) 시 업로드 대상 파일을 repo 안(예: `.playwright-mcp/`)에 써둔 뒤 절대경로로 넘길 것.
- **`browser_run_code_unsafe` 안에서 `waitForEvent('filechooser')`+`setFiles`를 쓰면 업로드는 실제로 처리되는데 MCP는 `[File chooser]` 모달 상태로 남아 결과를 반환하지 않는다** (ops-monitor-export): 이어 `browser_file_upload`로 "풀면" 같은 파일이 **두 번** 올라가 의도치 않은 두 번째 가져오기(겹침 거부)가 일어났다. 숨은 `<input type=file>`이 있으면 파일 선택기를 열지 말고 `page.locator('input[type=file]').setInputFiles(<repo 안 절대경로>)`로 직접 넣는다(모달 없음·반복 가능). 대화창을 닫은 뒤 포커스 복귀를 재려면 그 전에 트리거 버튼을 `focus()`해 둘 것(직접 주입은 포커스를 옮기지 않는다).
  - **정정(editor-yaml-io 2026-06-29): 허용 루트는 *현재* 워크트리가 아니라 MCP 서버가 *처음 기동된* 워크트리 + MCP temp(`/var/folders/.../T/.playwright-mcp/`)에 고정된다** (MCP cwd 고정 footgun의 업로드판) — 다른 워크트리에서 검증하면 현재 워크트리의 `.playwright-mcp/`도 거부(`outside allowed roots. Allowed roots: …/T/.playwright-mcp, …/worktrees/<옛-워크트리>`). **회피: 업로드 픽스처를 MCP temp 디렉터리에 쓰고 그 절대경로로 `browser_file_upload`**(다운로드도 거기 떨어지니 같은 디렉터리). 그리고 **MCP가 file chooser를 자체 인터셉트**하므로 인라인 `page.once('filechooser', fc=>fc.setFiles())`보다 MCP가 우선 — 보이는 버튼을 `browser_click`한 뒤 `browser_file_upload`로 파일을 넘기는 게 정석(인라인 setFiles는 무시됨).
  - **회피 2 — 파일시스템 자체가 불필요한 주입 (har-host-env-hint 2026-07-28)**: 업로드가 클라이언트 read 경로(`FileReader`, HAR import 등)라면 단일 `browser_evaluate` 안에서 `const dt = new DataTransfer(); dt.items.add(new File([jsonString], 'x.har', {type:'application/json'})); input.files = dt.files; input.dispatchEvent(new Event('change', {bubbles:true}))`로 주입 — 루트 제한·chooser 인터셉트·픽스처 파일 생성을 통째로 우회하고 컴포넌트의 onChange→FileReader 경로는 그대로 실행된다(OS 파일선택 UI 자체는 미검증으로 남음 — US가 그 UI를 요구하면 부적합).

## 다운로드(File System Access / blob) 검증 — headless picker 함정

- **headless Chromium에서 `window.showSaveFilePicker`는 *함수로 존재*한다(localhost=secure context)** (editor-yaml-io): 그래서 picker-우선 다운로드 코드(`saveViaPicker`→실패 시 blob 폴백)를 헤드리스로 클릭하면 실 picker가 UI 없이 **hang**(`waitForEvent('download')` 타임아웃) — plan이 "headless엔 picker 부재"를 가정하면 어긋난다. **blob 폴백 경로(=air-gapped 실사용 경로)를 결정적으로 실측하려면 클릭 전에 `page.evaluate(()=>{ window.showSaveFilePicker=undefined })`로 picker를 지워** `saveViaPicker`가 즉시 false→`saveViaBlobUrl`(anchor download)로 떨어지게 한 뒤 `page.waitForEvent('download')`로 `suggestedFilename()`+`createReadStream()` 내용 검증. 실 picker.call(window) bound-call 자체는 헤드리스로 못 덮으니(non-Abort throw→blob 폴백이라 bound-this 버그조차 같은 결과로 흡수됨) real-Chrome nice-to-have(비차단).

## 라이브 검증 도중 src 편집(fold-in fix)은 HMR full-reload로 페이지 상태를 리셋한다

- **vite dev로 라이브 검증하다가 검증 대상 컴포넌트 src를 고치면(사용자 fold-in fix 흐름) HMR이 full-reload로 떨어져 클라이언트-only 페이지 상태가 초기화된다** (extract-var-name-visibility): `/scenarios/new`가 템플릿 피커로 되돌아가 이전에 구성한 시나리오/변수/선택이 증발 — 이전 툴 호출에서 잡아둔 ref/좌표도 전부 무효. 편집 후 재검증은 **셋업(템플릿 선택→변수 추가→필드 fill)부터 다시 구동**하고, fresh `browser_snapshot`으로 ref를 재취득할 것(오류가 아니라 정상 리로드 — "구현이 사라졌다" 오진 금지).

## 스크롤-닫힘 popover + ESC 레이어링 판정 (pick-random-tooltip 2026-10-18)

- **합성 `browser_evaluate`에서 `scrollIntoView` 뒤 연 fixed popover(HelpTip·VarUsagePopover)는 늦은 scroll 이벤트로 *설계대로* 닫힐 수 있다 → 이어 누른 ESC가 모달까지 닫아 "ESC 레이어링 결함"처럼 보인다** (첫 시도 1회 관측, 동일 이력 재현 4/4 정상): 결함 판정 전에 `browser_click`(실클릭)으로 열고 **ESC 직전 `[role=note]` 존재를 별도 evaluate로 확인**한 뒤 `browser_press_key`. 짝: RunDialog는 `role=dialog` 없는 인라인이라 `[role=dialog]` 스코프 쿼리가 null — document 레벨로 찾을 것.

## 트랜지언트 상태는 단일 `browser_evaluate`로

- **트랜지언트 UI 상태(예: '복사됨' 1.5s 후 복귀)는 Playwright MCP 툴 호출 *사이*로 못 잡는다** (본문 뷰어 수동검증): `browser_click` → `browser_snapshot`을 별도 호출로 쪼개면 inter-call 지연이 revert 윈도우를 넘겨 이미 되돌아온 값을 본다. **단일 `browser_evaluate`** 안에서 `el.click()` → `await sleep(150)`(writeText microtask+React 렌더) → label 확인 → `await sleep(1700)` → revert 확인까지 한 번에. clipboard 검증도 같은 evaluate에서 `navigator.clipboard.readText()`(localhost=secure context라 허용).

## 부하 페이싱·일반 라이브 검증 (루트 CLAUDE.md에서 이주)

- UI 라운드트립은 Playwright — `browser_take_screenshot` 상대경로 파일은 **repo 루트**, `browser_snapshot`은 `.playwright-mcp/*.yml`에 떨어지고 **둘 다 gitignore 안 됨** → 머지 전 `rm -rf .playwright-mcp` + 루트 png 정리(안 하면 worktree 머지 시 untracked 잔류). **함정: Playwright MCP 서버의 cwd는 그 서버가 처음 기동된 워크트리에 고정된다 — 이전 세션의(삭제됐을 수 있는) 워크트리일 수 있다** (phase-breakdown): 그래서 `filename:` 상대 저장은 *현재* 워크트리가 아니라 그 고정-cwd로 가고(삭제됐으면 `ENOENT`), 위 "현재 디렉터리 정리"가 못 잡는다(역으로 현재 워크트리는 안 더럽혀질 수도). **라이브 검증은 `filename` 없는 인라인 `browser_snapshot`/`browser_evaluate`로** — 페이지 상태를 텍스트로 직접 뽑는 게 저장-경로 의존 없이 결정적이다(이번엔 step 테이블 헤더/셀을 `browser_evaluate`로 추출해 다운로드 컬럼 유무를 검증). **React controlled input은 `browser_type`이 아니라 evaluate 안에서 native setter로**: `Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el, v)` + `el.dispatchEvent(new Event('input',{bubbles:true}))` (U3 라이브 검증). **같은 evaluate 안에서 `el.click()` 직후 DOM을 읽으면 React 렌더 *전* 상태를 본다**(React 18 batching) — 클릭과 단언을 별도 evaluate 호출로 분리. **특히 접이식 섹션을 토글한 *같은* evaluate에서 `document.body.innerText`로 그 안의 힌트/배지 존재를 판정하면 아직 렌더 전이라 *거짓 부재*가 나온다**(think-time-defaults: 타이밍 섹션 토글+상속 힌트 읽기를 한 호출에 묶어 "기능이 안 붙었다"로 오진 → 별도 evaluate에서 정상 확인). 힌트가 접힌 섹션 안에 산다면 "펼치기"와 "읽기"는 반드시 두 호출. **`browser_console_messages({all:true})`는 cross-session 버퍼를 돌려준다** (lan-l7 라이브): MCP 서버가 세션을 넘어 살아 있어 *이전 세션*의 stale 메시지(예: 컨트롤러가 죽었던 때의 `ERR_CONNECTION_REFUSED` 수백 개)가 섞여 나와 "라이브 실패"로 오인하게 한다 — 이번 슬라이스의 Zod-0 체크는 `all` 없이(현재 navigation만) 보고, fresh `browser_navigate` 직후 확인할 것. CONNECTION_REFUSED 같은 *네트워크-리소스* 에러는 Zod/앱 에러가 아니다(controller `curl 200`으로 살아있음 교차확인). **stale 판별 신호(dataset-preview-optin 2026-07-16)**: `all:true`가 돌려준 에러들이 *이 슬라이스가 폐기한 옛 상수*(예: `limit=50` — 새 기본은 10)나 *현재 격리 DB에 없는 리소스 id*를 담고 있으면 확실히 이전 세션 잔재다 — `all:false`가 현재-세션 0을 확증하면 PASS.

## 에디터 held-drag 검증 (editor-reparent-dnd 2026-07-02)

- **상대 URL fixture는 "시나리오 문제 N건" 검증 배너를 만들고, 이 배너가 *늦게* 렌더되며 아웃라인을 ~200px 밀어낸다** — 별도 툴 호출에서 미리 추출해 둔 행 좌표가 드래그 도중 무효화되어 엉뚱한(합법인) 행을 잡거나 엉뚱한 밴드에 드롭된다(재현: s1 드래그가 L1↔I1 재정렬/P.branch_0 착지로 둔갑). 회피 3종 세트: ① fixture URL은 절대(`http://127.0.0.1:9999/...`)로 만들어 배너 자체를 제거 ② 좌표 추출→드래그→검증을 **단일 `browser_run_code_unsafe`** 안에서 ③ 드래그 전 레이아웃 안정 대기(행 rect 스냅샷 2회 연속 일치까지 폴링).
- **dnd-kit PointerSensor 활성화 플레이크**: `mouse.down` 직후 바로 `mouse.move`하면 드래그가 활성화되지 않을 수 있다(한 세션 1회 재현 — 샘플이 전부 idle 상태로 나와 "불법이라 제외"로 오독할 뻔). down→move 사이 ~100ms 대기 + `document.querySelector('[aria-pressed="true"]')` 프로브로 **활성화를 단언한 뒤** 판정 샘플을 신뢰할 것. mid-drag 상태 프로브는 소스 wrapper `[class*="opacity-0"]` 존재(드래그 생존)·인디케이터 `[class*="border-t-accent-500"],[class*="border-b-accent-500"]`·밴드 하이라이트 `[class*="bg-accent-50/60"]` 카운트 + **드래그 전 baseline 샘플**(대시보드에 상시 존재하는 border-dashed류 오염 제거)이 결정적이다.

## Monaco(YAML 모달) 자동화 (scenario-delete-name-sync 2026-07-03)

- **멀티라인 `document.execCommand('insertText')`는 Monaco auto-indent를 타서 라인마다 들여쓰기가 복리로 붕괴**(YAML 파싱 실패 → 커밋 안 됨 — 첫 N줄만 확인하면 못 본다, 전체 라인 덤프로 검증). **`{`로 시작하는 삽입은 auto-closing bracket이 잉여 `}` 1개를 덧붙인다**(brace 불균형 → "Unexpected flow-map-end token"). 회피: **한 줄 flow-style YAML**(`{version: 1, name: x, steps: [{...}]}`)로 전체 교체(개행 0 = auto-indent 원천 회피) 후 `ControlOrMeta+End`+`Backspace`로 끝 잉여 문자 제거. 삽입 전 `.monaco-editor .view-lines` 클릭(hidden textarea는 view-line이 포인터 가로챔) + `ControlOrMeta+a`.
- **YAML 모달 편집은 디바운스 300ms 후 `commitPendingYaml`로 *모달 닫기 없이* 라이브 커밋된다**(`MonacoYamlView.tsx`) — 헤더/브레드크럼 즉시-갱신 단언은 모달 열린 채 ~500ms 대기로 충분. 파싱 실패 시 커밋되지 않고 pendingYamlText가 남아 재오픈 시 깨진 버퍼가 그대로 보인다("시나리오 문제 N건" 배너 = 제품 정상 동작, 자동화 아티팩트와 구분할 것). 모달 내 키보드 Cmd+Z undo는 안 먹을 수 있다.

## 뷰포트-고정(내부 스크롤) 레이아웃 실측 (editor-space-qol 2026-07-03)

- **뷰포트에 고정되고 내부에서 스크롤되는 컨테이너(예: '스텝 넓게 보기' 와이드 셀 `max-h-[calc(100vh-16rem)]`)의 '페이지가 안 커진다' 검증은 *캡된 셀의* `getBoundingClientRect().height`로 판정 — `document.documentElement.scrollHeight`는 오염된다**: 상대/빈-URL fixture는 '시나리오 문제 N건' amber 검증 배너(스텝 수에 비례, 24스텝 = ~622px)를 그리드 *위에* 렌더해 페이지 높이를 수백 px 부풀린다(page overflow가 레이아웃 결함처럼 보임). 실제 셀은 정상적으로 뷰포트 캡돼 내부 스크롤(`scroller.scrollHeight > clientHeight`)한다 → 셀 rect 높이가 `calc(100vh-오프셋)`와 일치하고 스텝 수에 불변인지, 그리고 같은 시나리오에서 wide-ON page height ≤ wide-OFF page height인지(더 커지지 않음)를 본다. 배너를 없애려면 fixture URL을 절대(`http://127.0.0.1:.../x`)로. (배너 자체 footgun은 위 held-drag 섹션.)

## yamlError 편집 게이트 라이브 검증 (editor-gate-errpct-fixes 2026-07-04)

- **깨진 YAML(`yamlError`) 상태를 만들려면 Monaco 모달에 `x: y: z`(멀티콜론 매핑 — brackets/braces가 없어 auto-close 회피, 한 줄이라 auto-indent 오염도 0)를 select-all 후 타이핑**: `.monaco-editor .view-lines` 클릭→`ControlOrMeta+a`→`Delete`→`type('x: y: z')`→`waitForTimeout(700)`(디바운스 300ms 후 `commitPendingYaml`이 parse 실패로 `yamlError` 설정). 순수 UI라 백엔드 불필요 — `pnpm exec vite --port 5199 --strictPort` dev 서버 + `localhost`(vite는 IPv6 `[::1]`만 바인드) navigate로 충분.
- **브라우저는 store(`useScenarioEditor`)를 window에 안 노출** → R1 store no-op은 직접 못 읽고 **outline 라벨 + block-notice 배너 지속으로 프록시 검증**: Inspector name 입력을 native setter(`Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,'HACKED')`+`input`/`change`/`blur` dispatch)로 "HACKED"로 편집 후 별도 evaluate에서 (a) 아웃라인 행 `[role=option]` aria-label 불변(=`model.name` 미변이=게이트 no-op) (b) 편집차단 배너 지속(=`yamlError` 미클리어 = 이 슬라이스가 고친 **버그 시그니처**의 부재)을 단언. 로컬 draft 입력값은 "HACKED"로 보여도 model은 불변(commit-on-blur draft라 정상).
- **연필(R2)은 `/scenarios/new`(ScenarioNewPage=plain name Input, 연필 없음)엔 없고 저장 시나리오 `ScenarioEditPage`(`/scenarios/{id}`)에만 렌더**(aria `시나리오 이름 편집`) — 메인 dev 컨트롤러(8080)의 기존 시나리오를 전용포트 Vite dev로 로드해 read-only 검증(YAML을 깨도 저장 안 하면 DB 무변경). native `disabled` 드래그 무이동은 disabled 핸들에 `page.mouse.down→move(+80px)→up` 후 row `getBoundingClientRect().y` delta 0 + `[aria-pressed="true"]` 미발생(dnd-kit 미활성)으로 실측(disabled 버튼은 pointer 이벤트 미수신). 콘솔 `favicon.ico` 404는 네트워크 리소스라 앱 에러 아님(Zod/getSnapshot/key 경고 0이 진짜 clean 신호).

## RunDialog 라디오 타일·라벨 겹침 스코핑 (open-loop-rate-labels 2026-07-12)

- **RunDialog 부하모델 타일 radio는 `<label>` 요소가 아니라 `label:has-text(...)` 셀렉터가 미매치하고, accname도 `aria-label`이 아니라 `input.labels[0]`에서 온다** — evaluate 안에서 `input[type=radio]`를 모아 `labels[0].textContent`로 이름을 뽑아 `.click()`. 카피 개명으로 타일 제목·입력 라벨·HelpTip이 같은 단어("도착률")를 공유하면 전체-input 스캔의 첫 매치가 radio일 수 있다 — **값 입력 대상은 `input[type="number"]`로 스코프**하고, 정확 라벨은 공백 유무로 구분(타일 "도착률 (초당 반복)" vs 입력 "도착률(초당 반복)" — ko 표 #13/#9의 의도적 구분·RTL 정규식 tightening과 같은 트릭). 다이얼로그 제출 버튼("실행하기")도 `[role="dialog"]` 스코프 셀렉터가 미매치할 수 있어 evaluate에서 텍스트 정확일치로 찾는 게 결정적.

## 칸 전체가 label인 라디오는 제목 글을 눌러 고른다 (connection-mode B 2026-12-25)

- **「연결 방식」 칸은 label이 라디오를 덮어, Playwright가 라디오를 직접 누르면(`getByRole("radio").click()`) 「다른 요소가 클릭을 가로챔」으로 30초 뒤 실패한다** — 결함이 아니다(사람은 label을 누른다). 제목 글을 `getByText(...)`로 누르고, 빈 곳까지 눌리는지는 칸 안쪽 모서리의 `document.elementFromPoint`가 `LABEL`인지로 본다. 스크립트 첫 줄에 `page.setDefaultTimeout(5000)`을 두면 못 찾을 때 빨리 멈춘다.

## useBlocker/beforeunload 이탈 가드 검증 (unsaved-changes-guard 2026-07-12)

- **차단된 내비게이션에서 `browser_navigate_back`(=page.goBack)은 "waiting for navigation until commit" 60s 타임아웃으로 끝난다 — 이게 차단 *성공*의 정상 신호다**(에러로 오진 금지: useBlocker가 POP을 막아 commit할 내비게이션이 없다). 검증은 goBack 대신 `browser_evaluate`로 `history.back()`(즉시 반환) 발사 후 **별도 evaluate**에서 모달 존재/URL 잔류 단언.
- **cross-document back은 라우터 blocker가 아니라 beforeunload가 잡는다**: `browser_navigate`(page.goto)는 풀 로드 = 새 문서라, 그 직후 back은 이전 *문서*로의 언로드 → dirty면 네이티브 beforeunload 다이얼로그가 뜬다(MCP가 "Modal state: beforeunload dialog"로 표면화 → `browser_handle_dialog`). useBlocker의 POP 차단을 실측하려면 **same-document 히스토리**가 필요 — SPA 링크 체인(헤더/목록 링크 클릭으로 엔트리 축적) 후 `history.back()`. 둘 다 "가드 동작"이지만 발동 레이어가 다르다.
- **beforeunload 실측은 비동기 스케줄 후 handle**: `browser_evaluate`로 `setTimeout(()=>location.reload(),100)`(evaluate가 다이얼로그 전에 반환) → 다음 툴 호출의 Modal state 보고를 `browser_handle_dialog(accept:…)`로 처리. accept=true면 reload 진행(dirty 데이터 소실 확인 가능), false면 잔류. clean 상태 대조군은 같은 스케줄-reload가 무다이얼로그로 통과하는지로.

## 클라-only 에디터 검증 — 동명 버튼·vite proxy 500 (editor-var-conflict-quickadd 2026-07-12)

- **동명 버튼을 페이지-wide 스캔으로 클릭하지 말 것**: 변수 패널 하단 "추가"와 테스트 패널 환경변수 "추가"가 같은 텍스트라 `[...querySelectorAll('button')].filter(t==='추가')`의 last-match `.click()`이 엉뚱한 버튼을 잡고도 `clicked:true`로 성공처럼 보인다(패널 상태 무변화가 유일한 신호 — 별도 evaluate 재검증으로만 발견). 앵커 요소(예: `input[placeholder="new_var"]`)에서 `parentElement`를 타고 올라가며 같은 컨테이너 안의 버튼을 찾아 클릭.
- **백엔드 없는 클라-only 검증(`pnpm dev` 단독)에서 `/api/*`는 CONNECTION_REFUSED가 아니라 vite proxy가 500으로 표면화**: 콘솔 `Failed to load resource: 500 (/api/environments)`는 네트워크 리소스 에러(앱/Zod 에러 아님) — favicon 404와 같은 부류로 취급하고, 진짜 clean 신호는 Zod/React/getSnapshot 에러 0.

## MCP 백엔드가 멈췄을 때 (pair-input-blur-commit 2026-07-20)

`browser_navigate`가 **`about:blank`조차** `TimeoutError: browserBackend.callTool: Timeout 60000ms exceeded`로 3연발 실패하면 페이지·서버 문제가 아니라 **이전 세션의 자동화 Chrome이 프로필 락을 쥔 채 살아 있는** 경우다. 진단·복구:

```bash
pgrep -fl "ms-playwright-mcp/mcp-chrome"   # user-data-dir에 mcp-chrome-*이 박힌 Chrome = 자동화용(사용자 실제 브라우저 아님)
pgrep -fl "playwright-mcp"                 # MCP 서버 인스턴스가 2개 이상이면 그중 하나가 그 브라우저를 물고 있다
kill <그 Chrome PID>                        # 헬퍼 프로세스는 따라 죽는다. MCP 서버는 죽이지 말 것(툴 연결이 끊긴다)
```
그 다음 `browser_navigate`는 한 번 `Target page, context or browser has been closed`로 실패하고 **두 번째 호출에서 새 브라우저로 정상 기동**한다(1회 재시도를 실패로 읽지 말 것). 죽이기 전 `--user-data-dir`를 반드시 확인 — `ms-playwright-mcp/`가 아니면 사용자 실제 Chrome이므로 건드리지 않는다.

## FlowOutline 행 활성화(상세 모달 열기)의 두 함정

- **행 활성화는 `버튼 바깥` 클릭에서만 발화한다** (`FlowOutline.tsx:294` — `if (!(target).closest("button")) view?.onActivate?.(step.id)`). 스텝 이름 칩이 `<button>`이라 그걸 클릭하면 **선택만 되고 모달은 안 열린다**. `wideOpen && detailOpen && selectedStepId !== null`에서 `detailOpen`만 false로 남아 "왜 안 열리지"가 된다.
- **행이 뷰포트 밖일 수 있다** — `getBoundingClientRect()`가 `y: -162` 같은 음수면 `page.mouse.click(x, y)`는 엉뚱한 곳을 친다(조용히 아무 일도 안 일어남). 좌표 클릭 대신 **locator 클릭 + `position` 오프셋**(`locator.click({position:{x,y}})`)을 쓰면 Playwright가 스크롤해서 맞춘다.

## Monaco·`/scenarios/new` 진입 (scenario-notes)

- **Monaco는 프로그램 구동 불가** — 번들이 `window.monaco`를 노출하지 않고(`getModels()` 접근 불가) hidden textarea `value`도 빈 문자열. 모달 YAML *읽기*는 `.view-line` DOM 텍스트 추출로(짧은 문서는 가상화에 안 걸림), *쓰기* 검증은 등가 경로(같은 YAML을 API로 인입해 편집화면 표출 실측 + RTL `commitPendingYaml`)로 대체하고 그 근거를 build-log에 기록.
- **`/scenarios/new`는 에디터가 아니라 템플릿 선택 화면("어떤 시나리오로 시작할까요?")이 먼저 마운트** — 에디터 컴포넌트(공유 메모 진입 라인 등) 검증은 "빈 시나리오" 카드 클릭 후. 진입 직후 컴포넌트가 안 보인다고 mount-path 버그로 오판하지 말 것. 신규 페이지 저장 버튼 라벨은 "저장"이 아니라 **"만들기"**.

## RunDialog 데이터 바인딩 매핑 (trust-check-precision)

- **매핑 var 이름 커밋이 소스 select의 `aria-label`을 즉시 재계산한다**(`"매핑 변수명"` input blur → 소스 select가 `"<var명> 소스"`로 재라벨) — input 세팅과 select 조작을 **한 `browser_evaluate`에 넣으면** React 재렌더로 select 참조가 끊겨 `Cannot read properties of undefined`. input 커밋(input+blur 이벤트)을 별도 evaluate로 먼저 보내고, select는 **다음 evaluate에서 재조회**해서 조작할 것. cond-only 변수는 `scanFlowVars`가 cond를 안 보므로 자동 시드 행이 없다 — `+ 추가` 수동 행으로만 공급 가능(자동 행 부재 ≠ 기능 미동작).

## 확인 모달·이탈 가드·Monaco 쓰기 (var-delete-confirm 2026-07-29)

- **`[role="dialog"] >> text=<짧은 한국어>`는 모달 *제목*에도 부분매치된다** — `text=삭제`가 제목 "변수 삭제"와 `[삭제]` 버튼 양쪽에 걸려, `nth(1)`로 고른 노드가 버튼이 아니라 헤더 쪽이었다. **증상이 조용하다**: 클릭은 성공하고 예외도 없는데 아무 일도 안 일어나 "기능이 안 된다"로 오판하게 된다. → 모달 안 버튼은 **`button:has-text("삭제")`** 로 요소 타입을 고정하거나 `getByRole("button", {name})`. (같은 뿌리: ko 카탈로그의 `삭제`/`변수`/`스텝`은 전역 다빈도어 — RTL 쪽 규칙 "모달 단언은 `within(dialog)` + exact"의 Playwright 판.)
- **에디터에서 다른 URL로 `browser_navigate` 하면 저장 안 됨 이탈 가드의 native `beforeunload`가 뜨고 MCP가 60s 타임아웃으로 죽는다**(`TimeoutError: navigating to ... waiting until "domcontentloaded"`). 브라우저 모달은 이후 모든 명령을 막으므로 **`browser_handle_dialog({accept:true})`를 미리 로드**해 두고, 에디터 상태를 더럽힌 뒤의 화면 전환마다 호출. 세션이 굳었으면 이걸 먼저 의심할 것(§unsaved-changes-guard 절과 짝).
- **Monaco 쓰기: `fill`은 들어가지만 auto-indent가 YAML을 망가뜨린다** — 위 scenario-notes 절의 "구동 불가"는 `window.monaco`/모델 API 얘기고, `.monaco-editor textarea`에 `fill`을 하면 **입력 자체는 반영된다**. 다만 여러 줄 YAML은 에디터의 자동 들여쓰기가 줄마다 공백을 덧붙여 `Nested mappings are not allowed in compact mappings` / `Implicit keys need to be on a single line`로 깨진다(내가 넣은 YAML은 멀쩡한데 파서가 거부 → YAML 문법 오류로 오판하기 쉽다). **의도적으로 깨진 YAML을 만드는 용도로는 오히려 편하다**(yamlError 게이트 검증). 반대로 **정상 픽스처가 필요하면 Monaco에 붙여넣지 말고** UI 자체로 만들 것 — `/scenarios/new` 스타터 카드 + 변수 패널 `추가` 버튼 조합이 확실하다.
- **변수 패널 픽스처 요령**: `×`(삭제 어포던스)는 **선언 행에만** 있다 — "로그인 흐름" 스타터의 `token`은 *추출* 변수라 `×`가 없다(버그 아님). 같은 이름을 변수 패널 `추가`로 **선언**하면 `추출 덮어씀`(overwritten) 상태가 만들어져, 선언·추출이 겹치는 경로를 한 번에 실측할 수 있다. `추가` 버튼은 페이지에 2개(`미리 실행` 컨트롤에도 있음)라 `[data-testid="editor-grid"]`로 스코핑 필요.
## ScheduleForm 자동화 — 라벨 래핑 입력·once 재발사 (timeout-knob-ui 2026-08-03)

- **ScheduleForm의 이름/시나리오/실행 일시 입력엔 `aria-label` *속성*이 없다(라벨 래핑으로 accname 획득)** — evaluate 안 `querySelector('[aria-label="이름"]')`이 null을 주고, 그 null에 native-setter를 `.call()`하면 "TypeError: Illegal invocation"이라 **null 참조가 아니라 setter 문제로 오독**하기 쉽다. finder는 aria-label 직매치 → 실패 시 `label` 순회(`lab.textContent.includes(name)` → 내부 `input,select`) 폴백으로. (connect timeout 입력은 `aria-label` 있음 — 스냅샷의 accname 존재가 속성 존재를 보증하지 않는다는 게 요지.)
- **once 트리거는 발사 후 스케줄을 자동 비활성화한다(ADR-0034 설계 — `enabled:false`·`last_status:"fired"`)** — "편집→저장→재발사" 검증 루프에서 두 번째 발사가 조용히 안 오고(폴링 120s 무응답이 첫 신호) 편집 폼도 비활성 상태를 시드해 저장만으론 안 살아난다. 재발사 검증엔 **활성화 체크박스 재체크 + 미래 시각 재설정** 둘 다 필요. 부수: 과거가 된 once 시각으로 편집 폼이 열리면 `POST /api/schedules/preview-next` 400이 콘솔에 찍힌다 — 네트워크 리소스 에러 부류(Zod/앱 에러 아님, favicon 404와 동급).

## 라이브 차트·에러 경로·타이밍 검증 (live-rps-chart 2026-08-03)

- **상태 코드 검사가 없는 스텝의 4xx·5xx가 오류로 세어지는지는 run을 만든 시점의 규칙이 정한다** — 이 변경 뒤에 만든 run(규칙 2)은 검사를 적지 않은 스텝의 400 이상도 `error_count`에 센다. 세지 않게 하려면 스텝에 `status: any`를 둔다. 옛 run(규칙 1)은 검사 없는 스텝의 4xx·5xx를 세지 않아 에러 카드·에러 차트가 0이다. run의 규칙은 `report.run.status_rule`로 확인한다(에러가 0이라 "표시가 안 붙었다"로 오진하기 전에 이 값부터).
- **Playwright MCP는 호출 1회당 ~5–15s 지연** — "실행 중 특정 시점"을 잡아야 하는 검증(라이브 차트 성장 2점 비교·[중단] 직후 상태)은 run duration을 60s+로 설계해야 관찰 창이 남는다. 툴 왕복보다 짧게 지나가는 중간 상태(예: terminal인데 리포트 도착 전)는 라이브 정지화면으로 못 잡으니 RTL로 핀하고 그 근거를 기록 — 워커를 SIGTERM(graceful flush)·SIGKILL 어느 쪽으로 죽여도 컨트롤러가 저장된 windows로 report 200을 만들어 "리포트 없는 terminal" 정지화면은 만들 수 없다.
- **recharts monotone 라인의 path `d`는 `C`(curve) 커맨드라 `split('L')` 점 카운트가 안 된다** — 숫자 전량 추출(`d.match(/-?\d+(\.\d+)?/g)`) 후 좌표쌍으로 접어 형상(onset x·성장)을 수치 판정. x축 우단 tick 텍스트가 성장 판정엔 더 결정적.

## 다수 칸·전시 화면 라이브 (ops-monitor-board 2026-10-22)
- **커스텀 python `ThreadingHTTPServer` responder는 listen backlog 기본 5** — 동시 클라이언트가 많으면(모니터 24칸 등) 연결이 reset돼 **가짜 '요청 실패'**(컨트롤러 로그 `tcp set_nodelay error: Invalid argument`). `ThreadingHTTPServer.request_queue_size = 256`. 상태·지연을 실행 중 바꾸는 토글 responder(`/__set/<key>?status=&delay=`)가 US 재현에 유용하나 **페이지 안 `fetch`로 토글하면 CSP로 막힌다** — 셸 `curl`로.
- **`browser_run_code_unsafe` 안 `page.screenshot({path})`는 MCP 서버 cwd 기준이라 워크트리에 파일이 안 생긴다** — `browser_take_screenshot`(`filename: .playwright-mcp/x.png`) 후 Read. subagent가 뷰포트를 바꿔둘 수 있으니(1200×695로 남은 사례) **측정 전 `browser_resize` 재설정**.
- 겹침 판정은 텍스트 노드 `Range.getClientRects()` 합집합 rect 교차 + `scrollWidth>clientWidth`로 — 단 2줄 clamp·`…` 텍스트는 Range가 전체 글리프 박스를 보고해 거짓 양성, 스크린샷으로 대조.
- **한 메시지의 여러 tool 호출은 순차 실행** — "PUT하면서 동시에 browser_evaluate로 폴링"은 측정이 안 된다(폴링이 먼저 끝남). 지연 PUT(`sleep 3; curl …`)을 `run_in_background`로 띄운 뒤 폴링 evaluate를 시작(ops-monitor-1b US3).
- **`ui/dist`를 다시 빌드한 뒤 같은 탭에서 `browser_navigate`만 하면 캐시된 옛 `index.html`(옛 해시 번들)이 뜬다** — `document.querySelector('script[src*=assets]').src` 해시를 `ui/dist/index.html`과 대조, 다르면 `location.reload()` 후 측정 (monitor-step-panels).
- **자동 정지 run은 정지 결정 뒤 약 1초 안에 끝나 1초 간격 `browser_evaluate` 폴링으로는 정지 순간 화면(정지 줄·바뀐 칩)을 놓친다 — 페이지 안 `MutationObserver` 기록기(`window.__hist`에 패널 글자가 바뀔 때마다 [시각, 글자])를 심고 끝난 뒤 읽는다** (stage-live-panel). 첫 순간(「첫 데이터 대기 중」)도 같은 방법으로 — run을 페이지 안 `fetch`로 만들고 `history.pushState`+`popstate`로 이동하면 기록기가 살아남는다(이때 콘솔의 react-router 「blocker on a POP navigation」 경고는 시험 조작 탓).

- **Playwright-MCP 브라우저는 사용자 맥의 시스템 클립보드와 다른 세션의 탭을 함께 쓴다** (row-click-copy 2026-11-20): `navigator.clipboard.readText()`가 사용자가 다른 세션에 붙여 넣으려던 명령을 돌려줬다 — 복사 기능을 검증하면 사용자 클립보드를 덮어쓴다. 시작에서 읽어 두고 `try { … } finally { writeText(원래 값) }`로 되돌릴 것(스크린샷 경로 오류로 스크립트가 중간에 멈춰 복원이 한 번 빠졌다). 탭 목록에 다른 세션의 탭(다른 포트)이 보이면 그 탭은 건드리지 않는다 — 내 옛 탭에 미저장 편집이 남아 있으면 이동 시 `beforeunload` 창이 뜬다. 또 사용자가 같은 창을 직접 만지면 측정이 섞인다(드래그 중 열린 선택 상자). `page.screenshot` 상대 경로는 MCP 작업 폴더 기준이라 ENOENT — 절대 경로 `/Users/sgj/develop/handicap/.playwright-mcp/…`. 세션 스크래치 경로는 `File access denied … outside allowed roots`로 거부된다(허용 = 메인 체크아웃·그 `.playwright-mcp`). 그 폴더는 세션들이 같이 쓰므로 끝날 때 `rm -rf` 말고 **내가 만든 파일 이름만** 지운다(stall-saturation 2026-11-20).

## 헤드리스 Chrome PDF 쪽 수 검증 — 스크립트 파일로 감쌀 것 (a4-print-report 2026-11-06)

워크트리-격리 세션은 따옴표로 감싼 실행 파일 경로(`"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless …`)와 `$VAR` 인자를 쓴 `python3` 호출을 "검증 불가"로 거부한다 → scratchpad에 Python 스크립트(`subprocess.run([CHROME, "--headless", f"--print-to-pdf={pdf}", "--no-pdf-header-footer", "--virtual-time-budget=10000", url])` + `pdfinfo`)를 Write하고 리터럴 경로로 단독 호출. 회색조 판독은 `pdftoppm -gray -png`로 이미지화해 Read.

## 「글자가 두 줄로 꺾였다」 판정 — rect 높이 말고 `Range.getClientRects()` (steady-window-b 2026-11-22)

flex 줄(`align-items: stretch` 기본)의 라벨 `span`은 옆 칸 값이 두 줄이 되면 rect 높이가 줄 높이를 따라 커진다 — `getBoundingClientRect().height`가 한 줄 높이의 두 배라고 「라벨이 꺾였다」고 읽으면 틀린다. `const r = document.createRange(); r.selectNodeContents(el); r.getClientRects().length`(줄마다 rect 하나)로 줄 수를 센다. 1em 폭 글꼴 흉내는 `letter-spacing: 0.12em` 주입(ui/CLAUDE.md 인쇄 보고서 절).

## 끌기·키보드를 여러 번 되풀이 (request-mix B 2026-12-23)

- **회차마다 새 탭(`context.newPage()`)으로 연다** — 바뀐 내용이 있는 편집 화면을 `goto`로 다시 열면 이탈 확인 창이 떠서 30초 뒤 시간 초과가 난다.
- 탭 4–6개를 `Promise.all`로 돌리면 240회가 1분 남짓이다. 마우스는 탭마다 따로라 서로 섞이지 않는다.
- `browser_run_code_unsafe`의 `filename`은 워크트리 안만 읽는다 — 긴 스크립트는 `.playwright-mcp/` 아래에 둔다(gitignore).
- 잡을 손잡이가 스크롤 칸 밖에 있으면 `boundingBox()`는 값을 주지만 마우스는 다른 요소를 누른다. `document.elementFromPoint`로 먼저 확인.

## 화면이 멈추는 시간 재기 (request-mix C 2026-12-24)

- **잴 계산이 실제로 도는 상태인지 먼저 본다** — 극단값 표에 적은 값이 합 상한을 넘어 오류 상태였고, 그래서 미리보기가 나가지 않아 「최대 152 ms, 합격」으로 잘못 봤다. 응답 수(`waitForResponse`나 요청 기록)를 시간과 함께 적는다.
- **글자 사이 간격을 여러 가지로** — 답이 온 뒤의 계산(0.33초)은 디바운스(400ms) + 응답 시간과 겹치는 550–700ms 간격에서만 글자 지연으로 보인다. 120·450·1,500ms에서는 멀쩡했다. `PerformanceObserver`의 `longtask`를 함께 본다.
- **수백 MB 응답을 `page.route(...).fulfill({path})`로 넘기면 Playwright MCP 연결이 끊기고 그 세션에서 돌아오지 않는다** (request-mix D, 250 MB): 저장한 파일은 작은 node 서버로 흘려보내고(그 주소만 파일, 나머지는 컨트롤러로 넘김), 브라우저는 `scripts/verify-print/package.json`의 playwright를 스크립트로 띄운다. 새 절의 몫은 그 절의 자료를 뺀 같은 리포트와 `longtask` 합을 견줘 잰다.
