-- Watch and iPad (30 Nov 2026). An app device says which Apple device it is;
-- a curve says whether its owner sent it or a hub that only watched the run;
-- hub_runs keeps runs a hub saw but didn't start (no record of its own)
-- until the owner's record arrives and gets the curve.
ALTER TABLE devices ADD COLUMN platform TEXT CHECK (platform IS NULL OR platform IN ('iphone', 'watch', 'ipad'));
ALTER TABLE shot_curves ADD COLUMN origin TEXT NOT NULL DEFAULT 'owner' CHECK (origin IN ('owner', 'hub'));
CREATE TABLE hub_runs (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  hub_id        TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  run_id        TEXT NOT NULL CHECK (length(run_id) BETWEEN 1 AND 40),
  started_at    INTEGER,
  duration_ds   INTEGER NOT NULL CHECK (duration_ds >= 0),
  yield_dg      INTEGER,
  ended         TEXT CHECK (ended IS NULL OR ended IN ('auto', 'manual')),
  samples       TEXT NOT NULL,             -- JSON [[t_ds, w_dg], ...]
  n             INTEGER NOT NULL,
  samples_total INTEGER NOT NULL CHECK (samples_total >= n),
  shot_id       TEXT REFERENCES brews(id) ON DELETE SET NULL,
  attached_at   INTEGER,
  created_at    INTEGER NOT NULL,
  UNIQUE (hub_id, run_id)
) STRICT;
CREATE INDEX hub_runs_pending ON hub_runs (duration_ds, started_at) WHERE attached_at IS NULL;
