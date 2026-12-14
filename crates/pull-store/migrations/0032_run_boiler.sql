-- The coffee boiler a hub read at a run it didn't start (`POST /hub/runs`,
-- same shape as on `/hub/shots`), °C. Copied onto the app's shot when the
-- run attaches and the shot has no boiler of its own.
ALTER TABLE hub_runs ADD COLUMN boiler_current_c REAL;
ALTER TABLE hub_runs ADD COLUMN boiler_target_c REAL;
