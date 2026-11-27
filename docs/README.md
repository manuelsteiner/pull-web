# pull-web: design and decision documents

The server and web frontend for PULL, to replace the PocketBase backend in
`pull-hub/backend`. Documents only, no code yet.

| File | What |
|---|---|
| [decision.md](decision.md) | Framework weigh-in: Topcoat (state as of 2026-11-26), Go, Axum + htmx, staying on PocketBase. Recommendation and scorecard. |
| [architecture.md](architecture.md) | Process, crates, how the hub API, phone API and web UI sit side by side, auth, events, files, migrations, backups, deployment, contract tests, cutover. |
| [data-model.md](data-model.md) | SQLite schema from the Beanconqueror-based decisions and today's PocketBase collections, plus what the phone needs; who saves a shot, `source` + `ended`. |
| [api.md](api.md) | The unchanged hub API as pull-web implements it, and a sketch of `/api/v1` for the phone and the browser. |
| [web-frontend.md](web-frontend.md) | What the web UI does first and how it is built in Topcoat. |
| [mcp.md](mcp.md) | The MCP server for assistants: adding beans from a shop link or a photo, editing shots, the pick. |
| [open-questions.md](open-questions.md) | Decisions left to you, each with a suggestion. |
| [../design/](../design/README.md) | The web design guide: tokens, type, motion, components, layout, accessibility. |

## The decision in five lines

1. One Rust binary on SQLite: **Axum** serves the hub API and the new JSON
   API, **Topcoat** (pinned `=0.12.1`) serves the web pages as Axum's
   fallback. sqlx owns the schema and every query (Toasty deferred, 27 Nov).
   Decided 26 Nov.
2. All coffee logic in plain crates (`pull-domain`, `pull-store`,
   `pull-media`, `pull-service`); framework code stays thin.
3. Today's hub works unchanged: same routes, statuses and id formats;
   contract tests run the hub's own `pull-core` code against the server, plus
   the ported Python suite. Start empty with one new hub token.
4. Whoever starts a shot saves it. Shots record `source` and `ended`
   (`auto` | `manual`); one shared bean pick per hub, last change wins. The
   next hub release sends `source` + `ended` and posts its swipes
   (`PUT /hub/pick`); until then the server maps the old `stopped_by`.
5. Web UI first: bags with photos, cutouts and a hub preview; shot history
   with in-place editing; an MCP server so an assistant can add bags. Stats
   and firmware update files later.
