-- Log text a hub uploads (POST /hub/logs): on request ("Get logs" on the
-- hub's page sets hubs.logs_wanted; /hub/state carries it) or on its own
-- after a crash restart. The last 20 per hub, at most 14 days.
CREATE TABLE hub_logs (
  id          TEXT PRIMARY KEY CHECK (length(id) = 15),
  hub_id      TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  reason      TEXT NOT NULL CHECK (reason IN ('request', 'crash')),
  build       INTEGER,
  uptime_ms   INTEGER,
  size        INTEGER NOT NULL,
  text        TEXT NOT NULL,
  created_at  INTEGER NOT NULL,
  seen_at     INTEGER
) STRICT;
CREATE INDEX hub_logs_hub ON hub_logs (hub_id, created_at DESC);

ALTER TABLE hubs ADD COLUMN logs_wanted INTEGER;
