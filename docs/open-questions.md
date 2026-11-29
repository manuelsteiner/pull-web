# Open questions

The numbers are referenced from the other docs. Answered ones stay listed
with the answer, so the references keep working.

## Answered (26 Nov)

| | Question | Answer |
|---|---|---|
| Q1 | Axum outside or Topcoat for everything? | **Axum in front, Topcoat for the web pages.** First spike: Topcoat as Axum's fallback via `TowerService`; if that fails, Topcoat outside with the Axum routers mounted through `TowerRoute`. |
| Q2 | Sharing types with `pull-core` | **`pull-core` as a test dependency now; a shared `pull-proto` crate in pull-hub later**, in the hub release below. The pull-hub change gets approved when it comes. |
| Q3 | Toasty or sqlx? | **sqlx only, Toasty deferred (revised 27 Nov).** Planned 26 Nov as both (sqlx for schema and migrations, Toasty models on the same tables for the web pages). Not done: the pages only call `pull-service`, so Toasty would change nothing outside `pull-store`; it would mean a second definition of every table to keep in step with the migrations; and Toasty (0.11) still has breaking releases while Topcoat's "better Toasty integration" is open. Revisit when that integration lands or queries in `pull-store` become a burden. A swap stays cheap: only `pull-store` changes. |
| Q4 | When does the hub send `source` + `ended`? | **The next hub release after pull-web is live**, together with the pick post-back (Q6). The server accepts `stopped_by` from day one and for good. |
| Q5 | What is `ended`? | **`auto` \| `manual`**, from the hub's existing logic (`core/src/hub.rs` ~line 1000). Not `target`: the ShotStopper doesn't report why a run ended. |
| Q6 | Picks made on the hub? | **One shared pick per hub, last change wins.** The hub posts its swipe (`PUT /hub/pick`, same release as Q4). |
| Q7 | `brews` or `shots`? | **`brews` with a `method`**, all rows `espresso` for now; APIs and screens say "shot". |
| Q8 | Web sign-in | **Offer all: username + password, passkeys, and OIDC** (Pocket ID, once you set it up). |
| Q9 | Reachable from outside? | **No** for the hub, phone and web APIs; the phone is always on the VPN (you handle that). The MCP connector is the exception (Q25). |
| Q10 | Live Activity from the server? | **Result-only push.** |
| Q11 | Who makes the cutout? | **Not the server.** The right image comes from the phone, the web form or MCP; the server fits and stores it. |
| Q12 | Import or start empty? | **Start empty**, one new hub token. Import only if cheap, as a schema check. |
| Q13 | A bean correction overwrites a typed grind | **Leave hand-typed grind and dose alone** for corrections from the phone, web or MCP. The hub's own correction (swiping the bean on its done screen, which PATCHes the shot) still takes the new bean's defaults for fields nobody typed. |
| Q14 | Half or whole drops? | **Whole drops, 1–5.** The phone notes, guide and mockup follow it (pull-app, 26 Nov). |
| Q15 | Who owns the target weight? | **The bean only.** |
| Q16 | Where it runs | **Incus container for testing; later Docker Compose on a web VM.** |
| Q17 | Font | **Inter**, self-hosted. |
| Q18 | Shortcuts in the shot list | **Yes**, behind a `?` overlay. |
| Q19 | Repository | **`git init` now, no remote yet.** |
| Q20 | The phone's match window | **Identical `duration_ds`, start within 5 s.** |
| Q21 | The device reference | **`brews.device_id` → `devices`** (hubs, phones, and now MCP agents). |
| Q22 | Target weight right after a phone pick | **As proposed:** the phone reads FF11 before a phone start; waits up to 3 s if the hub is online, writes FF11 itself if not, after the board check on whether the hub keeps its ShotStopper connection while asleep. The hub posts a swipe when the carousel settles, at the latest at shot start. |
| Q23 | MCP tools | **As proposed, plus delete tools** (bag without shots, photo, unused roaster, shot as soft delete), marked destructive. |
| Q24 | MCP auth | **OAuth from the start**, so the claude.ai connector works (beans will mostly be added from the web). Proposal: pull-web is its own authorization server; sign-in through the usual methods, Pocket ID included. |
| Q25 | Exposing the MCP paths | **You handle it**, on the existing public host name with TLS. pull-web only has to work behind it: correct external URLs in the OAuth metadata (a `public_url` setting) and the path list in [mcp.md](mcp.md#exposure). |

## Open

None right now. The board check in Q22 (does the hub keep its ShotStopper
connection while asleep?) is the one thing to verify before building the
phone's FF11 write.

## Later (notes, not questions)

- **Grind suggestion per bean.** Open: how to tell a deliberate change
  (dialling in, taste) from drift; what counts as within margin; whether to
  suggest only finer/coarser or real clicks.
- **Export** of beans and shots (CSV, maybe Beanconqueror's format).

- **Firmware update files on the web** (built 27 Nov, Settings → Firmware): upload signed releases, see what
  each channel serves, promote dev to stable; maybe serve them from pull-web
  instead of the separate update host. The signing key stays off the server.
  See [web-frontend.md](web-frontend.md), "Later".
