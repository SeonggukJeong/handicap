#!/bin/zsh
# 도착률(open-loop) run 하나를 로컬 응답기에 걸고, 5초마다 부하기·컨트롤러의 메모리(RSS, KB)와
# 부하기 CPU 시간을 찍는다. 부하기 메모리가 누적 반복 수에 비례해 느는지 보는 용도.
#
# 쓰는 법(리포 루트 또는 워크트리 루트에서, 릴리즈 빌드 뒤):
#   cargo build --release -p handicap-worker --bin worker -p handicap-controller --bin controller
#   zsh scripts/open-loop-mem.sh <이름표> <초당 반복> <동시 요청 상한> <실행 시간(초)> [바이너리 폴더]
# 예: zsh scripts/open-loop-mem.sh a 2000 200 120
# 바이너리 폴더(기본 target/release)에는 controller와 worker가 있어야 한다 — 다른 커밋의 빌드를
# 따로 복사해 두고 비교할 때 쓴다(예: target/open-loop-mem-base).
#
# 포트 8099(REST)·8098(gRPC)·9997(응답기)을 쓴다 — 돌리기 전에 비어 있는지 확인할 것.
set -u
TAG=$1; RPS=$2; MIF=$3; DUR=$4; BIN=${5:-target/release}
cd "$(dirname "$0")/.." || exit 1
DB=/tmp/open-loop-mem-$TAG.db
rm -f "$DB" "$DB-wal" "$DB-shm"
python3 .claude/skills/live-verify/responder.py 9997 1 > /tmp/open-loop-mem-$TAG-responder.log 2>&1 &
RESP=$!
"$BIN/controller" --db "$DB" --rest 127.0.0.1:8099 --grpc 127.0.0.1:8098 \
  --worker-bin "$BIN/worker" > /tmp/open-loop-mem-$TAG-controller.log 2>&1 &
CTL=$!
# 중간에 끊겨도 띄운 것과 임시 파일을 치운다.
cleanup() {
  pkill -P $CTL 2>/dev/null
  kill $CTL $RESP 2>/dev/null
  rm -f "$DB" "$DB-wal" "$DB-shm" /tmp/open-loop-mem-$TAG-scn.yaml
}
trap cleanup EXIT INT TERM
sleep 2
printf 'version: 1\nname: mem\nsteps:\n  - id: 0123456789ABCDEFGHJKMNPQRS\n    type: http\n    name: ping\n    request:\n      method: GET\n      url: http://127.0.0.1:9997/\n' > /tmp/open-loop-mem-$TAG-scn.yaml
SID=$(jq -Rs '{yaml:.}' /tmp/open-loop-mem-$TAG-scn.yaml | curl -s -XPOST http://127.0.0.1:8099/api/scenarios -H 'content-type: application/json' -d @- | python3 -c 'import sys,json;print(json.load(sys.stdin)["id"])')
curl -s -o /dev/null -w 'create %{http_code}\n' -XPOST http://127.0.0.1:8099/api/runs -H 'content-type: application/json' \
  -d "{\"scenario_id\":\"$SID\",\"profile\":{\"target_rps\":$RPS,\"max_in_flight\":$MIF,\"duration_seconds\":$DUR},\"env\":{}}"
RID=$(curl -s "http://127.0.0.1:8099/api/scenarios/$SID/runs" | python3 -c 'import sys,json;print(json.load(sys.stdin)["runs"][0]["id"])')
echo "run $RID"
T=0
while true; do
  S=$(curl -s "http://127.0.0.1:8099/api/runs/$RID" | python3 -c 'import sys,json;print(json.load(sys.stdin)["status"])')
  # 부하기는 이 컨트롤러가 띄운 자식 프로세스다 — 다른 워크트리의 worker를 집지 않는다.
  WPID=$(pgrep -P $CTL | head -1)
  if [ -n "$WPID" ]; then
    WRSS=$(ps -o rss= -p $WPID | tr -d ' ')
    WCPU=$(ps -o cputime= -p $WPID | tr -d ' ')
  else
    WRSS=0; WCPU=-
  fi
  CRSS=$(ps -o rss= -p $CTL | tr -d ' ')
  echo "t=$T status=$S worker_rss_kb=$WRSS worker_cpu=$WCPU controller_rss_kb=$CRSS"
  case $S in completed|failed|aborted) break;; esac
  sleep 5; T=$((T+5))
  [ $T -gt $((DUR+60)) ] && break
done
curl -s "http://127.0.0.1:8099/api/runs/$RID/report" | python3 -c 'import sys,json;s=json.load(sys.stdin)["summary"];print("count",s["count"],"errors",s["errors"],"rps",round(s["rps"],1))'
