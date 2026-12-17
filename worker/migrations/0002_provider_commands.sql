CREATE TABLE IF NOT EXISTS provider_commands (
  command_id TEXT PRIMARY KEY,
  provider_id TEXT NOT NULL REFERENCES providers(provider_id) ON DELETE CASCADE,
  command_json TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('queued', 'leased', 'succeeded', 'failed')),
  attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0 AND attempts <= 5),
  created_at INTEGER NOT NULL,
  lease_expires_at INTEGER,
  result_json TEXT,
  error TEXT,
  completed_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_provider_commands_poll
  ON provider_commands(provider_id, status, created_at);

CREATE INDEX IF NOT EXISTS idx_provider_commands_lease
  ON provider_commands(status, lease_expires_at);
