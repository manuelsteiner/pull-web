# pull-web

Server and web frontend for PULL: the hub API (unchanged contract from
`pull-hub/docs/hub-api.md`), a JSON API for the phone, and the web pages,
in one Rust binary on SQLite. Design and decisions: [docs/](docs/README.md);
web design guide: [design/](design/README.md).

The hub still talks to PocketBase. pull-web runs next to it until it's in a
good state.

## Layout

| Crate | What |
|---|---|
| `pull-domain` | Ids, `source` / `ended` (and the old `stopped_by` mapping), ratings, time zones, the rules (grind carry-over, state version, matching). No IO. |
| `pull-store` | SQLite (sqlx), `migrations/*.sql`, queries. |
| `pull-media` | Image checks, the hub's 132 × 112 cutout, thumbnails, files by SHA-256. |
| `pull-service` | The use cases every front door calls; event bus. |
| `pull-http` | Axum: `/hub/*` (contract), `/api/v1/*` (phone, first slice), `/files/*`. |
| `pull-ui` | Topcoat 0.12.1 (pinned): the web pages. |
| `pull-server` | The binary and its commands. |
| `static/` | CSS (the design guide's tokens), small JS, the hub's Inter with tabular digits. |

## Build and test

```sh
cargo test --workspace        # includes the hub contract tests (tests/hub_contract.rs)
cargo build --release -p pull-server
```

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
proxy, leave it off.

Other commands (`pull-server --help`):

| Command | Like PocketBase's |
|---|---|
| `hub-add <name> [tz_offset_s] [tz]` | `pocketbase hub-add` (same output line) |
| `hub-tz <name> <rule>` | `pocketbase hub-tz` |
| `owner-password <user> <password>` | |
| `backup <file>` | (`VACUUM INTO`) |
| `seed` | |

## Test instance (Incus)

Container `pull-web` (Debian 13), data and binary on the host in
`~/.local/share/pull-web/` (mounted at `/srv/pull-web`), systemd unit
`pull-web`, port 8091 on the LAN via a proxy device.

```sh
cargo build --release -p pull-server
cp target/release/pull-server ~/.local/share/pull-web/bin/
incus exec pull-web -- systemctl restart pull-web
```

To point a hub at it: on the hub's setup page set Server to
`http://<host>:8091` and a token from the Hubs page (or `hub-add`). Let the
hub's offline queue drain first; ids from PocketBase mean nothing here.

## Status (2026-11-26)

Built:
- Hub API, all routes, with the `source` + `ended` fields accepted next to
  `stopped_by`, and `PUT /hub/pick` for the next hub release. 17 contract
  tests, driven by `pull-core`.
- Web: sign-in (username + password), beans (cards, editor, photos, cutout,
  dark/light hub preview with the bag morph, new bag, finish, delete),
  shots (by day, detail and edit, whole-drop rating), hubs (status, shared
  pick, time zone, add a hub with a one-time token).
- `/api/v1`: beans, shots (list, get, edit, phone upload, match), hubs, pick.
  No way to create phone tokens from the web yet.

Not yet (see docs/): passkeys and OIDC, MCP + OAuth, phone pairing, the
change feed endpoint, APNs, stats, firmware update files, the ported Python
contract suite, Toasty for the web pages' reads (everything is sqlx for
now), Docker Compose.
