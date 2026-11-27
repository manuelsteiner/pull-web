-- Signed firmware releases (hub, ShotStopper), served to the devices as
-- their update host. The manifest is kept exactly as uploaded: the devices
-- check its signature over the values as written. The image lives in the
-- data directory under firmware/<sha256>.
CREATE TABLE firmware_releases (
  id           TEXT PRIMARY KEY CHECK (length(id) = 15),
  product      TEXT NOT NULL CHECK (product IN ('hub', 'shotstopper')),
  version      TEXT NOT NULL,
  build        INTEGER NOT NULL CHECK (build BETWEEN 1 AND 65535),
  file         TEXT NOT NULL,
  size         INTEGER NOT NULL,
  sha256       TEXT NOT NULL CHECK (length(sha256) = 64),
  manifest     TEXT NOT NULL,
  notes        TEXT,
  uploaded_at  INTEGER NOT NULL,
  UNIQUE (product, build),
  UNIQUE (product, file)
) STRICT;

-- What each folder serves: hub, hub/dev, shotstopper. No row: nothing
-- (the manifest is a 404 and devices find no update).
CREATE TABLE firmware_channels (
  channel              TEXT PRIMARY KEY CHECK (channel IN ('hub', 'hub/dev', 'shotstopper')),
  release_id           TEXT NOT NULL REFERENCES firmware_releases(id) ON DELETE RESTRICT,
  set_at               INTEGER NOT NULL,
  manifest_fetched_at  INTEGER,
  image_fetched_at     INTEGER
) STRICT;
