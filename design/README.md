# PULL on the web: design guide

How the pull-web frontend looks, moves and behaves so it reads as the same
product as the hub and the phone. Design only, no app code. CSS appears as
the actual token and keyframe definitions, because on the web those *are* the
spec.

| File | What it settles |
|---|---|
| [tokens.md](tokens.md) | Colours as CSS custom properties, dark and light, `prefers-color-scheme` plus a manual switch; what each colour may mean |
| [type.md](type.md) | Family, the type scale for desktop and phone widths, tabular numbers, units on the baseline, small caps tags |
| [motion.md](motion.md) | Curves and durations as CSS, which hub/phone motions the web uses, `prefers-reduced-motion` |
| [components.md](components.md) | Drop, pills, status area, toast, cards, bean cards with cutouts, the hub preview, shot list and detail, edit forms, rating drops, image upload, dialogs |
| [layout.md](layout.md) | Page frame, grid, breakpoints, spacing |
| [accessibility.md](accessibility.md) | Keyboard, focus, screen readers, contrast, forms |

## Sources (read only)

- `pull-hub/design/pull-design-spec.md`: the design language.
- `pull-hub/ui/src/screens/*.rs` and `ui/src/theme.rs`: the firmware, source
  of truth for colours, timings and curves.
- `pull-hub/design/pull-hub-prototype.html`, `design/mockups/*.html`.
- `pull-app/pull-app-prototype.html`, `pull-app-notes.md`.
- `pull-hub/core/src/setup/page.html`: the hub's phone setup page. **It is
  already a PULL web page**: Inter 400/500 as woff2, the tokens as CSS
  variables with a light block under `prefers-color-scheme`, the drop drawing
  in, cards, sunk fields with a crema focus border and an amber
  `:user-invalid` border. pull-web starts from its CSS, renamed to the shared
  token names.
- `pull-app/design/` (commit d0981c3): the SwiftUI guide. **Token names,
  motion names and component names here are the phone guide's**, so one word
  means one thing on all three. Where the phone guide already explains
  something fully (every firmware timing with its source line, the hold pill,
  the Live Activity), this guide points to it instead of copying.

## The short version

- Pure black, warm text, three accents that each mean one thing: crema is a
  run in progress, green is confirmed by the server, amber is a problem.
  Nothing else gets colour.
- One family in two weights. Tabular numbers. Units smaller, muted, on the
  number's baseline.
- Every animation means something. A page at rest does not move.
- The status area is empty when all is well.
- One main action per view, as a filled pill. Everything else is a hairline
  pill or a plain text button.
- Cards look like the hub's tiles.

## Where the web differs, on purpose

1. **No running shot screen, no hold pill.** The web has no BLE, so it can't
   start or watch a run. It is the place for bags, history and editing (the
   app notes' "bean management" that was left out of the phone). If the hub
   ever reports a live run to the server, the web shows a one-line crema
   "Shot running on kitchen", nothing more.
2. **Pages and panels, not full-screen states.** The hub and phone show one
   thing at a time around a big number. The web shows lists. The big number
   appears once, in the shot detail.
3. **Inter, self-hosted**, not the system font. The phone uses SF Pro (it is
   the system font there and the Live Activity sits next to system text).
   On the web the system font would be Segoe UI on Windows and Roboto on
   Android; Inter is what the hub ships, so the web matches the hub
   (decided, W1).
4. **A manual appearance switch** (Auto / Dark / Light). The hub has one, the
   phone follows the system only. A browser on a desk is often in a lit
   room at night, and the switch is cheap.
5. **Hover, focus and keyboard states.** The hub and phone have none. They
   use the existing tokens (no new colours), see
   [accessibility.md](accessibility.md).
6. **Save per field with a confirmation**, not a "Save" pill per sheet, in
   the shot list's edit panel; the bean editor keeps one "Save" pill as the
   phone's Edit sheet does.
7. **No haptics, no sound.** The phone's haptic moments become nothing; the
   visual confirmation (green check) carries them.
8. **The launch animation plays once, on the sign-in page**, not on every
   page load. A web app reloads often; replaying the wake would be
   decoration.
9. **Sheets only at phone width.** Wider screens use a side panel for the
   shot editor and a centred dialog for small confirmations.
10. **Charts later**, in the palette's neutral tones (crema is not a chart
    colour).

## Web design questions (answered 26 Nov)

- **W1. Font:** Inter, self-hosted.
- **W2. Pure black in dark mode** on desktop too: yes; look at it on real
  screens and revisit if it tires the eyes.
- **W3. Appearance switch:** the hub's round button cycling Auto / Dark /
  Light; try it and see how it looks.
- **W4. Bean list:** cards at desktop width, rows at phone width.
- **W5.** Moot: ratings are whole drops (Q14).
- **W6. Shortcuts** in the shot list: yes, listed behind `?`.
