-- The drawing a brewer, machine or prep tool shows (pull_domain::pictures).
-- NULL: automatic, the one its name says.
ALTER TABLE brewers ADD COLUMN picture TEXT CHECK (picture IS NULL OR length(picture) BETWEEN 1 AND 40);
ALTER TABLE machines ADD COLUMN picture TEXT CHECK (picture IS NULL OR length(picture) BETWEEN 1 AND 40);
ALTER TABLE prep_tools ADD COLUMN picture TEXT CHECK (picture IS NULL OR length(picture) BETWEEN 1 AND 40);
