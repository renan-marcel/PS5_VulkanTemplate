// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the pieces only a game needs.
//!
//! A small "game" runs in the page's main area: a calm procedural landscape
//! with a live HUD over it (ui::HealthBar, ui::AmmoCounter,
//! ui::ObjectiveTracker, ui::MinimapFrame), driven by a timeline that takes
//! damage, heals, fires, reloads and completes objectives. Above it sits a row
//! of triggers: the ui::PauseMenu, a ui::UnlockPopup of each tier, the
//! ui::ProfilePicker, and two panels that swap in over the game, a
//! ui::InventoryGrid and a ui::NodeMap. Pausing stops the game's clock, as it
//! would in a game. Square changes the knobs of all of them together.

use crate::app::concept::{Context, TourStep};
use crate::audio::cues::Cue;
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::ui::components::badge::AvatarShape;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, default_theme,
    fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::hud::{
    AmmoCounter, AmmoStyle, HealthBar, HealthBarStyle, HealthKind, HudBacking, MapPip,
    MinimapFrame, MinimapShape, MinimapStyle, ObjectiveStyle, ObjectiveTracker,
};
use crate::ui::components::inventory_grid::{InventoryGrid, InventoryItem, InventoryStyle};
use crate::ui::components::list::ListItem;
use crate::ui::components::node_map::{MapLink, MapNode, NodeMap, NodeMapStyle, NodeState};
use crate::ui::components::overlay::{draw_overlay_panel, wrap_body, wrap_heading};
use crate::ui::components::pause_menu::{PauseLayout, PauseMenu, PauseMenuStyle};
use crate::ui::components::profile_picker::{Profile, ProfilePicker, ProfilePickerStyle};
use crate::ui::components::progress::solid_surface;
use crate::ui::components::unlock_popup::{
    PopupAnchor, Unlock, UnlockPopup, UnlockPopupStyle, UnlockTier,
};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::Pulse;
use crate::ui::theme::Theme;
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

const TRIGGERS: i32 = 8;
const TRIGGER_Y: f32 = 246.0;
const TRIGGER_HEIGHT: f32 = 58.0;
const TRIGGER_GAP: f32 = 14.0;
const CAPTION_Y: f32 = 342.0;
/// The game's picture, and the room the two panels swap into.
const MAIN: Rect = Rect::new(96.0, 360.0, 1728.0, 592.0);
const HUD_INSET: f32 = 36.0;
const TRIGGER_BRONZE: i32 = 0;
const TRIGGER_PAUSE: i32 = 4;
const TRIGGER_PROFILES: i32 = 5;
const TRIGGER_INVENTORY: i32 = 6;
const TRIGGER_NODES: i32 = 7;
static TRIGGER_LABELS: [&str; 8] = [
    "Bronze",
    "Silver",
    "Gold",
    "Special",
    "Pause",
    "Profiles",
    "Inventory",
    "Skill tree",
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Focus {
    #[default]
    Triggers,
    Inventory,
    Nodes,
}

static VARIANTS: [&str; 3] = [
    "Segmented, round map, left",
    "Plates, square map, centre",
    "Bare, compact, right",
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Open",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static PAUSE_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Resume",
        ..Hint::DEFAULT
    },
];
static PROFILE_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Play",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Close",
        ..Hint::DEFAULT
    },
];
static BAG_HINTS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Lift",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Filter",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Back",
        ..Hint::DEFAULT
    },
];
static CARRY_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Carry",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Set down",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Put back",
        ..Hint::DEFAULT
    },
];
static TREE_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Learn",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Back",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const BACK: u32 = action_bit(Action::Back);
const WEST: u32 = action_bit(Action::West);
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.45,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: 0,
        nav: Direction::Right,
        capture: "game",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.5,
        press: BACK,
        nav: Direction::None,
        capture: "game-pause",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: BACK,
        nav: Direction::None,
        capture: "game-profiles",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: CONFIRM,
        nav: Direction::None,
        capture: "game-inventory",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: BACK,
        nav: Direction::None,
        capture: "game-nodes",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: WEST,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: WEST,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: WEST,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct Goal {
    text: &'static str,
    distance: &'static str,
}

const GOAL_SETS: i32 = 3;
const GOAL_LINES: i32 = 3;
static GOAL_TITLES: [&str; 3] = ["The Lantern Pass", "Signal in the Fog", "Hollow Reach"];
static GOALS: [[Goal; 3]; 3] = [
    [
        Goal {
            text: "Reach the signal tower",
            distance: "240 m",
        },
        Goal {
            text: "Light the beacon",
            distance: "",
        },
        Goal {
            text: "Hold until dawn",
            distance: "2:00",
        },
    ],
    [
        Goal {
            text: "Find the ferryman",
            distance: "80 m",
        },
        Goal {
            text: "Cross the black water",
            distance: "",
        },
        Goal {
            text: "Open the sluice gate",
            distance: "410 m",
        },
    ],
    [
        Goal {
            text: "Follow the ridge road",
            distance: "1.2 km",
        },
        Goal {
            text: "Disarm three snares",
            distance: "0 / 3",
        },
        Goal {
            text: "Meet the warden",
            distance: "",
        },
    ],
];
static HITS: [f32; 4] = [24.0, 31.0, 22.0, 17.0];
#[derive(Clone, Copy, Default)]
struct UnlockSample {
    title: &'static str,
    subtitle: &'static str,
    points: i32,
}

static UNLOCKS: [UnlockSample; 4] = [
    UnlockSample {
        title: "First steps",
        subtitle: "Leave the valley",
        points: 10,
    },
    UnlockSample {
        title: "Pathfinder",
        subtitle: "Find five hidden shrines",
        points: 25,
    },
    UnlockSample {
        title: "First light",
        subtitle: "Reach the summit before dawn",
        points: 50,
    },
    UnlockSample {
        title: "Nothing left unseen",
        subtitle: "Earn every other medal",
        points: 100,
    },
];
#[derive(Clone, Copy, Default)]
struct Player {
    name: &'static str,
    detail: &'static str,
    extra: &'static str,
    accent: u32,
    controller: i32,
}

static PLAYERS: [Player; 4] = [
    Player {
        name: "Mara Voss",
        detail: "Played today",
        extra: "Level 12, 63 hours",
        accent: 0x5aa9ff,
        controller: 1,
    },
    Player {
        name: "Tomas Reyk",
        detail: "Played yesterday",
        extra: "Level 7, 21 hours",
        accent: 0xff8a5a,
        controller: 2,
    },
    Player {
        name: "Ines Calder",
        detail: "Played last week",
        extra: "Level 19, 140 hours",
        accent: 0x7bd88f,
        controller: 0,
    },
    Player {
        name: "Guest",
        detail: "Nothing is saved",
        extra: "Starts a new journey",
        accent: 0xc79bff,
        controller: 0,
    },
];
const GEAR: i32 = 1;
const SUPPLIES: i32 = 2;
const KEYS: i32 = 3;
static FILTER_NAMES: [&str; 4] = ["All", "Gear", "Supplies", "Keys"];
const FILTERS: i32 = 4;
/// Rarity colours are content, like the metals of a medal: a rare item is
/// blue in every theme.
const UNCOMMON: u32 = 0x4fbf6b;
const RARE: u32 = 0x4a90e2;
const EPIC: u32 = 0xa55eea;
const LEGEND: u32 = 0xf0a030;
const BOTTLE: i32 = 0;
const BLADE: i32 = 1;
const LANTERN: i32 = 2;
const DROP: i32 = 3;
const KEY: i32 = 4;
const CHART: i32 = 5;
const CLOAK: i32 = 6;
const BOLT: i32 = 7;
const HORN: i32 = 8;
#[derive(Clone, Copy, Default)]
struct Loot {
    name: &'static str,
    about: &'static str,
    count: i32,
    max_stack: i32,
    kind: i32,
    category: i32,
    /// 0: common
    rarity: u32,
    /// which picture stands for it (see draw_loot)
    glyph: i32,
}

static LOOT: [Loot; 12] = [
    Loot {
        name: "Tonic",
        about: "Restores a little health. Stacks to nine.",
        count: 3,
        max_stack: 9,
        kind: 1,
        category: SUPPLIES,
        rarity: 0,
        glyph: BOTTLE,
    },
    Loot {
        name: "Tonic",
        about: "Restores a little health. Stacks to nine.",
        count: 4,
        max_stack: 9,
        kind: 1,
        category: SUPPLIES,
        rarity: 0,
        glyph: BOTTLE,
    },
    Loot {
        name: "Warden blade",
        about: "A patient weapon, heavier than it looks.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: GEAR,
        rarity: RARE,
        glyph: BLADE,
    },
    Loot {
        name: "Lantern",
        about: "Burns for an hour on one measure of oil.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: GEAR,
        rarity: UNCOMMON,
        glyph: LANTERN,
    },
    Loot {
        name: "Oil",
        about: "One measure. Stacks to five.",
        count: 2,
        max_stack: 5,
        kind: 2,
        category: SUPPLIES,
        rarity: 0,
        glyph: DROP,
    },
    Loot {
        name: "Oil",
        about: "One measure. Stacks to five.",
        count: 4,
        max_stack: 5,
        kind: 2,
        category: SUPPLIES,
        rarity: 0,
        glyph: DROP,
    },
    Loot {
        name: "Sluice key",
        about: "Opens the gate under the mill.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: KEYS,
        rarity: LEGEND,
        glyph: KEY,
    },
    Loot {
        name: "Ridge map",
        about: "The road north, and what watches it.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: KEYS,
        rarity: UNCOMMON,
        glyph: CHART,
    },
    Loot {
        name: "Storm cloak",
        about: "Sheds rain and, some say, arrows.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: GEAR,
        rarity: EPIC,
        glyph: CLOAK,
    },
    Loot {
        name: "Bolt",
        about: "Crossbow bolts. Stacks to forty.",
        count: 26,
        max_stack: 40,
        kind: 3,
        category: SUPPLIES,
        rarity: 0,
        glyph: BOLT,
    },
    Loot {
        name: "Bolt",
        about: "Crossbow bolts. Stacks to forty.",
        count: 9,
        max_stack: 40,
        kind: 3,
        category: SUPPLIES,
        rarity: 0,
        glyph: BOLT,
    },
    Loot {
        name: "Signal horn",
        about: "Carries across the whole pass.",
        count: 1,
        max_stack: 1,
        kind: 0,
        category: GEAR,
        rarity: RARE,
        glyph: HORN,
    },
];
const LOOT_COUNT: i32 = LOOT.len() as i32;
#[derive(Clone, Copy, Default)]
struct Skill {
    x: f32,
    y: f32,
    label: &'static str,
}

/// Wider than the panel on purpose: the camera has to follow the focus.
static SKILLS: [Skill; 19] = [
    Skill {
        x: 0.0,
        y: 220.0,
        label: "Core",
    },
    Skill {
        x: 230.0,
        y: 100.0,
        label: "Dash",
    },
    Skill {
        x: 230.0,
        y: 340.0,
        label: "Guard",
    },
    Skill {
        x: 470.0,
        y: 40.0,
        label: "Leap",
    },
    Skill {
        x: 470.0,
        y: 190.0,
        label: "Focus",
    },
    Skill {
        x: 470.0,
        y: 400.0,
        label: "Parry",
    },
    Skill {
        x: 720.0,
        y: 100.0,
        label: "Vault",
    },
    Skill {
        x: 720.0,
        y: 300.0,
        label: "Riposte",
    },
    Skill {
        x: 960.0,
        y: 40.0,
        label: "Glide",
    },
    Skill {
        x: 960.0,
        y: 220.0,
        label: "Surge",
    },
    Skill {
        x: 960.0,
        y: 400.0,
        label: "Bulwark",
    },
    Skill {
        x: 1210.0,
        y: 130.0,
        label: "Tempest",
    },
    Skill {
        x: 1210.0,
        y: 330.0,
        label: "Aegis",
    },
    Skill {
        x: 1460.0,
        y: 60.0,
        label: "Stormcall",
    },
    Skill {
        x: 1460.0,
        y: 240.0,
        label: "Overdrive",
    },
    Skill {
        x: 1460.0,
        y: 410.0,
        label: "Bastion",
    },
    Skill {
        x: 1710.0,
        y: 150.0,
        label: "Zenith",
    },
    Skill {
        x: 1710.0,
        y: 340.0,
        label: "Citadel",
    },
    Skill {
        x: 1950.0,
        y: 240.0,
        label: "Ascendant",
    },
];
static SKILL_LINKS: [MapLink; 28] = [
    MapLink { from: 0, to: 1 },
    MapLink { from: 0, to: 2 },
    MapLink { from: 1, to: 3 },
    MapLink { from: 1, to: 4 },
    MapLink { from: 2, to: 4 },
    MapLink { from: 2, to: 5 },
    MapLink { from: 3, to: 6 },
    MapLink { from: 4, to: 6 },
    MapLink { from: 4, to: 7 },
    MapLink { from: 5, to: 7 },
    MapLink { from: 6, to: 8 },
    MapLink { from: 6, to: 9 },
    MapLink { from: 7, to: 9 },
    MapLink { from: 7, to: 10 },
    MapLink { from: 8, to: 11 },
    MapLink { from: 9, to: 11 },
    MapLink { from: 9, to: 12 },
    MapLink { from: 10, to: 12 },
    MapLink { from: 11, to: 13 },
    MapLink { from: 11, to: 14 },
    MapLink { from: 12, to: 14 },
    MapLink { from: 12, to: 15 },
    MapLink { from: 13, to: 16 },
    MapLink { from: 14, to: 16 },
    MapLink { from: 14, to: 17 },
    MapLink { from: 15, to: 17 },
    MapLink { from: 16, to: 18 },
    MapLink { from: 17, to: 18 },
];
fn opaque(color: Color) -> Color {
    Color::new(color.r, color.g, color.b, 1.0)
}

fn trigger_rect(index: i32) -> Rect {
    let width = (PAGE_AREA.w - TRIGGER_GAP * (TRIGGERS - 1) as f32) / TRIGGERS as f32;
    Rect::new(
        PAGE_AREA.x + index as f32 * (width + TRIGGER_GAP),
        TRIGGER_Y,
        width,
        TRIGGER_HEIGHT,
    )
}

struct GamePage {
    context: Context,
    theme: Theme,
    reduced: bool,
    /// the page's own cues and the triggers' ring
    style: ComponentStyle,
    health: HealthBar,
    ammo: AmmoCounter,
    goals: ObjectiveTracker,
    map: MinimapFrame,
    side_map: MinimapFrame,
    pause: PauseMenu,
    unlocks: UnlockPopup,
    who: ProfilePicker,
    bag: InventoryGrid,
    tree: NodeMap,
    highlight: Highlight,
    press: Pulse,
    /// 0 the game .. 1 a panel over it
    panel: Spring,
    /// the profile picker's own modal
    who_fade: Spring,
    focus: Focus,
    /// the panel last opened: it fades out as itself
    shown: Focus,
    who_open: bool,
    trigger: i32,
    variant: i32,
    filter: i32,
    clock: f32,
    age: f32,
    status: String,
    /// The game's own state.
    game: f32,
    hit_in: f32,
    hit_index: i32,
    rounds: i32,
    reserve: i32,
    reload: f32,
    fire_in: f32,
    burst: i32,
    goal_set: i32,
    goal_in: f32,
    goal_ids: Vec<i32>,
    heading: f32,
}

impl GamePage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            style: ComponentStyle::default(),
            health: HealthBar::default(),
            ammo: AmmoCounter::default(),
            goals: ObjectiveTracker::default(),
            map: MinimapFrame::default(),
            side_map: MinimapFrame::default(),
            pause: PauseMenu::default(),
            unlocks: UnlockPopup::default(),
            who: ProfilePicker::default(),
            bag: InventoryGrid::default(),
            tree: NodeMap::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
            panel: Spring::default(),
            who_fade: Spring::default(),
            focus: Focus::Triggers,
            shown: Focus::Inventory,
            who_open: false,
            trigger: 0,
            variant: 0,
            filter: 0,
            clock: 0.0,
            age: 0.0,
            status: String::new(),
            game: 0.0,
            hit_in: 0.0,
            hit_index: 0,
            rounds: 12,
            reserve: 48,
            reload: -1.0,
            fire_in: 0.0,
            burst: 0,
            goal_set: 0,
            goal_in: 0.0,
            goal_ids: Vec::new(),
            heading: 0.0,
        };
        let mut rows: Vec<ListItem> = (0..5).map(|_| Default::default()).collect();
        rows[0].title = "Resume".to_string();
        rows[1].title = "Inventory".to_string();
        rows[1].value = "12 items".to_string();
        rows[2].title = "Skills".to_string();
        rows[2].value = "3 points".to_string();
        rows[3].title = "Options".to_string();
        rows[3].chevron = true;
        rows[4].title = "Quit to title".to_string();
        this.pause.title = "Hollow Reach".to_string();
        this.pause.subtitle = "Chapter 3, saved four minutes ago".to_string();
        this.pause.set_items(rows);
        // This keeps the room: draw_with() gets what fills it.
        this.pause.side = Some(Rc::new(|_: &Canvas<'_>, _: Rect, _: f32| {}));
        let mut people: Vec<Profile> = Vec::new();
        for player in &PLAYERS {
            let who = Profile {
                name: player.name.to_string(),
                detail: player.detail.to_string(),
                extra: player.extra.to_string(),
                accent: Color::rgb(player.accent, 1.0),
                controller: player.controller,
                ..Profile::default()
            };
            people.push(who);
        }
        this.who.set_profiles(people);
        let mut nodes: Vec<MapNode> = Vec::new();
        for &skill in &SKILLS {
            let node = MapNode {
                x: skill.x,
                y: skill.y,
                label: skill.label.to_string(),
                ..MapNode::default()
            };
            nodes.push(node);
        }
        nodes[0].state = NodeState::Done;
        nodes[1].state = NodeState::Done;
        nodes[2].state = NodeState::Available;
        nodes[3].state = NodeState::Available;
        nodes[4].state = NodeState::Available;
        this.tree.set_nodes(nodes, SKILL_LINKS.to_vec());
        this.tree.set_focus(1, true);
        let themed = Color::new(0.0, 0.0, 0.0, 0.0); // alpha 0: the theme's accent
        this.map.set_pips(vec![
            MapPip {
                angle: 0.7,
                distance: 0.45,
                color: themed,
                ..MapPip::default()
            },
            MapPip {
                angle: 2.4,
                distance: 0.8,
                color: themed,
                ..MapPip::default()
            },
            MapPip {
                angle: 4.4,
                distance: 0.6,
                color: Color::rgb(0xff6b5e, 1.0),
                ..MapPip::default()
            },
            MapPip {
                angle: 5.5,
                distance: 1.4,
                color: themed,
                objective: true,
                ..MapPip::default()
            },
        ]);
        this.side_map.set_pips(this.map.pips().to_vec());

        this.restyle(default_theme(), false);
        this.reset_game();
        this.highlight.snap(trigger_rect(this.trigger));
        this
    }

    fn who_panel(&self) -> Rect {
        let height = self.who.height() + 96.0;
        let width = if self.variant == 1 { 980.0 } else { 1500.0 };
        Rect::new(
            960.0 - width * 0.5,
            (540.0 - height * 0.5).max(60.0),
            width,
            height,
        )
    }

    /// The grid hugs the panel's left edge: its bounds are exactly its slots.
    fn bag_bounds(&self, columns: i32, rows: i32, gap: f32) -> Rect {
        let across = columns as f32;
        let down = rows as f32;
        let room_w: f32 = 900.0;
        let room_h = MAIN.h - 72.0;
        let cell =
            ((room_w - gap * (across - 1.0)) / across).min((room_h - gap * (down - 1.0)) / down);
        let width = across * (cell + gap) - gap;
        let height = down * (cell + gap) - gap;
        Rect::new(
            MAIN.x + 40.0,
            MAIN.y + 36.0 + (room_h - height) * 0.5,
            width,
            height,
        )
    }

    fn say(&mut self, who: &str, what: &str, detail: &str) {
        self.status = format!("{}  ·  {}", who, what);
        if !detail.is_empty() {
            self.status.push_str(&format!("  ·  {}", detail));
        }
    }

    fn fill_bag(&mut self) {
        self.bag.clear();
        // Spread over the grid with gaps, so there is room to move things.
        let slots = self.bag.slot_count();
        for i in 0..LOOT_COUNT {
            let loot = &LOOT[i as usize];
            let mut item = InventoryItem {
                id: i + 1,
                name: loot.name.to_string(),
                count: loot.count,
                max_stack: loot.max_stack,
                kind: loot.kind,
                category: loot.category,
                ..InventoryItem::default()
            };
            if loot.rarity != 0 {
                item.rarity = Color::rgb(loot.rarity, 1.0);
            }
            item.tag = i;
            let mut slot = i * 3 / 2;
            while slot < slots && self.bag.at(slot).is_some() {
                slot += 1;
            }
            if slot < slots {
                self.bag.put(slot, item);
            }
        }
        self.bag.set_focus(0, true);
    }

    /// Every variant starts from the components' defaults, so what it does not
    /// name is the default. State (what is open, the focus, the game) stays.
    fn apply_variant(&mut self) {
        self.style.theme = self.theme;
        self.style.reduced_motion = self.reduced;
        let mut health = HealthBarStyle::default();
        let mut ammo = AmmoStyle::default();
        let mut goals = ObjectiveStyle::default();
        let mut map = MinimapStyle::default();
        let mut pause = PauseMenuStyle::default();
        let mut unlock = UnlockPopupStyle::default();
        let mut who = ProfilePickerStyle::default();
        let mut bag = InventoryStyle::default();
        let mut tree = NodeMapStyle::default();
        let mut health_at = Rect::new(MAIN.x + HUD_INSET, MAIN.y + 30.0, 400.0, 58.0);
        let mut goals_at = Rect::new(MAIN.x + HUD_INSET, MAIN.y + 132.0, 440.0, 210.0);
        let mut map_at = Rect::new(
            MAIN.x + HUD_INSET,
            MAIN.y + MAIN.h - 30.0 - 190.0,
            190.0,
            190.0,
        );
        let mut ammo_at = Rect::new(
            MAIN.x + MAIN.w - HUD_INSET - 360.0,
            MAIN.y + MAIN.h - 30.0 - 76.0,
            360.0,
            76.0,
        );
        health.kind = HealthKind::Segmented;
        pause.side_height = 400.0;
        // The gallery draws this page above the blurred layer: blurring the
        // backdrop would hide the game instead of softening it.
        pause.backdrop_blur = false;
        unlock.anchor = PopupAnchor::TopRight;
        unlock.hold = 2.6;
        unlock.margin = 28.0;
        who.on_surface = true;
        tree.on_surface = true;
        tree.margin = 260.0;
        if self.variant == 1 {
            let plate = HudBacking::Plate;
            health.kind = HealthKind::Continuous;
            health.base.backing = plate;
            ammo.base.backing = plate;
            ammo.pips = true;
            goals.base.backing = plate;
            map.base.backing = plate;
            map.shape = MinimapShape::Square;
            map.rotate = false;
            health_at.x += 8.0;
            health_at.y += 10.0;
            goals_at.x += 8.0;
            goals_at.y += 22.0;
            goals_at.h = 190.0;
            map_at.x += 8.0;
            map_at.y += 14.0;
            map_at.h = 170.0;
            map_at.w = 170.0;
            ammo_at.x -= 8.0;
            ammo_at.y -= 8.0;
            ammo_at.h = 92.0;
            pause.layout = PauseLayout::Center;
            pause.highlight.kind = HighlightKind::Bar;
            pause.side_width = 480.0;
            unlock.anchor = PopupAnchor::BottomCenter;
            who.columns = 3;
            who.avatar_shape = AvatarShape::Rounded;
            who.card_width = 250.0;
            bag.columns = 8;
            bag.rows = 3;
            tree.zoom = 0.8;
            tree.node_size = 72.0;
        } else if self.variant == 2 {
            let bare = HudBacking::None;
            health.base.backing = bare;
            health.kind = HealthKind::Continuous;
            health.bar_height = 14.0;
            health.show_value = false;
            health_at.w = 320.0;
            health_at.h = 44.0;
            ammo.base.backing = bare;
            ammo.ring = false;
            ammo.digits_size = 48.0;
            ammo.label = "Crossbow".to_string();
            goals.base.backing = bare;
            goals.text_size = 21.0;
            goals.row_height = 34.0;
            goals.linger = 0.8;
            goals_at.y -= 14.0;
            map.base.backing = bare;
            map.rotate = false;
            map_at.y += 40.0;
            map_at.h = 150.0;
            map_at.w = 150.0;
            pause.layout = PauseLayout::Right;
            pause.highlight.kind = HighlightKind::Tint;
            pause.dividers = true;
            pause.width = 480.0;
            pause.row_height = 58.0;
            pause.title_size = 38.0;
            pause.side_width = 620.0;
            unlock.anchor = PopupAnchor::TopCenter;
            unlock.width = 470.0;
            unlock.height = 96.0;
            unlock.medal_size = 60.0;
            unlock.title_size = 23.0;
            unlock.subtitle_size = 0.0;
            unlock.sparks = false;
            who.add_card = false;
            who.expand = 0.0;
            who.dim = 0.4;
            who.card_width = 210.0;
            who.avatar_size = 96.0;
            who.card_height = 226.0;
            bag.columns = 5;
            bag.rows = 4;
            bag.wrap = true;
            bag.tilt = 0.0;
            tree.zoom = 1.12;
            tree.flow = false;
        }
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut health.base.base);
        themed(&mut ammo.base.base);
        themed(&mut goals.base.base);
        themed(&mut map.base.base);
        themed(&mut pause.base);
        themed(&mut unlock.base);
        themed(&mut who.base);
        themed(&mut bag.base);
        themed(&mut tree.base);
        self.health.style = health;
        self.health.title = "Warden".to_string();
        self.health.set_bounds(health_at);
        self.ammo.style = ammo.clone();
        self.ammo.set_capacity(12);
        self.ammo.set_bounds(ammo_at);
        self.goals.style = goals;
        self.goals.set_bounds(goals_at);
        self.map.style = map;
        self.map.set_bounds(map_at);
        // The pause menu's own map: north up, on the menu's panel.
        let mut chart = map;
        chart.base.backing = HudBacking::Plate;
        chart.base.frosted = false;
        chart.shape = MinimapShape::Square;
        chart.rotate = false;
        self.side_map.style = chart;
        self.pause.style = pause;
        self.pause
            .set_bounds(Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT));
        self.unlocks.style = unlock.clone();
        // Inside the game's picture, like a console's own notification.
        self.unlocks.set_bounds(MAIN);
        self.who.style = who.clone();
        let panel = self.who_panel();
        self.who.set_bounds(Rect::new(
            panel.x + 40.0,
            panel.y + 48.0,
            panel.w - 80.0,
            panel.h - 96.0,
        ));
        let resized = bag.columns != self.bag.style.columns || bag.rows != self.bag.style.rows;
        self.bag.style = bag;
        self.bag
            .set_bounds(self.bag_bounds(bag.columns, bag.rows, bag.gap));
        if resized || self.bag.item_count() == 0 {
            self.fill_bag();
        }
        self.tree.style = tree;
        self.tree.set_bounds(MAIN.inset(18.0));
    }

    fn reset_game(&mut self) {
        self.game = 0.0;
        self.hit_in = 1.25;
        self.hit_index = 0;
        self.health.set_max(100.0);
        self.health.set_value(100.0, true);
        self.health.set_shield(0.0, true);
        self.rounds = 12;
        self.reserve = 48;
        self.reload = -1.0;
        self.fire_in = 0.5;
        self.burst = 0;
        self.ammo.set_ammo(self.rounds, self.reserve);
        self.ammo.set_reload(-1.0);
        self.goal_set = 0;
        self.goal_in = 2.4;
        self.goals.clear(true);
        self.goal_ids.clear();
        self.add_goals();
        self.heading = 0.4;
        self.map.set_heading(self.heading, true);
        self.side_map.set_heading(0.0, true);
    }

    fn add_goals(&mut self) {
        self.goals.title = GOAL_TITLES[(self.goal_set % GOAL_SETS) as usize].to_string();
        self.goal_ids.clear();
        for &goal in &GOALS[(self.goal_set % GOAL_SETS) as usize] {
            self.goal_ids.push(self.goals.add(
                goal.text.to_string(),
                goal.distance.to_string(),
                None,
            ));
        }
        self.goal_set += 1;
    }

    fn advance_game(&mut self, dt: f32) {
        self.game += dt;
        self.hit_in -= dt;
        if self.hit_in <= 0.0 {
            if self.health.shield() > 0.0 {
                // The shield takes the first blow.
                self.health.set_shield(0.0, false);
                self.hit_in = 1.6;
            } else if self.health.value() > 34.0 {
                self.health.set_value(
                    self.health.value()
                        - HITS[(({
                            let before = self.hit_index;
                            self.hit_index += 1;
                            before
                        }) % 4) as usize],
                    false,
                );
                self.hit_in = 2.2;
            } else {
                self.health.set_value(100.0, false);
                self.health.set_shield(30.0, false);
                self.hit_in = 2.6;
            }
        }
        if self.reload >= 0.0 {
            self.reload += dt / 1.3;
            if self.reload >= 1.0 {
                self.reload = -1.0;
                self.rounds = self.ammo.capacity();
                self.reserve = if self.reserve >= self.ammo.capacity() {
                    self.reserve - self.ammo.capacity()
                } else {
                    48
                };
            }
        } else {
            self.fire_in -= dt;
            if self.fire_in <= 0.0 {
                // Bursts of four, then a breath.
                self.rounds -= 1;
                self.burst = (self.burst + 1) % 4;
                self.fire_in = if self.burst == 0 { 1.1 } else { 0.16 };
                if self.rounds <= 0 {
                    self.reload = 0.0;
                }
            }
        }
        self.ammo.set_ammo(self.rounds, self.reserve);
        self.ammo.set_reload(self.reload);
        self.goal_in -= dt;
        if self.goal_in <= 0.0 {
            self.goal_in = 2.4;
            let mut ticked = false;
            for &id in &self.goal_ids {
                if !ticked && self.goals.complete(id, None) {
                    ticked = true;
                }
            }
            if !ticked && self.goals.count() == 0 {
                self.add_goals();
            }
        }
        self.heading += dt * 0.22;
        self.map.set_heading(self.heading, false);
    }

    fn update_triggers(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let x = trigger_rect(self.trigger).cx();
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant();
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
            return;
        }
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.trigger + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..TRIGGERS).contains(&next) {
                refuse(feedback, &self.style, input, self.highlight.refusal(), x);
                return;
            }
            self.trigger = next;
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.move_,
                trigger_rect(self.trigger).cx(),
                1.0,
                1.0,
            );
            return;
        }
        if input.nav != Direction::None {
            refuse(feedback, &self.style, input, self.highlight.refusal(), x);
            return;
        }
        if !input.is_pressed(Action::Confirm) {
            return;
        }
        self.press.trigger(1.0);
        match self.trigger {
            TRIGGER_PAUSE => {
                self.pause.open(feedback);
                self.say("PauseMenu", "open()", "");
            }
            TRIGGER_PROFILES => {
                self.who_open = true;
                self.who.set_focus(0, true);
                self.who.enter();
                play_cue(
                    feedback,
                    &self.style,
                    self.style.sounds.open,
                    -1.0,
                    1.0,
                    1.0,
                );
                self.say("ProfilePicker", "shown on a panel of the page", "");
            }
            TRIGGER_INVENTORY => {
                let value = Focus::Inventory;
                self.shown = value;
                self.focus = value;
                self.bag.enter();
                play_cue(
                    feedback,
                    &self.style,
                    self.style.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                self.say("InventoryGrid", "confirm lifts, carries and sets down", "");
            }
            TRIGGER_NODES => {
                let value = Focus::Nodes;
                self.shown = value;
                self.focus = value;
                self.tree.enter();
                play_cue(
                    feedback,
                    &self.style,
                    self.style.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                self.say("NodeMap", "a direction picks the best node that way", "");
            }
            _ => {
                let tier = self.trigger - TRIGGER_BRONZE;
                let sample = &UNLOCKS[tier as usize];
                let mut unlock = Unlock {
                    title: sample.title.to_string(),
                    subtitle: sample.subtitle.to_string(),
                    points: sample.points,
                    tier: UnlockTier::ALL[tier as usize],
                    ..Unlock::default()
                };
                unlock.icon = self.variant == 1; // the second variant shows the icon slot
                unlock.tag = tier;
                self.unlocks.push(unlock);
                self.say(
                    "UnlockPopup",
                    "push()",
                    TRIGGER_LABELS[self.trigger as usize],
                );
            }
        }
    }

    fn update_pause(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.pause.handle(input, feedback);
        if event == Event::Activated {
            let text = format!("focus() = {}", self.pause.focus());
            self.say("PauseMenu", "Event::activated", &text);
            if self.pause.focus() == 0 {
                self.pause.close(feedback);
            }
        } else if event == Event::Cancelled {
            self.say("PauseMenu", "Event::cancelled", "");
        }
    }

    fn update_profiles(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.who.handle(input, feedback);
        if event == Event::Activated {
            if self.who.add_focused() {
                self.say("ProfilePicker", "Event::activated", "add_focused()");
            } else {
                let name = self.who.profiles()[self.who.focus() as usize].name.clone();
                self.say("ProfilePicker", "Event::activated", &name);
            }
            self.who_open = false;
        } else if event == Event::Cancelled {
            self.say("ProfilePicker", "Event::cancelled", "");
            self.who_open = false;
        }
    }

    fn update_bag(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::North) {
            self.filter = (self.filter + 1) % FILTERS;
            self.bag
                .set_filter(if self.filter == 0 { -1 } else { self.filter });
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.page,
                -1.0,
                1.0,
                1.0,
            );
            self.say(
                "InventoryGrid",
                "set_filter()",
                FILTER_NAMES[self.filter as usize],
            );
            return;
        }
        let event = self.bag.handle(input, feedback);
        if event == Event::Cancelled {
            self.focus = Focus::Triggers;
            self.say("InventoryGrid", "Event::cancelled", "");
        } else if event == Event::Changed {
            const ACTIONS: [&str; 6] =
                ["none", "picked", "placed", "swapped", "merged", "returned"];
            let move_ = self.bag.last_move();
            let text = format!(
                "{}, slot {} to {}",
                ACTIONS[move_.action as i32 as usize], move_.from, move_.to
            );
            self.say("InventoryGrid", "Event::changed", &text);
        }
    }

    fn update_tree(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.tree.handle(input, feedback);
        if event == Event::Cancelled {
            self.focus = Focus::Triggers;
            self.say("NodeMap", "Event::cancelled", "");
        } else if event == Event::Activated {
            let at = self.tree.focus();
            let name = self.tree.nodes()[at as usize].label.clone();
            if self.tree.nodes()[at as usize].state != NodeState::Available {
                self.say(
                    "NodeMap",
                    "Event::activated",
                    &format!("{} is already learned", name),
                );
                return;
            }
            // The screen decides what a confirm means: here it learns the
            // skill and opens whatever now has a learned parent.
            self.tree.set_state(at, NodeState::Done);
            let links = self.tree.links().to_vec();
            for link in links {
                if link.from == at && self.tree.nodes()[link.to as usize].state == NodeState::Locked
                {
                    self.tree.set_state(link.to, NodeState::Available);
                }
            }
            play_cue(
                feedback,
                &self.style,
                Cue::Connect,
                self.tree.node_rect(at).cx(),
                1.0,
                1.0,
            );
            self.say("NodeMap", "Event::activated", &format!("{} learned", name));
        }
    }

    /// A dusk over layered ridges, tinted by the theme's main colour. It is a
    /// game's picture, not interface: bright at the horizon and dark above, so
    /// the HUD is tested against both.
    fn draw_scene(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, 0);
        let tint = opaque(self.theme.primary);
        let night = mix(Color::rgb(0x0b1430, 1.0), tint, 0.22);
        let glow = mix(Color::rgb(0xffb070, 1.0), tint, 0.22);
        let far = mix(night, glow, 0.42);
        let mid = mix(night, glow, 0.2);
        let near = mix(night, Color::rgb(0x000000, 1.0), 0.35);
        let drift = if self.reduced { 0.0 } else { self.game };
        list.push_clip(MAIN);
        let horizon = MAIN.y + MAIN.h * 0.7;
        list.gradient_rect(
            Rect::new(MAIN.x, MAIN.y, MAIN.w, horizon - MAIN.y),
            0.0,
            night,
            glow,
        );
        list.gradient_rect(
            Rect::new(MAIN.x, horizon, MAIN.w, MAIN.y + MAIN.h - horizon),
            0.0,
            mid,
            near,
        );
        // The sun sits low and right of centre, behind the far ridge.
        let sun_x = MAIN.x + MAIN.w * 0.64;
        let sun_y = horizon - 40.0;
        list.shadow(
            Rect::new(sun_x - 90.0, sun_y - 90.0, 180.0, 180.0),
            90.0,
            150.0,
            Color::rgb(0xffe9c4, 0.42),
        );
        list.circle(sun_x, sun_y, 54.0, Color::rgb(0xfff1d6, 1.0));
        // Three ridges; the nearer ones are larger, darker and drift faster.
        #[derive(Clone, Copy, Default)]
        struct Ridge {
            width: f32,
            height: f32,
            speed: f32,
            lift: f32,
            color: Color,
        }

        let ridges = [
            Ridge {
                width: 420.0,
                height: 190.0,
                speed: 5.0,
                lift: 0.0,
                color: far,
            },
            Ridge {
                width: 560.0,
                height: 250.0,
                speed: 11.0,
                lift: 70.0,
                color: mid,
            },
            Ridge {
                width: 760.0,
                height: 260.0,
                speed: 22.0,
                lift: 170.0,
                color: near,
            },
        ];
        for &ridge in &ridges {
            let step = ridge.width * 0.56;
            let shift = drift * ridge.speed % (step * 2.0);
            let count = (MAIN.w / step) as i32 + 5;
            for i in 0..count {
                // Alternate two heights so the skyline is not a saw blade.
                let tall = ridge.height * (if i % 2 == 0 { 1.0 } else { 0.72 });
                let x = MAIN.x - 2.0 * step + i as f32 * step - shift;
                let base = horizon + ridge.lift + 40.0;
                list.triangle(
                    Rect::new(x, base - tall, ridge.width, tall),
                    ridge.color,
                    0.0,
                    0.0,
                );
            }
            list.rounded_rect(
                Rect::new(MAIN.x, horizon + ridge.lift + 39.0, MAIN.w, MAIN.h),
                0.0,
                ridge.color,
            );
        }
        // A cross-hair dot: where the player is looking.
        let cx = MAIN.cx();
        let cy = MAIN.y + MAIN.h * 0.52;
        list.circle(cx, cy, 5.0, Color::rgb(0x05080d, 0.5));
        list.circle(cx, cy, 3.0, Color::rgb(0xf5f7fb, 1.0));
        list.pop_clip();
        paint.stroke(
            MAIN,
            0.0,
            self.theme.border.max(2.0),
            opaque(mix(self.theme.outline, paint.page_text_muted(), 0.4)),
        );
    }

    /// The bag's icon slot: a plate in the item's rarity and a picture made of
    /// a few shapes, so every item is recognisable without artwork.
    fn draw_loot(theme: &Theme, canvas: &Canvas<'_>, tile: Rect, item: &InventoryItem) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        let surface = solid_surface(theme);
        let plate = if item.rarity.a > 0.0 {
            mix(item.rarity, surface, 0.22)
        } else {
            mix(surface, opaque(theme.text_muted), 0.3)
        };
        paint.fill(tile, theme.radius.min(tile.w * 0.22), plate);
        let ink = Painter::on(plate);
        let s = tile.w;
        let px = |u: f32| -> f32 { tile.x + s * u };
        let py = |v: f32| -> f32 { tile.y + s * v };
        let pen = s * 0.07;
        match LOOT[item.tag as usize % LOOT.len()].glyph {
            it if it == BOTTLE => {
                list.rounded_rect(
                    Rect::new(px(0.3), py(0.42), s * 0.4, s * 0.42),
                    s * 0.08,
                    ink,
                );
                list.rounded_rect(Rect::new(px(0.42), py(0.22), s * 0.16, s * 0.24), 0.0, ink);
                list.rounded_rect(
                    Rect::new(px(0.38), py(0.14), s * 0.24, s * 0.09),
                    s * 0.03,
                    ink,
                );
            }
            it if it == BLADE => {
                list.line(px(0.3), py(0.72), px(0.74), py(0.24), s * 0.09, ink);
                list.line(px(0.3), py(0.54), px(0.48), py(0.72), pen, ink);
            }
            it if it == LANTERN => {
                list.arc(
                    px(0.5),
                    py(0.3),
                    s * 0.14,
                    s * 0.05,
                    -FRAC_PI_2,
                    PI,
                    ink,
                    false,
                );
                list.rounded_rect(Rect::new(px(0.3), py(0.3), s * 0.4, s * 0.08), 0.0, ink);
                list.rounded_rect(
                    Rect::new(px(0.34), py(0.4), s * 0.32, s * 0.34),
                    s * 0.05,
                    ink,
                );
                list.circle(px(0.5), py(0.57), s * 0.07, plate);
                list.rounded_rect(Rect::new(px(0.3), py(0.76), s * 0.4, s * 0.07), 0.0, ink);
            }
            it if it == DROP => {
                list.triangle(
                    Rect::new(px(0.33), py(0.16), s * 0.34, s * 0.42),
                    ink,
                    0.0,
                    0.0,
                );
                list.circle(px(0.5), py(0.6), s * 0.2, ink);
            }
            it if it == KEY => {
                list.ring(px(0.36), py(0.36), s * 0.16, pen, ink);
                list.line(px(0.47), py(0.47), px(0.78), py(0.78), pen, ink);
                list.line(px(0.66), py(0.66), px(0.76), py(0.56), pen, ink);
            }
            it if it == CHART => {
                list.bordered_rect(
                    Rect::new(px(0.2), py(0.28), s * 0.6, s * 0.44),
                    s * 0.03,
                    Color::new(0.0, 0.0, 0.0, 0.0),
                    s * 0.05,
                    ink,
                );
                list.line(px(0.4), py(0.32), px(0.4), py(0.68), s * 0.035, ink);
                list.line(px(0.6), py(0.32), px(0.6), py(0.68), s * 0.035, ink);
                list.circle(px(0.7), py(0.42), s * 0.045, ink);
            }
            it if it == CLOAK => {
                list.triangle(
                    Rect::new(px(0.22), py(0.3), s * 0.56, s * 0.5),
                    ink,
                    0.0,
                    0.0,
                );
                list.circle(px(0.5), py(0.28), s * 0.1, ink);
            }
            it if it == BOLT => {
                list.line(px(0.26), py(0.74), px(0.66), py(0.34), s * 0.06, ink);
                list.triangle(
                    Rect::new(px(0.58), py(0.18), s * 0.24, s * 0.24),
                    ink,
                    0.0,
                    FRAC_PI_4,
                );
                list.line(px(0.24), py(0.62), px(0.38), py(0.76), s * 0.06, ink);
            }
            _ => {
                list.triangle(
                    Rect::new(px(0.24), py(0.26), s * 0.48, s * 0.48),
                    ink,
                    0.0,
                    4.712389,
                );
                list.rounded_rect(
                    Rect::new(px(0.7), py(0.24), s * 0.07, s * 0.52),
                    s * 0.03,
                    ink,
                );
            }
        }
    }

    /// The inventory panel: the grid, and what the focused slot holds.
    fn draw_bag(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        self.bag.draw(canvas);
        let grid = self.bag.bounds();
        let x = (grid.x + grid.w + 48.0).max(MAIN.x + 880.0);
        let right = MAIN.x + MAIN.w - 40.0;
        let room = right - x;
        let mut y = MAIN.y + 44.0;
        // The filter: the category helper, one chip per choice.
        let mut chip_x = x;
        for i in 0..FILTERS {
            let width = paint.label_width(FILTER_NAMES[i as usize], 20.0) + 40.0;
            let look = Look::default();
            paint.chip(
                Rect::new(chip_x, y, width, 42.0),
                FILTER_NAMES[i as usize],
                if i == self.filter { 1.0 } else { 0.0 },
                look,
            );
            chip_x += width + 10.0;
        }
        y += 42.0 + 56.0;
        let held = self.bag.holding();
        let item = if held != 0 {
            self.bag.find(held)
        } else {
            self.bag.at(self.bag.focus())
        };
        if let Some(item) = item {
            let loot = &LOOT[item.tag as usize % LOOT.len()];
            let name = wrap_heading(canvas, &self.theme, &item.name, 36.0, room, 1);
            if !name.is_empty() {
                paint.heading_color(&name[0], x, y, 36.0, self.theme.text, Align::Left);
            }
            let mut rarity = "Common";
            if loot.rarity == UNCOMMON {
                rarity = "Uncommon";
            } else if loot.rarity == RARE {
                rarity = "Rare";
            } else if loot.rarity == EPIC {
                rarity = "Epic";
            } else if loot.rarity == LEGEND {
                rarity = "Legendary";
            }
            y += 40.0;
            if item.rarity.a > 0.0 {
                list.circle(x + 8.0, y - 7.0, 8.0, item.rarity);
                paint.label(
                    rarity,
                    x + 26.0,
                    y,
                    21.0,
                    self.theme.text_muted,
                    Align::Left,
                );
            } else {
                paint.label(rarity, x, y, 21.0, self.theme.text_muted, Align::Left);
            }
            if item.max_stack > 1 {
                let text = format!("{} / {}", item.count, item.max_stack);
                paint.label(&text, right, y, 21.0, self.theme.text_muted, Align::Right);
            }
            y += 44.0;
            for line in &wrap_body(&paint, loot.about, 23.0, room, 3) {
                paint.body(line, x, y, 23.0, self.theme.text, Align::Left);
                y += 33.0;
            }
        } else {
            paint.heading_color("Empty slot", x, y, 36.0, self.theme.text_muted, Align::Left);
            paint.body(
                if held != 0 {
                    "Set it down here."
                } else {
                    "Nothing to lift."
                },
                x,
                y + 44.0,
                23.0,
                self.theme.text_muted,
                Align::Left,
            );
        }
        let foot = MAIN.y + MAIN.h - 44.0;
        list.rounded_rect(
            Rect::new(x, foot - 40.0, room, 1.5),
            0.0,
            self.theme.text_muted.with_alpha(0.25),
        );
        paint.body(
            &fit_body(
                &paint,
                if held != 0 {
                    "Carrying. Like kinds merge, others trade places."
                } else {
                    "Lift an item to carry it."
                },
                21.0,
                room,
            ),
            x,
            foot,
            21.0,
            self.theme.text_muted,
            Align::Left,
        );
    }

    /// The pause menu's side panel: where the player is and what they were doing.
    fn draw_pause_side(&self, canvas: &Canvas<'_>, area: Rect, shown: f32) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let _ = shown;
        let chart = (area.h - 150.0).min((area.w * 0.46).min(220.0));
        paint.label(
            &fit_label(&paint, "CURRENT OBJECTIVE", 17.0, area.w),
            area.x,
            area.y + 16.0,
            17.0,
            self.theme.text_muted,
            Align::Left,
        );
        let title = wrap_heading(canvas, &self.theme, &self.goals.title, 30.0, area.w, 1);
        if !title.is_empty() {
            paint.heading_color(
                &title[0],
                area.x,
                area.y + 58.0,
                30.0,
                self.theme.text,
                Align::Left,
            );
        }
        let text = format!("{} of {} steps left", self.goals.remaining(), GOAL_LINES);
        paint.body(
            &fit_body(&paint, &text, 22.0, area.w),
            area.x,
            area.y + 92.0,
            22.0,
            self.theme.text_muted,
            Align::Left,
        );
        let top = area.y + 124.0;
        if chart >= 90.0 {
            // The map is a member with its own heading spring: it is only
            // placed here, never mutated, so draw() stays pure.
            canvas.list.push_transform(
                1.0,
                0.0,
                0.0,
                area.x - self.side_map.bounds().x,
                top - self.side_map.bounds().y,
            );
            canvas.list.push_transform(
                chart / self.side_map.bounds().w.max(1.0),
                self.side_map.bounds().x,
                self.side_map.bounds().y,
                0.0,
                0.0,
            );
            self.side_map.draw(canvas);
            canvas.list.pop_transform();
            canvas.list.pop_transform();
        }
        let x = area.x + (if chart >= 90.0 { chart + 28.0 } else { 0.0 });
        let room = area.x + area.w - x;
        const NAMES: [&str; 3] = ["Health", "Played", "Deaths"];
        let mut values: [String; 3] = Default::default();
        values[0] = format!("{} / 100", (self.health.value() + 0.5) as i32);
        values[1] = String::from("12:40");
        values[2] = String::from("3");
        let mut y = top + 30.0;
        {
            let mut i: i32 = 0;
            while i < 3 && room > 120.0 {
                paint.body(
                    NAMES[i as usize],
                    x,
                    y,
                    21.0,
                    self.theme.text_muted,
                    Align::Left,
                );
                paint.label(
                    &values[i as usize],
                    x + room,
                    y,
                    21.0,
                    self.theme.text,
                    Align::Right,
                );
                canvas.list.rounded_rect(
                    Rect::new(x, y + 14.0, room, 1.5),
                    0.0,
                    self.theme.text_muted.with_alpha(0.2),
                );
                y += 46.0;
                i += 1;
            }
        }
    }
}

impl Page for GamePage {
    fn title(&self) -> &'static str {
        "Game"
    }

    fn summary(&self) -> &'static str {
        "ui::PauseMenu, UnlockPopup, ProfilePicker, InventoryGrid, NodeMap, HUD"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize]
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        let (theme, context) = (self.theme, self.context.clone());
        self.bag.icon = Some(Rc::new(
            move |canvas: &Canvas<'_>, tile: Rect, item: &InventoryItem, _: f32| {
                Self::draw_loot(&theme, canvas, tile, item);
            },
        ));
        // The icon slot: a cover from the catalogue instead of a medal.
        self.unlocks.icon = Some(Rc::new(
            move |canvas: &Canvas<'_>, area: Rect, unlock: &Unlock, _: f32| {
                if context.catalog.size() == 0 {
                    return;
                }
                let art = context.catalog.at(unlock.tag as usize + 2);
                let radius = theme.radius.min(12.0);
                if art.cover != 0 {
                    canvas.list.image(
                        art.cover,
                        area,
                        CANVAS_UV,
                        Color::rgb(0xffffff, 1.0),
                        radius,
                    );
                } else {
                    canvas.list.gradient_rect(area, radius, art.mid, art.dark);
                }
            },
        ));
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.pause.dismiss();
        self.unlocks.clear(true);
        self.who_open = false;
        self.who_fade.snap(0.0);
        self.focus = Focus::Triggers;
        self.panel.snap(0.0);
        self.status.clear();
        self.reset_game();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.age += dt;
        if self.pause.is_open() {
            self.update_pause(input, feedback);
        } else if self.who_open {
            self.update_profiles(input, feedback);
        } else if self.focus == Focus::Inventory {
            self.update_bag(input, feedback);
        } else if self.focus == Focus::Nodes {
            self.update_tree(input, feedback);
        } else {
            self.update_triggers(input, feedback);
        }
        // The game holds its breath while a menu covers it.
        if !self.pause.is_open() && !self.who_open {
            self.advance_game(dt);
        }
        self.highlight.target(trigger_rect(self.trigger));
        self.highlight.update(dt, &self.style);
        self.press.update(dt, 8.0);
        self.panel.target = if self.focus == Focus::Triggers {
            0.0
        } else {
            1.0
        };
        self.panel.update(dt, self.style.omega().max(12.0));
        self.who_fade.target = if self.who_open { 1.0 } else { 0.0 };
        self.who_fade.update(
            dt,
            self.style.omega().max(12.0) * (if self.who_open { 1.2 } else { 1.8 }),
        );
        self.health.update(dt);
        self.ammo.update(dt);
        self.goals.update(dt);
        self.map.update(dt);
        self.side_map.update(dt);
        self.pause.update(dt);
        self.unlocks.update(dt, feedback);
        self.who.update(dt);
        self.bag.set_active(self.focus == Focus::Inventory);
        self.bag.update(dt);
        self.tree.set_active(self.focus == Focus::Nodes);
        self.tree.update(dt);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        // ---- the triggers ----
        let on_triggers = self.focus == Focus::Triggers;
        for i in 0..TRIGGERS {
            let arrive = if self.reduced {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, i, 0.03, 0.32)
            };
            list.push_opacity(arrive);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.reduced {
                    0.0
                } else {
                    16.0 * (1.0 - arrive)
                },
            );
            let mut look = Look::default();
            if i == self.trigger {
                look.press = clamp01(self.press.value);
            }
            paint.button(
                trigger_rect(i),
                TRIGGER_LABELS[i as usize],
                ButtonKind::Secondary,
                look,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        // One ring for the whole row; it rests, faint, while a panel has the focus.
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        self.highlight.draw(
            canvas,
            &self.style,
            ring,
            cubic_out(self.age / 0.3) * (if on_triggers { 1.0 } else { 0.35 }),
        );
        let swap = clamp01(self.panel.value);
        let mut caption = "HealthBar, ObjectiveTracker, MinimapFrame and AmmoCounter over a game";
        if self.shown == Focus::Inventory && swap > 0.5 {
            caption = "InventoryGrid";
        } else if self.shown == Focus::Nodes && swap > 0.5 {
            caption = "NodeMap";
        }
        paint.label(
            caption,
            PAGE_AREA.x,
            CAPTION_Y,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        if !self.status.is_empty() {
            let room = PAGE_AREA.w - paint.label_width(caption, 20.0) - 60.0;
            paint.body(
                &fit_body(&paint, &self.status, 20.0, room.max(80.0)),
                PAGE_AREA.x + PAGE_AREA.w,
                CAPTION_Y,
                20.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
        // ---- the game, and the panel that covers it ----
        let arrive = cubic_out((self.age - 0.12) / 0.4);
        list.push_opacity(arrive);
        if swap < 0.995 {
            list.push_opacity(1.0 - swap);
            self.draw_scene(canvas);
            // In a game the HUD owns the whole screen; here its soft glows
            // must not spill out of the picture onto the page.
            list.push_clip(MAIN);
            self.health.draw(canvas);
            self.goals.draw(canvas);
            self.map.draw(canvas);
            self.ammo.draw(canvas);
            list.pop_clip();
            list.pop_opacity();
        }
        if swap > 0.005 {
            list.push_opacity(swap);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.reduced {
                    0.0
                } else {
                    18.0 * (1.0 - swap)
                },
            );
            paint.panel(MAIN);
            if self.shown == Focus::Inventory {
                self.draw_bag(canvas);
            } else {
                self.tree.draw(canvas);
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        let fade = clamp01(self.who_fade.value);
        if fade > 0.004 {
            let list = canvas.list;
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x000000, 0.58 * fade),
            );
            let panel = self.who_panel();
            list.push_opacity(clamp01(fade * 1.4));
            list.push_transform(
                if self.reduced {
                    1.0
                } else {
                    lerp(0.95, 1.0, fade)
                },
                panel.cx(),
                panel.cy(),
                0.0,
                if self.reduced {
                    0.0
                } else {
                    20.0 * (1.0 - fade)
                },
            );
            draw_overlay_panel(canvas, &self.theme, panel, true, 0.55, -1.0);
            self.who.draw(canvas);
            list.pop_transform();
            list.pop_opacity();
        }
        self.pause.draw_with(
            canvas,
            Some(&|canvas: &Canvas<'_>, area: Rect, shown: f32| {
                self.draw_pause_side(canvas, area, shown)
            }),
        );
        // Above everything: a reward interrupts nothing and hides behind nothing.
        self.unlocks.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.pause.is_open() {
            return &PAUSE_HINTS;
        }
        if self.who_open {
            return &PROFILE_HINTS;
        }
        if self.focus == Focus::Inventory {
            return if self.bag.holding() != 0 {
                &CARRY_HINTS
            } else {
                &BAG_HINTS
            };
        }
        if self.focus == Focus::Nodes {
            return &TREE_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_game_page(context: &Context) -> Box<dyn Page> {
    Box::new(GamePage::new(context))
}
