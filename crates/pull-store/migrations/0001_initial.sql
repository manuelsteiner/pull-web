-- pull-web initial schema (docs/data-model.md). Times are Unix seconds,
-- durations tenths of a second (_ds), weights tenths of a gram (_dg).

CREATE TABLE devices (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  kind          TEXT NOT NULL CHECK (kind IN ('hub', 'phone', 'agent')),
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  token_hash    TEXT NOT NULL UNIQUE CHECK (length(token_hash) = 64),
  version       TEXT,
  created_at    INTEGER NOT NULL,
  last_seen_at  INTEGER,
  revoked_at    INTEGER
) STRICT;

CREATE TABLE roasters (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 80),
  url         TEXT,
  note        TEXT NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE beans (
  id           TEXT PRIMARY KEY CHECK (length(id) = 15),
  name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
  origin       TEXT NOT NULL DEFAULT '' CHECK (length(origin) <= 120),
  roaster_id   TEXT REFERENCES roasters(id) ON DELETE SET NULL,
  target_g     INTEGER NOT NULL CHECK (target_g BETWEEN 1 AND 255),
  dose_dg      INTEGER CHECK (dose_dg BETWEEN 10 AND 400),
  roast_date   TEXT,
  bag_g        INTEGER CHECK (bag_g BETWEEN 0 AND 5000),
  url          TEXT,
  note         TEXT NOT NULL DEFAULT '',
  archived_at  INTEGER,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX beans_coffee ON beans (name, roaster_id);

CREATE TABLE hubs (
  device_id     TEXT PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
  tz_offset_s   INTEGER NOT NULL DEFAULT 0 CHECK (tz_offset_s BETWEEN -50400 AND 50400),
  tz            TEXT NOT NULL DEFAULT '' CHECK (length(tz) <= 64),
  pick_bean_id  TEXT REFERENCES beans(id) ON DELETE SET NULL,
  pick_at       INTEGER,
  pick_by       TEXT REFERENCES devices(id) ON DELETE SET NULL,
  pick_seen_at  INTEGER
) STRICT;

CREATE TABLE images (
  id          TEXT PRIMARY KEY,
  bean_id     TEXT NOT NULL REFERENCES beans(id) ON DELETE CASCADE,
  role        TEXT NOT NULL CHECK (role IN ('photo', 'cutout')),
  position    INTEGER NOT NULL DEFAULT 0,
  sha256      TEXT NOT NULL CHECK (length(sha256) = 64),
  mime        TEXT NOT NULL CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
  width       INTEGER NOT NULL,
  height      INTEGER NOT NULL,
  bytes       INTEGER NOT NULL,
  transparent INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX images_one_cutout ON images (bean_id) WHERE role = 'cutout';
CREATE INDEX images_bean ON images (bean_id, role, position);

CREATE TABLE grinders (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
  note        TEXT NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE brews (
  id           TEXT PRIMARY KEY CHECK (length(id) = 15),
  method       TEXT NOT NULL DEFAULT 'espresso' CHECK (method IN ('espresso', 'aeropress', 'pourover', 'other')),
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
  dose_set_by_hand  INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX brews_bean_started ON brews (bean_id, started_at);
CREATE INDEX brews_started ON brews (started_at);
CREATE INDEX brews_match ON brews (duration_ds, started_at);

CREATE TABLE changes (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  entity      TEXT NOT NULL,
  entity_id   TEXT NOT NULL,
  op          TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  device_id   TEXT,
  at          INTEGER NOT NULL
) STRICT;

CREATE TABLE owner (
  id            INTEGER PRIMARY KEY CHECK (id = 1),
  username      TEXT NOT NULL,
  password_hash TEXT,
  created_at    INTEGER NOT NULL
) STRICT;

CREATE TABLE sessions (
  token_hash  TEXT PRIMARY KEY,
  method      TEXT NOT NULL CHECK (method IN ('password', 'passkey', 'oidc')),
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  user_agent  TEXT NOT NULL DEFAULT ''
) STRICT;
