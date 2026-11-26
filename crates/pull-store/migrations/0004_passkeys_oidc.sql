-- Web sign-in beyond the password (docs/data-model.md): passkeys and OIDC.

CREATE TABLE passkeys (
  id            TEXT PRIMARY KEY,            -- credential id, base64url
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  credential    TEXT NOT NULL,               -- webauthn-rs Passkey as JSON
  created_at    INTEGER NOT NULL,
  last_used_at  INTEGER
) STRICT;

CREATE TABLE oidc_identities (
  issuer      TEXT NOT NULL,
  subject     TEXT NOT NULL,
  name        TEXT NOT NULL DEFAULT '',     -- e.g. the provider's email, for Settings
  created_at  INTEGER NOT NULL,
  last_used_at INTEGER,
  PRIMARY KEY (issuer, subject)
) STRICT;
