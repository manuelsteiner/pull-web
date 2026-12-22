# Colour tokens

Same palette as the hub (`pull-hub/ui/src/theme.rs`, spec "Colors" and
"Light palette") and the phone (`pull-app/design/tokens.md`). The names are
the phone guide's asset names in kebab case: `Muted` → `--muted`,
`CardBorder` → `--card-border`. What each colour means, and where it may not
appear, is written once in the phone guide
([tokens.md, "What each colour means"](../../pull-app/design/tokens.md));
it holds for the web unchanged. The web-only additions are at the end.

## CSS

```css
:root {
  color-scheme: dark;
  --background:   #000000;
  --text:         #F2EEE7;
  --muted:        #8C877F;
  --dim:          #5F5C57;
  --track:        #1F1E1D;
  --hairline:     #2E2D2B;
  --crema:        #C9A97A;
  --green:        #A9C9A4;
  --amber:        #E3A65B;
  --chamfer:      #5A5752;
  --dot-inactive: #3A3936;
  --card:         #141413;
  --card-border:  #2A2927;
  --sheet-edge:   #211F1D;
  --divider:      #2A2927;
  --toast-border: #2E3A2C;
  --amber-line:   #4A3A26;   /* border of an amber notice box (from the hub's setup page) */

  /* Web only, derived from the tokens above (no new hues). */
  --hover:        color-mix(in srgb, var(--text) 5%, var(--card));   /* row and card hover */
  --selected:     color-mix(in srgb, var(--text) 9%, var(--card));   /* the open row in the shot list */
  --focus:        var(--crema);       /* focus ring: the hub's light palette uses crema for it (spec) */
  --scrim:        rgb(0 0 0 / 0.6);   /* behind dialogs and sheets */
  --input:        var(--background);  /* fields sink into the card */
}

/* Light: warm paper. Every accent darkened so it keeps its meaning. */
:root[data-theme="light"] {
  color-scheme: light;
  --background:   #F4F1EA;
  --text:         #1C1A17;
  --muted:        #6B665E;
  --dim:          #8F897F;
  --track:        #E6E1D7;
  --hairline:     #D9D3C8;
  --crema:        #9C7440;
  --green:        #4C7547;
  --amber:        #A85F16;
  --chamfer:      #A39D93;
  --dot-inactive: #D2CCC1;
  --card:         #FFFDF8;
  --card-border:  #E3DDD2;
  --sheet-edge:   #E3DDD2;
  --divider:      #ECE7DE;
  --toast-border: #C9D8C5;
  --amber-line:   #E8CFB3;
  --scrim:        rgb(28 26 23 / 0.35);
}

/* Auto (no data-theme, or data-theme="auto") follows the system. */
@media (prefers-color-scheme: light) {
  :root:not([data-theme="dark"]):not([data-theme="light"]) {
    color-scheme: light;
    --background: #F4F1EA; --text: #1C1A17; --muted: #6B665E; --dim: #8F897F;
    --track: #E6E1D7; --hairline: #D9D3C8; --crema: #9C7440; --green: #4C7547;
    --amber: #A85F16; --chamfer: #A39D93; --dot-inactive: #D2CCC1;
    --card: #FFFDF8; --card-border: #E3DDD2; --sheet-edge: #E3DDD2;
    --divider: #ECE7DE; --toast-border: #C9D8C5; --amber-line: #E8CFB3;
    --scrim: rgb(28 26 23 / 0.35);
  }
}

html { background: var(--background); color: var(--text); }
```

The hub's setup page (`pull-hub/core/src/setup/page.html`) uses the same
values under shorter names. Mapping, so CSS can be moved across:
`--bg` → `--background`, `--hair` → `--hairline`, `--tile` → `--card`,
`--tile-line` → `--card-border`, `--row` → `--divider`, `--ease` →
`--ease-standard`; the rest are the same.

Dark is the default and the design: without JavaScript, without a stored
choice and with a dark (or no) system preference, the page is dark.

The light block is written twice (manual and system). Generate both from one
list at build time (a tiny Rust `build.rs` or a CSS preprocessor step) so
they can't drift; `tokens.md` and `theme.rs` stay the reference.

## The appearance switch

Three states, as on the hub: **Auto** (follows the system), **Dark**,
**Light**. The hub's Auto means sunrise to sunset; on the web, Auto means
the system setting, which on most systems already does that.

- Stored per browser (`localStorage["pull.theme"]`), applied as
  `data-theme` on `<html>` by a few lines of inline script in `<head>`
  **before** first paint, so a reload never flashes the wrong theme.
- The round 30 px button from the hub's system center: hairline border, icon
  shows the current setting (moon = Dark, sun = Light, half-filled circle =
  Auto), a click cycles Auto → Dark → Light. `aria-label="Appearance: Auto"`
  and so on.
- Changing it swaps the tokens instantly. The hub dims to dark and back
  (160 + 280 ms) because LVGL redraws everything; a browser doesn't need to,
  and a colour transition on every element would be slow. Exception:
  `html { transition: background-color 200ms ease }` so the page edge doesn't
  flash.
- `<meta name="theme-color">` follows the background (`#000000` / `#F4F1EA`)
  for mobile browser chrome.

## Rules on the web

The phone guide's rules apply: crema means running, green means confirmed by
the other side, amber means a problem, dim is for skippable notes and never
for anything you can click, hairline is structure. Web-specific
consequences:

- **Links and buttons are `--text`**, not a colour. A link in body text is
  underlined (1 px, `--hairline`, `--text` on hover). No blue anywhere: set
  `accent-color: var(--text)` on `:root` so native checkboxes, radios and
  range inputs match.
- **Selection**: `::selection { background: color-mix(in srgb, var(--text) 22%, transparent); }`,
  not crema.
- **Green** appears for: "Saved" after the server confirmed an edit, a pick
  stored, "Paired", a hub seen within the last hour on the Hubs page (the
  only "connected" green, like the phone's Info dots).
- **Amber** appears for: a hub not seen for more than a day, an upload that
  failed, a validation error the user must fix, a failed sign-in. Not for a
  bag past its best, not for "no cutout", not for "not rated".
- **Crema** appears for: the drop's inner curve in the logo, a live
  "Shot running" line if that ever exists, the focus ring. Not for active
  nav items, not for chart series, not for selected states.
- **Focus ring in crema** is the one meaning the web adds. It follows the
  spec's note that the light crema's contrast was chosen for "logo curve,
  drop icon, focus ring". It is 3.7:1 on paper and passes the 3:1 non-text
  contrast rule; never use crema for focus-dependent text.
- **Images keep their colours** in both themes; bag cutouts are the same
  file in dark and light.
- **No shadows** in dark. In light, cards may carry one very soft shadow
  (`0 1px 2px rgb(28 26 23 / 0.06)`) because the paper and the card are
  close in value. Nothing else elevates.
