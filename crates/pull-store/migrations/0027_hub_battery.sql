-- Hub battery (9 Dec 2026). The hub sends X-Battery (percent) and X-Power
-- (battery, charging, charged) when it fetches /hub/state; the last report
-- is kept with its time. Older firmware sends neither, so all stay NULL.
ALTER TABLE hubs ADD COLUMN battery_percent INTEGER CHECK (battery_percent IS NULL OR battery_percent BETWEEN 0 AND 100);
ALTER TABLE hubs ADD COLUMN power TEXT CHECK (power IS NULL OR power IN ('battery', 'charging', 'charged'));
ALTER TABLE hubs ADD COLUMN battery_at INTEGER;
