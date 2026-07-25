# Porting notes

The C source in `../rogue5.4` is the behavioral authority.

| C source | Rust module |
| --- | --- |
| `main.c`, `init.c`, `extern.c`, `options.c` | `game`, `item`, `monster`, and startup/options state in `main.rs` |
| `rooms.c`, `passages.c`, `new_level.c` | `generation`, `map`, `game` |
| `command.c`, `move.c`, `misc.c` | `command`, `game`, and prompt state machines in `main.rs` |
| `things.c`, `pack.c`, `armor.c`, `weapons.c`, `rings.c` | `item`, `player`, `game`, and inventory views in `main.rs` |
| `potions.c`, `scrolls.c`, `sticks.c` | `item`, `effects`, `game` |
| `monsters.c`, `chase.c`, `fight.c` | `monster`, `combat`, `game` |
| `daemon.c`, `daemons.c` | `effects`, `game` |
| `rip.c`, `common.c`, `scmisc.c`, `scedit.c` | `score`, `game`, and end screens in `main.rs` |
| `save.c`, `state.c` | `save` and serializable core types |
| `io.c`, `mach_dep.c`, `mdport.c` | Bevy application, launcher, signals, messages, and glyph rendering in `main.rs` |

The map uses explicit terrain enums instead of character-plus-bit-mask cells.
The C `F_REAL` bit, and with it every hidden-terrain variant, is gone: mrzavec
never generates a secret door or a secret corridor, so a wall is always a wall
and there is nothing to search one for. This is a deliberate gameplay
divergence from Rogue 5.4.5, not a porting gap. Removing the two depth-scaled
secrecy rolls also shifts the generation RNG stream, so a given seed produces a
different (equally valid) dungeon than it did before; `save_version` is 14.
Stable IDs replace C list-node pointer identity for equipment. The RNG is a
fixed, serializable xorshift64* stream; this intentionally makes seeded Rust
games portable rather than reproducing a platform libc random stream.

The C message accumulator and `endmsg` behavior become a serial-numbered core
message history plus a nonblocking Bevy-side sentence stream. Consecutive
events receive normalized punctuation and spacing, wrap at word boundaries
across the three newest visible rows, and never stop at `--More--`; an
associated one-line prompt is rendered after the events while remaining
immediately actionable. Display-only
capitalization leaves the raw recall buffer unchanged. Terminal tabs and
modal/help limits are expanded into a fixed 80×26 virtual terminal before
rendering: three event rows, 22 dungeon rows, and one status row. The terminal
always scales and centers in the complete safe-area-adjusted viewport. Temporary
Bevy action sheets supply context and modal controls without consuming or
overwriting terminal rows, so opening, closing, or paging a sheet cannot change
terminal scale or pointer mapping. The complete command catalog is categorized
from structured `HELP_ENTRIES` metadata and excludes only non-command
explanation rows and keyboard-only run variants. Explicitly paginated menus and
modal views retain their Space-driven `--More--` behavior.

Pointer input is a deliberate extension beyond Rogue 5.4.5. Bevy mouse and
touch events share the terminal's calculated origin and scale on native and
WASM; there is no DOM input layer and no persistent gameplay dock. Tapping `@`
or the status row opens player actions, as does tapping anywhere in the
landscape sidebar — the sidebar never resolves to a dungeon position, and the
gutter between the panes resolves to nothing at all. Tapping another dungeon cell opens an
exact-tile sheet and a single sparse cell outline. The sheet only consults a
core-owned knowledge-safe view: travel and move-without-pickup require remembered
passable terrain, fight requires an adjacent visible monster, and trap
identification never checks whether a hidden trap exists. The displayed glyph
is captured when the sheet opens for identification. A completed same-cell
desktop mouse double-click travels to a known reachable tile or begins directed
exploration toward an unseen coordinate. Touch uses the corresponding untimed
sheet actions and never relies on double-tap recognition.

Real Bevy buttons remain at least 44 logical pixels high. Sheets use one or two
columns, never exceed half the viewport, and page their content while leaving
the terminal fixed. Tile sheets use the opposite viewport half when necessary
to keep the selected-cell outline visible. `HELP_ENTRIES` remains the authority
for labels, category, importance, and priority, and `Komandy…` reaches every
printable command.
Pointer-down arms a button, release inside activates it, and leaving the control
cancels it. Outside taps close without retargeting the map. Multi-step
throw/zap/fight/move/trap/glyph actions inject their command first and defer the
direction or glyph until the original keyboard state machine reaches the
matching prompt on a later reactive redraw. Item and option prompts use the
same paginated action-sheet surface. Core-owned travel recomputes an
eight-direction BFS over already-seen passable cells and executes one ordinary
move per step after the user selects the explicit travel action. It cancels on
new input, damage, traps, blocking UI, displaced/blocked movement, or a newly
visible monster. The same ephemeral automation state also owns `x`
auto-exploration and directed exploration. Exploration uses a stricter graph:
only player-known passable cells, no diagonal corner cuts, and no revealed
traps. Ordinary mode chooses the nearest reachable frontier. Directed mode
first minimizes Chebyshev distance to the original coordinate, replans as map
memory grows, switches to exact safe travel if the coordinate becomes
reachable, and otherwise finishes at the closest reachable known-safe tile.
Exhausted-frontier tracking guarantees termination when a frontier reveals
nothing. Planning never reads unseen terrain, hidden traps, invisible monsters,
items, or secrets. Each step remains one ordinary movement turn, while input,
new visible interests, messages, damage, unsafe conditions, blocking,
displacement, depth changes, and game end stop the run. Original keyboard
commands, including both automatic-run families and `o` Options, are unchanged.
Exact travel and both exploration modes use the same roughly 60 Hz automation
cadence. That faster reactive wakeup is requested only while automation is
active; idle play returns to the normal 100 ms reactive wait without continuous
updates.

The three historical inventory display strategies are explicit presentation
states. Clear-screen is the default on the Bevy display (which always supports
clearing to end of line); overwrite and slow modes retain their different
pagination, prompts, RNG-shuffled discovery output, and message-recall side
effects. Action-specific item selection intentionally replaces C `get_item`'s
letter-first, `*`-to-list prompt with an immediate filtered menu. Its displayed
pack letters remain directly actionable; throw and zap select the item before
requesting a direction.

Signed integers preserve master-mode negative gold. A separate `in_pack` flag
safely represents the C master power command's out-of-pack equipment pointer
state when the pack is full. Arbitrary master-created object glyphs are retained, as
is `total_winner`'s reuse of the previous item's value for object types that
have no switch arm in the C source.

The safe Rust-native JSON save is versioned and atomically renamed. Restore
deserializes from the same validated open regular file, rejects symbolic links
and multiple hard links for normal games, rechecks file identity before
unlinking, and consumes a normal save before play resumes. As in the master
build, wizard saves remain reusable and may be hard-linked. Historical
encrypted C-save compatibility is not reproduced.

The WASM build retains the same JSON codec behind a key/value storage boundary.
Browser saves use versioned `localStorage` keys derived from logical option
slots. A normal entry is removed only after successful decoding, while wizard
entries remain reusable. Corrupt or incompatible entries are retained, and
storage denial or quota errors are displayed rather than treated as success.
The browser score list uses the same pure one-best-nonwinner ranking code, but
is local to the browser profile; no shared leaderboard is implied.

Hallucination glyphs are simulation state rather than frame-time randomness.
The `visuals` daemon consumes the seeded gameplay RNG once for each eligible
object, unknown stair, and visible or detected monster after a turn, stores the
chosen glyphs, and Bevy renders that stored snapshot without advancing RNG.
Those glyph snapshots are included in the versioned save schema.

The native launcher preserves the reference `-V`, `-h`, `-s`, `-d`, ignored
`-r`, accepted `-S`, empty-argument wizard gate, positional restore, and
`$ROGOSEED`/wizard `$SEED` interfaces. A safe handler covers the operating
system's interrupt/terminate/hangup signals: it only sets an atomic flag, then
the Bevy main thread performs the reference automatic save. With `-S`, the
same signal instead records the original untaxed death by `signal`. Deliberate
handling of process-fault signals such as segmentation violations is omitted;
attempting Rust serialization after memory corruption would not be safe.

The browser launcher has no CLI, native environment, signal, or path model. It
uses a browser-safe `player` name and the logical save/score slots `default` and
`local`, consumes a saved normal game at startup, and otherwise begins a new
seeded game. The host page supplies a responsive `#mrzavec` canvas whose
explicit parent size is independent of the canvas child. Bevy fits its window
to that parent after CSS safe-area insets have removed unusable browser space.
The terminal scales uniformly into the complete remaining area. Temporary action
sheets are sized from the map pane's rendered width and overlay it. Native uses
the same layout in a resizable window.

Two arrangements share that transform, chosen from canvas dimensions alone.
Stacked is the historic 80×26 with Rogue's 3/22/1 partition. Landscape places
the 80×22 map at the left and a 20/24/32-column text sidebar at the right across
a one-column gutter; the widest sidebar whose map scale stays within 8% of the
stacked scale wins, with a hysteresis band so a dragged window edge cannot
oscillate. The map is its own grid layered over the chrome grid, so zoom scales
it without touching text; in stacked mode the chrome's map rows are blanked
because the opaque map grid covers them, which keeps the per-turn glyph count
the same as a single grid. Any full-screen or overlay modal replaces the map, so
it renders in stacked geometry regardless of arrangement and every modal line
capacity and pagination rule is unchanged. The landscape sidebar renders the
status one field per line with spelled-out labels; both label sets read the same
`(label, value)` parts, so the stacked 80-column row stays byte-identical.

The sidebar's message area shows already-displayed text. Entries are appended at
exactly one point — where a displayed message is replaced by new input — so
collection, ordering, and `--More--` pacing are untouched and gated text cannot
appear early. The log is view state: it is never read back into the stream and
never persisted.

Touch pinch and pan are view state on the map pane. Zoom multiplies the fit
scale for map glyphs only and is clamped between fit and the smaller of 4× or a
44-pixel cell; pan is clamped to the map's own edges, centring an axis whose
content is smaller than the pane. Both live inside the single render-and-hit-test
transform, so a zoomed tap cannot land on a different cell than it appears to.
At fit zoom no touch is claimed, leaving unzoomed play byte-identical; past fit a
drag beyond ten logical pixels becomes a pan and suppresses the tap, and taps are
resolved on release instead of on press. Automatic movement recentres when the
player comes within three cells of a pane edge. A live gesture requests the same
high-frequency wakeup automation uses and returns to the reactive idle wait when
the fingers lift.
Explicit `S` remains the authoritative save-and-stop path. No unload or
visibility checkpoint is created because browser lifecycle delivery is not
reliable and a reusable background checkpoint would enable save scumming.

The local JSON score table uses the configured player name as its identity for
Rogue's one-best-nonwinner rule; the historical table used the Unix UID.

The original Ctrl-Z terminal job-control command has no direct equivalent in a
Bevy window. It is accepted as a free command and reports that suspension is
unavailable. The `!` shell escape remains available and uses `$SHELL`, falling
back to `/bin/sh`.

In WASM, both job control and the `!` shell escape report that the operation is
unavailable. Native shell behavior is unchanged.

The `flush` option is retained in saves and the option editor, but its
terminal-typeahead behavior is naturally inert because Bevy receives discrete
key presses. Plain `hjklyubn` movement and `.` waiting supply application-level
key repeat after 300 ms and then every 100 ms, consistently across native and
browser builds; prompts, modifiers, and blocked input reset it. A complete run
command is likewise simulated between rendered frames, so `jump` cannot change
intermediate window refreshes; it still has the
reference gameplay-RNG effect of suppressing hallucination `visuals` redraws
while a run continues.

The final parity audit found no player-visible gameplay behavior that could not
be compared conclusively with the local Rogue 5.4.5 source. The intentional
platform adaptations above and the four narrowly scoped defects retained in
`BUG_FIXES.md` account for every known difference.
