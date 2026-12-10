#!/bin/sh
# JMeter의 실제 출력을 받는 실측 스크립트.
# 쓰는 법: sh probe-jmeter.sh <apache-jmeter 폴더> <결과를 쓸 폴더>   — 포트 18765가 비어 있어야 한다.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
JM=${1:?apache-jmeter 폴더를 준다}
D=${2:?결과 폴더를 준다}
mkdir -p "$D"
U=http://127.0.0.1:18765
python3 -I "$HERE/srv.py" > "$D/srv.log" 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1

"$JM/bin/jmeter" --version > "$D/jmeter-version.txt" 2>&1

run_jm() {
  rm -f "$D/$1.jtl"
  "$JM/bin/jmeter" -n -t "$HERE/plan.jmx" -l "$D/$1.jtl" -j "$D/$1.log" \
    -Jpath="$2" -Jthreads="$3" -Jsecs=2 \
    -Jjmeter.save.saveservice.output_format=csv \
    -Jjmeter.save.saveservice.print_field_names=true > "$D/$1.out" 2>&1
  echo "exit=$?"
  echo "conns reqs: $(curl -s $U/stat)"
}
echo "== jmeter slow (스레드 2)"; run_jm jm-slow /slow 2
echo "== jmeter fast (스레드 2)"; run_jm jm-fast /fast 2
echo "== jmeter err (늘 500)"; run_jm jm-err /err 2
