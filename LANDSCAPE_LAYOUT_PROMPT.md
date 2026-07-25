# Landscape Split-Layout Prompt

On landscape viewports — horizontal phones and desktop — render the dungeon map
alone on the left and all text (event stream + status) in a sidebar on the
right. Portrait keeps today's stacked 80×26 layout unchanged.

On touch devices, add pinch-to-zoom on the map and one-finger panning once
zoomed.

Apart from the zoom/pan view controls this is a presentation change only. The
simulation, the map contents, the message strings, and the status field values
must be byte-identical to what they are today.

## What exists today

- `src/lib.rs:19-24` — `DISPLAY_WIDTH = 80`, `EVENT_ROWS = 3`,
  `DUNGEON_FIRST_ROW = 3`, `DUNGEON_ROWS = 22`, `STATUS_ROW = 25`,
  `DISPLAY_HEIGHT = 26`. One flat 2,080-cell `Vec<char>` buffer.
- `calculate_terminal_layout` (`src/main.rs:2093`) fits the whole 80×26 grid
  into the viewport with a single uniform `scale`, centered, **clamped to
  `0.1..=1.0`**. `TerminalLayout { origin, scale, logical_size, rendered_size }`.
- `pointer_cell` (`src/main.rs:3192`) is the single authoritative
  render-and-hit-test transform: viewport position → `PointerCell {column,row}`.
  `dungeon_pos_at_cell` (`src/main.rs:3207`) accepts only rows
  `DUNGEON_FIRST_ROW..STATUS_ROW`.
- Tapping the player glyph *or any cell in row `STATUS_ROW`* opens the player
  action sheet (`src/main.rs:3504`).
- `layout_terminal` (`src/main.rs:2439`) sizes one CSS-grid node from
  `DISPLAY_WIDTH`/`DISPLAY_HEIGHT` and writes `font_size` + `line_height` to
  **every glyph** whenever `ScreenLayout` changes.
- Overlay modals paint right-aligned into the same buffer (`src/main.rs:5742`),
  bounded by `STATUS_ROW` lines.
- `status_text` (`src/main.rs:5905`) emits one 80-column line:
  `Stųp: … Zlåto: … Zdr: …(…) Sila: …(…) Brȯn: … Izk: …/… <hunger>`.
- `web/index.html:48` already sets `touch-action: none` on the canvas.

With `CELL_W = 12`, `CELL_H = 24`: the map alone is 960×528 logical px, the
full terminal 960×624.

## The change

### 1. Two layout modes

Add an explicit mode to `ScreenLayout` — `Stacked` (today) and `SideBySide`.
Selection is computed from viewport dimensions only. **Never from device type,
user agent, touch capability, or a hardcoded pixel breakpoint.** Native and
WASM run the identical rule; resizing a native window must cross the boundary
the same way a browser rotation does.

`TerminalLayout` becomes pane-aware. Model it as one transform per pane
(map pane, text pane) sharing a single base `scale`, so `pointer_cell` keeps
its "one authoritative transform" property rather than growing a second code
path.

### 2. Adaptive sidebar width

Do not hardcode a breakpoint. Given a viewport, evaluate candidate sidebar
widths — start with 20, 24, and 32 columns — plus a one-column gutter, and pick
the **widest candidate whose resulting map scale is at least `0.92 ×` the scale
`Stacked` would achieve** at that viewport. If no candidate qualifies, use
`Stacked`.

The `0.92` tolerance is a starting point; tune it against the measured table in
Verification and state the final value and why.

Add hysteresis so dragging a window edge across the boundary does not oscillate:
once in a mode, require a margin beyond the threshold before switching back.
Cover this with a test that sweeps widths in both directions.

Note the scale clamp at `1.0`: on large desktops `Stacked` already saturates,
so `SideBySide` costs nothing there and wins outright. At ~1200×800 it is a
genuine trade. Do **not** change the clamp as part of this work — report
whether raising it would change the picture, as a separate proposal.

### 3. Pane-aware hit testing

`pointer_cell` must resolve which pane a position falls in, and callers must
respect it:

- Map pane → dungeon cell, exactly as today.
- Text pane → the **player** action sheet (this preserves today's
  `cell.row == STATUS_ROW` behavior, which is the only way touch-only players
  reach player actions).
- Gutter and letterbox margins → `None`, no sheet, no travel, no selection.

A tap in the sidebar must never resolve to a dungeon `Pos`. This is a
correctness boundary, not a nicety: `dungeon_pos_at_cell` feeds travel,
directed exploration, and the knowledge-safe context sheet. Test it directly.

The selected-cell highlight (`src/main.rs:2493`) positions from
`screen.terminal.origin`; it must use the **map pane's** origin.

### 4. Status sidebar — full-word labels, one field per line

In `SideBySide`, render the status as one field per line, with **no
abbreviations**. Four labels change:

| Today | Full word | Dictionary status |
|---|---|---|
| `Stųp` | `Stųpenj` | verified-official; already in `reg()` |
| `Zdr` | `Zdråvje` | verified-official, 8 langs — **note the `å`** |
| `Brȯn` | `Brȯnja` | verified-official; already a `Lex` at `src/lang.rs:562` |
| `Izk` | `Izkušeńje` | verified-official-only, 11 langs |

`Zlåto` and `Sila` are already full words (`sila` is a `Lex` at
`src/lang.rs:561`). The hunger states `Glåd` / `Slabosť` / `Nemoć` are already
full words and do not change.

`zdråvje` and `izkušeńje` need registry entries in `reg()` in `src/lang.rs`,
both `Neuter, Inanimate` — they follow the systematic `-je`/`-ńje` neuter
pattern already documented there. Adding them regenerates `game-lexicon.tsv`
via the `regenerate_project_lexicon` golden test (commit the regenerated TSV),
which is also what makes `check-text` recognize them. Ensure the corpus writer
in `lang::corpus` emits the status labels so the gate actually covers them.

Spell them exactly as above — `lint_spelling.py` is the fold-blind gate closer
and will reject `zdravje` or `iskustvo`.

**These labels do not fit the stacked 80-column row.** Spelled out with
worst-case values the row needs roughly 100 columns against the 80 available.
So: `SideBySide` uses the full words; `Stacked` keeps today's abbreviated
80-column row byte-for-byte. If you want full words in stacked mode too, that
needs a separate decision — it means either dropping fields, a second status
row (which changes `DISPLAY_HEIGHT` and the parity-anchored 3/22/1 partition),
or truncating values. Do not pick one unilaterally; report and ask.

**The field values and their formatting must come from the same code that
builds `status_text` today.** Refactor `status_text` into a list of
`(label, value)` parts that both modes consume — `Stacked` joins them into the
exact current 80-column string with the abbreviated labels (assert byte
equality against current output in a test), `SideBySide` lays out the full-word
labels one per line. Do not fork the formatting logic; the hunger states, the
`hp_width` alignment, and the `10 - armor_class()` conversion must have exactly
one implementation.

A 20-column sidebar must still fit the longest line — check
`Izkušeńje: 12/12345` (19 chars) and drop the 20-column candidate from §2 if it
does not.

### 5. Message sidebar with scrollback

The sidebar shows the current event text plus previously-shown message history,
filling the pane, newest last.

This is the highest-risk item in this prompt, because message pacing is
parity-anchored. Hard requirements:

- **Message collection, ordering, and `--More--`/`--Dalje--` pacing are
  unchanged in both modes.** The sidebar is a *view* of messages the player has
  already been shown. It must not consume, coalesce, reorder, or pre-reveal
  anything.
- No message may appear in the sidebar that would not have appeared in
  `Stacked` at the same point in the turn. In particular, nothing that is still
  behind a pending `--More--` gate may be visible early.
- `Stacked` mode's three-row stream, its wrapping, and its newest-three-row
  overflow behavior are untouched. Prove it with a golden buffer comparison.
- History is capped to the pane height and dropped from the front; it is not
  persisted to saves and does not survive a level change any differently than
  today's stream does.

Interactive scrolling of the message history is **not** in scope — the pan
gesture in §6 belongs to the map pane only.

### 6. Pinch-to-zoom and pan on touch

Add a map view transform: a zoom factor and a pan offset that apply **only to
the map pane**, in both layout modes.

**Gestures (touch only).**

- Two-finger pinch → zoom the map about the midpoint between the two fingers.
- One-finger drag on the map pane → pan, **only when zoomed in past fit**. At
  fit zoom, one-finger behavior is exactly what it is today.
- A one-finger drag becomes a pan only after it exceeds a slop threshold
  (start with 10 logical px). Below slop it is still a tap. Once it becomes a
  pan, releasing must **not** open an action sheet or trigger travel.
- Two-finger gestures never arm or activate a button.
- Drags that start on an action sheet keep today's arm-on-down /
  cancel-on-leave / activate-on-release-inside behavior. Sheets are above the
  map and already `FocusPolicy::Block`.

**Bounds and clamping.**

- Minimum zoom is fit-to-pane — the current behavior — and is the default.
- Maximum zoom: cap so a cell is at most ~44 logical px tall, or 4× fit,
  whichever is smaller. State the value you chose.
- Pan is clamped so the map cannot be dragged past its own edges. On an axis
  where the zoomed map is smaller than the pane, center it on that axis and
  ignore pan input.

**Auto-follow.** When the player moves — ordinary movement, travel, `x`
auto-explore, directed exploration — and the player glyph would come within a
margin (start with 3 cells) of the map pane edge, recenter to keep it visible.
Without this, auto-explore walks the player straight off a zoomed view. Do not
fight deliberate panning: recenter only when the player actually crosses the
margin.

**Reset.** Zoom and pan reset to fit on level change and on layout-mode change.

**Zoom applies to the map glyphs only.** Action sheets, the status/message
sidebar, and full-screen overlays (`?` help, inventory, death/tombstone) keep
constant size — the 44-logical-pixel minimum target rule must survive at every
zoom level.

**Hit-testing must go through the same transform.** Zoom and pan live *inside*
`pointer_cell`'s transform, not applied separately at render time. If rendering
and hit-testing compute the zoom independently they will drift, and the failure
mode is silent: taps land on the wrong dungeon cell and travel walks somewhere
the player did not tap. Add a round-trip test (screen position → cell → screen
position) at several zoom and pan combinations.

**Browser.** `touch-action: none` is already set on the canvas
(`web/index.html:48`), so the browser's own pinch-zoom should not fight the
in-game one — verify this on real iOS Safari and Android Chrome, not just a
desktop emulator, and confirm the page itself still does not zoom or rubber-band
during a map pinch.

**Desktop mouse-wheel zoom is out of scope.** Do not add it silently; note it
as a possible follow-up.

### 7. Preserve the PR #24 performance invariants

- The cached-buffer glyph diff stays. A steady-state frame must still update
  zero glyphs.
- Layout-mode, sidebar-width, zoom, and pan must be part of whatever
  `ScreenLayout` comparison gates recomputation, so a change repaints once and
  then settles. Do not reintroduce a self-sustaining change-detection loop —
  `layout_terminal` and `sync_action_sheet` both early-return on
  `!screen.is_changed()` today.
- **Zoom is the performance risk in this prompt.** `layout_terminal` currently
  writes `font_size` and `line_height` to all 2,080 glyphs whenever
  `ScreenLayout` changes, and recomputes grid tracks. A continuous pinch would
  do that every frame.
  - Prefer scaling the grid root once — a single node/transform scale — over
    per-glyph font resizing, so zoom is O(1) rather than O(2,080) per frame.
    If you do this, the hit-test transform must apply the identical scale.
  - If a single-transform approach cannot be made to render cleanly, fall back
    to per-glyph resizing with zoom **quantized to discrete steps** so a pinch
    triggers a bounded number of relayouts. Say which path you took and why.
- A higher-frequency update request during an active gesture is acceptable —
  the same pattern as the ~60 Hz automation cadence — but it must be scoped to
  the gesture and return to the reactive ~100 ms idle wait when it ends. Assert
  this with a test.
- Re-measure idle main-thread time and confirm no regression against the
  numbers in `CHANGELOG.md`. Additionally measure and report a pinch gesture:
  frame time and glyph/font component writes per frame.

## Constraints

- Keep Bevy and WebGL2. No renderer rewrite, no DOM/Canvas2D layer.
- Do not change game rules, RNG, save format, or any simulation behavior.
- Zoom and pan are view state only. They must not affect what the player knows,
  what is rendered as remembered vs visible, or any information-leak boundary.
  A zoomed-out view reveals nothing a fit view would not.
- Beyond the four status labels in §4 and their registry entries, do not change
  `src/lang.rs`, message templates, or any player-visible string. If you
  believe another new string is required, stop and report instead of adding it.
- The map stays exactly 80×22 with identical glyph content in both modes and at
  every zoom level.
- Portrait layout is byte-identical to today at fit zoom.
- Keyboard controls, held-key repeat, both auto-run families, `x` auto-explore,
  directed exploration, and exact travel are untouched.
- Do not modify unrelated or pre-existing untracked files (`TOUCH_PROMPT.md`
  and `docs/screenshots/context-dock-identify-mobile-400.png` are untracked in
  the working tree).

## Verification

Add regression coverage proving:

1. Mode selection returns `Stacked` for portrait sizes and `SideBySide` for
   landscape sizes, at the exact viewports in the table below.
2. Hysteresis: sweeping width up then down does not oscillate at the boundary.
3. `Stacked` renders a byte-identical 2,080-cell buffer to the current
   implementation (golden test).
4. `status_text`'s current 80-column output is byte-identical after the
   `(label, value)` refactor.
5. The sidebar renders `Stųpenj` / `Zdråvje` / `Brȯnja` / `Izkušeńje` and the
   longest line fits the narrowest sidebar candidate.
6. A pointer in the sidebar yields no dungeon `Pos`; a pointer in the gutter
   yields `None`; a pointer in the sidebar opens the player action sheet.
7. The selected-cell highlight lands on the tapped map cell in `SideBySide`.
8. Travel, directed exploration, and `x` auto-explore behave identically in
   both modes.
9. A message still gated behind `--More--` is not visible in the sidebar.
10. Sidebar history is capped to the pane height and drops oldest-first.
11. Full-screen overlays cover both panes; pagination and line limits unchanged.
12. Pinch changes zoom within bounds and clamps at both ends.
13. Pan clamps at map edges; a zoomed-out axis stays centered and ignores pan.
14. Hit-test round-trip is exact at several zoom and pan combinations.
15. A tap under the slop threshold still selects a cell; a drag past slop pans
    and does **not** open a sheet or start travel.
16. A two-finger gesture never activates an action-sheet button.
17. Auto-follow keeps the player visible through a full `x` auto-explore run at
    maximum zoom.
18. Zoom and pan reset on level change and on layout-mode change.
19. Action sheets, sidebar, and overlays keep constant size and ≥44 px targets
    at maximum zoom.
20. A steady-state frame updates zero glyphs in `SideBySide`, and the
    gesture-rate update request ends when the gesture ends.

Run:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo build --release
cargo check --target wasm32-unknown-unknown
cargo build --profile wasm-release --target wasm32-unknown-unknown
./scripts/build-wasm.sh
PYTHONDONTWRITEBYTECODE=1 ./scripts/check_lang.sh
git diff --check
```

`check_lang.sh` must pass all four stages, including the two new registry
lemmas. If it reports anything else new, a string changed that should not have.

Report a measured table — chosen mode, sidebar width, map scale under each
mode, and the resulting rendered map size — for at least:

| Viewport | Note |
|---|---|
| 360×740, 400×800 | portrait phone — must stay `Stacked` |
| 800×360, 844×390, 926×428 | landscape phone |
| 1024×600 | small landscape tablet |
| 1200×800 | the trade-off case |
| 1440×900, 1920×1080 | desktop, `Stacked` saturates the 1.0 clamp |

Take fresh WASM screenshots at 800×360, 1200×800, and 1440×900 showing the
split, 400×800 proving portrait is unchanged, and one zoomed-and-panned map on
a landscape phone size. Put them under `docs/screenshots/landscape-*`.

Pinch, pan, tap-vs-drag, and auto-follow must be smoke-tested on real iOS
Safari and Android Chrome. Report device and browser versions.

## Documentation to update

- `README.md` — the embedding section, the layout description in the
  "80-column display with a three-row event stream" opening sentence, and the
  touch-controls paragraph (pinch and pan are new player-facing controls).
- `PORTING_NOTES.md` — the paragraph describing the fixed 80×26 terminal
  scaling uniformly into the canvas, the dock/sheet layout paragraph, and the
  pointer-transform paragraph (it now carries zoom and pan).
- `FEATURE_PARITY.md` — the display row and the pointer-surface row. Record the
  split layout, the full-word status sidebar, the message scrollback, and the
  zoom/pan view as deliberate presentation deviations, in the same style as the
  existing "pointer sheets are a deviation by design" note.
- `GLOSSARY.md` — a line for `zdråvje` and `izkušeńje`: what they replace, and
  that the stacked row keeps abbreviations because the full words overflow 80
  columns.
- `web/index.html` — the mobile walkthrough describes the current one-column
  interface and does not mention pinch or pan. Any wording change there goes
  through the language gate; if new vocabulary is needed for the gesture
  controls, look it up with `slovowiki en --json` and follow
  `INTERSLAVIC_TRANSLATION_GUIDANCE.md` §4 rather than coining.
- `CHANGELOG.md` — add an entry.

## Report back

- The final sidebar-width tolerance value and why.
- Which zoom implementation path you took (single transform vs quantized
  per-glyph) and the measured pinch cost.
- Whether raising the `1.0` scale clamp would change the mode-selection picture
  (proposal only — do not implement it here).
- Anything in the message-pacing requirement that could not be satisfied
  without touching collection order.
- A recommendation on full-word labels in stacked mode, given the 80-column
  overflow.
