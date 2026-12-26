# Tauri 데스크톱 셸 빌드/릴리즈 런북 (ADR-0042, 접근 2: in-process)

`desktop/`의 Tauri v2 셸은 **컨트롤러를 in-process로 임베드하는** 네이티브 창이다(ADR-0042 — 구 ADR-0040의 사이드카 접근을 대체). `desktop/src-tauri/Cargo.toml`이 `handicap-controller`를 path 의존(`features=["bundle"]`)으로 컴파일하므로, 셸 프로세스 안에서 컨트롤러가 직접 돌고 워커만 `current_exe worker …`로 self-spawn된다. 사이드카 spawn·포트 로그 파싱·externalBin 복사는 **없다**.

> 아키텍처·런타임 동작·보안 경계(멀티콜 워커, async shutdown 브리지, CSP, R4b disconnect-cancel 등)는 **`desktop/CLAUDE.md`와 `docs/adr/0042-tauri-in-process-controller.md`가 단일 소스**다. 이 파일은 *빌드/릴리즈 절차*만 다룬다.

---

## 사전 준비

- **Rust** (`rust-toolchain.toml`이 정확 버전을 고정 — rustup이 자동 선택·설치). macOS는 Xcode CLT(`xcode-select --install`).
- **Tauri CLI v2**: `cargo install tauri-cli --version "^2" --locked` (→ `cargo tauri`).
- **Node/pnpm**: UI 빌드(`ui/dist`)용. (셸 프런트는 정적 스플래시 한 장이라 Node 무관 — `desktop/`는 `--manager cargo`로 스캐폴드돼 `package.json`/`node_modules` 없음.)
- **protoc**: `desktop`가 `handicap-controller{bundle}` 그래프 전체를 컴파일하므로 `handicap-proto`→`tonic-build`가 `protoc`를 요구. fresh 머신은 `brew install protobuf`.
- **Windows 전용**: Rust MSVC 타깃(`x86_64-pc-windows-msvc`) + WebView2 런타임. WebView2는 최신 Windows 10/11에 기본 탑재 — 없으면 MS "Evergreen Bootstrapper"로 설치 확인.
- **Linux 전용**: WebKitGTK 4.1 개발 라이브러리와 Tauri bundler 도구가 필요하다. Ubuntu 의존성은 릴리즈 워크플로의 `Install Tauri Linux dependencies` 단계를 참고.

`desktop/src-tauri`는 **루트 cargo 워크스페이스 밖**(자체 빈 `[workspace]` 테이블)이라 `cargo build --workspace`·pre-commit cargo 게이트가 Tauri 시스템 의존 없이 그대로 통과한다. desktop 크레이트 자체 테스트는 게이트 밖이므로 `cd desktop/src-tauri && cargo test`로 수동 확인.

---

## 로컬 빌드 단계 (검증된 순서)

```bash
# 1) UI 빌드 — bundle controller가 rust-embed로 ui/dist를 컴파일타임 임베드하므로 먼저
pnpm --dir ui build

# 2) (선택) bundle feature 컴파일/테스트 — 기본 pre-commit 게이트는 bundle을 안 컴파일하므로 명시 검증
cargo test -p handicap-controller --features bundle      # 전체 green이어야 함

# 3) 데스크톱 앱 빌드 + 번들 (사이드카 복사 단계 없음 — in-process path 의존)
cd desktop && cargo tauri build --bundles nsis,msi
#   macOS 산출물:   src-tauri/target/release/bundle/macos/Handicap.app  (+ dmg — 아래 주의; --bundles app,dmg)
#   Windows 산출물: src-tauri/target/release/bundle/nsis/Handicap_<ver>_x64-setup.exe , bundle/msi/Handicap_<ver>_x64_*.msi
```

`tauri.conf.json`의 `bundle.targets`는 `nsis`/`msi`/`dmg`/`app`/`deb`/`appimage`를 선언하지만 `cargo tauri build`는 호스트 OS에 맞는 타깃만 만든다(macOS=app/dmg, Windows=nsis/msi, Linux=deb/appimage). 특정 타깃만 원하면 `--bundles <list>`.

### macOS 주의: `.app`은 headless OK, `.dmg`는 GUI 세션 필요

`cargo tauri build`의 **`.app` 번들은 headless(SSH/CI/터미널)에서도 생성**되지만, **`.dmg` 변환 단계(`bundle_dmg.sh`)는 AppleScript로 DMG 창 외형을 꾸미느라 WindowServer(로그인된 GUI 세션)를 요구**한다. headless에서는 `rw.*.dmg` 중간 이미지만 남고 최종 dmg 생성이 실패한다(앱 빌드 자체는 성공). 산출물만 필요하면(설치는 `.app` 드래그) `cargo tauri build --bundles app`.

---

## CI 릴리즈 (Windows 인스톨러 + 포터블 exe + macOS dmg)

`.github/workflows/release.yml`이 **Windows NSIS `.exe` + MSI 인스톨러, 포터블 단일 exe, Apple Silicon용 macOS `.dmg`, Ubuntu `.deb`/`.AppImage`, 터미널 모니터 `handicap-tui_<ver>_linux-x86_64.tar.gz`·`handicap-tui_<ver>_windows-x86_64.zip`(둘 다 선택 에셋)**을 빌드해 GitHub Release에 첨부한다. 7잡 그래프: `preflight`가 정합을 게이트하고, `windows-installer`/`macos-dmg`/`ubuntu-gui`/`linux-tui`/`windows-tui`는 **빌드만**(릴리즈를 만들지 않는다), `publish`가 유일한 게시 지점이다.

- **트리거**: `v*` 태그 푸시(예: `git tag v0.1.0 && git push origin v0.1.0`) 또는 Actions UI의 수동 실행(`workflow_dispatch` — 태그 입력).
- **잡 그래프**:
  - **`preflight`**(ubuntu, 수 초): `scripts/check-release-versions.sh "<태그>"`로 태그↔버전 문자열(3개 매니페스트 + 생성 락 2개, 총 14항목 — 아래 "버전 bump" 참조) 정합을 검사한다. 실패하면 뒤따르는 18분짜리 빌드 잡들이 **시작조차 안 한다**.
  - **`windows-installer`**(windows-latest, `needs: preflight`): `pnpm --dir ui build` → `protoc` 설치 → rust(MSVC) → `tauri-apps/tauri-action`(`projectPath: desktop`, `--bundles nsis,msi`, **`tagName` 없음 — 릴리즈를 만들지 않는다**) → 같은 잡에서 루트 워크스페이스 `cargo build --release -p handicap-controller --bin controller --features bundle`로 포터블 단일 exe도 빌드 → 인스톨러 3종을 `staging/`에 모아 artifact `release-assets-windows`로 업로드.
  - **`macos-dmg`**(macos-latest, `needs: preflight`, target `aarch64-apple-darwin`): Apple Silicon 네이티브로 `tauri-action`을 **`tagName` 없이** `--bundles app,dmg` 호출(빌드만) → 발행용 `release-assets-macos-aarch64-apple-darwin`(dmg)과 회수용 `macos-bundle-aarch64-apple-darwin`(`.app` 포함) artifact를 업로드한다. Intel 빌드는 v0.10.1 이후 릴리즈부터 제공하지 않는다. 서명·공증 없음 → 사용자는 Gatekeeper 우회 필요(README §C에 우클릭-열기/`xattr -dr com.apple.quarantine` 안내).
  - **`ubuntu-gui`**(ubuntu-24.04, `needs: preflight`): WebKitGTK 빌드 의존성을 설치하고 `tauri-action`을 `--bundles deb,appimage`로 호출해 `.deb`와 `.AppImage`를 발행용 `release-assets-ubuntu` artifact로 업로드한다. 모으는 단계는 이름이 `Handicap_`으로 시작하는 `.deb`·`.AppImage`만 집고 정확히 2개가 아니면 실패한다 — `bundle/` 아래에는 tauri가 받아 둔 `linuxdeploy*.AppImage`도 있어 v0.18.0에 2개가 섞여 올라갔다(올린 뒤 지움).
  - **`linux-tui`**(ubuntu-24.04, `needs: preflight`): `scripts/tui-linux-build.sh`(zig 0.17.1 + cargo-zigbuild 0.24.1, `x86_64-unknown-linux-gnu.2.27`) → `scripts/tui-linux-gates.sh`(glibc 심볼 ≤ 2.27·NEEDED 집합) → `scripts/tui-linux-smoke.sh`(호스트 python 응답기 + `ubuntu:19.04` amd64 컨테이너 `--check`) → 바이너리 + `docs/dev/tui-monitor.md`를 `handicap-tui_<ver>_linux-x86_64.tar.gz`로 묶어 artifact `release-assets-linux-tui`로 업로드. **선택 에셋**: `publish.needs`에는 있지만 `if:` 조건에는 없어 이 잡이 실패해도 게시는 진행된다(zig 툴체인 문제로 Windows 릴리즈가 멈추지 않게). 실패한 채 발행되면 "Re-run failed jobs"로 재빌드 후 `publish` 재실행이 `--clobber`로 채운다. 운영 절차는 `docs/dev/tui-monitor.md`.
  - **`windows-tui`**(windows-latest, `needs: preflight`, v0.13.0~): `cargo build --release -p handicap-tui`(MSVC 네이티브) → `python scripts/tui-check-smoke.py`(러너 호스트에서 python 응답기 + `--check`, docker 없음 — macOS/Linux 로컬에서도 돈다, `NO_RESPONDER=1`이면 exit 1이 정상) → exe + 매뉴얼을 `handicap-tui_<ver>_windows-x86_64.zip`으로 묶어 artifact `release-assets-windows-tui`. linux-tui와 같은 **선택 에셋**. Windows 쪽 알려진 제한(HOME 부재로 로그·설정 꺼짐·창 닫기 임시 DB 잔류·시작 시 정리 없음)은 `docs/dev/tui-monitor.md` §1-1, 후속은 roadmap §B48.
  - **`publish`**(ubuntu, `needs: [windows-installer, macos-dmg, ubuntu-gui, linux-tui, windows-tui]`, Windows와 Ubuntu 빌드 성공 시 실행): 먼저 **CI 녹색 게이트**(`scripts/check-ci-green.sh "$(git rev-parse HEAD)"`)를 통과한 뒤 `release-assets-*` artifact들을 병합해 `scripts/publish-release.sh "<태그>" staging`을 실행한다. macOS·linux-tui·windows-tui 빌드 실패는 허용하지만 Windows와 Ubuntu 빌드 실패 시 게시하지 않는다.
- **구 30분 폴링이 사라진 이유**: 이전엔 windows/macos 두 잡이 각자 릴리즈를 만들려 해 동시-create 레이스가 있었고, macos 잡은 windows 잡이 릴리즈를 먼저 만들 때까지 20초 간격 최대 30분 폴링한 뒤에야 업로드했다. 이제 릴리즈 생성(및 첫 업로드)이 `publish` 한 곳으로 모여 애초에 레이스가 없다 — 폴링이 통째로 삭제됐다.

### 버전 bump

`just bump-version <ver>`가 사람이 맞춰야 할 파일 3개를 한 번에 갱신한다: 루트 `Cargo.toml`(`[workspace.package] version`) · `desktop/src-tauri/Cargo.toml`(`[package] version`) · `desktop/src-tauri/tauri.conf.json`(`version`). 생성물 락 2개(`Cargo.lock` · `desktop/src-tauri/Cargo.lock`)는 같은 레시피가 `cargo metadata` 2회(각 워크스페이스 1회씩)로 재생성한다 — 전체 재해상도인 `cargo generate-lockfile`이나 `cargo update --workspace`는 불필요·금지. **`crates/*` 5개(`engine`/`proto`/`worker-core`/`worker`/`controller`)는 `version.workspace = true` 상속이라 릴리즈마다 건드리지 않는다.** 레시피 마지막이 `scripts/check-release-versions.sh v<ver>`로 정합을 자체검사하지만, **커밋·태그·push는 하지 않는다**(사람이 diff를 확인한 뒤 수행). 인스톨러 파일명은 `tauri.conf.json`의 `version`을 따른다(포터블 exe 이름도 태그에서 조립 — 위 워크플로 참조).

순서:

```bash
just bump-version <ver>          # 3파일 갱신 + 락 2개 재생성 + 정합 자체검사
# git diff로 검토
git add -u && git commit -m "chore(release): <ver> 버전 bump"
git push origin master           # 태그 대상 커밋이 origin에 있어야 CI가 체크아웃
git tag -a v<ver>
git push origin v<ver>
```

**릴리즈 전 master CI 녹색 확인 (보조, 2026-10-17 도입 → 2026-10-18 publish 게이트로 강제)**: `publish` 잡이 태그 커밋의 ci 녹색을 기계로 확인하므로(위 잡 그래프) 빨간 CI 위 게시는 구조적으로 막힌다(v0.9.0 사고의 재발 방지). 태그 전 `gh run list --workflow ci --branch master --limit 3`으로 미리 보면 18분 빌드 낭비를 피한다. **게이트가 "ci run 없음"으로 실패하면**: ci는 push의 head 커밋에서만 돌므로 태그가 한 push의 중간 커밋을 가리킨 경우다 → `gh workflow run ci --ref <태그>` → 녹색 확인 → 실패한 `publish` 잡만 재실행. **게이트가 배선 문제로 실패하면**(예: 권한 누락 403): master를 고친 뒤 release를 `workflow_dispatch`(입력 `tag`)로 재실행 — 워크플로 정의는 디스패치한 master 것이 쓰인다. 단 각 잡은 `ref: <태그>`를 체크아웃하므로 **`check-ci-green.sh` 스크립트 자체의 버그**는 새 태그가 필요하다. 툴체인은 `rust-toolchain.toml`의 정확 버전으로 고정돼 로컬 pre-commit clippy = CI clippy(승급은 `just bump-rust`).

**주의**: bump가 이제 루트 `Cargo.toml`/`Cargo.lock`도 건드리므로(과거엔 `desktop/src-tauri/`만 건드려 루트 pre-commit cargo 게이트를 안 탔다) 이 커밋은 **cargo-영향 경로 커밋**이라 전체 게이트(fmt/build/clippy/nextest/doctest, 수 분)를 돈다 — 루트 `CLAUDE.md`의 "매 커밋 일상 규칙"대로 `git commit`을 단일 FOREGROUND 호출로 돌릴 것.

### 측정 검증 보고서(릴리즈 때)

릴리즈 때 측정 검증 전체 판을 돌려 `report.html` 한 파일만 릴리즈에 붙인다. 절차는 `docs/dev/measurement-verification.md` §6.

### 릴리즈 노트

`docs/release-notes/v<ver>.md`가 있으면 `publish` 잡이 그 본문으로 릴리즈를 발행하고, **없으면 자동 초안(`--generate-notes`/`generate-notes` API)으로 채운다 — 빈 본문 발행은 불가능**하다. 노트 파일은 **bump 커밋과 같은 커밋에 넣는 것을 권장**(태그가 그 커밋을 가리키므로, CI가 체크아웃하는 트리에 노트가 이미 존재하게 된다). 선례: `docs/release-notes/v0.6.0.md`(소급 작성). 기존 릴리즈에 소급 적용은 수동이다: `gh release edit v0.6.0 --notes-file docs/release-notes/v0.6.0.md`

### 장애 시 재실행

- **게시(`publish`)만 실패**(예: GitHub API 일시 장애) → Actions에서 해당 워크플로 실행을 열고 **"Re-run failed jobs"**. `windows-installer`/`macos-dmg`가 남긴 artifact를 그대로 재사용하므로 **수십 초**에 끝난다(18분 빌드를 다시 돌리지 않는다). 이 개선의 동기는 v0.5.0 사고: 18분 빌드 후 게시가 503으로 실패했고, 당시 구조는 재실행이 곧 전체 재실행이라 `setup-protoc` 단계에서 2분 만에 재실패했다(빌드가 통째로 다시 돌았기 때문).
- **TUI 잡의 일시 장애 2종 (v0.13.0 실전)**: ① linux-tui `Install zig + cargo-zigbuild`에서 `error: failed to install component: 'rustfmt-preview-…', detected conflict: 'bin/cargo-fmt'` — 첫 `cargo` 호출 때 rustup(1.29.2)이 `rust-toolchain.toml`의 rustfmt·clippy를 자동 설치하다 난 간헐 실패(같은 설정 재현 probe 2회 통과). ② windows-tui `setup-protoc`의 `Error: Server Error`(GitHub API). 둘 다 선택 에셋이라 게시는 GUI 6종으로 먼저 나갔고, 런 종료 후 "Re-run failed jobs" 한 번에 두 TUI 에셋이 `--clobber`로 채워졌다. 같은 증상이 연속 재발하면 그때 dtolnay `components:` 명시 등 설정 변경을 검토.
- **워크플로 자체가 못 뜨는 경우**(예: Actions 장애로 `publish`조차 스케줄 안 됨) → `windows-installer`/`macos-dmg`가 남긴 artifact를 각 잡 페이지에서 내려받아 로컬에서 수동 `gh release create v<ver> <파일들...>`(이미 릴리즈가 있으면 `gh release upload v<ver> <파일들...> --clobber`).
- **소급 적용 안 됨**: 모든 잡이 `ref: <태그>`로 그 태그 시점의 트리를 체크아웃한다. **이 4-잡 구조 도입 이전에 자른 태그**(예: v0.7.0)를 `workflow_dispatch`로 재발행하려 하면 그 태그 트리엔 `scripts/check-release-versions.sh`가 없어 `preflight`에서 즉시 실패한다(파괴적이지는 않다) — "게시만 재실행" 혜택은 이 변경 **이후에 자른 태그에만** 적용된다. 같은 이유로 CI 녹색 게이트(`scripts/check-ci-green.sh`) 도입 이전 태그를 재발행하면 그 트리엔 스크립트가 없어 **18분 빌드 뒤 `publish`에서** 실패한다(preflight가 아니라 게시 직전이라 늦게 실패).

### 버전 bump 이력

v0.1.0(2026-06-26)·v0.2.0(2026-06-29)·v0.2.1(2026-07-04)·v0.2.2(2026-07-11)·v0.3.0(2026-07-13, 마이너 — think-time-defaults 등 신규 기능 슬라이스 다수라 patch 관행 대신 minor 채택)·v0.4.0(2026-07-17, 마이너 — 포터블 단일 exe 에셋 신규 첨부 + v0.3.0 이후 기능 슬라이스 다수)·v0.5.0(2026-07-20)·v0.6.0(2026-07-25)·v0.7.0(2026-07-30, 마이너 — macOS dmg 에셋 신규 첨부 + v0.6.0 이후 기능 슬라이스 다수)이 이 절차로 발행됨(v0.1.0–v0.7.0은 모두 위 4-잡 구조 도입 **이전** — 수동 bump로 발행됐다. 그 이전 워크플로 자체도 균일하지 않았다: v0.1.0–v0.6.0은 단일 잡, v0.7.0은 macOS dmg 추가로 2-잡[windows-installer·macos-dmg] + 릴리즈 생성 최대 30분 폴링 구조). **v0.8.0(2026-08-03, 마이너 — 라이브 궤적 차트·transport 실패 분류·연결 타임아웃 등 기능 슬라이스 다수)이 4-잡 구조의 첫 실전 태그**: aarch64 잡이 `setup-protoc` 일시 장애로 실패했지만 `publish`가 Windows 3종+x64 dmg 4종으로 먼저 발행 → 런 종료 후 "Re-run failed jobs" → aarch64만 재빌드·`publish` 재실행이 `--clobber`로 다섯 번째 에셋을 채움(재게시 멱등·부분 발행 설계가 실전에서 그대로 작동, 18분 전체 재빌드 없음). 같은 날 액션 node24 메이저 일괄 승급(`1938a356` — checkout/setup-node/pnpm/setup-helm v5·upload v6·download v7·kind-action v1.14.0·node-version 24; setup-protoc는 node24 메이저 부재로 잔존). v0.9.0(2026-10-17, 마이너 — run 라벨·추출 base64/JWT 디코딩·선택 배열; **master `ci` rust 잡이 빨간 상태로 발행됨** — Rust 1.99 clippy 신규 lint, release 워크플로는 clippy 미실행이라 성공) · v0.10.0(2026-10-17, 마이너 — 생성 변수 `refresh: request` + 위 CI 복구 `29b34d80`; 이 릴리즈부터 위 "릴리즈 전 master CI 녹색 확인" 단계 적용). 그 뒤(태그 날짜는 `git log -1 --format=%cs <태그>`): v0.11.0(2026-10-23)·v0.12.0(2026-11-05)·v0.13.0(2026-11-08)·v0.14.0(2026-11-12)·v0.15.0(2026-11-17)·v0.16.0(2026-11-20)·v0.17.0(2026-11-27)·v0.18.0(2026-11-29)·**v0.19.0(2026-12-05, 태그 → `8fa2c17f` — 응답 시간 두 기준·`handicap-verify`·전송 실패 종류 나누기·도착률 run 메모리 수정·Jennifer `Bearer` 수정; 측정 검증 `report.html`을 릴리즈에 붙인 첫 판, `windows-verify` 잡의 첫 실전 태그 — 8잡 모두 성공, 에셋 9개 + `report.html`)**. · **v0.20.0(2026-12-26, 태그 → `d2a40276`)**: 8잡 모두 한 번에 성공.

**함정: `desktop/src-tauri/Cargo.lock`의 `desktop` 패키지 `version`은 `Cargo.toml`을 수동 bump해도 자동으로 안 따라온다** — v0.2.1 release 커밋이 `tauri.conf.json`+`Cargo.toml`만 bump하고 `Cargo.lock`은 안 건드려 `0.2.0`으로 한 버전 stale인 채 release가 나갔다(v0.2.2에서 발견·수동 정정). `just bump-version`을 쓰면 락 재생성이 자동이지만, 수동으로 파일을 고칠 땐 여전히 유효한 함정이니 `Cargo.lock`의 `name = "desktop"` 블록도 같이 확인할 것. **이제는 `scripts/check-release-versions.sh`가 태그 push 전(`just bump-version` 레시피 자체검사)과 `preflight`(CI, 태그 push 후)에서 이 항목을 기계로 검사한다(검사 #5 — 바로 이 v0.2.1급 사고를 막는 클래스).**

### Windows-검증 갭 체크리스트 (가용 머신이 macOS뿐 — Windows에서 1회 확인 필요)

빌드 green ≠ 실행 검증. 인스톨러가 만들어지면 Windows 머신에서:

- [ ] 인스톨러 설치 → 아이콘 실행 → 창에 핸디캡 UI 렌더 → responder 대상 run 1개 `completed` + 리포트.
- [ ] **앱 종료 시 작업관리자에 `controller`(in-process라 셸 프로세스)·`worker` 잔류 0** — R4d Windows Job Object가 self-spawn 워커까지 트리 종료(macOS killpg는 검증됨; Windows 경로는 코드만 존재 → 여기서 확인).
- [ ] 리포트 **CSV/XLSX 다운로드**가 WebView2에서 저장됨(HAR 업로드 파일 선택·클립보드 복사 포함 — `csp:null`이라 동작 기대).
