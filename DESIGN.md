---
name: Auxiox
description: A self-hosted music server dressed in a record label's house style. Ink stock, one violet spot ink, warm bold titles, rounded sleeves, frosted glass for what floats, a spec line on every release.
colors:
  rail-ink: "#0d0c0e"
  ground-ink: "#121113"
  sheet-ink: "#1c1a1e"
  lifted-ink: "#26232a"
  hairline: "#2a272e"
  rule: "#1f1c22"
  control-border: "#6b6471"
  paper-white: "#f3f0f5"
  muted-grey: "#a39ca9"
  faint-grey: "#888190"
  spot-violet: "#a020f0"
  spot-violet-hover: "#9333ea"
  spot-violet-pressed: "#7e22ce"
  violet-on-ink: "#c084fc"
  pure-white: "#ffffff"
  danger-red: "#f87171"
  warn-amber: "#fbbf24"
  ok-green: "#4ade80"
  paper-rail: "#ece8ef"
  paper-ground: "#f6f4f7"
  paper-sheet: "#ffffff"
  paper-lifted: "#e6e1ea"
  paper-hairline: "#dcd7e0"
  paper-rule: "#e8e4eb"
  paper-control-border: "#857e8a"
  print-black: "#1a1a1a"
  paper-muted: "#5d5663"
  paper-faint: "#6f6875"
typography:
  display:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "clamp(2.25rem, 5vw, 5rem)"
    fontWeight: 750
    lineHeight: 1.02
    letterSpacing: "-0.015em"
  headline:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "2.25rem"
    fontWeight: 750
    lineHeight: 1.15
    letterSpacing: "-0.025em"
  title:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: "-0.01em"
  lead:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.1rem"
    fontWeight: 400
    lineHeight: 1.35
  body:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
    fontFeature: "tnum"
  spec:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.85rem"
    fontWeight: 400
    letterSpacing: "0.01em"
    fontFeature: "tnum"
  label:
    fontFamily: "Bricolage Grotesque, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.78rem"
    fontWeight: 600
  mono:
    fontFamily: "ui-monospace, SF Mono, Menlo, Consolas, monospace"
    fontSize: "max(0.85em, 0.75rem)"
rounded:
  xs: "4px"
  sm: "8px"
  md: "10px"
  lg: "14px"
  xl: "20px"
  full: "999px"
spacing:
  sidebar: "232px"
  tabbar: "58px"
  player: "72px"
  player-mobile: "60px"
  float-gap: "8px"
  module: "168px"
  module-mobile: "140px"
  page-x: "2.5rem"
  page-y: "2rem"
components:
  button:
    backgroundColor: "transparent"
    textColor: "{colors.paper-white}"
    rounded: "{rounded.md}"
    padding: "0 1rem"
    height: "38px"
  button-primary:
    backgroundColor: "{colors.paper-white}"
    textColor: "{colors.ground-ink}"
    rounded: "{rounded.md}"
    padding: "0 1rem"
    height: "38px"
  button-primary-hover:
    backgroundColor: "{colors.pure-white}"
  button-play:
    backgroundColor: "{colors.spot-violet}"
    textColor: "{colors.pure-white}"
    rounded: "{rounded.full}"
    padding: "0 1.25rem 0 1.1rem"
    height: "38px"
  button-play-hover:
    backgroundColor: "{colors.spot-violet-hover}"
  button-play-active:
    backgroundColor: "{colors.spot-violet-pressed}"
  player-play:
    backgroundColor: "{colors.spot-violet}"
    textColor: "{colors.pure-white}"
    rounded: "{rounded.full}"
    size: "40px"
  input:
    backgroundColor: "{colors.sheet-ink}"
    textColor: "{colors.paper-white}"
    rounded: "{rounded.md}"
    padding: "0.55rem 0.75rem"
    height: "40px"
  card:
    backgroundColor: "{colors.sheet-ink}"
    rounded: "{rounded.lg}"
    padding: "1.1rem 1.25rem"
  badge:
    backgroundColor: "{colors.lifted-ink}"
    textColor: "{colors.muted-grey}"
    rounded: "{rounded.xs}"
    padding: "0.1rem 0.5rem"
  nav-item-active:
    backgroundColor: "{colors.lifted-ink}"
    textColor: "{colors.paper-white}"
    rounded: "{rounded.sm}"
    height: "38px"
  player-bar:
    backgroundColor: "rail ink at 80%, frosted"
    rounded: "{rounded.xl}"
    height: "72px"
---

# Design System: Auxiox

## Overview

**Creative North Star: "The House Sleeve", second pressing**

Auxiox dresses like a record label's house style. Every surface is printed on ink stock in plies that sit a shade apart, titles are set bold in Bricolage Grotesque, and every release carries a spec line the way a sleeve carries its catalogue data. One spot ink, the Auxiox brand violet, is held back for a single job: it marks what is playing and the control that starts playback. Everything else is ink, paper-white type and hairline rules.

The second pressing (December 2026, ADR 0010) keeps the stock, the inks, the spot violet, the duotone and the spec lines, and changes the material: the first pressing's square corners and IBM Plex Sans read as under-designed and technical. Records are now rounded squares that rest on the page with a soft shadow; people, playback and lights are round; and what floats over the moving page (the player, the tab bar, menus, the toast, sheets) is frosted glass: ink with the page blurred behind it. The face is warmer and the motion has an arrival and a departure.

The house prints its artists the same way: a person's photograph goes through the house duotone and a fine halftone screen, in a disc, while album covers stay in full colour, because a cover is the record's own art and a portrait is the label's. When there is no art, the label prints its own sleeve: the title set in bold type on a lifted ply. The system still refuses the streaming default of pages washed with cover-colour gradients; Spotify is the craft bar for density and the player, not the look.

The violet, the ink and the mark ("the light that is on", now a rounded square) come from the Auxiox brand (the website repo's DESIGN.md, one directory up). The app's inks are warmed faintly toward violet rather than the brand's neutral Off Ink.

**Key Characteristics:**
- Ink plies rank what rests: rail below the ground, sheets and lifted sheets above. What floats is frosted glass with a shadow.
- One spot ink, used only for what is playing and the control that starts playback.
- Records are rounded squares; people, playback and lights are round; controls are softly rounded; what floats is rounder than what rests.
- Bold, warm titles in Bricolage Grotesque; every number tabular.
- A spec line under every title: format, year, counts, separated by middle dots.
- Person photos in the house duotone through a halftone screen; covers in full colour. Small, in lists, photos print in plain grey.
- Dark by default; a light "paper" print of the same sleeve is opt-in.

## Colors

Black stock warmed a breath toward violet, paper-white type, and one violet spot ink.

### Primary
- **Spot Violet** (#a020f0): the Auxiox brand violet. The fill of the play control (`.btn.play`, the player's round play button), the filled part of the seek bar and the mini player's progress hairline, the play disc on the card of the album that is playing, and the brand mark. Hover deepens to #9333ea, pressed to #7e22ce. A disabled Play (nothing in the library plays in this browser) is neutral, not a faded violet.
- **Violet on Ink** (#c084fc): the spot ink as text and line work on the dark ground: the playing row's title, the playing level bars, the player's format line and format chip, the hover play glyph in a tracklist. On paper it becomes #7e22ce.

### Neutral
- **Rail Ink** (#0d0c0e): the sidebar and the auth backdrop: the ply below the ground. At 80% and frosted it is the glass of the player, the mobile tab bar and the strip under the phone's status bar. Also the browser chrome colour.
- **Ground Ink** (#121113): the page.
- **Sheet Ink** (#1c1a1e): cards, inputs, the playing row.
- **Lifted Ink** (#26232a): the active nav item, the chosen option of a choice (theme switch, sharing and edition cards), the marked tracklist row, the play disc on search hits, badges, empty cover sleeves, the unfilled slider track. At 84% and frosted it is the glass of menus, the toast, popovers and the selection bar.
- **Hairline** (#2a272e): table header rules, tracklist rows, tab underlines.
- **Glass Edge** (`--edge`, white at 8%; print black at 8% on paper): the 1px edge of every pane of glass. Its top catches the light (`--sheen`, an inset 1px of white at 6%).
- **Control Border** (#6b6471; #857e8a on paper): the edge of buttons and inputs, at 3:1 or better against the ground, so a control reads as one before it is hovered.
- **Rule** (#1f1c22): quieter dividers: card edges, table body rows, the sidebar's right edge and user divider.
- **Paper White** (#f3f0f5): body text, the paper-stock primary button, focus rings.
- **Muted Grey** (#a39ca9): spec lines, secondary text, inactive nav, field labels, table headers.
- **Faint Grey** (#888190): placeholders, tertiary text.
- **Status**: danger #f87171, warn #fbbf24, ok #4ade80; text-only signals, never fills.

### Paper theme
The opt-in light print swaps the plies for paper (rail #ece8ef, ground #f6f4f7, sheet #ffffff, lifted #e6e1ea), hairlines for #dcd7e0 and #e8e4eb, text for Print Black #1a1a1a with muted #5d5663 and faint #6f6875, and inverts the primary button to black stock with white type. Status colours deepen (#b91c1c, #a16207, #166534). The spot violet #a020f0 stays the same; violet-as-text becomes #7e22ce.

### Named Rules
**The One Job Rule.** Violet marks what is playing and the control that starts playback. Nothing else. If a violet element does neither, it is wrong. The brand mark is the one standing exception, as the brand's own light.

**The Ply Rule.** What rests is ranked only by ply: rail, ground, sheet, lifted. No coloured panels, no gradients, no tinted cards.

**The Glass Rule.** Glass is for what floats over the moving page and nothing else: the player, the phone tab bar and status-bar strip, menus, popovers, the search dropdown, the toast, the selection bar, sheets and the play discs on covers. It is ink at 80–92% with `--frost` (blur 24px, saturate 160%), a glass edge, the sheen and `--shadow`. Text on glass is paper white or muted grey only, so it keeps its contrast whatever passes beneath. Where the browser cannot frost, or the visitor asks for reduced transparency, glass falls back to the solid ink it is made of.

**The Paper Stock Rule.** Every primary action that does not start playback (save, sign in, create, apply) is printed in paper stock (`.btn.primary`): paper white on dark, print black on paper.

## Typography

**Body and Display Font:** Bricolage Grotesque (variable, weights 300 to 800 and optical size 12 to 96, width pinned at 100; self-hosted latin and latin-ext subsets under the OFL), with a size-adjusted Arial fallback (`Bricolage Fallback`) so nothing reflows when it arrives, then ui-sans-serif and system-ui. One family does all the work: `font-optical-sizing: auto` lets a display title take the face's tight, ink-trapped display cut while body text gets its open text cut. A warm grotesque in place of IBM's corporate face; it has tabular figures, which the Tabular Rule needs.
**Mono:** the system monospace stack, only for literal code: paths, config keys, decoder messages and the search filter chips. `code` is set at max(0.85em, 0.75rem) everywhere. Catalogue numbers, matrix codes and barcodes are data, not code: Bricolage, tabular, never broken across lines.

The whole document sets `font-variant-numeric: tabular-nums`, so track numbers, durations, counts and sample rates always align.

### Hierarchy
- **Display** (750, clamp(2.25rem, 5vw, 5rem), line-height 1.02, -0.015em; the display cut is already tight): the release or artist name in a detail page's hero, beside the cover or portrait.
- **Headline** (750, 2.25rem, 1.15, -0.025em; 1.75rem under 760px): page titles (`h1`) such as Albums, Artists, Settings, and the track title in now playing on wide screens. The sign-in card's title is 1.75rem.
- **Title** (700, 1.25rem, 1.15, -0.01em): section heads (`h2`) such as Tracks, Members, Albums. `h3` is 600 at 1rem.
- **Lead** (1.1rem): the one step between body and title: the artist line under a display title, the names in now playing's liner note (600), the search page's big input, the top search result.
- **Body** (400, 15px, 1.45): running text. Track names are 550; card titles 650; the wordmark 700 at 1.2rem, -0.02em. Control and table text (buttons, menu items, table cells, disc heads) is 0.9rem.
- **Spec** (400, 0.85rem, +0.01em, muted): the line under every title: `Album · 2011 · 8 tracks · 32 min`.
- **Label** (600, 0.78rem, muted): table and tracklist column heads, field labels (600, 0.85rem). Badges are 600 at 0.75rem.

### Named Rules
**The Spec Line Rule.** Every page head and release carries a spec line under its title: facts joined by middle dots, muted, tabular. Audio quality is written as the format line: `FLAC · 24 bit · 96 kHz`, `MP3 · 320 kbps`, `DSD64` (produced only by `formatLine` in `web/src/lib/format.ts`).

**The Tabular Rule.** Every number is tabular. Never turn it off for a column of times, counts or rates.

**The 11px Floor.** No text is set below 0.75rem (11.25px at the 15px root): not badges, not tab-bar labels, not a table's source column. Smaller is not quieter, only unreadable; make it muted instead.

**The Ramp Rule.** Sizes come from the ramp above and nowhere else: 0.75, 0.78, 0.85, 0.9, 1, 1.1, 1.25, 1.75, 2.25rem and the display clamp. A size between two steps is a mistake, not a nuance.

## Layout

A fixed 232px rail on the left (brand mark, search, navigation, jobs, user) and content on the right; a 72px player of smoked glass floats 8px (`--float-gap`) off the bottom and sides, over the rail's foot and the page, which scrolls on beneath it. The rail's own things end above it. Under 760px the rail is replaced by a 58px frosted tab bar (plus the safe-area inset) and a 60px mini player floats 8px above it as a rounded card.

The bottom of the page belongs to the player and, on phones, the tab bar; the layout publishes their combined height (gaps included) as `--chrome-bottom`, and every sticky bar (a selection bar, the review Accept header) sits above it.

**The Safe Area Rule.** The installed app runs edge to edge (`viewport-fit=cover`, a translucent status bar), so the phone's notch, rounded corners and home indicator are the layout's to keep clear, through `--safe-top`, `--safe-right`, `--safe-bottom` and `--safe-left` (the `env(safe-area-inset-*)` values; 0 in a browser tab). The page starts below the status bar, under a strip of frosted rail ink the height of `--safe-top`, so what scrolls up passes beneath the clock blurred, never sharp; back links, sheets, now playing's top bar and the skip links all start below it. The tab bar, the player and every sheet from the bottom keep clear of the home indicator, and in landscape the rail, page and player keep clear of the notch's side. On phones the library's index pages (Albums, Artists, Tracks, Playlists) carry a row of sub-tabs under the page, since the tab bar has one Library slot.

Pages pad 2rem 2.5rem 3.5rem (1.25rem 1rem 2rem on mobile) to a 1440px max width. Page heads align title and actions on the baseline row with 1.75rem below; sections are separated by 2.75rem with 0.9rem under their `h2`.

**The One Module Rule.** One cover module (168px, 140px on mobile) drives every grid: grids are `repeat(auto-fill, minmax(var(--module), 1fr))` with 1.75rem by 1.25rem gaps, and the player's art is a third of a module. Grids reflow by whole columns of it.

Breakpoints observed: 760px (mobile shell; tracklists drop the key and tempo columns; hero actions keep to Play, Shuffle and ⋯), 1100px (tracklists drop the format column; the player bar drops its volume slider, the mute button stays) and 1280px (the player bar folds its format chip and key-and-tempo figures into a format line under the artist). Pages use the full content width; only forms and reading columns (settings, sign-in, about text) are capped.

## Elevation & Depth

Three depths. The page and its panels rest, ranked by ply. Records rest on the page like sleeves on a table, with a soft shadow beneath. What floats over the page is glass with a deeper shadow. Raised surfaces (cards, the chosen segment of a switch, the active nav item, primary and play buttons) catch light along their top edge.

**Shadow Vocabulary:**
- `--shadow`: `0 1px 2px rgb(0 0 0 / 0.35), 0 18px 44px -14px rgb(0 0 0 / 0.75)` (on paper `rgb(26 26 26 / 0.08)` and `0 18px 44px -16px rgb(26 26 26 / 0.28)`): only for what floats: the player, menus, sheets, the toast, popovers, the search dropdown, the selection bar, the update banner, the play disc on a cover, a row being dragged. Now playing does not float: it replaces the page on ground ink, with no shadow.
- `--shadow-sleeve`: `0 1px 2px rgb(0 0 0 / 0.4), 0 12px 26px -16px rgb(0 0 0 / 0.85)`: every cover, portrait and playlist sleeve. The negative spread scales it with the sleeve: a list thumbnail barely casts one, a hero clearly does.
- `--sheen`: `inset 0 1px 0 rgb(255 255 255 / 0.06)` (white at 70% on paper): the lit top edge of cards, glass, the active nav item and chosen segments. Primary and play buttons carry a brighter one of their own (white at 50% and 22%).
- `inset 0 0 0 1px rgba(255, 255, 255, 0.06)`: the hairline that keeps a dark cover's edge on the ink ground.
- `inset 0 0 0 1px` in faint grey or violet-soft: outlined badges and the player's format chip, drawn inside so they never add size.

## Motion

Things arrive on a long exponential ease-out and leave quicker than they came, the way they came. One family of curves and durations (`app.css`): `--ease-out` cubic-bezier(0.22, 1, 0.36, 1) for arrivals, `--ease-in` cubic-bezier(0.5, 0, 0.75, 0) for departures, `--ease-sheet` cubic-bezier(0.32, 0.72, 0, 1) for anything that slides the length of the screen; `--t-quick` 140ms (menus, popovers, presses), `--t-open` 320ms, `--t-close` 200ms.
- **Sheets** (`Sheet.svelte`): CSS keyframes on `[open]`; to close, the sheet takes a `closing` class, plays its way out, then calls `close()`. The backdrop fades with it. Phone sheets slide 420ms in and 260ms out; a swipe down drags the sheet with the finger and lets it go from there.
- **Menus and popovers**: `@starting-style` and `allow-discrete` transitions on the popover, so they open everywhere and close with a fade where the browser can; elsewhere they simply go.
- **The player, the toast, the selection bar, the offline line and the update banner**: Svelte transitions, timed through `ms()` in `lib/motion.ts`, which gives 0 under reduced motion.
- **Presses**: buttons give to 0.97, round icon buttons to 0.9, the play disc to 0.94; a cover's sleeve lifts 3px under the pointer.
- **Reduced motion**: every animation and transition runs in 0.01ms and the Svelte ones in none; sheets close at once.

## Shapes

**The Roundness Rule.** Records are rounded squares, people and playback are round, controls are softly rounded, and what floats is rounder than what rests.
- **Records** (`Cover.svelte`): album covers, playlist sleeves and printed sleeves round with their size, `clamp(4px, 4.5%, 12px)`: 4px on a list thumbnail, 8px on the grid, 12px on a hero. A playlist's four-cover mosaic rounds as one sleeve, its inner covers square. A context can set `--r-cover` (the player's art takes 8px).
- **People** (`person` covers, the artist hero portrait, search hits for people): discs, the duotone and halftone screen inside them. A person without a photo shows their initials, centred.
- **Playback**: the hero's Play is a pill; the player's and now playing's play buttons and the play on a cover are discs; the player's and now playing's icon buttons are round.
- **Lights**: the playing light beside a playlist, the reconnecting light and the offline light are dots. The brand mark is a 14px square with 4px corners.
- **Controls** (`--r-md`, 10px): buttons, inputs, selects, choice cards, segmented switches (their chosen segment `--r-sm`). Chips and tags are pills: search filter chips, admin path chips, weighted tags, external links, the Credits button and the format chip in the player.
- **Rows and items** (`--r-sm`, 8px): rail items, menu items, picker rows, queue rows, search hits, artist rows, the A–Z letters. Tracklist rows stay square on their hairlines: a liner sheet is ruled, not tiled.
- **Resting panels** (`--r-lg`, 14px): cards, notices, the load-failed box, the now playing queue column. **Floating** (`--r-lg`): menus, the toast, the selection bar, the update banner (popovers `--r-md`). **Sheets and the player** (`--r-xl`, 20px): panels, the queue drawer, the gallery, the desktop player; phone sheets round their top corners only, and the mini player takes `--r-lg`.
- Badges take `--r-xs` (4px); progress bars round their ends.

Edges are 1px hairlines, rules or glass edges, never thick borders. Sliders are a 4px rounded track with a 12px round thumb that appears on hover or focus, and always on touch screens (`hover: none`). Focus rings follow the corner of what they ring. Radios are rings with a dot.

**The Selection Rule.** Three marks, one meaning each. Tabs that switch what a page shows (an artist's Discography, Credits and Writing; the phone library tabs) take a 2px paper-white underline over the hairline. A chosen option among choices (the theme switch, sharing and edition cards, By role or By person) sits on lifted ink with the sheen. The place you are in the navigation sits on lifted ink at 700. None of them is ever violet.

## Components

### Buttons
10px corners, 38px tall, 600 weight at 0.9rem, 0 1rem padding, transitions of 0.15s on background, border and colour; a press gives a little under the finger (scale 0.97).
- **Default** (`.btn`): transparent with a control-border edge; hover fills with a 6% paper wash.
- **Primary** (`.btn.primary`): paper stock (paper white, ground-ink text) with a bright top edge; hover goes to pure white.
- **Play** (`.btn.play`): a spot violet pill with white type and a play glyph, a lit top edge and a soft shadow; hover #9333ea, active #7e22ce. It is the page's own Play in its hero (album, playlist, work, artist, label, Tracks), once per page. Play controls inside a section (a role's Play, Play these, a selection's Play) are default buttons with the solid triangle, and the triangle itself means playback only.
- **Ghost** (`.btn.ghost`): no border until hover wash. **Danger** turns the label red.
- **Disabled**: 50% opacity, no hover change.

### Inputs
10px corners, 40px, sheet ink with a control-border edge; focus raises the border to muted grey and draws a 2px paper focus ring. Field labels are 600 at 0.85rem in muted grey above the control, never placeholders alone; a hint that belongs to the label ("optional", "8+ characters") follows it in muted 400. Checkboxes take the text colour, never violet. Radios are rings: a 1.05rem circle with a 1.5px edge and a 0.5rem paper dot that grows in when chosen. A switch (the metadata sources' on and off) is a pill with a round knob. A switch that shows more (Show sources, Hide or show credits) is a checkbox with its label, not a hover reveal: nothing on a line moves under the pointer.

### Cards
Sheet ink, a rule-coloured edge, 14px corners, the sheen, 1.1rem by 1.25rem padding. Used for member cards, settings panels and the auth panel; never nested.

### Badges
4px corners, 600 at 0.75rem on lifted ink in muted grey. The outlined variant (`.badge.accent`) is transparent with a faint inset outline and paper-white text, used for quality marks written as the format line (`FLAC · 16 bit · 44.1 kHz`); it is not violet.

### Links
Text links (`.link`) always carry a faint underline (35% of their colour, 1px, offset 0.2em) that darkens to full on hover, so a link is visible without hovering. Card and row links (covers, list rows) are recognised by their shape instead and underline their title on hover.

### Navigation
Rail links are 38px rows with 8px corners, an icon and a 500-weight muted label; hover washes, active sits on lifted ink with the sheen in paper white at 700. The rail lists search, Home and the library (Albums, Artists, Tracks, Playlists), then the user's playlists with a + to make one. On the search page the rail's search slot becomes a lit "Search" row, so nothing below it moves. Admins get two labelled rows above the user at the bottom, Review matches (with a neutral count of albums waiting) and Administration, a step smaller (34px, 0.9rem); the user row opens Settings. A warn-coloured dot beside it appears only while the connection is lost. The mobile tab bar is frosted rail ink with four slots (Home, Search, Library, You), each a stacked icon and a 0.75rem label, muted when inactive; the active tab's icon sits in a soft lit pill (52 by 28px) and its label is paper white and bold; the library's sub-tabs under the page are underline tabs. Icons are 24-unit stroke SVG paths from `Icon.svelte`; Queue has its own glyph (a box over two lines) so it never reads as the playlist icons.

The Artists A–Z strip dims the letters no name starts with (faint, not links) and, on phones, scrolls in one row that fades at its right edge. Every artist known only from file tags says "From file tags" under its name, so a name listed twice reads as two sources; an admin folds one into the other with "Same person as…" in the artist's ⋯, a sheet that searches artists (the same name first), says there is no undo, and names its button for the outcome ("Make it part of June Hale").

### Signature: Cover
A rounded sleeve resting on the page (`--shadow-sleeve`); a person is a disc. Album art shows in full colour with a 2x srcset; a person's photo is filtered through `var(--duotone)` and overlaid with a 4px halftone dot screen. Under 96px (list rows, the Artists grid) the photo prints in plain grey without the screen: a column of small duotones reads as a wall of violet squares. Without art, the label prints its own sleeve: lifted ink with the title set bold in muted grey at the bottom left, clamped to three lines; at 72px or smaller it always collapses to the initials, centred.

A card's play disc (album, playlist) is a 44px circle of smoked glass with a paper glyph that rises into place on hover (always shown on touch) and turns paper stock under the pointer; only the card of the album that is playing shows it in spot violet. A search hit's play disc rests in lifted ink. The sleeve itself lifts 3px toward the pointer. The editions tag ("2 editions") is a glass pill inside the sleeve's corner. Covers are art; a wall of violet discs would drown the one that means something.

### Signature: House Duotone
Two SVG filters defined once in the layout: `#duotone` (ink, a dark violet ink, a violet-tinged grey, a pale highlight) and `#duotone-paper` (the same ramp ending on paper). Both are four-tone, luminance-mapped, and never the spot violet. The violet lives in the shadows; the middle of the ramp stays close to grey, so a portrait beside the hero's violet Play never reads as a second violet field.

### Signature: Player Bar
Smoked glass (rail ink at 80%, frosted), 72px, 20px corners, floating 8px off the bottom and sides with the glass edge, the sheen and `--shadow`, three columns. It rises into place when something starts playing. Left: 52px art with 8px corners that grows a little under the pointer, title (650), artist and queue position (0.85rem muted). Centre: round icon buttons (shuffle, previous, next, repeat) around a 40px violet play or pause disc that swells on hover and gives on press; tabular times either side of a violet-filled seek bar. Shuffle and repeat are toggles: muted when off, paper white on lifted ink when on; repeat cycles off, the whole queue, and this track (the repeat-one glyph). Right: the key and tempo in muted 600 figures ("8A · 124 BPM", the key's name in its tooltip), the format line in a violet-on-ink chip with a violet-soft inset outline, Add to playlist, Credits (a labelled button, the liner-sheet glyph and the word; the glyph alone under 1100px), Queue (lit while its drawer is open), volume (muted fill that turns paper white on hover) and close. The art captions itself "Credits" on hover and focus, since it opens the same liner note. Button tooltips carry their keys ("Pause (Space)", "Credits (C)").

On mobile it becomes a mini player: a 60px card of the same glass with 14px corners, floating 8px above the tab bar, holding art, title, format line, a violet play disc and next, with a 2px violet progress line along its foot. The hairline only shows progress; the whole mini player opens now playing, where the seek bar is.

### Signature: Tracklist
Rows on hairlines in a grid of number, title, key, tempo, format line, time and an expand chevron; column heads in the label style. Key and tempo columns appear only when some track has them, and the format column only when the files differ (one shared format is the hero's badge). The ⋯ column keeps its width on every row (44px on touch) so the times stay in one column. The whole list is one Tab stop: ↑ and ↓ move between tracks, ← and → across a track's buttons. A single click marks a row on lifted ink; a double click or a tap plays it. Key (a Camelot code) and tempo are muted tabular figures; the key's name, Open Key code and source (tags or detected) sit in its tooltip. Hovering a number swaps it for a violet play glyph. The playing row sits on sheet ink with its title in violet-on-ink and the number replaced by three violet level bars that move while playing and rest when paused or under reduced motion. It is the only violet-lit row anywhere in the app.

The tracks page is the crate view of the same rows, with cover thumbnails in place of numbers and a filter bar of plain inputs above: sort, a tempo range, a key, "Include keys that mix" and "Match what's playing". Its Play button is the page's one spot-violet control.

**Select** is the same on Tracks, an album's tracklist and a playlist: a ghost toggle (in the Tracks header, beside an album's "Tracks" heading, above a playlist's columns) that reads Done while on. A checkbox takes the number's place (a column of its own on Tracks); a click picks a row, Shift+click a run. A picked row sits on sheet ink with a 2px paper-white edge, never violet. The selection bar (`SelectionBar.svelte`) floats above the player at the foot of its list: the count, Play, Play next, Add to queue and Add to playlist (one ⋯ in words on phones), the page's own action (a playlist's Take out, undoable), and Clear. It floats, so it is a pane of glass with the shadow; it rises in when the first row is picked and drops away on Clear, and toasts keep clear of it.

### Signature: Now playing (the liner note)
The track's liner note, on ground ink over the whole screen with no shadow: it rises over the page (slides up on a phone) and settles; the cover, the title (headline scale on wide screens), the artist (lead), the format line and the transport, then the credits as a definition list (who wrote, played, produced and engineered it, where it was recorded, on which label): role labels in the label style, names at 1.1rem 600 as links with their faint underline, small portraits that show on hover or focus (always on touch). The queue follows, beside it when there is room. Loading shows muted placeholder bars; a failure says "Couldn't load the credits." with a ghost Try again; a track without credits says so and links its album. Its ⋯ holds Add to playlist…, Go to album, Go to artist and, after a rule, Close player; on a phone that menu rises as a sheet titled with the track. The transport is round: a 64px violet play disc between 44px round icon buttons. Wide screens open it from the player's Credits button or its art (or C), phones from the whole mini player; on a phone a swipe down on its top bar puts it away. A track's credits are laid out the same way wherever they show (`LinerList.svelte`): here at full size, compact under a tracklist row's chevron, and as the writers on a work page.

### Menus, sheets and the toast
- **Menu** (`Menu.svelte`, the "⋯" on every track row, card and page head): a pane of glass (14px corners) that grows out of the button's corner on wide screens, a glass sheet that slides up from the bottom on phones with what it is about as its title. Items are 40px (44px on touch) rows of icon and label; arrow keys move between them. Every track menu offers Play next, Add to queue, Add to playlist…, and the way to its album or artist.
- **Sheet** (`Sheet.svelte`): a native modal dialog of frosted sheet ink (92%), 20px corners, over a dimmed and softly blurred page. A drawer that slides in from the right for the queue, floating 8px off the window's edges; a centred panel for short forms (new playlist, rename, sharing, delete) that pops in from a touch smaller; the whole screen for now playing. On phones drawers and panels are sheets from the bottom with rounded top corners and a grabber, and a swipe down on their title row puts them away. Every sheet leaves the way it came, quicker than it arrived; Escape, the backdrop and close all play the way out.
- **Confirmation** (`ConfirmSheet.svelte`, through `ask()`): the house sheet for what cannot be taken back: the question as its title, what follows in a sentence, and two buttons named for what they do ("Delete user", "Install and restart"; danger in red). Escape, the backdrop and close all mean no. Never the browser's `confirm()`.
- **Shortcuts** (`ShortcutList.svelte`): "?" opens a sheet listing the keyboard shortcuts (Space, ← →, Shift+← →, + −, M, S shuffle, R repeat, Q queue, C credits, Z undo while a message offers it, / search, ?); Settings shows the same table. The search dropdown's footer and the player's tooltips name their keys; touch screens hide the hints. None of them fire while typing in a field.
- **Toast** (`Toast.svelte`): one short line on a pane of glass along the bottom, above the player, rising in and dropping away: what just happened and, when it can be taken back, an Undo (or "Add again", "Open") in paper text. When a sheet closes, focus lands on the toast's action if it has one.
- **Queue panel** (`QueuePanel.svelte`): what is playing and where it came from, then Next up (drag handle or arrow keys to reorder, × to take out), then what already played.

### Key cell
A track's key in a list is a small button with the Camelot code ("8A") in muted tabular figures; a tap or focus opens a glass popover with the key's name, Open Key code and source. It never takes violet.

### Playlists
- **Playlist sleeve** (`PlaylistCover.svelte`): four album covers in a 2×2 grid once the playlist holds four albums, the first album's cover before that, and the printed sleeve (its name) when it is empty.
- **Playlist card**: the sleeve on the cover module with the neutral play square in its corner on hover (always shown on touch), the name in 650 and a spec line: tracks, length, and whose it is when it was shared.
- **Playlist page**: the sleeve beside a display title, a kind line ("Playlist", "Shared by …, read-only"), the description and spec line, then Play (violet), Shuffle, "Order for mixing" (when it can be edited; in the ⋯ on phones) and a "⋯" for the rest. Order for mixing walks the Camelot wheel from the first track with small tempo steps; tracks with only a tempo follow the keyed ones, and tracks with neither come last.
- **Transitions**: "Show transitions", a checkbox above the columns (remembered on the device, and turned on by Order for mixing), writes the step from the track before above each row, at the title's edge after a small ↓: "Neighbour key · tempo −3 %", "Relative major", "Same tempo (double time)", "No key to match". Faint by default; a rough step (keys three or more wheel steps apart, or a tempo move past 8 %) reads "Keys clash, 4 steps apart" in muted 600. Words, not colours: violet stays for playback.
- **Add to playlist** (`PlaylistPicker.svelte`): a sheet that names what is being added ("Hollow Coast · 8 tracks"), a field to create a new playlist, and your playlists, latest changed first, each marked with a check when it already has the tracks ("Has it", "Has 2 of 8"). Rows have a grip handle for dragging or the arrow keys; an entry whose file is gone stays in place, greyed, with its remembered title.

### Back link
Detail pages open with "← Albums" (or Artists, Playlists, Review) in muted 600. Coming straight from that list it goes back in history, so the list keeps its sort, filters and scroll; otherwise it opens the list. Pages without a list of their own (a label, a studio, a work) read "← Back" when you arrived from inside the app and return there, so an installed app never strands you.

### Page states
- **Missing** (`Missing.svelte`): a detail page whose album, artist, playlist, label, studio or work cannot be shown says what happened in plain words and offers the ways on: its list, search, or Try again.
- **Load failed** (`LoadFailed.svelte`): a list or page part that could not load says so in one heading ("Couldn’t load the tracks."), what the server said in plain words ("The server didn't answer. Check the connection."), and a Try again; it tries again by itself when the connection comes back. A list keeps what it already showed above it; search keeps the last results, dimmed, under "Couldn’t search.".
- **Loading** (`PageLoading.svelte`): a detail page loads as its own shape in muted placeholders (a rounded sleeve or a portrait disc beside rounded title and spec bars and a pill for the buttons, the phone sleeve row on phones), never a lone "Loading…", so nothing jumps when it lands.
- **Offline mode**: actions that need a metadata source (Match, Search MusicBrainz, Match again automatically) are disabled with the reason beside them ("Off in offline mode"), not left to fail.
- **Search hits** that matched on something other than their name say why in a muted line: "Close spelling", "Under another name", "In the description".
- **Admins only**: a member who opens an admin page gets a card ("Only admins can open Administration") with a way home, not a silent redirect.
- **Empty search**: before typing, a line on what search finds and links to browse; with no results, how to widen the search. Results come in one fixed group order (Artists, Albums, Tracks, Playlists, People, Works, Labels, Studios), with the best hit on top when that order would bury it.
- **Labels and studios** play: Play all and Shuffle for every release of theirs in the library (`ReleasesPlay.svelte`), none when nothing is. A studio links to a map, never prints raw coordinates.
- **A person's credits** are grouped by release by default ("Bass guitar (3 of 8)"), by role on request. Someone with credits but no albums of their own gets "Play all credits" in the hero.

## Do's and Don'ts

### Do:
- **Do** print the control that starts playback in spot violet (#a020f0) and every other primary action in paper stock.
- **Do** mark the playing track with violet-on-ink (#c084fc) text and the level bars, and nothing else in the list.
- **Do** rank resting surfaces only by ply: rail #0d0c0e, ground #121113, sheet #1c1a1e, lifted #26232a; make what floats frosted glass of those inks.
- **Do** round by the Roundness Rule: records rounded with their size, people and playback round, controls 10px, floating things rounder than resting ones.
- **Do** keep the page clear of the notch and home indicator with the `--safe-*` insets, and let it scroll beneath frosted ink rather than under the clock.
- **Do** give every panel, sheet, menu and drawer a way in and a way out: in on a long ease-out, out quicker, and nothing at all under reduced motion.
- **Do** put a spec line under every title, facts joined by middle dots, and write audio quality with `formatLine`.
- **Do** size grids from the cover module (168px, 140px on mobile).
- **Do** run person photos through `var(--duotone)` with the halftone screen from 96px up, print them in plain grey below that, and leave album covers in full colour.
- **Do** keep dark as the default and the paper print opt-in.
- **Do** keep every action that can be taken back undoable from its toast, and confirm only what cannot (deleting a playlist or a user, installing an update), inline or in the house confirmation sheet, never with a browser prompt.
- **Do** keep a phone hero to Play, Shuffle and ⋯; an action that would shrink to a bare icon goes in the ⋯ instead.
- **Do** give every failure a plain sentence and a Try again, and every wait the shape of what is coming.

### Don't:
- **Don't** use violet for links, focus, selection states of tabs, choices, nav or picked rows, badges, checkboxes, cover play squares at rest, section play controls or decoration; and don't print a second violet Play on a page.
- **Don't** reveal things on hover that move the line they sit in; reserve the room or put them behind a switch.
- **Don't** round tracklist rows, tables or the page itself; a ruled liner sheet stays ruled. Don't use pills beyond play, chips, tags and the player's Credits and format chip.
- **Don't** frost anything that rests on the page, or set muted text on glass smaller than 0.75rem.
- **Don't** wash pages or cards with cover-colour gradients or tint surfaces with violet.
- **Don't** add `--shadow` to resting surfaces; it is only for things that float over content. Sleeves take `--shadow-sleeve`, cards only the sheen.
- **Don't** print album covers in duotone, or tint the duotone with the spot violet.
- **Don't** set proportional figures in any number column.
- **Don't** fill in a key or tempo the server did not send. Detections below their confidence threshold are left out on purpose, and an empty cell is the honest answer.
- **Don't** colour keys by their place on the Camelot wheel; the code is the signal, and violet stays for playback.
