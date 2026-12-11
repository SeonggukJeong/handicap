#!/bin/sh
# JMeter를 자기 프로세스 묶음으로 띄우고 묶음째 끝냈을 때 Java까지 끝나는지, 종료 신호 포트가 어디에 묶이는지,
# 실행 속성으로 그 포트를 끌 수 있는지 실측.
# 쓰는 법: sh probe-jmeter-kill.sh <apache-jmeter 폴더> <결과를 쓸 폴더>   — 포트 18765가 비어 있어야 한다.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
JM=${1:?apache-jmeter 폴더를 준다}
D=${2:?결과 폴더를 준다}
mkdir -p "$D"
python3 -I "$HERE/srv.py" > "$D/srv.log" 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1

# start_group <이름> <-J 인자…> — 새 묶음으로 띄우고 묶음 번호(= 맏이 pid)를 $D/<이름>.pgid에 쓴다.
start_group() {
  name=$1; shift
  rm -f "$D/$name.jtl"
  python3 -I -c '
import os, subprocess, sys
d, name, args = sys.argv[1], sys.argv[2], sys.argv[3:]
out = open(os.path.join(d, name + ".out"), "wb")
p = subprocess.Popen(args, cwd=d, stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=False, preexec_fn=os.setpgrp)
open(os.path.join(d, name + ".pgid"), "w").write(str(p.pid))
' "$D" "$name" "$JM/bin/jmeter" -n -t "$HERE/plan.jmx" -l "$D/$name.jtl" -j "$D/$name.log" \
    -Jpath=/fast -Jthreads=2 -Jsecs=40 "$@" \
    -Jjmeter.save.saveservice.output_format=csv -Jjmeter.save.saveservice.print_field_names=true
}
group() { ps -axo pid,pgid,comm | awk -v g="$1" '$2 == g { print "  pid=" $1 " " $3 }'; }
java_of() { ps -axo pid,pgid,comm | awk -v g="$1" '$2 == g && $3 ~ /java/ { print $1 }'; }
ports() { lsof -nP -a -p "$1" -i 2>/dev/null | awk 'NR > 1 { print "  " $8 " " $9 " " $10 }' | grep -v '18765' ; }

echo "== 하나 띄우기"
start_group jm-kill-a
A=$(cat "$D/jm-kill-a.pgid")
sleep 8
echo "묶음의 프로세스:"; group "$A"
JA=$(java_of "$A")
echo "java가 연 포트(정답 서버로 가는 연결 빼고):"; ports "$JA"

echo "== 도는 중에 하나 더(포트가 부딪칠 때)"
start_group jm-kill-b
B=$(cat "$D/jm-kill-b.pgid")
sleep 8
JB=$(java_of "$B")
echo "둘째 java가 연 포트:"; ports "$JB"
echo "둘째의 JTL 줄 수: $(wc -l < "$D/jm-kill-b.jtl")"

echo "== 실행 속성 jmeterengine.nongui.port=0"
start_group jm-kill-c -Jjmeterengine.nongui.port=0
C=$(cat "$D/jm-kill-c.pgid")
sleep 8
JC=$(java_of "$C")
echo "셋째 java가 연 포트:"; ports "$JC"
echo "셋째의 JTL 줄 수: $(wc -l < "$D/jm-kill-c.jtl")"

echo "== 묶음째 끝내기"
for g in "$A" "$B" "$C"; do
  /bin/kill -KILL -- "-$g"; echo "kill 종료 코드=$? (묶음 $g)"
done
sleep 1
for g in "$A" "$B" "$C"; do
  echo "끝낸 뒤 묶음 $g 에 남은 프로세스: $(group "$g" | wc -l | tr -d ' ')"
done
/bin/kill -KILL -- "-$A" 2>/dev/null; echo "이미 없는 묶음에 보낸 kill의 종료 코드=$?"
