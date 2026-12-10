-- A pick lasts until the next shot (9 Dec 2026): the hub already ignores a
-- pick older than the latest shot of a bag in use, so the server clears it
-- then (Store::expire_picks). This clears the ones already outlived.
-- pick_at stays: it still orders a late pick from a hub's queue.
UPDATE hubs SET pick_bean_id = NULL, pick_seen_at = NULL
WHERE pick_bean_id IS NOT NULL
  AND pick_at <= (SELECT MAX(COALESCE(s.started_at, s.created_at)) FROM brews s JOIN beans b ON b.id = s.bean_id
                  WHERE s.deleted_at IS NULL AND b.archived_at IS NULL);
