# 화면 규칙과 엔진 답 맞대기

설계 문서 §3의 숫자를 만든 도구. 제품 코드가 아니다.

1. 저장소 사본(`Cargo.*`·`crates`·`testdata`·`rust-toolchain.toml`)의 `extract_path.rs` 테스트 모듈에 `generate.rs.txt`를 붙여 넣는다.
2. 사본에서 `GAP_OUT=<폴더>/rows.jsonl cargo test --release -p handicap-engine --lib zz_gap` — 줄마다 `[경로, 엔진의 답]`.
3. `node --experimental-strip-types cmp.ts <폴더>/rows.jsonl` — 그대로 옮긴 판과 규칙을 더한 판을 엔진의 답과 견준다.
4. `rows.jsonl`이 있는 폴더에서 `node --experimental-strip-types <이 폴더>/prefix.ts` — 되는 경로의 앞부분이 거절되는지 본다.

`rules.ts`는 규칙을 확인한 시제품이다. 제품 코드는 설계 문서대로 새로 쓰고, 다 쓴 뒤 `cmp.ts`의 import만 바꿔 같은 비교를 다시 한다.

`extract_path_cases.json`은 두 테스트가 함께 읽을 목록이다(Task 1이 `testdata/`로 옮긴다). 답과 문장은 엔진이 낸 것이고, 경로 목록은 `cases.py.txt`가 만든다. 규칙을 하나씩 지운 시제품 27가지가 모두 이 목록에서 한 개 이상 틀린다.
