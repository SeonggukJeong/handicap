#!/bin/sh
# k6가 시간이 끝난 뒤 진행 중인 요청을 기다리는지 실측(응답 3초 · 길이 2초).
# 쓰는 법: sh probe-k6-end.sh <결과를 쓸 폴더>
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
D=${1:?결과 폴더를 준다}
mkdir -p "$D"
U=http://127.0.0.1:18765
python3 -I "$HERE/srv.py" > "$D/srv.log" 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1
for mode in vus rate; do
  echo "== k6 $mode → /wait3"
  START=$(date +%s)
  OUT="$D/k6-end-$mode.json" URL="$U/wait3" MODE="$mode" k6 run --quiet --no-color --no-usage-report "$HERE/s.js" > "$D/k6-end-$mode.out" 2>&1
  echo "exit=$? wall=$(( $(date +%s) - START ))s"
  echo "conns reqs(서버가 받은 수, 이 줄의 요청 포함): $(curl -s $U/stat)"
done
