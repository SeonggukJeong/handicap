#!/bin/sh
# JMeter의 「초당 도착 수 고정」(Open Model Thread Group) 실측.
# 쓰는 법: sh probe-jmeter-rate.sh <apache-jmeter 폴더> <결과를 쓸 폴더>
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

run_jm() {
  rm -f "$D/$1.jtl"
  "$JM/bin/jmeter" -n -t "$HERE/plan-rate.jmx" -l "$D/$1.jtl" -j "$D/$1.log" \
    -Jpath=/fast "-Jschedule=$2" \
    -Jjmeter.save.saveservice.output_format=csv \
    -Jjmeter.save.saveservice.print_field_names=true > "$D/$1.out" 2>&1
  echo "exit=$?"
  echo "samples: $(($(wc -l < "$D/$1.jtl") - 1))"
  echo "conns reqs: $(curl -s $U/stat)"
}
echo "== random_arrivals"; run_jm jm-rate-random "rate(50/sec) random_arrivals(2 sec)"
echo "== even_arrivals"; run_jm jm-rate-even "rate(50/sec) even_arrivals(2 sec)"
