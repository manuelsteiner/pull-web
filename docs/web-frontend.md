# Web frontend

Status: **proposal**. Built with Topcoat (see [decision.md](decision.md)),
calling `pull-service` directly. The visual rules are in
[../design/](../design/README.md).

## What it is for

The hub is for pulling shots; the phone (if built) is for the shot you just
pulled. The web UI is for **everything that needs a keyboard, a big screen
or a file**: bags with photos and cutouts, editing history, and later
looking at it. It replaces the PocketBase admin UI.

## First version, in this order

### 1. Beans (bags)

- **List**: cards for the bags on the hub (not archived), newest first,
  then a collapsed "Archived" section. A card: cover photo (or cutout on the
  card colour), name, roaster, "17 days off roast · 6 shots left", target
  ("40 g"), last grind.
- **Add / edit**: name, origin line (with a live preview of how the hub
  shows name + origin, truncated where the hub would), roaster (pick or
  type a new one), target, dose, roast date, bag size, URL, note.
- **Photos**: drag and drop or file picker, up to 10, reorder by drag (first
  is the cover), delete. Upload progress per file.
- **Cutout**: upload a transparent PNG/WebP. Shown on a **hub preview**: a
  368 × 448 rounded rectangle in the hub's palette with the bag in the
  132 × 112 slot, dark and light side by side, exactly as the hub fits it
  (using the server's `hub` variant, not a CSS approximation). Warn in the
  hint line (muted, not amber) when the image has no transparency.
- **Rebuy**: "New bag" on a card copies it with today's date as roast date
  and archives nothing; a second action "Finish bag" archives the old one.
  The two stay separate because sometimes both bags are open.
- **Roasters**: inline in the bean form; a small Roasters page for renames
  and URLs.

### 2. Shots

- **History**: grouped by day ("Today", "Yesterday", "Mon 23 Nov"), one row
  per shot: time of day, bean, "36.2 g · 28.6 s · 1:2.0 · grind 2.5",
  rating drops if rated. Filter by bean (from a bean card: "Shots").
  Infinite scroll by cursor.
- **New rows appear live** when the hub uploads (Topcoat `live!` region fed
  by `shot.created`), with the spec's rise (6 px, 600 ms) and nothing else.
- **Edit in place**: click a row to open it in a side panel (desktop) or a
  sheet (phone width): bean (correction), dose, grind, rating drops, note.
  Saves per field on blur / Enter; a green check + "Saved" in the panel
  header when the server confirms. Keyboard: `j`/`k` to move between shots,
  `1`–`5` to rate, `0` to clear, `e` to edit grind.
- **Rate in place** (built 14 Dec): the shot page and the bag page show
  five drops (faint when not rated) next to the date / in the Rating row.
  Tap one to rate, tap the set one again to clear. Each drop is a submit
  button posting `rating` (0 clears) to `/brews/{id}/rating` or
  `/beans/{id}/rating`; with JS the drops repaint at once, the post runs in
  the background, the tapped drop pops, a short "✓ Saved" appears to their
  left, and a failed save puts the old value back. Hovering previews the
  value. The edit and add forms keep their own drop field.
- **Add a shot by hand**: for the case nobody saved (a paddle shot while
  the hub was unplugged): time, yield, bean, and the usual fields.
- **Delete** with undo (soft delete, 10 s toast).
- **Big numbers** at the top of a bean, a shot and a filter brew: the same
  `.figures` row, three equal columns set apart by space, no vertical
  lines; one size; a dim line under a value only on shots and brews.
- **Pictures** of brewers, machines, prep tools, grinders and kettles: our own drawings, one set
  of shapes and tones for light and dark (design/pictures/pictures.py; the app
  gets the same as SVGs). 48 px in the lists, 88 px by the title. Automatic
  picks by the longest word that fits the name, then the note or model, then
  the brew method (`pull_domain::pictures`); on an add or edit page
  the drawing by the title has a pencil and opens the set to override it (a
  popover, a sheet on the phone), and follows the name while it's typed. A
  page that only shows the thing has no pencil. The same pencil on a bag's
  edit page: the cutout is the button that replaces it, the cover photo opens
  the photos to pick another.
- **Dial-in** on a bean compares within one setup: a grinder for shots; a
  brewer, recipe and grinder for filter brews. With more than one, a chip
  right of the heading (under it on the phone) names what differs and picks
  the chart; it opens on the setup last used that has two brews or more. The
  server groups, names and picks them (`bean_stats`), so the app shows the
  same.
- **Compare** (built 29 Nov): this shot against another, weight and flow
  overlaid, then a table of the numbers (This, Other, Difference) and a
  Setup list for the words (puck prep, grinder, grind, pre-brew, bean).
  The Difference reads left to right, from this shot to the other: other
  minus this (this 36.0 g, other 38.5 g → "+2.5 g"); "same" when equal.

### 3. Hubs and devices

- Hubs: name, last seen, firmware, time zone (a city picker that fills the
  POSIX rule, plus a raw field), the current shared pick (also when it was swiped on the hub) with "Pick for next shot".
- Add a hub: shows the token once, with copy button.
- Phones: pair (QR code), list, revoke.
- Sign-in: password change, passkeys (add, rename, remove), OIDC provider
  (e.g. Pocket ID: issuer, client id, test sign-in).
- Assistants (MCP): create a token for an `agent` device, list, revoke;
  shows the `/mcp` URL to paste into the client.

### 4. Beans through an assistant

The MCP server ([mcp.md](mcp.md)) makes "add this bag" a sentence instead
of a form. The web shows what an assistant added ("added by assistant" in
the bean's history) and is where you fix it.

### 5. Later

- **Firmware updates** (built 27 Nov: Settings → Firmware; pull-web serves
  the files itself, see api.md → Update host). The note as written: manage the signed update
  files for the hub and the ShotStopper on the web: upload a release made by
  `tools/ota-release.sh` (the `.bin` and its signed `manifest.json`), see
  which build each channel serves (`hub/`, `hub/dev/`, `shotstopper/`), and
  promote a dev build to stable by copying it. Maybe later pull-web also
  *serves* them, replacing the separate update host. Constraints to keep:
  - The signing key never comes to the server. Releases are signed on your
    machine; the server only stores and serves them, and the devices check
    the signature, so a compromised server still can't install anything.
  - Upload the `.bin` first, the manifest last; serve with `Content-Length`.
  - The ShotStopper fetches over HTTPS with only the Let's Encrypt roots
    pinned (HTTP as fallback), and the hub uses its update host setting, so
    serving them from pull-web needs a Let's Encrypt certificate on a name
    the devices can reach from the Wi-Fi.
  - The hub's `/hub/state` could then hand out the update host through the
    planned backend settings.
- **Stats**, from the hub thread's wish list: a bag across the days since
  roast (time, ratio, rating per day), grind vs. time per bag, "how does this
  coffee compare to its last bag". Charts in the same palette: crema is not
  a chart colour (it means "running"); series use text/muted/hairline
  tones, with green and amber kept for their meanings.
- **Export / import**: JSON of everything; a Beanconqueror import.
- **Filter brews** (AeroPress, pour-over) once `method` is used.
- **Hub settings** from the backend (update host, brightness, sleep), when
  the hub reads them.

## Pages

| Path | Page |
|---|---|
| `/` | Beans (the default page; history is one click away) |
| `/beans/new`, `/beans/{id}` | Bean editor |
| `/brews`, `/brews?mode=espresso&bean={id}`, `/brews/{id}` | History of shots and filter brews; one brew |
| `/roasters` | Roasters |
| `/hubs`, `/devices` | Hubs; phones, assistants (MCP), sign-in methods |
| `/login` | Sign-in: username + password, passkey, or the OIDC provider |

Navigation: a top bar with the drop + "PULL", then "Beans", "Shots",
"Hubs", and the appearance switch. No sidebar.

## How it follows the PULL design language

Details and CSS in [../design/](../design/README.md). The short version:

- The same tokens, dark (pure black) and light (warm paper), switched by
  `prefers-color-scheme` with a manual Dark / Light / Auto switch.
- One family (Inter, as on the hub) in two weights, tabular numbers, units
  on the baseline. One big number per view at most (the shot time in the
  detail panel).
- Crema only for a run in progress (the web rarely has one: a "Shot running
  on kitchen" line if the hub ever reports it live). Green only for "the
  server confirmed". Amber only for problems (a hub not seen for a day, a
  failed upload). An empty status area means all is well.
- Motion only with meaning: the rise for new content, the check drawing in
  on save, the drop drawing in once on the sign-in page. No spinners where a
  progress bar or a muted "Saving…" says more.
- Cards like the hub's tiles (18 px radius, card fill, card border); one
  filled pill per view for the main action; hairline pills for the rest;
  inputs sunk in the background colour.
- Buttons have three roles: filled (`main`) for the one thing a card is
  for, outlined for the rest, amber outline (`danger`) for anything that
  removes or cuts off. Removing sits with its siblings, never loose.
- Desktop: one 1120 px width. Forms and single-column pages keep a 640 px
  column aligned with the header (`main.narrow`); the shot and bean pages
  split into a facts column and a wide one; Settings has a side nav with
  cards two to a row, and its machine, hub and firmware pages two columns
  (`.page-cols`). Below 1000 px everything is one column in phone order.
- Settings on wide screens is one shell (the `settings::shell` layout):
  the side nav stays on every /settings page with its section marked, the
  page fills the slot beside it, and a sub-page gets "Section ›" in place
  of "‹ Settings". The gear lists (grinders, prep tools, brewers, recipes)
  open each item, and New, as a page in the same slot, like a hub or a
  machine: "Section › List ›" on wide screens, "‹ List" on the phone, and
  Save, Archive (or Make default, Bring back) and Delete in one row; Delete
  shows only while nothing uses the item. Devices do the same for their
  forms: New hub, New machine and New kettle are pages, and a machine's or
  kettle's Edit opens `…/{id}/edit` in the slot ("‹ Micra", Save and
  Cancel), as do a machine's La Marzocco login, care intervals, wake-up
  times and BLE token. Settings get a page; logging something (care) is
  a sheet. A default grinder or kettle shows a small star after its name
  (`ui::default_mark`). Two-column sub-pages (machine, hub, firmware) keep two
  columns in the slot from 1280 px, one below. The phone drills down as
  before.
- Sheets: small, focused tasks inside a card (log care, a key) open in one component (pull.js `Sheet`), a
  centred modal from 600 px and a bottom sheet on the phone, closed by
  Esc, the backdrop, a swipe down or the back gesture. A `<details
  class="add">` (or `data-sheet="Title"`) opens its form in it and unfolds
  in place without JS; a link with `data-sheet-url` shows that page's main
  content (Compare with, a hub log); `data-lightbox` photos; a token shown
  once opens as a modal. Forms post as usual; an error reopens the sheet.
- No browser `confirm()` or `alert()`. A delete that can be undone happens
  at once and the next page shows "… deleted · Undo" for a few seconds
  (the `trash` table keeps what was removed for a day; `POST /undo` puts it
  back). What can't be undone, or reaches devices, asks first: the form
  carries `ui::ask(…)` hidden fields, the page asks in a dialog, and without
  JS pull-server answers the post with a confirm page that posts the same
  fields again with `confirm=yes`.

## Built with Topcoat: what goes where

- Pages and components: `#[page]`, `#[component]`, `view!`.
- Edit panel fields: `#[shard]` per field group, so a save re-renders only
  that part; authorization checked inside `pull-service`, since shard
  requests skip page guards.
- Rating drops, drag-to-reorder photos, the hub preview's theme toggle:
  small `$(...)` expressions; anything heavier uses the Alpine or htmx
  escape hatch rather than fighting the expression subset.
- Uploads: a plain `<form enctype="multipart/form-data">` posting to
  `/api/v1/beans/{id}/photos` (Axum), with `fetch` for progress; the page
  re-renders its photo shard afterwards. Keeps big bodies out of Topcoat.
- Live rows: `live!` regions subscribed to the event bus.
- Assets: `asset!` for CSS, the drop SVG and the self-hosted Inter
  (Topcoat's `font` module).

## Brews (built 15 Dec)

The nav says **Brews**: one history of shots and filter brews at `/brews`.
The header holds two pickers, kind (All brews · Espresso · Filter,
`mode=espresso|filter`) and bean, and one Add button. In All, each row's
figures start with a small mark: the drop for a shot, the dripper for a
filter brew. Espresso rows look as before.

Every brew lives under `/brews`; there are no `/shots` pages any more (old
links 404). `/brews/{id}` shows a shot or a filter brew, `./edit` edits
either (the shot form posts to `./edit/shot`), `./rating` and `./delete`
take both, and shots compare at `./compare/{other}`. Add a brew is
`/brews/new` with an Espresso · Filter switch at the top (`kind=`); without
one the bean's roast type picks, else the kind of the last brew. The
espresso form posts to `/brews/new/shot`. Push notifications open
`/brews/{id}`. The JSON API keeps `/api/v1/shots`.

A filter brew has its own page at `/brews/{id}`: big time (`m:ss`), water,
ratio (water to coffee), the curve of water poured and the pour rate with
the pours shaded and the taps marked, and bloom, pours, drawdown and pour
rates (`pull_domain::brew::facts`). Add and edit at `/brews/new?kind=filter`
and `/brews/{id}/edit`. Fields left blank on Add take the carry-over (the last
brew with that brewer and bag). The recipe field carries the cue hint; no
step editor.

Settings → Beans and prep adds Brewers and Recipes. Prep tools carry a
mode (espresso, filter, both) and the page groups them; shot forms offer
the espresso ones under "Puck prep", brew forms the filter ones under
"Prep". Brew pages use Straw (`--straw`) where espresso uses Crema: the
chart markers and the dripper's drop.

Stats keeps the espresso view and adds a Filter brews section when there
are any in the range: brews, rating, ratio, time, coffee and water, then
brewers and recipes by count. Recipe fields show their cues live as you
type (pull.js, the same rule as `pull_domain::brew::cues`); without JS the
saved cues show after saving.
