-- The machine's pre-brewing a shot was pulled with (pull-hub POST
-- /hub/shots pre_brew {in, out} seconds, as the server last read it from
-- La Marzocco): pump on, then a pause, both inside duration_ds. NULL: off
-- or unknown.
ALTER TABLE brews ADD COLUMN pre_brew_in_ds INTEGER CHECK (pre_brew_in_ds IS NULL OR pre_brew_in_ds BETWEEN 0 AND 600);
ALTER TABLE brews ADD COLUMN pre_brew_out_ds INTEGER CHECK (pre_brew_out_ds IS NULL OR pre_brew_out_ds BETWEEN 0 AND 600);

-- The weight that came through during pre-brewing (at in + out), kept when
-- it reached 1 g (algorithm 3).
ALTER TABLE shot_curves ADD COLUMN prebrew_dg INTEGER;
