-- Kettles (21 Dec): the water side of a filter brew, as the machine is for
-- a shot. A plain kettle is a name; a smart one has a kind and an address
-- pull-web talks to (today the Fellow Stagg EKG Pro over its Wi-Fi command
-- page). One may be the default for new brews; every filter brew says which
-- kettle heated its water.
CREATE TABLE kettles (
  id              TEXT PRIMARY KEY,
  name            TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 60),
  kind            TEXT CHECK (kind IS NULL OR kind IN ('stagg_ekg_pro')),
  address         TEXT NOT NULL DEFAULT '' CHECK (length(address) <= 200),
  note            TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 200),
  default_for_new INTEGER NOT NULL DEFAULT 0 CHECK (default_for_new IN (0, 1)),
  archived_at     INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX kettles_one_default ON kettles (default_for_new) WHERE default_for_new = 1;

ALTER TABLE brews ADD COLUMN kettle_id TEXT REFERENCES kettles(id) ON DELETE SET NULL;
CREATE INDEX brews_by_kettle ON brews (kettle_id) WHERE kettle_id IS NOT NULL;
