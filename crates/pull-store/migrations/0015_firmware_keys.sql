-- Keys for uploading firmware from a script (tools/ota-release.sh): they
-- can store and serve signed releases, nothing else. Only the hash is kept.
CREATE TABLE firmware_keys (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  token_hash    TEXT NOT NULL UNIQUE,
  created_at    INTEGER NOT NULL,
  last_used_at  INTEGER,
  revoked_at    INTEGER
) STRICT;
