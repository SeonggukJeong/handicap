#!/bin/sh
# 검증 도구가 쓸 계획 파일 틀 둘(jmeter_vus.jmx · jmeter_rate.jmx)과 실행 인자를 그대로 써서 JMeter가 도는지 실측.
# 쓰는 법: sh probe-jmeter-plan.sh <apache-jmeter 폴더> <결과를 쓸 폴더>   — 포트 18765가 비어 있어야 한다.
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

# run_tmpl <이름> <틀> — 틀의 자리를 채워 <결과 폴더>/<이름>/plan.jmx로 쓰고 그 폴더에서 돌린다.
run_tmpl() {
  name=$1; tmpl=$2
  rm -rf "$D/$name"; mkdir -p "$D/$name"
  sed -e 's/{HOST}/127.0.0.1/' -e 's/{PORT}/18765/' -e "s/{KEY}/$name/" \
      -e 's/{THREADS}/3/' -e 's/{SECS}/2/' -e 's/{RPS}/50/' "$HERE/$tmpl" > "$D/$name/plan.jmx"
  START=$(date +%s)
  ( cd "$D/$name" && "$JM/bin/jmeter" -n -t plan.jmx -l result.jtl -j jmeter.log \
      -Jjmeter.save.saveservice.output_format=csv -Jjmeter.save.saveservice.print_field_names=true \
      -Jjmeterengine.nongui.port=0 -Jjmeterengine.force.system.exit=true > out.txt 2>&1 )
  echo "$name exit=$? wall=$(( $(date +%s) - START ))s samples=$(($(wc -l < "$D/$name/result.jtl") - 1)) 응답 없음=$(grep -c 'Non HTTP' "$D/$name/result.jtl")"
  echo "  만든 파일: $(ls "$D/$name" | tr '\n' ' ')"
  echo "  URL 칸: $(awk -F, 'NR > 1 { print $14 }' "$D/$name/result.jtl" | sort -u | tr '\n' ' ')"
  echo "  conns reqs: $(curl -s $U/stat)"
}
run_tmpl fixed-jmeter jmeter_vus.jmx
run_tmpl arrival-jmeter jmeter_rate.jmx
