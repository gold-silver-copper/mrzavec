# Mrzavec

Mrzavec is a Rust/Bevy rewrite of Rogue 5.4.5. The game simulation is kept in
ordinary serializable Rust data structures and the Bevy application presents it
as an 80-column display with a three-row event stream, Rogue's 22-row dungeon
view, the status row, and context-sensitive touch action sheets. On landscape
viewports the same content is rearranged into the map on the left and a text
sidebar on the right.

## Build and run

Stable Rust is required.

```sh
cargo run
```

### Build and embed the web version

Install the WASM target and the `wasm-bindgen` CLI version used by the lockfile,
then build the browser package:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.126 --locked
./scripts/build-wasm.sh
python3 -m http.server 8000
```

Open <http://localhost:8000/web/>. The files required for deployment are
`web/index.html` and the generated `web/pkg/` directory. They must be served
over HTTP; the server must send `.wasm` as `application/wasm`. Production
servers should also compress the WASM response with Brotli or gzip.

To embed Mrzavec in another page, create the canvas before initializing the
module:

```html
<canvas id="mrzavec" tabindex="0"></canvas>
<script type="module">
  import init from "/games/mrzavec/pkg/mrzavec.js";
  const canvas = document.querySelector("#mrzavec");
  canvas.addEventListener("pointerdown", () => canvas.focus());
  await init();
</script>
```

The Bevy app targets `#mrzavec` and prevents browser default key handling while
the game has focus. Give the canvas parent an explicit responsive width and
height. Bevy fits the canvas to that parent and scales the terminal into the
full safe-area-adjusted canvas. Action sheets overlay the terminal without
rescaling or recentering it; tile sheets choose the opposite half of the
viewport so the selected-cell outline remains visible. In a single-page app,
mount the canvas before importing/initializing the package and initialize it
only once.

The arrangement is chosen from the canvas dimensions alone — never from device
type, user agent, or touch capability, so a resized native window crosses the
boundary exactly like a browser rotation:

- **Stacked** is Rogue's 3/22/1 partition in an 80×26 terminal.
- **Landscape** puts the 80×22 map on the left and a 20-, 24-, or 32-column
  text sidebar on the right, with one blank gutter between them.

The widest sidebar whose map scale stays within 8% of what stacked would
achieve is chosen, otherwise the layout stays stacked; a hysteresis band keeps
dragging a window edge from flapping between the two. Landscape needs roughly
1360 logical pixels of canvas width to render at full scale, so a host page that
caps its frame narrower than that will stay stacked at every window size.

During normal play there is no persistent touch chrome. Tap the player `@` or
the status row for player actions, or tap another dungeon cell for
knowledge-safe actions at that exact position. Relevant actions are ranked
first, and `Komandy…` opens the complete categorized command catalog. Sheets
use one or two columns according to the rendered terminal width, stay within
half the viewport height, and page when necessary. Tap outside a sheet or use
Escape to close or move back through its hierarchy. On desktop, double-click a
known reachable tile to walk there, or double-click unexplored space to explore
toward that coordinate. Touch users use the untimed `Idti tamo` and
`Izslědovati tamo` sheet actions instead of a double-tap.

Ordinary gameplay events are combined into a sentence stream and wrapped over
the three rows at the top. When the stream overflows, the newest three rows stay
visible without pausing for Space. Explicitly paginated menus and modal views
still use Space for `--More--`.

In the landscape sidebar that same stream is joined by the messages already
shown, filling the column above the status block. This is a view of what has
already been displayed: message collection, ordering, and `--More--` pacing are
identical in both arrangements, and nothing still behind a `--More--` gate
appears early. The sidebar also spells the status fields out one per line —
`Stųpenj`, `Zlåto`, `Zdråvje`, `Sila`, `Brȯnja`, `Izkušeńje` — where the stacked
row keeps Rogue's abbreviations, which are all that fit in 80 columns. The
values are formatted by one shared implementation, so the two can never disagree.

Modals — the `?` help, the clear-screen inventory, the death and score screens —
are a full page that replaces the map, so they always render as the classic 80×26
terminal whatever the arrangement, and their line capacity and pagination are
unchanged.

On touch, pinch with two fingers to zoom the map, and drag with one finger to
pan once zoomed past fit. At fit zoom a one-finger touch behaves exactly as it
always has; past fit, a drag under 10 logical pixels is still a tap. Zoom scales
only the map: the sidebar, the action sheets, and the modals keep their size and
their 44-pixel targets. The view follows the player when automatic movement would
carry them off a zoomed screen, and returns to fit on a new level or a change of
arrangement. Zoom is a view control — it never changes what is known, remembered,
or visible.

The browser uses `localStorage` rather than server files. `file` and `score`
options are logical local slots (`default` and `local` initially), and the
score table is private to the current browser profile. A successful normal
restore consumes its saved slot; the most recently saved logical slot is
selected automatically at the next startup, and wizard saves remain reusable.
The explicit `S` command is the authoritative save operation and, as on native,
stops the game after success. Reload the page to restore and continue. Browser
close and reload events do not create automatic checkpoints because those
events are not reliable and doing so would change Rogue's single-use-save
rules.

Private browsing, disabled storage, corrupt data, or quota exhaustion is
reported inside the game and does not overwrite or consume an existing valid
entry. The `!` shell command reports that it is unavailable; native CLI,
signals, environment variables, filesystem locking, and path semantics do not
apply to the web build. WebGL2 is the supported compatibility path; WebGPU is
not required.

Historical launcher modes are also available:

```sh
cargo run -- -V                 # print version and release
cargo run -- -h                 # print command-line help
cargo run -- -s                 # print the configured score table
cargo run -- -s other.scores    # print another score table
cargo run -- -d                 # immediate bat death and scoring
cargo run -- -r                 # accepted compatibility option
```

By default, interrupt/terminate/hangup signals automatically save and exit;
`-S` changes them to the reference untaxed death-by-signal behavior. An empty
first argument opens the master-build wizard password prompt; `$SEED` then
selects its dungeon number. A player name beginning with `rogo-` may use
`$ROGOSEED` in the same way as the reference debugging interface.

Movement uses Rogue's `hjklyubn` keys. Holding an unmodified movement key walks
continuously after a 300 ms delay, repeating every 100 ms; holding `.` rests at
the same cadence. Uppercase directions run and the corresponding control keys
run until something interesting is encountered.
`m` moves without picking up, `f` fights until danger, `F` fights to the death,
`.` rests, `,` picks up, `s` searches, `x` auto-explores, `o` opens Options,
and `^` identifies an adjacent trap.

Auto-explore walks only through player-known safe terrain, avoids revealed
traps, and never searches, fights, or uses stairs automatically. Directed
exploration repeatedly replans toward the clicked coordinate; if it becomes
known and safely reachable, travel finishes there, otherwise it stops on the
closest reachable known-safe tile. Exploration stops for input, visible
monsters or newly discovered objects, stairs, or traps, messages, damage,
blocking or displacement, unsafe player conditions, level changes, and game
end. Unseen terrain, hidden traps, invisible monsters, and secret passages do
not influence route selection.
Exact travel and both exploration modes share one automatic-movement cadence.
Only active automation requests the roughly 60 Hz reactive wakeup; after it
stops, the game returns to its normal 100 ms reactive wait without continuous
updates.

Item commands are `q` quaff, `r` read, `e` eat, `w` wield, `W` wear armor,
`T` remove armor, `P`/`R` put on/remove a ring, `d` drop, `t` throw, `z` zap,
and `c` call an unidentified item. `i` shows the full inventory and `I` its
picky form. Item-selecting commands immediately show every eligible pack entry;
press its displayed letter or Escape to cancel. Throwing and zapping select the
item before asking for a direction. `)`, `]`, `=`, and `@` report current
equipment and statistics.

`>` descends and `<` ascends. `?` opens the complete command help immediately;
Space advances only when another help page is available, and Escape closes it.
`/` identifies a glyph, `D` lists discoveries, `o` edits options, Ctrl-P
recalls the last message, Ctrl-R redraws, and `v` reports the version. `a`
repeats the prior command, `S` saves, `Q` quits, and Escape cancels a pending
command. `!` runs the configured shell; Ctrl-Z is accepted but reports that
terminal suspension is unavailable in a window.

Decimal prefixes repeat commands, capped at the historical maximum of 255.

`o` opens the editable options view, `c` calls an unidentified item, and `D`
lists discoveries. As in the historical master build, `+` prompts for the
wizard password; entering wizard mode disables score submission.
The master-build control-key commands, object creation/charging, unrestricted
identification, and power-up kit are available while wizard mode is active.

Saves default to `~/.rogue.save.json`, are written atomically, and are made
read-only. `S` confirms
the configured filename and asks again before overwriting an existing file; as
in Rogue, a successful manual save exits the game. The `file`, `score`, and
`lock` paths can be changed in the option editor or through `ROGUEOPTS`. Leading
`~` in an option string expands to the current home directory. The format is versioned
and includes the simulation RNG, map memory, actors, inventory, options, and
turn state. It is intentionally not binary-compatible with historical C saves.
Restore a saved game by passing its path:

```sh
cargo run -- ~/.rogue.save.json
```

As in the reference game, a successfully restored normal save is consumed
before play resumes, while wizard-mode saves remain reusable. Restore rejects
non-regular and symbolic-linked files, plus multiply hard-linked normal saves.
Invalid, obsolete, and unreadable saves are left in place. The restored path
becomes the default for the next manual save.

The local top-ten score table defaults to `~/.rogue.scores.json`.

Run tests and project checks with:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo build --release
cargo check --target wasm32-unknown-unknown
cargo build --profile wasm-release --target wasm32-unknown-unknown
```

Project structure:

- `game`, `generation`, `map`, `player`, `monster`, `combat`, `item`, and
  `effects` contain the deterministic turn simulation.
- `command` defines the complete normal and master key set.
- `save` and `score` provide pure codecs/ranking plus native-file and browser
  storage integration; `platform` defines the testable browser storage seam.
- `main.rs` contains launcher/platform integration plus Bevy keyboard, prompt,
  modal, message, and 80×28 glyph-grid presentation state.
- `FEATURE_PARITY.md`, `PORTING_NOTES.md`, and `BUG_FIXES.md` record the source
  comparison and every intentional difference.

## Language tooling (Interslavic)

The game text is Interslavic; every inflected form is produced at runtime by
the [`interslavic`](https://crates.io/crates/interslavic) crate via the
`lang::speak()` template markers (see `RUNTIME_INFLECTION_PROMPT.md` and
`GLOSSARY.md`). Verification needs a sibling checkout of
[slovowiki](https://github.com/gold-silver-copper/slovowiki) (release binary
built; override the location with `SLOVOWIKI=/path`):

```sh
./scripts/check_lang.sh   # template gate (check-text) + zero-pre-inflection lint
```

`game-lexicon.tsv` is generated from `src/lang.rs` by the
`regenerate_project_lexicon` test (golden file — the test fails on drift so
the regenerated TSV must be reviewed and committed).
