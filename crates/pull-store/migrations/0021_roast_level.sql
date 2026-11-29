-- Roast degree per bag (light, medium, dark); NULL: not set, no resting
-- window shown. pull_domain::roast has the windows and their sources.
ALTER TABLE beans ADD COLUMN roast_level TEXT CHECK (roast_level IS NULL OR roast_level IN ('light', 'medium', 'dark'));
