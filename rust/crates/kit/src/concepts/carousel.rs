// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Cover Wheel": a carousel of covers you can spin.
//!
//! The whole collection stands in one row on a dark, reflecting floor. The
//! carousel is not a list with an index: it is a wheel with a position and a
//! velocity, and everything on screen is drawn from that one number. What
//! makes it feel finished:
//!
//!   - the left stick scrubs the wheel, releasing it lets it coast on its own
//!     inertia, and a spring then pulls it onto the nearest cover; the D-pad
//!     and the triggers only move the spring's target, so every way of moving
//!     blends into every other;
//!   - depth without 3D: a cover's place, size and brightness are smooth
//!     functions of its distance from the wheel position, and covers are drawn
//!     far to near so the near ones overlap the far ones;
//!   - each cover is mirrored in the floor: the same texture with its v range
//!     reversed, squashed, darkened and veiled by a gradient of the floor's
//!     own colour;
//!   - the two ends are rubber: scrubbing into one stretches a little, coasting
//!     into one bounces back, and pressing against one gives a soft refusal;
//!   - the caption follows the wheel but only shows once it settles, so fast
//!     scrubbing blurs past titles instead of strobing them;
//!   - Cross lifts the centred cover out of the row toward the player while
//!     the rest slide away, and a frosted panel with its details fades in.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in_out, cubic_out, lerp, ping, smoothstep, stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_button, draw_hints};
use crate::ui::motion::{Pulse, SpringColor, breathe};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
/// what every dark tone is mixed toward
const NIGHT: Color = Color::rgb(0x030408, 1.0);
/// text on white buttons
const INK: Color = Color::rgb(0x0b0d16, 1.0);
const GOLD: Color = Color::rgb(0xffd166, 1.0);
const CENTRE_X: f32 = 960.0;
/// size of the centred cover
const COVER: f32 = 440.0;
/// its corner radius; scales with the cover
const RADIUS: f32 = 28.0;
/// the floor line under the centred cover
const BASE_Y: f32 = 592.0;
/// far covers stand closer to this height
const VANISH_Y: f32 = 516.0;
/// x = A * (1 - exp(-k |d|)) + B * |d|: the first
const SPREAD_A: f32 = 560.0;
///   step is wide, later ones crowd together
const SPREAD_K: f32 = 0.95;
const SPREAD_B: f32 = 40.0;
/// size of the farthest covers
const FAR_SCALE: f32 = 0.36;
const SCALE_FALL: f32 = 1.1;
/// brightness of the farthest covers
const FAR_LIGHT: f32 = 0.26;
const LIGHT_FALL: f32 = 0.8;
/// rounds |d| at 0 so size has no sharp peak
const SOFT_ABS: f32 = 0.3;
/// covers farther than this are not drawn
const REACH: f32 = 6.0;
/// the floor is opaque from here down
const FLOOR_Y: f32 = 536.0;
/// ... and fades in over this height
const HORIZON: f32 = 120.0;
/// how much of a cover is mirrored
const REFLECT_PART: f32 = 0.42;
/// the mirror image is a little flatter
const REFLECT_SQUASH: f32 = 0.8;
/// and much darker
const REFLECT_LIGHT: f32 = 0.3;
/// veil opacity right under the cover
const REFLECT_HAZE: f32 = 0.18;
const START: i32 = 3;
/// L2 / R2
const JUMP: i32 = 5;
/// below this the stick does not scrub
const STICK_DEAD: f32 = 0.12;
/// covers per second at full deflection
const SCRUB_SPEED: f32 = 11.0;
/// how quickly the wheel takes the stick's speed
const SCRUB_RESPONSE: f32 = 5.0;
/// coasting: speed decays by e every 1/1.8 s
const FRICTION: f32 = 1.8;
/// below this a coasting wheel is caught
const SNAP_SPEED: f32 = 1.4;
/// ... on the cover it would reach in this time
const SNAP_LOOK: f32 = 0.18;
const SNAP_OMEGA: f32 = 13.0;
/// a touch under critical: weight, not wobble
const SNAP_DAMPING: f32 = 0.8;
/// how far a held stick stretches past an end
const RUBBER: f32 = 0.3;
const RUBBER_RATE: f32 = 12.0;
/// speed given to the wheel by a refused press
const REFUSE_KICK: f32 = 3.2;
/// a coasting wheel hits an end no faster
const MAX_END_SPEED: f32 = 8.0;
/// this far past an end counts as hitting it
const END_SLACK: f32 = 0.02;
/// at most about twelve ticks a second
const TICK_INTERVAL: f32 = 0.085;
const HEADER_Y: f32 = 94.0;
const TITLE_Y: f32 = 808.0;
const META_Y: f32 = 856.0;
const BAR_X: f32 = 560.0;
const BAR_W: f32 = 800.0;
const BAR_Y: f32 = 918.0;
/// faster than this the caption starts to hide
const CALM_FROM: f32 = 5.5;
const CALM_SPAN: f32 = 2.5;
const OPEN_RECT: Rect = Rect::new(176.0, 250.0, 520.0, 520.0);
const PANEL: Rect = Rect::new(760.0, 210.0, 1064.0, 600.0);
const PANEL_RADIUS: f32 = 40.0;
const PANEL_PAD: f32 = 56.0;
/// how far the other covers move away
const OPEN_SLIDE: f32 = 520.0;
static TECHNIQUES: [&str; 6] = [
    "A wheel with position and velocity: stick scrubbing, inertia, spring snap to a cover",
    "Depth without 3D: place, size and light from distance; covers drawn far to near",
    "Floor reflections: the cover texture with reversed v, squashed and veiled by a gradient",
    "Rubber-band ends: stretch while scrubbing, bounce when coasting, soft refusal on a press",
    "A caption that waits for the wheel to settle, so fast scrubbing never strobes text",
    "The centred cover lifts out of the row beside a frosted details panel (Frame::glass)",
];
static TOUR: [TourStep; 11] = [
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.85,
        press: 0,
        nav: Direction::None,
        capture: "scrub",
        stick_x: 1.0,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.2,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "settled",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.1,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "details",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: 0,
        nav: Direction::None,
        capture: "end",
        stick_x: 1.0,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
];
/// How the wheel is being driven right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Drive {
    /// a spring pulls it onto target_
    #[default]
    Snap,
    /// the stick sets its speed
    Scrub,
    /// nothing touches it: friction only
    Coast,
}

/// Where one cover is drawn.
#[derive(Clone, Copy)]
struct Pose {
    rect: Rect,
    /// brightness of the artwork
    light: f32,
    alpha: f32,
    /// strength of its mirror image
    reflect: f32,
}

impl Pose {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        rect: Rect::DEFAULT,
        light: 1.0,
        alpha: 1.0,
        reflect: 1.0,
    };
}

impl Default for Pose {
    fn default() -> Self {
        Self::DEFAULT
    }
}

struct CoverFlow {
    context: Context,
    count: i32,
    favorite: Vec<bool>,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// The wheel. value is the position in covers (3.5 is half-way between the
    /// fourth and fifth), velocity is covers per second. In Drive::snap it is
    /// a spring toward target_; otherwise update() moves it directly.
    wheel: Bounce,
    drive: Drive,
    target: i32,
    /// the stick's deflection while scrubbing
    stick: f32,
    /// the cover nearest the position, as last announced
    centre: i32,
    /// the current movement already had its sound
    quiet: bool,
    /// the wheel is past an end (refuse once)
    against_end: bool,
    /// seconds until the next tick may play
    tick_wait: f32,
    /// 1 while the wheel is slow enough to read a caption
    calm: Spring,
    palette: [SpringColor; 5],
    star: Pulse,
    open: bool,
    /// the cover the details belong to
    opened: i32,
    /// 0 in the row, 1 lifted beside the panel
    lift: Spring,
    launch: Timer,
}

impl CoverFlow {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            count: context.catalog.size() as i32,
            favorite: Vec::new(),
            age: 0.0,
            clock: 0.0,
            wheel: Bounce::default(),
            drive: Drive::Snap,
            target: 0,
            stick: 0.0,
            centre: 0,
            quiet: true,
            against_end: false,
            tick_wait: 0.0,
            calm: Spring::default(),
            palette: [SpringColor::DEFAULT; 5],
            star: Pulse::default(),
            open: false,
            opened: 0,
            lift: Spring::default(),
            launch: Timer::default(),
        };
        this.favorite = vec![false; this.count as usize];
        let value = START.min(this.count - 1);
        this.opened = value;
        this.centre = value;
        this.target = value;
        this.wheel.snap(this.target as f32);
        this.calm.snap(1.0);
        this.apply_palette(true);
        this
    }

    fn reduced(&self) -> bool {
        self.context.settings.get().reduced_motion
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(index as usize)
    }

    fn last(&self) -> f32 {
        (self.count - 1) as f32
    }

    /// The cover closest to the wheel position.
    fn nearest(&self) -> i32 {
        (self.wheel.value.round() as i64 as i32)
            .max(0)
            .min(self.count - 1)
    }

    /// The cover the player means: where the wheel is going, or where it is.
    fn current(&self) -> i32 {
        if self.drive == Drive::Snap {
            self.target
        } else {
            self.nearest()
        }
    }

    /// How far the wheel is past an end: negative before the first cover,
    /// positive after the last, zero in between.
    fn beyond(&self) -> f32 {
        if self.wheel.value < 0.0 {
            return self.wheel.value;
        }
        (self.wheel.value - self.last()).max(0.0)
    }

    /// The stick is scrubbing outward from the first or the last cover.
    fn pushing_at_end(&self) -> bool {
        self.drive == Drive::Scrub
            && (self.wheel.value <= 0.0 && self.stick < 0.0
                || self.wheel.value >= self.last() && self.stick > 0.0)
    }

    /// 1 when the wheel rests on a cover, 0 half-way between two. The caption,
    /// the focus ring and the glow all fade with it. A wheel stretched past an
    /// end still counts as resting on the end cover.
    fn settled(&self) -> f32 {
        let inside = self.wheel.value.max(0.0).min(self.last());
        let off = (inside - self.centre as f32).abs();
        1.0 - smoothstep((off - 0.08) / 0.34)
    }

    fn settle_on(&mut self, index: i32) {
        self.target = index.max(0).min(self.count - 1);
        self.drive = Drive::Snap;
    }

    /// The backdrop, the floor and the accents take the centred cover's colours.
    fn apply_palette(&mut self, snap: bool) {
        let it = self.item(self.centre);
        let sky = mix(it.dark, it.mid, 0.3);
        let ground = mix(it.dark, it.mid, 0.12);
        let targets = [
            mix(it.dark, NIGHT, 0.6),
            mix(sky, NIGHT, 0.35),
            it.mid,
            mix(ground, NIGHT, 0.5),
            it.accent,
        ];
        for i in 0_i32..5 {
            if snap {
                self.palette[i as usize].snap(targets[i as usize]);
            } else {
                self.palette[i as usize].target(targets[i as usize]);
            }
        }
    }

    fn update_wheel(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        // The stick also produces nav repeats; while it scrubs, those are not
        // steps. A D-pad press arrives with the stick at rest.
        let scrubbing = input.stick_x.abs() >= STICK_DEAD && !input.focus_lost;
        if scrubbing {
            self.drive = Drive::Scrub;
            self.stick = input.stick_x;
            self.quiet = false;
        } else if self.drive == Drive::Scrub {
            self.release();
        }
        if !scrubbing && (input.nav == Direction::Left || input.nav == Direction::Right) {
            let direction = if input.nav == Direction::Right { 1 } else { -1 };
            if self.move_target(direction) {
                // Left and right sound left and right, and a hair apart in pitch.
                feedback.play(
                    Cue::Focus,
                    1.0 + 0.025 * direction as f32,
                    0.3 * direction as f32,
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(direction, feedback);
            }
        }
        for direction in [-1, 1] {
            if !input.is_pressed(if direction < 0 {
                Action::JumpPrev
            } else {
                Action::JumpNext
            }) {
                continue;
            }
            if self.move_target(direction * JUMP) {
                feedback.play(
                    Cue::Tab,
                    1.0 + 0.06 * direction as f32,
                    0.4 * direction as f32,
                    1.0,
                );
            } else {
                self.refuse(direction, feedback);
            }
        }
        if input.is_pressed(Action::North) {
            self.toggle_favorite(feedback);
        }
        if input.is_pressed(Action::Confirm) {
            self.opened = self.current();
            self.settle_on(self.opened);
            self.quiet = true;
            self.open = true;
            feedback.play(Cue::Open, 1.0, 0.0, 1.0);
        }
    }

    fn update_details(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Confirm) {
            feedback.play(Cue::Launch, 1.0, 0.0, 1.0);
            feedback.rumble(0.7, 0.18);
            self.launch.start(0.9);
        }
        if input.is_pressed(Action::North) {
            self.toggle_favorite(feedback);
        }
        if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.open = false;
        }
    }

    /// Moves the spring's target by `delta` covers, stopping at the ends.
    /// Returns false when it could not move at all.
    fn move_target(&mut self, delta: i32) -> bool {
        let from = self.current();
        let to = (from + delta).max(0).min(self.count - 1);
        if to == from {
            return false;
        }
        self.settle_on(to);
        self.quiet = true; // the press had its own sound: no ticks on the way
        true
    }

    /// The end of the row answers: a quiet cue, a light pulse, and the wheel
    /// is pushed against its stop so the spring shows the bump.
    fn refuse(&mut self, direction: i32, feedback: &mut Feedback) {
        feedback.play(Cue::Error, 1.0, 0.4 * direction as f32, 0.6);
        feedback.rumble(0.25, 0.05);
        self.quiet = true;
        if self.reduced() {
            return;
        }
        self.settle_on(self.current());
        self.wheel.kick(REFUSE_KICK * direction as f32);
    }

    /// The stick was let go.
    fn release(&mut self) {
        if self.beyond() != 0.0 {
            self.settle_on(self.nearest());
        } else if self.reduced() || self.wheel.velocity.abs() < SNAP_SPEED {
            self.catch_wheel();
        } else {
            self.drive = Drive::Coast;
        }
    }

    /// Hands a slow wheel to the spring, aimed at the cover it was heading for.
    /// The velocity is kept, so the hand-over cannot be seen.
    fn catch_wheel(&mut self) {
        self.settle_on((self.wheel.value + self.wheel.velocity * SNAP_LOOK).round() as i64 as i32);
    }

    fn toggle_favorite(&mut self, feedback: &mut Feedback) {
        let index = (if self.open {
            self.opened
        } else {
            self.current()
        }) as usize;
        self.favorite[index] = !self.favorite[index];
        feedback.play(
            if self.favorite[index] {
                Cue::FavoriteOn
            } else {
                Cue::FavoriteOff
            },
            1.0,
            0.0,
            1.0,
        );
        if self.favorite[index] {
            self.star.trigger(1.0);
        }
    }

    /// Advances the wheel by dt according to how it is driven, then reports
    /// what the movement caused: an end reached, a new cover in the centre.
    fn spin(&mut self, dt: f32, feedback: &mut Feedback) {
        match self.drive {
            Drive::Scrub => {
                // A response curve gives fine control near the centre of the stick.
                let push = self.stick.abs().powf(1.6).copysign(self.stick);
                if self.pushing_at_end() {
                    // Rubber: past an end the stick no longer sets a speed, it
                    // sets how far the row is stretched, and the row eases there.
                    let end = if push < 0.0 { 0.0 } else { self.last() };
                    let stretch = end + (if self.reduced() { 0.0 } else { RUBBER * push });
                    self.wheel.value +=
                        (stretch - self.wheel.value) * (1.0 - (-RUBBER_RATE * dt).exp());
                    self.wheel.velocity = 0.0;
                } else {
                    // The wheel is heavy: it takes a moment to reach the stick's speed.
                    self.wheel.velocity += (push * SCRUB_SPEED - self.wheel.velocity)
                        * (1.0 - (-SCRUB_RESPONSE * dt).exp());
                    self.wheel.value += self.wheel.velocity * dt;
                }
            }
            Drive::Coast => {
                self.wheel.velocity *= (-FRICTION * dt).exp();
                self.wheel.value += self.wheel.velocity * dt;
                if self.beyond() != 0.0 {
                    // Ran into an end: the spring takes the remaining speed and
                    // turns it into the bounce.
                    self.wheel.velocity =
                        self.wheel.velocity.max(-MAX_END_SPEED).min(MAX_END_SPEED);
                    self.settle_on(self.nearest());
                } else if self.wheel.velocity.abs() < SNAP_SPEED {
                    self.catch_wheel();
                }
            }
            Drive::Snap => {
                self.wheel.target = self.target as f32;
                self.wheel.update(
                    dt,
                    if self.reduced() { 18.0 } else { SNAP_OMEGA },
                    if self.reduced() { 1.0 } else { SNAP_DAMPING },
                );
            }
        }
        if self.reduced() {
            self.wheel.value = self.wheel.value.max(0.0).min(self.last());
        }
        // Reaching an end by stick or by momentum is refused once per visit.
        // A press that was refused has had its sound already (quiet_), and the
        // last ripples of the spring around an end are not a new visit.
        let at_end = self.beyond().abs() > END_SLACK || self.pushing_at_end();
        if at_end && !self.against_end && !self.quiet {
            let side = if self.wheel.value < self.last() * 0.5 {
                -1.0
            } else {
                1.0
            };
            feedback.play(Cue::Error, 1.0, 0.4 * side, 0.6);
            feedback.rumble(0.25, 0.05);
        }
        self.against_end = at_end;
        let centre = self.nearest();
        if centre != self.centre {
            let direction = if centre > self.centre { 1.0 } else { -1.0 };
            self.centre = centre;
            self.apply_palette(false);
            // Detents: one soft tick per cover that passes the centre, faster
            // spins a little higher, and never more than the ear can separate.
            if !self.quiet && self.tick_wait <= 0.0 {
                let rate = clamp01(self.wheel.velocity.abs() / SCRUB_SPEED);
                feedback.play(Cue::Tick, 0.94 + 0.22 * rate, 0.25 * direction, 0.8);
                self.tick_wait = TICK_INTERVAL;
            }
        }
    }

    /// Everything about one cover follows from d, its distance from the wheel
    /// position: there is no "selected" state to switch, so scrubbing, coasting
    /// and stepping all look right for free.
    fn pose(&self, index: i32) -> Pose {
        let d = index as f32 - self.wheel.value;
        let away = d.abs();
        let side = if d < 0.0 { -1.0 } else { 1.0 };
        let soft = (d * d + SOFT_ABS * SOFT_ABS).sqrt() - SOFT_ABS;
        let lift = clamp01(self.lift.value);
        let mut offset = side * (SPREAD_A * (1.0 - (-away * SPREAD_K).exp()) + SPREAD_B * away);
        let mut scale = FAR_SCALE + (1.0 - FAR_SCALE) * (-soft * SCALE_FALL).exp();
        let mut result = Pose {
            light: FAR_LIGHT + (1.0 - FAR_LIGHT) * (-soft * LIGHT_FALL).exp(),
            alpha: clamp01(REACH - away),
            ..Pose::default()
        };
        // Entrance: the row closes in from both sides, centre first.
        let rank = ((away + 0.5) as i32).min(REACH as i32);
        let in_ = stagger(self.age, rank, 0.055, 0.55);
        result.alpha *= in_;
        if !self.reduced() {
            offset *= 1.0 + 0.3 * (1.0 - in_);
            scale *= 0.92 + 0.08 * in_;
        }
        // While a cover is open the others make room and fade.
        if index != self.opened {
            offset += side * OPEN_SLIDE * cubic_in_out(lift);
            result.alpha *= 1.0 - lift;
        }
        // Bases rise toward the vanishing height as covers shrink, so the row
        // stands on a floor that recedes instead of hanging from a line.
        let size = COVER * scale;
        let base = VANISH_Y + (BASE_Y - VANISH_Y) * scale;
        result.rect = Rect::new(CENTRE_X + offset - size * 0.5, base - size, size, size);
        if index == self.opened && lift > 0.0 {
            let t = cubic_in_out(lift);
            let mut open = OPEN_RECT;
            if self.launch.running && !self.reduced() {
                open = open.inset(-14.0 * ping(cubic_out(self.launch.progress())));
            }
            result.rect = Rect::new(
                lerp(result.rect.x, open.x, t),
                lerp(result.rect.y, open.y, t),
                lerp(result.rect.w, open.w, t),
                lerp(result.rect.h, open.h, t),
            );
            result.light = lerp(result.light, 1.0, t);
            // It left the floor: its mirror image goes first.
            result.reflect = 1.0 - clamp01(lift * 3.0);
        }
        result
    }

    /// The floor's colour at a height: the reflections are veiled with it.
    fn floor_at(&self, y: f32) -> Color {
        let t = clamp01((y - FLOOR_Y) / (VIRTUAL_HEIGHT - FLOOR_Y));
        mix(self.palette[3].value(1.0), NIGHT, t)
    }

    fn draw_floor(&self, list: &DrawList) {
        let top = self.floor_at(FLOOR_Y);
        list.gradient_rect(
            Rect::new(0.0, FLOOR_Y - HORIZON, VIRTUAL_WIDTH, HORIZON),
            0.0,
            top.with_alpha(0.0),
            top,
        );
        list.gradient_rect(
            Rect::new(0.0, FLOOR_Y, VIRTUAL_WIDTH, VIRTUAL_HEIGHT - FLOOR_Y),
            0.0,
            top,
            self.floor_at(VIRTUAL_HEIGHT),
        );
    }

    fn draw_header(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.05, 0.5);
        let words = format!("YOUR COLLECTION  ·  {} TITLES", self.count);
        text(
            list,
            &fonts.semibold,
            &words,
            CENTRE_X,
            HEADER_Y - 10.0 * (1.0 - in_),
            18.0,
            WHITE.with_alpha(0.6 * in_),
            Align::Center,
            4.0,
        );
    }

    /// One cover with its mirror image, shadow, glow and star. `focus` is how
    /// much of the centre's light it gets.
    fn draw_cover(&self, list: &DrawList, index: i32, p: Pose, focus: f32) {
        if p.alpha <= 0.01 {
            return;
        }
        let it = self.item(index);
        let r = p.rect;
        let k = r.w / COVER;
        let radius = RADIUS * k;
        list.push_opacity(p.alpha);
        if p.reflect > 0.01 {
            // The mirror image: the lower part of the artwork with its v range
            // running the other way (a canvas texture's top row is v = 1, so
            // 0 -> part puts the cover's bottom edge at the top). It is drawn
            // opaque and dark so overlapping reflections hide each other like
            // the covers do, then veiled with the floor's own gradient until
            // nothing is left.
            let mirror = Rect::new(
                r.x,
                r.y + r.h + 3.0 * k,
                r.w,
                r.h * REFLECT_PART * REFLECT_SQUASH,
            );
            let light = p.light * REFLECT_LIGHT;
            list.image(
                it.cover,
                mirror,
                Rect::new(0.0, 0.0, 1.0, REFLECT_PART),
                Color::new(light, light, light, 1.0),
                radius,
            );
            let veil = Rect::new(mirror.x - 1.0, mirror.y, mirror.w + 2.0, mirror.h + 2.0);
            let haze = 1.0 - p.reflect * (1.0 - REFLECT_HAZE);
            list.gradient_rect(
                veil,
                0.0,
                self.floor_at(veil.y).with_alpha(haze),
                self.floor_at(veil.y + veil.h),
            );
        }
        // The shadow separates overlapping covers and grounds each one.
        let height = 1.0 - p.reflect; // 0 on the floor, 1 lifted
        list.shadow(
            Rect::new(r.x, r.y + (14.0 + 16.0 * height) * k, r.w, r.h),
            radius,
            (30.0 + 20.0 * height) * k,
            BLACK.with_alpha(0.55),
        );
        if focus > 0.01 {
            let breath = if self.reduced() {
                0.5
            } else {
                breathe(self.clock, 2.4)
            };
            list.glow(
                r.inset(24.0),
                radius,
                80.0,
                it.accent.with_alpha((0.24 + 0.1 * breath) * focus),
            );
        }
        list.image(
            it.cover,
            r,
            CANVAS_UV,
            Color::new(p.light, p.light, p.light, 1.0),
            radius,
        );
        list.bordered_rect(r, radius, CLEAR, 1.5, WHITE.with_alpha(0.16 * p.light));
        if self.favorite[index as usize] {
            // A badge on the corner; it pops when it is given.
            let fresh = index
                == (if self.open {
                    self.opened
                } else {
                    self.current()
                });
            let pop = if fresh { self.star.value } else { 0.0 };
            let cx = r.x + r.w - 40.0 * k;
            let cy = r.y + 40.0 * k;
            list.circle(cx, cy, (24.0 + 6.0 * pop) * k, INK.with_alpha(0.72));
            list.star(cx, cy, (14.0 + 9.0 * pop) * k, mix(INK, GOLD, p.light), 0.0);
        }
        list.pop_opacity();
    }

    fn draw_row(&self, list: &DrawList, lift: f32) {
        // Far covers first, so nearer ones overlap them.
        #[derive(Clone, Copy, Default)]
        struct Entry {
            index: i32,
            away: f32,
        }

        impl Entry {
            /// The values it starts with.
            const DEFAULT: Self = Self {
                index: 0,
                away: 0.0,
            };
        }

        let mut order = [Entry::DEFAULT; 15];
        let mut entries: i32 = 0;
        let first = ((self.wheel.value - REACH).floor() as i32).max(0);
        let end = (self.count - 1).min((self.wheel.value + REACH).ceil() as i32);
        {
            let mut i = first;
            while i <= end && entries < order.len() as i32 {
                order[({
                    let before = entries;
                    entries += 1;
                    before
                }) as usize] = Entry {
                    index: i,
                    away: (i as f32 - self.wheel.value).abs(),
                };
                i += 1;
            }
        }
        order[..entries as usize].sort_by(|a, b| b.away.total_cmp(&a.away));
        // The centre's light and ring wait, like the caption, for a slow wheel.
        let focus = self.settled() * self.calm.value * (1.0 - lift);
        for i in 0..entries {
            let index = order[i as usize].index;
            if index == self.opened && lift > 0.01 {
                continue;
            } // drawn above the scrim
            self.draw_cover(
                list,
                index,
                self.pose(index),
                if index == self.centre { focus } else { 0.0 },
            );
        }
        if focus <= 0.01 {
            return;
        }
        let centre = self.pose(self.centre);
        let in_ = stagger(self.age, 0, 0.055, 0.55);
        // The focus ring: it belongs to the centre of the row, and appears on
        // whichever cover comes to rest there.
        list.bordered_rect(
            centre.rect.inset(-7.0),
            RADIUS + 7.0,
            CLEAR,
            3.0,
            WHITE.with_alpha(0.95 * focus * in_),
        );
    }

    /// Five stars filled up to `rating`; the partial one is a clipped full star.
    fn draw_stars(
        list: &DrawList,
        x: f32,
        cy: f32,
        rating: f32,
        radius: f32,
        pitch: f32,
        alpha: f32,
    ) {
        for i in 0_i32..5 {
            let cx = x + radius + i as f32 * pitch;
            let fill = clamp01(rating - i as f32);
            list.star(cx, cy, radius, WHITE.with_alpha(0.2 * alpha), 0.0);
            if fill >= 0.99 {
                list.star(cx, cy, radius, GOLD.with_alpha(alpha), 0.0);
            } else if fill > 0.01 {
                list.push_clip(Rect::new(
                    cx - radius,
                    cy - radius,
                    2.0 * radius * fill,
                    2.0 * radius,
                ));
                list.star(cx, cy, radius, GOLD.with_alpha(alpha), 0.0);
                list.pop_clip();
            }
        }
    }

    /// Title and facts of the centred cover. There is one caption, always for
    /// the nearest cover; it is opaque only while the wheel rests, so passing
    /// titles fade through instead of flickering.
    fn draw_caption(&self, list: &DrawList, lift: f32) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 5, 0.08, 0.5);
        let shown = in_ * (1.0 - clamp01(lift * 2.5));
        // During a fast spin a counter takes the caption's place: digits in a
        // monospaced face can change every frame without flickering.
        let blur = shown * (1.0 - self.calm.value);
        if blur > 0.01 {
            let mut place = format!("{:02}", self.centre + 1);
            text(
                list,
                &fonts.mono,
                &place,
                CENTRE_X,
                TITLE_Y,
                64.0,
                WHITE.with_alpha(0.5 * blur),
                Align::Center,
                0.0,
            );
            place = format!("OF {}", self.count);
            text(
                list,
                &fonts.semibold,
                &place,
                CENTRE_X,
                META_Y - 4.0,
                18.0,
                WHITE.with_alpha(0.4 * blur),
                Align::Center,
                4.0,
            );
        }
        let alpha = shown * self.settled() * self.calm.value;
        if alpha <= 0.01 {
            return;
        }
        let it = self.item(self.centre);
        // The caption belongs to its cover: it stays under it, so a step
        // carries the old title out one side as the new one arrives from the
        // other, and a row stretched past its end takes its caption along.
        let x = if self.reduced() {
            CENTRE_X
        } else {
            self.pose(self.centre).rect.cx()
        };
        let rise = if self.reduced() {
            0.0
        } else {
            14.0 * (1.0 - in_)
        };
        list.push_opacity(alpha);
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.title, 64.0, 1200.0, 0.0),
            x,
            TITLE_Y + rise,
            64.0,
            WHITE,
            Align::Center,
            0.0,
        );
        // Genre, year and studio, then the rating, centred as one line.
        let words = format!("{}  ·  {}  ·  {}", it.genre, it.year, it.studio);
        let score = format!("{:.1}", it.rating);
        const STAR: f32 = 11.0;
        const STAR_PITCH: f32 = 27.0;
        let facts = fonts.regular.measure(&words, 26.0, 0.0);
        let stars = 4.0 * STAR_PITCH + 2.0 * STAR;
        let total = facts + 36.0 + stars + 14.0 + fonts.semibold.measure(&score, 26.0, 0.0);
        let mut cursor = x - total * 0.5;
        text(
            list,
            &fonts.regular,
            &words,
            cursor,
            META_Y + rise,
            26.0,
            WHITE.with_alpha(0.74),
            Align::Left,
            0.0,
        );
        cursor += facts + 36.0;
        Self::draw_stars(
            list,
            cursor,
            META_Y + rise - 9.0,
            it.rating,
            STAR,
            STAR_PITCH,
            alpha,
        );
        cursor += stars + 14.0;
        text(
            list,
            &fonts.semibold,
            &score,
            cursor,
            META_Y + rise,
            26.0,
            WHITE,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// Where the wheel is within the collection. The thumb is drawn from the
    /// same position as the covers, so it shows the coasting and the stretch.
    fn draw_scrub_bar(&self, list: &DrawList, lift: f32) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 7, 0.08, 0.5);
        list.push_opacity(in_ * (1.0 - clamp01(lift * 2.5)));
        list.rounded_rect(
            Rect::new(BAR_X, BAR_Y - 2.0, BAR_W, 4.0),
            2.0,
            WHITE.with_alpha(0.14),
        );
        for i in 0..self.count {
            let x = BAR_X + BAR_W * i as f32 / self.last();
            if self.favorite[i as usize] {
                list.circle(x, BAR_Y, 4.5, GOLD);
            } else {
                list.circle(x, BAR_Y, 2.5, WHITE.with_alpha(0.36));
            }
        }
        // Past an end the thumb is squeezed against it instead of leaving.
        let over = self.beyond();
        let squeeze = 1.0 - (over.abs() * 1.5).min(0.55);
        let width = 44.0 * squeeze;
        let at = BAR_X + BAR_W * clamp01(self.wheel.value / self.last());
        let mut left = at - width * 0.5;
        if over < 0.0 {
            left = at - 22.0;
        } else if over > 0.0 {
            left = at + 22.0 - width;
        }
        let thumb = Rect::new(left, BAR_Y - 8.0, width, 16.0);
        let accent = self.palette[4].value(1.0);
        list.glow(thumb, 8.0, 16.0, accent.with_alpha(0.45));
        list.rounded_rect(thumb, 8.0, mix(accent, WHITE, 0.35));
        // The place in numbers; during a fast spin the large counter says it.
        let mut words = format!("{:02}", self.centre + 1);
        text(
            list,
            &fonts.mono,
            &words,
            BAR_X - 30.0,
            BAR_Y + 8.0,
            22.0,
            WHITE.with_alpha(0.9 * self.calm.value),
            Align::Right,
            0.0,
        );
        words = format!("{:02}", self.count);
        text(
            list,
            &fonts.mono,
            &words,
            BAR_X + BAR_W + 30.0,
            BAR_Y + 8.0,
            22.0,
            WHITE.with_alpha(0.5 * self.calm.value),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_details(&self, list: &DrawList, glass: u32, lift: f32) {
        let fonts = &self.context.fonts;
        let it = self.item(self.opened);
        let mut words;
        // The panel waits until the cover has moved out of its way, and on
        // the way back it is gone before the cover returns.
        let appear_panel = clamp01((lift - 0.45) / 0.5);
        let mut panel = PANEL;
        if !self.reduced() {
            panel.x += 80.0 * (1.0 - cubic_out(appear_panel));
        }
        list.push_opacity(appear_panel);
        list.shadow(
            Rect::new(panel.x, panel.y + 22.0, panel.w, panel.h),
            PANEL_RADIUS,
            60.0,
            BLACK.with_alpha(0.5),
        );
        // Frosted panel: the blurred screen, a tint in the cover's own dark
        // tone, then a hairline of light.
        list.glass(glass, panel, PANEL_RADIUS, WHITE);
        let tint = mix(mix(it.dark, it.mid, 0.18), INK, 0.35);
        list.rounded_rect(panel, PANEL_RADIUS, tint.with_alpha(0.64));
        list.bordered_rect(panel, PANEL_RADIUS, CLEAR, 1.5, WHITE.with_alpha(0.2));
        let x = panel.x + PANEL_PAD;
        let width = panel.w - 2.0 * PANEL_PAD;
        text(
            list,
            &fonts.semibold,
            &upper(it.genre),
            x,
            panel.y + 84.0,
            20.0,
            it.accent,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.title, 60.0, width, 0.0),
            x - 2.0,
            panel.y + 152.0,
            60.0,
            WHITE,
            Align::Left,
            0.0,
        );
        words = format!("{}  ·  {}", it.year, it.studio);
        text(
            list,
            &fonts.regular,
            &words,
            x,
            panel.y + 198.0,
            26.0,
            WHITE.with_alpha(0.72),
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            panel.y + 254.0,
            26.0,
            width,
            38.0,
            WHITE.with_alpha(0.88),
            2,
            Align::Left,
        );
        // Four facts, arriving one after the other once the panel is there.
        const TILE_GAP: f32 = 16.0;
        let tile_w = (width - 3.0 * TILE_GAP) / 4.0;
        let labels = ["RATING", "PLAYED", "PLAYERS", "STORY"];
        for i in 0_i32..4 {
            let appear = stagger(appear_panel, i, 0.1, 0.6);
            let tile = Rect::new(
                x + i as f32 * (tile_w + TILE_GAP),
                panel.y
                    + 334.0
                    + (if self.reduced() {
                        0.0
                    } else {
                        22.0 * (1.0 - appear)
                    }),
                tile_w,
                116.0,
            );
            list.push_opacity(appear);
            list.rounded_rect(tile, 22.0, WHITE.with_alpha(0.08));
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                tile.x + 22.0,
                tile.y + 36.0,
                15.0,
                WHITE.with_alpha(0.55),
                Align::Left,
                3.0,
            );
            match i {
                0 => {
                    words = format!("{:.1}", it.rating);
                    Self::draw_stars(
                        list,
                        tile.x + 96.0,
                        tile.y + 73.0,
                        it.rating,
                        8.0,
                        19.0,
                        appear,
                    );
                }
                1 => {
                    words = if it.hours > 0 {
                        format!("{} h", it.hours)
                    } else {
                        String::from("New")
                    };
                }
                2 => {
                    words = if it.players > 1 {
                        format!("1–{}", it.players)
                    } else {
                        String::from("1")
                    };
                }
                _ => {
                    words = format!("{}%", (it.progress * 100.0 + 0.5) as i32);
                    let bar = Rect::new(tile.x + 22.0, tile.y + 98.0, tile.w - 44.0, 4.0);
                    list.rounded_rect(bar, 2.0, WHITE.with_alpha(0.16));
                    if it.progress > 0.0 {
                        list.rounded_rect(
                            Rect::new(bar.x, bar.y, (bar.w * it.progress * appear).max(4.0), 4.0),
                            2.0,
                            it.accent,
                        );
                    }
                }
            }
            text(
                list,
                &fonts.semibold,
                &words,
                tile.x + 22.0,
                tile.y + 86.0,
                36.0,
                WHITE,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        // The one focused thing on the panel: the Play button, lit in the
        // cover's accent. It swells when pressed.
        let press = if self.launch.running {
            ping(self.launch.progress())
        } else {
            0.0
        };
        let breath = if self.reduced() {
            0.5
        } else {
            breathe(self.clock, 2.4)
        };
        let play = Rect::new(x, panel.y + 478.0, 250.0, 68.0).inset(if self.reduced() {
            0.0
        } else {
            -4.0 * press
        });
        list.glow(
            play,
            34.0,
            22.0,
            it.accent.with_alpha(0.3 + 0.2 * breath + 0.4 * press),
        );
        list.rounded_rect(play, 34.0, WHITE);
        draw_button(
            list,
            fonts,
            &GlyphStyle::light(),
            Button::Cross,
            play.x + 24.0,
            play.cy(),
            34.0,
        );
        let verb = if self.launch.running {
            "Starting …"
        } else if it.progress > 0.0 {
            "Resume"
        } else {
            "Play"
        };
        text(
            list,
            &fonts.semibold,
            verb,
            play.x + 74.0,
            play.cy() + 10.0,
            28.0,
            INK,
            Align::Left,
            0.0,
        );
        // Beside it, the favourite state: not focusable, Triangle toggles it.
        let starred = self.favorite[self.opened as usize];
        let chip_x = x + 250.0 + 28.0;
        let chip_cy = panel.y + 512.0;
        list.star(
            chip_x + 16.0,
            chip_cy,
            15.0 + 8.0 * self.star.value,
            if starred { GOLD } else { WHITE.with_alpha(0.7) },
            if starred { 0.0 } else { 2.5 },
        );
        text(
            list,
            &fonts.regular,
            if starred {
                "In your favorites"
            } else {
                "Not a favorite yet"
            },
            chip_x + 44.0,
            chip_cy + 9.0,
            24.0,
            WHITE.with_alpha(if starred { 0.9 } else { 0.6 }),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList, lift: f32) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        if self.open {
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Play",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: "Favorite",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Back",
                    ..Hint::default()
                },
            ];
            list.push_opacity(clamp01(lift * 2.0));
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                3,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        } else {
            let hints = [
                Hint {
                    button: Button::LeftStick,
                    label: "Spin",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Dpad,
                    label: "Step",
                    ..Hint::default()
                },
                Hint {
                    button: Button::L2,
                    label: "Jump",
                    second: Button::R2,
                },
                Hint {
                    button: Button::Cross,
                    label: "Open",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: "Favorite",
                    ..Hint::default()
                },
            ];
            list.push_opacity(stagger(self.age, 9, 0.08, 0.5) * (1.0 - lift));
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                5,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        }
    }
}

impl Concept for CoverFlow {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "carousel",
            name: "Cover Wheel",
            tagline: "A carousel with weight: scrub it, let it coast, open a cover",
            source: "src/concepts/carousel.rs",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0x38e8ff, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.open = false;
        self.launch.running = false;
        // Coming back mid-spin would be odd: the wheel is at rest on a cover.
        self.settle_on(self.current());
        self.quiet = true;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.tick_wait = (self.tick_wait - dt).max(0.0);
        if self.open {
            self.update_details(input, feedback);
        } else {
            self.update_wheel(input, feedback);
        }
        self.spin(dt, feedback);
        // ---- animation state ----
        let speed = self.wheel.velocity.abs();
        self.calm.target = 1.0 - clamp01((speed - CALM_FROM) / CALM_SPAN);
        self.calm.update(dt, 14.0);
        for colour in &mut self.palette {
            colour.update(dt, 4.5);
        }
        self.lift.target = if self.open { 1.0 } else { 0.0 };
        self.lift
            .update(dt, if self.reduced() { 40.0 } else { 11.0 });
        self.launch.update(dt);
        self.star.update(dt, 5.0);
    }

    fn draw(&self, frame: &mut Frame) {
        // A spotlight in the centred cover's body colour, behind the row.
        frame.backdrop.mode = BackdropMode::Gradient;
        frame.backdrop.colors[0] = self.palette[0].value(1.0);
        frame.backdrop.colors[1] = self.palette[1].value(1.0);
        frame.backdrop.colors[2] = self.palette[2].value(1.0);
        frame.backdrop.params[0] = 0.5;
        frame.backdrop.params[1] = 0.34;
        frame.backdrop.params[2] = 0.5
            + (if self.reduced() {
                0.0
            } else {
                0.06 * breathe(self.clock, 5.0)
            });
        frame.backdrop.time = self.clock;
        let list = &frame.scene;
        let lift = clamp01(self.lift.value);
        self.draw_floor(list);
        self.draw_header(list);
        self.draw_row(list, lift);
        self.draw_caption(list, lift);
        self.draw_scrub_bar(list, lift);
        if lift > 0.01 {
            // The row steps back: a scrim over everything but the lifted cover.
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                NIGHT.with_alpha(0.42 * lift),
            );
            // Launching: the cover flares in its own accent and the light
            // washes over the whole screen for a moment.
            let flare = if self.launch.running {
                1.0 - self.launch.progress()
            } else {
                0.0
            };
            self.draw_cover(
                list,
                self.opened,
                self.pose(self.opened),
                lift * (1.0 + 1.6 * flare * flare),
            );
            frame.glass = true;
            self.draw_details(&frame.overlay, frame.glass_texture, lift);
            if flare > 0.0 {
                frame.overlay.rounded_rect(
                    Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                    0.0,
                    mix(self.item(self.opened).accent, WHITE, 0.55)
                        .with_alpha(0.26 * lift * flare * flare * flare),
                );
            }
        }
        self.draw_hints(
            if lift > 0.5 {
                &frame.overlay
            } else {
                &frame.scene
            },
            lift,
        );
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_carousel(context: &Context) -> Box<dyn Concept> {
    Box::new(CoverFlow::new(context))
}
