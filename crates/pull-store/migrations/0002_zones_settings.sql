-- A hub's time zone as picked (IANA name); `tz` stays the POSIX rule the hub reads.
ALTER TABLE hubs ADD COLUMN tz_name TEXT NOT NULL DEFAULT '';

-- App settings (single owner): key -> JSON value.
CREATE TABLE settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;
