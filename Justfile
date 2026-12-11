default: build

build:
    cargo build --workspace

test:
    cargo test --workspace

fmt:
    cargo fmt --all

lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings

# Install the version-controlled git hooks (run once per fresh clone).
# Points core.hooksPath at the tracked .githooks/ dir so the layered pre-commit
# gate travels with the repo instead of living only in the untracked .git/hooks/.
# Relative path → resolves per-worktree, so every worktree gets the gate too.
install-hooks:
    git config core.hooksPath .githooks
    chmod +x .githooks/*
    @echo "git hooks installed (core.hooksPath=.githooks)"

run-controller:
    RUST_LOG=info,handicap_controller=debug,handicap_engine=debug cargo run -p handicap-controller --bin controller -- --db ./handicap.db --rest 127.0.0.1:8080 --grpc 127.0.0.1:8081 --worker-bin target/debug/worker

# Direct worker run for manual testing (controller normally spawns it)
run-worker run_id worker_id:
    RUST_LOG=info,handicap_worker=debug,handicap_engine=debug cargo run -p handicap-worker -- --controller http://127.0.0.1:8081 --run-id {{run_id}} --worker-id {{worker_id}}

ui-install:
    cd ui && pnpm install --frozen-lockfile

ui-dev:
    cd ui && pnpm dev

ui-build:
    cd ui && pnpm build

ui-lint:
    cd ui && pnpm lint

ui-test:
    cd ui && pnpm test

# Run the controller with the UI dir set (build the UI first if needed).
run-controller-with-ui:
    @if [ ! -f ui/dist/index.html ]; then just ui-build; fi
    RUST_LOG=info,handicap=debug cargo run -p handicap-controller --bin controller -- \
      --db ./handicap.db \
      --rest 127.0.0.1:8080 \
      --grpc 127.0.0.1:8081 \
      --worker-bin target/debug/worker \
      --ui-dir ui/dist

build-image image='handicap:dev':
    IMAGE={{image}} ./scripts/build-image.sh

helm-lint:
    helm lint deploy/helm/handicap

chart-snapshot:
    ./deploy/helm/handicap/tests/snapshot_test.sh

deploy-kind:
    ./scripts/deploy-kind.sh

e2e-kind:
    ./scripts/e2e-kind.sh

kind-down:
    kind delete cluster --name handicap

bench-throughput vus='200' duration='30':
    VUS={{vus}} DURATION={{duration}} ./scripts/bench-throughput.sh

# handicap-verify가 다른 handicap- 크레이트에 기대지 않는지(cargo tree가 실패하면 이 검사도 실패).
verify-measurement-deps:
    deps="$(cargo tree -p handicap-verify --prefix none)" && ! printf '%s\n' "$deps" | grep -v '^handicap-verify ' | grep '^handicap-'

# 측정 검증 전체 판. 뒤에 붙인 인자는 handicap-verify로 넘어간다(예: just verify-measurement --dump-requests).
verify-measurement *ARGS: verify-measurement-deps
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    ./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" {{ARGS}}

# 도구 견주기 판(k6·JMeter와 같은 정답으로 견주기). 도구는 쓰는 사람이 마련한다(JMeter는 --jmeter-bin <apache-jmeter>/bin/jmeter). 뒤에 붙인 인자는 handicap-verify로 넘어간다.
verify-tools *ARGS: verify-measurement-deps
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    ./target/release/handicap-verify --spawn "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --suite tools {{ARGS}}

# 인쇄 숫자 맞대기 검사기(scripts/verify-print)의 단위 시험. 파일 이름은 모두 *.test.mjs여야 한다.
verify-print-test:
    cd scripts/verify-print && pnpm install --frozen-lockfile && node --test test/*.test.mjs

# 인쇄 숫자 맞대기. 뒤에 붙인 인자는 검사기로 넘어간다(예: just verify-print --only steps).
verify-print *ARGS:
    cargo build --release -p handicap-controller -p handicap-worker -p handicap-verify
    cd ui && pnpm install --frozen-lockfile && pnpm build
    cd scripts/verify-print && pnpm install --frozen-lockfile && pnpm exec playwright install chromium
    node scripts/verify-print/run.mjs --controller-bin "$(pwd)/target/release/controller" --worker-bin "$(pwd)/target/release/worker" --verify-bin "$(pwd)/target/release/handicap-verify" --ui-dir "$(pwd)/ui/dist" {{ARGS}}

# 릴리즈 버전 bump: 사람이 맞추는 3개 파일 + 생성물 락 2개 + 정합 검사(R7).
# 커밋·태그·push는 하지 않는다(사람이 확인 후 수행).
bump-version ver:
    #!/usr/bin/env bash
    set -euo pipefail
    python3 - "{{ver}}" <<'PY'
    import pathlib, re, sys
    ver = sys.argv[1]
    assert re.fullmatch(r'\d+\.\d+\.\d+', ver), f"bad version: {ver!r} (v 접두·prerelease 불가, 예: 0.8.0)"

    def toml_section_set(path, section):
        p = pathlib.Path(path)
        s = p.read_text()
        m = re.search(r'^\[' + re.escape(section) + r'\][^\[]*', s, re.M)
        assert m, f"{path}: [{section}] 섹션 없음"
        pat = r'^version\s*=\s*"[^"]*"'
        # 개수를 먼저 센다 — subn(count=1)의 n은 최대 1이라 *중복*을 못 잡는다.
        hits = len(re.findall(pat, m.group(0), re.M))
        assert hits == 1, f"{path}: [{section}] 안 version 줄이 {hits}개(1개여야 함)"
        block = re.sub(pat, f'version = "{ver}"', m.group(0), count=1, flags=re.M)
        p.write_text(s[:m.start()] + block + s[m.end():])
        print(f"  {path} [{section}] -> {ver}")

    toml_section_set("Cargo.toml", "workspace.package")
    toml_section_set("desktop/src-tauri/Cargo.toml", "package")

    conf = pathlib.Path("desktop/src-tauri/tauri.conf.json")
    s = conf.read_text()
    vpat = r'("version"\s*:\s*)"[^"]*"'
    vhits = len(re.findall(vpat, s))
    assert vhits == 1, f'tauri.conf.json: "version" 키가 {vhits}개(1개여야 함)'
    s2 = re.sub(vpat, lambda m: m.group(1) + f'"{ver}"', s, count=1)
    conf.write_text(s2)
    print(f"  desktop/src-tauri/tauri.conf.json -> {ver}")
    PY
    echo "락 재생성…"
    cargo metadata --format-version 1 >/dev/null
    cargo metadata --manifest-path desktop/src-tauri/Cargo.toml --format-version 1 >/dev/null
    scripts/check-release-versions.sh "v{{ver}}"
    echo
    echo "다음: git add -u && git commit -m 'chore(release): {{ver}} 버전 bump' && git tag -a v{{ver}} && git push origin master v{{ver}}"

# Rust 툴체인 승급: rust-toolchain.toml(원천) + 워크플로 dtolnay 거울 + Dockerfile FROM을 한 번에.
# 전부 검증한 뒤 전부 쓴다(검증 실패 시 파일 무변경). 새 clippy lint는 승급 커밋 안에서 고친다.
bump-rust ver:
    #!/usr/bin/env bash
    set -euo pipefail
    ver="{{ver}}"
    if ! printf '%s\n' "$ver" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
      echo "bad version: '$ver' (X.Y.Z만 — v 접두·stable·1.99 불가, 예: 1.99.1)" >&2
      exit 2
    fi
    echo "거울 대상 실존 확인…"
    git ls-remote --exit-code https://github.com/dtolnay/rust-toolchain "refs/heads/$ver" >/dev/null \
      || { echo "dtolnay/rust-toolchain@$ver 브랜치 없음 — Rust 릴리즈 직후면 수일 내 생긴다" >&2; exit 1; }
    curl -sf -o /dev/null "https://hub.docker.com/v2/repositories/library/rust/tags/$ver-bookworm" \
      || { echo "rust:$ver-bookworm 태그 없음 — 릴리즈 직후이거나 bookworm 태그 중단(Dockerfile 베이스 결정 필요)" >&2; exit 1; }
    python3 - "$ver" <<'PY'
    import pathlib, re, sys
    ver = sys.argv[1]
    plan = []  # (path, new_text, count) — 전부 계산한 뒤에만 쓴다

    def compute(path, pat, repl, exact=None):
        p = pathlib.Path(path)
        new, n = re.subn(pat, repl, p.read_text(), flags=re.M)
        if exact is not None:
            assert n == exact, f"{path}: 매치 {n}개({exact}개여야 함)"
        else:
            assert n >= 1, f"{path}: 매치 0개"
        plan.append((p, new, n))

    compute("rust-toolchain.toml", r'^(channel\s*=\s*)"[^"]*"', lambda m: m.group(1) + f'"{ver}"', exact=1)
    total = 0
    for p in sorted(pathlib.Path(".github/workflows").glob("*.yml")):
        new, n = re.subn(r'(dtolnay/rust-toolchain@)\S+', lambda m: m.group(1) + ver, p.read_text())
        if n:
            plan.append((p, new, n))
            total += n
    assert total >= 1, "워크플로: dtolnay/rust-toolchain@ 매치 0개"
    compute("deploy/Dockerfile", r'^(FROM\s+rust:)[^-\s]+', lambda m: m.group(1) + ver)

    for p, new, n in plan:
        p.write_text(new)
        print(f"  {p}: {n}곳 -> {ver}")
    PY
    scripts/check-rust-toolchain.sh
    rustup toolchain install "$ver" --component rustfmt --component clippy
    echo
    echo "다음: 승급 커밋 → pre-commit이 새 clippy로 전체 cargo 게이트를 돈다(새 lint는 같은 커밋에서 수정)."
    echo "에어갭 빌드 머신은 반입 아카이브를 새 버전으로 다시 만들 것(docs/dev/install-rhel-airgapped.md §4.3)."

# 문서 이동 검증(R6·R16·R17·R18) — <base> [source] [manifest]: manifest(move·merge·relocate·refix) 선언 대비 실제 이동·불릿 비감소·토큰 차분(corpus는 소스 제외).
# MANIFEST 빈 값 = 활성 scripts/doc-move-manifest.tsv(스크립트가 처리). 점 접미(.compare.tsv) = 활성 보조 manifest, 대시 slug = 이력.
# 예: just doc-coverage 57830b90 ui/src/compare/CLAUDE.md scripts/doc-move-manifest.compare.tsv
doc-coverage BASE="57830b90" FILE="ui/CLAUDE.md" MANIFEST="":
    python3 scripts/check-doc-coverage.py {{BASE}} {{FILE}} "{{MANIFEST}}"

# 문서 이동 게이트 자체 테스트(check-doc-coverage·check-bullet-conservation(D3·D4)·check-doc-refs(D7)) — 임시 git fixture 15케이스.
doc-gates-selftest:
    python3 scripts/test_doc_gates.py

# 문서 예산(R5·R8·R9): root 절대 예산·상태줄·L1 참조/앵커는 FAIL, 도메인 성장 래칫은 WARN.
doc-budget:
    python3 scripts/check-doc-budget.py
