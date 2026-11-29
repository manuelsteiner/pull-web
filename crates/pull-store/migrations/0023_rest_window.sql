-- A bag's own espresso resting window (days after roasting, inclusive);
-- both NULL: its roast level's window from Settings (the `rest_windows`
-- setting).
ALTER TABLE beans ADD COLUMN rest_from INTEGER CHECK (rest_from IS NULL OR rest_from BETWEEN 0 AND 365);
ALTER TABLE beans ADD COLUMN rest_to INTEGER CHECK (rest_to IS NULL OR (rest_to BETWEEN 0 AND 365 AND rest_from IS NOT NULL AND rest_to >= rest_from));
