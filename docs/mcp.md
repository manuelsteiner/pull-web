# MCP server

Status: **proposal** (asked for 26 Nov). An MCP server built into
pull-web, so an assistant can manage PULL's data. The main job: **adding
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
- **Auth**: a bearer token for a device of kind `agent` (the same `devices`
  table and token format as hubs and phones), created on the web's Devices
  page and revocable there. That works for Claude Code and any client that
  can send a header. A claude.ai connector needs OAuth instead; with Pocket
  ID as the identity provider, pull-web can act as the OAuth resource server
  and Pocket ID as the authorization server, if Pocket ID supports what
  those clients need (dynamic client registration). Q24.
- **Reachable** like the web UI: through the reverse proxy, on the VPN.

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
| `create_bean` | name, origin line, roaster, target, dose, roast date, bag size, URL, note | the description carries the rules: the name is what's on the bag, without the roaster; the origin line is short (fits the hub, ~26 characters, e.g. "Ethiopia, natural"); target and dose default to the last bag of the same coffee, else 36 g / 18 g |
| `update_bean` | any of the above | |
| `rebuy_bean` | copy a bag as a new one with a new roast date | Beanconqueror's "Repeat" |
| `archive_bean` | mark a bag finished | not destructive, reversible |
| `add_bean_photo` | from an `image_url` (the server downloads it) or base64 bytes | server-side fetch: http(s) only, no private or loopback addresses, 10 MB, JPEG/PNG/WebP only |
| `set_bean_cutout` | the hub cutout, from a URL or bytes | must be PNG/WebP; the result says whether it has transparency, and gives the hub-fitted size |
| `preview_bean_on_hub` | returns the hub's view as an image: the bag in the 132 × 112 slot, name and origin as the hub would cut them | lets the assistant check its own work |

No `delete_bean` tool: deleting stays on the web, behind a confirmation.

### Shots

| Tool | Does |
|---|---|
| `list_shots` | newest first; filter by bean or date range |
| `get_shot` | one shot |
| `update_shot` | rating, note, grind, dose, bean correction (same rules as the phone and web) |
| `shot_stats` | per bag: shots, mean time, mean ratio, ratings, grinds over the days since roast (later, with the stats page) |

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
  an `agent` token can't use the hub or phone APIs.
- Writes are logged with the device (`agent`) in the change feed, so the web
  shows "added by assistant".
- Image downloads: size and type checked before decoding, redirects
  limited, private address ranges refused (no fetching from the home LAN).
- Text from shop pages is data. Tool descriptions say so; the server stores
  it as plain text and never treats it as anything else.
