-- OAuth for the MCP server (docs/mcp.md). pull-web is its own authorization
-- server. Secrets, codes and tokens are stored as SHA-256 hashes only.

-- A registered client (Dynamic Client Registration or a Client ID Metadata
-- Document, then `id` is that URL). It becomes a device of kind `agent` when
-- the owner first approves it; revoking that device ends all its tokens.
CREATE TABLE oauth_clients (
  id             TEXT PRIMARY KEY CHECK (length(id) BETWEEN 1 AND 2000),
  name           TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  redirect_uris  TEXT NOT NULL,           -- JSON array of strings
  secret_hash    TEXT,                    -- confidential clients only
  metadata_url   INTEGER NOT NULL DEFAULT 0 CHECK (metadata_url IN (0, 1)),
  device_id      TEXT REFERENCES devices(id) ON DELETE SET NULL,
  created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE oauth_codes (
  code_hash       TEXT PRIMARY KEY CHECK (length(code_hash) = 64),
  client_id       TEXT NOT NULL REFERENCES oauth_clients(id) ON DELETE CASCADE,
  device_id       TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  redirect_uri    TEXT NOT NULL,
  challenge       TEXT NOT NULL,
  resource        TEXT NOT NULL,
  scope           TEXT NOT NULL,
  expires_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE oauth_tokens (
  token_hash   TEXT PRIMARY KEY CHECK (length(token_hash) = 64),
  kind         TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
  client_id    TEXT NOT NULL REFERENCES oauth_clients(id) ON DELETE CASCADE,
  device_id    TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  resource     TEXT NOT NULL,
  scope        TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  expires_at   INTEGER NOT NULL
) STRICT;

CREATE INDEX oauth_tokens_device ON oauth_tokens (device_id);
