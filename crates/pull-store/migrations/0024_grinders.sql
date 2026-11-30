-- Grinders in use: a shot's grind is "this text on this grinder"
-- (brews.grinder_id + brews.grind). One grinder may be the default for new
-- shots when no earlier shot has one; archived grinders stay on old shots.
ALTER TABLE grinders ADD COLUMN archived_at INTEGER;
ALTER TABLE grinders ADD COLUMN default_for_new INTEGER NOT NULL DEFAULT 0 CHECK (default_for_new IN (0, 1));
ALTER TABLE grinders ADD COLUMN updated_at INTEGER;
CREATE UNIQUE INDEX grinders_one_default ON grinders (default_for_new) WHERE default_for_new = 1;
CREATE INDEX brews_grinder ON brews (grinder_id);
