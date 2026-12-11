#!/bin/bash
# 시험 측정: 상황마다 12초. 띄운 yes 프로세스는 적어 둔 pid만 죽인다.
BIN=/private/tmp/claude-501/s/913699038301/scratchpad/spike/target/release/overload_spike
OUT=/private/tmp/claude-501/s/913699038301/scratchpad/spike/out3.csv
: > "$OUT"
SECS=12

with_yes() { # $1 = yes 개수, 나머지 = 시험 인자
  local n=$1; shift
  local pids=()
  for _ in $(seq 1 "$n"); do yes > /dev/null & pids+=($!); done
  sleep 1
  "$BIN" "$@" >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt
  for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done
  wait 2>/dev/null
  sleep 2
}

"$BIN" quiet $SECS >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" io100 $SECS --self-io 100 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" io200 $SECS --self-io 200 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" io400 $SECS --self-io 400 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" self6 $SECS --self-busy 6 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" self12 $SECS --self-busy 12 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
"$BIN" self24 $SECS --self-busy 24 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt; sleep 2
with_yes 6  ext6_io100  $SECS --self-io 100
with_yes 12 ext12_io100 $SECS --self-io 100
with_yes 24 ext24_io100 $SECS --self-io 100
with_yes 12 ext12_quiet $SECS
"$BIN" alloc4 $SECS --alloc-gb 4 >> "$OUT" 2>> /private/tmp/claude-501/s/913699038301/scratchpad/spike/sp3.txt
echo done
