#[cfg(test)]
use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};
#[cfg(test)]
use bevy::math::DVec2;
use bevy::{
    ecs::system::SystemParam,
    input::touch::Touches,
    prelude::*,
    text::LineHeight,
    ui::FocusPolicy,
    window::{PrimaryWindow, RequestRedraw, WindowResizeConstraints, WindowResolution},
    winit::{UpdateMode, WinitSettings},
};
#[cfg(test)]
use mrzavec::command::Direction;
use mrzavec::help::{
    ACTIONS_LABEL, ActionImportance, COMMANDS_LABEL, CommandCategory, EXPLORE_TOWARD_ACTION_LABEL,
    HELP_COMMANDS_HEADING, HELP_ENTRIES, HelpEntry, POINTER_HELP_HEADING, POINTER_HELP_LINES,
    STATUS_SIDEBAR_LABELS, TRAVEL_ACTION_LABEL,
};
use mrzavec::{
    DISPLAY_HEIGHT, DISPLAY_WIDTH, DUNGEON_FIRST_ROW, DUNGEON_ROWS, EVENT_ROWS, Game, STATUS_ROW,
    command::{Command, WizardCommand, parse},
    item::{
        ARMOR_NAMES, ARMOR_WEIGHTS, ItemKind, POTION_NAMES, POTION_WEIGHTS, RING_NAMES,
        RING_WEIGHTS, SCROLL_NAMES, SCROLL_WEIGHTS, STICK_NAMES, STICK_WEIGHTS, WEAPON_NAMES,
        WEAPON_WEIGHTS,
    },
    lang::speak,
    map::Pos,
    save, score,
};
use std::time::Duration;
#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const CELL_W: f32 = 12.0;
const CELL_H: f32 = 24.0;
const FONT_SIZE: f32 = 20.0;
const ACTION_BUTTON_HEIGHT: f32 = 48.0;
const ACTION_NAVIGATION_HEIGHT: f32 = 44.0;
const ACTION_HEADER_HEIGHT: f32 = 32.0;
const ACTION_GAP: f32 = 4.0;
const ACTION_PANEL_BORDER_WIDTH: f32 = 1.0;
const ACTION_MIN_COLUMN_WIDTH: f32 = 180.0;
const ACTION_MAX_HEIGHT_FRACTION: f32 = 0.5;
const MODAL_MORE_ROW: usize = DISPLAY_HEIGHT - 1;
const MODAL_PAGE_ROWS: usize = MODAL_MORE_ROW;
/// Sidebar widths tried widest-first when selecting a landscape layout.
const SIDEBAR_CANDIDATES: [usize; 3] = [32, 24, 20];
/// Blank columns between the map pane and the text sidebar.
const SIDEBAR_GUTTER: usize = 1;
/// A landscape split is taken only when its map scale stays at least this
/// fraction of the scale the stacked layout would achieve at the same viewport.
const SIDEBAR_SCALE_TOLERANCE: f32 = 0.92;
/// Widened/narrowed either side of the tolerance so dragging a window edge
/// across the boundary does not oscillate between modes.
const LAYOUT_MODE_HYSTERESIS: f32 = 0.03;
/// Zoom is 1.0 at fit-to-pane. The cap keeps a cell at or below this height so
/// glyphs stay legible rather than becoming a handful of giant characters.
const MAX_ZOOM_CELL_HEIGHT: f32 = 44.0;
const MAX_ZOOM_FACTOR: f32 = 4.0;
/// A one-finger drag becomes a pan only past this distance; below it the
/// gesture is still a tap.
const PAN_SLOP: f32 = 10.0;
/// Auto-follow recenters when the player comes within this many cells of the
/// map pane edge.
const FOLLOW_MARGIN_CELLS: f32 = 3.0;
/// Retained already-shown messages. Comfortably more than the tallest sidebar
/// can render; the renderer takes the tail that fits.
const MESSAGE_LOG_CAPACITY: usize = 64;
const MOVEMENT_REPEAT_DELAY: Duration = Duration::from_millis(300);
const MOVEMENT_REPEAT_INTERVAL: Duration = Duration::from_millis(100);
const AUTOMATION_INTERVAL: Duration = Duration::from_micros(16_667);
const MAP_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const MOVEMENT_KEYS: [(KeyCode, char); 8] = [
    (KeyCode::KeyH, 'h'),
    (KeyCode::KeyJ, 'j'),
    (KeyCode::KeyK, 'k'),
    (KeyCode::KeyL, 'l'),
    (KeyCode::KeyY, 'y'),
    (KeyCode::KeyU, 'u'),
    (KeyCode::KeyB, 'b'),
    (KeyCode::KeyN, 'n'),
];
const GLYPH_COLOR: Color = Color::srgb(0.82, 0.82, 0.78);
const ACTION_BACKGROUND_COLOR: Color = Color::BLACK;
const ACTION_BUTTON_COLOR: Color = Color::BLACK;
const ACTION_BUTTON_HOVERED_COLOR: Color = Color::srgb(0.16, 0.16, 0.15);
const ACTION_BUTTON_PRESSED_COLOR: Color = GLYPH_COLOR;
const ACTION_BORDER_COLOR: Color = Color::srgb(0.48, 0.48, 0.45);
const ACTION_DIVIDER_COLOR: Color = Color::srgb(0.24, 0.24, 0.22);
const ACTION_DISABLED_COLOR: Color = Color::srgb(0.36, 0.36, 0.34);
const ACTION_DISABLED_BORDER_COLOR: Color = Color::srgb(0.22, 0.22, 0.21);
const ROGUE_RELEASE: &str = "2026-07-17";

fn held_repeat_keys() -> impl Iterator<Item = (KeyCode, char)> {
    MOVEMENT_KEYS.into_iter().chain([(KeyCode::Period, '.')])
}

fn version_message(game: &Game) -> String {
    format!(
        "rogue verzija 5.4.5 izdańje {ROGUE_RELEASE} temnica {} (chongo was here)",
        game.dungeon_number
    )
}

fn recall_last_message(game: &mut Game) {
    let message = game.recall_message.clone();
    game.message(message);
}

fn remembered_inline_prompt(state: &mut State, text: impl Into<String>) -> Modal {
    let text = text.into();
    state.game.remember_message(&text);
    Modal::inline_prompt(message_display_text(&text))
}

/// Apply `io.c::endmsg`'s presentation rule without changing the raw text
/// retained by the simulation for Ctrl-R recall. Prompt templates reach the
/// screen through here, so ⟨…⟩ markers are rendered first (`speak` is
/// idempotent on already-rendered text).
fn message_display_text(text: &str) -> String {
    let mut displayed = speak(text);
    let mut chars = displayed.char_indices();
    let Some((_, first)) = chars.next() else {
        return displayed;
    };
    let second = chars.next().map(|(_, ch)| ch);
    if first.is_lowercase() && second != Some(')') {
        // Unicode-aware: ž/č/š-initial messages must capitalize too.
        displayed.replace_range(0..first.len_utf8(), &first.to_uppercase().to_string());
    }
    displayed
}

fn wizard_password_matches(input: &str) -> bool {
    input == "bathtub"
}

fn password_prompt(pending: Pending) -> String {
    if pending == Pending::StartupPassword {
        speak("parola ⟨n:čarovnik:gen⟩: ")
    } else {
        speak("parola ⟨n:čarovnik:gen:U⟩: ")
    }
}

fn call_prompt(game: &Game) -> String {
    if game.options.terse {
        "nazvati: ".into()
    } else {
        speak("kako ⟨v2:hotěti⟩ to nazvati? ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalPresentation {
    InlinePrompt,
    Overlay,
    FullScreen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Modal {
    text: String,
    presentation: ModalPresentation,
    offset: usize,
}

impl Modal {
    fn inline_prompt(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            presentation: ModalPresentation::InlinePrompt,
            offset: 0,
        }
    }

    fn overlay(text: impl Into<String>) -> Self {
        let text = text.into();
        debug_assert!(
            text.lines().count() <= STATUS_ROW,
            "overlay content must fit above the status row"
        );
        Self {
            text,
            presentation: ModalPresentation::Overlay,
            offset: 0,
        }
    }

    fn event_overlay_or_full_screen(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.lines().count() <= STATUS_ROW {
            Self::overlay(text)
        } else {
            Self::full_screen(text)
        }
    }

    fn full_screen(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            presentation: ModalPresentation::FullScreen,
            offset: 0,
        }
    }
}

impl std::ops::Deref for Modal {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.text
    }
}

#[derive(Resource)]
struct State {
    game: Game,
    modal: Option<Modal>,
    preserve_message_case: bool,
    slow_discovery_lines: Vec<String>,
    message_serial_seen: u64,
    visible_message: Option<String>,
    pending: Option<Pending>,
    score_recorded: bool,
    input_buffer: String,
    count_prefix: String,
    counted_command: Option<(Command, u16)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Quaff,
    Read,
    Eat,
    Wield,
    Wear,
    PutRing,
    PutRingHand(u64),
    RemoveRingHand,
    Drop,
    ThrowSelect,
    ZapSelect,
    ThrowDirection(u64),
    ZapDirection(u64),
    FightDirection(bool),
    MoveDirection,
    TrapDirection,
    Identify,
    CallSelect,
    CallText(u64),
    AutoCall,
    Options(usize),
    SaveConfirm,
    SaveFileText,
    SaveOverwrite,
    MagicDetection,
    FoodDetection,
    Help,
    IdentifyGlyph,
    Discoveries,
    DiscoveryMore,
    SlowDiscoveryPrompt,
    SlowDiscovery(usize),
    PickyInventory,
    SlowInventory(usize),
    More,
    Password,
    StartupPassword,
    QuitConfirm,
    WizardCharge,
    WizardListType,
    WizardCreateType,
    WizardCreateWhich(ItemKind),
    WizardCreateBlessing(ItemKind, u8),
    WizardCreateGold,
}
/// Index into the owning grid's buffer.
#[derive(Component)]
struct Cell(usize);
/// Marks a cell as belonging to the map grid rather than the chrome grid.
#[derive(Component)]
struct MapCell;
/// Mirrored onto the glyph so the layout pass can pick the map's zoomed scale
/// without walking up to the parent cell.
#[derive(Component)]
struct MapMarker(bool);
#[derive(Component)]
struct Glyph;
#[derive(Component)]
struct GameRoot;
#[derive(Component)]
struct TerminalViewport;
/// The chrome grid: event stream and status in stacked mode, the text sidebar
/// in landscape, and the full page for modals.
#[derive(Component)]
struct TerminalGrid;
/// The 80×22 dungeon map. Its own grid so zoom can scale it without touching
/// the text, which must stay at a constant size and keep its 44 px targets.
#[derive(Component)]
struct MapGrid;
/// Clip window the zoomed map is drawn through.
#[derive(Component)]
struct MapViewport;
#[derive(Component)]
struct ActionOverlay;
#[derive(Component)]
struct SelectedCellHighlight;

type LayoutNodeQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        Option<&'static TerminalViewport>,
        Option<&'static TerminalGrid>,
        Option<&'static MapViewport>,
        Option<&'static MapGrid>,
    ),
>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionContext {
    Player,
    Tile { target: Pos, displayed_glyph: char },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TouchAction {
    Command(char),
    TravelTo(Pos),
    ExploreToward(Pos),
    Directional { command: char, target: Pos },
    IdentifyDisplayedGlyph { target: Pos, glyph: char },
    OpenAllCommands,
    OpenCategory(CommandCategory),
    PreviousPage,
    NextPage,
    PreviousPromptPage,
    NextPromptPage,
    OptionRow(usize),
    Back,
    Close,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionButtonLayout {
    Content,
    Navigation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionTone {
    Normal,
    Urgent,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActionSpec {
    action: TouchAction,
    label: String,
    layout: ActionButtonLayout,
    tone: ActionTone,
    priority: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RankedActionCommand {
    command: char,
    importance: ActionImportance,
    priority: u8,
    declaration_order: usize,
}

#[derive(Component)]
struct ActionButton {
    action: TouchAction,
    tone: ActionTone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ActionMenuMode {
    #[default]
    Closed,
    Context {
        context: ActionContext,
        page: usize,
    },
    CommandCategories {
        context: ActionContext,
        page: usize,
    },
    CommandCategory {
        context: ActionContext,
        category: CommandCategory,
        page: usize,
    },
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
struct ActionUi {
    mode: ActionMenuMode,
    context_depth: Option<u32>,
    prompt_pending: Option<Pending>,
    prompt_page: usize,
}

impl Default for ActionUi {
    fn default() -> Self {
        Self {
            mode: ActionMenuMode::Closed,
            context_depth: None,
            prompt_pending: None,
            prompt_page: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeferredPhase {
    CommandInjected,
    WaitingForAnswer,
    AnswerInjected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeferredAnswer {
    Direction(char),
    DisplayedGlyph(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeferredTarget {
    command: char,
    origin: Pos,
    depth: u32,
    target: Pos,
    answer: DeferredAnswer,
    phase: DeferredPhase,
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
struct DeferredTargetInput(Option<DeferredTarget>);

#[derive(Resource, Debug)]
struct TerminalBuffer {
    cells: Vec<char>,
    map: Vec<char>,
    updated_glyphs: usize,
}

impl Default for TerminalBuffer {
    fn default() -> Self {
        Self {
            // NUL is never displayed, so the first render updates every glyph.
            cells: vec!['\0'; DISPLAY_WIDTH * DISPLAY_HEIGHT],
            map: vec!['\0'; DISPLAY_WIDTH * DUNGEON_ROWS],
            updated_glyphs: 0,
        }
    }
}

/// Which arrangement the viewport selected. `SideBySide` puts the 80×22 map on
/// the left and all text in a right-hand sidebar; `Stacked` is Rogue's classic
/// 3/22/1 event-map-status partition. Derived from viewport dimensions only —
/// never from device type, user agent, or touch capability, so a resized native
/// window crosses the boundary exactly like a browser rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LayoutMode {
    #[default]
    Stacked,
    SideBySide {
        sidebar: usize,
    },
}

impl LayoutMode {
    #[cfg_attr(not(test), expect(dead_code, reason = "used by the layout tests"))]
    fn sidebar(self) -> Option<usize> {
        match self {
            LayoutMode::Stacked => None,
            LayoutMode::SideBySide { sidebar } => Some(sidebar),
        }
    }
}

/// Cell geometry of one arrangement. The map is always its own 80×22 grid so
/// that zoom can scale it without touching the text; `chrome_*` describes the
/// separate grid holding the event stream and status.
///
/// In `Stacked` the chrome grid is the full 80×26 and the map grid is drawn
/// over its middle 22 rows, which keeps the existing full-screen and overlay
/// modal code writing into an unchanged 80×26 buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LayoutGeometry {
    mode: LayoutMode,
    columns: usize,
    rows: usize,
    map_column: usize,
    map_row: usize,
    chrome_column: usize,
    chrome_row: usize,
    chrome_columns: usize,
    chrome_rows: usize,
}

impl Default for LayoutGeometry {
    fn default() -> Self {
        Self::stacked()
    }
}

impl LayoutGeometry {
    const fn stacked() -> Self {
        Self {
            mode: LayoutMode::Stacked,
            columns: DISPLAY_WIDTH,
            rows: DISPLAY_HEIGHT,
            map_column: 0,
            map_row: DUNGEON_FIRST_ROW,
            chrome_column: 0,
            chrome_row: 0,
            chrome_columns: DISPLAY_WIDTH,
            chrome_rows: DISPLAY_HEIGHT,
        }
    }

    const fn side_by_side(sidebar: usize) -> Self {
        Self {
            mode: LayoutMode::SideBySide { sidebar },
            columns: DISPLAY_WIDTH + SIDEBAR_GUTTER + sidebar,
            rows: DUNGEON_ROWS,
            map_column: 0,
            map_row: 0,
            chrome_column: DISPLAY_WIDTH + SIDEBAR_GUTTER,
            chrome_row: 0,
            chrome_columns: sidebar,
            chrome_rows: DUNGEON_ROWS,
        }
    }

    fn for_mode(mode: LayoutMode) -> Self {
        match mode {
            LayoutMode::Stacked => Self::stacked(),
            LayoutMode::SideBySide { sidebar } => Self::side_by_side(sidebar),
        }
    }

    fn logical_size(&self) -> Vec2 {
        Vec2::new(CELL_W * self.columns as f32, CELL_H * self.rows as f32)
    }
}

/// The uniform fit scale for a geometry at a viewport, matching the historic
/// clamp. Zoom multiplies this for the map pane only.
fn geometry_scale(window_size: Vec2, geometry: LayoutGeometry) -> f32 {
    let logical = geometry.logical_size();
    (window_size.x / logical.x)
        .min(window_size.y / logical.y)
        .clamp(0.1, 1.0)
}

/// Pick the widest sidebar whose map scale stays within tolerance of what the
/// stacked layout would achieve, else stay stacked. `previous` supplies the
/// hysteresis so a viewport hovering on the boundary does not flap.
fn select_layout_mode(window_size: Vec2, previous: LayoutMode) -> LayoutMode {
    let stacked = geometry_scale(window_size, LayoutGeometry::stacked());
    for sidebar in SIDEBAR_CANDIDATES {
        let candidate = LayoutMode::SideBySide { sidebar };
        let scale = geometry_scale(window_size, LayoutGeometry::side_by_side(sidebar));
        let tolerance = if previous == candidate {
            SIDEBAR_SCALE_TOLERANCE - LAYOUT_MODE_HYSTERESIS
        } else {
            SIDEBAR_SCALE_TOLERANCE + LAYOUT_MODE_HYSTERESIS
        };
        if scale >= stacked * tolerance {
            return candidate;
        }
    }
    LayoutMode::Stacked
}

/// Full-screen and overlay modals are written as an 80×26 page and hide the
/// map entirely, so they always render in stacked geometry regardless of which
/// arrangement the viewport selected. This keeps every modal's line capacity
/// and pagination unchanged in landscape.
fn modal_forces_stacked(state: &State) -> bool {
    state.modal.as_ref().is_some_and(|modal| {
        matches!(
            modal.presentation,
            ModalPresentation::FullScreen | ModalPresentation::Overlay
        )
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TerminalLayout {
    /// Top-left of the whole layout box in viewport pixels.
    origin: Vec2,
    /// Uniform fit scale. The map pane additionally multiplies by `zoom`.
    scale: f32,
    /// Map zoom, 1.0 at fit-to-pane.
    zoom: f32,
    /// Map pan in viewport pixels, already clamped to the map's bounds.
    pan: Vec2,
    logical_size: Vec2,
    rendered_size: Vec2,
    geometry: LayoutGeometry,
}

impl Default for TerminalLayout {
    fn default() -> Self {
        let geometry = LayoutGeometry::stacked();
        let logical_size = geometry.logical_size();
        Self {
            origin: Vec2::ZERO,
            scale: 1.0,
            zoom: 1.0,
            pan: Vec2::ZERO,
            logical_size,
            rendered_size: logical_size,
            geometry,
        }
    }
}

impl TerminalLayout {
    /// Rect of the map pane in viewport pixels — the clip window the zoomed map
    /// is drawn through, and the only region that resolves to dungeon cells.
    fn map_pane(&self) -> Rect {
        let min = self.origin
            + Vec2::new(
                self.geometry.map_column as f32 * CELL_W * self.scale,
                self.geometry.map_row as f32 * CELL_H * self.scale,
            );
        let size = Vec2::new(
            DISPLAY_WIDTH as f32 * CELL_W * self.scale,
            DUNGEON_ROWS as f32 * CELL_H * self.scale,
        );
        Rect::from_corners(min, min + size)
    }

    /// Rect of the chrome (event/status) grid in viewport pixels.
    fn chrome_pane(&self) -> Rect {
        let min = self.origin
            + Vec2::new(
                self.geometry.chrome_column as f32 * CELL_W * self.scale,
                self.geometry.chrome_row as f32 * CELL_H * self.scale,
            );
        let size = Vec2::new(
            self.geometry.chrome_columns as f32 * CELL_W * self.scale,
            self.geometry.chrome_rows as f32 * CELL_H * self.scale,
        );
        Rect::from_corners(min, min + size)
    }

    fn map_cell_size(&self) -> Vec2 {
        Vec2::new(CELL_W, CELL_H) * self.scale * self.zoom
    }

    /// Top-left of the zoomed map content, which may sit outside the pane.
    fn map_content_origin(&self) -> Vec2 {
        self.map_pane().min + self.pan
    }

    fn map_content_size(&self) -> Vec2 {
        Vec2::new(DISPLAY_WIDTH as f32, DUNGEON_ROWS as f32) * self.map_cell_size()
    }

    fn max_zoom(&self) -> f32 {
        if self.scale <= 0.0 {
            return 1.0;
        }
        (MAX_ZOOM_CELL_HEIGHT / (CELL_H * self.scale)).clamp(1.0, MAX_ZOOM_FACTOR)
    }

    /// Inverse of [`pointer_cell`]: the viewport rect of a canonical 80×26
    /// cell. Map rows go through the zoom/pan transform, chrome rows through
    /// the plain fit scale, so a round trip is exact at any zoom.
    fn cell_rect(&self, cell: PointerCell) -> Rect {
        if (DUNGEON_FIRST_ROW..STATUS_ROW).contains(&cell.row) {
            let size = self.map_cell_size();
            let min = self.map_content_origin()
                + Vec2::new(
                    cell.column as f32 * size.x,
                    (cell.row - DUNGEON_FIRST_ROW) as f32 * size.y,
                );
            return Rect::from_corners(min, min + size);
        }
        let size = Vec2::new(CELL_W, CELL_H) * self.scale;
        let min = self.chrome_pane().min
            + Vec2::new(cell.column as f32 * size.x, cell.row as f32 * size.y);
        Rect::from_corners(min, min + size)
    }

    /// Rect the action sheets lay out against. Stacked keeps the whole terminal
    /// exactly as before; landscape uses the map pane so sheets do not cover the
    /// sidebar.
    fn sheet_pane(&self) -> Rect {
        match self.geometry.mode {
            LayoutMode::Stacked => {
                Rect::from_corners(self.origin, self.origin + self.rendered_size)
            }
            LayoutMode::SideBySide { .. } => self.map_pane(),
        }
    }

    /// Clamp a pan so the map cannot be dragged past its own edges; an axis
    /// whose content is smaller than the pane is centered and ignores pan.
    fn clamp_pan(&self, pan: Vec2) -> Vec2 {
        let pane = self.map_pane().size();
        let content = self.map_content_size();
        let axis = |pan: f32, pane: f32, content: f32| {
            if content <= pane {
                (pane - content) / 2.0
            } else {
                pan.clamp(pane - content, 0.0)
            }
        };
        Vec2::new(
            axis(pan.x, pane.x, content.x),
            axis(pan.y, pane.y, content.y),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ActionSheetLayout {
    heading: String,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    columns: usize,
    button_width: f32,
    content: Vec<ActionSpec>,
    navigation: Vec<ActionSpec>,
    selected_cell: Option<PointerCell>,
}

#[derive(Resource, Debug, Clone, PartialEq, Default)]
struct ScreenLayout {
    viewport_size: Vec2,
    /// The arrangement the viewport selected, independent of whether a modal is
    /// currently forcing stacked geometry. Zoom resets on changes to this, not
    /// on the transient modal switch.
    mode: LayoutMode,
    terminal: TerminalLayout,
    /// Modals are a full page that replaces the map, so the map grid is hidden
    /// and the chrome grid renders the whole 80×26 buffer exactly as before.
    map_hidden: bool,
    action_sheet: Option<ActionSheetLayout>,
}

/// Map zoom and pan. View state only: it never affects what the player knows,
/// what is remembered versus visible, or any information boundary.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
struct MapView {
    zoom: f32,
    pan: Vec2,
    /// Reset triggers. Zoom returns to fit when the player changes level or the
    /// viewport selects a different arrangement.
    depth: u32,
    mode: LayoutMode,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            depth: 0,
            mode: LayoutMode::Stacked,
        }
    }
}

impl MapView {
    fn reset(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    fn is_fit(&self) -> bool {
        self.zoom <= 1.0 + f32::EPSILON
    }
}

/// Event text the player has already been shown, newest last.
///
/// A *view* of the message stream, never a source: entries are appended only at
/// the moment a displayed message is replaced, so nothing still gated behind a
/// `--More--` can appear here early, and message collection, ordering, and
/// pacing are untouched. The stacked three-row stream does not read this at all.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
struct MessageLog {
    entries: std::collections::VecDeque<String>,
}

impl MessageLog {
    fn record(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.entries.back().is_some_and(|last| last == text) {
            return;
        }
        self.entries.push_back(text.to_string());
        while self.entries.len() > MESSAGE_LOG_CAPACITY {
            self.entries.pop_front();
        }
    }
}

/// Transient touch-gesture bookkeeping. Kept out of `MapView` so an in-flight
/// gesture does not churn the value `ScreenLayout` is computed from.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
struct MapGesture {
    /// Active pinch: the two touch ids and the distance/zoom when it began.
    pinch: Option<PinchState>,
    /// Active one-finger drag on the map pane.
    drag: Option<DragState>,
    /// True while any gesture is running, so the app can request a faster
    /// update cadence and drop back to the reactive idle wait afterwards.
    active: bool,
    /// A zoomed touch that lifted without ever panning: still a tap, handed to
    /// `pointer_input` on release rather than on press.
    released_tap: Option<Vec2>,
}

impl MapGesture {
    /// While a gesture owns the touch, taps must not open sheets or travel.
    fn owns_touch(&self) -> bool {
        self.pinch.is_some() || self.drag.is_some_and(|drag| drag.panning)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PinchState {
    fingers: (u64, u64),
    start_distance: f32,
    start_zoom: f32,
    start_pan: Vec2,
    start_midpoint: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DragState {
    finger: u64,
    start: Vec2,
    start_pan: Vec2,
    /// Set once the drag passes `PAN_SLOP`; until then the gesture is still a
    /// tap and releasing must open a sheet as usual.
    panning: bool,
}

#[cfg(test)]
#[derive(Resource, Default)]
struct LayoutCalculationSamples(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionPointer {
    Mouse,
    Touch(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArmedActionButton {
    entity: Entity,
    action: TouchAction,
    pointer: ActionPointer,
    canceled: bool,
}

#[derive(Resource, Debug, Default)]
struct ActionPress {
    armed: Option<ArmedActionButton>,
}

impl ActionPress {
    fn try_arm(&mut self, button: ArmedActionButton) -> bool {
        if self.armed.is_some() {
            return false;
        }
        self.armed = Some(button);
        true
    }
}

#[derive(SystemParam)]
struct ActionPointerInput<'w, 's> {
    mouse_buttons: Res<'w, ButtonInput<MouseButton>>,
    touches: Res<'w, Touches>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

#[derive(SystemParam)]
struct ActionInputState<'w> {
    press: ResMut<'w, ActionPress>,
    action_ui: ResMut<'w, ActionUi>,
    injected: ResMut<'w, InjectedInput>,
    deferred: ResMut<'w, DeferredTargetInput>,
    map_clicks: ResMut<'w, MapClickHistory>,
    screen: Res<'w, ScreenLayout>,
    game: ResMut<'w, State>,
}

#[derive(SystemParam)]
struct MapPointerInput<'w, 's> {
    mouse_buttons: Res<'w, ButtonInput<MouseButton>>,
    touches: Res<'w, Touches>,
    time: Res<'w, Time>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    screen: Res<'w, ScreenLayout>,
    action_press: Res<'w, ActionPress>,
    gesture: Res<'w, MapGesture>,
    view: Res<'w, MapView>,
}

#[derive(SystemParam)]
struct MapPointerState<'w> {
    clicks: ResMut<'w, MapClickHistory>,
    deferred: ResMut<'w, DeferredTargetInput>,
    action_ui: ResMut<'w, ActionUi>,
    game: ResMut<'w, State>,
}

#[derive(SystemParam)]
struct KeyboardState<'w> {
    movement_repeat: ResMut<'w, MovementRepeat>,
    injected: ResMut<'w, InjectedInput>,
    map_clicks: ResMut<'w, MapClickHistory>,
    action_ui: ResMut<'w, ActionUi>,
    game: ResMut<'w, State>,
    message_log: ResMut<'w, MessageLog>,
    app_exit: MessageWriter<'w, AppExit>,
}

type ActionButtonQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Interaction,
        &'static ActionButton,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        Option<&'static Children>,
    ),
>;

#[derive(Resource, Default)]
struct MovementRepeat {
    key: Option<KeyCode>,
    remaining: Duration,
}

#[derive(Resource, Default)]
struct AutomationCadence {
    active: bool,
    remaining: Duration,
}

#[derive(Resource, Default)]
struct InjectedInput(Option<char>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArmedMapClick {
    target: Pos,
    depth: u32,
    canceled: bool,
    suppress_until: Option<Duration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompletedMapClick {
    target: Pos,
    depth: u32,
    completed_at: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SuppressedMapClick {
    target: Pos,
    depth: u32,
    expires_at: Duration,
}

#[derive(Resource, Debug, Default)]
struct MapClickHistory {
    armed: Option<ArmedMapClick>,
    completed: Option<CompletedMapClick>,
    suppressed: Option<SuppressedMapClick>,
}

impl MapClickHistory {
    fn clear(&mut self) {
        self.armed = None;
        self.completed = None;
        self.suppressed = None;
    }
}

impl MovementRepeat {
    fn reset(&mut self) {
        self.key = None;
        self.remaining = Duration::ZERO;
    }

    fn update(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        delta: Duration,
        enabled: bool,
    ) -> Option<char> {
        if !enabled {
            self.reset();
            return None;
        }

        if let Some((key, _)) = held_repeat_keys().find(|(key, _)| keys.just_pressed(*key)) {
            self.key = Some(key);
            self.remaining = MOVEMENT_REPEAT_DELAY;
            return None;
        }

        let held = self
            .key
            .filter(|key| keys.pressed(*key))
            .and_then(|key| held_repeat_keys().find(|(candidate, _)| *candidate == key));
        let Some((key, ch)) = held else {
            let Some((key, _)) = held_repeat_keys().find(|(key, _)| keys.pressed(*key)) else {
                self.reset();
                return None;
            };
            self.key = Some(key);
            self.remaining = MOVEMENT_REPEAT_DELAY;
            return None;
        };

        self.key = Some(key);
        if delta < self.remaining {
            self.remaining -= delta;
            return None;
        }
        let overrun = delta - self.remaining;
        let phase_nanos = overrun.as_nanos() % MOVEMENT_REPEAT_INTERVAL.as_nanos();
        self.remaining = if phase_nanos == 0 {
            MOVEMENT_REPEAT_INTERVAL
        } else {
            MOVEMENT_REPEAT_INTERVAL - Duration::from_nanos(phase_nanos as u64)
        };
        Some(ch)
    }
}

impl AutomationCadence {
    fn reset(&mut self) {
        self.active = false;
        self.remaining = Duration::ZERO;
    }

    fn should_advance(&mut self, delta: Duration) -> bool {
        if !self.active {
            self.active = true;
            self.remaining = AUTOMATION_INTERVAL;
            return true;
        }
        if delta < self.remaining {
            self.remaining -= delta;
            return false;
        }
        let overrun = delta - self.remaining;
        let phase_nanos = overrun.as_nanos() % AUTOMATION_INTERVAL.as_nanos();
        self.remaining = if phase_nanos == 0 {
            AUTOMATION_INTERVAL
        } else {
            AUTOMATION_INTERVAL - Duration::from_nanos(phase_nanos as u64)
        };
        true
    }
}

#[derive(Resource)]
#[cfg(not(target_arch = "wasm32"))]
struct TerminationSignal {
    pending: Arc<AtomicBool>,
    signal_quit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(not(target_arch = "wasm32"))]
enum Startup {
    Play {
        restore: Option<OsString>,
        signal_quit: bool,
        wizard_prompt: bool,
    },
    Scores(Option<OsString>),
    Version,
    Help,
    Die,
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_startup(args: impl IntoIterator<Item = OsString>) -> Result<Startup, char> {
    let mut args = args.into_iter().peekable();
    let mut restore = None;
    let mut signal_quit = false;
    let mut wizard_prompt = false;
    let mut options = true;
    let mut first = true;
    while let Some(argument) = args.next() {
        if first && argument.is_empty() {
            wizard_prompt = true;
            first = false;
            continue;
        }
        first = false;
        let text = argument.to_string_lossy();
        if options && text == "--" {
            options = false;
            continue;
        }
        if options && text.starts_with('-') && text.len() > 1 {
            for (offset, flag) in text[1..].char_indices() {
                match flag {
                    'S' => signal_quit = true,
                    'r' => {}
                    'V' => return Ok(Startup::Version),
                    'h' => return Ok(Startup::Help),
                    'd' => return Ok(Startup::Die),
                    's' => {
                        let value_offset = 1 + offset + flag.len_utf8();
                        let attached = &text[value_offset..];
                        let path = if !attached.is_empty() {
                            Some(OsString::from(attached))
                        } else if args.peek().is_some_and(|next| {
                            let next = next.to_string_lossy();
                            next != "--" && !next.starts_with('-')
                        }) {
                            args.next()
                        } else {
                            None
                        };
                        return Ok(Startup::Scores(path));
                    }
                    other => return Err(other),
                }
            }
            continue;
        }
        if restore.is_none() {
            restore = Some(argument);
        }
    }
    Ok(Startup::Play {
        restore,
        signal_quit,
        wizard_prompt,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_c_number(value: &str) -> Option<u32> {
    let (negative, value) = value
        .strip_prefix('-')
        .map_or((false, value), |rest| (true, rest));
    let (radix, digits) = if let Some(rest) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        (16, rest)
    } else if value.len() > 1 && value.starts_with('0') {
        (8, &value[1..])
    } else {
        (10, value)
    };
    let parsed = u32::from_str_radix(digits, radix).ok()?;
    Some(if negative {
        parsed.wrapping_neg()
    } else {
        parsed
    })
}

fn parse_c_integer(value: &str) -> i32 {
    let value = value.trim_start();
    let (negative, digits) = if let Some(rest) = value.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = value.strip_prefix('+') {
        (false, rest)
    } else {
        (false, value)
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    let magnitude = digits.parse::<i64>().unwrap_or(i64::MAX);
    let value = if negative { -magnitude } else { magnitude };
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(not(target_arch = "wasm32"))]
fn startup_wizard_seed() -> Option<u64> {
    std::env::var("SEED")
        .ok()
        .and_then(|value| parse_c_number(&value))
        .map(u64::from)
}

#[cfg(target_arch = "wasm32")]
fn startup_wizard_seed() -> Option<u64> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn selected_seed(fallback: u64, options: &mrzavec::game::Options) -> u64 {
    if options.name.starts_with("rogo-")
        && let Ok(value) = std::env::var("ROGOSEED")
        && let Some(seed) = parse_c_number(&value)
    {
        return u64::from(seed);
    }
    fallback
}

#[cfg(not(target_arch = "wasm32"))]
fn usage(program: &str, options: &mrzavec::game::Options) -> String {
    format!(
        "Upotrěba: {program} [-SrdVh] [-s [fajl_rezultatov]] [fajl_shrånjeńja]\n\n\
         \t-S\t\tpri signalu izhod bez shrånjeńja\n\
         \t-r\t\tignoruje sę (kompatibilnosť)\n\
         \t-s [fajl]\tpokazati spisȯk rezultatov\n\
         \t-d\t\tubiti igrača i råzsčitati rezultat\n\
         \t-h\t\tpokazati tutų pomoć\n\
         \t-V\t\tpokazati verzijų\n\
         \t[fajl]\tobnoviti igrų (standardno: {})\n\n\
         Standardny fajl rezultatov: {}\n\
         rogue verzija: 5.4.5 {ROGUE_RELEASE} (chongo was here)",
        options.save_file, options.score_file
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let options = mrzavec::game::Options::default();
    let program = std::env::args().next().unwrap_or_else(|| "mrzavec".into());
    let startup = match parse_startup(std::env::args_os().skip(1)) {
        Ok(startup) => startup,
        Err(flag) => {
            eprintln!(
                "{program}: BLŲD: {} -- {flag}",
                speak("⟨a:nepraviľny:opcija:nom⟩ ⟨n:opcija:nom⟩")
            );
            eprintln!("{}", usage(&program, &options));
            std::process::exit(3);
        }
    };
    let seed = mrzavec::platform::random_seed();
    let seed = selected_seed(seed, &options);
    let (restore, signal_quit, wizard_prompt) = match startup {
        Startup::Version => {
            println!("5.4.5 {ROGUE_RELEASE}");
            std::process::exit(2);
        }
        Startup::Help => {
            eprintln!("{}", usage(&program, &options));
            std::process::exit(2);
        }
        Startup::Scores(path) => {
            if path
                .as_ref()
                .is_some_and(|path| path.to_string_lossy().len() > 80)
            {
                eprintln!(
                    "{}",
                    speak(
                        "BLŲD: pųť ⟨n:fajl:gen⟩ ⟨n:rezultat:gen:pl⟩ ⟨v3:imati⟩ vyše 80 ⟨n:znak:gen:pl⟩"
                    )
                );
                std::process::exit(4);
            }
            let path = path.map_or_else(|| PathBuf::from(&options.score_file), PathBuf::from);
            let scores = match score::read(&path) {
                Ok(scores) => scores,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(error) => {
                    eprintln!(
                        "{} {}: {error}",
                        speak("Ne možno čitati spisȯk ⟨n:rezultat:gen:pl⟩"),
                        path.display()
                    );
                    std::process::exit(10);
                }
            };
            print!("{}", score::format(&scores));
            return;
        }
        Startup::Die => {
            let mut game = Game::new(seed);
            game.depth = 1;
            game.player.gold = (game.rng.rnd(60) + 2) as i32;
            game.death_cause = Some(mrzavec::lang::phrase(
                &mrzavec::lang::MONSTER_LEX[1],
                interslavic::Case::Gen,
                interslavic::Number::Singular,
            ));
            game.end = mrzavec::game::EndState::Dead;
            let table = match score::record_locked(
                &game,
                std::path::Path::new(&game.options.score_file),
                std::path::Path::new(&game.options.lock_file),
            ) {
                Ok(scores) => score::format(&scores),
                Err(error) => format!(
                    "{}: {error}",
                    speak("Ne možno čitati ili obnoviti spisȯk ⟨n:rezultat:gen:pl⟩")
                ),
            };
            if game.options.tombstone {
                println!("{}\n\n{table}", tombstone_text(&game));
            } else {
                println!(
                    "Smŕť od {}, s {}\n\n{table}",
                    death_cause_gen(&game),
                    gold_with(score::amount(&game) as u64)
                );
            }
            return;
        }
        Startup::Play {
            restore,
            signal_quit,
            wizard_prompt,
        } => (restore, signal_quit, wizard_prompt),
    };
    let mut game = match restore {
        Some(path) => match save::restore(std::path::Path::new(&path)) {
            Ok(game) => game,
            Err(error) => {
                eprintln!(
                    "{}",
                    speak(&format!(
                        "Ne možno obnoviti {}: {error}",
                        std::path::Path::new(&path).display()
                    ))
                );
                std::process::exit(5);
            }
        },
        None => Game::new(seed),
    };
    if wizard_prompt {
        game.remember_message(password_prompt(Pending::StartupPassword));
    }
    let termination_pending = Arc::new(AtomicBool::new(false));
    let signal_flag = Arc::clone(&termination_pending);
    if let Err(error) = ctrlc::set_handler(move || signal_flag.store(true, Ordering::SeqCst)) {
        eprintln!(
            "{}: {error}",
            speak("Ne možno instalovati ⟨n:obsluga:acc⟩ ⟨n:signal:gen⟩")
        );
    }
    let mut app = game_app(game, wizard_prompt);
    app.insert_resource(TerminationSignal {
        pending: termination_pending,
        signal_quit,
    })
    .add_systems(
        Update,
        (
            handle_termination_signal,
            action_input,
            map_gesture_input,
            pointer_input,
            keyboard,
            advance_deferred_input,
            advance_automation,
            sync_performance_winit_settings,
            finalize_end,
            prepare_messages,
            follow_player_while_zoomed,
            update_screen_layout,
            layout_terminal,
            sync_action_sheet,
            render,
        )
            .chain(),
    )
    .run();
}

#[cfg(target_arch = "wasm32")]
fn main() {
    let seed = mrzavec::platform::random_seed();
    let options = mrzavec::game::Options::default();
    let default_slot = options.save_file.clone();
    let mut game = match restore_browser_game(&default_slot) {
        Ok(Some(game)) => game,
        Ok(None) => Game::new(seed),
        Err(error) => {
            let mut game = Game::new(seed);
            game.message(format!(
                "ne možno obnoviti shrånjeńje iz ⟨n:prěględka:gen⟩: {error}"
            ));
            game
        }
    };
    if game.options.name.is_empty() {
        game.options.name = "igrač".into();
    }
    game_app(game, false)
        .add_systems(
            Update,
            (
                action_input,
                map_gesture_input,
                pointer_input,
                keyboard,
                advance_deferred_input,
                advance_automation,
                sync_performance_winit_settings,
                finalize_end,
                prepare_messages,
                follow_player_while_zoomed,
                update_screen_layout,
                layout_terminal,
                sync_action_sheet,
                render,
            )
                .chain(),
        )
        .run();
}

#[cfg(target_arch = "wasm32")]
fn restore_browser_game(
    default_slot: &str,
) -> Result<Option<Game>, mrzavec::platform::StorageError> {
    let storage = mrzavec::platform::LocalStorage::open()?;
    save::restore_browser_game(default_slot, &storage)
}

fn performance_update_modes(automation_active: bool) -> (UpdateMode, UpdateMode) {
    let wait = if automation_active {
        AUTOMATION_INTERVAL
    } else {
        MOVEMENT_REPEAT_INTERVAL
    };
    (
        UpdateMode::reactive(wait),
        UpdateMode::reactive_low_power(wait),
    )
}

fn performance_winit_settings() -> WinitSettings {
    let (focused_mode, unfocused_mode) = performance_update_modes(false);
    WinitSettings {
        focused_mode,
        unfocused_mode,
    }
}

fn sync_performance_winit_settings(
    state: Res<State>,
    gesture: Res<MapGesture>,
    mut settings: ResMut<WinitSettings>,
) {
    // A running gesture wants the same high-frequency wakeup automation uses,
    // and gives it back the moment the fingers lift.
    let (focused_mode, unfocused_mode) =
        performance_update_modes(state.game.is_traveling() || gesture.active);
    if settings.focused_mode != focused_mode || settings.unfocused_mode != unfocused_mode {
        *settings = WinitSettings {
            focused_mode,
            unfocused_mode,
        };
    }
}

fn game_app(game: Game, wizard_prompt: bool) -> App {
    let message_serial_seen = game.message_serial;
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(performance_winit_settings())
        .insert_resource(MovementRepeat::default())
        .insert_resource(AutomationCadence::default())
        .insert_resource(InjectedInput::default())
        .insert_resource(DeferredTargetInput::default())
        .insert_resource(MapClickHistory::default())
        .insert_resource(ActionUi::default())
        .insert_resource(ActionPress::default())
        .insert_resource(ScreenLayout::default())
        .insert_resource(MapView::default())
        .insert_resource(MapGesture::default())
        .insert_resource(MessageLog::default())
        .insert_resource(TerminalBuffer::default())
        .insert_resource(State {
            game,
            modal: wizard_prompt
                .then(|| Modal::inline_prompt(password_prompt(Pending::StartupPassword))),
            preserve_message_case: false,
            slow_discovery_lines: Vec::new(),
            message_serial_seen,
            visible_message: None,
            pending: wizard_prompt.then_some(Pending::StartupPassword),
            score_recorded: false,
            input_buffer: String::new(),
            count_prefix: String::new(),
            counted_command: None,
        })
        .add_plugins(DefaultPlugins.set(game_window_plugin()))
        .add_systems(Startup, setup);
    app
}

fn game_window_plugin() -> WindowPlugin {
    let plugin = WindowPlugin {
        primary_window: Some(game_window()),
        ..default()
    };
    #[cfg(target_arch = "wasm32")]
    let plugin = WindowPlugin {
        exit_condition: bevy::window::ExitCondition::DontExit,
        close_when_requested: false,
        ..plugin
    };
    plugin
}

fn game_window() -> Window {
    let window = Window {
        title: "Rogue 5.4.5 — Mŕzavec".into(),
        resolution: WindowResolution::new(984, 744),
        resize_constraints: WindowResizeConstraints {
            min_width: 400.0,
            min_height: 480.0,
            ..default()
        },
        resizable: true,
        prevent_default_event_handling: true,
        ..default()
    };
    #[cfg(target_arch = "wasm32")]
    let window = Window {
        canvas: Some("#mrzavec".into()),
        fit_canvas_to_parent: true,
        resize_constraints: WindowResizeConstraints {
            min_width: 1.0,
            min_height: 1.0,
            ..default()
        },
        ..window
    };
    window
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_termination_signal(game: &mut Game, signal_quit: bool) -> std::io::Result<()> {
    if signal_quit {
        game.death_cause = Some("signal".into());
        game.end = mrzavec::game::EndState::Dead;
        Ok(())
    } else {
        save::save(game, std::path::Path::new(&game.options.save_file))
    }
}

const APPLICATION_EXIT_ENABLED: bool = !cfg!(target_arch = "wasm32");

fn request_application_exit_with_policy(
    app_exit: &mut MessageWriter<AppExit>,
    exit_enabled: bool,
) -> bool {
    if !exit_enabled {
        return false;
    }
    app_exit.write(AppExit::Success);
    true
}

fn request_application_exit(app_exit: &mut MessageWriter<AppExit>) -> bool {
    request_application_exit_with_policy(app_exit, APPLICATION_EXIT_ENABLED)
}

#[cfg(not(target_arch = "wasm32"))]
fn handle_termination_signal(
    mut state: ResMut<State>,
    signal: Res<TerminationSignal>,
    mut app_exit: MessageWriter<AppExit>,
) {
    if !signal.pending.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Err(error) = apply_termination_signal(&mut state.game, signal.signal_quit) {
        eprintln!("Avtomatično shrånjeńje ne udalo sę: {error}");
    }
    request_application_exit(&mut app_exit);
}

#[cfg(not(target_arch = "wasm32"))]
fn record_game_score(game: &Game) -> Result<Vec<score::ScoreEntry>, String> {
    score::record_locked(
        game,
        std::path::Path::new(&game.options.score_file),
        std::path::Path::new(&game.options.lock_file),
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
fn record_game_score(game: &Game) -> Result<Vec<score::ScoreEntry>, String> {
    let storage = mrzavec::platform::LocalStorage::open().map_err(|error| error.to_string())?;
    score::record_in_storage(game, &game.options.score_file, &storage)
        .map_err(|error| error.to_string())
}

fn fresh_restart_seed(previous_dungeon_number: u32) -> u64 {
    let seed = mrzavec::platform::random_seed();
    if seed as u32 == previous_dungeon_number {
        seed.wrapping_add(1)
    } else {
        seed
    }
}

fn restart_after_death(state: &mut State, seed: u64) {
    debug_assert_eq!(state.game.end, mrzavec::game::EndState::Dead);
    let options = state.game.options.clone();
    let mut game = Game::new(seed);
    game.options = options;
    let message_serial_seen = game.message_serial;
    *state = State {
        game,
        modal: None,
        preserve_message_case: false,
        slow_discovery_lines: Vec::new(),
        message_serial_seen,
        visible_message: None,
        pending: None,
        score_recorded: false,
        input_buffer: String::new(),
        count_prefix: String::new(),
        counted_command: None,
    };
}

fn finalize_end(mut state: ResMut<State>) {
    if state.score_recorded || state.game.end == mrzavec::game::EndState::Playing {
        return;
    }
    let table = match record_game_score(&state.game) {
        Ok(scores) => score::format(&scores),
        Err(error) => format!(
            "{}: {error}",
            speak("Ne možno čitati ili obnoviti spisȯk ⟨n:rezultat:gen:pl⟩")
        ),
    };
    if state.game.end == mrzavec::game::EndState::Dead && state.game.options.tombstone {
        state.modal = Some(Modal::full_screen(format!(
            "{}\n\n{}",
            tombstone_text(&state.game),
            table
        )));
        state.score_recorded = true;
        return;
    }
    state.modal = Some(Modal::full_screen(match state.game.end {
        mrzavec::game::EndState::Won => format!(
            "{}\n\n{}\nKonečny rezultat: {}\n\n{}",
            speak(
                "⟨n:čestitańje:nom:pl:U⟩, ⟨v2:viděti⟩ ⟨a:dnevny:světlo:acc⟩ ⟨n:světlo:acc⟩!\n\nUspěšno ⟨v2:izhoditi⟩ iz ⟨n:temnica:gen:pl:U⟩ ⟨n:pohibel:gen:U⟩."
            ),
            winner_sales_text(&state.game),
            score::amount(&state.game),
            table
        ),
        mrzavec::game::EndState::Dead => format!(
            "Smŕť od {}, s {}\n\n{}",
            death_cause_gen(&state.game),
            gold_with(score::amount(&state.game) as u64),
            table
        ),
        mrzavec::game::EndState::Quit => format!(
            "Izhod s {}\n\n{}",
            gold_with(state.game.player.gold as u64),
            table
        ),
        mrzavec::game::EndState::Playing => unreachable!(),
    }));
    state.score_recorded = true;
}

fn tombstone_text(game: &Game) -> String {
    fn center(value: &str) -> usize {
        28_usize.saturating_sub(value.chars().count().div_ceil(2))
    }
    fn overlay(line: &mut Vec<char>, column: usize, value: &str) {
        let value: Vec<char> = value.chars().collect();
        if line.len() < column + value.len() {
            line.resize(column + value.len(), ' ');
        }
        line[column..column + value.len()].copy_from_slice(&value);
    }
    let cause = death_cause_gen(game);
    // The epitaph imperative is inflected at runtime like everything else;
    // the stone traditionally carves it in capitals.
    let epitaph = speak("⟨vim:počivati⟩").to_uppercase();
    let mut lines: Vec<Vec<char>> = [
        "                       __________",
        "                      /          \\",
        "                     /            \\",
        "                    /      V       \\",
        "                   /      MIRU      \\",
        "                  /                  \\",
        "                  |                  |",
        "                  |                  |",
        "                  |     smŕť od      |",
        "                  |                  |",
        "                  |       1980       |",
        "                 *|     *  *  *      | *",
        r"         ________)/\_//(\/(/\)/\//\/|_)_______",
    ]
    .into_iter()
    .map(|line| line.chars().collect())
    .collect();
    overlay(&mut lines[2], 24, &epitaph);
    overlay(
        &mut lines[6],
        center(&game.options.name),
        &game.options.name,
    );
    let gold = format!("{} Au", score::amount(game));
    overlay(&mut lines[7], center(&gold), &gold);
    overlay(&mut lines[9], center(&cause), &cause);
    overlay(&mut lines[10], 26, &format!("{:4}", current_year()));
    lines
        .into_iter()
        .map(|line| line.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Death cause for display after "od". Causes are stored as complete
/// genitive strings (game.rs `die()`); only the internal "signal" key —
/// which score.rs compares literally — still needs a genitive rendering.
/// "N zlåtnikom/zlåtnikami" — instrumental counted phrase for "s {gold}"
/// (interslavic::quantified handles the n==1 singular the old fixed
/// ins:pl marker got wrong).
fn gold_with(amount: u64) -> String {
    format!(
        "{} {}",
        amount,
        interslavic::quantified(
            amount,
            mrzavec::lang::GOLD_COIN.lemma,
            interslavic::Case::Ins,
            mrzavec::lang::GOLD_COIN.gender,
            mrzavec::lang::GOLD_COIN.animacy,
        )
    )
}

fn death_cause_gen(game: &Game) -> String {
    match game.death_cause.as_deref() {
        Some("signal") => speak("⟨n:signal:gen⟩"),
        Some(cause) => cause.into(),
        None => speak("⟨n:bog:gen:U⟩"),
    }
}

fn current_year() -> i64 {
    let days = (mrzavec::platform::unix_time_seconds() / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    year + i64::from(month_prime >= 10)
}

fn winner_sales_text(game: &Game) -> String {
    let mut named = game.clone();
    named.knowledge.potions.fill(true);
    named.knowledge.scrolls.fill(true);
    named.knowledge.rings.fill(true);
    named.knowledge.sticks.fill(true);
    for item in &mut named.player.inventory {
        item.known = true;
    }
    let mut out = String::from("    Cěna  Prědmet\n");
    let mut previous_worth = 0;
    for item in game.player.inventory.iter().filter(|item| item.in_pack) {
        let named_item = named
            .player
            .inventory
            .iter()
            .find(|named_item| named_item.id == item.id)
            .unwrap();
        let letter = item.pack_letter.unwrap_or('?');
        previous_worth = score::item_worth_after(game, item, previous_worth);
        out.push_str(&format!(
            "{letter}) {:5}  {}\n",
            previous_worth,
            named.inventory_name(named_item, false),
        ));
    }
    out.push_str(&format!(
        "   {:5}  {}",
        game.player.gold,
        speak("⟨n:zlåtnik:nom:pl:U⟩")
    ));
    out
}

fn setup(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    // Bevy's built-in default font covers only ASCII; the Interslavic
    // orthography (ě ų ȯ č ...) needs full Latin-Extended coverage.
    fonts
        .insert(
            &Handle::default(),
            Font::from_bytes(include_bytes!("../assets/DejaVuSansMono.ttf").to_vec()),
        )
        .expect("install full-coverage default font");
    commands.spawn(Camera2d);
    commands
        .spawn((
            GameRoot,
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                TerminalViewport,
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    min_height: px(0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|viewport| {
                viewport
                    .spawn((
                        TerminalGrid,
                        Node {
                            display: Display::Grid,
                            position_type: PositionType::Absolute,
                            width: px(CELL_W * DISPLAY_WIDTH as f32),
                            height: px(CELL_H * DISPLAY_HEIGHT as f32),
                            grid_template_columns: RepeatedGridTrack::px(
                                DISPLAY_WIDTH as u16,
                                CELL_W,
                            ),
                            grid_template_rows: RepeatedGridTrack::px(
                                DISPLAY_HEIGHT as u16,
                                CELL_H,
                            ),
                            ..default()
                        },
                        BackgroundColor(Color::BLACK),
                    ))
                    .with_children(|grid| {
                        for i in 0..DISPLAY_WIDTH * DISPLAY_HEIGHT {
                            spawn_grid_cell(grid, i, false);
                        }
                    });
            });
        });
    // The map is a separate grid layered over the chrome so zoom can scale it
    // alone. `MapViewport` is the clip window: a zoomed map overflows its pane
    // and must not spill across the sidebar or the status row.
    commands
        .spawn((
            MapViewport,
            GlobalZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::BLACK),
        ))
        .with_children(|viewport| {
            viewport
                .spawn((
                    MapGrid,
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::Grid,
                        width: px(CELL_W * DISPLAY_WIDTH as f32),
                        height: px(CELL_H * DUNGEON_ROWS as f32),
                        grid_template_columns: RepeatedGridTrack::px(DISPLAY_WIDTH as u16, CELL_W),
                        grid_template_rows: RepeatedGridTrack::px(DUNGEON_ROWS as u16, CELL_H),
                        ..default()
                    },
                ))
                .with_children(|grid| {
                    for i in 0..DISPLAY_WIDTH * DUNGEON_ROWS {
                        spawn_grid_cell(grid, i, true);
                    }
                });
        });
}

fn spawn_grid_cell(grid: &mut ChildSpawnerCommands, index: usize, map: bool) {
    let mut cell = grid.spawn((
        Cell(index),
        Node {
            min_width: px(0),
            min_height: px(0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
    ));
    if map {
        cell.insert(MapCell);
    }
    cell.with_child((
        Glyph,
        MapMarker(map),
        Text::new(" "),
        TextFont {
            font_size: FontSize::Px(FONT_SIZE),
            ..default()
        },
        LineHeight::Px(CELL_H),
        TextColor(GLYPH_COLOR),
        TextLayout::justify(Justify::Center),
    ));
}

fn help_entry(command: char) -> Option<&'static HelpEntry> {
    HELP_ENTRIES
        .iter()
        .find(|entry| entry.command == command && entry.print)
}

fn command_action_label(command: char) -> String {
    help_entry(command)
        .map(|entry| {
            let label = entry
                .action_label
                .map(speak)
                .unwrap_or_else(|| speak(entry.description));
            format!("{} {label}", control_label(command))
        })
        .unwrap_or_else(|| modal_command_label(command))
}

fn command_palette_label(entry: &HelpEntry) -> String {
    help_entry_text(entry.command, entry.description)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pack_has_selection(game: &Game, pending: Pending) -> bool {
    game.player
        .inventory
        .iter()
        .any(|item| item.in_pack && item_matches_selection(game, pending, item.kind))
}

fn ranked_action_command(command: char) -> Option<RankedActionCommand> {
    HELP_ENTRIES
        .iter()
        .enumerate()
        .find(|(_, entry)| entry.command == command && entry.print)
        .and_then(|(declaration_order, entry)| {
            Some(RankedActionCommand {
                command,
                importance: entry.action_importance?,
                priority: entry.action_priority?,
                declaration_order,
            })
        })
}

fn rank_action_commands(commands: impl IntoIterator<Item = char>) -> Vec<RankedActionCommand> {
    let mut ranked: Vec<_> = commands
        .into_iter()
        .filter_map(ranked_action_command)
        .collect();
    ranked.sort_by_key(|command| {
        (
            std::cmp::Reverse(command.importance),
            std::cmp::Reverse(command.priority),
            command.declaration_order,
        )
    });
    ranked.dedup_by_key(|command| command.command);
    ranked
}

fn contextual_commands(state: &State) -> Vec<char> {
    if state.pending.is_some()
        || state.modal.is_some()
        || state.game.end != mrzavec::game::EndState::Playing
    {
        return Vec::new();
    }

    let mut contextual = Vec::new();
    if state
        .game
        .floor_items
        .iter()
        .any(|item| item.pos == Some(state.game.player.pos))
    {
        contextual.push(',');
    }
    if state.game.player.pos == state.game.dungeon.stairs {
        if state.game.has_amulet {
            contextual.push('<');
        }
        contextual.push('>');
    }
    for (command, pending) in [
        ('q', Pending::Quaff),
        ('r', Pending::Read),
        ('e', Pending::Eat),
        ('z', Pending::ZapSelect),
        ('w', Pending::Wield),
        ('W', Pending::Wear),
        ('P', Pending::PutRing),
    ] {
        if pack_has_selection(&state.game, pending) {
            contextual.push(command);
        }
    }
    if state.game.player.armor.is_some() {
        contextual.push('T');
    }
    if state.game.player.rings.iter().any(Option::is_some) {
        contextual.push('R');
    }
    rank_action_commands(contextual)
        .into_iter()
        .map(|command| command.command)
        .collect()
}

fn player_has_inventory(state: &State) -> bool {
    state.game.player.inventory.iter().any(|item| item.in_pack)
}

fn action_tone(command: char) -> ActionTone {
    if ranked_action_command(command)
        .is_some_and(|command| command.importance == ActionImportance::Urgent)
    {
        ActionTone::Urgent
    } else {
        ActionTone::Normal
    }
}

fn commands_heading() -> String {
    speak("⟨n:komanda:nom:pl:U⟩")
}

fn action_spec(
    action: TouchAction,
    label: impl Into<String>,
    layout: ActionButtonLayout,
    tone: ActionTone,
    priority: u8,
) -> ActionSpec {
    ActionSpec {
        action,
        label: label.into(),
        layout,
        tone,
        priority,
    }
}

fn command_action_spec(command: char) -> ActionSpec {
    action_spec(
        TouchAction::Command(command),
        command_action_label(command),
        ActionButtonLayout::Content,
        action_tone(command),
        ranked_action_command(command).map_or(0, |ranked| ranked.priority),
    )
}

fn navigation_spec(action: TouchAction, label: impl Into<String>, enabled: bool) -> ActionSpec {
    action_spec(
        if enabled {
            action
        } else {
            TouchAction::Disabled
        },
        label,
        ActionButtonLayout::Navigation,
        if enabled {
            ActionTone::Normal
        } else {
            ActionTone::Disabled
        },
        0,
    )
}

fn player_actions(state: &State) -> Vec<ActionSpec> {
    let mut commands = contextual_commands(state);
    if pack_has_selection(&state.game, Pending::Drop) {
        commands.push('d');
    }
    if pack_has_selection(&state.game, Pending::CallSelect) {
        commands.push('c');
    }
    if player_has_inventory(state) {
        commands.push('i');
    }
    commands.extend(['x', 's', '.', ')', ']', '=', '@']);
    rank_action_commands(commands)
        .into_iter()
        .map(|ranked| command_action_spec(ranked.command))
        .collect()
}

fn adjacent(origin: Pos, target: Pos) -> bool {
    let dx = target.x.abs_diff(origin.x);
    let dy = target.y.abs_diff(origin.y);
    (dx != 0 || dy != 0) && dx <= 1 && dy <= 1
}

fn direction_text(origin: Pos, target: Pos) -> Option<(char, String)> {
    let dx = (target.x as isize - origin.x as isize).signum();
    let dy = (target.y as isize - origin.y as isize).signum();
    let command = match (dx, dy) {
        (-1, -1) => 'y',
        (0, -1) => 'k',
        (1, -1) => 'u',
        (-1, 0) => 'h',
        (1, 0) => 'l',
        (-1, 1) => 'b',
        (0, 1) => 'j',
        (1, 1) => 'n',
        _ => return None,
    };
    let label = help_entry(command)
        .map(|entry| speak(entry.description))
        .unwrap_or_else(|| control_label(command));
    Some((command, label))
}

fn directional_action_label(command: char, origin: Pos, target: Pos) -> String {
    let Some((_, direction)) = direction_text(origin, target) else {
        return command_action_label(command);
    };
    help_entry(command)
        .map(|entry| {
            let base = entry
                .action_label
                .map(speak)
                .unwrap_or_else(|| speak(entry.description));
            format!(
                "{} {}",
                control_label(command),
                base.replace("<dir>", direction.trim())
            )
        })
        .unwrap_or_else(|| format!("{} {direction}", control_label(command)))
}

fn tile_actions(state: &State, target: Pos, displayed_glyph: char) -> Vec<ActionSpec> {
    let view = state.game.pointer_tile_view(target);
    if !view.in_bounds {
        return Vec::new();
    }
    let origin = state.game.player.pos;
    let is_adjacent = adjacent(origin, target);
    let mut specs = Vec::new();
    if is_adjacent && view.visible_monster {
        for command in ['f', 'F'] {
            specs.push(action_spec(
                TouchAction::Directional { command, target },
                directional_action_label(command, origin, target),
                ActionButtonLayout::Content,
                ActionTone::Urgent,
                ranked_action_command(command).map_or(0, |ranked| ranked.priority),
            ));
        }
    }
    if !view.visible_monster && state.game.can_travel_to(target) {
        specs.push(action_spec(
            TouchAction::TravelTo(target),
            speak(TRAVEL_ACTION_LABEL),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            95,
        ));
    } else if !view.known {
        specs.push(action_spec(
            TouchAction::ExploreToward(target),
            speak(EXPLORE_TOWARD_ACTION_LABEL),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            95,
        ));
    }
    if is_adjacent && view.known_passable && !view.visible_monster {
        specs.push(action_spec(
            TouchAction::Directional {
                command: 'm',
                target,
            },
            directional_action_label('m', origin, target),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            ranked_action_command('m').map_or(0, |ranked| ranked.priority),
        ));
    }
    if pack_has_selection(&state.game, Pending::ThrowSelect) {
        specs.push(action_spec(
            TouchAction::Directional {
                command: 't',
                target,
            },
            directional_action_label('t', origin, target),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            ranked_action_command('t').map_or(0, |ranked| ranked.priority),
        ));
    }
    if pack_has_selection(&state.game, Pending::ZapSelect) {
        specs.push(action_spec(
            TouchAction::Directional {
                command: 'z',
                target,
            },
            directional_action_label('z', origin, target),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            ranked_action_command('z').map_or(0, |ranked| ranked.priority),
        ));
    }
    if is_adjacent {
        specs.push(action_spec(
            TouchAction::Directional {
                command: '^',
                target,
            },
            directional_action_label('^', origin, target),
            ActionButtonLayout::Content,
            ActionTone::Normal,
            ranked_action_command('^').map_or(0, |ranked| ranked.priority),
        ));
    }
    specs.push(action_spec(
        TouchAction::IdentifyDisplayedGlyph {
            target,
            glyph: displayed_glyph,
        },
        command_action_label('/'),
        ActionButtonLayout::Content,
        ActionTone::Normal,
        ranked_action_command('/').map_or(0, |ranked| ranked.priority),
    ));
    specs.sort_by_key(|spec| std::cmp::Reverse(spec.priority));
    specs
}

fn modal_action_commands(state: &State) -> Vec<char> {
    if state.game.end != mrzavec::game::EndState::Playing {
        let mut commands = Vec::with_capacity(2);
        if state.game.end == mrzavec::game::EndState::Dead
            && state.score_recorded
            && state.modal.is_some()
        {
            commands.push(' ');
        }
        commands.push('\u{1b}');
        return commands;
    }
    let mut commands = match state.pending {
        Some(Pending::SaveConfirm | Pending::SaveOverwrite | Pending::QuitConfirm) => {
            vec!['y', 'n']
        }
        Some(Pending::PutRingHand(_) | Pending::RemoveRingHand) => vec!['l', 'r'],
        Some(Pending::Discoveries) => vec!['!', '?', '=', '/', '*'],
        Some(pending) if direction_pending(pending) => direction_menu_entries()
            .map(|(command, _)| command)
            .collect(),
        _ => Vec::new(),
    };
    let advances = state.modal.as_ref().is_some_and(modal_has_next_page)
        || matches!(
            state.pending,
            Some(
                Pending::MagicDetection
                    | Pending::FoodDetection
                    | Pending::DiscoveryMore
                    | Pending::SlowDiscoveryPrompt
                    | Pending::SlowDiscovery(_)
                    | Pending::SlowInventory(_)
                    | Pending::More
            )
        );
    if advances {
        commands.push(' ');
    }
    if state.pending.is_some() || state.modal.is_some() {
        commands.push('\u{1b}');
    }
    commands
}

fn modal_command_label(command: char) -> String {
    match command {
        ' ' => "Dalje".into(),
        '\u{1b}' => "^[ Escape".into(),
        'y' => "y Da".into(),
        'n' => "n Ne".into(),
        'l' => format!("l {}", speak("⟨a:lěvy:rųka:nom⟩")),
        'r' => format!("r {}", speak("⟨a:pravy:rųka:nom⟩")),
        command if matches!(command, 'h' | 'j' | 'k' | 'l' | 'y' | 'u' | 'b' | 'n') => {
            help_entry(command)
                .map(command_palette_label)
                .unwrap_or_else(|| control_label(command))
        }
        command => control_label(command),
    }
}

fn modal_action_specs(state: &State) -> Vec<ActionSpec> {
    modal_action_commands(state)
        .into_iter()
        .map(|command| {
            action_spec(
                TouchAction::Command(command),
                modal_command_label(command),
                ActionButtonLayout::Content,
                ActionTone::Normal,
                0,
            )
        })
        .collect()
}

fn prompt_choice_pending(state: &State) -> Option<Pending> {
    state.pending.filter(|pending| {
        *pending == Pending::PickyInventory
            || matches!(pending, Pending::Options(_))
            || is_item_selection(*pending)
    })
}

fn item_choice_specs(state: &State, pending: Pending) -> Vec<ActionSpec> {
    state
        .game
        .player
        .inventory
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.in_pack
                && (pending == Pending::PickyInventory
                    || item_matches_selection(&state.game, pending, item.kind))
        })
        .map(|(index, item)| {
            let letter = item.pack_letter.unwrap_or((b'a' + index as u8) as char);
            action_spec(
                TouchAction::Command(letter),
                format!("{letter}) {}", state.game.inventory_name(item, false)),
                ActionButtonLayout::Content,
                ActionTone::Normal,
                0,
            )
        })
        .collect()
}

fn prompt_choice_specs(state: &State) -> Option<(String, Vec<ActionSpec>)> {
    let pending = prompt_choice_pending(state)?;
    match pending {
        Pending::PickyInventory => {
            Some((speak("⟨n:torba:nom:U⟩"), item_choice_specs(state, pending)))
        }
        Pending::Options(_) => {
            let modal = state.modal.as_ref()?;
            Some((
                speak("⟨n:opcija:nom:pl:U⟩"),
                modal
                    .text
                    .lines()
                    .take(OPTION_COUNT)
                    .enumerate()
                    .map(|(index, label)| {
                        action_spec(
                            TouchAction::OptionRow(index),
                            label,
                            ActionButtonLayout::Content,
                            ActionTone::Normal,
                            0,
                        )
                    })
                    .collect(),
            ))
        }
        pending if is_item_selection(pending) => Some((
            speak("⟨n:prědmet:nom:pl:U⟩"),
            item_choice_specs(state, pending),
        )),
        _ => None,
    }
}

fn context_actions(state: &State, context: ActionContext) -> Vec<ActionSpec> {
    match context {
        ActionContext::Player => player_actions(state),
        ActionContext::Tile {
            target,
            displayed_glyph,
        } => tile_actions(state, target, displayed_glyph),
    }
}

fn action_menu_specs(state: &State, mode: ActionMenuMode) -> Vec<ActionSpec> {
    match mode {
        ActionMenuMode::Closed => Vec::new(),
        ActionMenuMode::Context { context, .. } => context_actions(state, context),
        ActionMenuMode::CommandCategories { .. } => CommandCategory::ALL
            .into_iter()
            .map(|category| {
                action_spec(
                    TouchAction::OpenCategory(category),
                    speak(category.label()),
                    ActionButtonLayout::Content,
                    ActionTone::Normal,
                    0,
                )
            })
            .collect(),
        ActionMenuMode::CommandCategory { category, .. } => HELP_ENTRIES
            .iter()
            .filter(|entry| entry.print && entry.command != '\0' && entry.category == category)
            .map(|entry| {
                action_spec(
                    TouchAction::Command(entry.command),
                    command_palette_label(entry),
                    ActionButtonLayout::Content,
                    ActionTone::Normal,
                    entry.action_priority.unwrap_or(0),
                )
            })
            .collect(),
    }
}

fn mode_page_count(state: &State, mode: ActionMenuMode, capacity: usize) -> usize {
    action_menu_specs(state, mode)
        .len()
        .div_ceil(capacity.max(1))
        .max(1)
}

fn mode_page(mode: ActionMenuMode) -> usize {
    match mode {
        ActionMenuMode::Context { page, .. }
        | ActionMenuMode::CommandCategories { page, .. }
        | ActionMenuMode::CommandCategory { page, .. } => page,
        ActionMenuMode::Closed => 0,
    }
}

fn action_heading(mode: ActionMenuMode, page: usize, page_count: usize) -> String {
    let pages = format!(" · {}/{}", page + 1, page_count);
    match mode {
        ActionMenuMode::Closed => String::new(),
        ActionMenuMode::Context { context, .. } => match context {
            ActionContext::Player => format!("{}{}", speak(ACTIONS_LABEL), pages),
            ActionContext::Tile { target, .. } => {
                format!(
                    "{} · {},{}{}",
                    speak(ACTIONS_LABEL),
                    target.x,
                    target.y,
                    pages
                )
            }
        },
        ActionMenuMode::CommandCategories { .. } => {
            format!("{}{}", commands_heading(), pages)
        }
        ActionMenuMode::CommandCategory { category, .. } => {
            format!(
                "{} / {}{}",
                commands_heading(),
                speak(category.label()),
                pages
            )
        }
    }
}

fn action_navigation_specs(
    state: &State,
    mode: ActionMenuMode,
    capacity: usize,
) -> Vec<ActionSpec> {
    let page = mode_page(mode);
    let page_count = mode_page_count(state, mode, capacity);
    let lead = if matches!(mode, ActionMenuMode::Context { .. }) {
        navigation_spec(TouchAction::OpenAllCommands, speak(COMMANDS_LABEL), true)
    } else {
        navigation_spec(TouchAction::Back, "←", true)
    };
    vec![
        lead,
        navigation_spec(TouchAction::PreviousPage, "←", page > 0),
        navigation_spec(TouchAction::NextPage, "Dalje →", page + 1 < page_count),
        navigation_spec(TouchAction::Close, "^[ Escape", true),
    ]
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by the layout tests"))]
fn calculate_terminal_layout(window_size: Vec2) -> TerminalLayout {
    calculate_terminal_layout_for(window_size, LayoutGeometry::stacked(), &MapView::default())
}

fn calculate_terminal_layout_for(
    window_size: Vec2,
    geometry: LayoutGeometry,
    view: &MapView,
) -> TerminalLayout {
    let logical_size = geometry.logical_size();
    let scale = geometry_scale(window_size, geometry);
    let rendered_size = logical_size * scale;
    let mut layout = TerminalLayout {
        origin: Vec2::new(
            (window_size.x - rendered_size.x) / 2.0,
            (window_size.y - rendered_size.y) / 2.0,
        ),
        scale,
        zoom: 1.0,
        pan: Vec2::ZERO,
        logical_size,
        rendered_size,
        geometry,
    };
    layout.zoom = view.zoom.clamp(1.0, layout.max_zoom());
    layout.pan = layout.clamp_pan(view.pan);
    layout
}

fn action_sheet_columns(width: f32) -> usize {
    if width >= ACTION_MIN_COLUMN_WIDTH * 2.0 + ACTION_GAP * 3.0 {
        2
    } else {
        1
    }
}

fn action_sheet_capacity(window_height: f32, width: f32) -> (usize, usize) {
    let columns = action_sheet_columns(width);
    let maximum_height = (window_height * ACTION_MAX_HEIGHT_FRACTION).max(
        ACTION_HEADER_HEIGHT + ACTION_BUTTON_HEIGHT + ACTION_NAVIGATION_HEIGHT + ACTION_GAP * 4.0,
    );
    let fixed = ACTION_HEADER_HEIGHT + ACTION_NAVIGATION_HEIGHT + ACTION_GAP * 4.0;
    let rows =
        (((maximum_height - fixed) / (ACTION_BUTTON_HEIGHT + ACTION_GAP)).floor() as usize).max(1);
    (columns, rows * columns)
}

fn action_button_width(width: f32, columns: usize) -> f32 {
    let panel_inset = ACTION_GAP * 2.0 + ACTION_PANEL_BORDER_WIDTH * 2.0;
    let column_gaps = ACTION_GAP * columns.saturating_sub(1) as f32;
    ((width - panel_inset - column_gaps) / columns as f32).max(1.0)
}

fn tile_sheet_top(
    window_height: f32,
    terminal: TerminalLayout,
    sheet_height: f32,
    selected_cell: PointerCell,
) -> f32 {
    let cell_bottom = terminal.cell_rect(selected_cell).max.y;
    let bottom_top = window_height - sheet_height;
    if cell_bottom <= bottom_top {
        bottom_top
    } else {
        0.0
    }
}

fn prompt_page_count(state: &State, capacity: usize) -> usize {
    prompt_choice_specs(state).map_or(1, |(_, choices)| {
        choices.len().div_ceil(capacity.max(1)).max(1)
    })
}

fn prompt_choice_overlay_layout(
    state: &State,
    prompt_page: usize,
    window_size: Vec2,
    terminal: TerminalLayout,
) -> Option<ActionSheetLayout> {
    let (heading, choices) = prompt_choice_specs(state)?;
    if choices.is_empty() {
        return None;
    }
    let (columns, capacity) = action_sheet_capacity(window_size.y, terminal.sheet_pane().size().x);
    let page_count = choices.len().div_ceil(capacity).max(1);
    let page = prompt_page.min(page_count - 1);
    let content: Vec<_> = choices
        .into_iter()
        .skip(page * capacity)
        .take(capacity)
        .collect();
    let navigation = vec![
        navigation_spec(TouchAction::PreviousPromptPage, "←", page > 0),
        navigation_spec(
            TouchAction::NextPromptPage,
            "Dalje →",
            page + 1 < page_count,
        ),
        action_spec(
            TouchAction::Command('\u{1b}'),
            "^[ Escape",
            ActionButtonLayout::Navigation,
            ActionTone::Normal,
            0,
        ),
    ];
    let rows = content.len().max(1).div_ceil(columns);
    let height = ACTION_HEADER_HEIGHT
        + ACTION_NAVIGATION_HEIGHT
        + rows as f32 * ACTION_BUTTON_HEIGHT
        + ACTION_GAP * (rows + 4) as f32;
    let pane = terminal.sheet_pane();
    let width = pane.size().x;
    Some(ActionSheetLayout {
        heading: format!("{heading} · {}/{}", page + 1, page_count),
        left: pane.min.x,
        top: pane.max.y - height,
        width,
        height,
        columns,
        button_width: action_button_width(width, columns),
        content,
        navigation,
        selected_cell: None,
    })
}

fn action_sheet_layout(
    state: &State,
    mode: ActionMenuMode,
    prompt_page: usize,
    window_size: Vec2,
    terminal: TerminalLayout,
) -> Option<ActionSheetLayout> {
    if let Some(sheet) = prompt_choice_overlay_layout(state, prompt_page, window_size, terminal) {
        return Some(sheet);
    }
    if state.pending.is_some()
        || state.modal.is_some()
        || state.game.end != mrzavec::game::EndState::Playing
    {
        let content = modal_action_specs(state);
        if content.is_empty() {
            return None;
        }
        let (columns, capacity) =
            action_sheet_capacity(window_size.y, terminal.sheet_pane().size().x);
        let content: Vec<_> = content.into_iter().take(capacity).collect();
        let rows = content.len().max(1).div_ceil(columns);
        let height = ACTION_HEADER_HEIGHT
            + rows as f32 * ACTION_BUTTON_HEIGHT
            + ACTION_GAP * (rows + 3) as f32;
        let pane = terminal.sheet_pane();
        let width = pane.size().x;
        return Some(ActionSheetLayout {
            heading: speak(ACTIONS_LABEL),
            left: pane.min.x,
            top: pane.max.y - height,
            width,
            height,
            columns,
            button_width: action_button_width(width, columns),
            content,
            navigation: Vec::new(),
            selected_cell: None,
        });
    }
    if mode == ActionMenuMode::Closed {
        return None;
    }
    let (columns, capacity) = action_sheet_capacity(window_size.y, terminal.sheet_pane().size().x);
    let all_content = action_menu_specs(state, mode);
    if all_content.is_empty() {
        return None;
    }
    let page_count = all_content.len().div_ceil(capacity).max(1);
    let page = mode_page(mode).min(page_count - 1);
    let content: Vec<_> = all_content
        .into_iter()
        .skip(page * capacity)
        .take(capacity)
        .collect();
    let navigation = action_navigation_specs(state, mode, capacity);
    let rows = content.len().max(1).div_ceil(columns);
    let height = ACTION_HEADER_HEIGHT
        + ACTION_NAVIGATION_HEIGHT
        + rows as f32 * ACTION_BUTTON_HEIGHT
        + ACTION_GAP * (rows + 4) as f32;
    let width = terminal.sheet_pane().size().x;
    let selected_cell = match mode {
        ActionMenuMode::Context {
            context: ActionContext::Tile { target, .. },
            ..
        }
        | ActionMenuMode::CommandCategories {
            context: ActionContext::Tile { target, .. },
            ..
        }
        | ActionMenuMode::CommandCategory {
            context: ActionContext::Tile { target, .. },
            ..
        } => Some(PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        }),
        _ => None,
    };
    let pane = terminal.sheet_pane();
    let top = selected_cell.map_or(pane.max.y - height, |selected_cell| {
        tile_sheet_top(window_size.y, terminal, height, selected_cell)
    });
    Some(ActionSheetLayout {
        heading: action_heading(mode, page, page_count),
        left: pane.min.x,
        top,
        width,
        height,
        columns,
        button_width: action_button_width(width, columns),
        content,
        navigation,
        selected_cell,
    })
}

fn calculate_screen_layout_with_prompt_page(
    window_size: Vec2,
    state: &State,
    mode: ActionMenuMode,
    prompt_page: usize,
    layout_mode: LayoutMode,
    view: &MapView,
) -> ScreenLayout {
    // A modal is an 80×26 page that hides the map, so it always renders in
    // stacked geometry. `mode` still records what the viewport selected, which
    // is what zoom resets track.
    let geometry = if modal_forces_stacked(state) {
        LayoutGeometry::stacked()
    } else {
        LayoutGeometry::for_mode(layout_mode)
    };
    let terminal = calculate_terminal_layout_for(window_size, geometry, view);
    ScreenLayout {
        viewport_size: window_size,
        mode: layout_mode,
        terminal,
        map_hidden: modal_forces_stacked(state),
        action_sheet: action_sheet_layout(state, mode, prompt_page, window_size, terminal),
    }
}

#[cfg(test)]
fn calculate_screen_layout(window_size: Vec2, state: &State, mode: ActionMenuMode) -> ScreenLayout {
    calculate_screen_layout_with_prompt_page(
        window_size,
        state,
        mode,
        0,
        select_layout_mode(window_size, LayoutMode::Stacked),
        &MapView::default(),
    )
}

fn normalized_action_mode(state: &State, mode: ActionMenuMode, capacity: usize) -> ActionMenuMode {
    if state.pending.is_some()
        || state.modal.is_some()
        || state.game.end != mrzavec::game::EndState::Playing
    {
        return ActionMenuMode::Closed;
    }
    match mode {
        ActionMenuMode::Context { context, page } => {
            let count = context_actions(state, context).len();
            if count == 0 {
                ActionMenuMode::Closed
            } else {
                ActionMenuMode::Context {
                    context,
                    page: page.min(count.div_ceil(capacity).max(1) - 1),
                }
            }
        }
        ActionMenuMode::CommandCategory {
            context,
            category,
            page,
        } => {
            let entry_count = HELP_ENTRIES
                .iter()
                .filter(|entry| entry.print && entry.command != '\0' && entry.category == category)
                .count();
            ActionMenuMode::CommandCategory {
                context,
                category,
                page: page.min(entry_count.div_ceil(capacity).max(1) - 1),
            }
        }
        ActionMenuMode::CommandCategories { context, page } => {
            let page_count = CommandCategory::ALL.len().div_ceil(capacity).max(1);
            ActionMenuMode::CommandCategories {
                context,
                page: page.min(page_count - 1),
            }
        }
        ActionMenuMode::Closed => mode,
    }
}

fn normalize_prompt_choice_state(state: &State, action_ui: &mut ActionUi, capacity: usize) {
    let prompt_pending = prompt_choice_pending(state);
    if action_ui.prompt_pending != prompt_pending {
        action_ui.prompt_pending = prompt_pending;
        action_ui.prompt_page = match prompt_pending {
            Some(Pending::Options(index)) => index / capacity.max(1),
            _ => 0,
        };
    }
    if prompt_pending.is_some() {
        action_ui.prompt_page = action_ui
            .prompt_page
            .min(prompt_page_count(state, capacity) - 1);
    } else {
        action_ui.prompt_page = 0;
    }
}

fn normalize_action_ui_state(state: &State, action_ui: &mut ActionUi, capacity: usize) {
    if action_ui.mode != ActionMenuMode::Closed && action_ui.context_depth != Some(state.game.depth)
    {
        action_ui.mode = ActionMenuMode::Closed;
    }
    action_ui.mode = normalized_action_mode(state, action_ui.mode, capacity);
    if action_ui.mode == ActionMenuMode::Closed {
        action_ui.context_depth = None;
    }
    normalize_prompt_choice_state(state, action_ui, capacity);
}

fn update_screen_layout(
    state: Res<State>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut action_ui: ResMut<ActionUi>,
    mut screen: ResMut<ScreenLayout>,
    mut view: ResMut<MapView>,
    #[cfg(test)] mut calculations: Option<ResMut<LayoutCalculationSamples>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let window_size = Vec2::new(window.width(), window.height());
    if !state.is_changed()
        && screen.viewport_size == window_size
        && !action_ui.is_changed()
        && !view.is_changed()
    {
        return;
    }
    #[cfg(test)]
    if let Some(calculations) = calculations.as_mut() {
        calculations.0 += 1;
    }
    let layout_mode = select_layout_mode(window_size, screen.mode);
    // Zoom is view state tied to one level and one arrangement; it returns to
    // fit when either changes. The modal-driven geometry switch is deliberately
    // not a reset, so opening the inventory does not throw away a zoom.
    let mut next_view = *view;
    if next_view.mode != layout_mode || next_view.depth != state.game.depth {
        next_view.mode = layout_mode;
        next_view.depth = state.game.depth;
        next_view.reset();
    }
    let geometry = if modal_forces_stacked(&state) {
        LayoutGeometry::stacked()
    } else {
        LayoutGeometry::for_mode(layout_mode)
    };
    let terminal = calculate_terminal_layout_for(window_size, geometry, &next_view);
    let (_, capacity) = action_sheet_capacity(window_size.y, terminal.sheet_pane().size().x);
    let mut next_action_ui = *action_ui;
    normalize_action_ui_state(&state, &mut next_action_ui, capacity);
    let next = calculate_screen_layout_with_prompt_page(
        window_size,
        &state,
        next_action_ui.mode,
        next_action_ui.prompt_page,
        layout_mode,
        &next_view,
    );
    if *action_ui != next_action_ui {
        *action_ui = next_action_ui;
    }
    if *view != next_view {
        *view = next_view;
    }
    if *screen != next {
        *screen = next;
    }
}

fn layout_terminal(
    windows: Query<&Window, With<PrimaryWindow>>,
    screen: Res<ScreenLayout>,
    mut nodes: LayoutNodeQuery,
    mut glyphs: Query<(&MapMarker, &mut TextFont, &mut LineHeight), With<Glyph>>,
) {
    if !screen.is_changed() {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let terminal = &screen.terminal;
    let geometry = terminal.geometry;
    let chrome = terminal.chrome_pane();
    let map_pane = terminal.map_pane();
    let map_cell = terminal.map_cell_size();
    let map_visible = !screen.map_hidden;
    for (mut node, viewport, grid, map_viewport, map_grid) in &mut nodes {
        if viewport.is_some() {
            node.height = px(window.height());
            node.flex_grow = 0.0;
        } else if grid.is_some() {
            // Absolutely positioned from the same transform the hit test uses.
            // Flex centering would put the sidebar in the middle of the canvas.
            node.position_type = PositionType::Absolute;
            node.left = px(chrome.min.x);
            node.top = px(chrome.min.y);
            node.width = px(chrome.size().x);
            node.height = px(chrome.size().y);
            node.grid_template_columns =
                RepeatedGridTrack::px(geometry.chrome_columns as u16, CELL_W * terminal.scale);
            node.grid_template_rows =
                RepeatedGridTrack::px(geometry.chrome_rows as u16, CELL_H * terminal.scale);
        } else if map_viewport.is_some() {
            node.display = if map_visible {
                Display::Block
            } else {
                Display::None
            };
            node.left = px(map_pane.min.x);
            node.top = px(map_pane.min.y);
            node.width = px(map_pane.size().x);
            node.height = px(map_pane.size().y);
        } else if map_grid.is_some() {
            // Pan is relative to the clip window, so the grid slides inside it.
            node.left = px(terminal.pan.x);
            node.top = px(terminal.pan.y);
            node.width = px(DISPLAY_WIDTH as f32 * map_cell.x);
            node.height = px(DUNGEON_ROWS as f32 * map_cell.y);
            node.grid_template_columns = RepeatedGridTrack::px(DISPLAY_WIDTH as u16, map_cell.x);
            node.grid_template_rows = RepeatedGridTrack::px(DUNGEON_ROWS as u16, map_cell.y);
        }
    }
    for (marker, mut font, mut line_height) in &mut glyphs {
        let scale = if marker.0 {
            terminal.scale * terminal.zoom
        } else {
            terminal.scale
        };
        font.font_size = FontSize::Px(FONT_SIZE * scale);
        *line_height = LineHeight::Px(CELL_H * scale);
    }
}

fn sync_action_sheet(
    mut commands: Commands,
    screen: Res<ScreenLayout>,
    game_root: Query<Entity, With<GameRoot>>,
    overlays: Query<Entity, With<ActionOverlay>>,
    mut press: ResMut<ActionPress>,
) {
    if !screen.is_changed() {
        return;
    }
    press.armed = None;
    for overlay in &overlays {
        commands.entity(overlay).despawn();
    }
    let (Ok(game_root), Some(sheet)) = (game_root.single(), screen.action_sheet.as_ref()) else {
        return;
    };
    commands.entity(game_root).with_children(|game| {
        if let Some(cell) = sheet.selected_cell {
            let rect = screen.terminal.cell_rect(cell);
            game.spawn((
                ActionOverlay,
                SelectedCellHighlight,
                GlobalZIndex(5),
                FocusPolicy::Pass,
                Node {
                    position_type: PositionType::Absolute,
                    // Through the same transform the hit test used, so the
                    // outline lands on the tapped cell at any zoom or pan.
                    left: px(rect.min.x),
                    top: px(rect.min.y),
                    width: px(rect.size().x),
                    height: px(rect.size().y),
                    border: UiRect::all(px(2)),
                    ..default()
                },
                BorderColor::all(GLYPH_COLOR),
                BackgroundColor(Color::NONE),
            ));
        }
        game.spawn((
            ActionOverlay,
            GlobalZIndex(10),
            FocusPolicy::Block,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    FocusPolicy::Block,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(sheet.left),
                        top: px(sheet.top),
                        width: px(sheet.width),
                        height: px(sheet.height),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Start,
                        align_items: AlignItems::Stretch,
                        row_gap: px(ACTION_GAP),
                        padding: UiRect::all(px(ACTION_GAP)),
                        border: UiRect::all(px(ACTION_PANEL_BORDER_WIDTH)),
                        ..default()
                    },
                    BackgroundColor(ACTION_BACKGROUND_COLOR),
                    BorderColor::all(ACTION_BORDER_COLOR),
                ))
                .with_children(|panel| {
                    panel
                        .spawn(Node {
                            width: percent(100),
                            height: px(ACTION_HEADER_HEIGHT),
                            flex_shrink: 0.0,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::bottom(px(1)),
                            ..default()
                        })
                        .insert(BorderColor::all(ACTION_DIVIDER_COLOR))
                        .with_child((
                            Text::new(sheet.heading.clone()),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(GLYPH_COLOR),
                            TextLayout::justify(Justify::Center),
                        ));
                    panel
                        .spawn(Node {
                            width: percent(100),
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_content: AlignContent::Start,
                            column_gap: px(ACTION_GAP),
                            row_gap: px(ACTION_GAP),
                            ..default()
                        })
                        .with_children(|content| {
                            for spec in &sheet.content {
                                let (background, text, border) =
                                    button_colors(spec.tone, false, false);
                                content
                                    .spawn((
                                        Button,
                                        ActionButton {
                                            action: spec.action,
                                            tone: spec.tone,
                                        },
                                        Node {
                                            width: px(sheet.button_width),
                                            height: px(ACTION_BUTTON_HEIGHT),
                                            flex_shrink: 0.0,
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            padding: UiRect::horizontal(px(8)),
                                            border: UiRect::all(px(1)),
                                            ..default()
                                        },
                                        BackgroundColor(background),
                                        BorderColor::all(border),
                                    ))
                                    .with_child((
                                        Text::new(spec.label.clone()),
                                        TextFont {
                                            font_size: FontSize::Px(15.0),
                                            ..default()
                                        },
                                        TextColor(text),
                                        TextLayout::justify(Justify::Center),
                                    ));
                            }
                        });
                    if !sheet.navigation.is_empty() {
                        let navigation_width = ((sheet.width
                            - ACTION_GAP * (sheet.navigation.len() + 1) as f32)
                            / sheet.navigation.len() as f32)
                            .max(1.0);
                        panel
                            .spawn(Node {
                                width: percent(100),
                                height: px(ACTION_NAVIGATION_HEIGHT),
                                flex_shrink: 0.0,
                                flex_direction: FlexDirection::Row,
                                column_gap: px(ACTION_GAP),
                                ..default()
                            })
                            .with_children(|navigation| {
                                for spec in &sheet.navigation {
                                    let (background, text, border) =
                                        button_colors(spec.tone, false, false);
                                    navigation
                                        .spawn((
                                            Button,
                                            ActionButton {
                                                action: spec.action,
                                                tone: spec.tone,
                                            },
                                            Node {
                                                width: px(navigation_width),
                                                height: px(ACTION_NAVIGATION_HEIGHT),
                                                flex_shrink: 0.0,
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                padding: UiRect::horizontal(px(4)),
                                                border: UiRect::all(px(1)),
                                                ..default()
                                            },
                                            BackgroundColor(background),
                                            BorderColor::all(border),
                                        ))
                                        .with_child((
                                            Text::new(spec.label.clone()),
                                            TextFont {
                                                font_size: FontSize::Px(14.0),
                                                ..default()
                                            },
                                            TextColor(text),
                                            TextLayout::justify(Justify::Center),
                                        ));
                                }
                            });
                    }
                });
        });
    });
}

fn button_colors(tone: ActionTone, armed: bool, hovered: bool) -> (Color, Color, Color) {
    match (tone, armed, hovered) {
        (ActionTone::Disabled, _, _) => (
            ACTION_BUTTON_COLOR,
            ACTION_DISABLED_COLOR,
            ACTION_DISABLED_BORDER_COLOR,
        ),
        (ActionTone::Urgent, true, _) => (ACTION_BUTTON_COLOR, GLYPH_COLOR, ACTION_BORDER_COLOR),
        (ActionTone::Urgent, false, _) => (ACTION_BUTTON_PRESSED_COLOR, Color::BLACK, GLYPH_COLOR),
        (ActionTone::Normal, true, _) => (ACTION_BUTTON_PRESSED_COLOR, Color::BLACK, GLYPH_COLOR),
        (ActionTone::Normal, false, true) => (
            ACTION_BUTTON_HOVERED_COLOR,
            GLYPH_COLOR,
            ACTION_BORDER_COLOR,
        ),
        (ActionTone::Normal, false, false) => {
            (ACTION_BUTTON_COLOR, GLYPH_COLOR, ACTION_BORDER_COLOR)
        }
    }
}

fn action_context(mode: ActionMenuMode) -> Option<ActionContext> {
    match mode {
        ActionMenuMode::Context { context, .. }
        | ActionMenuMode::CommandCategories { context, .. }
        | ActionMenuMode::CommandCategory { context, .. } => Some(context),
        ActionMenuMode::Closed => None,
    }
}

fn selected_tile_target(mode: ActionMenuMode) -> Option<Pos> {
    match action_context(mode) {
        Some(ActionContext::Tile { target, .. }) => Some(target),
        Some(ActionContext::Player) | None => None,
    }
}

fn back_action_menu(action_ui: &mut ActionUi) {
    action_ui.mode = match action_ui.mode {
        ActionMenuMode::CommandCategory { context, .. } => {
            ActionMenuMode::CommandCategories { context, page: 0 }
        }
        ActionMenuMode::CommandCategories { context, .. } => {
            ActionMenuMode::Context { context, page: 0 }
        }
        ActionMenuMode::Context { .. } | ActionMenuMode::Closed => ActionMenuMode::Closed,
    };
    if action_ui.mode == ActionMenuMode::Closed {
        action_ui.context_depth = None;
    }
}

fn close_action_menu(action_ui: &mut ActionUi) {
    action_ui.mode = ActionMenuMode::Closed;
    action_ui.context_depth = None;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionStateEffect {
    StartTravel(Pos),
    StartExploreToward(Pos),
    OptionRow(usize),
}

fn try_inject(injected: &mut InjectedInput, command: char) -> bool {
    if injected.0.is_some() {
        return false;
    }
    injected.0 = Some(command);
    true
}

fn apply_action(
    action: TouchAction,
    action_ui: &mut ActionUi,
    injected: &mut InjectedInput,
    deferred: &mut DeferredTargetInput,
    state: &State,
) -> Option<ActionStateEffect> {
    match action {
        TouchAction::Command(command) => {
            if try_inject(injected, command) {
                close_action_menu(action_ui);
                deferred.0 = None;
            }
            None
        }
        TouchAction::TravelTo(target) => {
            close_action_menu(action_ui);
            deferred.0 = None;
            if state.game.can_travel_to(target) {
                Some(ActionStateEffect::StartTravel(target))
            } else {
                None
            }
        }
        TouchAction::ExploreToward(target) => {
            let view = state.game.pointer_tile_view(target);
            let still_available = tile_actions(state, target, view.displayed_glyph)
                .iter()
                .any(|spec| spec.action == action);
            if still_available {
                close_action_menu(action_ui);
                deferred.0 = None;
                Some(ActionStateEffect::StartExploreToward(target))
            } else {
                None
            }
        }
        TouchAction::Directional { command, target } => {
            let view = state.game.pointer_tile_view(target);
            let still_available = tile_actions(state, target, view.displayed_glyph)
                .iter()
                .any(|spec| spec.action == action);
            if still_available
                && let Some((direction, _)) = direction_text(state.game.player.pos, target)
                && try_inject(injected, command)
            {
                deferred.0 = Some(DeferredTarget {
                    command,
                    origin: state.game.player.pos,
                    depth: state.game.depth,
                    target,
                    answer: DeferredAnswer::Direction(direction),
                    phase: DeferredPhase::CommandInjected,
                });
                close_action_menu(action_ui);
            }
            None
        }
        TouchAction::IdentifyDisplayedGlyph { target, glyph } => {
            if state.game.pointer_tile_view(target).in_bounds && try_inject(injected, '/') {
                deferred.0 = Some(DeferredTarget {
                    command: '/',
                    origin: state.game.player.pos,
                    depth: state.game.depth,
                    target,
                    answer: DeferredAnswer::DisplayedGlyph(glyph),
                    phase: DeferredPhase::CommandInjected,
                });
                close_action_menu(action_ui);
            }
            None
        }
        TouchAction::OpenAllCommands => {
            if let Some(context) = action_context(action_ui.mode) {
                action_ui.mode = ActionMenuMode::CommandCategories { context, page: 0 };
            }
            None
        }
        TouchAction::OpenCategory(category) => {
            if let Some(context) = action_context(action_ui.mode) {
                action_ui.mode = ActionMenuMode::CommandCategory {
                    context,
                    category,
                    page: 0,
                };
            }
            None
        }
        TouchAction::PreviousPage => {
            match action_ui.mode {
                ActionMenuMode::Context { context, page } => {
                    action_ui.mode = ActionMenuMode::Context {
                        context,
                        page: page.saturating_sub(1),
                    }
                }
                ActionMenuMode::CommandCategory {
                    context,
                    category,
                    page,
                } => {
                    action_ui.mode = ActionMenuMode::CommandCategory {
                        context,
                        category,
                        page: page.saturating_sub(1),
                    }
                }
                ActionMenuMode::CommandCategories { context, page } => {
                    action_ui.mode = ActionMenuMode::CommandCategories {
                        context,
                        page: page.saturating_sub(1),
                    }
                }
                ActionMenuMode::Closed => {}
            }
            None
        }
        TouchAction::NextPage => {
            match action_ui.mode {
                ActionMenuMode::Context { context, page } => {
                    action_ui.mode = ActionMenuMode::Context {
                        context,
                        page: page + 1,
                    }
                }
                ActionMenuMode::CommandCategory {
                    context,
                    category,
                    page,
                } => {
                    action_ui.mode = ActionMenuMode::CommandCategory {
                        context,
                        category,
                        page: page + 1,
                    }
                }
                ActionMenuMode::CommandCategories { context, page } => {
                    action_ui.mode = ActionMenuMode::CommandCategories {
                        context,
                        page: page + 1,
                    }
                }
                ActionMenuMode::Closed => {}
            }
            None
        }
        TouchAction::PreviousPromptPage => {
            action_ui.prompt_page = action_ui.prompt_page.saturating_sub(1);
            None
        }
        TouchAction::NextPromptPage => {
            action_ui.prompt_page += 1;
            None
        }
        TouchAction::OptionRow(index) => Some(ActionStateEffect::OptionRow(index)),
        TouchAction::Back => {
            back_action_menu(action_ui);
            None
        }
        TouchAction::Close => {
            close_action_menu(action_ui);
            None
        }
        TouchAction::Disabled => None,
    }
}

fn apply_action_state_effect(effect: ActionStateEffect, state: &mut State) {
    match effect {
        ActionStateEffect::StartTravel(target) => {
            state.game.start_travel(target);
        }
        ActionStateEffect::StartExploreToward(target) => {
            state.game.start_auto_explore_toward(target);
        }
        ActionStateEffect::OptionRow(index) => apply_option_pointer(state, index),
    }
}

fn action_input(
    input: ActionPointerInput,
    mut buttons: ActionButtonQuery,
    mut labels: Query<&mut TextColor>,
    mut state: ActionInputState,
) {
    let Ok(window) = input.windows.single() else {
        return;
    };
    if state.press.armed.is_none() {
        let pointer = if input.mouse_buttons.just_pressed(MouseButton::Left) {
            Some(ActionPointer::Mouse)
        } else {
            input
                .touches
                .iter_just_pressed()
                .min_by_key(|touch| touch.id())
                .map(|touch| ActionPointer::Touch(touch.id()))
        };
        if let Some(pointer) = pointer {
            let position = match pointer {
                ActionPointer::Mouse => window.physical_cursor_position(),
                ActionPointer::Touch(id) => input
                    .touches
                    .iter_just_pressed()
                    .find(|touch| touch.id() == id)
                    .map(|touch| touch.position() * window.scale_factor()),
            };
            if let Some(position) = position {
                for (entity, interaction, button, node, transform, _, _, _) in &mut buttons {
                    if *interaction == Interaction::Pressed
                        && button.action != TouchAction::Disabled
                        && node.contains_point(*transform, position)
                    {
                        state.press.try_arm(ArmedActionButton {
                            entity,
                            action: button.action,
                            pointer,
                            canceled: false,
                        });
                        state.map_clicks.clear();
                        break;
                    }
                }
            }
            if state.press.armed.is_none()
                && let Some(sheet) = state.screen.action_sheet.as_ref()
            {
                let logical_position = match pointer {
                    ActionPointer::Mouse => window.cursor_position(),
                    ActionPointer::Touch(id) => input
                        .touches
                        .iter_just_pressed()
                        .find(|touch| touch.id() == id)
                        .map(|touch| touch.position()),
                };
                let inside_sheet = logical_position.is_some_and(|position| {
                    position.x >= sheet.left
                        && position.x < sheet.left + sheet.width
                        && position.y >= sheet.top
                        && position.y < sheet.top + sheet.height
                });
                if !inside_sheet {
                    let selected_tile_click = matches!(pointer, ActionPointer::Mouse)
                        && logical_position
                            .and_then(|position| pointer_cell(position, &state.screen.terminal))
                            .and_then(dungeon_pos_at_cell)
                            .is_some_and(|target| {
                                selected_tile_target(state.action_ui.mode) == Some(target)
                                    && state.action_ui.context_depth == Some(state.game.game.depth)
                            });
                    // `pointer_input` owns a completed same-cell mouse click so
                    // it can recognize an untimed first click and a timed
                    // second click without closing the selected context.
                    if !selected_tile_click {
                        state.map_clicks.clear();
                        let map_answer = logical_position
                            .and_then(|position| pointer_cell(position, &state.screen.terminal))
                            .and_then(dungeon_pos_at_cell)
                            .and_then(|target| match state.game.pending {
                                Some(pending) if direction_pending(pending) => {
                                    direction_text(state.game.game.player.pos, target)
                                        .map(|(direction, _)| direction)
                                }
                                Some(Pending::IdentifyGlyph) => {
                                    Some(state.game.game.glyph_at(target))
                                }
                                _ => None,
                            });
                        if let Some(answer) = map_answer {
                            try_inject(&mut state.injected, answer);
                        } else if state.game.pending.is_some()
                            || state.game.modal.is_some()
                            || state.game.game.end != mrzavec::game::EndState::Playing
                        {
                            try_inject(&mut state.injected, '\u{1b}');
                        } else {
                            close_action_menu(&mut state.action_ui);
                        }
                    }
                }
            }
        }
    }

    let mut activation = None;
    if let Some(mut armed) = state.press.armed {
        let (position, released, canceled) = match armed.pointer {
            ActionPointer::Mouse => (
                window.physical_cursor_position(),
                input.mouse_buttons.just_released(MouseButton::Left),
                false,
            ),
            ActionPointer::Touch(id) => {
                let held = input
                    .touches
                    .get_pressed(id)
                    .map(|touch| touch.position() * window.scale_factor());
                let released = input
                    .touches
                    .get_released(id)
                    .map(|touch| touch.position() * window.scale_factor());
                (
                    held.or(released),
                    input.touches.just_released(id),
                    input.touches.just_canceled(id),
                )
            }
        };
        if canceled {
            state.press.armed = None;
        } else {
            let inside = position.is_some_and(|position| {
                buttons
                    .get_mut(armed.entity)
                    .is_ok_and(|(_, _, _, node, transform, _, _, _)| {
                        node.contains_point(*transform, position)
                    })
            });
            if !inside {
                armed.canceled = true;
            }
            if released {
                if !armed.canceled && inside {
                    activation = Some(armed.action);
                }
                state.press.armed = None;
            } else {
                state.press.armed = Some(armed);
            }
        }
    }
    if let Some(action) = activation {
        state.map_clicks.clear();
        let effect = apply_action(
            action,
            &mut state.action_ui,
            &mut state.injected,
            &mut state.deferred,
            &state.game,
        );
        if let Some(effect) = effect {
            apply_action_state_effect(effect, &mut state.game);
        }
    }

    for (entity, interaction, button, _, _, mut background, mut border, children) in &mut buttons {
        let armed = state
            .press
            .armed
            .is_some_and(|armed| armed.entity == entity && !armed.canceled);
        let (button_color, text_color, border_color) =
            button_colors(button.tone, armed, *interaction == Interaction::Hovered);
        background.0 = button_color;
        border.set_all(border_color);
        if let Some(children) = children {
            for child in children.iter() {
                if let Ok(mut color) = labels.get_mut(child) {
                    color.0 = text_color;
                }
            }
        }
    }
}

fn deferred_pending(command: char, pending: Pending) -> bool {
    match command {
        't' => matches!(pending, Pending::ThrowSelect | Pending::ThrowDirection(_)),
        'z' => matches!(pending, Pending::ZapSelect | Pending::ZapDirection(_)),
        'f' | 'F' => matches!(pending, Pending::FightDirection(_)),
        'm' => pending == Pending::MoveDirection,
        '^' => pending == Pending::TrapDirection,
        '/' => pending == Pending::IdentifyGlyph,
        _ => false,
    }
}

fn deferred_answer_pending(command: char, pending: Pending) -> bool {
    match command {
        't' => matches!(pending, Pending::ThrowDirection(_)),
        'z' => matches!(pending, Pending::ZapDirection(_)),
        'f' | 'F' => matches!(pending, Pending::FightDirection(_)),
        'm' => pending == Pending::MoveDirection,
        '^' => pending == Pending::TrapDirection,
        '/' => pending == Pending::IdentifyGlyph,
        _ => false,
    }
}

fn advance_deferred_input(
    mut deferred: ResMut<DeferredTargetInput>,
    mut injected: ResMut<InjectedInput>,
    state: Res<State>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Some(mut target) = deferred.0 else {
        return;
    };
    if state.game.player.pos != target.origin
        || state.game.depth != target.depth
        || state.game.end != mrzavec::game::EndState::Playing
    {
        deferred.0 = None;
        return;
    }
    match target.phase {
        DeferredPhase::CommandInjected => {
            let Some(pending) = state.pending else {
                deferred.0 = None;
                return;
            };
            if !deferred_pending(target.command, pending) {
                deferred.0 = None;
                return;
            }
            target.phase = DeferredPhase::WaitingForAnswer;
            deferred.0 = Some(target);
            redraw.write(RequestRedraw);
        }
        DeferredPhase::WaitingForAnswer => {
            let Some(pending) = state.pending else {
                deferred.0 = None;
                return;
            };
            if !deferred_pending(target.command, pending) {
                deferred.0 = None;
                return;
            }
            if deferred_answer_pending(target.command, pending) && injected.0.is_none() {
                injected.0 = Some(match target.answer {
                    DeferredAnswer::Direction(direction) => direction,
                    DeferredAnswer::DisplayedGlyph(glyph) => glyph,
                });
                target.phase = DeferredPhase::AnswerInjected;
                deferred.0 = Some(target);
                redraw.write(RequestRedraw);
            }
        }
        DeferredPhase::AnswerInjected => {
            if injected.0.is_none() {
                deferred.0 = None;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PointerCell {
    column: usize,
    row: usize,
}

/// Cursor and touch positions supplied by Bevy/winit are logical pixels.
/// `TerminalLayout` is also used to size the rendered grid, keeping native
/// DPI, responsive wasm canvases, rendering, and hit testing on one transform —
/// zoom and pan included, so a zoomed map cannot render and hit-test to
/// different cells.
///
/// The result is always in canonical 80×26 stacked coordinates whatever the
/// arrangement, so callers keep speaking one coordinate space. A hit anywhere
/// in the landscape text sidebar reports `STATUS_ROW`, which is the existing
/// "open the player action sheet" signal; the sidebar never resolves to a
/// dungeon cell.
fn pointer_cell(position: Vec2, layout: &TerminalLayout) -> Option<PointerCell> {
    let pane = layout.map_pane();
    if pane.contains(position) {
        let cell = layout.map_cell_size();
        let local = position - layout.map_content_origin();
        if local.x < 0.0 || local.y < 0.0 || cell.x <= 0.0 || cell.y <= 0.0 {
            return None;
        }
        let column = (local.x / cell.x).floor() as usize;
        let row = (local.y / cell.y).floor() as usize;
        if column >= DISPLAY_WIDTH || row >= DUNGEON_ROWS {
            return None;
        }
        return Some(PointerCell {
            column,
            row: DUNGEON_FIRST_ROW + row,
        });
    }
    let chrome = layout.chrome_pane();
    if chrome.contains(position) {
        let local = position - chrome.min;
        let column = (local.x / (CELL_W * layout.scale)).floor() as usize;
        let row = (local.y / (CELL_H * layout.scale)).floor() as usize;
        if column >= layout.geometry.chrome_columns || row >= layout.geometry.chrome_rows {
            return None;
        }
        return Some(match layout.geometry.mode {
            LayoutMode::Stacked => PointerCell { column, row },
            // The whole sidebar is the player-actions surface.
            LayoutMode::SideBySide { .. } => PointerCell {
                column: 0,
                row: STATUS_ROW,
            },
        });
    }
    None
}

fn dungeon_pos_at_cell(cell: PointerCell) -> Option<Pos> {
    (DUNGEON_FIRST_ROW..STATUS_ROW)
        .contains(&cell.row)
        .then(|| {
            Pos::new(
                cell.column as i32,
                (cell.row - DUNGEON_FIRST_ROW + 1) as i32,
            )
        })
}

fn direction_pending(pending: Pending) -> bool {
    matches!(
        pending,
        Pending::ThrowDirection(_)
            | Pending::ZapDirection(_)
            | Pending::FightDirection(_)
            | Pending::MoveDirection
            | Pending::TrapDirection
    )
}

fn apply_option_pointer(state: &mut State, index: usize) {
    show_option(state, index);
    match index {
        0..=5 => {
            let current = match index {
                0 => state.game.options.terse,
                1 => state.game.options.fight_flush,
                2 => state.game.options.jump,
                3 => state.game.options.see_floor,
                4 => state.game.options.passgo,
                5 => state.game.options.tombstone,
                _ => unreachable!(),
            };
            set_boolean_option(&mut state.game, index, !current);
            state.modal = Some(Modal::full_screen(options_text(
                &state.game,
                Some(index),
                None,
                None,
            )));
        }
        6 => {
            state.game.options.inventory_style = match state.game.options.inventory_style {
                mrzavec::game::InventoryStyle::Overwrite => mrzavec::game::InventoryStyle::Slow,
                mrzavec::game::InventoryStyle::Slow => mrzavec::game::InventoryStyle::Clear,
                mrzavec::game::InventoryStyle::Clear => mrzavec::game::InventoryStyle::Overwrite,
            };
            state.modal = Some(Modal::full_screen(options_text(
                &state.game,
                Some(index),
                None,
                None,
            )));
        }
        7..OPTION_COUNT => {}
        _ => unreachable!("pointer option row is bounded by OPTION_COUNT"),
    }
}

fn complete_map_click(
    target: Pos,
    depth: u32,
    completed_at: Duration,
    clicks: &mut MapClickHistory,
    action_ui: &mut ResMut<ActionUi>,
    deferred: &mut ResMut<DeferredTargetInput>,
    state: &mut ResMut<State>,
) {
    let completed = CompletedMapClick {
        target,
        depth,
        completed_at,
    };
    let Some(previous) = clicks.completed.filter(|previous| {
        previous.target == target
            && previous.depth == depth
            && completed_at.saturating_sub(previous.completed_at) <= MAP_DOUBLE_CLICK_INTERVAL
    }) else {
        clicks.completed = Some(completed);
        return;
    };

    let view = state.game.pointer_tile_view(target);
    let activated = if view.known {
        if !view.visible_monster && state.game.can_travel_to(target) {
            close_action_menu(action_ui.as_mut());
            deferred.0 = None;
            state.game.start_travel(target)
        } else {
            false
        }
    } else {
        close_action_menu(action_ui.as_mut());
        deferred.0 = None;
        state.game.start_auto_explore_toward(target)
    };
    if activated {
        clicks.armed = None;
        clicks.completed = None;
        clicks.suppressed = Some(SuppressedMapClick {
            target,
            depth,
            expires_at: previous.completed_at + MAP_DOUBLE_CLICK_INTERVAL,
        });
    } else {
        // A known unavailable tile keeps its context open. Treat this click as
        // a fresh first click rather than repeatedly pairing with stale input.
        clicks.completed = Some(completed);
    }
}

fn select_map_target(target: Pos, depth: u32, action_ui: &mut ResMut<ActionUi>, state: &State) {
    let next_mode = ActionMenuMode::Context {
        context: ActionContext::Tile {
            target,
            displayed_glyph: state.game.glyph_at(target),
        },
        page: 0,
    };
    if action_ui.mode != next_mode || action_ui.context_depth != Some(depth) {
        let action_ui = action_ui.as_mut();
        action_ui.mode = next_mode;
        action_ui.context_depth = Some(depth);
    }
}

/// Touch zoom and pan for the map pane.
///
/// Runs before `pointer_input` and owns the decision about whether a one-finger
/// touch is a tap or a pan. At fit zoom it never claims a touch, so unzoomed
/// play — which is every portrait session until someone pinches — behaves
/// exactly as it did before.
fn map_gesture_input(
    touches: Res<Touches>,
    screen: Res<ScreenLayout>,
    action_press: Res<ActionPress>,
    mut view: ResMut<MapView>,
    mut gesture: ResMut<MapGesture>,
) {
    let layout = screen.terminal;
    let pane = layout.map_pane();
    let active: Vec<(u64, Vec2)> = touches
        .iter()
        .map(|touch| (touch.id(), touch.position()))
        .collect();
    let mut next = MapGesture {
        released_tap: None,
        ..gesture.clone()
    };

    // Two fingers: pinch. A pinch never arms or activates a button, and it
    // supersedes any drag already in flight.
    if active.len() >= 2 && !screen.map_hidden {
        let (first, second) = (active[0], active[1]);
        let distance = first.1.distance(second.1);
        let midpoint = (first.1 + second.1) / 2.0;
        let started = next.pinch.filter(|pinch| {
            pinch.fingers == (first.0, second.0) || pinch.fingers == (second.0, first.0)
        });
        let pinch = started.unwrap_or(PinchState {
            fingers: (first.0, second.0),
            start_distance: distance.max(1.0),
            start_zoom: view.zoom,
            start_pan: view.pan,
            start_midpoint: midpoint,
        });
        next.pinch = Some(pinch);
        next.drag = None;
        next.active = true;
        let ratio = distance.max(1.0) / pinch.start_distance;
        let zoom = (pinch.start_zoom * ratio).clamp(1.0, layout.max_zoom());
        // Keep the content under the pinch midpoint pinned there, so the map
        // grows around the fingers rather than around a corner.
        let start_cell = Vec2::new(CELL_W, CELL_H) * layout.scale * pinch.start_zoom;
        let content = (pinch.start_midpoint - pane.min - pinch.start_pan) / start_cell;
        let cell = Vec2::new(CELL_W, CELL_H) * layout.scale * zoom;
        let pan = (midpoint - pane.min) - content * cell;
        view.zoom = zoom;
        view.pan = layout.clamp_pan(pan);
        if *gesture != next {
            *gesture = next;
        }
        return;
    }
    if next.pinch.is_some() {
        next.pinch = None;
    }

    // One finger: a pan, but only once zoomed past fit and only on the map.
    match active.first().copied() {
        Some((id, position)) => {
            let drag = next.drag.filter(|drag| drag.finger == id);
            let mut drag = match drag {
                Some(drag) => drag,
                None if view.is_fit()
                    || screen.map_hidden
                    || action_press.armed.is_some()
                    || !pane.contains(position) =>
                {
                    next.drag = None;
                    next.active = false;
                    if *gesture != next {
                        *gesture = next;
                    }
                    return;
                }
                None => DragState {
                    finger: id,
                    start: position,
                    start_pan: view.pan,
                    panning: false,
                },
            };
            if !drag.panning && drag.start.distance(position) > PAN_SLOP {
                drag.panning = true;
            }
            if drag.panning {
                view.pan = layout.clamp_pan(drag.start_pan + (position - drag.start));
            }
            next.active = drag.panning;
            next.drag = Some(drag);
        }
        None => {
            // Released. A touch that never passed the slop threshold is still a
            // tap and is handed to `pointer_input` now, on release.
            if let Some(drag) = next.drag.take()
                && !drag.panning
            {
                next.released_tap = Some(drag.start);
            }
            next.active = false;
        }
    }
    if *gesture != next {
        *gesture = next;
    }
}

/// Keeps the player glyph on screen while zoomed. Without this, `x`
/// auto-explore walks straight out of a zoomed view.
fn follow_player_while_zoomed(
    state: Res<State>,
    screen: Res<ScreenLayout>,
    gesture: Res<MapGesture>,
    mut view: ResMut<MapView>,
) {
    if view.is_fit() || gesture.active || !state.is_changed() {
        return;
    }
    let layout = screen.terminal;
    let pane = layout.map_pane();
    let cell = layout.map_cell_size();
    let player = Vec2::new(
        state.game.player.pos.x as f32,
        (state.game.player.pos.y - 1) as f32,
    );
    // Where the player currently sits inside the clip window.
    let local = view.pan + (player + Vec2::splat(0.5)) * cell;
    let margin = (cell * FOLLOW_MARGIN_CELLS).min(pane.size() / 2.0);
    let mut pan = view.pan;
    for axis in 0..2 {
        let low = margin[axis];
        let high = pane.size()[axis] - margin[axis];
        if local[axis] < low {
            pan[axis] += low - local[axis];
        } else if local[axis] > high {
            pan[axis] -= local[axis] - high;
        }
    }
    let pan = layout.clamp_pan(pan);
    if pan != view.pan {
        view.pan = pan;
    }
}

fn pointer_input(input: MapPointerInput, state: MapPointerState) {
    let MapPointerInput {
        mouse_buttons,
        touches,
        time,
        windows,
        screen,
        action_press,
        gesture,
        view,
    } = input;
    let MapPointerState {
        mut clicks,
        mut deferred,
        mut action_ui,
        game: mut state,
    } = state;
    let Ok(window) = windows.single() else {
        return;
    };
    if state.pending.is_some()
        || state.modal.is_some()
        || state.game.end != mrzavec::game::EndState::Playing
    {
        clicks.clear();
        return;
    }
    let depth = state.game.depth;
    if clicks.armed.is_some_and(|click| click.depth != depth)
        || clicks.completed.is_some_and(|click| click.depth != depth)
        || clicks.suppressed.is_some_and(|click| click.depth != depth)
    {
        clicks.clear();
    }

    let now = time.elapsed();
    let cursor_cell = window
        .cursor_position()
        .and_then(|position| pointer_cell(position, &screen.terminal));
    let cursor_target = cursor_cell.and_then(dungeon_pos_at_cell);

    if let Some(mut armed) = clicks.armed {
        if armed.depth != state.game.depth
            || (mouse_buttons.pressed(MouseButton::Left) && cursor_target != Some(armed.target))
        {
            armed.canceled = true;
        }
        if armed.canceled {
            let cancel_travel = armed.suppress_until.is_some();
            clicks.clear();
            if cancel_travel && state.game.is_traveling() {
                state.game.cancel_travel();
            }
        } else if mouse_buttons.just_released(MouseButton::Left) {
            clicks.armed = None;
            if cursor_target == Some(armed.target) {
                let suppressed = armed
                    .suppress_until
                    .is_some_and(|expires_at| now <= expires_at);
                if !suppressed {
                    let completes_map_click = if armed.suppress_until.is_some() {
                        clicks.completed = None;
                        clicks.suppressed = None;
                        if state.game.is_traveling() {
                            state.game.cancel_travel();
                        }
                        if armed.target == state.game.player.pos {
                            clicks.clear();
                            action_ui.mode = ActionMenuMode::Context {
                                context: ActionContext::Player,
                                page: 0,
                            };
                            action_ui.context_depth = Some(state.game.depth);
                            false
                        } else {
                            select_map_target(
                                armed.target,
                                armed.depth,
                                &mut action_ui,
                                state.as_ref(),
                            );
                            true
                        }
                    } else {
                        true
                    };
                    if completes_map_click {
                        complete_map_click(
                            armed.target,
                            armed.depth,
                            now,
                            &mut clicks,
                            &mut action_ui,
                            &mut deferred,
                            &mut state,
                        );
                    }
                }
            } else {
                let cancel_travel = armed.suppress_until.is_some();
                clicks.clear();
                if cancel_travel && state.game.is_traveling() {
                    state.game.cancel_travel();
                }
            }
        } else {
            clicks.armed = Some(armed);
        }
    }

    if gesture.owns_touch() {
        // A pinch or a pan is in flight: it is not a tap.
        clicks.clear();
        return;
    }
    let touch_position = gesture.released_tap.or_else(|| {
        // Unzoomed, a tap still acts on press exactly as it always has. Zoomed,
        // the gesture system decides on release and reports it above.
        view.is_fit()
            .then(|| {
                touches
                    .iter_just_pressed()
                    .next()
                    .map(|touch| touch.position())
            })
            .flatten()
    });
    if touch_position.is_some() {
        clicks.clear();
        if state.game.is_traveling() {
            state.game.cancel_travel();
        }
    }
    let mouse_press = mouse_buttons.just_pressed(MouseButton::Left) && touch_position.is_none();
    if !mouse_press && touch_position.is_none() {
        return;
    }
    if action_press.armed.is_some() {
        clicks.clear();
        return;
    }

    let activation = touch_position.or_else(|| window.cursor_position());
    let Some(cell) = activation.and_then(|position| pointer_cell(position, &screen.terminal))
    else {
        clicks.clear();
        if state.game.is_traveling() {
            state.game.cancel_travel();
        }
        return;
    };
    let player_cell = PointerCell {
        column: state.game.player.pos.x as usize,
        row: DUNGEON_FIRST_ROW + state.game.player.pos.y as usize - 1,
    };

    if mouse_press && let Some(suppressed) = clicks.suppressed {
        let target = dungeon_pos_at_cell(cell);
        if now <= suppressed.expires_at
            && suppressed.depth == state.game.depth
            && target == Some(suppressed.target)
        {
            clicks.armed = Some(ArmedMapClick {
                target: suppressed.target,
                depth: suppressed.depth,
                canceled: false,
                suppress_until: Some(suppressed.expires_at),
            });
            return;
        }
        clicks.suppressed = None;
    }
    if screen.action_sheet.is_some() {
        let same_selected_mouse_click = mouse_press
            && dungeon_pos_at_cell(cell)
                .is_some_and(|target| selected_tile_target(action_ui.mode) == Some(target))
            && action_ui.context_depth == Some(state.game.depth);
        if !same_selected_mouse_click {
            return;
        }
    }
    if state.game.is_traveling() {
        state.game.cancel_travel();
    }
    if cell == player_cell || cell.row == STATUS_ROW {
        clicks.clear();
        action_ui.mode = ActionMenuMode::Context {
            context: ActionContext::Player,
            page: 0,
        };
        action_ui.context_depth = Some(state.game.depth);
        return;
    }
    let Some(target) = dungeon_pos_at_cell(cell) else {
        clicks.clear();
        return;
    };
    if mouse_press {
        if clicks.completed.is_some_and(|completed| {
            completed.target != target
                || completed.depth != state.game.depth
                || now.saturating_sub(completed.completed_at) > MAP_DOUBLE_CLICK_INTERVAL
        }) {
            clicks.completed = None;
        }
        clicks.armed = Some(ArmedMapClick {
            target,
            depth: state.game.depth,
            canceled: false,
            suppress_until: None,
        });
    } else {
        clicks.clear();
    }
    select_map_target(target, state.game.depth, &mut action_ui, state.as_ref());
}

fn advance_automation(
    time: Res<Time>,
    mut cadence: ResMut<AutomationCadence>,
    mut state: ResMut<State>,
    action_ui: Res<ActionUi>,
    action_press: Res<ActionPress>,
    map_clicks: Res<MapClickHistory>,
) {
    if !state.game.is_traveling() {
        if cadence.active {
            cadence.reset();
        }
        return;
    }
    if map_clicks
        .armed
        .is_some_and(|click| click.suppress_until.is_some())
    {
        return;
    }
    if action_press.armed.is_some()
        || action_ui.mode != ActionMenuMode::Closed
        || state.pending.is_some()
        || state.modal.is_some()
        || state.game.end != mrzavec::game::EndState::Playing
        || state.game.player.conditions.asleep_turns > 0
    {
        state.game.cancel_travel();
        if cadence.active {
            cadence.reset();
        }
        return;
    }
    if !cadence.should_advance(time.delta()) {
        return;
    }
    state.game.advance_travel();
    if !state.game.is_traveling() {
        cadence.reset();
    }
}

fn keyboard(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, input: KeyboardState) {
    let KeyboardState {
        mut movement_repeat,
        mut injected,
        mut map_clicks,
        mut action_ui,
        game: mut state,
        mut message_log,
        mut app_exit,
    } = input;
    if action_ui.mode != ActionMenuMode::Closed {
        if keys.get_just_pressed().next().is_some() {
            map_clicks.clear();
        }
        if keys.just_pressed(KeyCode::Escape) {
            back_action_menu(&mut action_ui);
        }
        return;
    }
    let injected_input = injected.0.take();
    let space_pressed = keys.just_pressed(KeyCode::Space) || injected_input == Some(' ');
    let escape_pressed = keys.just_pressed(KeyCode::Escape) || injected_input == Some('\u{1b}');
    let shifted = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let controlled = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let alt_or_super = [
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]
    .into_iter()
    .any(|key| keys.pressed(key));
    let repeated_input = movement_repeat.update(
        &keys,
        time.delta(),
        !shifted
            && !controlled
            && !alt_or_super
            && state.pending.is_none()
            && state.modal.is_none()
            && state.game.end == mrzavec::game::EndState::Playing
            && state.game.player.conditions.asleep_turns == 0,
    );
    if keys.get_just_pressed().next().is_some()
        || repeated_input.is_some()
        || injected_input.is_some()
    {
        map_clicks.clear();
        state.game.cancel_travel();
        state.preserve_message_case = false;
        // The player has now seen this message and is replacing it: this is the
        // only point text enters the log.
        if let Some(shown) = state.visible_message.take() {
            message_log.record(&shown);
        }
    }
    if state.pending.is_none()
        && state.modal.is_none()
        && state.game.end == mrzavec::game::EndState::Playing
        && state.game.player.conditions.asleep_turns > 0
    {
        while state.game.end == mrzavec::game::EndState::Playing
            && state.game.player.conditions.asleep_turns > 0
        {
            state.game.execute(Command::Rest);
        }
        return;
    }
    if state.game.end != mrzavec::game::EndState::Playing && state.score_recorded && escape_pressed
    {
        request_application_exit(&mut app_exit);
        return;
    }
    if matches!(
        state.pending,
        Some(Pending::MagicDetection | Pending::FoodDetection)
    ) && space_pressed
    {
        state.pending = None;
        state.modal = None;
        if show_pending_call(&mut state) {
            return;
        }
        continue_counted_command(&mut state);
        return;
    }
    if state.pending == Some(Pending::Help) {
        if escape_pressed {
            state.pending = None;
            state.modal = None;
        } else if space_pressed && state.modal.as_ref().is_some_and(modal_has_next_page) {
            state.modal.as_mut().unwrap().offset += MODAL_PAGE_ROWS;
        }
        return;
    }
    if let Some(pending) = state.pending.filter(|pending| is_item_selection(*pending))
        && space_pressed
    {
        if state.modal.as_ref().is_some_and(modal_has_next_page) {
            state.modal.as_mut().unwrap().offset += MODAL_PAGE_ROWS;
        } else {
            retry_invalid_item(&mut state, pending, ' ');
        }
        return;
    }
    if state.pending == Some(Pending::DiscoveryMore) && space_pressed {
        if state.modal.as_ref().is_some_and(modal_has_next_page) {
            state.modal.as_mut().unwrap().offset += MODAL_PAGE_ROWS;
        } else {
            state.pending = None;
            state.modal = None;
            state.game.message_without_recall("");
        }
        return;
    }
    if matches!(
        state.pending,
        Some(Pending::SlowDiscoveryPrompt | Pending::SlowDiscovery(_))
    ) && space_pressed
    {
        let next = match state.pending {
            Some(Pending::SlowDiscoveryPrompt) => 0,
            Some(Pending::SlowDiscovery(index)) => index + 1,
            _ => unreachable!(),
        };
        if next + 1 < state.slow_discovery_lines.len() {
            let line = state.slow_discovery_lines[next].clone();
            state.game.remember_message(&line);
            state.pending = Some(Pending::SlowDiscovery(next));
            state.modal = Some(Modal::full_screen(format!(
                "{}  --Dalje--",
                message_display_text(&line)
            )));
        } else {
            if let Some(last) = state.slow_discovery_lines.last().cloned() {
                state.game.remember_message(last);
            }
            state.slow_discovery_lines.clear();
            state.pending = None;
            state.modal = None;
            state.game.message_without_recall("");
        }
        return;
    }
    if space_pressed
        && let Some(modal) = &state.modal
        && modal.presentation == ModalPresentation::FullScreen
    {
        if modal_has_next_page(modal) {
            state.modal.as_mut().unwrap().offset += MODAL_PAGE_ROWS;
            return;
        }
        if modal.offset > 0 || state.game.end != mrzavec::game::EndState::Playing {
            if state.game.end == mrzavec::game::EndState::Dead {
                let seed = fresh_restart_seed(state.game.dungeon_number);
                restart_after_death(&mut state, seed);
            } else if state.game.end != mrzavec::game::EndState::Playing {
                request_application_exit(&mut app_exit);
            } else {
                state.modal = None;
                state.pending = None;
            }
            return;
        }
    }
    if state.game.end != mrzavec::game::EndState::Playing && state.score_recorded {
        return;
    }
    if state.pending == Some(Pending::More) {
        if space_pressed || escape_pressed {
            state.pending = None;
            state.modal = None;
        }
        return;
    }
    if matches!(state.pending, Some(Pending::Options(_))) && escape_pressed {
        finish_options(&mut state);
        return;
    }
    if escape_pressed {
        if state.game.end != mrzavec::game::EndState::Playing {
            request_application_exit(&mut app_exit);
            return;
        }
        if matches!(
            state.pending,
            Some(Pending::PutRingHand(_) | Pending::RemoveRingHand)
        ) {
            state
                .game
                .finish_action(mrzavec::command::CommandResult::TURN);
        }
        if state.pending == Some(Pending::Password) {
            state.game.message("žalj");
            state.pending = None;
            state.modal = None;
            return;
        }
        if let Some(Pending::WizardCreateWhich(kind)) = state.pending {
            resolve_wizard_which(&mut state, kind, 0);
            return;
        }
        if let Some(Pending::WizardCreateBlessing(kind, which)) = state.pending {
            state.game.wizard_create_blessed(kind, which, '\u{1b}');
            state.pending = None;
            state.modal = None;
            continue_counted_command(&mut state);
            return;
        }
        if state.pending == Some(Pending::WizardCreateGold) {
            state.game.wizard_create_gold(0);
            state.pending = None;
            state.modal = None;
            continue_counted_command(&mut state);
            return;
        }
        if state.pending == Some(Pending::WizardCreateType) {
            state.game.wizard_create_bizarre('\u{1b}');
            state.pending = None;
            state.modal = None;
            continue_counted_command(&mut state);
            return;
        }
        if state.pending.is_some_and(prompt_resets_last) {
            state.game.reset_last_command();
        }
        if state.pending.is_some_and(prompt_clears_recall_on_escape) {
            state.game.remember_message("");
        }
        let continue_count = state.counted_command.is_some() && state.pending.is_some();
        state.modal = None;
        state.pending = None;
        if continue_count {
            continue_counted_command(&mut state);
        } else {
            state.counted_command = None;
        }
        return;
    }
    if let Some(Pending::SlowInventory(index)) = state.pending
        && space_pressed
    {
        let next = index + 1;
        let pack_len = state
            .game
            .player
            .inventory
            .iter()
            .filter(|item| item.in_pack)
            .count();
        if next + 1 < pack_len {
            state.pending = Some(Pending::SlowInventory(next));
            state.modal = Some(Modal::full_screen(slow_inventory_line(&state.game, next)));
        } else if next < pack_len {
            let line = inventory_line(&state.game, next);
            state.game.message(line);
            state.pending = None;
            state.modal = None;
        } else {
            state.pending = None;
            state.modal = None;
        }
        return;
    }
    if let Some(Pending::Options(index)) = state.pending {
        if keys.just_pressed(KeyCode::Enter) {
            if index >= 7 {
                let input = std::mem::take(&mut state.input_buffer);
                set_string_option(&mut state.game, index, &input);
            }
            advance_option(&mut state, index);
            return;
        }
        if keys.just_pressed(KeyCode::Backspace) {
            if index >= 7 {
                state.input_buffer.pop();
                state.modal = Some(Modal::full_screen(options_text(
                    &state.game,
                    Some(index),
                    Some(&state.input_buffer),
                    None,
                )));
            } else {
                let error = if index == 6 {
                    "(O, S ili C)"
                } else {
                    "(T ili F)"
                };
                state.modal = Some(Modal::full_screen(options_text(
                    &state.game,
                    Some(index),
                    None,
                    Some(error),
                )));
            }
            return;
        }
    }
    if let Some(
        pending @ (Pending::CallText(_)
        | Pending::AutoCall
        | Pending::Password
        | Pending::StartupPassword
        | Pending::SaveFileText
        | Pending::WizardCreateGold),
    ) = state.pending
    {
        if keys.just_pressed(KeyCode::Enter) {
            let input = std::mem::take(&mut state.input_buffer);
            match pending {
                Pending::CallText(id) => {
                    state.game.call_item(id, input);
                }
                Pending::AutoCall => state.game.finish_pending_call(input),
                Pending::Password | Pending::StartupPassword => {
                    if wizard_password_matches(&input) {
                        if pending == Pending::StartupPassword
                            && let Some(seed) = startup_wizard_seed()
                        {
                            state.game = Game::new(seed);
                        }
                        if pending == Pending::StartupPassword {
                            state.game.set_startup_wizard()
                        } else {
                            state.game.set_wizard(true)
                        }
                    } else if pending == Pending::Password {
                        state.game.message("žalj")
                    }
                }
                Pending::SaveFileText => {
                    if input.is_empty() {
                        state.modal =
                            Some(remembered_inline_prompt(&mut state, "imę ⟨n:fajl:gen⟩: "));
                        return;
                    }
                    state.game.options.save_file = mrzavec::game::normalize_option_string(&input);
                    if save_exists(&state.game).unwrap_or(false) {
                        state.pending = Some(Pending::SaveOverwrite);
                        state.modal = Some(remembered_inline_prompt(
                            &mut state,
                            "Fajl uže jest.  ⟨v2:hotěti:U⟩ li prěpisati jego?",
                        ));
                    } else {
                        save_and_maybe_exit(&mut state, &mut app_exit);
                    }
                    return;
                }
                Pending::WizardCreateGold => {
                    state.game.wizard_create_gold(parse_c_integer(&input));
                }
                _ => unreachable!(),
            }
            state.pending = None;
            state.modal = None;
            if matches!(pending, Pending::AutoCall | Pending::WizardCreateGold) {
                continue_counted_command(&mut state);
            }
            return;
        }
        if keys.just_pressed(KeyCode::Backspace) {
            state.input_buffer.pop();
            state.modal = Some(Modal::inline_prompt(match pending {
                Pending::Password | Pending::StartupPassword => password_prompt(pending),
                Pending::CallText(_) | Pending::AutoCall => {
                    format!("{}{}", call_prompt(&state.game), state.input_buffer)
                }
                Pending::SaveFileText => {
                    format!("{}{}", speak("imę ⟨n:fajl:gen⟩: "), state.input_buffer)
                }
                Pending::WizardCreateGold => format!("koliko?{}", state.input_buffer),
                _ => unreachable!(),
            }));
            return;
        }
    }
    let control = if controlled {
        [
            (KeyCode::KeyH, '\u{8}'),
            (KeyCode::KeyJ, '\u{a}'),
            (KeyCode::KeyK, '\u{b}'),
            (KeyCode::KeyL, '\u{c}'),
            (KeyCode::KeyY, '\u{19}'),
            (KeyCode::KeyU, '\u{15}'),
            (KeyCode::KeyB, '\u{2}'),
            (KeyCode::KeyN, '\u{e}'),
            (KeyCode::KeyG, '\u{7}'),
            (KeyCode::KeyW, '\u{17}'),
            (KeyCode::KeyD, '\u{4}'),
            (KeyCode::KeyA, '\u{1}'),
            (KeyCode::KeyF, '\u{6}'),
            (KeyCode::KeyT, '\u{14}'),
            (KeyCode::KeyE, '\u{5}'),
            (KeyCode::KeyQ, '\u{11}'),
            (KeyCode::KeyX, '\u{18}'),
            (KeyCode::KeyI, '\u{9}'),
            (KeyCode::KeyP, '\u{10}'),
            (KeyCode::KeyR, '\u{12}'),
            (KeyCode::KeyZ, '\u{1a}'),
        ]
        .into_iter()
        .find_map(|(key, ch)| keys.just_pressed(key).then_some(ch))
    } else {
        None
    };
    let special = injected_input.or(control).or_else(|| {
        if keys.just_pressed(KeyCode::Period) {
            Some(if shifted { '>' } else { '.' })
        } else if keys.just_pressed(KeyCode::Comma) {
            Some(if shifted { '<' } else { ',' })
        } else if keys.just_pressed(KeyCode::Slash) {
            Some(if shifted { '?' } else { '/' })
        } else if keys.just_pressed(KeyCode::Digit6) && shifted {
            Some('^')
        } else if keys.just_pressed(KeyCode::Digit0) && shifted {
            Some(')')
        } else if keys.just_pressed(KeyCode::BracketRight) {
            Some(']')
        } else if keys.just_pressed(KeyCode::Equal) {
            Some(if shifted { '+' } else { '=' })
        } else if keys.just_pressed(KeyCode::Backslash) && shifted {
            Some('|')
        } else if keys.just_pressed(KeyCode::Digit4) && shifted {
            Some('$')
        } else if keys.just_pressed(KeyCode::Backquote) && shifted {
            Some('~')
        } else if keys.just_pressed(KeyCode::Digit8) && shifted {
            Some('*')
        } else if keys.just_pressed(KeyCode::Digit5) && shifted {
            Some('%')
        } else if keys.just_pressed(KeyCode::Digit3) && shifted {
            Some('#')
        } else if keys.just_pressed(KeyCode::Minus) {
            Some(if shifted { '_' } else { '-' })
        } else if keys.just_pressed(KeyCode::Space) {
            Some(' ')
        } else if keys.just_pressed(KeyCode::Digit1) && shifted {
            Some('!')
        } else if keys.just_pressed(KeyCode::Semicolon) && shifted {
            Some(':')
        } else if keys.just_pressed(KeyCode::Digit2) && shifted {
            Some('@')
        } else if !shifted {
            [
                (KeyCode::Digit0, '0'),
                (KeyCode::Digit1, '1'),
                (KeyCode::Digit2, '2'),
                (KeyCode::Digit3, '3'),
                (KeyCode::Digit4, '4'),
                (KeyCode::Digit5, '5'),
                (KeyCode::Digit6, '6'),
                (KeyCode::Digit7, '7'),
                (KeyCode::Digit8, '8'),
                (KeyCode::Digit9, '9'),
            ]
            .into_iter()
            .find_map(|(key, ch)| keys.just_pressed(key).then_some(ch))
        } else {
            None
        }
    });
    let ch = special
        .or_else(|| {
            MOVEMENT_KEYS
                .into_iter()
                .chain([
                    (KeyCode::KeyS, 's'),
                    (KeyCode::KeyI, 'i'),
                    (KeyCode::KeyQ, 'q'),
                    (KeyCode::KeyR, 'r'),
                    (KeyCode::KeyE, 'e'),
                    (KeyCode::KeyW, 'w'),
                    (KeyCode::KeyT, 't'),
                    (KeyCode::KeyP, 'p'),
                    (KeyCode::KeyD, 'd'),
                    (KeyCode::KeyZ, 'z'),
                    (KeyCode::KeyF, 'f'),
                    (KeyCode::KeyM, 'm'),
                    (KeyCode::KeyA, 'a'),
                    (KeyCode::KeyC, 'c'),
                    (KeyCode::KeyG, 'g'),
                    (KeyCode::KeyO, 'o'),
                    (KeyCode::KeyV, 'v'),
                    (KeyCode::KeyX, 'x'),
                ])
                .find_map(|(k, c)| keys.just_pressed(k).then_some(c))
        })
        .or(repeated_input);
    let Some(mut ch) = ch else { return };
    if injected_input.is_none() && shifted && ch.is_ascii_alphabetic() {
        ch = ch.to_ascii_uppercase()
    }
    if state.game.player.conditions.asleep_turns > 0 {
        state.pending = None;
        state.modal = None;
        state.count_prefix.clear();
        state.counted_command = None;
        state.game.execute(Command::Rest);
        return;
    }
    if let Some(pending) = state.pending {
        if matches!(pending, Pending::SaveConfirm | Pending::SaveOverwrite) {
            match (pending, ch.to_ascii_lowercase()) {
                (Pending::SaveConfirm, 'y') | (Pending::SaveOverwrite, 'y') => {
                    save_and_maybe_exit(&mut state, &mut app_exit);
                }
                (Pending::SaveConfirm, 'n') => {
                    state.input_buffer.clear();
                    state.pending = Some(Pending::SaveFileText);
                    state.modal = Some(remembered_inline_prompt(&mut state, "imę ⟨n:fajl:gen⟩: "));
                }
                (Pending::SaveOverwrite, 'n') => {
                    state.pending = Some(Pending::SaveConfirm);
                    let prompt = save_confirmation(&state.game);
                    state.modal = Some(remembered_inline_prompt(&mut state, prompt));
                }
                _ => {
                    let error = if pending == Pending::SaveConfirm {
                        "prošų, ⟨vim:odgovoriti⟩ Y ili N"
                    } else {
                        "Prošų, ⟨vim:odgovoriti⟩ Y ili N"
                    };
                    state.game.message(error);
                    let prompt = if pending == Pending::SaveConfirm {
                        save_confirmation(&state.game)
                    } else {
                        "Fajl uže jest.  ⟨v2:hotěti:U⟩ li prěpisati jego?".into()
                    };
                    state.game.remember_message(&prompt);
                    state.modal = Some(Modal::inline_prompt(message_display_text(&prompt)));
                }
            }
            return;
        }
        if pending == Pending::QuitConfirm {
            resolve_quit_confirmation(&mut state, ch);
            return;
        }
        if let Pending::PutRingHand(id) = pending {
            let hand = match ch.to_ascii_lowercase() {
                'l' => Some(0),
                'r' => Some(1),
                _ => None,
            };
            if let Some(hand) = hand {
                state.game.last_hand = Some(hand);
                let result = state.game.put_on_ring(id, hand);
                state.game.finish_action(result);
                state.pending = None;
                state.modal = None;
            } else {
                retry_ring_hand(&mut state);
            }
            return;
        }
        if pending == Pending::RemoveRingHand {
            let hand = match ch.to_ascii_lowercase() {
                'l' => Some(0),
                'r' => Some(1),
                _ => None,
            };
            if let Some(hand) = hand {
                state.game.last_hand = Some(hand);
                let result = state.game.remove_ring(hand);
                state.game.finish_action(result);
                state.pending = None;
                state.modal = None;
            } else {
                retry_ring_hand(&mut state);
            }
            return;
        }
        if pending == Pending::IdentifyGlyph {
            state.pending = None;
            let text = identify_glyph_text(ch);
            state.game.message(text);
            state.modal = None;
            return;
        }
        if pending == Pending::Discoveries {
            if matches!(ch, '!' | '?' | '=' | '/' | '*') {
                start_discoveries(&mut state, ch);
            } else {
                let error = if state.game.options.terse {
                    "Ne vid"
                } else {
                    "Prošų, ⟨vim:pisati⟩ jedin iz !?=/ (ESCAPE za izhod)"
                };
                state.game.message(error);
                let prompt = discoveries_prompt(&state.game);
                state.game.remember_message(&prompt);
                state.modal = Some(Modal::inline_prompt(message_display_text(&prompt)));
            }
            return;
        }
        if pending == Pending::PickyInventory {
            state.pending = None;
            state.modal = None;
            if let Some(index) = state.game.inventory_index_for_letter(ch) {
                let item = &state.game.player.inventory[index];
                let message = format!("{ch}) {}", state.game.inventory_name(item, false));
                state.game.message(message);
            } else {
                state
                    .game
                    .message(format!("'{}' ne jest v ⟨n:torba:loc⟩", control_label(ch)));
            }
            continue_counted_command(&mut state);
            return;
        }
        if pending == Pending::WizardListType {
            state.game.remember_message("");
            state.modal = wizard_probability_text(ch).map(Modal::full_screen);
            state.pending = state.modal.is_some().then_some(Pending::More);
            return;
        }
        if pending == Pending::WizardCreateType {
            if let Some(kind) = match ch {
                '!' => Some(ItemKind::Potion),
                '?' => Some(ItemKind::Scroll),
                ')' => Some(ItemKind::Weapon),
                ']' => Some(ItemKind::Armor),
                '=' => Some(ItemKind::Ring),
                '/' => Some(ItemKind::Stick),
                ':' => Some(ItemKind::Food),
                ',' => Some(ItemKind::Amulet),
                '*' => Some(ItemKind::Gold),
                _ => None,
            } {
                if kind == ItemKind::Gold {
                    state.input_buffer.clear();
                    state.pending = Some(Pending::WizardCreateGold);
                    state.modal = Some(remembered_inline_prompt(&mut state, "koliko?"));
                } else if matches!(kind, ItemKind::Food | ItemKind::Amulet) {
                    state.game.wizard_create(kind, 0);
                    state.pending = None;
                    state.modal = None;
                    continue_counted_command(&mut state);
                } else {
                    state.pending = Some(Pending::WizardCreateWhich(kind));
                    let prompt = wizard_which_prompt(kind);
                    state.modal = Some(remembered_inline_prompt(&mut state, prompt));
                }
            } else {
                state.game.wizard_create_bizarre(ch);
                state.pending = None;
                state.modal = None;
                continue_counted_command(&mut state);
            }
            return;
        }
        if let Pending::WizardCreateWhich(kind) = pending {
            let which = if ch.is_ascii_digit() {
                ch as u8 - b'0'
            } else if ch.is_ascii_lowercase() {
                ch as u8 - b'a' + 10
            } else {
                0
            };
            resolve_wizard_which(&mut state, kind, which);
            return;
        }
        if let Pending::WizardCreateBlessing(kind, which) = pending {
            state
                .game
                .wizard_create_blessed(kind, which, ch.to_ascii_lowercase());
            state.pending = None;
            state.modal = None;
            continue_counted_command(&mut state);
            return;
        }
        if let Pending::Options(index) = pending {
            if index < 6 {
                match ch {
                    't' | 'T' => set_boolean_option(&mut state.game, index, true),
                    'f' | 'F' => set_boolean_option(&mut state.game, index, false),
                    '-' => {
                        if index > 0 {
                            show_option(&mut state, index - 1);
                        }
                        return;
                    }
                    _ => {
                        state.modal = Some(Modal::full_screen(options_text(
                            &state.game,
                            Some(index),
                            None,
                            Some("(T ili F)"),
                        )));
                        return;
                    }
                }
                advance_option(&mut state, index);
                return;
            }
            if index == 6 {
                state.game.options.inventory_style = match ch {
                    'o' | 'O' => mrzavec::game::InventoryStyle::Overwrite,
                    's' | 'S' => mrzavec::game::InventoryStyle::Slow,
                    'c' | 'C' => mrzavec::game::InventoryStyle::Clear,
                    '-' => {
                        show_option(&mut state, index - 1);
                        return;
                    }
                    _ => {
                        state.modal = Some(Modal::full_screen(options_text(
                            &state.game,
                            Some(index),
                            None,
                            Some("(O, S ili C)"),
                        )));
                        return;
                    }
                };
                advance_option(&mut state, index);
                return;
            }
            if ch == '-' && state.input_buffer.is_empty() {
                show_option(&mut state, index - 1);
                return;
            }
            if ch == '\u{15}' {
                state.input_buffer.clear();
            } else if matches!(ch, '\u{8}' | '\u{7f}') {
                state.input_buffer.pop();
            } else if state.input_buffer.is_empty() && ch == '~' {
                state.input_buffer = option_home_directory();
            } else if !ch.is_control() && state.input_buffer.len() < 50 {
                state.input_buffer.push(ch);
            } else {
                return;
            }
            if state.input_buffer.len() > 50 {
                state.input_buffer.truncate(50);
            }
            state.modal = Some(Modal::full_screen(options_text(
                &state.game,
                Some(index),
                Some(&state.input_buffer),
                None,
            )));
            return;
        }
        if matches!(
            pending,
            Pending::CallText(_)
                | Pending::AutoCall
                | Pending::Password
                | Pending::StartupPassword
                | Pending::SaveFileText
                | Pending::WizardCreateGold
        ) {
            if !ch.is_control() && state.input_buffer.len() < 50 {
                state.input_buffer.push(ch);
                state.modal = Some(Modal::inline_prompt(match pending {
                    Pending::StartupPassword => password_prompt(pending),
                    Pending::Password => message_display_text(&password_prompt(pending)),
                    Pending::CallText(_) | Pending::AutoCall => {
                        format!(
                            "{}{}",
                            message_display_text(&call_prompt(&state.game)),
                            state.input_buffer
                        )
                    }
                    Pending::SaveFileText => {
                        format!("{}{}", speak("Imę ⟨n:fajl:gen⟩: "), state.input_buffer)
                    }
                    Pending::WizardCreateGold => format!("Koliko?{}", state.input_buffer),
                    _ => unreachable!(),
                }));
            }
            return;
        }
        if matches!(
            pending,
            Pending::ThrowDirection(_)
                | Pending::ZapDirection(_)
                | Pending::FightDirection(_)
                | Pending::MoveDirection
                | Pending::TrapDirection
        ) {
            if let Command::Move(direction) = parse(ch.to_ascii_lowercase()) {
                state.game.remember_message("");
                let result = match pending {
                    Pending::ThrowDirection(id) => {
                        state.game.last_direction = Some(direction);
                        state.game.throw_item(id, direction)
                    }
                    Pending::ZapDirection(id) => {
                        state.game.last_direction = Some(direction);
                        state.game.zap(id, direction)
                    }
                    Pending::FightDirection(kamikaze) => {
                        state.game.last_direction = Some(direction);
                        state.game.fight_direction(direction, kamikaze)
                    }
                    Pending::MoveDirection => {
                        state.game.last_direction = Some(direction);
                        state.game.move_without_pickup(direction)
                    }
                    Pending::TrapDirection => {
                        state.game.last_direction = Some(direction);
                        state.game.identify_trap(direction)
                    }
                    _ => unreachable!(),
                };
                state.game.finish_action(result);
                state.pending = None;
                state.modal = None;
                continue_counted_command(&mut state);
            }
            return;
        }
        if is_item_selection(pending) && !ch.is_ascii_lowercase() {
            retry_invalid_item(&mut state, pending, ch);
            return;
        }
        if ch.is_ascii_lowercase() {
            let Some(index) = state.game.inventory_index_for_letter(ch) else {
                if is_item_selection(pending) {
                    retry_invalid_item(&mut state, pending, ch);
                }
                return;
            };
            if let Some(item) = state.game.player.inventory.get(index)
                && item.in_pack
                && item_matches_selection(&state.game, pending, item.kind)
            {
                let id = item.id;
                state.game.remember_message("");
                let magic_detection = pending == Pending::Quaff
                    && state.game.player.inventory.iter().any(|item| {
                        item.id == id && item.kind == ItemKind::Potion && item.which == 7
                    });
                let food_detection = pending == Pending::Read
                    && state.game.player.inventory.iter().any(|item| {
                        item.id == id && item.kind == ItemKind::Scroll && item.which == 11
                    });
                state.game.last_item = Some(id);
                let result = match pending {
                    Pending::Quaff => state.game.quaff(id),
                    Pending::Read => state.game.read_scroll(id),
                    Pending::Eat => state.game.eat(id),
                    Pending::Wield => state.game.wield(id),
                    Pending::Wear => state.game.wear(id),
                    Pending::PutRing => {
                        if !state
                            .game
                            .player
                            .inventory
                            .iter()
                            .any(|item| item.id == id && item.kind == ItemKind::Ring)
                        {
                            state.game.put_on_ring(id, 0)
                        } else {
                            let [left, right] = state.game.player.rings;
                            if left.is_some() && right.is_some() {
                                let terse = state.game.options.terse;
                                state.game.message(if terse {
                                    "uže ⟨v2:nositi⟩ dva ⟨n:pŕstenj:nom:pl⟩"
                                } else {
                                    "uže ⟨v2:imati⟩ pŕstenj na ⟨a:každy:rųka:loc⟩ ⟨n:rųka:loc⟩"
                                });
                                mrzavec::command::CommandResult::TURN
                            } else {
                                if left.is_none() && right.is_none() {
                                    state.pending = Some(Pending::PutRingHand(id));
                                    let prompt = ring_hand_prompt(&state.game);
                                    state.game.remember_message(&prompt);
                                    state.modal =
                                        Some(Modal::inline_prompt(message_display_text(&prompt)));
                                    return;
                                }
                                let hand = usize::from(left.is_some());
                                state.game.last_hand = Some(hand);
                                state.game.put_on_ring(id, hand)
                            }
                        }
                    }
                    Pending::Drop => state.game.drop_item(id),
                    Pending::Identify => state.game.identify_item(id),
                    Pending::WizardCharge => {
                        state.game.wizard_charge(id);
                        mrzavec::command::CommandResult::FREE
                    }
                    Pending::CallSelect => {
                        begin_manual_call(&mut state, id);
                        return;
                    }
                    Pending::ThrowSelect => {
                        state.modal = direction_prompt(&mut state, Pending::ThrowDirection(id));
                        return;
                    }
                    Pending::ZapSelect => {
                        state.modal = direction_prompt(&mut state, Pending::ZapDirection(id));
                        return;
                    }
                    Pending::ThrowDirection(_) | Pending::ZapDirection(_) => unreachable!(),
                    Pending::FightDirection(_)
                    | Pending::MoveDirection
                    | Pending::TrapDirection => {
                        unreachable!()
                    }
                    Pending::CallText(_) => unreachable!(),
                    Pending::AutoCall => unreachable!(),
                    Pending::Options(_) => unreachable!(),
                    Pending::MagicDetection | Pending::FoodDetection => unreachable!(),
                    Pending::Password | Pending::StartupPassword => unreachable!(),
                    Pending::QuitConfirm => unreachable!(),
                    Pending::SaveConfirm
                    | Pending::SaveFileText
                    | Pending::SaveOverwrite
                    | Pending::WizardCreateGold => {
                        unreachable!()
                    }
                    Pending::PutRingHand(_) => unreachable!(),
                    Pending::RemoveRingHand => unreachable!(),
                    Pending::WizardCreateType
                    | Pending::WizardCreateWhich(_)
                    | Pending::WizardCreateBlessing(_, _) => unreachable!(),
                    Pending::Help
                    | Pending::IdentifyGlyph
                    | Pending::Discoveries
                    | Pending::WizardListType
                    | Pending::PickyInventory
                    | Pending::SlowInventory(_)
                    | Pending::DiscoveryMore
                    | Pending::SlowDiscoveryPrompt
                    | Pending::SlowDiscovery(_)
                    | Pending::More => unreachable!(),
                };
                state.game.finish_action(result);
                if magic_detection && !state.game.magic_positions().is_empty() {
                    state.pending = Some(Pending::MagicDetection);
                    state.modal = Some(Modal::full_screen(magic_detection_text(&state.game)));
                    return;
                }
                if food_detection && !state.game.food_positions().is_empty() {
                    state.pending = Some(Pending::FoodDetection);
                    state.modal = Some(Modal::full_screen(food_detection_text(&state.game)));
                    return;
                }
                if state.game.pending_identification.is_some()
                    && show_pending_identification(&mut state)
                {
                    return;
                }
                if show_pending_call(&mut state) {
                    return;
                }
            } else if is_item_selection(pending) {
                retry_invalid_item(&mut state, pending, ch);
                return;
            }
            state.pending = None;
            state.modal = None;
            continue_counted_command(&mut state);
        }
        return;
    }
    if ch.is_ascii_digit() {
        if state.count_prefix.len() < 3 {
            state.count_prefix.push(ch);
            let value = state.count_prefix.parse::<u16>().unwrap_or(0).min(255);
            state.count_prefix = value.to_string();
        }
        return;
    }
    let requested_repeats = state.count_prefix.parse::<u16>().unwrap_or(1).clamp(1, 255);
    let repeats = if countable_command(ch) {
        requested_repeats
    } else {
        1
    };
    state.count_prefix.clear();
    let parsed = parse(ch);
    let repeated = parsed == Command::Repeat;
    let command = if repeated {
        let Some(last) = state.game.last_command else {
            state.game.message("ješče ne jest ⟨n:komanda:gen⟩");
            return;
        };
        parse(last)
    } else {
        parsed
    };
    let effective_repeats =
        if repeats > 1 && matches!(command, Command::Wizard(_)) && !state.game.wizard {
            1
        } else {
            repeats
        };
    if repeats == 1 && ch != 'a' && !matches!(command, Command::Cancel) {
        state.game.remember_command(ch);
    }
    if repeated {
        let mut handled = false;
        for _ in 0..repeats {
            if !repeat_selected_command(&mut state, command) {
                break;
            }
            handled = true;
            if state.game.end != mrzavec::game::EndState::Playing {
                break;
            }
        }
        if handled {
            return;
        }
    }
    if effective_repeats > 1
        && matches!(
            command,
            Command::Quaff
                | Command::Read
                | Command::Throw
                | Command::Zap
                | Command::MoveWithoutPickup
                | Command::PickyInventory
                | Command::Wizard(WizardCommand::Create)
        )
    {
        state.counted_command = Some((command, effective_repeats - 1));
    }
    if command == Command::AutoExplore {
        state.counted_command = None;
        state.game.start_auto_explore();
        return;
    }
    state.game.begin_command();
    if state.game.player.conditions.asleep_turns > 0 {
        state.game.execute_after_begin(command);
        return;
    }
    let modal = match command {
        Command::Inventory => inventory_modal(&mut state),
        Command::PickyInventory => picky_inventory_prompt(&mut state),
        Command::IdentifyObject => {
            state.pending = Some(Pending::IdentifyGlyph);
            Some(remembered_inline_prompt(
                &mut state,
                "čto ⟨v2:hotěti⟩ opoznati? ",
            ))
        }
        Command::Help => {
            state.game.remember_message("");
            state.pending = Some(Pending::Help);
            Some(Modal::full_screen(help_text()))
        }
        Command::Discoveries => {
            state.pending = Some(Pending::Discoveries);
            let prompt = discoveries_prompt(&state.game);
            Some(remembered_inline_prompt(&mut state, prompt))
        }
        Command::Options => {
            state.pending = Some(Pending::Options(0));
            Some(Modal::full_screen(options_text(
                &state.game,
                Some(0),
                None,
                None,
            )))
        }
        Command::Recall => {
            recall_last_message(&mut state.game);
            None
        }
        Command::Version => {
            let message = version_message(&state.game);
            state.game.message(message);
            None
        }
        Command::Shell => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
                if let Err(error) = std::process::Command::new(shell).status() {
                    state
                        .game
                        .message(format!("ne možno otvoriti shell: {error}"));
                }
            }
            #[cfg(target_arch = "wasm32")]
            state
                .game
                .message("shell ne jest dostųpny v ⟨n:prěględka:loc⟩");
            None
        }
        Command::Suspend => {
            state
                .game
                .message("suspend ne jest dostųpny v ⟨a:grafičny:režim:loc⟩ ⟨n:režim:loc⟩");
            None
        }
        Command::Quit => {
            state.pending = Some(Pending::QuitConfirm);
            Some(remembered_inline_prompt(
                &mut state,
                "istinno li ⟨v2:izhoditi⟩?",
            ))
        }
        Command::Save => {
            state.pending = Some(Pending::SaveConfirm);
            let prompt = save_confirmation(&state.game);
            Some(remembered_inline_prompt(&mut state, prompt))
        }
        Command::Quaff => select_action_menu(&mut state, Pending::Quaff, true),
        Command::Read => select_action_menu(&mut state, Pending::Read, true),
        Command::Eat => select_action_menu(&mut state, Pending::Eat, true),
        Command::Wield => {
            let cursed_weapon = state.game.player.weapon.is_some_and(|id| {
                state
                    .game
                    .player
                    .inventory
                    .iter()
                    .any(|item| item.id == id && item.cursed)
            });
            if cursed_weapon {
                state
                    .game
                    .message("ne ⟨v2:mogti⟩.  ⟨v3:izględati:U⟩, že to jest ⟨pp:proklęti:n⟩");
                state
                    .game
                    .finish_action(mrzavec::command::CommandResult::TURN);
                None
            } else {
                select_action_menu(&mut state, Pending::Wield, false)
            }
        }
        Command::Wear => select_action_menu(&mut state, Pending::Wear, true),
        Command::PutOnRing => select_action_menu(&mut state, Pending::PutRing, true),
        Command::Drop => select_action_menu(&mut state, Pending::Drop, true),
        Command::Throw => select_action_menu(&mut state, Pending::ThrowSelect, true),
        Command::Zap => select_action_menu(&mut state, Pending::ZapSelect, true),
        Command::Fight { kamikaze } => {
            direction_prompt(&mut state, Pending::FightDirection(kamikaze))
        }
        Command::MoveWithoutPickup => direction_prompt(&mut state, Pending::MoveDirection),
        Command::IdentifyTrap => direction_prompt(&mut state, Pending::TrapDirection),
        Command::Call => select_action_menu(&mut state, Pending::CallSelect, false),
        Command::ToggleWizard => {
            if state.game.wizard {
                state.game.set_wizard(false);
                None
            } else {
                state.input_buffer.clear();
                state.pending = Some(Pending::Password);
                Some(remembered_inline_prompt(
                    &mut state,
                    "parola ⟨n:čarovnik:gen:U⟩: ",
                ))
            }
        }
        Command::RemoveRing => match state.game.player.rings {
            [None, None] => {
                let terse = state.game.options.terse;
                state.game.message(if terse {
                    "ne jest ⟨n:pŕstenj:gen⟩"
                } else {
                    "ne ⟨v2:nositi⟩ ⟨nikaky:gen⟩ ⟨n:pŕstenj:gen⟩"
                });
                state
                    .game
                    .finish_action(mrzavec::command::CommandResult::TURN);
                None
            }
            [Some(_), Some(_)] => {
                state.pending = Some(Pending::RemoveRingHand);
                let prompt = ring_hand_prompt(&state.game);
                state.game.remember_message(&prompt);
                Some(Modal::inline_prompt(message_display_text(&prompt)))
            }
            [Some(_), None] => {
                let result = state.game.remove_ring(0);
                state.game.finish_action(result);
                None
            }
            [None, Some(_)] => {
                let result = state.game.remove_ring(1);
                state.game.finish_action(result);
                None
            }
        },
        Command::CurrentWeapon => {
            let message =
                current_message(&state.game, state.game.player.weapon, "⟨v2:dŕžati⟩", None);
            state.game.message(message);
            None
        }
        Command::CurrentArmor => {
            let message =
                current_message(&state.game, state.game.player.armor, "⟨v2:nositi⟩", None);
            state.game.message(message);
            None
        }
        Command::CurrentRings => {
            for (id, verbose_where, terse_where) in [
                (
                    state.game.player.rings[0],
                    "na ⟨a:lěvy:rųka:loc⟩ ⟨n:rųka:loc⟩",
                    "(L)",
                ),
                (
                    state.game.player.rings[1],
                    "na ⟨a:pravy:rųka:loc⟩ ⟨n:rųka:loc⟩",
                    "(R)",
                ),
            ] {
                let location = if state.game.options.terse {
                    terse_where
                } else {
                    verbose_where
                };
                let message = current_message(&state.game, id, "⟨v2:nositi⟩", Some(location));
                state.game.message(message);
            }
            None
        }
        Command::CurrentStats => {
            let message = status_text(&state.game);
            state.game.message(message);
            None
        }
        Command::Wizard(WizardCommand::GroundInventory) if state.game.wizard => {
            let modal = ground_inventory_modal(&mut state);
            if modal.is_some() {
                state.pending = Some(Pending::More);
            }
            modal
        }
        Command::Wizard(WizardCommand::List) if state.game.wizard => {
            state.pending = Some(Pending::WizardListType);
            let prompt = wizard_list_prompt(&state.game);
            Some(remembered_inline_prompt(&mut state, prompt))
        }
        Command::Wizard(WizardCommand::Map) if state.game.wizard => {
            state.pending = Some(Pending::More);
            Some(Modal::full_screen(wizard_map_text(&state.game)))
        }
        Command::Wizard(WizardCommand::Identify) if state.game.wizard => {
            wizard_identify_prompt(&mut state)
        }
        Command::Wizard(WizardCommand::Charge) if state.game.wizard => {
            wizard_charge_prompt(&mut state)
        }
        Command::Wizard(WizardCommand::Create) if state.game.wizard => {
            state.pending = Some(Pending::WizardCreateType);
            Some(remembered_inline_prompt(
                &mut state,
                "vid ⟨n:prědmet:gen⟩: ",
            ))
        }
        _ => None,
    };
    state.modal = modal;
    if !matches!(command, Command::Quit | Command::Save) {
        state.game.execute_after_begin(command);
        if state.pending.is_none() && state.counted_command.is_none() {
            for iteration in 1..effective_repeats {
                if iteration + 1 == effective_repeats && ch != 'a' {
                    state.game.remember_command(ch);
                }
                state.game.execute(command);
                if state.game.end != mrzavec::game::EndState::Playing {
                    break;
                }
            }
        } else if state.pending.is_none()
            && state.modal.is_none()
            && state.counted_command.is_some()
        {
            continue_counted_command(&mut state);
        }
    }
}

fn countable_command(ch: char) -> bool {
    matches!(
        ch,
        '\u{2}'
            | '\u{8}'
            | '\u{a}'
            | '\u{b}'
            | '\u{c}'
            | '\u{e}'
            | '\u{15}'
            | '\u{19}'
            | '\u{1a}'
            | '.'
            | 'a'
            | 'b'
            | 'h'
            | 'j'
            | 'k'
            | 'l'
            | 'm'
            | 'n'
            | 'q'
            | 'r'
            | 's'
            | 't'
            | 'u'
            | 'y'
            | 'z'
            | 'B'
            | 'C'
            | 'H'
            | 'I'
            | 'J'
            | 'K'
            | 'L'
            | 'N'
            | 'U'
            | 'Y'
            | '\u{1}'
            | '\u{4}'
    )
}

fn prompt_resets_last(pending: Pending) -> bool {
    matches!(
        pending,
        Pending::Quaff
            | Pending::Read
            | Pending::Eat
            | Pending::Wield
            | Pending::Wear
            | Pending::PutRing
            | Pending::Drop
            | Pending::ThrowSelect
            | Pending::ZapSelect
            | Pending::ThrowDirection(_)
            | Pending::ZapDirection(_)
            | Pending::FightDirection(_)
            | Pending::MoveDirection
            | Pending::TrapDirection
            | Pending::Identify
            | Pending::CallSelect
            | Pending::WizardCharge
    )
}

fn prompt_clears_recall_on_escape(pending: Pending) -> bool {
    prompt_resets_last(pending)
        || matches!(
            pending,
            Pending::IdentifyGlyph
                | Pending::Discoveries
                | Pending::PickyInventory
                | Pending::CallText(_)
                | Pending::AutoCall
                | Pending::SaveConfirm
                | Pending::SaveFileText
                | Pending::SaveOverwrite
                | Pending::WizardListType
        )
}

fn counted_command_char(command: Command) -> Option<char> {
    match command {
        Command::Quaff => Some('q'),
        Command::Read => Some('r'),
        Command::Throw => Some('t'),
        Command::Zap => Some('z'),
        Command::MoveWithoutPickup => Some('m'),
        Command::PickyInventory => Some('I'),
        Command::Wizard(WizardCommand::Create) => Some('C'),
        _ => None,
    }
}

fn resolve_quit_confirmation(state: &mut State, ch: char) {
    if matches!(ch, 'y' | 'Y') {
        state.game.end = mrzavec::game::EndState::Quit;
    } else {
        state.pending = None;
        state.modal = None;
    }
}

fn save_confirmation(game: &Game) -> String {
    format!("shråniti fajl ({})? ", game.options.save_file)
}

#[cfg(not(target_arch = "wasm32"))]
fn save_exists(game: &Game) -> Result<bool, String> {
    Ok(std::path::Path::new(&game.options.save_file).exists())
}

#[cfg(target_arch = "wasm32")]
fn save_exists(game: &Game) -> Result<bool, String> {
    let storage = mrzavec::platform::LocalStorage::open().map_err(|error| error.to_string())?;
    save::storage_has_save(&game.options.save_file, &storage).map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn persist_game(game: &Game) -> Result<String, String> {
    let path = std::path::PathBuf::from(&game.options.save_file);
    save::save(game, &path).map_err(|error| error.to_string())?;
    Ok(path.display().to_string())
}

#[cfg(target_arch = "wasm32")]
fn persist_game(game: &Game) -> Result<String, String> {
    let storage = mrzavec::platform::LocalStorage::open().map_err(|error| error.to_string())?;
    save::save_to_storage(game, &game.options.save_file, &storage)
        .map_err(|error| error.to_string())?;
    Ok(format!("slot {}", game.options.save_file))
}

fn finish_successful_save_with_policy(
    state: &mut State,
    app_exit: &mut MessageWriter<AppExit>,
    destination: &str,
    exit_enabled: bool,
) {
    state
        .game
        .message(format!("igra ⟨pp:shråniti:f⟩: {destination}"));
    if !request_application_exit_with_policy(app_exit, exit_enabled) {
        state.pending = None;
        state.modal = None;
        state.input_buffer.clear();
    }
}

fn save_and_maybe_exit(state: &mut State, app_exit: &mut MessageWriter<AppExit>) {
    match persist_game(&state.game) {
        Ok(destination) => finish_successful_save_with_policy(
            state,
            app_exit,
            &destination,
            APPLICATION_EXIT_ENABLED,
        ),
        Err(error) => {
            state
                .game
                .message(format!("shrånjeńje ne udalo sę: {error}"));
            state.pending = Some(Pending::SaveFileText);
            state.input_buffer.clear();
            state.modal = Some(remembered_inline_prompt(state, "imę ⟨n:fajl:gen⟩: "));
        }
    }
}

fn repeat_selected_command(state: &mut State, command: Command) -> bool {
    if !matches!(
        command,
        Command::Quaff
            | Command::Read
            | Command::Eat
            | Command::Wield
            | Command::Wear
            | Command::Drop
            | Command::PutOnRing
            | Command::Throw
            | Command::Zap
            | Command::Fight { .. }
            | Command::MoveWithoutPickup
            | Command::IdentifyTrap
            | Command::Call
    ) {
        return false;
    }
    state.game.begin_command();
    let item = || {
        state.game.last_item.filter(|id| {
            state
                .game
                .player
                .inventory
                .iter()
                .any(|item| item.id == *id)
        })
    };
    let food_detection = command == Command::Read
        && item().is_some_and(|id| {
            state.game.player.inventory.iter().any(|candidate| {
                candidate.id == id && candidate.kind == ItemKind::Scroll && candidate.which == 11
            })
        });
    let result = match command {
        Command::Quaff => item().map(|id| state.game.quaff(id)),
        Command::Read => item().map(|id| state.game.read_scroll(id)),
        Command::Eat => item().map(|id| state.game.eat(id)),
        Command::Wield => item().map(|id| state.game.wield(id)),
        Command::Wear => item().map(|id| state.game.wear(id)),
        Command::Drop => item().map(|id| state.game.drop_item(id)),
        Command::PutOnRing => item().map(|id| {
            state
                .game
                .put_on_ring(id, state.game.last_hand.unwrap_or(0))
        }),
        Command::Throw => item()
            .zip(state.game.last_direction)
            .map(|(id, direction)| state.game.throw_item(id, direction)),
        Command::Zap => item()
            .zip(state.game.last_direction)
            .map(|(id, direction)| state.game.zap(id, direction)),
        Command::Fight { kamikaze } => state
            .game
            .last_direction
            .map(|direction| state.game.fight_direction(direction, kamikaze)),
        Command::MoveWithoutPickup => state
            .game
            .last_direction
            .map(|direction| state.game.move_without_pickup(direction)),
        Command::IdentifyTrap => state
            .game
            .last_direction
            .map(|direction| state.game.identify_trap(direction)),
        Command::Call => {
            if let Some(id) = item() {
                begin_manual_call(state, id);
            } else {
                state.game.message("uže ne ⟨v2:imati⟩ ⟨toj:gen⟩");
            }
            return true;
        }
        _ => unreachable!("unsupported repeat commands returned above"),
    };
    if let Some(result) = result {
        state.game.finish_action(result);
        if food_detection && !state.game.food_positions().is_empty() {
            state.pending = Some(Pending::FoodDetection);
            state.modal = Some(Modal::full_screen(food_detection_text(&state.game)));
        } else if show_pending_identification(state) {
            return true;
        } else {
            show_pending_call(state);
        }
    } else {
        state.game.message("uže ne ⟨v2:imati⟩ ⟨toj:gen⟩");
        if matches!(
            command,
            Command::Quaff
                | Command::Read
                | Command::Eat
                | Command::Wear
                | Command::PutOnRing
                | Command::Drop
                | Command::Throw
                | Command::Zap
        ) {
            state
                .game
                .finish_action(mrzavec::command::CommandResult::TURN);
        }
    }
    true
}

fn begin_manual_call(state: &mut State, id: u64) {
    let Some(item) = state
        .game
        .player
        .inventory
        .iter()
        .find(|item| item.id == id)
        .cloned()
    else {
        state.game.message("uže ne ⟨v2:imati⟩ ⟨toj:gen⟩");
        state.pending = None;
        state.modal = None;
        return;
    };
    let known = match item.kind {
        ItemKind::Potion => state.game.knowledge.potions[item.which as usize],
        ItemKind::Scroll => state.game.knowledge.scrolls[item.which as usize],
        ItemKind::Ring => state.game.knowledge.rings[item.which as usize],
        ItemKind::Stick => state.game.knowledge.sticks[item.which as usize],
        _ => false,
    };
    if item.kind == ItemKind::Food || known {
        state.game.call_item(id, String::new());
        state.pending = None;
        state.modal = None;
        return;
    }
    state.input_buffer = call_default(&state.game, &item);
    let guess = state
        .game
        .item_guess(&item)
        .or(item.label.as_deref())
        .map(str::to_owned);
    if let Some(guess) = guess {
        state.game.message(if state.game.options.terse {
            format!("⟨pp:nazvati:n⟩ «{guess}»")
        } else {
            format!("⟨lp:byti:n:U⟩ ⟨pp:nazvati:n⟩ «{guess}»")
        });
    }
    state.pending = Some(Pending::CallText(id));
    let prompt = call_prompt(&state.game);
    state.game.remember_message(&prompt);
    state.modal = Some(Modal::inline_prompt(format!(
        "{}{}",
        message_display_text(&prompt),
        state.input_buffer
    )));
}

fn show_pending_call(state: &mut State) -> bool {
    if state.game.pending_call.is_none() {
        return false;
    }
    state.input_buffer.clear();
    state.pending = Some(Pending::AutoCall);
    let prompt = call_prompt(&state.game);
    state.game.remember_message(&prompt);
    state.modal = Some(Modal::inline_prompt(message_display_text(&prompt)));
    true
}

fn show_pending_identification(state: &mut State) -> bool {
    if state.game.pending_identification.is_none() {
        return false;
    }
    if state.game.player.inventory.is_empty() {
        state.game.pending_identification = None;
        state
            .game
            .message("ne ⟨v2:imati⟩ v ⟨n:torba:loc⟩ ⟨ničto:gen⟩ za ⟨n:opoznańje:acc⟩");
        return false;
    }
    state.modal = select_item_menu(state, Pending::Identify);
    if state.modal.is_none() {
        state.game.pending_identification = None;
        return false;
    }
    true
}

fn continue_counted_command(state: &mut State) {
    if state.game.end != mrzavec::game::EndState::Playing {
        state.counted_command = None;
        return;
    }
    let Some((command, remaining)) = state.counted_command else {
        return;
    };
    if remaining == 0 {
        state.counted_command = None;
        return;
    }
    state.game.begin_command();
    while state.game.end == mrzavec::game::EndState::Playing
        && state.game.player.conditions.asleep_turns > 0
    {
        state.game.execute_after_begin(command);
        if state.game.player.conditions.asleep_turns > 0 {
            state.game.begin_command();
        }
    }
    if state.game.end != mrzavec::game::EndState::Playing {
        state.counted_command = None;
        return;
    }
    if matches!(command, Command::Wizard(_)) && !state.game.wizard {
        state.counted_command = None;
        state.game.execute_after_begin(command);
        return;
    }
    if remaining == 1
        && let Some(ch) = counted_command_char(command)
    {
        state.game.remember_command(ch);
    }
    state.counted_command = (remaining > 1).then_some((command, remaining - 1));
    state.modal = match command {
        Command::Quaff => select_action_menu(state, Pending::Quaff, true),
        Command::Read => select_action_menu(state, Pending::Read, true),
        Command::Throw => select_action_menu(state, Pending::ThrowSelect, true),
        Command::Zap => select_action_menu(state, Pending::ZapSelect, true),
        Command::MoveWithoutPickup => direction_prompt(state, Pending::MoveDirection),
        Command::PickyInventory => picky_inventory_prompt(state),
        Command::Wizard(WizardCommand::Create) if state.game.wizard => {
            state.pending = Some(Pending::WizardCreateType);
            Some(remembered_inline_prompt(state, "vid ⟨n:prědmet:gen⟩: "))
        }
        _ => {
            state.counted_command = None;
            None
        }
    };
    if state.pending.is_none() && state.modal.is_none() && state.counted_command.is_some() {
        continue_counted_command(state);
    }
}
fn ground_inventory_modal(state: &mut State) -> Option<Modal> {
    if state.game.floor_items.is_empty() {
        state.game.message(if state.game.options.terse {
            "⟨a:pråzdny:rųka:nom:pl⟩ ⟨n:rųka:nom:pl⟩"
        } else {
            "ne ⟨v2:imati⟩ ⟨ničto:gen⟩"
        });
        return None;
    }
    let mut out = String::new();
    for item in &state.game.floor_items {
        out.push_str(&state.game.inventory_name(item, false));
        out.push('\n');
    }
    out.push_str(" --Dalje--");
    if state.game.options.inventory_style == mrzavec::game::InventoryStyle::Overwrite {
        Some(Modal::event_overlay_or_full_screen(out))
    } else {
        Some(Modal::full_screen(out))
    }
}
fn wizard_list_prompt(game: &Game) -> String {
    if game.options.terse {
        "kaky vid? ".into()
    } else {
        speak("za kaky vid ⟨v2:hotěti⟩ spisȯk? ")
    }
}
fn wizard_probability_text(glyph: char) -> Option<String> {
    let (names, weights): (&[&str], &[u32]) = match glyph {
        '!' => (&POTION_NAMES, &POTION_WEIGHTS),
        '?' => (&SCROLL_NAMES, &SCROLL_WEIGHTS),
        '=' => (&RING_NAMES, &RING_WEIGHTS),
        '/' => (&STICK_NAMES, &STICK_WEIGHTS),
        ']' => (&ARMOR_NAMES, &ARMOR_WEIGHTS),
        ')' => (&WEAPON_NAMES, &WEAPON_WEIGHTS),
        _ => return None,
    };
    let mut out = String::new();
    for (index, (name, probability)) in names.iter().zip(weights).enumerate() {
        let label = if index < 10 {
            (b'0' + index as u8) as char
        } else {
            (b'a' + (index - 10) as u8) as char
        };
        out.push_str(&format!("{label}: {name} ({probability}%)\n"));
    }
    out.push_str(" --Dalje--");
    Some(out)
}
fn wizard_kind_count(kind: ItemKind) -> u8 {
    match kind {
        ItemKind::Potion => 14,
        ItemKind::Scroll => 18,
        ItemKind::Weapon => 9,
        ItemKind::Armor => 8,
        ItemKind::Ring | ItemKind::Stick => 14,
        _ => 1,
    }
}
fn wizard_kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Potion => "napitȯk",
        ItemKind::Scroll => "svitȯk",
        ItemKind::Weapon => "orųžje",
        ItemKind::Armor => "brȯnja",
        ItemKind::Ring => "pŕstenj",
        ItemKind::Stick => "posoh",
        _ => "prědmet",
    }
}
fn wizard_which_prompt(kind: ItemKind) -> String {
    let highest = wizard_kind_count(kind) - 1;
    let highest = if highest < 10 {
        (b'0' + highest) as char
    } else {
        (b'a' + highest - 10) as char
    };
    speak(&format!(
        "{} ({}) — ⟨a:kaky:čislo:acc⟩ čislo ⟨v2:hotěti⟩? (0-{highest})",
        kind.glyph(),
        wizard_kind_name(kind)
    ))
}
fn resolve_wizard_which(state: &mut State, kind: ItemKind, which: u8) {
    if which >= wizard_kind_count(kind) {
        let error = format!(
            "⟨a:nepraviľny:čislo:nom⟩ čislo ({}), ješče raz",
            wizard_kind_name(kind)
        );
        state.game.message(&error);
        let prompt = wizard_which_prompt(kind);
        state.game.remember_message(&prompt);
        state.modal = Some(Modal::inline_prompt(message_display_text(&prompt)));
    } else if matches!(kind, ItemKind::Weapon | ItemKind::Armor)
        || (kind == ItemKind::Ring && matches!(which, 0 | 1 | 7 | 8))
    {
        state.pending = Some(Pending::WizardCreateBlessing(kind, which));
        state.modal = Some(remembered_inline_prompt(state, "blagoslovjeńje? (+,-,n) "));
    } else {
        state.game.wizard_create(kind, which);
        state.pending = None;
        state.modal = None;
        continue_counted_command(state);
    }
}
fn wizard_map_text(game: &Game) -> String {
    use mrzavec::map::Terrain;

    let mut rows = vec![vec![' '; DISPLAY_WIDTH]; 23];
    for (x, ch) in " --Dalje--".chars().enumerate() {
        rows[0][x] = ch;
    }
    for (pos, cell) in game.dungeon.map.iter() {
        if !(1..23).contains(&pos.y) || !(0..80).contains(&pos.x) {
            continue;
        }
        let glyph = if cell.trap.is_some() {
            '^'
        } else {
            match cell.terrain {
                Terrain::SecretDoor
                | Terrain::SecretDoorHorizontal
                | Terrain::SecretDoorVertical => '+',
                Terrain::SecretPassage => '#',
                terrain => terrain.glyph(),
            }
        };
        rows[pos.y as usize][pos.x as usize] = glyph;
    }
    for item in &game.floor_items {
        if let Some(pos) = item.pos
            && (1..23).contains(&pos.y)
            && (0..80).contains(&pos.x)
        {
            rows[pos.y as usize][pos.x as usize] = item.kind.glyph();
        }
    }
    rows.into_iter()
        .map(|row| row.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn magic_detection_text(game: &Game) -> String {
    let mut rows = vec![vec![' '; DISPLAY_WIDTH]; 23];
    let title = speak(
        "⟨v2:čuti:U⟩ ⟨n:blizkosť:acc⟩ ⟨n:čar:gen:pl⟩ na ⟨toj:loc⟩ ⟨n:stųpenj:loc⟩. --Dalje--",
    );
    for (x, ch) in title.chars().take(DISPLAY_WIDTH).enumerate() {
        rows[0][x] = ch;
    }
    for pos in game.magic_positions() {
        if (1..23).contains(&pos.y) && (0..80).contains(&pos.x) {
            rows[pos.y as usize][pos.x as usize] = '$';
        }
    }
    rows.into_iter()
        .map(|row| row.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn food_detection_text(game: &Game) -> String {
    let mut rows = vec![vec![' '; DISPLAY_WIDTH]; 23];
    let title = speak(
        "⟨a:tvoj:nos:nom:U⟩ ⟨n:nos:nom⟩ ⟨v3:svŕběti⟩ i ⟨v2:čuti⟩ ⟨n:zapah:acc⟩ ⟨n:jeda:gen⟩. --Dalje--",
    );
    for (x, ch) in title.chars().take(DISPLAY_WIDTH).enumerate() {
        rows[0][x] = ch;
    }
    for pos in game.food_positions() {
        if (1..23).contains(&pos.y) && (0..80).contains(&pos.x) {
            rows[pos.y as usize][pos.x as usize] = ':';
        }
    }
    rows.into_iter()
        .map(|row| row.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn direction_prompt(state: &mut State, pending: Pending) -> Option<Modal> {
    let prompt = if state.game.options.terse {
        "strana: "
    } else {
        "v ⟨ktory:acc:f⟩ ⟨n:stråna:acc⟩? "
    };
    state.pending = Some(pending);
    state.game.remember_message(prompt);
    let mut lines = vec![message_display_text(prompt)];
    lines.extend(direction_menu_entries().map(|(_, text)| text));
    Some(Modal::overlay(lines.join("\n")))
}

fn direction_menu_entries() -> impl Iterator<Item = (char, String)> {
    ['h', 'j', 'k', 'l', 'y', 'u', 'b', 'n']
        .into_iter()
        .map(|command| {
            let entry = HELP_ENTRIES
                .iter()
                .find(|entry| entry.command == command)
                .expect("every pointer direction is in HELP_ENTRIES");
            (command, help_entry_text(command, entry.description))
        })
}
fn ring_hand_prompt(game: &Game) -> String {
    if game.options.terse {
        "lěvy ili pravy pŕstenj? ".into()
    } else {
        speak("⟨a:lěvy:rųka:nom⟩ ⟨n:rųka:nom⟩ ili ⟨a:pravy:rųka:nom⟩ ⟨n:rųka:nom⟩? ")
    }
}
fn retry_ring_hand(state: &mut State) {
    let error = if state.game.options.terse {
        "L ili R"
    } else {
        "prošų, L ili R"
    };
    state.game.message(error);
    let prompt = ring_hand_prompt(&state.game);
    state.game.remember_message(&prompt);
    state.modal = Some(Modal::inline_prompt(message_display_text(&prompt)));
}
fn is_item_selection(pending: Pending) -> bool {
    matches!(
        pending,
        Pending::Quaff
            | Pending::Read
            | Pending::Eat
            | Pending::Wield
            | Pending::Wear
            | Pending::PutRing
            | Pending::Drop
            | Pending::ThrowSelect
            | Pending::ZapSelect
            | Pending::Identify
            | Pending::CallSelect
            | Pending::WizardCharge
    )
}
fn item_matches_selection(game: &Game, pending: Pending, kind: ItemKind) -> bool {
    match pending {
        Pending::Quaff => kind == ItemKind::Potion,
        Pending::Read => kind == ItemKind::Scroll,
        Pending::Eat => kind == ItemKind::Food,
        Pending::Wield => kind != ItemKind::Armor,
        Pending::Wear => kind == ItemKind::Armor,
        Pending::PutRing => kind == ItemKind::Ring,
        Pending::ZapSelect | Pending::WizardCharge => kind == ItemKind::Stick,
        Pending::CallSelect => !matches!(kind, ItemKind::Food | ItemKind::Amulet),
        Pending::Identify => game
            .pending_identification
            .is_none_or(|required| match required {
                mrzavec::game::IdentifyKind::Potion => kind == ItemKind::Potion,
                mrzavec::game::IdentifyKind::Scroll => kind == ItemKind::Scroll,
                mrzavec::game::IdentifyKind::Weapon => kind == ItemKind::Weapon,
                mrzavec::game::IdentifyKind::Armor => kind == ItemKind::Armor,
                mrzavec::game::IdentifyKind::RingOrStick => {
                    matches!(kind, ItemKind::Ring | ItemKind::Stick)
                }
            }),
        Pending::Drop | Pending::ThrowSelect => true,
        _ => false,
    }
}
fn item_menu_text(game: &Game, pending: Pending, feedback: Option<&str>) -> Option<String> {
    let mut lines: Vec<String> = game
        .player
        .inventory
        .iter()
        .enumerate()
        .filter(|(_, item)| item.in_pack)
        .filter(|(_, item)| item_matches_selection(game, pending, item.kind))
        .map(|(index, item)| {
            let letter = item.pack_letter.unwrap_or((b'a' + index as u8) as char);
            format!("{letter}) {}", game.inventory_name(item, false))
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    if let Some(feedback) = feedback {
        lines.insert(0, feedback.into());
    }
    Some(lines.join("\n"))
}
fn select_item_menu(state: &mut State, pending: Pending) -> Option<Modal> {
    let Some(text) = item_menu_text(&state.game, pending, None) else {
        state.game.message(if state.game.options.terse {
            "⟨ničto:gen⟩ ⟨a:prigodny:město:gen⟩"
        } else {
            "ne ⟨v2:imati⟩ ⟨ničto:gen⟩ ⟨a:prigodny:město:gen⟩"
        });
        state.pending = None;
        state.modal = None;
        return None;
    };
    state.pending = Some(pending);
    state.game.remember_message("");
    Some(Modal::full_screen(text))
}
fn retry_invalid_item(state: &mut State, pending: Pending, ch: char) {
    let error = format!("'{}' ne jest praviľny prědmet", control_label(ch));
    state.game.message(&error);
    state.modal = item_menu_text(&state.game, pending, Some(&message_display_text(&error)))
        .map(Modal::full_screen);
    if state.modal.is_none() {
        // A selection is only pending while eligible items exist; if that ever
        // stops holding, cancel rather than strand a menu-less pending state.
        state.pending = None;
    }
}
fn wizard_identify_prompt(state: &mut State) -> Option<Modal> {
    if state.game.player.inventory.is_empty() {
        state
            .game
            .message("ne ⟨v2:imati⟩ v ⟨n:torba:loc⟩ ⟨ničto:gen⟩ za ⟨n:opoznańje:acc⟩");
        None
    } else {
        state.game.pending_identification = None;
        select_item_menu(state, Pending::Identify)
    }
}
fn wizard_charge_prompt(state: &mut State) -> Option<Modal> {
    if state.game.player.inventory.is_empty() {
        state.game.message("⟨ničto:gen⟩ ne ⟨v2:nositi⟩");
        None
    } else {
        select_item_menu(state, Pending::WizardCharge)
    }
}
fn select_action_menu(
    state: &mut State,
    pending: Pending,
    empty_consumes_turn: bool,
) -> Option<Modal> {
    if state.game.player.inventory.is_empty() {
        state.game.message("⟨ničto:gen⟩ ne ⟨v2:nositi⟩");
        if empty_consumes_turn {
            state
                .game
                .finish_action(mrzavec::command::CommandResult::TURN);
        }
        None
    } else {
        select_item_menu(state, pending)
    }
}
#[cfg(test)]
fn equipment_text(game: &Game, title: &str, id: Option<u64>) -> String {
    let value = id
        .and_then(|id| game.player.inventory.iter().find(|i| i.id == id))
        .map_or_else(|| speak("⟨ničto:gen⟩"), |item| game.item_name(item));
    format!("{title}\n\n{value}\n\nEscape za izhod")
}
fn current_message(game: &Game, id: Option<u64>, how: &str, where_: Option<&str>) -> String {
    let location = where_
        .map(|where_| format!(" {}", speak(where_)))
        .unwrap_or_default();
    let how = speak(how);
    if let Some(item) = id.and_then(|id| game.player.inventory.iter().find(|item| item.id == id)) {
        let letter = item.pack_letter.unwrap_or('?');
        let prefix = if game.options.terse {
            String::new()
        } else {
            format!("{how} sejčas: ")
        };
        format!(
            "{prefix}{letter}) {}{location}",
            game.inventory_name(item, true)
        )
    } else if game.options.terse {
        format!("{}{location}", speak("⟨ničto:gen⟩"))
    } else {
        format!("ne {how} {}{location}", speak("⟨ničto:gen⟩"))
    }
}
#[cfg(test)]
fn rings_text(game: &Game) -> String {
    let ring = |id: Option<u64>| {
        id.and_then(|id| game.player.inventory.iter().find(|item| item.id == id))
            .map_or_else(|| speak("⟨ničto:gen⟩"), |item| game.item_name(item))
    };
    format!(
        "{}\n\nlěvy: {}\npravy: {}\n\nEscape za izhod",
        speak("⟨n:pŕstenj:nom:pl:U⟩"),
        ring(game.player.rings[0]),
        ring(game.player.rings[1])
    )
}

fn render(
    state: Res<State>,
    screen: Res<ScreenLayout>,
    log: Res<MessageLog>,
    cells: Query<(&Cell, Option<&MapCell>, &Children)>,
    mut glyphs: Query<&mut Text, With<Glyph>>,
    mut terminal: ResMut<TerminalBuffer>,
) {
    if terminal.updated_glyphs != 0 {
        terminal.updated_glyphs = 0;
    }
    if !state.is_changed() && !screen.is_changed() && !log.is_changed() {
        return;
    }
    let chrome = display_chrome(&state, &screen, &log);
    let map = display_map(&state);
    let mut updated_glyphs = 0;
    for (cell, map_cell, children) in &cells {
        let (buffer, cached) = if map_cell.is_some() {
            (&map, &mut terminal.map)
        } else {
            (&chrome, &mut terminal.cells)
        };
        // Cells past the current chrome dimensions are hidden, so a stale value
        // there can never be visible; blank them so a later mode change starts
        // from a clean buffer.
        let next = buffer.get(cell.0).copied().unwrap_or(' ');
        if cached[cell.0] == next {
            continue;
        }
        cached[cell.0] = next;
        for child in children.iter() {
            if let Ok(mut text) = glyphs.get_mut(child) {
                text.0.clear();
                text.0.push(next);
                updated_glyphs += 1;
            }
        }
    }
    terminal.updated_glyphs = updated_glyphs;
}

/// The map grid's 80×22 glyphs. Identical to rows `DUNGEON_FIRST_ROW..
/// STATUS_ROW` of the classic buffer, at every zoom level and in both
/// arrangements — zoom is presentation, never content.
fn display_map(state: &State) -> Vec<char> {
    let mut out = vec![' '; DISPLAY_WIDTH * DUNGEON_ROWS];
    for row in 0..DUNGEON_ROWS {
        let dungeon_y = row + 1;
        for x in 0..DISPLAY_WIDTH {
            out[row * DISPLAY_WIDTH + x] =
                state.game.glyph_at(Pos::new(x as i32, dungeon_y as i32));
        }
    }
    out
}

/// The chrome grid's glyphs.
///
/// Stacked (and any modal, which forces stacked) renders the unchanged 80×26
/// `display` buffer, so that path is byte-for-byte what it has always been; the
/// opaque map grid simply sits over its middle rows. Landscape renders the text
/// sidebar instead.
fn display_chrome(state: &State, screen: &ScreenLayout, log: &MessageLog) -> Vec<char> {
    let geometry = screen.terminal.geometry;
    match geometry.mode {
        LayoutMode::Stacked => {
            let mut out = display(state);
            if !screen.map_hidden {
                // The opaque map grid covers these rows. Blanking them keeps the
                // map's glyphs from being written into two grids every turn,
                // which would double the per-turn glyph updates.
                out[DUNGEON_FIRST_ROW * DISPLAY_WIDTH..STATUS_ROW * DISPLAY_WIDTH].fill(' ');
            }
            out
        }
        LayoutMode::SideBySide { sidebar } => sidebar_buffer(state, log, sidebar, geometry.rows),
    }
}

/// Messages above, status below, in a `sidebar`-wide column.
///
/// The status block is anchored to the bottom exactly as the stacked status row
/// is, and the message area above it shows the current event text preceded by as
/// much already-shown history as fits.
fn sidebar_buffer(state: &State, log: &MessageLog, sidebar: usize, rows: usize) -> Vec<char> {
    let mut out = vec![' '; sidebar * rows];
    let status = status_sidebar_lines(&state.game);
    let status_start = rows.saturating_sub(status.len());
    for (index, line) in status.iter().enumerate() {
        let row = status_start + index;
        if row < rows {
            write_grid_text(&mut out, sidebar, rows, row, 0, line, sidebar);
        }
    }
    // One blank row separates the log from the status block.
    let message_rows = status_start.saturating_sub(1);
    if message_rows == 0 {
        return out;
    }
    let mut current = state.visible_message.clone().or_else(|| {
        state
            .game
            .messages
            .last()
            .and_then(|message| event_sentence(message, state.preserve_message_case))
    });
    if let Some(prompt) = &state.modal
        && prompt.presentation == ModalPresentation::InlinePrompt
    {
        let text = current.get_or_insert_with(String::new);
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(prompt.text.trim());
    }
    let mut lines: Vec<String> = Vec::new();
    for entry in &log.entries {
        lines.extend(wrap_terminal_text(entry, sidebar));
    }
    if let Some(current) = current.as_deref().filter(|text| !text.is_empty()) {
        lines.extend(wrap_terminal_text(current, sidebar));
    }
    let start = lines.len().saturating_sub(message_rows);
    for (row, line) in lines[start..].iter().enumerate() {
        write_grid_text(&mut out, sidebar, rows, row, 0, line, sidebar);
    }
    out
}
fn display(state: &State) -> Vec<char> {
    let mut out = vec![' '; DISPLAY_WIDTH * DISPLAY_HEIGHT];
    if let Some(modal) = &state.modal
        && modal.presentation == ModalPresentation::FullScreen
    {
        let all_lines: Vec<&str> = modal.text.lines().collect();
        let explicit_more = all_lines.last() == Some(&" --Dalje--");
        let content_count = all_lines.len() - usize::from(explicit_more);
        let remaining = content_count.saturating_sub(modal.offset);
        let has_next_page = remaining > MODAL_PAGE_ROWS;
        let reserve_more = explicit_more || has_next_page;
        let visible = if reserve_more {
            MODAL_PAGE_ROWS
        } else {
            DISPLAY_HEIGHT
        };
        for (y, line) in all_lines
            .into_iter()
            .skip(modal.offset)
            .take(visible.min(remaining))
            .enumerate()
        {
            write_terminal_text(&mut out, y, 0, line, DISPLAY_WIDTH);
        }
        if reserve_more {
            write_terminal_text(&mut out, MODAL_MORE_ROW, 0, " --Dalje--", DISPLAY_WIDTH);
        }
        return out;
    }
    let mut event_text = state.visible_message.clone().or_else(|| {
        state
            .game
            .messages
            .last()
            .and_then(|message| event_sentence(message, state.preserve_message_case))
    });
    if let Some(prompt) = &state.modal
        && prompt.presentation == ModalPresentation::InlinePrompt
    {
        let text = event_text.get_or_insert_with(String::new);
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(prompt.text.trim());
    }
    if let Some(text) = event_text {
        let content_rows: Vec<usize> = (0..EVENT_ROWS).collect();
        write_event_text(&mut out, &text, &content_rows);
    }
    for screen_y in DUNGEON_FIRST_ROW..STATUS_ROW {
        let dungeon_y = screen_y - DUNGEON_FIRST_ROW + 1;
        for x in 0..DISPLAY_WIDTH {
            out[screen_y * DISPLAY_WIDTH + x] =
                state.game.glyph_at(Pos::new(x as i32, dungeon_y as i32))
        }
    }
    let status = status_text(&state.game);
    write_terminal_text(&mut out, STATUS_ROW, 0, &status, DISPLAY_WIDTH);
    if let Some(modal) = &state.modal
        && modal.presentation == ModalPresentation::Overlay
    {
        let lines: Vec<&str> = modal.text.lines().take(STATUS_ROW).collect();
        let width = lines
            .iter()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0)
            .min(DISPLAY_WIDTH - 2);
        let start_x = (DISPLAY_WIDTH - 1).saturating_sub(width);
        for (y, line) in lines.into_iter().enumerate() {
            for x in start_x.saturating_sub(1)..DISPLAY_WIDTH {
                out[y * DISPLAY_WIDTH + x] = ' ';
            }
            write_terminal_text(&mut out, y, start_x, line, DISPLAY_WIDTH);
        }
    }
    out
}

fn modal_has_next_page(modal: &Modal) -> bool {
    let mut lines = modal.text.lines();
    let count = lines.by_ref().count();
    let explicit_more = modal.text.lines().last() == Some(" --Dalje--");
    count.saturating_sub(usize::from(explicit_more)) > modal.offset + MODAL_PAGE_ROWS
}

fn write_terminal_text(out: &mut [char], row: usize, start_x: usize, text: &str, max_x: usize) {
    write_grid_text(
        out,
        DISPLAY_WIDTH,
        DISPLAY_HEIGHT,
        row,
        start_x,
        text,
        max_x,
    );
}

/// Row-stride-aware text writer, so the narrow sidebar buffer and the 80-column
/// terminal buffer share one implementation instead of two that can drift.
fn write_grid_text(
    out: &mut [char],
    stride: usize,
    rows: usize,
    row: usize,
    start_x: usize,
    text: &str,
    max_x: usize,
) {
    let mut x = start_x;
    for ch in text.chars() {
        if ch == '\t' {
            x = ((x / 8) + 1) * 8;
            continue;
        }
        if x >= max_x || row >= rows {
            break;
        }
        out[row * stride + x] = ch;
        x += 1;
    }
}

fn event_sentence(message: &str, preserve_case: bool) -> Option<String> {
    let message = message.trim();
    if message.is_empty() {
        return None;
    }
    if preserve_case {
        return Some(message.to_owned());
    }
    let mut sentence = message_display_text(message);
    if !sentence
        .chars()
        .last()
        .is_some_and(|ch| matches!(ch, '.' | '!' | '?' | ')' | '"' | '\''))
    {
        sentence.push('.');
    }
    Some(sentence)
}

fn append_event_message(stream: &mut Option<String>, message: &str, preserve_case: bool) {
    let Some(sentence) = event_sentence(message, preserve_case) else {
        *stream = None;
        return;
    };
    let stream = stream.get_or_insert_with(String::new);
    if !stream.is_empty() {
        stream.push(' ');
    }
    stream.push_str(&sentence);
}

fn wrap_terminal_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut x = 0;
    for ch in text.chars() {
        if ch == '\n' {
            lines.push(String::new());
            x = 0;
            continue;
        }
        if x >= width {
            if ch == ' ' {
                lines.push(String::new());
                x = 0;
                continue;
            }
            let current = lines.last_mut().unwrap();
            if let Some(space) = current.rfind(' ') {
                let carried = current[space + 1..].to_owned();
                current.truncate(space);
                x = terminal_text_width(&carried);
                lines.push(carried);
            } else {
                lines.push(String::new());
                x = 0;
            }
        }
        lines.last_mut().unwrap().push(ch);
        x = if ch == '\t' { ((x / 8) + 1) * 8 } else { x + 1 };
    }
    lines
}

fn terminal_text_width(text: &str) -> usize {
    text.chars().fold(
        0,
        |x, ch| {
            if ch == '\t' { ((x / 8) + 1) * 8 } else { x + 1 }
        },
    )
}

fn write_event_text(out: &mut [char], text: &str, content_rows: &[usize]) {
    let lines = wrap_terminal_text(text, DISPLAY_WIDTH);
    let start = lines.len().saturating_sub(content_rows.len());
    for (&row, line) in content_rows.iter().zip(&lines[start..]) {
        write_terminal_text(out, row, 0, line, DISPLAY_WIDTH);
    }
}

fn prepare_messages(mut state: ResMut<State>) {
    if !messages_need_collection(&state) {
        return;
    }
    collect_messages(&mut state);
}

fn messages_need_collection(state: &State) -> bool {
    if state.game.end != mrzavec::game::EndState::Playing && state.modal.is_some() {
        return state.message_serial_seen != state.game.message_serial
            || state.visible_message.is_some();
    }
    state.game.message_serial != state.message_serial_seen
}

fn collect_messages(state: &mut State) {
    if state.game.end != mrzavec::game::EndState::Playing && state.modal.is_some() {
        state.message_serial_seen = state.game.message_serial;
        state.visible_message = None;
        return;
    }
    if state.game.message_serial < state.message_serial_seen {
        state.message_serial_seen = state.game.message_serial;
    }
    let added = state
        .game
        .message_serial
        .saturating_sub(state.message_serial_seen) as usize;
    if added == 0 {
        return;
    }
    let start = state.game.messages.len().saturating_sub(added);
    let messages = state.game.messages[start..].to_vec();
    state.message_serial_seen = state.game.message_serial;
    let preserve_message_case = state.preserve_message_case;
    for message in messages {
        append_event_message(&mut state.visible_message, &message, preserve_message_case);
    }
}

/// One status field, formatted once for both arrangements.
///
/// `short` is what Rogue's 80-column status row prints; `full` is the word the
/// landscape sidebar prints, where there is room for it. The spelled-out labels
/// do not fit the stacked row — with worst-case values they need roughly 100
/// columns against the 80 available — so the two label sets are permanent, but
/// the *value* has exactly one implementation and the two modes can never
/// disagree about a number.
struct StatusField {
    short: &'static str,
    full: &'static str,
    value: String,
}

fn status_fields(game: &Game) -> (Vec<StatusField>, &'static str) {
    let hunger = mrzavec::help::HUNGER_LABELS
        .get(game.hungry_state as usize)
        .copied()
        .unwrap_or("");
    let width = game.player.stats.max_hp.to_string().len();
    let fields = vec![
        StatusField {
            short: "Stųp",
            full: STATUS_SIDEBAR_LABELS[0],
            value: game.depth.to_string(),
        },
        StatusField {
            short: "Zlåto",
            full: STATUS_SIDEBAR_LABELS[1],
            value: format!("{:<5}", game.player.gold),
        },
        StatusField {
            short: "Zdr",
            full: STATUS_SIDEBAR_LABELS[2],
            value: format!(
                "{:>width$}({:>width$})",
                game.player.stats.hp, game.player.stats.max_hp,
            ),
        },
        StatusField {
            short: "Sila",
            full: STATUS_SIDEBAR_LABELS[3],
            value: format!(
                "{:>2}({})",
                game.player.stats.strength, game.player.max_strength
            ),
        },
        StatusField {
            short: "Brȯn",
            full: STATUS_SIDEBAR_LABELS[4],
            value: format!("{:<2}", 10 - game.player.armor_class()),
        },
        StatusField {
            short: "Izk",
            full: STATUS_SIDEBAR_LABELS[5],
            value: format!(
                "{}/{}",
                game.player.stats.level, game.player.stats.experience
            ),
        },
    ];
    (fields, hunger)
}

/// Rogue's single 80-column status row, byte-identical to what it has always
/// been.
fn status_text(game: &Game) -> String {
    let (fields, hunger) = status_fields(game);
    let mut out = String::new();
    for field in &fields {
        if !out.is_empty() {
            out.push_str("  ");
        }
        out.push_str(field.short);
        out.push_str(": ");
        out.push_str(&field.value);
    }
    out.push_str("  ");
    out.push_str(hunger);
    out
}

/// The landscape sidebar's status block: one field per line, spelled out.
fn status_sidebar_lines(game: &Game) -> Vec<String> {
    let (fields, hunger) = status_fields(game);
    let mut lines: Vec<String> = fields
        .iter()
        .map(|field| format!("{}: {}", field.full, field.value.trim()))
        .collect();
    if !hunger.is_empty() {
        lines.push(hunger.to_string());
    }
    lines
}
fn inventory_modal(state: &mut State) -> Option<Modal> {
    let pack_len = state
        .game
        .player
        .inventory
        .iter()
        .filter(|item| item.in_pack)
        .count();
    if pack_len == 0 {
        state.game.message(if state.game.options.terse {
            "⟨a:pråzdny:rųka:nom:pl⟩ ⟨n:rųka:nom:pl⟩"
        } else {
            "ne ⟨v2:imati⟩ ⟨ničto:gen⟩"
        });
        return None;
    }
    if pack_len == 1 {
        state.game.message(inventory_line(&state.game, 0));
        return None;
    }
    match state.game.options.inventory_style {
        mrzavec::game::InventoryStyle::Slow => {
            state.pending = Some(Pending::SlowInventory(0));
            Some(Modal::full_screen(slow_inventory_line(&state.game, 0)))
        }
        mrzavec::game::InventoryStyle::Overwrite => {
            let text = inventory_text(&state.game);
            state.pending = Some(Pending::More);
            Some(Modal::event_overlay_or_full_screen(text))
        }
        mrzavec::game::InventoryStyle::Clear => {
            state.pending = Some(Pending::More);
            Some(Modal::full_screen(inventory_text(&state.game)))
        }
    }
}

fn inventory_line(game: &Game, index: usize) -> String {
    game.player
        .inventory
        .iter()
        .filter(|item| item.in_pack)
        .nth(index)
        .map_or_else(
            || speak("⟨a:tvoj:torba:nom:U⟩ ⟨n:torba:nom⟩ jest ⟨a:pråzdny:torba:nom⟩."),
            |item| {
                format!(
                    "{}) {}",
                    item.pack_letter.unwrap_or((b'a' + index as u8) as char),
                    game.inventory_name(item, false),
                )
            },
        )
}

fn slow_inventory_line(game: &Game, index: usize) -> String {
    format!("{}  --Dalje--", inventory_line(game, index))
}

fn picky_inventory_prompt(state: &mut State) -> Option<Modal> {
    let pack_len = state
        .game
        .player
        .inventory
        .iter()
        .filter(|item| item.in_pack)
        .count();
    if pack_len == 0 {
        state.game.message("⟨ničto:gen⟩ ne ⟨v2:nositi⟩");
        return None;
    }
    if pack_len == 1 {
        let item = state
            .game
            .player
            .inventory
            .iter()
            .find(|item| item.in_pack)
            .unwrap();
        let description = state.game.inventory_name(item, false);
        let letter = item.pack_letter.unwrap_or('?');
        state.game.message(format!("{letter}) {description}"));
        return None;
    }
    state.pending = Some(Pending::PickyInventory);
    let prompt = if state.game.options.terse {
        "prědmet: "
    } else {
        "kaky prědmet ⟨v2:hotěti⟩ viděti? "
    };
    state.game.remember_message(prompt);
    let items = (0..pack_len)
        .map(|index| inventory_line(&state.game, index))
        .collect::<Vec<_>>()
        .join("\n");
    Some(Modal::full_screen(format!(
        "{}\n{items}",
        message_display_text(prompt)
    )))
}
fn inventory_text(game: &Game) -> String {
    let mut text = String::new();
    for index in 0..game
        .player
        .inventory
        .iter()
        .filter(|item| item.in_pack)
        .count()
    {
        text.push_str(&inventory_line(game, index));
        text.push('\n');
    }
    text.push_str(" --Dalje--");
    text
}
fn call_default(game: &Game, item: &mrzavec::item::Item) -> String {
    if let Some(existing) = game.item_guess(item).or(item.label.as_deref()) {
        return existing.into();
    }
    match item.kind {
        ItemKind::Potion => mrzavec::lang::COLOR_ADJ
            [game.appearances.potion_colors[item.which as usize]]
            .to_string(),
        ItemKind::Scroll => game.appearances.scroll_titles[item.which as usize].clone(),
        ItemKind::Ring => mrzavec::lang::STONE_LEX
            [game.appearances.ring_stones[item.which as usize]]
            .lemma
            .to_string(),
        ItemKind::Stick => mrzavec::lang::stick_material_lex(
            game.appearances.stick_is_staff[item.which as usize],
            game.appearances.stick_materials[item.which as usize],
        )
        .lemma
        .to_string(),
        _ => String::new(),
    }
}
fn discovery_lines(game: &mut Game, kind: Option<char>) -> Vec<String> {
    let mut lines = Vec::new();
    let categories = [
        (
            '!',
            ItemKind::Potion,
            POTION_NAMES.len(),
            &mrzavec::lang::POTION,
        ),
        (
            '?',
            ItemKind::Scroll,
            SCROLL_NAMES.len(),
            &mrzavec::lang::SCROLL,
        ),
        ('=', ItemKind::Ring, RING_NAMES.len(), &mrzavec::lang::RING),
        (
            '/',
            ItemKind::Stick,
            STICK_NAMES.len(),
            &mrzavec::lang::WAND,
        ),
    ];
    let mut first = true;
    for (glyph, item_kind, count, category) in categories {
        if !kind.is_none_or(|requested| requested == glyph || requested == '*') {
            continue;
        }
        if !first {
            lines.push(String::new());
        }
        first = false;
        let mut order: Vec<usize> = (0..count).collect();
        for remaining in (1..=count).rev() {
            let selected = game.rng.rnd(remaining as u32) as usize;
            order.swap(remaining - 1, selected);
        }
        let mut found = false;
        for which in order {
            let item = mrzavec::item::Item::basic(0, item_kind, which as u8);
            let known = match item_kind {
                ItemKind::Potion => game.knowledge.potions[which],
                ItemKind::Scroll => game.knowledge.scrolls[which],
                ItemKind::Ring => game.knowledge.rings[which],
                ItemKind::Stick => game.knowledge.sticks[which],
                _ => unreachable!(),
            };
            if known || game.item_guess(&item).is_some() {
                lines.push(game.inventory_name(&item, false));
                found = true;
            }
        }
        if !found {
            // "o" governs the locative; the plural form comes from lang::decl.
            let loc_pl = mrzavec::lang::decl(
                category,
                interslavic::Case::Loc,
                interslavic::Number::Plural,
            );
            lines.push(if game.options.terse {
                speak(&format!("⟨ničto:gen:U⟩ o {loc_pl}"))
            } else {
                speak(&format!("⟨ničto:gen:U⟩ ne ⟨v2:znati⟩ o {loc_pl}"))
            });
        }
    }
    lines
}

#[cfg(test)]
fn discoveries_text(game: &mut Game, kind: Option<char>) -> String {
    let mut out = discovery_lines(game, kind).join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(" --Dalje--");
    out
}

fn start_discoveries(state: &mut State, kind: char) {
    let lines = discovery_lines(&mut state.game, Some(kind));
    match state.game.options.inventory_style {
        mrzavec::game::InventoryStyle::Slow => {
            state.slow_discovery_lines =
                lines.into_iter().filter(|line| !line.is_empty()).collect();
            state.pending = Some(Pending::SlowDiscoveryPrompt);
            let prompt = discoveries_prompt(&state.game);
            state.modal = Some(Modal::inline_prompt(format!(
                "{}  --Dalje--",
                message_display_text(&prompt)
            )));
        }
        mrzavec::game::InventoryStyle::Overwrite | mrzavec::game::InventoryStyle::Clear
            if lines.len() == 1 =>
        {
            state.game.remember_message(&lines[0]);
            state.game.message_without_recall("");
            state.pending = None;
            state.modal = None;
        }
        mrzavec::game::InventoryStyle::Overwrite | mrzavec::game::InventoryStyle::Clear => {
            let mut text = lines.join("\n");
            text.push_str("\n --Dalje--");
            state.pending = Some(Pending::DiscoveryMore);
            state.modal = Some(
                if state.game.options.inventory_style == mrzavec::game::InventoryStyle::Overwrite {
                    Modal::event_overlay_or_full_screen(text)
                } else {
                    Modal::full_screen(text)
                },
            );
        }
    }
}
fn discoveries_prompt(game: &Game) -> String {
    if game.options.terse {
        "kaky vid? (* za vse)".into()
    } else {
        speak("za kaky vid ⟨v2:hotěti⟩ spisȯk? (* za vse)")
    }
}

fn help_text() -> String {
    let mut lines = Vec::with_capacity(
        POINTER_HELP_LINES.len() + 3 + HELP_ENTRIES.iter().filter(|entry| entry.print).count(),
    );
    lines.push(format!("-- {} --", speak(POINTER_HELP_HEADING)));
    lines.extend(POINTER_HELP_LINES.iter().map(|line| speak(line)));
    lines.push(String::new());
    lines.push(format!("-- {} --", speak(HELP_COMMANDS_HEADING)));
    lines.extend(
        HELP_ENTRIES
            .iter()
            .filter(|entry| entry.print)
            .map(|entry| help_entry_text(entry.command, entry.description)),
    );
    lines.join("\n")
}

fn help_entry_text(ch: char, description: &str) -> String {
    let label = if ch == '\0' {
        String::new()
    } else {
        control_label(ch)
    };
    let mut out = String::new();
    let mut column = 0;
    for value in format!("{label}{}", speak(description)).chars() {
        if value == '\t' {
            let next_tab = ((column / 8) + 1) * 8;
            out.extend(std::iter::repeat_n(' ', next_tab - column));
            column = next_tab;
        } else {
            out.push(value);
            column += 1;
        }
    }
    out
}

fn control_label(ch: char) -> String {
    match ch {
        '\u{1b}' => "^[".into(),
        ch if ch <= '\u{1f}' => format!("^{}", (b'@' + ch as u8) as char),
        '\u{7f}' => "^?".into(),
        ch => ch.to_string(),
    }
}

fn identify_glyph_text(ch: char) -> String {
    let description = if ch.is_ascii_uppercase() {
        mrzavec::lang::phrase(
            &mrzavec::lang::MONSTER_LEX[(ch as u8 - b'A') as usize],
            interslavic::Case::Nom,
            interslavic::Number::Singular,
        )
    } else {
        match ch {
            '|' | '-' => "stěna ⟨n:komnata:gen⟩",
            '*' => "zlåto",
            '%' => "stųpenišče",
            '+' => "dvėri",
            '.' => "tlo ⟨n:komnata:gen⟩",
            '@' => "ty",
            '#' => "prohod",
            '^' => "pasť",
            '!' => "napitȯk",
            '?' => "svitȯk",
            ':' => "jeda",
            ')' => "orųžje",
            ' ' => "⟨a:tvŕdy:skala:nom⟩ ⟨n:skala:nom⟩",
            ']' => "brȯnja",
            ',' => "Amulet ⟨n:Jendor:gen⟩",
            '=' => "pŕstenj",
            '/' => "žezlo ili posoh",
            _ => "neznany znak",
        }
        .to_string()
    };
    speak(&format!("'{}': {description}", control_label(ch)))
}
const OPTION_COUNT: usize = 12;
const OPTION_LABELS: [(&str, &str); OPTION_COUNT] = [
    (
        "⟨a:kråtky:sȯobčeńje:nom:pl:U⟩ ⟨n:sȯobčeńje:nom:pl⟩",
        "terse",
    ),
    ("Ignorovati pisańje podčas boja", "flush"),
    (
        "Pokazati ⟨n:pozicija:acc⟩ jedino na ⟨n:konec:loc⟩ ⟨n:běg:gen⟩",
        "jump",
    ),
    ("Pokazati ⟨pp:osvětliti:n⟩ tlo", "seefloor"),
    ("Slědovati ⟨n:povråt:dat:pl⟩ v ⟨n:prohod:loc:pl⟩", "passgo"),
    ("Pokazati kamenj ⟨n:grob:gen⟩ po ⟨n:smŕť:loc⟩", "tombstone"),
    ("Stiľ ⟨n:torba:gen⟩", "inven"),
    ("Imę", "name"),
    ("Ovoć", "fruit"),
    ("Fajl ⟨n:shrånjeńje:gen⟩", "file"),
    ("Fajl ⟨n:rezultat:gen:pl⟩", "score"),
    ("Fajl ⟨n:zamȯk:gen⟩", "lock"),
];
fn option_value(game: &Game, index: usize) -> String {
    match index {
        0 => if game.options.terse { "Da" } else { "Ne" }.into(),
        1 => if game.options.fight_flush { "Da" } else { "Ne" }.into(),
        2 => if game.options.jump { "Da" } else { "Ne" }.into(),
        3 => if game.options.see_floor { "Da" } else { "Ne" }.into(),
        4 => if game.options.passgo { "Da" } else { "Ne" }.into(),
        5 => if game.options.tombstone { "Da" } else { "Ne" }.into(),
        6 => match game.options.inventory_style {
            mrzavec::game::InventoryStyle::Overwrite => "Prěpisati",
            mrzavec::game::InventoryStyle::Slow => "Pomalo",
            mrzavec::game::InventoryStyle::Clear => "Očistiti",
        }
        .into(),
        7 => game.options.name.clone(),
        8 => game.options.fruit.clone(),
        9 => game.options.save_file.clone(),
        10 => game.options.score_file.clone(),
        11 => game.options.lock_file.clone(),
        _ => unreachable!("option index is bounded by OPTION_COUNT"),
    }
}
fn options_text(
    game: &Game,
    active: Option<usize>,
    input: Option<&str>,
    error: Option<&str>,
) -> String {
    let mut out = String::new();
    for (index, (prompt, name)) in OPTION_LABELS.into_iter().enumerate() {
        let value = if active == Some(index)
            && let Some(input) = input
        {
            input.into()
        } else {
            option_value(game, index)
        };
        out.push_str(&format!("{} (\"{name}\"): {value}", speak(prompt)));
        if active == Some(index)
            && let Some(error) = error
        {
            out.push_str(&format!("  {error}"));
        }
        out.push('\n');
    }
    out
}
fn show_option(state: &mut State, index: usize) {
    state.input_buffer.clear();
    state.pending = Some(Pending::Options(index));
    state.modal = Some(Modal::full_screen(options_text(
        &state.game,
        Some(index),
        None,
        None,
    )));
}
fn advance_option(state: &mut State, index: usize) {
    if index + 1 < OPTION_COUNT {
        show_option(state, index + 1);
    } else {
        finish_options(state);
    }
}
fn finish_options(state: &mut State) {
    state.input_buffer.clear();
    state.pending = Some(Pending::More);
    state.modal = Some(Modal::full_screen(format!(
        "{} --Dalje--",
        options_text(&state.game, None, None, None)
    )));
}
fn set_boolean_option(game: &mut Game, index: usize, value: bool) {
    match index {
        0 => game.options.terse = value,
        1 => game.options.fight_flush = value,
        2 => game.options.jump = value,
        3 => game.options.see_floor = value,
        4 => game.options.passgo = value,
        5 => game.options.tombstone = value,
        _ => unreachable!("only boolean options accept true or false"),
    }
}
fn option_home_directory() -> String {
    #[cfg(target_arch = "wasm32")]
    return String::new();
    #[cfg(not(target_arch = "wasm32"))]
    std::env::var("HOME")
        .unwrap_or_else(|_| ".".into())
        .chars()
        .take(50)
        .collect()
}
fn set_string_option(game: &mut Game, index: usize, input: &str) {
    if input.is_empty() {
        return;
    }
    let input = mrzavec::game::normalize_option_string(input);
    match index {
        7 => game.options.name = input,
        8 => game.options.fruit = input,
        9 => game.options.save_file = input,
        10 => game.options.score_file = input,
        11 => game.options.lock_file = input,
        _ => unreachable!("only string options use text entry"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct StateChangeSamples(Vec<bool>);

    #[derive(Resource, Default)]
    struct GlyphChangeSamples(Vec<usize>);

    #[derive(Resource, Default)]
    struct LayoutChangeSamples(Vec<(bool, bool)>);

    #[derive(Resource)]
    struct TestExitPolicy(bool);

    fn finish_test_save(
        mut state: ResMut<State>,
        policy: Res<TestExitPolicy>,
        mut app_exit: MessageWriter<AppExit>,
    ) {
        finish_successful_save_with_policy(&mut state, &mut app_exit, "slot test", policy.0);
    }

    fn display_row(buffer: &[char], row: usize) -> String {
        buffer[row * DISPLAY_WIDTH..(row + 1) * DISPLAY_WIDTH]
            .iter()
            .collect()
    }

    fn state(seed: u64) -> State {
        let game = Game::new(seed);
        let message_serial_seen = game.message_serial;
        State {
            game,
            modal: None,
            preserve_message_case: false,
            slow_discovery_lines: Vec::new(),
            message_serial_seen,
            visible_message: None,
            pending: None,
            score_recorded: false,
            input_buffer: String::new(),
            count_prefix: String::new(),
            counted_command: None,
        }
    }

    fn pack_item(id: u64, kind: ItemKind, which: u8, letter: char) -> mrzavec::item::Item {
        let mut item = mrzavec::item::Item::basic(id, kind, which);
        item.pack_letter = Some(letter);
        item
    }

    fn sample_state_changes(state: Res<State>, mut samples: ResMut<StateChangeSamples>) {
        samples.0.push(state.is_changed());
    }

    fn sample_glyph_changes(
        glyphs: Query<(), (With<Glyph>, Changed<Text>)>,
        mut samples: ResMut<GlyphChangeSamples>,
    ) {
        samples.0.push(glyphs.iter().count());
    }

    fn sample_layout_changes(
        screen: Res<ScreenLayout>,
        action_ui: Res<ActionUi>,
        mut samples: ResMut<LayoutChangeSamples>,
    ) {
        samples
            .0
            .push((screen.is_changed(), action_ui.is_changed()));
    }

    fn render_test_app(initial_state: State) -> App {
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(TerminalBuffer::default());
        app.insert_resource(ScreenLayout::default());
        app.insert_resource(MessageLog::default());
        app.insert_resource(GlyphChangeSamples::default());
        for index in 0..DISPLAY_WIDTH * DISPLAY_HEIGHT {
            let glyph = app
                .world_mut()
                .spawn((Glyph, Text::new(" "), TextColor(GLYPH_COLOR)))
                .id();
            app.world_mut().spawn(Cell(index)).add_child(glyph);
        }
        // The map grid's own cells, diffed against their own buffer.
        for index in 0..DISPLAY_WIDTH * DUNGEON_ROWS {
            let glyph = app
                .world_mut()
                .spawn((Glyph, Text::new(" "), TextColor(GLYPH_COLOR)))
                .id();
            app.world_mut()
                .spawn((Cell(index), MapCell))
                .add_child(glyph);
        }
        app.add_systems(Update, (render, sample_glyph_changes).chain());
        app
    }

    fn keyboard_app(initial_state: State) -> App {
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(Time::<()>::default());
        app.insert_resource(MovementRepeat::default());
        app.insert_resource(MessageLog::default());
        app.insert_resource(InjectedInput::default());
        app.insert_resource(MapClickHistory::default());
        app.insert_resource(ActionUi::default());
        app.add_message::<AppExit>();
        app.add_systems(Update, keyboard);
        app
    }

    fn press_keys(app: &mut App, keys_to_press: &[KeyCode]) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        let pressed: Vec<_> = keys.get_pressed().copied().collect();
        for key in pressed {
            keys.release(key);
        }
        keys.clear();
        for key in keys_to_press {
            keys.press(*key);
        }
    }

    fn seen_passable_neighbor(game: &Game) -> Pos {
        let player = game.player.pos;
        [
            Direction::Left,
            Direction::Down,
            Direction::Up,
            Direction::Right,
            Direction::UpLeft,
            Direction::UpRight,
            Direction::DownLeft,
            Direction::DownRight,
        ]
        .into_iter()
        .map(|direction| {
            let (dx, dy) = direction.delta();
            player.offset(dx, dy)
        })
        .find(|position| {
            game.dungeon
                .map
                .get(*position)
                .is_some_and(|cell| cell.seen && cell.terrain.passable())
        })
        .expect("the player starts with at least one remembered neighboring floor tile")
    }

    fn seen_travel_target(game: &Game, minimum_steps: usize) -> Option<Pos> {
        for y in 1..=STATUS_ROW - DUNGEON_FIRST_ROW {
            for x in 0..DISPLAY_WIDTH {
                let destination = Pos::new(x as i32, y as i32);
                let mut probe = game.clone();
                if !probe.start_travel(destination) {
                    continue;
                }
                let mut steps = 0;
                while probe.is_traveling() && steps < minimum_steps {
                    probe.advance_travel();
                    steps += 1;
                }
                if steps >= minimum_steps {
                    return Some(destination);
                }
            }
        }
        None
    }

    #[test]
    fn no_input_message_collection_does_not_mark_state_changed() {
        let mut app = App::new();
        app.insert_resource(state(90_060));
        app.insert_resource(StateChangeSamples::default());
        app.add_systems(Update, (prepare_messages, sample_state_changes).chain());

        app.update();
        app.update();

        assert_eq!(
            app.world().resource::<StateChangeSamples>().0,
            [true, false],
            "only the initial resource insertion should be observed as a change"
        );
    }

    #[test]
    fn terminal_render_only_changes_glyphs_whose_character_changed() {
        let initial_state = state(90_061);
        let screen = ScreenLayout::default();
        let expected_initial = display_chrome(&initial_state, &screen, &MessageLog::default());
        let expected_map = display_map(&initial_state);
        let all_cells = DISPLAY_WIDTH * DISPLAY_HEIGHT + DISPLAY_WIDTH * DUNGEON_ROWS;
        let mut app = render_test_app(initial_state);

        app.update();
        assert_eq!(
            app.world().resource::<TerminalBuffer>().updated_glyphs,
            all_cells
        );
        assert_eq!(
            app.world().resource::<TerminalBuffer>().cells,
            expected_initial
        );
        assert_eq!(app.world().resource::<TerminalBuffer>().map, expected_map);

        app.world_mut().resource_mut::<State>().set_changed();
        app.update();
        assert_eq!(
            app.world().resource::<TerminalBuffer>().updated_glyphs,
            0,
            "an identical display buffer must not mutate any Text components"
        );

        let before = app.world().resource::<TerminalBuffer>().cells.clone();
        app.world_mut().resource_mut::<State>().visible_message = Some("X".into());
        app.update();
        let terminal = app.world().resource::<TerminalBuffer>();
        let expected_updates = before
            .iter()
            .zip(&terminal.cells)
            .filter(|(before, after)| before != after)
            .count();
        assert!(expected_updates > 0);
        assert!(expected_updates < DISPLAY_WIDTH * DISPLAY_HEIGHT);
        assert_eq!(terminal.updated_glyphs, expected_updates);
        assert_eq!(
            app.world().resource::<GlyphChangeSamples>().0,
            [all_cells, 0, expected_updates]
        );
    }

    #[test]
    fn screen_layout_skips_idle_and_cursor_updates_but_reacts_to_resize() {
        let mut app = App::new();
        app.insert_resource(state(90_062));
        app.insert_resource(ActionUi::default());
        app.insert_resource(ScreenLayout::default());
        app.insert_resource(MapView::default());
        app.insert_resource(MapGesture::default());
        app.insert_resource(LayoutCalculationSamples::default());
        app.insert_resource(LayoutChangeSamples::default());
        app.world_mut().spawn((game_window(), PrimaryWindow));
        app.add_systems(
            Update,
            (update_screen_layout, sample_layout_changes).chain(),
        );

        app.update();
        let initial = app.world().resource::<ScreenLayout>().clone();
        assert_eq!(app.world().resource::<LayoutCalculationSamples>().0, 1);
        app.update();
        assert_eq!(
            app.world().resource::<LayoutChangeSamples>().0[1],
            (false, false),
            "an idle update must not rewrite layout or action-sheet state"
        );
        assert_eq!(app.world().resource::<LayoutCalculationSamples>().0, 1);

        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("test app has one primary window")
            .set_physical_cursor_position(Some(DVec2::new(12.0, 34.0)));
        app.update();
        assert_eq!(
            app.world().resource::<LayoutCalculationSamples>().0,
            1,
            "cursor movement without a resize must not recalculate layout"
        );
        assert_eq!(
            app.world().resource::<LayoutChangeSamples>().0[2],
            (false, false),
            "cursor movement must not rewrite layout or action-sheet state"
        );

        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("test app has one primary window")
            .resolution
            .set(400.0, 800.0);
        app.update();

        assert_eq!(app.world().resource::<LayoutCalculationSamples>().0, 2);
        assert!(app.world().resource::<LayoutChangeSamples>().0[3].0);
        assert_ne!(
            app.world()
                .resource::<ScreenLayout>()
                .terminal
                .rendered_size,
            initial.terminal.rendered_size
        );
    }

    #[test]
    fn winit_idle_wait_matches_the_existing_input_repeat_cadence() {
        let settings = performance_winit_settings();
        assert_eq!(
            settings.focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL)
        );
        assert_eq!(
            settings.unfocused_mode,
            UpdateMode::reactive_low_power(MOVEMENT_REPEAT_INTERVAL)
        );
    }

    #[test]
    fn window_and_application_exit_policies_match_the_target() {
        let plugin = game_window_plugin();
        #[cfg(not(target_arch = "wasm32"))]
        {
            const { assert!(APPLICATION_EXIT_ENABLED) };
            assert!(matches!(
                plugin.exit_condition,
                bevy::window::ExitCondition::OnAllClosed
            ));
            assert!(plugin.close_when_requested);
        }
        #[cfg(target_arch = "wasm32")]
        {
            const { assert!(!APPLICATION_EXIT_ENABLED) };
            assert!(matches!(
                plugin.exit_condition,
                bevy::window::ExitCondition::DontExit
            ));
            assert!(!plugin.close_when_requested);
        }
    }

    #[test]
    fn disabled_exit_policy_keeps_a_successfully_saved_game_running() {
        let mut initial = state(90_065);
        initial.pending = Some(Pending::SaveConfirm);
        initial.modal = Some(Modal::inline_prompt("save?"));
        initial.input_buffer = "old".into();
        let mut app = App::new();
        app.insert_resource(initial);
        app.insert_resource(TestExitPolicy(false));
        app.add_message::<AppExit>();
        app.add_systems(Update, finish_test_save);

        app.update();

        let state = app.world().resource::<State>();
        assert!(state.pending.is_none());
        assert!(state.modal.is_none());
        assert!(state.input_buffer.is_empty());
        assert!(
            state
                .game
                .messages
                .last()
                .is_some_and(|message| message.contains("slot test"))
        );
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    }

    #[test]
    fn enabled_exit_policy_preserves_native_save_and_exit_behavior() {
        let mut initial = state(90_066);
        initial.pending = Some(Pending::SaveConfirm);
        initial.modal = Some(Modal::inline_prompt("save?"));
        let mut app = App::new();
        app.insert_resource(initial);
        app.insert_resource(TestExitPolicy(true));
        app.add_message::<AppExit>();
        app.add_systems(Update, finish_test_save);

        app.update();

        assert_eq!(
            app.world().resource::<State>().pending,
            Some(Pending::SaveConfirm)
        );
        assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
    }

    #[test]
    fn winit_wait_shortens_only_while_automation_is_active() {
        let mut initial = state(90_064);
        initial.game.monsters.clear();
        let target = seen_travel_target(&initial.game, 2)
            .expect("the player starts with a remembered two-step route");
        let mut app = App::new();
        app.insert_resource(initial);
        app.insert_resource(performance_winit_settings());
        app.insert_resource(MapGesture::default());
        app.add_systems(Update, sync_performance_winit_settings);

        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL)
        );

        assert!(
            app.world_mut()
                .resource_mut::<State>()
                .game
                .start_travel(target)
        );
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(AUTOMATION_INTERVAL)
        );
        assert_eq!(
            app.world().resource::<WinitSettings>().unfocused_mode,
            UpdateMode::reactive_low_power(AUTOMATION_INTERVAL)
        );

        app.world_mut().resource_mut::<State>().game.cancel_travel();
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL)
        );

        assert!(
            app.world_mut()
                .resource_mut::<State>()
                .game
                .start_auto_explore()
        );
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(AUTOMATION_INTERVAL)
        );
    }

    #[test]
    fn automation_uses_elapsed_time_without_event_acceleration_or_bursts() {
        let (mut initial, target) = (90_065..90_165)
            .find_map(|seed| {
                let mut initial = state(seed);
                initial.game.monsters.clear();
                seen_travel_target(&initial.game, 4).map(|target| (initial, target))
            })
            .expect("one fixed seed has a remembered four-step route");
        assert!(initial.game.start_travel(target));
        let starting_turn = initial.game.turn;
        let mut app = App::new();
        app.insert_resource(initial);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(AutomationCadence::default());
        app.insert_resource(ActionUi::default());
        app.insert_resource(ActionPress::default());
        app.insert_resource(MapClickHistory::default());
        app.add_systems(Update, advance_automation);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
        assert!(app.world().resource::<State>().game.is_traveling());

        app.update();
        assert_eq!(
            app.world().resource::<State>().game.turn,
            starting_turn + 1,
            "an event-driven update with no elapsed time must not add a travel step"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(AUTOMATION_INTERVAL - Duration::from_micros(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_micros(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 2);

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(5));
        app.update();
        assert_eq!(
            app.world().resource::<State>().game.turn,
            starting_turn + 3,
            "a stalled frame must advance at most one travel step"
        );
    }

    fn player_context() -> ActionContext {
        ActionContext::Player
    }

    fn context_mode(context: ActionContext) -> ActionMenuMode {
        ActionMenuMode::Context { context, page: 0 }
    }

    fn contains_action(specs: &[ActionSpec], action: TouchAction) -> bool {
        specs.iter().any(|spec| spec.action == action)
    }

    fn action_commands(specs: &[ActionSpec]) -> Vec<char> {
        specs
            .iter()
            .filter_map(|spec| match spec.action {
                TouchAction::Command(command) => Some(command),
                _ => None,
            })
            .collect()
    }

    fn seen_cardinal_neighbor(game: &Game) -> Pos {
        let player = game.player.pos;
        [
            Direction::Left,
            Direction::Down,
            Direction::Up,
            Direction::Right,
        ]
        .into_iter()
        .map(|direction| {
            let (dx, dy) = direction.delta();
            player.offset(dx, dy)
        })
        .find(|position| game.pointer_tile_view(*position).known_passable)
        .expect("the starting room has a remembered cardinal neighbor")
    }

    fn deferred_test_app(
        initial_state: State,
        injected: InjectedInput,
        deferred: DeferredTargetInput,
    ) -> App {
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(Time::<()>::default());
        app.insert_resource(MovementRepeat::default());
        app.insert_resource(MessageLog::default());
        app.insert_resource(injected);
        app.insert_resource(deferred);
        app.insert_resource(MapClickHistory::default());
        app.insert_resource(ActionUi::default());
        app.add_message::<AppExit>();
        app.add_message::<RequestRedraw>();
        app.add_systems(Update, (keyboard, advance_deferred_input).chain());
        app
    }

    fn pointer_context_app(initial_state: State) -> App {
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(Touches::default());
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ActionUi::default());
        app.insert_resource(ActionPress::default());
        app.insert_resource(MapClickHistory::default());
        app.insert_resource(DeferredTargetInput::default());
        app.insert_resource(ScreenLayout {
            viewport_size: Vec2::new(984.0, 744.0),
            mode: LayoutMode::Stacked,
            terminal: calculate_terminal_layout(Vec2::new(984.0, 744.0)),
            map_hidden: false,
            action_sheet: None,
        });
        app.insert_resource(MapView::default());
        app.insert_resource(MapGesture::default());
        app.world_mut().spawn((game_window(), PrimaryWindow));
        app.add_message::<TouchInput>();
        app.add_systems(Update, (touch_screen_input_system, pointer_input).chain());
        app
    }

    fn sheet_pointer_app(initial_state: State, action_sheet: ActionSheetLayout) -> App {
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(Touches::default());
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ActionUi {
            mode: context_mode(player_context()),
            ..default()
        });
        app.insert_resource(ActionPress::default());
        app.insert_resource(InjectedInput::default());
        app.insert_resource(DeferredTargetInput::default());
        app.insert_resource(MapClickHistory::default());
        app.insert_resource(ScreenLayout {
            viewport_size: Vec2::new(984.0, 744.0),
            mode: LayoutMode::Stacked,
            terminal: calculate_terminal_layout(Vec2::new(984.0, 744.0)),
            map_hidden: false,
            action_sheet: Some(action_sheet),
        });
        app.insert_resource(MapView::default());
        app.insert_resource(MapGesture::default());
        app.world_mut().spawn((game_window(), PrimaryWindow));
        app.add_systems(Update, (action_input, pointer_input).chain());
        app
    }

    fn press_pointer_at(app: &mut App, position: Vec2) {
        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("one primary test window")
            .set_physical_cursor_position(Some(position.as_dvec2()));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
    }

    fn action_button_app(action: TouchAction) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(state(910_009));
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(Touches::default());
        app.insert_resource(ActionUi::default());
        app.insert_resource(ActionPress::default());
        app.insert_resource(InjectedInput::default());
        app.insert_resource(DeferredTargetInput::default());
        app.insert_resource(MapClickHistory::default());
        app.insert_resource(ScreenLayout::default());
        app.insert_resource(MapView::default());
        app.insert_resource(MapGesture::default());
        app.world_mut().spawn((game_window(), PrimaryWindow));
        let entity = app
            .world_mut()
            .spawn((
                Button,
                ActionButton {
                    action,
                    tone: ActionTone::Normal,
                },
                Interaction::None,
                ComputedNode {
                    size: Vec2::new(100.0, ACTION_BUTTON_HEIGHT),
                    ..default()
                },
                UiGlobalTransform::from_xy(50.0, ACTION_BUTTON_HEIGHT / 2.0),
                BackgroundColor(ACTION_BUTTON_COLOR),
                BorderColor::all(ACTION_BORDER_COLOR),
            ))
            .id();
        app.add_systems(Update, action_input);
        (app, entity)
    }

    fn set_test_button_cursor(app: &mut App, position: Vec2) {
        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("one primary test window")
            .set_physical_cursor_position(Some(position.as_dvec2()));
    }

    fn tap_terminal_cell(app: &mut App, cell: PointerCell) {
        let position = terminal_cell_position(app, cell);
        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("one primary test window")
            .set_physical_cursor_position(Some(position.as_dvec2()));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
    }

    fn terminal_cell_position(app: &App, cell: PointerCell) -> Vec2 {
        let terminal = app.world().resource::<ScreenLayout>().terminal;
        terminal.origin
            + Vec2::new(
                (cell.column as f32 + 0.5) * CELL_W * terminal.scale,
                (cell.row as f32 + 0.5) * CELL_H * terminal.scale,
            )
    }

    fn selected_tile_click_app(initial: State, target: Pos) -> App {
        let depth = initial.game.depth;
        let mode = context_mode(ActionContext::Tile {
            target,
            displayed_glyph: initial.game.glyph_at(target),
        });
        let screen = calculate_screen_layout(Vec2::new(984.0, 744.0), &initial, mode);
        let mut app = sheet_pointer_app(
            initial,
            screen
                .action_sheet
                .expect("a selected tile has an action sheet"),
        );
        *app.world_mut().resource_mut::<ActionUi>() = ActionUi {
            mode,
            context_depth: Some(depth),
            ..default()
        };
        app.world_mut().resource_mut::<MapClickHistory>().completed = Some(CompletedMapClick {
            target,
            depth,
            completed_at: Duration::ZERO,
        });
        app
    }

    fn touch_terminal_cell(app: &mut App, cell: PointerCell, id: u64) {
        let position = terminal_cell_position(app, cell);
        let window = {
            let mut windows = app
                .world_mut()
                .query_filtered::<Entity, With<PrimaryWindow>>();
            windows
                .single(app.world())
                .expect("one primary test window")
        };
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Started,
            position,
            window,
            force: None,
            id,
        });
        app.update();
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Ended,
            position,
            window,
            force: None,
            id,
        });
        app.update();
    }

    /// A minimal app running only the gesture system, at a landscape phone size.
    fn gesture_app(initial_state: State) -> App {
        let window = Vec2::new(800.0, 360.0);
        let mut app = App::new();
        app.insert_resource(initial_state);
        app.insert_resource(Touches::default());
        app.insert_resource(ActionPress::default());
        app.insert_resource(MapView::default());
        app.insert_resource(MapGesture::default());
        let mode = select_layout_mode(window, LayoutMode::Stacked);
        app.insert_resource(ScreenLayout {
            viewport_size: window,
            mode,
            terminal: calculate_terminal_layout_for(
                window,
                LayoutGeometry::for_mode(mode),
                &MapView::default(),
            ),
            map_hidden: false,
            action_sheet: None,
        });
        app.world_mut().spawn((game_window(), PrimaryWindow));
        app.add_message::<TouchInput>();
        app.add_systems(
            Update,
            (touch_screen_input_system, map_gesture_input).chain(),
        );
        app
    }

    fn touch_event(app: &mut App, phase: TouchPhase, position: Vec2, id: u64) {
        let window = {
            let mut windows = app
                .world_mut()
                .query_filtered::<Entity, With<PrimaryWindow>>();
            windows
                .single(app.world())
                .expect("one primary test window")
        };
        app.world_mut().write_message(TouchInput {
            phase,
            position,
            window,
            force: None,
            id,
        });
    }

    /// Re-derives the layout from the app's current zoom/pan, the way the real
    /// layout pass does between frames.
    fn refresh_gesture_layout(app: &mut App) {
        let view = *app.world().resource::<MapView>();
        let window = app.world().resource::<ScreenLayout>().viewport_size;
        let mode = app.world().resource::<ScreenLayout>().mode;
        app.world_mut().resource_mut::<ScreenLayout>().terminal =
            calculate_terminal_layout_for(window, LayoutGeometry::for_mode(mode), &view);
    }

    fn pinch(app: &mut App, from: f32, to: f32) {
        let centre = app
            .world()
            .resource::<ScreenLayout>()
            .terminal
            .map_pane()
            .center();
        let start = (Vec2::new(-from / 2.0, 0.0), Vec2::new(from / 2.0, 0.0));
        touch_event(app, TouchPhase::Started, centre + start.0, 1);
        touch_event(app, TouchPhase::Started, centre + start.1, 2);
        app.update();
        refresh_gesture_layout(app);
        touch_event(
            app,
            TouchPhase::Moved,
            centre + Vec2::new(-to / 2.0, 0.0),
            1,
        );
        touch_event(app, TouchPhase::Moved, centre + Vec2::new(to / 2.0, 0.0), 2);
        app.update();
        refresh_gesture_layout(app);
    }

    fn release_all(app: &mut App, ids: &[u64]) {
        let centre = app
            .world()
            .resource::<ScreenLayout>()
            .terminal
            .map_pane()
            .center();
        for &id in ids {
            touch_event(app, TouchPhase::Ended, centre, id);
        }
        app.update();
        refresh_gesture_layout(app);
    }

    #[test]
    fn pinching_zooms_within_bounds_and_clamps_at_both_ends() {
        let mut app = gesture_app(state(90_500));
        let max = app.world().resource::<ScreenLayout>().terminal.max_zoom();
        assert!(max > 1.0, "a landscape phone must allow zooming in");

        pinch(&mut app, 100.0, 200.0);
        let zoomed = app.world().resource::<MapView>().zoom;
        assert!(
            (zoomed - 2.0).abs() < 0.01,
            "doubling the finger distance doubles the zoom, got {zoomed}"
        );
        release_all(&mut app, &[1, 2]);

        // Spreading far past the cap clamps rather than running away.
        pinch(&mut app, 20.0, 4000.0);
        let clamped = app.world().resource::<MapView>().zoom;
        assert!(
            (clamped - max).abs() < 0.01,
            "zoom must clamp to {max}, got {clamped}"
        );
        release_all(&mut app, &[1, 2]);

        // Pinching back in cannot go below fit.
        pinch(&mut app, 4000.0, 5.0);
        assert!(
            (app.world().resource::<MapView>().zoom - 1.0).abs() < 0.01,
            "zoom must clamp at fit"
        );
    }

    #[test]
    fn pan_clamps_at_the_map_edges_and_centres_an_unzoomed_axis() {
        let mut app = gesture_app(state(90_501));
        pinch(&mut app, 100.0, 300.0);
        release_all(&mut app, &[1, 2]);
        let layout = app.world().resource::<ScreenLayout>().terminal;
        let pane = layout.map_pane().size();
        let content = layout.map_content_size();
        assert!(
            content.x > pane.x && content.y > pane.y,
            "zoomed in on both axes"
        );

        // Dragging far past the edge stops at the edge, never beyond.
        for target in [Vec2::splat(10_000.0), Vec2::splat(-10_000.0)] {
            let clamped = layout.clamp_pan(target);
            assert!(
                clamped.x <= 0.0 && clamped.x >= pane.x - content.x,
                "pan x {} escaped [{}, 0]",
                clamped.x,
                pane.x - content.x
            );
            assert!(
                clamped.y <= 0.0 && clamped.y >= pane.y - content.y,
                "pan y {} escaped [{}, 0]",
                clamped.y,
                pane.y - content.y
            );
        }
        // At fit the content matches the pane, so both axes centre at zero.
        let fit = calculate_terminal_layout_for(
            Vec2::new(800.0, 360.0),
            layout.geometry,
            &MapView::default(),
        );
        assert_eq!(fit.clamp_pan(Vec2::splat(500.0)), Vec2::ZERO);
    }

    #[test]
    fn a_short_touch_stays_a_tap_and_a_long_drag_pans_without_tapping() {
        let mut app = gesture_app(state(90_502));
        pinch(&mut app, 100.0, 300.0);
        release_all(&mut app, &[1, 2]);
        let start = app
            .world()
            .resource::<ScreenLayout>()
            .terminal
            .map_pane()
            .center();

        // Under the slop threshold: still a tap, reported on release.
        touch_event(&mut app, TouchPhase::Started, start, 7);
        app.update();
        touch_event(
            &mut app,
            TouchPhase::Moved,
            start + Vec2::new(PAN_SLOP / 2.0, 0.0),
            7,
        );
        app.update();
        assert!(!app.world().resource::<MapGesture>().owns_touch());
        let before = app.world().resource::<MapView>().pan;
        touch_event(&mut app, TouchPhase::Ended, start, 7);
        app.update();
        assert_eq!(
            app.world().resource::<MapGesture>().released_tap,
            Some(start),
            "a sub-slop touch must still be delivered as a tap"
        );
        assert_eq!(
            app.world().resource::<MapView>().pan,
            before,
            "a sub-slop touch must not pan"
        );

        // Past the slop threshold: a pan, and no tap on release.
        touch_event(&mut app, TouchPhase::Started, start, 8);
        app.update();
        touch_event(
            &mut app,
            TouchPhase::Moved,
            start - Vec2::new(PAN_SLOP * 4.0, 0.0),
            8,
        );
        app.update();
        assert!(
            app.world().resource::<MapGesture>().owns_touch(),
            "a drag past slop must claim the touch"
        );
        assert_ne!(
            app.world().resource::<MapView>().pan,
            before,
            "a drag past slop must pan"
        );
        touch_event(&mut app, TouchPhase::Ended, start, 8);
        app.update();
        assert_eq!(
            app.world().resource::<MapGesture>().released_tap,
            None,
            "a completed pan must not also fire a tap"
        );
    }

    #[test]
    fn one_finger_never_pans_at_fit_zoom() {
        let mut app = gesture_app(state(90_503));
        let start = app
            .world()
            .resource::<ScreenLayout>()
            .terminal
            .map_pane()
            .center();
        touch_event(&mut app, TouchPhase::Started, start, 3);
        app.update();
        touch_event(
            &mut app,
            TouchPhase::Moved,
            start + Vec2::new(200.0, 120.0),
            3,
        );
        app.update();
        assert_eq!(
            app.world().resource::<MapView>().pan,
            Vec2::ZERO,
            "unzoomed play must behave exactly as before"
        );
        assert!(!app.world().resource::<MapGesture>().owns_touch());
        assert!(!app.world().resource::<MapGesture>().active);
    }

    #[test]
    fn a_pinch_never_leaves_a_tap_behind() {
        let mut app = gesture_app(state(90_504));
        pinch(&mut app, 100.0, 250.0);
        assert!(
            app.world().resource::<MapGesture>().owns_touch(),
            "a live pinch owns the touch so no button can arm"
        );
        release_all(&mut app, &[1, 2]);
        assert_eq!(
            app.world().resource::<MapGesture>().released_tap,
            None,
            "lifting from a pinch must not be read as a tap"
        );
    }

    #[test]
    fn auto_follow_keeps_the_player_visible_while_zoomed() {
        let mut app = gesture_app(state(90_505));
        app.add_systems(Update, follow_player_while_zoomed.after(map_gesture_input));
        pinch(&mut app, 100.0, 400.0);
        release_all(&mut app, &[1, 2]);
        assert!(app.world().resource::<MapView>().zoom > 1.0);

        // Walk the player across the level and check it never leaves the pane.
        for step in 0..40 {
            {
                let mut state = app.world_mut().resource_mut::<State>();
                let next = Pos::new(
                    (state.game.player.pos.x + 1).min(DISPLAY_WIDTH as i32 - 1),
                    state.game.player.pos.y,
                );
                state.game.player.pos = next;
            }
            app.update();
            refresh_gesture_layout(&mut app);
            let layout = app.world().resource::<ScreenLayout>().terminal;
            let player = app.world().resource::<State>().game.player.pos;
            let cell = layout.cell_rect(PointerCell {
                column: player.x as usize,
                row: DUNGEON_FIRST_ROW + player.y as usize - 1,
            });
            assert!(
                layout.map_pane().contains(cell.center()),
                "player left the zoomed view at step {step}"
            );
        }
    }

    #[test]
    fn tapping_the_player_opens_player_actions_without_executing_a_turn() {
        let initial = state(91_000);
        let player = initial.game.player.pos;
        let turn = initial.game.turn;
        let mut app = pointer_context_app(initial);
        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: player.x as usize,
                row: DUNGEON_FIRST_ROW + player.y as usize - 1,
            },
        );
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(ActionContext::Player)
        );
        assert_eq!(app.world().resource::<State>().game.turn, turn);
    }

    #[test]
    fn tapping_the_status_row_opens_the_same_player_actions() {
        let mut app = pointer_context_app(state(910_001));
        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: DISPLAY_WIDTH - 1,
                row: STATUS_ROW,
            },
        );
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(ActionContext::Player)
        );
    }

    #[test]
    fn tapping_another_dungeon_cell_opens_an_exact_tile_context() {
        let initial = state(910_002);
        let target = seen_passable_neighbor(&initial.game);
        let glyph = initial.game.glyph_at(target);
        let mut app = pointer_context_app(initial);
        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            },
        );
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(ActionContext::Tile {
                target,
                displayed_glyph: glyph,
            })
        );
    }

    #[test]
    fn completed_same_cell_double_click_starts_exact_travel_and_suppresses_a_triple_tail() {
        let mut initial = state(9_100_021);
        initial.game.monsters.clear();
        let target = seen_travel_target(&initial.game, 2).expect("known travel target");
        let turn = initial.game.turn;
        let mut app = selected_tile_click_app(initial, target);
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(400));
        tap_terminal_cell(&mut app, cell);

        assert_eq!(
            app.world().resource::<State>().game.travel_mode(),
            Some(mrzavec::game::TravelMode::Destination(target))
        );
        assert_eq!(app.world().resource::<State>().game.turn, turn);
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            ActionMenuMode::Closed
        );
        assert!(
            app.world()
                .resource::<MapClickHistory>()
                .suppressed
                .is_some()
        );

        app.world_mut().resource_mut::<ScreenLayout>().action_sheet = None;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(50));
        tap_terminal_cell(&mut app, cell);
        assert_eq!(
            app.world().resource::<State>().game.travel_mode(),
            Some(mrzavec::game::TravelMode::Destination(target)),
            "a third same-target click inside the original 500 ms window is gesture tail"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(51));
        tap_terminal_cell(&mut app, cell);
        assert!(
            !app.world().resource::<State>().game.is_traveling(),
            "same-target input after the original multi-click window cancels normally"
        );
    }

    #[test]
    fn suppression_candidate_completed_after_deadline_cancels_without_an_automation_step() {
        let mut initial = state(9_100_021);
        initial.game.monsters.clear();
        let target = seen_travel_target(&initial.game, 2).expect("known travel target");
        let turn = initial.game.turn;
        let mut app = selected_tile_click_app(initial, target);
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let position = terminal_cell_position(&app, cell);

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(400));
        tap_terminal_cell(&mut app, cell);
        assert!(app.world().resource::<State>().game.is_traveling());

        app.world_mut().resource_mut::<ScreenLayout>().action_sheet = None;
        app.insert_resource(AutomationCadence {
            active: true,
            remaining: Duration::ZERO,
        });
        app.add_systems(Update, advance_automation.after(pointer_input));

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(90));
        set_test_button_cursor(&mut app, position);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(
            app.world().resource::<State>().game.turn,
            turn,
            "automation pauses while a possible gesture tail is held"
        );
        assert!(
            app.world()
                .resource::<MapClickHistory>()
                .armed
                .is_some_and(|click| click.suppress_until.is_some())
        );

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(20));
        app.update();
        assert_eq!(
            app.world().resource::<State>().game.turn,
            turn,
            "crossing the deadline while held must not allow an automatic turn"
        );
        assert!(app.world().resource::<State>().game.is_traveling());

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();

        assert!(
            !app.world().resource::<State>().game.is_traveling(),
            "a click completed after the deadline cancels travel normally"
        );
        assert_eq!(app.world().resource::<State>().game.turn, turn);
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(ActionContext::Tile {
                target,
                displayed_glyph: app.world().resource::<State>().game.glyph_at(target),
            })
        );
        let clicks = app.world().resource::<MapClickHistory>();
        assert!(clicks.armed.is_none());
        assert!(clicks.suppressed.is_none());
        assert_eq!(clicks.completed.map(|click| click.target), Some(target));
    }

    #[test]
    fn dragging_a_suppression_candidate_cancels_travel_and_clears_click_history() {
        let mut initial = state(9_100_021);
        initial.game.monsters.clear();
        let target = seen_travel_target(&initial.game, 2).expect("known travel target");
        let mut app = selected_tile_click_app(initial, target);
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let other = PointerCell {
            column: if cell.column + 1 < DISPLAY_WIDTH {
                cell.column + 1
            } else {
                cell.column - 1
            },
            row: cell.row,
        };
        let target_position = terminal_cell_position(&app, cell);
        let other_position = terminal_cell_position(&app, other);

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(400));
        tap_terminal_cell(&mut app, cell);
        assert!(app.world().resource::<State>().game.is_traveling());
        app.world_mut().resource_mut::<ScreenLayout>().action_sheet = None;

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(50));
        set_test_button_cursor(&mut app, target_position);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);

        set_test_button_cursor(&mut app, other_position);
        app.update();

        assert!(
            !app.world().resource::<State>().game.is_traveling(),
            "leaving the target disqualifies suppression and cancels travel"
        );
        let clicks = app.world().resource::<MapClickHistory>();
        assert!(clicks.armed.is_none());
        assert!(clicks.completed.is_none());
        assert!(clicks.suppressed.is_none());
    }

    #[test]
    fn double_click_does_not_offer_hidden_exact_travel_through_a_visible_monster() {
        let mut initial = state(9_100_026);
        initial.game.monsters.clear();
        let target = seen_cardinal_neighbor(&initial.game);
        let monster = mrzavec::monster::create(
            initial.game.next_id,
            0,
            target,
            initial.game.depth,
            &mut initial.game.rng,
        );
        initial.game.monsters.push(monster);
        assert!(initial.game.pointer_tile_view(target).visible_monster);
        assert!(initial.game.can_travel_to(target));
        assert!(!contains_action(
            &tile_actions(&initial, target, initial.game.glyph_at(target)),
            TouchAction::TravelTo(target)
        ));
        let expected_mode = context_mode(ActionContext::Tile {
            target,
            displayed_glyph: initial.game.glyph_at(target),
        });
        let mut app = selected_tile_click_app(initial, target);

        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            },
        );

        assert!(!app.world().resource::<State>().game.is_traveling());
        assert_eq!(app.world().resource::<ActionUi>().mode, expected_mode);
    }

    #[test]
    fn completed_double_click_on_unexplored_space_starts_directed_exploration() {
        let mut initial = state(9_100_022);
        initial.game.monsters.clear();
        let target = initial
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (!cell.seen && initial.game.can_auto_explore_toward(pos)).then_some(pos)
            })
            .expect("generated level has an explorable unseen coordinate");
        let actions = tile_actions(&initial, target, initial.game.glyph_at(target));
        assert!(contains_action(
            &actions,
            TouchAction::ExploreToward(target)
        ));
        let mut app = selected_tile_click_app(initial, target);

        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            },
        );

        assert_eq!(
            app.world().resource::<State>().game.travel_mode(),
            Some(mrzavec::game::TravelMode::ExploreToward(target))
        );
    }

    #[test]
    fn failed_directed_double_click_does_not_install_success_suppression() {
        let mut initial = state(9_100_027);
        initial.game.monsters.clear();
        let target = initial
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (!cell.seen && initial.game.can_auto_explore_toward(pos)).then_some(pos)
            })
            .expect("generated level has an explorable unseen coordinate");
        initial.game.player.conditions.blind = true;
        let mut app = selected_tile_click_app(initial, target);

        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            },
        );

        assert!(!app.world().resource::<State>().game.is_traveling());
        let clicks = app.world().resource::<MapClickHistory>();
        assert!(clicks.suppressed.is_none());
        assert_eq!(clicks.completed.map(|click| click.target), Some(target));
    }

    #[test]
    fn repeated_touch_taps_and_known_unreachable_double_clicks_do_not_start_hidden_fallbacks() {
        let mut touch_state = state(9_100_024);
        touch_state.game.monsters.clear();
        let target = touch_state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (!cell.seen && touch_state.game.can_auto_explore_toward(pos)).then_some(pos)
            })
            .expect("generated level has an explorable unseen coordinate");
        let target_cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let mut touch_app = pointer_context_app(touch_state);
        touch_terminal_cell(&mut touch_app, target_cell, 7);
        touch_terminal_cell(&mut touch_app, target_cell, 8);
        assert!(!touch_app.world().resource::<State>().game.is_traveling());
        assert!(
            touch_app
                .world()
                .resource::<MapClickHistory>()
                .completed
                .is_none()
        );

        let mut unreachable_state = state(9_100_025);
        unreachable_state.game.monsters.clear();
        let unreachable = unreachable_state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (cell.seen
                    && pos != unreachable_state.game.player.pos
                    && !unreachable_state.game.can_travel_to(pos))
                .then_some(pos)
            })
            .expect("starting memory contains a known unavailable tile");
        let expected_mode = context_mode(ActionContext::Tile {
            target: unreachable,
            displayed_glyph: unreachable_state.game.glyph_at(unreachable),
        });
        let mut unreachable_app = selected_tile_click_app(unreachable_state, unreachable);
        tap_terminal_cell(
            &mut unreachable_app,
            PointerCell {
                column: unreachable.x as usize,
                row: DUNGEON_FIRST_ROW + unreachable.y as usize - 1,
            },
        );
        assert!(
            !unreachable_app
                .world()
                .resource::<State>()
                .game
                .is_traveling()
        );
        assert_eq!(
            unreachable_app.world().resource::<ActionUi>().mode,
            expected_mode
        );
    }

    #[test]
    fn simultaneous_touch_and_mouse_input_does_not_create_mouse_click_history() {
        let initial = state(9_100_030);
        let target = seen_passable_neighbor(&initial.game);
        let mut app = pointer_context_app(initial);
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let position = terminal_cell_position(&app, cell);
        let window = {
            let mut windows = app
                .world_mut()
                .query_filtered::<Entity, With<PrimaryWindow>>();
            windows
                .single(app.world())
                .expect("one primary test window")
        };

        set_test_button_cursor(&mut app, position);
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Started,
            position,
            window,
            force: None,
            id: 30,
        });
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();

        {
            let clicks = app.world().resource::<MapClickHistory>();
            assert!(clicks.armed.is_none());
            assert!(clicks.completed.is_none());
        }

        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Ended,
            position,
            window,
            force: None,
            id: 30,
        });
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();

        tap_terminal_cell(&mut app, cell);
        assert!(
            !app.world().resource::<State>().game.is_traveling(),
            "a later mouse click must be the first click of a new pair"
        );
        assert_eq!(
            app.world()
                .resource::<MapClickHistory>()
                .completed
                .map(|click| click.target),
            Some(target)
        );
    }

    #[test]
    fn unavailable_second_click_does_not_recalculate_an_unchanged_sheet() {
        let mut initial = state(9_100_028);
        initial.game.monsters.clear();
        let target = initial
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (cell.seen && pos != initial.game.player.pos && !initial.game.can_travel_to(pos))
                    .then_some(pos)
            })
            .expect("starting memory contains a known unavailable tile");
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let mut app = selected_tile_click_app(initial, target);
        app.insert_resource(LayoutCalculationSamples::default());
        app.add_systems(Update, update_screen_layout.after(pointer_input));
        app.update();
        let baseline = app.world().resource::<LayoutCalculationSamples>().0;

        tap_terminal_cell(&mut app, cell);

        assert!(!app.world().resource::<State>().game.is_traveling());
        assert_eq!(
            app.world().resource::<LayoutCalculationSamples>().0,
            baseline,
            "arming and completing an unavailable second click leave the sheet unchanged"
        );
    }

    #[test]
    fn depth_change_proactively_clears_every_click_history_phase() {
        let initial = state(9_100_029);
        let depth = initial.game.depth;
        let target = seen_passable_neighbor(&initial.game);
        let mut app = pointer_context_app(initial);
        *app.world_mut().resource_mut::<MapClickHistory>() = MapClickHistory {
            armed: Some(ArmedMapClick {
                target,
                depth,
                canceled: false,
                suppress_until: None,
            }),
            completed: Some(CompletedMapClick {
                target,
                depth,
                completed_at: Duration::ZERO,
            }),
            suppressed: Some(SuppressedMapClick {
                target,
                depth,
                expires_at: MAP_DOUBLE_CLICK_INTERVAL,
            }),
        };
        app.world_mut().resource_mut::<State>().game.depth += 1;

        app.update();

        let clicks = app.world().resource::<MapClickHistory>();
        assert!(clicks.armed.is_none());
        assert!(clicks.completed.is_none());
        assert!(clicks.suppressed.is_none());
    }

    #[test]
    fn double_click_timeout_and_map_drag_do_not_start_automation() {
        let mut initial = state(9_100_023);
        initial.game.monsters.clear();
        let target = seen_travel_target(&initial.game, 2).expect("known travel target");
        let cell = PointerCell {
            column: target.x as usize,
            row: DUNGEON_FIRST_ROW + target.y as usize - 1,
        };
        let mut timed_out_state = state(9_100_023);
        timed_out_state.game.monsters.clear();
        let mut timed_out = selected_tile_click_app(timed_out_state, target);
        timed_out
            .world_mut()
            .resource_mut::<Time>()
            .advance_by(MAP_DOUBLE_CLICK_INTERVAL + Duration::from_millis(1));
        tap_terminal_cell(&mut timed_out, cell);
        assert!(!timed_out.world().resource::<State>().game.is_traveling());

        let mut dragged = selected_tile_click_app(initial, target);
        let target_position = terminal_cell_position(&dragged, cell);
        set_test_button_cursor(&mut dragged, target_position);
        dragged
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        dragged.update();
        dragged
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);
        let other = PointerCell {
            column: if cell.column + 1 < DISPLAY_WIDTH {
                cell.column + 1
            } else {
                cell.column - 1
            },
            row: cell.row,
        };
        let other_position = terminal_cell_position(&dragged, other);
        set_test_button_cursor(&mut dragged, other_position);
        dragged.update();
        set_test_button_cursor(&mut dragged, target_position);
        dragged
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        dragged.update();
        assert!(!dragged.world().resource::<State>().game.is_traveling());
        dragged
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();

        tap_terminal_cell(&mut dragged, cell);
        assert!(
            !dragged.world().resource::<State>().game.is_traveling(),
            "a click after a canceled second click must start a fresh pair"
        );
        assert_eq!(
            dragged
                .world()
                .resource::<MapClickHistory>()
                .completed
                .map(|click| click.target),
            Some(target)
        );
    }

    #[test]
    fn tapping_during_travel_cancels_it_and_opens_the_new_context_on_the_same_tap() {
        let mut initial = state(910_003);
        let destination = seen_travel_target(&initial.game, 2).expect("known travel target");
        assert!(initial.game.start_travel(destination));
        let target = seen_passable_neighbor(&initial.game);
        let glyph = initial.game.glyph_at(target);
        let mut app = pointer_context_app(initial);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(AutomationCadence {
            active: true,
            remaining: AUTOMATION_INTERVAL,
        });
        app.insert_resource(ActionPress::default());
        app.insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(AUTOMATION_INTERVAL),
            unfocused_mode: UpdateMode::reactive_low_power(AUTOMATION_INTERVAL),
        });
        app.add_systems(
            Update,
            (advance_automation, sync_performance_winit_settings)
                .chain()
                .after(pointer_input),
        );
        tap_terminal_cell(
            &mut app,
            PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            },
        );
        assert!(!app.world().resource::<State>().game.is_traveling());
        assert!(!app.world().resource::<AutomationCadence>().active);
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL)
        );
        assert_eq!(
            app.world().resource::<WinitSettings>().unfocused_mode,
            UpdateMode::reactive_low_power(MOVEMENT_REPEAT_INTERVAL)
        );
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(ActionContext::Tile {
                target,
                displayed_glyph: glyph,
            })
        );
    }

    #[test]
    fn tapping_outside_a_sheet_closes_without_retargeting_the_map() {
        let initial = state(910_004);
        let turn = initial.game.turn;
        let sheet = calculate_screen_layout(
            Vec2::new(984.0, 744.0),
            &initial,
            context_mode(player_context()),
        )
        .action_sheet
        .unwrap();
        let mut app = sheet_pointer_app(initial, sheet);
        press_pointer_at(&mut app, Vec2::new(1.0, 1.0));
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            ActionMenuMode::Closed
        );
        assert_eq!(app.world().resource::<State>().game.turn, turn);

        let status_initial = state(910_040);
        let selected = Pos::new(1, (STATUS_ROW - DUNGEON_FIRST_ROW) as i32);
        let selected_mode = context_mode(ActionContext::Tile {
            target: selected,
            displayed_glyph: status_initial.game.glyph_at(selected),
        });
        let status_sheet =
            calculate_screen_layout(Vec2::new(984.0, 744.0), &status_initial, selected_mode)
                .action_sheet
                .unwrap();
        let mut status_app = sheet_pointer_app(status_initial, status_sheet.clone());
        let status_depth = status_app.world().resource::<State>().game.depth;
        *status_app.world_mut().resource_mut::<ActionUi>() = ActionUi {
            mode: selected_mode,
            context_depth: Some(status_depth),
            ..default()
        };
        let status_position = [0, DISPLAY_WIDTH - 1]
            .into_iter()
            .map(|column| {
                terminal_cell_position(
                    &status_app,
                    PointerCell {
                        column,
                        row: STATUS_ROW,
                    },
                )
            })
            .find(|position| {
                position.x < status_sheet.left
                    || position.x >= status_sheet.left + status_sheet.width
                    || position.y < status_sheet.top
                    || position.y >= status_sheet.top + status_sheet.height
            })
            .expect("one edge of the status row is outside a half-width sheet");
        press_pointer_at(&mut status_app, status_position);
        assert_eq!(
            status_app.world().resource::<ActionUi>().mode,
            ActionMenuMode::Closed,
            "an outside status click dismisses the sheet without same-event retargeting"
        );
    }

    #[test]
    fn tapping_unused_panel_space_does_not_close_or_retarget() {
        let initial = state(910_005);
        let sheet = calculate_screen_layout(
            Vec2::new(984.0, 744.0),
            &initial,
            context_mode(player_context()),
        )
        .action_sheet
        .unwrap();
        let inside = Vec2::new(sheet.left + 2.0, sheet.top + 2.0);
        let mut app = sheet_pointer_app(initial, sheet);
        press_pointer_at(&mut app, inside);
        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            context_mode(player_context())
        );
    }

    #[test]
    fn tapping_outside_a_prompt_injects_escape_through_the_keyboard_path() {
        let mut initial = state(910_006);
        initial.pending = Some(Pending::QuitConfirm);
        initial.modal = Some(Modal::inline_prompt("quit?"));
        let sheet =
            calculate_screen_layout(Vec2::new(984.0, 744.0), &initial, ActionMenuMode::Closed)
                .action_sheet
                .unwrap();
        let mut app = sheet_pointer_app(initial, sheet);
        press_pointer_at(&mut app, Vec2::new(1.0, 1.0));
        assert_eq!(app.world().resource::<InjectedInput>().0, Some('\u{1b}'));
    }

    #[test]
    fn tapping_outside_a_prompt_never_overwrites_queued_input() {
        let mut initial = state(910_061);
        initial.pending = Some(Pending::QuitConfirm);
        initial.modal = Some(Modal::inline_prompt("quit?"));
        let sheet =
            calculate_screen_layout(Vec2::new(984.0, 744.0), &initial, ActionMenuMode::Closed)
                .action_sheet
                .unwrap();
        let mut app = sheet_pointer_app(initial, sheet);
        app.world_mut().resource_mut::<InjectedInput>().0 = Some('e');
        press_pointer_at(&mut app, Vec2::new(1.0, 1.0));
        assert_eq!(app.world().resource::<InjectedInput>().0, Some('e'));
    }

    #[test]
    fn direction_prompts_accept_map_relative_taps_outside_the_sheet() {
        let mut initial = state(910_007);
        initial.pending = Some(Pending::MoveDirection);
        initial.modal = Some(Modal::inline_prompt("direction?"));
        let target = Pos::new(
            if initial.game.player.pos.x == 0 {
                DISPLAY_WIDTH as i32 - 1
            } else {
                0
            },
            1,
        );
        let expected = direction_text(initial.game.player.pos, target)
            .map(|(direction, _)| direction)
            .unwrap();
        let screen =
            calculate_screen_layout(Vec2::new(984.0, 744.0), &initial, ActionMenuMode::Closed);
        let terminal = screen.terminal;
        let sheet = screen.action_sheet.unwrap();
        let position = terminal.origin
            + Vec2::new(
                (target.x as f32 + 0.5) * CELL_W * terminal.scale,
                (DUNGEON_FIRST_ROW as f32 + 0.5) * CELL_H * terminal.scale,
            );
        assert!(position.y < sheet.top);
        let mut app = sheet_pointer_app(initial, sheet);
        press_pointer_at(&mut app, position);
        assert_eq!(app.world().resource::<InjectedInput>().0, Some(expected));
    }

    #[test]
    fn glyph_identification_prompts_accept_the_rendered_map_glyph() {
        let mut initial = state(910_008);
        initial.pending = Some(Pending::IdentifyGlyph);
        initial.modal = Some(Modal::inline_prompt("glyph?"));
        let target = Pos::new(0, 1);
        let expected = initial.game.glyph_at(target);
        let screen =
            calculate_screen_layout(Vec2::new(984.0, 744.0), &initial, ActionMenuMode::Closed);
        let terminal = screen.terminal;
        let sheet = screen.action_sheet.unwrap();
        let position = terminal.origin
            + Vec2::new(
                (target.x as f32 + 0.5) * CELL_W * terminal.scale,
                (DUNGEON_FIRST_ROW as f32 + 0.5) * CELL_H * terminal.scale,
            );
        assert!(position.y < sheet.top);
        let mut app = sheet_pointer_app(initial, sheet);
        press_pointer_at(&mut app, position);
        assert_eq!(app.world().resource::<InjectedInput>().0, Some(expected));
    }

    #[test]
    fn dragging_away_cancels_a_pressed_action_even_if_release_returns_inside() {
        let (mut app, entity) = action_button_app(TouchAction::Command('.'));
        set_test_button_cursor(&mut app, Vec2::new(50.0, ACTION_BUTTON_HEIGHT / 2.0));
        *app.world_mut()
            .entity_mut(entity)
            .get_mut::<Interaction>()
            .unwrap() = Interaction::Pressed;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();

        set_test_button_cursor(&mut app, Vec2::new(200.0, 200.0));
        app.update();
        set_test_button_cursor(&mut app, Vec2::new(50.0, ACTION_BUTTON_HEIGHT / 2.0));
        *app.world_mut()
            .entity_mut(entity)
            .get_mut::<Interaction>()
            .unwrap() = Interaction::Hovered;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        assert!(app.world().resource::<InjectedInput>().0.is_none());
        assert!(app.world().resource::<ActionPress>().armed.is_none());
    }

    #[test]
    fn a_second_pointer_cannot_replace_the_armed_action() {
        let mut press = ActionPress::default();
        let first = ArmedActionButton {
            entity: Entity::from_bits(1),
            action: TouchAction::Command('.'),
            pointer: ActionPointer::Mouse,
            canceled: false,
        };
        let second = ArmedActionButton {
            entity: Entity::from_bits(2),
            action: TouchAction::Command('s'),
            pointer: ActionPointer::Touch(7),
            canceled: false,
        };
        assert!(press.try_arm(first));
        assert!(!press.try_arm(second));
        assert_eq!(press.armed, Some(first));
    }

    #[test]
    fn navigation_button_activation_does_not_mark_simulation_state_changed() {
        let (mut app, entity) = action_button_app(TouchAction::OpenAllCommands);
        let depth = app.world().resource::<State>().game.depth;
        {
            let mut ui = app.world_mut().resource_mut::<ActionUi>();
            ui.mode = context_mode(player_context());
            ui.context_depth = Some(depth);
        }
        app.insert_resource(StateChangeSamples::default());
        app.add_systems(Update, sample_state_changes.after(action_input));
        app.update();
        app.world_mut()
            .resource_mut::<StateChangeSamples>()
            .0
            .clear();

        set_test_button_cursor(&mut app, Vec2::new(50.0, ACTION_BUTTON_HEIGHT / 2.0));
        *app.world_mut()
            .entity_mut(entity)
            .get_mut::<Interaction>()
            .unwrap() = Interaction::Pressed;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();

        *app.world_mut()
            .entity_mut(entity)
            .get_mut::<Interaction>()
            .unwrap() = Interaction::Hovered;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();

        assert_eq!(
            app.world().resource::<ActionUi>().mode,
            ActionMenuMode::CommandCategories {
                context: player_context(),
                page: 0,
            }
        );
        assert_eq!(
            app.world().resource::<StateChangeSamples>().0,
            vec![false, false]
        );
    }

    /// The viewports the prompt requires a measured report for. Kept in one
    /// place so the table test and the mode tests cannot drift apart.
    const REPORTED_VIEWPORTS: &[(f32, f32, &str)] = &[
        (360.0, 740.0, "portrait phone"),
        (400.0, 800.0, "portrait phone"),
        (800.0, 360.0, "landscape phone"),
        (844.0, 390.0, "landscape phone"),
        (926.0, 428.0, "landscape phone"),
        (1024.0, 600.0, "small landscape tablet"),
        (1200.0, 800.0, "the trade-off case"),
        (1440.0, 900.0, "desktop"),
        (1920.0, 1080.0, "desktop"),
    ];

    #[test]
    fn portrait_viewports_stay_stacked_and_landscape_viewports_split() {
        for &(w, h, note) in REPORTED_VIEWPORTS {
            let window = Vec2::new(w, h);
            let mode = select_layout_mode(window, LayoutMode::Stacked);
            if h > w {
                assert_eq!(
                    mode,
                    LayoutMode::Stacked,
                    "{w}x{h} ({note}) is portrait and must stay stacked"
                );
            }
            // Whatever is chosen must never cost more map scale than the
            // tolerance allows.
            if let Some(sidebar) = mode.sidebar() {
                let stacked = geometry_scale(window, LayoutGeometry::stacked());
                let split = geometry_scale(window, LayoutGeometry::side_by_side(sidebar));
                assert!(
                    split >= stacked * (SIDEBAR_SCALE_TOLERANCE - LAYOUT_MODE_HYSTERESIS),
                    "{w}x{h} ({note}) split to {sidebar} cols at {split} against stacked {stacked}"
                );
            }
        }
    }

    /// Emits the measured table the prompt asks to report. Not an assertion of
    /// specific widths — those are free to move as the tolerance is tuned — but
    /// it fails if a landscape phone ever stops splitting, which is the case
    /// the whole feature exists for.
    #[test]
    fn measured_layout_table() {
        let mut rows = String::from(
            "\nviewport    mode          sidebar  stacked-scale  split-scale  map px\n",
        );
        for &(w, h, note) in REPORTED_VIEWPORTS {
            let window = Vec2::new(w, h);
            let mode = select_layout_mode(window, LayoutMode::Stacked);
            let stacked = geometry_scale(window, LayoutGeometry::stacked());
            let geometry = LayoutGeometry::for_mode(mode);
            let layout = calculate_terminal_layout_for(window, geometry, &MapView::default());
            let map = layout.map_pane().size();
            rows.push_str(&format!(
                "{:>4}x{:<4}  {:<12}  {:>7}  {:>13.3}  {:>11.3}  {:>4.0}x{:<4.0} {note}\n",
                w as u32,
                h as u32,
                match mode {
                    LayoutMode::Stacked => "Stacked",
                    LayoutMode::SideBySide { .. } => "SideBySide",
                },
                mode.sidebar()
                    .map_or_else(|| "-".to_string(), |s| s.to_string()),
                stacked,
                layout.scale,
                map.x,
                map.y,
            ));
            if w > h && h <= 430.0 {
                assert!(
                    mode.sidebar().is_some(),
                    "landscape phone {w}x{h} must split"
                );
            }
        }
        println!("{rows}");
    }

    #[test]
    fn layout_mode_does_not_oscillate_when_sweeping_the_boundary() {
        // Sweep widths up and back down at a fixed height, feeding each result
        // back in as the previous mode. Every width must settle on one mode
        // regardless of the direction it was approached from, except inside the
        // hysteresis band where sticking to the incumbent is the point.
        let height = 700.0;
        let mut mode = LayoutMode::Stacked;
        let mut upward = Vec::new();
        for step in 0..120 {
            let width = 600.0 + step as f32 * 10.0;
            mode = select_layout_mode(Vec2::new(width, height), mode);
            upward.push((width, mode));
        }
        let mut downward = Vec::new();
        for step in (0..120).rev() {
            let width = 600.0 + step as f32 * 10.0;
            mode = select_layout_mode(Vec2::new(width, height), mode);
            downward.push((width, mode));
        }
        downward.reverse();
        // Every settled width is a fixed point: re-evaluating a viewport at the
        // mode it is already in must not move it. This is the property that
        // actually prevents flapping.
        for sweep in [&upward, &downward] {
            for &(width, settled) in sweep {
                assert_eq!(
                    select_layout_mode(Vec2::new(width, height), settled),
                    settled,
                    "{width}x{height} flapped when re-evaluated at its own mode"
                );
            }
        }
        // Widening the viewport never narrows the sidebar, in either sweep
        // direction. Hysteresis may shift where a boundary falls, but it must
        // not reorder the candidates.
        for sweep in [&upward, &downward] {
            let widths: Vec<usize> = sweep
                .iter()
                .map(|(_, mode)| mode.sidebar().unwrap_or(0))
                .collect();
            assert!(
                widths.windows(2).all(|pair| pair[0] <= pair[1]),
                "sidebar width must not shrink as the viewport widens: {widths:?}"
            );
        }
    }

    #[test]
    fn terminal_uses_the_full_mobile_viewport_without_a_reserved_footer() {
        let window = Vec2::new(400.0, 800.0);
        let layout = calculate_terminal_layout(window);
        assert_eq!(layout.origin.y, (window.y - layout.rendered_size.y) / 2.0);
        assert!(layout.origin.y + layout.rendered_size.y <= window.y);
    }

    #[test]
    fn terminal_uses_the_full_short_desktop_viewport_without_a_reserved_footer() {
        let window = Vec2::new(1000.0, 400.0);
        let layout = calculate_terminal_layout(window);
        assert_eq!(layout.origin.y, (window.y - layout.rendered_size.y) / 2.0);
        assert!((layout.scale - (400.0 / (CELL_H * DISPLAY_HEIGHT as f32))).abs() < 0.001);
    }

    #[test]
    fn opening_a_player_sheet_never_rescales_or_recenters_the_terminal() {
        let state = state(91_001);
        let window = Vec2::new(400.0, 800.0);
        let closed = calculate_screen_layout(window, &state, ActionMenuMode::Closed);
        let open = calculate_screen_layout(window, &state, context_mode(player_context()));
        assert_eq!(closed.terminal, open.terminal);
        assert!(open.action_sheet.is_some());
    }

    #[test]
    fn opening_a_tile_sheet_never_rescales_or_recenters_the_terminal() {
        let state = state(91_002);
        let target = seen_passable_neighbor(&state.game);
        let context = ActionContext::Tile {
            target,
            displayed_glyph: state.game.glyph_at(target),
        };
        let window = Vec2::new(1366.0, 768.0);
        let closed = calculate_screen_layout(window, &state, ActionMenuMode::Closed);
        let open = calculate_screen_layout(window, &state, context_mode(context));
        assert_eq!(closed.terminal, open.terminal);
    }

    #[test]
    fn action_sheet_height_is_capped_at_half_the_viewport() {
        let state = state(91_003);
        for window in [
            Vec2::new(320.0, 480.0),
            Vec2::new(400.0, 800.0),
            Vec2::new(1000.0, 400.0),
        ] {
            let layout = calculate_screen_layout(window, &state, context_mode(player_context()));
            assert!(layout.action_sheet.unwrap().height <= window.y * ACTION_MAX_HEIGHT_FRACTION);
        }
    }

    #[test]
    fn tile_sheets_are_placed_opposite_the_selected_cell() {
        let state = state(910_031);
        let window = Vec2::new(400.0, 800.0);
        for target in [Pos::new(40, 1), Pos::new(40, 22)] {
            let layout = calculate_screen_layout(
                window,
                &state,
                context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: state.game.glyph_at(target),
                }),
            );
            let sheet = layout.action_sheet.unwrap();
            let selected = sheet.selected_cell.unwrap();
            let cell_top =
                layout.terminal.origin.y + selected.row as f32 * CELL_H * layout.terminal.scale;
            let cell_bottom = cell_top + CELL_H * layout.terminal.scale;
            assert!(
                cell_bottom <= sheet.top || cell_top >= sheet.top + sheet.height,
                "sheet {:?} covers selected cell {target:?} at {cell_top}..{cell_bottom}",
                sheet
            );
        }
    }

    #[test]
    fn narrow_action_sheets_use_one_column() {
        assert_eq!(action_sheet_columns(320.0), 1);
    }

    #[test]
    fn practical_action_sheets_use_two_columns() {
        assert_eq!(action_sheet_columns(400.0), 2);
        assert_eq!(action_sheet_columns(960.0), 2);
    }

    #[test]
    fn action_button_columns_fit_inside_the_bordered_panel() {
        for (width, columns) in [(320.0, 1), (400.0, 2), (960.0, 2)] {
            let inner_width = width - ACTION_GAP * 2.0 - ACTION_PANEL_BORDER_WIDTH * 2.0;
            let occupied = action_button_width(width, columns) * columns as f32
                + ACTION_GAP * columns.saturating_sub(1) as f32;
            assert!(occupied <= inner_width);
        }
    }

    #[test]
    fn player_actions_always_include_search_wait_and_status_views() {
        let actions = player_actions(&state(91_004));
        let commands = action_commands(&actions);
        for command in ['s', '.', ')', ']', '=', '@'] {
            assert!(commands.contains(&command), "missing {command}");
        }
    }

    #[test]
    fn player_actions_include_inventory_commands_when_the_pack_is_not_empty() {
        let actions = player_actions(&state(91_005));
        let commands = action_commands(&actions);
        for command in ['d', 'c', 'i'] {
            assert!(commands.contains(&command), "missing {command}");
        }
    }

    #[test]
    fn call_is_hidden_when_the_pack_contains_only_ineligible_food() {
        let mut state = state(910_051);
        state
            .game
            .player
            .inventory
            .retain(|item| item.in_pack && item.kind == ItemKind::Food);
        let commands = action_commands(&player_actions(&state));
        assert!(commands.contains(&'d'));
        assert!(commands.contains(&'i'));
        assert!(!commands.contains(&'c'));
    }

    #[test]
    fn context_navigation_exposes_one_stable_complete_command_catalog_link() {
        let state = state(91_006);
        let mode = context_mode(player_context());
        let content = action_menu_specs(&state, mode);
        let navigation = action_navigation_specs(&state, mode, 10);
        assert!(!contains_action(&content, TouchAction::OpenAllCommands));
        assert_eq!(
            navigation
                .iter()
                .filter(|spec| spec.action == TouchAction::OpenAllCommands)
                .count(),
            1
        );
    }

    #[test]
    fn player_actions_offer_pickup_only_when_an_item_is_underfoot() {
        let mut state = state(91_007);
        assert!(action_commands(&player_actions(&state)).contains(&'x'));
        assert!(!action_commands(&player_actions(&state)).contains(&','));
        let id = state.game.next_id;
        let mut item = pack_item(id, ItemKind::Food, 0, 'z');
        item.in_pack = false;
        item.pos = Some(state.game.player.pos);
        state.game.floor_items.push(item);
        assert!(action_commands(&player_actions(&state)).contains(&','));
    }

    #[test]
    fn tile_actions_offer_exact_destination_travel_for_known_tiles() {
        let state = state(91_008);
        let target = seen_passable_neighbor(&state.game);
        let actions = tile_actions(&state, target, state.game.glyph_at(target));
        assert!(contains_action(&actions, TouchAction::TravelTo(target)));
    }

    #[test]
    fn travel_availability_and_start_share_the_same_route_validation() {
        let state = state(910_081);
        for (target, _) in state.game.dungeon.map.iter() {
            let expected = state.game.can_travel_to(target);
            let mut game = state.game.clone();
            assert_eq!(game.start_travel(target), expected, "target {target:?}");
        }
    }

    #[test]
    fn tile_actions_do_not_offer_travel_for_unseen_tiles() {
        let state = state(91_009);
        let target = state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| (!cell.seen).then_some(pos))
            .expect("generated dungeon has unseen tiles");
        let actions = tile_actions(&state, target, state.game.glyph_at(target));
        assert!(!contains_action(&actions, TouchAction::TravelTo(target)));
        assert!(contains_action(
            &actions,
            TouchAction::ExploreToward(target)
        ));
    }

    #[test]
    fn hidden_trap_state_does_not_change_adjacent_tile_actions() {
        let mut state = state(910_091);
        let target = seen_passable_neighbor(&state.game);
        let before = tile_actions(&state, target, state.game.glyph_at(target));
        state.game.dungeon.map.get_mut(target).unwrap().trap = Some(mrzavec::map::Trap::Arrow);
        let after = tile_actions(&state, target, state.game.glyph_at(target));
        assert_eq!(before, after);
    }

    #[test]
    fn hidden_secret_door_and_invisible_monster_state_do_not_change_tile_actions() {
        let mut state = state(910_092);
        let target = state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| (!cell.seen).then_some(pos))
            .expect("generated dungeon has unseen tiles");
        let before = tile_actions(&state, target, state.game.glyph_at(target));
        state.game.dungeon.map.get_mut(target).unwrap().terrain = mrzavec::map::Terrain::SecretDoor;
        let mut monster = mrzavec::monster::create(
            state.game.next_id,
            0,
            target,
            state.game.depth,
            &mut state.game.rng,
        );
        monster.flags |= mrzavec::monster::INVISIBLE;
        state.game.monsters.push(monster);
        let after = tile_actions(&state, target, state.game.glyph_at(target));
        assert_eq!(before, after);
    }

    #[test]
    fn move_without_pickup_is_only_offered_for_adjacent_known_passable_tiles() {
        let state = state(91_010);
        let target = seen_passable_neighbor(&state.game);
        assert!(contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: 'm',
                target,
            }
        ));
        let remote = seen_travel_target(&state.game, 2).expect("known remote target");
        assert!(!contains_action(
            &tile_actions(&state, remote, state.game.glyph_at(remote)),
            TouchAction::Directional {
                command: 'm',
                target: remote,
            }
        ));
    }

    #[test]
    fn trap_identification_is_offered_for_any_adjacent_tile_without_reading_hidden_traps() {
        let state = state(91_011);
        let target = seen_passable_neighbor(&state.game);
        assert!(contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: '^',
                target,
            }
        ));
    }

    #[test]
    fn trap_identification_is_not_offered_for_remote_tiles() {
        let state = state(91_012);
        let target = seen_travel_target(&state.game, 2).expect("known remote target");
        assert!(!contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: '^',
                target,
            }
        ));
    }

    #[test]
    fn tile_identification_captures_the_displayed_glyph() {
        let state = state(91_013);
        let target = seen_passable_neighbor(&state.game);
        let glyph = state.game.glyph_at(target);
        assert!(contains_action(
            &tile_actions(&state, target, glyph),
            TouchAction::IdentifyDisplayedGlyph { target, glyph }
        ));
    }

    #[test]
    fn visible_adjacent_monsters_offer_fights_but_not_misleading_movement() {
        let mut state = state(91_014);
        let target = seen_cardinal_neighbor(&state.game);
        let monster = mrzavec::monster::create(
            state.game.next_id,
            0,
            target,
            state.game.depth,
            &mut state.game.rng,
        );
        state.game.monsters.push(monster);
        let actions = tile_actions(&state, target, state.game.glyph_at(target));
        for command in ['f', 'F'] {
            assert!(contains_action(
                &actions,
                TouchAction::Directional { command, target }
            ));
        }
        assert!(!contains_action(&actions, TouchAction::TravelTo(target)));
        assert!(!contains_action(
            &actions,
            TouchAction::Directional {
                command: 'm',
                target,
            }
        ));
    }

    #[test]
    fn disguised_xerocs_do_not_expose_fight_actions() {
        let mut state = state(910_141);
        let target = seen_cardinal_neighbor(&state.game);
        let mut xeroc = mrzavec::monster::create(
            state.game.next_id,
            23,
            target,
            state.game.depth,
            &mut state.game.rng,
        );
        xeroc.disguise = '!';
        state.game.monsters.push(xeroc);

        assert_eq!(state.game.glyph_at(target), '!');
        assert!(!state.game.pointer_tile_view(target).visible_monster);
        assert!(
            !tile_actions(&state, target, '!')
                .iter()
                .any(|spec| matches!(
                    spec.action,
                    TouchAction::Directional {
                        command: 'f' | 'F',
                        ..
                    }
                ))
        );
    }

    #[test]
    fn tiles_without_visible_monsters_do_not_offer_fight() {
        let state = state(91_015);
        let target = seen_passable_neighbor(&state.game);
        let actions = tile_actions(&state, target, state.game.glyph_at(target));
        assert!(!actions.iter().any(|spec| matches!(
            spec.action,
            TouchAction::Directional {
                command: 'f' | 'F',
                ..
            }
        )));
    }

    #[test]
    fn throw_is_available_when_the_pack_has_a_throwable_item() {
        let state = state(91_016);
        let target = seen_passable_neighbor(&state.game);
        assert!(contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: 't',
                target,
            }
        ));
    }

    #[test]
    fn zap_is_hidden_without_a_stick_and_appears_with_one() {
        let mut state = state(91_017);
        let target = seen_passable_neighbor(&state.game);
        assert!(!contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: 'z',
                target,
            }
        ));
        let id = state.game.next_id;
        state
            .game
            .player
            .inventory
            .push(pack_item(id, ItemKind::Stick, 0, 'z'));
        assert!(contains_action(
            &tile_actions(&state, target, state.game.glyph_at(target)),
            TouchAction::Directional {
                command: 'z',
                target,
            }
        ));
    }

    #[test]
    fn remote_directional_actions_use_the_targets_octant() {
        let state = state(91_018);
        let target = seen_travel_target(&state.game, 2).expect("known remote target");
        let (direction, _) = direction_text(state.game.player.pos, target).unwrap();
        assert!(matches!(
            direction,
            'h' | 'j' | 'k' | 'l' | 'y' | 'u' | 'b' | 'n'
        ));
    }

    #[test]
    fn all_eight_octants_inject_and_label_the_same_canonical_direction() {
        let origin = Pos::new(40, 12);
        for (target, expected) in [
            (origin.offset(-4, 0), 'h'),
            (origin.offset(0, 5), 'j'),
            (origin.offset(0, -5), 'k'),
            (origin.offset(4, 0), 'l'),
            (origin.offset(-2, -5), 'y'),
            (origin.offset(2, -5), 'u'),
            (origin.offset(-2, 5), 'b'),
            (origin.offset(2, 5), 'n'),
        ] {
            let (actual, direction) = direction_text(origin, target).unwrap();
            assert_eq!(actual, expected);
            let label = directional_action_label('t', origin, target);
            assert!(
                label.contains(direction.trim()),
                "{label:?} must name {direction:?}"
            );
        }
    }

    #[test]
    fn urgent_action_metadata_ranks_before_normal_actions() {
        let ranked = rank_action_commands(['s', '.', ',', 'f']);
        let urgent_end = ranked
            .iter()
            .position(|ranked| ranked.importance != ActionImportance::Urgent)
            .unwrap();
        assert!(
            ranked[..urgent_end]
                .iter()
                .all(|ranked| matches!(ranked.command, ',' | 'f'))
        );
        assert_eq!(action_tone(','), ActionTone::Urgent);
        assert_eq!(action_tone('f'), ActionTone::Urgent);
        assert_eq!(action_tone('s'), ActionTone::Normal);
    }

    #[test]
    fn complete_catalog_reaches_every_printable_command_once() {
        let state = state(91_019);
        let context = player_context();
        let mut actual = std::collections::BTreeSet::new();
        for category in CommandCategory::ALL {
            let mode = ActionMenuMode::CommandCategory {
                context,
                category,
                page: 0,
            };
            actual.extend(action_commands(&action_menu_specs(&state, mode)));
        }
        let expected: std::collections::BTreeSet<_> = HELP_ENTRIES
            .iter()
            .filter_map(|entry| (entry.print && entry.command != '\0').then_some(entry.command))
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn command_category_screen_contains_categories_not_commands() {
        let state = state(91_020);
        let specs = action_menu_specs(
            &state,
            ActionMenuMode::CommandCategories {
                context: player_context(),
                page: 0,
            },
        );
        assert_eq!(specs.len(), CommandCategory::ALL.len());
        assert!(
            specs
                .iter()
                .all(|spec| matches!(spec.action, TouchAction::OpenCategory(_)))
        );
    }

    #[test]
    fn all_commands_preserves_the_original_context() {
        let state = state(91_021);
        let context = player_context();
        let mut ui = ActionUi {
            mode: context_mode(context),
            ..default()
        };
        apply_action(
            TouchAction::OpenAllCommands,
            &mut ui,
            &mut InjectedInput::default(),
            &mut DeferredTargetInput::default(),
            &state,
        );
        assert_eq!(
            ui.mode,
            ActionMenuMode::CommandCategories { context, page: 0 }
        );
    }

    #[test]
    fn back_navigation_walks_category_to_categories_to_context_to_closed() {
        let context = player_context();
        let mut ui = ActionUi {
            mode: ActionMenuMode::CommandCategory {
                context,
                category: CommandCategory::Explore,
                page: 0,
            },
            ..default()
        };
        back_action_menu(&mut ui);
        assert_eq!(
            ui.mode,
            ActionMenuMode::CommandCategories { context, page: 0 }
        );
        back_action_menu(&mut ui);
        assert_eq!(ui.mode, context_mode(context));
        back_action_menu(&mut ui);
        assert_eq!(ui.mode, ActionMenuMode::Closed);
    }

    #[test]
    fn previous_and_next_navigation_change_only_the_current_page() {
        let state = state(91_022);
        let context = player_context();
        let mut ui = ActionUi {
            mode: ActionMenuMode::CommandCategories { context, page: 1 },
            ..default()
        };
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::PreviousPage,
            &mut ui,
            &mut injected,
            &mut deferred,
            &state,
        );
        assert_eq!(mode_page(ui.mode), 0);
        apply_action(
            TouchAction::NextPage,
            &mut ui,
            &mut injected,
            &mut deferred,
            &state,
        );
        assert_eq!(mode_page(ui.mode), 1);
        assert!(injected.0.is_none());
    }

    #[test]
    fn confirmation_prompts_have_touch_targets_for_both_answers_and_escape() {
        let mut state = state(91_023);
        state.pending = Some(Pending::QuitConfirm);
        state.modal = Some(Modal::inline_prompt("quit?"));
        let commands = action_commands(&modal_action_specs(&state));
        assert_eq!(commands, vec!['y', 'n', '\u{1b}']);
    }

    #[test]
    fn completed_death_screen_touch_actions_can_restart_or_exit() {
        let mut ended = state(91_230);
        ended.game.end = mrzavec::game::EndState::Dead;
        ended.modal = Some(Modal::full_screen("tombstone"));
        ended.score_recorded = true;
        let previous_dungeon_number = ended.game.dungeon_number;
        let specs = modal_action_specs(&ended);
        assert_eq!(action_commands(&specs), vec![' ', '\u{1b}']);

        let restart = specs
            .iter()
            .find(|spec| spec.action == TouchAction::Command(' '))
            .expect("completed death screen has a touch restart action");
        assert_eq!(restart.label, "Dalje");
        let mut action_ui = ActionUi::default();
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            restart.action,
            &mut action_ui,
            &mut injected,
            &mut deferred,
            &ended,
        );
        assert_eq!(injected.0, Some(' '));

        let mut app = keyboard_app(ended);
        *app.world_mut().resource_mut::<InjectedInput>() = injected;
        app.update();
        let restarted = app.world().resource::<State>();
        assert_eq!(restarted.game.end, mrzavec::game::EndState::Playing);
        assert_ne!(restarted.game.dungeon_number, previous_dungeon_number);
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    }

    #[test]
    fn direction_prompts_have_all_eight_directions_and_escape() {
        let mut state = state(91_024);
        state.pending = Some(Pending::MoveDirection);
        state.modal = Some(Modal::inline_prompt("direction?"));
        let commands = action_commands(&modal_action_specs(&state));
        for command in ['h', 'j', 'k', 'l', 'y', 'u', 'b', 'n', '\u{1b}'] {
            assert!(commands.contains(&command), "missing {command:?}");
        }
    }

    #[test]
    fn item_choice_prompts_page_inside_the_overlay() {
        let mut state = state(91_025);
        state.pending = Some(Pending::PickyInventory);
        state.modal = Some(Modal::full_screen("inventory"));
        let window = Vec2::new(320.0, 480.0);
        let layout = calculate_screen_layout(window, &state, ActionMenuMode::Closed);
        let sheet = layout.action_sheet.unwrap();
        assert_eq!(sheet.columns, 1);
        assert!(sheet.content.len() < state.game.player.inventory.len() + 1);
        assert!(
            sheet
                .navigation
                .iter()
                .any(|spec| spec.action == TouchAction::NextPromptPage)
        );
    }

    #[test]
    fn option_rows_are_semantic_touch_actions() {
        let mut state = state(91_026);
        state.pending = Some(Pending::Options(0));
        state.modal = Some(Modal::full_screen(options_text(
            &state.game,
            Some(0),
            None,
            None,
        )));
        let (_, specs) = prompt_choice_specs(&state).unwrap();
        assert_eq!(
            specs.first().map(|spec| spec.action),
            Some(TouchAction::OptionRow(0))
        );
    }

    #[test]
    fn prompt_overlay_takes_precedence_over_an_open_context_sheet() {
        let mut state = state(91_027);
        state.pending = Some(Pending::QuitConfirm);
        state.modal = Some(Modal::inline_prompt("quit?"));
        let layout = calculate_screen_layout(
            Vec2::new(400.0, 800.0),
            &state,
            context_mode(player_context()),
        );
        let actions = action_commands(&layout.action_sheet.unwrap().content);
        assert_eq!(actions, vec!['y', 'n', '\u{1b}']);
    }

    #[test]
    fn tile_context_draws_one_sparse_selected_cell_highlight() {
        let state = state(91_028);
        let target = seen_passable_neighbor(&state.game);
        let context = ActionContext::Tile {
            target,
            displayed_glyph: state.game.glyph_at(target),
        };
        let sheet = calculate_screen_layout(Vec2::new(400.0, 800.0), &state, context_mode(context))
            .action_sheet
            .unwrap();
        assert_eq!(
            sheet.selected_cell,
            Some(PointerCell {
                column: target.x as usize,
                row: DUNGEON_FIRST_ROW + target.y as usize - 1,
            })
        );
    }

    #[test]
    fn moving_and_closing_tile_context_keeps_highlight_entities_sparse() {
        let state = state(910_281);
        let first = seen_passable_neighbor(&state.game);
        let second = state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, _)| (pos != first && pos != state.game.player.pos).then_some(pos))
            .unwrap();
        let screen_for = |target| {
            calculate_screen_layout(
                Vec2::new(400.0, 800.0),
                &state,
                context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: state.game.glyph_at(target),
                }),
            )
        };
        let mut app = App::new();
        app.insert_resource(screen_for(first));
        app.insert_resource(ActionPress::default());
        app.world_mut().spawn(GameRoot);
        app.add_systems(Update, sync_action_sheet);
        app.update();
        let mut highlights = app
            .world_mut()
            .query_filtered::<Entity, With<SelectedCellHighlight>>();
        assert_eq!(highlights.iter(app.world()).count(), 1);

        *app.world_mut().resource_mut::<ScreenLayout>() = screen_for(second);
        app.update();
        assert_eq!(highlights.iter(app.world()).count(), 1);

        app.world_mut().resource_mut::<ScreenLayout>().action_sheet = None;
        app.update();
        assert_eq!(highlights.iter(app.world()).count(), 0);
    }

    #[test]
    fn player_context_does_not_draw_a_map_highlight() {
        let state = state(91_029);
        let sheet = calculate_screen_layout(
            Vec2::new(400.0, 800.0),
            &state,
            context_mode(player_context()),
        )
        .action_sheet
        .unwrap();
        assert_eq!(sheet.selected_cell, None);
    }

    #[test]
    fn opening_and_paging_a_sheet_do_not_rewrite_terminal_glyphs_or_game_state() {
        let initial = state(910_291);
        let turn = initial.game.turn;
        let mut app = render_test_app(initial);
        app.insert_resource(ActionUi::default());
        app.update();
        {
            let depth = app.world().resource::<State>().game.depth;
            let mut ui = app.world_mut().resource_mut::<ActionUi>();
            ui.mode = context_mode(ActionContext::Player);
            ui.context_depth = Some(depth);
        }
        app.update();
        assert_eq!(app.world().resource::<TerminalBuffer>().updated_glyphs, 0);
        {
            let mut ui = app.world_mut().resource_mut::<ActionUi>();
            ui.mode = ActionMenuMode::Context {
                context: ActionContext::Player,
                page: 1,
            };
        }
        app.update();
        assert_eq!(app.world().resource::<TerminalBuffer>().updated_glyphs, 0);
        assert_eq!(app.world().resource::<State>().game.turn, turn);
    }

    #[test]
    fn travel_action_revalidates_and_starts_core_pointer_travel() {
        let mut state = state(91_030);
        let target = seen_travel_target(&state.game, 2).expect("known travel target");
        let mut ui = ActionUi {
            mode: context_mode(ActionContext::Tile {
                target,
                displayed_glyph: state.game.glyph_at(target),
            }),
            ..default()
        };
        let effect = apply_action(
            TouchAction::TravelTo(target),
            &mut ui,
            &mut InjectedInput::default(),
            &mut DeferredTargetInput::default(),
            &state,
        );
        apply_action_state_effect(effect.unwrap(), &mut state);
        assert!(state.game.is_traveling());
        assert_eq!(ui.mode, ActionMenuMode::Closed);
    }

    #[test]
    fn explore_toward_action_revalidates_and_starts_the_same_core_mode() {
        let mut state = state(910_301);
        state.game.monsters.clear();
        let target = state
            .game
            .dungeon
            .map
            .iter()
            .find_map(|(pos, cell)| {
                (!cell.seen && state.game.can_auto_explore_toward(pos)).then_some(pos)
            })
            .expect("generated level has an explorable unseen coordinate");
        let mut ui = ActionUi {
            mode: context_mode(ActionContext::Tile {
                target,
                displayed_glyph: state.game.glyph_at(target),
            }),
            ..default()
        };
        let effect = apply_action(
            TouchAction::ExploreToward(target),
            &mut ui,
            &mut InjectedInput::default(),
            &mut DeferredTargetInput::default(),
            &state,
        );
        apply_action_state_effect(effect.unwrap(), &mut state);
        assert_eq!(
            state.game.travel_mode(),
            Some(mrzavec::game::TravelMode::ExploreToward(target))
        );
        assert_eq!(ui.mode, ActionMenuMode::Closed);
    }

    #[test]
    fn ordinary_command_actions_use_the_injected_keyboard_path() {
        let state = state(91_031);
        let mut ui = ActionUi {
            mode: context_mode(player_context()),
            ..default()
        };
        let mut injected = InjectedInput::default();
        apply_action(
            TouchAction::Command('s'),
            &mut ui,
            &mut injected,
            &mut DeferredTargetInput::default(),
            &state,
        );
        assert_eq!(injected.0, Some('s'));
        assert_eq!(ui.mode, ActionMenuMode::Closed);
    }

    #[test]
    fn action_activation_never_overwrites_a_queued_command() {
        let state = state(910_311);
        let target = seen_passable_neighbor(&state.game);
        let mut injected = InjectedInput(Some('e'));
        let mut deferred = DeferredTargetInput::default();

        let mut player_ui = ActionUi {
            mode: context_mode(player_context()),
            context_depth: Some(state.game.depth),
            ..default()
        };
        assert_eq!(
            apply_action(
                TouchAction::Command('s'),
                &mut player_ui,
                &mut injected,
                &mut deferred,
                &state,
            ),
            None
        );
        assert_eq!(injected.0, Some('e'));
        assert_eq!(player_ui.mode, context_mode(player_context()));

        let mut tile_ui = ActionUi {
            mode: context_mode(ActionContext::Tile {
                target,
                displayed_glyph: state.game.glyph_at(target),
            }),
            context_depth: Some(state.game.depth),
            ..default()
        };
        let tile_mode = tile_ui.mode;
        assert_eq!(
            apply_action(
                TouchAction::Directional {
                    command: 't',
                    target,
                },
                &mut tile_ui,
                &mut injected,
                &mut deferred,
                &state,
            ),
            None
        );
        assert_eq!(injected.0, Some('e'));
        assert!(deferred.0.is_none());
        assert_eq!(tile_ui.mode, tile_mode);
    }

    #[test]
    fn deferred_fight_injects_command_then_direction_on_separate_updates() {
        let mut state = state(91_032);
        let target = seen_cardinal_neighbor(&state.game);
        let monster = mrzavec::monster::create(
            state.game.next_id,
            0,
            target,
            state.game.depth,
            &mut state.game.rng,
        );
        state.game.monsters.push(monster);
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::Directional {
                command: 'f',
                target,
            },
            &mut ActionUi {
                mode: context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: 'A',
                }),
                ..default()
            },
            &mut injected,
            &mut deferred,
            &state,
        );
        let mut app = deferred_test_app(state, injected, deferred);
        app.update();
        assert!(matches!(
            app.world().resource::<State>().pending,
            Some(Pending::FightDirection(_))
        ));
        assert_eq!(
            app.world()
                .resource::<DeferredTargetInput>()
                .0
                .unwrap()
                .phase,
            DeferredPhase::WaitingForAnswer
        );
        app.update();
        assert!(app.world().resource::<InjectedInput>().0.is_some());
    }

    #[test]
    fn deferred_identify_uses_the_glyph_captured_when_the_sheet_opened() {
        let state = state(91_033);
        let target = seen_passable_neighbor(&state.game);
        let glyph = state.game.glyph_at(target);
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::IdentifyDisplayedGlyph { target, glyph },
            &mut ActionUi {
                mode: context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: glyph,
                }),
                ..default()
            },
            &mut injected,
            &mut deferred,
            &state,
        );
        assert_eq!(
            deferred.0.unwrap().answer,
            DeferredAnswer::DisplayedGlyph(glyph)
        );
        let mut app = deferred_test_app(state, injected, deferred);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<InjectedInput>().0, Some(glyph));
        app.update();
        assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
    }

    #[test]
    fn deferred_throw_waits_for_item_selection_before_injecting_direction() {
        let state = state(91_034);
        let target = seen_passable_neighbor(&state.game);
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::Directional {
                command: 't',
                target,
            },
            &mut ActionUi {
                mode: context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: state.game.glyph_at(target),
                }),
                ..default()
            },
            &mut injected,
            &mut deferred,
            &state,
        );
        let mut app = deferred_test_app(state, injected, deferred);
        app.update();
        assert_eq!(
            app.world().resource::<State>().pending,
            Some(Pending::ThrowSelect)
        );
        app.update();
        assert!(app.world().resource::<InjectedInput>().0.is_none());
        app.world_mut().resource_mut::<InjectedInput>().0 = Some('e');
        app.update();
        assert!(matches!(
            app.world().resource::<State>().pending,
            Some(Pending::ThrowDirection(_))
        ));
        assert!(app.world().resource::<InjectedInput>().0.is_some());
        app.update();
        assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
    }

    #[test]
    fn deferred_zap_waits_for_stick_selection_then_injects_one_direction() {
        let mut state = state(910_341);
        let target = seen_passable_neighbor(&state.game);
        let id = state.game.next_id;
        state
            .game
            .player
            .inventory
            .push(pack_item(id, ItemKind::Stick, 0, 'z'));
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::Directional {
                command: 'z',
                target,
            },
            &mut ActionUi {
                mode: context_mode(ActionContext::Tile {
                    target,
                    displayed_glyph: state.game.glyph_at(target),
                }),
                ..default()
            },
            &mut injected,
            &mut deferred,
            &state,
        );
        let mut app = deferred_test_app(state, injected, deferred);
        app.update();
        assert_eq!(
            app.world().resource::<State>().pending,
            Some(Pending::ZapSelect)
        );
        app.world_mut().resource_mut::<InjectedInput>().0 = Some('z');
        app.update();
        assert!(matches!(
            app.world().resource::<State>().pending,
            Some(Pending::ZapDirection(_))
        ));
        assert!(app.world().resource::<InjectedInput>().0.is_some());
        app.update();
        assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
    }

    #[test]
    fn move_and_trap_actions_wait_for_their_matching_direction_prompt() {
        for (offset, command, expected_pending) in [
            (0, 'm', Pending::MoveDirection),
            (1, '^', Pending::TrapDirection),
        ] {
            let state = state(910_350 + offset);
            let target = seen_passable_neighbor(&state.game);
            let mut injected = InjectedInput::default();
            let mut deferred = DeferredTargetInput::default();
            apply_action(
                TouchAction::Directional { command, target },
                &mut ActionUi {
                    mode: context_mode(ActionContext::Tile {
                        target,
                        displayed_glyph: state.game.glyph_at(target),
                    }),
                    ..default()
                },
                &mut injected,
                &mut deferred,
                &state,
            );
            let mut app = deferred_test_app(state, injected, deferred);
            app.update();
            assert_eq!(
                app.world().resource::<State>().pending,
                Some(expected_pending)
            );
            assert!(app.world().resource::<InjectedInput>().0.is_none());
            app.update();
            assert!(app.world().resource::<InjectedInput>().0.is_some());
        }
    }

    #[test]
    fn deferred_target_is_canceled_if_the_player_moves() {
        let mut state = state(91_035);
        let target = seen_passable_neighbor(&state.game);
        let deferred = DeferredTargetInput(Some(DeferredTarget {
            command: 'm',
            origin: state.game.player.pos,
            depth: state.game.depth,
            target,
            answer: DeferredAnswer::Direction('h'),
            phase: DeferredPhase::WaitingForAnswer,
        }));
        state.game.player.pos = target;
        state.pending = Some(Pending::MoveDirection);
        let mut app = deferred_test_app(state, InjectedInput::default(), deferred);
        app.update();
        assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
    }

    #[test]
    fn deferred_target_is_canceled_on_escape_without_consuming_a_turn() {
        let mut state = state(910_361);
        let target = seen_passable_neighbor(&state.game);
        state.pending = Some(Pending::MoveDirection);
        state.modal = Some(Modal::inline_prompt("direction?"));
        let turn = state.game.turn;
        let deferred = DeferredTargetInput(Some(DeferredTarget {
            command: 'm',
            origin: state.game.player.pos,
            depth: state.game.depth,
            target,
            answer: DeferredAnswer::Direction('h'),
            phase: DeferredPhase::WaitingForAnswer,
        }));
        let mut app = deferred_test_app(state, InjectedInput(Some('\u{1b}')), deferred);
        app.update();
        assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
        assert_eq!(app.world().resource::<State>().game.turn, turn);
    }

    #[test]
    fn deferred_target_is_canceled_on_level_change_and_game_end() {
        for (offset, end_game) in [(0, false), (1, true)] {
            let mut state = state(910_370 + offset);
            let target = seen_passable_neighbor(&state.game);
            state.pending = Some(Pending::MoveDirection);
            let deferred = DeferredTargetInput(Some(DeferredTarget {
                command: 'm',
                origin: state.game.player.pos,
                depth: state.game.depth,
                target,
                answer: DeferredAnswer::Direction('h'),
                phase: DeferredPhase::WaitingForAnswer,
            }));
            if end_game {
                state.game.end = mrzavec::game::EndState::Quit;
            } else {
                state.game.depth += 1;
            }
            let mut app = deferred_test_app(state, InjectedInput::default(), deferred);
            app.update();
            assert!(app.world().resource::<DeferredTargetInput>().0.is_none());
        }
    }

    #[test]
    fn disabled_actions_do_not_change_ui_input_or_game_state() {
        let state = state(91_036);
        let before = state.game.clone();
        let mut ui = ActionUi {
            mode: context_mode(player_context()),
            ..default()
        };
        let mut injected = InjectedInput::default();
        let mut deferred = DeferredTargetInput::default();
        apply_action(
            TouchAction::Disabled,
            &mut ui,
            &mut injected,
            &mut deferred,
            &state,
        );
        assert_eq!(state.game, before);
        assert!(injected.0.is_none());
        assert_eq!(ui.mode, context_mode(player_context()));
    }

    #[test]
    fn context_modes_close_when_a_prompt_or_end_state_takes_over() {
        let mut state = state(91_037);
        state.pending = Some(Pending::Help);
        assert_eq!(
            normalized_action_mode(&state, context_mode(player_context()), 8),
            ActionMenuMode::Closed
        );
    }

    #[test]
    fn context_modes_and_highlights_close_after_a_depth_change() {
        let mut state = state(910_371);
        let target = seen_passable_neighbor(&state.game);
        let original_depth = state.game.depth;
        let mut ui = ActionUi {
            mode: context_mode(ActionContext::Tile {
                target,
                displayed_glyph: state.game.glyph_at(target),
            }),
            context_depth: Some(original_depth),
            ..default()
        };

        state.game.depth += 1;
        normalize_action_ui_state(&state, &mut ui, 8);

        assert_eq!(ui.mode, ActionMenuMode::Closed);
        assert_eq!(ui.context_depth, None);
    }

    #[test]
    fn initial_game_message_teaches_both_player_and_tile_touch_entry_points() {
        let game = Game::new(91_038);
        assert_eq!(game.message_serial, 2);
        assert!(game.recall_message.contains('@'));
        assert!(game.recall_message.contains("karta"));
        assert!(game.recall_message.contains("pozicija"));
    }

    #[test]
    fn context_action_metadata_is_complete_for_every_compact_command() {
        for entry in HELP_ENTRIES
            .iter()
            .filter(|entry| entry.action_label.is_some())
        {
            assert!(entry.action_priority.is_some());
            assert!(entry.action_importance.is_some());
        }
    }

    #[test]
    fn pointer_mapping_uses_the_same_full_viewport_terminal_transform() {
        let layout = calculate_terminal_layout(Vec2::new(400.0, 800.0));
        let position =
            layout.origin + Vec2::new(CELL_W * layout.scale * 17.5, CELL_H * layout.scale * 9.5);
        assert_eq!(
            pointer_cell(position, &layout),
            Some(PointerCell { column: 17, row: 9 })
        );
        assert_eq!(
            pointer_cell(layout.origin - Vec2::splat(0.1), &layout),
            None
        );
    }

    /// A landscape layout at a phone size, used by the sidebar hit-test and
    /// zoom tests.
    fn landscape_layout(view: &MapView) -> TerminalLayout {
        let window = Vec2::new(800.0, 360.0);
        let mode = select_layout_mode(window, LayoutMode::Stacked);
        assert!(mode.sidebar().is_some(), "800x360 must select a split");
        calculate_terminal_layout_for(window, LayoutGeometry::for_mode(mode), view)
    }

    #[test]
    fn sidebar_taps_never_resolve_to_a_dungeon_cell_and_open_player_actions() {
        let layout = landscape_layout(&MapView::default());
        let sidebar = layout.chrome_pane();
        // Sample the whole sidebar, not just one point.
        for fx in [0.05, 0.5, 0.95] {
            for fy in [0.05, 0.5, 0.95] {
                let position = sidebar.min + sidebar.size() * Vec2::new(fx, fy);
                let cell = pointer_cell(position, &layout).expect("sidebar is hit-testable");
                assert_eq!(
                    dungeon_pos_at_cell(cell),
                    None,
                    "a sidebar tap at ({fx}, {fy}) must never resolve to a dungeon position"
                );
                assert_eq!(
                    cell.row, STATUS_ROW,
                    "a sidebar tap must report the player-actions row"
                );
            }
        }
    }

    #[test]
    fn the_gutter_between_the_panes_is_not_hit_testable() {
        let layout = landscape_layout(&MapView::default());
        let map = layout.map_pane();
        let sidebar = layout.chrome_pane();
        let gutter_x = (map.max.x + sidebar.min.x) / 2.0;
        assert!(
            map.max.x < sidebar.min.x,
            "the split must leave a gutter between the panes"
        );
        assert_eq!(
            pointer_cell(Vec2::new(gutter_x, map.center().y), &layout),
            None,
            "the gutter must not select anything"
        );
    }

    #[test]
    fn map_taps_resolve_to_dungeon_cells_in_a_landscape_split() {
        let layout = landscape_layout(&MapView::default());
        let map = layout.map_pane();
        let size = layout.map_cell_size();
        let position = map.min + Vec2::new(size.x * 17.5, size.y * 9.5);
        let cell = pointer_cell(position, &layout).expect("map is hit-testable");
        assert_eq!(
            cell,
            PointerCell {
                column: 17,
                row: DUNGEON_FIRST_ROW + 9
            }
        );
        assert_eq!(dungeon_pos_at_cell(cell), Some(Pos::new(17, 10)));
    }

    #[test]
    fn hit_test_round_trips_exactly_at_every_zoom_and_pan() {
        for zoom in [1.0_f32, 1.5, 2.0, 3.0, 4.0] {
            for pan in [
                Vec2::ZERO,
                Vec2::new(-40.0, -25.0),
                Vec2::new(-400.0, -200.0),
                Vec2::new(20.0, 15.0),
            ] {
                for mode in [LayoutMode::Stacked, LayoutMode::SideBySide { sidebar: 32 }] {
                    let view = MapView {
                        zoom,
                        pan,
                        ..MapView::default()
                    };
                    let window = Vec2::new(800.0, 360.0);
                    let layout = calculate_terminal_layout_for(
                        window,
                        LayoutGeometry::for_mode(mode),
                        &view,
                    );
                    for (column, row) in [(0, 0), (13, 5), (40, 11), (79, 21)] {
                        let cell = PointerCell {
                            column,
                            row: DUNGEON_FIRST_ROW + row,
                        };
                        let rect = layout.cell_rect(cell);
                        // The centre of a cell must map back to that same cell
                        // whenever the cell is actually inside the clip window.
                        let centre = rect.center();
                        if !layout.map_pane().contains(centre) {
                            continue;
                        }
                        assert_eq!(
                            pointer_cell(centre, &layout),
                            Some(cell),
                            "round trip failed at zoom {zoom} pan {pan:?} mode {mode:?} cell {cell:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_landscape_steady_state_frame_updates_zero_glyphs() {
        let initial = state(90_610);
        let window = Vec2::new(1440.0, 900.0);
        let mode = select_layout_mode(window, LayoutMode::Stacked);
        assert!(mode.sidebar().is_some());
        let mut app = render_test_app(initial);
        *app.world_mut().resource_mut::<ScreenLayout>() = ScreenLayout {
            viewport_size: window,
            mode,
            terminal: calculate_terminal_layout_for(
                window,
                LayoutGeometry::for_mode(mode),
                &MapView::default(),
            ),
            map_hidden: false,
            action_sheet: None,
        };
        app.update();
        assert!(app.world().resource::<TerminalBuffer>().updated_glyphs > 0);
        app.world_mut().resource_mut::<State>().set_changed();
        app.update();
        assert_eq!(
            app.world().resource::<TerminalBuffer>().updated_glyphs,
            0,
            "an unchanged landscape frame must not mutate any Text component"
        );
    }

    #[test]
    fn a_gesture_raises_the_update_cadence_and_gives_it_back() {
        let mut app = App::new();
        app.insert_resource(state(90_611));
        app.insert_resource(MapGesture::default());
        app.insert_resource(performance_winit_settings());
        app.add_systems(Update, sync_performance_winit_settings);
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL),
            "idle play waits the reactive interval"
        );

        app.world_mut().resource_mut::<MapGesture>().active = true;
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(AUTOMATION_INTERVAL),
            "a live gesture asks for the high-frequency wakeup"
        );

        app.world_mut().resource_mut::<MapGesture>().active = false;
        app.update();
        assert_eq!(
            app.world().resource::<WinitSettings>().focused_mode,
            UpdateMode::reactive(MOVEMENT_REPEAT_INTERVAL),
            "lifting the fingers must return to the reactive idle wait"
        );
    }

    #[test]
    fn the_sidebar_spells_out_status_labels_and_fits_the_narrowest_candidate() {
        let state = state(90_600);
        let narrowest = SIDEBAR_CANDIDATES
            .iter()
            .copied()
            .min()
            .expect("candidates are not empty");
        let lines = status_sidebar_lines(&state.game);
        for label in STATUS_SIDEBAR_LABELS {
            assert!(
                lines.iter().any(|line| line.starts_with(label)),
                "sidebar must spell out {label}"
            );
        }
        for abbreviation in ["Stųp:", "Zdr:", "Brȯn:", "Izk:"] {
            assert!(
                !lines.iter().any(|line| line.starts_with(abbreviation)),
                "sidebar must not use the stacked abbreviation {abbreviation}"
            );
        }
        // Worst case the sidebar has to hold, with wide values.
        let widest = format!("{}: 12/12345", STATUS_SIDEBAR_LABELS[5]);
        assert!(
            widest.chars().count() <= narrowest,
            "'{widest}' ({}) must fit the {narrowest}-column sidebar",
            widest.chars().count()
        );
    }

    #[test]
    fn the_stacked_status_row_keeps_its_abbreviations_and_exact_bytes() {
        let state = state(90_601);
        let game = &state.game;
        let width = game.player.stats.max_hp.to_string().len();
        // The literal historic format, rebuilt here so the refactor into
        // (label, value) parts cannot quietly change a single byte.
        let expected = format!(
            "Stųp: {}  Zlåto: {:<5}  Zdr: {:>width$}({:>width$})  Sila: {:>2}({})  Brȯn: {:<2}  Izk: {}/{}  {}",
            game.depth,
            game.player.gold,
            game.player.stats.hp,
            game.player.stats.max_hp,
            game.player.stats.strength,
            game.player.max_strength,
            10 - game.player.armor_class(),
            game.player.stats.level,
            game.player.stats.experience,
            mrzavec::help::HUNGER_LABELS[game.hungry_state as usize],
            width = width,
        );
        assert_eq!(status_text(game), expected);
        assert!(status_text(game).chars().count() <= DISPLAY_WIDTH);
    }

    #[test]
    fn the_sidebar_shows_already_seen_messages_and_caps_at_the_pane() {
        let mut state = state(90_602);
        state.visible_message = Some("nova sȯobčeńja".into());
        let mut log = MessageLog::default();
        for index in 0..MESSAGE_LOG_CAPACITY * 2 {
            log.record(&format!("stara linija {index}"));
        }
        assert_eq!(
            log.entries.len(),
            MESSAGE_LOG_CAPACITY,
            "the log drops oldest-first at capacity"
        );
        assert_eq!(
            log.entries.front().map(String::as_str),
            Some(format!("stara linija {}", MESSAGE_LOG_CAPACITY).as_str()),
            "the oldest surviving entry is the first one still in range"
        );

        let sidebar = 24;
        let rows = DUNGEON_ROWS;
        let buffer = sidebar_buffer(&state, &log, sidebar, rows);
        assert_eq!(buffer.len(), sidebar * rows);
        let text: Vec<String> = (0..rows)
            .map(|row| {
                buffer[row * sidebar..(row + 1) * sidebar]
                    .iter()
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        assert!(
            text.iter().any(|line| line.contains("nova")),
            "the current message must be visible: {text:?}"
        );
        assert!(
            text.iter().any(|line| line.starts_with("Zdråvje:")),
            "the status block must be visible: {text:?}"
        );
        assert!(
            !text.iter().any(|line| line.contains("stara linija 0")),
            "dropped history must not reappear"
        );
    }

    #[test]
    fn message_pacing_is_untouched_by_the_log() {
        // The log is written only where a displayed message is replaced. A
        // message still held behind a --More-- gate has not been replaced, so it
        // cannot be in the log, and the log never feeds the stream back.
        let mut state = state(90_603);
        state.modal = Some(Modal::full_screen("prva strånica\n --Dalje--"));
        state.visible_message = Some("čekaje na Dalje".into());
        let log = MessageLog::default();
        let buffer = sidebar_buffer(&state, &log, 24, DUNGEON_ROWS);
        let text: String = buffer.iter().collect();
        assert!(
            !text.contains("prva strånica"),
            "modal text gated behind --Dalje-- must not leak into the sidebar"
        );
        // And the stacked buffer is untouched by the presence of a log.
        let stacked = display(&state);
        assert_eq!(stacked.len(), DISPLAY_WIDTH * DISPLAY_HEIGHT);
    }

    #[test]
    fn modals_render_the_full_page_across_both_panes() {
        let mut state = state(90_604);
        state.modal = Some(Modal::full_screen("pomoć"));
        let window = Vec2::new(1440.0, 900.0);
        let layout_mode = select_layout_mode(window, LayoutMode::Stacked);
        assert!(
            layout_mode.sidebar().is_some(),
            "1440x900 selects a split when no modal is up"
        );
        let screen = calculate_screen_layout_with_prompt_page(
            window,
            &state,
            ActionMenuMode::Closed,
            0,
            layout_mode,
            &MapView::default(),
        );
        assert!(screen.map_hidden, "a modal replaces the map");
        assert_eq!(
            screen.terminal.geometry,
            LayoutGeometry::stacked(),
            "a modal renders as the full 80x26 page so its line capacity is unchanged"
        );
        assert_eq!(
            screen.mode, layout_mode,
            "the viewport's arrangement is remembered so zoom is not reset by a modal"
        );
        let chrome = display_chrome(&state, &screen, &MessageLog::default());
        assert_eq!(chrome.len(), DISPLAY_WIDTH * DISPLAY_HEIGHT);
        assert_eq!(chrome, display(&state), "modals keep the historic buffer");
    }

    #[test]
    fn zoom_resets_on_level_change_and_on_arrangement_change() {
        let zoomed = MapView {
            zoom: 2.5,
            pan: Vec2::new(-30.0, -20.0),
            depth: 1,
            mode: LayoutMode::SideBySide { sidebar: 32 },
        };
        for (label, mut view, next_mode, next_depth) in [
            ("level change", zoomed, zoomed.mode, 2),
            ("arrangement change", zoomed, LayoutMode::Stacked, 1),
        ] {
            if view.mode != next_mode || view.depth != next_depth {
                view.mode = next_mode;
                view.depth = next_depth;
                view.reset();
            }
            assert_eq!(view.zoom, 1.0, "{label} must reset zoom");
            assert_eq!(view.pan, Vec2::ZERO, "{label} must reset pan");
        }
        // A modal does not reset: it changes geometry, not the arrangement.
        let mut unchanged = zoomed;
        if unchanged.mode != zoomed.mode || unchanged.depth != zoomed.depth {
            unchanged.reset();
        }
        assert_eq!(unchanged.zoom, 2.5, "opening a modal must not discard zoom");
    }

    #[test]
    fn chrome_and_sheets_keep_their_size_at_maximum_zoom() {
        let window = Vec2::new(800.0, 360.0);
        let mode = select_layout_mode(window, LayoutMode::Stacked);
        let geometry = LayoutGeometry::for_mode(mode);
        let fit = calculate_terminal_layout_for(window, geometry, &MapView::default());
        let zoomed = calculate_terminal_layout_for(
            window,
            geometry,
            &MapView {
                zoom: 100.0,
                ..MapView::default()
            },
        );
        assert!(zoomed.zoom > 1.0 && zoomed.zoom <= fit.max_zoom());
        assert_eq!(
            fit.chrome_pane(),
            zoomed.chrome_pane(),
            "the sidebar must not scale with the map"
        );
        assert_eq!(
            fit.map_pane(),
            zoomed.map_pane(),
            "the map's clip window is fixed; only its content scales"
        );
        assert_eq!(
            fit.sheet_pane(),
            zoomed.sheet_pane(),
            "action sheets keep their 44px targets at every zoom"
        );
        assert!(
            zoomed.map_content_size().x > fit.map_content_size().x,
            "the map content does grow"
        );
    }

    #[test]
    fn browser_frame_reserves_all_four_safe_area_insets() {
        let html = include_str!("../web/index.html");
        for edge in ["top", "right", "bottom", "left"] {
            assert!(html.contains(&format!("padding-{edge}: env(safe-area-inset-{edge}, 0px)")));
        }
    }

    #[test]
    fn webpage_documents_the_current_pointer_and_exploration_model() {
        let html = include_str!("../web/index.html");
        let mut visible = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => visible.push(ch),
                _ => {}
            }
        }
        let visible = visible.split_whitespace().collect::<Vec<_>>().join(" ");
        let source = html.split_whitespace().collect::<Vec<_>>().join(" ");
        let commands_label = speak(COMMANDS_LABEL);
        let explore_entry = help_entry('x').expect("auto-explore is a printable help entry");
        let explore_action_label = speak(
            explore_entry
                .action_label
                .expect("auto-explore has a pointer label"),
        );
        let explore_description = speak(explore_entry.description).trim().to_owned();

        assert!(visible.contains(&speak(POINTER_HELP_HEADING)));
        for line in POINTER_HELP_LINES {
            assert!(
                visible.contains(&speak(line)),
                "web pointer guide is missing: {}",
                speak(line)
            );
        }
        assert!(visible.contains(TRAVEL_ACTION_LABEL));
        assert!(visible.contains(EXPLORE_TOWARD_ACTION_LABEL));
        assert!(visible.contains(&format!("{commands_label} pokaže vse komandy.")));
        assert!(visible.contains(&format!("V možnosťah @ izbiraj {explore_action_label}.")));
        assert!(visible.contains("Ne trěba dotykati dvukråtno."));
        assert!(visible.contains("Kråtky spis komand"));
        assert!(html.contains(&format!("Pȯlny spis: ? ili {commands_label}.")));
        assert!(source.contains(&format!(
            "<td><kbd>x</kbd></td> <td>{explore_description}</td>"
        )));
        assert!(!html.contains("Spis komand jest poniž igry."));
        assert!(!html.contains("touch-command-bar"));
        assert!(!html.contains("persistent command"));
    }

    #[test]
    fn options_screen_uses_the_reference_order_labels_and_values() {
        let mut game = Game::new(100);
        game.options.terse = true;
        game.options.inventory_style = mrzavec::game::InventoryStyle::Slow;
        game.options.name = "Rodney".into();
        game.options.fruit = "mango".into();

        let text = options_text(&game, Some(0), None, None);
        let lines: Vec<_> = text.lines().collect();

        assert_eq!(lines.len(), OPTION_COUNT);
        assert_eq!(lines[0], "Kråtke sȯobčeńja (\"terse\"): Da");
        assert_eq!(lines[1], "Ignorovati pisańje podčas boja (\"flush\"): Ne");
        assert_eq!(
            lines[2],
            "Pokazati pozicijų jedino na koncu běga (\"jump\"): Ne"
        );
        assert_eq!(lines[3], "Pokazati osvětljeno tlo (\"seefloor\"): Da");
        assert_eq!(lines[4], "Slědovati povråtam v prohodah (\"passgo\"): Ne");
        assert_eq!(
            lines[5],
            "Pokazati kamenj groba po smŕti (\"tombstone\"): Da"
        );
        assert_eq!(lines[6], "Stiľ torby (\"inven\"): Pomalo");
        assert_eq!(lines[7], "Imę (\"name\"): Rodney");
        assert_eq!(lines[8], "Ovoć (\"fruit\"): mango");
        assert!(lines[9].starts_with("Fajl shrånjeńja (\"file\"): "));
        assert!(lines[10].starts_with("Fajl rezultatov (\"score\"): "));
        assert!(lines[11].starts_with("Fajl zamka (\"lock\"): "));
    }

    #[test]
    fn options_editor_advances_backtracks_and_waits_for_space_at_the_end() {
        let mut state = state(101);
        show_option(&mut state, 0);
        assert_eq!(state.pending, Some(Pending::Options(0)));

        set_boolean_option(&mut state.game, 0, true);
        advance_option(&mut state, 0);
        assert!(state.game.options.terse);
        assert_eq!(state.pending, Some(Pending::Options(1)));

        show_option(&mut state, 0);
        assert_eq!(state.pending, Some(Pending::Options(0)));

        set_string_option(&mut state.game, 7, "Alice");
        assert_eq!(state.game.options.name, "Alice");
        set_string_option(&mut state.game, 7, "");
        assert_eq!(state.game.options.name, "Alice");

        advance_option(&mut state, OPTION_COUNT - 1);
        assert_eq!(state.pending, Some(Pending::More));
        assert!(state.modal.as_deref().unwrap().ends_with(" --Dalje--"));
    }

    #[test]
    fn options_string_entry_can_display_an_empty_replacement_buffer() {
        let mut game = Game::new(102);
        game.options.name = "Old Name".into();

        let initial = options_text(&game, Some(7), None, None);
        let erased = options_text(&game, Some(7), Some(""), None);

        assert!(initial.lines().nth(7).unwrap().ends_with("Old Name"));
        assert_eq!(erased.lines().nth(7).unwrap(), "Imę (\"name\"): ");
    }

    #[test]
    fn inventory_styles_select_distinct_presentation_paths() {
        let mut state = state(1);
        state.game.options.inventory_style = mrzavec::game::InventoryStyle::Overwrite;
        let overwrite = inventory_modal(&mut state).unwrap();
        assert_eq!(overwrite.presentation, ModalPresentation::Overlay);
        state.modal = Some(overwrite);
        assert!(
            modal_action_specs(&state)
                .iter()
                .any(|spec| spec.action == TouchAction::Command('\u{1b}'))
        );
        state.modal = None;

        state.game.options.inventory_style = mrzavec::game::InventoryStyle::Clear;
        let clear = inventory_modal(&mut state).unwrap();
        assert_eq!(clear.presentation, ModalPresentation::FullScreen);

        state.game.options.inventory_style = mrzavec::game::InventoryStyle::Slow;
        let slow = inventory_modal(&mut state).unwrap();
        assert_eq!(slow.presentation, ModalPresentation::FullScreen);
        assert_eq!(state.pending, Some(Pending::SlowInventory(0)));
    }

    #[test]
    fn modal_constructors_require_an_explicit_presentation_and_own_pagination() {
        let cases = [
            (
                Modal::inline_prompt("prompt"),
                ModalPresentation::InlinePrompt,
            ),
            (Modal::overlay("overlay"), ModalPresentation::Overlay),
            (Modal::full_screen("page"), ModalPresentation::FullScreen),
        ];

        for (modal, presentation) in cases {
            assert_eq!(modal.presentation, presentation);
            assert_eq!(modal.offset, 0);
        }

        let capacity = STATUS_ROW;
        let fitting = (0..capacity)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            Modal::event_overlay_or_full_screen(fitting).presentation,
            ModalPresentation::Overlay
        );
        let oversized = (0..=capacity)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            Modal::event_overlay_or_full_screen(oversized).presentation,
            ModalPresentation::FullScreen
        );
    }

    #[test]
    fn modal_controls_live_outside_the_terminal_and_do_not_overwrite_content() {
        let marker = "PROMPT-END-MUST-REMAIN";
        let mut inline = state(90_015);
        inline.visible_message = Some("x".repeat(205));
        inline.pending = Some(Pending::QuitConfirm);
        inline.modal = Some(Modal::inline_prompt(marker));

        let inline_buffer = display(&inline);
        assert!(display_row(&inline_buffer, EVENT_ROWS - 1).contains(marker));
        assert!(
            modal_action_specs(&inline)
                .iter()
                .any(|spec| spec.action == TouchAction::Command('\u{1b}'))
        );

        let overlay_marker = "THIRD-CONTENT-LINE-MUST-REMAIN";
        let mut overlay = state(90_016);
        overlay.pending = Some(Pending::More);
        overlay.modal = Some(Modal::overlay(format!("first\nsecond\n{overlay_marker}")));

        let overlay_buffer = display(&overlay);
        assert!(display_row(&overlay_buffer, EVENT_ROWS - 1).contains(overlay_marker));
        assert!(
            modal_action_specs(&overlay)
                .iter()
                .any(|spec| spec.action == TouchAction::Command('\u{1b}'))
        );
    }

    #[test]
    fn startup_parser_matches_reference_short_option_modes() {
        assert_eq!(parse_startup(["-V".into()]), Ok(Startup::Version));
        assert_eq!(parse_startup(["-h".into()]), Ok(Startup::Help));
        assert_eq!(parse_startup(["-d".into()]), Ok(Startup::Die));
        assert_eq!(parse_startup(["-s".into()]), Ok(Startup::Scores(None)));
        assert_eq!(
            parse_startup(["-sother.scores".into()]),
            Ok(Startup::Scores(Some("other.scores".into())))
        );
        assert_eq!(
            parse_startup(["-s".into(), "other.scores".into()]),
            Ok(Startup::Scores(Some("other.scores".into())))
        );
        assert_eq!(parse_startup(["-x".into()]), Err('x'));
    }

    #[test]
    fn startup_parser_preserves_nonunicode_restore_paths_and_legacy_flags() {
        let restore = OsString::from("saved-game");
        assert_eq!(
            parse_startup(["-Sr".into(), restore.clone()]),
            Ok(Startup::Play {
                restore: Some(restore),
                signal_quit: true,
                wizard_prompt: false,
            })
        );
        assert_eq!(
            parse_startup(["--".into(), "-odd-save-name".into()]),
            Ok(Startup::Play {
                restore: Some("-odd-save-name".into()),
                signal_quit: false,
                wizard_prompt: false,
            })
        );
        assert_eq!(
            parse_startup(["".into(), "-r".into()]),
            Ok(Startup::Play {
                restore: None,
                signal_quit: false,
                wizard_prompt: true,
            })
        );
        assert_eq!(parse_c_number("42"), Some(42));
        assert_eq!(parse_c_number("052"), Some(42));
        assert_eq!(parse_c_number("0x2a"), Some(42));
        assert_eq!(parse_c_number("-1"), Some(u32::MAX));
        assert_eq!(parse_c_integer(" -42 trailing"), -42);
        assert_eq!(parse_c_integer("+17"), 17);
        assert_eq!(parse_c_integer("nonsense"), 0);
    }

    #[test]
    fn terminating_signal_autosaves_without_finishing_the_game() {
        let path = std::env::temp_dir().join(format!(
            "mrzavec-signal-save-{}-{}.json",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut game = Game::new(420);
        game.options.save_file = path.to_string_lossy().into_owned();
        game.turn = 1234;

        apply_termination_signal(&mut game, false).unwrap();

        assert_eq!(game.end, mrzavec::game::EndState::Playing);
        assert_eq!(save::load(&path).unwrap().turn, 1234);
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(0o600);
        }
        #[cfg(not(unix))]
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn signal_quit_mode_is_an_untaxed_signal_death() {
        let mut game = Game::new(421);
        game.player.gold = 101;

        apply_termination_signal(&mut game, true).unwrap();

        assert_eq!(game.end, mrzavec::game::EndState::Dead);
        assert_eq!(game.death_cause.as_deref(), Some("signal"));
        assert_eq!(score::amount(&game), 101);
    }

    #[test]
    fn version_message_matches_reference_and_reports_the_dungeon_number() {
        let game = Game::new(4_294_967_299);
        assert_eq!(
            version_message(&game),
            "rogue verzija 5.4.5 izdańje 2026-07-17 temnica 3 (chongo was here)"
        );
    }

    #[test]
    fn wizard_password_is_the_reference_case_sensitive_value() {
        assert!(wizard_password_matches("bathtub"));
        assert!(!wizard_password_matches("Bathtub"));
        assert!(!wizard_password_matches("BATHTUB"));
    }

    #[test]
    fn inventory_views_use_reference_quantity_descriptions_without_x_counts() {
        let mut game = Game::new(109);
        let arrows = game
            .player
            .inventory
            .iter_mut()
            .find(|item| item.kind == ItemKind::Weapon && item.which == 3)
            .unwrap();
        arrows.count = 7;
        let text = inventory_text(&game);
        assert!(text.contains("+0,+0 7 strěl"));
        assert!(!text.contains("x7"));
        assert!(!text.contains(") ) "));
    }

    #[test]
    fn empty_and_picky_inventory_follow_reference_prompt_branches() {
        let mut empty = state(110);
        empty.game.player.inventory.clear();
        assert!(inventory_modal(&mut empty).is_none());
        assert_eq!(
            empty.game.messages.last().map(String::as_str),
            Some("ne imaješ ničego")
        );
        assert!(picky_inventory_prompt(&mut empty).is_none());
        assert_eq!(
            empty.game.messages.last().map(String::as_str),
            Some("ničego ne nosiš")
        );

        let mut single = state(111);
        single.game.player.inventory.truncate(1);
        assert!(picky_inventory_prompt(&mut single).is_none());
        assert!(single.game.messages.last().unwrap().starts_with("a) "));

        let mut multiple = state(112);
        multiple.game.options.terse = true;
        let prompt = picky_inventory_prompt(&mut multiple).unwrap();
        assert!(prompt.starts_with("Prědmet: \na) "));
        assert_eq!(
            prompt.lines().count(),
            multiple
                .game
                .player
                .inventory
                .iter()
                .filter(|item| item.in_pack)
                .count()
                + 1
        );
        assert_eq!(multiple.pending, Some(Pending::PickyInventory));
    }

    #[test]
    fn wizard_ground_inventory_uses_inventory_names_without_coordinates() {
        let mut state = state(113);
        state.game.floor_items.clear();
        state
            .game
            .floor_items
            .push(mrzavec::item::Item::basic(999_113, ItemKind::Potion, 0));
        let text = ground_inventory_modal(&mut state).unwrap();
        assert!(!text.contains(" at "));
        assert!(text.contains(&state.game.inventory_name(&state.game.floor_items[0], false)));

        state.game.floor_items.clear();
        assert!(ground_inventory_modal(&mut state).is_none());
        assert_eq!(
            state.game.messages.last().map(String::as_str),
            Some("ne imaješ ničego")
        );
    }

    #[test]
    fn clear_screen_modal_pages_use_the_compact_terminal() {
        let mut state = state(103);
        state.modal = Some(Modal::full_screen(
            (0..MODAL_PAGE_ROWS + 5)
                .map(|line| format!("line {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ));
        let first = display(&state);
        let first_text = display_row(&first, MODAL_MORE_ROW);
        assert!(first_text.starts_with(" --Dalje--"));

        state.modal.as_mut().unwrap().offset = MODAL_PAGE_ROWS;
        let second = display(&state);
        let second_text = display_row(&second, 0);
        assert!(second_text.starts_with(&format!("line {MODAL_PAGE_ROWS}")));
    }

    #[test]
    fn normal_display_uses_three_event_rows_then_map_and_status() {
        let mut state = state(104);
        state.visible_message = Some("Hello.".into());
        let player = state.game.player.pos;
        let expected_player_glyph = state.game.glyph_at(player);

        let buffer = display(&state);

        assert_eq!(buffer.len(), DISPLAY_WIDTH * DISPLAY_HEIGHT);
        assert!(display_row(&buffer, 0).starts_with("Hello"));
        assert!(display_row(&buffer, 1).trim().is_empty());
        assert!(display_row(&buffer, 2).trim().is_empty());
        let player_screen_row = DUNGEON_FIRST_ROW + player.y as usize - 1;
        assert_eq!(
            buffer[player_screen_row * DISPLAY_WIDTH + player.x as usize],
            expected_player_glyph
        );
        let expected_status = status_text(&state.game);
        assert_eq!(
            display_row(&buffer, STATUS_ROW).trim_end(),
            expected_status.trim_end()
        );
        assert_eq!(DISPLAY_HEIGHT, 26);
        assert_eq!(STATUS_ROW + 1, DISPLAY_HEIGHT);
    }

    #[test]
    fn question_mark_key_opens_complete_help_immediately() {
        let mut app = keyboard_app(state(105));
        press_keys(&mut app, &[KeyCode::ShiftLeft, KeyCode::Slash]);

        app.update();

        let state = app.world().resource::<State>();
        assert_eq!(state.pending, Some(Pending::Help));
        assert_eq!(
            state.modal.as_ref().unwrap().presentation,
            ModalPresentation::FullScreen
        );
        assert_eq!(state.modal.as_deref(), Some(help_text().as_str()));
        assert!(!state.modal.as_deref().unwrap().contains("help for"));
        assert!(!state.modal.as_deref().unwrap().contains("* for all"));
        assert!(display_row(&display(state), MODAL_MORE_ROW).starts_with(" --Dalje--"));
    }

    #[test]
    fn help_space_pages_only_when_more_content_exists_and_escape_closes() {
        let initial_state = state(1051);
        let starting_turn = initial_state.game.turn;
        let help = help_text();
        let expected_lines: Vec<_> = help.lines().collect();
        assert!(expected_lines.len() > MODAL_PAGE_ROWS);

        let mut app = keyboard_app(initial_state);
        press_keys(&mut app, &[KeyCode::ShiftLeft, KeyCode::Slash]);
        app.update();

        for (page, expected_page) in expected_lines.chunks(MODAL_PAGE_ROWS).enumerate() {
            let state = app.world().resource::<State>();
            assert_eq!(state.modal.as_ref().unwrap().offset, page * MODAL_PAGE_ROWS);
            assert_eq!(state.pending, Some(Pending::Help));
            let rendered = display(state);
            for (row, expected) in expected_page.iter().enumerate() {
                assert_eq!(display_row(&rendered, row).trim_end(), *expected);
            }
            let has_next = (page + 1) * MODAL_PAGE_ROWS < expected_lines.len();
            assert_eq!(
                display_row(&rendered, MODAL_MORE_ROW).contains("--Dalje--"),
                has_next
            );
            if has_next {
                press_keys(&mut app, &[KeyCode::Space]);
                app.update();
            }
        }

        let final_offset = app
            .world()
            .resource::<State>()
            .modal
            .as_ref()
            .unwrap()
            .offset;
        press_keys(&mut app, &[KeyCode::Space]);
        app.update();
        let state = app.world().resource::<State>();
        assert_eq!(state.modal.as_ref().unwrap().offset, final_offset);
        assert_eq!(state.pending, Some(Pending::Help));
        assert!(state.modal.is_some());

        press_keys(&mut app, &[KeyCode::Escape]);
        app.update();
        let state = app.world().resource::<State>();
        assert!(state.pending.is_none());
        assert!(state.modal.is_none());
        assert_eq!(state.game.turn, starting_turn);
    }

    #[test]
    fn held_movement_waits_then_repeats_at_a_steady_interval() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut repeat = MovementRepeat::default();
        keys.press(KeyCode::KeyH);

        assert_eq!(repeat.update(&keys, Duration::ZERO, true), None);
        keys.clear();
        assert_eq!(
            repeat.update(
                &keys,
                MOVEMENT_REPEAT_DELAY - Duration::from_millis(1),
                true,
            ),
            None
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_millis(2), true),
            Some('h')
        );
        assert_eq!(
            repeat.update(
                &keys,
                MOVEMENT_REPEAT_INTERVAL - Duration::from_millis(2),
                true,
            ),
            None
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_millis(1), true),
            Some('h')
        );

        keys.release(KeyCode::KeyH);
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, true), None);
        assert_eq!(repeat.key, None);
    }

    #[test]
    fn held_movement_restarts_its_delay_after_input_is_blocked() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut repeat = MovementRepeat::default();
        keys.press(KeyCode::KeyL);
        assert_eq!(repeat.update(&keys, Duration::ZERO, true), None);
        keys.clear();
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_DELAY, true), Some('l'));

        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, false), None);
        assert_eq!(repeat.key, None);
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, true), None);
        assert_eq!(
            repeat.update(
                &keys,
                MOVEMENT_REPEAT_DELAY - Duration::from_millis(1),
                true,
            ),
            None
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_millis(1), true),
            Some('l')
        );
    }

    #[test]
    fn held_wait_uses_the_movement_delay_and_cadence_without_bursts() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut repeat = MovementRepeat::default();
        keys.press(KeyCode::Period);

        assert_eq!(repeat.update(&keys, Duration::ZERO, true), None);
        keys.clear();
        assert_eq!(
            repeat.update(
                &keys,
                MOVEMENT_REPEAT_DELAY - Duration::from_millis(1),
                true,
            ),
            None
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_millis(1), true),
            Some('.')
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_secs(5), true),
            Some('.')
        );
        assert_eq!(
            repeat.update(
                &keys,
                MOVEMENT_REPEAT_INTERVAL - Duration::from_millis(1),
                true,
            ),
            None
        );
        assert_eq!(
            repeat.update(&keys, Duration::from_millis(1), true),
            Some('.')
        );

        keys.release(KeyCode::Period);
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, true), None);
        assert_eq!(repeat.key, None);
    }

    #[test]
    fn held_wait_and_movement_switch_without_competing_repeat_state() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut repeat = MovementRepeat::default();
        keys.press(KeyCode::KeyH);
        assert_eq!(repeat.update(&keys, Duration::ZERO, true), None);
        keys.clear();

        keys.press(KeyCode::Period);
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, true), None);
        assert_eq!(repeat.key, Some(KeyCode::Period));
        keys.clear();
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_DELAY, true), Some('.'));

        keys.press(KeyCode::KeyL);
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_INTERVAL, true), None);
        assert_eq!(repeat.key, Some(KeyCode::KeyL));
        keys.clear();
        assert_eq!(repeat.update(&keys, MOVEMENT_REPEAT_DELAY, true), Some('l'));
    }

    #[test]
    fn keyboard_holds_wait_and_resets_it_for_modifiers_menus_and_release() {
        let initial_state = state(1061);
        let starting_turn = initial_state.game.turn;
        let mut app = keyboard_app(initial_state);
        press_keys(&mut app, &[KeyCode::Period]);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_DELAY - Duration::from_millis(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 2);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::AltLeft);
            keys.clear();
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_DELAY);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);

        {
            let mut state = app.world_mut().resource_mut::<State>();
            state.pending = Some(Pending::Drop);
            state.modal = Some(Modal::full_screen("a) bulava"));
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);
        {
            let mut state = app.world_mut().resource_mut::<State>();
            state.pending = None;
            state.modal = None;
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_DELAY - Duration::from_millis(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 5);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Period);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 5);
    }

    #[test]
    fn held_wait_repeat_state_is_disabled_during_sleep_and_game_over() {
        let mut sleeping = state(1062);
        sleeping.game.player.conditions.asleep_turns = 2;
        let mut sleeping_app = keyboard_app(sleeping);
        press_keys(&mut sleeping_app, &[KeyCode::Period]);
        sleeping_app.update();
        assert_eq!(sleeping_app.world().resource::<MovementRepeat>().key, None);

        let mut ended = state(1063);
        ended.game.end = mrzavec::game::EndState::Quit;
        ended.score_recorded = true;
        let turn = ended.game.turn;
        let mut ended_app = keyboard_app(ended);
        press_keys(&mut ended_app, &[KeyCode::Period]);
        ended_app.update();
        assert_eq!(ended_app.world().resource::<MovementRepeat>().key, None);
        assert_eq!(ended_app.world().resource::<State>().game.turn, turn);
    }

    #[test]
    fn space_on_completed_death_screen_starts_a_fresh_game_without_exiting() {
        let mut initial = state(106_300);
        initial.game.options.name = "Rodney".into();
        initial.game.options.terse = true;
        let expected_options = initial.game.options.clone();
        let previous_dungeon_number = initial.game.dungeon_number;
        initial.game.end = mrzavec::game::EndState::Dead;
        initial.game.death_cause = Some("drakona".into());
        initial.modal = Some(Modal::full_screen("tombstone"));
        initial.pending = Some(Pending::More);
        initial.preserve_message_case = true;
        initial.slow_discovery_lines = vec!["old".into()];
        initial.visible_message = Some("old".into());
        initial.score_recorded = true;
        initial.input_buffer = "old".into();
        initial.count_prefix = "12".into();
        initial.counted_command = Some((Command::Rest, 3));

        let mut app = keyboard_app(initial);
        press_keys(&mut app, &[KeyCode::Space]);
        app.update();

        let restarted = app.world().resource::<State>();
        assert_eq!(restarted.game.end, mrzavec::game::EndState::Playing);
        assert_ne!(restarted.game.dungeon_number, previous_dungeon_number);
        assert_eq!(restarted.game.options, expected_options);
        assert!(restarted.modal.is_none());
        assert!(restarted.pending.is_none());
        assert!(!restarted.preserve_message_case);
        assert!(restarted.slow_discovery_lines.is_empty());
        assert!(restarted.visible_message.is_none());
        assert!(!restarted.score_recorded);
        assert!(restarted.input_buffer.is_empty());
        assert!(restarted.count_prefix.is_empty());
        assert!(restarted.counted_command.is_none());
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    }

    #[test]
    fn escape_on_completed_death_screen_obeys_exit_policy() {
        let mut initial = state(106_301);
        initial.game.end = mrzavec::game::EndState::Dead;
        initial.modal = Some(Modal::full_screen("tombstone"));
        initial.score_recorded = true;

        let mut app = keyboard_app(initial);
        press_keys(&mut app, &[KeyCode::Escape]);
        app.update();

        assert_eq!(
            app.world().resource::<State>().game.end,
            mrzavec::game::EndState::Dead
        );
        assert!(app.world().resource::<State>().modal.is_some());
        assert_eq!(
            app.world().resource::<Messages<AppExit>>().len(),
            usize::from(APPLICATION_EXIT_ENABLED)
        );
    }

    #[test]
    fn x_starts_auto_explore_without_a_dummy_turn_and_o_still_opens_options() {
        let mut initial = state(1064);
        initial.game.monsters.clear();
        assert!(initial.game.can_auto_explore());
        let starting_turn = initial.game.turn;
        let mut app = keyboard_app(initial);
        press_keys(&mut app, &[KeyCode::KeyX]);
        app.update();
        assert_eq!(
            app.world().resource::<State>().game.travel_mode(),
            Some(mrzavec::game::TravelMode::Explore)
        );
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        press_keys(&mut app, &[KeyCode::KeyO]);
        app.update();
        assert_eq!(
            app.world().resource::<State>().pending,
            Some(Pending::Options(0))
        );
        assert!(!app.world().resource::<State>().game.is_traveling());
    }

    #[test]
    fn keyboard_repeats_held_movement_and_resets_for_modifiers() {
        let mut initial_state = state(106);
        initial_state.game.monsters.clear();
        let starting_turn = initial_state.game.turn;
        let movement_key = MOVEMENT_KEYS
            .iter()
            .find_map(|(key, ch)| {
                let mut probe = initial_state.game.clone();
                for _ in 0..4 {
                    probe.execute(parse(*ch));
                }
                (probe.turn == starting_turn + 4 && probe.end == mrzavec::game::EndState::Playing)
                    .then_some(*key)
            })
            .expect("generated level has a direction with four valid movement steps");
        let mut app = keyboard_app(initial_state);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(movement_key);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_DELAY - Duration::from_millis(1));

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(1));

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 2);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::AltLeft);
            keys.clear();
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_INTERVAL);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 3);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(MOVEMENT_REPEAT_DELAY);

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(movement_key);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));

        app.update();
        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 4);
    }

    #[test]
    fn tombstone_contains_reference_fields_and_current_year() {
        let mut game = Game::new(99);
        game.options.name = "Rodney".into();
        game.player.gold = 100;
        game.end = mrzavec::game::EndState::Dead;
        game.death_cause = Some("drakona".into());
        let text = tombstone_text(&game);
        assert!(text.contains("POČIVAJ"));
        assert!(text.contains("MIRU"));
        assert!(text.contains("Rodney"));
        assert!(text.contains("90 Au"));
        assert!(text.contains("smŕť od"));
        assert!(text.contains("drakona"));
        assert!(text.contains(&current_year().to_string()));
    }

    #[test]
    fn tombstone_renders_genitive_causes_without_article_machinery() {
        let mut game = Game::new(104);
        game.end = mrzavec::game::EndState::Dead;

        game.death_cause = Some("akvatora".into());
        let monster = tombstone_text(&game);
        assert!(monster.contains("smŕť od"));
        assert!(monster.contains("akvatora"));

        game.death_cause = Some("glåda".into());
        let starvation = tombstone_text(&game);
        assert!(starvation.contains("glåda"));

        // The internal "signal" key stays machine-readable for score.rs but
        // renders as a genitive.
        game.death_cause = Some("signal".into());
        let signal = tombstone_text(&game);
        assert!(signal.contains("signala"));
        assert_eq!(death_cause_gen(&game), "signala");

        game.death_cause = None;
        assert_eq!(death_cause_gen(&game), "Boga");
    }

    #[test]
    fn tombstone_preserves_long_names_instead_of_clipping_them_to_the_art() {
        let mut game = mrzavec::Game::new(2026);
        game.end = mrzavec::game::EndState::Dead;
        game.options.name = "abcdefghijklmnopqrstuvwxyz".into();
        let cause = mrzavec::lang::phrase(
            &mrzavec::lang::MONSTER_LEX[17],
            interslavic::Case::Gen,
            interslavic::Number::Singular,
        );
        game.death_cause = Some(cause.clone());

        let text = tombstone_text(&game);

        assert!(text.contains("abcdefghijklmnopqrstuvwxyz"));
        assert!(text.contains(&cause));
    }

    #[test]
    fn status_line_uses_reference_stats_and_hunger_format() {
        let mut game = Game::new(101);
        game.depth = 7;
        game.player.gold = 42;
        game.player.stats.hp = 9;
        game.player.stats.max_hp = 12;
        game.player.stats.strength = 14;
        game.player.max_strength = 16;
        game.hungry_state = 2;
        let status = status_text(&game);
        assert!(status.contains("Stųp: 7  Zlåto: 42   "));
        assert!(status.contains("Zdr:  9(12)"));
        assert!(status.contains("Sila: 14(16)"));
        assert!(status.ends_with("Slabosť"));
    }

    #[test]
    fn winner_sale_screen_lists_item_worth_and_gold() {
        let mut game = Game::new(100);
        game.player.gold = 321;
        let text = winner_sales_text(&game);
        assert!(text.starts_with("    Cěna  Prědmet"));
        assert!(text.contains("321  Zlåtniky"));
        assert!(text.contains("a)"));
    }

    #[test]
    fn winner_sale_screen_uses_identified_inventory_counts() {
        let mut game = Game::new(105);
        let arrows = game
            .player
            .inventory
            .iter_mut()
            .find(|item| item.kind == ItemKind::Weapon && item.which == 3)
            .unwrap();
        arrows.count = 7;
        let text = winner_sales_text(&game);
        assert!(text.contains("+0,+0 7 strěl"));
        assert!(!text.contains("x7"));
    }

    #[test]
    fn discoveries_can_be_filtered_by_original_object_glyph() {
        let mut game = Game::new(2);
        game.knowledge.potions[0] = true;
        game.knowledge.scrolls[0] = true;
        let potions = discoveries_text(&mut game, Some('!'));
        assert!(potions.contains("napitȯk"));
        assert!(!potions.contains("svitȯk"));
    }

    #[test]
    fn discovery_prompt_has_reference_verbose_and_terse_forms() {
        let mut game = Game::new(108);
        assert_eq!(
            discoveries_prompt(&game),
            "za kaky vid hoćeš spisȯk? (* za vse)"
        );
        game.options.terse = true;
        assert_eq!(discoveries_prompt(&game), "kaky vid? (* za vse)");
    }

    #[test]
    fn discoveries_include_guesses_and_shuffle_with_the_game_rng() {
        let mut game = Game::new(20);
        game.knowledge.guesses[0] = Some("fizzy".into());
        let mut expected_rng = game.rng;
        for remaining in (1..=POTION_NAMES.len()).rev() {
            let _ = expected_rng.rnd(remaining as u32);
        }

        let text = discoveries_text(&mut game, Some('!'));

        assert!(text.contains("«fizzy»"));
        assert_eq!(game.rng, expected_rng);
    }

    #[test]
    fn discovery_output_uses_the_reference_inventory_style_branches() {
        let mut single = state(200);
        single.game.options.inventory_style = mrzavec::game::InventoryStyle::Clear;
        start_discoveries(&mut single, '!');
        assert!(single.modal.is_none());
        assert!(single.pending.is_none());
        assert_eq!(single.game.messages.last().map(String::as_str), Some(""));
        assert_eq!(
            single.game.recall_message,
            format!(
                "Ničego ne znaješ o {}",
                mrzavec::lang::decl(
                    &mrzavec::lang::POTION,
                    interslavic::Case::Loc,
                    interslavic::Number::Plural
                )
            )
        );

        let mut clear = state(201);
        clear.game.options.inventory_style = mrzavec::game::InventoryStyle::Clear;
        clear.game.knowledge.potions[0] = true;
        clear.game.knowledge.potions[1] = true;
        start_discoveries(&mut clear, '!');
        assert_eq!(clear.pending, Some(Pending::DiscoveryMore));
        assert_eq!(
            clear.modal.as_ref().unwrap().presentation,
            ModalPresentation::FullScreen
        );
        assert!(clear.modal.as_deref().unwrap().ends_with(" --Dalje--"));

        let mut overwrite = state(202);
        overwrite.game.options.inventory_style = mrzavec::game::InventoryStyle::Overwrite;
        start_discoveries(&mut overwrite, '*');
        assert_eq!(overwrite.pending, Some(Pending::DiscoveryMore));
        assert_eq!(
            overwrite.modal.as_ref().unwrap().presentation,
            ModalPresentation::Overlay
        );

        let mut slow = state(203);
        slow.game.options.inventory_style = mrzavec::game::InventoryStyle::Slow;
        start_discoveries(&mut slow, '*');
        assert_eq!(slow.pending, Some(Pending::SlowDiscoveryPrompt));
        assert_eq!(slow.slow_discovery_lines.len(), 4);
        assert_eq!(
            slow.modal.as_ref().unwrap().presentation,
            ModalPresentation::InlinePrompt
        );
        assert!(slow.modal.as_deref().unwrap().ends_with("  --Dalje--"));
    }

    #[test]
    fn overwrite_discovery_capacity_includes_the_continuation_line_and_controls() {
        let mut state = state(204);
        state.game.options.inventory_style = mrzavec::game::InventoryStyle::Overwrite;
        state.game.knowledge.potions.fill(false);
        state.game.knowledge.scrolls.fill(false);
        state.game.knowledge.rings.fill(false);
        state.game.knowledge.sticks.fill(false);
        state.game.knowledge.potions[..5].fill(true);
        state.game.knowledge.scrolls[..5].fill(true);
        state.game.knowledge.rings[..5].fill(true);
        state.game.knowledge.sticks[..7].fill(true);

        let mut line_count_game = state.game.clone();
        assert_eq!(
            discovery_lines(&mut line_count_game, Some('*')).len(),
            STATUS_ROW
        );

        start_discoveries(&mut state, '*');

        let modal = state.modal.as_ref().unwrap();
        assert_eq!(modal.text.lines().count(), STATUS_ROW + 1);
        assert_eq!(modal.presentation, ModalPresentation::FullScreen);
        let buffer = display(&state);
        assert!(display_row(&buffer, MODAL_MORE_ROW).starts_with(" --Dalje--"));
    }

    #[test]
    fn call_prompt_defaults_to_the_reference_appearance_or_existing_guess() {
        let mut game = Game::new(21);
        let potion = mrzavec::item::Item::basic(1, ItemKind::Potion, 0);
        assert_eq!(
            call_default(&game, &potion),
            mrzavec::lang::COLOR_ADJ[game.appearances.potion_colors[0]]
        );

        game.knowledge.guesses[0] = Some("bubbly".into());
        assert_eq!(call_default(&game, &potion), "bubbly");
    }

    #[test]
    fn automatic_call_prompts_use_the_reference_case_and_terse_wording() {
        let mut state = state(210);
        state.game.pending_call = Some((ItemKind::Potion, 0));
        assert!(show_pending_call(&mut state));
        assert_eq!(state.modal.as_deref(), Some("Kako hoćeš to nazvati? "));

        state.game.options.terse = true;
        state.game.pending_call = Some((ItemKind::Potion, 0));
        assert!(show_pending_call(&mut state));
        assert_eq!(state.modal.as_deref(), Some("Nazvati: "));
    }

    #[test]
    fn repeated_call_reuses_the_normal_prefilled_call_flow() {
        let mut state = state(211);
        let item = mrzavec::item::Item::basic(u64::MAX, ItemKind::Scroll, 0);
        state.game.player.inventory.push(item.clone());
        state.game.last_item = Some(item.id);
        let expected = call_default(&state.game, &item);

        assert!(repeat_selected_command(&mut state, Command::Call));

        assert_eq!(state.pending, Some(Pending::CallText(item.id)));
        assert_eq!(state.input_buffer, expected);
        let expected_modal = format!("Kako hoćeš to nazvati? {expected}");
        assert_eq!(state.modal.as_deref(), Some(expected_modal.as_str()));
    }

    #[test]
    fn glyph_identification_names_monsters_and_terrain() {
        assert!(identify_glyph_text('D').contains("drakon"));
        assert!(identify_glyph_text('#').contains("prohod"));
    }

    #[test]
    fn complete_help_lists_every_printable_entry_without_truncation() {
        let expected: Vec<_> = HELP_ENTRIES
            .iter()
            .filter(|entry| entry.print)
            .map(|entry| help_entry_text(entry.command, entry.description))
            .collect();
        let full = help_text();
        let lines: Vec<_> = full.lines().collect();
        let command_heading = format!("-- {} --", speak(HELP_COMMANDS_HEADING));
        let command_start = lines
            .iter()
            .position(|line| *line == command_heading)
            .expect("help has a command-list heading")
            + 1;
        let commands_label = speak(COMMANDS_LABEL);
        let explore_entry = help_entry('x').expect("auto-explore is a printable help entry");
        let explore_action_label = speak(
            explore_entry
                .action_label
                .expect("auto-explore has a pointer label"),
        );

        assert_eq!(lines[0], format!("-- {} --", speak(POINTER_HELP_HEADING)));
        for line in POINTER_HELP_LINES {
            assert!(full.contains(&speak(line)));
        }
        assert!(full.contains(&format!("{commands_label} pokaže vse komandy.")));
        assert!(full.contains(&format!("V možnosťah @ izbiraj {explore_action_label}.")));
        assert_eq!(lines[command_start..], expected);
        assert_eq!(expected.len(), 50);
        assert!(
            lines
                .iter()
                .all(|line| line.chars().count() <= DISPLAY_WIDTH)
        );
        assert!(full.contains(TRAVEL_ACTION_LABEL));
        assert!(full.contains(EXPLORE_TOWARD_ACTION_LABEL));
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("x ") && line.contains("izslědovati"))
        );
        assert!(full.contains("<SHIFT><dir>: běgati v tų strånų"));
        assert!(!full.contains('\t'));
        assert!(full.contains("boriti sę do smŕti ili skoro do smŕti"));
        assert!(full.contains("boriti sę dokolě někto ne umre"));
        assert!(full.contains("otvoriti shell"));
        assert!(full.contains("pokazati verzijų, izdańje, čislo temnice"));
        assert!(!full.contains("Ctrl-Z"));
        assert!(!full.contains("legal no-op"));
        assert!(!full.contains("--Dalje--"));
    }

    #[test]
    fn glyph_identification_uses_unctrl_for_control_characters() {
        assert!(identify_glyph_text('\u{8}').starts_with("'^H': neznany znak"));
    }

    #[test]
    fn magic_detection_view_marks_magic_at_map_coordinates() {
        let mut game = Game::new(190);
        game.floor_items.clear();
        let pos = Pos::new(37, 12);
        let mut ring = mrzavec::item::Item::basic(999, ItemKind::Ring, 0);
        ring.pos = Some(pos);
        game.floor_items.push(ring);

        let view = magic_detection_text(&game);
        let lines: Vec<_> = view.lines().collect();

        assert_eq!(lines[pos.y as usize].chars().nth(pos.x as usize), Some('$'));

        let mut state = state(190);
        state.pending = Some(Pending::MagicDetection);
        state.modal = Some(Modal::full_screen(view));
        let buffer = display(&state);
        assert_eq!(
            state.modal.as_ref().unwrap().presentation,
            ModalPresentation::FullScreen
        );
        assert!(display_row(&buffer, STATUS_ROW).trim().is_empty());
        assert_eq!(buffer.len(), DISPLAY_WIDTH * DISPLAY_HEIGHT);
    }

    #[test]
    fn wizard_map_view_reveals_without_mutating_secret_features() {
        let mut game = Game::new(189);
        let door = Pos::new(37, 12);
        let passage = Pos::new(38, 12);
        let trap = Pos::new(39, 12);
        game.dungeon.map.get_mut(door).unwrap().terrain = mrzavec::map::Terrain::SecretDoor;
        game.dungeon.map.get_mut(passage).unwrap().terrain = mrzavec::map::Terrain::SecretPassage;
        game.dungeon.map.get_mut(trap).unwrap().trap = Some(mrzavec::map::Trap::Bear);
        let before = game.dungeon.clone();

        let view = wizard_map_text(&game);
        let lines: Vec<_> = view.lines().collect();

        assert!(lines[0].starts_with(" --Dalje--"));
        assert_eq!(lines[12].chars().nth(37), Some('+'));
        assert_eq!(lines[12].chars().nth(38), Some('#'));
        assert_eq!(lines[12].chars().nth(39), Some('^'));
        assert_eq!(game.dungeon, before);
    }

    #[test]
    fn wizard_creation_prompts_use_each_reference_subtype_range() {
        assert_eq!(
            wizard_which_prompt(ItemKind::Potion),
            "! (napitȯk) — kako čislo hoćeš? (0-d)"
        );
        assert_eq!(
            wizard_which_prompt(ItemKind::Scroll),
            "? (svitȯk) — kako čislo hoćeš? (0-h)"
        );
        assert_eq!(
            wizard_which_prompt(ItemKind::Weapon),
            ") (orųžje) — kako čislo hoćeš? (0-8)"
        );
        assert_eq!(wizard_kind_count(ItemKind::Ring), 14);
    }

    #[test]
    fn wizard_star_lists_reference_object_probabilities() {
        let mut game = Game::new(108);
        assert_eq!(wizard_list_prompt(&game), "za kaky vid hoćeš spisȯk? ");
        game.options.terse = true;
        assert_eq!(wizard_list_prompt(&game), "kaky vid? ");

        let potions = wizard_probability_text('!').unwrap();
        assert!(potions.starts_with("0: confusion (7%)\n1: hallucination (8%)"));
        assert!(potions.contains("d: levitation (6%)"));
        assert!(wizard_probability_text('D').is_none());
    }

    #[test]
    fn empty_pack_suppresses_wizard_identify_and_charge_prompts() {
        let mut identify = state(106);
        identify.game.player.inventory.clear();
        assert!(wizard_identify_prompt(&mut identify).is_none());
        assert_eq!(
            identify.game.messages.last().map(String::as_str),
            Some("ne imaješ v torbě ničego za opoznańje")
        );
        assert!(identify.pending.is_none());

        let mut charge = state(107);
        charge.game.player.inventory.clear();
        assert!(wizard_charge_prompt(&mut charge).is_none());
        assert_eq!(
            charge.game.messages.last().map(String::as_str),
            Some("ničego ne nosiš")
        );
        assert!(charge.pending.is_none());

        let mut identify_menu = state(108);
        identify_menu.game.wizard = true;
        identify_menu.game.player.inventory = vec![pack_item(50_100, ItemKind::Armor, 0, 'k')];
        let menu = wizard_identify_prompt(&mut identify_menu).unwrap();
        assert!(menu.starts_with("k) "));
        assert_eq!(identify_menu.pending, Some(Pending::Identify));
    }

    #[test]
    fn invalid_ring_hand_retries_with_reference_feedback() {
        let mut verbose = state(116);
        retry_ring_hand(&mut verbose);
        assert_eq!(verbose.modal.as_deref(), Some("Lěva rųka ili prava rųka? "));
        collect_messages(&mut verbose);
        assert_eq!(verbose.visible_message.as_deref(), Some("Prošų, L ili R."));
        assert_eq!(verbose.modal.as_deref(), Some("Lěva rųka ili prava rųka? "));

        let mut terse = state(117);
        terse.game.options.terse = true;
        retry_ring_hand(&mut terse);
        assert_eq!(terse.modal.as_deref(), Some("Lěvy ili pravy pŕstenj? "));
        collect_messages(&mut terse);
        assert_eq!(terse.visible_message.as_deref(), Some("L ili R."));
    }

    #[test]
    fn food_detection_view_marks_food_at_map_coordinates() {
        let mut game = Game::new(191);
        game.floor_items.clear();
        let pos = Pos::new(38, 13);
        let mut food = mrzavec::item::Item::basic(1000, ItemKind::Food, 0);
        food.pos = Some(pos);
        game.floor_items.push(food);

        let view = food_detection_text(&game);
        let lines: Vec<_> = view.lines().collect();

        assert_eq!(lines[pos.y as usize].chars().nth(pos.x as usize), Some(':'));
    }

    #[test]
    fn inventory_hides_individual_numeric_properties_until_known() {
        let mut game = Game::new(198);
        let mut sword = mrzavec::item::Item::basic(1000, ItemKind::Weapon, 1);
        sword.hit_plus = 2;
        sword.damage_plus = 1;
        assert_eq!(game.item_name(&sword), "dȯlgy meč");
        sword.known = true;
        assert!(game.item_name(&sword).contains("+2/+1"));

        let mut stick = mrzavec::item::Item::basic(1001, ItemKind::Stick, 0);
        stick.charges = 17;
        game.knowledge.sticks[0] = true;
        assert!(!game.item_name(&stick).contains("17"));
        stick.known = true;
        assert!(game.item_name(&stick).contains("[17]"));
    }

    #[test]
    fn current_equipment_views_hide_unknown_bonuses_and_show_ring_names() {
        let mut game = Game::new(102);
        let weapon_id = 90_001;
        let mut weapon = mrzavec::item::Item::basic(weapon_id, ItemKind::Weapon, 5);
        weapon.hit_plus = 3;
        weapon.damage_plus = 2;
        game.player.inventory.push(weapon);
        game.player.weapon = Some(weapon_id);
        let weapon_text = equipment_text(&game, "Orųžje", Some(weapon_id));
        assert!(weapon_text.contains("dvorųčny meč"));
        assert!(!weapon_text.contains("+3"));

        let ring_id = 90_002;
        let ring = mrzavec::item::Item::basic(ring_id, ItemKind::Ring, 0);
        let stone = mrzavec::lang::STONE_LEX[game.appearances.ring_stones[0]];
        game.player.inventory.push(ring);
        game.player.rings[0] = Some(ring_id);
        let ring_text = rings_text(&game);
        let ring_head = mrzavec::lang::decl(
            &mrzavec::lang::RING,
            interslavic::Case::Nom,
            interslavic::Number::Singular,
        );
        assert!(ring_text.contains(&format!(
            "{ring_head} {}",
            mrzavec::lang::material_of(&stone)
        )));
        assert!(!ring_text.contains(&ring_id.to_string()));
    }

    #[test]
    fn current_equipment_messages_match_the_nonblocking_reference_forms() {
        let mut game = Game::new(103);
        let weapon = game.player.weapon.unwrap();
        assert!(current_message(&game, Some(weapon), "dŕžiš", None).starts_with("dŕžiš sejčas: "));
        assert_eq!(
            current_message(&game, None, "nosiš", Some("na lěvoj rųkě")),
            "ne nosiš ničego na lěvoj rųkě"
        );

        game.options.terse = true;
        let letter = game
            .player
            .inventory
            .iter()
            .find(|item| item.id == weapon)
            .unwrap()
            .pack_letter
            .unwrap();
        assert!(
            current_message(&game, Some(weapon), "dŕžiš", None).starts_with(&format!("{letter}) "))
        );
        assert_eq!(
            current_message(&game, None, "nosiš", Some("(R)")),
            "ničego (R)"
        );
    }

    #[test]
    fn repeat_reuses_the_previous_item_without_prompting() {
        let mut state = state(3);
        state.game.player.inventory.clear();
        let id = state.game.next_id;
        state.game.next_id += 1;
        let mut potion = mrzavec::item::Item::basic(id, ItemKind::Potion, 0);
        potion.count = 2;
        state.game.player.inventory.push(potion);
        state.game.last_item = Some(id);

        assert!(repeat_selected_command(&mut state, Command::Quaff));

        assert_eq!(state.game.player.inventory[0].count, 1);
        assert!(state.pending.is_none());
    }

    #[test]
    fn repeating_a_consumable_after_it_runs_out_costs_a_turn() {
        let mut state = state(33);
        state.game.player.inventory.clear();
        state.game.last_item = Some(999_999);
        let turn = state.game.turn;

        assert!(repeat_selected_command(&mut state, Command::Quaff));

        assert_eq!(state.game.turn, turn + 1);
        assert_eq!(
            state.game.messages.last().map(String::as_str),
            Some("uže ne imaješ togo")
        );
    }

    #[test]
    fn repeated_identify_scroll_with_no_remaining_pack_ends_the_prompt() {
        let mut state = state(115);
        state.game.player.inventory.clear();
        let id = state.game.next_id;
        state.game.next_id += 1;
        state
            .game
            .player
            .inventory
            .push(mrzavec::item::Item::basic(id, ItemKind::Scroll, 5));
        state.game.last_item = Some(id);

        assert!(repeat_selected_command(&mut state, Command::Read));

        assert!(state.pending.is_none());
        assert!(state.game.pending_identification.is_none());
        assert_eq!(
            state.game.messages.last().map(String::as_str),
            Some("ne imaješ v torbě ničego za opoznańje")
        );
    }

    #[test]
    fn counted_multistep_command_prompts_for_each_iteration() {
        let mut state = state(4);
        state.game.player.inventory = vec![pack_item(53_000, ItemKind::Potion, 0, 'a')];
        state.counted_command = Some((Command::Quaff, 2));

        continue_counted_command(&mut state);

        assert_eq!(state.pending, Some(Pending::Quaff));
        assert_eq!(state.counted_command, Some((Command::Quaff, 1)));
        assert!(state.modal.as_deref().unwrap().starts_with("a) "));
        assert!(!state.modal.as_deref().unwrap().contains("* for list"));
    }

    #[test]
    fn final_counted_prompt_becomes_the_repeat_command_at_reference_time() {
        let mut state = state(40);
        state.game.player.inventory = vec![pack_item(53_001, ItemKind::Potion, 0, 'a')];
        state.game.last_command = Some('s');
        state.game.last_item = Some(123);
        state.counted_command = Some((Command::Quaff, 1));

        continue_counted_command(&mut state);

        assert_eq!(state.pending, Some(Pending::Quaff));
        assert_eq!(state.counted_command, None);
        assert_eq!(state.game.last_command, Some('q'));
        assert_eq!(state.game.previous_command, Some('s'));
        assert_eq!(state.game.previous_item, Some(123));
        assert_eq!(state.game.last_item, None);
    }

    #[test]
    fn empty_pack_counted_actions_finish_every_remaining_iteration() {
        let mut state = state(41);
        state.game.player.inventory.clear();
        state.counted_command = Some((Command::Quaff, 2));
        let turn = state.game.turn;

        continue_counted_command(&mut state);

        assert_eq!(state.counted_command, None);
        assert_eq!(state.pending, None);
        assert_eq!(state.game.turn, turn + 2);
        assert_eq!(state.game.last_command, Some('q'));
    }

    #[test]
    fn illegal_wizard_command_clears_a_count_before_the_final_iteration() {
        let mut state = state(42);
        state.game.wizard = false;
        state.game.last_command = Some('s');
        state.counted_command = Some((Command::Wizard(WizardCommand::Create), 2));

        continue_counted_command(&mut state);

        assert_eq!(state.counted_command, None);
        assert_eq!(state.game.last_command, Some('s'));
        assert_eq!(
            state
                .game
                .messages
                .iter()
                .filter(|message| message.as_str() == "nepraviľna komanda 'C'")
                .count(),
            1
        );
    }

    #[test]
    fn empty_pack_item_menus_preserve_reference_turn_rules() {
        let mut consuming = state(30);
        consuming.game.player.inventory.clear();
        let turn = consuming.game.turn;
        assert!(select_action_menu(&mut consuming, Pending::Read, true).is_none());
        assert_eq!(consuming.game.turn, turn + 1);
        assert_eq!(
            consuming.game.messages.last().map(String::as_str),
            Some("ničego ne nosiš")
        );

        let mut free = state(31);
        free.game.player.inventory.clear();
        let turn = free.game.turn;
        assert!(select_action_menu(&mut free, Pending::Wield, false).is_none());
        assert_eq!(free.game.turn, turn);
    }

    #[test]
    fn invalid_item_selection_keeps_the_menu_with_unctrl_feedback() {
        let mut state = state(114);
        state.game.player.inventory = vec![pack_item(52_000, ItemKind::Potion, 0, 'a')];
        state.modal = select_item_menu(&mut state, Pending::Quaff);
        retry_invalid_item(&mut state, Pending::Quaff, '\u{8}');
        let modal = state.modal.as_deref().unwrap();
        assert!(
            modal
                .lines()
                .next()
                .unwrap()
                .contains("'^H' ne jest praviľny prědmet")
        );
        assert!(modal.contains("a) "));
        assert!(!modal.contains("* for list"));
        collect_messages(&mut state);
        assert_eq!(
            state.visible_message.as_deref(),
            Some("'^H' ne jest praviľny prědmet.")
        );
        assert!(state.modal.as_deref().unwrap().contains("a) "));
        assert_eq!(state.game.recall_message, "'^H' ne jest praviľny prědmet");
        assert!(!is_item_selection(Pending::Options(0)));
    }

    #[test]
    fn recall_uses_the_dedicated_reference_message_buffer() {
        let mut game = Game::new(116);
        game.message("message to recall");
        game.message_without_recall("illegal command 'x'");

        recall_last_message(&mut game);

        assert_eq!(
            game.messages.last().map(String::as_str),
            Some("message to recall")
        );
        assert_eq!(game.recall_message, "message to recall");
    }

    #[test]
    fn endmsg_capitalization_is_presentation_only_with_reference_exceptions() {
        assert_eq!(message_display_text("nahodiš zlåto"), "Nahodiš zlåto");
        assert_eq!(message_display_text("a) napitȯk"), "a) napitȯk");
        assert_eq!(message_display_text("'^H': neznany"), "'^H': neznany");

        let mut state = state(1160);
        let displayed = remembered_inline_prompt(&mut state, "v ktorų strånų? ");
        assert_eq!(displayed.text, "V ktorų strånų? ");
        assert_eq!(displayed.presentation, ModalPresentation::InlinePrompt);
        assert_eq!(state.game.recall_message, "v ktorų strånų? ");

        state.game.message("h\tvlěvo");
        state.preserve_message_case = true;
        let buffer = display(&state);
        assert_eq!(
            buffer.into_iter().take(13).collect::<String>(),
            "h       vlěvo"
        );
    }

    #[test]
    fn event_sentences_normalize_capitalization_punctuation_and_spacing() {
        let mut stream = None;
        append_event_message(&mut stream, "  udarjaješ orka  ", false);
        append_event_message(&mut stream, "ork tę ne udarjaje!", false);
        append_event_message(&mut stream, "to uže ima tȯčkų.", false);

        assert_eq!(
            stream.as_deref(),
            Some("Udarjaješ orka. Ork tę ne udarjaje! To uže ima tȯčkų.")
        );
    }

    #[test]
    fn event_sentences_leave_parenthesized_and_preserved_case_endings_alone() {
        assert_eq!(
            event_sentence("imaješ sejčas 25 zlåtnikov (cěna 25)", false).as_deref(),
            Some("Imaješ sejčas 25 zlåtnikov (cěna 25)")
        );
        assert_eq!(
            event_sentence("rogue verzija 5.4.5 izdańje", true).as_deref(),
            Some("rogue verzija 5.4.5 izdańje")
        );
    }

    #[test]
    fn event_wrapping_breaks_at_word_boundaries() {
        assert_eq!(
            wrap_terminal_text("You hit the orc. The orc misses!", 12),
            ["You hit the", "orc. The orc", "misses!"]
        );
        assert_eq!(
            wrap_terminal_text(&"A".repeat(30), 12),
            ["A".repeat(12), "A".repeat(12), "A".repeat(6)]
        );
    }

    #[test]
    fn retry_with_no_eligible_items_cancels_instead_of_stranding_the_selection() {
        let mut state = state(324);
        state.game.player.inventory.clear();
        state.pending = Some(Pending::Quaff);
        retry_invalid_item(&mut state, Pending::Quaff, 'x');
        assert!(state.pending.is_none());
        assert!(state.modal.is_none());
    }

    #[test]
    fn single_line_item_menus_render_full_screen_rather_than_inline() {
        let mut state = state(325);
        state.game.player.inventory = vec![pack_item(60_000, ItemKind::Potion, 0, 'a')];
        state.modal = select_item_menu(&mut state, Pending::Quaff);
        state.visible_message = Some("Vse sę vrti.".into());
        assert_eq!(
            state.modal.as_ref().unwrap().presentation,
            ModalPresentation::FullScreen
        );
        let buffer = display(&state);
        assert!(display_row(&buffer, 0).starts_with("a) "));
    }

    #[test]
    fn consecutive_messages_render_together_without_more_or_space_waiting() {
        let mut sequence = state(1161);
        sequence.game.message("prva věsť");
        sequence.game.message("druga věsť!");
        collect_messages(&mut sequence);

        assert_eq!(
            sequence.visible_message.as_deref(),
            Some("Prva věsť. Druga věsť!")
        );
        let top = (0..EVENT_ROWS)
            .map(|row| display_row(&display(&sequence), row))
            .collect::<String>();
        assert!(top.starts_with("Prva věsť. Druga věsť!"));
        assert!(!top.contains("--Dalje--"));
    }

    #[test]
    fn combined_events_do_not_block_the_next_gameplay_command() {
        let mut initial_state = state(1162);
        initial_state.game.monsters.clear();
        initial_state.game.message("first event");
        initial_state.game.message("second event");
        collect_messages(&mut initial_state);
        let starting_turn = initial_state.game.turn;
        let mut app = keyboard_app(initial_state);
        press_keys(&mut app, &[KeyCode::Period]);

        app.update();

        assert_eq!(app.world().resource::<State>().game.turn, starting_turn + 1);
    }

    #[test]
    fn three_line_event_area_wraps_and_retains_the_newest_content() {
        let mut state = state(1162);
        state.visible_message = Some(format!(
            "{}{}{}{}!",
            "A".repeat(DISPLAY_WIDTH),
            "B".repeat(DISPLAY_WIDTH),
            "C".repeat(DISPLAY_WIDTH),
            "D".repeat(DISPLAY_WIDTH - 1),
        ));

        let buffer = display(&state);
        assert_eq!(display_row(&buffer, 0), "B".repeat(DISPLAY_WIDTH));
        assert_eq!(display_row(&buffer, 1), "C".repeat(DISPLAY_WIDTH));
        assert_eq!(
            display_row(&buffer, 2),
            format!("{}!", "D".repeat(DISPLAY_WIDTH - 1))
        );
    }

    #[test]
    fn pending_prompt_stays_visible_after_combined_events() {
        let mut prompted = state(1163);
        prompted.pending = Some(Pending::IdentifyGlyph);
        prompted.modal = Some(Modal::inline_prompt("Čto hoćeš opoznati? "));
        prompted.game.message("něčto sę stalo");
        prompted.game.message("vse sę vrti");
        collect_messages(&mut prompted);

        assert_eq!(prompted.modal.as_deref(), Some("Čto hoćeš opoznati? "));
        assert_eq!(prompted.pending, Some(Pending::IdentifyGlyph));
        let buffer = display(&prompted);
        let top = (0..EVENT_ROWS)
            .map(|row| display_row(&buffer, row))
            .collect::<String>();
        assert!(top.starts_with("Něčto sę stalo. Vse sę vrti. Čto hoćeš opoznati?"));
        assert!(!top.contains("--Dalje--"));

        let mut app = keyboard_app(prompted);
        press_keys(&mut app, &[KeyCode::ShiftLeft, KeyCode::KeyD]);

        app.update();

        let prompted = app.world().resource::<State>();
        assert!(prompted.pending.is_none());
        assert!(prompted.modal.is_none());
        assert!(prompted.game.messages.last().unwrap().contains("drakon"));
    }

    #[test]
    fn every_item_action_menu_is_immediate_and_correctly_filtered() {
        let mut base = state(115);
        base.game.player.inventory = vec![
            pack_item(50_000, ItemKind::Potion, 0, 'a'),
            pack_item(50_001, ItemKind::Scroll, 0, 'b'),
            pack_item(50_002, ItemKind::Food, 0, 'c'),
            pack_item(50_003, ItemKind::Weapon, 0, 'd'),
            pack_item(50_004, ItemKind::Armor, 0, 'e'),
            pack_item(50_005, ItemKind::Ring, 0, 'f'),
            pack_item(50_006, ItemKind::Stick, 0, 'g'),
            pack_item(50_007, ItemKind::Amulet, 0, 'h'),
        ];
        let cases = [
            (Pending::Quaff, "a)", vec!["b)", "g)"]),
            (Pending::Read, "b)", vec!["a)", "g)"]),
            (Pending::Eat, "c)", vec!["a)", "g)"]),
            (Pending::Wield, "a)", vec!["e)"]),
            (Pending::Wear, "e)", vec!["d)", "f)"]),
            (Pending::PutRing, "f)", vec!["e)", "g)"]),
            (Pending::ThrowSelect, "a)", vec![]),
            (Pending::ZapSelect, "g)", vec!["a)", "d)"]),
            (Pending::WizardCharge, "g)", vec!["a)", "d)"]),
        ];

        for (pending, expected, excluded) in cases {
            let mut state = state(1151);
            state.game = base.game.clone();
            let menu = select_item_menu(&mut state, pending).unwrap();
            assert!(menu.contains(expected), "{pending:?}: {}", menu.text);
            for letter in excluded {
                assert!(!menu.contains(letter), "{pending:?}: {}", menu.text);
            }
            assert_eq!(state.pending, Some(pending));
            assert!(!menu.contains("* for list"));
            assert!(!menu.contains("--Dalje--"));
        }

        let mut drop_state = state(1152);
        drop_state.game = base.game.clone();
        let drop_menu = select_item_menu(&mut drop_state, Pending::Drop).unwrap();
        assert_eq!(drop_menu.lines().count(), 8);

        let mut wield_state = state(11521);
        wield_state.game = base.game.clone();
        let wield_menu = select_item_menu(&mut wield_state, Pending::Wield).unwrap();
        assert_eq!(wield_menu.lines().count(), 7);
        assert!(!wield_menu.contains("e)"));

        let mut throw_state = state(11522);
        throw_state.game = base.game.clone();
        let throw_menu = select_item_menu(&mut throw_state, Pending::ThrowSelect).unwrap();
        assert_eq!(throw_menu.lines().count(), 8);

        let mut call_state = state(1153);
        call_state.game = base.game.clone();
        let call_menu = select_item_menu(&mut call_state, Pending::CallSelect).unwrap();
        assert!(call_menu.contains("a)"));
        assert!(call_menu.contains("g)"));
        assert!(!call_menu.contains("c)"));
        assert!(!call_menu.contains("h)"));

        let mut identify_state = state(1154);
        identify_state.game = base.game;
        identify_state.game.pending_identification = Some(mrzavec::game::IdentifyKind::Potion);
        let identify_menu = select_item_menu(&mut identify_state, Pending::Identify).unwrap();
        assert!(identify_menu.contains("a)"));
        assert_eq!(identify_menu.lines().count(), 1);
    }

    #[test]
    fn single_item_menu_stays_open_and_inappropriate_nonempty_pack_is_free() {
        let mut single = state(1155);
        single.game.player.inventory = vec![pack_item(51_000, ItemKind::Potion, 0, 'm')];
        let menu = select_action_menu(&mut single, Pending::Quaff, true).unwrap();
        assert_eq!(menu.lines().count(), 1);
        assert!(menu.starts_with("m) "));
        assert_eq!(single.pending, Some(Pending::Quaff));

        let mut inappropriate = state(1156);
        inappropriate.game.player.inventory = vec![pack_item(51_001, ItemKind::Stick, 0, 's')];
        let turn = inappropriate.game.turn;
        assert!(select_action_menu(&mut inappropriate, Pending::Quaff, true).is_none());
        assert_eq!(inappropriate.game.turn, turn);
        assert_eq!(
            inappropriate.game.messages.last().map(String::as_str),
            Some("ne imaješ ničego prigodnogo")
        );
        assert!(inappropriate.pending.is_none());
    }

    #[test]
    fn normal_item_commands_open_their_filtered_menus_on_the_first_keypress() {
        let cases: &[(&[KeyCode], Pending, &str)] = &[
            (&[KeyCode::KeyQ], Pending::Quaff, "a)"),
            (&[KeyCode::KeyR], Pending::Read, "b)"),
            (&[KeyCode::KeyE], Pending::Eat, "c)"),
            (&[KeyCode::KeyW], Pending::Wield, "d)"),
            (&[KeyCode::ShiftLeft, KeyCode::KeyW], Pending::Wear, "e)"),
            (&[KeyCode::ShiftLeft, KeyCode::KeyP], Pending::PutRing, "f)"),
            (&[KeyCode::KeyD], Pending::Drop, "a)"),
            (&[KeyCode::KeyT], Pending::ThrowSelect, "d)"),
            (&[KeyCode::KeyZ], Pending::ZapSelect, "g)"),
            (&[KeyCode::KeyC], Pending::CallSelect, "a)"),
        ];

        for (keys, expected_pending, expected_item) in cases {
            let mut initial_state = state(1157);
            initial_state.game.player.inventory = vec![
                pack_item(55_000, ItemKind::Potion, 0, 'a'),
                pack_item(55_001, ItemKind::Scroll, 0, 'b'),
                pack_item(55_002, ItemKind::Food, 0, 'c'),
                pack_item(55_003, ItemKind::Weapon, 0, 'd'),
                pack_item(55_004, ItemKind::Armor, 0, 'e'),
                pack_item(55_005, ItemKind::Ring, 0, 'f'),
                pack_item(55_006, ItemKind::Stick, 0, 'g'),
            ];
            let mut app = keyboard_app(initial_state);
            press_keys(&mut app, keys);

            app.update();

            let state = app.world().resource::<State>();
            assert_eq!(state.pending, Some(*expected_pending), "{keys:?}");
            let menu = state.modal.as_deref().unwrap();
            assert!(menu.contains(expected_item), "{keys:?}: {menu}");
            assert!(!menu.contains("* for list"), "{keys:?}: {menu}");
        }
    }

    #[test]
    fn item_menu_letters_select_and_escape_or_invalid_letters_do_not_act() {
        let id = 56_000;
        let mut initial_state = state(1158);
        let mut potion = pack_item(id, ItemKind::Potion, 0, 'a');
        potion.count = 2;
        initial_state.game.player.inventory = vec![potion];
        let starting_turn = initial_state.game.turn;
        let mut app = keyboard_app(initial_state);
        press_keys(&mut app, &[KeyCode::KeyQ]);
        app.update();

        press_keys(&mut app, &[KeyCode::KeyZ]);
        app.update();
        let state = app.world().resource::<State>();
        assert_eq!(state.pending, Some(Pending::Quaff));
        assert!(
            state
                .modal
                .as_deref()
                .unwrap()
                .contains("'z' ne jest praviľny prědmet")
        );
        assert!(state.modal.as_deref().unwrap().contains("a) "));
        assert_eq!(state.game.turn, starting_turn);

        press_keys(&mut app, &[KeyCode::Escape]);
        app.update();
        let state = app.world().resource::<State>();
        assert!(state.pending.is_none());
        assert!(state.modal.is_none());
        assert_eq!(state.game.player.inventory[0].count, 2);
        assert_eq!(state.game.turn, starting_turn);

        press_keys(&mut app, &[KeyCode::KeyQ]);
        app.update();
        press_keys(&mut app, &[KeyCode::KeyA]);
        app.update();
        let state = app.world().resource::<State>();
        assert_eq!(state.game.player.inventory[0].count, 1);
        assert_eq!(state.game.last_item, Some(id));
        assert_eq!(state.game.turn, starting_turn + 1);
    }

    #[test]
    fn throw_and_zap_select_items_before_requesting_and_using_a_direction() {
        let weapon_id = 57_000;
        let mut throw_state = state(1159);
        throw_state.game.monsters.clear();
        throw_state.game.player.inventory = vec![pack_item(weapon_id, ItemKind::Weapon, 0, 'a')];
        let throw_turn = throw_state.game.turn;
        let mut throw_app = keyboard_app(throw_state);
        press_keys(&mut throw_app, &[KeyCode::KeyT]);
        throw_app.update();
        assert_eq!(
            throw_app.world().resource::<State>().pending,
            Some(Pending::ThrowSelect)
        );
        press_keys(&mut throw_app, &[KeyCode::KeyA]);
        throw_app.update();
        let throw_direction = throw_app.world().resource::<State>();
        assert_eq!(
            throw_direction.pending,
            Some(Pending::ThrowDirection(weapon_id))
        );
        assert!(
            throw_direction
                .modal
                .as_deref()
                .is_some_and(|modal| modal.starts_with("V ktorų strånų? \nh       vlěvo"))
        );
        press_keys(&mut throw_app, &[KeyCode::KeyH]);
        throw_app.update();
        let throw_result = throw_app.world().resource::<State>();
        assert!(throw_result.pending.is_none());
        assert_eq!(
            throw_result.game.last_direction,
            Some(mrzavec::command::Direction::Left)
        );
        assert_eq!(throw_result.game.turn, throw_turn + 1);

        let stick_id = 57_001;
        let mut zap_state = state(1160);
        let mut stick = pack_item(stick_id, ItemKind::Stick, 0, 'b');
        stick.charges = 2;
        zap_state.game.player.inventory = vec![stick];
        let zap_turn = zap_state.game.turn;
        let mut zap_app = keyboard_app(zap_state);
        press_keys(&mut zap_app, &[KeyCode::KeyZ]);
        zap_app.update();
        assert_eq!(
            zap_app.world().resource::<State>().pending,
            Some(Pending::ZapSelect)
        );
        press_keys(&mut zap_app, &[KeyCode::KeyB]);
        zap_app.update();
        assert_eq!(
            zap_app.world().resource::<State>().pending,
            Some(Pending::ZapDirection(stick_id))
        );
        press_keys(&mut zap_app, &[KeyCode::KeyH]);
        zap_app.update();
        let state = zap_app.world().resource::<State>();
        assert!(state.pending.is_none());
        assert_eq!(state.game.turn, zap_turn + 1);
        assert_eq!(state.game.player.inventory[0].charges, 1);
    }

    #[test]
    fn ring_call_identify_and_wizard_charge_menus_enter_their_next_states() {
        let ring_id = 58_000;
        let mut ring_state = state(1161);
        ring_state.game.player.inventory = vec![pack_item(ring_id, ItemKind::Ring, 0, 'a')];
        ring_state.game.player.rings = [None, None];
        ring_state.modal = select_item_menu(&mut ring_state, Pending::PutRing);
        let mut ring_app = keyboard_app(ring_state);
        press_keys(&mut ring_app, &[KeyCode::KeyA]);
        ring_app.update();
        let ring_result = ring_app.world().resource::<State>();
        assert_eq!(ring_result.pending, Some(Pending::PutRingHand(ring_id)));
        assert_eq!(
            ring_result.modal.as_ref().unwrap().presentation,
            ModalPresentation::InlinePrompt
        );
        assert!(ring_result.modal.as_deref().unwrap().contains("rųka"));

        let call_id = 58_001;
        let mut call_state = state(1162);
        call_state.game.player.inventory = vec![pack_item(call_id, ItemKind::Potion, 0, 'a')];
        call_state.modal = select_item_menu(&mut call_state, Pending::CallSelect);
        let mut call_app = keyboard_app(call_state);
        press_keys(&mut call_app, &[KeyCode::KeyA]);
        call_app.update();
        let call_result = call_app.world().resource::<State>();
        assert_eq!(call_result.pending, Some(Pending::CallText(call_id)));
        assert!(call_result.modal.as_deref().unwrap().contains("nazvati"));

        let identify_id = 58_002;
        let mut identify_state = state(1163);
        identify_state.game.player.inventory =
            vec![pack_item(identify_id, ItemKind::Potion, 0, 'a')];
        identify_state.game.pending_identification = Some(mrzavec::game::IdentifyKind::Potion);
        assert!(show_pending_identification(&mut identify_state));
        let mut identify_app = keyboard_app(identify_state);
        press_keys(&mut identify_app, &[KeyCode::KeyA]);
        identify_app.update();
        let identify_result = identify_app.world().resource::<State>();
        assert!(identify_result.pending.is_none());
        assert!(identify_result.game.player.inventory[0].known);
        assert!(identify_result.game.pending_identification.is_none());

        let stick_id = 58_003;
        let mut charge_state = state(1164);
        charge_state.game.wizard = true;
        charge_state.game.player.inventory = vec![pack_item(stick_id, ItemKind::Stick, 0, 'a')];
        charge_state.modal = wizard_charge_prompt(&mut charge_state);
        let mut charge_app = keyboard_app(charge_state);
        press_keys(&mut charge_app, &[KeyCode::KeyA]);
        charge_app.update();
        let state = charge_app.world().resource::<State>();
        assert!(state.pending.is_none());
        assert_eq!(state.game.player.inventory[0].charges, 10_000);
    }

    #[test]
    fn save_confirmation_uses_the_configured_reference_filename() {
        let mut game = Game::new(34);
        game.options.save_file = "/tmp/rodney.save".into();
        assert_eq!(
            save_confirmation(&game),
            "shråniti fajl (/tmp/rodney.save)? "
        );
    }

    #[test]
    fn quit_confirmation_accepts_only_y_and_every_other_key_cancels() {
        for ch in ['n', 'x', '\u{1b}', ' '] {
            let mut state = state(340);
            state.pending = Some(Pending::QuitConfirm);
            state.modal = Some(Modal::inline_prompt("istinno li ⟨v2:izhoditi⟩?"));
            resolve_quit_confirmation(&mut state, ch);
            assert_eq!(state.game.end, mrzavec::game::EndState::Playing);
            assert_eq!(state.pending, None);
            assert_eq!(state.modal, None);
        }

        for ch in ['y', 'Y'] {
            let mut state = state(341);
            state.pending = Some(Pending::QuitConfirm);
            resolve_quit_confirmation(&mut state, ch);
            assert_eq!(state.game.end, mrzavec::game::EndState::Quit);
        }
    }

    #[test]
    fn counted_throw_starts_with_the_item_menu() {
        let mut state = state(32);
        state.game.player.inventory = vec![pack_item(54_000, ItemKind::Weapon, 0, 'a')];
        state.counted_command = Some((Command::Throw, 1));

        continue_counted_command(&mut state);

        assert_eq!(state.pending, Some(Pending::ThrowSelect));
        assert!(state.modal.as_deref().unwrap().starts_with("a) "));
        assert_eq!(state.game.recall_message, "");
    }

    #[test]
    fn counted_and_repeated_throws_preserve_saved_item_and_direction_state() {
        let id = 59_000;
        let mut weapon = pack_item(id, ItemKind::Weapon, 0, 'a');
        weapon.count = 2;
        let mut counted = state(321);
        counted.game.monsters.clear();
        counted.game.player.inventory = vec![weapon.clone()];
        counted.counted_command = Some((Command::Throw, 2));
        continue_counted_command(&mut counted);
        let mut app = keyboard_app(counted);
        press_keys(&mut app, &[KeyCode::KeyA]);
        app.update();
        press_keys(&mut app, &[KeyCode::KeyH]);
        app.update();
        let counted_result = app.world().resource::<State>();
        assert_eq!(counted_result.pending, Some(Pending::ThrowSelect));
        assert!(counted_result.counted_command.is_none());
        assert_eq!(counted_result.game.player.inventory[0].count, 1);
        assert_eq!(counted_result.game.last_item, None);
        assert_eq!(counted_result.game.previous_item, Some(id));
        assert_eq!(counted_result.game.last_direction, None);
        assert_eq!(
            counted_result.game.previous_direction,
            Some(mrzavec::command::Direction::Left)
        );

        let mut repeated = state(322);
        repeated.game.monsters.clear();
        repeated.game.player.inventory = vec![weapon];
        repeated.game.last_item = Some(id);
        repeated.game.last_direction = Some(mrzavec::command::Direction::Left);
        let turn = repeated.game.turn;
        assert!(repeat_selected_command(&mut repeated, Command::Throw));
        assert_eq!(repeated.game.player.inventory[0].count, 1);
        assert_eq!(repeated.game.turn, turn + 1);
        assert!(repeated.pending.is_none());
    }

    #[test]
    fn item_menu_space_pages_then_retries_like_any_invalid_key() {
        let id = 59_001;
        let mut potion = pack_item(id, ItemKind::Potion, 0, 'a');
        potion.count = 2;
        let mut initial_state = state(323);
        initial_state.game.player.inventory = vec![potion];
        initial_state.pending = Some(Pending::Quaff);
        initial_state.modal = Some(Modal::full_screen(
            (0..MODAL_PAGE_ROWS + 5)
                .map(|line| format!("line {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ));
        let mut app = keyboard_app(initial_state);
        press_keys(&mut app, &[KeyCode::Space]);
        app.update();
        assert_eq!(
            app.world()
                .resource::<State>()
                .modal
                .as_ref()
                .unwrap()
                .offset,
            MODAL_PAGE_ROWS
        );

        press_keys(&mut app, &[KeyCode::Space]);
        app.update();
        let state = app.world().resource::<State>();
        assert_eq!(state.modal.as_ref().unwrap().offset, 0);
        assert_eq!(state.pending, Some(Pending::Quaff));
        let modal = state.modal.as_deref().unwrap();
        assert!(modal.contains("' ' ne jest praviľny prědmet"));
        assert!(modal.contains("a) "));

        press_keys(&mut app, &[KeyCode::KeyA]);
        app.update();
        let state = app.world().resource::<State>();
        assert_eq!(state.game.player.inventory[0].count, 1);
        assert_eq!(state.game.last_item, Some(id));
        assert!(state.pending.is_none());
    }

    #[test]
    fn direction_prompts_preserve_the_reference_forms_with_the_terse_typo_fixed() {
        let mut state = state(2070);
        let verbose = direction_prompt(&mut state, Pending::ZapDirection(1)).unwrap();
        assert!(verbose.starts_with("V ktorų strånų? \nh       vlěvo"));
        assert_eq!(verbose.lines().count(), 9);
        assert_eq!(state.game.recall_message, "v ktorų strånų? ");

        state.game.options.terse = true;
        let terse = direction_prompt(&mut state, Pending::ZapDirection(1)).unwrap();
        assert!(terse.starts_with("Strana: \nh       vlěvo"));
        assert_eq!(terse.lines().count(), 9);
        assert_eq!(state.game.recall_message, "strana: ");
    }

    #[test]
    fn decimal_count_whitelist_matches_the_reference_command_switch() {
        for command in [
            'h', 'L', '\u{8}', '.', 'a', 'q', 'r', 's', 't', 'z', 'm', 'I', 'C', '\u{1}', '\u{4}',
            '\u{1a}',
        ] {
            assert!(
                countable_command(command),
                "{command:?} should accept a count"
            );
        }
        for command in [
            'e', 'w', 'W', 'T', 'P', 'R', 'd', 'i', 'f', 'F', '?', 'Q', 'S',
        ] {
            assert!(
                !countable_command(command),
                "{command:?} should discard a count"
            );
        }
    }

    #[test]
    fn only_get_item_and_get_direction_prompts_reset_the_repeat_command() {
        for pending in [
            Pending::Quaff,
            Pending::Read,
            Pending::Eat,
            Pending::Wield,
            Pending::Wear,
            Pending::PutRing,
            Pending::Drop,
            Pending::ThrowSelect,
            Pending::ZapSelect,
            Pending::ThrowDirection(1),
            Pending::ZapDirection(1),
            Pending::FightDirection(false),
            Pending::MoveDirection,
            Pending::TrapDirection,
            Pending::Identify,
            Pending::CallSelect,
            Pending::WizardCharge,
        ] {
            assert!(prompt_resets_last(pending), "{pending:?} should reset");
        }
        for pending in [
            Pending::PutRingHand(1),
            Pending::RemoveRingHand,
            Pending::PickyInventory,
            Pending::Help,
            Pending::WizardCreateType,
            Pending::QuitConfirm,
        ] {
            assert!(
                !prompt_resets_last(pending),
                "{pending:?} should keep the current repeat command"
            );
        }
    }
}
