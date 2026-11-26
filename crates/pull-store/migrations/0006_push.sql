-- Web Push subscriptions (a browser or a Home Screen web app per row).
CREATE TABLE push_subscriptions (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  endpoint      TEXT NOT NULL UNIQUE,
  p256dh        TEXT NOT NULL,
  auth          TEXT NOT NULL,
  name          TEXT NOT NULL DEFAULT '',
  created_at    INTEGER NOT NULL,
  last_sent_at  INTEGER,
  failures      INTEGER NOT NULL DEFAULT 0
) STRICT;
