#!/bin/sh
# JMeter가 시간이 끝난 뒤 진행 중인 요청을 어떻게 하는지, 응답을 받지 못한 요청이 JTL에 어떻게 적히는지 실측.
# 쓰는 법: sh probe-jmeter-end.sh <apache-jmeter 폴더> <결과를 쓸 폴더>   — 포트 18765가 비어 있고 18766은 닫혀 있어야 한다.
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

# run_jm <이름> <계획> <-J 인자…>
run_jm() {
  name=$1; plan=$2; shift 2
  rm -f "$D/$name.jtl"
  START=$(date +%s)
  ( cd "$D" && "$JM/bin/jmeter" -n -t "$HERE/$plan" -l "$D/$name.jtl" -j "$D/$name.log" "$@" \
    -Jjmeter.save.saveservice.output_format=csv \
    -Jjmeter.save.saveservice.print_field_names=true > "$D/$name.out" 2>&1 )
  echo "exit=$? wall=$(( $(date +%s) - START ))s samples=$(($(wc -l < "$D/$name.jtl") - 1))"
  echo "conns reqs(서버가 받은 수, 이 줄의 요청 포함): $(curl -s $U/stat)"
}
echo "== 스레드 묶음 2 · 2초 → /wait3 (응답 3초)"
run_jm jm-end-vus plan.jmx -Jpath=/wait3 -Jthreads=2 -Jsecs=2
echo "== 도착 수 고정 초당 5 · 2초 → /wait3"
run_jm jm-end-rate plan-rate.jmx -Jpath=/wait3 "-Jschedule=rate(5/sec) even_arrivals(2 sec)"
echo "== 닫힌 포트(18766) 스레드 1 · 1초"
run_jm jm-closed plan.jmx -Jport=18766 -Jthreads=1 -Jsecs=1
echo "== 응답 전에 끊는 서버(/drop) 스레드 1 · 1초"
run_jm jm-drop plan.jmx -Jpath=/drop -Jthreads=1 -Jsecs=1
