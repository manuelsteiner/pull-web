# pull-web

Server and web frontend for PULL: the hub API (the contract from
`pull-hub/docs/hub-api.md`, see [Curves](#curves) for the one difference), a
JSON API for the phone, and the web pages, in one Rust binary on SQLite.
Design and decisions: [docs/](docs/README.md); web design guide:
[design/](design/README.md).

The hubs talk to pull-web: it replaced the PocketBase backend. The kitchen
hub uses the test instance (8091), the dev board staging (8092). The old
PocketBase container (`pull-pb`, port 8090) is still up, but no hub points
at it and it holds no data.

### Curves

pull-web keeps a weight curve whenever the body has one, where PocketBase
ignored the whole curve over one bad sample. Samples out of range, past the
stop or malformed are dropped, the rest sorted, a long curve thinned, and a
`samples_total` below the count replaced by the count; the log says what was
repaired. `samples_ignored` is `true` only when no curve is left (not an
array, or under 2 usable samples). The hub only reads that flag, so nothing
changes for it. Same for shots, hub runs and the phone's filter brews.

## Layout

| Crate | What |
|---|---|
| `pull-domain` | Ids, `source` / `ended` (and the old `stopped_by` mapping), ratings, time zones, the rules (grind carry-over, state version, matching). No IO. |
| `pull-store` | SQLite (sqlx), `migrations/*.sql`, queries. |
| `pull-media` | Image checks, the hub's 132 × 112 cutout, thumbnails, files by SHA-256. |
| `pull-service` | The use cases every front door calls; event bus. |
| `pull-http` | Axum: `/hub/*` (contract), `/api/v1/*` (phone, first slice), `/files/*`, OAuth and `/mcp`. |
| `pull-ui` | Topcoat 0.12.1 (pinned): the web pages. |
| `pull-mcp` | The MCP server (rmcp 3.11.0, pinned): tools for beans, shots and hubs. |
| `pull-server` | The binary and its commands. |
| `static/` | CSS (the design guide's tokens), small JS, the hub's Inter with tabular digits. |

## Build and test

```sh
cargo test --workspace        # includes the hub contract tests and the OAuth + MCP flow (crates/pull-http/tests)
cargo build --release -p pull-server
```

Browser checks (need a running server, see the files): `tools/e2e/passkey.mjs`
(Chromium with a virtual authenticator) and `tools/e2e/mock_oidc.py` (an OIDC
provider that approves at once).

OpenSSL is built in (vendored, for webauthn-rs), so the build needs `perl`
and `make`; the binary runs on any glibc Linux.

The toolchain is pinned in `rust-toolchain.toml` (Topcoat needs Rust 1.99+);
rustup installs it on first use. The contract tests use the hub's own
`pull-core` crate from `../pull-hub/core` (read only).

## Run

```sh
pull-server --data ./dev-data seed                                   # made-up sample bags and shots (optional)
pull-server --data ./dev-data serve --listen 0.0.0.0:8091 --insecure-cookies
```

Open the page: the first visit asks for the owner's username and password
(`/setup`). `--insecure-cookies` is for plain HTTP on the LAN; behind the TLS
proxy, leave it off and set `--public-url https://<your host>` (or
`PULL_PUBLIC_URL`) so OAuth and the MCP connector use the external address.

Other commands (`pull-server --help`):

| Command | Was in PocketBase |
|---|---|
| `hub-add <name> [tz_offset_s] [tz]` | `pocketbase hub-add` (same output line) |
| `hub-tz <name> <rule>` | `pocketbase hub-tz` |
| `owner-password <user> <password>` | |
| `backup <file>` | (`VACUUM INTO`) |
| `seed` | |

## Docker Compose (the web VM)

```sh
docker compose up -d --build        # data in ./data (owned by uid 1000)
docker compose exec pull pull-server backup /data/backup-$(date +%F).db
```

Set `PULL_PUBLIC_URL` in `compose.yaml` to the address the TLS proxy serves.
The image build drops the `pull-core` test dependency (it lives in
`../pull-hub`), so run `cargo test` outside Docker.

## Test instance (Incus)

Container `pull-web` (Debian 13), data and binary on the host in
`~/.local/share/pull-web/` (mounted at `/srv/pull-web`), systemd unit
`pull-web`, port 8091 on the LAN via a proxy device.

```sh
cargo build --release -p pull-server
cp target/release/pull-server ~/.local/share/pull-web/bin/
incus exec pull-web -- systemctl restart pull-web
```

A staging instance runs next to it in the same container (`pull-web-staging`,
port 8092, data in `~/.local/share/pull-web/staging/data`, its own session
cookie via `PULL_COOKIE_NAME=pull_staging_session` so signing in to one
doesn't sign you out of the other). The dev board talks to staging; the
kitchen hub to the test instance. Deploying copies one binary for both:
restart both services.

To point a hub at it: on the hub's setup page set Server to
`http://<host>:8091` and a token from the Hubs page (or `hub-add`). Let the
hub's offline queue drain first; ids from PocketBase mean nothing here (only
matters when moving a hub that still talks to PocketBase).

## Status (2026-11-26)

Built:
- Hub API, all routes, with the `source` + `ended` fields accepted next to
  `stopped_by`, and `PUT /hub/pick` for the next hub release. 21 contract
  tests, driven by `pull-core`, covering every case of pull-hub's Python suite
  (docs/architecture.md has the mapping); curves differ on purpose since
  2026-12-20 (see [Curves](#curves)).
- Web, with icon navigation (a floating pill on phones that hides while
  scrolling down) and its own dropdowns (a searchable list; a sheet on
  phones; the native select stays as the no-script fallback):
  - Beans: cards; a bean page (cutout, figures, a shot-time chart, recent
    shots, a dial-in section with grind against time, the days off roast and
    a comparison with the last bag of the same coffee, the hub preview,
    photos) and a separate edit page (details,
    cutout, photos, delete); new bag, finish.
  - Shots: by day; a shot page and a separate edit page (whole-drop rating).
    Compare two shots (`/shots/{a}/compare/{b}`; the shot page's Compare
    goes to the previous shot of the same bean): weight and flow overlaid,
    aligned at first drops or at the start, and their numbers with the
    difference, "drops to stop" among them.
  - Settings: hubs (status, shared pick, name, time zone picked as a city,
    new token, remove), phone and assistant tokens, the web's time zone,
    password change, sign out.
  - Notifications (Web Push) per browser or Home Screen app, Android and
    iPhone: one per shot a hub saves. Installable as a web app (manifest,
    icons, `/sw.js`).
  - Sign-in with username + password (show/hide toggle), passkeys (added in
    Settings; they need the HTTPS name or localhost, not a LAN IP), or single
    sign-on through Pocket ID or any OIDC provider (set up and linked in
    Settings; callback `<base>/oidc/callback`). Sign-in returns to the page
    you came from.
  - Firmware (Settings → Firmware): pull-web is the update host for the hub
    and the ShotStopper. Drop in what `tools/ota-release.sh` wrote (the
    `.bin` and its signed `manifest.json`); the upload is checked against
    the device's public release key (`keys/`) and served at
    `/hub/` (stable), `/hub/<channel>/` (named channels such as `dev` or
    `beta`, for boards whose update host ends in that folder) and
    `/shotstopper/`. Release a channel's build to stable with one button. The signing keys never come to the server.
- Time zones: 311 cities from tzdata (`tools/gen-zones.py`), each mapped to
  the POSIX rule the hub reads; every rule is tested against `pull-core`.
- `/api/v1`: beans, shots (list, get, edit, phone upload, match), hubs, pick,
  pairing (`POST /pair` with a code from Settings → Pair a phone, shown as a
  QR code), the change feed (`/changes`) and live events (`/events`).
- MCP at `/mcp` behind OAuth (pull-web is the authorization server: DCR,
  client metadata documents, PKCE, refresh rotation) or an assistant token.
  Tools for beans, roasters, photos and cutouts (by URL, public addresses
  only), the hub preview, shots, hubs and the pick; deletes included. See
  docs/mcp.md → As built. To connect Claude: Settings shows the URL.

Not yet (see docs/): APNs for the native app. The database stays on sqlx;
Toasty is deferred (docs/open-questions.md, Q3).
