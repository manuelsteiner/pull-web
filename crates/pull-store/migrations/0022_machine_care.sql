-- Machine care: one log per machine (the hub's cleaning runs, the machine's
-- own backflush program as La Marzocco reports it, entries made by hand),
-- and when a backflush is due. pull_domain::care has the kinds and the
-- defaults with their sources.
CREATE TABLE machine_care (
  id          TEXT PRIMARY KEY CHECK (length(id) = 15),
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN ('backflush', 'detergent', 'flush', 'water_filter', 'gasket', 'shower_screen', 'descale', 'other')),
  at          INTEGER NOT NULL,
  source      TEXT NOT NULL CHECK (source IN ('hub', 'web', 'app', 'machine')),
  device_id   TEXT REFERENCES devices(id) ON DELETE SET NULL,
  cycles      INTEGER CHECK (cycles IS NULL OR cycles BETWEEN 0 AND 100),
  duration_s  INTEGER CHECK (duration_s IS NULL OR duration_s BETWEEN 0 AND 3600),
  note        TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 500),
  created_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX machine_care_by_time ON machine_care (machine_id, at DESC);
-- The machine's own program, read again and again from the cloud: once.
CREATE UNIQUE INDEX machine_care_from_machine ON machine_care (machine_id, at) WHERE source = 'machine';

-- One unit per machine; NULL interval: that kind isn't tracked.
ALTER TABLE machines ADD COLUMN care_unit TEXT NOT NULL DEFAULT 'shots' CHECK (care_unit IN ('shots', 'days'));
ALTER TABLE machines ADD COLUMN backflush_every INTEGER DEFAULT 20 CHECK (backflush_every IS NULL OR backflush_every BETWEEN 1 AND 1000);
ALTER TABLE machines ADD COLUMN detergent_every INTEGER DEFAULT 60 CHECK (detergent_every IS NULL OR detergent_every BETWEEN 1 AND 1000);
-- Counting starts here when nothing was logged yet (NULL: when the machine was added).
ALTER TABLE machines ADD COLUMN care_from INTEGER;
UPDATE machines SET care_from = unixepoch();
