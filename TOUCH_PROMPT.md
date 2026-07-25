# Task: Pointer controls and a full command bar for Mŕzavec (one build, all platforms)

You are working in `/Users/kisaczka/Desktop/code/rogue-rs/mrzavec`, deployed to
https://grift.rs/mrzavec/ on every merge to `main`. Today the game is
keyboard-only. The goal: the game is fully playable by pointer alone — touch
on phones, mouse on desktop and native — implemented **entirely inside the
Bevy app**. One identical build: no DOM overlays, no web-only UI, no
`cfg(target_arch)` differences beyond the existing canvas/window setup. A
mouse user on the native build gets exactly the same clickable UI as a phone
user on the web build. Read `WEBPAGE_PROMPT.md` (language gate) and
`FEATURE_PARITY.md` (what is verified today) first.

## Design (owner-specified)

1. **The footer becomes the full command bar.** The current two-row
   keybinding footer expands, on every platform, into a bar listing **all**
   player commands (every `print = true` entry in `HELP_ENTRIES`), each shown
   as `key description` using the same `lang::speak`-rendered wording as the
   `?` help screen — one source of truth, already gate-verified. Group
   related commands on shared rows (movement, items, equipment, meta); the
   display simply gains as many footer rows as the bar needs, and the window
   / canvas grows accordingly. The 8 shift-run and 8 ctrl-run variants stay
   keyboard-only (tap-travel replaces them); everything else is in the bar.
2. **Tap/click a command to run it.** Activating a bar entry injects that
   command exactly as if its key were pressed. The currently-hovered /
   last-tapped entry gets a visible highlight.
3. **Tap/click the map to travel.** Tapping a dungeon tile walks the player
   toward it, one real game turn per step, stopping early the moment a
   monster becomes newly visible — and on damage, traps, or any blocking
   prompt (same interruption spirit as running). Tapping an adjacent monster
   attacks it (ordinary move-into). Tapping during travel cancels it.
4. **Menus are tappable.** When an item menu is open (`q`, `r`, `e`, `w`,
   `W`, `P`, `d`, `c`, `t`, `z`, …), tapping an entry row selects it, same
   as pressing its letter.
5. **Directions are tappable.** When the game awaits a direction (`t`, `z`,
   `f`, `F`, `m`, `^`), show the eight directions as a tappable in-game menu
   (reusing the help wording: `vlěvo`, `gorě i vpravo`, …) — and also accept
   a map tap, meaning "the direction from the player toward that tile".

## The rest of the input surface (must all work by pointer)

- **`--More--` / pagination / overlays**: a tap anywhere on the map area
  advances (sends Space).
- **y/n confirmations** (quit, save overwrite): the two answers are tappable.
- **Ring-hand prompt**: `L` / `R` tappable.
- **Options screen (`o`)**: each row tappable — booleans toggle; string rows
  put the cursor in the field (typing still needs a keyboard, see below).
- **`/` identify glyph**: after activating `/`, a map tap identifies that
  tile's glyph.
- **Escape**: every modal (menus, direction prompt, prompts) renders a
  tappable cancel row/glyph that sends Escape.
- **String prompts** (item naming, save filename, name/fruit options) remain
  keyboard-typed. That is an accepted limitation on touch-only devices — no
  hidden-input tricks; every string prompt must at least be *cancellable* by
  tap so a phone player is never stuck.

## Architecture requirements

- **Everything in-engine.** Pointer input comes from Bevy
  (`MouseButton`/cursor position and `Touches`), identical on native and
  wasm. Hit-testing maps window/canvas coordinates to the 80-column cell
  grid (`CELL_W`/`CELL_H`, margins) and from a cell to whatever is under it:
  a bar entry, a menu row, a map tile. Unit-test the coordinate math,
  including the wasm case where CSS size ≠ physical size (winit reports
  logical coordinates — verify and pin with a test using a scale factor).
- **Bar entries carry their command**, not a copy of its text: the bar is
  built from `HELP_ENTRIES` at startup, so adding a command later updates
  the help screen, the bar, and the gate corpus together. Any genuinely new
  visible word (group headers, a cancel label — check `otměna` against
  slovowiki first) goes through the WEBPAGE_PROMPT.md vocabulary process and
  GLOSSARY.
- **Travel lives in the game core** (`game.rs`), not in the UI layer:
  pathfind (BFS is fine) over *player-known* tiles only — remembered map, no
  information leaks — and execute as ordinary one-step moves so monsters,
  daemons, and hunger run normally. Additive command; keyboard players are
  unaffected. Unit-test: pathfinding, known-tiles-only routing, every
  interruption rule, cancellation, attack-by-tap on an adjacent monster.
- **Menu/modal hit-testing belongs to the game/UI state**, not pixel
  guessing: the code that lays out a modal knows which row is which letter;
  route "tap on cell (col,row)" through that knowledge.
- **Layout change is deliberate, not drift.** The verified 3/22/1/2 row
  partition becomes 3/22/1/N (N = bar rows). Update the partition and footer
  parity tests intentionally, and record the extension (command bar +
  travel + pointer input) in `FEATURE_PARITY.md` and `PORTING_NOTES.md` as
  deviations-by-design from Rogue 5.4.5, keyboard behavior unchanged.
- **Page geometry follows.** `web/index.html`'s canvas `aspect-ratio` and
  `main` width, and the window resolution in `main.rs`, derive from the new
  row count — update them together. On a phone the scaled-down bar rows are
  small; mitigate in-engine only (generous per-entry padding/hit slop,
  whole-row hit areas), and accept the tradeoff — no DOM.

## Verification

1. `cargo test --all-targets`, fmt, clippy, and all five stages of
   `scripts/check_lang.sh` pass. The bar adds no new static page text (its
   strings are the already-gated help wording); anything new is gated.
2. Native run: play a few floors entirely with the mouse — travel, attack,
   quaff via bar + menu click, throw via direction menu, options toggle,
   quit prompt — no keyboard.
3. Web run (desktop + a 400 px mobile viewport): the same script by tap;
   screenshot the expanded bar and an open menu at both widths for the PR.
4. Keyboard regression on both: every original key still works; run/ctrl-run
   still work; help screen unchanged apart from any deliberate additions.

Ship via branch + PR to `main`; the merge deploys. Confirm the live page
after deploy at desktop and phone widths.
