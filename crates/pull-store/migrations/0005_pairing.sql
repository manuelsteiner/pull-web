-- Phone pairing (docs/api.md): a code from the web, shown as a QR code,
-- single use, five minutes. Only its hash is stored.
CREATE TABLE pairing_codes (
  code_hash   TEXT PRIMARY KEY CHECK (length(code_hash) = 64),
  expires_at  INTEGER NOT NULL,
  used_at     INTEGER
) STRICT;
