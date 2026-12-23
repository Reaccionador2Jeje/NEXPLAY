-- NEXPLAY runtime modes: local-first scheduling (ADR-0001).
-- A provider's runtime_mode is 'local' (the player's own host) or 'remote'
-- (a community/provider host that must be stream-ready to receive work).
ALTER TABLE providers ADD COLUMN runtime_mode TEXT NOT NULL DEFAULT 'remote' CHECK (runtime_mode IN ('local', 'remote'));
ALTER TABLE providers ADD COLUMN gpu_passthrough INTEGER NOT NULL DEFAULT 0 CHECK (gpu_passthrough IN (0, 1));
ALTER TABLE providers ADD COLUMN stream_ready INTEGER NOT NULL DEFAULT 0 CHECK (stream_ready IN (0, 1));
ALTER TABLE sessions ADD COLUMN runtime_mode TEXT NOT NULL DEFAULT 'remote' CHECK (runtime_mode IN ('local', 'remote'));

CREATE INDEX IF NOT EXISTS idx_providers_runtime_mode
  ON providers(runtime_mode, status, last_seen_at);
