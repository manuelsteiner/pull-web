# Data model

Status: **implemented in part** (`crates/pull-store/migrations/*.sql` are the source of truth; OAuth, passkey, OIDC and settings tables are in 0002–0004, push and pairing come with their features). Answers of 26 Nov worked in. SQLite, one file, WAL mode, `foreign_keys = ON`,
`STRICT` tables.

## Where it comes from

Decided in the hub thread (22 Nov) and in today's PocketBase migrations:

- **Follow Beanconqueror where it overlaps**, so an import or export lines up
  later. Not its 40-plus fields per bean and per brew: only what PULL uses.
- **A bean record is a bag.** Roast date, bag size and "archived" are per bag.
  A rebuy is a new record (Beanconqueror's "Repeat"), with no link back;
  "same coffee" is name + roaster. No coffee entity above bags for now.
- **Roasters are their own entity**, name unique. The roaster is not part of
  the bean name (the name is the big line on the hub).
- **Dose and grind belong to the shot**, not the bean. The bean's `dose_g` is
  the default a shot starts from; each shot keeps its own copy. Grind is
  text ("2.5", "1 turn + 3"), carried over from the most recent recorded setting on the same grinder,
  regardless of the bag.
- **Rating**: whole drops 1–5 (decided 26 Nov, Q14; PocketBase allowed half steps), null = not rated; note on the shot.
- **Later: filter brews** (AeroPress, pour-over, a hand grinder) as rows of
  one table with a `method`, plus a **grinder**, because grind settings only
  compare within one grinder.
- **Field names**: Beanconqueror names where they overlap, the hub's units
  everywhere: Unix seconds, tenths of a second (`_ds`), tenths of a gram
  (`_dg`).

Mapping for the record:

| Beanconqueror | PocketBase today | pull-web |
|---|---|---|
| bean `name`, `roaster`, `note`, `url` | same | `beans.name`, `beans.roaster_id`, `note`, `url` |
| bean `aromatics` ("Flavour profile") | none | `beans.aromatics`, the same comma-separated text |
| bean `bean_information[0]` `country`, `region`, `farm`, `farmer`, `variety`, `processing`, `elevation` | none | the same columns on `beans` (one origin per bag; a blend lists its countries in one) |
| bean `bean_roasting_type`, `decaffeinated`, `rating`, `cost`, `cupping_points` | none | `beans.roasting_type`, `decaffeinated`, `rating` (1–5), `price_ct`, `cup_score_d` |
| bean `roastingDate` | `roast_date` (datetime) | `beans.roast_date` (civil date `YYYY-MM-DD`) |
| bean `weight` | `bag_g` | `beans.bag_g` |
| bean `finished` | `archived` | `beans.archived_at` (null = in use) |
| bean `openDate`, `frozenDate`, `frozenGroupId` | none | later, if you freeze beans |
| brew `grind_weight` | `shots.dose_g` (float g) | `brews.dose_dg` |
| brew `grind_size` | `shots.grind` | `brews.grind` |
| brew `brew_quantity` | `yield_dg` | `brews.yield_dg` |
| brew `brew_time` | `duration_ds` | `brews.duration_ds` |
| brew `rating`, `note` | same | `brews.rating` (1–5), `note` |
| brew `method_of_preparation`, `mill` | none | `brews.method`, `brews.grinder_id` |
| brew `brew_temperature` | none | later, `brew_temp_dc`, if the Micra link happens |
| brew `flow_profile` | none | not planned: the ShotStopper sends no weight samples |

## Proposed choices (each listed in open-questions.md)

1. **One `brews` table now**, with `method = 'espresso'` for every shot the
   hub knows. "Shot" stays the word in every API and screen; the table is
   named for what it will hold. Renaming later would be the only painful
   migration in this model, and adding the column now costs nothing. (Q7)
2. **One writer per shot, any device.** Whoever started the shot saves it
   (decided 26 Nov, `pull-app-notes.md` "Saving"). The shot's id stays the
   client id the saving device made, the POST stays idempotent per device,
   and `brews.device_id` points at whichever device saved it, hub or phone.
   No shared id, no aliases, no duplicate handling.
3. **Integers for measured values**: `dose_dg` instead of PocketBase's float
   `dose_g`, `rating` 1–5 as an integer. Nothing rounds.
4. **Nullable instead of 0-for-unknown**: `yield_dg` null when the scale did
   not report; the hub API still accepts `null` and the server stores null.
5. **Ids**: 15 characters `[a-z0-9]` for everything the hub sees (beans,
   shots, hubs), as PocketBase makes them. The hub's bag image cache only
   accepts such ids (`core::bag::cache_name`), and its queue holds shot ids.
   Imported records keep their ids.

## Schema

```sql
-- Devices: hubs and phones. Browsers use sessions instead.
CREATE TABLE devices (
  id            TEXT PRIMARY KEY CHECK (id GLOB '[a-z0-9]*' AND length(id) = 15),
  kind          TEXT NOT NULL CHECK (kind IN ('hub', 'phone', 'agent')),   -- agent: an MCP client (docs/mcp.md)
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
  token_hash    TEXT NOT NULL UNIQUE CHECK (length(token_hash) = 64),  -- sha256 hex, token shown once
  version       TEXT,            -- hub: X-Firmware-Version; phone: app version
  created_at    INTEGER NOT NULL,
  last_seen_at  INTEGER,
  revoked_at    INTEGER          -- set: token refused (401)
) STRICT;

-- Hub-only settings and the per-hub pick.
CREATE TABLE hubs (
  device_id     TEXT PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
  tz_offset_s   INTEGER NOT NULL DEFAULT 0 CHECK (tz_offset_s BETWEEN -50400 AND 50400),
  tz            TEXT NOT NULL DEFAULT '' CHECK (length(tz) <= 64),      -- POSIX TZ rule, validated with core::tz rules
  pick_bean_id  TEXT REFERENCES beans(id) ON DELETE SET NULL,          -- one shared pick per hub
  pick_at       INTEGER,                                                -- when it was made (server time); last change wins
  pick_by       TEXT REFERENCES devices(id) ON DELETE SET NULL,         -- the phone, or the hub itself (a swipe); null: the web
  pick_seen_at  INTEGER                                                 -- the hub fetched a /hub/state containing this pick
) STRICT;

CREATE TABLE roasters (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(name) BETWEEN 1 AND 80),
  url         TEXT,
  note        TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;

-- A bean is a bag.
CREATE TABLE beans (
  id           TEXT PRIMARY KEY CHECK (id GLOB '[a-z0-9]*' AND length(id) = 15),
  name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
  origin       TEXT NOT NULL DEFAULT '' CHECK (length(origin) <= 120),  -- the hub's second line
  roaster_id   TEXT REFERENCES roasters(id) ON DELETE SET NULL,
  target_g     INTEGER NOT NULL CHECK (target_g BETWEEN 1 AND 255),     -- grams out (FF11)
  dose_dg      INTEGER CHECK (dose_dg BETWEEN 10 AND 400),              -- grams in, default for new shots
  roast_date   TEXT CHECK (roast_date IS NULL OR roast_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  bag_g        INTEGER CHECK (bag_g BETWEEN 0 AND 5000),
  url          TEXT,
  note         TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
  archived_at  INTEGER,                                                 -- null: on the hub
  created_at   INTEGER NOT NULL,                                        -- the hub's added_at
  updated_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX beans_coffee ON beans (name, roaster_id);                  -- "same coffee" for bag history

-- Photos and the hub cutout. Files live on disk by sha256.
CREATE TABLE images (
  id          TEXT PRIMARY KEY,
  bean_id     TEXT NOT NULL REFERENCES beans(id) ON DELETE CASCADE,
  role        TEXT NOT NULL CHECK (role IN ('photo', 'cutout')),
  position    INTEGER NOT NULL DEFAULT 0,                               -- photos: 0 = cover
  sha256      TEXT NOT NULL CHECK (length(sha256) = 64),
  mime        TEXT NOT NULL CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
  width       INTEGER NOT NULL,
  height      INTEGER NOT NULL,
  bytes       INTEGER NOT NULL CHECK (bytes <= 10485760),
  transparent INTEGER NOT NULL DEFAULT 0,   -- has transparent pixels (a cutout without is shown as a rectangle)
  created_at  INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX images_one_cutout ON images (bean_id) WHERE role = 'cutout';
CREATE INDEX images_bean ON images (bean_id, role, position);

CREATE TABLE grinders (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE COLLATE NOCASE,                      -- made-up example: "Flat 64"
  note        TEXT NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL
) STRICT;

-- Shots (method 'espresso') and, later, filter brews.
CREATE TABLE brews (
  id           TEXT PRIMARY KEY CHECK (id GLOB '[a-z0-9]*' AND length(id) = 15),
  method       TEXT NOT NULL DEFAULT 'espresso'
               CHECK (method IN ('espresso', 'aeropress', 'pourover', 'other')),
  bean_id      TEXT REFERENCES beans(id) ON DELETE SET NULL,
  grinder_id   TEXT REFERENCES grinders(id) ON DELETE SET NULL,
  started_at   INTEGER,                    -- null: the hub's clock was not set
  duration_ds  INTEGER NOT NULL CHECK (duration_ds >= 0),
  yield_dg     INTEGER CHECK (yield_dg >= 0),       -- null: unknown
  target_g     INTEGER CHECK (target_g >= 0),
  source       TEXT CHECK (source IN ('paddle', 'hub', 'phone')),   -- who started it = who saved it; null: old hub firmware, see below
  ended        TEXT CHECK (ended IN ('auto', 'manual')),            -- null for filter brews
  dose_dg      INTEGER CHECK (dose_dg >= 0),        -- copied from the bean, then edited
  grind        TEXT NOT NULL DEFAULT '' CHECK (length(grind) <= 40),
  rating       INTEGER CHECK (rating BETWEEN 1 AND 5),              -- whole drops; null: not rated
  note         TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
  device_id    TEXT REFERENCES devices(id) ON DELETE RESTRICT,     -- the device that saved it; null: typed in on the web
  created_at   INTEGER NOT NULL,             -- server receive time (also used to match a shot without started_at)
  updated_at   INTEGER NOT NULL,
  deleted_at   INTEGER,                      -- soft delete, so phones can sync it away
  grind_set_by_hand INTEGER NOT NULL DEFAULT 0 CHECK (grind_set_by_hand IN (0, 1)),  -- Q13
  dose_set_by_hand  INTEGER NOT NULL DEFAULT 0 CHECK (dose_set_by_hand IN (0, 1)),
  CHECK (method <> 'espresso' OR device_id IS NULL OR ended IS NOT NULL)
) STRICT;
CREATE INDEX brews_bean_started ON brews (bean_id, started_at);
CREATE INDEX brews_started ON brews (started_at);
CREATE INDEX brews_match ON brews (duration_ds, started_at);        -- the phone's rating lookup

-- Change feed for the phone's offline cache and SSE resume.
CREATE TABLE changes (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  entity      TEXT NOT NULL CHECK (entity IN ('bean', 'roaster', 'image', 'brew', 'hub', 'grinder')),
  entity_id   TEXT NOT NULL,
  op          TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  device_id   TEXT,                        -- who made the change (null: web)
  at          INTEGER NOT NULL
) STRICT;
CREATE INDEX changes_entity ON changes (entity, entity_id);

-- Web sign-in (single owner): username + password, passkeys, OIDC (e.g. Pocket ID).
CREATE TABLE owner (
  id            INTEGER PRIMARY KEY CHECK (id = 1),   -- one row
  username      TEXT NOT NULL,
  password_hash TEXT,                                  -- argon2id; null: password sign-in off
  created_at    INTEGER NOT NULL
) STRICT;
CREATE TABLE passkeys (
  id          TEXT PRIMARY KEY,            -- credential id, base64url
  name        TEXT NOT NULL,               -- "Laptop", "Phone"
  credential  BLOB NOT NULL,               -- webauthn-rs Passkey, serialized
  created_at  INTEGER NOT NULL,
  last_used_at INTEGER
) STRICT;
CREATE TABLE oidc_identities (
  issuer      TEXT NOT NULL,               -- e.g. https://id.example.com (Pocket ID)
  subject     TEXT NOT NULL,               -- the provider's stable user id
  created_at  INTEGER NOT NULL,
  PRIMARY KEY (issuer, subject)
) STRICT;
CREATE TABLE sessions (
  token_hash  TEXT PRIMARY KEY,
  method      TEXT NOT NULL CHECK (method IN ('password', 'passkey', 'oidc')),
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  user_agent  TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE TABLE pairing_codes (
  code_hash   TEXT PRIMARY KEY,
  expires_at  INTEGER NOT NULL,
  used_at     INTEGER
) STRICT;

-- OAuth for MCP clients (docs/mcp.md): pull-web is the authorization server.
CREATE TABLE oauth_clients (
  client_id     TEXT PRIMARY KEY,          -- generated (DCR) or the client's metadata URL (CIMD)
  device_id     TEXT REFERENCES devices(id) ON DELETE CASCADE,  -- the agent device, once approved
  name          TEXT NOT NULL,             -- "Claude"
  redirect_uris TEXT NOT NULL,             -- JSON array
  created_at    INTEGER NOT NULL
) STRICT;
CREATE TABLE oauth_codes (
  code_hash       TEXT PRIMARY KEY,
  client_id       TEXT NOT NULL REFERENCES oauth_clients(client_id) ON DELETE CASCADE,
  code_challenge  TEXT NOT NULL,           -- PKCE S256
  redirect_uri    TEXT NOT NULL,
  resource        TEXT NOT NULL,           -- the /mcp URL (RFC 8707)
  expires_at      INTEGER NOT NULL         -- 60 s
) STRICT;
CREATE TABLE oauth_tokens (
  token_hash  TEXT PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
  client_id   TEXT NOT NULL REFERENCES oauth_clients(client_id) ON DELETE CASCADE,
  resource    TEXT NOT NULL,
  expires_at  INTEGER NOT NULL,
  revoked_at  INTEGER
) STRICT;

-- Push (later).
CREATE TABLE push_targets (
  id          TEXT PRIMARY KEY,
  device_id   TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN ('apns-device', 'apns-liveactivity-start', 'apns-liveactivity')),
  token       TEXT NOT NULL,
  brew_id     TEXT REFERENCES brews(id) ON DELETE CASCADE,  -- for an activity tied to one shot
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER
) STRICT;

-- Hub settings from the backend (planned; "last change wins").
CREATE TABLE hub_settings (
  hub_id      TEXT NOT NULL REFERENCES hubs(device_id) ON DELETE CASCADE,
  key         TEXT NOT NULL,               -- 'update_host', 'brightness', 'sleep_s', ...
  value       TEXT NOT NULL,               -- JSON
  changed_at  INTEGER NOT NULL,            -- server time
  PRIMARY KEY (hub_id, key)
) STRICT;
```

`hub_settings` is only there because the plan exists (settings in
`/hub/state`, a missing field means "keep", last change wins by server
time). It is an additive field in `/hub/state`, which today's firmware
ignores, so it can land before the hub reads it. The hub-side spec comes
first, in pull-hub's `docs/hub-api.md`.

### Machines (built 26 Nov; La Marzocco login 28 Nov)

```sql
CREATE TABLE machines (
  id            TEXT PRIMARY KEY CHECK (length(id) = 15),
  name          TEXT NOT NULL,             -- 'Micra'
  model         TEXT NOT NULL DEFAULT '',  -- 'Linea Micra'
  serial        TEXT NOT NULL DEFAULT '',
  ble_token     TEXT CHECK (ble_token IS NULL OR length(ble_token) = 64),
  token_set_at  INTEGER,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
) STRICT;
ALTER TABLE hubs ADD COLUMN machine_id TEXT REFERENCES machines(id) ON DELETE SET NULL;
-- 0027: the hub's last battery report (X-Battery, X-Power on /hub/state).
ALTER TABLE hubs ADD COLUMN battery_percent INTEGER;  -- 0..100
ALTER TABLE hubs ADD COLUMN power TEXT;               -- battery | charging | charged
ALTER TABLE hubs ADD COLUMN battery_at INTEGER;
-- 0028: a shot at or after pick_at clears pick_bean_id (pick_at stays); see api.md.
-- 0029: a bag's time in the freezer; those days don't count towards its resting window.
ALTER TABLE beans ADD COLUMN frozen_on TEXT;  -- YYYY-MM-DD
ALTER TABLE beans ADD COLUMN thawed_on TEXT;  -- YYYY-MM-DD >= frozen_on; null with frozen_on: still frozen
-- 0030: the flavour profile, Beanconqueror's `aromatics` (pull_domain::flavour).
ALTER TABLE beans ADD COLUMN aromatics TEXT NOT NULL DEFAULT '';  -- "Raspberry, Dark Chocolate": ≤ 12 notes, each ≤ 40 characters
-- 0031: details after Beanconqueror (pull_domain::bean). `origin` becomes the
-- bag's own short line; empty, the line shown is "country, processing".
ALTER TABLE beans ADD COLUMN country TEXT NOT NULL DEFAULT '';     -- and region, farm, farmer, variety, processing, elevation
ALTER TABLE beans ADD COLUMN roasting_type TEXT;                   -- espresso | filter | omni
ALTER TABLE beans ADD COLUMN decaffeinated INTEGER NOT NULL DEFAULT 0;
ALTER TABLE beans ADD COLUMN rating INTEGER;                       -- 1..5, the owner's rating of the bag
ALTER TABLE beans ADD COLUMN price_ct INTEGER;                     -- cents
ALTER TABLE beans ADD COLUMN cup_score_d INTEGER;                  -- tenths of a point
-- 0011: La Marzocco cloud, for pre-brewing (api.md → Pre-brewing)
ALTER TABLE machines ADD COLUMN lm_username TEXT;
ALTER TABLE machines ADD COLUMN lm_password TEXT;  -- write-only, redacted in Debug
ALTER TABLE machines ADD COLUMN lm_serial TEXT;    -- the serial La Marzocco answers for
ALTER TABLE machines ADD COLUMN lm_state TEXT;     -- last read CMPreBrewing, JSON
ALTER TABLE machines ADD COLUMN lm_error TEXT;     -- signin | policy | unreachable | offline
ALTER TABLE machines ADD COLUMN lm_read_at INTEGER;
CREATE TABLE lm_installation (id INTEGER PRIMARY KEY CHECK (id = 1),
  installation_id TEXT, private_key TEXT, registered_at INTEGER);  -- this server's P-256 key
```

The La Marzocco password is kept because signing in again needs it (the
same trade-off as pylamarzocco); access tokens stay in memory. Machine
settings other than pre-brewing (temperature, steam, standby) are still not
stored or changed here.

The BLE token is what every controller (hub, iOS app) needs to talk to the
La Marzocco Micra over Bluetooth, and the Micra doesn't hand it out
(pull-hub `docs/micra.md`, "Where things live"). The owner pastes it in
Settings → Machines; it comes from Apollo 2's `lmtoken` and only changes
when the machine is paired again. It is a secret: the web never shows it
back, lists and the event stream carry only `has_ble_token`, `Debug`
redacts it, and only the hub (`/hub/state` `machine`) and phone tokens
(`GET /api/v1/machines/{id}/ble-token`) can read it. Assistant tokens get
a 403. A hub with no `machine_id` gets the only machine if there is
exactly one.

Not stored here: the machine's own settings (coffee temperature, steam,
smart standby) live on the Micra and are read and written there, and the
hub's Wi-Fi, server URL and hub token stay on the hub.

### Weight curves (built 27 Nov)

```sql
CREATE TABLE shot_curves (
  shot_id         TEXT PRIMARY KEY REFERENCES brews(id) ON DELETE CASCADE,
  samples         TEXT NOT NULL,     -- JSON [[t_ds, w_dg], ...]
  n               INTEGER NOT NULL,  -- samples received
  samples_total   INTEGER NOT NULL,  -- samples the ShotStopper produced (n of total; the rest were lost over BLE)
  algo            INTEGER NOT NULL,  -- pull_domain::curve::ALGO of the derived values
  first_drops_ds  INTEGER, mean_flow REAL, peak_flow REAL, end_flow REAL,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;
```

Its own table, so shot lists, stats and sync stay light; the app reads it
from `GET /api/v1/shots/{id}/curve`. Derived on save (`pull_domain::curve`,
algorithm 3), flows in g/s. Only the samples up to the stop count
(`t ≤ duration_ds`, the ShotStopper's clock): the curve runs on for ~3 s
of drip after it (the ShotStopper sends until FF14), which diluted the mean
and turned the end flow into the drip's 0.1–0.2 g/s in algorithm 1. Same
rule as pull-hub's `curves.pb.js`. Without first drops all four are empty.

- **First drops**: the first sample at ≥ 1 g that stays ≥ 1 g for a second.
  With pre-brewing (`brews.pre_brew_in_ds`/`_out_ds`, algorithm 3): the
  first sample at or after `in + out` that is ≥ 1 g over the weight then
  and stays so for a second. What came through during pre-brewing (the
  weight at `in + out`) is kept as `shot_curves.prebrew_dg` when it reached
  1 g and shown as "x g during pre-brew"; it doesn't count as first drops.
  First drops only compare between shots with the same pre-brew setting
  (grouping by it: later).
- **Mean flow**: from first drops to the stop.
- **Peak flow**: the highest flow between first drops and the stop, as a
  least-squares slope over ±1 s (10 Hz scale noise makes anything shorter
  jumpy).
- **Flow at the end**: the slope over the last 2 s before the stop.

The shot page marks the stop on both charts; the drip after it is still
drawn. With pre-brewing, faint bands behind the curve mark the pump-on
phase (0..in) and the pause (in..in+out).

When the algorithm changes, `ALGO` goes up and the server derives every
older curve again at startup from the stored samples. Curves come for every
shot the hub records, paddle-stopped ones included. No live relay: the
phone may subscribe to the ShotStopper itself.

### Filter brews (built 15 Dec, migration 0033)

`brews.method` also allows `pourover`, `aeropress`, `immersion`, `hybrid`,
`moka`, `siphon`, `turkish`, `coldbrew` and `other` (espresso is Pull mode,
the rest Brew mode). New columns on `brews`: `brewer_id` (→ `brewers`, set
null on delete), `water_dg`, `water_temp_c`, `recipe_id` (→ `recipes`, set
null) and `recipe` (the text as brewed). A filter brew leaves the shot
columns (`target_g`, `ended`, pre-brew, boiler) empty and uses `yield_dg`
for the beverage when it was weighed.

```sql
CREATE TABLE brewers (id, name UNIQUE NOCASE, method, note, archived_at, created_at, updated_at) STRICT;
CREATE TABLE recipes (id, name UNIQUE NOCASE, method, dose_dg, water_dg, water_temp_c,
                      text, source_url, archived_at, created_at, updated_at) STRICT;
ALTER TABLE prep_tools ADD COLUMN mode TEXT NOT NULL DEFAULT 'espresso';  -- espresso | filter | both
```

`shot_curves` holds filter curves too (up to 6000 samples, 60 minutes) and
gains `marks`, JSON `[[t_ds, kind]]` for taps during a brew. For a filter
brew `mean_flow` and `peak_flow` are the pour rates and `first_drops_ds` is
empty; the espresso re-derivation at startup skips filter curves.

Every espresso rule filters on `method = 'espresso'`: the bean's shot
count, last pull, last grind and last shot time; a new shot's grinder,
grind and prep; pick expiry; machine care counts; curve stats; hub run
matching. The bag's grams used count every method. Brewers and recipes go
to the trash like grinders.

### Firmware releases (built 27 Nov)

```sql
firmware_releases (
  id, product ('hub' | 'shotstopper'), version, build (1..65535),
  file, size, sha256,
  manifest     TEXT,     -- the uploaded manifest.json, byte for byte (the signature covers its values)
  notes, uploaded_at,
  UNIQUE (product, build), UNIQUE (product, file)
)
firmware_folders (                -- 0010; replaced firmware_channels
  channel ('hub' | 'shotstopper' | 'hub/<name>') PRIMARY KEY,
  product,
  release_id → firmware_releases (RESTRICT), NULL = empty,
  set_at, manifest_fetched_at, image_fetched_at, created_at
)
```

The image is stored in the data directory at `files/firmware/<sha256>`.
The stable folders get a row on first use; named channels when created
(`hub/dev` exists from the start).

## Rules (all in `pull-domain`)

- **Dose default**: a new shot (or a bean correction) copies the bean's
  `dose_dg`.
- **Grind default**: the `grind` of the latest shot with this bag (by
  `started_at`, then `created_at`) that has one; else the latest of an
  earlier bag with the same name and roaster; else empty. Same as today's
  `applyBeanDefaults`, including "a bean correction takes the new bean's
  defaults". Open detail: today a correction overwrites a grind you typed;
  decided (Q13): a correction from the hub (its done-screen swipe) still
  takes the new bean's defaults; one from the phone, web or MCP leaves a
  grind or dose typed by hand alone. `brews` needs `grind_set_by_hand` and
  `dose_set_by_hand` flags (INTEGER 0/1) for that.
- **Last pulled**: `max(coalesce(started_at, created_at))` over non-deleted
  espresso brews per bean, across all hubs.
- **Unknown bean on upload**: stored without bean, reported as
  `bean_missing: true` (unchanged).
- **State version**: first 16 hex of SHA-256 over the canonical state JSON
  without `server_time` (unchanged semantics).
- **Derived for the UI**: days off roast (`today − roast_date` in the hub's
  time zone; the resting window leaves out days in the freezer,
  `pull_domain::roast::rest_age`), shots so far, "about N shots left" =
  `(bag_g − Σ dose) / dose`, ratio = `yield / dose`.

## Who saves a shot

Decided 26 Nov (`pull-app/pull-app-notes.md`, "Saving", commit 5ee0605). It
replaces the earlier shared-shot-id proposal.

- **Whoever started the shot saves it.** Phone start: the phone uploads.
  Hub start or paddle: the hub uploads (it wakes on the reed switch, so it
  sees every paddle shot). The other device only shows the run. Exactly one
  writer per shot: no shared shot id, no run counter in the ShotStopper, no
  duplicate handling on the server.
- The id is the saving device's client id (`core::queue::ShotId`, 15
  characters). `POST` is idempotent per device as today: the same id from the
  same device is `200 {"created": false}`, from another device `409`.
- **`source`** (`paddle`, `hub`, `phone`) is who started it, which is also
  who saved it. **`ended`** (`auto`, `manual`) is how it ended. Who pressed
  stop is not stored; `stopped_by` goes.

### The device reference

`shots.hub` is a required relation to `hubs` today. Two ways to give the
phone a place:

1. A phone gets its own row in `hubs` (a fake hub).
2. The field becomes a reference to any device.

**Proposal: 2**, as in the schema above: `brews.device_id` references
`devices`, which already holds hubs and phones (`kind`), with hub-only
columns in `hubs`. A phone isn't a hub: it has no time zone rule, no pick
and no `/hub/state`, so a fake hub row would carry empty columns and could
call the hub API. `device_id` is nullable only for shots typed in on the web
(a paddle shot lost while the hub was unplugged, later filter brews); every
upload sets it from the token.

Consistency checks in `pull-service` (not SQL, because they depend on the
token's kind): a hub token may save `source` `paddle` or `hub`, a phone
token only `phone`.

### `ended`

Decided 26 Nov (Q5): two values, derived from the hub's existing logic
(`core/src/hub.rs`, where the `ShotRecord` is built, ~line 1000).

| `ended` | Today's `StoppedBy` | Means |
|---|---|---|
| `auto` | `Stopper` | The ShotStopper ended the run: a paddle shot that latched or that the ShotStopper stopped, not manual; a remote shot the hub didn't stop by hand |
| `manual` | `Paddle`, `Hub` | A person ended it: the paddle went back without brew by weight, a manual next shot, or "Hold to stop" |

`auto`, not `target`: over BLE the ShotStopper doesn't say *why* a run
ended. A weight stop, a lost scale and the 50 s limit look the same
(FORK.md), so "target" would claim something unknown. The yield next to the
target shows whether it got there. No `limit` value; if it is ever wanted, a
reason byte in FF18 would be the fork change.

(The "status 4 vs 3" idea doesn't separate them: every shot ends with status
3 and then 4, manual ones too.)

### Moving the hub API from `stopped_by` to `source` + `ended`

The hub must keep working through the change, and the firmware update can
come later. Three steps:

**Step 1, server only (pull-web from day one).** `POST /hub/shots` accepts
either form:

- New: `"source": "paddle" | "hub"` and `"ended": "auto" | "manual"`.
- Old: `"stopped_by": "stopper" | "paddle" | "hub"`, mapped:

  | `stopped_by` | `ended` | `source` |
  |---|---|---|
  | `stopper` | `auto` | unknown: a paddle shot that latched and a hub-started shot that stopped at the weight both send `stopper`. Stored as null and shown as "Hub or paddle". |
  | `paddle` | `manual` | `paddle` (the hub ignores the paddle during its own runs, so a paddle end means a paddle start) |
  | `hub` | `manual` | `hub` ("Hold to stop" only exists on a hub-started shot) |

- Both present: the new fields win; `stopped_by` must still be a valid
  value. Neither present, or invalid values: `400` (as today's missing
  `stopped_by`). `source: "phone"` with a hub token: `400`.
- Responses and statuses don't change, so `core::api::outcome` maps them as
  before. Today's firmware and today's tests (which send `stopped_by`)
  pass unchanged.

**Step 2, hub firmware, whenever it suits** (a pull-hub change, not done
here): `ShotRecord` gets `source` and `ended` instead of `stopped_by`, and
`api::request` sends the new fields. The offline queue is a versioned binary
blob (`queue.rs`), so a queue written by the old firmware needs its decoder to
map old records the same way as the table above, or to send them with
`stopped_by` as they are; the server takes both. Sending both fields for one
release is harmless.

**Step 3, docs.** `pull-hub/docs/hub-api.md` lists `source` + `ended`, with
`stopped_by` marked "accepted for older firmware". The server keeps
accepting it; it costs nothing, and a hub that comes back from a drawer with
old firmware and queued shots still syncs.

An import from PocketBase (only if it is written, see architecture.md)
maps `stopped_by` with the same table.

### A phone rating on a hub-saved shot

The phone watched the shot over BLE, the hub saved it. To attach a rating
the phone finds the hub's record:

- **Same `duration_ds`** (both read the same FF13 tenths) **and a start
  within a few seconds** (decided: 5 s, identical `duration_ds`; both clocks are set by NTP or
  the server's time). Two shots on one machine can't overlap, so this is unique
  in practice.
- **No `started_at`** (rare: the hub uses `server_time` as its clock until
  SNTP runs, so it practically always has one): match on
  `duration_ds` and the server's `created_at` within a window after the
  shot's end (the hub uploads right after the shot when online; when it is
  offline, the window can't work and the phone keeps waiting).
- **Until it appears**, the phone keeps the rating locally ("Rated; saves
  when the hub's shot arrives") and listens for `shot.created`. It gives up
  after a while (proposal: 7 days) and says so in Info.
- The API side is in [api.md](api.md#finding-a-hub-saved-shot): a match
  query and the `shot.created` event carrying `duration_ds`, `started_at`
  and `source`, so the phone usually matches from the event alone.
- Conflicts can't arise: the hub only ever PATCHes `bean_id` and
  `yield_dg`; the phone only adds rating, grind, dose and note.

Left open in the app notes: a paddle shot while the hub is unplugged is lost
(nobody saves it). The web UI can offer "Add a shot by hand" for that
(`device_id` null).

## Sample data (made up)

| Roaster | Bean (bag) | Origin line | Target | Dose | Roasted | Bag |
|---|---|---|---|---|---|---|
| Example Roasters | Hartume | Ethiopia, natural | 40 g | 18.0 g | 2026-11-10 | 250 g |
| Example Roasters | Kigeyo | Rwanda, washed | 38 g | 18.5 g | 2026-11-12 | 250 g |
| Little Drum | Santa Bárbara | Colombia, washed | 34 g | 17.0 g | 2026-11-03 | 500 g |

A shot: `{"id": "k3v9q2m7x1a8b4c", "method": "espresso", "bean_id": …,
"started_at": 1795150000, "duration_ds": 286, "yield_dg": 362, "target_g": 36,
"source": "hub", "ended": "auto", "dose_dg": 180, "grind": "2.5", "rating": 4,
"note": "sweeter than yesterday"}`.
