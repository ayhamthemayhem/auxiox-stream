# 0007 — The Auxiox brand violet instead of an accent taken from album art

- Status: accepted
- Date: 2026-12-16
- Requirements: §12.1 Styling ("accent colour taken from the current album art, computed on
  the server and delivered with the image metadata"), §12.1 Accessibility (WCAG 2.2 AA)

## Context

§12.1 asks for an accent colour taken from the current album art. Nothing built it yet: the
PWA used one fixed orange accent.

The owner asked for a new look built on the Auxiox brand violet (`#a020f0`, from the Auxiox
website's design system), dark like the big streaming apps. The design that came out of that
request (DESIGN.md, "the house sleeve") uses the violet for one job only: it marks what is
playing (the playing track's row, the progress line) and the controls that start playback.
Album covers are always shown in full colour, so each album's own colours are already on
screen wherever its art is.

An accent that changes with every album would break that rule. Every page would take on a
new colour as the music changes. Contrast would also need checking against every cover's
colours, not one tested pair: white on `#a020f0` is 5.3:1 and `#c084fc` on the ink ground is
6.9:1.

## Decision

- The accent is the fixed brand violet. It is not computed from the album art.
- The server does not compute a dominant colour for images in v1.
- The light, dark and system themes from §12.1 remain. Dark is now the default and light
  ("paper") and "match system" are choices in Settings.

## Consequences

- The PWA keeps one accent colour, tested for contrast once, in `web/src/app.css`.
- If the full-screen now-playing view (M3) should take on the colours of the playing album's
  art (for example as its backdrop), that is a new decision for M3. It would need the server
  to compute the colour, as §12.1 described.
