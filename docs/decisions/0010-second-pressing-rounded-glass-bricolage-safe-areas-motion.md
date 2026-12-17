# 0010 — The second pressing: rounded, glass, Bricolage Grotesque, safe areas and motion

- Status: accepted
- Date: 2026-12-17
- Requirements: §12.1 Styling, §12.1 Accessibility ("reduced motion support"), §12.1 Layout
  ("responsive from 360 px phones to desktop")

## Context

The web client's look ("the house sleeve", DESIGN.md) took three things from the Auxiox brand
(the website repo's DESIGN.md): the spot violet, the ink, and IBM Plex Sans with square
corners everywhere. After three critique rounds the owner found the result flat and
under-designed in places, the player most of all, and the type too technical. They asked to
bring roundness back where it belongs, add some glassy depth, keep the textures, colours and
design language, and find a less technical typeface.

Installed as a home-screen app on an iPhone, the page also ran under the status bar. The app
declares `viewport-fit=cover` and a `black-translucent` status bar, but nothing kept clear of
the safe-area insets, so the back links at the top left sat under the clock and could not be
tapped. Panels, drawers and menus appeared and vanished with no transition.

## Decision

- **Typeface: Bricolage Grotesque** (OFL), self-hosted as a variable woff2 with its optical
  size axis (12–96) and weights 300–800, width pinned at 100, latin and latin-ext. Optical
  sizing makes text sizes open and quiet and display sizes tight and characterful. It has
  tabular figures, which the Tabular Rule needs (DM Sans and Hanken Grotesk do not). Figtree,
  Instrument Sans, Onest and Schibsted Grotesk were the other candidates. A metric-matched
  Arial fallback keeps the layout steady while it loads. IBM Plex Sans is removed.
- **Roundness Rule** instead of square corners: records are rounded squares that round with
  their size, people and playback are round, controls take 10px, and what floats is rounder
  than what rests. Tracklist rows and tables stay square on their hairlines.
- **Glass Rule:** only what floats over the moving page is frosted glass (ink at 80–92% with
  `blur(24px) saturate(160%)`, a 1px light edge, a top sheen and a deeper shadow). It falls back
  to the solid ink where the browser cannot frost or the visitor asks for reduced
  transparency. The desktop player becomes a floating glass bar held 8px off the edges.
- **Safe Area Rule:** `--safe-*` tokens from `env(safe-area-inset-*)`. The page starts below
  the status bar under a frosted strip of rail ink, and the tab bar, the player, sheets and the
  rail keep clear of the notch and the home indicator.
- **Motion:** sheets, drawers, panels, menus, popovers, the player, the toast, the selection bar
  and the update banner animate in on a long ease-out and out quicker. Phone sheets close with a
  swipe down from their header. Under reduced motion nothing animates and sheets close at once.

The spot violet, the ink plies, the duotone, the spec lines and the One Job Rule are unchanged.

## Consequences

- The app departs from the brand's typeface and corners. If the website adopts the second
  pressing, the brand DESIGN.md should follow; until then the app's DESIGN.md is the source for
  the app.
- The font payload is 105 KB (75 KB latin, 30 KB latin-ext), against 66 KB for IBM Plex Sans.
  Latin-ext loads only for pages that use it, and the optical size axis is most of the
  difference.
- `scripts/third-party-licenses.sh` and `licenses/` carry the Bricolage Grotesque licence.
- Closing a sheet now waits for its exit animation (at most 500ms) before `close()`. Code that
  needs the dialog closed at once must not rely on `open` changing in the same tick.
- Glass costs a backdrop blur per floating surface. There are at most a few on screen at once,
  and the reduced-transparency fallback removes it.
