-- Drawings for grinders and kettles too (see 0036).
ALTER TABLE grinders ADD COLUMN picture TEXT CHECK (picture IS NULL OR length(picture) BETWEEN 1 AND 40);
ALTER TABLE kettles ADD COLUMN picture TEXT CHECK (picture IS NULL OR length(picture) BETWEEN 1 AND 40);
