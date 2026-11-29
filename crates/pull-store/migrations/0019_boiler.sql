-- The Micra's coffee boiler at the pull (pull-hub 94544be: POST /hub/shots
-- boiler {current, target} °C, the last reading from at most 30 s before,
-- machine on; one value per shot, not a curve). NULL: unknown.
ALTER TABLE brews ADD COLUMN boiler_current_c REAL CHECK (boiler_current_c IS NULL OR boiler_current_c BETWEEN 0 AND 200);
ALTER TABLE brews ADD COLUMN boiler_target_c REAL CHECK (boiler_target_c IS NULL OR boiler_target_c BETWEEN 0 AND 200);
