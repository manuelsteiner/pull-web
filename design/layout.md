# Layout

## Breakpoints

Three widths, chosen by what changes, not by device names:

| Name | Width | What changes |
|---|---|---|
| Phone | < 600 px | One column. Nav in a bottom bar. Bean list as rows. Shot list as two-line rows. Shot editor and bean picker as sheets. Main pill sticky at the bottom of forms. |
| Tablet | 600–899 px | Nav in the top bar. Bean cards in 2 columns. Shot list as a table without Dose and Grind columns (they show in the row's second line). Shot editor as a sheet. |
| Desktop | ≥ 900 px | Bean cards in 3 columns (4 from 1280). Full shot table. Shot editor as a side panel next to the list. Bean editor in two columns (fields left, photos, cutout and hub preview right). |

```css
@media (min-width: 600px) { … }
@media (min-width: 900px) { … }
@media (min-width: 1280px) { … }
```

Use container queries for the bean card (row vs. card) and the shot row, so
the same component works in the list and in the side panel.

## Page frame

- Content max width 1120 px, centred; the shot list with the panel open
  uses the full width up to 1440.
- Side gutters 16 px (phone), 24 (tablet), 32 (desktop). Respect
  `env(safe-area-inset-*)` as the setup page does.
- Reading width for forms and text: max 560 px (the setup page's `main` is
  420; the bean editor's field column is 480).
- Top bar 56 tall; page title 32 below it; sections 40 apart.

## Spacing

A 4 px base. Steps used: 4, 8, 12, 16, 20, 24, 32, 40, 56. Card padding 20
(16 phone); gap between cards 16; gap between label and field 6; between
fields 14 (the setup page's rhythm).

```css
:root { --s1: 4px; --s2: 8px; --s3: 12px; --s4: 16px; --s5: 20px; --s6: 24px; --s8: 32px; --s10: 40px; --s14: 56px; }
```

## Radii

| Element | Radius | From |
|---|---|---|
| Cards, dialogs | 18 | hub tiles, setup cards |
| Fields, thumbnails, image areas | 12 | setup fields, phone thumbnails |
| Sheets (top corners) | 22 | phone sheets scaled for the web |
| Pills, toast, appearance switch | 999 | hub pills |
| Hub preview screen | 22 | the hub's 44 at half size |

## Lists and density

The web shows more than one thing at once, but keeps the hub's calm:

- One accent at most per row (a rating, a green check), never a coloured
  background.
- Rows at least 48 tall (touch target and rhythm), separators `--divider`.
- No zebra stripes, no column borders. Numbers align on tabular digits and
  right alignment instead.
- Day headers are small caps tags with 24 above and 8 below.

## Pages at a glance

**Beans** (`/`): page title "Beans" and the main pill "Add bag" on the same
line; the card grid; "Archived (12)" as a quiet toggle at the end.

**Bean editor**: back link "‹ Beans", bean name as the title, cards "Bag",
"Photos", "Cutout" (with the hub preview), "More"; "Save" at the end; quiet
"Finish bag" and "New bag" top right.

**Shots**: title "Shots", a bean filter (combobox, "All beans"), the day
groups. With a shot open at desktop width the list narrows and the panel
sits on the right at 420 px; Escape closes it and returns focus to the row.

**Hubs / Devices**: card per hub with label/value rows; "Add hub" main pill;
phones, assistants (MCP tokens) and sign-in methods below in their own cards.

**Sign in**: centred column 360 wide, the drop draws in (the only launch
animation on the web), "PULL", then the methods that are set up (Q8, all
three offered): username and password fields with the main pill "Sign in"
(the browser offers a passkey from the username field), a secondary pill
"Sign in with a passkey", and, when an OIDC provider is configured, a
secondary pill "Sign in with Pocket ID" (the provider's name).

## Printing

Not designed. `@media print` sets the light palette and hides the nav, so a
shot list prints legibly if ever needed.
