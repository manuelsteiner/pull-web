-- Machines are gear like brewers (17 Dec): a note, archived instead of
-- deleted once shots use them, and every espresso shot says which machine
-- made it. Hub shots take the hub's machine, the app sends the machine it
-- pulled on, anything else the last shot's (see Store::machine_for_new).
ALTER TABLE machines ADD COLUMN note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 200);
ALTER TABLE machines ADD COLUMN archived_at INTEGER;
ALTER TABLE brews ADD COLUMN machine_id TEXT REFERENCES machines(id) ON DELETE SET NULL;
CREATE INDEX brews_by_machine ON brews (machine_id) WHERE machine_id IS NOT NULL;

-- Shots so far: a hub's shots were made on the machine it is assigned to...
UPDATE brews SET machine_id = (SELECT h.machine_id FROM hubs h WHERE h.device_id = brews.device_id)
 WHERE method = 'espresso' AND machine_id IS NULL;
-- ...and with a single machine, every shot was made on it.
UPDATE brews SET machine_id = (SELECT id FROM machines)
 WHERE method = 'espresso' AND machine_id IS NULL AND (SELECT COUNT(*) FROM machines) = 1;
