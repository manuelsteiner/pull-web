# MCP server

Status: **built** (26 Nov), crate `pull-mcp` on rmcp 3.11.0 (pinned), with
OAuth in `pull-service` (`oauth.rs`) and `pull-http` (`oauth.rs`); tested end
to end in `crates/pull-http/tests/mcp_oauth.rs`. Not yet tried against the
real claude.ai connector. Differences from the proposal below are listed in
[As built](#as-built). An MCP server built into pull-web, so an assistant can manage PULL's data. The main job: **adding
beans**. You paste a shop link or a photo of the bag, and the assistant fills
in the bag, the roaster and the images.

## Shape

- **In the same process**, at `/mcp`, with the Streamable HTTP transport.
  The official Rust SDK, `rmcp`, has a `transport-streamable-http-server`
  feature whose `StreamableHttpService` is a tower service, so it mounts into
  the Axum router next to `/hub` and `/api/v1`. Pin the version when the
  workspace is scaffolded (docs.rs shows rmcp 3.x as of 2026-11-26; check
  crates.io then).
- **A thin adapter, like the other front doors:** a crate `pull-mcp` whose
  tools call `pull-service`. The same rules, validation and events as the
  web and the phone. An MCP edit shows up live on the web and the phone.
- **Auth: OAuth from the start** (decided 26 Nov, Q24), so the claude.ai
  connector works on the web and on the phone's Claude app. Details below.
- **Reachable from the internet, at least partly.** claude.ai connects to
  remote MCP servers from Anthropic's cloud, not from your browser, so the
  connector can't reach a server that is only on the LAN or the VPN. See
  [Exposure](#exposure); this changes the Q9 answer for the MCP paths.

## Tools

Named for what they do, with MCP tool annotations (`readOnlyHint`,
`destructiveHint`, `idempotentHint`) set honestly. Inputs and outputs use
the API's units (whole grams for targets, tenths for dose and yield, Unix
seconds), but the descriptions tell the model in plain words ("dose_dg is
grams in, in tenths: 18.5 g is 185").

### Beans (the main use)

| Tool | Does | Notes |
|---|---|---|
| `list_beans` | Bags, filter `archived`, `roaster`, `name` | read-only |
| `get_bean` | One bag with roaster, photos, cutout, shot count, last grind | read-only |
| `find_roaster` / `create_roaster` | Look up by name (case-insensitive, fuzzy), create with name and URL | prevents "SQR" vs "SQR Coffee" duplicates: the description says to search first |
| `create_bean` | name, origin line, roaster, target, dose, roast date, bag size, URL, note, flavour notes (`aromatics`, the shop's tasting notes), origin details (country, region, farm, producer, variety, processing, elevation), roast type, decaf, price, cup score, the owner's rating; `origin` only when "country, processing" doesn't fit the hub | the description carries the rules: the name is what's on the bag, without the roaster; the origin line is short (fits the hub, ~26 characters, e.g. "Ethiopia, natural"); target and dose default to the last bag of the same coffee, else 36 g / 18 g |
| `update_bean` | any of the above, plus roast level, resting window and `freeze` (`["frozen"]` still in the freezer, `["frozen", "thawed"]`, `[]` never) | beans report `freeze` `{from, until, days}`; `rest` reads "Frozen" while in the freezer, and freezer days don't count towards the window |
| `rebuy_bean` | copy a bag (photos and cutout too) as a new one with a new roast date | Beanconqueror's "Repeat" |
| `archive_bean` | mark a bag finished | not destructive, reversible |
| `add_bean_photo` | from an `image_url` (the server downloads it) or base64 bytes | server-side fetch: http(s) only, no private or loopback addresses, 10 MB, JPEG/PNG/WebP only |
| `set_bean_cutout` | the hub cutout, from a URL or bytes | must be PNG/WebP; the result says whether it has transparency, and gives the hub-fitted size |
| `preview_bean_on_hub` | returns the hub's view as an image: the bag in the 132 × 112 slot, name and origin as the hub would cut them | lets the assistant check its own work |
| `delete_bean` | delete a bag | only a bag without shots; with shots it fails with "archive it instead" (same rule as the API, so no history disappears). `destructiveHint: true` |
| `delete_bean_photo` | remove one photo | `destructiveHint: true` |
| `delete_roaster` | remove a roaster no bag uses | `destructiveHint: true` |

Delete tools are in (decided 26 Nov, Q23). Their descriptions tell the model
to confirm with you first and to name what will be deleted; clients that
honour `destructiveHint` ask anyway.

### Shots

| Tool | Does |
|---|---|
| `list_shots` | newest first; filter by bean or date range |
| `get_shot` | one shot |
| `update_shot` | rating, note, grind, grinder, dose, puck prep, bean correction, `boiler_c` `{current, target}` (replaces both parts, null clears; each 0–150 °C, rounded to 0.1) — same rules as the phone and web |
| `delete_shot` | soft delete (the web can undo it for a while); `destructiveHint: true` |
| `shot_stats` | per bag: shots, mean time, mean ratio, ratings, grinds over the days since roast (later, with the stats page) |

### Filter brews (built 15 Dec)

| Tool | Does |
|---|---|
| `list_brews` | shots and filter brews, newest first; `mode` all, pull or brew; by bag or brewer |
| `get_brew` | one shot or filter brew |
| `update_brew` | a filter brew: rating, note, grind, grinder, dose, water, beverage, temperature, bag, brewer, method, recipe, prep |
| `delete_brew` | soft delete; `destructiveHint: true` |
| `list_brewers` / `create_brewer` / `update_brewer` | the brewers and their method; archive instead of delete |
| `list_recipes` / `save_recipe` / `delete_recipe` | free-text recipes; a line starting with a time is a cue. `save_recipe` adds without `id`, changes with one. No recipe list ships: the assistant fills them on request |
| `set_prep_tool_mode` | espresso, filter or both; `list_prep_tools` shows `mode` |

### Hubs

| Tool | Does |
|---|---|
| `list_hubs` | name, online, last seen, current pick |
| `pick_bean` | set the shared pick for a hub (last change wins, like the phone) |

### Resources and prompts

- Resource `pull://beans/active`: the bags on the hub, for context.
- Prompt `add-bean`: "Add this bag to PULL" with a URL or image argument.
  It walks the model through: find or create the roaster, fill the bag
  fields, add the shop photos, set a cutout if one is available, show the
  hub preview, and ask before saving when something is a guess (roast date,
  bag size).

## OAuth

The MCP authorization spec (2025-11-25): the MCP server is an OAuth 2.1
resource server and advertises its authorization server through Protected
Resource Metadata (RFC 9728); clients register by Client ID Metadata
Documents, with Dynamic Client Registration as the fallback. Claude's
connectors support DCR, use the redirect `https://claude.ai/api/mcp/auth_callback`
(and the `claude.com` one), and also accept a manually entered client id and
secret for servers without DCR.

**Proposal: pull-web is its own authorization server.**

- Endpoints: `/.well-known/oauth-protected-resource` (for `/mcp`),
  `/.well-known/oauth-authorization-server`, `/oauth/authorize`,
  `/oauth/token`, `/oauth/register` (DCR). Client ID Metadata Documents
  accepted too (the server fetches the client's metadata URL, with the same
  safeguards as image downloads).
- Authorization code flow with PKCE (S256 only), short-lived access tokens
  (1 h) bound to the `/mcp` resource (`resource` parameter, RFC 8707),
  rotating refresh tokens (30 days). Tokens stored as hashes.
- `/oauth/authorize` uses the normal sign-in (password, passkey, or Pocket ID
  through OIDC), then a consent page in the PULL design: "Claude wants to
  manage your beans and shots", Allow / Cancel.
- Each approved client becomes a device of kind `agent` on the Devices page
  (name from its registration, e.g. "Claude"), with last use and Revoke.
  Revoking kills its refresh and access tokens.
- `401` from `/mcp` carries `WWW-Authenticate: Bearer resource_metadata=…`
  so clients find the metadata.
- Claude Code and other local clients use the same OAuth flow; a static
  token per agent stays available on the Devices page for scripts.

Why not Pocket ID as the authorization server: it would have to support DCR
or Client ID Metadata Documents and audience-bound tokens for this resource;
I haven't verified that it does. With pull-web as the authorization server,
Pocket ID still plays its part as the sign-in at `/oauth/authorize`, and
the connector doesn't depend on Pocket ID's feature set. Implementation:
OAuth helper crates for the server side are thin in Rust; the subset above
(code + PKCE, refresh, DCR, metadata) is small enough to write in
`pull-service` with tests against the spec, or with a library chosen at
scaffold time.

Known rough edges, from user reports on Anthropic's connector issue tracker
(not confirmed bugs): flows that registered fine but never called the token
endpoint, or never sent the token afterwards. Test with the real connector
early.

## Exposure

The claude.ai connector needs these reachable from Anthropic's cloud:
`/mcp`, `/oauth/token`, `/oauth/register`, `/.well-known/oauth-*`, and (for
DCR/CIMD) the authorization server's metadata. `/oauth/authorize` and the
sign-in page are opened in *your* browser, so they only need to be
reachable from where you are (on the VPN, that's already fine; from a
browser outside it, they'd need to be public too).

Proposal:
- A public host name on the reverse proxy that **only** routes the paths
  above (plus `/oauth/authorize` and `/login` if you want to approve from
  outside the VPN). Everything else (`/hub`, `/api/v1`, the web pages,
  `/files`) answers `404` on that name and stays LAN/VPN only.
- Rate limits and failed-login delays on the public paths; HTTPS only.
- Or a tunnel (e.g. Cloudflare Tunnel) that publishes only those paths
  without opening a port.
Decided 26 Nov (Q25): you set this up on the existing public host name,
which already has TLS. pull-web needs a `public_url` setting so the OAuth
metadata and `WWW-Authenticate` header carry the external URLs, and it
trusts `X-Forwarded-*` only from the proxy.

## The bean flow, step by step

1. You give the assistant a product page or a bag photo.
2. It reads the page itself (its own web tool), or the photo.
3. `find_roaster` → `create_roaster` if needed.
4. `create_bean` with what it found; a short origin line; no roaster in the
   name.
5. `add_bean_photo` with the shop images (by URL, so they don't pass through
   the model).
6. If it has a cutout (from the phone, or an image that already has a
   transparent background), `set_bean_cutout`; otherwise it says the cutout
   is still missing. Making cutouts stays with the phone or the web form
   (decided, Q11).
7. `preview_bean_on_hub`, and it tells you what it saved.

## Safety

- Single user, but tools still go through `pull-service`'s authorization:
  an `agent` token can't use the hub or phone APIs, and OAuth access tokens
  are only valid for the `/mcp` resource.
- Writes are logged with the device (`agent`) in the change feed, so the web
  shows "added by assistant".
- Image downloads: size and type checked before decoding, redirects
  limited, private address ranges refused (no fetching from the home LAN).
- Text from shop pages is data. Tool descriptions say so; the server stores
  it as plain text and never treats it as anything else.

## As built

- **Stateless Streamable HTTP** with JSON responses: no sessions, so a
  restart never strands a client. The Host check is off because every
  request carries a bearer token.
- **Grams with decimals** in tool inputs and outputs (`dose_g: 18.5`,
  `time_s`), not tenths: models get decimal grams right more reliably. The
  target stays whole grams. Dates come out as `YYYY-MM-DD HH:MM` in the web's
  time zone.
- **No resources or prompts yet.** The add-a-bag walkthrough is in the
  server instructions every client reads at `initialize`.
- `update_roaster` exists next to `create_roaster`. `shot_stats` waits for
  the stats page; `list_shots` pages with `before_id` instead of dates.
- `preview_bean_on_hub` returns the hub-fitted cutout PNG plus the text and
  warnings (long origin, no cutout, no transparency), not a rendered screen.
- **OAuth:** DCR (`none`, `client_secret_post`, `client_secret_basic`) and
  Client ID Metadata Documents (public clients); PKCE S256 required; codes
  live 2 minutes and work once; access tokens 1 h bound to `<base>/mcp`;
  refresh tokens 30 days, rotated on use. Redirect URIs: https, or http on
  loopback (any port). At most 50 registrations wait for approval; ones
  never approved go after a day.
- The consent page is `/oauth/authorize` in the web UI; signing in from
  there comes back to it (`/login?next=`).
- Each approved client is an `agent` device under Settings → Phones and
  assistants; Revoke deletes its tokens. Settings also shows the connector
  URL to paste into Claude.
- `--public-url` / `PULL_PUBLIC_URL` sets the external base URL for the
  metadata and `WWW-Authenticate`. Without it the request's Host over plain
  http is used (LAN testing). `X-Forwarded-*` headers are not read.
- Rate limits on the public paths (27 Nov): wrong passwords (web, app and the consent page) and wrong pairing codes are cut off after 20 in 15 minutes (`429`), a wrong password costs a second, pending client registrations are capped, and passkey and single sign-on flows in progress are bounded.
