# Decision: framework and database for pull-web

Status: **decided 2026-11-26**: option A (Axum in front, Topcoat for the web pages). Database layer: sqlx for the schema, migrations and every query; Toasty, planned for the web pages' reads on 26 Nov, is deferred (Q3, revised 27 Nov).

## Recommendation

**Rust, one process, three layers:**

1. **Plain crates for everything that matters:** domain rules, SQLite storage,
   image handling, push. No framework types in them.
2. **Axum on the outside** for the two machine-facing APIs: the unchanged hub
   API (`/hub/*`) and the new phone/web JSON API (`/api/v1/*`).
3. **Topcoat for the web frontend**, mounted into the same Axum server as the
   fallback service for every other path. This is where the playground is.

**SQLite** in WAL mode, with plain SQL migrations and queries through
**sqlx**. Toasty models for the web pages' simple reads were planned
(26 Nov) and deferred (27 Nov, Q3): the pages only call `pull-service`, so
they would gain nothing, and a second mapping of every table would have to
track the migrations. All of it sits behind `pull-store`'s functions, so
adding Toasty later only touches `pull-store`: callers never see sqlx types.

Short version of why: the hub contract is the one thing that must not break,
and it needs exact control over status codes, SSE framing and image bytes.
Axum is mature and does that with no surprises. Topcoat is the part you want
to learn, and the web UI is where its ideas (server-rendered pages, shards,
live regions, Rust-to-JS expressions) do the work. If a Topcoat release breaks
something, only pages break; the hub keeps syncing and the phone keeps working.

## What Topcoat is today (looked up 2026-11-26)

| | |
|---|---|
| Latest release | **0.12.1**, 2026-11-10 (0.12.0 the day before). 24 releases since 0.0.1 on 2026-07-14; a new minor every 1–3 weeks since 0.6. Edition 2024, `rust_version` 1.99. |
| Stability | README: "Early-stage and experimental. Expect breaking changes." All 14 roadmap items are unchecked, among them Authentication, Background jobs, Validations, Image resizing, "Docs for how to deploy Topcoat" and "Better Toasty integration". |
| Rendering | Server-rendered pages (`#[page]`, `#[component]`, `view!`). Interactivity through `$(...)` expressions translated from a subset of Rust to JavaScript (no Wasm, ~15 KB runtime), `#[shard]` (server re-render on argument change), `#[procedure]` (async server functions), `live!`/`emit!` regions over a WebSocket. htmx, Alpine AJAX and Datastar integrations as escape hatches. |
| Routing | Routes from the module tree (`module_router!`) or a manual router. Non-page routes return `Result<T>` with `T: IntoResponse`, e.g. `(StatusCode::CREATED, Json(user))`. Body extractors: `Json`, `Form`, `Bytes`, `Body`; 2 MiB default limit (`BodyLimit::max`). |
| Database | No built-in database layer. Toasty is a separate crate; the "better Toasty integration" item is open. The `toasty-todo` example and `demos/admin` show the pairing. |
| Auth | `session` module: session tokens with bring-your-own storage (you store the hash and expiry), login/logout lifecycle, sliding expiry, rotation. `cookie` module: signed, encrypted, prefixed cookies. No user model, no password or passkey handling, no sign-in form. |
| SSE / WebSocket | Feature `sse`: `Sse::new(stream)` of `Event`s with `.event()`, `.data()`, `.id()`, `KeepAlive`. No documented way to write a `retry:` line. Feature `websocket`. |
| Uploads / files | Feature `multipart` (`Multipart::next_field`, `field.bytes()`); `fs` (`public_dir`, `serve_dir`); `asset!` for hashed static assets. |
| Background jobs | None. Roadmap item. |
| Interop | Feature `tower`: `TowerRoute` mounts a tower service (e.g. an `axum::Router`) under a path, `StripPrefixLayer`, `TowerLayer`, and `TowerService::new(router)` to put Topcoat inside an outer Axum app as `fallback_service`. The docs' examples for this are marked "not tested". |
| Other | `mail`, `l10n`, `openapi`, `tailwind` (no Node), Topcoat UI components (shadcn-like, vendored with `topcoat ui`), a `topcoat` CLI with `dev` live reload. No test client documented (`Router::handle(request)` exists). |
| Reported pain points | Expression-translation bugs (early `return` inside `if` compiled wrong, `break`/`continue` in `if` gives a JS syntax error, `NaN` becomes `null`); page and layout guards do not run for direct shard requests, so authorization has to sit in every shard; broadcast is in-process only (fine for one server). |

Toasty, for completeness: **0.11.0** (2026-09-25), roughly one breaking
release every 2–3 weeks since March. SQLite driver on `rusqlite`, WAL
configurable, serializable transactions only, its own migration CLI
(`toasty migrate generate/apply`, diffing model snapshots, embeddable with
`embed_migrations!`). Timestamps only through `jiff` (stored as ISO text on
SQLite). I found no aggregate / `GROUP BY` support in its docs; a typed raw
SQL escape hatch exists since 0.7.

Sources are at the end of this file.

## Options weighed

### A. Axum shell + Topcoat web UI + plain crates (recommended)

- **Hub contract:** Axum gives exact control: `201` vs `200` vs `409`,
  `retry: 3000` and `: ping` lines in the SSE stream, PNG bytes with cache
  headers, in-process tests with `tower::ServiceExt::oneshot`.
- **Type sharing:** full. The server can use `pull-core` as a dev-dependency
  and test itself against the firmware's own serializer and parsers (see
  [architecture.md](architecture.md#contract-tests)).
- **Playground:** the whole web UI is Topcoat. That is most of the surface
  where its ideas show.
- **Risk:** the Axum/Topcoat seam (`TowerService`) is documented but its
  examples are untested. First spike, half a day. Two fallbacks, both
  keeping the crates unchanged: Topcoat outside with the Axum routers mounted
  through `TowerRoute`, or two processes behind a reverse proxy.
- **Cost:** two web stacks to know. Small in practice, because the Axum part
  is a dozen thin handlers over the service layer.

### B. Topcoat for everything

The purest playground. Topcoat can return `(StatusCode, Json<T>)` and SSE
events, so most of the hub API fits. What does not fit cleanly today:

- the `retry: 3000` line (the hub's parser ignores it, so it is cosmetic, but
  it is in the contract),
- the 10-minute stream end and the 15 s ping comment format (doable by hand in
  the stream, undocumented),
- a test client for in-process contract tests.

Every Topcoat upgrade would then touch the hub path, which is the one path
where a regression shows up as "my shots stopped syncing" days later. Not
worth it for a seam that costs one `fallback_service` call.

### C. Go: net/http + sqlc + SQLite + templ/htmx (or a SPA)

- **For:** the most boring option in the good sense. Go 1.22+ routing, SSE is
  a `Flusher` loop, `modernc.org/sqlite` needs no cgo, sqlc gives typed
  queries from plain SQL, templ + htmx makes a fast server-rendered UI,
  `sideshow/apns2` is a mature APNs client. One static binary, small memory,
  great on a home server.
- **Against:** no type sharing with `pull-core`. The shot id format, the
  `stopped_by` values, the state JSON, the POSIX TZ rule check and the bag
  image fitting would be written twice. The contract tests would catch drift,
  but only after it happens. It matters for the planned `source` + `ended`
  change to the hub's shot body, where one shared definition would keep the
  hub, the phone and the server from drifting. Image encoding is weaker too: `x/image` decodes WebP but
  there is no pure-Go WebP encoder (PNG is fine, and PNG is what the hub
  needs).
- **Learning:** new language if you don't write Go already; a different kind of
  learning than Topcoat.

Pick Go if you want the server to be a finished appliance you never think
about. You said you want a playground, so it is second.

### D. Axum + maud/askama + htmx (no Topcoat)

Option A with the Topcoat layer swapped for server-rendered templates and
htmx. Mature, fully Rust, type sharing intact, nothing pre-1.0 that matters.
It is the **fallback if Topcoat gets in the way**: because the UI calls the
same service layer, swapping A's `pull-ui` crate for this costs the pages and
nothing else. Not the first choice only because it teaches you less.

### E. Stay on PocketBase longer

- **For:** zero work today. Admin UI, auth, file fields with thumbnails,
  realtime subscriptions, a records API the phone could use tomorrow.
- **Against:** the domain logic lives in goja JS hooks with no types and no
  sharing; every PocketBase-shaped phone call (`/api/collections/shots/records`)
  is a contract you would have to keep or break when moving. The phone app is
  not built yet, so this is the cheapest moment to give it its own API.
- **Use it as:** the reference implementation. Its tests define the hub
  contract, and it keeps running until pull-web passes them.

## Scorecard

1 = poor, 5 = best for this project.

| Criterion | A: Axum + Topcoat UI | B: Topcoat only | C: Go | D: Axum + htmx | E: PocketBase |
|---|---|---|---|---|---|
| Single user, ~5 shots/day, small server | 5 | 5 | 5 | 5 | 5 |
| Hub contract unchanged, testable | 5 | 3 | 4 | 5 | 5 (it is the contract) |
| Types shared with `pull-core` | 5 | 5 | 1 | 5 | 1 |
| Room for the phone API | 5 | 4 | 5 | 5 | 3 |
| APNs push | 4 (in-process task) | 4 | 5 (apns2) | 4 | 2 |
| Images (cutouts, thumbnails) | 4 (`image` crate) | 4 | 3 | 4 | 4 (built-in thumbs) |
| Backups | 5 | 5 | 5 | 5 | 4 |
| Upgrade risk | 3 | 2 | 5 | 5 | 4 |
| Fun / learning | 5 | 5 | 3 | 3 | 1 |

All five handle the load trivially. The real differences are type sharing,
contract control, upgrade risk and fun, and A is the only one that scores well
on all four.

## Rules that keep the playground safe

- **Pin exactly:** `topcoat = "=0.12.1"` (and `toasty` if used). Upgrade on
  purpose, one minor at a time, read the changelog, run the contract tests.
- **Domain logic never imports Topcoat or Axum.** Grind carry-over, dose
  defaults, the state version, the `stopped_by` mapping, matching a shot for a phone rating: all in `pull-domain`, with
  unit tests.
- **Authorization in the service layer**, not in page guards (shard requests
  skip layout guards, see above).
- **The hub contract tests run on every change**, and they run the firmware's
  own `pull-core` code against the server.
- **Cut over only after the dev board** has synced against pull-web for a
  while, with PocketBase still available to switch back.

## Sources

- [tokio-rs/topcoat README](https://github.com/tokio-rs/topcoat) and [llms.txt](https://raw.githubusercontent.com/tokio-rs/topcoat/main/llms.txt)
- [docs.rs: topcoat 0.12.1](https://docs.rs/topcoat/latest/topcoat/), [topcoat-router](https://docs.rs/topcoat-router/latest/topcoat_router/)
- [crates.io API: topcoat versions](https://crates.io/api/v1/crates/topcoat)
- Topcoat router docs: [sse.md](https://raw.githubusercontent.com/tokio-rs/topcoat/main/docs/router/content/sse.md), [multipart.md](https://raw.githubusercontent.com/tokio-rs/topcoat/main/docs/router/content/multipart.md), [tower.md](https://raw.githubusercontent.com/tokio-rs/topcoat/main/docs/router/tower.md)
- [Announcing Topcoat (Tokio blog, 2026-07-22)](https://tokio.rs/blog/2026-07-22-announcing-topcoat)
- [InfoQ, 2026-11](https://infoq.com/news/2026/11/topcoat-rust-framework), [LogRocket: Building with Topcoat](https://blog.logrocket.com/building-with-topcoat-the-rust-framework-that-skips-webassembly-entirely/), [Botmonster](https://botmonster.com/web-dev/topcoat-rust-full-stack-web-framework/), [The Register](https://www.theregister.com/a/5306470)
- [tokio-rs/toasty](https://github.com/tokio-rs/toasty), [releases](https://github.com/tokio-rs/toasty/releases), [crates.io API](https://crates.io/api/v1/crates/toasty), [SQLite guide](https://tokio-rs.github.io/toasty/nightly/guide/sqlite.html), [schema management](https://tokio-rs.github.io/toasty/nightly/guide/schema-management.html)

Versions of Axum, sqlx, `image` and an APNs crate are not looked up here; pin
whatever is current when the workspace is scaffolded.
