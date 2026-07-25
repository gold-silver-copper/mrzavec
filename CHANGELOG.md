# Changelog

All notable changes since the public launch of Mrzavec. Times are PDT.

## Unreleased — landscape split layout

### Added

- **Landscape layout.** On viewports wide enough to afford it, the 80×22 map
  moves to the left and all text to a sidebar on the right. Portrait keeps
  Rogue's stacked 3/22/1 partition, byte for byte. The arrangement is picked
  from canvas dimensions alone — never device type or user agent — by choosing
  the widest sidebar (20, 24 or 32 columns) whose map scale stays within 8% of
  what stacked would achieve, with a hysteresis band so dragging a window edge
  cannot flap between the two.
- **Spelled-out status labels** in the sidebar: `Stųpenj`, `Zlåto`, `Zdråvje`,
  `Sila`, `Brȯnja`, `Izkušeńje`, one per line. The stacked row keeps Rogue's
  abbreviations, which are all that fit in 80 columns.
- **Message scrollback** in the sidebar: the current event text plus the
  messages already shown, filling the column above the status block.
- **Pinch to zoom and drag to pan** on touch. Two fingers zoom the map about
  their midpoint, one finger pans once zoomed past fit. The view follows the
  player when automatic movement would carry them off screen, and returns to fit
  on a new level or a change of arrangement.

### Removed

- **Secret doors and hidden corridors are gone from the game.** Nothing is ever
  hidden inside a wall at any depth, so there is no longer any reason to stand
  in a corridor pressing `s`. The two depth-scaled secrecy rolls, the four
  hidden `Terrain` variants, and the `F_REAL`-equivalent state are all deleted.
- `s` still searches, but only for adjacent hidden traps — its help entry is now
  `iskati pasti`. Traps themselves are unchanged: still hidden until found or
  stepped on.

This is a deliberate divergence from Rogue 5.4.5, recorded in
`FEATURE_PARITY.md`. Removing the secrecy rolls shifts the generation RNG
stream, so a given seed now produces a different — equally valid — dungeon;
`save_version` moves 13 → 14, which retires saves from older builds.

### Changed

- The map is now its own grid layered over the text grid, so zoom scales the
  map without touching the sidebar, the action sheets, or the modals — they keep
  their size and their 44-pixel targets at every zoom level.
- The host page's game frame widens to 1360px so the landscape layout is
  reachable on desktop; the prose column keeps its original measure.

### Performance

Idle main-thread time over a 5-second window, headless Chrome against an
uncompressed local server, measured on `main` and on this branch under identical
conditions:

| Viewport | Arrangement | `TaskDuration` before → after | `ScriptDuration` before → after |
| --- | --- | --- | --- |
| 400×800 | stacked both | 0.029 s → 0.030 s | 0.022 s → 0.022 s |
| 800×360 | stacked → landscape | 0.025 s → 0.030 s | 0.022 s → 0.024 s |
| 1440×900 | stacked → landscape | 0.020 s → 0.035 s | 0.016 s → 0.026 s |

All well under the 0.235 s that PR #24 established. Portrait is unchanged, as
expected — it renders the same single grid. Landscape costs a little more
because it draws 2,464 cells (1,760 map + 704 sidebar) across two grids against
stacked's 2,080, and steady-state frames still update zero glyphs.

Optimized WASM grew 15,650,169 → 15,681,874 bytes (+0.20%); gzip 5,034,239 →
5,045,132 (+0.22%).

### Preserved

- Message collection, ordering, and `--More--` pacing are identical in both
  arrangements. The sidebar is a view of what has already been displayed.
- Modals render as the classic 80×26 page in every arrangement, so their line
  capacity and pagination are unchanged.
- Zoom and pan are view state: they never change what is known, remembered, or
  visible, and they run through the same transform as hit testing, so a zoomed
  tap cannot land on a cell other than the one it appears over.

## Since launch — 2026-07-24 12:31 → 2026-07-25 02:00

Five merged PRs (#24–#28). The theme of the window: the game got dramatically
cheaper to run in a browser, the touch interface was rebuilt from scratch, and
the browser build stopped being a one-life-per-page-load experience.

### Added

- **Auto-explore (`x`)** — walks toward the nearest reachable unexplored
  frontier, one ordinary movement turn per step. (#26)
- **Directed exploration** — double-click unexplored space (or `Izslědovati
  tamo` on touch) to explore *toward* a specific coordinate. It replans as map
  memory grows, switches to exact travel once the target becomes known and
  reachable, and otherwise finishes on the closest reachable known-safe tile.
  (#26)
- **Desktop double-click travel** — double-click a known reachable tile to walk
  there. (#26)
- **Contextual action sheets** — tap the player `@` or the status row for player
  actions; tap any other dungeon cell for actions at that exact position, with a
  sparse outline marking the selected cell. Sheets rank relevant actions first,
  use one or two columns depending on rendered terminal width, stay within half
  the viewport, and page when needed. `Komandy…` still reaches the complete
  categorized command catalog. (#25)
- **Restart after death** — Space (or `Dalje` on touch) pages through the
  remaining tombstone/score screens and starts a fresh run with a new dungeon
  seed. Player options carry over. (#28)
- **Pointer & touch help** — a structured section at the top of the in-game `?`
  screen, above the full command catalog, plus a mobile-first walkthrough on the
  web page covering sheets, travel, both exploration modes, and the mouse/touch
  differences. (#27)

### Changed

- **The persistent touch dock is gone.** The terminal now uses the entire
  safe-area viewport with no permanent gameplay chrome; action sheets are
  temporary overlays that never rescale or recenter the map. (#25)
- **Reactive rendering.** The idle loop no longer marks state dirty on every
  tick, only changed glyphs in the cached 80×26 buffer are rewritten, redundant
  per-cell black backgrounds were removed, and layout recomputation is gated on
  actual viewport dimensions rather than broad `Window` change ticks (Bevy marks
  the window changed on mere cursor movement). (#24)
- **Automation cadence.** Exact travel and both exploration modes share one
  ~60 Hz automatic-movement cadence, and the shortened winit wait is requested
  *only* while automation is running — idle play returns to the normal 100 ms
  reactive wait. (#24, #26)
- `x` was added to the web quick reference; the help screen and web page are now
  generated from shared `src/help.rs` templates, so they can no longer drift
  from the real action labels. (#27)

### Fixed

- **WASM no longer exits.** Application-exit messages and the default
  window-close exit policy are suppressed in the browser build — previously the
  death screen, the end screens, and even a successful save could terminate the
  Bevy event loop, after which the embedded game could not safely continue. A
  successful save now dismisses its prompt and returns to play. Native Escape
  and save-and-exit behavior are unchanged. (#28)
- Pointer click-suppression timing during travel. (#26)

### Performance

A five-second headless-Chrome profile over an uncompressed local server:

| Metric | Before | After | Change |
| --- | --- | --- | --- |
| `TaskDuration` | 5.025 s | 0.235 s | −95.33% |
| `ScriptDuration` | 5.018 s | 0.220 s | −95.61% |

A turn-based game was consuming close to a full main thread while sitting idle.
Glyph writes per update went from all 2,080 every frame to 0 for an identical
buffer and 27 for a small state change. Bundle cost was essentially flat:
optimized WASM +0.033% (15,609,109 → 15,614,291 bytes), gzip +0.437%
(4,998,489 → 5,020,357 bytes). Bevy and WebGL2 versions unchanged. (#24)

The profile used an uncompressed local server, so these numbers measure runtime
work, not production network performance.

### Safety boundary for automation

Route planning reads only what the player already knows. Both exploration modes
use a stricter graph than travel: player-known passable cells only, no diagonal
corner cuts, and no revealed traps. Unseen terrain, hidden traps, invisible
monsters, items, and secret passages never influence a route — trap
identification never even checks whether a hidden trap exists. Auto-explore
never searches, fights, or takes stairs on its own. Runs stop for new input, a
newly visible monster, a newly discovered object or staircase or trap, messages,
damage, unsafe player conditions, blocking prompts, blocked or displaced
movement, level changes, and game end. Exhausted-frontier tracking guarantees
termination when a frontier reveals nothing.

### Language

New verification-grade official vocabulary entered the corpus for the pointer
help: **myš**, **tipkovnica**, **ekran**, **znany**/**bezopasny**,
**opasnosť**, **odkryťje**, **škoda**, **spis**, **cělj**, **směr**,
**knopka**, **tajna**, **potvŕđeńje**, **nastavjeńje**, **strånica**,
**izbor**, **možnosť**, plus the verbs **izbirati**, **vlåčiti**, **pustiti**,
**zatvoriti**, **izběgati**, **prěstavati**, **odkryvati** and the adjective
**prigodny**. Action labels: `Idti tamo` (travel to a known position),
`Izslědovati tamo` (explore toward an unknown one). The desktop double-click is
described as “S myšjų … dvukråtno” rather than coining the loan verb *klikati*.
Every PR in this window passed `./scripts/check_lang.sh` with 0 unknown words
and 0 agreement errors. (#25, #27)

### Test count

437 → 513 tests passing over the five PRs.

---

## Before launch

For history prior to 2026-07-24, see PRs #2–#23: the embeddable WASM build (#2),
gameplay UI and item menus (#3), the full Interslavic translation and style
passes (#4–#11, #18–#22), the `interslavic` crate upgrades (#10, #13), monster
wake and doorway-freeze AI fixes (#8), GitHub Pages deployment for
grift.rs/mrzavec (#14, #17), the 82% web-build size reduction (#16), and the
original touch controls and tap travel (#23).
