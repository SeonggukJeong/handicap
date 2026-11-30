-- migration 0032: 「본문까지」 응답 시간 분포(창마다). run_metrics와 같은 열쇠(run, 초, 스텝, 부하기)로 한 행.
-- 헤더까지 분포(run_metrics.hdr_histogram)는 그대로 두고 본문까지 분포만 여기에 둔다.
CREATE TABLE IF NOT EXISTS run_metrics_body (
  run_id TEXT NOT NULL REFERENCES runs(id),
  ts_second INTEGER NOT NULL,
  step_id TEXT NOT NULL,
  worker_id TEXT NOT NULL DEFAULT '',
  hdr_histogram BLOB NOT NULL,
  failed_hdr_histogram BLOB,
  PRIMARY KEY(run_id, ts_second, step_id, worker_id)
);
