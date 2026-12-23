# API

Status: **proposal**, with the answers of 26 Nov worked in. Two APIs on one server:

- **`/hub/*`**: frozen except for two additive changes, both used by the
  next hub release after pull-web is live: `source` + `ended` accepted next
  to `stopped_by`, and a new `PUT /hub/pick` for the shared pick. The contract is `pull-hub/docs/hub-api.md`;
  this file records how pull-web implements it.
- **`/api/v1/*`**: new, for the phone and the browser. Ours to change, with
  a version in the path.

Conventions shared by both: JSON, Unix seconds, tenths of a second
(`_ds`), tenths of a gram (`_dg`), whole grams for targets (`target_g`),
ids 15 characters `[a-z0-9]`.

## Hub API (unchanged)

| Route | pull-web notes |
|---|---|
| `GET /hub/state` | Same body. `X-Firmware-Version` stored on `devices.version`, `last_seen_at` set. **Added 9 Dec:** `X-Battery` (`0`–`100`) and `X-Power` (`battery`, `charging` or `charged`), sent by firmware 0.1.62 on, are stored as the hub's last battery report (`hubs.battery_percent`, `power`, `battery_at`). A request with neither keeps the last report; one with either replaces both. Values that don't parse count as absent, and the request never fails because of them. `beans` = not archived, ordered by `created_at` (as today). `image` = `/hub/beans/{id}/image?v=<sha256 prefix>` or `null`. New fields may be added later (e.g. `settings`); today's firmware ignores unknown fields (`core::api::HubState` has no `deny_unknown_fields`, and its test already feeds it an extra `firmware` field). **Added 26 Nov:** `machine` = `{id, name, model, serial, ble_token}` or `null`: the machine this hub controls (its own pick, else the only one) with the Micra BLE token (64 characters, or `null` while unset). The hub keeps a copy (NVS) and never sends it back; a new token changes `version`. **Added 28 Nov:** `machine.pre_extraction`, see below. **Added 29 Nov:** each bean has `roast_date` (`YYYY-MM-DD` or null), `roast_level` (`light`, `medium`, `dark` or null) and `rest_days` (`[from, to]` days after roasting, inclusive: the bag's own window, else its degree's from Settings; null with neither). The hub counts days off roast in its own zone: before `from` "Resting, ready in N days", up to `to` "In its window", after it "Past its best". These change only when the bag is edited, not daily. **Added 10 Dec:** a bag in the freezer right now is left out of `beans`, and a thawed one's `rest_days` are moved on by the days it spent there (see `freeze` under Beans), so a hub counting from `roast_date` lands on the same state as the web. Today's firmware ignores the rest fields. Also `last_shot_ds`: the duration (0.1 s, as in `POST /hub/shots`) of the bag's latest shot from any source (hub, phone, typed in), deleted ones skipped; null without one. The done screen compares against it. **Added 29 Nov:** `machine.care`, when a backflush is due: `{"backflush": {"due", "unit", "since", "left", "every", "last_at"}, "detergent": {…}}`. `unit` is `shots` or `days` (one per machine); `since` is the shots or local days since the last one, `left` what remains (0 when due), `every` the interval, `last_at` the last one (unix s, null if none was logged: counted from when tracking began). Backflush counts from the last backflush or detergent backflush, detergent from the last detergent backflush; a flush resets neither. A kind without an interval is left out. Shots change it, so `version` changes after each shot. |
| `GET /hub/beans/{id}/image` | The cutout fitted into 132 × 112, never upscaled, always PNG; `404` without one. `Cache-Control: public, max-age=31536000, immutable` (the `v` changes on upload). |
| `POST /hub/shots` | Same statuses: `201 {"id", "created": true, "bean_missing"}`, `200 {"id", "created": false}` for this hub's id again, `400`, `409` for an id another device used, `401`. Dose and grind defaults filled in by the server. **One additive change:** besides `stopped_by` it accepts `source` (`paddle`, `hub`) + `ended` (`auto`, `manual`); old firmware keeps sending `stopped_by` and is mapped (see [data-model.md](data-model.md#moving-the-hub-api-from-stopped_by-to-source--ended)). **Added 28 Nov:** optional `pre_brew` `{"in": 1.5, "out": 3.0}` (seconds: pump on, then the pause, as the server last read the machine's pre-brewing; left out when off). Stored on the shot (`pre_brew` in the phone API, `pre_brew_s` in MCP). Each part 0–60 s; a malformed one is logged and dropped, never a 400 (the queue would lose the shot). `duration_ds` is unchanged (pre-brewing included). **Added 29 Nov:** optional `boiler` `{"current": 92.5, "target": 93.0}` (°C, the Micra's coffee boiler at the pull: its last reading from at most 30 s before, machine on; either part may be null), stored on the shot (`boiler` in the phone API, `boiler_c` in MCP, "Boiler 92.5 °C (target 93.0)" on the shot page); a malformed one is logged and dropped, never a 400. Unknown fields in the body are ignored (never a 400). |
| `POST /hub/runs` | **Added 30 Nov (watch and iPad).** A run the hub saw but didn't start (an app started it and saves the record): `{"run_id": "<1–40 chars, unique per hub, e.g. r-<build>-<boot>-<seq>>", "started_at": unix\|null, "duration_ds": n, "yield_dg": n\|null, "ended": "auto"\|"manual"\|null, "samples": [[t_ds, w_dg], …], "samples_total": n}`, samples as in `PATCH /hub/shots`. **Added 14 Dec:** optional `boiler` `{"current", "target"}`, the same shape and lenient parsing as on `POST /hub/shots` (a malformed one is logged and dropped, never a 400); when the run attaches to an app's shot that has no boiler, the shot gets the run's. `201 {"id", "attached_to": shot id\|null, "samples_ignored": false}`; the same `run_id` again: `200` with the stored run. A curve that doesn't parse (or none): `200 {"id": null, "attached_to": null, "samples_ignored": true}`, nothing kept, never a 400. `400` only for a missing `run_id` or `duration_ds`; `429` above 120 runs an hour. Other `ended` values are dropped (logged). See [Curves from a hub that only watched](#curves-from-a-hub-that-only-watched). |
| `POST /hub/care` | **Added 29 Nov.** A cleaning run the hub finished, on its machine: `{"id": "<15 chars [a-z0-9]>", "kind": "flush" \| "backflush" \| "detergent", "at": unix\|null, "cycles": n\|null, "duration_s": n\|null}`. `backflush` is with water, `detergent` a detergent backflush. Idempotent per id like shots: `201 {"id", "created": true}`, `200 {"id", "created": false}` for this hub's id again, `409` for an id another device used or a hub without a machine, `400` for a malformed body (logged with its reason). `at` null or before 2020: the server's time; at most ten minutes ahead. |
| `PATCH /hub/shots/{id}` | `bean_id` and/or `yield_dg`; `200 {"id", "bean_missing"}`, `400`, `404` when the id is not one this hub saved (`device_id`). **Weight curve (27 Nov):** `samples: [[t_ds, w_dg], …]` (ShotStopper shot clock in 0.1 s, weight in 0.1 g signed, pre-tare samples dropped, ~10 Hz, 2–3000 samples, `t` non-decreasing and at most duration + 10 s, `w` −100.0…2000.0 g) and `samples_total` (samples the ShotStopper produced, ≥ the count sent). The hub sends it as its own queued PATCH after the POST; `POST /hub/shots` takes the same fields. A stored curve replaces the old one. A bad curve is never a 400 (the queue would drop the op): the answer gets `"samples_ignored": true` and the shot is unchanged; a good one `"samples_ignored": false`; no `samples`, no field. |
| `GET /hub/events` | `retry: 3000`, `event: state` + `{"version"}` on change, `: ping` after 15 s idle, ends after 10 minutes. Event-driven instead of a 1 s poll. |
| `POST /hub/logs` *(new, 28 Nov)* | The hub's recent log text: `Content-Type: text/plain; charset=utf-8`, 64 KB at most (`413` above), headers `X-Pull-Reason` (`request`, `crash`, or any short word matching `[a-z][a-z-]{0,23}` such as `soak`, shown as-is; changed 29 Nov), `X-Pull-Build`, `X-Pull-Uptime-Ms`. `201 {"id"}`; `400` for a reason that doesn't match; `429` after 30 uploads in an hour from one hub. Sent when `/hub/state` has `logs_wanted` (unix s, "Get logs" on the hub's page; newer than the last one answered) and once after a crash restart (crash summary first). A `request` upload clears `logs_wanted`; changes to it change `version`. The server blanks any machine BLE token it finds in the text; it keeps the last 20 per hub, 14 days at most. Every 4xx on the hub API is logged at WARN with the hub's name, method, path, status, `X-Pull-Reason`, size and the refusal's message ("hub request refused"). **Since 30 Nov** a refusal before the handler (e.g. a body cut off mid-transfer: `400 "Failed to buffer the request body: …"`) is JSON too, `{"error", "message"}`, like the handler's own. A log covers the hub's current session (each deep sleep is a restart), so "Get logs" while it sleeps gets the next session's log. |
| `PUT /hub/machine/pre-extraction` *(new, 28 Nov)* | Change the hub's machine's pre-brewing / pre-infusion through La Marzocco's cloud, see below. |
| `PUT /hub/pick` *(new, next hub release)* | The hub posts its swipe: `{"bean_id": "…", "at": 1795158000}` (`at` in the hub's clock, which it sets from `server_time`). Last change wins: if `at` is older than the stored pick, `200 {"applied": false, "pick": {…current…}}`, else `200 {"applied": true, "pick": {…}}`. `400` malformed, `404` unknown bean (queue: reject). The hub sends it when the carousel settles (no posting every page while swiping) and at the latest when a shot starts; an offline hub keeps only its latest swipe in the queue. |

The OAuth endpoints for MCP clients (`/oauth/*`, `/.well-known/oauth-*`)
are described in [mcp.md](mcp.md#oauth).

Errors keep PocketBase's shape loosely (`{"status": 400, "message": "…"}`);
the hub only reads the status code (`core::api::outcome`).

## Update host (built 27 Nov)

pull-web serves the signed firmware the devices fetch, in the layout of a
static update host (pull-hub `docs/updates.md`, AcaiaArduinoBLE `FORK.md`).
No auth: the devices send no token, and the signature, checked on the
device with its compiled-in key, is what makes an image trusted.

| Route | |
|---|---|
| `GET /hub/manifest.json`, `/hub/<channel>/manifest.json`, `/shotstopper/manifest.json` | The manifest that folder serves, byte for byte as uploaded (`Cache-Control: no-store`); `404` when the folder serves nothing or the channel doesn't exist. |
| `GET /hub/{file}`, `/hub/<channel>/{file}`, `/shotstopper/{file}` | Any uploaded release of that product by its file name, with `Content-Length`. A device that read the manifest just before it changed still gets its file. `404` otherwise. |

**Channels.** `/hub/` is stable: a hub whose update host is the bare
server address fetches there. Named hub channels (`dev` from the start,
more added in Settings → Firmware) are one folder deep, `/hub/<name>/`;
a board on one has its update host set to `<server>/hub/<name>` (hub
setup page or console `updates <url>`, stored on the hub, not in
pull-web). Names are 1–24 of `a-z 0-9 -` (never a dot, so never a file
name) and not one of the hub API's own words (`beans`, `events`, `pick`,
`shots`, `state`). No fallback: an empty channel means no update for its
boards. Builds count up in one sequence across all folders; the ShotStopper
has only its stable folder.

Releases are uploaded in the web UI (Settings → Firmware), both files at
once. Refused: a manifest that doesn't parse, another product than the
folder's, an image whose size or SHA-256 differs, a signature that doesn't
verify with `keys/<product>-ota.pub.pem`, a build that is not higher than
the one the target folder serves (devices only install higher builds), a
build or file name already used by another image. "Release to stable"
serves a channel's release from `hub/` too (the signature covers the file
name, not the folder); the same release can be served from several
folders. A served release can't be deleted. The page shows when a
device last read the manifest and the image.

**From a script** (built 28 Nov): an API key (Settings → API keys, see
below) with `firmware:read`, `firmware:upload` and/or `firmware:serve`;
phone and hub tokens are refused.

```
GET  /api/v1/firmware                     {releases: [{product, version, build, file, size, uploaded_at, served_by}], channels: [{channel, build, version}]}
POST /api/v1/firmware[?channel=hub/dev]   multipart: manifest (manifest.json), image (the .bin); 16 MB at most
                                          → 201 {product, version, build, file, size, sha256, channel}; without ?channel only stored
POST /api/v1/firmware/serve               {"channel": "hub", "build": 35} → 200: serve an uploaded build there
DELETE /api/v1/firmware/releases?channel=hub/dev&keep=served
                                          → 200 {channel, kept: {version, build}, deleted: [{version, build, file}]}
```

**Clearing older versions** (built 30 Nov; `firmware:upload`; the Firmware
page's "Clear older versions" on a channel card): deletes the stored
releases of the channel's product that are older (lower build) than the one
the channel serves and that no channel serves. It keeps the served one,
anything another channel serves (clearing `hub` keeps what `hub/dev`
serves), and newer builds not served yet. An image file goes when no
release uses it any more. `keep=served` is required (`400` without it, so a
bare DELETE never clears anything); `409` when the channel serves nothing.
Can't be undone. The page shows the button only when it would delete two
or more versions; one goes with its own Delete.

Same checks as the web upload (`400` with the reason, `409` for a build or
file name already used by another image, `404` unknown channel or build).
A channel only moves to a higher build: hubs never install a lower one, so
this is never a rollback; going back means the old code as a new build.

The routes sit next to the hub API under `/hub/`; the hub's own routes
(`/hub/state`, `/hub/shots`, …) are unchanged.

### Pre-brewing through La Marzocco (built 28 Nov)

The Micra's pre-brewing / pre-infusion lives in La Marzocco's cloud. pull-web
signs in there with the account login stored on the machine (Settings →
Machines, or `PUT /api/v1/machines/{id}/lm-login`; write-only, never in
lists, events or logs) and is the only place that does: the hub and the
app talk to pull-web. The client follows pylamarzocco 2.6: a P-256 key per
installation, registered once at `/auth/init` with La Marzocco's request
proof, then `/auth/signin` + `/auth/refreshtoken`, every call signed.

`machine.pre_extraction` in `GET /hub/state`:

```json
null
```
without a La Marzocco login, else

```json
{"mode": "PreBrewing",
 "modes": ["PreBrewing", "PreInfusion", "Disabled"],
 "prebrew": {"in": 3.0, "out": 2.5},
 "preinfusion": {"out": 4.0},
 "limits": {"prebrew": {"in": [1, 9], "out": [1, 9]}, "preinfusion": {"out": [1, 25]}},
 "step": 0.1,
 "error": null,
 "at": 1795200000}
```

- `mode`: `PreBrewing` | `PreInfusion` | `Disabled`. Pre-brewing has water
  on (`in`) and a pause (`out`); pre-infusion on the Micra is one duration
  (`out`; La Marzocco's `In` for it is 0, below its own minimum).
- `modes`: what this machine offers. A Micra that isn't plumbed in offers
  only `PreBrewing` and `Disabled` (seen on a real one, 28 Nov): then
  `preinfusion` and `limits.preinfusion` are `null`.
- Values, `limits` and `step` are La Marzocco's (`secondsMin`,
  `secondsMax`, `secondsStep` of the `CMPreBrewing` widget).
- `error`: `null` | `"signin"` (login refused) | `"policy"` (the account
  must accept La Marzocco's latest privacy policy; the web offers the
  button) | `"unreachable"` | `"offline"` (the machine isn't connected to
  La Marzocco, e.g. switched off: its dashboard then has only its status). With an error the last known values stay; never read yet:
  `mode`, `prebrew`, `preinfusion`, `limits`, `step` are `null`.
- `at`: when pull-web last read it. Read every 3 minutes and after every
  change; any change except `at` changes the state's `version` (and the
  hub's event stream fires).

`PUT /hub/machine/pre-extraction` (hub token; the phone API mirrors it at
`PUT /api/v1/machines/{id}/pre-extraction`), any subset of
`{"mode", "prebrew": {"in", "out"}, "preinfusion": {"out"}}`:

- `mode` is applied first. Times only for the mode active afterwards (La
  Marzocco's times command has no mode: it sets the active one's).
- `200` with the whole object once La Marzocco's dashboard shows the change
  (read back for up to 10 s).
- `400 {"error": "inactive_mode" | "range", "message"}`: times for the
  other mode, values outside the limits or off the 0.1 s step, an unknown
  mode or field. Nothing is sent.
- `409 {"error": "not_configured"}`: no La Marzocco login.
- `502 {"error": "signin" | "policy" | "unreachable" | "offline" | "rejected" | "timeout"}`.

Phone API, all phone only: `PUT /machines/{id}/lm-login {username,
password}` (then reads at once), `DELETE /machines/{id}/lm-login`,
`GET /machines/{id}/pre-extraction` (reads again now), `PUT` as above,
`POST /machines/{id}/lm-policy` (accepts the required policy only, not the
optional profiling or marketing consents). Machine objects carry
`lm_username` and `pre_extraction`, never the password.

### Machine settings through La Marzocco (built 28 Nov)

What a real Micra reports (logged 28 Nov): dashboard widgets
`CMMachineStatus`, `CMCoffeeBoiler`, `CMSteamBoilerLevel`, `CMPreBrewing`,
`CMBackFlush`; settings (firmware, plumb-in, Wi-Fi signal); schedule (smart
standby, early start, smart wake-up/sleep; weekly and auto on/off not
supported); the coffee/flush counter. Switched off, it reports
`connected: false` and only `CMMachineStatus`.

The machine is the source of truth (the hub changes power, the coffee
temperature, steam and standby over Bluetooth too). pull-web keeps what it
last read: the dashboard every 3 minutes, settings/schedule/counters every
30 minutes, after every change and on request. It writes only on a
deliberate change and confirms each by reading back (10 s). Phone API, all
phone only:

```
GET    /machines/{id}/settings[?fresh=true]   the view below (fresh: read now, details too)
PUT    /machines/{id}/settings                any subset of {power, coffee_target, steam, steam_level,
                                              plumb_in, smart_standby: {enabled, minutes, after}, early_start}
POST   /machines/{id}/backflush               start the program (machine on)
POST   /machines/{id}/wake-ups                {on_minute, off_minute, steam, days: ["Monday", …]}
DELETE /machines/{id}/wake-ups/{schedule}
```

View: `{connected, status: {status, mode, modes, last_coffee_at, …},
coffee_boiler: {status, target, min, max, step, ready_at}, steam_boiler:
{status, enabled, can_switch, level, levels, ready_at}, backflush, plumb_in,
firmware, auto_update, wifi_rssi, smart_standby, early_start, wake_ups,
counters, error, at, details_at}`; a part the machine doesn't report is
`null`. Errors as for pre-extraction (`400 range`, `409 not_configured`,
`502 offline | signin | policy | unreachable | rejected | timeout`); away
from the cloud every change is `502 offline` and the last values stay.
The steam levels are only `Level1`–`Level3` in the cloud (no °C). The hub
API is unchanged (only `machine.pre_extraction`).

### Deleting a hub's shots by time (built 29 Nov)

`DELETE /api/v1/hubs/{id}/shots?from=<unix>&to=<unix>` (phone, or a key
with `shots:write`) deletes every shot that hub saved with its start time
(else its receipt time) in `from..=to`, for good, with their curves; the
change feed records each as deleted. `200 {"deleted": n}`. The hub's logs
and other hubs' shots stay. Meant for bench soak runs on staging; API only
(the hub page's form was removed on 30 Nov).

### API keys and scopes (built 28 Nov)

One kind of key for scripts and assistants: Settings → API keys → Make a
key (name, the scopes ticked, optional expiry; shown once, stored hashed).
Each route and each MCP tool checks its scope, not the kind of key. Scopes
(`pull_domain::scopes`): `beans:read|write`, `shots:read|write`,
`hubs:read|write`, `machine:read`, `machine:write` (switches the real
machine), `stats:read`, `logs:read`, `logs:request` (asks a hub for its
log, like "Get logs"; built 1 Dec), `firmware:read|upload|serve`.

- Phones stay devices with the app's full rights; they alone read the BLE
  token. Hubs keep their own tokens and API. No scope ever reads the BLE
  token or the La Marzocco login (`GET /machines` with `machine:read` comes
  without `lm_username`); devices, pairing, hub tokens, settings and adding
  or removing machines stay the app's.
- A missing scope is `403 {"error": "forbidden", "message": "This key lacks
  the scope …"}`; an MCP tool call without its scope answers a tool error
  saying which; an expired or revoked key is `401`.
- Connectors (claude.ai) sign in with OAuth as before; the consent page now
  lists the scopes (asking for `pull` or nothing ticks everything but
  firmware) and its tokens carry what was ticked. A connector shows in the
  same list and is revoked there.
- Migration: firmware upload keys became keys with `firmware:read
  firmware:serve firmware:upload`, assistant tokens made in Settings keys
  with everything but firmware, both with their old token.
  `POST /devices` with `kind: "agent"` is now `400` (make an API key).

## Phone and web API (`/api/v1`)

### Auth

- Phone: `Authorization: Bearer <device token>`. Get one by signing in
  with the owner's username and password, or by pairing.
- Browser: the session cookie, plus `X-Pull: 1` on every non-GET request.
- `401` with `{"error": "unauthorized"}`; a revoked device gets the same.

```
POST /api/v1/login           {"username": "…", "password": "…", "name": "iPhone", "app_version": "0.1.0", "platform": "iphone"}
→ 201 {"device_id", "name", "platform", "token"}
POST /api/v1/pair            {"code": "4K7Q-9MXD", "name": "Phone", "app_version": "0.1.0", "platform": "watch"}
→ 201 {"device_id": "p8d2…", "name", "platform", "token": "…40 chars, shown once…"}
GET  /api/v1/me              → {"device_id", "kind": "phone", "name", "server_time"}
```

Pairing codes are made in the web UI (Devices page, shown as a QR code
`pull://pair?host=…&code=…`), single use, 5 minutes.

**Watch and iPad (30 Nov):** every install is its own device (kind
`phone`) with its own token, so `device_id` on shots, the change feed and
the pick say which one did what. `platform` (optional: `iphone`, `watch`,
`ipad`; anything else is a `400` before a device is made) is stored and
listed in `GET /devices` and Settings → Apple devices. A watch pairs through
its iPhone: the iPhone makes a code (`POST /api/v1/pairing-codes`) and hands
it over WatchConnectivity. Shots from any of them keep `source: "phone"`
(started in the app). All of them may read the BLE token
(`GET /machines/{id}/ble-token`) and pre-brewing (`GET` and `PUT
/machines/{id}/pre-extraction`).

As built (26 Nov): Settings → Pair a phone. `host` is the base URL the
browser used (URL-encoded, with scheme). Codes are 8 characters from
`23456789A–Z` without I and O, shown as `XXXX-XXXX`; the server accepts them
in any case, with or without the dash or a space. The answer also carries
`name`. A wrong, used or expired code gets `401`. After 20 wrong codes in
15 minutes every try gets `429` until the window clears (as with
passwords). The other public paths are bounded too: connector
registrations (pending clients capped), passkey and single sign-on flows in
progress (100 each, expiring after 5 and 10 minutes).

As built (26 Nov): `POST /login` is the app's normal sign-in. It makes a
phone device like pairing does: the app keeps that token (it doesn't expire;
Settings → Phones revokes it), so background uploads never depend on a
session. A wrong username or password gets `401` after a second's delay.
After 20 wrong tries in 15 minutes the server refuses every password
sign-in (web and app) with `429` until the window clears. Passkeys and
single sign-on for the app can come later through the OAuth sign-in page
(`/oauth/authorize`, as assistants use it).

### Errors

```json
{"error": "validation", "message": "rating must be a whole number from 1 to 5", "field": "rating"}
```

`error` is one of `unauthorized`, `forbidden`, `not_found`, `validation`,
`conflict`, `too_large`, `unsupported_media`, `internal`.

### Beans

```
GET    /api/v1/beans?archived=false            list (bags), newest first
GET    /api/v1/beans/{id}
POST   /api/v1/beans                           create
PATCH  /api/v1/beans/{id}                      partial update
POST   /api/v1/beans/{id}/rebuy                copy as a new bag, photos and cutout too {"roast_date": "2026-11-24"} (null: not known yet) → 201 new bean
POST   /api/v1/beans/{id}/archive              / DELETE …/archive to bring back
DELETE /api/v1/beans/{id}                      only without shots, else 409 (archive instead)
```

A bean as the phone sees it (made-up data):

```json
{
  "id": "h7a2kq9x0m3b5c1",
  "name": "Hartume",
  "origin": "Ethiopia, natural",
  "origin_own": "",
  "country": "Ethiopia",
  "region": "Guji",
  "farm": "",
  "farmer": "",
  "variety": "Heirloom",
  "processing": "natural",
  "elevation": "1,900–2,100 m",
  "roasting_type": "omni",
  "decaffeinated": false,
  "rating": 4,
  "price": 14.9,
  "cup_score": 86.5,
  "roaster": {"id": "r1x…", "name": "Example Roasters"},
  "target_g": 40,
  "dose_dg": 180,
  "roast_date": "2026-11-10",
  "roast_level": "light",
  "rest_days": [10, 21],
  "rest_window": null,
  "freeze": {"from": "2026-11-14", "until": "2026-12-02"},
  "bag_g": 250,
  "url": "https://example.com/hartume",
  "note": "",
  "aromatics": ["Peach", "Jasmine", "Honey"],
  "archived_at": null,
  "created_at": 1795100000,
  "updated_at": 1795100400,
  "last_pulled_at": 1795150000,
  "shots": 7,
  "grams_left": 124.0,
  "shots_left": 6,
  "brews_left": null,
  "left_text": "124 g left · about 6 shots",
  "last_grind": "2.5",
  "last_shot_ds": 286,
  "cover": {"id": "i9…", "url": "/files/i9…?v=3f2a…", "width": 3024, "height": 4032},
  "photos": [{"id": "i9…", "url": "…", "width": 3024, "height": 4032}],
  "cutout": {"id": "c4…", "url": "/files/c4…?v=…", "width": 600, "height": 900}
}
```

`last_grind` and the bag-left fields are derived (null when unknown).
**Changed 16 Dec:** `grams_left` is the bag size less every gram used (any
method); null without `bag_g`. `shots_left` and `brews_left` are about how
many of each that leaves, each by the bag's typical dose: the middle of its
last five shots (else its `dose_dg`) or last five filter brews (else 15 g).
Which are set follows how the bag is used: shots if it has shots, brews if
it has brews, both if both; with neither yet, `roasting_type` says
(espresso or none → shots, filter → brews, omni → both); the other is null.
`left_text` is the line to show: "112 g left · about 6 shots or 7 brews",
"0 g left", or without a bag size what was made ("8 shots · 3 brews");
"" when there's nothing to say.
**Added 10 Dec:** `last_shot_ds` is the same as `last_shot_ds` in
`/hub/state` (one query for both): the duration (0.1 s) of the bag's latest
shot from any source (hub, phone, typed in), deleted ones skipped; null
without one, so a rebuy's new bag starts at null. The iPhone and watch done
screens compare a shot with it, read from the cached bean list when the shot
starts. A shot doesn't send `bean.changed`: refetch beans on `shot.created`,
`shot.changed` (an edited duration or bag, a restore) and `shot.deleted`
(see Events).
**Added 12 Dec, details (Beanconqueror's names where they overlap):**
`origin` is the line to show under the name (the hub's second line): the
bag's own `origin_own`, else `country` and `processing` joined with ", ".
PATCH `origin` to set the bag's own line, `""` to follow country and process
again (the response's `origin_own` is what is stored; an editor shows that,
with `origin` as the placeholder). Existing "Country, process" lines were
moved into the two fields on 12 Dec, so `origin` reads as before.
`country`, `region`, `farm`, `farmer` (producer), `variety`, `processing`
and `elevation` are text, `""` when unknown (80 characters, `farmer` 120,
`elevation` 40); PATCH `""` or null clears one. `roasting_type` is
`espresso`, `filter`, `omni` or null. `decaffeinated` is a boolean.
`rating` is the owner's rating of the bag, whole drops 1–5 like a shot's, or
null. `price` is what the bag cost in the owner's currency (the web shows €),
two decimals, or null; `cup_score` the roaster's score, one decimal, 0–100,
or null. A rebuy copies everything but `rating`. `/hub/state` beans carry
the same `origin` line and `decaffeinated`.

**Added 12 Dec:** `aromatics` is the bag's flavour profile, the roaster's
tasting notes in their order (`[]` when none). POST or PATCH a list of
strings, or one string with commas between the notes; null or `[]` clears
it. The server trims each note, collapses spaces, drops empty ones and
repeats (case ignored), and splits entries at commas, so a note can't hold
one. At most 12 notes of up to 40 characters each, else a 400. A rebuy
copies it. Stored as Beanconqueror's `aromatics` text ("Peach, Jasmine,
Honey").
`roast_level` is `light`, `medium`, `dark` or null; PATCH it like the other
fields. `rest_window` is the bag's own resting window `[from, to]` (days off
roast, whole days, `0 <= from <= to <= 365`) or null; PATCH `[from, to]` to
set it, null to go back to the roast's. `rest_days` is the window the bag
uses: its own, else its roast's from Settings; null with neither. Before
`from` the bag is resting, after `to` past its best.

**Added 10 Dec:** `freeze` is the bag's time in the freezer,
`{"from": "YYYY-MM-DD", "until": "YYYY-MM-DD" | null}` (`until` null: still
in the freezer), or null. PATCH the same shape to set it, null to clear it;
`until` before `from` is a 400. A rebuy doesn't copy it. Days in the freezer
don't count towards the window (`pull_domain::roast`): with roast day `R`,
freeze `F`..`U` (`U` = today while still frozen) and today `T`, the frozen
days are `max(0, min(U, T) − max(F, R))`, and the bag's rest age is
`T − R − frozen days`. Compare that age with `rest_days` as above. While the
bag is frozen (`F <= T` and no `until`, or `until > T`) its state is
"Frozen" instead: it is ordered after resting bags and before past ones on
the Beans list, it is left out of `/hub/state`, and `PUT /hubs/{id}/pick`
with it is a 400. "Days off roast" shown to people stays calendar days
(`T − R`); the web adds "· 9 days frozen" (or "· frozen" while frozen).

The roasts' windows are a setting: `GET /api/v1/settings` has
`"rest_windows": {"light": [10, 21], "medium": [7, 14], "dark": [3, 10]}`
(the researched defaults, after Simon & Bearns' espresso resting guidance;
sources in `pull_domain::roast`). `PATCH /api/v1/settings` with
`"rest_windows": {"light": [12, 28]}` changes those given; `null` resets all
three. The phone's
bean picker needs exactly these: name, roaster, days off roast (from
`roast_date`), shots left, target, cutout thumbnail.

### Images

```
POST   /api/v1/beans/{id}/photos               multipart, field "file"; 201 image
PATCH  /api/v1/beans/{id}/photos               {"order": ["i9…", "i3…"]}   first = cover
DELETE /api/v1/images/{image_id}
PUT    /api/v1/beans/{id}/cutout               multipart PNG/WebP with transparency; replaces
DELETE /api/v1/beans/{id}/cutout
GET    /files/{image_id}?v=…&w=400|800|1600&fit=cover|contain   bytes; immutable cache headers
```

`415` for anything but JPEG, PNG, WebP; `413` over 10 MB; `409` past 10
photos. A cutout without any transparent pixel is accepted with a
`"warning": "no_transparency"` in the response (the hub would show a
rectangle). A cutout's empty transparent margins are cropped off on upload
(1% left around the bag, nothing scaled), unless the bag is under 400 px on
its long side; then it's kept as sent and the web form says it's small.

### Roasters, grinders

```
GET/POST /api/v1/roasters        PATCH/DELETE /api/v1/roasters/{id}   (DELETE only when no bean uses it)
GET/POST /api/v1/grinders        PATCH/DELETE /api/v1/grinders/{id}
```

Grinders (built 30 Nov): `{"id", "name", "note", "archived_at", "default_for_new", "shots", "created_at"}`.
POST `{"name", "note"?}`; PATCH any of `name`, `note`, `"archived": true|false`,
`"default_for_new": true|false` (one default; archiving drops it); DELETE only
a grinder no shot used (409: archive it). Read with `shots:read`, change with
`shots:write`; the change feed has `grinder` entities.

A shot's grind is plain text, read as "this setting on this grinder": shots
carry `"grinder": {"id", "name"} | null`, and `PATCH /shots/{id}` takes
`"grinder_id": "…" | null`. A new shot (hub, phone, by hand) takes the
grinder of the last shot, else the default grinder; its grind is filled only
from the most recent recorded setting on that grinder, regardless of the bag.
Changing a shot's bean keeps its grind. Changing its grinder refills an
untouched grind. The hub is unchanged.

### Machines on shots (built 17 Dec)

Machines are gear like brewers. `GET /api/v1/machines` adds `note`,
`archived_at` (null or a time) and `shots` (espresso shots made on it, not
deleted). `PATCH /machines/{id}` takes `note` and `archived: true|false`
next to the other fields; `DELETE` answers 409 ("Micra has 40 shots;
archive it instead.") while shots use it. An archived machine is offered for
no new shots.

Shots carry `machine_id` and `"machine": {"id", "name"} | null`;
`PATCH /shots/{id}` takes `"machine_id": "…" | null`. A new shot gets:

- the `machine_id` it was sent with (`POST /shots`, `POST /shots/manual`),
  when that machine exists; on `/shots/manual`, `"machine_id": null` is
  "No machine";
- else, from a hub, the hub's assigned machine (the hub firmware sends
  nothing);
- else, from anyone else, the last shot's machine (not archived);
- else the only machine not archived, if there is exactly one.

Shots from before were filled in when this was built: a hub's shots got its
machine, and with one machine every shot got it.

### Shots

```
GET   /api/v1/shots?bean_id=&before=<cursor>&limit=50     newest first, cursor = "started_at:id"
GET   /api/v1/shots/{id}                                   by canonical id or any client id
POST  /api/v1/shots                                        phone upload (idempotent)
PATCH /api/v1/shots/{id}                                   edits
DELETE /api/v1/shots/{id}                                  soft delete
GET   /api/v1/shots/match?duration_ds=286&started_at=1795150000&window_s=5   find a hub-saved shot (below)
POST  /api/v1/shots/manual                                 typed in by hand in the app (below)
GET   /api/v1/runs/match?started_at=1795150000&window_s=5   hub runs not yet attached (below)
```

**Curves from the app (30 Nov):** `POST` and `PATCH /api/v1/shots/{id}`
take `samples` and `samples_total` like the hub's shots, only on shots
that device saved. The answer gets `"samples_ignored": true` for a curve
that doesn't parse or another device's shot, `false` when it was taken;
no `samples`, no field. Never a 400 for the curve.

A shot:

```json
{
  "id": "k3v9q2m7x1a8b4c",
  "method": "espresso",
  "bean": {"id": "h7a2kq9x0m3b5c1", "name": "Hartume", "roaster": "Example Roasters"},
  "started_at": 1795150000,
  "duration_ds": 286,
  "yield_dg": 362,
  "target_g": 40,
  "source": "hub",
  "ended": "auto",
  "dose_dg": 180,
  "grind": "2.5",
  "rating": 4,
  "note": "sweeter than yesterday",
  "ratio": 2.01,
  "device": {"id": "x2k8…", "name": "kitchen", "kind": "hub", "platform": null},
  "boiler": {"current": 92.5, "target": 93.0},
  "prep": [{"tool_id": "w3d7t0o1l2a4b5c", "name": "WDT", "setting": ""},
           {"tool_id": "d1s7r1b9t0r3a6e", "name": "Distributor", "setting": "4"}],
  "created_at": 1795150032,
  "updated_at": 1795150900
}
```

`device` is who saved it (null for a shot typed in on the web).
**`device.platform` (added 14 Dec):** `"iphone"`, `"watch"`, `"ipad"`, or
null for hubs and apps paired before the app reported it. Additive; it is
in every answer that has a shot's `device` (`GET /api/v1/shots`,
`GET /api/v1/shots/{id}`, `/shots/match`, `PATCH` and `/shots/manual`
answers). `boiler` is the coffee boiler when the shot started, °C, either
part null; the whole field is null when neither is known.

The web's shot page shows one **Source** row from `source`, `device.name`
and `device.platform`, the same wording as the app's `WebShot.sourceLabel`:

| `source` | Source |
|---|---|
| `phone` | the platform ("Apple Watch", "iPhone", "iPad"), else the device name, else "Pull app" |
| `hub` | the hub's name, "kitchen" ("Hub" without a name) |
| `paddle` | "Paddle · saved by kitchen" ("Paddle" without a name) |
| null, a hub device (firmware that sends only `stopped_by: "stopper"`) | the hub's name, as for `hub` |
| null, no device | "By hand · on the web" |
| null, an app device | "By hand · on iPhone" (platform, else device name) |

**Editing the boiler (added 14 Dec):** `PATCH /api/v1/shots/{id}` takes
`"boiler": {"current": 92.5, "target": 93.0}`. The object replaces both
parts: a part left out or null is stored as null, and `"boiler": null`
clears both; no `boiler` key leaves it as it is. Each part is 0–150 °C,
rounded to 0.1. Unlike the hub endpoints, a malformed value (not an
object, not a number, out of range) is a `400` with a message naming the
part. The answer has the stored `boiler`, the same shape as above (null
when both parts are null), so the app can check it matches what it sent.
An edit emits `shot.changed` and a `brew` upsert in the change feed, like
any other edit. The web's shot edit page and "Add a shot" have the same
fields (Machine: Boiler, Boiler target), and MCP's `update_shot` takes
`boiler_c` with the same rules.

Phone upload, only for shots the phone started (whoever starts a shot
saves it). Same shape and statuses as `POST /hub/shots`, so the phone can
reuse the hub's queue logic:

```json
POST /api/v1/shots
{"id": "q0w9e8r7t6y5u4i", "started_at": 1795150000, "duration_ds": 286,
 "yield_dg": 362, "target_g": 40, "bean_id": "h7a2kq9x0m3b5c1",
 "source": "phone", "ended": "auto", "rating": 4}
```

| Status | Meaning |
|---|---|
| `201 {"id", "created": true, "bean_missing"}` | stored |
| `200 {"id", "created": false}` | this phone already sent this id |
| `400` | malformed, or `source` other than `phone` |
| `409` | id used by another device |

The phone may include `rating`, `grind`, `dose_dg` and `note` in the first
upload, since it is the only writer. Later corrections go through `PATCH`.

Paired apps can enter a shot by hand with `POST /api/v1/shots/manual`.
Send a stable 15-character lowercase alphanumeric `id`, Unix `started_at`,
and `duration_ds`. The `bean_id`, `yield_dg`, `dose_dg`, `grind`, `rating`,
`note` and `boiler` fields may be omitted (`boiler` as in `PATCH` above,
and the same `400` for a malformed one). An omitted or null `bean_id` leaves the
shot unassigned. Omitted dose and grind use the usual shot defaults. The response has the same fields as the shot detail, with
`source: null` and `ended: "manual"`. It returns 201 on creation, 200
for an ID already stored as a manual shot by the same device, and 409
if a different device or a recorded shot already uses the ID.

### Puck prep (built 29 Nov)

The owner's prep tools (a distributor with its setting, WDT, a tamper, a
puck screen…) are one list for the machine, after Beanconqueror's
preparation tools (there per brew method; pull-web has one machine). A shot
carries `prep`: its steps in order, each a tool and the setting it was used
with (`name` is the tool's current name). Usually one step, but any number.

```
GET  /api/v1/prep-tools?mode=all|espresso|filter   {"prep_tools": [{"id", "name", "setting", "note", "mode", "archived_at", "shots", "picture", "picture_shown"}]}   shots:read
POST /api/v1/prep-tools                 {"name", "setting"?, "note"?, "mode"?} → 201        shots:write
PATCH /api/v1/prep-tools/{id}           any of name, setting, note, mode, picture; "archived": true|false
GET  /api/v1/pictures                   {"pictures": [{"key", "kind": brewer|machine|prep|grinder|kettle, "label"}]}: the drawings to choose from, by name within each kind. `picture` on a brewer, machine, prep tool, grinder or kettle is the chosen key (null or "" sent: automatic, by the name); `picture_shown` is the one to draw
GET  /api/v1/pictures/match?kind=&name= {"key", "label"}: what automatic draws for these fields before they're saved, as `picture_shown` would say. Also takes `note`, `model` (machine), `method` (brewer), `type` (a kettle's kind)
DELETE /api/v1/prep-tools/{id}          only a tool no shot used (409: archive it)
PATCH /api/v1/shots/{id}                {"prep": [{"tool_id", "setting"?}, …]}   the whole list; [] or null clears
```

`setting` on a tool is its usual one: a step sent without a setting gets it.
The hub knows nothing of prep, so a new shot (hub or phone) copies `prep`
from the last shot, whatever the bag: prep is the routine and the gear, not
the bean's (grind stays per bag). Changing it on the latest shot carries
forward to the next ones; a bean correction leaves it alone. Renaming a
tool changes the name on every shot (a `prep_tool` change in the feed);
the shots keep their own settings. MCP: `list_prep_tools`, `puck_prep` on
shots and in `update_shot`.

### Filter brews (built 15 Dec)

Pour over, AeroPress, French press, moka and the other methods live in
`brews` next to the shots, with a filter `method`. Pull mode is espresso,
Brew mode is filter. The hub and the ShotStopper stay espresso-only. In
Brew mode the app talks to the scale itself and saves the brew here.

**The espresso surfaces don't change.** `/shots`, `/shots/{id}` and its
curve, `/shots/match`, `/stats`, the bean fields `shots`, `last_pulled_at`,
`last_grind`, `last_shot_ds`, a new shot's grind, grinder and prep
carry-over, pick expiry, machine care counts and `/hub/state` count and
show espresso only. A filter brew's id answers 404 on `/shots/{id}`.
`grams_left` and the counts left still count every gram used. `/hub/state`
leaves out bags with `roasting_type: "filter"`. Beans add `brews` and
`last_brewed_at` (filter brews only), the counterparts of `shots` and
`last_pulled_at`; `/hub/state` (espresso, omni and untyped
bags stay).

```
GET  /api/v1/brews?mode=all|pull|brew&bean_id&brewer_id&before&limit   {"brews": [...], "next"}   shots:read
GET  /api/v1/brews/{id}                 a shot or a filter brew
GET  /api/v1/brews/defaults?bean_id&brewer_id    the carry-over for the next filter brew
POST /api/v1/brews                      a filter brew → 201 (200 for a repeat of the same id)   shots:write
PATCH /api/v1/brews/{id}                a filter brew's fields; a missing key leaves it, null clears it
POST /api/v1/brews/{id}/delete | /restore
GET  /api/v1/brews/{id}/curve           samples, marks, pours, bloom, drawdown, pour rates; 404 without one
```

A brew in these answers has every field of a shot (`shot_json`) plus `mode`
(`"pull"` or `"brew"`), `brewer` `{id, name}`, `water_dg`, `water_temp_c`,
`recipe` `{id, name}` and `recipe_text` (null or empty on a shot). On a
filter brew `ratio` is water to coffee (16.67 for 1:16.7), not yield to
dose. `yield_dg` is the beverage weight when it was weighed.

`POST /brews` takes `id` (15 characters, required from the app; an
assistant may leave it out), `source: "phone"` from the app only,
`duration_ds` (required, at most 60 minutes), and any of `method`,
`brewer_id`, `bean_id`, `started_at`, `water_dg`, `dose_dg` (up to 200 g),
`yield_dg`, `grinder_id`, `grind`, `water_temp_c`, `recipe_id`,
`recipe_text`, `prep`, `rating`, `note`. Without `method` the brewer's is
used; with neither it is a 400. Fields left out take the carry-over: the
last filter brew with this brewer and bag, else with this brewer, else of
this bag, else the last filter brew. Water is never carried over. Prep
comes from the last brew with the same brewer. A `recipe_id` without
`recipe_text` copies the recipe's text, so a brew keeps what was brewed
when the recipe changes later. An id that is already a shot is a 409.

The curve comes in the same body: `samples` `[[t_ds, w_dg], …]` (at most
6000, up to 60 minutes) and `samples_total`, as for shots, plus `marks`
`[[t_ds, "bloom" | "first_drip" | "press" | "drawdown"], …]` for taps
during the brew. A bad curve never costs the brew: the answer says
`samples_ignored: true`. Only the device that saved the brew can send its
curve later (`PATCH` with `samples` or `marks`).

What the curve says (`pull_domain::brew::facts`): pours are runs of a
smoothed flow above 1 g/s (blips under 1 s and 3 g dropped, pours less than
1.5 s apart merged); `bloom` is the first pour's water and the seconds
until the second pour; `drawdown_ds` runs from the last pour's end to the
stop; `pour_rate` is the mean flow while pouring, `peak_rate` the highest.

```
GET    /api/v1/brewers                  {"brewers": [{"id", "name", "method", "method_label", "note", "archived_at", "brews", "picture", "picture_shown"}]}
POST   /api/v1/brewers                  {"name", "method", "note"?} → 201
PATCH  /api/v1/brewers/{id}             any of name, method, note, picture; "archived": true|false
DELETE /api/v1/brewers/{id}             only a brewer no brew used (409: archive it)
GET    /api/v1/recipes                  {"recipes": [{"id", "name", "method", "dose_dg", "water_dg", "water_temp_c", "text", "cues", "source_url", "archived_at", "brews"}]}
POST   /api/v1/recipes                  {"name", "method", "text"?, "dose_dg"?, "water_dg"?, "water_temp_c"?, "source_url"?} → 201
PATCH  /api/v1/recipes/{id}             any field; "archived": true|false
DELETE /api/v1/recipes/{id}             brews keep their recipe_text
```

Methods: `pourover`, `aeropress`, `immersion` (French press, Clever),
`hybrid`, `moka`, `siphon`, `turkish`, `coldbrew`, `other`. A recipe is free
text. A line starting with a time (`0:45 to 150 g, slow spiral`, a bullet
before it is fine) is a cue the app calls out; `to N g` is the scale weight
to reach. `cues` lists them `{at_s, to_g, text}`, sorted by time. `dose_dg`
and `water_dg` say what the text is written for, so the app can scale the
weights to the brew's water.

Changes and events: brews are `brew` in the change feed as before (now
inlined as `GET /brews/{id}`), brewers and recipes are `brewer` and
`recipe`. Filter brews send `brew.changed` (the brew) and `brew.deleted`,
never `shot.*`. Brewers and recipes send `gear.changed`. Prep tools carry
`mode` (below).

`GET /stats` keeps its espresso numbers and adds `filter`: `{summary:
{brews, rated, rating, ratio, duration_ds, coffee_g, water_g}, brewers,
methods, recipes}`, each line `{id, name, summary}`, most brews first.

**Compatibility shims: none.** `/shots` being espresso-only is what it
means, not a stopgap, and `/prep-tools` returns every tool with its `mode`.

### Finding a hub-saved shot

When the hub saved the shot the phone just watched, the phone holds its
rating until it finds the hub's record ([data-model.md](data-model.md#a-phone-rating-on-a-hub-saved-shot)).

Usually from the event stream: `shot.created` carries what's needed to
match without a query:

```
event: shot.created
data: {"id": "k3v9q2m7x1a8b4c", "source": "hub", "device": "kitchen",
       "duration_ds": 286, "started_at": 1795150000, "created_at": 1795150032}
```

When the phone was in the background or offline, it asks:

```
GET /api/v1/shots/match?duration_ds=286&started_at=1795150000&window_s=5
GET /api/v1/shots/match?duration_ds=286&ended_after=1795150020&window_s=120   (rare: the hub had no clock; match on created_at)
→ 200 {"shots": [ …shot… ]}      0 or 1 in practice; more than 1: the phone asks the user
```

Only espresso shots, not deleted, saved by a hub. Then the phone
`PATCH`es the rating onto the returned `id`.

Edit (any subset; `null` clears; last write wins per field):

`yield_dg` accepts an integer from 1 through 10000 decigrams or `null` to
clear it. Omitting it leaves the saved yield alone. Shot edits require a
paired app token or the `shots:write` API scope.

```json
PATCH /api/v1/shots/k3v9q2m7x1a8b4c
{"bean_id": "h7a2kq9x0m3b5c1", "dose_dg": 185, "yield_dg": 365, "grind": "2.4", "rating": 4, "note": "a bit sour"}
→ 200 shot
```

A bean change here takes the new bean's dose and grind only for fields the
request does not set, and never replaces a grind or dose typed by hand
(decided, Q13). Only the hub's own correction (its done-screen bean swipe,
`PATCH /hub/shots/{id}`) re-applies the new bean's defaults to fields
nobody typed.

### Curves from a hub that only watched

Whoever starts a shot owns it and saves the record. When the watch started
it and slept, the hub (connected for the whole run) still has the curve.
It sends it with `POST /hub/runs`, without a record, and the server
attaches it to the owner's record:

- **Matching:** an espresso shot, not deleted, saved by an app (device kind
  `phone`), with the identical `duration_ds` and `started_at` within ±5 s
  of the run's. Without a hub clock (`started_at` null), the shot's start
  lies within the 120 s before the run arrived.
- **Only one fit:** a run attaches only when exactly one shot fits;
  otherwise it waits. Pending runs are tried again whenever an app saves a
  shot (`POST /api/v1/shots`), and kept 14 days.
- **Which curve wins:** the shot keeps the curve that lost fewer samples
  (`samples_total − received`); on a tie the one already there stays. An
  owner's curve sent later replaces the hub's only when it lost fewer.
- **The owner stays the owner:** a run never creates a shot and never
  changes yield, rating, bean, source or device. The one thing it adds:
  the run's `boiler`, copied onto a shot that has none (never over one). `GET
  /api/v1/shots/{id}/curve` says where the curve came from: `"from":
  "owner" | "hub"`. Attaching emits `shot.changed` and a `brew` upsert in
  the change feed.
- **A watch that slept past FF13** asks for the hub's run to fill its
  record, then saves it with that duration (and the run attaches):

```
GET /api/v1/runs/match?started_at=1795150000&window_s=5
→ 200 {"runs": [{"id", "hub_id", "started_at", "duration_ds", "yield_dg", "ended", "samples_received", "samples_total"}]}
```

Only runs not yet attached; API keys need `shots:read`.

### Machine care (built 29 Nov)

One log per machine: controller cleaning runs, the
machine's own backflush program as La Marzocco reports it
(`lastCleaningStartTime`, logged once per start as water; the cloud doesn't
say whether detergent was used), and entries made by hand (backflush,
detergent backflush, flush, water filter, group gasket, shower screen,
descaling, other). The due state is computed from the log; there are no
counters.

```
GET    /api/v1/machines/{id}/care?limit=50      {"unit", "backflush_every", "detergent_every", "due": {…as machine.care}, "log": [{"id", "kind", "at", "source", "device", "cycles", "duration_s", "note"}]}   machine:read
POST   /api/v1/machines/{id}/care               {"kind", "at"?, "note"?} → 201 {"id"}      machine:write
POST   /api/v1/machines/{id}/care/runs          {"id", "kind", "at"?, "cycles", "duration_s"} → 201 new or 200 retry {"id"} (paired app or hub token)
PUT    /api/v1/machines/{id}/care               {"unit": "shots"|"days", "backflush_every": n|null, "detergent_every": n|null}
PATCH  /api/v1/machines/{id}/care/{entry}       {"kind"?, "note"?}   (e.g. the machine's program was a detergent run)
DELETE /api/v1/machines/{id}/care/{entry}
```

The controller that started a completed ShotStopper run submits it with a
stable 15-character lowercase alphanumeric ID, kind (`flush`, `backflush`,
or `detergent`), cycle count (1–10), and duration in seconds (1–3600).
`at` is Unix time in seconds. Omission or JSON `null` uses server time.
Paired apps select the machine in the path. A hub token
can post only for its server-assigned machine, or the sole configured
machine when unassigned. A different machine returns 403. A hub with no
resolvable machine returns 409. API keys cannot post completed runs, even
with `machine:write`.

The first submission returns 201 with `{"id": "..."}`. A retry from the
same device for the same machine returns 200 with the same body. Reusing the
ID for a different device or machine returns 409. The server records the
token's device as the origin and uses `source: "app"` or `source: "hub"`.
Installed firmware can still use `POST /hub/care`. It shares the same log and
retry IDs and keeps its `{"id", "created"}` response and optional timing fields.

Intervals are 1–1000 or null (not tracked). New machines count in shots:
backflush every 20, detergent every 60; in days the defaults are 7 and 21
(home-use sources in `pull_domain::care`). Shots counted are all shots when
there is one machine, else those of the hubs set to it.

### Hubs and the pick

**One shared pick per hub** (decided 26 Nov). A pick on the phone or the web
goes to the hub through `/hub/state` `pick`, as today; a swipe on the hub
comes back through `PUT /hub/pick`. Last change wins, by the time the pick
was made. Reason: the ShotStopper stops at FF11, which only the hub writes,
from its bean. With one pick, the hub's bean and the target in FF11 always
belong to the bean a phone start will save.

```
GET  /api/v1/hubs              {"hubs": [{"id", "name", "online", "last_seen_at", "version", "tz", "logs_wanted",
                                          "machine_id", "battery": {"percent", "power", "at"},
                                          "pick": {"bean_id", "target_g", "at", "by", "seen_at"}}]}
PUT  /api/v1/hubs/{id}/pick    {"bean_id": "h7a2…"}  → 200 {"pick": {…, "seen_at": null}}
DELETE /api/v1/hubs/{id}/pick
PATCH /api/v1/hubs/{id}        {"name", "tz", "tz_offset_s"}   (web)
POST /api/v1/hubs              {"name", "tz"} → 201 {"id", "token"}   (web; token shown once)
```

- `online`: the hub has an open `/hub/events` stream (tracked in memory),
  or was seen in the last 60 s.
- `machine_id`: the saved machine ID as a string, or explicit JSON `null`
  when the hub has no saved assignment. Matches the hub PATCH response,
  even when the hub can use the only configured machine as a fallback.
- `battery`: the hub's last report on `/hub/state`, `null` before the first one (firmware before 0.1.62). `percent` 0–100 or null, `power` `battery`, `charging`, `charged` or null, `at` when it was reported (unix s).
- `seen_at`: set when the hub fetches a `/hub/state` whose version contains
  this pick. The event `pick.seen` tells the phone.
- `pick.changed` fires for every change, including the hub's own swipes, so
  the phone and web follow the hub.
- **Added 9 Dec:** a pick lasts until the next shot, as on the hub (it ignores
  a pick older than the latest shot of a bag in use). A shot of a bag in use
  pulled at or after `pick.at` (`started_at`, else when it was saved), from
  any source, clears it: `pick` turns `null` and `pick.changed` fires. `at`
  is kept, so a hub's late swipe from before that shot still loses. Without a
  pick the hub starts on the last pulled bag (else the newest); the web's
  hub page shows that bag as "last pulled".

#### When a phone start can use the new target

Right after a pick changes on the phone, the hub needs a moment: SSE event →
`GET /hub/state` → FF11 write (only when its cached value differs). A phone
"Hold to start" in that moment would stop at the old target. Proposal, no
ShotStopper change:

1. **The phone checks FF11 itself.** FF11 is a readable `u8` in grams
   (`core/src/stopper.rs`), and the phone is a BLE client of the ShotStopper
   anyway. Before it sends FF17 op 1, it reads FF11 and compares it with the
   pick's `target_g`. Equal: start. This is the ground truth; the server can
   only say the hub *fetched* the pick, not that FF11 was written.
2. **Not equal, hub `online`:** the hub is about to write it. FF11 doesn't
   notify, so the phone re-reads it every 250 ms for up to 3 s, showing a
   muted "Setting 40 g…" in the bottom slot, then starts. Still different
   after 3 s: the amber refusal "The hub hasn't set 40 g yet" (4 s, like the
   other refusals). `pick.seen` arriving shortens the wait in practice.
3. **Not equal, hub not `online`** (asleep, unplugged): nobody will write
   FF11. The phone writes FF11 itself, reads it back, then starts. This is
   safe with today's hub firmware because the hub reads FF11 on every
   connect (`READ_ON_CONNECT` in `stopper.rs`) and so learns the new value.
   To check on the board: whether the hub keeps its ShotStopper connection
   while asleep. If it does, the phone must not write FF11 behind its back
   (the hub's cached value would be stale), and step 3 becomes "refuse, wake
   the hub".
4. **Fallback, not planned:** the target in FF17 op 1's spare bytes
   (`a`, `b`, `c` are ignored for op 1 today). That would make every remote
   start self-contained, at the price of a fork change.

The picker sheet's green check keeps its meaning ("the server stored it");
the "Setting 40 g…" step covers the hub. Q22 in open-questions.md.

### Hub logs (built 1 Dec)

```
GET  /api/v1/hubs/{id}/logs           logs:read     {"logs": [{"id", "reason", "build", "uptime_ms", "size", "created_at", "seen_at"}]}, newest first
GET  /api/v1/hubs/{id}/logs/{log}     logs:read     one upload, the same fields plus "text"
POST /api/v1/hubs/{id}/logs-request   logs:request  202 {"hub_id", "requested_at", "already_open"}
```

- `logs-request` is the hub page's "Get logs" for scripts: it sets the
  hub's `logs_wanted` (unix s), the hub sees it in its next `/hub/state`
  (at once over `/hub/events` when awake, else at its next wake) and
  uploads its current log; the upload clears it. While a request is open,
  asking again changes nothing and answers its time with
  `"already_open": true`. Unknown hub `404`.
- A script finds the hub's id in `GET /api/v1/hubs` (`hubs:read`), whose
  `logs_wanted` shows an open request (`null` when none).
- Reading a log doesn't mark a crash seen; that's for the person opening
  it on the web.

### Change feed

For the phone's offline cache ("last synced 07:41"):

```
GET /api/v1/changes?since=1042&limit=500
→ {"changes": [{"seq": 1043, "entity": "brew", "id": "k3v9…", "op": "upsert"}, …],
   "next": 1188, "more": false}
```

The phone fetches the changed entities (or `?include=1` inlines them).
`since=0` is a full sync. Deleted shots and archived beans come through as
`op: "delete"` / `upsert` with `archived_at`.

As built (26 Nov): each entity appears once, at its latest change. Entities
are `bean`, `brew`, `roaster`, `hub`, `image`, `prep_tool` (and since 15 Dec `brewer`, `recipe`); `include=1` inlines `data` for
upserts of beans (as `GET /beans/{id}`), brews (as `GET /shots/{id}`),
roasters, images and prep tools. Each change also has `at` and `device_id`. `limit`
defaults to 500 (at most 1000).

### Events

```
GET /api/v1/events          SSE; Last-Event-ID resumes from a change seq
id: 1043
event: shot.created
data: {"id": "k3v9q2m7x1a8b4c", "bean_id": "h7a2…", "source": "hub", "device": "kitchen",
       "duration_ds": 286, "started_at": 1795150000, "created_at": 1795150032}
```

Event names: `bean.changed`, `bean.image`, `shot.created`, `shot.changed`,
`shot.deleted`, `pick.changed`, `pick.seen`, `hub.online`, `hub.seen`.
As built (26 Nov): `bean.changed` (also for images), `shot.created` and
`shot.changed` with the shot as `GET /shots/{id}` returns it, `shot.deleted`,
`pick.changed` / `pick.seen` (`hub_id`), `hub.online` (`hub_id`, `online`),
and `resync` when the stream fell behind. `id` is the latest change seq; after
a reconnect, `GET /changes?since=<id>` fills the gap (no replay). Pings every 15 s. The phone uses
`shot.created` to find the hub's record of a shot it watched but didn't
start. Shots change their bag's derived fields (`shots`, `shots_left`,
`last_pulled_at`, `last_grind`, `last_shot_ds`) without a `bean.changed`:
`shot.created`, `shot.changed` and `shot.deleted` are the signal to refetch
beans.

### As built: the whole web, through the API (26 Nov)

Everything the web pages do is in `/api/v1`, so the app never needs the
browser. Phone and agent tokens may call all of it. Only the password,
passkeys and single sign-on stay on the web (the app signs in with its
paired token). Tested in `crates/pull-http/tests/api_v1.rs`.

```
POST   /beans                     {name, origin, roaster (by name), target_g, dose_dg, roast_date, bag_g, url, note} → 201
PATCH  /beans/{id}                same fields; null clears; missing keeps
DELETE /beans/{id}                204; 409 with shots (archive instead)
POST   /beans/{id}/rebuy          {"roast_date"} → 201 new bean
POST   /beans/{id}/archive        DELETE …/archive brings it back
GET    /beans/{id}                now with "photos" and cutout details
GET    /beans/{id}/photos         POST multipart "file" → 201; PATCH {"order": [first, …]} sets the cover
PUT    /beans/{id}/cutout         multipart "file"; "warning": "no_transparency" when opaque; DELETE removes it
DELETE /images/{id}
GET    /roasters                  POST {name, url}; PATCH /roasters/{id}; DELETE (409 while used)
POST   /shots/{id}/delete         soft delete; POST /shots/{id}/restore undoes it
POST   /hubs                      {name, time_zone (IANA)} → 201 {id, name, token}
PATCH  /hubs/{id}                 {name, time_zone, machine_id (null: the only machine)}; DELETE removes the hub
POST   /hubs/{id}/token           a new token (the old one stops working)
DELETE /hubs/{id}/pick            clear the pick
GET    /devices                   POST {name, kind: phone|agent} → 201 with token; DELETE /devices/{id} revokes
POST   /pairing-codes             → 201 {code, expires_at}: pair another phone
GET    /settings                  {time_zone}; PATCH {time_zone}
GET    /time-zones                [{name, city, region}]
GET    /machines                  phone only (assistant tokens: 403): [{id, name, model, serial, has_ble_token, token_set_at}], never the token
POST   /machines                  {name, model, serial, ble_token} → 201; PATCH /machines/{id} same fields, ble_token null clears; DELETE → 204
GET    /machines/{id}/ble-token   phone only: {id, ble_token, token_set_at}, Cache-Control: no-store; the app fetches it after sign-in
GET    /shots/{id}/curve          {samples, samples_received, samples_total, algo, first_drops_ds, mean_flow, peak_flow, end_flow (g/s), flow: [[t_ds, g/s]…] smoothed, from: owner|hub}; 404 without a curve
GET    /stats?days=90             every bag: summary, coffee_g, shots per week (month past 26 weeks), shots by hour, rating and flow by days off roast, flow over the weight curves, per-bag lines; no days = all
GET    /stats/beans/{id}          summary, days off roast, previous bag, points (time, grind, rating per shot); dial_in {espresso, filter}: setups to compare within, last used first, each {label, shared, selected (open on this one), points: [{id, at, grind, grind_text, duration_ds, rating, drawdown_ds}]}
```

Shot deletes use `POST …/delete` rather than `DELETE /shots/{id}` so a
restore has its own verb. Photo order keeps only the cover for now.

The event stream sends `machine.changed {id}` (never the token) when a
machine, its token or a hub's machine changes; the app fetches the token
again.

### Web Push (built 26 Nov)

For the web app on Android and iPhone (iOS 16.4+, once added to the Home
Screen), and desktop browsers. Settings → Notifications turns it on per
browser; `/sw.js` shows them. Result-only: one notification per shot a hub
saves ("36.2 g · Hartume", "28.4 s · 1:2.0 · Kitchen"); tapping opens the
shot. Shots the phone started aren't pushed. The VAPID key is made on first
use and kept in `settings`; endpoints must be https and public; 404/410
removes a subscription. Needs the HTTPS address (or localhost).

### Push for the native app (later)

```
POST   /api/v1/push/apns                 {"token": "<device token hex>", "env": "sandbox|production"}
POST   /api/v1/push/live-activity        {"push_token": "…", "shot_id": "q0w9…"}   per activity
POST   /api/v1/push/live-activity-start  {"token": "…"}   push-to-start token (iOS 17.2+)
DELETE /api/v1/push/{id}
```

Decided 26 Nov (Q10): **result-only push.** The server hears about a shot
only when the device that started it uploads it, after it ended, so push
updates or ends a Live Activity with the result ("36.2 g · Hartume",
"Saved"). The running part stays BLE-driven while the app is open. No live
"run started" report from the hub.
