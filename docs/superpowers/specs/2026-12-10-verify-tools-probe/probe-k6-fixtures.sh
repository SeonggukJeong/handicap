#!/bin/sh
# 읽기 테스트의 입력이 될 k6 결과를 받는다(카운터 다섯 · 닫힌 포트 · 상대 경로 출력).
# 쓰는 법: sh probe-k6-fixtures.sh <결과를 쓸 폴더>   — 포트 18765가 비어 있고 18766이 닫혀 있어야 한다.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
D=${1:?결과 폴더를 준다}
mkdir -p "$D/rel"
U=http://127.0.0.1:18765
python3 -I "$HERE/srv.py" > "$D/srv.log" 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1
k6 version > "$D/k6-version.txt"
run_k6() {
  OUT="$D/$1.json" URL="$2" MODE="$3" k6 run --quiet --no-color --no-usage-report "$HERE/s.js" > "$D/$1.out" 2>&1
  echo "$1 exit=$?"
}
run_k6 k6-slow "$U/slow" vus
run_k6 k6-rate "$U/fast" rate
run_k6 k6-err "$U/err" vus
run_k6 k6-closed "http://127.0.0.1:18766/fast" vus
# 상대 경로로 준 결과 파일이 k6를 띄운 작업 폴더에 생기는가
( cd "$D/rel" && OUT=summary.json URL="$U/fast" MODE=vus k6 run --quiet --no-color --no-usage-report "$HERE/s.js" > run.out 2>&1; echo "rel exit=$?" )
ls "$D/rel"
