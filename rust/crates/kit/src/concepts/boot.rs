// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Launch Sequence": everything before the main menu.
//!
//! The first minute of a game: studio splash, title screen, profile select,
//! loading screen and the hand-over to the game. Homebrew usually skips this
//! part; it is also where the first impression is made. What makes it feel
//! finished:
//!
//!   - the studio logo assembles itself: strokes fly in on staggered springs,
//!     a ring draws itself, the wordmark arrives letter by letter while its
//!     tracking settles, and the chime lands when the pieces lock;
//!   - the title logo is built in layers (bloom, halo, a banded gradient fill)
//!     and a clipped band of light crosses the letters every few seconds;
//!   - the loader is honest: progress is uneven, every stage has a name, a
//!     spinner covers the stalls, and the screen only asks for a button when
//!     the bar is really full;
//!   - each change of screen is its own designed move (through black, a slide
//!     with the sky panning, a push into the artwork, an iris), and all of
//!     them fall back to plain fades under "Reduce motion";
//!   - no screen is a dead end: the splash can be skipped, every later screen
//!     can be left, and a move reversed in flight turns round where it is.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, back_out, clamp01, cubic_in, cubic_in_out, cubic_out, expo_out, lerp,
    quint_out, smoothstep, stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::f32::consts::TAU;

const CENTRE_X: f32 = VIRTUAL_WIDTH * 0.5;
const CENTRE_Y: f32 = VIRTUAL_HEIGHT * 0.5;
const MARGIN: f32 = 96.0;
const RIGHT: f32 = VIRTUAL_WIDTH - MARGIN;
/// warm white: all text
const INK: Color = Color::rgb(0xfff4dc, 1.0);
/// the black the moves pass through
const NIGHT: Color = Color::rgb(0x030308, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
/// the studio's own two colours
const STUDIO_INK: Color = Color::rgb(0xf3ede2, 1.0);
const STUDIO_EMBER: Color = Color::rgb(0xff6a48, 1.0);
/// catalogue index of the game this sequence opens
const GAME: i32 = 18;
/// then it leaves by itself
const SPLASH_SECONDS: f32 = 2.6;
const EMBLEM_Y: f32 = 452.0;
const EMBLEM_RADIUS: f32 = 118.0;
/// four strokes and the ember
const PIECES: i32 = 5;
const PIECE_START: f32 = 0.1;
const PIECE_STEP: f32 = 0.09;
const RING_START: f32 = 0.2;
const RING_SECONDS: f32 = 0.75;
/// the chime blooms as the ring closes
const WELCOME_AT: f32 = 0.55;
const WORD_START: f32 = 0.6;
const LETTER_STEP: f32 = 0.045;
const WORD_SIZE: f32 = 40.0;
const WORD_TRACKING: f32 = 14.0;
const WORD_TRACKING_WIDE: f32 = 30.0;
const PRESENTS_AT: f32 = 1.25;
const LOGO_SIZE: f32 = 184.0;
const LOGO_TRACKING: f32 = 10.0;
const LOGO_MAX_WIDTH: f32 = 1400.0;
const LOGO_BASELINE: f32 = 560.0;
/// slices of the gradient fill
const LOGO_BANDS: i32 = 12;
/// seconds after the title arrives
const SWEEP_FIRST: f32 = 1.8;
const SWEEP_PERIOD: f32 = 5.0;
const SWEEP_SECONDS: f32 = 1.2;
const SWEEP_STRIPS: i32 = 9;
const SWEEP_ROWS: i32 = 5;
/// width of one strip of the band
const SWEEP_STRIP: f32 = 15.0;
/// how far each row is shifted: the slant
const SWEEP_LEAN: f32 = 9.0;
static SWEEP_PROFILE: [f32; 9] = [0.08, 0.22, 0.42, 0.64, 0.8, 0.64, 0.42, 0.22, 0.08];
/// how far the sky pans for the profiles
const CAMERA_DROP: f32 = 2.4;
const CARDS: i32 = 5;
const ADD_CARD: i32 = CARDS - 1;
const CARD_W: f32 = 264.0;
const CARD_H: f32 = 340.0;
/// what the focused card gains
const CARD_GROW_W: f32 = 64.0;
const CARD_GROW_H: f32 = 136.0;
const CARD_RISE: f32 = 48.0;
const CARD_GAP: f32 = 28.0;
const CARD_TOP: f32 = 428.0;
const CARD_RADIUS: f32 = 28.0;
#[derive(Clone, Copy, Default)]
struct Profile {
    name: &'static str,
    last_played: &'static str,
    progress: f32,
    hours: i32,
    chapter: &'static str,
    area: &'static str,
    colour: u32,
}

static PROFILES: [Profile; 5] = [
    Profile {
        name: "Mara",
        last_played: "Today",
        progress: 0.62,
        hours: 41,
        chapter: "Chapter 5",
        area: "The Ember Road",
        colour: 0xffb347,
    },
    Profile {
        name: "Tobias",
        last_played: "Yesterday",
        progress: 0.35,
        hours: 18,
        chapter: "Chapter 3",
        area: "The Ashen Coast",
        colour: 0x7fb4ff,
    },
    Profile {
        name: "June",
        last_played: "3 days ago",
        progress: 0.9,
        hours: 63,
        chapter: "Chapter 8",
        area: "Lantern Pass",
        colour: 0xff8fb3,
    },
    Profile {
        name: "Old Fen",
        last_played: "2 weeks ago",
        progress: 0.08,
        hours: 2,
        chapter: "Chapter 1",
        area: "The Unlit Shore",
        colour: 0x9be8b0,
    },
    Profile {
        name: "Add profile",
        last_played: "New journey",
        progress: 0.0,
        hours: 0,
        chapter: "Prologue",
        area: "The First Spark",
        colour: 0xfff4dc,
    },
];
/// The simulated loader: each stage ends at a share of the whole and takes its
/// own time, so the bar runs, stalls and runs again like a real one.
#[derive(Clone, Copy, Default)]
struct Stage {
    name: &'static str,
    /// progress when the stage is done
    end: f32,
    /// how long it takes
    seconds: f32,
    /// little to show for the time: the spinner speaks up
    stall: bool,
}

static STAGES: [Stage; 6] = [
    Stage {
        name: "Reading save data",
        end: 0.1,
        seconds: 0.45,
        stall: false,
    },
    Stage {
        name: "Loading textures",
        end: 0.44,
        seconds: 1.25,
        stall: false,
    },
    Stage {
        name: "Compiling shaders",
        end: 0.5,
        seconds: 1.5,
        stall: true,
    },
    Stage {
        name: "Building world",
        end: 0.84,
        seconds: 1.3,
        stall: false,
    },
    Stage {
        name: "Lighting lanterns",
        end: 0.89,
        seconds: 1.2,
        stall: true,
    },
    Stage {
        name: "Waking the wind",
        end: 1.0,
        seconds: 0.6,
        stall: false,
    },
];
const STAGE_COUNT: i32 = STAGES.len() as i32;
const TIPS: i32 = 6;
static TIP_TEXT: [&str; 6] = [
    "A candle burns faster in the wind. Shelter it behind walls and tall grass.",
    "Share your flame with a cold lantern. Lit lanterns are safe places to rest.",
    "Moths gather over hidden paths. Follow them after dusk.",
    "Rain will not put the candle out, but running in it will. Walk.",
    "Wax is currency in the lowlands. Never spend your last stub.",
    "If the dark feels closer than before, it is. Turn around slowly.",
];
const TIP_SECONDS: f32 = 3.5;
const BAR_Y: f32 = 928.0;
const BAR_H: f32 = 8.0;
/// the key art overscans, so it can drift and zoom
const ART_SCALE: f32 = 1.3;
const SAVED_AT: f32 = 1.4;
/// past the corners of the screen
const IRIS_RADIUS: f32 = 1160.0;
static TECHNIQUES: [&str; 6] = [
    "Logo assembly: staggered tween::Bounce strokes, a ring drawn with arc(), settling tracking",
    "Light sweep: the logo redrawn in white inside a moving, slanted stack of clip strips",
    "Gradient lettering from twelve clipped bands, over a halo of offset copies",
    "An honest loader: timed stages of uneven speed, a spring-smoothed bar, a spinner for stalls",
    "Tips that cross-fade on a timer and step by hand; key art cropped and drifted through uv",
    "Five designed screen changes (through black, slide, push, iris) that reverse in flight",
];
static TOUR: [TourStep; 9] = [
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.85,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "title",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "profiles",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.3,
        press: 0,
        nav: Direction::Right,
        capture: "loading",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 5.4,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "ready",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.6,
        press: action_bit(Action::Menu),
        nav: Direction::None,
        capture: "ingame",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.6,
        press: 0,
        nav: Direction::None,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Screen {
    #[default]
    Splash,
    Title,
    Profiles,
    Loading,
    Game,
}

/// How one screen hands over to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Move {
    #[default]
    None,
    /// fade through black: the backdrop changes underneath
    Black,
    /// title <-> profiles: content slides while the sky pans
    Slide,
    /// profiles <-> loading: a push into (or out of) the artwork
    Zoom,
    /// loading -> game: a closing and opening circle
    Iris,
}

fn any_button(input: &InputFrame) -> bool {
    input.pressed != 0 || input.nav != Direction::None && !input.nav_repeat
}

/// Progress of the simulated loader after `time` seconds, and the stage it is
/// in (kStageCount when done).
fn loader_value(time: f32, stage: &mut i32) -> f32 {
    let mut start: f32 = 0.0;
    let mut from: f32 = 0.0;
    for i in 0..STAGE_COUNT {
        let s = STAGES[i as usize];
        if time < start + s.seconds {
            let u = (time - start) / s.seconds;
            // A stall gives its small share at once and then sits there; a
            // working stage arrives in bursts, the way files of different
            // sizes do.
            let shaped = if s.stall {
                cubic_out(u * 2.2)
            } else {
                u + 0.035 * (u * TAU * 3.0).sin()
            };
            *stage = i;
            return lerp(from, s.end, clamp01(shaped));
        }
        start += s.seconds;
        from = s.end;
    }
    *stage = STAGE_COUNT;
    1.0
}

/// A drop shape from a disc and a triangle: flames and the candle emblem.
fn teardrop(list: &DrawList, cx: f32, cy: f32, r: f32, colour: Color) {
    list.triangle(
        Rect::new(cx - r * 0.93, cy - r * 2.3, r * 1.86, r * 2.05),
        colour,
        0.0,
        0.0,
    );
    list.circle(cx, cy, r, colour);
}

fn flame(list: &DrawList, cx: f32, cy: f32, r: f32, outer: Color, inner: Color) {
    teardrop(list, cx, cy, r, outer);
    teardrop(list, cx, cy + r * 0.32, r * 0.5, inner);
}

/// A check mark in a box of size s centred on (cx, cy).
fn check_mark(list: &DrawList, cx: f32, cy: f32, s: f32, thickness: f32, colour: Color) {
    list.line(
        cx - s * 0.42,
        cy + s * 0.02,
        cx - s * 0.12,
        cy + s * 0.32,
        thickness,
        colour,
    );
    list.line(
        cx - s * 0.12,
        cy + s * 0.32,
        cx + s * 0.44,
        cy - s * 0.3,
        thickness,
        colour,
    );
}

struct Boot {
    context: Context,
    game: Item,
    /// The flow.
    screen: Screen,
    /// the screen a running move leaves
    from: Screen,
    move_: Move,
    transition: Timer,
    /// per screen: drives entrances
    age: [f32; 5],
    /// free-running: breathing, spinner, glints
    clock: f32,
    /// free-running unless motion is reduced: every drift
    drift: f32,
    /// Splash.
    piece: [Bounce; 5],
    /// the swell when the ring closes
    lock: Pulse,
    welcomed: bool,
    locked: bool,
    /// Title and profiles.
    /// vertical position of the sky
    camera: Spring,
    focus: i32,
    grow: [Spring; 5],
    ring: SpringRect,
    tint: SpringColor,
    nudge: Pulse,
    nudge_direction: f32,
    /// Loading.
    /// who is loading
    profile: i32,
    /// the loader's clock
    load_time: f32,
    ready: bool,
    ready_age: f32,
    /// what the bar shows: the loader's value, smoothed
    bar: Spring,
    flash: Pulse,
    deny: Pulse,
    stage: i32,
    previous_stage: i32,
    stage_fade: Timer,
    /// how insistent the spinner is
    spinner: Spring,
    tip: i32,
    previous_tip: i32,
    tip_direction: f32,
    tip_clock: f32,
    tip_fade: Timer,
    dot: [Spring; 6],
    /// In game.
    saved: bool,
}

impl Boot {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            game: *context.catalog.at(GAME as usize),
            screen: Screen::Splash,
            from: Screen::Splash,
            move_: Move::None,
            transition: Timer::default(),
            age: [0.0; 5],
            clock: 0.0,
            drift: 0.0,
            piece: [Bounce::DEFAULT; 5],
            lock: Pulse::default(),
            welcomed: false,
            locked: false,
            camera: Spring::default(),
            focus: 0,
            grow: [Spring::DEFAULT; 5],
            ring: SpringRect::default(),
            tint: SpringColor::default(),
            nudge: Pulse::default(),
            nudge_direction: 0.0,
            profile: 0,
            load_time: 0.0,
            ready: false,
            ready_age: 0.0,
            bar: Spring::default(),
            flash: Pulse::default(),
            deny: Pulse::default(),
            stage: 0,
            previous_stage: 0,
            stage_fade: Timer::default(),
            spinner: Spring::default(),
            tip: 0,
            previous_tip: 0,
            tip_direction: 1.0,
            tip_clock: 0.0,
            tip_fade: Timer::default(),
            dot: [Spring::DEFAULT; 6],
            saved: false,
        };
        for i in 0..CARDS {
            this.grow[i as usize].snap(if i == this.focus { 1.0 } else { 0.0 });
        }
        this.ring.snap(Self::focus_rect(this.focus));
        this.tint
            .snap(Color::rgb(PROFILES[this.focus as usize].colour, 1.0));
        for i in 0..TIPS {
            this.dot[i as usize].snap(if i == this.tip { 1.0 } else { 0.0 });
        }
        this.enter();
        this
    }

    fn index(screen: Screen) -> usize {
        screen as usize
    }

    fn age(&self, screen: Screen) -> f32 {
        self.age[Self::index(screen)]
    }

    fn confirm_button(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Circle
        } else {
            Button::Cross
        }
    }

    fn back_button(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Cross
        } else {
            Button::Circle
        }
    }

    fn go(&mut self, next: Screen, move_: Move, mut seconds: f32) {
        if self.context.settings.get().reduced_motion {
            seconds = seconds.min(0.4);
        }
        let covered = move_ == Move::Black || move_ == Move::Iris;
        // Turning round in the middle of a slide or push: start the way back
        // from where the move is, so nothing jumps.
        let mut lead: f32 = 0.0;
        if self.transition.running && next == self.from && move_ == self.move_ && !covered {
            lead = 1.0 - self.transition.progress();
        }
        self.from = self.screen;
        self.screen = next;
        self.move_ = move_;
        self.transition.start(seconds);
        self.transition.elapsed = lead * seconds;
        // The entrance of the new screen waits until it can be seen.
        self.age[Self::index(next)] = if covered {
            -0.5 * seconds
        } else {
            -0.12 * (1.0 - lead)
        };
    }

    fn update_splash(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.age(Screen::Splash);
        if !self.welcomed && t >= (if reduced { 0.15 } else { WELCOME_AT }) {
            self.welcomed = true;
            feedback.play(Cue::Welcome, 1.0, 0.0, 1.0);
        }
        if !self.locked && t >= RING_START + RING_SECONDS {
            self.locked = true;
            if !reduced {
                self.lock.trigger(1.0);
            }
        }
        if any_button(input) {
            feedback.play(Cue::Tab, 1.0, 0.0, 1.0);
            self.go(Screen::Title, Move::Black, 0.7);
        } else if t >= SPLASH_SECONDS {
            self.go(Screen::Title, Move::Black, 0.9);
        }
    }

    fn update_profiles(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.focus + (if input.nav == Direction::Right { 1 } else { -1 });
            if (0..CARDS).contains(&next) {
                self.focus = next;
                feedback.play(Cue::Focus, 1.0, pan_for_x(Self::focus_rect(next).cx()), 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                feedback.rumble(0.25, 0.05);
                self.nudge.trigger(1.0);
                self.nudge_direction = if input.nav == Direction::Right {
                    1.0
                } else {
                    -1.0
                };
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.profile = self.focus;
            self.load_time = 0.0;
            self.ready = false;
            self.bar.snap(0.0);
            self.flash.value = 0.0;
            self.previous_stage = 0;
            self.stage = 0;
            self.tip_clock = 0.0;
            self.spinner.snap(0.45);
            feedback.play(Cue::Open, 1.0, 0.0, 1.0);
            self.go(Screen::Loading, Move::Zoom, 0.55);
        } else if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.go(Screen::Title, Move::Slide, 0.5);
        }
    }

    fn step_tip(&mut self, direction: i32) {
        self.previous_tip = self.tip;
        self.tip = (self.tip + direction + TIPS) % TIPS;
        self.tip_direction = direction as f32;
        self.tip_fade
            .start(if self.context.settings.get().reduced_motion {
                0.2
            } else {
                0.45
            });
        self.tip_clock = 0.0;
    }

    fn update_loading(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let direction = if input.nav == Direction::Right { 1 } else { -1 };
            self.step_tip(direction);
            // The tips form a ring, so there is no end to refuse at; the
            // pitch says which of the six is up.
            feedback.play(
                Cue::Tab,
                0.94 + 0.03 * self.tip as f32,
                0.3 * direction as f32,
                1.0,
            );
        }
        if input.is_pressed(Action::Confirm) {
            if self.ready {
                feedback.play(Cue::Launch, 1.0, 0.0, 1.0);
                feedback.rumble(0.7, 0.18);
                self.saved = false;
                self.go(Screen::Game, Move::Iris, 1.1);
                return;
            }
            // Not yet: the percentage answers, quietly.
            feedback.play(Cue::Error, 1.0, 0.0, 0.5);
            self.deny.trigger(1.0);
        } else if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.go(Screen::Profiles, Move::Zoom, 0.5);
            return;
        }
        // The "loader" is only a clock: the frame never waits for it.
        self.load_time += dt;
        let mut stage: i32 = 0;
        self.bar.target = loader_value(self.load_time, &mut stage);
        if stage != self.stage && !self.ready {
            self.previous_stage = self.stage;
            self.stage = stage;
            self.stage_fade.start(0.3);
        }
        // Ready is announced when the bar the player sees is full, not when
        // the number behind it is.
        if !self.ready && stage == STAGE_COUNT && self.bar.value > 0.99 {
            self.ready = true;
            self.ready_age = 0.0;
            self.flash.trigger(1.0);
            feedback.play(Cue::Resume, 1.0, 0.0, 1.0);
        }
        if self.ready {
            self.ready_age += dt;
        }
        let stalled = stage < STAGE_COUNT && STAGES[stage as usize].stall;
        self.spinner.target = if self.ready {
            0.0
        } else if stalled {
            1.0
        } else {
            0.45
        };
        self.tip_clock += dt;
        if self.tip_clock >= TIP_SECONDS {
            self.step_tip(1);
        }
    }

    fn update_game(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if !self.saved && self.age(Screen::Game) >= SAVED_AT {
            self.saved = true;
            feedback.play(Cue::Saved, 1.0, 0.4, 1.0);
        }
        if input.is_pressed(Action::Menu) && self.age(Screen::Game) >= 0.0 {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.go(Screen::Title, Move::Black, 0.9);
        }
    }

    /// Where a card sits for a given set of growth values: the row stays
    /// centred while one card widens and another narrows.
    fn card_rect(card: i32, grow: &[f32]) -> Rect {
        let mut total = CARDS as f32 * CARD_W + (CARDS - 1) as f32 * CARD_GAP;
        for i in 0..CARDS {
            total += CARD_GROW_W * grow[i as usize];
        }
        let mut x = CENTRE_X - total * 0.5;
        for i in 0..card {
            x += CARD_W + CARD_GROW_W * grow[i as usize] + CARD_GAP;
        }
        let g = grow[card as usize];
        Rect::new(
            x,
            CARD_TOP - CARD_RISE * g,
            CARD_W + CARD_GROW_W * g,
            CARD_H + CARD_GROW_H * g,
        )
    }

    /// The settled rectangle of a focused card: what the ring glides to.
    fn focus_rect(card: i32) -> Rect {
        let mut grow = [0.0; 5];
        grow[card as usize] = 1.0;
        Self::card_rect(card, &grow)
    }

    fn set_backdrop(&self, frame: &mut Frame, screen: Screen, crossing: bool) {
        let spec = &mut frame.backdrop;
        spec.time = self.drift;

        match screen {
            Screen::Splash => {
                let lit = cubic_in_out((self.age(Screen::Splash) - RING_START) / RING_SECONDS);
                spec.mode = BackdropMode::Gradient;
                spec.colors[0] = Color::rgb(0x050507, 1.0);
                spec.colors[1] = Color::rgb(0x0c0a0f, 1.0);
                spec.colors[2] = STUDIO_EMBER;
                spec.params[0] = 0.5;
                spec.params[1] = EMBLEM_Y / VIRTUAL_HEIGHT;
                spec.params[2] = 0.07 * lit;
            }
            Screen::Loading if !crossing => {
                // The key art covers everything, so the sky only has to be there
                // while a move shows through it.
                spec.mode = BackdropMode::Gradient;
                spec.colors[0] = NIGHT;
                spec.colors[1] = self.game.dark;
            }
            Screen::Loading | Screen::Title | Screen::Profiles => {
                spec.mode = BackdropMode::Stars;
                spec.colors[0] = mix(self.game.dark, NIGHT, 0.55);
                spec.colors[1] = mix(self.game.dark, self.game.mid, 0.3);
                spec.colors[2] = self.game.mid;
                spec.colors[3] = mix(self.game.mid, self.game.accent, 0.4);
                spec.params[0] = self.drift * 0.05;
                spec.params[1] = self.camera.value;
            }
            Screen::Game => {
                spec.mode = BackdropMode::Vista;
                spec.colors[0] = mix(self.game.dark, self.game.mid, 0.6);
                spec.colors[1] = mix(self.game.mid, self.game.accent, 0.62);
                spec.colors[2] = mix(self.game.mid, self.game.dark, 0.25);
                spec.colors[3] = mix(self.game.dark, NIGHT, 0.35);
                spec.params[0] = 1.0;
            }
        }
    }

    fn draw_screen(&self, list: &DrawList, screen: Screen, alpha: f32, scale: f32, dy: f32) {
        if alpha <= 0.004 {
            return;
        }
        list.push_opacity(alpha);
        list.push_transform(scale, CENTRE_X, CENTRE_Y, 0.0, dy);
        match screen {
            Screen::Splash => {
                self.draw_splash(list);
            }
            Screen::Title => {
                self.draw_title(list);
            }
            Screen::Profiles => {
                self.draw_profiles(list);
            }
            Screen::Loading => {
                self.draw_loading(list);
            }
            Screen::Game => {
                self.draw_game(list);
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// One word, a letter at a time: each letter has its own fade and rise,
    /// and the spacing of the whole word is animated by the caller.
    fn draw_wordmark(
        &self,
        list: &DrawList,
        word: &str,
        baseline: f32,
        size: f32,
        tracking: f32,
        elapsed: f32,
    ) {
        let font = &self.context.fonts.display;
        let reduced = self.context.settings.get().reduced_motion;
        let mut total: f32 = 0.0;
        for c in word.chars() {
            total += font.measure(c.encode_utf8(&mut [0; 4]), size, 0.0);
        }
        total += tracking * (if !word.is_empty() { word.len() - 1 } else { 0 }) as f32;
        let mut x = CENTRE_X - total * 0.5;
        for (i, c) in word.chars().enumerate() {
            let mut bytes = [0; 4];
            let letter = &*c.encode_utf8(&mut bytes);
            let a = if reduced {
                1.0
            } else {
                cubic_out((elapsed - i as f32 * LETTER_STEP) / 0.32)
            };
            if a > 0.0 && c != ' ' {
                text(
                    list,
                    font,
                    letter,
                    x,
                    baseline + 14.0 * (1.0 - a),
                    size,
                    STUDIO_INK.with_alpha(a),
                    Align::Left,
                    0.0,
                );
            }
            x += font.measure(letter, size, 0.0) + tracking;
        }
    }

    fn draw_splash(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.age(Screen::Splash).max(0.0);
        let cx = CENTRE_X;
        let cy = EMBLEM_Y;
        let ring = if reduced {
            1.0
        } else {
            cubic_in_out((t - RING_START) / RING_SECONDS)
        };
        // Under reduced motion nothing assembles: the finished logo fades in.
        list.push_opacity(if reduced { cubic_out(t / 0.4) } else { 1.0 });
        // The bloom grows with the ring and swells once when the pieces lock.
        list.glow(
            Rect::new(cx - 70.0, cy - 70.0, 140.0, 140.0),
            70.0,
            250.0,
            STUDIO_EMBER.with_alpha(
                ring * (0.09 + 0.03 * breathe(self.clock, 3.2)) + 0.14 * self.lock.value,
            ),
        );
        list.push_transform(1.0 + 0.035 * self.lock.value, cx, cy, 0.0, 0.0);
        list.arc(
            cx,
            cy,
            EMBLEM_RADIUS,
            6.0,
            0.0,
            TAU * ring,
            STUDIO_INK,
            true,
        );
        // A hairline drawn the other way round closes at the same moment.
        list.arc(
            cx,
            cy,
            EMBLEM_RADIUS + 18.0,
            2.0,
            TAU * (1.0 - ring),
            TAU * ring,
            STUDIO_INK.with_alpha(0.3),
            true,
        );
        // The monogram: four strokes, each arriving from its own side.
        #[derive(Clone, Copy, Default)]
        struct Stroke {
            /// relative to the emblem centre
            x1: f32,
            y1: f32,
            x2: f32,
            y2: f32,
            /// where it flies in from
            from_x: f32,
            from_y: f32,
        }

        const STROKES: [Stroke; 4] = [
            Stroke {
                x1: -50.0,
                y1: 46.0,
                x2: -50.0,
                y2: -42.0,
                from_x: -150.0,
                from_y: 0.0,
            },
            Stroke {
                x1: -50.0,
                y1: -42.0,
                x2: 0.0,
                y2: 18.0,
                from_x: -70.0,
                from_y: -150.0,
            },
            Stroke {
                x1: 0.0,
                y1: 18.0,
                x2: 50.0,
                y2: -42.0,
                from_x: 70.0,
                from_y: -150.0,
            },
            Stroke {
                x1: 50.0,
                y1: -42.0,
                x2: 50.0,
                y2: 46.0,
                from_x: 150.0,
                from_y: 0.0,
            },
        ];
        for i in 0..PIECES - 1 {
            let s = STROKES[i as usize];
            let p = self.piece[i as usize].value;
            let ox = cx + s.from_x * (1.0 - p);
            let oy = cy + s.from_y * (1.0 - p);
            list.line(
                ox + s.x1,
                oy + s.y1,
                ox + s.x2,
                oy + s.y2,
                13.0,
                STUDIO_INK.with_alpha(clamp01(p * 1.5)),
            );
        }
        // ... and the ember drops in last, with the most bounce to show.
        let ember = self.piece[(PIECES - 1) as usize].value;
        list.glow(
            Rect::new(cx - 6.0, cy - 70.0 - 6.0, 12.0, 12.0),
            6.0,
            26.0,
            STUDIO_EMBER.with_alpha(0.5 * clamp01(ember)),
        );
        list.circle(
            cx,
            cy - 70.0 - 80.0 * (1.0 - ember),
            9.0,
            STUDIO_EMBER.with_alpha(clamp01(ember * 1.5)),
        );
        list.pop_transform();
        let settle = if reduced {
            1.0
        } else {
            expo_out((t - WORD_START) / 1.3)
        };
        self.draw_wordmark(
            list,
            &upper(self.game.studio),
            cy + 232.0,
            WORD_SIZE,
            lerp(WORD_TRACKING_WIDE, WORD_TRACKING, settle),
            t - WORD_START,
        );
        let presents = if reduced {
            1.0
        } else {
            cubic_out((t - PRESENTS_AT) / 0.45)
        };
        let rule = 150.0 * presents;
        list.gradient_rect_h(
            Rect::new(cx - rule, cy + 266.0, rule, 2.0),
            1.0,
            CLEAR,
            STUDIO_INK.with_alpha(0.4 * presents),
        );
        list.gradient_rect_h(
            Rect::new(cx, cy + 266.0, rule, 2.0),
            1.0,
            STUDIO_INK.with_alpha(0.4 * presents),
            CLEAR,
        );
        text(
            list,
            &fonts.semibold,
            "PRESENTS",
            cx + 3.0,
            cy + 306.0,
            16.0,
            STUDIO_INK.with_alpha(0.6 * presents),
            Align::Center,
            6.0,
        );
        list.pop_opacity();
        list.push_opacity(0.75 * cubic_out((t - 0.5) / 0.5));
        let hints = [Hint {
            button: self.confirm_button(),
            label: "Skip",
            ..Hint::default()
        }];
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            1,
            RIGHT,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }

    fn draw_title(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.age(Screen::Title).max(0.0);
        let gold = self.game.accent;
        let pale = mix(gold, Color::rgb(0xffffff, 1.0), 0.6);
        let amber = mix(gold, Color::rgb(0xd9781f, 1.0), 0.5);
        // The logo is the catalogue title, scaled down if it is a long one.
        let logo = upper(self.game.title);
        let mut size = LOGO_SIZE;
        let mut tracking = LOGO_TRACKING;
        let mut width = fonts.display.measure(&logo, size, tracking);
        if width > LOGO_MAX_WIDTH {
            size *= LOGO_MAX_WIDTH / width;
            tracking *= LOGO_MAX_WIDTH / width;
            width = fonts.display.measure(&logo, size, tracking);
        }
        let x = CENTRE_X - width * 0.5;
        let baseline = LOGO_BASELINE;
        let top = baseline - size * 0.76; // cap height of the display face
        let height = size * 0.8;
        let letters = |dx: f32, dy: f32, colour: Color| {
            text(
                list,
                &fonts.display,
                &logo,
                x + dx,
                baseline + dy,
                size,
                colour,
                Align::Left,
                tracking,
            );
        };
        // ---- candle emblem and its two rules ----
        let emblem = stagger(t, 0, 0.1, 0.7);
        let flicker = if reduced {
            0.0
        } else {
            0.03 * (self.clock * 7.0).sin() + 0.02 * (self.clock * 11.3).sin()
        };
        let fy = top - 74.0 + 20.0 * (1.0 - emblem);
        list.push_opacity(emblem);
        list.glow(
            Rect::new(CENTRE_X - 10.0, fy - 26.0, 20.0, 30.0),
            10.0,
            70.0,
            gold.with_alpha(0.32 + 0.1 * breathe(self.clock, 3.0)),
        );
        flame(list, CENTRE_X, fy, 17.0 * (1.0 + flicker), gold, pale);
        let rule = 260.0 * emblem;
        list.gradient_rect_h(
            Rect::new(CENTRE_X - 44.0 - rule, fy - 9.0, rule, 2.0),
            1.0,
            CLEAR,
            gold.with_alpha(0.7),
        );
        list.gradient_rect_h(
            Rect::new(CENTRE_X + 44.0, fy - 9.0, rule, 2.0),
            1.0,
            gold.with_alpha(0.7),
            CLEAR,
        );
        list.pop_opacity();
        // ---- the logo, back to front ----
        let arrive = quint_out((t - 0.15) / 0.9);
        list.push_opacity(clamp01(arrive * 1.2));
        list.push_transform(
            1.0 + (if reduced { 0.0 } else { 0.06 * (1.0 - arrive) }),
            CENTRE_X,
            baseline - size * 0.38,
            0.0,
            0.0,
        );
        // 1. bloom: light spilling far around the word
        list.glow(
            Rect::new(x + 60.0, top + height * 0.25, width - 120.0, height * 0.5),
            height * 0.25,
            150.0,
            gold.with_alpha(0.1 + 0.04 * breathe(self.clock, 4.0)),
        );
        // 2. a dark copy below gives the letters weight
        letters(0.0, 9.0, NIGHT.with_alpha(0.55));
        // 3. halo: faint copies on a circle read as a soft glow hugging the glyphs
        for i in 0_i32..8 {
            let angle = TAU * i as f32 / 8.0;
            letters(angle.sin() * 5.0, angle.cos() * 5.0, gold.with_alpha(0.09));
        }
        // 4. fill: text cannot take a gradient, but it can be drawn in slices.
        //    Each band clips the word and paints it one step further from
        //    pale to gold.
        for band in 0..LOGO_BANDS {
            let slice = height / LOGO_BANDS as f32;
            let mut clip = Rect::new(
                x - 40.0,
                top + slice * band as f32,
                width + 80.0,
                slice + 1.0,
            );
            if band == 0 {
                clip.y -= size * 0.3;
                clip.h += size * 0.3;
            }
            if band == LOGO_BANDS - 1 {
                clip.h += size * 0.3;
            }
            list.push_clip(clip);
            letters(
                0.0,
                0.0,
                mix(pale, amber, band as f32 / (LOGO_BANDS - 1) as f32),
            );
            list.pop_clip();
        }
        // 5. the light sweep: a band of white that exists only where there
        //    are letters. Rows shifted sideways make the band lean.
        let cycle = (t + SWEEP_PERIOD - SWEEP_FIRST) % SWEEP_PERIOD / SWEEP_SECONDS;
        if !reduced && cycle < 1.0 {
            let band_width = SWEEP_STRIP * SWEEP_STRIPS as f32;
            let centre = lerp(x - band_width, x + width + band_width, smoothstep(cycle));
            let row_height = (height + size * 0.1) / SWEEP_ROWS as f32;
            for row in 0..SWEEP_ROWS {
                let lean = SWEEP_LEAN * (SWEEP_ROWS - 1 - row) as f32;
                for strip in 0..SWEEP_STRIPS {
                    list.push_clip(Rect::new(
                        centre + lean - band_width * 0.5 + SWEEP_STRIP * strip as f32,
                        top - size * 0.05 + row_height * row as f32,
                        SWEEP_STRIP,
                        row_height,
                    ));
                    letters(
                        0.0,
                        0.0,
                        Color::rgb(0xffffff, SWEEP_PROFILE[strip as usize]),
                    );
                    list.pop_clip();
                }
            }
        }
        list.pop_transform();
        list.pop_opacity();
        // ---- the plate under the logo: it opens from the middle ----
        let plate = cubic_out((t - 0.5) / 0.5);
        let opened = quint_out((t - 0.5) / 0.8);
        let half = (width * 0.5 + 20.0) * opened;
        let left = Rect::new(CENTRE_X - half, baseline + 40.0, half, 46.0);
        let right = Rect::new(CENTRE_X, baseline + 40.0, half, 46.0);
        list.push_opacity(plate);
        list.gradient_rect_h(left, 0.0, CLEAR, gold.with_alpha(0.2));
        list.gradient_rect_h(right, 0.0, gold.with_alpha(0.2), CLEAR);
        for edge in [left.y, left.y + left.h - 1.5] {
            list.gradient_rect_h(
                Rect::new(left.x, edge, half, 1.5),
                0.0,
                CLEAR,
                gold.with_alpha(0.6),
            );
            list.gradient_rect_h(
                Rect::new(right.x, edge, half, 1.5),
                0.0,
                gold.with_alpha(0.6),
                CLEAR,
            );
        }
        text(
            list,
            &fonts.semibold,
            "THE LAST CANDLE",
            CENTRE_X + 5.0,
            left.y + 31.0,
            22.0,
            INK.with_alpha(cubic_out((t - 0.8) / 0.5)),
            Align::Center,
            10.0,
        );
        list.pop_opacity();
        // ---- the prompt breathes; the small print does not ----
        let prompt = cubic_out((t - 1.1) / 0.6);
        text(
            list,
            &fonts.semibold,
            "Press any button",
            CENTRE_X,
            868.0,
            30.0,
            INK.with_alpha(prompt * (0.45 + 0.55 * breathe(self.clock, 2.4))),
            Align::Center,
            1.0,
        );
        let print = cubic_out((t - 1.3) / 0.6);
        text(
            list,
            &fonts.mono,
            "v1.4.2  build 2048",
            MARGIN,
            1016.0,
            18.0,
            INK.with_alpha(0.5 * print),
            Align::Left,
            0.0,
        );
        let line = format!("© 2026 {}. A work of fiction.", self.game.studio);
        text(
            list,
            &fonts.regular,
            &line,
            RIGHT,
            1016.0,
            18.0,
            INK.with_alpha(0.5 * print),
            Align::Right,
            0.0,
        );
    }

    /// A profile picture from shapes: a disc in the profile's colour with one
    /// emblem. Sizes are in units of the radius, so it scales with the card.
    fn draw_avatar(&self, list: &DrawList, card: i32, cx: f32, cy: f32, r: f32) {
        let tone = Color::rgb(PROFILES[card as usize].colour, 1.0);
        let base = mix(tone, self.game.dark, 0.66);
        if card == ADD_CARD {
            // An empty slot: a dashed outline that turns slowly, and a plus.
            const DASHES: i32 = 14;
            for i in 0..DASHES {
                list.arc(
                    cx,
                    cy,
                    r,
                    r * 0.07,
                    self.drift * 0.25 + TAU * i as f32 / DASHES as f32,
                    TAU / DASHES as f32 * 0.5,
                    INK.with_alpha(0.5),
                    true,
                );
            }
            list.line(cx - r * 0.3, cy, cx + r * 0.3, cy, r * 0.11, INK);
            list.line(cx, cy - r * 0.3, cx, cy + r * 0.3, r * 0.11, INK);
            return;
        }
        list.circle(cx, cy, r, base);
        list.ring(cx, cy, r, (r * 0.06).max(2.0), tone);
        match card {
            0 => {
                flame(list, cx, cy + r * 0.24, r * 0.34, tone, mix(tone, INK, 0.7));
            }
            1 => {
                list.circle(cx - r * 0.04, cy, r * 0.48, tone);
                list.circle(cx + r * 0.16, cy - r * 0.12, r * 0.42, base);
            }
            2 => {
                list.star(cx, cy + r * 0.02, r * 0.54, tone, 0.0);
            }
            _ => {
                list.circle(cx - r * 0.34, cy - r * 0.32, r * 0.13, tone);
                list.triangle(
                    Rect::new(cx - r * 0.64, cy - r * 0.08, r * 0.8, r * 0.5),
                    mix(tone, base, 0.45),
                    0.0,
                    0.0,
                );
                list.triangle(
                    Rect::new(cx - r * 0.26, cy - r * 0.4, r * 0.9, r * 0.82),
                    tone,
                    0.0,
                    0.0,
                );
            }
        }
    }

    fn draw_card(&self, list: &DrawList, card: i32, r: Rect, g: f32, in_: f32) {
        let fonts = &self.context.fonts;
        let p = &PROFILES[card as usize];
        let tone = Color::rgb(p.colour, 1.0);
        let cx = r.cx();
        // Body: a dark pane that takes a little of the profile's colour as
        // it comes forward.
        list.gradient_rect(
            r,
            CARD_RADIUS,
            mix(
                mix(self.game.dark, self.game.mid, 0.42),
                tone,
                0.05 + 0.13 * g,
            )
            .with_alpha(0.9),
            mix(self.game.dark, NIGHT, 0.25).with_alpha(0.9),
        );
        list.bordered_rect(r, CARD_RADIUS, CLEAR, 1.5, INK.with_alpha(0.12 + 0.08 * g));
        self.draw_avatar(
            list,
            card,
            cx,
            r.y + 100.0 + 6.0 * g,
            54.0 * (1.0 + 0.12 * g),
        );
        text(
            list,
            &fonts.semibold,
            p.name,
            cx,
            r.y + 214.0 + 12.0 * g,
            30.0,
            INK.with_alpha(0.82 + 0.18 * g),
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            p.last_played,
            cx,
            r.y + 248.0 + 12.0 * g,
            21.0,
            INK.with_alpha(0.6),
            Align::Center,
            0.0,
        );
        let row = r.y + 296.0 + 14.0 * g;
        if card == ADD_CARD {
            text(
                list,
                &fonts.semibold,
                "EMPTY SLOT",
                cx + 1.5,
                row + 6.0,
                15.0,
                INK.with_alpha(0.45),
                Align::Center,
                3.0,
            );
        } else {
            // The small progress ring fills as the card arrives.
            list.arc(
                cx - 40.0,
                row,
                20.0,
                5.0,
                0.0,
                TAU,
                INK.with_alpha(0.15),
                true,
            );
            list.arc(
                cx - 40.0,
                row,
                20.0,
                5.0,
                0.0,
                TAU * p.progress * in_,
                tone,
                true,
            );
            let words = format!("{}%", (p.progress * 100.0 + 0.5) as i32);
            text(
                list,
                &fonts.mono,
                &words,
                cx - 8.0,
                row + 8.0,
                22.0,
                INK.with_alpha(0.9),
                Align::Left,
                0.0,
            );
        }
        // Details exist only on the focused card. They sit at fixed offsets
        // and the growing card uncovers them, so they are clipped to it.
        let details = clamp01((g - 0.35) / 0.65);
        if details <= 0.01 {
            return;
        }
        let y = r.y + 362.0;
        list.push_clip(r);
        list.push_opacity(details);
        list.gradient_rect_h(
            Rect::new(r.x + 28.0, y, r.w * 0.5 - 28.0, 1.5),
            0.0,
            CLEAR,
            INK.with_alpha(0.3),
        );
        list.gradient_rect_h(
            Rect::new(cx, y, r.w * 0.5 - 28.0, 1.5),
            0.0,
            INK.with_alpha(0.3),
            CLEAR,
        );
        text(
            list,
            &fonts.semibold,
            &upper(p.chapter),
            cx + 1.5,
            y + 34.0,
            15.0,
            tone,
            Align::Center,
            3.0,
        );
        text(
            list,
            &fonts.semibold,
            &fonts.semibold.font.fit(p.area, 23.0, r.w - 40.0, 0.0),
            cx,
            y + 66.0,
            23.0,
            INK,
            Align::Center,
            0.0,
        );
        let words = if card == ADD_CARD {
            String::from("Start from the beginning")
        } else {
            format!("{} h played", p.hours)
        };
        text(
            list,
            &fonts.regular,
            &words,
            cx,
            y + 96.0,
            20.0,
            INK.with_alpha(0.6),
            Align::Center,
            0.0,
        );
        list.pop_opacity();
        list.pop_clip();
    }

    fn draw_profiles(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let t = self.age(Screen::Profiles).max(0.0);
        let tone = self.tint.value(1.0);
        let head = stagger(t, 0, 0.07, 0.5);
        list.push_opacity(head);
        text(
            list,
            &fonts.semibold,
            &upper(self.game.title),
            CENTRE_X + 3.0,
            204.0 - 14.0 * (1.0 - head),
            18.0,
            self.game.accent,
            Align::Center,
            6.0,
        );
        text(
            list,
            &fonts.display,
            "Who is playing?",
            CENTRE_X,
            282.0 - 14.0 * (1.0 - head),
            64.0,
            INK,
            Align::Center,
            0.0,
        );
        list.pop_opacity();
        let mut grow: [f32; 5] = [0.0; 5];
        for i in 0..CARDS {
            grow[i as usize] = self.grow[i as usize].value;
        }
        let entrance = |card: i32| -> f32 { stagger(t, 2 + card, 0.07, 0.5) };
        let placed = |card: i32| -> Rect {
            let mut r = Self::card_rect(card, &grow);
            r.y += 44.0 * (1.0 - entrance(card));
            r
        };
        for i in 0..CARDS {
            if i == self.focus {
                continue;
            } // drawn last, on top of its neighbours
            list.push_opacity(entrance(i));
            self.draw_card(list, i, placed(i), grow[i as usize], entrance(i));
            list.pop_opacity();
        }
        // The focused card: lifted, lit in its own colour, ringed. The ring
        // is its own spring, so it glides while the cards change size.
        let in_ = entrance(self.focus);
        let nudge = shake(self.nudge.value, self.clock, 16.0, 8.0) * self.nudge_direction;
        let mut card = placed(self.focus);
        card.x += nudge;
        let mut ring = self.ring.value();
        ring.x += nudge;
        ring.y += 44.0 * (1.0 - in_);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(card.x, card.y + 22.0, card.w, card.h),
            CARD_RADIUS,
            44.0,
            Color::rgb(0x000000, 0.55),
        );
        list.glow(
            ring,
            CARD_RADIUS,
            34.0,
            tone.with_alpha(0.26 + 0.12 * breathe(self.clock, 2.4)),
        );
        self.draw_card(list, self.focus, card, grow[self.focus as usize], in_);
        list.bordered_rect(ring.inset(-7.0), CARD_RADIUS + 7.0, CLEAR, 3.5, tone);
        list.pop_opacity();
        list.push_opacity(stagger(t, 8, 0.07, 0.5));
        let hints = [
            Hint {
                button: self.confirm_button(),
                label: "Select",
                ..Hint::default()
            },
            Hint {
                button: self.back_button(),
                label: "Back",
                ..Hint::default()
            },
        ];
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            2,
            RIGHT,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }

    /// A line of text that fades and slides a few pixels (for cross-fades).
    fn draw_stage(&self, list: &DrawList, stage: i32, x: f32, baseline: f32, alpha: f32, dy: f32) {
        if alpha <= 0.01 {
            return;
        }
        let name = if stage >= STAGE_COUNT {
            "Ready"
        } else {
            STAGES[stage as usize].name
        };
        text(
            list,
            &self.context.fonts.semibold,
            &upper(name),
            x,
            baseline + dy,
            17.0,
            INK.with_alpha(0.85 * alpha),
            Align::Left,
            3.5,
        );
    }

    fn draw_tip(&self, list: &DrawList, tip: i32, alpha: f32, dx: f32) {
        if alpha <= 0.01 {
            return;
        }
        paragraph(
            list,
            &self.context.fonts.regular,
            TIP_TEXT[tip as usize],
            MARGIN + dx,
            800.0,
            28.0,
            800.0,
            40.0,
            INK.with_alpha(0.92 * alpha),
            2,
            Align::Left,
        );
    }

    fn draw_loading(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.age(Screen::Loading).max(0.0);
        let profile = &PROFILES[self.profile as usize];
        let gold = self.game.accent;
        let style = GlyphStyle::dark();
        // ---- key art ----
        // A wide window into the square cover, between the studio line at
        // its top and the title at its foot. Moving the window by a few
        // texels over half a minute is the drift (drift_ stands still under
        // reduced motion).
        const WINDOW: f32 = 0.94;
        const WINDOW_H: f32 = WINDOW * 9.0 / 16.0;
        let u = 0.014 * (0.5 + 0.5 * (self.drift * 0.11).sin());
        let v = 0.125 + 0.02 * (0.5 + 0.5 * (self.drift * 0.083 + 1.3).sin());
        // The rectangle is larger than the screen and sits off-centre, which
        // puts the cover's emblem in the right half and leaves the left for
        // text. The overscan also keeps the edges out of sight while the
        // screen zooms in.
        let art = Rect::new(
            -80.0,
            -300.0,
            VIRTUAL_WIDTH * ART_SCALE,
            VIRTUAL_HEIGHT * ART_SCALE,
        );
        // Covers are canvases, stored bottom row first, so a positive uv
        // height shows the window upside down. That is wanted here: the
        // cover's orbit lines would cross the text at the bottom, and turned
        // over they arc across the empty top instead.
        list.image(
            self.game.cover,
            art,
            Rect::new(u, 1.0 - v - WINDOW_H, WINDOW, WINDOW_H),
            Color::rgb(0xd8d2cc, 1.0),
            0.0,
        );
        // Scrims only where the text is: a short one from the left edge and
        // a tall one from below. A gradient laid over the flat, bright part
        // of the art would show as bands, so none reaches it.
        let shade = mix(self.game.dark, NIGHT, 0.6);
        list.gradient_rect_h(
            Rect::new(art.x, art.y, 660.0 - art.x, art.h),
            0.0,
            shade.with_alpha(0.7),
            shade.with_alpha(0.0),
        );
        // (Two ramps that start at different heights: one long ramp begins
        // with a visible edge where it meets the art.)
        list.gradient_rect(
            Rect::new(art.x, 400.0, art.w, art.y + art.h - 400.0),
            0.0,
            shade.with_alpha(0.0),
            shade.with_alpha(0.6),
        );
        list.gradient_rect(
            Rect::new(art.x, 640.0, art.w, art.y + art.h - 640.0),
            0.0,
            shade.with_alpha(0.0),
            shade.with_alpha(0.92),
        );
        // ---- top line: the game, and who is playing ----
        let top = stagger(t, 0, 0.08, 0.5);
        list.push_opacity(top);
        text(
            list,
            &fonts.semibold,
            &upper(self.game.title),
            MARGIN,
            112.0,
            20.0,
            INK.with_alpha(0.8),
            Align::Left,
            6.0,
        );
        self.draw_avatar(list, self.profile, RIGHT - 24.0, 104.0, 24.0);
        text(
            list,
            &fonts.semibold,
            if self.profile == ADD_CARD {
                "New profile"
            } else {
                profile.name
            },
            RIGHT - 64.0,
            113.0,
            24.0,
            INK.with_alpha(0.9),
            Align::Right,
            0.0,
        );
        list.pop_opacity();
        // ---- where we are going ----
        let place = stagger(t, 1, 0.08, 0.6);
        list.push_opacity(place);
        text(
            list,
            &fonts.semibold,
            &upper(profile.chapter),
            MARGIN + 2.0,
            606.0 + 16.0 * (1.0 - place),
            20.0,
            gold,
            Align::Left,
            5.0,
        );
        text(
            list,
            &fonts.display,
            profile.area,
            MARGIN - 3.0,
            690.0 + 16.0 * (1.0 - place),
            76.0,
            INK,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        // ---- the tip: label, dots, and two texts while one replaces the other ----
        let tips = stagger(t, 2, 0.08, 0.6);
        list.push_opacity(tips);
        let label = text(
            list,
            &fonts.semibold,
            "TRAVELLER'S TIP",
            MARGIN + 1.0,
            754.0,
            16.0,
            INK.with_alpha(0.6),
            Align::Left,
            4.0,
        );
        let mut dot_x = MARGIN + label + 28.0;
        for i in 0..TIPS {
            let on = self.dot[i as usize].value;
            let w = 8.0 + 18.0 * on; // the current dot stretches into a pill
            list.rounded_rect(
                Rect::new(dot_x, 744.0, w, 8.0),
                4.0,
                mix(INK.with_alpha(0.3), gold, clamp01(on)),
            );
            dot_x += w + 8.0;
        }
        if self.tip_fade.running {
            let f = self.tip_fade.progress();
            let slide = if reduced {
                0.0
            } else {
                28.0 * self.tip_direction
            };
            self.draw_tip(
                list,
                self.previous_tip,
                1.0 - smoothstep(f * 2.0),
                -slide * cubic_in(clamp01(f * 2.0)),
            );
            let arrive = clamp01((f - 0.3) / 0.7);
            self.draw_tip(
                list,
                self.tip,
                smoothstep(arrive),
                slide * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_tip(list, self.tip, 1.0, 0.0);
        }
        list.pop_opacity();
        // ---- the loader ----
        let loader = stagger(t, 3, 0.08, 0.6);
        let shown = clamp01(self.bar.value);
        let ready = if self.ready {
            cubic_out(self.ready_age / 0.4)
        } else {
            0.0
        };
        list.push_opacity(loader);
        // Spinner: always turning, brighter and wider in a stall, and it
        // resolves into a check mark when the work is done.
        let spin_x = MARGIN + 11.0;
        let spin_y: f32 = 900.0;
        let busy = self.spinner.value;
        if ready < 1.0 {
            list.arc(
                spin_x,
                spin_y,
                11.0,
                3.0,
                0.0,
                TAU,
                INK.with_alpha(0.14 * (1.0 - ready)),
                true,
            );
            list.arc(
                spin_x,
                spin_y,
                11.0,
                3.0,
                self.clock * 5.5,
                1.3 + 1.5 * busy + 0.5 * (self.clock * 2.3).sin(),
                mix(INK, gold, busy).with_alpha((0.5 + 0.5 * busy) * (1.0 - ready)),
                true,
            );
        }
        if ready > 0.0 {
            check_mark(
                list,
                spin_x,
                spin_y,
                22.0 * back_out(ready),
                3.5,
                gold.with_alpha(ready),
            );
        }
        if self.stage_fade.running {
            let f = self.stage_fade.progress();
            self.draw_stage(
                list,
                self.previous_stage,
                MARGIN + 36.0,
                906.0,
                1.0 - smoothstep(f * 2.0),
                -8.0 * f,
            );
            self.draw_stage(
                list,
                self.stage,
                MARGIN + 36.0,
                906.0,
                smoothstep(f),
                8.0 * (1.0 - f),
            );
        } else {
            self.draw_stage(list, self.stage, MARGIN + 36.0, 906.0, 1.0, 0.0);
        }
        // The number is set in the mono face so it does not shuffle sideways.
        // It never claims 100 before the bar is full.
        let percent = if self.ready {
            100
        } else {
            ((shown * 100.0) as i32).min(99)
        };
        let words = format!("{}%", percent);
        text(
            list,
            &fonts.mono,
            &words,
            RIGHT + shake(self.deny.value, self.clock, 8.0, 10.0),
            908.0,
            24.0,
            mix(INK, gold, ready.max(self.deny.value)),
            Align::Right,
            0.0,
        );
        let track = Rect::new(MARGIN, BAR_Y, RIGHT - MARGIN, BAR_H);
        let fill = Rect::new(track.x, track.y, BAR_H.max(track.w * shown), track.h);
        list.rounded_rect(track, BAR_H * 0.5, INK.with_alpha(0.16));
        list.glow(
            fill,
            BAR_H * 0.5,
            14.0 + 22.0 * self.flash.value,
            gold.with_alpha(0.22 + 0.5 * self.flash.value),
        );
        list.gradient_rect_h(fill, BAR_H * 0.5, mix(gold, self.game.mid, 0.45), gold);
        // A glint runs along the filled part, so the bar is alive even
        // while the number stands still.
        let glint = self.clock % 1.8 / 1.8;
        let glint_x = fill.x - 200.0 + (fill.w + 200.0) * glint;
        list.push_clip(fill);
        list.gradient_rect_h(
            Rect::new(glint_x, fill.y, 100.0, fill.h),
            0.0,
            Color::rgb(0xffffff, 0.0),
            Color::rgb(0xffffff, 0.65),
        );
        list.gradient_rect_h(
            Rect::new(glint_x + 100.0, fill.y, 100.0, fill.h),
            0.0,
            Color::rgb(0xffffff, 0.65),
            Color::rgb(0xffffff, 0.0),
        );
        list.pop_clip();
        // The head of the bar, and the flash when it arrives.
        if !self.ready {
            list.circle(
                fill.x + fill.w - 2.0,
                fill.y + fill.h * 0.5,
                6.0,
                mix(gold, INK, 0.6),
            );
        }
        list.rounded_rect(
            track,
            BAR_H * 0.5,
            Color::rgb(0xffffff, 0.85 * self.flash.value),
        );
        list.pop_opacity();
        // ---- bottom row: the prompt when ready, and the hints ----
        if ready > 0.0 {
            list.push_opacity(ready * (0.6 + 0.4 * breathe(self.clock, 2.4)));
            let mut x = MARGIN;
            let cy = 1010.0 + 10.0 * (1.0 - ready);
            x += text(
                list,
                &fonts.semibold,
                "Press",
                x,
                cy + 10.0,
                28.0,
                INK,
                Align::Left,
                0.0,
            ) + 14.0;
            draw_button(list, fonts, &style, self.confirm_button(), x, cy, 40.0);
            x += button_width(self.confirm_button(), 40.0) + 14.0;
            text(
                list,
                &fonts.semibold,
                "to continue",
                x,
                cy + 10.0,
                28.0,
                INK,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        list.push_opacity(stagger(t, 4, 0.08, 0.6));
        let hints = [
            Hint {
                button: Button::Dpad,
                label: "Tips",
                ..Hint::default()
            },
            Hint {
                button: self.back_button(),
                label: "Cancel",
                ..Hint::default()
            },
        ];
        draw_hints(
            list,
            fonts,
            &style,
            &hints,
            2,
            RIGHT,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }

    /// A dark pill for HUD pieces, sized by the caller.
    fn hud_pill(list: &DrawList, r: Rect) {
        list.shadow(
            Rect::new(r.x, r.y + 8.0, r.w, r.h),
            r.h * 0.5,
            24.0,
            Color::rgb(0x000000, 0.35),
        );
        list.rounded_rect(r, r.h * 0.5, NIGHT.with_alpha(0.62));
        list.bordered_rect(r, r.h * 0.5, CLEAR, 1.5, INK.with_alpha(0.16));
    }

    fn draw_game(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.age(Screen::Game).max(0.0);
        let profile = &PROFILES[self.profile as usize];
        let style = GlyphStyle::dark();
        // The area's name card: arrives once, stays a few seconds, leaves.
        let card = cubic_out((t - 0.3) / 0.8) * (1.0 - smoothstep((t - 5.0) / 1.0));
        if card > 0.01 {
            let rise = if reduced {
                0.0
            } else {
                18.0 * (1.0 - cubic_out((t - 0.3) / 0.8))
            };
            list.push_opacity(card);
            text(
                list,
                &fonts.semibold,
                &upper(profile.chapter),
                CENTRE_X + 3.0,
                250.0 + rise,
                20.0,
                self.game.accent,
                Align::Center,
                6.0,
            );
            text(
                list,
                &fonts.display,
                profile.area,
                CENTRE_X,
                330.0 + rise,
                72.0,
                INK,
                Align::Center,
                0.0,
            );
            let rule = 220.0 * quint_out((t - 0.5) / 0.9);
            list.gradient_rect_h(
                Rect::new(CENTRE_X - rule, 362.0 + rise, rule, 2.0),
                1.0,
                CLEAR,
                INK.with_alpha(0.7),
            );
            list.gradient_rect_h(
                Rect::new(CENTRE_X, 362.0 + rise, rule, 2.0),
                1.0,
                INK.with_alpha(0.7),
                CLEAR,
            );
            list.pop_opacity();
        }
        // "Progress saved": the toast that tells the player the hand-over
        // from the loader really finished.
        let toast =
            cubic_out((t - SAVED_AT) / 0.4) * (1.0 - smoothstep((t - SAVED_AT - 3.0) / 0.5));
        if toast > 0.01 {
            let w = 72.0 + fonts.semibold.measure("Progress saved", 22.0, 0.0);
            let pill = Rect::new(
                RIGHT - w + (if reduced { 0.0 } else { 30.0 * (1.0 - toast) }),
                76.0,
                w,
                52.0,
            );
            list.push_opacity(toast);
            Self::hud_pill(list, pill);
            check_mark(
                list,
                pill.x + 30.0,
                pill.cy(),
                18.0 * back_out((t - SAVED_AT) / 0.5),
                3.0,
                self.game.accent,
            );
            text(
                list,
                &fonts.semibold,
                "Progress saved",
                pill.x + 52.0,
                pill.cy() + 8.0,
                22.0,
                INK,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        // The HUD hint: one pill, one sentence, one glyph.
        let in_ = stagger(t, 2, 0.1, 0.6);
        let said = fonts.semibold.measure("You are in.", 24.0, 0.0);
        let glyph = button_width(Button::Options, 36.0);
        let action = fonts.regular.measure("Back to title", 24.0, 0.0);
        let pill = Rect::new(
            MARGIN,
            976.0 + 20.0 * (1.0 - in_),
            28.0 + said + 22.0 + glyph + 12.0 + action + 28.0,
            60.0,
        );
        list.push_opacity(in_);
        Self::hud_pill(list, pill);
        let mut x = pill.x + 28.0;
        text(
            list,
            &fonts.semibold,
            "You are in.",
            x,
            pill.cy() + 8.5,
            24.0,
            INK,
            Align::Left,
            0.0,
        );
        x += said + 22.0;
        draw_button(list, fonts, &style, Button::Options, x, pill.cy(), 36.0);
        x += glyph + 12.0;
        text(
            list,
            &fonts.regular,
            "Back to title",
            x,
            pill.cy() + 8.5,
            24.0,
            INK.with_alpha(0.85),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }
}

impl Concept for Boot {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "boot",
            name: "Launch Sequence",
            tagline: "Before the menu: studio splash, title, profiles and an honest loading screen",
            source: "src/concepts/boot.rs",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0xffd166, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    // The sequence starts again from the splash; the chosen profile stays.
    fn enter(&mut self) {
        let value = Screen::Splash;
        self.from = value;
        self.screen = value;
        self.move_ = Move::None;
        self.transition = Timer::default();
        self.age[Self::index(Screen::Splash)] = 0.0;
        for piece in &mut self.piece {
            piece.snap(0.0);
        }
        self.welcomed = false;
        self.locked = false;
        self.lock.value = 0.0;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        self.clock += dt;
        if !reduced {
            self.drift += dt;
        }
        self.age[Self::index(self.screen)] += dt;
        self.transition.update(dt);
        // Input always belongs to the screen that is arriving: a press is
        // never held back until a move has finished. The one exception is a
        // screen still hidden behind black (its age is negative until the
        // cover lifts): a press there would answer something nobody has seen.
        match self.screen {
            Screen::Splash => {
                self.update_splash(input, feedback);
            }
            Screen::Title => {
                if any_button(input) && self.age(Screen::Title) >= 0.0 {
                    feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                    self.go(Screen::Profiles, Move::Slide, 0.5);
                }
            }
            Screen::Profiles => {
                self.update_profiles(input, feedback);
            }
            Screen::Loading => {
                self.update_loading(input, dt, feedback);
            }
            Screen::Game => {
                self.update_game(input, feedback);
            }
        }
        // ---- animation state ----
        for i in 0..PIECES {
            let start = PIECE_START + PIECE_STEP * i as f32;
            if reduced {
                self.piece[i as usize].snap(1.0);
            } else {
                self.piece[i as usize].target = if self.age(Screen::Splash) >= start {
                    1.0
                } else {
                    0.0
                };
                self.piece[i as usize].update(dt, 13.0, 0.62);
            }
        }
        self.lock.update(dt, 3.5);
        let below = self.screen == Screen::Profiles || self.screen == Screen::Loading;
        self.camera.target = if below { CAMERA_DROP } else { 0.0 };
        self.camera.update(dt, if reduced { 40.0 } else { 3.2 });
        for i in 0..CARDS {
            self.grow[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
            self.grow[i as usize].update(dt, if reduced { 40.0 } else { 14.0 });
        }
        self.ring.target(Self::focus_rect(self.focus));
        self.ring.update(dt, 18.0);
        self.tint
            .target(Color::rgb(PROFILES[self.focus as usize].colour, 1.0));
        self.tint.update(dt, 8.0);
        self.nudge.update(dt, 9.0);
        self.bar.update(dt, 12.0);
        self.flash.update(dt, 2.6);
        self.deny.update(dt, 9.0);
        self.stage_fade.update(dt);
        self.tip_fade.update(dt);
        self.spinner.update(dt, 8.0);
        for i in 0..TIPS {
            self.dot[i as usize].target = if i == self.tip { 1.0 } else { 0.0 };
            self.dot[i as usize].update(dt, 16.0);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let reduced = self.context.settings.get().reduced_motion;
        let moving = self.transition.running;
        let t = if moving {
            self.transition.progress()
        } else {
            1.0
        };
        let mut move_ = if moving { self.move_ } else { Move::None };
        if reduced && move_ == Move::Iris {
            move_ = Move::Black;
        }
        // Black and iris moves hide the screen at their midpoint; that is
        // where the backdrop (there is only one per frame) changes hands.
        let covered = move_ == Move::Black || move_ == Move::Iris;
        let behind = if covered && t < 0.5 {
            self.from
        } else {
            self.screen
        };
        self.set_backdrop(frame, behind, moving && !covered);
        let list = &frame.scene;
        let full = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
        let travel = if reduced { 0.0 } else { 1.0 }; // plain fades under reduced motion
        match move_ {
            Move::None => {
                self.draw_screen(list, self.screen, 1.0, 1.0, 0.0);
            }
            Move::Black => {
                self.draw_screen(list, behind, 1.0, 1.0, 0.0);
                let cover = if t < 0.5 {
                    smoothstep(t * 2.0)
                } else {
                    1.0 - smoothstep((t - 0.5) * 2.0)
                };
                list.rounded_rect(full, 0.0, NIGHT.with_alpha(cover));
            }
            Move::Iris => {
                self.draw_screen(list, behind, 1.0, 1.0, 0.0);
                // One very thick ring is a screen of black with a round hole.
                let open = if t < 0.5 {
                    1.0 - cubic_in_out(t / 0.42)
                } else {
                    cubic_in_out((t - 0.5) * 2.0)
                };
                let hole = IRIS_RADIUS * open;
                list.ring(CENTRE_X, CENTRE_Y, IRIS_RADIUS, IRIS_RADIUS - hole, NIGHT);
                if hole > 6.0 {
                    list.ring(
                        CENTRE_X,
                        CENTRE_Y,
                        hole + 4.0,
                        4.0,
                        self.game.accent.with_alpha(0.55 * (1.0 - open)),
                    );
                }
            }
            Move::Slide => {
                // Down to the profiles, back up to the title; the old screen
                // leaves faster than the new one arrives.
                let direction = if self.screen == Screen::Profiles {
                    1.0
                } else {
                    -1.0
                };
                self.draw_screen(
                    list,
                    self.from,
                    1.0 - smoothstep(t * 1.8),
                    1.0,
                    -120.0 * direction * travel * cubic_in(t),
                );
                let arrive = clamp01((t - 0.15) / 0.85);
                self.draw_screen(
                    list,
                    self.screen,
                    smoothstep(arrive),
                    1.0,
                    140.0 * direction * travel * (1.0 - quint_out(arrive)),
                );
            }
            Move::Zoom => {
                // Into the loading screen the cards fly past the camera and the
                // artwork settles from behind them; cancelling plays it backwards.
                let direction = if self.screen == Screen::Loading {
                    1.0
                } else {
                    -1.0
                };
                self.draw_screen(
                    list,
                    self.from,
                    1.0 - smoothstep(t * 1.6),
                    1.0 + 0.1 * direction * travel * cubic_in(t),
                    0.0,
                );
                self.draw_screen(
                    list,
                    self.screen,
                    smoothstep(t),
                    1.0 - 0.07 * direction * travel * (1.0 - quint_out(t)),
                    0.0,
                );
            }
        }
        frame.post.mode = BackdropMode::Vignette;
        frame.post.colors[0] = NIGHT;
        frame.post.params[0] = 0.45;
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_boot(context: &Context) -> Box<dyn Concept> {
    Box::new(Boot::new(context))
}
