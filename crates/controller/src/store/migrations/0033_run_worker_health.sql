-- migration 0033: 부하기 상태(초마다) + run에 참여한 부하기 목록. 없는 값은 NULL(0이 아님).
CREATE TABLE IF NOT EXISTS run_worker_health_seconds (
  run_id TEXT NOT NULL,
  worker_id TEXT NOT NULL,
  ts_second INTEGER NOT NULL,
  delay_max_us INTEGER NOT NULL,
  proc_cpu_permille INTEGER,
  sys_cpu_permille INTEGER,
  proc_mem_bytes INTEGER,
  used_mem_bytes INTEGER,
  swap_used_bytes INTEGER,
  PRIMARY KEY (run_id, worker_id, ts_second)
);
CREATE TABLE IF NOT EXISTS run_workers (
  run_id TEXT NOT NULL,
  worker_id TEXT NOT NULL,
  reports_health INTEGER NOT NULL,
  hostname TEXT,
  cpu_count INTEGER,
  total_mem_bytes INTEGER,
  PRIMARY KEY (run_id, worker_id)
);
