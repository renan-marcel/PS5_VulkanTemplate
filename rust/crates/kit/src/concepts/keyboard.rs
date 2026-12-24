// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "First Run": a setup wizard with an on-screen keyboard.
//!
//! Three steps a new player walks through once: pick an avatar, type a name,
//! confirm. Typing with a controller is the hardest thing to make pleasant, so
//! the keyboard is the centre of the design. What makes it feel finished:
//!
//!   - one highlight glides between the keys and morphs between their sizes;
//!     the key caps take their colour from how much of it covers them, so no
//!     letter is ever dark on dark while the highlight is still on its way;
//!   - rows wrap around: the highlight leaves through one edge of the board
//!     and comes in through the other, and a wide key remembers the column the
//!     player came from, so up and down are always each other's undo;
//!   - the frequent actions never need the focus: Square deletes (and repeats
//!     while held), Triangle is space, L2 is shift, R2 is done; each special
//!     key carries its glyph and dips when its shortcut is used;
//!   - shift is armed by itself for the first letter, releases after one
//!     letter and locks on a second press, like the keyboards players know;
//!   - every character slides into the field, every deleted one sinks out, the
//!     caret glides, and refusals (too long, empty) shake the field softly and
//!     say why instead of doing nothing;
//!   - steps change with a slide and a cross-fade in the direction of travel,
//!     under a step indicator whose line springs forward and whose finished
//!     dots draw their check mark;
//!   - the last step ends in confetti behind a frosted welcome card, then the
//!     wizard loops with everything the player chose still in place.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, back_out, clamp01, cubic_in, cubic_out, lerp, quint_out, smoothstep,
    stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::confetti::Confetti;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::f32::consts::PI;

/// Two accents with one job each: cool is "where you are" (every focus), warm
/// is "where you are going" (progress, the caret, the buttons that continue).
const INK: Color = Color::rgb(0xf3f5ff, 1.0);
/// text on lit tiles
const NIGHT: Color = Color::rgb(0x10143a, 1.0);
const PANEL: Color = Color::rgb(0x141a4c, 1.0);
const WARM: Color = Color::rgb(0xffb86b, 1.0);
const COOL: Color = Color::rgb(0x7cc8ff, 1.0);
const WARN: Color = Color::rgb(0xff7f7f, 1.0);
const WHITE: Color = Color::rgb(0xffffff, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const SHADE: Color = Color::rgb(0x03051a, 1.0);
const CENTRE: f32 = 960.0;
const PANEL_RADIUS: f32 = 28.0;
/// Step indicator.
const STEPS: i32 = 3;
const STEP_Y: f32 = 98.0;
const STEP_PITCH: f32 = 230.0;
const STEP_DOT: f32 = 21.0;
static STEP_NAMES: [&str; 3] = ["AVATAR", "NAME", "READY"];
/// how far a step travels while it changes
const STEP_SLIDE: f32 = 170.0;
/// a screen change
const STEP_SECONDS: f32 = 0.45;
/// Step 1: the avatar row.
const AVATARS: i32 = 8;
const AVATAR_Y: f32 = 550.0;
const AVATAR_PITCH: f32 = 190.0;
const AVATAR_RADIUS: f32 = 70.0;
/// scale of the ones not chosen
const AVATAR_REST: f32 = 0.9;
/// scale of the focused one
const AVATAR_GROW: f32 = 1.32;
/// Step 2: the field and the keyboard.
const MAX_NAME: i32 = 14;
const COLUMNS: i32 = 10;
const CHAR_ROWS: i32 = 4;
/// four rows of characters and the row of wide keys
const ROWS: i32 = 5;
const KEYS: i32 = COLUMNS * CHAR_ROWS + 4;
const SHIFT_KEY: i32 = COLUMNS * CHAR_ROWS;
const SPACE_KEY: i32 = SHIFT_KEY + 1;
const ERASE_KEY: i32 = SHIFT_KEY + 2;
const DONE_KEY: i32 = SHIFT_KEY + 3;
/// "g": the middle of the board, the shortest way anywhere
const FIRST_KEY: i32 = 24;
const KEY_W: f32 = 108.0;
const KEY_H: f32 = 82.0;
const KEY_GAP: f32 = 10.0;
const KEY_RADIUS: f32 = 18.0;
const BOARD_W: f32 = COLUMNS as f32 * KEY_W + (COLUMNS - 1) as f32 * KEY_GAP;
const BOARD_H: f32 = ROWS as f32 * KEY_H + (ROWS - 1) as f32 * KEY_GAP;
const BOARD_X: f32 = CENTRE - BOARD_W * 0.5;
const BOARD_Y: f32 = 446.0;
const BOARD_PAD: f32 = 20.0;
const BOARD: Rect = Rect::new(
    BOARD_X - BOARD_PAD,
    BOARD_Y - BOARD_PAD,
    BOARD_W + 2.0 * BOARD_PAD,
    BOARD_H + 2.0 * BOARD_PAD,
);
const FIELD: Rect = Rect::new(BOARD.x, 258.0, BOARD.w, 100.0);
/// text start inside the field
const NAME_X: f32 = 116.0;
/// room for the text
const NAME_WIDTH: f32 = 900.0;
const NAME_SIZE: f32 = 54.0;
/// a pressed key shrinks to 0.94
const PRESS_DIP: f32 = 0.06;
/// held Square: wait, then ...
const REPEAT_DELAY: f32 = 0.42;
/// ... one character per interval
const REPEAT_INTERVAL: f32 = 0.09;
const MESSAGE_SECONDS: f32 = 2.0;
/// Step 3: the summary card.
const PREFS: i32 = 2;
/// focus order: the switches, then Start
const START_ITEM: i32 = PREFS;
const CARD: Rect = Rect::new(500.0, 340.0, 920.0, 396.0);
const START: Rect = Rect::new(CENTRE - 190.0, 792.0, 380.0, 84.0);
static PREF_NAMES: [&str; 2] = ["Show friends when I am online", "Share what I am playing"];
const WELCOME_SECONDS: f32 = 2.5;
static TECHNIQUES: [&str; 7] = [
    "On-screen keyboard: one ui::SpringRect highlight that morphs between key sizes",
    "Key caps coloured by how much of the gliding highlight covers them",
    "Row wrap-around: out through one edge, in through the other; wide keys keep the column",
    "Shortcuts on Square, Triangle, L2 and R2, with held-Square repeat from is_held and a timer",
    "Characters slide in and sink out; the caret glides; refusals shake the field and say why",
    "Steps slide and cross-fade in the direction of travel under a springing step indicator",
    "Confetti and a frosted welcome card, then the wizard loops with its state kept",
];
static TOUR: [TourStep; 20] = [
    TourStep {
        wait: 0.5,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.45,
        press: 0,
        nav: Direction::Up,
        capture: "empty",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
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
        wait: 0.2,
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
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::JumpPrev),
        nav: Direction::None,
        capture: "typing",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::JumpNext),
        nav: Direction::None,
        capture: "shift",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "summary",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "welcome",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: 0,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct Avatar {
    name: &'static str,
    /// top of the disc
    light: u32,
    /// bottom of the disc
    dark: u32,
}

static AVATAR_TABLE: [Avatar; 8] = [
    Avatar {
        name: "Sunny",
        light: 0xffd166,
        dark: 0xff8a3d,
    },
    Avatar {
        name: "Comet",
        light: 0x8fd0ff,
        dark: 0x3f66f0,
    },
    Avatar {
        name: "Moss",
        light: 0x9be88f,
        dark: 0x1fa77a,
    },
    Avatar {
        name: "Summit",
        light: 0xcaa4ff,
        dark: 0x6a4be0,
    },
    Avatar {
        name: "Ripple",
        light: 0x7df2e2,
        dark: 0x1691b4,
    },
    Avatar {
        name: "Bolt",
        light: 0xffec7a,
        dark: 0xf0a000,
    },
    Avatar {
        name: "Gizmo",
        light: 0xc3cfee,
        dark: 0x5d6da6,
    },
    Avatar {
        name: "Rosy",
        light: 0xffa9cb,
        dark: 0xe6457e,
    },
];
/// An avatar is a gradient disc and a few shapes sized by its radius, so the
/// same function draws the big one in the row and the small one in the field.
fn draw_avatar(list: &DrawList, index: i32, cx: f32, cy: f32, r: f32) {
    let avatar = AVATAR_TABLE[index as usize];
    let ink = Color::rgb(0x1b1640, 0.88);
    list.gradient_rect(
        Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r),
        r,
        Color::rgb(avatar.light, 1.0),
        Color::rgb(avatar.dark, 1.0),
    );
    let smile = || {
        list.arc(
            cx,
            cy + 0.04 * r,
            0.5 * r,
            0.1 * r,
            110.0 * PI / 180.0,
            140.0 * PI / 180.0,
            ink,
            true,
        );
    };
    match index {
        0 => {
            list.circle(cx - 0.3 * r, cy - 0.14 * r, 0.095 * r, ink);
            list.circle(cx + 0.3 * r, cy - 0.14 * r, 0.095 * r, ink);
            smile();
        }
        1 => {
            list.line(
                cx - 0.32 * r,
                cy - 0.1 * r,
                cx - 0.62 * r,
                cy - 0.34 * r,
                0.07 * r,
                WHITE.with_alpha(0.55),
            );
            list.line(
                cx - 0.2 * r,
                cy - 0.24 * r,
                cx - 0.5 * r,
                cy - 0.54 * r,
                0.07 * r,
                WHITE.with_alpha(0.7),
            );
            list.line(
                cx - 0.06 * r,
                cy - 0.34 * r,
                cx - 0.3 * r,
                cy - 0.64 * r,
                0.07 * r,
                WHITE.with_alpha(0.55),
            );
            list.star(cx + 0.1 * r, cy + 0.1 * r, 0.46 * r, WHITE, 0.0);
        }
        2 => {
            list.line(
                cx - 0.4 * r,
                cy - 0.14 * r,
                cx - 0.2 * r,
                cy - 0.14 * r,
                0.09 * r,
                ink,
            );
            list.circle(cx + 0.3 * r, cy - 0.14 * r, 0.095 * r, ink);
            smile();
        }
        3 => {
            list.circle(
                cx + 0.36 * r,
                cy - 0.38 * r,
                0.13 * r,
                Color::rgb(0xffe9a8, 1.0),
            );
            list.triangle(
                Rect::new(cx - 0.62 * r, cy - 0.36 * r, 0.84 * r, 0.78 * r),
                WHITE,
                0.0,
                0.0,
            );
            list.triangle(
                Rect::new(cx - 0.02 * r, cy - 0.04 * r, 0.6 * r, 0.46 * r),
                WHITE.with_alpha(0.72),
                0.0,
                0.0,
            );
        }
        4 => {
            list.ring(cx, cy, 0.64 * r, 0.08 * r, WHITE.with_alpha(0.35));
            list.ring(cx, cy, 0.42 * r, 0.08 * r, WHITE.with_alpha(0.62));
            list.circle(cx, cy, 0.17 * r, WHITE);
        }
        5 => {
            list.line(
                cx + 0.14 * r,
                cy - 0.58 * r,
                cx - 0.24 * r,
                cy + 0.08 * r,
                0.13 * r,
                ink,
            );
            list.line(
                cx - 0.24 * r,
                cy + 0.08 * r,
                cx + 0.24 * r,
                cy - 0.08 * r,
                0.13 * r,
                ink,
            );
            list.line(
                cx + 0.24 * r,
                cy - 0.08 * r,
                cx - 0.14 * r,
                cy + 0.58 * r,
                0.13 * r,
                ink,
            );
        }
        6 => {
            list.line(cx, cy - 0.3 * r, cx, cy - 0.54 * r, 0.06 * r, WHITE);
            list.circle(cx, cy - 0.58 * r, 0.09 * r, WARM);
            list.rounded_rect(
                Rect::new(cx - 0.5 * r, cy - 0.3 * r, r, 0.74 * r),
                0.18 * r,
                WHITE.with_alpha(0.94),
            );
            list.circle(cx - 0.2 * r, cy - 0.02 * r, 0.1 * r, ink);
            list.circle(cx + 0.2 * r, cy - 0.02 * r, 0.1 * r, ink);
            list.line(
                cx - 0.16 * r,
                cy + 0.24 * r,
                cx + 0.16 * r,
                cy + 0.24 * r,
                0.06 * r,
                ink,
            );
        }
        _ => {
            let side = 0.52 * r;
            let lift = side * 0.3536; // half an edge, seen at 45 degrees
            let y = cy + 0.1 * r;
            list.rotated_rect(
                Rect::new(cx - side * 0.5, y - side * 0.5, side, side),
                0.0,
                PI * 0.25,
                WHITE,
            );
            list.circle(cx - lift, y - lift, side * 0.5, WHITE);
            list.circle(cx + lift, y - lift, side * 0.5, WHITE);
        }
    }
}

fn avatar_x(index: i32) -> f32 {
    CENTRE + (index as f32 - (AVATARS - 1) as f32 * 0.5) * AVATAR_PITCH
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum KeyKind {
    #[default]
    Character,
    Shift,
    Space,
    Erase,
    Done,
}

#[derive(Clone, Copy)]
struct Key {
    kind: KeyKind,
    row: i32,
    column: i32,
    /// columns covered
    span: i32,
    lower: u8,
    upper: u8,
}

impl Key {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        kind: KeyKind::Character,
        row: 0,
        column: 0,
        span: 1,
        lower: 0,
        upper: 0,
    };
}

impl Default for Key {
    fn default() -> Self {
        Self::DEFAULT
    }
}

const fn is_letter(c: u8) -> bool {
    c >= b'a' && c <= b'z' || c >= b'A' && c <= b'Z'
}

const fn make_keys() -> [Key; KEYS as usize] {
    const CHARACTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-_."];
    let mut keys = [Key::DEFAULT; 44];
    let mut row = 0;
    while row < CHAR_ROWS {
        let mut column = 0;
        while column < COLUMNS {
            let lower = CHARACTERS[row as usize].as_bytes()[column as usize];
            let upper = if is_letter(lower) {
                (lower as i32 - b'a' as i32 + b'A' as i32) as u8
            } else {
                lower
            };
            keys[(row * COLUMNS + column) as usize] = Key {
                kind: KeyKind::Character,
                row,
                column,
                span: 1,
                lower,
                upper,
            };
            column += 1;
        }
        row += 1;
    }
    keys[SHIFT_KEY as usize] = Key {
        kind: KeyKind::Shift,
        row: CHAR_ROWS,
        column: 0,
        span: 2,
        lower: 0,
        upper: 0,
    };
    keys[SPACE_KEY as usize] = Key {
        kind: KeyKind::Space,
        row: CHAR_ROWS,
        column: 2,
        span: 4,
        lower: b' ',
        upper: b' ',
    };
    keys[ERASE_KEY as usize] = Key {
        kind: KeyKind::Erase,
        row: CHAR_ROWS,
        column: 6,
        span: 2,
        lower: 0,
        upper: 0,
    };
    keys[DONE_KEY as usize] = Key {
        kind: KeyKind::Done,
        row: CHAR_ROWS,
        column: 8,
        span: 2,
        lower: 0,
        upper: 0,
    };
    keys
}

static KEY_TABLE: [Key; KEYS as usize] = make_keys();
fn key_info(index: i32) -> Key {
    KEY_TABLE[index as usize]
}

/// The key that covers a grid cell.
fn key_at(row: i32, column: i32) -> i32 {
    if row < CHAR_ROWS {
        return row * COLUMNS + column;
    }
    for index in SHIFT_KEY..KEYS {
        let key = key_info(index);
        if column >= key.column && column < key.column + key.span {
            return index;
        }
    }
    SPACE_KEY
}

fn key_rect(index: i32) -> Rect {
    let key = key_info(index);
    Rect::new(
        BOARD_X + key.column as f32 * (KEY_W + KEY_GAP),
        BOARD_Y + key.row as f32 * (KEY_H + KEY_GAP),
        key.span as f32 * (KEY_W + KEY_GAP) - KEY_GAP,
        KEY_H,
    )
}

/// How much of `inner` lies under `cover`, 0..1.
fn coverage(cover: Rect, inner: Rect) -> f32 {
    let w = (cover.x + cover.w).min(inner.x + inner.w) - cover.x.max(inner.x);
    let h = (cover.y + cover.h).min(inner.y + inner.h) - cover.y.max(inner.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    clamp01(w * h / (inner.w * inner.h))
}

fn pref_rect(index: i32) -> Rect {
    Rect::new(
        CARD.x + 32.0,
        CARD.y + 248.0 + index as f32 * 68.0,
        CARD.w - 64.0,
        60.0,
    )
}

/// A check mark that draws itself: the short stroke, then the long one.
fn draw_check(
    list: &DrawList,
    cx: f32,
    cy: f32,
    size: f32,
    progress: f32,
    stroke: f32,
    mut color: Color,
) {
    if progress <= 0.01 {
        return;
    }
    let ax = cx - 0.9 * size;
    let ay = cy + 0.05 * size;
    let bx = cx - 0.25 * size;
    let by = cy + 0.65 * size;
    let ex = cx + 0.9 * size;
    let ey = cy - 0.6 * size;
    let first = clamp01(progress / 0.4);
    let second = clamp01((progress - 0.4) / 0.6);
    // A stroke of no length is still a dot: fade the first moments in.
    color = color.with_alpha(clamp01(progress * 5.0));
    list.line(
        ax,
        ay,
        lerp(ax, bx, first),
        lerp(ay, by, first),
        stroke,
        color,
    );
    if second > 0.0 {
        list.line(
            bx,
            by,
            lerp(bx, ex, second),
            lerp(by, ey, second),
            stroke,
            color,
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Shift {
    #[default]
    Off,
    /// the next letter only
    Once,
    /// until L2 again
    Lock,
}

/// A deleted character on its way out of the field.
#[derive(Clone, Copy, Default)]
struct Ghost {
    character: u8,
    /// offset from the start of the text
    x: f32,
    /// 1 just deleted .. 0 gone
    fade: f32,
}

impl Ghost {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        character: 0,
        x: 0.0,
        fade: 0.0,
    };
}

#[derive(Clone, Copy, Default)]
struct FirstRunView {
    alpha: f32,
    slide: f32,
}

struct FirstRun {
    context: Context,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// backdrop time: stands still under "Reduce motion"
    drift: f32,
    /// The wizard.
    step: i32,
    /// the step that is leaving during a transition
    from_step: i32,
    /// 1 forward, -1 back
    direction: f32,
    transition: Timer,
    /// filled part of the indicator line, in steps
    progress: Bounce,
    check: [Spring; 3],
    button_press: Pulse,
    /// a refused up or down
    bump: Pulse,
    /// Step 1.
    avatar: i32,
    /// the name under the row ...
    shown_avatar: i32,
    /// ... and the one it is fading out
    previous_avatar: i32,
    avatar_fade: Timer,
    avatar_scale: [Bounce; 8],
    avatar_ring: Spring,
    avatar_nudge: Pulse,
    avatar_nudge_way: f32,
    /// Step 2.
    name: String,
    length: i32,
    /// arrival progress of each character
    char_in: [f32; 14],
    ghosts: [Ghost; 14],
    key: i32,
    /// the column the player is in, also on wide keys
    column: i32,
    shift: Shift,
    shift_blend: Spring,
    lock_blend: Spring,
    highlight: SpringRect,
    /// the highlight that left through an edge
    wrap_from: Rect,
    wrap_way: f32,
    wrap: Pulse,
    pressed_key: i32,
    press: Pulse,
    caret: Spring,
    /// seconds since the last edit
    caret_clock: f32,
    placeholder: Spring,
    field_shake: Pulse,
    counter_pop: Pulse,
    message: &'static str,
    message_time: f32,
    message_level: Spring,
    /// how long Square has been held
    erase_hold: f32,
    /// Step 3 and the welcome.
    prefs: [bool; 2],
    pref_blend: [Bounce; 2],
    summary_focus: i32,
    summary_ring: SpringRect,
    celebrating: bool,
    celebrate_time: f32,
    welcome: Spring,
    confetti: Confetti,
    celebrations: u32,
}

impl FirstRun {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            drift: 0.0,
            step: 0,
            from_step: 0,
            direction: 1.0,
            transition: Timer::default(),
            progress: Bounce::default(),
            check: [Spring::DEFAULT; 3],
            button_press: Pulse::default(),
            bump: Pulse::default(),
            avatar: 0,
            shown_avatar: 0,
            previous_avatar: 0,
            avatar_fade: Timer::default(),
            avatar_scale: [Bounce::DEFAULT; 8],
            avatar_ring: Spring::default(),
            avatar_nudge: Pulse::default(),
            avatar_nudge_way: 0.0,
            name: String::new(),
            length: 0,
            char_in: [0.0; 14],
            ghosts: [Ghost::DEFAULT; 14],
            key: FIRST_KEY,
            column: FIRST_KEY % COLUMNS,
            shift: Shift::Off,
            shift_blend: Spring::default(),
            lock_blend: Spring::default(),
            highlight: SpringRect::default(),
            wrap_from: Rect::default(),
            wrap_way: 0.0,
            wrap: Pulse::default(),
            pressed_key: -1,
            press: Pulse::default(),
            caret: Spring::default(),
            caret_clock: 0.0,
            placeholder: Spring::default(),
            field_shake: Pulse::default(),
            counter_pop: Pulse::default(),
            message: "",
            message_time: 0.0,
            message_level: Spring::default(),
            erase_hold: 0.0,
            prefs: [true, true],
            pref_blend: [Bounce::DEFAULT; 2],
            summary_focus: START_ITEM,
            summary_ring: SpringRect::default(),
            celebrating: false,
            celebrate_time: 0.0,
            welcome: Spring::default(),
            confetti: Confetti::default(),
            celebrations: 0,
        };
        this.name.clear();
        for i in 0..AVATARS {
            this.avatar_scale[i as usize].snap(if i == this.avatar {
                AVATAR_GROW
            } else {
                AVATAR_REST
            });
        }
        this.avatar_ring.snap(avatar_x(this.avatar));
        this.highlight.snap(key_rect(this.key));
        this.summary_ring.snap(START);
        for i in 0..PREFS {
            this.pref_blend[i as usize].snap(if this.prefs[i as usize] { 1.0 } else { 0.0 });
        }
        this.placeholder.snap(1.0);
        this
    }

    fn reduced(&self) -> bool {
        self.context.settings.get().reduced_motion
    }

    fn name(&self) -> &str {
        &self.name
    }

    /// The name is set as large as fits: only a row of the widest letters
    /// makes it shrink.
    fn name_size(&self) -> f32 {
        let width = self
            .context
            .fonts
            .semibold
            .measure(self.name(), NAME_SIZE, 0.0);
        if width > NAME_WIDTH {
            NAME_SIZE * NAME_WIDTH / width
        } else {
            NAME_SIZE
        }
    }

    fn name_width(&self, characters: i32) -> f32 {
        self.context.fonts.semibold.measure(
            &self.name[..characters as usize],
            self.name_size(),
            0.0,
        )
    }

    /// direction: 1 the new step comes from the right (forward), -1 from the left.
    fn go_to(&mut self, step: i32, direction: f32) {
        self.from_step = self.step;
        self.step = step;
        self.direction = direction;
        self.transition
            .start(if self.reduced() { 0.2 } else { STEP_SECONDS });
        self.message_time = 0.0;
        self.erase_hold = 0.0;
        // A new name starts with a capital without the player asking for it.
        if self.step == 1 && self.length == 0 && self.shift == Shift::Off {
            self.shift = Shift::Once;
        }
    }

    fn refuse(&mut self, feedback: &mut Feedback, gain: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, gain);
        feedback.rumble(0.25, 0.05);
    }

    fn update_avatars(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let way = if input.nav == Direction::Right {
                1.0
            } else {
                -1.0
            };
            let next = self.avatar + way as i32;
            if (0..AVATARS).contains(&next) {
                self.avatar = next;
                feedback.play(Cue::Focus, 1.0, pan_for_x(avatar_x(self.avatar)), 1.0);
            } else if !input.nav_repeat {
                self.refuse(feedback, 0.5);
                self.avatar_nudge.trigger(1.0);
                self.avatar_nudge_way = way;
            }
        }
        if input.is_pressed(Action::Back) {
            // There is no step before the first: the row leans back and settles.
            self.refuse(feedback, 0.5);
            self.avatar_nudge.trigger(1.0);
            self.avatar_nudge_way = -1.0;
        } else if input.is_pressed(Action::Confirm) {
            feedback.play(Cue::Select, 1.0, pan_for_x(avatar_x(self.avatar)), 1.0);
            self.button_press.trigger(1.0);
            self.go_to(1, 1.0);
        }
    }

    fn update_keyboard(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.go_to(0, -1.0);
            return;
        }
        if input.nav != Direction::None {
            self.move_key(input.nav, input.nav_repeat, feedback);
        }
        // The shortcuts press their key on screen too, so the player learns
        // which key each button stands for.
        if input.is_pressed(Action::JumpPrev) {
            self.press_key(SHIFT_KEY);
            self.cycle_shift(feedback);
        }
        if input.is_pressed(Action::North) {
            self.press_key(SPACE_KEY);
            self.type_(b' ', SPACE_KEY, feedback);
        }
        if input.is_pressed(Action::West) {
            self.press_key(ERASE_KEY);
            self.erase(false, feedback);
            self.erase_hold = 0.0;
        } else if input.is_held(Action::West) {
            // The input model reports navigation repeats only, so a held
            // Square repeats on its own timer: a pause, then a steady run.
            self.erase_hold += dt;
            while self.erase_hold >= REPEAT_DELAY {
                self.erase_hold -= REPEAT_INTERVAL;
                self.press_key(ERASE_KEY);
                self.erase(true, feedback);
            }
        } else {
            self.erase_hold = 0.0;
        }
        if input.is_pressed(Action::Confirm) {
            self.activate(self.key, feedback);
        }
        if self.step == 1 && input.is_pressed(Action::JumpNext) {
            self.press_key(DONE_KEY);
            self.finish_name(feedback);
        }
    }

    fn move_key(&mut self, direction: Direction, repeat: bool, feedback: &mut Feedback) {
        let from = key_info(self.key);
        let next;
        if direction == Direction::Left || direction == Direction::Right {
            let right = direction == Direction::Right;
            let mut column = if right {
                from.column + from.span
            } else {
                from.column - 1
            };
            let wrapped = !(0..COLUMNS).contains(&column);
            column = (column + COLUMNS) % COLUMNS;
            next = key_at(from.row, column);
            let to = key_info(next);
            // Arriving sideways on a wide key leaves the column in its middle.
            self.column = to.column + (to.span - 1) / 2;
            if wrapped {
                // The old highlight slides out through the edge it was pushed
                // against while the real one enters from behind the other.
                let way = if right { 1.0 } else { -1.0 };
                self.wrap_from = self.highlight.value();
                self.wrap_way = way;
                self.wrap.trigger(1.0);
                let mut start = key_rect(next);
                start.x -= way * (start.w + BOARD_PAD + KEY_GAP);
                self.highlight.snap(start);
            }
        } else {
            let row = from.row + (if direction == Direction::Down { 1 } else { -1 });
            if !(0..ROWS).contains(&row) {
                // Top and bottom are real edges. A held direction stays quiet.
                if !repeat {
                    self.refuse(feedback, 0.5);
                    self.bump.trigger(1.0);
                }
                return;
            }
            // column_ is where the player really is: a wide key covers several
            // columns, and going back up returns to the one they left.
            next = key_at(row, self.column);
        }
        self.key = next;
        let to = key_info(self.key);
        if to.span == 1 {
            self.column = to.column;
        }
        // Rows sound like steps: lower rows, lower pitch.
        feedback.play(
            Cue::Focus,
            1.1 - 0.035 * to.row as f32,
            pan_for_x(key_rect(self.key).cx()),
            1.0,
        );
    }

    fn press_key(&mut self, index: i32) {
        self.pressed_key = index;
        self.press.trigger(1.0);
    }

    fn activate(&mut self, index: i32, feedback: &mut Feedback) {
        let key = key_info(index);
        self.press_key(index);
        match key.kind {
            KeyKind::Character => {
                self.type_(
                    if self.shift == Shift::Off {
                        key.lower
                    } else {
                        key.upper
                    },
                    index,
                    feedback,
                );
            }
            KeyKind::Space => {
                self.type_(b' ', index, feedback);
            }
            KeyKind::Shift => {
                self.cycle_shift(feedback);
            }
            KeyKind::Erase => {
                self.erase(false, feedback);
            }
            KeyKind::Done => {
                self.finish_name(feedback);
            }
        }
    }

    fn show_message(&mut self, text: &'static str) {
        self.message = text;
        self.message_time = MESSAGE_SECONDS;
        self.field_shake.trigger(1.0);
    }

    fn type_(&mut self, character: u8, key: i32, feedback: &mut Feedback) {
        if self.length >= MAX_NAME {
            // Full: the field shakes and the counter, already at 14 / 14,
            // jumps. That is explanation enough, so no message.
            self.refuse(feedback, 0.5);
            self.field_shake.trigger(1.0);
            self.counter_pop.trigger(1.0);
            return;
        }
        if character == b' ' && self.length == 0 {
            self.refuse(feedback, 0.5);
            self.show_message("A name starts with a letter or a number");
            return;
        }
        self.name.push(character as char);
        self.char_in[self.length as usize] = 0.0;
        self.length += 1;
        self.caret_clock = 0.0;
        self.message_time = 0.0; // typing answers the warning
        if self.length == MAX_NAME {
            self.counter_pop.trigger(0.6);
        }
        // The sound comes from where the key is; capitals sound a touch higher.
        let capital = character.is_ascii_uppercase();
        feedback.play(
            Cue::Type,
            if capital { 1.08 } else { 1.0 },
            pan_for_x(key_rect(key).cx()),
            1.0,
        );
        if self.shift == Shift::Once && is_letter(character) {
            self.shift = Shift::Off;
        }
    }

    /// repeat: this delete comes from holding Square, not from a press.
    fn erase(&mut self, repeat: bool, feedback: &mut Feedback) {
        if self.length == 0 {
            if !repeat {
                self.refuse(feedback, 0.5);
                self.field_shake.trigger(1.0);
            }
            return;
        }
        self.length -= 1;
        self.ghosts[self.length as usize] = Ghost {
            character: self.name.as_bytes()[self.length as usize],
            x: self.name_width(self.length),
            fade: 1.0,
        };
        self.name.pop();
        self.caret_clock = 0.0;
        // The pitch falls as the field empties.
        feedback.play(
            Cue::Erase,
            0.9 + 0.014 * self.length as f32,
            pan_for_x(FIELD.x + NAME_X + self.name_width(self.length)),
            1.0,
        );
        if self.length == 0 && self.shift == Shift::Off {
            self.shift = Shift::Once;
        }
    }

    fn cycle_shift(&mut self, feedback: &mut Feedback) {
        let x = pan_for_x(key_rect(SHIFT_KEY).cx());
        match self.shift {
            Shift::Off => {
                self.shift = Shift::Once;
                feedback.play(Cue::Toggle, 1.0, x, 1.0);
            }
            Shift::Once => {
                self.shift = Shift::Lock;
                feedback.play(Cue::Toggle, 1.12, x, 1.0);
            }
            Shift::Lock => {
                self.shift = Shift::Off;
                feedback.play(Cue::Toggle, 0.9, x, 1.0);
            }
        }
    }

    fn finish_name(&mut self, feedback: &mut Feedback) {
        while self.length > 0 && self.name.as_bytes()[(self.length - 1) as usize] == b' ' {
            self.length -= 1;
            self.name.pop();
        }
        if self.length == 0 {
            self.refuse(feedback, 0.7);
            self.show_message("Enter a name to continue");
            return;
        }
        feedback.play(Cue::Select, 1.06, 0.0, 1.0);
        self.summary_focus = START_ITEM;
        self.go_to(2, 1.0);
    }

    fn update_summary(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.summary_focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if (0..=START_ITEM).contains(&next) {
                self.summary_focus = next;
                feedback.play(Cue::Focus, 1.1 - 0.05 * next as f32, 0.0, 1.0);
            } else if !input.nav_repeat {
                self.refuse(feedback, 0.5);
                self.bump.trigger(1.0);
            }
        }
        if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.go_to(1, -1.0);
        } else if input.is_pressed(Action::Confirm) {
            if self.summary_focus < PREFS {
                let pref = &mut self.prefs[self.summary_focus as usize];
                *pref = !*pref;
                feedback.play(Cue::Toggle, if *pref { 1.06 } else { 0.94 }, 0.3, 1.0);
            } else {
                self.celebrating = true;
                self.celebrate_time = 0.0;
                self.button_press.trigger(1.0);
                self.confetti.burst(
                    WARM,
                    0x51f15eed
                        + ({
                            self.celebrations += 1;
                            self.celebrations
                        })
                        .wrapping_mul(7919),
                    self.reduced(),
                );
                feedback.play(Cue::Complete, 1.0, 0.0, 1.0);
                feedback.rumble(0.7, 0.18);
            }
        }
    }

    fn update_welcome(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.celebrate_time += dt;
        if input.is_pressed(Action::Back) {
            // One step back from the welcome is the summary it covers.
            self.celebrating = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        } else if input.is_pressed(Action::Confirm) || self.celebrate_time >= WELCOME_SECONDS {
            // The wizard loops for the next viewer; nothing chosen is lost.
            if self.celebrate_time < WELCOME_SECONDS {
                feedback.play(Cue::Tab, 1.0, 0.0, 1.0);
            }
            self.celebrating = false;
            self.go_to(0, 1.0);
        }
    }

    fn animate(&mut self, dt: f32) {
        let calm = self.reduced();
        self.transition.update(dt);
        // The line overshoots the dot it reaches and settles on it.
        self.progress.target = if self.celebrating {
            (STEPS - 1) as f32
        } else {
            self.step as f32
        };
        self.progress
            .update(dt, 11.0, if calm { 1.0 } else { 0.62 });
        for i in 0..STEPS {
            self.check[i as usize].target = if self.celebrating || self.step > i {
                1.0
            } else {
                0.0
            };
            self.check[i as usize].update(dt, 9.0);
        }
        if self.avatar != self.shown_avatar {
            self.previous_avatar = self.shown_avatar;
            self.shown_avatar = self.avatar;
            self.avatar_fade.start(if calm { 0.12 } else { 0.3 });
        }
        self.avatar_fade.update(dt);
        for i in 0..AVATARS {
            self.avatar_scale[i as usize].target = if i == self.avatar {
                AVATAR_GROW
            } else {
                AVATAR_REST
            };
            self.avatar_scale[i as usize].update(dt, 17.0, if calm { 1.0 } else { 0.5 });
        }
        self.avatar_ring.target = avatar_x(self.avatar);
        self.avatar_ring.update(dt, 20.0);
        self.avatar_nudge.update(dt, 9.0);
        self.highlight.target(key_rect(self.key));
        self.highlight.update(dt, 24.0);
        self.wrap.update(dt, 16.0);
        self.bump.update(dt, 10.0);
        self.press.update(dt, 14.0);
        self.shift_blend.target = if self.shift == Shift::Off { 0.0 } else { 1.0 };
        self.shift_blend.update(dt, 22.0);
        self.lock_blend.target = if self.shift == Shift::Lock { 1.0 } else { 0.0 };
        self.lock_blend.update(dt, 22.0);
        for i in 0..self.length {
            self.char_in[i as usize] = (self.char_in[i as usize] + dt / 0.2).min(1.0);
        }
        for ghost in &mut self.ghosts {
            ghost.fade = (ghost.fade - dt / 0.18).max(0.0);
        }
        self.caret_clock += dt;
        self.caret.target = self.name_width(self.length);
        self.caret.update(dt, 30.0);
        self.placeholder.target = if self.length == 0 { 1.0 } else { 0.0 };
        self.placeholder.update(dt, 18.0);
        self.field_shake.update(dt, 8.0);
        self.counter_pop.update(dt, 9.0);
        self.message_time = (self.message_time - dt).max(0.0);
        self.message_level.target = if self.message_time > 0.0 { 1.0 } else { 0.0 };
        self.message_level.update(dt, 14.0);
        self.summary_ring.target(if self.summary_focus < PREFS {
            pref_rect(self.summary_focus)
        } else {
            START
        });
        self.summary_ring.update(dt, 20.0);
        for i in 0..PREFS {
            self.pref_blend[i as usize].target = if self.prefs[i as usize] { 1.0 } else { 0.0 };
            self.pref_blend[i as usize].update(dt, 20.0, if calm { 1.0 } else { 0.6 });
        }
        self.button_press.update(dt, 10.0);
        self.welcome.target = if self.celebrating { 1.0 } else { 0.0 };
        self.welcome.update(dt, if calm { 40.0 } else { 13.0 });
        self.confetti.update(dt);
    }

    /// Where a step is while the wizard moves between two of them: the old one
    /// leaves quickly against the direction of travel, the new one arrives a
    /// beat later from the side the player is heading to.
    fn view_of(&self, step: i32) -> FirstRunView {
        if !self.transition.running {
            return FirstRunView {
                alpha: if step == self.step { 1.0 } else { 0.0 },
                slide: 0.0,
            };
        }
        let t = self.transition.progress();
        let travel = if self.reduced() { 0.0 } else { STEP_SLIDE };
        if step == self.step {
            let arrive = clamp01((t - 0.2) / 0.8);
            return FirstRunView {
                alpha: smoothstep(arrive),
                slide: self.direction * travel * (1.0 - quint_out(arrive)),
            };
        }
        if step == self.from_step {
            let leave = clamp01(t * 2.2);
            return FirstRunView {
                alpha: 1.0 - smoothstep(leave),
                slide: -self.direction * travel * 0.6 * cubic_in(leave),
            };
        }
        FirstRunView {
            alpha: 0.0,
            slide: 0.0,
        }
    }

    fn draw_indicator(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.07, 0.5);
        let y = STEP_Y - 14.0 * (1.0 - in_);
        let first = CENTRE - STEP_PITCH;
        let progress = self.progress.value.max(0.0).min((STEPS - 1) as f32);
        list.push_opacity(in_);
        list.line(
            first,
            y,
            first + STEP_PITCH * (STEPS - 1) as f32,
            y,
            4.0,
            INK.with_alpha(0.16),
        );
        if progress > 0.002 {
            list.line(first, y, first + STEP_PITCH * progress, y, 4.0, WARM);
        }
        for i in 0..STEPS {
            let x = first + STEP_PITCH * i as f32;
            // A dot lights up as the line arrives, not when the step changes.
            let reached = clamp01((self.progress.value - (i as f32 - 0.3)) / 0.3);
            let here = clamp01(1.0 - 2.0 * (self.progress.value - i as f32).abs())
                * (1.0 - self.welcome.value);
            let done = self.check[i as usize].value;
            if here > 0.01 {
                let breath = if self.reduced() {
                    0.5
                } else {
                    breathe(self.clock, 2.4)
                };
                list.glow(
                    Rect::new(x - STEP_DOT, y - STEP_DOT, 2.0 * STEP_DOT, 2.0 * STEP_DOT),
                    STEP_DOT,
                    18.0,
                    WARM.with_alpha(0.3 * here),
                );
                list.ring(
                    x,
                    y,
                    STEP_DOT + 7.0 + 2.0 * breath,
                    2.5,
                    WARM.with_alpha((0.45 + 0.3 * breath) * here),
                );
            }
            list.circle(
                x,
                y,
                STEP_DOT,
                mix(Color::rgb(0x232a66, 1.0), WARM, reached),
            );
            list.ring(x, y, STEP_DOT, 2.0, INK.with_alpha(0.28 * (1.0 - reached)));
            let number = format!("{}", i + 1);
            text(
                list,
                &fonts.semibold,
                &number,
                x,
                y + 8.0,
                22.0,
                mix(INK.with_alpha(0.75), NIGHT, reached).with_alpha(1.0 - done),
                Align::Center,
                0.0,
            );
            draw_check(list, x, y, 10.0, done, 4.0, NIGHT);
            text(
                list,
                &fonts.semibold,
                STEP_NAMES[i as usize],
                x,
                y + 58.0,
                16.0,
                INK.with_alpha(0.5 + 0.5 * here),
                Align::Center,
                3.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_heading(&self, list: &DrawList, title: &str, subtitle: &str, baseline: f32, size: f32) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 1, 0.07, 0.5);
        list.push_opacity(in_);
        text(
            list,
            &fonts.display,
            title,
            CENTRE,
            baseline - 16.0 * (1.0 - in_),
            size,
            INK,
            Align::Center,
            0.0,
        );
        if !subtitle.is_empty() {
            text(
                list,
                &fonts.regular,
                subtitle,
                CENTRE,
                baseline + 48.0 - 16.0 * (1.0 - in_),
                26.0,
                INK.with_alpha(0.7),
                Align::Center,
                0.0,
            );
        }
        list.pop_opacity();
    }

    /// A pill that says what Cross does, in the warm colour of "onward".
    fn draw_onward(&self, list: &DrawList, rect: Rect, label: &str, size: f32) {
        let fonts = &self.context.fonts;
        let glyph = rect.h * 0.52;
        let width = glyph + 14.0 + fonts.semibold.measure(label, size, 0.0);
        let x = rect.cx() - width * 0.5;
        list.push_transform(
            1.0 - 0.05 * self.button_press.value,
            rect.cx(),
            rect.cy(),
            0.0,
            0.0,
        );
        list.shadow(
            Rect::new(rect.x, rect.y + 12.0, rect.w, rect.h),
            rect.h * 0.5,
            26.0,
            SHADE.with_alpha(0.5),
        );
        list.glow(rect, rect.h * 0.5, 22.0, WARM.with_alpha(0.28));
        list.gradient_rect(rect, rect.h * 0.5, mix(WARM, WHITE, 0.3), WARM);
        draw_button(
            list,
            fonts,
            &GlyphStyle::light(),
            Button::Cross,
            x,
            rect.cy(),
            glyph,
        );
        text(
            list,
            &fonts.semibold,
            label,
            x + glyph + 14.0,
            rect.cy() + 0.35 * size,
            size,
            NIGHT,
            Align::Left,
            0.0,
        );
        list.pop_transform();
    }

    fn draw_avatars(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.draw_heading(
            list,
            "Pick your avatar",
            "This is how friends will see you. You can change it later.",
            288.0,
            56.0,
        );
        let nudge = shake(self.avatar_nudge.value, self.clock, 16.0, 8.0) * self.avatar_nudge_way;
        // The focused avatar is drawn last so its shadow and glow lie on top.
        for pass in 0_i32..2 {
            for i in 0..AVATARS {
                let focused = i == self.avatar;
                if focused != (pass == 1) {
                    continue;
                }
                let in_ = stagger(self.age, 2 + i, 0.045, 0.45);
                let scale = self.avatar_scale[i as usize].value;
                let r = AVATAR_RADIUS * scale;
                let x = avatar_x(i) + nudge * (if focused { 1.0 } else { 0.35 });
                let y = AVATAR_Y + 36.0 * (1.0 - in_);
                // 0 at rest .. 1 fully grown: drives everything that sets the
                // chosen one apart.
                let lit = clamp01((scale - AVATAR_REST) / (AVATAR_GROW - AVATAR_REST));
                list.push_opacity(in_);
                if focused {
                    list.shadow(
                        Rect::new(x - r, y - r + 18.0, 2.0 * r, 2.0 * r),
                        r,
                        34.0,
                        SHADE.with_alpha(0.55),
                    );
                    list.glow(
                        Rect::new(x - r, y - r, 2.0 * r, 2.0 * r),
                        r,
                        40.0,
                        Color::rgb(AVATAR_TABLE[i as usize].light, 0.35 * lit),
                    );
                }
                draw_avatar(list, i, x, y, r);
                // The others step back under a veil instead of going transparent,
                // which would let the waves show through their faces.
                list.circle(x, y, r + 0.5, Color::rgb(0x0b0f33, 0.3 * (1.0 - lit)));
                list.pop_opacity();
            }
        }
        // The ring is its own object: it glides while the discs grow and shrink.
        let ring_in = stagger(self.age, 2 + self.avatar, 0.045, 0.45);
        let breath = if self.reduced() {
            0.5
        } else {
            breathe(self.clock, 2.4)
        };
        let ring_r = AVATAR_RADIUS * AVATAR_GROW + 13.0;
        let ring_x = self.avatar_ring.value + nudge;
        list.push_opacity(ring_in);
        list.ring(
            ring_x,
            AVATAR_Y,
            ring_r + 5.0,
            9.0,
            COOL.with_alpha(0.12 + 0.1 * breath),
        );
        list.ring(ring_x, AVATAR_Y, ring_r, 4.0, COOL);
        list.pop_opacity();
        // Name of the focused avatar: the old one leaves, the new one arrives.
        let text_in = stagger(self.age, 11, 0.045, 0.45);
        list.push_opacity(text_in);
        let name_line = |index: i32, alpha: f32, slide: f32| {
            text(
                list,
                &fonts.semibold,
                AVATAR_TABLE[index as usize].name,
                CENTRE + slide,
                732.0,
                38.0,
                INK.with_alpha(alpha),
                Align::Center,
                0.0,
            );
        };
        if self.avatar_fade.running {
            let t = self.avatar_fade.progress();
            let way = if self.reduced() {
                0.0
            } else if self.shown_avatar > self.previous_avatar {
                1.0
            } else {
                -1.0
            };
            name_line(
                self.previous_avatar,
                1.0 - smoothstep(t * 2.2),
                -24.0 * way * cubic_in(clamp01(t * 2.2)),
            );
            let arrive = clamp01((t - 0.2) / 0.8);
            name_line(
                self.shown_avatar,
                smoothstep(arrive),
                30.0 * way * (1.0 - quint_out(arrive)),
            );
        } else {
            name_line(self.shown_avatar, 1.0, 0.0);
        }
        let count = format!("{} OF {}", self.avatar + 1, AVATARS);
        text(
            list,
            &fonts.semibold,
            &count,
            CENTRE,
            770.0,
            16.0,
            INK.with_alpha(0.5),
            Align::Center,
            3.0,
        );
        list.pop_opacity();
        let button_in = stagger(self.age, 13, 0.045, 0.45);
        list.push_opacity(button_in);
        self.draw_onward(
            list,
            Rect::new(
                CENTRE - 160.0,
                828.0 + 20.0 * (1.0 - button_in),
                320.0,
                72.0,
            ),
            "Continue",
            28.0,
        );
        list.pop_opacity();
    }

    fn draw_field(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 2, 0.07, 0.5);
        let warn = self.message_level.value;
        let mut field = FIELD;
        field.x += shake(self.field_shake.value, self.clock, 12.0, 9.0);
        field.y += 18.0 * (1.0 - in_);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(field.x, field.y + 12.0, field.w, field.h),
            PANEL_RADIUS,
            30.0,
            SHADE.with_alpha(0.4),
        );
        if warn > 0.01 {
            list.glow(field, PANEL_RADIUS, 22.0, WARN.with_alpha(0.22 * warn));
        }
        list.rounded_rect(field, PANEL_RADIUS, PANEL.with_alpha(0.86));
        list.bordered_rect(
            field,
            PANEL_RADIUS,
            CLEAR,
            2.0 + warn,
            mix(INK.with_alpha(0.24), WARN, warn),
        );
        draw_avatar(list, self.avatar, field.x + 58.0, field.cy(), 32.0);
        let size = self.name_size();
        let x = field.x + NAME_X;
        let baseline = field.cy() + 0.35 * size;
        if self.placeholder.value > 0.01 {
            text(
                list,
                &fonts.semibold,
                "Your name",
                x + 18.0,
                baseline,
                size,
                INK.with_alpha(0.3 * self.placeholder.value),
                Align::Left,
                0.0,
            );
        }
        // Each character is placed on its own so it can arrive on its own: it
        // rises into the line while it fades in.
        let rise = if self.reduced() { 0.0 } else { 16.0 };
        for i in 0..self.length {
            let arrive = cubic_out(self.char_in[i as usize]);
            text(
                list,
                &fonts.semibold,
                &self.name[i as usize..=i as usize],
                x + self.name_width(i),
                baseline + rise * (1.0 - arrive),
                size,
                INK.with_alpha(arrive),
                Align::Left,
                0.0,
            );
        }
        // ... and a deleted one sinks out below it.
        for &ghost in &self.ghosts {
            if ghost.fade <= 0.01 {
                continue;
            }
            text(
                list,
                &fonts.semibold,
                (ghost.character as char).encode_utf8(&mut [0; 4]),
                x + ghost.x,
                baseline + rise * (1.0 - ghost.fade),
                size,
                INK.with_alpha(0.7 * ghost.fade),
                Align::Left,
                0.0,
            );
        }
        // The caret is solid right after an edit, then blinks softly.
        let wave = 0.5 + 0.5 * (self.caret_clock * 2.0 * PI).cos();
        let blink = if self.reduced() {
            1.0
        } else {
            0.12 + 0.88 * smoothstep(wave * 1.8)
        };
        list.rounded_rect(
            Rect::new(
                x + self.caret.value + 5.0,
                field.cy() - size * 0.48,
                4.0,
                size * 0.96,
            ),
            2.0,
            WARM.with_alpha(blink),
        );
        // The counter is monospaced so it does not shift as the digits change.
        let count = format!("{} / {}", self.length, MAX_NAME);
        let full: f32 = if self.length >= MAX_NAME { 1.0 } else { 0.0 };
        let right = field.x + field.w - 34.0;
        list.push_transform(
            1.0 + 0.22 * self.counter_pop.value,
            right - 40.0,
            field.cy(),
            0.0,
            0.0,
        );
        text(
            list,
            &fonts.mono,
            &count,
            right,
            field.cy() + 9.0,
            24.0,
            mix(INK.with_alpha(0.6), WARM, full.max(self.counter_pop.value)),
            Align::Right,
            0.0,
        );
        list.pop_transform();
        // One line under the field: a quiet tip that gives way to the reason
        // of a refusal.
        let line = field.y + field.h + 36.0;
        text(
            list,
            &fonts.regular,
            "Up to 14 characters. Hold Square to delete faster.",
            CENTRE,
            line,
            24.0,
            INK.with_alpha(0.55 * (1.0 - warn)),
            Align::Center,
            0.0,
        );
        if warn > 0.01 {
            let width = fonts.semibold.measure(self.message, 24.0, 0.0) + 34.0;
            let left = CENTRE - width * 0.5 + shake(self.field_shake.value, self.clock, 6.0, 9.0);
            list.push_opacity(warn);
            list.circle(left + 12.0, line - 8.0, 12.0, WARN);
            text(
                list,
                &fonts.semibold,
                "!",
                left + 12.0,
                line - 1.0,
                20.0,
                NIGHT,
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.semibold,
                self.message,
                left + 34.0,
                line,
                24.0,
                WARN,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    /// The entrance and the press of one key, as a transform around its centre.
    fn push_key(&self, list: &DrawList, index: i32, rect: Rect) {
        let in_ = stagger(self.age, 4 + key_info(index).row, 0.05, 0.45);
        let press = if index == self.pressed_key {
            self.press.value
        } else {
            0.0
        };
        list.push_opacity(in_);
        list.push_transform(
            1.0 - PRESS_DIP * press,
            rect.cx(),
            rect.cy(),
            0.0,
            22.0 * (1.0 - in_),
        );
    }

    fn pop_key(list: &DrawList) {
        list.pop_transform();
        list.pop_opacity();
    }

    /// Glyph, optional icon and label of a wide key, centred as one group.
    fn draw_wide_label(&self, list: &DrawList, key: Key, rect: Rect, ink: Color) {
        let fonts = &self.context.fonts;
        const GLYPH: f32 = 32.0;
        const TEXT: f32 = 25.0;
        let button;
        let label;
        let mut icon: f32 = 0.0; // width kept for the shift arrow
        match key.kind {
            KeyKind::Shift => {
                button = Button::L2;
                label = "Shift";
                icon = 30.0;
            }
            KeyKind::Space => {
                button = Button::Triangle;
                label = "Space";
            }
            KeyKind::Erase => {
                button = Button::Square;
                label = "Delete";
            }
            _ => {
                button = Button::R2;
                label = "Done";
            }
        }
        let glyph_w = button_width(button, GLYPH);
        let width = glyph_w + 12.0 + icon + fonts.semibold.measure(label, TEXT, 0.0);
        let mut x = rect.cx() - width * 0.5;
        draw_button(
            list,
            fonts,
            &GlyphStyle::dark(),
            button,
            x,
            rect.cy(),
            GLYPH,
        );
        x += glyph_w + 12.0;
        if key.kind == KeyKind::Shift {
            // The arrow tells the three states apart without words: outline
            // (off), filled (next letter), filled with a bar (locked).
            let cx = x + 10.0;
            let cy = rect.cy();
            let armed = self.shift_blend.value;
            let lit = mix(ink, mix(WARM, NIGHT, self.ink_cover(rect)), armed);
            list.triangle(Rect::new(cx - 11.0, cy - 14.0, 22.0, 15.0), lit, 2.6, 0.0);
            list.triangle(
                Rect::new(cx - 11.0, cy - 14.0, 22.0, 15.0),
                lit.with_alpha(armed),
                0.0,
                0.0,
            );
            list.line(
                cx,
                cy + 2.0,
                cx,
                cy + 8.0,
                5.0,
                lit.with_alpha(0.35 + 0.65 * armed),
            );
            list.line(
                cx - 8.0,
                cy + 14.0,
                cx + 8.0,
                cy + 14.0,
                3.5,
                lit.with_alpha(self.lock_blend.value),
            );
            x += icon;
        }
        text(
            list,
            &fonts.semibold,
            label,
            x,
            rect.cy() + 0.35 * TEXT,
            TEXT,
            ink,
            Align::Left,
            0.0,
        );
    }

    /// How much of a key the highlight covers right now.
    fn ink_cover(&self, rect: Rect) -> f32 {
        coverage(self.highlight.value(), rect)
    }

    fn draw_keyboard(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 3, 0.07, 0.5);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(BOARD.x, BOARD.y + 16.0, BOARD.w, BOARD.h),
            PANEL_RADIUS,
            40.0,
            SHADE.with_alpha(0.45),
        );
        list.rounded_rect(BOARD, PANEL_RADIUS, PANEL.with_alpha(0.72));
        list.bordered_rect(BOARD, PANEL_RADIUS, CLEAR, 1.5, INK.with_alpha(0.12));
        list.pop_opacity();
        // 1. The tiles.
        for i in 0..KEYS {
            let key = key_info(i);
            let rect = key_rect(i);
            let mut top = INK.with_alpha(if key.kind == KeyKind::Character {
                0.13
            } else {
                0.2
            });
            let mut bottom = INK.with_alpha(if key.kind == KeyKind::Character {
                0.07
            } else {
                0.12
            });
            if key.kind == KeyKind::Done {
                // The way onward is the one warm key on the board.
                top = mix(WARM, WHITE, 0.3);
                bottom = WARM;
            }
            self.push_key(list, i, rect);
            list.gradient_rect(rect, KEY_RADIUS, top, bottom);
            if key.kind == KeyKind::Shift && self.shift_blend.value > 0.01 {
                list.bordered_rect(
                    rect,
                    KEY_RADIUS,
                    CLEAR,
                    2.5,
                    WARM.with_alpha(self.shift_blend.value),
                );
            }
            Self::pop_key(list);
        }
        // 2. The highlight, clipped to the board so that a wrap reads as
        //    "out through this edge, in through that one".
        let focus_in = stagger(self.age, 4 + key_info(self.key).row, 0.05, 0.45);
        let breath = if self.reduced() {
            0.5
        } else {
            breathe(self.clock, 2.4)
        };
        let mut focus = self.highlight.value();
        focus.y += shake(self.bump.value, self.clock, 9.0, 9.0);
        list.push_clip(BOARD);
        list.push_opacity(focus_in);
        if self.wrap.value > 0.01 {
            let mut leaving = self.wrap_from;
            leaving.x += self.wrap_way * (1.0 - self.wrap.value) * (KEY_W + BOARD_PAD);
            list.rounded_rect(leaving, KEY_RADIUS, COOL.with_alpha(0.85 * self.wrap.value));
        }
        let press = if self.pressed_key == self.key {
            self.press.value
        } else {
            0.0
        };
        list.push_transform(1.0 - PRESS_DIP * press, focus.cx(), focus.cy(), 0.0, 0.0);
        list.shadow(
            Rect::new(focus.x, focus.y + 8.0, focus.w, focus.h),
            KEY_RADIUS,
            18.0,
            SHADE.with_alpha(0.5),
        );
        list.glow(
            focus,
            KEY_RADIUS,
            20.0,
            COOL.with_alpha(0.3 + 0.18 * breath),
        );
        list.gradient_rect(focus, KEY_RADIUS, mix(COOL, WHITE, 0.45), COOL);
        list.pop_transform();
        list.pop_opacity();
        list.pop_clip();
        // 3. The caps, coloured by the highlight above them.
        let upper = self.shift_blend.value;
        for i in 0..KEYS {
            let key = key_info(i);
            let rect = key_rect(i);
            let ink = if key.kind == KeyKind::Done {
                NIGHT
            } else {
                mix(INK, NIGHT, self.ink_cover(rect))
            };
            self.push_key(list, i, rect);
            if key.kind != KeyKind::Character {
                self.draw_wide_label(list, key, rect, ink);
            } else if key.lower != key.upper {
                // Both cases are drawn; shift cross-fades between them.
                let baseline = rect.cy() + 12.0;
                text(
                    list,
                    &fonts.semibold,
                    (key.lower as char).encode_utf8(&mut [0; 4]),
                    rect.cx(),
                    baseline,
                    36.0,
                    ink.with_alpha(1.0 - upper),
                    Align::Center,
                    0.0,
                );
                text(
                    list,
                    &fonts.semibold,
                    (key.upper as char).encode_utf8(&mut [0; 4]),
                    rect.cx(),
                    baseline,
                    36.0,
                    ink.with_alpha(upper),
                    Align::Center,
                    0.0,
                );
            } else {
                text(
                    list,
                    &fonts.semibold,
                    (key.lower as char).encode_utf8(&mut [0; 4]),
                    rect.cx(),
                    rect.cy() + 12.0,
                    36.0,
                    ink.with_alpha(if key.row == 0 { 0.85 } else { 1.0 }),
                    Align::Center,
                    0.0,
                );
            }
            Self::pop_key(list);
        }
    }

    fn draw_name(&self, list: &DrawList) {
        self.draw_heading(list, "Name your profile", "", 224.0, 42.0);
        self.draw_field(list);
        self.draw_keyboard(list);
    }

    fn draw_summary(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.draw_heading(
            list,
            "All set",
            "Check your profile, then start.",
            250.0,
            56.0,
        );
        let in_ = stagger(self.age, 2, 0.07, 0.5);
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, 24.0 * (1.0 - in_));
        list.shadow(
            Rect::new(CARD.x, CARD.y + 18.0, CARD.w, CARD.h),
            36.0,
            44.0,
            SHADE.with_alpha(0.5),
        );
        list.rounded_rect(CARD, 36.0, PANEL.with_alpha(0.86));
        list.bordered_rect(CARD, 36.0, CLEAR, 1.5, INK.with_alpha(0.16));
        let ax = CARD.x + 128.0;
        let ay = CARD.y + 122.0;
        list.glow(
            Rect::new(ax - 76.0, ay - 76.0, 152.0, 152.0),
            76.0,
            30.0,
            Color::rgb(AVATAR_TABLE[self.avatar as usize].light, 0.28),
        );
        draw_avatar(list, self.avatar, ax, ay, 76.0);
        let x = CARD.x + 244.0;
        text(
            list,
            &fonts.semibold,
            "PROFILE",
            x,
            CARD.y + 80.0,
            16.0,
            COOL,
            Align::Left,
            4.0,
        );
        // The widest 14 characters still fit: the size follows the width.
        let room = CARD.w - 244.0 - 48.0;
        let wide = fonts.display.measure(self.name(), 60.0, 0.0);
        let size = if wide > room {
            60.0 * room / wide
        } else {
            60.0
        };
        text(
            list,
            &fonts.display,
            self.name(),
            x - 2.0,
            CARD.y + 146.0,
            size,
            INK,
            Align::Left,
            0.0,
        );
        let line = format!(
            "{} avatar  ·  Local profile",
            AVATAR_TABLE[self.avatar as usize].name
        );
        text(
            list,
            &fonts.regular,
            &line,
            x,
            CARD.y + 190.0,
            24.0,
            INK.with_alpha(0.65),
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(CARD.x + 32.0, CARD.y + 232.0, CARD.w - 64.0, 1.5),
            0.0,
            INK.with_alpha(0.12),
        );
        for i in 0..PREFS {
            let row = pref_rect(i);
            let on = clamp01(self.pref_blend[i as usize].value);
            text(
                list,
                &fonts.regular,
                PREF_NAMES[i as usize],
                row.x + 28.0,
                row.cy() + 9.0,
                26.0,
                INK.with_alpha(if self.summary_focus == i { 1.0 } else { 0.82 }),
                Align::Left,
                0.0,
            );
            // A switch: the track takes the cool colour as the thumb crosses.
            let track = Rect::new(row.x + row.w - 24.0 - 72.0, row.cy() - 19.0, 72.0, 38.0);
            list.rounded_rect(track, 19.0, mix(INK.with_alpha(0.2), COOL, on));
            list.circle(
                track.x + 19.0 + 34.0 * self.pref_blend[i as usize].value,
                track.cy(),
                14.0,
                mix(INK, NIGHT, on),
            );
        }
        list.pop_transform();
        list.pop_opacity();
        let button_in = stagger(self.age, 4, 0.07, 0.5);
        list.push_opacity(button_in);
        list.push_transform(1.0, 0.0, 0.0, 0.0, 24.0 * (1.0 - button_in));
        self.draw_onward(list, START, "Start", 34.0);
        // One ring for the whole step: it morphs from a switch row to the button.
        let breath = if self.reduced() {
            0.5
        } else {
            breathe(self.clock, 2.4)
        };
        let mut ring = self.summary_ring.value().inset(-7.0);
        ring.y += shake(self.bump.value, self.clock, 9.0, 9.0);
        // A glow would wash over what the ring surrounds, so its light is a
        // second, wider stroke.
        let halo = ring.inset(-5.0);
        list.bordered_rect(
            halo,
            halo.h * 0.5,
            CLEAR,
            8.0,
            COOL.with_alpha(0.12 + 0.1 * breath),
        );
        list.bordered_rect(ring, ring.h * 0.5, CLEAR, 3.5, COOL);
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_welcome(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let t = self.welcome.value;
        let calm = self.reduced();
        let pop = |delay: f32| -> f32 {
            if calm {
                1.0
            } else {
                back_out((self.celebrate_time - delay) / 0.5)
            }
        };
        let card = Rect::new(CENTRE - 500.0, 270.0 + 50.0 * (1.0 - t), 1000.0, 500.0);
        list.push_opacity(clamp01(t * 1.4));
        list.shadow(
            Rect::new(card.x, card.y + 22.0, card.w, card.h),
            44.0,
            60.0,
            SHADE.with_alpha(0.55),
        );
        // Frosted panel: the blurred wizard, a tint, then a hairline of light.
        list.glass(glass, card, 44.0, WHITE);
        list.rounded_rect(card, 44.0, PANEL.with_alpha(0.6));
        list.bordered_rect(card, 44.0, CLEAR, 1.5, WHITE.with_alpha(0.24));
        // The avatar pops first, the line under it a beat later.
        let r = 96.0 * pop(0.0);
        let ay = card.y + 146.0;
        list.glow(
            Rect::new(CENTRE - r, ay - r, 2.0 * r, 2.0 * r),
            r,
            50.0,
            Color::rgb(AVATAR_TABLE[self.avatar as usize].light, 0.4),
        );
        draw_avatar(list, self.avatar, CENTRE, ay, r);
        let line = format!("Welcome, {}", self.name);
        let room = card.w - 120.0;
        let wide = fonts.display.measure(&line, 76.0, 0.0);
        let size = if wide > room {
            76.0 * room / wide
        } else {
            76.0
        };
        let grow = 0.72 + 0.28 * pop(0.1);
        list.push_transform(grow, CENTRE, card.y + 318.0, 0.0, 0.0);
        text(
            list,
            &fonts.display,
            &line,
            CENTRE,
            card.y + 342.0,
            size,
            INK,
            Align::Center,
            0.0,
        );
        list.pop_transform();
        text(
            list,
            &fonts.regular,
            "Your profile is ready. Have fun!",
            CENTRE,
            card.y + 398.0,
            28.0,
            INK.with_alpha(0.78),
            Align::Center,
            0.0,
        );
        // Honest about what happens next: the bar is the time left before the
        // wizard starts over by itself.
        let bar = Rect::new(CENTRE - 130.0, card.y + 440.0, 260.0, 6.0);
        let left = 1.0 - clamp01(self.celebrate_time / WELCOME_SECONDS);
        list.rounded_rect(bar, 3.0, INK.with_alpha(0.16));
        if left > 0.01 {
            list.rounded_rect(
                Rect::new(bar.x, bar.y, (bar.w * left).max(6.0), bar.h),
                3.0,
                WARM,
            );
        }
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        const RIGHT: f32 = 1824.0;
        if self.celebrating {
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Continue",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Back",
                    ..Hint::default()
                },
            ];
            list.push_opacity(self.welcome.value);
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
            return;
        }
        // Each step has its own row; they cross-fade with the steps.
        let in_ = stagger(self.age, 14, 0.045, 0.5) * (1.0 - self.welcome.value);
        for step in 0..STEPS {
            let alpha = self.view_of(step).alpha * in_;
            if alpha <= 0.01 {
                continue;
            }
            list.push_opacity(alpha);
            if step == 0 {
                let hints = [
                    Hint {
                        button: Button::Dpad,
                        label: "Choose",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Cross,
                        label: "Continue",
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
            } else if step == 1 {
                let hints = [
                    Hint {
                        button: Button::Cross,
                        label: "Type",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Square,
                        label: "Delete",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Triangle,
                        label: "Space",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::L2,
                        label: "Shift",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::R2,
                        label: "Done",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Circle,
                        label: "Back",
                        ..Hint::default()
                    },
                ];
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &hints,
                    6,
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            } else {
                let hints = [
                    Hint {
                        button: Button::Cross,
                        label: if self.summary_focus < PREFS {
                            "Switch"
                        } else {
                            "Start"
                        },
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Circle,
                        label: "Back",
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
            }
            list.pop_opacity();
        }
    }
}

impl Concept for FirstRun {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "keyboard",
            name: "First Run",
            tagline: "A setup wizard: avatar, a name typed on a controller keyboard, a warm welcome",
            source: "src/concepts/keyboard.rs",
            sounds: SoundSet::Paper,
            accent: WARM,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.erase_hold = 0.0;
        // Coming back in the middle of the party would be odd: finish it. The
        // step, the avatar and the name stay as the player left them.
        if self.celebrating {
            self.celebrating = false;
            self.welcome.snap(0.0);
            self.go_to(0, 1.0);
            self.transition.running = false;
        }
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        if !self.context.settings.get().reduced_motion {
            self.drift += dt;
        }
        if self.celebrating {
            self.update_welcome(input, dt, feedback);
        } else if self.step == 0 {
            self.update_avatars(input, feedback);
        } else if self.step == 1 {
            self.update_keyboard(input, dt, feedback);
        } else {
            self.update_summary(input, feedback);
        }
        self.animate(dt);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Waves;
        frame.backdrop.colors[0] = Color::rgb(0x161a52, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0a2c3c, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x4a4fd0, 1.0);
        frame.backdrop.colors[3] = Color::rgb(0x25a79c, 1.0);
        frame.backdrop.time = self.drift;
        let list = &frame.scene;
        // The welcome card pushes the wizard back: it shrinks a little and dims.
        let back = self.welcome.value;
        list.push_transform(1.0 - 0.035 * back, CENTRE, 540.0, 0.0, 0.0);
        self.draw_indicator(list);
        for step in 0..STEPS {
            let view = self.view_of(step);
            if view.alpha <= 0.01 {
                continue;
            }
            // Under the welcome card the step all but leaves, so the glass
            // has calm waves to blur and nothing competes with the card.
            list.push_opacity(view.alpha * (1.0 - 0.85 * back));
            list.push_transform(1.0, 0.0, 0.0, view.slide, 0.0);
            if step == 0 {
                self.draw_avatars(list);
            } else if step == 1 {
                self.draw_name(list);
            } else {
                self.draw_summary(list);
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                SHADE.with_alpha(0.45 * back),
            );
            frame.glass = true;
            self.draw_welcome(&frame.overlay, frame.glass_texture);
        }
        // Confetti flies in front of the card and keeps falling after it left.
        self.confetti.draw(&frame.overlay);
        self.draw_hints(if back > 0.5 {
            &frame.overlay
        } else {
            &frame.scene
        });
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_keyboard(context: &Context) -> Box<dyn Concept> {
    Box::new(FirstRun::new(context))
}
