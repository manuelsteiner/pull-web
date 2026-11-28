-- Everything La Marzocco reports for the machine besides pre-brewing (the
-- dashboard's widgets, settings, schedule, counters; secrets removed), as
-- last read, for the machine page. The machine stays the source of truth:
-- this is only what was read, and when.
ALTER TABLE machines ADD COLUMN lm_overview TEXT;
