# Input and UX Types Proposal

Three input defects shipped in PR #29. All three are the same kind of mistake:
the types allowed an invalid state to be constructed, so nothing objected. This
document root-causes each one, then proposes the type changes that would have
made them unrepresentable rather than merely untested.

Written after reproducing all three against the built bundle — this is not a
speculative review.

---

## 1. The confirmed defects

### 1.1 Zoom anchors to the corner instead of the fingers

**Reproduced.** Pinching a landscape phone viewport does scale the map, but the
content jumps to the pane's top-left instead of staying under the fingers.

Root cause: `map_gesture_input` computes a pan for the *new* zoom, then clamps
it against `screen.terminal` — which is the *previous frame's* layout, still
carrying the previous zoom.

```rust
// map_gesture_input
let layout = screen.terminal;          // zoom = LAST frame's value
let zoom = (pinch.start_zoom * ratio).clamp(1.0, layout.max_zoom());
let pan  = (midpoint - pane.min) - content * cell;   // computed for `zoom`
view.pan = layout.clamp_pan(pan);      // clamped against the OLD zoom
```

`clamp_pan` reads `self.zoom` through `map_content_size()`. On the first pinch
frame the old zoom is 1.0, so content size equals pane size, the
`content <= pane` branch fires, and the function returns the *centring* value —
zero — discarding the pan entirely. Measured at 800×360:

| | pan |
|---|---|
| wanted | `(-492, -500)` |
| clamped against stale zoom | `(0, 0)` |
| clamped against correct zoom | `(-492, -500)` |

Every frame lags, so the pan is repeatedly crushed toward zero and the map
sticks to the corner.

**Why the type allowed it.** `TerminalLayout` carries `zoom` and `pan` as two
independent `f32`/`Vec2` fields, and `clamp_pan(&self, pan)` silently depends on
`self.zoom` agreeing with the zoom the caller had in mind. Nothing in the
signature says "this pan must belong to this zoom". `calculate_terminal_layout_for`
happens to set zoom before clamping and is correct; `map_gesture_input` does not
and is wrong. Both compile.

### 1.2 There is no zoom channel on desktop at all

`map_gesture_input` reads only `Res<Touches>`. On macOS a trackpad pinch is
delivered as a `wheel` event with `ctrlKey`, never as `TouchEvent`. So on a Mac
laptop — the machine this is being developed on — pinch produces literally no
input. The feature is invisible, which reads as "zooming doesn't work" long
before the anchoring bug is even reachable.

I scoped mouse-wheel zoom out in `LANDSCAPE_LAYOUT_PROMPT.md` §6 as a follow-up.
That was the wrong call: it left the primary development and desktop-play
platform with no way to reach the feature at all.

**Why the type allowed it.** Zoom intent is expressed nowhere. The gesture
system reaches directly for one concrete input device. There is no
`ZoomIntent`/`PanIntent` that several devices can produce, so "which devices can
zoom?" is not a question any type asks.

### 1.3 The sidebar is a 30%-of-screen invisible button

`pointer_cell` normalises every hit to canonical 80×26 coordinates, and callers
read *meaning* out of the row number:

```rust
if cell == player_cell || cell.row == STATUS_ROW { /* open player actions */ }
```

In stacked mode `STATUS_ROW` is one row out of 26 — a deliberate, small target.
In landscape I made the **entire chrome pane** report `row: STATUS_ROW`:

```rust
LayoutMode::SideBySide { .. } => PointerCell { column: 0, row: STATUS_ROW },
```

So every tap anywhere in the sidebar — including the large empty region between
the message log and the status block, which reads as inert background — opens
the player action sheet. Tap outside a sheet to dismiss it and the next tap in
that same dead space brings it straight back. That is the reported "when I try
to click off the screen it reenters click mode".

**Why the type allowed it.** `PointerCell { column: usize, row: usize }` is
geometry. The semantics ("this is the player-actions surface") live in a
magic-number comparison at the call site. Widening which pixels map to row 25
silently widened what is a button. No type changed, so nothing was rechecked.

Worse: I wrote a test that *enshrines* the bug —
`sidebar_taps_never_resolve_to_a_dungeon_cell_and_open_player_actions` asserts
`cell.row == STATUS_ROW` across the whole sidebar and calls it correct. The test
encodes the same confusion as the code.

### 1.4 Press ownership is decided by pairwise guards

Three systems read the same raw press and each decides independently whether it
is theirs:

```
action_input        → arms sheet buttons, or dismisses on an outside tap
map_gesture_input   → claims pinches and pans
pointer_input       → opens context sheets, starts travel
```

Coordination is a growing web of one-way guards: `pointer_input` checks
`action_press.armed.is_some()`, then `screen.action_sheet.is_some()`, then
`gesture.owns_touch()`; `action_input` checks `press.armed.is_none()`. That is
O(n²) in consumers, and every new consumer must be added to every other's guard
list. It is also order-dependent: `action_input` runs *before*
`map_gesture_input`, so the second finger of a pinch can arm a sheet button
before the pinch is recognised.

**Why the type allowed it.** Nothing represents "this physical press has been
consumed by X". `ActionPress`, `MapClickHistory`, and `MapGesture` are three
independent `Option`-bags over the same event.

---

## 2. Proposal

Seven changes, ordered by value per unit of churn. 1–3 fix the shipped defects;
4–7 close the class.

### 2.1 Hit testing returns meaning, not coordinates

Replace the geometric `PointerCell` result with a semantic target. Geometry
stays internal to the transform.

```rust
/// What the player actually pointed at. Produced only by the layout transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PointerTarget {
    /// A dungeon cell. The only variant that can become a `Pos`.
    Map(Pos),
    /// The player's own glyph.
    Player,
    /// The status readout — stacked row or landscape block.
    Status,
    /// Message stream. Deliberately inert: taps here do nothing.
    MessageLog,
    /// Between or around the panes. Never actionable.
    Dead,
}
```

`dungeon_pos_at_cell` disappears: only `PointerTarget::Map` carries a `Pos`, so a
sidebar hit *cannot* be turned into a dungeon position by any code path.

The bug in §1.3 becomes impossible to write, because the sidebar's empty region
maps to `MessageLog`/`Dead`, and the compiler forces every `match` to say what
those mean. Adding a future pane forces the same decision again.

**Cost:** medium. ~20 call sites, most mechanical. The action-sheet layout also
carries a `selected_cell: Option<PointerCell>` for the highlight, which becomes
`Option<Pos>` plus a `cell_rect(Pos)` lookup.

### 2.2 Zoom and pan become one indivisible, always-consistent value

The §1.1 bug exists because a pan can be clamped against a zoom it does not
belong to. Make that unrepresentable by constructing the pair together and never
exposing a setter for either half.

```rust
/// A validated map view transform. There is no way to hold a pan that has not
/// been clamped against the zoom it is paired with.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewTransform {
    zoom: Zoom,
    pan: Vec2,          // private; always already clamped for `zoom`
}

impl ViewTransform {
    /// The only constructor. Clamping happens here, once, against the zoom
    /// being installed — never against a stale one.
    fn new(fit: FitScale, pane: Rect, zoom: Zoom, desired_pan: Vec2) -> Self { … }

    fn zoom(&self) -> Zoom { self.zoom }
    fn pan(&self) -> Vec2 { self.pan }
}
```

`clamp_pan` stops being a public method that can be called against the wrong
receiver; it becomes a private step inside the constructor. `map_gesture_input`
is then physically unable to reproduce §1.1 — it must hand the new zoom and the
desired pan to `ViewTransform::new` together.

**Cost:** small. This is the highest value-to-churn change in the document and
alone fixes the reported zoom failure.

### 2.3 One claim phase owns each press

Introduce a single system that runs before all consumers and resolves a press to
exactly one owner. Downstream systems match on the decision instead of
re-deriving it.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressOwner {
    /// An action-sheet button armed at press time.
    SheetButton(Entity),
    /// A dismissal: outside an open sheet.
    Dismiss,
    /// A map interaction at a target.
    Map(PointerTarget),
    /// A multi-touch gesture. Claimed the moment a second finger lands.
    Gesture,
}

#[derive(Resource, Debug, Default)]
struct ClaimedPress(Option<Claim>);

struct Claim {
    pointer: ActionPointer,
    owner: PressOwner,
    origin: Logical,
}
```

Ordering: `claim_press` → `action_input` → `map_gesture_input` → `pointer_input`,
with each consumer handling only its own `PressOwner` variant. A press can then
never be consumed twice, the "dismiss then immediately reopen" shape in §1.3
becomes structurally impossible independently of the `PointerTarget` fix, and
the `action_input`-before-gesture ordering hazard disappears because a
second finger is classified as `Gesture` before anything else looks.

This also deletes the pairwise guards: `pointer_input`'s three early-returns
collapse into `let PressOwner::Map(target) = claim.owner else { return }`.

**Cost:** medium-large, and the most invasive item here. Worth doing after 2.1
and 2.2 have landed and stabilised.

### 2.4 A device-independent zoom intent

```rust
enum ViewIntent {
    Zoom { factor: f32, anchor: Logical },
    PanBy(Vec2),
    Reset,
}
```

Touch pinch, `ctrl`+wheel (macOS trackpad pinch), plain wheel, and `+`/`-` keys
all *produce* `ViewIntent`; one system *consumes* it. §1.2 stops being possible
to overlook, because the question "which devices produce this?" is now a visible
list rather than an unasked question.

Recommend shipping trackpad/wheel zoom with this — the desktop gap is the reason
the feature reads as broken today.

### 2.5 Pixel-space newtypes

`Vec2` currently means logical pixels, physical pixels, cell-space, and pan
offset interchangeably. `action_input` already multiplies by `scale_factor()`
for one comparison and not another; that is a latent bug waiting for a
high-DPI display.

```rust
struct Logical(Vec2);
struct Physical(Vec2);
struct Cells(Vec2);
```

**Cost:** small but wide. Best done alongside 2.1, since both touch the same
call sites.

### 2.6 Zoom as a validated scalar

```rust
#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Zoom(f32);   // invariant: 1.0 ..= max_for(fit_scale)

impl Zoom {
    const FIT: Zoom = Zoom(1.0);
    fn new(raw: f32, fit: FitScale) -> Zoom { … }   // the only way in
    fn is_fit(self) -> bool { … }
}
```

Removes the scattered `.clamp(1.0, layout.max_zoom())` calls, each of which is a
chance to clamp against the wrong bound — exactly the §1.1 failure mode.

### 2.7 Arrangement and geometry are different types

`ScreenLayout` holds `mode: LayoutMode` (what the viewport selected) while
`terminal.geometry.mode` holds the effective, modal-aware value. Two fields of
the same type where one is derived from the other invites reading the wrong one.

```rust
struct SelectedArrangement(LayoutMode);   // viewport-derived; drives zoom reset
struct EffectiveGeometry(LayoutGeometry); // modal-aware; drives rendering
```

**Cost:** trivial. Pure rename plus two newtypes.

---

## 3. Suggested order

| Step | Fixes | Churn |
|---|---|---|
| 2.2 `ViewTransform` | §1.1 zoom anchoring | small |
| 2.4 `ViewIntent` + wheel zoom | §1.2 desktop gap | small |
| 2.1 `PointerTarget` | §1.3 sidebar button | medium |
| 2.6 `Zoom`, 2.7 arrangement types | class of §1.1 | trivial |
| 2.3 `ClaimedPress` | §1.4 ownership races | large |
| 2.5 pixel newtypes | latent DPI bugs | wide |

The first three restore correct behaviour. The last three close the class so the
next pane, gesture, or input device cannot reintroduce it.

## 4. Tests that must change

`sidebar_taps_never_resolve_to_a_dungeon_cell_and_open_player_actions` asserts
the §1.3 bug is correct behaviour and must be rewritten: the sidebar's *status
block* should open player actions, and its *message area* should do nothing.

Two tests are missing entirely and would have caught §1.1:

- A pinch must keep the anchor cell under the finger midpoint across the whole
  gesture, not just at the endpoints.
- `clamp_pan` must be applied against the zoom being installed. Under 2.2 this
  test becomes unnecessary because the situation is unconstructible — which is
  the point.
