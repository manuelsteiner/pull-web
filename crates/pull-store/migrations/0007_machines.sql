-- Espresso machines. The BLE token is a secret every controller (hub, iOS
-- app) needs to talk to the machine; it only changes when the machine is
-- paired again. Machine settings (temperature, steam, standby) stay on the
-- machine and are never stored here.
CREATE TABLE machines (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  model         TEXT NOT NULL DEFAULT '' CHECK (length(model) <= 60),
  serial        TEXT NOT NULL DEFAULT '' CHECK (length(serial) <= 60),
  ble_token     TEXT CHECK (ble_token IS NULL OR length(ble_token) = 64),
  token_set_at  INTEGER,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
) STRICT;

-- The machine a hub controls; NULL = the only machine, if there is one.
ALTER TABLE hubs ADD COLUMN machine_id TEXT REFERENCES machines(id) ON DELETE SET NULL;
