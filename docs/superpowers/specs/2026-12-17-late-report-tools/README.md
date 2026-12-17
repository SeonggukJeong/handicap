# 보고 늦음 재현 도구 (usage-fixes 2c)

워크트리 루트에서(포트 18097–18099·19999가 비었는지 먼저 본다, `D` = 이 폴더, `T` = 임시 폴더):

1. `echo 0 > $T/d` · `python3 .claude/skills/live-verify/responder.py 19999 50 &`
2. `./target/debug/controller --db $T/l.db --rest 127.0.0.1:18099 --grpc 127.0.0.1:18098 --worker-mode pool &`
3. `python3 $D/proxy.py 18097 18098 $T/d &` — 부하기 → 컨트롤러 방향만 `$T/d`의 ms만큼 늦추는 중계기(순서 보존, 값은 도는 중에 바꿔도 됨).
4. 부하기 셋: `./target/debug/worker --controller http://127.0.0.1:18098 --worker-id late-a &`(b도 같음), `late-c`만 `18097`.
5. `python3 $D/measure.py http://127.0.0.1:18099 $T/d <지연 ms> 6 45 [생각 시간 ms]` — 지연은 run 시작 8초 뒤에 켜지고, 14초 뒤부터 1초마다 잰다.
   - 비율 = 그려진 마지막 초의 건수 ÷ 그 앞 10초 평균. `trim=1`은 2b까지의 화면(최대 초에서 1초 잘라냄), `trim=3`은 비교용, `trim=edge`는 2c가 그리는 마지막 초(`live_edge.shown_through`까지, 옅은 선 포함). `late_polls`는 늦은 부하기가 있던 폴링 수, `no_edge_polls`는 `live_edge`가 없던 폴링 수.
   - `lag_med` = 응답을 받은 시각 − 그려진 마지막 초(초의 시작 시각)의 중앙값.
6. `python3 $D/abort.py $T/d <지연 ms>` — run 시작 20초 뒤 중단하고 리포트 끝 8초의 건수를 1초마다 8번 찍는다.
