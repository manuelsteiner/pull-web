# Components

Sizes in CSS px at desktop width unless noted. Colours are tokens from
[tokens.md](tokens.md), type roles from [type.md](type.md), motion from
[motion.md](motion.md). Names follow the phone guide's
[components.md](../../pull-app/design/components.md) where the thing is the
same. Sample data is made up.

## The drop

The one motif. Geometry exactly as the spec and `theme.rs`: outline
`M32 6 C32 6 14 30 14 44 a18 18 0 0 0 36 0 C50 30 32 6 32 6 Z` (length
~150), crema curve `M24 46 a8 8 0 0 0 8 8` (length ~14), 64 × 72 viewBox,
round caps and joins.

```html
<svg class="drop" viewBox="0 0 64 72" aria-hidden="true">
  <path class="outline" d="M32 6 C32 6 14 30 14 44 a18 18 0 0 0 36 0 C50 30 32 6 32 6 Z"/>
  <path class="crema"   d="M24 46 a8 8 0 0 0 8 8"/>
</svg>
```

```css
.drop { fill: none; stroke-linecap: round; stroke-linejoin: round; vector-effect: non-scaling-stroke; }
.drop .outline { stroke: var(--text); stroke-width: 1.5px; }
.drop .crema   { stroke: var(--crema); stroke-width: 1.5px; }
```

| Use | Size | Outline | Crema curve | Motion |
|---|---|---|---|---|
| Top bar logo, next to "PULL" | 16 × 18 | `--text` | `--crema` | none |
| Sign-in logo | 64 × 72 | `--text` | `--crema` | draws in once |
| Favicon / app icon | 32 × 32 | `--text` on `--background` | `--crema` | |
| Rating drop | 16 (list 11, editor 22) | see Rating drops | none | |
| Running drop (only if a live run is ever shown) | 10 × 12 | `--crema` | none | breathes 1.6 s |
| Empty states ("No shots yet") | 32 × 36 | `--hairline` | none | none |

## Pills (buttons)

From the hub's setup page and the phone's sheets: one filled pill for the
main action of a view, hairline pills for the rest.

| Kind | Look | Use |
|---|---|---|
| Main | `--text` fill, `--background` label 15/500, height 44 (phone width 50), radius 999, padding 0 22 | "Save" (bean editor), "Add bag", "Sign in", "Pair phone". One per view. |
| Secondary | transparent, 1.5 px `--hairline` border, `--muted` label 15, height 40, radius 999, padding 0 18; label `--text` on hover | "Cancel", "New bag", "Finish bag", "Add photos", "Play" |
| Quiet | text only, `--muted`, `--text` on hover, underline on focus-visible | "Shots" on a bean card, "Undo", "Show archived" |
| Destructive | secondary pill whose label reads what it destroys ("Delete shot"); no red, no amber (amber is for problems, not for actions) | inside a confirm dialog only |
| Disabled | 40 % opacity, `cursor: default`, `aria-disabled` | |

No icon-only buttons except the appearance switch and close (✕); both have
an `aria-label`.

Busy state: the label changes to what is happening ("Saving…") in
`--muted`; the pill keeps its width (`min-width` set from the longer label).
No spinner.

## Status area

The hub's status row, in the top bar, right-aligned before the appearance
switch. **Empty when all is well.** Problems only, amber, each an icon plus
a word that announces once and folds away (motion.md), then the steady icon
with a tooltip and `title`.

| Problem | Icon | Word |
|---|---|---|
| A hub not seen for more than 24 h | the hub's server/cloud icon with a slash, 16 × 12 | "kitchen offline since Tue" |
| The server can't be reached from the browser (fetch failed, SSE lost > 15 s) | same | "Server offline" |
| An upload failed | an arrow-up with a slash | "Upload failed" (click: retry) |

Two or more: icons alone plus one word "Connection issues", as on the hub.
A link that hasn't reported yet is unknown, not missing: the "Server
offline" word waits 15 s after page load (spec, "Problems").

The status area is an `aria-live="polite"` region; the announcement is the
word, read once.

## Toast

Bottom centre, 24 px above the edge, the hub's sync pill: 13 px text in a
capsule with 1 px border, radius 20, padding 5 12, `--card` fill.

- Green text and `--toast-border` for a confirmation from the server ("3
  shots imported", "Phone paired").
- `--text` and `--card-border` for neutral ones with an action ("Shot deleted
  · Undo").
- Never amber: problems go to the status area, where they stay until fixed.
- One at a time. Timing: motion.md.

## Cards

The hub's system center tiles and the setup page's cards: `--card` fill,
1 px `--card-border`, radius 18, padding 20 (16 at phone width). No shadow
in dark; one soft shadow in light (tokens.md).

Hover on a clickable card: background `--hover`, no lift, no shadow change.

## Bean card

The bag is the hero; the text is the hub's ready-screen column in miniature.

```
┌──────────────────────────────┐
│          [ cutout ]          │   image area 4:3, --background fill (sunk), radius 12
│                              │   cutout contained, centred, max 70 % height
├──────────────────────────────┤
│ NEW BAG                      │   tag (only when never pulled)
│ Hartume                 40 g │   bean name 20/500 · target number 28 + unit 15
│ Example Roasters             │   secondary
│ Ethiopia, natural            │   secondary
│ 16 days off roast · 6 left   │   secondary
│ grind 2.5            Shots › │   dim "grind 2.5" · quiet link
└──────────────────────────────┘
```

- **Image**: the cutout if there is one (transparent, so it sits on the sunk
  `--background` like on the hub), else the cover photo filling the area
  (`object-fit: cover`), else the empty drop on `--background`. Same image
  in both themes.
- **Tag**: "New bag" for a bag never pulled, nothing otherwise. (The hub's
  "Pulled yesterday" tags belong to the pick on the hub screen, not to a
  list.)
- **Archived** cards: 60 % opacity, in the collapsed "Archived" section.
- Click anywhere: the bean editor. "Shots ›": the history filtered to this
  bag.
- At phone width the card becomes a row: 64 px thumbnail (radius 12, sunk),
  name, "Example Roasters · 16 days off roast", target on the right (like
  the phone's bean picker row).

## Hub preview

In the bean editor, under the cutout upload: what the hub will show.

- Two 184 × 224 screens (the hub's 368 × 448 at half size), radius 22, a
  `#111` / `#ddd8cf` bezel like the prototype, side by side: dark and light,
  each with its own palette (not the page's).
- Content, scaled from the hub's ready screen: small caps tag "New bag", bean
  name, origin line, and the slot with the **server's `hub` variant** of the
  cutout (the exact 132 × 112 PNG the hub downloads, shown at half size), then
  the bag morph into "40 g" when "Play" is pressed.
- Name and origin truncate exactly where the hub would (the hub's font
  metrics differ slightly; mark the preview "approximate" in a dim note if
  that matters in practice).
- A bean without a cutout shows "40 g" straight away, as the hub does. No
  placeholder bag.

## Shot list

Grouped by day with small caps headers ("Today", "Yesterday", "Mon 23 Nov";
in the hub's time zone). At desktop width a table-like list; at phone width
two-line rows like the phone's Shots tab.

Desktop columns (all numbers right-aligned and tabular):

| Time | Bean | Time | Yield | Ratio | Dose | Grind | Rating | |
|---|---|---|---|---|---|---|---|---|
| 07:42 | Hartume | 28.6 s | 36.2 g | 1:2.0 | 18.0 g | 2.5 | ●●●●◐ | › |

- Row height 48, `--divider` between rows, hover `--hover`, the open row
  `--selected`.
- Missing values are dim: "–" for unknown yield, "not set" for grind,
  nothing (not five empty drops) when not rated.
- Source and ending are not columns (rarely interesting); they are in the detail.
- A shot that arrives live rises in at the top of "Today".

Phone width row: time column 64 wide (time of day 15, "28.6 s" under it in
`--muted`), then bean (16) and "36.2 g · 1:2.0 · grind 2.5" (14 `--muted`),
rating drops right.

## Shot detail and edit panel

Opens beside the list at desktop width (a 420 px panel from the right, the
list stays scrollable), as a sheet at phone width.

Top to bottom:

1. Header: small caps date ("Yesterday, 07:51"), close ✕, the transient
   check + "Saved" (green once confirmed).
2. The big number: "28.6 s" (big number + unit). The one big number on the
   page.
3. "36.2 g out of 36 g" (secondary 17 / `--muted`), as the phone's detail.
4. Bean: a small bean card (thumbnail, name, "roaster · origin") that is
   also the bean picker: click to change (a listbox of bags, newest first,
   archived at the end). A change is a correction, never a question (spec).
5. Fields, each saving on blur / Enter:
   - Dose: number field with "g" unit inside the field, step 0.1.
   - Grind: text field ("2.5", "1 turn + 3"), with the previous shot's grind
     as a dim hint.
   - Rating: rating drops.
   - Note: textarea, grows with content.
6. Read-only rows (label left `--muted`, value right): Ratio, Target,
   Started on ("Paddle", "Hub", "Phone", or "Hub or paddle" for shots from
   older hub firmware), Ended ("Automatic", "By hand"; automatic means the ShotStopper ended it, which can be the weight, a lost scale or its 50 s limit), Saved by
   ("kitchen", "Phone").
7. Quiet "Delete shot" at the bottom (confirm dialog).

Save confirmation per field: a 16 px check drawn in `--muted` next to the
field when sent, turning `--green` when the server answers; it fades after
2.2 s. On failure: the field keeps its value, the check doesn't appear, and
the status area announces "Not saved" (amber) with a retry. Nothing is lost
silently.

## Rating drops

Five drops, 6 px apart in the list (11 px wide), 10 apart in the panel (22
wide). Two states: empty (`--hairline` outline), full (`--text`). The
phone guide uses the same rule (pull-app, 26 Nov). Whole drops only (decided 26 Nov, Q14). Click drop *n* sets
*n*; a click on the current value clears it.

Accessibility: a `role="radiogroup"` labelled "Rating" with five radio
options (1 … 5) plus "Not rated"; Arrow keys step by 1, `0` / `Delete`
clears. Visually the five drops; the radios are visually hidden. Read as
"4 of 5".

Drops are `--text`, not crema: a rating is not a run.

## Forms (bean editor)

From the hub's setup page: fields sunk into the card.

- Card per group: "Bag" (name, origin line with its hub preview, roaster,
  target, dose, roast date, bag size), "Photos", "Cutout", "More" (URL,
  note).
- Field: `--input` fill (the background colour), 1 px `--card-border`,
  radius 12, height 48, padding 0 14, 16 px text (exactly the hub setup
  page's field). Label 13 `--muted`, 6 px above. Focus: the border turns
  `--crema` (200 ms), as on the setup page; keyboard focus adds the ring
  (accessibility.md). Placeholder `--dim`.
- Units inside the field at the right in `--muted` ("g", "g in"), not in the
  label.
- Help text under a field: 13 `--dim`.
- Error: the field gets an `--amber` border (`:user-invalid`, as on the
  setup page, so nothing turns amber before the user touched it), the
  message under it in `--amber` 13, `aria-invalid` and `aria-describedby`. The first invalid
  field takes focus on submit.
- The origin field shows a live character count against what fits on the
  hub (dim, "24 of ~26").
- Roaster: a combobox with the existing roasters and "Add 'Little Drum'" as
  the last option.
- Roast date: native `<input type="date">`; "today" and "yesterday" quiet
  buttons beside it.
- One main pill "Save" at the bottom of the form, sticky at phone width.
  Leaving with unsaved changes asks once.

## Image upload

Photos and the cutout.

- **Drop zone**: a card area with a 1.5 px dashed `--hairline` border,
  radius 12, "Drop photos here or **choose files**" (15 `--muted`, the link
  `--text`). While dragging over: border `--text`, background `--hover`.
- **Tiles**: 120 × 120 (phone 96), radius 12, `object-fit: cover` on
  `--background`. The first tile has a small caps tag "Cover". Reorder by
  drag (and with the keyboard: focus a tile, `Alt`+Arrow moves it). Remove:
  a ✕ button on hover/focus.
- **Progress**: per tile, a 2 px bar at the bottom in `--muted` on `--track`;
  the tile rises in when the server has stored it (and gets its green check
  briefly).
- **Errors** (too large, wrong type, more than 10): the tile shows the file
  name in `--dim`, the reason in `--amber`, and a ✕ to dismiss. Other files
  keep uploading.
- **Cutout**: a single slot (PNG/WebP with transparency) next to the hub
  preview. After upload the preview updates; an image without transparency
  gets a dim note "No transparent background: the hub will show a
  rectangle". Not amber: it is a choice, not a fault.
- Accept attribute `image/jpeg,image/png,image/webp`; on phones the picker
  offers the camera too.

## Dialogs and sheets

- **Dialog** (confirmations): native `<dialog>`, centred, max 420 wide,
  `--card`, radius 18, `--scrim` behind. Title 18/500, one sentence, then
  "Cancel" (secondary) and the action (secondary, labelled with what it
  does: "Delete shot"). Escape and the scrim close it.
- **Sheet** (phone width only, the shot editor and the bean picker): from
  the bottom, `--card`, top corners 22, 1 px `--sheet-edge` top edge, grab
  bar 36 × 5 `--hairline`. The page behind dims with `--scrim` (no scale:
  a web page behind a sheet is not an app screen, and scaling a long page
  looks odd).

## Top bar

Left: drop + "PULL" (logo word), links to Beans. Then the nav items
("Beans", "Shots", "Hubs"; current one `--text` with a 1.5 px `--text`
underline 6 px below; others `--muted`). Right: status area, appearance
switch (30 px round, hairline border). Height 56, `--background`, a
`--divider` line under it once the page scrolls. At phone width the nav
moves to a bottom bar like the phone's tab bar (three items, labels 11,
`--divider` top line).

## Hubs page rows

Label/value rows as in the phone's Info: name, "seen 3 min ago · 0.1.18"
with a 7 px dot (`--green` if seen within the hour, `--amber` if over a
day, none in between), time zone ("Vienna · CET-1CEST,M3.5.0,M10.5.0/3"),
the current pick with "Pick for next shot". "Add hub" shows the token once
in a sunk field with a copy button and the hint "Shown once. Put it into the
hub's setup page."

## Empty states

A 32 px hairline drop and one line in `--muted`: "No shots yet. Pull one on
the hub." / "No bags yet." plus the main pill "Add bag". No illustrations.


## Added during the build (26 Nov)

- **Navigation.** Desktop: the top bar with icon + label items; the current
  one sits in a card-coloured pill. Phone: the same three items (Beans,
  Shots, Settings) in a floating glass pill at the bottom, icons over small
  labels; it slides away while scrolling down and returns on the way up, at
  the top and at the end of the page. Hubs live under Settings.
- **Icons.** One line set in the hub's style: 24 box, 1.5 stroke, round caps
  and joins, `currentColor` (`pull-ui/src/ui.rs`, `icon_paths`).
- **Dropdowns.** No native select UI: a field-styled button opens a list
  (popover on wide screens, a bottom sheet with a grab bar on phones), with
  search when the list is long, a check on the current value, a secondary
  text per option (roaster, region and UTC offset), arrow keys, Enter,
  Escape and type-ahead. The `<select>` stays in the form for submission and
  as the fallback without JavaScript.
- **View and edit are separate pages** for beans and shots; editing never
  sits on a view page.
- **Header actions** are pills with icon + label; on phones only the icon
  shows (with its label for screen readers), so they never overflow.
- **Charts** follow the dataviz rules: one series, no legend, the title
  names it, recessive grid, marks in text colours (crema stays "running"),
  hover/focus tooltips, and the list under the chart is its table view.
  Labels are HTML, so they keep their size at every width.
