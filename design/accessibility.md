# Keyboard, focus and accessibility

The hub and phone are touch-only and fixed; the web gets a keyboard, a
mouse, zoom and screen readers. The design rules don't change for them: no
new colours, no decoration. Target: WCAG 2.2 AA.

## Focus

- Every interactive element has a visible keyboard focus: a 2 px `--focus`
  (crema) ring with 2 px offset, `:focus-visible` only, so mouse clicks don't
  leave rings.

  ```css
  :focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; border-radius: inherit; }
  input:focus, textarea:focus, select:focus { border-color: var(--crema); }   /* as the setup page */
  ```

- Crema as the focus colour is the one meaning the web adds to the palette
  (the spec's light-palette table lists "focus ring" for crema). It is a
  ring, never text, so crema's 3.7:1 on paper passes the 3:1 rule for
  focus indicators. Don't use crema for anything else on a page where focus
  could be confused with it.
- Focus order follows the visual order. Opening the shot panel or a dialog
  moves focus into it (the first field, or the close button for read-only
  content); closing returns focus to the row or button that opened it.
  Dialogs trap focus (native `<dialog>` does).
- A "Skip to content" link as the first element, visible on focus.

## Keyboard

| Where | Keys |
|---|---|
| Everywhere | `Tab` / `Shift+Tab`, `Enter` / `Space` on buttons, `Escape` closes the open panel, sheet or dialog |
| Shot list | `↑` / `↓` or `j` / `k` move between rows (roving tabindex), `Enter` opens, `1`–`5` rate the focused or open shot, `0` clears, `e` focuses grind, `?` shows the list (open question W6) |
| Rating drops | `←` / `→` step 1, `Home` / `End` 1 / 5, `0` or `Delete` clears |
| Photos | `Alt+←` / `Alt+→` move the focused tile (the first is the cover), `Delete` removes it (with undo) |
| Comboboxes (roaster, bean) | ARIA combobox pattern: type to filter, `↓` opens, `Enter` picks |
| Forms | `Enter` in a single-line field saves that field (shot panel) or submits (bean editor); `Ctrl/⌘+Enter` saves from a textarea |

Shortcuts never fire while typing in a field. Single-letter shortcuts can be
turned off (WCAG 2.1.4) with a toggle in the `?` overlay.

## Screen readers

- Landmarks: `header` (top bar), `nav`, `main`, the shot panel as
  `aside aria-label="Shot"`, dialogs with `aria-labelledby`.
- One `h1` per page (the page title); day headers are `h2`; card titles
  `h3`.
- The status area is `role="status"` / `aria-live="polite"`: the problem word
  is announced once, like its visual announce. A failed save is announced
  there ("Not saved: …").
- Save confirmations: the green check has `aria-hidden`; the field's
  description gets "Saved" via a polite live region, so the confirmation
  reaches screen reader users too.
- Numbers read naturally: "28.6 s" is fine as text; the big number gets
  `aria-label="28.6 seconds"`. Ratios "1:2.0" get `aria-label="ratio 1 to 2.0"`.
- Small caps tags are sentence case in the markup and uppercased in CSS, so
  they are read as words.
- Images: bag photos `alt="Hartume, photo 2 of 4"`; the cutout
  `alt="Hartume bag cutout"`; decorative drops `aria-hidden="true"`.
- Rating drops: radiogroup with hidden radios (components.md), read as
  "Rating, 4 of 5".
- Live rows (a shot the hub uploads while the page is open) are announced
  politely once: "New shot, Hartume, 28.6 seconds", at most one per 10 s.

## Colour and contrast

- Text contrast from the spec: dark `--text` on `--background` ~18:1,
  `--muted` ~5.9:1; light 15.4:1 and 5.0:1. Both pass AA for body text.
- `--dim` (3.1:1 in light) is for skippable notes only, never for anything
  you can click or must read to act (the phone guide's rule).
- **Meaning never rests on colour alone**: amber problems have an icon and a
  word; green confirmations have a check and "Saved"; a validation error has
  a message; the hub dot on the Hubs page has "seen 3 min ago" next to it.
- `forced-colors: active` (Windows high contrast): let the system colours
  take over, keep borders on cards, fields and pills (`border: 1px solid
  CanvasText` where we draw them with `--card-border`), and draw the drop and
  the rating drops with `currentColor`.

## Zoom, text size, motion

- Works at 200 % zoom and with a 24 px default font: sizes in `rem`, layouts
  reflow to the phone layout instead of scrolling sideways (WCAG 1.4.10).
- Text spacing overrides (WCAG 1.4.12) don't clip: no fixed heights on text
  containers; the hub preview is the exception (it is a picture of the hub,
  and its text is duplicated in the form).
- `prefers-reduced-motion`: motion.md.
- `prefers-contrast: more`: `--muted` steps to `--text`, `--hairline` to
  `--muted` for borders.

## Pointer and touch

- Targets at least 44 × 44 px at phone width, 32 × 32 on desktop (WCAG 2.5.8
  minimum is 24); rating drops get padding to reach that.
- Hover reveals nothing essential: the photo tile's ✕ is also reachable by
  focus and, on touch, always visible.
- Drag to reorder has a keyboard and a button alternative (WCAG 2.5.7).

## Forms

- Every field has a visible label (no placeholder-only fields; placeholders
  are examples in `--dim`, like the setup page's).
- Errors: `aria-invalid`, the message tied with `aria-describedby`, focus to
  the first invalid field on submit, the message says how to fix it ("Target
  must be 1 to 255 g").
- Autocomplete off for grind and note; `inputmode="decimal"` for dose,
  `inputmode="numeric"` for target and bag size.
- Sign-in: the username field has `autocomplete="username webauthn"` so the
  browser offers passkeys directly; the password field
  `autocomplete="current-password"`; the OIDC button is a plain link-styled
  pill ("Sign in with Pocket ID", named after the configured provider).
