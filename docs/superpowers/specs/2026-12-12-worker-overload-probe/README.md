# 부하기 과부하 — spec 전 시험 측정 (2026-12-12)

버릴 프로그램과 원본 결과. 제품 코드가 아니다(워크스페이스 밖 — `crates/` 아래가 아니라 빌드되지 않는다).

- 환경: 맥(12코어 · 48GB), `sysinfo 0.40.5` · `tokio 1.54.1`(`deps.txt`), release 빌드.
- `cpu_probe.rs` — 상황마다 12초, 초마다 한 줄. `run.sh`(1회차) · `run2.sh`(2회차, 작업 시작 탐침 추가) · `run3.sh`(3회차, 양보 탐침 추가)가 열두 상황을 차례로 돌린다. 결과 `cpu_out1.csv`–`cpu_out3.csv`, 덧붙인 탐침 줄 `sp2.txt` · `sp3.txt`(`SP,`=작업 시작 · `YP,`=양보).
- `mem_probe.rs` — 1초에 1GB씩 잡고 가벼운 작업 100개가 그 메모리를 읽는다. 스왑이 3GB 늘거나 44GB에 닿으면 멈추고 15초 뒤 끝. 결과 `mem_out1.csv`–`mem_out3.csv`, `mem_sp2.txt` · `mem_sp3.txt`.
- `gaps.py` — 세 회차를 합쳐 「PC 전체 CPU」와 「큰 멈춤」의 틈을 낸다(파일 이름은 측정 당시 임시 폴더의 이름 `out.csv`·`out2.csv`·`out3.csv`·`mem_out.csv`… 기준이라, 다시 돌리려면 `D`와 파일 이름을 이 폴더에 맞게 고친다).

열 이름: `os_*` = 운영체제 스레드의 1ms 잠들기가 늦게 깬 시간 · `tk_*` = tokio 작업의 5ms 잠들기가 늦게 깬 시간 · `proc_cpu_pct`·`sys_cpu_pct` = PC 전체 코어에 대한 % · `used_gb`·`free_gb`·`avail_gb`·`swap_used_gb` = `sysinfo`의 `used_memory`·`free_memory`·`available_memory`·`used_swap`.

- `stats.py` — spec §2의 숫자를 모두 다시 낸다(이 폴더의 파일 이름 그대로 읽는다): `python3 -I stats.py`.
- `deps-0.36.1.txt` — 같은 프로그램을 `sysinfo =0.36.1`(`system` 기능만)로 다시 빌드할 때의 의존성. 0.36.1에서는 `System::new()`가 `Result`가 아니라 `.unwrap()`을 뺀다(저장된 `.rs`는 0.36.1용).

읽은 것은 spec `../2026-12-12-worker-overload-design.md` §2.
