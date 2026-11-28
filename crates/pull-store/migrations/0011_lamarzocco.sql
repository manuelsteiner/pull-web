-- La Marzocco cloud: the account behind a machine, for its pre-brewing /
-- pre-infusion. The password is needed to sign in again, so it is kept;
-- it is write-only through every API and never logged. Access tokens stay
-- in memory.
ALTER TABLE machines ADD COLUMN lm_username TEXT;
ALTER TABLE machines ADD COLUMN lm_password TEXT;
-- The serial La Marzocco knows the machine by (the machine's own, or the
-- account's first coffee machine).
ALTER TABLE machines ADD COLUMN lm_serial TEXT;
-- Last read pre-brewing (JSON, pull_service::lamarzocco::PreBrew), the
-- last error code (signin, policy, unreachable, offline) and when.
ALTER TABLE machines ADD COLUMN lm_state TEXT;
ALTER TABLE machines ADD COLUMN lm_error TEXT;
ALTER TABLE machines ADD COLUMN lm_read_at INTEGER;

-- This server's installation for La Marzocco: an id and a P-256 key
-- (PKCS#8 DER, base64), registered once at /auth/init.
CREATE TABLE lm_installation (
  id               INTEGER PRIMARY KEY CHECK (id = 1),
  installation_id  TEXT NOT NULL,
  private_key      TEXT NOT NULL,
  registered_at    INTEGER
) STRICT;
