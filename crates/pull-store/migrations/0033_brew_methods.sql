-- no-transaction
-- Filter brews next to espresso shots (plan of 15 Dec): every method in one
-- `brews` table, the owner's brewers (V60, Origami, AeroPress…) like
-- grinders, recipes as free text, the water a brew used, and prep tools
-- marked for espresso, filter or both.
--
-- SQLite can't change a CHECK in place, so `brews` (wider `method`) and
-- `shot_curves` (longer curves: a pour over runs past 5 minutes at 10 Hz)
-- are rebuilt the documented 12-step way, foreign keys off while it
-- happens. Columns, constraints and indexes are copied as they are today;
-- espresso rows come through unchanged.
PRAGMA foreign_keys = OFF;
BEGIN;

CREATE TABLE brewers (
  id              TEXT PRIMARY KEY,
  name            TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 60),
  method          TEXT NOT NULL CHECK (method IN ('pourover', 'aeropress', 'immersion', 'hybrid', 'moka', 'siphon', 'turkish', 'coldbrew', 'other')),
  note            TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 200),
  archived_at     INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;

-- A recipe is free text; lines that start with a time ("0:45 to 150 g")
-- become cues while brewing (pull_domain::recipe). Dose and water are what
-- the text is written for, so the app can scale the weights.
CREATE TABLE recipes (
  id              TEXT PRIMARY KEY,
  name            TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 80),
  method          TEXT NOT NULL CHECK (method IN ('pourover', 'aeropress', 'immersion', 'hybrid', 'moka', 'siphon', 'turkish', 'coldbrew', 'other')),
  dose_dg         INTEGER CHECK (dose_dg IS NULL OR dose_dg BETWEEN 10 AND 2000),
  water_dg        INTEGER CHECK (water_dg IS NULL OR water_dg BETWEEN 100 AND 50000),
  water_temp_c    REAL CHECK (water_temp_c IS NULL OR water_temp_c BETWEEN 0 AND 100),
  text            TEXT NOT NULL DEFAULT '' CHECK (length(text) <= 4000),
  source_url      TEXT CHECK (source_url IS NULL OR length(source_url) <= 500),
  archived_at     INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE brews_new (
  id           TEXT PRIMARY KEY CHECK (length(id) = 15),
  method       TEXT NOT NULL DEFAULT 'espresso' CHECK (method IN ('espresso', 'pourover', 'aeropress', 'immersion', 'hybrid', 'moka', 'siphon', 'turkish', 'coldbrew', 'other')),
  bean_id      TEXT REFERENCES beans(id) ON DELETE SET NULL,
  grinder_id   TEXT REFERENCES grinders(id) ON DELETE SET NULL,
  started_at   INTEGER,
  duration_ds  INTEGER NOT NULL CHECK (duration_ds >= 0),
  yield_dg     INTEGER CHECK (yield_dg >= 0),
  target_g     INTEGER CHECK (target_g >= 0),
  source       TEXT CHECK (source IN ('paddle', 'hub', 'phone')),
  ended        TEXT CHECK (ended IN ('auto', 'manual')),
  dose_dg      INTEGER CHECK (dose_dg >= 0),
  grind        TEXT NOT NULL DEFAULT '' CHECK (length(grind) <= 40),
  rating       INTEGER CHECK (rating BETWEEN 1 AND 5),
  note         TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
  device_id    TEXT REFERENCES devices(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  deleted_at   INTEGER,
  grind_set_by_hand INTEGER NOT NULL DEFAULT 0,
  dose_set_by_hand  INTEGER NOT NULL DEFAULT 0,
  pre_brew_in_ds INTEGER CHECK (pre_brew_in_ds IS NULL OR pre_brew_in_ds BETWEEN 0 AND 600),
  pre_brew_out_ds INTEGER CHECK (pre_brew_out_ds IS NULL OR pre_brew_out_ds BETWEEN 0 AND 600),
  boiler_current_c REAL CHECK (boiler_current_c IS NULL OR boiler_current_c BETWEEN 0 AND 200),
  boiler_target_c REAL CHECK (boiler_target_c IS NULL OR boiler_target_c BETWEEN 0 AND 200),
  prep TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(prep) AND json_type(prep) = 'array'),
  prep_set_by_hand INTEGER NOT NULL DEFAULT 0,
  -- Filter brews (NULL / '' on shots):
  brewer_id    TEXT REFERENCES brewers(id) ON DELETE SET NULL,
  water_dg     INTEGER CHECK (water_dg IS NULL OR water_dg BETWEEN 0 AND 50000),   -- water poured (the scale at the stop, or typed)
  water_temp_c REAL CHECK (water_temp_c IS NULL OR water_temp_c BETWEEN 0 AND 100),
  recipe_id    TEXT REFERENCES recipes(id) ON DELETE SET NULL,
  recipe       TEXT NOT NULL DEFAULT '' CHECK (length(recipe) <= 4000)           -- as brewed: the recipe's text, or typed
) STRICT;

INSERT INTO brews_new (id, method, bean_id, grinder_id, started_at, duration_ds, yield_dg, target_g, source, ended, dose_dg, grind,
    rating, note, device_id, created_at, updated_at, deleted_at, grind_set_by_hand, dose_set_by_hand, pre_brew_in_ds, pre_brew_out_ds,
    boiler_current_c, boiler_target_c, prep, prep_set_by_hand)
  SELECT id, method, bean_id, grinder_id, started_at, duration_ds, yield_dg, target_g, source, ended, dose_dg, grind,
    rating, note, device_id, created_at, updated_at, deleted_at, grind_set_by_hand, dose_set_by_hand, pre_brew_in_ds, pre_brew_out_ds,
    boiler_current_c, boiler_target_c, prep, prep_set_by_hand
  FROM brews;
DROP TABLE brews;
ALTER TABLE brews_new RENAME TO brews;
CREATE INDEX brews_bean_started ON brews (bean_id, started_at);
CREATE INDEX brews_started ON brews (started_at);
CREATE INDEX brews_match ON brews (duration_ds, started_at);
CREATE INDEX brews_grinder ON brews (grinder_id);
CREATE INDEX brews_method_started ON brews (method, started_at);
CREATE INDEX brews_brewer ON brews (brewer_id);

-- Up to 6000 samples (10 minutes at 10 Hz). `marks`: taps during a brew,
-- [[t_ds, "bloom" | "first_drip" | "press" | "drawdown"], …].
CREATE TABLE shot_curves_new (
  shot_id         TEXT PRIMARY KEY REFERENCES brews(id) ON DELETE CASCADE,
  samples         TEXT NOT NULL,             -- JSON [[t_ds, w_dg], ...]
  n               INTEGER NOT NULL CHECK (n BETWEEN 2 AND 6000),
  samples_total   INTEGER NOT NULL CHECK (samples_total >= n),
  algo            INTEGER NOT NULL,          -- pull_domain::curve::ALGO of the values below
  first_drops_ds  INTEGER,
  mean_flow       REAL,                      -- g/s
  peak_flow       REAL,
  end_flow        REAL,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL,
  prebrew_dg      INTEGER,
  origin          TEXT NOT NULL DEFAULT 'owner' CHECK (origin IN ('owner', 'hub')),
  marks           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(marks) AND json_type(marks) = 'array')
) STRICT;
INSERT INTO shot_curves_new (shot_id, samples, n, samples_total, algo, first_drops_ds, mean_flow, peak_flow, end_flow, created_at, updated_at, prebrew_dg, origin)
  SELECT shot_id, samples, n, samples_total, algo, first_drops_ds, mean_flow, peak_flow, end_flow, created_at, updated_at, prebrew_dg, origin
  FROM shot_curves;
DROP TABLE shot_curves;
ALTER TABLE shot_curves_new RENAME TO shot_curves;

-- Prep tools serve espresso (puck prep), filter (papers, rinse, water) or both.
ALTER TABLE prep_tools ADD COLUMN mode TEXT NOT NULL DEFAULT 'espresso' CHECK (mode IN ('espresso', 'filter', 'both'));

COMMIT;
PRAGMA foreign_key_check;
PRAGMA foreign_keys = ON;
