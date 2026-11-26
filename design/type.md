# Type

Spec rule: one sans-serif family, two weights (regular 400 and medium 500),
tabular numbers for every changing number, units on the number's baseline.

## Family: Inter, self-hosted

```css
@font-face {
  font-family: "Inter";
  src: url("/assets/inter-var.woff2") format("woff2");   /* via Topcoat's asset!/font module */
  font-weight: 400 500;
  font-display: swap;
}
:root {
  --font: "Inter", ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  font-family: var(--font);
  font-weight: 400;
  -webkit-font-smoothing: antialiased;
}
```

**Tabular digits the hub's way.** The hub's `tools/prepare-fonts.sh` maps
the digits 0–9 to Inter's tabular forms in the font file itself, and only
the digits, because Inter's `tnum` feature also widens space, hyphen, period
and comma, which looks wrong in body text. The web should use the same
trick: build `inter-var.woff2` from the same Inter release with the same
digit remap (a web variant of that script, run in pull-web, pull-hub
unchanged). Then every digit on the page is tabular and the punctuation in
sentences stays normal, with no CSS feature needed. If the custom build is
not ready, fall back to `font-variant-numeric: tabular-nums` on number
elements only (`.num`, table cells, times), never on `:root`.

Why Inter here when the phone uses SF Pro (see
[phone type.md](../../pull-app/design/type.md)): the hub ships Inter
(`pull-hub/ui/src/fonts.rs`, `tools/prepare-fonts.sh` builds it with
tabular digits), and the hub mockups already set
`Inter, ui-sans-serif, system-ui, …`. A browser's system font differs per
platform, so Inter is the only way the web looks the same everywhere. On a
Mac or iPhone the fallback is SF Pro, which the phone guide already treats
as a sibling. The hub's setup page already serves Inter this way
(`core/src/setup/inter-400.woff2`, `inter-500.woff2`, two static files),
so two static weights are fine too; subset to Latin plus `° · × − → ‹ ›`.

No stylistic alternates: the hub's build applies only `kern`, so the web
uses Inter's default glyphs too.

Use 500, never 600 or bold. `<strong>` and `<b>` are styled 500.

## Scale

Sizes in CSS px. Two columns: phone width (< 600 px) and desktop
(≥ 900 px); between them, interpolate with `clamp()` only where noted. Role
names match the phone guide so a role means the same thing on all three.

| Role | Phone | Desktop | Weight | Colour | Used for |
|---|---|---|---|---|---|
| Big number | 64, tracking −0.02em | 80, −0.02em | 400 | `--text` | The shot time in shot detail. One per view, at most. |
| Unit next to a big number | 22 | 26 | 400 | `--muted` | "s", "g" next to the big number |
| Page title | 26, −0.01em | 30, −0.01em | 500 | `--text` | "Beans", "Shots", "Hubs" |
| Bean name | 18 | 20 | 500 | `--text` | Bean cards, bean editor header |
| Panel title | 18 | 18 | 500 | `--text` | Edit panel, dialogs |
| Number, secondary | 28 | 32 | 400 | `--text` | Target on a bean card ("40 g"), yield in shot detail |
| Unit, secondary | 15 | 16 | 400 | `--muted` | |
| Body | 16 | 15 | 400 | `--text` / `--muted` | Rows, form values, origin line |
| Field text | 16 | 15 | 400 | `--text` | Inputs. 16 at phone width so iOS Safari doesn't zoom on focus. |
| Secondary | 14 | 14 | 400 | `--muted` | "17 days off roast · 6 shots left", roaster, row metadata |
| Label | 13 | 13 | 400 | `--muted` | Form labels, detail row labels |
| Small caps tag | 12, +0.08em | 12, +0.08em | 400 | `--muted` | Day headers ("Today"), section headers ("Archived"), card tags ("New bag") |
| Status word, toast | 13 | 13 | 400 | `--amber` / `--green` | "Hub offline since Tue", "Saved" |
| Dim note | 13 | 13 | 400 | `--dim` | "not set", "No note", "last seen 3 min ago" |
| Pill label | 15 | 15 | 400 (500 on the filled pill) | `--muted` / `--background` on filled | Buttons |
| Logo word | 14, +0.35em | 14, +0.35em | 400 | `--text` | "PULL" in the top bar and on sign-in |
| Nav item | 15 | 15 | 400 | `--muted`, `--text` when current | Top bar |

Line height: 1.4 for body and secondary, 1.2 for titles and bean names, 1
for big numbers (the firmware places numbers with CSS `line-height: 1`,
`common.rs:11-16`).

The hub's sizes are the spec's prototype px (×1.53 on the display): big 56,
unit 18, bean name 20, body 12–13, small caps 11, logo 14. The web is read
at arm's length on a desk, so body and small sizes go up a step; the big
number stays below the phone's 96 pt because it is not the only thing on the
screen.

```css
:root {
  --fs-big: clamp(64px, 6vw + 30px, 80px);
  --fs-big-unit: clamp(22px, 1vw + 16px, 26px);
  --fs-title: clamp(26px, 1vw + 20px, 30px);
  --fs-name: 20px;  --fs-body: 15px;  --fs-secondary: 14px;
  --fs-label: 13px; --fs-tag: 12px;   --fs-pill: 15px;
}
@media (max-width: 599px) {
  :root { --fs-name: 18px; --fs-body: 16px; }
}
```

Respect the browser's text size: sizes are px in the table for clarity,
but write them in `rem` (16 px = 1 rem) in the stylesheet so a user's larger
default font scales everything. Layout widths that hold text use `ch` or
`rem`, not px.

## Tabular numbers

With the remapped font, every digit is tabular by default: times, yields,
ratios, grams, dates in lists, "3 shots left". Columns of numbers in the
shot list line up without extra work. Right-align numeric columns. The
fallback fonts (system-ui) don't have the remap, so number elements also
carry `font-variant-numeric: tabular-nums` as a belt and braces.

Fixed decimals: durations always one decimal ("28.6 s"), yields one decimal
("36.2 g"), dose one decimal ("18.0 g"), targets whole grams ("40 g"),
ratios one decimal after the colon ("1:2.0"). Format with
`Intl.NumberFormat` (or server-side with the same rules) in the user's
locale once; never mix "." and ",".

## Units on the baseline

Units are smaller, `--muted`, and sit on the number's baseline, never
centred (spec "Typography"; firmware `NumberUnit`, `common.rs:47-79`, with a
4 px gap at hub scale).

```html
<span class="num-unit big"><span class="num">28.6</span><span class="unit">s</span></span>
```

```css
.num-unit { display: inline-flex; align-items: baseline; gap: 0.12em; }
.num-unit .unit { color: var(--muted); }
.num-unit.big .num  { font-size: var(--fs-big); line-height: 1; letter-spacing: -0.02em; }
.num-unit.big .unit { font-size: var(--fs-big-unit); }
```

When number and unit share one size ("36.2 g" in a row), a plain space (a
no-break space, `&nbsp;`) inside one text run is enough; the muted unit is
only for two sizes. Screen readers read "28.6 s" as written; add
`aria-label="28.6 seconds"` only on the big number, where it stands alone.

## Small caps tags

As on the hub and phone: capital letters at 12 px with 0.08 em tracking,
not true small capitals. Strings stay in sentence case in the markup
(screen readers read words, not letters) and are uppercased in CSS:

```css
.tag { font-size: var(--fs-tag); letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); }
```

Not `font-variant: small-caps` (heavier, and Inter's small caps differ from
the hub's tags).

Web tags: day headers in the shot list ("Today", "Yesterday", "Mon 23 Nov"),
"New bag" on a card whose bag was never pulled, "Archived", "Hub preview",
"Dark", "Light" under the preview.

## Strings

Use the hub's strings where the hub has the same thing ("Saved", "Saved on
hub", "Not logged", "Server offline", "Pulled yesterday"). Sentence case
everywhere, no full stops in labels and buttons, numbers with units
("18 g in", not "18g").
