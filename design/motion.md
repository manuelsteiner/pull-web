# Motion

The firmware (`pull-hub/ui/src/screens/*.rs`, `ui/src/motion.rs`) is the
source of truth for curves and durations. The phone guide's
[motion.md](../../pull-app/design/motion.md) lists every hub animation with
its firmware line; this file does not repeat that table. It says which of
those motions the web uses, gives them as CSS, and adds the few the web
needs that the hub and phone don't have.

## Rules

The phone guide's five rules apply unchanged: every animation means
something; nothing loops except the breathing hint, a running drop and a
draining countdown; an empty status area means all is well; an element moves
only when its meaning changes; reduced motion turns movement into fades.

On the web that means in particular:

- **Page loads don't animate.** Content is just there. A rise is for content
  that *arrives* while you look (a shot the hub just uploaded, a "Saved"
  confirmation), not for every render.
- **No skeleton shimmer, no spinners** for things under ~300 ms. For longer
  work show what is happening in words or a progress bar ("Uploading 2 of 4",
  a bar in `--muted` on `--track`).
- **Hover is instant** (a background change with no transition, or at most
  100 ms). Hover is not a meaning change, so it gets no motion.

## Curves and durations as CSS

```css
:root {
  /* Curves, named as in the phone guide */
  --ease-standard:  cubic-bezier(.2, .8, .2, 1);     /* spec "ease-out": lifts, unfold/fold, panels, toast move */
  --ease-overshoot: cubic-bezier(.3, 1.4, .5, 1);    /* paddle swing; unused on the web so far */
  --ease-css:       cubic-bezier(.25, .1, .25, 1);   /* CSS `ease`: rises, fades, colour changes, check draw */
  --ease-in:        cubic-bezier(.42, 0, 1, 1);      /* countdown crema drain */
  --ease-in-out:    cubic-bezier(.42, 0, .58, 1);    /* breathing, status icon blink */
  --ease-cubic-out: cubic-bezier(.33, 1, .68, 1);    /* ≈ 1 − (1 − t)³, the hold pill fill */

  /* Durations from the firmware */
  --t-crossfade: 500ms;   /* screen cross-fade, lib.rs:55 */
  --t-rise:      600ms;   /* rise, common.rs + done.rs */
  --t-fade:      300ms;   /* word fade, slot morph */
  --t-fold:      500ms;   /* status word unfold/fold, chip fade */
  --t-check:     500ms;   /* done check draw-in, done.rs:240 */
  --t-panel:     450ms;   /* sheet / panel slide, phone mockup */
  --t-breathe:   2600ms;  /* ready hint */
  --t-breathe-run: 1600ms;/* running drop */
  --rise-distance: 6px;   /* the hub's prototype px; the web is read at desk distance, keep 6 */
}
```

Don't substitute the CSS keywords: `ease-out` is `(0, 0, .58, 1)`, not the
standard curve, and `ease-in-out` happens to equal `--ease-in-out` but
should still go through the variable so all curves live in one place.

## Keyframes

```css
@keyframes rise {        /* common.rs `Rise`: opacity 0→1, translateY 6px→0, CSS ease */
  from { opacity: 0; transform: translateY(var(--rise-distance)); }
  to   { opacity: 1; transform: none; }
}
@keyframes breathe {     /* common.rs `breathe`: .35 ↔ 1, ease-in-out, starts at full */
  0%, 100% { opacity: 1; }
  50%      { opacity: .35; }
}
@keyframes draw {        /* SVG stroke draw-in: set --len to the path length */
  from { stroke-dashoffset: var(--len); }
  to   { stroke-dashoffset: 0; }
}
@keyframes blink {       /* status.rs: icon 1 → .35 → 1, twice, 1.5 s each */
  0%, 100% { opacity: 1; }
  50%      { opacity: .35; }
}

.rise    { animation: rise var(--t-rise) var(--ease-css) both; }
.breathe { animation: breathe var(--t-breathe) var(--ease-in-out) infinite; }
```

The firmware's breathe starts at full opacity (shifted half a period,
`ready.rs:309-311`); the keyframes above start at 1 for the same reason.

## What the web uses

| Motion | Where on the web | CSS | Means | From |
|---|---|---|---|---|
| Rise | A shot row the hub just uploaded; "Saved" lines; a toast's text; newly added photo tiles | `rise 600ms --ease-css` | "This just arrived" | `common.rs:18-35` |
| Staggered rise | Only the sign-in page: logo, word, form (100–150 ms apart) | `animation-delay` | "PULL is waking up" | spec "Motion" |
| Check draws in | After the server confirmed a save, a pick, a pairing | `draw 500ms --ease-css`, `--len: 18` on the 16 px check | "Saved" | `done.rs:240` |
| Muted → green check | An edit sent, not yet confirmed: muted check; on 200, green (400 ms colour transition) | `transition: color 400ms var(--ease-css)` | "The server has it" | phone `saved()` |
| Status announce | A problem appears in the top bar status area (hub offline, upload failed): fade in 500 ms, word unfolds (`max-width` 0 → auto, 500 ms standard), icon blinks twice, word folds after 3 s, the amber icon stays | see components.md | "Something is wrong" | `status.rs:14-20, 63-136` |
| Problem cleared | Icon fades out 500 ms | `transition: opacity 500ms` | | `status.rs:75` |
| Toast | "3 shots synced"-style: status area fades out 400 ms, toast fades in 400 ms and drops 6 px (500 ms standard), holds 2.6 s, leaves the same way | | "Done, by itself" | `status.rs:153, 251-263` |
| Logo draw-in (note: the hub's setup page draws it with the standard curve, the firmware's wake with CSS `ease`; the web follows the firmware) | Sign-in page only: outline 1400 ms (`--len: 150`), crema curve 1000 ms from 800 ms (`--len: 14`), "PULL" rises at 1000 ms | `draw`, `rise` | | `wake.rs:114-117` |
| Panel slide | Shot edit panel from the right (desktop), sheet from the bottom (phone width) | `transform 450ms --ease-standard` | "On top of the list, which is still there" | phone sheets |
| Dialog | Fade + scale .98 → 1, 300 ms CSS ease; scrim fades 300 ms | | | |
| Bag morph | The hub preview in the bean editor: bag holds 800 ms, then shrinks to .86 and fades while "40 g" fades in and grows .9 → 1 (400 ms CSS ease). Replay button "Play" under the preview. | | "This is what the hub will show" | `ready.rs:21-25, 435-456` |
| Breathe | Only inside the hub preview's hint line, and a running drop if a live run is ever shown | `breathe` | | `common.rs:38-45` |
| Photo reorder | Tiles move to their new place, 300 ms standard (FLIP) | | "It moved here" | |
| Upload progress | A bar fills linearly with real progress; no easing | | | |
| Undo toast | "Shot deleted · Undo", 10 s, then fades 300 ms | | "This closes by itself" | |

Not used on the web: the hold pill, the paddle swing, the cold and warm
shot screens, the done-screen lift and countdown, the cleaning screens, the
sleep animation, the tab bar hide. The web shows none of those states.

## Reduced motion

```css
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 1ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 1ms !important;
    scroll-behavior: auto !important;
  }
  /* Keep meaning that motion carried, as fades of the original length: */
  .rise          { animation: fade var(--t-rise) var(--ease-css) both !important; }
  .check-draw    { animation: fade var(--t-check) var(--ease-css) both !important; }
  .breathe       { animation: none !important; opacity: 1; }
}
@keyframes fade { from { opacity: 0; } to { opacity: 1; } }
```

The same split as the phone guide: rises, lifts, slides and the bag morph
become plain opacity fades (or appear instantly), breathing holds at full
opacity, the status word stays open for its 3 s and then disappears without
the fold. Progress bars keep moving: they are information, not decoration.

Also respect the in-app setting: the hub preview's "Play" button is the only
way the bag morph runs, so a user never gets it uninvited.

## Timing in scripts

Where an animation is driven from code (the status announce sequence, the
toast, the preview), compute values from "time since start" like the
firmware's `Tween::at` (phone guide, "How to drive the sequences"), or chain
CSS with `animation-delay`. Don't chain `setTimeout`s that each start a
transition; a tab in the background throttles timers and the sequence comes
apart.
