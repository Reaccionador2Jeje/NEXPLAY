-- Community provider onboarding and moderation.
-- Existing administrator-created providers remain approved for backwards compatibility.
ALTER TABLE providers ADD COLUMN approved INTEGER NOT NULL DEFAULT 1 CHECK (approved IN (0, 1));
ALTER TABLE providers ADD COLUMN revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1));
ALTER TABLE providers ADD COLUMN region TEXT NOT NULL DEFAULT 'unknown';

CREATE INDEX IF NOT EXISTS idx_providers_approval_status
  ON providers(approved, revoked, status, last_seen_at);

-- Store only a SHA-256 digest of the Cloudflare-provided client IP.
-- Entries are used for a small self-service enrollment rate limit.
CREATE TABLE IF NOT EXISTS provider_registration_limits (
  ip_hash TEXT PRIMARY KEY,
  window_started_at INTEGER NOT NULL,
  request_count INTEGER NOT NULL DEFAULT 0
);
ALTER TABLE providers ADD COLUMN accepting_sessions INTEGER NOT NULL DEFAULT 1 CHECK (accepting_sessions IN (0, 1));
