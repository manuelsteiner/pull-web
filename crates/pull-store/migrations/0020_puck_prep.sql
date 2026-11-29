-- Puck prep: the owner's own tools (a distributor with its setting, WDT,
-- tamp, a puck screen…), one list for the machine. A shot carries its steps
-- in order, each a tool and the setting it was used with:
-- [{"tool": "<id>", "setting": "4"}, …]. The hub knows nothing of prep, so
-- a new shot copies the steps of the last shot of its bag, else of the last
-- shot (like grind); prep_set_by_hand keeps a typed routine on a bean change.
CREATE TABLE prep_tools (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 40),
  setting     TEXT NOT NULL DEFAULT '' CHECK (length(setting) <= 40),
  note        TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 200),
  archived_at INTEGER,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;

ALTER TABLE brews ADD COLUMN prep TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(prep) AND json_type(prep) = 'array');
ALTER TABLE brews ADD COLUMN prep_set_by_hand INTEGER NOT NULL DEFAULT 0;
