# Architecture

Status: **proposal**; the framework split is decided (26 Nov: Axum in front, Topcoat for the web pages, Q1). Reasons: [decision.md](decision.md).

## Shape

One binary, `pull-server`, on the home server. One SQLite file and one files
directory next to it. No other services.

```
                 ┌──────────────────────────── pull-server (one process) ───────────────────────────┐
 hub  ──HTTP──▶  │  axum::Router                                                                    │
 (Wi-Fi)         │   ├─ /hub/*        pull-http::hub     (contract: pull-hub/docs/hub-api.md)       │
 phone ─HTTPS─▶  │   ├─ /api/v1/*     pull-http::api     (phone + web JSON, SSE)                    │
 browser ─────▶  │   ├─ /files/*      pull-http::files   (images, thumbnails)                       │
                 │   ├─ /mcp          pull-mcp           (assistants: add beans, edit shots)         │
                 │   └─ fallback ───▶ Topcoat router     pull-ui (pages, shards, live regions)      │
                 │                         │                                                        │
                 │          everything calls ▼ (never each other)                                   │
                 │   pull-service  use cases, auth checks, transactions, event bus                  │
                 │      ├─ pull-domain  pure rules and types (no IO)                                │
                 │      ├─ pull-store   SQLite via sqlx, migrations/*.sql                           │
                 │      ├─ pull-media   decode, fit, thumbnails, content-addressed file store       │
                 │      └─ pull-push    APNs (later)                                                │
                 │   background tasks (tokio): thumbnails, push sender, session cleanup             │
                 └──────────────────────────────────────────────────────────────────────────────────┘
                        │                    │
                   pull.db (WAL)        files/ab/cd/<sha256>
```

The rule that makes this work: **the front doors (hub API, phone API, web
pages, MCP) are thin adapters over one service layer.** A web page that edits
a shot and a phone `PATCH /api/v1/shots/{id}` call the same
`ShotService::edit`. Nothing in `pull-ui` talks to SQLite directly, and
nothing in `pull-http` knows about Topcoat.

## Crates

A Cargo workspace in `pull-web/`, edition 2024.

| Crate | What | Depends on | Must not depend on |
|---|---|---|---|
| `pull-domain` | Ids (`ShotId`, `BeanId`, 15 chars `[a-z0-9]`), units (`Decigrams`, `Deciseconds`, `Rating` 1–5), `Source`, `Ended` (and the mapping from the old `stopped_by`), bag, roaster, shot, the rules: dose default, grind carry-over (same bag, then same name + roaster), "last pulled", state version, matching a hub-saved shot for a phone rating, rating steps, POSIX TZ validation. | `serde`, `thiserror` | IO, async, sqlx, axum, topcoat |
| `pull-store` | SQLite schema (`migrations/NNNN_name.sql`), typed queries, one `Store` with read/write transactions, optionally a PocketBase import (below). | `pull-domain`, `sqlx` (sqlite, migrate) | axum, topcoat |
| `pull-media` | Decode JPEG/PNG/WebP, apply EXIF orientation, fit into a box (the hub's 132 × 112), thumbnails, encode PNG (hub) and WebP/JPEG (web, phone), content-addressed files on disk. | `image`, `sha2` | sqlx, axum, topcoat |
| `pull-service` | Use cases: `HubService` (state, create/patch shot), `BeanService`, `ShotService`, `PickService`, `DeviceService` (tokens, pairing), `MediaService`. Authorization lives here. Emits `DomainEvent`s on a `tokio::sync::broadcast` bus after commit. | domain, store, media, push | axum, topcoat |
| `pull-http` | Axum routers: `hub` (the contract), `api` (v1 JSON, SSE), `files`. Auth extractors (hub token, device token, web session cookie). | service | topcoat |
| `pull-ui` | Topcoat app: pages, components, shards, live regions. Calls `pull-service`. | service, `topcoat = "=0.12.1"` | sqlx, axum internals |
| `pull-mcp` | MCP server (`rmcp`, Streamable HTTP) at `/mcp`: bean, shot and hub tools over `pull-service`, plus the OAuth authorization server endpoints it needs ([mcp.md](mcp.md)). | service, `rmcp` | sqlx, topcoat |
| `pull-push` | APNs client (token auth with a `.p8` key, HTTP/2), Live Activity payloads. Later. | an APNs crate or `reqwest` with HTTP/2 | |
| `pull-server` | `main`: config, opens the store, runs migrations, builds the Axum router with Topcoat as fallback, spawns background tasks. CLI subcommands (below). | everything | |

### Sharing types with the hub's `pull-core`

`pull-core` today has `Deserialize`-only wire types (`api::HubState`) and a
private `ShotBody`, so the server can't simply reuse them as its response
types without a change in pull-hub. Two steps, the first with no pull-hub
change:

1. **Now: `pull-core` as a dev-dependency only** (git dependency pinned to a
   commit, or a path dependency on `../pull-hub/core`). The contract tests
   use the firmware's own code against the server:
   - `pull_core::api::request(&Op::Create(..))` builds the exact POST/PATCH
     bodies the hub sends; the tests send them to the server.
   - `pull_core::api::HubState::parse` must accept every `/hub/state` the
     server produces; `.beans()`, `.images()`, `.pick()` must give the
     expected values.
   - `pull_core::api::Sse` must read the server's event stream.
   - `pull_core::api::outcome(status)` must map every server status to the
     queue action the contract promises.
   - Once the firmware sends `source` + `ended`, the same tests run with both
     the old and the new `pull-core` revision, so old and new hubs are both
     covered.
   - `pull_core::bag::decode_png` must decode every `/hub/beans/{id}/image`.
   - `pull_core::tz` must accept every TZ rule the server lets you store.
2. **Later (a pull-hub change, your call): a small `pull-proto` crate** in
   the pull-hub workspace with the wire types deriving both `Serialize` and
   `Deserialize`, used by `pull-core` and `pull-http`. A good moment is the
   firmware change that sends `source` + `ended`: the new shot body would be
   defined once for both sides. Agreed in principle (Q2); the pull-hub change
   itself is approved when it comes.

## How the three front doors live side by side

| | Hub API | Phone/web API | Web frontend |
|---|---|---|---|
| Path | `/hub/*` | `/api/v1/*` | everything else (`/`, `/beans`, `/shots`, …) |

The MCP server at `/mcp` is a fourth door with a bearer token of kind `agent` ([mcp.md](mcp.md)).
| Framework | Axum | Axum | Topcoat |
| Auth | `Authorization: Bearer <hub token>` | `Bearer <device token>` (phone) or the session cookie (browser) | session cookie |
| Contract | frozen: pull-hub/docs/hub-api.md | versioned, ours to evolve ([api.md](api.md)) | none (pages) |
| Events | `/hub/events` SSE, `state` only | `/api/v1/events` SSE, typed events | Topcoat `live!` regions fed from the same bus |
| Formats | Unix seconds, tenths, the hub's field names | the same units and names, plus more fields | |

The phone API uses the hub's units (Unix seconds, `duration_ds`, `yield_dg`,
`dose_dg`) so the three clients and the database speak one vocabulary.

## Auth

Single user. Three kinds of credential, one `devices` table for the two
token kinds.

- **Hub tokens** (unchanged): 40 random characters, shown once, only the
  SHA-256 stored. Created with `pull-server hub-add <name> [tz_offset_s] [tz]`
  (same arguments as today's `pocketbase hub-add`), later also from the
  web UI. Valid only on `/hub/*`. Starting empty means one new token in the
  hub's setup page.
- **Phone device tokens**: the same format and storage, kind `phone`.
  Pairing: the web UI shows a QR code with a one-time pairing code (valid
  5 minutes); the app posts it to `POST /api/v1/pair` and gets its token
  back once. Revocable per device in the web UI. Valid only on `/api/v1/*`.
- **Web sessions**: the owner signs in on the web UI, with any of three
  methods (decided 26 Nov, Q8: offer all):
  - **Username + password** (argon2id), set with `pull-server owner-password`
    or on first start. Always available as the fallback, unless turned off.
  - **Passkeys** (WebAuthn, `webauthn-rs`), added on the Devices page.
  - **OIDC** with an external provider such as Pocket ID (planned on your
    side): authorization code flow with PKCE (`openidconnect` crate), the
    issuer, client id and secret in the config, and the first sign-in binds
    the provider's `sub` to the owner. Off until configured.
  The sign-in page shows the methods that are set up. Sessions use
  Topcoat's `session` module with our storage (`sessions` table, token hash
  and expiry), sliding expiry 30 days, `Secure; HttpOnly; SameSite=Lax`
  cookie. Passkeys and OIDC redirects need HTTPS on a stable host name (see
  Deployment).
- **Authorization** is checked in `pull-service`, not in page guards:
  Topcoat skips layout guards for direct shard requests.
- **CSRF**: the JSON API takes bearer tokens or the cookie; cookie requests
  that change state must carry a custom header (`X-Pull: 1`) or come from a
  Topcoat form action with its own protection. SameSite=Lax covers the rest
  for a single-user LAN app.

## Events

One in-process bus: `tokio::sync::broadcast::Sender<DomainEvent>`, published
by `pull-service` **after** the transaction commits.

```rust
enum DomainEvent {
    BeanChanged { id: BeanId },          // also roaster edits that change a bean's state line
    BeanImageChanged { id: BeanId },
    ShotCreated { id: ShotId },
    ShotChanged { id: ShotId },
    PickChanged { hub: DeviceId },       // from the phone, the web or the hub's own swipe
    PickSeen { hub: DeviceId },          // the hub fetched a state containing the pick
    HubOnline { hub: DeviceId, online: bool },  // its /hub/events stream opened or closed
    HubSeen { hub: DeviceId },
}
```

- **`/hub/events`** keeps today's behaviour exactly: `retry: 3000`, then
  `event: state` with `{"version": "…"}` when the hub's state version changes,
  `: ping` after 15 s of silence, end after 10 minutes. Instead of polling the
  database every second, the stream recomputes the version when an event that
  can affect it arrives (bean, image, pick, shot with a new `last_pulled_at`).
  A 30 s safety recompute stays, so a missed event costs at most 30 s. The
  version stays a hash of the state body, so it is still deterministic.
- **`/api/v1/events`** sends typed events with ids (`id:` = change cursor,
  see [api.md](api.md#change-feed)) so a reconnecting phone resumes with
  `Last-Event-ID`.
- **Web pages** subscribe through Topcoat `live!` regions (shot list gets a
  new row when the hub uploads).
- Broadcast is in-process only. Fine: there is one server.

## Files and images

- **Storage**: content-addressed under `files/<aa>/<bb>/<sha256>` (original
  bytes, never modified) and `files/cache/<sha256>/<variant>.<ext>`
  (derived). Metadata in the `images` table. The cache can be deleted at any
  time and is rebuilt on demand; it is not backed up.
- **Variants**:
  - `hub`: the cutout fitted into 132 × 112 (never upscaled), **always PNG**.
    The contract says "PNG or WebP as uploaded", and the hub decodes PNG
    only, so PNG for every upload is inside the contract and safer. Transparent
    pixels stay transparent.
  - `thumb-400` (square crop for lists), `w-800`, `w-1600` for the web and the
    phone, WebP or JPEG.
- **When**: derived on first request, then cached; a background task
  pre-builds `hub` and `thumb-400` right after an upload so the hub never
  waits. `pull-media` limits decoded size (e.g. 40 megapixels) before
  decoding.
- **Hub image URL**: `/hub/beans/{id}/image?v=<first 12 hex of the cutout's sha256>`.
  It changes with every upload, as the contract requires. After the
  cutover the hub refetches every bag once (the `v` changes), which is fine.
- **Cutouts**: uploaded as transparent PNG/WebP, as today. Making them from
  a photo is not the server's job (decided, Q11): the right image arrives from
  the phone, the web form or MCP. iOS can lift the subject on
  the phone (Photos' "Copy Subject", or Vision's foreground mask in the app),
  which keeps the server free of ML models.
- **Limits**: 10 MB per original (as today), 10 photos per bean, raise
  `BodyLimit` on the upload routes only.

## Migrations

- Plain SQL files in `pull-store/migrations/`, applied by `sqlx::migrate!` at
  startup, embedded in the binary. Forward-only; a backup is taken right
  before a migration runs (see Backups).
- Every migration has a test that runs all migrations on an empty database
  and on a fixture database from the previous release.
- `sqlx` offline mode (`.sqlx/` checked in) so builds don't need a database.
- **From PocketBase** (decided 26 Nov, Q12): PocketBase is test-only, so no
  data has to move. **Start empty** and enter a new hub token once in the
  hub's setup page (`pull-server hub-add`). An import
  (`pull-server import-pocketbase <pb_data/data.db>`, read-only, keeping all
  ids, mapping `stopped_by`) is written only if it turns out cheap, as a
  check that the schema covers today's data; it is not on the critical
  path. Before switching, let the hub's offline queue drain: queued shot ids
  and cached bean ids from PocketBase mean nothing to an empty pull-web (a
  queued PATCH would get `404` and be dropped).

## Background work

Topcoat has no job system yet; none is needed. Tokio tasks started in
`main`, each idempotent and restart-safe:

- image variants after upload, plus a startup scan for missing ones;
- APNs sender (subscribes to the bus, later);
- session and pairing-code cleanup, hourly;
- the nightly backup, if not done by a systemd timer.

## Backups

- **Database**: `VACUUM INTO 'backups/pull-YYYYMMDD.db'` nightly (consistent
  copy while running), keep 14 daily + 12 monthly. Also right before any
  migration.
- **Files**: originals only (`files/<aa>/...`), never the cache. Content
  addressing makes them immutable, so incremental backup is cheap.
- **Off the box**: restic (or borg) of `backups/` + `files/` to wherever the
  rest of the home server goes. Optional later: Litestream for continuous
  replication; not needed at 5 shots a day.
- **Restore test**: `pull-server restore-check <file>` opens a backup, runs
  `PRAGMA integrity_check` and counts rows; run it monthly from the timer.
- **Export**: a JSON (and later Beanconqueror-shaped) export from the web UI
  is the human-readable backup.

## Deployment

Two stages (decided 26 Nov, Q16):

**Testing: an Incus container**, like the hub's backend today.

- `pull-web` (Debian 13) next to `pull-pb`, user `pull`, the binary at
  `/usr/local/bin/pull-server`, data at `/srv/pull-web/{pull.db, files/,
  backups/}` on a host-mounted disk, a systemd unit, port 8091.

**Later: Docker Compose on a web VM.**

- One image: a multi-stage `Dockerfile` (Rust build stage, then a slim
  runtime, e.g. `debian:13-slim` or distroless, with only the binary and CA
  certificates). Static assets and migrations are embedded in the binary.
- `compose.yaml` with the `pull-web` service, one named volume (or bind
  mount) for `/data` (`pull.db`, `files/`, `backups/`), config and secrets
  from env files, a health check on `/healthz`, `restart: unless-stopped`.
- The reverse proxy (Caddy, or whatever already fronts the VM) in the same
  compose file or the VM's existing one; it must pass SSE unbuffered and
  WebSockets (Topcoat live regions).
- Backups: the nightly `VACUUM INTO` runs inside the container; the volume
  is backed up from the VM like everything else on it.
- The hub must reach the VM on the LAN (its server URL is a setup-page
  setting).

Both stages:

- **Ports**: one HTTP port. The hub talks plain HTTP on the LAN, as today.
  Browsers, the phone and MCP clients go through the reverse proxy with TLS
  on a host name (passkeys, OIDC and iOS need HTTPS).
- **Outside the home**: the hub, phone and web APIs are not exposed; the
  phone is always on the VPN. The exception is the MCP connector: claude.ai
  connects from Anthropic's cloud, so `/mcp` and the OAuth endpoints need a
  public route on the existing TLS host name (you set it up; Q25), see
  [mcp.md](mcp.md#exposure).
- **Config**: a TOML file plus env vars for secrets (session key, OIDC
  client secret, APNs key path, team and key ids).

### Public hosting (planned, 28 Nov)

The plan once pull-web is hosted properly: production at `pull.<domain>`,
and the existing static update host `updates.pull.<domain>` pointed at
pull-web in the reverse proxy, since pull-web serves the update folders
itself; staging the same with a `staging.` (or `dev.`) prefix. Hubs and the
ShotStopper keep their update host setting, so nothing is reflashed. The
real names stay out of this repo. Checklist for the move:

- **Update paths under any host name**: `/hub/manifest.json`,
  `/hub/<file>`, `/hub/<channel>/…`, `/shotstopper/…` are routed by path
  only, so both names reach them; keep it that way (no host-based routing).
- **HTTPS behind the proxy**: `--public-url https://…` (`PULL_PUBLIC_URL`)
  so absolute URLs (OAuth metadata, issuer and redirects, the MCP URL in
  Settings, pairing QR codes, push links) use the public name, and no
  `--insecure-cookies` (the `__Host-` session cookie needs HTTPS). Check
  anything that still builds URLs from the request's `Host` or assumes
  `http://`.
- **Passkeys and single sign-on**: the passkey relying-party id is the host
  name, so passkeys made on the LAN address don't carry over; the OIDC
  callback becomes `https://<public name>/oidc/callback` at the provider.
- **Two instances, one browser**: production and staging on different
  host names no longer share cookies; `PULL_COOKIE_NAME` can stay as a
  belt-and-braces difference.
- **Devices**: the ShotStopper trusts only Let's Encrypt over HTTPS (HTTP
  as fallback); the hub's own server setting moves to the public name only
  if it should leave the LAN path.

### Cutover from PocketBase

1. pull-web passes the contract tests (Rust and the ported Python suite).
2. Start empty (Q12), add the bags, run in parallel on another port.
3. Point the **dev board** at pull-web through its setup page (Server
   field and a new token), use it for some days. No firmware change: the
   server URL and token are setup-page settings.
4. Point the Micra hub at it. Keep the PocketBase container stopped but
   intact for a few weeks as the way back.

## Contract tests

The hub must not notice the change. Two suites guard it:

1. **Rust, in-process** (`pull-http/tests/hub_contract.rs`): builds the
   router on a temporary database and drives it with
   `tower::ServiceExt::oneshot`, using `pull-core` as described above. Fast,
   runs on every `cargo test`.
2. **The existing Python suite, ported** (done 27 Nov, into the Rust suite
   instead of a Python copy with an adapter): every test in
   `pull-hub/backend/tests/test_hub_api.py` has its counterpart in
   `hub_contract.rs`, with the same hub requests and the same assertions on
   hub responses, sent through `pull-core` (the hub's own serializer and
   parsers) rather than hand-written JSON. Only the inspection differs:
   PocketBase's records (`su_get`) become `pull-service` reads, and the
   assertions on PocketBase's own representation (`"2026-09-21
   14:13:20.000Z"`, `yield_dg == 0`, `bean == ""`) become the typed values
   (`Some(1790000000)`, `None`). The hashed-token check is a `pull-store`
   test (`the_token_is_stored_hashed`). The weight-curve cases are kept
   verbatim in `the_python_suites_curve_cases`, so both backends answer the
   same body the same way and derive the same numbers.

   | Python | Rust |
   |---|---|
   | `test_routes_need_a_hub_token` | `routes_need_a_hub_token` |
   | `test_token_is_stored_hashed` | `pull-store: the_token_is_stored_hashed` |
   | `test_beans_pick_and_time_zone` | `state_beans_pick_and_time_zone`, `firmware_header_is_stored` |
   | `test_version_changes_with_the_beans_only` | `version_changes_with_the_content_only` |
   | `test_state_links_the_image_and_the_route_fits_it` | `bag_images` |
   | `test_create_is_idempotent_per_hub` | `create_is_idempotent_per_hub` |
   | `test_unknown_bean_is_dropped_not_rejected` | `unknown_bean_is_dropped_not_rejected` |
   | `test_a_shot_stopped_on_the_hub` | `stopped_by_maps_to_source_and_ended` |
   | `test_validation` | `validation` |
   | `test_patch_bean_and_yield` | `patch_bean_and_yield` |
   | `test_dose_from_the_bean_grind_from_the_last_shot` | `dose_from_the_bean_grind_from_the_last_shot` |
   | `test_a_new_bag_starts_from_the_last_grind_of_the_same_coffee` | `a_new_bag_starts_from_the_last_grind_of_the_same_coffee` |
   | `test_weight_curve_is_stored_and_shown`, `test_a_curve_on_the_post_and_a_short_total`, `test_a_bad_curve_is_ignored_not_refused` | `the_python_suites_curve_cases`, `weight_curves_ride_along_and_never_cost_the_shot`, `the_hubs_curve_op_is_stored` |
   | `test_patch_is_limited_to_own_shots` | `patch_is_limited_to_own_shots` |
   | `test_sse_reports_changes` | `sse_reports_changes` |

   When the Python suite gains a test, its counterpart goes here too.
