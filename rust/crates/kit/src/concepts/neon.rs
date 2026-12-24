// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Neon Arcade": the main menu of a synthwave racer.
//!
//! The title screen of an invented racing game, "Lumen Drift": a wordmark that
//! is a neon sign, a vertical main menu on the left and a preview panel on the
//! right that shows what the focused entry leads to. PLAY opens a second
//! level, a row of track cards, and Cross there fires a one-second "GO"
//! moment. What makes it feel finished:
//!
//!   - light is the material. Nothing is merely coloured: a tube is a stack of
//!     glows of decreasing alpha around a thin hot core (neon_bloom and
//!     neon_edge), text is drawn as a magenta and a cyan copy either side of a
//!     white one over a soft glow (neon_text), and bars, arcs and lines get
//!     the same layered treatment;
//!   - the focus is one tube that glides between the entries on an underdamped
//!     spring, so it overshoots a little and settles; its width follows the
//!     label, the label slides right and lights up;
//!   - the preview cross-fades with a slide, then assembles with a stagger:
//!     bars fill, the ring sweeps, numbers count up, the car is traced line by
//!     line;
//!   - moving down the menu descends a major scale, so the position can be
//!     heard; the ends refuse softly and stay silent while a direction is held;
//!   - the sign flickers on when the screen opens and breathes afterwards, the
//!     floor rushes during "GO", and all of that stops under "Reduce motion".

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, back_out, clamp01, cubic_in, cubic_out, lerp, ping, quint_out,
    smoothstep, stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, Fonts, paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, button_width, draw_hints};
use crate::ui::motion::{Pulse, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use core::f32::consts::PI;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const MAGENTA: Color = Color::rgb(0xff2bd6, 1.0);
const CYAN: Color = Color::rgb(0x22e8ff, 1.0);
/// the one warm accent: numbers that matter
const SUN: Color = Color::rgb(0xffc247, 1.0);
/// unlit lettering
const DIM: Color = Color::rgb(0xb7a3ea, 1.0);
/// the dark behind every sign
const NIGHT: Color = Color::rgb(0x0c0522, 1.0);
const SKY_TOP: Color = Color::rgb(0x090220, 1.0);
const HORIZON: Color = Color::rgb(0x471268, 1.0);
/// the backdrop's sun
const SUN_LOW: Color = Color::rgb(0xff9a3d, 1.0);
const MARGIN: f32 = 96.0;
/// The wordmark.
const LOGO_BASELINE: f32 = 172.0;
const LOGO_SIZE: f32 = 88.0;
/// The main menu.
const ITEMS: i32 = 6;
/// top of the first row
const MENU_Y: f32 = 304.0;
const ROW_H: f32 = 72.0;
const ROW_PITCH: f32 = 82.0;
const LABEL_SIZE: f32 = 44.0;
const LABEL_TRACK: f32 = 5.0;
/// tube edge to lettering: the lit label steps in by this
const LABEL_PAD: f32 = 30.0;
const TUBE_RADIUS: f32 = 18.0;
/// The preview panel.
const PANEL: Rect = Rect::new(1112.0, 236.0, 712.0, 596.0);
const PANEL_PAD: f32 = 44.0;
/// kPanel.w - 2 * kPanelPad
const PANEL_INNER: f32 = 624.0;
const PANEL_RADIUS: f32 = 28.0;
/// The track selector.
const TRACKS: i32 = 5;
const CARD: f32 = 264.0;
const CARD_GAP: f32 = 40.0;
const CARD_PITCH: f32 = CARD + CARD_GAP;
/// extra scale of the focused card
const CARD_GROW: f32 = 0.16;
const CARD_LIFT: f32 = 10.0;
const TRACK_X: f32 =
    (VIRTUAL_WIDTH - (TRACKS as f32 * CARD + (TRACKS - 1) as f32 * CARD_GAP)) / 2.0;
const TRACK_Y: f32 = 326.0;
/// the focused track's facts
const INFO_PANE: Rect = Rect::new(430.0, 656.0, 1060.0, 240.0);
const GO_SECONDS: f32 = 1.0;
/// Motion: snappy, with a little life in the highlight.
const FOCUS_OMEGA: f32 = 24.0;
/// below 1: the tube overshoots, then settles
const FOCUS_DAMPING: f32 = 0.62;
/// Focus pitches for the six entries: F E D C B A, a major scale going down.
static SCALE: [f32; 6] = [1.335, 1.26, 1.122, 1.0, 0.944, 0.841];
static TECHNIQUES: [&str; 6] = [
    "Neon from plain shapes: layered glows of falling alpha around a thin hot core",
    "Chromatic sign lettering: magenta and cyan copies either side of white, over a glow",
    "A focus tube on an underdamped spring: it overshoots, settles and follows the label width",
    "Previews that cross-fade, then assemble: bars fill, a ring sweeps, numbers count up",
    "Focus cue pitched down a major scale by menu position, panned to where it happened",
    "A second level that slides in, and a one-second launch moment with flash and zoom",
];
static TOUR: [TourStep; 22] = [
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: 0,
        nav: Direction::Down,
        capture: "career",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: 0,
        nav: Direction::Up,
        capture: "garage",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "tracks",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.42,
        press: 0,
        nav: Direction::None,
        capture: "go",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "quit",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct MenuItem {
    label: &'static str,
    /// small tracked line at the top of its preview
    caption: &'static str,
    /// nothing: the preview names the selected track
    title: &'static str,
}

static MENU: [MenuItem; 6] = [
    MenuItem {
        label: "PLAY",
        caption: "NEXT RACE",
        title: "",
    },
    MenuItem {
        label: "CAREER",
        caption: "CAREER",
        title: "Season 3",
    },
    MenuItem {
        label: "GARAGE",
        caption: "GARAGE",
        title: "VX-9 Phantom",
    },
    MenuItem {
        label: "LEADERBOARD",
        caption: "LEADERBOARD  ·  THIS WEEK",
        title: "",
    },
    MenuItem {
        label: "OPTIONS",
        caption: "OPTIONS",
        title: "Quick settings",
    },
    MenuItem {
        label: "QUIT",
        caption: "QUIT",
        title: "See you on the grid",
    },
];
const PLAY: i32 = 0;
const CAREER: i32 = 1;
const GARAGE: i32 = 2;
const LEADERBOARD: i32 = 3;
const OPTIONS: i32 = 4;
const QUIT: i32 = 5;
/// The five circuits. Covers, titles and accents come from the shared
/// catalogue; the racing facts are this design's own invention.
#[derive(Clone, Copy, Default)]
struct Track {
    /// catalogue index
    item: i32,
    line: &'static str,
    length: &'static str,
    laps: &'static str,
    best: &'static str,
    /// speed, technique, danger: 0..100
    stats: [i32; 3],
}

static TRACK_LIST: [Track; 5] = [
    Track {
        item: 3,
        line: "Container canyons and a wet quay. Brake late: the water is close.",
        length: "4.8 km",
        laps: "3",
        best: "1:43.560",
        stats: [78, 64, 52],
    },
    Track {
        item: 13,
        line: "Long sweepers under purple lamps. The road hums on the right line.",
        length: "6.1 km",
        laps: "3",
        best: "2:08.214",
        stats: [92, 48, 35],
    },
    Track {
        item: 11,
        line: "Four sectors, four tunnels, and no straight longer than a breath.",
        length: "3.9 km",
        laps: "5",
        best: "1:21.077",
        stats: [56, 95, 70],
    },
    Track {
        item: 6,
        line: "An orbital ring road. Mind the solar weather on the back straight.",
        length: "9.4 km",
        laps: "2",
        best: "3:02.845",
        stats: [98, 40, 61],
    },
    Track {
        item: 12,
        line: "Hairpins up a sleeping volcano. The summit gate closes at dawn.",
        length: "5.5 km",
        laps: "4",
        best: "2:31.392",
        stats: [61, 88, 93],
    },
];
static STAT_NAMES: [&str; 3] = ["SPEED", "TECHNIQUE", "DANGER"];
#[derive(Clone, Copy, Default)]
struct Entry {
    name: &'static str,
    time: &'static str,
    you: bool,
}

static BOARD: [Entry; 6] = [
    Entry {
        name: "KESTREL",
        time: "1:42.318",
        you: false,
    },
    Entry {
        name: "MIRA.V",
        time: "1:42.904",
        you: false,
    },
    Entry {
        name: "0XFADE",
        time: "1:43.127",
        you: false,
    },
    Entry {
        name: "NOVA-7",
        time: "1:43.560",
        you: true,
    },
    Entry {
        name: "LOWTIDE",
        time: "1:44.012",
        you: false,
    },
    Entry {
        name: "QUILL",
        time: "1:44.871",
        you: false,
    },
];
const BOARD_ROWS: i32 = 6;
/// The garage car: a side view traced with straight tubes in a 600 x 170 box.
#[derive(Clone, Copy, Default)]
struct Segment {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    /// drawn in magenta instead of cyan
    trim: bool,
}

const WHEEL_REAR: f32 = 120.0;
const WHEEL_FRONT: f32 = 478.0;
const WHEEL_Y: f32 = 130.0;
static CAR: [Segment; 18] = [
    Segment {
        x1: 79.0,
        y1: 130.0,
        x2: 22.0,
        y2: 130.0,
        trim: false,
    },
    Segment {
        x1: 22.0,
        y1: 130.0,
        x2: 16.0,
        y2: 98.0,
        trim: false,
    },
    Segment {
        x1: 16.0,
        y1: 98.0,
        x2: 150.0,
        y2: 80.0,
        trim: false,
    },
    Segment {
        x1: 150.0,
        y1: 80.0,
        x2: 222.0,
        y2: 44.0,
        trim: false,
    },
    Segment {
        x1: 222.0,
        y1: 44.0,
        x2: 328.0,
        y2: 40.0,
        trim: false,
    },
    Segment {
        x1: 328.0,
        y1: 40.0,
        x2: 424.0,
        y2: 80.0,
        trim: false,
    },
    Segment {
        x1: 424.0,
        y1: 80.0,
        x2: 548.0,
        y2: 98.0,
        trim: false,
    },
    Segment {
        x1: 548.0,
        y1: 98.0,
        x2: 588.0,
        y2: 114.0,
        trim: false,
    },
    Segment {
        x1: 588.0,
        y1: 114.0,
        x2: 586.0,
        y2: 130.0,
        trim: false,
    },
    Segment {
        x1: 586.0,
        y1: 130.0,
        x2: 519.0,
        y2: 130.0,
        trim: false,
    },
    Segment {
        x1: 437.0,
        y1: 130.0,
        x2: 161.0,
        y2: 130.0,
        trim: false,
    },
    Segment {
        x1: 16.0,
        y1: 98.0,
        x2: 10.0,
        y2: 66.0,
        trim: false,
    },
    Segment {
        x1: 2.0,
        y1: 66.0,
        x2: 58.0,
        y2: 66.0,
        trim: false,
    },
    Segment {
        x1: 236.0,
        y1: 55.0,
        x2: 320.0,
        y2: 51.0,
        trim: true,
    },
    Segment {
        x1: 320.0,
        y1: 51.0,
        x2: 396.0,
        y2: 81.0,
        trim: true,
    },
    Segment {
        x1: 396.0,
        y1: 81.0,
        x2: 190.0,
        y2: 81.0,
        trim: true,
    },
    Segment {
        x1: 190.0,
        y1: 81.0,
        x2: 236.0,
        y2: 55.0,
        trim: true,
    },
    Segment {
        x1: 150.0,
        y1: 106.0,
        x2: 420.0,
        y2: 106.0,
        trim: true,
    },
];
const CAR_SEGMENTS: i32 = CAR.len() as i32;
fn clear_of(c: Color) -> Color {
    Color::new(c.r, c.g, c.b, 0.0)
}

/// The light a tube throws around itself: three glows, each tighter and
/// stronger than the one before. A single glow reads as a blurred box; the
/// stack has the long faint tail and the bright rim of a real bloom. Draw it
/// before whatever the tube frames, because a glow also fills its inside.
fn neon_bloom(list: &DrawList, r: Rect, radius: f32, core: Color, halo: Color, power: f32) {
    list.glow(
        r.inset(-4.0),
        radius + 4.0,
        64.0,
        halo.with_alpha(0.26 * power),
    );
    list.glow(r, radius, 28.0, halo.with_alpha(0.3 * power));
    list.glow(r, radius, 11.0, core.with_alpha(0.46 * power));
}

/// The tube itself: two faint wide borders (the bloom on the inside), the
/// coloured glass, and a one-pixel white line down its middle, the hot gas.
fn neon_edge(list: &DrawList, r: Rect, radius: f32, core: Color, power: f32) {
    let none = clear_of(core);
    list.bordered_rect(r, radius, none, 10.0, core.with_alpha(0.07 * power));
    list.bordered_rect(r, radius, none, 6.0, core.with_alpha(0.15 * power));
    list.bordered_rect(
        r,
        radius,
        none,
        3.0,
        core.with_alpha((0.45 + 0.55 * power).min(1.0)),
    );
    list.bordered_rect(
        r.inset(1.0),
        radius - 1.0,
        clear_of(WHITE),
        1.0,
        WHITE.with_alpha((0.75 * power).min(1.0)),
    );
}

/// A straight tube: the same idea with capsules.
fn neon_line(list: &DrawList, x1: f32, y1: f32, x2: f32, y2: f32, color: Color, power: f32) {
    list.line(x1, y1, x2, y2, 13.0, color.with_alpha(0.06 * power));
    list.line(x1, y1, x2, y2, 7.0, color.with_alpha(0.15 * power));
    list.line(x1, y1, x2, y2, 2.8, color.with_alpha(power));
}

/// A bent tube.
fn neon_arc(
    list: &DrawList,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    start: f32,
    sweep: f32,
    color: Color,
    power: f32,
) {
    list.arc(
        cx,
        cy,
        radius + 8.0,
        thickness + 16.0,
        start,
        sweep,
        color.with_alpha(0.05 * power),
        true,
    );
    list.arc(
        cx,
        cy,
        radius + 4.0,
        thickness + 8.0,
        start,
        sweep,
        color.with_alpha(0.13 * power),
        true,
    );
    list.arc(
        cx,
        cy,
        radius,
        thickness,
        start,
        sweep,
        color.with_alpha(power),
        true,
    );
}

/// Sign lettering: a soft glow, a magenta copy to the right, a cyan copy to
/// the left, white on top. The coloured copies peek out either side of the
/// white one, which is what makes it read as light instead of as print.
fn neon_text(
    list: &DrawList,
    font: &FontRef,
    value: &str,
    x: f32,
    baseline: f32,
    size: f32,
    tracking: f32,
    align: Align,
    power: f32,
    split: f32,
) -> f32 {
    let width = font.measure(value, size, tracking);
    let mut left = x;
    if align == Align::Center {
        left = x - width * 0.5;
    } else if align == Align::Right {
        left = x - width;
    }
    // The glow is a pill thinner than its own softness, so it never reaches
    // full strength anywhere: a haze, not a box.
    let haze = Rect::new(
        left + size * 0.15,
        baseline - size * 0.6,
        width - size * 0.3,
        size * 0.5,
    );
    list.glow(
        haze,
        size * 0.25,
        size * 0.7,
        MAGENTA.with_alpha(0.46 * power),
    );
    list.glow(
        haze,
        size * 0.25,
        size * 0.32,
        CYAN.with_alpha(0.22 * power),
    );
    text(
        list,
        font,
        value,
        x + split,
        baseline + split * 0.34,
        size,
        MAGENTA.with_alpha(0.9 * power),
        align,
        tracking,
    );
    text(
        list,
        font,
        value,
        x - split,
        baseline - split * 0.34,
        size,
        CYAN.with_alpha(0.9 * power),
        align,
        tracking,
    );
    text(
        list,
        font,
        value,
        x,
        baseline,
        size,
        WHITE.with_alpha(0.3 + 0.7 * power),
        align,
        tracking,
    );
    width
}

/// A lit bar on a dark track, with a white-hot tip.
fn neon_bar(list: &DrawList, r: Rect, amount: f32, color: Color) {
    let radius = r.h * 0.5;
    list.rounded_rect(r, radius, WHITE.with_alpha(0.12));
    if amount <= 0.0 {
        return;
    }
    let lit = Rect::new(r.x, r.y, r.h.max(r.w * amount.min(1.0)), r.h);
    list.glow(lit, radius, 18.0, color.with_alpha(0.22));
    list.glow(lit, radius, 7.0, color.with_alpha(0.35));
    list.rounded_rect(lit, radius, color);
    list.circle(
        lit.x + lit.w - radius,
        lit.cy(),
        radius * 0.62,
        WHITE.with_alpha(0.9),
    );
}

/// A dark pane with a thin magenta tube around it: quieter than the focus
/// tube, so there is still only one brightest thing on the screen.
fn neon_pane(list: &DrawList, r: Rect, radius: f32) {
    list.glow(r, radius, 46.0, MAGENTA.with_alpha(0.11));
    list.shadow(
        Rect::new(r.x, r.y + 16.0, r.w, r.h),
        radius,
        40.0,
        Color::rgb(0x000000, 0.45),
    );
    list.gradient_rect(
        r,
        radius,
        Color::rgb(0x1a0a3c, 0.94),
        NIGHT.with_alpha(0.95),
    );
    list.bordered_rect(r, radius, clear_of(MAGENTA), 5.0, MAGENTA.with_alpha(0.12));
    list.bordered_rect(r, radius, clear_of(MAGENTA), 2.0, MAGENTA.with_alpha(0.75));
}

/// The hint row on a small dark plate: the floor's bright lines run under
/// that corner, and a hint must never be the thing that is hard to read.
fn hint_plate(list: &DrawList, fonts: &Fonts, hints: &[Hint], count: i32) {
    let layout = HintLayout::default();
    let mut width: f32 = 0.0;
    for i in 0..count {
        width += button_width(hints[i as usize].button, layout.size)
            + 12.0
            + fonts
                .regular
                .measure(hints[i as usize].label, layout.text_size, 0.0)
            + (if i + 1 < count { layout.item_gap } else { 0.0 });
    }
    let right = VIRTUAL_WIDTH - MARGIN;
    let plate = Rect::new(right - width - 22.0, layout.cy - 32.0, width + 44.0, 64.0);
    list.rounded_rect(plate, 32.0, NIGHT.with_alpha(0.78));
    list.bordered_rect(plate, 32.0, clear_of(MAGENTA), 1.5, MAGENTA.with_alpha(0.4));
    draw_hints(
        list,
        fonts,
        &GlyphStyle::dark(),
        hints,
        count,
        right,
        true,
        layout,
    );
}

/// How brightly the sign burns. It stutters while it strikes, then breathes;
/// now and then it dips for a few frames, as tubes do.
fn sign_power(age: f32, clock: f32, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    if age < 0.07 {
        return 0.0;
    }
    if age < 0.13 {
        return 0.9;
    }
    if age < 0.21 {
        return 0.12;
    }
    if age < 0.29 {
        return 0.8;
    }
    if age < 0.34 {
        return 0.25;
    }
    let strike = cubic_out((age - 0.34) / 0.3);
    let mut power = (0.86 + 0.14 * breathe(clock, 3.4)) * (0.6 + 0.4 * strike);
    let phase = clock % 7.3;
    if age > 2.0 && (phase > 5.0 && phase < 5.05 || phase > 5.12 && phase < 5.16) {
        power *= 0.55;
    }
    power
}

struct Neon {
    context: Context,
    /// menu label widths, measured once
    label_w: [f32; 6],
    /// seconds since enter(): the entrance and the sign striking
    age: f32,
    /// free-running, for idle light
    clock: f32,
    /// the backdrop's time: runs faster during "GO"
    road: f32,
    /// Main menu.
    focus: i32,
    /// the focus tube: overshoots a little on the way
    tube_y: Bounce,
    tube_w: Spring,
    /// 0..1 per entry: label shift and brightness
    item_focus: [Spring; 6],
    press: Pulse,
    refuse: Pulse,
    refuse_dx: f32,
    refuse_dy: f32,
    /// Preview panel.
    /// the preview on show
    shown: i32,
    /// ... and the one fading out
    previous: i32,
    swap: Timer,
    /// seconds since the preview on show appeared
    preview_age: f32,
    /// Track selector.
    in_tracks: bool,
    /// 0 main menu, 1 track selector
    level: Spring,
    track: i32,
    frame_x: Bounce,
    card_focus: [Spring; 5],
    track_shown: i32,
    track_previous: i32,
    track_swap: Timer,
    track_direction: f32,
    /// the launch moment
    go: Timer,
    /// Quit dialog.
    dialog_open: bool,
    dialog: Spring,
    /// 0 no, 1 yes
    choice: i32,
    choice_position: Spring,
}

impl Neon {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            label_w: [0.0; 6],
            age: 0.0,
            clock: 0.0,
            road: 0.0,
            focus: 0,
            tube_y: Bounce::default(),
            tube_w: Spring::default(),
            item_focus: [Spring::DEFAULT; 6],
            press: Pulse::default(),
            refuse: Pulse::default(),
            refuse_dx: 0.0,
            refuse_dy: 0.0,
            shown: 0,
            previous: 0,
            swap: Timer::default(),
            preview_age: 0.0,
            in_tracks: false,
            level: Spring::default(),
            track: 0,
            frame_x: Bounce::default(),
            card_focus: [Spring::DEFAULT; 5],
            track_shown: 0,
            track_previous: 0,
            track_swap: Timer::default(),
            track_direction: 1.0,
            go: Timer::default(),
            dialog_open: false,
            dialog: Spring::default(),
            choice: 0,
            choice_position: Spring::default(),
        };
        for i in 0..ITEMS {
            this.label_w[i as usize] =
                context
                    .fonts
                    .display
                    .measure(MENU[i as usize].label, LABEL_SIZE, LABEL_TRACK);
        }
        this.tube_y.snap(Self::row_y(0));
        this.tube_w.snap(this.tube_width(0));
        this.item_focus[0].snap(1.0);
        this.card_focus[0].snap(1.0);
        this.frame_x.snap(Self::card_cx(0));
        this
    }

    fn track_item(&self, track: i32) -> &Item {
        self.context
            .catalog
            .at(TRACK_LIST[track as usize].item as usize)
    }

    fn row_y(index: i32) -> f32 {
        MENU_Y + index as f32 * ROW_PITCH
    }

    fn tube_width(&self, index: i32) -> f32 {
        self.label_w[index as usize] + 2.0 * LABEL_PAD
    }

    fn card_cx(index: i32) -> f32 {
        TRACK_X + index as f32 * CARD_PITCH + CARD * 0.5
    }

    fn refuse(&mut self, feedback: &mut Feedback, dx: f32, dy: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.refuse.trigger(1.0);
        self.refuse_dx = dx;
        self.refuse_dy = dy;
    }

    fn update_menu(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let step = if input.nav == Direction::Down { 1 } else { -1 };
            let next = self.focus + step;
            if (0..ITEMS).contains(&next) {
                self.focus = next;
                // Each entry has its own note; going down the menu goes down the scale.
                feedback.play(
                    Cue::Focus,
                    SCALE[self.focus as usize],
                    pan_for_x(MARGIN + self.tube_width(self.focus) * 0.5),
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(feedback, 0.0, step as f32);
            }
        }
        if input.is_pressed(Action::Confirm) {
            if self.focus == PLAY {
                self.in_tracks = true;
                feedback.play(Cue::Open, 1.0, 0.0, 1.0);
            } else if self.focus == QUIT {
                self.dialog_open = true;
                self.choice = 0; // the safe answer
                self.choice_position.snap(0.0);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            } else {
                feedback.play(Cue::Select, SCALE[self.focus as usize], 0.0, 1.0);
                self.press.trigger(1.0);
            }
        }
    }

    fn update_tracks(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let step = if input.nav == Direction::Right { 1 } else { -1 };
            let next = self.track + step;
            if (0..TRACKS).contains(&next) {
                self.track = next;
                self.track_direction = step as f32;
                feedback.play(Cue::Focus, 1.0, pan_for_x(Self::card_cx(self.track)), 1.0);
            } else if !input.nav_repeat {
                self.refuse(feedback, step as f32, 0.0);
            }
        }
        if input.is_pressed(Action::Confirm) {
            feedback.play(Cue::Launch, 1.0, 0.0, 1.0);
            feedback.rumble(0.7, 0.18);
            self.go.start(GO_SECONDS);
            self.press.trigger(1.0);
        } else if input.is_pressed(Action::Back) {
            self.in_tracks = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.preview_age = -0.15; // the panel slides back in and assembles again
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let step = if input.nav == Direction::Right { 1 } else { -1 };
            let next = self.choice + step;
            if (0..=1).contains(&next) {
                self.choice = next;
                feedback.play(Cue::Focus, 1.0, if next == 0 { -0.15 } else { 0.15 }, 1.0);
            } else if !input.nav_repeat {
                self.refuse(feedback, step as f32, 0.0);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.dialog_open = false;
            if self.choice == 0 {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
            } else {
                // A reference app has nowhere to quit to: the sign goes dark
                // and strikes again, as the game would on its next start.
                feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                self.age = 0.0;
                self.preview_age = -0.3;
                self.focus = PLAY;
                self.tube_y.snap(Self::row_y(self.focus));
                self.tube_w.snap(self.tube_width(self.focus));
            }
        } else if input.is_pressed(Action::Back) {
            self.dialog_open = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn draw_logo(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let power = sign_power(self.age, self.clock, reduced);
        let in_ = stagger(self.age, 0, 0.05, 0.4);
        list.push_opacity(in_);
        let width = neon_text(
            list,
            &fonts.display,
            "LUMEN DRIFT",
            MARGIN - 4.0,
            LOGO_BASELINE,
            LOGO_SIZE,
            4.0,
            Align::Left,
            power,
            3.0,
        );
        // The tagline and a short rule finish the sign.
        let tag = text(
            list,
            &fonts.semibold,
            "MIDNIGHT GRAND PRIX",
            MARGIN,
            LOGO_BASELINE + 44.0,
            18.0,
            CYAN.with_alpha(0.5 + 0.5 * power),
            Align::Left,
            8.0,
        );
        neon_line(
            list,
            MARGIN + tag + 20.0,
            LOGO_BASELINE + 38.0,
            MARGIN + width - 12.0,
            LOGO_BASELINE + 38.0,
            MAGENTA,
            0.3 + 0.7 * power,
        );
        list.pop_opacity();
    }

    /// Who is playing: a small plate in the top-right corner.
    fn draw_driver(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 2, 0.06, 0.5);
        list.push_opacity(in_);
        let cx = 1824.0 - 30.0;
        let cy = 128.0
            - (if self.context.settings.get().reduced_motion {
                0.0
            } else {
                10.0 * (1.0 - in_)
            });
        list.glow(
            Rect::new(cx - 30.0, cy - 30.0, 60.0, 60.0),
            30.0,
            22.0,
            CYAN.with_alpha(0.25),
        );
        list.circle(cx, cy, 30.0, NIGHT.with_alpha(0.85));
        list.ring(cx, cy, 30.0, 2.5, CYAN);
        text(
            list,
            &fonts.semibold,
            "N",
            cx,
            cy + 9.0,
            26.0,
            WHITE,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "NOVA-7",
            cx - 50.0,
            cy - 2.0,
            26.0,
            WHITE,
            Align::Right,
            2.0,
        );
        text(
            list,
            &fonts.semibold,
            "LEVEL 42  ·  12,480 CR",
            cx - 50.0,
            cy + 24.0,
            16.0,
            DIM.with_alpha(0.85),
            Align::Right,
            3.0,
        );
        list.pop_opacity();
    }

    fn draw_menu(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.level.value;
        let alpha = clamp01(1.0 - 1.7 * t);
        if alpha <= 0.01 {
            return;
        }
        let slide = if reduced { 0.0 } else { -520.0 * t };
        list.push_opacity(alpha);
        // The one tube. It grows a little when pressed and shivers when refused.
        let lit = stagger(self.age, 4, 0.06, 0.4);
        let power = lit
            * (0.85
                + 0.15
                    * (if reduced {
                        1.0
                    } else {
                        breathe(self.clock, 2.4)
                    }))
            + 0.5 * self.press.value;
        let nudge = shake(self.refuse.value, self.clock, 9.0, 9.0);
        let tube = Rect::new(
            MARGIN + slide + nudge * self.refuse_dx,
            self.tube_y.value + nudge.abs() * self.refuse_dy,
            self.tube_w.value,
            ROW_H,
        )
        .inset(-5.0 * self.press.value);
        neon_bloom(list, tube, TUBE_RADIUS, CYAN, MAGENTA, power);
        list.rounded_rect(tube, TUBE_RADIUS, NIGHT.with_alpha(0.72 * lit));
        neon_edge(list, tube, TUBE_RADIUS, CYAN, power);
        for i in 0..ITEMS {
            let in_ = stagger(self.age, 2 + i, 0.055, 0.45);
            let f = self.item_focus[i as usize].value;
            let x =
                MARGIN + LABEL_PAD * f + slide - (if reduced { 0.0 } else { 48.0 * (1.0 - in_) });
            let baseline = Self::row_y(i) + ROW_H * 0.5 + 0.35 * LABEL_SIZE;
            list.push_opacity(in_);
            if f > 0.02 {
                // The lit label throws its own light inside the tube.
                let haze = Rect::new(
                    x + 10.0,
                    baseline - 26.0,
                    self.label_w[i as usize] - 20.0,
                    16.0,
                );
                list.glow(haze, 8.0, 24.0, CYAN.with_alpha(0.3 * f));
            }
            text(
                list,
                &fonts.display,
                MENU[i as usize].label,
                x,
                baseline,
                LABEL_SIZE,
                mix(DIM.with_alpha(0.62), WHITE, f),
                Align::Left,
                LABEL_TRACK,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    /// Entrance progress of the nth part of a preview, and the progress of a
    /// number counting up. `age` is the time since the preview appeared; the
    /// preview that is fading out is drawn with a large age, fully assembled.
    fn part(&self, age: f32, index: i32) -> f32 {
        if self.context.settings.get().reduced_motion {
            return 1.0;
        }
        stagger(age, index, 0.07, 0.45)
    }

    fn count(&self, age: f32, delay: f32) -> f32 {
        if self.context.settings.get().reduced_motion {
            return 1.0;
        }
        cubic_out((age - delay) / 0.9)
    }

    /// One "LABEL ====---- 86" row; the bar fills and the number counts with it.
    fn draw_stat(
        &self,
        list: &DrawList,
        x: f32,
        y: f32,
        label: &str,
        value: i32,
        appear: f32,
        progress: f32,
        color: Color,
    ) {
        let fonts = &self.context.fonts;
        list.push_opacity(appear);
        text(
            list,
            &fonts.semibold,
            label,
            x,
            y + 6.0,
            17.0,
            WHITE.with_alpha(0.72),
            Align::Left,
            3.0,
        );
        let shown = value as f32 * progress;
        neon_bar(
            list,
            Rect::new(x + 188.0, y - 5.0, PANEL_INNER - 188.0 - 76.0, 10.0),
            shown / 100.0,
            color,
        );
        let words = format!("{}", (shown + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            x + PANEL_INNER,
            y + 8.0,
            26.0,
            WHITE,
            Align::Right,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_panel(&self, list: &DrawList) {
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.level.value;
        let alpha = clamp01(1.0 - 1.7 * t);
        if alpha <= 0.01 {
            return;
        }
        let in_ = stagger(self.age, 5, 0.06, 0.5);
        list.push_opacity(alpha * in_);
        list.push_transform(
            1.0,
            0.0,
            0.0,
            if reduced { 0.0 } else { 460.0 * t },
            if reduced { 0.0 } else { 36.0 * (1.0 - in_) },
        );
        neon_pane(list, PANEL, PANEL_RADIUS);
        if self.swap.running {
            // The old preview leaves quickly to the left; the new one arrives
            // a beat later from the right and then assembles.
            let s = self.swap.progress();
            let away = if reduced {
                0.0
            } else {
                -30.0 * cubic_in(s * 2.2)
            };
            self.draw_preview(list, self.previous, 1.0 - smoothstep(s * 2.2), away, 10.0);
            let arrive = clamp01((s - 0.3) / 0.7);
            self.draw_preview(
                list,
                self.shown,
                smoothstep(arrive),
                if reduced {
                    0.0
                } else {
                    40.0 * (1.0 - quint_out(arrive))
                },
                self.preview_age,
            );
        } else {
            self.draw_preview(list, self.shown, 1.0, 0.0, self.preview_age);
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_preview(&self, list: &DrawList, index: i32, alpha: f32, slide: f32, age: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let x = PANEL.x + PANEL_PAD + slide;
        let y = PANEL.y;
        list.push_opacity(alpha);
        let mut title = MENU[index as usize].title;
        if title.is_empty() {
            title = self.track_item(self.track).title;
        }
        list.push_opacity(self.part(age, 0));
        text(
            list,
            &fonts.semibold,
            MENU[index as usize].caption,
            x,
            y + 62.0,
            18.0,
            CYAN,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(title, 44.0, PANEL_INNER, 0.0),
            x - 2.0,
            y + 118.0,
            44.0,
            WHITE,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        match index {
            it if it == PLAY => {
                self.draw_preview_play(list, x, y, age);
            }
            it if it == CAREER => {
                self.draw_preview_career(list, x, y, age);
            }
            it if it == GARAGE => {
                self.draw_preview_garage(list, x, y, age);
            }
            it if it == LEADERBOARD => {
                self.draw_preview_board(list, x, y, age);
            }
            it if it == OPTIONS => {
                self.draw_preview_options(list, x, y, age);
            }
            _ => {
                self.draw_preview_quit(list, x, y, age);
            }
        }
        list.pop_opacity();
    }

    /// PLAY: the track that Cross would start, with its three ratings.
    fn draw_preview_play(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let fonts = &self.context.fonts;
        let track = &TRACK_LIST[self.track as usize];
        let it = self.track_item(self.track);
        let art_in = self.part(age, 1);
        let art = Rect::new(x, y + 152.0 + 16.0 * (1.0 - art_in), 216.0, 216.0);
        list.push_opacity(art_in);
        list.glow(art, 18.0, 26.0, it.accent.with_alpha(0.3));
        list.image(it.cover, art, CANVAS_UV, WHITE, 18.0);
        list.bordered_rect(art, 18.0, clear_of(CYAN), 2.0, CYAN.with_alpha(0.85));
        list.pop_opacity();
        let tx = x + 248.0;
        list.push_opacity(self.part(age, 2));
        paragraph(
            list,
            &fonts.regular,
            track.line,
            tx,
            y + 184.0,
            24.0,
            PANEL_INNER - 248.0,
            34.0,
            WHITE.with_alpha(0.86),
            3,
            Align::Left,
        );
        list.pop_opacity();
        let labels = ["LENGTH", "LAPS", "BEST"];
        let values = [track.length, track.laps, track.best];
        let columns = [0.0, 132.0, 232.0];
        list.push_opacity(self.part(age, 3));
        for i in 0_i32..3 {
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                tx + columns[i as usize],
                y + 318.0,
                15.0,
                WHITE.with_alpha(0.55),
                Align::Left,
                3.0,
            );
            text(
                list,
                &fonts.mono,
                values[i as usize],
                tx + columns[i as usize],
                y + 354.0,
                26.0,
                if i == 2 { SUN } else { WHITE },
                Align::Left,
                0.0,
            );
        }
        list.pop_opacity();
        for i in 0_i32..3 {
            self.draw_stat(
                list,
                x,
                y + 432.0 + i as f32 * 50.0,
                STAT_NAMES[i as usize],
                track.stats[i as usize],
                self.part(age, 4 + i),
                self.count(age, 0.25 + 0.08 * i as f32),
                if i == 2 { MAGENTA } else { CYAN },
            );
        }
    }

    /// CAREER: a ring that sweeps to the season's progress while the number
    /// in its middle counts up to it.
    fn draw_preview_career(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let fonts = &self.context.fonts;
        const DONE: f32 = 0.64;
        let progress = self.count(age, 0.15);
        let cx = x + 150.0;
        let cy = y + 356.0;
        list.push_opacity(self.part(age, 1));
        list.arc(
            cx,
            cy,
            136.0,
            14.0,
            0.0,
            2.0 * PI,
            WHITE.with_alpha(0.1),
            true,
        );
        neon_arc(
            list,
            cx,
            cy,
            136.0,
            14.0,
            0.0,
            2.0 * PI * DONE * progress,
            CYAN,
            1.0,
        );
        list.arc(
            cx,
            cy,
            131.0,
            3.0,
            0.0,
            2.0 * PI * DONE * progress,
            WHITE.with_alpha(0.7),
            true,
        );
        let words = format!("{}%", (DONE * 100.0 * progress + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            cx,
            cy + 14.0,
            60.0,
            WHITE,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "COMPLETE",
            cx + 2.0,
            cy + 50.0,
            15.0,
            WHITE.with_alpha(0.6),
            Align::Center,
            4.0,
        );
        list.pop_opacity();
        #[derive(Clone, Copy, Default)]
        struct Row {
            label: &'static str,
            value: i32,
            /// " / 22", or nothing
            of: &'static str,
        }

        let rows = [
            Row {
                label: "EVENTS WON",
                value: 14,
                of: " / 22",
            },
            Row {
                label: "PODIUMS",
                value: 19,
                of: "",
            },
            Row {
                label: "STARS",
                value: 31,
                of: " / 66",
            },
        ];
        let rx = x + 360.0;
        for i in 0_i32..3 {
            let in_ = self.part(age, 2 + i);
            let ry = y + 232.0 + i as f32 * 108.0 + 14.0 * (1.0 - in_);
            let n = self.count(age, 0.2 + 0.1 * i as f32);
            list.push_opacity(in_);
            text(
                list,
                &fonts.semibold,
                rows[i as usize].label,
                rx,
                ry,
                16.0,
                WHITE.with_alpha(0.6),
                Align::Left,
                3.0,
            );
            let words = format!("{}", (rows[i as usize].value as f32 * n + 0.5) as i32);
            let w = text(
                list,
                &fonts.mono,
                &words,
                rx,
                ry + 50.0,
                44.0,
                if i == 0 { SUN } else { WHITE },
                Align::Left,
                0.0,
            );
            if !rows[i as usize].of.is_empty() {
                text(
                    list,
                    &fonts.mono,
                    rows[i as usize].of,
                    rx + w,
                    ry + 50.0,
                    26.0,
                    WHITE.with_alpha(0.55),
                    Align::Left,
                    0.0,
                );
            }
            list.pop_opacity();
        }
    }

    /// GARAGE: the car is traced tube by tube, then its three ratings fill.
    fn draw_preview_garage(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let reduced = self.context.settings.get().reduced_motion;
        let ox = x + 12.0;
        let oy = y + 176.0;
        // The road under it.
        list.push_opacity(self.part(age, 1));
        neon_line(
            list,
            ox - 4.0,
            oy + 170.0,
            ox + 604.0,
            oy + 170.0,
            MAGENTA,
            0.8,
        );
        list.pop_opacity();
        for i in 0..CAR_SEGMENTS {
            let s = CAR[i as usize];
            let drawn = if reduced {
                1.0
            } else {
                stagger(age, i, 0.035, 0.3)
            };
            if drawn <= 0.0 {
                continue;
            }
            // Each tube grows from its first end to its second.
            neon_line(
                list,
                ox + s.x1,
                oy + s.y1,
                ox + lerp(s.x1, s.x2, drawn),
                oy + lerp(s.y1, s.y2, drawn),
                if s.trim { MAGENTA } else { CYAN },
                drawn,
            );
        }
        let wheels = if reduced {
            1.0
        } else {
            stagger(age, 6, 0.035, 0.5)
        };
        list.push_opacity(wheels);
        for wheel in [WHEEL_REAR, WHEEL_FRONT] {
            // Arch over the wheel, from nine o'clock across the top.
            neon_arc(
                list,
                ox + wheel,
                oy + WHEEL_Y,
                42.0,
                3.0,
                -0.5 * PI,
                PI * wheels,
                CYAN,
                1.0,
            );
            list.ring(ox + wheel, oy + WHEEL_Y, 31.0, 9.0, CYAN.with_alpha(0.12));
            list.ring(ox + wheel, oy + WHEEL_Y, 28.0, 3.0, WHITE.with_alpha(0.9));
            list.ring(ox + wheel, oy + WHEEL_Y, 12.0, 2.5, MAGENTA);
        }
        // Headlight.
        list.glow(
            Rect::new(ox + 574.0, oy + 106.0, 16.0, 8.0),
            4.0,
            26.0,
            SUN.with_alpha(0.5),
        );
        list.rounded_rect(Rect::new(ox + 572.0, oy + 106.0, 16.0, 7.0), 3.5, SUN);
        list.pop_opacity();
        let names = ["SPEED", "GRIP", "BOOST"];
        let values = [86, 72, 94];
        for i in 0_i32..3 {
            self.draw_stat(
                list,
                x,
                y + 432.0 + i as f32 * 50.0,
                names[i as usize],
                values[i as usize],
                self.part(age, 4 + i),
                self.count(age, 0.3 + 0.08 * i as f32),
                if i == 2 { MAGENTA } else { CYAN },
            );
        }
    }

    /// LEADERBOARD: six rows; the times are monospaced so the columns hold.
    fn draw_preview_board(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        for i in 0..BOARD_ROWS {
            let entry = &BOARD[i as usize];
            let in_ = self.part(age, 1 + i);
            let row = Rect::new(
                x + (if reduced { 0.0 } else { 28.0 * (1.0 - in_) }),
                y + 150.0 + i as f32 * 68.0,
                PANEL_INNER,
                58.0,
            );
            list.push_opacity(in_);
            if entry.you {
                list.glow(row, 14.0, 16.0, CYAN.with_alpha(0.22));
                list.rounded_rect(row, 14.0, Color::rgb(0x0f2a4a, 0.9));
                list.bordered_rect(row, 14.0, clear_of(CYAN), 2.0, CYAN);
            } else {
                list.rounded_rect(row, 14.0, WHITE.with_alpha(0.055));
            }
            let baseline = row.cy() + 9.0;
            let words = format!("{:02}", i + 1);
            text(
                list,
                &fonts.mono,
                &words,
                row.x + 22.0,
                baseline,
                24.0,
                if i == 0 { SUN } else { WHITE.with_alpha(0.6) },
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.semibold,
                entry.name,
                row.x + 84.0,
                baseline,
                26.0,
                WHITE.with_alpha(if entry.you { 1.0 } else { 0.88 }),
                Align::Left,
                2.0,
            );
            if entry.you {
                text(
                    list,
                    &fonts.semibold,
                    "YOU",
                    row.x + 226.0,
                    baseline - 1.0,
                    15.0,
                    CYAN,
                    Align::Left,
                    3.0,
                );
            }
            if i == 0 {
                list.star(row.x + 236.0, row.cy(), 10.0, SUN, 0.0);
            }
            text(
                list,
                &fonts.mono,
                entry.time,
                row.x + row.w - 22.0,
                baseline,
                26.0,
                if entry.you {
                    WHITE
                } else {
                    WHITE.with_alpha(0.88)
                },
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
    }

    /// OPTIONS: the app's real settings, shown as the switches they would be.
    fn draw_preview_options(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let fonts = &self.context.fonts;
        let settings = self.context.settings.get();
        let labels = ["Reduce motion", "Controller rumble", "Light bar", "Music"];
        let states = [
            settings.reduced_motion,
            settings.haptics,
            settings.light_bar,
        ];
        for i in 0_i32..4 {
            let in_ = self.part(age, 1 + i);
            let top = y + 156.0 + i as f32 * 86.0 + 14.0 * (1.0 - in_);
            let cy = top + 36.0;
            list.push_opacity(in_);
            if i > 0 {
                list.rounded_rect(
                    Rect::new(x, top - 7.0, PANEL_INNER, 1.5),
                    0.0,
                    WHITE.with_alpha(0.1),
                );
            }
            text(
                list,
                &fonts.regular,
                labels[i as usize],
                x,
                cy + 10.0,
                28.0,
                WHITE.with_alpha(0.92),
                Align::Left,
                0.0,
            );
            if i < 3 {
                // The thumb travels to its side with a small overshoot as the
                // row arrives, so "on" is seen happening.
                let on = states[i as usize];
                let travel = if on {
                    back_out(self.count(age, 0.2 + 0.1 * i as f32) * 1.6)
                } else {
                    0.0
                };
                let pill = Rect::new(x + PANEL_INNER - 84.0, cy - 20.0, 84.0, 40.0);
                if on {
                    list.glow(pill, 20.0, 14.0, CYAN.with_alpha(0.3 * travel));
                    list.bordered_rect(pill, 20.0, CYAN.with_alpha(0.22), 2.5, CYAN);
                } else {
                    list.bordered_rect(
                        pill,
                        20.0,
                        WHITE.with_alpha(0.04),
                        2.5,
                        WHITE.with_alpha(0.32),
                    );
                }
                list.circle(
                    pill.x + 20.0 + 44.0 * travel,
                    cy,
                    13.0,
                    if on { WHITE } else { WHITE.with_alpha(0.5) },
                );
                text(
                    list,
                    &fonts.semibold,
                    if on { "ON" } else { "OFF" },
                    pill.x - 18.0,
                    cy + 6.0,
                    16.0,
                    if on { CYAN } else { WHITE.with_alpha(0.5) },
                    Align::Right,
                    3.0,
                );
            } else {
                // Ten lamps for the volume, lit one after the other.
                let volume = settings.music_volume.clamp(0, 10);
                let lit = volume as f32 * self.count(age, 0.45);
                let right = x + PANEL_INNER - 52.0;
                for k in 0_i32..10 {
                    let lamp = Rect::new(right - (10 - k) as f32 * 24.0, cy - 12.0, 16.0, 24.0);
                    let glow = clamp01(lit - k as f32);
                    list.rounded_rect(lamp, 4.0, WHITE.with_alpha(0.12));
                    if glow > 0.0 {
                        list.glow(lamp, 4.0, 10.0, MAGENTA.with_alpha(0.3 * glow));
                        list.rounded_rect(lamp, 4.0, MAGENTA.with_alpha(glow));
                    }
                }
                let words = format!("{}", (lit + 0.5) as i32);
                text(
                    list,
                    &fonts.mono,
                    &words,
                    x + PANEL_INNER,
                    cy + 9.0,
                    26.0,
                    WHITE,
                    Align::Right,
                    0.0,
                );
            }
            list.pop_opacity();
        }
        list.push_opacity(self.part(age, 5));
        text(
            list,
            &fonts.regular,
            "Live values from this app's settings.",
            x,
            y + 548.0,
            20.0,
            WHITE.with_alpha(0.55),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// QUIT: a short farewell. The session clock is the app's real uptime.
    fn draw_preview_quit(&self, list: &DrawList, x: f32, y: f32, age: f32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let icon_in = self.part(age, 1);
        let cx = x + 92.0;
        let cy = y + 270.0;
        let power = icon_in
            * (if reduced {
                1.0
            } else {
                0.8 + 0.2 * breathe(self.clock, 2.0)
            });
        // A power symbol: a ring open at the top and a bar through the gap.
        neon_arc(
            list,
            cx,
            cy,
            72.0,
            8.0,
            0.6,
            (2.0 * PI - 1.2) * icon_in,
            MAGENTA,
            power,
        );
        neon_line(
            list,
            cx,
            cy - 84.0,
            cx,
            cy - 84.0 + 60.0 * icon_in,
            MAGENTA,
            power,
        );
        list.push_opacity(self.part(age, 2));
        paragraph(
            list,
            &fonts.regular,
            "Your career is saved at the last checkpoint. The lights stay on until you come back.",
            x + 216.0,
            y + 228.0,
            26.0,
            PANEL_INNER - 216.0,
            38.0,
            WHITE.with_alpha(0.88),
            4,
            Align::Left,
        );
        list.pop_opacity();
        let seconds = self.context.telemetry.borrow().uptime.min(359999.0) as i32;
        let words = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        let labels = ["THIS SESSION", "LAST CHECKPOINT"];
        let values = [words.as_str(), self.track_item(self.track).title];
        for i in 0_i32..2 {
            let in_ = self.part(age, 3 + i);
            let top = y + 412.0 + i as f32 * 76.0 + 12.0 * (1.0 - in_);
            list.push_opacity(in_);
            list.rounded_rect(
                Rect::new(x, top, PANEL_INNER, 1.5),
                0.0,
                WHITE.with_alpha(0.1),
            );
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                x,
                top + 46.0,
                16.0,
                WHITE.with_alpha(0.6),
                Align::Left,
                3.0,
            );
            text(
                list,
                if i == 0 { &fonts.mono } else { &fonts.semibold },
                values[i as usize],
                x + PANEL_INNER,
                top + 48.0,
                26.0,
                if i == 0 { SUN } else { WHITE },
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn draw_track_info(&self, list: &DrawList, index: i32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let track = &TRACK_LIST[index as usize];
        let cx = 960.0 + slide;
        list.push_opacity(alpha);
        text(
            list,
            &fonts.display,
            self.track_item(index).title,
            cx,
            INFO_PANE.y + 74.0,
            48.0,
            WHITE,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &fonts
                .regular
                .font
                .fit(track.line, 26.0, INFO_PANE.w - 96.0, 0.0),
            cx,
            INFO_PANE.y + 118.0,
            26.0,
            WHITE.with_alpha(0.82),
            Align::Center,
            0.0,
        );
        let labels = ["LENGTH", "LAPS", "BEST LAP"];
        let values = [track.length, track.laps, track.best];
        for i in 0_i32..3 {
            let column = cx + (i - 1) as f32 * 230.0;
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                column,
                INFO_PANE.y + 170.0,
                15.0,
                WHITE.with_alpha(0.55),
                Align::Center,
                3.0,
            );
            text(
                list,
                &fonts.mono,
                values[i as usize],
                column,
                INFO_PANE.y + 206.0,
                28.0,
                if i == 2 { SUN } else { WHITE },
                Align::Center,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_tracks(&self, list: &DrawList) {
        let t = self.level.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        // The cards fan in from the right: the further right, the later.
        let slide = if reduced { 0.0 } else { (1.0 - t) * 300.0 };
        let fan = |index: f32| -> f32 { slide * (1.0 + 0.3 * index) };
        list.push_opacity(smoothstep(t));
        text(
            list,
            &fonts.semibold,
            "SELECT TRACK",
            TRACK_X + fan(0.0),
            282.0,
            20.0,
            CYAN,
            Align::Left,
            6.0,
        );
        let words = format!("{} / {}", self.track + 1, TRACKS);
        text(
            list,
            &fonts.mono,
            &words,
            TRACK_X + TRACKS as f32 * CARD_PITCH - CARD_GAP + fan(4.0),
            282.0,
            22.0,
            WHITE.with_alpha(0.7),
            Align::Right,
            0.0,
        );
        // The frame is one tube that glides from card to card. Its bloom goes
        // under the covers, its glass over them.
        let position = (self.frame_x.value - Self::card_cx(0)) / CARD_PITCH;
        let size = CARD * (1.0 + CARD_GROW) + 20.0 + 12.0 * self.press.value;
        let nudge = shake(self.refuse.value, self.clock, 14.0, 9.0) * self.refuse_dx;
        let frame = Rect::new(
            self.frame_x.value + fan(position) + nudge - size * 0.5,
            TRACK_Y + CARD * 0.5 - CARD_LIFT - size * 0.5,
            size,
            size,
        );
        let power = 0.85
            + 0.15
                * (if reduced {
                    1.0
                } else {
                    breathe(self.clock, 2.4)
                })
            + 0.6 * self.press.value;
        neon_bloom(list, frame, 32.0, CYAN, MAGENTA, power);
        // Resting cards first, then the focused one on top of its neighbours.
        for pass in 0_i32..2 {
            for i in 0..TRACKS {
                if (i == self.track) != (pass == 1) {
                    continue;
                }
                let it = self.track_item(i);
                let f = self.card_focus[i as usize].value;
                let card = CARD * (1.0 + CARD_GROW * f);
                let r = Rect::new(
                    Self::card_cx(i) + fan(i as f32) + (if i == self.track { nudge } else { 0.0 })
                        - card * 0.5,
                    TRACK_Y + CARD * 0.5 - CARD_LIFT * f - card * 0.5,
                    card,
                    card,
                );
                if f > 0.02 {
                    list.shadow(
                        Rect::new(r.x, r.y + 20.0, r.w, r.h),
                        24.0,
                        36.0,
                        Color::rgb(0x000000, 0.55 * f),
                    );
                }
                // Unlit cards sit back: darker, with a faint magenta rim.
                let light = 0.5 + 0.5 * f;
                list.image(
                    it.cover,
                    r,
                    CANVAS_UV,
                    Color::new(light, light, light, 1.0),
                    24.0,
                );
                list.bordered_rect(
                    r,
                    24.0,
                    clear_of(MAGENTA),
                    2.0,
                    MAGENTA.with_alpha(0.45 * (1.0 - f)),
                );
            }
        }
        neon_edge(list, frame, 32.0, CYAN, power);
        // The facts of the focused track cross-fade on a pane of their own,
        // sliding the way the frame moved.
        let rise = if reduced { 0.0 } else { (1.0 - t) * 60.0 };
        list.push_transform(1.0, 0.0, 0.0, 0.0, rise);
        neon_pane(list, INFO_PANE, PANEL_RADIUS);
        if self.track_swap.running {
            let s = self.track_swap.progress();
            let way = if reduced { 0.0 } else { self.track_direction };
            self.draw_track_info(
                list,
                self.track_previous,
                1.0 - smoothstep(s * 2.2),
                -36.0 * way * cubic_in(s * 2.2),
            );
            let arrive = clamp01((s - 0.25) / 0.75);
            self.draw_track_info(
                list,
                self.track_shown,
                smoothstep(arrive),
                44.0 * way * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_track_info(list, self.track_shown, 1.0, 0.0);
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// The launch: a white flash, the floor rushing, streaks from the centre
    /// and "GO" punching in, then flying past the camera.
    fn draw_go(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.go.progress();
        let envelope = clamp01(t / 0.06) * (1.0 - smoothstep((t - 0.8) / 0.2));
        let screen = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
        list.rounded_rect(screen, 0.0, NIGHT.with_alpha(0.88 * envelope));
        if !reduced {
            // Streaks on golden-angle bearings, so they never line up.
            for i in 0_i32..30 {
                let bearing = i as f32 * 2.39996;
                let mut travel = t * 1.7 + i as f32 * 0.137;
                travel -= travel.floor();
                let inner = 240.0 + 900.0 * travel;
                let outer = inner + 50.0 + 260.0 * travel;
                let sx = bearing.sin();
                let sy = -bearing.cos() * 0.6;
                list.line(
                    960.0 + sx * inner,
                    540.0 + sy * inner,
                    960.0 + sx * outer,
                    540.0 + sy * outer,
                    3.0,
                    (if i % 2 == 0 { CYAN } else { MAGENTA }).with_alpha(0.7 * envelope * travel),
                );
            }
        }
        let zoom = if reduced {
            1.0
        } else {
            (0.5 + 0.5 * back_out(t / 0.24)) * (1.0 + 0.08 * t) + 1.4 * cubic_in((t - 0.78) / 0.22)
        };
        list.push_opacity(envelope);
        list.push_transform(zoom, 960.0, 520.0, 0.0, 0.0);
        neon_text(
            list,
            &fonts.display,
            "GO",
            960.0,
            520.0 + 0.36 * 400.0,
            400.0,
            12.0,
            Align::Center,
            1.0,
            7.0,
        );
        list.pop_transform();
        let track = &TRACK_LIST[self.track as usize];
        let line = format!(
            "{}  ·  {} LAPS",
            upper(self.track_item(self.track).title),
            track.laps
        );
        text(
            list,
            &fonts.semibold,
            &line,
            960.0,
            800.0,
            26.0,
            WHITE,
            Align::Center,
            8.0,
        );
        list.pop_opacity();
        let flash = if reduced {
            0.25 * (1.0 - smoothstep(t * 4.0))
        } else {
            0.9 * (1.0 - cubic_out(t * 3.0))
        };
        if flash > 0.004 {
            list.rounded_rect(screen, 0.0, WHITE.with_alpha(flash));
        }
    }

    /// "Quit?" on frosted glass. The highlight is the same tube as the menu's;
    /// it turns from cyan to magenta as it reaches the answer that ends things.
    fn draw_dialog(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let t = self.dialog.value;
        let panel = Rect::new(
            580.0,
            366.0 + (if reduced { 0.0 } else { 34.0 * (1.0 - t) }),
            760.0,
            348.0,
        );
        const RADIUS: f32 = 36.0;
        const BUTTON_W: f32 = 304.0;
        const BUTTON_GAP: f32 = 32.0;
        list.push_opacity(clamp01(t * 1.5));
        list.glow(panel, RADIUS, 50.0, MAGENTA.with_alpha(0.14));
        list.shadow(
            Rect::new(panel.x, panel.y + 22.0, panel.w, panel.h),
            RADIUS,
            56.0,
            Color::rgb(0x000000, 0.55),
        );
        list.glass(glass, panel, RADIUS, WHITE);
        list.rounded_rect(panel, RADIUS, Color::rgb(0x150835, 0.66));
        list.bordered_rect(panel, RADIUS, clear_of(WHITE), 1.5, WHITE.with_alpha(0.24));
        let x = panel.x + 60.0;
        text(
            list,
            &fonts.semibold,
            "QUIT",
            x,
            panel.y + 66.0,
            18.0,
            MAGENTA,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            "Leave the grid?",
            x - 2.0,
            panel.y + 124.0,
            48.0,
            WHITE,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "You can pick up again from the last checkpoint.",
            x,
            panel.y + 174.0,
            26.0,
            WHITE.with_alpha(0.82),
            Align::Left,
            0.0,
        );
        let by = panel.y + 228.0;
        let nudge = shake(self.refuse.value, self.clock, 10.0, 9.0) * self.refuse_dx;
        let core = mix(CYAN, MAGENTA, clamp01(self.choice_position.value));
        let tube = Rect::new(
            x + self.choice_position.value * (BUTTON_W + BUTTON_GAP) + nudge,
            by,
            BUTTON_W,
            68.0,
        );
        neon_bloom(list, tube, 20.0, core, MAGENTA, 0.9);
        list.rounded_rect(tube, 20.0, NIGHT.with_alpha(0.7));
        neon_edge(list, tube, 20.0, core, 0.95);
        let answers = ["No, keep racing", "Yes, quit"];
        for i in 0_i32..2 {
            let button = Rect::new(x + i as f32 * (BUTTON_W + BUTTON_GAP), by, BUTTON_W, 68.0);
            let focused = i == self.choice;
            if !focused {
                list.bordered_rect(
                    button,
                    20.0,
                    WHITE.with_alpha(0.05),
                    1.5,
                    WHITE.with_alpha(0.2),
                );
            }
            text(
                list,
                &fonts.semibold,
                answers[i as usize],
                button.cx(),
                button.cy() + 9.0,
                26.0,
                WHITE.with_alpha(if focused { 1.0 } else { 0.7 }),
                Align::Center,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_hints(&self, frame: &mut Frame) {
        let fonts = &self.context.fonts;
        if self.go.running {
            return;
        }
        if self.dialog_open || self.dialog.value > 0.5 {
            frame.overlay.push_opacity(self.dialog.value);
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Choose",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Cancel",
                    ..Hint::default()
                },
            ];
            hint_plate(&frame.overlay, fonts, &hints, 2);
            frame.overlay.pop_opacity();
            return;
        }
        // The two levels cross-fade their hints with the level itself.
        let list = &frame.scene;
        let t = self.level.value;
        let in_ = stagger(self.age, 9, 0.06, 0.5) * (1.0 - self.dialog.value);
        let menu = clamp01(1.0 - 2.0 * t);
        let tracks = clamp01(2.0 * t - 1.0);
        if menu > 0.01 {
            list.push_opacity(in_ * menu);
            let hints = [
                Hint {
                    button: Button::Dpad,
                    label: "Navigate",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Select",
                    ..Hint::default()
                },
            ];
            hint_plate(list, fonts, &hints, 2);
            list.pop_opacity();
        }
        if tracks > 0.01 {
            list.push_opacity(in_ * tracks);
            let hints = [
                Hint {
                    button: Button::Dpad,
                    label: "Track",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Race",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Back",
                    ..Hint::default()
                },
            ];
            hint_plate(list, fonts, &hints, 3);
            list.pop_opacity();
        }
    }
}

impl Concept for Neon {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "neon",
            name: "Neon Arcade",
            tagline: "A synthwave racer's main menu: neon sign, gliding tube, live previews",
            source: "src/concepts/neon.rs",
            sounds: SoundSet::Glass,
            accent: MAGENTA,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        // The previews assemble again once the panel has arrived.
        self.preview_age = -0.3;
        self.dialog_open = false;
        self.go.running = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        self.preview_age += dt;
        // The launch moment owns the screen for its second: presses made
        // while the screen is white would act on things the player cannot see.
        if self.go.running {
            self.go.update(dt);
        } else if self.dialog_open {
            self.update_dialog(input, feedback);
        } else if self.in_tracks {
            self.update_tracks(input, feedback);
        } else {
            self.update_menu(input, feedback);
        }
        // ---- animation state ----
        // The floor only rushes during "GO"; under reduced motion it stands still.
        let boost = if self.go.running {
            ping(self.go.progress())
        } else {
            0.0
        };
        if !reduced {
            self.road += dt * (1.0 + 9.0 * boost);
        }
        if self.focus != self.shown {
            self.previous = self.shown;
            self.shown = self.focus;
            self.swap.start(if reduced { 0.12 } else { 0.34 });
            self.preview_age = if reduced { 0.0 } else { -0.12 };
        }
        self.swap.update(dt);
        if self.track != self.track_shown {
            self.track_previous = self.track_shown;
            self.track_shown = self.track;
            self.track_swap.start(if reduced { 0.12 } else { 0.3 });
        }
        self.track_swap.update(dt);
        let damping = if reduced { 1.0 } else { FOCUS_DAMPING };
        self.tube_y.target = Self::row_y(self.focus);
        self.tube_y.update(dt, FOCUS_OMEGA, damping);
        self.tube_w.target = self.tube_width(self.focus);
        self.tube_w.update(dt, 20.0);
        for i in 0..ITEMS {
            self.item_focus[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
            self.item_focus[i as usize].update(dt, 22.0);
        }
        self.frame_x.target = Self::card_cx(self.track);
        self.frame_x.update(dt, 22.0, damping);
        for i in 0..TRACKS {
            self.card_focus[i as usize].target = if i == self.track { 1.0 } else { 0.0 };
            self.card_focus[i as usize].update(dt, 20.0);
        }
        self.press.update(dt, 7.0);
        self.refuse.update(dt, 9.0);
        self.level.target = if self.in_tracks { 1.0 } else { 0.0 };
        self.level.update(dt, if reduced { 40.0 } else { 13.0 });
        self.dialog.target = if self.dialog_open { 1.0 } else { 0.0 };
        self.dialog.update(dt, if reduced { 40.0 } else { 14.0 });
        self.choice_position.target = self.choice as f32;
        self.choice_position.update(dt, 22.0);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Grid;
        frame.backdrop.colors[0] = SKY_TOP;
        frame.backdrop.colors[1] = HORIZON;
        frame.backdrop.colors[2] = MAGENTA;
        frame.backdrop.colors[3] = SUN_LOW;
        frame.backdrop.time = self.road;
        // A light touch of tube television: enough to bind the glows together,
        // not enough to hurt the lettering.
        frame.post.mode = BackdropMode::Scanlines;
        frame.post.params[0] = 0.1;
        frame.post.params[1] = 0.34;
        let list = &frame.scene;
        let back = self.dialog.value;
        // The bright horizon sits behind the lower menu rows: a soft shade on
        // the left keeps the lettering on a dark ground.
        list.gradient_rect_h(
            Rect::new(0.0, 0.0, 900.0, VIRTUAL_HEIGHT),
            0.0,
            NIGHT.with_alpha(0.55 * (1.0 - self.level.value)),
            NIGHT.with_alpha(0.0),
        );
        list.push_transform(1.0 - 0.03 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_logo(list);
        self.draw_driver(list);
        self.draw_menu(list);
        self.draw_panel(list);
        self.draw_tracks(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                NIGHT.with_alpha(0.55 * back),
            );
            frame.glass = true;
            self.draw_dialog(&frame.overlay, frame.glass_texture);
        }
        if self.go.running {
            self.draw_go(&frame.overlay);
        }
        self.draw_hints(frame);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_neon(context: &Context) -> Box<dyn Concept> {
    Box::new(Neon::new(context))
}
