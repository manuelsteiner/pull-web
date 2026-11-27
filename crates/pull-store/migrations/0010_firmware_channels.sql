-- Named channels: besides the stable folders (hub, shotstopper), any
-- number of hub/<name> folders a board can be pointed at. A channel can
-- exist empty (release_id NULL: its manifest is a 404).
CREATE TABLE firmware_folders (
  channel              TEXT PRIMARY KEY CHECK (channel IN ('hub', 'shotstopper') OR channel GLOB 'hub/[a-z0-9]*'),
  product              TEXT NOT NULL CHECK (product IN ('hub', 'shotstopper')),
  release_id           TEXT REFERENCES firmware_releases(id) ON DELETE RESTRICT,
  set_at               INTEGER,
  manifest_fetched_at  INTEGER,
  image_fetched_at     INTEGER,
  created_at           INTEGER NOT NULL
) STRICT;

INSERT INTO firmware_folders (channel, product, release_id, set_at, manifest_fetched_at, image_fetched_at, created_at)
  SELECT channel, CASE WHEN channel = 'shotstopper' THEN 'shotstopper' ELSE 'hub' END, release_id, set_at, manifest_fetched_at, image_fetched_at, set_at
  FROM firmware_channels;
-- hub/dev existed before channels had names.
INSERT OR IGNORE INTO firmware_folders (channel, product, created_at) VALUES ('hub/dev', 'hub', unixepoch());

DROP TABLE firmware_channels;
