#!/bin/sh
# 「초당 도착 수 고정」(Open Model Thread Group) 실행이 끝난 뒤 JMeter 프로세스가 언제 끝나는지 실측.
# 쓰는 법: sh probe-jmeter-exit.sh <apache-jmeter 폴더> <결과를 쓸 폴더>   — 포트 18765가 비어 있어야 한다.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
JM=${1:?apache-jmeter 폴더를 준다}
D=${2:?결과 폴더를 준다}
mkdir -p "$D"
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
    -Jjmeterengine.nongui.port=0 \
    -Jjmeter.save.saveservice.output_format=csv \
    -Jjmeter.save.saveservice.print_field_names=true > "$D/$name.out" 2>&1 )
  echo "$name exit=$? wall=$(( $(date +%s) - START ))s samples=$(($(wc -l < "$D/$name.jtl") - 1)) 응답 없음=$(grep -c 'Non HTTP' "$D/$name.jtl")"
}
run_jm jm-exit-rate plan-rate.jmx -Jpath=/fast "-Jschedule=rate(50/sec) even_arrivals(2 sec)"
run_jm jm-exit-rate-forced plan-rate.jmx -Jpath=/fast "-Jschedule=rate(50/sec) even_arrivals(2 sec)" -Jjmeterengine.force.system.exit=true
run_jm jm-exit-wait-forced plan-rate.jmx -Jpath=/wait3 "-Jschedule=rate(5/sec) even_arrivals(2 sec)" -Jjmeterengine.force.system.exit=true
run_jm jm-exit-vus plan.jmx -Jpath=/fast -Jthreads=2 -Jsecs=2
run_jm jm-exit-vus-forced plan.jmx -Jpath=/fast -Jthreads=2 -Jsecs=2 -Jjmeterengine.force.system.exit=true
echo "종료 신호 포트를 끈 실행의 출력에 포트 글이 있는 줄 수: $(grep -c 'message on port' "$D/jm-exit-rate.out")"
