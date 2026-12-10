#!/bin/sh
# k6·oha의 실제 출력을 받는 실측 스크립트(설계 문서 T1–T14의 근거).
# 쓰는 법: sh probe.sh <결과를 쓸 폴더>   — 포트 18765가 비어 있어야 한다.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
D=${1:?결과 폴더를 준다}
mkdir -p "$D"
U=http://127.0.0.1:18765
python3 -I "$HERE/srv.py" > "$D/srv.log" 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1

k6 version > "$D/k6-version.txt"
oha --version > "$D/oha-version.txt"

echo "== oha slow (-c 2)"
oha -c 2 -z 2s -w --no-tui --output-format json "$U/slow" > "$D/oha-slow.json"; echo "exit=$?"
echo "conns reqs: $(curl -s $U/stat)"
echo "== oha rate (-q 50 -c 4)"
oha -q 50 -c 4 -z 2s -w --no-tui --output-format json "$U/fast" > "$D/oha-rate.json"; echo "exit=$?"
echo "conns reqs: $(curl -s $U/stat)"
echo "== oha err (늘 500)"
oha -c 2 -z 1s -w --no-tui --output-format json "$U/err" > "$D/oha-err.json"; echo "exit=$?"
echo "== oha refused (닫힌 포트)"
oha -c 2 -n 4 --no-tui --output-format json "http://127.0.0.1:18799/x" > "$D/oha-refused.json"; echo "exit=$?"

run_k6() {
  OUT="$D/$1.json" URL="$2" MODE="$3" k6 run --quiet --no-color --no-usage-report "$HERE/s.js" > "$D/$1.out" 2>&1
  echo "exit=$?"
  echo "conns reqs: $(curl -s $U/stat)"
}
echo "== k6 slow (VU 2)"; run_k6 k6-slow "$U/slow" vus
echo "== k6 rate (초당 50, VU 4)"; run_k6 k6-rate "$U/fast" rate
echo "== k6 err (늘 500)"; run_k6 k6-err "$U/err" vus
