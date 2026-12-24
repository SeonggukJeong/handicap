-- migration 0039: 부하기가 센 새 연결 수(초마다). 새 연결이 0인 초는 줄이 없다.
CREATE TABLE IF NOT EXISTS run_connection_seconds (
  run_id TEXT NOT NULL,
  worker_id TEXT NOT NULL,
  ts_second INTEGER NOT NULL,
  opened INTEGER NOT NULL,
  PRIMARY KEY (run_id, worker_id, ts_second)
);
