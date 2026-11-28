-- no-transaction
-- Builds are computed from the version now (pull-hub fe1b5cb): build =
-- (major·1000 + minor)·1000 + patch, up to 999,999,999 (3.3.2 → 3003002).
-- SQLite can't change a CHECK in place, so the table is rebuilt (the
-- documented 12-step way, foreign keys off while it happens).
PRAGMA foreign_keys = OFF;
BEGIN;
CREATE TABLE firmware_releases_new (
  id           TEXT PRIMARY KEY CHECK (length(id) = 15),
  product      TEXT NOT NULL CHECK (product IN ('hub', 'shotstopper')),
  version      TEXT NOT NULL,
  build        INTEGER NOT NULL CHECK (build BETWEEN 1 AND 999999999),
  file         TEXT NOT NULL,
  size         INTEGER NOT NULL,
  sha256       TEXT NOT NULL CHECK (length(sha256) = 64),
  manifest     TEXT NOT NULL,
  notes        TEXT,
  uploaded_at  INTEGER NOT NULL,
  UNIQUE (product, build),
  UNIQUE (product, file)
) STRICT;
INSERT INTO firmware_releases_new (id, product, version, build, file, size, sha256, manifest, notes, uploaded_at)
  SELECT id, product, version, build, file, size, sha256, manifest, notes, uploaded_at FROM firmware_releases;
DROP TABLE firmware_releases;
ALTER TABLE firmware_releases_new RENAME TO firmware_releases;
COMMIT;
PRAGMA foreign_keys = ON;
