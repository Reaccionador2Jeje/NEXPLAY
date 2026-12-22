ALTER TABLE sessions ADD COLUMN game_profile_id TEXT;

CREATE TABLE IF NOT EXISTS game_profiles (
  profile_id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  launcher TEXT NOT NULL CHECK (launcher IN ('steam', 'heroic')),
  launch_target TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_game_profiles_enabled_name
  ON game_profiles(enabled, name);
