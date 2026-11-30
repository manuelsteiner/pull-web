-- Undo for deletes from the web: a delete keeps what it removed here for a
-- while, and "Undo" puts it back. kind 'rows': payload is a JSON list of
-- {"t": table, "rows": [...]} in insert order; 'shot': the shot's id (shots
-- are soft-deleted already); 'rest_windows': the previous setting's JSON.
-- files: image sha256s whose files are removed only once the entry expires.
CREATE TABLE trash (
  id          TEXT PRIMARY KEY CHECK (length(id) = 15),
  kind        TEXT NOT NULL CHECK (kind IN ('rows', 'shot', 'rest_windows')),
  label       TEXT NOT NULL,
  entity      TEXT,
  entity_id   TEXT,
  payload     TEXT NOT NULL,
  files       TEXT NOT NULL DEFAULT '[]',
  created_at  INTEGER NOT NULL
) STRICT;
