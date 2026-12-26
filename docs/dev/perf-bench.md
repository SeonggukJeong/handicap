# Performance bench — §4.3 acceptance

This document tracks the manual-bench numbers for MVP §4.3 acceptance:
- Single worker sustains ≥ 5,000 RPS against a 1 KB JSON GET
- Metrics-on vs metrics-off throughput delta ≤ 5 %
- Controller idle RSS ≤ 256 MB, in-run RSS ≤ 512 MB
- Report page initial render ≤ 2 s for 10k metric rows

## Procedure

1. Start wiremock in a terminal: `docker run --rm -p 9001:8080 wiremock/wiremock:3.5.4`
2. Stub a 1 KB JSON GET (see `scripts/wiremock-stub.sh` once Task 17 lands).
3. Run `just bench-throughput` (lands in Task 17).
4. Record numbers in the table below.

## History

| Date | Slice | Variant | RPS | p50 ms | p95 ms | p99 ms | Ctrl RSS | Worker RSS | Notes |
|---|---|---|---:|---:|---:|---:|---|---|---|
| 2026-05-28 | pre-6 | host process | 18326 | 1 | 6 | 10 | 14 MB | 33 MB | Baseline. 100 VUs / 30 s / `GET /ping` (small JSON, not the 1 KB target — Task 17 will switch). Last-20s mean RPS. Worker RSS sampled mid-run (process exits on terminal). Wiremock 3.5.4 on `:19001`, controller on `:18080/:18081`. |
| 2026-05-29 | 6 | subprocess + 1KB | 20389 | 8 | 17 | 24 | 14.5 MB | n/a (post-bench worker exited) | Post-Slice-6 baseline via `just bench-throughput`. 200 VUs / 30 s + 2 s ramp / `GET /big` (≈1 KB random base64 body). count=611,893; rps from `summary.rps` (entire-run mean). Wiremock 3.5.4 in Docker on `:9001`, controller on `:18080/:18081`, subprocess dispatcher, release binaries. Meets §4.3 (≥5,000 RPS, p95 < 100 ms) on M-series macOS. Worker RSS not sampled — the worker exits when the run terminates and the script only measures the controller. |
| 2026-12-27 | v0.20.0 | subprocess + 1KB, 응답기 바꿈 | 90810 | <1 | <1 | <1 | 21–22 MB | 35–37 MB(run 중 최대, 두 번만 잼) | 200 VUs / 15 s + 2 s ramp × 3회, RPS 91,020 · 90,667 · 90,743(표의 값은 평균). 응답기는 wiremock이 아니라 `.claude/skills/live-verify/responder.py 19997 0 --body-bytes 1024`(지연 없음)이고 Apple M4 Pro 12코어 한 대에서 부하기와 함께 돎 — 위 두 줄과 바로 견주지 말 것(응답기가 다르다). 명령: `VUS=200 DURATION=15 BIN_DIR=target/release RESPONDER_URL=http://127.0.0.1:19997 ./scripts/bench-throughput.sh`. |

## Why this is manual, not CI

Performance tests on shared CI runners are flaky (noisy neighbors). We document
the procedure and a `just bench-throughput` recipe so any engineer can
reproduce locally, and we record regressions when they happen.
