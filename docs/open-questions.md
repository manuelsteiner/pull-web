# Open questions

The numbers are referenced from the other docs. Answered ones stay listed
with the answer, so the references keep working.

## Answered (26 Nov)

| | Question | Answer |
|---|---|---|
| Q1 | Axum outside or Topcoat for everything? | **Axum in front, Topcoat for the web pages.** First spike: Topcoat as Axum's fallback via `TowerService`; if that fails, Topcoat outside with the Axum routers mounted through `TowerRoute`. |
| Q2 | Sharing types with `pull-core` | **`pull-core` as a test dependency now; a shared `pull-proto` crate in pull-hub later**, in the hub release below. The pull-hub change gets approved when it comes. |
| Q3 | Toasty or sqlx? | **Both: sqlx owns schema and migrations, Toasty maps onto the same tables for the web pages.** Easy to swap later either way: both sit behind `pull-store`'s functions, so only `pull-store` changes. |
| Q4 | When does the hub send `source` + `ended`? | **The next hub release after pull-web is live**, together with the pick post-back (Q6). The server accepts `stopped_by` from day one and for good. |
| Q5 | What is `ended`? | **`auto` \| `manual`**, from the hub's existing logic (`core/src/hub.rs` ~line 1000). Not `target`: the ShotStopper doesn't report why a run ended. |
| Q6 | Picks made on the hub? | **One shared pick per hub, last change wins.** The hub posts its swipe (`PUT /hub/pick`, same release as Q4). |
| Q7 | `brews` or `shots`? | **`brews` with a `method`**, all rows `espresso` for now; APIs and screens say "shot". |
| Q8 | Web sign-in | **Offer all: username + password, passkeys, and OIDC** (Pocket ID, once you set it up). |
| Q9 | Reachable from outside? | **No.** The phone is always on the VPN; you handle that. |
| Q10 | Live Activity from the server? | **Result-only push.** |
| Q11 | Who makes the cutout? | **Not the server.** The right image comes from the phone, the web form or MCP; the server fits and stores it. |
| Q12 | Import or start empty? | **Start empty**, one new hub token. Import only if cheap, as a schema check. |
| Q13 | A bean correction overwrites a typed grind | **Leave hand-typed grind and dose alone** for corrections from the phone, web or MCP. The hub's own correction (swiping the bean on its done screen, which PATCHes the shot) still takes the new bean's defaults for fields nobody typed. |
| Q14 | Half or whole drops? | **Whole drops, 1–5.** (Read from "full?"; say if you meant otherwise.) The phone guide and mockup still show half drops and should follow. |
| Q15 | Who owns the target weight? | **The bean only.** |
| Q16 | Where it runs | **Incus container for testing; later Docker Compose on a web VM.** |
| Q17 | Font | **Inter**, self-hosted. |
| Q18 | Shortcuts in the shot list | **Yes**, behind a `?` overlay. |
| Q19 | Repository | **`git init` now, no remote yet.** |
| Q20 | The phone's match window | **Identical `duration_ds`, start within 5 s.** |
| Q21 | The device reference | **`brews.device_id` → `devices`** (hubs, phones, and now MCP agents). |

## Open

**Q22. How the phone knows the hub applied a new pick.** Proposal
([api.md](api.md#when-a-phone-start-can-use-the-new-target)): before a
remote start the phone reads FF11 itself and compares it with the pick's
target. Hub online: it re-reads for up to 3 s ("Setting 40 g…"), then
refuses in amber. Hub not online: the phone writes FF11 itself (today's hub
re-reads FF11 on every connect). To check on the board first: whether the
hub keeps its ShotStopper connection while asleep. Also confirm when the hub
posts a swipe (when the carousel settles, at the latest at shot start).

**Q23. MCP tools** ([mcp.md](mcp.md)): is the tool list right? Bean tools
first (find/create roaster, create/update/rebuy/archive bean, add photo by
URL, set cutout, hub preview), then shots and the pick. No delete tools.

**Q24. MCP auth.** A bearer token per assistant works with Claude Code and
similar clients. claude.ai's connectors want OAuth; with Pocket ID as the
authorization server that could work if Pocket ID supports dynamic client
registration (not checked). Start with tokens, add OAuth when you want the
connector?

## Later (notes, not questions)

- **Firmware update files on the web**: upload signed releases, see what
  each channel serves, promote dev to stable; maybe serve them from pull-web
  instead of the separate update host. The signing key stays off the server.
  See [web-frontend.md](web-frontend.md), "Later".
