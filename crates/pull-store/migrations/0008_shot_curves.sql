-- A shot's weight curve from the ShotStopper, uploaded by the hub after the
-- shot. Its own table so shot lists, stats and sync stay light.
CREATE TABLE shot_curves (
  shot_id         TEXT PRIMARY KEY REFERENCES brews(id) ON DELETE CASCADE,
  samples         TEXT NOT NULL,             -- JSON [[t_ds, w_dg], ...]
  n               INTEGER NOT NULL CHECK (n BETWEEN 2 AND 3000),
  samples_total   INTEGER NOT NULL CHECK (samples_total >= n),
  algo            INTEGER NOT NULL,          -- pull_domain::curve::ALGO of the values below
  first_drops_ds  INTEGER,
  mean_flow       REAL,                      -- g/s
  peak_flow       REAL,
  end_flow        REAL,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;
