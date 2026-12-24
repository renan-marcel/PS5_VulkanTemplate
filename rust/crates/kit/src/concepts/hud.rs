// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Field HUD": an in-game HUD and its pause menu.
//!
//! The screen a player looks at for most of a game: vitals, a compass, the
//! current objective, four abilities and a feed of events, laid over a moving
//! world, plus the pause menu that takes over when Options is pressed. The
//! face buttons stand in for the game: Cross takes a hit, Square heals,
//! Triangle advances the objective. What makes it feel finished:
//!
//!   - the health bar snaps to its new value and leaves a pale "ghost" of the
//!     lost part behind, which drains a moment later on a slower spring, so the
//!     eye reads how hard the hit was; healing fills on a spring with a green
//!     flash, and low health makes the bar pulse under a breathing red vignette;
//!   - a hit is felt everywhere at once: the number pops and drifts up, the
//!     whole HUD group shakes with a decaying transform, the controller rumbles;
//!   - ability tiles show their cooldown as a pie that sweeps away (an arc over
//!     the tile) with the seconds in a monospaced face; a tile on cooldown
//!     refuses softly instead of ignoring the press;
//!   - an objective line ticks itself: the check mark is two lines that grow,
//!     the text is struck through, and a finished card flashes and hands over
//!     to the next objective with a cross-fade;
//!   - gameplay runs on its own clock. Pausing stops that clock (cooldowns,
//!     compass, toasts, the world), blurs the world into glass and keeps the
//!     HUD readable at 30 % behind a menu with one gliding highlight.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Spring, Timer, back_out, clamp01, cubic_in, cubic_out, lerp, quint_out, smoothstep, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, paragraph, text};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_button, draw_hints};
use crate::ui::motion::{Pulse, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::TAU;

const INK: Color = Color::rgb(0xf4f6fb, 1.0);
/// scrims, tiles, text on the accent
const NIGHT: Color = Color::rgb(0x070b12, 1.0);
const GLASS_TINT: Color = Color::rgb(0x0e1726, 1.0);
/// the one highlight colour: amber
const ACCENT: Color = Color::rgb(0xffc14d, 1.0);
const HEALTH: Color = Color::rgb(0xee4b44, 1.0);
const HEALTH_LIGHT: Color = Color::rgb(0xff9580, 1.0);
/// the part of the bar just lost
const GHOST: Color = Color::rgb(0xffe9cf, 1.0);
const HEAL: Color = Color::rgb(0x7df0a2, 1.0);
const STAMINA: Color = Color::rgb(0x86d4ff, 1.0);
/// the low-health vignette
const DANGER: Color = Color::rgb(0xc20f1e, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
/// safe area, left and right
const MARGIN: f32 = 96.0;
/// top edge of the HUD's upper row
const TOP: f32 = 64.0;
const RIGHT: f32 = VIRTUAL_WIDTH - MARGIN;
/// Vitals (top-left).
const BAR_X: f32 = 188.0;
const HEALTH_Y: f32 = 90.0;
const HEALTH_W: f32 = 340.0;
const HEALTH_H: f32 = 22.0;
const STAMINA_Y: f32 = 124.0;
const STAMINA_W: f32 = 260.0;
const STAMINA_H: f32 = 10.0;
const MAX_HEALTH: i32 = 100;
/// below this the bar pulses
const LOW_HEALTH: i32 = 25;
const HEAL_AMOUNT: i32 = 25;
/// seconds the ghost waits before draining
const GHOST_HOLD: f32 = 0.4;
/// the "DOWN" state before the revive
const DOWN_SECONDS: f32 = 2.0;
/// Compass (top-centre).
const COMPASS_W: f32 = 520.0;
const COMPASS_H: f32 = 52.0;
const PIXELS_PER_DEGREE: f32 = 4.4;
/// Objective card (top-right).
const CARD_W: f32 = 420.0;
const CARD_H: f32 = 224.0;
const LINES: i32 = 3;
const NEXT_OBJECTIVE_DELAY: f32 = 1.3;
/// Ability tiles (bottom-right).
const ABILITY_COUNT: i32 = 4;
const TILE: f32 = 96.0;
const TILE_GAP: f32 = 16.0;
const TILE_Y: f32 = 824.0;
/// the button glyph under each tile
const BADGE_Y: f32 = TILE_Y + TILE + 22.0;
const TILE_RADIUS: f32 = 22.0;
/// Toast feed (bottom-left).
const TOAST_H: f32 = 56.0;
const TOAST_PITCH: f32 = 66.0;
const TOAST_BOTTOM: f32 = 962.0;
const TOAST_LIFE: f32 = 4.2;
const AMBIENT_EVERY: f32 = 6.5;
/// Floating numbers (centre).
const FLOATER_LIFE: f32 = 0.95;
/// Pause menu.
const MENU_ITEMS: i32 = 5;
/// below the HUD's top row, which stays visible
const PANEL_Y: f32 = 172.0;
const PANEL_W: f32 = 480.0;
const PANEL_H: f32 = 764.0;
const PANEL_RADIUS: f32 = 36.0;
const MENU_Y: f32 = PANEL_Y + 214.0;
const ROW_H: f32 = 68.0;
const ROW_PITCH: f32 = 78.0;
const SESSION_W: f32 = 460.0;
const SESSION_H: f32 = 392.0;
const DIALOG: Rect = Rect::new(600.0, 366.0, 720.0, 348.0);
static TECHNIQUES: [&str; 6] = [
    "Health bar with a delayed damage ghost: one value snaps, a slower spring drains behind it",
    "Radial cooldown sweeps (DrawList::arc as a pie) with monospaced seconds and a soft refusal",
    "A check mark that draws itself, a strike-through and a card that hands over by cross-fade",
    "Hit feedback in layers: popping numbers, a decaying HUD shake, a vignette, rumble",
    "A separate gameplay clock: pausing freezes cooldowns, compass, toasts and the world",
    "Pause menu on frosted glass over the blurred world, the HUD kept readable at 30 %",
];
static TOUR: [TourStep; 31] = [
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::None,
        capture: "down",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.22,
        press: 0,
        nav: Direction::None,
        capture: "hit",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::None,
        capture: "abilities",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 3.0,
        press: action_bit(Action::Menu),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Down,
        capture: "pause",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "quit",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct Objective {
    title: &'static str,
    lines: [&'static str; 3],
    /// degrees: where the compass marker sits
    bearing: f32,
}

static OBJECTIVES: [Objective; 3] = [
    Objective {
        title: "Reach the Signal Tower",
        lines: [
            "Cross the rope bridge",
            "Scout the ridge camp",
            "Light the beacon",
        ],
        bearing: 38.0,
    },
    Objective {
        title: "The Ferryman's Favour",
        lines: [
            "Find the lost oar",
            "Speak with the ferryman",
            "Cross the Greywater",
        ],
        bearing: 286.0,
    },
    Objective {
        title: "Echoes Below",
        lines: [
            "Enter the old mine",
            "Collect three ember shards",
            "Return to the camp",
        ],
        bearing: 164.0,
    },
];
const OBJECTIVE_COUNT: i32 = OBJECTIVES.len() as i32;
#[derive(Clone, Copy, Default)]
struct Ability {
    /// seconds
    cooldown: f32,
    cue: Cue,
}

/// In D-pad order: up, right, down, left. The same order as the face buttons
/// Triangle, Circle, Cross, Square that the tiles show.
static ABILITIES: [Ability; 4] = [
    // "Dash"
    Ability {
        cooldown: 3.0,
        cue: Cue::Slide,
    },
    // "Flare"
    Ability {
        cooldown: 6.0,
        cue: Cue::Spawn,
    },
    // "Ward"
    Ability {
        cooldown: 10.0,
        cue: Cue::Connect,
    },
    // "Volley"
    Ability {
        cooldown: 14.0,
        cue: Cue::Cascade,
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum ToastKind {
    #[default]
    Pickup,
    Area,
    Achievement,
    Revive,
}

#[derive(Clone, Copy, Default)]
struct Ambient {
    kind: ToastKind,
    text: &'static str,
}

/// Things that "happen" in the world while the player watches.
static AMBIENT: [Ambient; 5] = [
    Ambient {
        kind: ToastKind::Pickup,
        text: "Picked up Rope ×2",
    },
    Ambient {
        kind: ToastKind::Area,
        text: "Area discovered: Hollow Reach",
    },
    Ambient {
        kind: ToastKind::Pickup,
        text: "Picked up Ember Shard",
    },
    Ambient {
        kind: ToastKind::Area,
        text: "Waystone attuned: Greywater Ford",
    },
    Ambient {
        kind: ToastKind::Pickup,
        text: "Picked up Field Tonic ×1",
    },
];
const AMBIENT_COUNT: i32 = AMBIENT.len() as i32;
#[derive(Clone, Copy, Default)]
struct MenuItem {
    label: &'static str,
    /// small figure at the right of the row
    meta: &'static str,
    /// shown under the list while the row is focused
    about: &'static str,
}

static MENU: [MenuItem; 5] = [
    MenuItem {
        label: "Resume",
        meta: "",
        about: "Back to the field. Everything is where you left it.",
    },
    MenuItem {
        label: "Inventory",
        meta: "14/30",
        about: "Rope, field tonics and ember shards. 14 of 30 slots used.",
    },
    MenuItem {
        label: "Map",
        meta: "3/7",
        about: "Hollow Reach and its roads. 3 of 7 areas discovered.",
    },
    MenuItem {
        label: "Settings",
        meta: "",
        about: "Sound, display and controls.",
    },
    MenuItem {
        label: "Quit to title",
        meta: "",
        about: "Progress since the last waystone will be lost.",
    },
];
const NOT_IN_DEMO: &str = "Not part of this demo: the pause menu itself is the exhibit.";
/// A signed angle difference in -180..180 degrees.
fn wrap_degrees(mut degrees: f32) -> f32 {
    degrees = (degrees + 180.0) % 360.0;
    if degrees < 0.0 {
        degrees += 360.0;
    }
    degrees - 180.0
}

fn tile_rect(index: i32) -> Rect {
    let width = ABILITY_COUNT as f32 * TILE + (ABILITY_COUNT - 1) as f32 * TILE_GAP;
    Rect::new(
        RIGHT - width + index as f32 * (TILE + TILE_GAP),
        TILE_Y,
        TILE,
        TILE,
    )
}

/// Rows of the pause menu, in the panel's resting position.
fn row_rect(index: i32) -> Rect {
    Rect::new(
        MARGIN + 20.0,
        MENU_Y + index as f32 * ROW_PITCH,
        PANEL_W - 40.0,
        ROW_H,
    )
}

fn dialog_button(index: i32) -> Rect {
    Rect::new(
        DIALOG.x + 40.0 + index as f32 * 340.0,
        DIALOG.y + DIALOG.h - 40.0 - 68.0,
        300.0,
        68.0,
    )
}

#[derive(Clone)]
struct HudToast {
    alive: bool,
    kind: ToastKind,
    text: String,
    age: f32,
    /// newer toasts have higher numbers
    serial: u32,
    /// 0 is the bottom of the stack
    slot: Spring,
}

impl Default for HudToast {
    fn default() -> Self {
        Self {
            alive: false,
            kind: ToastKind::Pickup,
            text: String::new(),
            age: 0.0,
            serial: 0,
            slot: Spring::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct HudFloater {
    alive: bool,
    heal: bool,
    amount: i32,
    age: f32,
    x: f32,
    y: f32,
}

impl HudFloater {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        alive: false,
        heal: false,
        amount: 0,
        age: 0.0,
        x: 0.0,
        y: 0.0,
    };
}

struct Hud {
    context: Context,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running interface time
    clock: f32,
    /// gameplay time: stands still while paused
    game_time: f32,
    /// the backdrop's clock: gameplay time times speed
    world_time: f32,
    session_time: f32,
    rng: u32,
    /// Vitals.
    health: i32,
    /// the live bar: snaps down, springs up
    fill: Spring,
    /// what the bar showed before the last hit
    ghost: Spring,
    ghost_hold: f32,
    stamina: f32,
    stamina_rest: f32,
    exhausted: bool,
    /// seconds of the DOWN state still to run
    down_left: f32,
    down: Spring,
    danger: Spring,
    /// how fast the world scrolls
    speed: Spring,
    xp: Spring,
    hit: Pulse,
    heal: Pulse,
    shake: Pulse,
    vitals_nudge: Pulse,
    down_nudge: Pulse,
    /// degrees, 0 is north
    heading: f32,
    /// Objective.
    objective: i32,
    previous_objective: i32,
    ticked: i32,
    /// 0..1: how much of each tick is drawn
    tick: [f32; 3],
    next_delay: f32,
    swap: Timer,
    card_flash: Pulse,
    /// Abilities.
    cooldown: [f32; 4],
    ability_flash: [Pulse; 4],
    ability_ready: [Pulse; 4],
    ability_refusal: [Pulse; 4],
    /// L2 held
    palette: Spring,
    /// Feed and numbers.
    toasts: [HudToast; 4],
    toast_serial: u32,
    ambient_timer: f32,
    ambient_next: i32,
    floaters: [HudFloater; 8],
    floater_serial: u32,
    /// Session figures for the pause menu.
    stat_objectives: i32,
    stat_damage: i32,
    stat_abilities: i32,
    stat_downs: i32,
    /// Pause menu.
    paused: bool,
    pause: Spring,
    /// seconds since the menu opened: staggers its rows
    pause_age: f32,
    item: i32,
    highlight: SpringRect,
    menu_nudge: Pulse,
    nudge_vertical: bool,
    /// the focused row was refused: explain instead
    note: bool,
    about: i32,
    about_previous: i32,
    about_fade: Timer,
    dialog: bool,
    dialog_value: Spring,
    dialog_focus: i32,
    dialog_position: Spring,
    curtain: Pulse,
}

impl Hud {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            game_time: 0.0,
            world_time: 0.0,
            session_time: 0.0,
            rng: 0x51f15eed,
            health: MAX_HEALTH,
            fill: Spring::default(),
            ghost: Spring::default(),
            ghost_hold: 0.0,
            stamina: 1.0,
            stamina_rest: 0.0,
            exhausted: false,
            down_left: 0.0,
            down: Spring::default(),
            danger: Spring::default(),
            speed: Spring::default(),
            xp: Spring::default(),
            hit: Pulse::default(),
            heal: Pulse::default(),
            shake: Pulse::default(),
            vitals_nudge: Pulse::default(),
            down_nudge: Pulse::default(),
            heading: 0.0,
            objective: 0,
            previous_objective: 0,
            ticked: 0,
            tick: [0.0; 3],
            next_delay: 0.0,
            swap: Timer::default(),
            card_flash: Pulse::default(),
            cooldown: [0.0; 4],
            ability_flash: [Pulse::DEFAULT; 4],
            ability_ready: [Pulse::DEFAULT; 4],
            ability_refusal: [Pulse::DEFAULT; 4],
            palette: Spring::default(),
            toasts: Default::default(),
            toast_serial: 0,
            ambient_timer: 0.0,
            ambient_next: 0,
            floaters: [HudFloater::DEFAULT; 8],
            floater_serial: 0,
            stat_objectives: 0,
            stat_damage: 0,
            stat_abilities: 0,
            stat_downs: 0,
            paused: false,
            pause: Spring::default(),
            pause_age: 0.0,
            item: 0,
            highlight: SpringRect::default(),
            menu_nudge: Pulse::default(),
            nudge_vertical: false,
            note: false,
            about: 0,
            about_previous: 0,
            about_fade: Timer::default(),
            dialog: false,
            dialog_value: Spring::default(),
            dialog_focus: 0,
            dialog_position: Spring::default(),
            curtain: Pulse::default(),
        };
        this.reset_session();
        this.highlight.snap(row_rect(0));
        this
    }

    fn random(&mut self) -> u32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        self.rng >> 8
    }

    fn is_down(&self) -> bool {
        self.down_left > 0.0
    }

    /// The glyph a logical action wears: Cross and Circle trade places when
    /// the player swapped confirm and back in the settings.
    fn confirm_glyph(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Circle
        } else {
            Button::Cross
        }
    }

    fn back_glyph(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Cross
        } else {
            Button::Circle
        }
    }

    fn ability_glyph(&self, index: i32) -> Button {
        let glyphs = [
            Button::Triangle,
            self.back_glyph(),
            self.confirm_glyph(),
            Button::Square,
        ];
        glyphs[index as usize]
    }

    fn reset_session(&mut self) {
        self.health = MAX_HEALTH;
        self.fill.snap(1.0);
        self.ghost.snap(1.0);
        self.ghost_hold = 0.0;
        self.stamina = 1.0;
        self.stamina_rest = 0.0;
        self.exhausted = false;
        self.speed.snap(1.0);
        self.down_left = 0.0;
        self.heading = 12.0;
        self.previous_objective = 0;
        self.objective = 0;
        self.ticked = 0;
        self.next_delay = 0.0;
        self.swap = Timer::default();
        for tick in &mut self.tick {
            *tick = 0.0;
        }
        for cooldown in &mut self.cooldown {
            *cooldown = 0.0;
        }
        for toast in &mut self.toasts {
            toast.alive = false;
        }
        for floater in &mut self.floaters {
            floater.alive = false;
        }
        self.ambient_timer = 0.7;
        self.ambient_next = 0;
        self.stat_downs = 0;
        self.stat_abilities = 0;
        self.stat_damage = 0;
        self.stat_objectives = 0;
        self.session_time = 0.0;
        self.xp.snap(0.42);
    }

    fn refuse_while_down(&mut self, feedback: &mut Feedback) {
        feedback.play(Cue::Invalid, 0.9, 0.0, 0.4);
        self.down_nudge.trigger(1.0);
    }

    fn update_play(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        // Options pauses. So does losing the controller: a game must not run
        // on while nobody can steer it.
        if input.is_pressed(Action::Menu) || input.focus_lost {
            self.paused = true;
            self.pause_age = 0.0;
            self.item = 0;
            self.note = false;
            self.highlight.snap(row_rect(0));
            feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            return;
        }
        // Abilities sit on the D-pad. `nav` also carries the left stick, which
        // steers here, so a direction that came from the stick is not a press.
        const DPAD: u32 = action_bit(Action::Up)
            | action_bit(Action::Down)
            | action_bit(Action::Left)
            | action_bit(Action::Right);
        let tilted = input.stick_x.abs() > 0.3 || input.stick_y.abs() > 0.3;
        let from_stick = (input.held | input.pressed) & DPAD == 0 && tilted;
        if input.nav != Direction::None && !from_stick {
            let index = if input.nav == Direction::Up {
                0
            } else if input.nav == Direction::Right {
                1
            } else if input.nav == Direction::Down {
                2
            } else {
                3
            };
            self.trigger_ability(index, !input.nav_repeat, feedback);
        }
        // Holding L2 turns the face buttons into the four tiles, the way an
        // action game's ability palette works; without it they drive the demo.
        let palette = input.is_held(Action::JumpPrev) || input.trigger_l > 0.5;
        self.palette.target = if palette { 1.0 } else { 0.0 };
        if palette {
            if input.is_pressed(Action::North) {
                self.trigger_ability(0, true, feedback);
            }
            if input.is_pressed(Action::Back) {
                self.trigger_ability(1, true, feedback);
            }
            if input.is_pressed(Action::Confirm) {
                self.trigger_ability(2, true, feedback);
            }
            if input.is_pressed(Action::West) {
                self.trigger_ability(3, true, feedback);
            }
            return;
        }
        if input.is_pressed(Action::Confirm) {
            self.take_damage(feedback);
        }
        if input.is_pressed(Action::West) {
            self.heal(feedback);
        }
        if input.is_pressed(Action::North) {
            self.advance_objective(feedback);
        }
        if input.is_pressed(Action::Back) {
            self.trigger_ability(1, true, feedback);
        }
    }

    fn take_damage(&mut self, feedback: &mut Feedback) {
        if self.is_down() {
            self.refuse_while_down(feedback);
            return;
        }
        let amount = self.health.min(8 + (self.random() % 13) as i32);
        // The ghost keeps showing what the bar showed before the hit, and
        // every further hit restarts its wait: a flurry reads as one loss.
        self.ghost.snap(self.ghost.value.max(self.fill.value));
        self.ghost_hold = GHOST_HOLD;
        self.health -= amount;
        self.fill.snap(self.health as f32 / MAX_HEALTH as f32);
        self.stat_damage += amount;
        self.spawn_floater(amount, false);
        self.hit.trigger(1.0);
        if !self.context.settings.get().reduced_motion {
            self.shake.trigger(1.0);
        }
        if self.health == 0 {
            self.down_left = DOWN_SECONDS;
            self.stat_downs += 1;
            feedback.play(Cue::GameOver, 1.0, 0.0, 0.8);
            feedback.rumble(0.8, 0.25);
        } else {
            // Hits sound heavier as health runs out.
            feedback.play(Cue::Explode, 0.95 + 0.3 * self.fill.value, 0.0, 0.4);
            feedback.rumble(0.45, 0.09);
        }
    }

    fn heal(&mut self, feedback: &mut Feedback) {
        if self.is_down() {
            self.refuse_while_down(feedback);
            return;
        }
        if self.health >= MAX_HEALTH {
            feedback.play(Cue::Invalid, 1.0, pan_for_x(BAR_X), 0.5);
            feedback.rumble(0.25, 0.05);
            self.vitals_nudge.trigger(1.0);
            return;
        }
        let amount = HEAL_AMOUNT.min(MAX_HEALTH - self.health);
        self.health += amount;
        self.fill.target = self.health as f32 / MAX_HEALTH as f32;
        self.heal.trigger(1.0);
        self.spawn_floater(amount, true);
        // The cue rises with the bar it fills.
        feedback.play(
            Cue::Reveal,
            0.9 + 0.3 * self.fill.target,
            pan_for_x(BAR_X + 170.0),
            1.0,
        );
    }

    fn advance_objective(&mut self, feedback: &mut Feedback) {
        if self.is_down() {
            self.refuse_while_down(feedback);
            return;
        }
        let pan = pan_for_x(RIGHT - CARD_W * 0.5);
        if self.ticked >= LINES {
            // The finished card is only waiting to hand over: skip the wait.
            if self.next_delay > 0.0 {
                self.next_objective();
                feedback.play(Cue::Slide, 1.0, pan, 1.0);
            }
            return;
        }
        self.tick[self.ticked as usize] = 0.0;
        self.ticked += 1;
        if self.ticked < LINES {
            // Each line of a card ticks a step higher than the one before.
            feedback.play(Cue::Mark, 0.94 + 0.08 * self.ticked as f32, pan, 1.0);
            return;
        }
        self.stat_objectives += 1;
        self.next_delay = NEXT_OBJECTIVE_DELAY;
        self.card_flash.trigger(1.0);
        self.xp.target = (self.xp.target + 0.2).min(1.0);
        feedback.play(Cue::Complete, 1.0, pan * 0.5, 1.0);
        feedback.rumble(0.4, 0.12);
        let text = format!(
            "Objective complete: {}",
            OBJECTIVES[self.objective as usize].title
        );
        self.post_toast(ToastKind::Achievement, &text, None);
    }

    fn next_objective(&mut self) {
        self.previous_objective = self.objective;
        self.objective = (self.objective + 1) % OBJECTIVE_COUNT;
        self.ticked = 0;
        self.next_delay = 0.0;
        for tick in &mut self.tick {
            *tick = 0.0;
        }
        self.swap
            .start(if self.context.settings.get().reduced_motion {
                0.2
            } else {
                0.6
            });
    }

    /// `fresh` is false for a held D-pad direction: repeats never complain.
    fn trigger_ability(&mut self, index: i32, fresh: bool, feedback: &mut Feedback) {
        let pan = pan_for_x(tile_rect(index).cx());
        if self.is_down() || self.cooldown[index as usize] > 0.0 {
            if fresh {
                feedback.play(Cue::Invalid, 1.0, pan, 0.6);
                feedback.rumble(0.25, 0.05);
                self.ability_refusal[index as usize].trigger(1.0);
            }
            return;
        }
        self.cooldown[index as usize] = ABILITIES[index as usize].cooldown;
        self.ability_flash[index as usize].trigger(1.0);
        self.stat_abilities += 1;
        feedback.play(ABILITIES[index as usize].cue, 1.0, pan, 1.0);
        feedback.rumble(0.3, 0.06);
        if index == 0 {
            self.speed.value += 3.0;
        } // Dash: the world lurches forward and eases back
    }

    fn update_pause(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Back) || input.is_pressed(Action::Menu) {
            self.paused = false;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
            return;
        }
        let pan = pan_for_x(MARGIN + PANEL_W * 0.5);
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.item + (if input.nav == Direction::Down { 1 } else { -1 });
            if (0..MENU_ITEMS).contains(&next) {
                self.item = next;
                self.note = false;
                // Rows lower in the list sound a little lower.
                feedback.play(Cue::Focus, 1.08 - 0.04 * self.item as f32, pan, 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, pan, 0.6);
                feedback.rumble(0.25, 0.05);
                self.menu_nudge.trigger(1.0);
                self.nudge_vertical = true;
            }
        }
        if !input.is_pressed(Action::Confirm) {
            return;
        }
        if self.item == 0 {
            self.paused = false;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        } else if self.item == MENU_ITEMS - 1 {
            // Destructive: ask first, and put the focus on the safe answer.
            self.dialog = true;
            self.dialog_focus = 0;
            self.dialog_position.snap(0.0);
            feedback.play(Cue::ModalOpen, 0.92, 0.0, 1.0);
        } else {
            // Screens this demo does not have: refuse, and say why.
            self.note = true;
            feedback.play(Cue::Error, 1.0, pan, 0.6);
            feedback.rumble(0.25, 0.05);
            self.menu_nudge.trigger(1.0);
            self.nudge_vertical = false;
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.dialog_focus + (if input.nav == Direction::Right { 1 } else { -1 });
            if (0..=1).contains(&next) {
                self.dialog_focus = next;
                feedback.play(Cue::Focus, 1.0, pan_for_x(dialog_button(next).cx()), 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                feedback.rumble(0.25, 0.05);
                self.menu_nudge.trigger(1.0);
                self.nudge_vertical = false;
            }
        }
        if input.is_pressed(Action::Back) || input.is_pressed(Action::Menu) {
            self.dialog = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        } else if input.is_pressed(Action::Confirm) {
            self.dialog = false;
            if self.dialog_focus == 0 {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
                return;
            }
            // There is no title screen here: quitting starts a fresh session
            // behind a curtain, and the HUD assembles again.
            self.reset_session();
            self.paused = false;
            self.age = 0.0;
            self.curtain.trigger(1.0);
            feedback.play(Cue::Restart, 1.0, 0.0, 1.0);
            feedback.rumble(0.5, 0.12);
        }
    }

    fn spawn_floater(&mut self, amount: i32, heal: bool) {
        let mut at = 0;
        for (i, floater) in self.floaters.iter().enumerate() {
            if !floater.alive {
                at = i;
                break;
            }
            if floater.age > self.floaters[at].age {
                at = i;
            }
        }
        let slot = &mut self.floaters[at];
        slot.alive = true;
        slot.heal = heal;
        slot.amount = amount;
        slot.age = 0.0;
        // Each number takes the next place of a fixed scatter around the
        // centre, so a flurry of hits fans out instead of stacking into a blob.
        const SCATTER_X: [f32; 7] = [-150.0, 70.0, -40.0, 180.0, -110.0, 120.0, 10.0];
        const SCATTER_Y: [f32; 3] = [0.0, -46.0, 38.0];
        slot.x = 960.0 + SCATTER_X[(self.floater_serial % 7) as usize];
        slot.y = 580.0 + SCATTER_Y[(self.floater_serial % 3) as usize];
        self.floater_serial += 1;
    }

    fn post_toast(&mut self, kind: ToastKind, text: &str, mut feedback: Option<&mut Feedback>) {
        let mut at = 0;
        for (i, toast) in self.toasts.iter().enumerate() {
            if !toast.alive {
                at = i;
                break;
            }
            if toast.serial < self.toasts[at].serial {
                at = i;
            } // the stack is full: the oldest one makes room
        }
        self.toast_serial += 1;
        let slot = &mut self.toasts[at];
        slot.alive = true;
        slot.kind = kind;
        slot.text = text.to_string();
        slot.age = 0.0;
        slot.serial = self.toast_serial;
        slot.slot.snap(0.0);
        if feedback.is_some() {
            let pan = pan_for_x(MARGIN + 160.0);
            if kind == ToastKind::Pickup {
                feedback
                    .as_deref_mut()
                    .unwrap()
                    .play(Cue::Pickup, 1.0, pan, 0.55);
            } else {
                feedback.unwrap().play(Cue::Notify, 1.0, pan, 0.55);
            }
        }
    }

    /// Everything that belongs to the game rather than to the interface. dt
    /// is zero while paused.
    fn advance_game(&mut self, dt: f32, sprint: f32, turn: f32, feedback: &mut Feedback) {
        self.game_time += dt;
        // Down, then back up: the tour and a leaning player never dead-end.
        if self.is_down() {
            self.down_left -= dt;
            if self.down_left <= 0.0 {
                self.down_left = 0.0;
                self.health = MAX_HEALTH;
                self.fill.target = 1.0;
                self.heal.trigger(1.0);
                feedback.play(Cue::Spawn, 1.0, 0.0, 1.0);
                self.post_toast(ToastKind::Revive, "Revived at the last waystone", None);
            }
        }
        // The ghost waits, then follows the bar on a much softer spring.
        if self.ghost_hold > 0.0 {
            self.ghost_hold -= dt;
        } else {
            self.ghost.target = self.fill.target;
        }
        self.fill.update(dt, 9.0);
        self.ghost.update(dt, 5.0);
        // Stamina drains while R2 is held (by how far it is pulled), rests a
        // moment, then refills. An empty bar must recover before it sprints.
        let sprinting = sprint > 0.15 && !self.exhausted && !self.is_down();
        if sprinting {
            self.stamina -= 0.3 * sprint * dt;
            self.stamina_rest = 0.5;
            if self.stamina <= 0.0 {
                self.stamina = 0.0;
                self.exhausted = true;
                self.vitals_nudge.trigger(1.0);
                feedback.play(Cue::Invalid, 0.85, pan_for_x(BAR_X), 0.5);
            }
        } else {
            self.stamina_rest -= dt;
            if self.stamina_rest <= 0.0 {
                self.stamina = (self.stamina + 0.22 * dt).min(1.0);
            }
            if self.stamina > 0.3 {
                self.exhausted = false;
            }
        }
        self.speed.target = if sprinting { 1.0 + 1.8 * sprint } else { 1.0 };
        self.speed.update(dt, 4.0);
        self.world_time += dt
            * (if self.is_down() {
                0.15
            } else {
                self.speed.value + turn * 1.5
            });
        self.heading += dt
            * (if self.is_down() {
                0.0
            } else {
                3.0 * self.speed.value + 55.0 * turn
            });
        self.heading = (self.heading + 360.0) % 360.0;
        for i in 0..ABILITY_COUNT {
            if self.cooldown[i as usize] > 0.0 {
                self.cooldown[i as usize] -= dt;
                if self.cooldown[i as usize] <= 0.0 {
                    self.cooldown[i as usize] = 0.0;
                    self.ability_ready[i as usize].trigger(1.0);
                    feedback.play(Cue::Tick, 1.2, pan_for_x(tile_rect(i).cx()), 0.6);
                }
            }
            self.ability_flash[i as usize].update(dt, 5.0);
            self.ability_ready[i as usize].update(dt, 4.0);
            self.ability_refusal[i as usize].update(dt, 9.0);
        }
        self.palette.update(dt, 16.0);
        // The objective card: ticks draw themselves, a finished card waits a
        // beat (long enough to be read) and then hands over.
        for i in 0..self.ticked {
            self.tick[i as usize] = (self.tick[i as usize] + dt / 0.36).min(1.0);
        }
        if self.next_delay > 0.0 {
            self.next_delay -= dt;
            if self.next_delay <= 0.0 {
                self.next_objective();
            }
        }
        self.swap.update(dt);
        self.card_flash.update(dt, 3.5);
        self.xp.update(dt, 5.0);
        // Toasts: a scripted trickle of world events, newest at the bottom.
        self.ambient_timer -= dt;
        if self.ambient_timer <= 0.0 && dt > 0.0 {
            self.ambient_timer = AMBIENT_EVERY;
            let event = AMBIENT[self.ambient_next as usize];
            self.ambient_next = (self.ambient_next + 1) % AMBIENT_COUNT;
            self.post_toast(event.kind, event.text, Some(feedback));
        }
        for i in 0..self.toasts.len() {
            let toast = &mut self.toasts[i];
            if !toast.alive {
                continue;
            }
            toast.age += dt;
            if toast.age >= TOAST_LIFE {
                toast.alive = false;
                continue;
            }
            // newer toasts sit under this one
            let serial = toast.serial;
            let newer = self
                .toasts
                .iter()
                .filter(|other| other.alive && other.serial > serial);
            let below = newer.count();
            let toast = &mut self.toasts[i];
            toast.slot.target = below as f32;
            toast.slot.update(dt, 14.0);
        }
        for floater in &mut self.floaters {
            if !floater.alive {
                continue;
            }
            floater.age += dt;
            if floater.age >= FLOATER_LIFE {
                floater.alive = false;
            }
        }
        self.hit.update(dt, 5.0);
        self.heal.update(dt, 3.0);
        self.shake.update(dt, 7.0);
        self.vitals_nudge.update(dt, 9.0);
        self.down_nudge.update(dt, 9.0);
        self.danger.target = if self.health > 0 && self.health < LOW_HEALTH {
            1.0
        } else {
            0.0
        };
        self.danger.update(dt, 6.0);
        self.down.target = if self.is_down() { 1.0 } else { 0.0 };
        self.down.update(dt, 10.0);
    }

    /// Text over the world carries its own small shadow so it reads on sky,
    /// haze and ridge alike.
    fn world_text(
        &self,
        list: &DrawList,
        font: &FontRef,
        value: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
        tracking: f32,
    ) -> f32 {
        text(
            list,
            font,
            value,
            x,
            baseline + (size * 0.06).clamp(1.5, 4.0),
            size,
            NIGHT.with_alpha(0.6 * color.a),
            align,
            tracking,
        );
        text(list, font, value, x, baseline, size, color, align, tracking)
    }

    /// The objective card and the toast feed sit where the pause menu's two
    /// panels land. They step aside completely instead of showing through.
    fn uncovered(&self) -> f32 {
        1.0 - clamp01(self.pause.value * 1.8)
    }

    fn draw_hud(&self, list: &DrawList, opacity: f32) {
        let reduced = self.context.settings.get().reduced_motion;
        list.push_opacity(opacity);
        if self.down.value > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x1a0306, 0.45 * self.down.value),
            );
        }
        // The hit shake moves the HUD as one group, the way a camera kick
        // would: two detuned sines so the path is not a straight line.
        let kick = if reduced { 0.0 } else { self.shake.value };
        list.push_transform(
            1.0,
            0.0,
            0.0,
            (self.game_time * 61.0).sin() * 11.0 * kick,
            (self.game_time * 47.0).cos() * 8.0 * kick,
        );
        self.draw_vitals(list);
        self.draw_compass(list);
        self.draw_objective(list);
        self.draw_abilities(list);
        self.draw_toasts(list);
        list.pop_transform();
        self.draw_floaters(list);
        self.draw_down(list);
        list.pop_opacity();
    }

    fn draw_vitals(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 0, 0.07, 0.5);
        list.push_opacity(in_);
        list.push_transform(
            1.0,
            0.0,
            0.0,
            (if reduced { 0.0 } else { -48.0 * (1.0 - in_) })
                + shake(self.vitals_nudge.value, self.game_time, 8.0, 11.0),
            0.0,
        );
        list.shadow(
            Rect::new(MARGIN - 8.0, TOP - 6.0, 560.0, 100.0),
            40.0,
            56.0,
            NIGHT.with_alpha(0.42),
        );
        // Level emblem; the ring around it is experience toward the next one.
        let ex = MARGIN + 36.0;
        let ey = TOP + 42.0;
        list.circle(ex, ey, 36.0, NIGHT.with_alpha(0.72));
        list.arc(ex, ey, 36.0, 4.0, 0.0, TAU, INK.with_alpha(0.16), true);
        list.arc(ex, ey, 36.0, 4.0, 0.0, TAU * self.xp.value, ACCENT, true);
        text(
            list,
            &fonts.semibold,
            "LV",
            ex,
            ey - 8.0,
            13.0,
            INK.with_alpha(0.6),
            Align::Center,
            2.0,
        );
        text(
            list,
            &fonts.mono,
            "12",
            ex,
            ey + 17.0,
            24.0,
            INK,
            Align::Center,
            0.0,
        );
        self.world_text(
            list,
            &fonts.semibold,
            "WARDEN",
            BAR_X,
            HEALTH_Y - 12.0,
            15.0,
            INK.with_alpha(0.78),
            Align::Left,
            3.0,
        );
        // ---- health ----
        let bar = Rect::new(BAR_X, HEALTH_Y, HEALTH_W, HEALTH_H);
        let fill = clamp01(self.fill.value);
        let ghost = clamp01(self.ghost.value);
        let low = self.danger.value
            * (if reduced {
                0.5
            } else {
                breathe(self.game_time, 0.7)
            });
        let body = mix(mix(HEALTH, HEALTH_LIGHT, 0.7 * low), HEAL, self.heal.value);
        if low > 0.01 || self.heal.value > 0.01 {
            list.glow(
                Rect::new(bar.x, bar.y, (bar.w * fill).max(12.0), bar.h),
                6.0,
                18.0,
                body.with_alpha(0.5 * low.max(self.heal.value)),
            );
        }
        list.rounded_rect(bar.inset(-3.0), 9.0, NIGHT.with_alpha(0.7));
        // The ghost is drawn first and the live bar over it, so only the part
        // that was just lost shows.
        if ghost > fill + 0.002 {
            list.rounded_rect(
                Rect::new(bar.x, bar.y, bar.w * ghost, bar.h),
                6.0,
                GHOST.with_alpha(0.92),
            );
        }
        if bar.w * fill >= 2.0 {
            let radius = (bar.w * fill * 0.5).min(6.0);
            list.gradient_rect(
                Rect::new(bar.x, bar.y, bar.w * fill, bar.h),
                radius,
                mix(body, INK, 0.28),
                body,
            );
        }
        for i in 1_i32..4 {
            list.rounded_rect(
                Rect::new(bar.x + bar.w * 0.25 * i as f32 - 1.0, bar.y, 2.0, bar.h),
                0.0,
                NIGHT.with_alpha(0.45),
            );
        }
        list.bordered_rect(
            bar.inset(-3.0),
            9.0,
            CLEAR,
            1.5,
            INK.with_alpha(0.26 + 0.3 * low),
        );
        let words = format!("{:3}", self.health);
        let number_x = bar.x + bar.w + 16.0;
        let w = self.world_text(
            list,
            &fonts.mono,
            &words,
            number_x,
            bar.y + 20.0,
            26.0,
            mix(INK, HEALTH_LIGHT, self.danger.value),
            Align::Left,
            0.0,
        );
        self.world_text(
            list,
            &fonts.mono,
            "/100",
            number_x + w + 2.0,
            bar.y + 20.0,
            18.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        // ---- stamina ----
        let run = Rect::new(BAR_X, STAMINA_Y, STAMINA_W, STAMINA_H);
        let flicker = if reduced {
            1.0
        } else {
            0.5 + 0.5 * (self.game_time * 14.0).sin()
        };
        let blink = if self.exhausted { flicker } else { 0.0 };
        let wind = mix(STAMINA, HEALTH_LIGHT, blink);
        list.rounded_rect(run.inset(-3.0), 8.0, NIGHT.with_alpha(0.7));
        if run.w * self.stamina >= 2.0 {
            list.rounded_rect(
                Rect::new(run.x, run.y, run.w * self.stamina, run.h),
                (run.w * self.stamina * 0.5).min(5.0),
                wind,
            );
        }
        list.bordered_rect(
            run.inset(-3.0),
            8.0,
            CLEAR,
            1.5,
            INK.with_alpha(0.2 + 0.3 * blink),
        );
        let words = format!("{:3}", (self.stamina * 100.0 + 0.5) as i32);
        self.world_text(
            list,
            &fonts.mono,
            &words,
            run.x + run.w + 16.0,
            run.y + 12.0,
            20.0,
            INK.with_alpha(0.8),
            Align::Left,
            0.0,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_compass(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 1, 0.07, 0.5);
        let let_go = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            -36.0 * (1.0 - in_)
        };
        let band = Rect::new(960.0 - COMPASS_W * 0.5, TOP + let_go, COMPASS_W, COMPASS_H);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(band.x, band.y + 6.0, band.w, band.h),
            14.0,
            30.0,
            NIGHT.with_alpha(0.4),
        );
        list.gradient_rect_h(
            Rect::new(band.x, band.y, band.w * 0.5, band.h),
            0.0,
            CLEAR,
            NIGHT.with_alpha(0.5),
        );
        list.gradient_rect_h(
            Rect::new(band.x + band.w * 0.5, band.y, band.w * 0.5, band.h),
            0.0,
            NIGHT.with_alpha(0.5),
            CLEAR,
        );
        // The strip is a ring of 24 marks, 15 degrees apart; each is placed by
        // its signed distance from the heading and fades toward the ends, so
        // letters slide in and out instead of being cut by the clip.
        const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
        list.push_clip(band);
        let half = COMPASS_W * 0.5;
        for i in 0_i32..24 {
            let delta = wrap_degrees(i as f32 * 15.0 - self.heading);
            let x = 960.0 + delta * PIXELS_PER_DEGREE;
            let edge = clamp01((half - (x - 960.0).abs()) / 90.0);
            if edge <= 0.0 {
                continue;
            }
            if i % 6 == 0 {
                self.world_text(
                    list,
                    &fonts.semibold,
                    POINTS[(i / 3) as usize],
                    x,
                    band.y + 36.0,
                    28.0,
                    (if i == 0 { ACCENT } else { INK }).with_alpha(edge),
                    Align::Center,
                    0.0,
                );
            } else if i % 3 == 0 {
                self.world_text(
                    list,
                    &fonts.semibold,
                    POINTS[(i / 3) as usize],
                    x,
                    band.y + 33.0,
                    18.0,
                    INK.with_alpha(0.7 * edge),
                    Align::Center,
                    1.0,
                );
            } else {
                list.rounded_rect(
                    Rect::new(x - 1.0, band.y + 20.0, 2.0, 12.0),
                    1.0,
                    INK.with_alpha(0.5 * edge),
                );
            }
        }
        list.pop_clip();
        list.gradient_rect_h(
            Rect::new(band.x, band.y, half, 1.5),
            0.0,
            CLEAR,
            INK.with_alpha(0.4),
        );
        list.gradient_rect_h(
            Rect::new(960.0, band.y, half, 1.5),
            0.0,
            INK.with_alpha(0.4),
            CLEAR,
        );
        list.gradient_rect_h(
            Rect::new(band.x, band.y + band.h - 1.5, half, 1.5),
            0.0,
            CLEAR,
            INK.with_alpha(0.4),
        );
        list.gradient_rect_h(
            Rect::new(960.0, band.y + band.h - 1.5, half, 1.5),
            0.0,
            INK.with_alpha(0.4),
            CLEAR,
        );
        // Where the objective lies: a diamond riding the top edge. Off the
        // strip it waits at the nearer end, smaller, as "that way".
        let bearing = wrap_degrees(OBJECTIVES[self.objective as usize].bearing - self.heading);
        let reach = half - 22.0;
        let mx = (bearing * PIXELS_PER_DEGREE).max(-reach).min(reach);
        let off = (bearing * PIXELS_PER_DEGREE).abs() > reach;
        let size = if off { 9.0 } else { 13.0 };
        list.rotated_rect(
            Rect::new(960.0 + mx - size * 0.5, band.y - size * 0.5, size, size),
            2.0,
            TAU / 8.0,
            ACCENT.with_alpha(if off { 0.7 } else { 1.0 }),
        );
        // The fixed marker and the heading it points at.
        list.triangle(
            Rect::new((960 - 9) as f32, band.y + band.h + 5.0, 18.0, 13.0),
            INK,
            0.0,
            0.0,
        );
        let text = format!("{:03}°", self.heading as i32 % 360);
        self.world_text(
            list,
            &fonts.mono,
            &text,
            (960 + 4) as f32,
            band.y + band.h + 44.0,
            20.0,
            INK.with_alpha(0.88),
            Align::Center,
            0.0,
        );
        list.pop_opacity();
    }

    /// One objective's title and checklist, at an opacity and offset so two
    /// can cross-fade. `finished` draws every line ticked (the outgoing card).
    fn draw_objective_body(
        &self,
        list: &DrawList,
        card: Rect,
        index: i32,
        finished: bool,
        alpha: f32,
        slide: f32,
    ) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let objective = &OBJECTIVES[index as usize];
        let x = card.x + 24.0 + slide;
        list.push_opacity(alpha);
        text(
            list,
            &fonts.semibold,
            &fonts
                .semibold
                .font
                .fit(objective.title, 28.0, card.w - 48.0, 0.0),
            x,
            card.y + 82.0,
            28.0,
            INK,
            Align::Left,
            0.0,
        );
        let done = if finished { LINES } else { self.ticked };
        for i in 0..LINES {
            let p = if finished {
                1.0
            } else if i < done {
                self.tick[i as usize]
            } else {
                0.0
            };
            let cy = card.y + 118.0 + i as f32 * 36.0;
            let box_ = Rect::new(x, cy - 12.0, 24.0, 24.0);
            list.bordered_rect(
                box_,
                7.0,
                ACCENT.with_alpha(p),
                2.0,
                mix(INK.with_alpha(0.55), ACCENT, p),
            );
            // The tick is two strokes that grow one after the other: the
            // short down-stroke first, then the long one up.
            let first = clamp01(p / 0.35);
            let second = cubic_out((p - 0.35) / 0.65);
            let ax = box_.x + 6.0;
            let ay = box_.y + 12.5;
            let bx = box_.x + 10.5;
            let by = box_.y + 17.0;
            let cx = box_.x + 18.5;
            let cy2 = box_.y + 7.5;
            if first > 0.0 {
                list.line(ax, ay, lerp(ax, bx, first), lerp(ay, by, first), 3.2, NIGHT);
            }
            if second > 0.0 {
                list.line(
                    bx,
                    by,
                    lerp(bx, cx, second),
                    lerp(by, cy2, second),
                    3.2,
                    NIGHT,
                );
            }
            // The next thing to do is the brightest line on the card.
            let rest = if i == done { 1.0 } else { 0.72 };
            let label =
                fonts
                    .regular
                    .font
                    .fit(objective.lines[i as usize], 24.0, card.w - 88.0, 0.0);
            let w = text(
                list,
                &fonts.regular,
                &label,
                x + 38.0,
                cy + 8.0,
                24.0,
                INK.with_alpha(lerp(rest, 0.5, p)),
                Align::Left,
                0.0,
            );
            if p > 0.0 {
                list.rounded_rect(
                    Rect::new(x + 36.0, cy - 0.5, (w + 4.0) * cubic_out(p), 2.0),
                    1.0,
                    INK.with_alpha(0.7),
                );
            }
        }
        list.pop_opacity();
    }

    fn draw_objective(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 2, 0.07, 0.5);
        let flash = self.card_flash.value;
        let card = Rect::new(
            RIGHT - CARD_W + (if reduced { 0.0 } else { 48.0 * (1.0 - in_) }),
            TOP,
            CARD_W,
            CARD_H,
        );
        list.push_opacity(in_ * self.uncovered());
        list.push_transform(
            1.0 + (if reduced { 0.0 } else { 0.03 * flash }),
            card.cx(),
            card.cy(),
            0.0,
            0.0,
        );
        list.shadow(
            Rect::new(card.x, card.y + 12.0, card.w, card.h),
            22.0,
            34.0,
            NIGHT.with_alpha(0.5),
        );
        if flash > 0.01 {
            list.glow(card, 22.0, 30.0, ACCENT.with_alpha(0.55 * flash));
        }
        list.rounded_rect(card, 22.0, NIGHT.with_alpha(0.66));
        list.rounded_rect(card, 22.0, ACCENT.with_alpha(0.3 * flash));
        list.bordered_rect(
            card,
            22.0,
            CLEAR,
            1.5,
            mix(INK.with_alpha(0.18), ACCENT, (flash * 1.5).min(1.0)),
        );
        // Header: the label turns to "COMPLETE" as the last tick lands.
        let complete = if self.ticked >= LINES {
            self.tick[(LINES - 1) as usize]
        } else {
            0.0
        };
        text(
            list,
            &fonts.semibold,
            "OBJECTIVE",
            card.x + 24.0,
            card.y + 40.0,
            15.0,
            ACCENT.with_alpha(1.0 - complete),
            Align::Left,
            3.0,
        );
        text(
            list,
            &fonts.semibold,
            "COMPLETE",
            card.x + 24.0,
            card.y + 40.0,
            15.0,
            HEAL.with_alpha(complete),
            Align::Left,
            3.0,
        );
        let words = format!("{}/{}", self.ticked, LINES);
        text(
            list,
            &fonts.mono,
            &words,
            card.x + card.w - 24.0,
            card.y + 41.0,
            20.0,
            INK.with_alpha(0.7),
            Align::Right,
            0.0,
        );
        list.push_clip(card);
        if self.swap.running {
            // The finished objective leaves quickly; the next arrives a beat later.
            let t = self.swap.progress();
            self.draw_objective_body(
                list,
                card,
                self.previous_objective,
                true,
                1.0 - smoothstep(t * 2.4),
                if reduced {
                    0.0
                } else {
                    -40.0 * cubic_in(t * 2.4)
                },
            );
            let arrive = clamp01((t - 0.3) / 0.7);
            self.draw_objective_body(
                list,
                card,
                self.objective,
                false,
                smoothstep(arrive),
                if reduced {
                    0.0
                } else {
                    56.0 * (1.0 - quint_out(arrive))
                },
            );
        } else {
            self.draw_objective_body(list, card, self.objective, false, 1.0, 0.0);
        }
        list.pop_clip();
        list.pop_transform();
        list.pop_opacity();
    }

    /// The four ability icons, built from kit shapes around (cx, cy).
    fn draw_ability_icon(list: &DrawList, index: i32, cx: f32, cy: f32, ink: Color) {
        match index {
            0 => {
                for i in 0_i32..2 {
                    let x = cx - 15.0 + i as f32 * 18.0;
                    list.line(x, cy - 15.0, x + 13.0, cy, 5.5, ink);
                    list.line(x + 13.0, cy, x, cy + 15.0, 5.5, ink);
                }
            }
            1 => {
                list.star(cx, cy + 1.0, 25.0, ink, 0.0);
            }
            2 => {
                list.ring(cx, cy, 22.0, 5.0, ink);
                list.circle(cx, cy, 8.0, ink);
            }
            _ => {
                list.triangle(Rect::new(cx - 9.0, cy - 24.0, 18.0, 20.0), ink, 0.0, 0.0);
                list.triangle(Rect::new(cx - 25.0, cy - 2.0, 18.0, 20.0), ink, 0.0, 0.0);
                list.triangle(Rect::new(cx + 7.0, cy - 2.0, 18.0, 20.0), ink, 0.0, 0.0);
            }
        }
    }

    fn draw_abilities(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let style = GlyphStyle::dark();
        // The row under the tiles reads as a sentence: "L2 + (button)". The
        // face buttons are live while L2 is held, and the tag lights up then.
        let tag = stagger(self.age, 3, 0.07, 0.5);
        let first = tile_rect(0);
        list.push_opacity(tag * (0.7 + 0.3 * self.palette.value));
        if self.palette.value > 0.01 {
            list.glow(
                Rect::new(first.x - 58.0, BADGE_Y - 15.0, 42.0, 30.0),
                10.0,
                14.0,
                ACCENT.with_alpha(0.7 * self.palette.value),
            );
        }
        draw_button(
            list,
            fonts,
            &style,
            Button::L2,
            first.x - 58.0,
            BADGE_Y,
            32.0,
        );
        self.world_text(
            list,
            &fonts.semibold,
            "+",
            first.x + 6.0,
            BADGE_Y + 8.0,
            24.0,
            INK,
            Align::Center,
            0.0,
        );
        list.pop_opacity();
        for i in 0..ABILITY_COUNT {
            let in_ = stagger(self.age, 3 + i, 0.07, 0.5);
            let flash = self.ability_flash[i as usize].value;
            let ready = self.ability_ready[i as usize].value;
            let cooling = self.cooldown[i as usize] > 0.0;
            let mut tile = tile_rect(i);
            tile.x += shake(
                self.ability_refusal[i as usize].value,
                self.game_time,
                9.0,
                12.0,
            );
            tile.y += (if reduced { 0.0 } else { 36.0 * (1.0 - in_) }) - 8.0 * self.palette.value;
            let cx = tile.cx();
            let cy = tile.cy();
            list.push_opacity(in_);
            // A triggered tile punches out and settles; a refreshed one swells.
            list.push_transform(
                1.0 + (if reduced {
                    0.0
                } else {
                    0.1 * flash + 0.05 * ready
                }),
                cx,
                cy,
                0.0,
                0.0,
            );
            list.shadow(
                Rect::new(tile.x, tile.y + 10.0, tile.w, tile.h),
                TILE_RADIUS,
                26.0,
                NIGHT.with_alpha(0.55),
            );
            if flash > 0.01 || ready > 0.01 {
                list.glow(
                    tile,
                    TILE_RADIUS,
                    22.0,
                    ACCENT.with_alpha(0.7 * flash.max(ready)),
                );
            }
            list.gradient_rect(
                tile,
                TILE_RADIUS,
                Color::rgb(0x2a3950, 0.92),
                Color::rgb(0x121b2a, 0.92),
            );
            // Dimmed while it cannot be used: cooling down, or the player is down.
            Self::draw_ability_icon(
                list,
                i,
                cx,
                cy,
                INK.with_alpha(if cooling {
                    0.13
                } else {
                    0.96 - 0.6 * self.down.value
                }),
            );
            if cooling {
                // The sweep: a pie (an arc as thick as its radius) covering
                // the part of the cooldown still to run, wiping away
                // clockwise, edged by a thin bright arc.
                let left = self.cooldown[i as usize] / ABILITIES[i as usize].cooldown;
                let start = TAU * (1.0 - left);
                list.arc(
                    cx,
                    cy,
                    40.0,
                    40.0,
                    start,
                    TAU * left,
                    NIGHT.with_alpha(0.74),
                    false,
                );
                list.arc(cx, cy, 42.0, 4.0, start, TAU * left, ACCENT, true);
                let words = if self.cooldown[i as usize] >= 1.0 {
                    format!("{}", self.cooldown[i as usize].ceil() as i32)
                } else {
                    format!("{:.1}", self.cooldown[i as usize])
                };
                text(
                    list,
                    &fonts.mono,
                    &words,
                    cx,
                    cy + 11.0,
                    30.0,
                    INK,
                    Align::Center,
                    0.0,
                );
            }
            list.rounded_rect(tile, TILE_RADIUS, INK.with_alpha(0.55 * flash));
            list.bordered_rect(
                tile,
                TILE_RADIUS,
                CLEAR,
                2.0,
                mix(
                    INK.with_alpha(if cooling { 0.16 } else { 0.34 }),
                    ACCENT,
                    self.palette.value.max(flash.max(ready)),
                ),
            );
            list.pop_transform();
            draw_button(
                list,
                fonts,
                &style,
                self.ability_glyph(i),
                cx - 16.0,
                BADGE_Y,
                32.0,
            );
            list.pop_opacity();
        }
    }

    fn draw_toasts(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        for toast in &self.toasts {
            if !toast.alive {
                continue;
            }
            let appear = cubic_out(toast.age / 0.35);
            let leave = clamp01((toast.age - (TOAST_LIFE - 0.45)) / 0.45);
            let gold = toast.kind == ToastKind::Achievement;
            let label = fonts.regular.font.fit(&toast.text, 24.0, 520.0, 0.0);
            let width = 64.0 + fonts.regular.measure(&label, 24.0, 0.0) + 24.0;
            let slide = if reduced {
                0.0
            } else {
                -72.0 * (1.0 - appear) - 40.0 * cubic_in(leave)
            };
            let top = TOAST_BOTTOM - TOAST_H - toast.slot.value * TOAST_PITCH;
            let pill = Rect::new(MARGIN + slide, top, width, TOAST_H);
            // Older toasts step back as they climb the stack.
            list.push_opacity(
                appear
                    * (1.0 - leave)
                    * self.uncovered()
                    * (1.0 - 0.14 * toast.slot.value.min(3.0)),
            );
            list.shadow(
                Rect::new(pill.x, pill.y + 8.0, pill.w, pill.h),
                18.0,
                24.0,
                NIGHT.with_alpha(0.5),
            );
            list.rounded_rect(pill, 18.0, NIGHT.with_alpha(0.74));
            list.bordered_rect(
                pill,
                18.0,
                CLEAR,
                1.5,
                if gold {
                    ACCENT.with_alpha(0.85)
                } else {
                    INK.with_alpha(0.16)
                },
            );
            let ix = pill.x + 32.0;
            let iy = pill.cy();
            match toast.kind {
                ToastKind::Pickup => {
                    list.circle(ix, iy, 15.0, STAMINA.with_alpha(0.22));
                    list.line(ix - 7.0, iy, ix + 7.0, iy, 3.5, STAMINA);
                    list.line(ix, iy - 7.0, ix, iy + 7.0, 3.5, STAMINA);
                }
                ToastKind::Area => {
                    list.circle(ix, iy, 15.0, HEAL.with_alpha(0.2));
                    list.rotated_rect(
                        Rect::new(ix - 7.0, iy - 7.0, 14.0, 14.0),
                        2.0,
                        TAU / 8.0,
                        HEAL,
                    );
                }
                ToastKind::Revive => {
                    list.circle(ix, iy, 15.0, HEALTH_LIGHT.with_alpha(0.24));
                    list.triangle(
                        Rect::new(ix - 8.0, iy - 9.0, 16.0, 15.0),
                        HEALTH_LIGHT,
                        0.0,
                        0.0,
                    );
                }
                ToastKind::Achievement => {
                    list.star(ix, iy, 9.0 + 9.0 * back_out(toast.age / 0.45), ACCENT, 0.0);
                }
            }
            text(
                list,
                &fonts.regular,
                &label,
                pill.x + 64.0,
                pill.cy() + 8.0,
                24.0,
                if gold { mix(INK, ACCENT, 0.25) } else { INK },
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn draw_floaters(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        for &floater in &self.floaters {
            if !floater.alive {
                continue;
            }
            let t = floater.age / FLOATER_LIFE;
            // Pop past full size and settle (back_out), drift up on an
            // easing that slows, fade over the last third.
            let scale = if reduced {
                1.0
            } else {
                0.5 + 0.5 * back_out(floater.age / 0.2)
            };
            let y = floater.y - (if reduced { 0.0 } else { 110.0 * cubic_out(t) });
            let alpha = 1.0 - smoothstep((t - 0.62) / 0.38);
            let words = format!(
                "{}{}",
                (if floater.heal { b'+' } else { b'-' }) as char,
                floater.amount
            );
            list.push_transform(scale, floater.x, y, 0.0, 0.0);
            text(
                list,
                &fonts.semibold,
                &words,
                floater.x,
                y + 4.0,
                60.0,
                NIGHT.with_alpha(0.6 * alpha),
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.semibold,
                &words,
                floater.x,
                y,
                60.0,
                (if floater.heal {
                    HEAL
                } else {
                    mix(HEALTH_LIGHT, INK, 0.35)
                })
                .with_alpha(alpha),
                Align::Center,
                0.0,
            );
            list.pop_transform();
        }
    }

    fn draw_down(&self, list: &DrawList) {
        let d = self.down.value;
        if d <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        list.push_opacity(d);
        list.push_transform(
            if reduced { 1.0 } else { 1.0 + 0.35 * (1.0 - d) },
            960.0,
            470.0,
            shake(self.down_nudge.value, self.clock, 12.0, 11.0),
            0.0,
        );
        self.world_text(
            list,
            &fonts.display,
            "DOWN",
            (960 + 14) as f32,
            508.0,
            132.0,
            mix(INK, HEALTH_LIGHT, 0.35),
            Align::Center,
            28.0,
        );
        list.pop_transform();
        self.world_text(
            list,
            &fonts.semibold,
            "REVIVING",
            (960 + 2) as f32,
            566.0,
            18.0,
            INK.with_alpha(0.8),
            Align::Center,
            4.0,
        );
        let bar = Rect::new((960 - 140) as f32, 588.0, 280.0, 6.0);
        list.rounded_rect(bar, 3.0, NIGHT.with_alpha(0.6));
        let done = 1.0 - clamp01(self.down_left / DOWN_SECONDS);
        list.rounded_rect(
            Rect::new(bar.x, bar.y, (bar.w * done).max(6.0), bar.h),
            3.0,
            INK,
        );
        list.pop_opacity();
    }

    /// Frosted panel: the blurred frame, a tint, then a hairline of light.
    fn glass_panel(list: &DrawList, glass: u32, r: Rect, radius: f32, tint: f32) {
        list.shadow(
            Rect::new(r.x, r.y + 22.0, r.w, r.h),
            radius,
            60.0,
            NIGHT.with_alpha(0.55),
        );
        list.glass(glass, r, radius, INK);
        list.gradient_rect(
            r,
            radius,
            GLASS_TINT.with_alpha(tint - 0.1),
            NIGHT.with_alpha(tint + 0.06),
        );
        list.bordered_rect(r, radius, CLEAR, 1.5, INK.with_alpha(0.22));
    }

    fn draw_pause(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.pause.value;
        // The panel rides the pause spring in from beyond the left edge.
        let slide = if reduced {
            0.0
        } else {
            -(MARGIN + PANEL_W + 40.0) * (1.0 - t)
        };
        let panel = Rect::new(MARGIN + slide, PANEL_Y, PANEL_W, PANEL_H);
        list.push_opacity(clamp01(t * 1.5) * (1.0 - 0.5 * self.dialog_value.value));
        Self::glass_panel(list, glass, panel, PANEL_RADIUS, 0.62);
        let x = panel.x + 40.0;
        text(
            list,
            &fonts.semibold,
            "PAUSED",
            x,
            panel.y + 72.0,
            18.0,
            ACCENT,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            "Hollow Reach",
            x - 2.0,
            panel.y + 132.0,
            48.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(
                OBJECTIVES[self.objective as usize].title,
                24.0,
                panel.w - 80.0,
                0.0,
            ),
            x,
            panel.y + 172.0,
            24.0,
            INK.with_alpha(0.68),
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(x, panel.y + 198.0, panel.w - 80.0, 1.5),
            0.0,
            INK.with_alpha(0.14),
        );
        // One highlight, sprung between the rows; it nudges when refused.
        let mut bar = self.highlight.value();
        bar.x += slide
            + (if self.nudge_vertical {
                0.0
            } else {
                shake(self.menu_nudge.value, self.clock, 10.0, 9.0)
            });
        bar.y += if self.nudge_vertical {
            shake(self.menu_nudge.value, self.clock, 8.0, 9.0)
        } else {
            0.0
        };
        let lit = stagger(self.pause_age, 1, 0.05, 0.3);
        list.glow(
            bar,
            ROW_H * 0.5,
            22.0,
            ACCENT.with_alpha((0.3 + 0.14 * breathe(self.clock, 2.4)) * lit),
        );
        list.rounded_rect(bar, ROW_H * 0.5, ACCENT.with_alpha(lit));
        for i in 0..MENU_ITEMS {
            // Rows arrive one after another, behind the panel that carries them.
            let in_ = stagger(self.pause_age, i + 1, 0.05, 0.34);
            let row = row_rect(i);
            let rx = row.x + slide + (if reduced { 0.0 } else { -28.0 * (1.0 - in_) });
            // Ink follows the highlight's position, not the focus index, so
            // a row darkens as the bar reaches it.
            let under = clamp01(1.0 - (self.highlight.y.value - row.y).abs() / (ROW_PITCH * 0.6));
            let ink = mix(INK.with_alpha(0.86), NIGHT, under);
            list.push_opacity(in_);
            text(
                list,
                &fonts.semibold,
                MENU[i as usize].label,
                rx + 28.0,
                row.y + 44.0,
                28.0,
                ink,
                Align::Left,
                0.0,
            );
            if !MENU[i as usize].meta.is_empty() {
                text(
                    list,
                    &fonts.mono,
                    MENU[i as usize].meta,
                    rx + row.w - 28.0,
                    row.y + 42.0,
                    20.0,
                    mix(INK.with_alpha(0.55), NIGHT.with_alpha(0.8), under),
                    Align::Right,
                    0.0,
                );
            }
            list.pop_opacity();
        }
        // What the focused row is for; it cross-fades as the focus moves.
        let about_y = MENU_Y + MENU_ITEMS as f32 * ROW_PITCH + 12.0;
        list.rounded_rect(
            Rect::new(x, about_y, panel.w - 80.0, 1.5),
            0.0,
            INK.with_alpha(0.14),
        );
        let fade = if self.about_fade.running {
            self.about_fade.progress()
        } else {
            1.0
        };
        let about = |id: i32, alpha: f32| {
            if alpha <= 0.01 {
                return;
            }
            paragraph(
                list,
                &fonts.regular,
                if id % 2 == 1 {
                    NOT_IN_DEMO
                } else {
                    MENU[(id / 2) as usize].about
                },
                x,
                about_y + 48.0,
                24.0,
                panel.w - 80.0,
                34.0,
                (if id % 2 == 1 { ACCENT } else { INK }).with_alpha(0.8 * alpha),
                2,
                Align::Left,
            );
        };
        about(self.about_previous, 1.0 - smoothstep(fade * 2.0));
        about(self.about, smoothstep((fade - 0.3) / 0.7));
        list.pop_opacity();
    }

    fn draw_session(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.pause.value;
        let in_ = stagger(self.pause_age, 2, 0.06, 0.45);
        let card = Rect::new(
            RIGHT - SESSION_W + (if reduced { 0.0 } else { 60.0 * (1.0 - in_) }),
            PANEL_Y,
            SESSION_W,
            SESSION_H,
        );
        list.push_opacity(in_.min(clamp01(t * 1.5)) * (1.0 - 0.5 * self.dialog_value.value));
        Self::glass_panel(list, glass, card, 30.0, 0.6);
        let x = card.x + 36.0;
        text(
            list,
            &fonts.semibold,
            "SESSION",
            x,
            card.y + 60.0,
            18.0,
            ACCENT,
            Align::Left,
            4.0,
        );
        // Play time in the monospaced face: the digits tick without the
        // line changing width.
        let seconds = self.session_time as i32;
        let words = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        text(
            list,
            &fonts.mono,
            &words,
            x - 2.0,
            card.y + 130.0,
            56.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Play time",
            x,
            card.y + 166.0,
            22.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(x, card.y + 194.0, card.w - 72.0, 1.5),
            0.0,
            INK.with_alpha(0.14),
        );
        let labels = [
            "Objectives done",
            "Damage taken",
            "Abilities used",
            "Times down",
        ];
        let values = [
            self.stat_objectives,
            self.stat_damage,
            self.stat_abilities,
            self.stat_downs,
        ];
        for i in 0_i32..4 {
            let appear = stagger(self.pause_age, 4 + i, 0.06, 0.4);
            let y = card.y
                + 242.0
                + i as f32 * 42.0
                + (if reduced { 0.0 } else { 14.0 * (1.0 - appear) });
            list.push_opacity(appear);
            text(
                list,
                &fonts.regular,
                labels[i as usize],
                x,
                y,
                24.0,
                INK.with_alpha(0.74),
                Align::Left,
                0.0,
            );
            let words = format!("{}", values[i as usize]);
            text(
                list,
                &fonts.mono,
                &words,
                card.x + card.w - 36.0,
                y,
                26.0,
                INK,
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    fn draw_dialog(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.dialog_value.value;
        list.push_opacity(clamp01(t * 1.4));
        list.rounded_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            NIGHT.with_alpha(0.3),
        );
        list.push_transform(
            if reduced { 1.0 } else { 0.93 + 0.07 * t },
            DIALOG.cx(),
            DIALOG.cy(),
            0.0,
            0.0,
        );
        Self::glass_panel(list, glass, DIALOG, 36.0, 0.72);
        text(
            list,
            &fonts.display,
            "Quit to title?",
            DIALOG.x + 40.0,
            DIALOG.y + 86.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            "Progress since the last waystone will be lost and a new session begins.",
            DIALOG.x + 40.0,
            DIALOG.y + 138.0,
            24.0,
            DIALOG.w - 80.0,
            34.0,
            INK.with_alpha(0.8),
            2,
            Align::Left,
        );
        // Two answers and one highlight that slides between them. It opens
        // on Cancel: the safe answer is the one a stray press confirms.
        let from = dialog_button(0);
        let to = dialog_button(1);
        let mut bar = from;
        bar.x = lerp(from.x, to.x, self.dialog_position.value)
            + shake(self.menu_nudge.value, self.clock, 10.0, 9.0);
        let lit = mix(ACCENT, HEALTH_LIGHT, self.dialog_position.value);
        list.glow(
            bar,
            34.0,
            20.0,
            lit.with_alpha(0.3 + 0.14 * breathe(self.clock, 2.4)),
        );
        list.rounded_rect(bar, 34.0, lit);
        let labels = ["Cancel", "Quit to title"];
        for i in 0_i32..2 {
            let button = dialog_button(i);
            let under = clamp01(1.0 - (self.dialog_position.value - i as f32).abs());
            list.bordered_rect(
                button,
                34.0,
                INK.with_alpha(0.06 * (1.0 - under)),
                1.5,
                INK.with_alpha(0.24 * (1.0 - under)),
            );
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                button.cx(),
                button.cy() + 10.0,
                28.0,
                mix(INK.with_alpha(0.9), NIGHT, under),
                Align::Center,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_hints(&self, frame: &mut Frame) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let pause = self.pause.value;
        // The play hints stay in the scene: they blur away with the world.
        frame
            .scene
            .push_opacity(stagger(self.age, 8, 0.07, 0.5) * (1.0 - pause));
        let play = [
            Hint {
                button: Button::Dpad,
                label: "Abilities",
                ..Hint::default()
            },
            Hint {
                button: self.confirm_glyph(),
                label: "Take a hit",
                ..Hint::default()
            },
            Hint {
                button: Button::Square,
                label: "Heal",
                ..Hint::default()
            },
            Hint {
                button: Button::Triangle,
                label: "Objective",
                ..Hint::default()
            },
            Hint {
                button: Button::R2,
                label: "Sprint",
                ..Hint::default()
            },
            Hint {
                button: Button::LeftStick,
                label: "Turn",
                ..Hint::default()
            },
            Hint {
                button: Button::Options,
                label: "Pause",
                ..Hint::default()
            },
        ];
        draw_hints(
            &frame.scene,
            fonts,
            &style,
            &play,
            7,
            RIGHT,
            true,
            HintLayout::default(),
        );
        frame.scene.pop_opacity();
        if pause <= 0.01 {
            return;
        }
        let choice = self.dialog_value.value;
        frame.overlay.push_opacity(pause * (1.0 - choice));
        let menu = [
            Hint {
                button: Button::Dpad,
                label: "Move",
                ..Hint::default()
            },
            Hint {
                button: self.confirm_glyph(),
                label: "Choose",
                ..Hint::default()
            },
            Hint {
                button: self.back_glyph(),
                label: "Resume",
                ..Hint::default()
            },
        ];
        draw_hints(
            &frame.overlay,
            fonts,
            &style,
            &menu,
            3,
            RIGHT,
            true,
            HintLayout::default(),
        );
        frame.overlay.pop_opacity();
        frame.overlay.push_opacity(pause * choice);
        let ask = [
            Hint {
                button: Button::Dpad,
                label: "Move",
                ..Hint::default()
            },
            Hint {
                button: self.confirm_glyph(),
                label: "Choose",
                ..Hint::default()
            },
            Hint {
                button: self.back_glyph(),
                label: "Cancel",
                ..Hint::default()
            },
        ];
        draw_hints(
            &frame.overlay,
            fonts,
            &style,
            &ask,
            3,
            RIGHT,
            true,
            HintLayout::default(),
        );
        frame.overlay.pop_opacity();
    }
}

impl Concept for Hud {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "hud",
            name: "Field HUD",
            tagline: "An in-game HUD over a moving world, and the pause menu behind Options",
            source: "src/concepts/hud.rs",
            sounds: SoundSet::Paper,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.paused = false;
        self.dialog = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.session_time += dt;
        let reduced = self.context.settings.get().reduced_motion;
        let mut sprint: f32 = 0.0; // how far R2 is pulled
        let mut turn: f32 = 0.0;
        if self.dialog {
            self.update_dialog(input, feedback);
        } else if self.paused {
            self.update_pause(input, feedback);
        } else {
            self.update_play(input, feedback);
            sprint = input.trigger_r.max(if input.is_held(Action::JumpNext) {
                1.0
            } else {
                0.0
            });
            turn = input.stick_x;
        }
        // Gameplay has its own clock. While the menu is up it receives no
        // time at all, so nothing in the world can move behind the glass.
        self.advance_game(if self.paused { 0.0 } else { dt }, sprint, turn, feedback);
        // ---- interface animation: always on real time ----
        self.pause.target = if self.paused { 1.0 } else { 0.0 };
        self.pause.update(dt, if reduced { 40.0 } else { 13.0 });
        if self.paused {
            self.pause_age += dt;
        }
        self.highlight.target(row_rect(self.item));
        self.highlight.update(dt, 20.0);
        self.menu_nudge.update(dt, 9.0);
        self.dialog_value.target = if self.dialog { 1.0 } else { 0.0 };
        self.dialog_value
            .update(dt, if reduced { 40.0 } else { 16.0 });
        self.dialog_position.target = self.dialog_focus as f32;
        self.dialog_position.update(dt, 22.0);
        let about = self.item * 2 + (if self.note { 1 } else { 0 });
        if about != self.about {
            self.about_previous = self.about;
            self.about = about;
            self.about_fade.start(0.28);
        }
        self.about_fade.update(dt);
        self.curtain.update(dt, 2.6);
    }

    fn draw(&self, frame: &mut Frame) {
        // The stand-in game world. It scrolls on the gameplay clock, so it
        // stops under the pause menu and runs faster during a sprint.
        frame.backdrop.mode = BackdropMode::Vista;
        frame.backdrop.colors[0] = Color::rgb(0x1f4a7a, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0xf2b680, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x4b5f8c, 1.0);
        frame.backdrop.colors[3] = Color::rgb(0x101927, 1.0);
        frame.backdrop.params[0] = 1.0;
        frame.backdrop.time = self.world_time;
        // Two edge scrims belong to the world layer: they give the HUD's
        // light text a floor to stand on whatever the sky is doing.
        let scene = &frame.scene;
        scene.gradient_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, 300.0),
            0.0,
            NIGHT.with_alpha(0.5),
            CLEAR,
        );
        scene.gradient_rect(
            Rect::new(0.0, 760.0, VIRTUAL_WIDTH, 320.0),
            0.0,
            CLEAR,
            NIGHT.with_alpha(0.62),
        );
        let pause = self.pause.value;
        let veiled = pause > 0.01;
        if veiled {
            // The whole world goes out of focus: the blurred copy of the
            // frame is painted over it, then dimmed. The HUD moves into the
            // overlay for as long as the veil is up, so it stays sharp (and
            // out of the blur) while it fades back to 30 %.
            frame.glass = true;
            let screen = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
            frame
                .overlay
                .glass(frame.glass_texture, screen, 0.0, INK.with_alpha(pause));
            frame
                .overlay
                .rounded_rect(screen, 0.0, NIGHT.with_alpha(0.38 * pause));
        }
        self.draw_hud(
            if veiled { &frame.overlay } else { &frame.scene },
            lerp(1.0, 0.3, pause),
        );
        if veiled {
            self.draw_pause(&frame.overlay, frame.glass_texture);
            self.draw_session(&frame.overlay, frame.glass_texture);
            if self.dialog_value.value > 0.01 {
                self.draw_dialog(&frame.overlay, frame.glass_texture);
            }
        }
        self.draw_hints(frame);
        // "Quit to title" drops a curtain that lifts on the fresh session.
        if self.curtain.value > 0.0 {
            frame.overlay.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                NIGHT.with_alpha((self.curtain.value * 1.4).min(1.0)),
            );
        }
        // Danger is a property of the whole picture, not of one widget: a
        // red vignette that breathes while health is low, kicks on every hit
        // and closes in while the player is down.
        let beat = if self.context.settings.get().reduced_motion {
            0.5
        } else {
            breathe(self.game_time, 1.1)
        };
        let strength = (self.danger.value * (0.3 + 0.22 * beat)
            + self.hit.value * 0.3
            + self.down.value * 0.42)
            * (1.0 - 0.6 * pause);
        if strength > 0.01 {
            frame.post.mode = BackdropMode::Vignette;
            frame.post.colors[0] = DANGER;
            frame.post.params[0] = strength.min(0.95);
        }
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_hud(context: &Context) -> Box<dyn Concept> {
    Box::new(Hud::new(context))
}
