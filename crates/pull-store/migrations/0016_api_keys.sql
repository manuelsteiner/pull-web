-- One kind of API key, with scopes (pull_domain::scopes), for scripts and
-- assistants. Phones and hubs stay devices with their own fixed rights; a
-- connector (claude.ai) signs in with OAuth and gets its scopes there.
CREATE TABLE api_keys (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  token_hash    TEXT NOT NULL UNIQUE CHECK (length(token_hash) = 64),
  scopes        TEXT NOT NULL,
  expires_at    INTEGER,
  created_at    INTEGER NOT NULL,
  last_used_at  INTEGER,
  revoked_at    INTEGER
) STRICT;

-- Firmware upload keys keep their token and their rights.
INSERT INTO api_keys (id, name, token_hash, scopes, created_at, last_used_at, revoked_at)
  SELECT id, name, token_hash, 'firmware:read firmware:serve firmware:upload', created_at, last_used_at, revoked_at FROM firmware_keys;
DROP TABLE firmware_keys;

-- Assistant tokens made in Settings (not a connector's own device) keep
-- their token, with today's rights: everything but firmware.
INSERT INTO api_keys (id, name, token_hash, scopes, created_at, last_used_at)
  SELECT id, name, token_hash, 'beans:read beans:write hubs:read hubs:write logs:read machine:read machine:write shots:read shots:write stats:read', created_at, last_seen_at
  FROM devices
  WHERE kind = 'agent' AND revoked_at IS NULL AND id NOT IN (SELECT device_id FROM oauth_clients WHERE device_id IS NOT NULL);
UPDATE devices SET revoked_at = unixepoch()
  WHERE kind = 'agent' AND revoked_at IS NULL AND id IN (SELECT id FROM api_keys);
