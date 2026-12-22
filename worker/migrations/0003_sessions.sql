CREATE TABLE IF NOT EXISTS sessions (
  session_id TEXT PRIMARY KEY,
  provider_id TEXT NOT NULL REFERENCES providers(provider_id) ON DELETE RESTRICT,
  game_id TEXT NOT NULL,
  instance_name TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('provisioning', 'ready', 'stopping', 'stopped', 'failed')),
  command_id TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  error TEXT
);

CREATE INDEX IF NOT EXISTS idx_sessions_provider_status
  ON sessions(provider_id, status, created_at);

CREATE INDEX IF NOT EXISTS idx_sessions_status_updated
  ON sessions(status, updated_at);
