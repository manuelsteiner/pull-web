-- A bag's details, named after Beanconqueror's (pull_domain::bean): origin
-- details (`bean_information`), what it was roasted for
-- (`bean_roasting_type`), `decaffeinated`, the owner's rating of the bag,
-- the price paid (`cost`, in cents) and the roaster's cup score
-- (`cupping_points`, in tenths).
ALTER TABLE beans ADD COLUMN country TEXT NOT NULL DEFAULT '' CHECK (length(country) <= 80);
ALTER TABLE beans ADD COLUMN region TEXT NOT NULL DEFAULT '' CHECK (length(region) <= 80);
ALTER TABLE beans ADD COLUMN farm TEXT NOT NULL DEFAULT '' CHECK (length(farm) <= 80);
ALTER TABLE beans ADD COLUMN farmer TEXT NOT NULL DEFAULT '' CHECK (length(farmer) <= 120);
ALTER TABLE beans ADD COLUMN variety TEXT NOT NULL DEFAULT '' CHECK (length(variety) <= 80);
ALTER TABLE beans ADD COLUMN processing TEXT NOT NULL DEFAULT '' CHECK (length(processing) <= 80);
ALTER TABLE beans ADD COLUMN elevation TEXT NOT NULL DEFAULT '' CHECK (length(elevation) <= 40);
ALTER TABLE beans ADD COLUMN roasting_type TEXT CHECK (roasting_type IS NULL OR roasting_type IN ('espresso', 'filter', 'omni'));
ALTER TABLE beans ADD COLUMN decaffeinated INTEGER NOT NULL DEFAULT 0 CHECK (decaffeinated IN (0, 1));
ALTER TABLE beans ADD COLUMN rating INTEGER CHECK (rating IS NULL OR rating BETWEEN 1 AND 5);
ALTER TABLE beans ADD COLUMN price_ct INTEGER CHECK (price_ct IS NULL OR price_ct BETWEEN 0 AND 1000000);
ALTER TABLE beans ADD COLUMN cup_score_d INTEGER CHECK (cup_score_d IS NULL OR cup_score_d BETWEEN 0 AND 1000);

-- `origin` becomes the bag's own short line, used instead of "country,
-- process" when set. Move today's "Country, process" lines into the two
-- fields; the line shown stays the same.
UPDATE beans SET
    country = trim(substr(origin, 1, instr(origin, ',') - 1)),
    processing = trim(substr(origin, instr(origin, ',') + 1)),
    origin = ''
  WHERE instr(origin, ',') > 1 AND instr(substr(origin, instr(origin, ',') + 1), ',') = 0
    AND length(trim(substr(origin, 1, instr(origin, ',') - 1))) BETWEEN 1 AND 80
    AND length(trim(substr(origin, instr(origin, ',') + 1))) BETWEEN 1 AND 80;
UPDATE beans SET country = trim(origin), origin = ''
  WHERE trim(origin) != '' AND instr(origin, ',') = 0 AND length(trim(origin)) <= 80;

-- Every bag gained fields: let the phone's change feed refetch them.
INSERT INTO changes (entity, entity_id, op, device_id, at) SELECT 'bean', id, 'upsert', NULL, unixepoch() FROM beans;
