-- A bag's time in the freezer (10 Dec 2026): frozen on `frozen_on`, thawed
-- on `thawed_on` (NULL: still in the freezer). Those days don't count
-- towards its resting window (pull_domain::roast::Freeze).
ALTER TABLE beans ADD COLUMN frozen_on TEXT CHECK (frozen_on IS NULL OR frozen_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]');
ALTER TABLE beans ADD COLUMN thawed_on TEXT CHECK (thawed_on IS NULL OR (thawed_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' AND frozen_on IS NOT NULL AND thawed_on >= frozen_on));
