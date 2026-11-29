-- Any short reason, not just request/crash (the hub sends "soak" after a
-- bench run): [a-z][a-z-]{0,23}, checked by the server. SQLite can't
-- change a CHECK in place, so the table is rebuilt; nothing references it.
CREATE TABLE hub_logs_new (
  id          TEXT PRIMARY KEY CHECK (length(id) = 15),
  hub_id      TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  reason      TEXT NOT NULL CHECK (length(reason) BETWEEN 1 AND 24),
  build       INTEGER,
  uptime_ms   INTEGER,
  size        INTEGER NOT NULL,
  text        TEXT NOT NULL,
  created_at  INTEGER NOT NULL,
  seen_at     INTEGER
) STRICT;
INSERT INTO hub_logs_new (id, hub_id, reason, build, uptime_ms, size, text, created_at, seen_at)
  SELECT id, hub_id, reason, build, uptime_ms, size, text, created_at, seen_at FROM hub_logs;
DROP TABLE hub_logs;
ALTER TABLE hub_logs_new RENAME TO hub_logs;
CREATE INDEX hub_logs_hub ON hub_logs (hub_id, created_at DESC);
