-- migration 0031: Jennifer 연결(행 하나) · run별 수집 기록 · 수집한 응답 표본 (spec 2026-11-28-jennifer-metrics-design).
CREATE TABLE IF NOT EXISTS jennifer_connections (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  base_url TEXT NOT NULL,
  token TEXT NOT NULL,
  node_cores INTEGER,
  poll_seconds INTEGER NOT NULL,
  baselines_json TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS run_jennifer (
  run_id TEXT PRIMARY KEY,
  snapshot_json TEXT,
  domains_json TEXT,
  started_ms INTEGER NOT NULL,
  ended_ms INTEGER,
  skipped INTEGER NOT NULL DEFAULT 0,
  note TEXT
);
CREATE TABLE IF NOT EXISTS run_jennifer_samples (
  run_id TEXT NOT NULL,
  connection_id INTEGER NOT NULL,
  domain_id INTEGER NOT NULL,
  seq INTEGER NOT NULL,
  sent_ms INTEGER NOT NULL,
  recv_ms INTEGER NOT NULL,
  ok INTEGER NOT NULL,
  error_kind TEXT,
  http_status INTEGER,
  body_gz BLOB,
  PRIMARY KEY (run_id, connection_id, domain_id, seq)
);
