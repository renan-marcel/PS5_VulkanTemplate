// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Pulse Dashboard": a bento grid of live data tiles.
//!
//! A dark, technical dashboard: eight tiles of different sizes on a 12-column
//! grid, some charting the app's own telemetry (frame times, draw calls,
//! voices, uptime) and some charting the sample library. What makes it feel
//! finished:
//!
//!   - focus moves spatially between tiles of different sizes: one small
//!     function scores the candidates in the pressed direction (spatial_next),
//!     and the same function drives the selection inside the detail views;
//!   - one focus ring glides between the tiles and morphs to each tile's size
//!     and accent colour, while the focused tile lifts, glows and casts a shadow;
//!   - Cross expands the focused tile into a detail view as a shared element:
//!     its rectangle and its label travel to their new places, the other tiles
//!     fade and fall back, then the larger chart fades in. Circle retraces it;
//!   - data arrives instead of appearing: numbers count up, bars, rings and
//!     storage segments grow from zero with a stagger, the graph rises from its
//!     baseline, and all of it replays when the design is entered;
//!   - every tile has an honest empty state, because the real telemetry may be
//!     all zeros: a baseline, a dash, a dim row of pips;
//!   - focus ticks are panned and pitched by where the tile sits, grid edges
//!     refuse softly, and Square freezes the live data with a visible chip.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, Telemetry, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::concepts::registry::DESIGN_COUNT;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::settings::Settings;
use crate::core::tween::{
    Spring, Timer, back_out, clamp01, cubic_in, cubic_out, inverse_lerp, lerp, quint_out,
    smoothstep, stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints};
use crate::ui::motion::{Pulse, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::TAU;

const INK: Color = Color::rgb(0xe9eefc, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
const PANEL_TOP: Color = Color::rgb(0x171f33, 1.0);
const PANEL_BOTTOM: Color = Color::rgb(0x0e1424, 1.0);
/// text on a bright accent
const NIGHT: Color = Color::rgb(0x0a0e1a, 1.0);
/// One accent per tile family.
/// the app's own telemetry
const CYAN: Color = Color::rgb(0x4fe0ff, 1.0);
/// play activity
const LIME: Color = Color::rgb(0xb8f26b, 1.0);
/// the library
const AMBER: Color = Color::rgb(0xffc24a, 1.0);
/// storage
const ROSE: Color = Color::rgb(0xff6f9c, 1.0);
/// alpha of secondary text
const MUTED: f32 = 0.62;
/// alpha of tertiary text and empty states
const FAINT: f32 = 0.38;
/// The grid: twelve columns and four rows inside the safe area.
const GRID_X: f32 = 96.0;
const GRID_Y: f32 = 164.0;
const GRID_W: f32 = 1728.0;
const GRID_H: f32 = 800.0;
const GAP: f32 = 20.0;
const RADIUS: f32 = 28.0;
/// inner padding of a tile
const PAD: f32 = 28.0;
/// baseline of a tile's label
const LABEL_Y: f32 = 46.0;
const LABEL_SIZE: f32 = 17.0;
/// extra scale of the focused tile
const LIFT: f32 = 0.02;
/// The detail view the focused tile expands into.
const DETAIL: Rect = Rect::new(96.0, 150.0, 1728.0, 818.0);
const DETAIL_RADIUS: f32 = 40.0;
const DETAIL_PAD: f32 = 56.0;
/// content edges
const LEFT: f32 = DETAIL.x + DETAIL_PAD;
const RIGHT: f32 = DETAIL.x + DETAIL.w - DETAIL_PAD;
const WIDE: f32 = RIGHT - LEFT;
/// below this a tile counts as back in the grid
const FLIGHT: f32 = 0.001;
/// one frame at 60 Hz
const BUDGET_MS: f32 = 16.67;
const DASH: &str = "—";
static TECHNIQUES: [&str; 6] = [
    "Spatial focus navigation across tiles of mixed sizes, scored by one small function",
    "Shared-element expand and collapse: the tile's rectangle and label travel to the detail view",
    "One focus ring that glides and morphs to each tile's size and accent (ui::SpringRect)",
    "Charts that arrive: counting numbers, staggered bars, growing rings and segments",
    "Live telemetry with honest empty states, and a pause switch shown as a chip",
    "Focus sounds panned and pitched by the tile's position; soft refusals at the grid's edges",
];
const FRAME: i32 = 0;
const PLAY: i32 = 1;
const RENDERER: i32 = 2;
const COMPLETION: i32 = 3;
const STORAGE: i32 = 4;
const SESSION: i32 = 5;
const TROPHIES: i32 = 6;
const RECENT: i32 = 7;
const TILE_COUNT: i32 = 8;
#[derive(Clone, Copy, Default)]
struct TileSpec {
    /// tracked capitals on the tile; travels into the detail view
    label: &'static str,
    /// the detail view's title
    headline: &'static str,
    /// what the D-pad selects in the detail view (null: nothing)
    pick: &'static str,
    column: i32,
    row: i32,
    columns: i32,
    rows: i32,
    accent: u32,
}

/// In reading order: ties in the navigation go to the earlier tile.
static TILES: [TileSpec; 8] = [
    TileSpec {
        label: "FRAME TIME",
        headline: "Frame pacing",
        pick: "Window",
        column: 0,
        row: 0,
        columns: 6,
        rows: 2,
        accent: 0x4fe0ff,
    },
    TileSpec {
        label: "PLAY TIME",
        headline: "This week, day by day",
        pick: "Day",
        column: 6,
        row: 0,
        columns: 3,
        rows: 2,
        accent: 0xb8f26b,
    },
    TileSpec {
        label: "RENDERER",
        headline: "What one frame costs",
        pick: "",
        column: 9,
        row: 0,
        columns: 3,
        rows: 2,
        accent: 0x4fe0ff,
    },
    TileSpec {
        label: "LIBRARY",
        headline: "Library completion",
        pick: "Title",
        column: 0,
        row: 2,
        columns: 3,
        rows: 2,
        accent: 0xffc24a,
    },
    TileSpec {
        label: "STORAGE",
        headline: "Console storage",
        pick: "Category",
        column: 3,
        row: 2,
        columns: 6,
        rows: 1,
        accent: 0xff6f9c,
    },
    TileSpec {
        label: "SESSION",
        headline: "This session",
        pick: "",
        column: 3,
        row: 3,
        columns: 3,
        rows: 1,
        accent: 0x4fe0ff,
    },
    TileSpec {
        label: "ACHIEVEMENTS",
        headline: "Achievements",
        pick: "Title",
        column: 6,
        row: 3,
        columns: 3,
        rows: 1,
        accent: 0xffc24a,
    },
    TileSpec {
        label: "RECENTLY PLAYED",
        headline: "Jump back in",
        pick: "Title",
        column: 9,
        row: 2,
        columns: 3,
        rows: 2,
        accent: 0xb8f26b,
    },
];
fn accent_of(tile: i32) -> Color {
    Color::rgb(TILES[tile as usize].accent, 1.0)
}

fn tile_rect(tile: i32) -> Rect {
    let spec = &TILES[tile as usize];
    let column = (GRID_W - 11.0 * GAP) / 12.0;
    let row = (GRID_H - 3.0 * GAP) / 4.0;
    Rect::new(
        GRID_X + spec.column as f32 * (column + GAP),
        GRID_Y + spec.row as f32 * (row + GAP),
        spec.columns as f32 * (column + GAP) - GAP,
        spec.rows as f32 * (row + GAP) - GAP,
    )
}

const DAYS: i32 = 7;
static DAY_SHORT: [&str; 7] = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
static DAY_LONG: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
#[derive(Clone, Copy, Default)]
struct Segment {
    name: &'static str,
    gigabytes: i32,
    lines: [&'static str; 3],
}

const SEGMENTS: i32 = 4;
const DRIVE_GB: i32 = 825;
static STORAGE_PARTS: [Segment; 4] = [
    Segment {
        name: "Games",
        gigabytes: 468,
        lines: [
            "24 titles installed",
            "The largest takes 61 GB",
            "3 not played this year",
        ],
    },
    Segment {
        name: "Captures",
        gigabytes: 96,
        lines: [
            "212 screenshots",
            "38 video clips",
            "The oldest is from March",
        ],
    },
    Segment {
        name: "Saves",
        gigabytes: 38,
        lines: [
            "23 titles have saves",
            "All of them backed up",
            "Last backup: today",
        ],
    },
    Segment {
        name: "Free",
        gigabytes: 223,
        lines: [
            "Room for about 9 titles",
            "Captures could free 96 GB",
            "No clean-up needed",
        ],
    },
];
fn segment_color(index: i32) -> Color {
    match index {
        0 => ROSE,
        1 => Color::rgb(0xffa9c4, 1.0),
        2 => Color::rgb(0xb48cff, 1.0),
        _ => INK.with_alpha(0.16),
    }
}

/// The "free" part is a faint track in the bar; its legend dot needs more presence.
fn legend_color(index: i32) -> Color {
    if index == SEGMENTS - 1 {
        INK.with_alpha(0.4)
    } else {
        segment_color(index)
    }
}

static WHEN: [&str; 6] = [
    "Today",
    "Yesterday",
    "2 days ago",
    "3 days ago",
    "5 days ago",
    "Last week",
];
/// titles listed in the library and achievement details
const RANKED: i32 = 12;
const RECENT_COUNT: i32 = 6;
const STARS_PER_TITLE: i32 = 5;
/// voices shown on the tile
const PIPS: i32 = 12;
/// voices the mixer has
const VOICES: i32 = 32;
/// history of the renderer sparklines
const SPARK: i32 = 120;
const LONG_WINDOW: i32 = 720;
static WINDOWS: [i32; 3] = [240, 480, 720];
fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

/// r scaled about its own centre.
fn scaled(r: Rect, scale: f32) -> Rect {
    Rect::new(
        r.cx() - r.w * scale * 0.5,
        r.cy() - r.h * scale * 0.5,
        r.w * scale,
        r.h * scale,
    )
}

/// Spatial navigation: which rectangle does a direction press move to?
///
/// A candidate qualifies when its centre lies beyond the leading edge of the
/// rectangle the focus is on (to move right, its centre must be right of the
/// current right edge). Each candidate is then scored, lowest wins:
///
///     score = along + kMissPenalty * miss + kCentrePull * offset
///
///   along   the empty distance between the two facing edges: how far the
///           focus has to travel in the pressed direction;
///   miss    how far the two rectangles miss each other sideways, zero when
///           their spans overlap. A tile that sits squarely in the path beats
///           a nearer one that is off to the side, which is what makes a wide
///           tile reachable from the narrow ones stacked around it;
///   offset  the sideways distance between the centres, weighted lightly: among
///           tiles that are all in the path it prefers the best aligned one.
///
/// Ties go to the earlier rectangle, so list them in reading order. Returns -1
/// when nothing lies that way: the caller answers with a soft refusal.
const MISS_PENALTY: f32 = 2.0;
const CENTRE_PULL: f32 = 0.25;
fn spatial_next(rects: &[Rect], from: i32, direction: Direction) -> i32 {
    if direction == Direction::None || from < 0 || from >= rects.len() as i32 {
        return -1;
    }
    let horizontal = direction == Direction::Left || direction == Direction::Right;
    let sign = if direction == Direction::Right || direction == Direction::Down {
        1.0
    } else {
        -1.0
    };
    // Work on one axis pair: "main" runs along the direction, "cross" across.
    let main_low = |r: Rect| -> f32 { if horizontal { r.x } else { r.y } };
    let main_size = |r: Rect| -> f32 { if horizontal { r.w } else { r.h } };
    let cross_low = |r: Rect| -> f32 { if horizontal { r.y } else { r.x } };
    let cross_size = |r: Rect| -> f32 { if horizontal { r.h } else { r.w } };
    let origin = rects[from as usize];
    let leading = if sign > 0.0 {
        main_low(origin) + main_size(origin)
    } else {
        main_low(origin)
    };
    let mut best: i32 = -1;
    let mut best_score: f32 = 0.0;
    for i in 0..rects.len() as i32 {
        if i == from {
            continue;
        }
        let candidate = rects[i as usize];
        let centre = main_low(candidate) + main_size(candidate) * 0.5;
        if (centre - leading) * sign <= 0.0 {
            continue;
        }
        let facing = if sign > 0.0 {
            main_low(candidate)
        } else {
            main_low(candidate) + main_size(candidate)
        };
        let along = ((facing - leading) * sign).max(0.0);
        let miss = 0.0_f32
            .max(cross_low(candidate) - (cross_low(origin) + cross_size(origin)))
            .max(cross_low(origin) - (cross_low(candidate) + cross_size(candidate)));
        let offset = (cross_low(candidate) + cross_size(candidate) * 0.5
            - (cross_low(origin) + cross_size(origin) * 0.5))
            .abs();
        let score = along + MISS_PENALTY * miss + CENTRE_PULL * offset;
        // The margin keeps an exact tie from being decided by rounding.
        if best < 0 || score < best_score - 0.01 {
            best = i;
            best_score = score;
        }
    }
    best
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::Left => {
            return Direction::Right;
        }
        Direction::Right => {
            return Direction::Left;
        }
        Direction::Up => {
            return Direction::Down;
        }
        Direction::Down => {
            return Direction::Up;
        }
        Direction::None => {}
    }
    Direction::None
}

/// Geometry shared by update() (where the cursor may go) and draw().
/// the week chart in its detail view
const BARS_AREA: Rect = Rect::new(LEFT, 320.0, 1080.0, 520.0);
/// above the tallest bar: the tooltip
const BARS_HEADROOM: f32 = 150.0;
/// title lists on the right
const LIST_X: f32 = 640.0;
const LIST_Y: f32 = 296.0;
fn detail_count(tile: i32) -> i32 {
    match tile {
        FRAME => 3,
        PLAY => DAYS,
        COMPLETION | TROPHIES => RANKED,
        STORAGE => SEGMENTS,
        RECENT => RECENT_COUNT,
        _ => 0,
    }
}

fn detail_item_rect(tile: i32, index: i32) -> Rect {
    let i = index as f32;
    match tile {
        FRAME => Rect::new(RIGHT - (3.0 - i) * 176.0 + 12.0, 176.0, 164.0, 52.0),
        PLAY => Rect::new(
            BARS_AREA.x + i * BARS_AREA.w / DAYS as f32,
            310.0,
            BARS_AREA.w / DAYS as f32,
            590.0,
        ),
        COMPLETION => Rect::new(
            LIST_X + (index / 6) as f32 * 576.0,
            LIST_Y + (index % 6) as f32 * 104.0,
            552.0,
            92.0,
        ),
        STORAGE => Rect::new(LEFT + i * 410.0, 420.0, 386.0, 480.0),
        TROPHIES => Rect::new(
            LIST_X + (index % 3) as f32 * 384.0,
            LIST_Y + (index / 3) as f32 * 156.0,
            360.0,
            144.0,
        ),
        RECENT => {
            let width = (WIDE - 5.0 * 24.0) / 6.0;
            Rect::new(LEFT + i * (width + 24.0), 296.0, width, width + 96.0)
        }
        _ => Rect::new(0.0, 0.0, 0.0, 0.0),
    }
}

/// One heartbeat as a polyline: x in 0..1 of the beat, y in -1..1 (up positive).
static BEAT: [[f32; 2]; 13] = [
    [0.0, 0.0],
    [0.28, 0.0],
    [0.34, 0.16],
    [0.4, 0.0],
    [0.45, 0.0],
    [0.48, -0.14],
    [0.53, 1.0],
    [0.58, -0.38],
    [0.62, 0.0],
    [0.7, 0.0],
    [0.78, 0.26],
    [0.86, 0.0],
    [1.0, 0.0],
];
const BEAT_POINTS: i32 = BEAT.len() as i32;
fn beat_y(u: f32) -> f32 {
    for i in 1..BEAT_POINTS {
        if u <= BEAT[i as usize][0] {
            return lerp(
                BEAT[(i - 1) as usize][1],
                BEAT[i as usize][1],
                inverse_lerp(BEAT[(i - 1) as usize][0], BEAT[i as usize][0], u),
            );
        }
    }
    0.0
}

/// Entrance progress of one part of a chart, `time` seconds into its animation.
fn rise(time: f32, index: i32, step: f32, duration: f32) -> f32 {
    stagger(time, index, step, duration)
}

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
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Up,
        capture: "focus",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.08,
        press: 0,
        nav: Direction::None,
        capture: "expanding",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "bars",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "library",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "frames",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct Stats {
    count: i32,
    min: f32,
    avg: f32,
    max: f32,
    p50: f32,
    p95: f32,
    p99: f32,
    /// frames that took more than a budget and a half: a missed refresh
    late: i32,
}

struct Dashboard {
    context: Context,
    /// Invented data, derived once from the catalogue.
    day_hours: [f32; 7],
    /// the title played most on each day
    day_top: [i32; 7],
    week_total: f32,
    day_peak: f32,
    busiest: i32,
    /// mean story progress of the library
    average: f32,
    finished: i32,
    started: i32,
    titles: i32,
    /// stars earned across the library
    earned: i32,
    /// titles with every star
    perfect: i32,
    designs: i32,
    ranked: [i32; RANKED as usize],
    recent: [i32; RECENT_COUNT as usize],
    /// Real data: this design's own copy of the telemetry, which Square freezes.
    live: bool,
    /// ring buffer of frame times
    frames: [f32; LONG_WINDOW as usize],
    frames_head: i32,
    frames_count: i32,
    /// telemetry head at the last update
    last_head: usize,
    tile_stats: Stats,
    detail_stats: Stats,
    shown_fps: f32,
    shown_calls: i32,
    shown_shapes: i32,
    shown_voices: i32,
    calls_history: [f32; SPARK as usize],
    shapes_history: [f32; SPARK as usize],
    spark_head: i32,
    spark_count: i32,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// seconds since a tile was expanded
    detail_age: f32,
    /// The grid.
    focus: i32,
    /// the tile the focus left, and the direction it took
    came_from: i32,
    came_by: Direction,
    ring: SpringRect,
    ring_colour: SpringColor,
    lift: [Spring; 8],
    refusal: Pulse,
    refusal_x: f32,
    refusal_y: f32,
    live_blend: Spring,
    /// The detail view.
    expanded: bool,
    /// the tile that is, or was last, expanded
    detail: i32,
    /// 0 in the grid, 1 as the detail view
    expand: [Spring; 8],
    /// the selection inside each detail view
    cursor: [i32; 8],
    /// ... and the one it is fading out
    previous: i32,
    cursor_ring: SpringRect,
    leader_y: Spring,
    inner_ring: Spring,
    swap: Timer,
}

impl Dashboard {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            day_hours: [0.0; 7],
            day_top: [0; 7],
            week_total: 0.0,
            day_peak: 0.0,
            busiest: 0,
            average: 0.0,
            finished: 0,
            started: 0,
            titles: 1,
            earned: 0,
            perfect: 0,
            designs: 0,
            ranked: [0; 12],
            recent: [0; 6],
            live: true,
            frames: [0.0; 720],
            frames_head: 0,
            frames_count: 0,
            last_head: 0,
            tile_stats: Stats::default(),
            detail_stats: Stats::default(),
            shown_fps: 0.0,
            shown_calls: 0,
            shown_shapes: 0,
            shown_voices: 0,
            calls_history: [0.0; 120],
            shapes_history: [0.0; 120],
            spark_head: 0,
            spark_count: 0,
            age: 0.0,
            clock: 0.0,
            detail_age: 0.0,
            focus: FRAME,
            came_from: -1,
            came_by: Direction::None,
            ring: SpringRect::default(),
            ring_colour: SpringColor::default(),
            lift: [Spring::DEFAULT; 8],
            refusal: Pulse::default(),
            refusal_x: 0.0,
            refusal_y: 0.0,
            live_blend: Spring::default(),
            expanded: false,
            detail: FRAME,
            expand: [Spring::DEFAULT; 8],
            cursor: [0; 8],
            previous: 0,
            cursor_ring: SpringRect::default(),
            leader_y: Spring::default(),
            inner_ring: Spring::default(),
            swap: Timer::default(),
        };
        let items = context.catalog.items();
        let count = items.len() as i32;
        this.designs = DESIGN_COUNT as i32;
        // The week: every title's hours are dealt onto a day, so the chart is
        // invented but stays tied to the catalogue the other designs show.
        let mut best_hours = [0; 7];
        for i in 0..count {
            let it = &items[i as usize];
            let day = (i + 5) % DAYS;
            this.day_hours[day as usize] += it.hours as f32 * 0.03;
            if it.hours >= best_hours[day as usize] {
                best_hours[day as usize] = it.hours;
                this.day_top[day as usize] = i;
            }
            this.average += it.progress / count.max(1) as f32;
            this.finished += if it.progress >= 1.0 { 1 } else { 0 };
            this.started += if it.progress > 0.0 && it.progress < 1.0 {
                1
            } else {
                0
            };
            this.earned += Self::stars_of(it);
            this.perfect += if Self::stars_of(it) == STARS_PER_TITLE {
                1
            } else {
                0
            };
        }
        this.titles = count.max(1);
        for day in 0..DAYS {
            this.week_total += this.day_hours[day as usize];
            this.day_peak = this.day_peak.max(this.day_hours[day as usize]);
            if this.day_hours[day as usize] > this.day_hours[this.busiest as usize] {
                this.busiest = day;
            }
        }
        this.day_peak = this.day_peak.max(0.1);
        // The lists: the twelve titles furthest along, and six in progress.
        let mut order = [0; 64];
        let listed = count.min(order.len() as i32);
        for i in 0..listed {
            order[i as usize] = i;
        }
        crate::order_values(&mut order[..(listed) as usize], |a: i32, b: i32| -> bool {
            items[a as usize].progress > items[b as usize].progress
        });
        for i in 0..RANKED {
            this.ranked[i as usize] = order[(i % this.titles) as usize];
        }
        let mut found: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count && found < RECENT_COUNT {
                let progress = items[i as usize].progress;
                if progress > 0.0 && progress < 1.0 {
                    this.recent[({
                        let before = found;
                        found += 1;
                        before
                    }) as usize] = i;
                }
                i += 1;
            }
        }
        {
            while found < RECENT_COUNT {
                this.recent[found as usize] = found;
                found += 1;
            }
        }
        // Frames presented before this design was created are history too.
        let telemetry = context.telemetry.borrow();
        this.last_head = telemetry.head;
        {
            let mut age = Telemetry::HISTORY;
            while age > 0 {
                age -= 1;
                if telemetry.sample(age) > 0.0 {
                    this.push_frame(telemetry.sample(age));
                }
            }
        }
        this.read_telemetry();
        this.tile_stats = this.measure(WINDOWS[0]);
        this.cursor[PLAY as usize] = DAYS - 1; // today
        this.ring.snap(this.ring_rect());
        this.ring_colour.snap(accent_of(this.focus));
        this.lift[this.focus as usize].snap(1.0);
        this.live_blend.snap(1.0);
        this
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(index as usize)
    }

    fn stars_of(it: &Item) -> i32 {
        (it.progress * STARS_PER_TITLE as f32).round() as i64 as i32
    }

    fn calm(&self) -> bool {
        self.context.settings.get().reduced_motion
    }

    fn frame_at(&self, age: i32) -> f32 {
        self.frames[((self.frames_head + LONG_WINDOW - 1 - age) % LONG_WINDOW) as usize]
    }

    fn push_frame(&mut self, ms: f32) {
        self.frames[self.frames_head as usize] = ms;
        self.frames_head = (self.frames_head + 1) % LONG_WINDOW;
        self.frames_count = (self.frames_count + 1).min(LONG_WINDOW);
    }

    fn read_telemetry(&mut self) {
        let telemetry = self.context.telemetry.borrow();
        self.shown_fps = telemetry.fps;
        self.shown_calls = telemetry.draw_calls as i32;
        self.shown_shapes = telemetry.instances as i32;
        self.shown_voices = telemetry.voices;
    }

    /// Copies what the telemetry gained since the last update into this
    /// design's own, longer history. While paused the new frames are skipped,
    /// so the graph and the numbers stand still.
    fn ingest(&mut self) {
        let context = self.context.clone();
        let telemetry = context.telemetry.borrow();
        let history = Telemetry::HISTORY;
        let fresh = (telemetry.head + history - self.last_head) % history;
        self.last_head = telemetry.head;
        if !self.live {
            return;
        }
        {
            let mut age = fresh;
            while age > 0 {
                age -= 1;
                self.push_frame(telemetry.sample(age));
            }
        }
        self.read_telemetry();
        self.calls_history[self.spark_head as usize] = self.shown_calls as f32;
        self.shapes_history[self.spark_head as usize] = self.shown_shapes as f32;
        self.spark_head = (self.spark_head + 1) % SPARK;
        self.spark_count = (self.spark_count + 1).min(SPARK);
        if fresh > 0 {
            self.tile_stats = self.measure(WINDOWS[0]);
            self.detail_stats = self.measure(WINDOWS[self.cursor[FRAME as usize] as usize]);
        }
    }

    /// Minimum, mean, maximum and percentiles of the newest `window` frames.
    fn measure(&self, window: i32) -> Stats {
        let mut stats = Stats {
            count: self.frames_count.min(window),
            ..Stats::default()
        };
        if stats.count == 0 {
            return stats;
        }
        let mut sorted = [0.0; LONG_WINDOW as usize];
        let mut sum: f32 = 0.0;
        {
            let mut age: i32 = 0;
            while age < stats.count {
                sorted[age as usize] = self.frame_at(age);
                sum += self.frame_at(age);
                stats.late += if self.frame_at(age) > BUDGET_MS * 1.5 {
                    1
                } else {
                    0
                };
                age += 1;
            }
        }
        sorted[..stats.count as usize].sort_by(f32::total_cmp);
        let at = |fraction: f32| -> f32 {
            let index = (fraction * (stats.count - 1) as f32 + 0.5) as i32;
            sorted[index.max(0).min(stats.count - 1) as usize]
        };
        stats.min = sorted[0];
        stats.max = at(1.0);
        stats.avg = sum / stats.count as f32;
        stats.p50 = at(0.5);
        stats.p95 = at(0.95);
        stats.p99 = at(0.99);
        stats
    }

    fn refuse(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav_repeat {
            return;
        } // a held direction is not punished
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.refusal.trigger(1.0);
        self.refusal_x = if input.nav == Direction::Right {
            1.0
        } else if input.nav == Direction::Left {
            -1.0
        } else {
            0.0
        };
        self.refusal_y = if input.nav == Direction::Down {
            1.0
        } else if input.nav == Direction::Up {
            -1.0
        } else {
            0.0
        };
    }

    fn update_grid(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav != Direction::None {
            let mut rects = [Rect::DEFAULT; TILE_COUNT as usize];
            for i in 0..TILE_COUNT {
                rects[i as usize] = tile_rect(i);
            }
            // Pressing the opposite direction right after a move returns to
            // where the focus came from, so a detour never loses the way back.
            let mut next = if input.nav == opposite(self.came_by) {
                self.came_from
            } else {
                spatial_next(&rects, self.focus, input.nav)
            };
            if next < 0 {
                next = spatial_next(&rects, self.focus, input.nav);
            }
            if next >= 0 {
                self.came_from = self.focus;
                self.came_by = input.nav;
                self.focus = next;
                // The tick is placed where the tile is: panned by its column
                // and a little lower in pitch for the lower rows.
                let r = tile_rect(self.focus);
                feedback.play(
                    Cue::Focus,
                    1.08 - 0.16 * (r.cy() - GRID_Y) / GRID_H,
                    pan_for_x(r.cx()),
                    1.0,
                );
            } else {
                self.refuse(input, feedback);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.expanded = true;
            self.detail = self.focus;
            self.detail_age = 0.0;
            self.came_from = -1;
            if detail_count(self.detail) > 0 {
                self.cursor_ring.snap(detail_item_rect(
                    self.detail,
                    self.cursor[self.detail as usize],
                ));
            }
            self.leader_y.snap(self.leader_target());
            self.swap.running = false;
            self.detail_stats = self.measure(WINDOWS[self.cursor[FRAME as usize] as usize]);
            feedback.play(
                Cue::Open,
                1.0,
                pan_for_x(tile_rect(self.focus).cx()) * 0.5,
                1.0,
            );
        }
    }

    fn update_detail(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = detail_count(self.detail);
        if input.nav != Direction::None {
            let mut rects = [Rect::DEFAULT; RANKED as usize];
            for i in 0..count {
                rects[i as usize] = detail_item_rect(self.detail, i);
            }
            let next = spatial_next(
                &rects[..count as usize],
                self.cursor[self.detail as usize],
                input.nav,
            );
            if next >= 0 {
                self.previous = self.cursor[self.detail as usize];
                self.cursor[self.detail as usize] = next;
                self.swap.start(if self.calm() { 0.12 } else { 0.32 });
                let pan = pan_for_x(detail_item_rect(self.detail, next).cx());
                if self.detail == FRAME || self.detail == PLAY || self.detail == STORAGE {
                    // An ordered row is a stepper: its pitch climbs with the index.
                    feedback.play(Cue::Slider, 0.9 + 0.04 * next as f32, pan, 1.0);
                } else {
                    feedback.play(Cue::Focus, 1.0, pan, 1.0);
                }
                if self.detail == FRAME {
                    self.detail_stats = self.measure(WINDOWS[next as usize]);
                }
            } else {
                self.refuse(input, feedback);
            }
        }
        if input.is_pressed(Action::Back) {
            self.expanded = false;
            feedback.play(
                Cue::Back,
                1.0,
                pan_for_x(tile_rect(self.detail).cx()) * 0.5,
                1.0,
            );
        }
    }

    fn ring_rect(&self) -> Rect {
        scaled(tile_rect(self.focus), 1.0 + LIFT).inset(-5.0)
    }

    /// Where the tooltip's leader ends in the week chart: just above the
    /// selected bar's value.
    fn leader_target(&self) -> f32 {
        let tallest = BARS_AREA.h - BARS_HEADROOM;
        BARS_AREA.y + BARS_AREA.h
            - self.day_hours[self.cursor[PLAY as usize] as usize] / self.day_peak * tallest
            - 44.0
    }

    /// 1 when the detail cursor rests on `target`, falling to 0 as it glides
    /// away: lets colours follow the highlight instead of switching.
    fn nearness(&self, target: Rect) -> f32 {
        let ring = self.cursor_ring.value();
        let dx = (ring.cx() - target.cx()).abs() / target.w.max(1.0);
        let dy = (ring.cy() - target.cy()).abs() / target.h.max(1.0);
        1.0 - clamp01(dx.max(dy))
    }

    fn tile_in(&self, tile: i32) -> f32 {
        if self.calm() {
            cubic_out(self.age / 0.3)
        } else {
            stagger(self.age, tile, 0.06, 0.5)
        }
    }

    /// Seconds into a tile's chart animation, which starts as the tile lands.
    fn chart_time(&self, tile: i32) -> f32 {
        if self.calm() {
            99.0
        } else {
            self.age - 0.25 - 0.06 * tile as f32
        }
    }

    fn caps(
        &self,
        list: &DrawList,
        value: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) -> f32 {
        text(
            list,
            &self.context.fonts.semibold,
            value,
            x,
            baseline,
            size,
            color,
            align,
            3.0,
        )
    }

    /// A number that is either a value or, with no data behind it, a dash.
    fn number(
        &self,
        list: &DrawList,
        known: bool,
        decimals: usize,
        value: f64,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) {
        let words = if known {
            format!("{value:.decimals$}")
        } else {
            DASH.to_string()
        };
        text(
            list,
            &self.context.fonts.mono,
            &words,
            x,
            baseline,
            size,
            if known {
                color
            } else {
                color.with_alpha(FAINT)
            },
            align,
            0.0,
        );
    }

    fn dashed(&self, list: &DrawList, x1: f32, x2: f32, y: f32, color: Color) {
        let dashes = ((x2 - x1) / 18.0).ceil() as i32;
        for i in 0..dashes {
            let x = x1 + i as f32 * 18.0;
            list.line(x, y, (x + 8.0).min(x2), y, 1.5, color);
        }
    }

    fn star_row(
        &self,
        list: &DrawList,
        x: f32,
        cy: f32,
        radius: f32,
        pitch: f32,
        filled: f32,
        time: f32,
    ) {
        for k in 0..STARS_PER_TITLE {
            let cx = x + radius + k as f32 * pitch;
            let amount = clamp01(filled - k as f32);
            list.star(cx, cy, radius, INK.with_alpha(0.14), 0.0);
            if amount <= 0.0 {
                continue;
            }
            // Each star pops in turn; a partly earned one is cut by a clip.
            let pop = back_out(clamp01((time - 0.07 * k as f32) / 0.4));
            if amount < 1.0 {
                list.push_clip(Rect::new(
                    cx - radius,
                    cy - radius,
                    radius * 2.0 * amount,
                    radius * 2.0,
                ));
            }
            list.star(cx, cy, radius * pop, AMBER, 0.0);
            if amount < 1.0 {
                list.pop_clip();
            }
        }
    }

    fn frame_graph(
        &self,
        list: &DrawList,
        g: Rect,
        window: i32,
        stats: Stats,
        time: f32,
        detailed: bool,
    ) {
        let fonts = &self.context.fonts;
        // The scale always shows two frame budgets, more if a spike needs it.
        let top = (BUDGET_MS * 2.0).max(stats.max * 1.15);
        let base = g.y + g.h;
        let rules = [BUDGET_MS * 0.5, BUDGET_MS, BUDGET_MS * 2.0];
        for k in 0_i32..3 {
            let y = base - rules[k as usize] / top * g.h;
            if k == 1 {
                self.dashed(list, g.x, g.x + g.w, y, INK.with_alpha(0.34));
            } else {
                list.rounded_rect(Rect::new(g.x, y, g.w, 1.0), 0.0, INK.with_alpha(0.07));
            }
        }
        // A tick every 60 frames, so the time axis reads even with no data.
        {
            let mut frame: i32 = 0;
            while frame <= window {
                let x = g.x + g.w - g.w * frame as f32 / window as f32;
                list.rounded_rect(
                    Rect::new(x - 1.0, base - 9.0, 2.0, 9.0),
                    1.0,
                    INK.with_alpha(0.2),
                );
                frame += 60;
            }
        }
        list.rounded_rect(
            Rect::new(g.x, base - 1.0, g.w, 2.0),
            1.0,
            INK.with_alpha(0.22),
        );
        if stats.count < 2 {
            // Nothing measured yet: the baseline alone, and why.
            list.rounded_rect(
                Rect::new(g.x, base - 1.5, g.w, 3.0),
                1.5,
                CYAN.with_alpha(0.45),
            );
            let size = if detailed { 26.0 } else { 22.0 };
            text(
                list,
                &fonts.regular,
                "Waiting for the first frames",
                g.cx(),
                base - g.h * 0.375 + size * 0.35,
                size,
                INK.with_alpha(FAINT),
                Align::Center,
                0.0,
            );
        }
        let grow = rise(time, 0, 0.0, 0.9); // the graph rises from the baseline
        let step = g.w / (window - 1) as f32;
        let thickness = if detailed { 3.0 } else { 2.5 };
        let mut last_x: f32 = 0.0;
        let mut last_y: f32 = 0.0;
        {
            let mut age: i32 = 0;
            while stats.count >= 2 && age < stats.count {
                let x = g.x + g.w - age as f32 * step;
                let y = base - clamp01(self.frame_at(age) / top) * g.h * grow;
                // A soft fill under the line, one thin gradient per sample. Its
                // top alpha grows with the column's height, so every column has
                // the same tint at the same level and a spike leaves no stripe.
                list.gradient_rect(
                    Rect::new(x - step * 0.5, y, step, base - y),
                    0.0,
                    CYAN.with_alpha(0.5 * (base - y) / g.h),
                    CYAN.with_alpha(0.0),
                );
                if age > 0 {
                    list.line(last_x, last_y, x, y, thickness, CYAN);
                }
                last_x = x;
                last_y = y;
                age += 1;
            }
        }
        if stats.count >= 2 {
            // The newest sample: a lit dot while live, a hollow one while paused.
            let newest = base - clamp01(self.frame_at(0) / top) * g.h * grow;
            let blink = if self.calm() {
                0.5
            } else {
                breathe(self.clock, 1.2)
            };
            list.glow(
                Rect::new(g.x + g.w - 6.0, newest - 6.0, 12.0, 12.0),
                6.0,
                14.0,
                CYAN.with_alpha(0.7 * blink * self.live_blend.value),
            );
            list.circle(g.x + g.w, newest, 6.0, CYAN);
            list.circle(
                g.x + g.w,
                newest,
                3.0,
                mix(PANEL_BOTTOM, INK, self.live_blend.value),
            );
        }
        // The scale's labels go on last, each on a small plate, so the line
        // can pass behind them without making them unreadable.
        for k in (if detailed { 0 } else { 1 })..(if detailed { 3 } else { 2 }) {
            let y = base - rules[k as usize] / top * g.h;
            let size: f32 = 18.0;
            let ink = INK.with_alpha(if k == 1 { 0.75 } else { 0.5 });
            let words = format!("{:.2}", rules[k as usize]);
            let width =
                fonts.mono.measure(&words, size, 0.0) + fonts.regular.measure("ms", size, 0.0);
            list.rounded_rect(
                Rect::new(g.x + 8.0, y - size * 0.5 - 5.0, width + 26.0, size + 10.0),
                (size + 10.0) * 0.5,
                PANEL_BOTTOM.with_alpha(0.86),
            );
            let used = text(
                list,
                &fonts.mono,
                &words,
                g.x + 18.0,
                y + size * 0.35,
                size,
                ink,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "ms",
                g.x + 24.0 + used,
                y + size * 0.35,
                size,
                ink,
                Align::Left,
                0.0,
            );
        }
    }

    fn sparkline(&self, list: &DrawList, g: Rect, values: &[f32], time: f32) {
        list.rounded_rect(
            Rect::new(g.x, g.y + g.h - 1.0, g.w, 2.0),
            1.0,
            INK.with_alpha(0.18),
        );
        let mut peak: f32 = 1.0;
        for age in 0..self.spark_count {
            peak = peak.max(values[((self.spark_head + SPARK - 1 - age) % SPARK) as usize]);
        }
        let grow = rise(time, 0, 0.0, 0.8);
        let step = g.w / (SPARK - 1) as f32;
        let mut last_x: f32 = 0.0;
        let mut last_y: f32 = 0.0;
        for age in 0..self.spark_count {
            let value = values[((self.spark_head + SPARK - 1 - age) % SPARK) as usize];
            let x = g.x + g.w - age as f32 * step;
            let y = g.y + g.h - value / (peak * 1.15) * g.h * grow;
            if age > 0 {
                list.line(last_x, last_y, x, y, 2.5, CYAN);
            }
            last_x = x;
            last_y = y;
        }
    }

    /// A heartbeat trace: `beats` copies of kBeat with a bright head sweeping
    /// through them and a tail that fades behind it.
    fn heartbeat(&self, list: &DrawList, r: Rect, beats: i32, thickness: f32) {
        let span = r.w / beats as f32;
        let period = 1.1 * beats as f32;
        let head = if self.calm() {
            1.0
        } else {
            self.clock % period / period
        };
        let mid = r.cy();
        let amplitude = r.h * 0.5;
        for b in 0..beats {
            for k in 1..BEAT_POINTS {
                let x1 = r.x + (b as f32 + BEAT[(k - 1) as usize][0]) * span;
                let x2 = r.x + (b as f32 + BEAT[k as usize][0]) * span;
                // How long ago the head passed this segment, as a fraction of a sweep.
                let mut behind = head - ((x1 + x2) * 0.5 - r.x) / r.w;
                behind -= behind.floor();
                let glow = if self.calm() {
                    0.75
                } else {
                    0.22 + 0.78 * (1.0 - behind).powf(3.0)
                };
                list.line(
                    x1,
                    mid - BEAT[(k - 1) as usize][1] * amplitude,
                    x2,
                    mid - BEAT[k as usize][1] * amplitude,
                    thickness,
                    CYAN.with_alpha(glow),
                );
            }
        }
        if self.calm() {
            return;
        }
        let u = head * beats as f32;
        let hx = r.x + head * r.w;
        let hy = mid - beat_y(u - u.floor()) * amplitude;
        list.glow(
            Rect::new(hx - 4.0, hy - 4.0, 8.0, 8.0),
            4.0,
            14.0,
            CYAN.with_alpha(0.8),
        );
        list.circle(hx, hy, thickness * 1.5, INK);
    }

    fn week_bars(
        &self,
        list: &DrawList,
        area: Rect,
        bar: f32,
        headroom: f32,
        value_size: f32,
        time: f32,
        detailed: bool,
    ) {
        let fonts = &self.context.fonts;
        let pitch = area.w / DAYS as f32;
        let tallest = area.h - headroom;
        let base = area.y + area.h;
        for day in 0..DAYS {
            let grow = rise(time, day, 0.06, 0.6);
            let selected = if detailed {
                self.nearness(detail_item_rect(PLAY, day))
            } else if day == self.cursor[PLAY as usize] {
                1.0
            } else {
                0.0
            };
            let h = (bar * 0.5).max(self.day_hours[day as usize] / self.day_peak * tallest * grow);
            let x = area.x + pitch * (day as f32 + 0.5) - bar * 0.5;
            let radius = (bar * 0.3).min(14.0);
            list.rounded_rect(
                Rect::new(x, base - tallest, bar, tallest),
                radius,
                INK.with_alpha(0.04),
            );
            if selected > 0.01 {
                list.glow(
                    Rect::new(x, base - h, bar, h),
                    radius,
                    22.0,
                    LIME.with_alpha(0.3 * selected),
                );
            }
            list.gradient_rect(
                Rect::new(x, base - h, bar, h),
                radius,
                LIME.with_alpha(lerp(0.5, 1.0, selected)),
                LIME.with_alpha(lerp(0.22, 0.6, selected)),
            );
            let words = format!("{:.1}", self.day_hours[day as usize] * grow);
            text(
                list,
                &fonts.mono,
                &words,
                x + bar * 0.5,
                base - h - value_size * 0.55,
                value_size,
                INK.with_alpha(lerp(MUTED, 1.0, selected)),
                Align::Center,
                0.0,
            );
            // Seven labels share the tile's width, so they are tracked less there.
            text(
                list,
                &fonts.semibold,
                DAY_SHORT[day as usize],
                x + bar * 0.5 + 1.0,
                base + (if detailed { 38.0 } else { 28.0 }),
                if detailed { 18.0 } else { 15.0 },
                INK.with_alpha(lerp(MUTED, 1.0, selected)),
                Align::Center,
                if detailed { 3.0 } else { 1.5 },
            );
        }
    }

    fn storage_bar(&self, list: &DrawList, bar: Rect, time: f32, detailed: bool) {
        let radius = (bar.h * 0.5).min(10.0);
        let gap: f32 = 4.0;
        list.rounded_rect(bar, radius, INK.with_alpha(0.05));
        let mut x = bar.x;
        for k in 0..SEGMENTS {
            // The segments fill in sequence, each starting as the one before
            // it is nearly done.
            let grow = rise(time, k, 0.16, 0.5);
            let full = bar.w * STORAGE_PARTS[k as usize].gigabytes as f32 / DRIVE_GB as f32;
            let w = (full * grow - gap).max(0.0);
            let selected = if detailed {
                self.nearness(detail_item_rect(STORAGE, k))
            } else {
                0.0
            };
            if w > 1.0 {
                let part = Rect::new(x, bar.y, w, bar.h);
                if selected > 0.01 {
                    list.glow(
                        part,
                        radius,
                        20.0,
                        segment_color(k).with_alpha(0.45 * selected),
                    );
                }
                list.rounded_rect(
                    part,
                    radius,
                    if detailed {
                        mix(
                            segment_color(k).with_alpha(0.55),
                            segment_color(k),
                            selected,
                        )
                    } else {
                        segment_color(k)
                    },
                );
            }
            x += full * grow;
        }
    }

    /// Each takes the tile's rectangle and the seconds since its chart started
    /// to animate, and draws everything but the label.
    fn tile_frame(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let known = self.tile_stats.count > 0;
        let up = rise(time, 0, 0.0, 0.9);
        self.caps(
            list,
            "FPS",
            r.x + r.w - PAD,
            r.y + 84.0,
            17.0,
            INK.with_alpha(MUTED),
            Align::Right,
        );
        self.number(
            list,
            known,
            0,
            (self.shown_fps * up) as f64,
            r.x + r.w - PAD - 56.0,
            r.y + 84.0,
            64.0,
            INK,
            Align::Right,
        );
        let words = if !known {
            String::from("No frames presented yet")
        } else if self.tile_stats.late == 0 {
            format!("No late frames in the last {}", self.tile_stats.count)
        } else {
            format!(
                "{} late of the last {} frames",
                self.tile_stats.late, self.tile_stats.count
            )
        };
        text(
            list,
            &fonts.regular,
            &words,
            r.x + PAD,
            r.y + 84.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        self.frame_graph(
            list,
            Rect::new(r.x + PAD, r.y + 116.0, r.w - 2.0 * PAD, 186.0),
            WINDOWS[0],
            self.tile_stats,
            time,
            false,
        );
        let names = ["MIN", "AVG", "MAX"];
        let values = [
            self.tile_stats.min,
            self.tile_stats.avg,
            self.tile_stats.max,
        ];
        for k in 0_i32..3 {
            let x = r.x + PAD + k as f32 * 190.0;
            self.caps(
                list,
                names[k as usize],
                x,
                r.y + 352.0,
                15.0,
                INK.with_alpha(MUTED),
                Align::Left,
            );
            self.number(
                list,
                known,
                2,
                (values[k as usize] * up) as f64,
                x + 56.0,
                r.y + 354.0,
                26.0,
                INK,
                Align::Left,
            );
        }
        text(
            list,
            &fonts.regular,
            "in milliseconds",
            r.x + r.w - PAD,
            r.y + 353.0,
            20.0,
            INK.with_alpha(FAINT),
            Align::Right,
            0.0,
        );
    }

    fn tile_play(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let words = format!("{:.1}", self.week_total * rise(time, 0, 0.0, 0.9));
        let w = text(
            list,
            &fonts.mono,
            &words,
            r.x + PAD,
            r.y + 102.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "hours this week",
            r.x + PAD + w + 12.0,
            r.y + 102.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        self.week_bars(
            list,
            Rect::new(r.x + PAD, r.y + 132.0, r.w - 2.0 * PAD, 200.0),
            32.0,
            30.0,
            18.0,
            time,
            false,
        );
    }

    fn tile_renderer(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let up = rise(time, 0, 0.0, 0.9);
        let mut words = format!("{}", (self.shown_calls as f32 * up + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            r.x + PAD,
            r.y + 118.0,
            60.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "draw calls this frame",
            r.x + PAD,
            r.y + 150.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        words = format!("{}", (self.shown_shapes as f32 * up + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            r.x + PAD,
            r.y + 226.0,
            60.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "shapes this frame",
            r.x + PAD,
            r.y + 258.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(r.x + PAD, r.y + 284.0, r.w - 2.0 * PAD, 1.0),
            0.0,
            INK.with_alpha(0.1),
        );
        self.caps(
            list,
            "SOUNDS PLAYING",
            r.x + PAD,
            r.y + 320.0,
            15.0,
            INK.with_alpha(MUTED),
            Align::Left,
        );
        words = format!("{}", self.shown_voices);
        text(
            list,
            &fonts.mono,
            &words,
            r.x + r.w - PAD,
            r.y + 322.0,
            24.0,
            INK,
            Align::Right,
            0.0,
        );
        let pitch = (r.w - 2.0 * PAD - 16.0) / (PIPS - 1) as f32;
        for k in 0..PIPS {
            let cx = r.x + PAD + 8.0 + k as f32 * pitch;
            let in_ = rise(time, k, 0.03, 0.3);
            if k < self.shown_voices {
                list.glow(
                    Rect::new(cx - 6.0, r.y + 346.0, 12.0, 12.0),
                    6.0,
                    10.0,
                    CYAN.with_alpha(0.5),
                );
                list.circle(cx, r.y + 352.0, 8.0, CYAN);
            } else {
                list.circle(cx, r.y + 352.0, 8.0 * in_, INK.with_alpha(0.12));
            }
        }
    }

    fn tile_completion(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let up = rise(time, 0, 0.0, 1.0);
        let cx = r.cx();
        let cy = r.y + 178.0;
        list.arc(cx, cy, 98.0, 16.0, 0.0, TAU, INK.with_alpha(0.08), true);
        list.arc(
            cx,
            cy,
            98.0,
            16.0,
            0.0,
            TAU * self.average * up,
            AMBER,
            true,
        );
        let words = format!("{}%", (self.average * 100.0 * up + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            cx,
            cy + 12.0,
            50.0,
            INK,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "complete",
            cx,
            cy + 42.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Center,
            0.0,
        );
        let counts = [self.finished, self.started];
        let names = ["finished", "in progress"];
        for k in 0_i32..2 {
            let x = r.x + PAD + k as f32 * (r.w - 2.0 * PAD) * 0.48;
            let y = r.y + 332.0;
            let grow = rise(time, 2 + k, 0.12, 0.8);
            list.arc(x + 24.0, y, 24.0, 6.0, 0.0, TAU, INK.with_alpha(0.08), true);
            list.arc(
                x + 24.0,
                y,
                24.0,
                6.0,
                0.0,
                TAU * counts[k as usize] as f32 / self.titles as f32 * grow,
                if k == 0 { AMBER } else { mix(AMBER, INK, 0.55) },
                true,
            );
            let words = format!("{}", (counts[k as usize] as f32 * grow + 0.5) as i32);
            text(
                list,
                &fonts.mono,
                &words,
                x + 62.0,
                y - 2.0,
                26.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                names[k as usize],
                x + 62.0,
                y + 22.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
        }
    }

    fn tile_storage(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let used = DRIVE_GB - STORAGE_PARTS[(SEGMENTS - 1) as usize].gigabytes;
        let words = format!("of {} GB used", DRIVE_GB);
        let w = fonts.regular.measure(&words, 22.0, 0.0);
        text(
            list,
            &fonts.regular,
            &words,
            r.x + r.w - PAD,
            r.y + 50.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Right,
            0.0,
        );
        let words = format!("{}", (used as f32 * rise(time, 0, 0.0, 0.9) + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            r.x + r.w - PAD - w - 12.0,
            r.y + 50.0,
            34.0,
            INK,
            Align::Right,
            0.0,
        );
        self.storage_bar(
            list,
            Rect::new(r.x + PAD, r.y + 76.0, r.w - 2.0 * PAD, 28.0),
            time,
            false,
        );
        let mut x = r.x + PAD;
        for k in 0..SEGMENTS {
            list.push_opacity(rise(time, k, 0.16, 0.5));
            list.circle(x + 7.0, r.y + 143.0, 7.0, legend_color(k));
            x += 24.0;
            x += text(
                list,
                &fonts.regular,
                STORAGE_PARTS[k as usize].name,
                x,
                r.y + 150.0,
                20.0,
                INK.with_alpha(0.85),
                Align::Left,
                0.0,
            );
            let words = format!("{}", STORAGE_PARTS[k as usize].gigabytes);
            x += 10.0
                + text(
                    list,
                    &fonts.mono,
                    &words,
                    x + 10.0,
                    r.y + 150.0,
                    20.0,
                    INK.with_alpha(MUTED),
                    Align::Left,
                    0.0,
                );
            x += 6.0
                + text(
                    list,
                    &fonts.regular,
                    "GB",
                    x + 6.0,
                    r.y + 150.0,
                    20.0,
                    INK.with_alpha(MUTED),
                    Align::Left,
                    0.0,
                );
            x += 40.0;
            list.pop_opacity();
        }
    }

    fn tile_session(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let seconds = self.context.telemetry.borrow().uptime as i32;
        let words = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600 % 100,
            seconds / 60 % 60,
            seconds % 60
        );
        let w = text(
            list,
            &fonts.mono,
            &words,
            r.x + PAD,
            r.y + 104.0,
            40.0,
            INK,
            Align::Left,
            0.0,
        );
        list.push_opacity(rise(time, 1, 0.1, 0.5));
        self.heartbeat(
            list,
            Rect::new(
                r.x + PAD + w + 24.0,
                r.y + 62.0,
                r.w - 2.0 * PAD - w - 24.0,
                56.0,
            ),
            2,
            2.5,
        );
        list.pop_opacity();
        let words = format!(
            "{} designs loaded",
            (self.designs as f32 * rise(time, 0, 0.0, 0.9) + 0.5) as i32
        );
        text(
            list,
            &fonts.regular,
            &words,
            r.x + PAD,
            r.y + 150.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
    }

    fn tile_trophies(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        let up = rise(time, 0, 0.0, 0.9);
        let total = self.titles * STARS_PER_TITLE;
        let share = self.earned as f32 / total as f32;
        let words = format!("{}", (self.earned as f32 * up + 0.5) as i32);
        let w = text(
            list,
            &fonts.mono,
            &words,
            r.x + PAD,
            r.y + 104.0,
            40.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = format!("of {}", total);
        text(
            list,
            &fonts.regular,
            &words,
            r.x + PAD + w + 12.0,
            r.y + 104.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        self.star_row(
            list,
            r.x + r.w - PAD - 4.0 * 34.0 - 28.0,
            r.y + 90.0,
            14.0,
            34.0,
            share * STARS_PER_TITLE as f32,
            time - 0.2,
        );
        let bar = Rect::new(r.x + PAD, r.y + 126.0, r.w - 2.0 * PAD, 10.0);
        list.rounded_rect(bar, 5.0, INK.with_alpha(0.1));
        list.rounded_rect(
            Rect::new(bar.x, bar.y, (bar.w * share * up).max(10.0), bar.h),
            5.0,
            AMBER,
        );
        let words = format!("{}% unlocked", (share * 100.0 * up + 0.5) as i32);
        text(
            list,
            &fonts.regular,
            &words,
            r.x + PAD,
            r.y + 164.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
    }

    fn tile_recent(&self, list: &DrawList, r: Rect, time: f32) {
        let fonts = &self.context.fonts;
        for k in 0_i32..3 {
            let it = self.item(self.recent[k as usize]);
            let in_ = rise(time, k, 0.09, 0.5);
            let y = r.y + 74.0 + k as f32 * 100.0 + 12.0 * (1.0 - in_);
            list.push_opacity(in_);
            list.image(
                it.cover,
                Rect::new(r.x + PAD, y, 84.0, 84.0),
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                16.0,
            );
            let x = r.x + PAD + 104.0;
            let width = r.w - 2.0 * PAD - 104.0;
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(it.title, 24.0, width, 0.0),
                x,
                y + 30.0,
                24.0,
                INK,
                Align::Left,
                0.0,
            );
            let words = format!("{} h played", it.hours);
            text(
                list,
                &fonts.regular,
                &words,
                x,
                y + 58.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            list.rounded_rect(Rect::new(x, y + 72.0, width, 6.0), 3.0, INK.with_alpha(0.1));
            list.rounded_rect(
                Rect::new(x, y + 72.0, (width * it.progress * in_).max(6.0), 6.0),
                3.0,
                LIME,
            );
            list.pop_opacity();
        }
    }

    fn draw_tile_content(&self, list: &DrawList, tile: i32, r: Rect, time: f32) {
        match tile {
            FRAME => {
                self.tile_frame(list, r, time);
            }
            PLAY => {
                self.tile_play(list, r, time);
            }
            RENDERER => {
                self.tile_renderer(list, r, time);
            }
            COMPLETION => {
                self.tile_completion(list, r, time);
            }
            STORAGE => {
                self.tile_storage(list, r, time);
            }
            SESSION => {
                self.tile_session(list, r, time);
            }
            TROPHIES => {
                self.tile_trophies(list, r, time);
            }
            _ => {
                self.tile_recent(list, r, time);
            }
        }
    }

    /// Laid out in the final rectangle (kDetail); `time` is the seconds since
    /// the detail's charts started to animate.
    /// A quiet inner card: stat blocks, list rows.
    fn block(&self, list: &DrawList, r: Rect, radius: f32) {
        list.bordered_rect(r, radius, INK.with_alpha(0.045), 1.0, INK.with_alpha(0.06));
    }

    /// The glide highlight of a detail view, with the refusal nudge.
    fn cursor_rect(&self) -> Rect {
        let mut ring = self.cursor_ring.value();
        let nudge = shake(self.refusal.value, self.clock, 10.0, 9.0);
        ring.x += nudge * self.refusal_x;
        ring.y += nudge * self.refusal_y;
        ring
    }

    fn detail_frame(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        // The window stepper: one bright pill glides under the three labels.
        let pill = self.cursor_rect();
        for k in 0_i32..3 {
            self.block(list, detail_item_rect(FRAME, k), 26.0);
        }
        list.glow(pill, 26.0, 16.0, CYAN.with_alpha(0.35));
        list.rounded_rect(pill, 26.0, CYAN);
        for k in 0_i32..3 {
            let chip = detail_item_rect(FRAME, k);
            let words = format!("{} frames", WINDOWS[k as usize]);
            text(
                list,
                &fonts.semibold,
                &words,
                chip.cx(),
                chip.cy() + 8.0,
                22.0,
                mix(INK.with_alpha(0.8), NIGHT, self.nearness(chip)),
                Align::Center,
                0.0,
            );
        }
        let window = WINDOWS[self.cursor[FRAME as usize] as usize];
        let graph = Rect::new(LEFT, 300.0, WIDE, 372.0);
        self.frame_graph(list, graph, window, self.detail_stats, time, true);
        let words = format!("{} frames ago", window);
        text(
            list,
            &fonts.regular,
            &words,
            graph.x,
            graph.y + graph.h + 30.0,
            20.0,
            INK.with_alpha(FAINT),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            if self.live { "now" } else { "paused" },
            graph.x + graph.w,
            graph.y + graph.h + 30.0,
            20.0,
            INK.with_alpha(FAINT),
            Align::Right,
            0.0,
        );
        let known = self.detail_stats.count > 0;
        let names = [
            "FPS", "FASTEST", "AVERAGE", "SLOWEST", "MEDIAN", "95TH", "99TH",
        ];
        let units = [
            "per second",
            "ms",
            "ms",
            "ms",
            "ms",
            "ms, 5% slower",
            "ms, 1% slower",
        ];
        let values = [
            self.shown_fps,
            self.detail_stats.min,
            self.detail_stats.avg,
            self.detail_stats.max,
            self.detail_stats.p50,
            self.detail_stats.p95,
            self.detail_stats.p99,
        ];
        let width = (WIDE - 6.0 * 16.0) / 7.0;
        for k in 0_i32..7 {
            let in_ = rise(time, k, 0.05, 0.5);
            let card = Rect::new(
                LEFT + k as f32 * (width + 16.0),
                734.0 + 16.0 * (1.0 - in_),
                width,
                166.0,
            );
            list.push_opacity(in_);
            self.block(list, card, 20.0);
            self.caps(
                list,
                names[k as usize],
                card.x + 22.0,
                card.y + 42.0,
                15.0,
                if k == 0 { CYAN } else { INK.with_alpha(MUTED) },
                Align::Left,
            );
            self.number(
                list,
                known,
                if k == 0 { 0 } else { 2 },
                (values[k as usize] * in_) as f64,
                card.x + 22.0,
                card.y + 100.0,
                42.0,
                INK,
                Align::Left,
            );
            text(
                list,
                &fonts.regular,
                units[k as usize],
                card.x + 22.0,
                card.y + 136.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn detail_renderer(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let names = ["DRAW CALLS", "SHAPES", "SOUNDS PLAYING"];
        let notes = [
            "batches sent to the GPU this frame",
            "instanced quads this frame",
            "of 32 mixer voices",
        ];
        let values = [self.shown_calls, self.shown_shapes, self.shown_voices];
        let width = (WIDE - 2.0 * 24.0) / 3.0;
        for k in 0_i32..3 {
            let in_ = rise(time, k, 0.08, 0.5);
            let card = Rect::new(
                LEFT + k as f32 * (width + 24.0),
                300.0 + 18.0 * (1.0 - in_),
                width,
                380.0,
            );
            list.push_opacity(in_);
            self.block(list, card, 24.0);
            self.caps(
                list,
                names[k as usize],
                card.x + 28.0,
                card.y + 50.0,
                16.0,
                CYAN,
                Align::Left,
            );
            let words = format!("{}", (values[k as usize] as f32 * in_ + 0.5) as i32);
            text(
                list,
                &fonts.mono,
                &words,
                card.x + 28.0,
                card.y + 158.0,
                88.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                notes[k as usize],
                card.x + 28.0,
                card.y + 200.0,
                22.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            let chart = Rect::new(card.x + 28.0, card.y + 238.0, card.w - 56.0, 108.0);
            if k == 0 {
                self.sparkline(list, chart, &self.calls_history, time);
            } else if k == 1 {
                self.sparkline(list, chart, &self.shapes_history, time);
            } else {
                // One pip per mixer voice, two rows of sixteen.
                let pitch = chart.w / 16.0;
                for v in 0..VOICES {
                    let cx = chart.x + pitch * ((v % 16) as f32 + 0.5);
                    let cy = chart.y + 30.0 + (v / 16) as f32 * 44.0;
                    if v < self.shown_voices {
                        list.glow(
                            Rect::new(cx - 7.0, cy - 7.0, 14.0, 14.0),
                            7.0,
                            10.0,
                            CYAN.with_alpha(0.5),
                        );
                    }
                    list.circle(
                        cx,
                        cy,
                        10.0,
                        if v < self.shown_voices {
                            CYAN
                        } else {
                            INK.with_alpha(0.12)
                        },
                    );
                }
            }
            list.pop_opacity();
        }
        list.push_opacity(rise(time, 4, 0.08, 0.5));
        let words = if self.shown_calls > 0 {
            format!(
                "{:.1} shapes per draw call",
                self.shown_shapes as f64 / self.shown_calls as f64
            )
        } else {
            String::from("No frame measured yet")
        };
        text(
            list,
            &fonts.semibold,
            &words,
            LEFT,
            756.0,
            30.0,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            "Every shape is one instanced quad. A draw call ends when the texture or the clip rectangle changes, so a screen that shares its textures and clips whole regions stays cheap however much it draws.",
            LEFT,
            806.0,
            24.0,
            1240.0,
            36.0,
            INK.with_alpha(MUTED),
            3,
            Align::Left,
        );
        list.pop_opacity();
    }

    /// The tooltip's text for one day, so two of them can cross-fade.
    fn bubble_text(&self, list: &DrawList, bubble: Rect, day: i32, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        list.push_opacity(alpha);
        text(
            list,
            &fonts.semibold,
            DAY_LONG[day as usize],
            bubble.x + 24.0,
            bubble.y + 38.0,
            24.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "h",
            bubble.x + bubble.w - 24.0,
            bubble.y + 38.0,
            24.0,
            LIME,
            Align::Right,
            0.0,
        );
        let words = format!("{:.1}", self.day_hours[day as usize]);
        text(
            list,
            &fonts.mono,
            &words,
            bubble.x + bubble.w - 46.0,
            bubble.y + 38.0,
            24.0,
            LIME,
            Align::Right,
            0.0,
        );
        let words = format!("Mostly {}", self.item(self.day_top[day as usize]).title);
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(&words, 20.0, bubble.w - 48.0, 0.0),
            bubble.x + 24.0,
            bubble.y + 70.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn detail_play(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let column = self.cursor_rect();
        list.rounded_rect(
            Rect::new(column.x + 10.0, column.y, column.w - 20.0, column.h),
            22.0,
            INK.with_alpha(0.05),
        );
        let tallest = BARS_AREA.h - BARS_HEADROOM;
        let base = BARS_AREA.y + BARS_AREA.h;
        let mean = self.week_total / DAYS as f32;
        let mean_y = base - mean / self.day_peak * tallest;
        list.push_opacity(rise(time, 6, 0.06, 0.5));
        self.dashed(
            list,
            BARS_AREA.x,
            BARS_AREA.x + BARS_AREA.w,
            mean_y,
            INK.with_alpha(0.3),
        );
        let words = format!("average {:.1} h", mean);
        text(
            list,
            &fonts.regular,
            &words,
            BARS_AREA.x + 4.0,
            mean_y - 10.0,
            20.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        self.week_bars(list, BARS_AREA, 84.0, BARS_HEADROOM, 24.0, time, true);
        // The tooltip rides on the cursor's spring, so it glides along the
        // top of the chart with the selection; a dotted leader drops to the
        // selected bar and the text cross-fades.
        let cx = column.cx();
        let bubble = Rect::new(
            (cx - 170.0)
                .max(LEFT)
                .min(BARS_AREA.x + BARS_AREA.w - 340.0),
            BARS_AREA.y + 2.0,
            340.0,
            88.0,
        );
        let tip = bubble.y + bubble.h + 12.0;
        list.push_opacity(rise(time, 7, 0.06, 0.4));
        let dots = ((self.leader_y.value - tip - 10.0) / 12.0).ceil() as i32;
        for i in 0..dots {
            list.circle(cx, tip + 10.0 + i as f32 * 12.0, 2.0, LIME.with_alpha(0.55));
        }
        list.shadow(
            Rect::new(bubble.x, bubble.y + 10.0, bubble.w, bubble.h),
            20.0,
            26.0,
            BLACK.with_alpha(0.5),
        );
        list.rotated_rect(
            Rect::new(cx - 10.0, tip - 22.0, 20.0, 20.0),
            4.0,
            TAU / 8.0,
            Color::rgb(0x222c48, 1.0),
        );
        list.bordered_rect(
            bubble,
            20.0,
            Color::rgb(0x222c48, 1.0),
            1.5,
            LIME.with_alpha(0.45),
        );
        if self.swap.running {
            let t = self.swap.progress();
            self.bubble_text(list, bubble, self.previous, 1.0 - smoothstep(t * 2.2));
            self.bubble_text(
                list,
                bubble,
                self.cursor[PLAY as usize],
                smoothstep((t - 0.25) / 0.75),
            );
        } else {
            self.bubble_text(list, bubble, self.cursor[PLAY as usize], 1.0);
        }
        list.pop_opacity();
        // The week in words.
        let x: f32 = 1316.0;
        let up = rise(time, 0, 0.0, 0.9);
        let words = format!("{:.1}", self.week_total * up);
        let w = text(
            list,
            &fonts.mono,
            &words,
            x,
            400.0,
            84.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "hours",
            x + w + 16.0,
            400.0,
            28.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "played this week",
            x,
            444.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        let names = [
            "Daily average",
            "Busiest day",
            "Most played",
            "Titles played",
        ];
        for k in 0_i32..4 {
            let in_ = rise(time, 2 + k, 0.07, 0.5);
            let y = 520.0 + k as f32 * 92.0 + 14.0 * (1.0 - in_);
            list.push_opacity(in_);
            text(
                list,
                &fonts.regular,
                names[k as usize],
                x,
                y,
                22.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            let words = if k == 0 {
                format!("{:.1} hours", mean)
            } else if k == 1 {
                DAY_LONG[self.busiest as usize].to_string()
            } else if k == 2 {
                self.item(self.day_top[self.busiest as usize])
                    .title
                    .to_string()
            } else {
                format!("{} of {}", self.started + self.finished, self.titles)
            };
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(&words, 30.0, RIGHT - x, 0.0),
                x,
                y + 38.0,
                30.0,
                INK,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn detail_completion(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let up = rise(time, 0, 0.0, 1.0);
        let chosen = self.item(self.ranked[self.cursor[COMPLETION as usize] as usize]);
        // Outer ring: the library's average. Inner ring: the selected title,
        // in its own colour, on a spring so it sweeps between values.
        let cx: f32 = 392.0;
        let cy: f32 = 548.0;
        list.arc(cx, cy, 178.0, 26.0, 0.0, TAU, INK.with_alpha(0.08), true);
        list.arc(
            cx,
            cy,
            178.0,
            26.0,
            0.0,
            TAU * self.average * up,
            AMBER,
            true,
        );
        list.arc(cx, cy, 136.0, 12.0, 0.0, TAU, INK.with_alpha(0.06), true);
        list.arc(
            cx,
            cy,
            136.0,
            12.0,
            0.0,
            TAU * self.inner_ring.value * up,
            chosen.accent,
            true,
        );
        let words = format!("{}%", (self.average * 100.0 * up + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            cx,
            cy + 16.0,
            76.0,
            INK,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "library average",
            cx,
            cy + 54.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Center,
            0.0,
        );
        let words = format!(
            "{}  {}%",
            chosen.title,
            (self.inner_ring.value * 100.0 + 0.5) as i32
        );
        let legend = fonts.regular.font.fit(&words, 22.0, 400.0, 0.0);
        let half = fonts.regular.measure(&legend, 22.0, 0.0) * 0.5;
        list.circle(cx - half - 16.0, 781.0, 7.0, chosen.accent);
        text(
            list,
            &fonts.regular,
            &legend,
            cx + 6.0,
            788.0,
            22.0,
            INK.with_alpha(0.85),
            Align::Center,
            0.0,
        );
        let counts = [
            self.finished,
            self.started,
            self.titles - self.finished - self.started,
        ];
        let names = ["finished", "in progress", "not started"];
        for k in 0_i32..3 {
            let x = LEFT + 20.0 + k as f32 * 160.0;
            let words = format!(
                "{}",
                (counts[k as usize] as f32 * rise(time, 2 + k, 0.1, 0.7) + 0.5) as i32
            );
            text(
                list,
                &fonts.mono,
                &words,
                x,
                856.0,
                36.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                names[k as usize],
                x,
                886.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
        }
        let ring = self.cursor_rect();
        list.glow(ring, 22.0, 18.0, AMBER.with_alpha(0.16));
        list.bordered_rect(ring, 22.0, INK.with_alpha(0.07), 2.0, AMBER);
        for k in 0..RANKED {
            let it = self.item(self.ranked[k as usize]);
            let row = detail_item_rect(COMPLETION, k);
            let in_ = rise(time, k, 0.035, 0.45);
            list.push_opacity(in_);
            list.image(
                it.cover,
                Rect::new(row.x + 16.0, row.y + 16.0, 60.0, 60.0),
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                12.0,
            );
            let x = row.x + 96.0;
            let width = row.w - 96.0 - 104.0;
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(it.title, 24.0, width, 0.0),
                x,
                row.y + 42.0,
                24.0,
                INK,
                Align::Left,
                0.0,
            );
            list.rounded_rect(
                Rect::new(x, row.y + 60.0, width, 10.0),
                5.0,
                INK.with_alpha(0.1),
            );
            list.rounded_rect(
                Rect::new(x, row.y + 60.0, (width * it.progress * in_).max(10.0), 10.0),
                5.0,
                AMBER,
            );
            let words = format!("{}%", (it.progress * 100.0 * in_ + 0.5) as i32);
            text(
                list,
                &fonts.mono,
                &words,
                row.x + row.w - 22.0,
                row.y + 56.0,
                24.0,
                INK,
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn detail_storage(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let used = DRIVE_GB - STORAGE_PARTS[(SEGMENTS - 1) as usize].gigabytes;
        let words = format!("of {} GB used", DRIVE_GB);
        let w = fonts.regular.measure(&words, 26.0, 0.0);
        text(
            list,
            &fonts.regular,
            &words,
            RIGHT,
            258.0,
            26.0,
            INK.with_alpha(MUTED),
            Align::Right,
            0.0,
        );
        let words = format!("{}", (used as f32 * rise(time, 0, 0.0, 0.9) + 0.5) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            RIGHT - w - 14.0,
            258.0,
            52.0,
            INK,
            Align::Right,
            0.0,
        );
        let bar = Rect::new(LEFT, 300.0, WIDE, 48.0);
        self.storage_bar(list, bar, time, true);
        let ring = self.cursor_rect();
        list.glow(ring, 24.0, 20.0, ROSE.with_alpha(0.1));
        list.bordered_rect(ring, 24.0, INK.with_alpha(0.04), 2.0, ROSE);
        for k in 0..SEGMENTS {
            let part = &STORAGE_PARTS[k as usize];
            let card = detail_item_rect(STORAGE, k);
            let in_ = rise(time, k, 0.16, 0.5);
            list.push_opacity(in_);
            self.block(list, card, 24.0);
            list.circle(card.x + 38.0, card.y + 46.0, 9.0, legend_color(k));
            text(
                list,
                &fonts.semibold,
                part.name,
                card.x + 60.0,
                card.y + 55.0,
                26.0,
                INK,
                Align::Left,
                0.0,
            );
            let words = format!("{}", (part.gigabytes as f32 * in_ + 0.5) as i32);
            let gw = text(
                list,
                &fonts.mono,
                &words,
                card.x + 28.0,
                card.y + 150.0,
                68.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "GB",
                card.x + 28.0 + gw + 12.0,
                card.y + 150.0,
                26.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            let words = format!(
                "{:.0}% of the drive",
                part.gigabytes as f64 * 100.0 / DRIVE_GB as f64
            );
            text(
                list,
                &fonts.regular,
                &words,
                card.x + 28.0,
                card.y + 192.0,
                22.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            list.rounded_rect(
                Rect::new(card.x + 28.0, card.y + 226.0, card.w - 56.0, 1.0),
                0.0,
                INK.with_alpha(0.1),
            );
            for line in 0_i32..3 {
                text(
                    list,
                    &fonts.regular,
                    &fonts
                        .regular
                        .font
                        .fit(part.lines[line as usize], 22.0, card.w - 56.0, 0.0),
                    card.x + 28.0,
                    card.y + 278.0 + line as f32 * 44.0,
                    22.0,
                    INK.with_alpha(0.85),
                    Align::Left,
                    0.0,
                );
            }
            list.pop_opacity();
        }
    }

    fn detail_session(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let seconds = self.context.telemetry.borrow().uptime as i32;
        let words = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600 % 100,
            seconds / 60 % 60,
            seconds % 60
        );
        text(
            list,
            &fonts.mono,
            &words,
            LEFT - 6.0,
            424.0,
            124.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "since the app opened",
            LEFT,
            474.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        list.push_opacity(rise(time, 1, 0.1, 0.6));
        self.heartbeat(list, Rect::new(LEFT, 516.0, WIDE, 150.0), 8, 3.0);
        list.pop_opacity();
        let settings = self.context.settings.get();
        let names = ["DESIGNS", "SOUND SET", "OUTPUT", "MOTION"];
        let notes = [
            "switch with L1 and R1",
            "tuned chimes in one key",
            "laid out on a 1920 x 1080 canvas",
            "from the settings",
        ];
        let width = (WIDE - 3.0 * 24.0) / 4.0;
        for k in 0_i32..4 {
            let in_ = rise(time, 2 + k, 0.07, 0.5);
            let card = Rect::new(
                LEFT + k as f32 * (width + 24.0),
                724.0 + 16.0 * (1.0 - in_),
                width,
                176.0,
            );
            list.push_opacity(in_);
            self.block(list, card, 20.0);
            self.caps(
                list,
                names[k as usize],
                card.x + 26.0,
                card.y + 44.0,
                15.0,
                CYAN,
                Align::Left,
            );
            let words = if k == 0 {
                format!("{} loaded", self.designs)
            } else if k == 1 {
                String::from("Glass")
            } else if k == 2 {
                Settings::RESOLUTIONS[settings
                    .resolution
                    .max(0)
                    .min(Settings::RESOLUTION_COUNT - 1)
                    as usize]
                    .label
                    .to_string()
            } else {
                (if settings.reduced_motion {
                    "Reduced"
                } else {
                    "Full"
                })
                .to_string()
            };
            text(
                list,
                &fonts.semibold,
                &words,
                card.x + 26.0,
                card.y + 102.0,
                38.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                &fonts
                    .regular
                    .font
                    .fit(notes[k as usize], 20.0, card.w - 52.0, 0.0),
                card.x + 26.0,
                card.y + 142.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn detail_trophies(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let up = rise(time, 0, 0.0, 0.9);
        let total = self.titles * STARS_PER_TITLE;
        let share = self.earned as f32 / total as f32;
        let words = format!("{}", (self.earned as f32 * up + 0.5) as i32);
        let w = text(
            list,
            &fonts.mono,
            &words,
            LEFT,
            400.0,
            96.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = format!("of {}", total);
        text(
            list,
            &fonts.regular,
            &words,
            LEFT + w + 18.0,
            400.0,
            30.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "achievements unlocked",
            LEFT,
            446.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        self.star_row(
            list,
            LEFT,
            524.0,
            30.0,
            78.0,
            share * STARS_PER_TITLE as f32,
            time - 0.2,
        );
        let bar = Rect::new(LEFT, 590.0, 400.0, 14.0);
        list.rounded_rect(bar, 7.0, INK.with_alpha(0.1));
        list.rounded_rect(
            Rect::new(bar.x, bar.y, (bar.w * share * up).max(14.0), bar.h),
            7.0,
            AMBER,
        );
        let words = format!(
            "{}% of everything there is",
            (share * 100.0 * up + 0.5) as i32
        );
        text(
            list,
            &fonts.regular,
            &words,
            LEFT,
            644.0,
            22.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        let words = format!("{}", self.perfect);
        let pw = text(
            list,
            &fonts.mono,
            &words,
            LEFT,
            760.0,
            56.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "titles with every star",
            LEFT + pw + 16.0,
            760.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            "Five stars per title: one for each fifth of its story.",
            LEFT,
            816.0,
            22.0,
            400.0,
            32.0,
            INK.with_alpha(FAINT),
            2,
            Align::Left,
        );
        let ring = self.cursor_rect();
        list.glow(ring, 22.0, 18.0, AMBER.with_alpha(0.16));
        list.bordered_rect(ring, 22.0, INK.with_alpha(0.07), 2.0, AMBER);
        for k in 0..RANKED {
            let it = self.item(self.ranked[k as usize]);
            let card = detail_item_rect(TROPHIES, k);
            let in_ = rise(time, k, 0.035, 0.45);
            list.push_opacity(in_);
            list.image(
                it.cover,
                Rect::new(card.x + 18.0, card.y + 18.0, 108.0, 108.0),
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                16.0,
            );
            let x = card.x + 146.0;
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(it.title, 24.0, card.w - 164.0, 0.0),
                x,
                card.y + 48.0,
                24.0,
                INK,
                Align::Left,
                0.0,
            );
            self.star_row(
                list,
                x,
                card.y + 78.0,
                12.0,
                30.0,
                Self::stars_of(it) as f32,
                time - 0.2 - 0.035 * k as f32,
            );
            let words = format!("{} of {}", Self::stars_of(it), STARS_PER_TITLE);
            text(
                list,
                &fonts.regular,
                &words,
                x,
                card.y + 122.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
    }

    /// The selected title in words, drawn at an opacity and an offset so two
    /// of them can cross-fade.
    fn recent_info(&self, list: &DrawList, index: i32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = self.item(self.recent[index as usize]);
        list.push_opacity(alpha);
        let x = LEFT + slide;
        self.caps(list, &upper(it.genre), x, 704.0, 17.0, LIME, Align::Left);
        text(
            list,
            &fonts.display,
            it.title,
            x - 2.0,
            760.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            808.0,
            26.0,
            1000.0,
            38.0,
            INK.with_alpha(0.82),
            2,
            Align::Left,
        );
        let sx = 1340.0 + slide;
        let words = format!("{}", it.hours);
        let mut w = text(
            list,
            &fonts.mono,
            &words,
            sx,
            760.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "hours",
            sx + w + 12.0,
            760.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        let words = format!("{}%", (it.progress * 100.0 + 0.5) as i32);
        w = text(
            list,
            &fonts.mono,
            &words,
            sx + 220.0,
            760.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "done",
            sx + 220.0 + w + 12.0,
            760.0,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        list.star(sx + 12.0, 812.0, 12.0, AMBER, 0.0);
        let words = format!("{:.1}  ·  {}", it.rating, it.studio);
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(&words, 24.0, RIGHT - sx - 36.0, 0.0),
            sx + 36.0,
            820.0,
            24.0,
            INK.with_alpha(0.82),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn detail_recent(&self, list: &DrawList, time: f32) {
        let fonts = &self.context.fonts;
        let ring = self.cursor_rect();
        for k in 0..RECENT_COUNT {
            let it = self.item(self.recent[k as usize]);
            let card = detail_item_rect(RECENT, k);
            let in_ = rise(time, k, 0.06, 0.5);
            let chosen = self.nearness(card);
            list.push_opacity(in_);
            let art = Rect::new(card.x, card.y + 18.0 * (1.0 - in_), card.w, card.w);
            list.image(
                it.cover,
                art,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0).with_alpha(lerp(0.78, 1.0, chosen)),
                22.0,
            );
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(it.title, 24.0, card.w, 0.0),
                card.x,
                card.y + card.w + 38.0,
                24.0,
                INK.with_alpha(lerp(0.8, 1.0, chosen)),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                WHEN[k as usize],
                card.x,
                card.y + card.w + 66.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "h",
                card.x + card.w,
                card.y + card.w + 66.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Right,
                0.0,
            );
            let words = format!("{}", it.hours);
            text(
                list,
                &fonts.mono,
                &words,
                card.x + card.w - 16.0,
                card.y + card.w + 66.0,
                20.0,
                INK.with_alpha(MUTED),
                Align::Right,
                0.0,
            );
            list.rounded_rect(
                Rect::new(card.x, card.y + card.w + 82.0, card.w, 6.0),
                3.0,
                INK.with_alpha(0.1),
            );
            list.rounded_rect(
                Rect::new(
                    card.x,
                    card.y + card.w + 82.0,
                    (card.w * it.progress * in_).max(6.0),
                    6.0,
                ),
                3.0,
                LIME,
            );
            list.pop_opacity();
        }
        // The ring frames the selected cover.
        let frame = Rect::new(ring.x - 6.0, ring.y - 6.0, ring.w + 12.0, ring.w + 12.0);
        list.glow(frame, 26.0, 22.0, LIME.with_alpha(0.25));
        list.bordered_rect(frame, 26.0, CLEAR, 3.0, LIME);
        list.push_opacity(rise(time, 5, 0.06, 0.5));
        if self.swap.running {
            let t = self.swap.progress();
            let move_ = if self.calm() { 0.0 } else { 1.0 };
            self.recent_info(
                list,
                self.previous,
                1.0 - smoothstep(t * 2.2),
                -28.0 * move_ * cubic_in(clamp01(t * 2.2)),
            );
            let arrive = clamp01((t - 0.25) / 0.75);
            self.recent_info(
                list,
                self.cursor[RECENT as usize],
                smoothstep(arrive),
                36.0 * move_ * (1.0 - quint_out(arrive)),
            );
        } else {
            self.recent_info(list, self.cursor[RECENT as usize], 1.0, 0.0);
        }
        list.pop_opacity();
    }

    fn draw_detail_content(&self, list: &DrawList, tile: i32, time: f32) {
        text(
            list,
            &self.context.fonts.display,
            TILES[tile as usize].headline,
            LEFT - 2.0,
            258.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        match tile {
            FRAME => {
                self.detail_frame(list, time);
            }
            PLAY => {
                self.detail_play(list, time);
            }
            RENDERER => {
                self.detail_renderer(list, time);
            }
            COMPLETION => {
                self.detail_completion(list, time);
            }
            STORAGE => {
                self.detail_storage(list, time);
            }
            SESSION => {
                self.detail_session(list, time);
            }
            TROPHIES => {
                self.detail_trophies(list, time);
            }
            _ => {
                self.detail_recent(list, time);
            }
        }
    }

    fn draw_panel(&self, list: &DrawList, r: Rect, radius: f32, lit: f32, accent: Color) {
        list.gradient_rect(
            r,
            radius,
            mix(PANEL_TOP, accent, 0.05 * lit).with_alpha(0.9),
            mix(PANEL_BOTTOM, accent, 0.02 * lit).with_alpha(0.92),
        );
        list.bordered_rect(
            r,
            radius,
            CLEAR,
            1.5,
            mix(INK.with_alpha(0.09), accent.with_alpha(0.5), lit),
        );
    }

    /// A tile in the grid. The focused one is lifted: a little larger, lit in
    /// its accent, with a shadow under it.
    fn draw_resting(&self, list: &DrawList, tile: i32) {
        let in_ = self.tile_in(tile);
        let lift = self.lift[tile as usize].value;
        let accent = accent_of(tile);
        let mut r = tile_rect(tile);
        if !self.calm() {
            r.y += 28.0 * (1.0 - in_);
        }
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 0.0;
        if tile == self.focus && !self.expanded {
            let nudge = shake(self.refusal.value, self.clock, 10.0, 9.0);
            dx = nudge * self.refusal_x;
            dy = nudge * self.refusal_y;
        }
        list.push_opacity(in_);
        list.push_transform(1.0 + LIFT * lift, r.cx(), r.cy(), dx, dy);
        if lift > 0.01 {
            list.shadow(
                Rect::new(r.x, r.y + 16.0, r.w, r.h),
                RADIUS,
                38.0,
                BLACK.with_alpha(0.5 * lift),
            );
            let breath = if self.calm() {
                0.5
            } else {
                breathe(self.clock, 2.4)
            };
            list.glow(
                r,
                RADIUS,
                26.0,
                accent.with_alpha((0.16 + 0.1 * breath) * lift),
            );
        }
        self.draw_panel(list, r, RADIUS, lift, accent);
        self.caps(
            list,
            TILES[tile as usize].label,
            r.x + PAD,
            r.y + LABEL_Y,
            LABEL_SIZE,
            accent,
            Align::Left,
        );
        self.draw_tile_content(list, tile, r, self.chart_time(tile));
        list.pop_transform();
        list.pop_opacity();
    }

    /// The one focus ring: it glides between tiles, takes each tile's size and
    /// accent, and steps aside while a tile is expanded.
    fn draw_ring(&self, list: &DrawList, open: f32) {
        let mut ring = self.ring.value();
        let nudge = shake(self.refusal.value, self.clock, 10.0, 9.0);
        if !self.expanded {
            ring.x += nudge * self.refusal_x;
            ring.y += nudge * self.refusal_y;
        }
        // While its tile is in flight the ring leaves with it, so the two
        // never separate during the last moments of a collapse.
        if !self.calm() {
            ring = lerp_rect(
                ring,
                DETAIL.inset(-5.0),
                self.expand[self.focus as usize].value,
            );
        }
        let alpha = self.tile_in(self.focus) * (1.0 - clamp01(open * 4.0));
        if alpha <= 0.01 {
            return;
        }
        list.bordered_rect(
            ring,
            RADIUS + 5.0,
            CLEAR,
            3.0,
            self.ring_colour.value(alpha),
        );
    }

    /// A tile between the grid and the detail view: the shared element. Its
    /// rectangle is interpolated by the tile's expand spring, so opening and
    /// closing follow the same path and can be interrupted at any point.
    fn draw_flight(&self, list: &DrawList, glass: u32, tile: i32) {
        let fonts = &self.context.fonts;
        let t = self.expand[tile as usize].value;
        let accent = accent_of(tile);
        let rest = tile_rect(tile);
        let scale = 1.0 + LIFT * self.lift[tile as usize].value;
        let from = scaled(rest, scale);
        // Reduced motion: no travel, the detail view simply fades in over the grid.
        let travel = if self.calm() { 1.0 } else { t };
        let panel = lerp_rect(from, DETAIL, travel);
        let radius = lerp(RADIUS, DETAIL_RADIUS, travel);
        list.push_opacity(if self.calm() { t } else { 1.0 });
        list.shadow(
            Rect::new(panel.x, panel.y + 20.0, panel.w, panel.h),
            radius,
            50.0,
            BLACK.with_alpha(0.55),
        );
        list.glow(
            panel,
            radius,
            30.0,
            accent.with_alpha(0.2 * (1.0 - 0.6 * t)),
        );
        // Frosted: the dimmed grid behind is blurred into the panel.
        list.glass(glass, panel, radius, Color::rgb(0xffffff, 1.0));
        self.draw_panel(list, panel, radius, 1.0, accent);
        // The tile's own content stays pinned to the corner and fades early.
        let leaving = if self.calm() {
            0.0
        } else {
            1.0 - clamp01(t * 2.6)
        };
        if leaving > 0.01 {
            list.push_opacity(leaving);
            list.push_transform(lerp(scale, 1.0, t), panel.x, panel.y, 0.0, 0.0);
            self.draw_tile_content(
                list,
                tile,
                Rect::new(panel.x, panel.y, rest.w, rest.h),
                99.0,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        // The label is shared by both states: it travels and grows a little.
        text(
            list,
            &fonts.semibold,
            TILES[tile as usize].label,
            panel.x + lerp(PAD * scale, DETAIL_PAD, travel),
            panel.y + lerp(LABEL_Y * scale, 50.0, travel),
            lerp(LABEL_SIZE * scale, 20.0, travel),
            accent,
            Align::Left,
            3.0,
        );
        // The detail content arrives once the panel is most of the way there.
        let arriving = if self.calm() {
            1.0
        } else {
            clamp01((t - 0.38) / 0.42)
        };
        if arriving > 0.01 {
            let moving = !self.calm() && t < 0.995;
            if moving {
                list.push_clip(panel.inset(2.0));
            }
            list.push_opacity(arriving);
            list.push_transform(
                if self.calm() {
                    1.0
                } else {
                    lerp(0.97, 1.0, arriving)
                },
                DETAIL.cx(),
                DETAIL.cy(),
                0.0,
                0.0,
            );
            self.draw_detail_content(
                list,
                tile,
                if self.calm() {
                    99.0
                } else {
                    self.detail_age - 0.3
                },
            );
            list.pop_transform();
            list.pop_opacity();
            if moving {
                list.pop_clip();
            }
        }
        list.pop_opacity();
    }

    fn draw_header(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.05, 0.5);
        list.push_opacity(in_);
        let rise_y = if self.calm() { 0.0 } else { 10.0 * (1.0 - in_) };
        let w = text(
            list,
            &fonts.display,
            "Pulse",
            GRID_X - 3.0,
            124.0 - rise_y,
            56.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "The console and the library at a glance",
            GRID_X + w + 24.0,
            124.0 - rise_y,
            24.0,
            INK.with_alpha(MUTED),
            Align::Left,
            0.0,
        );
        // The state of Square, always on screen: a chip whose dot and word
        // cross-fade between the two states.
        let live = self.live_blend.value;
        let chip_w = lerp(172.0, 122.0, live); // as wide as its word
        let chip = Rect::new(GRID_X + GRID_W - chip_w, 82.0, chip_w, 48.0);
        let dot = mix(AMBER, LIME, live);
        list.bordered_rect(
            chip,
            24.0,
            PANEL_TOP.with_alpha(0.9),
            1.5,
            dot.with_alpha(0.4),
        );
        let beat = if self.calm() {
            0.5
        } else {
            breathe(self.clock, 1.2)
        };
        list.glow(
            Rect::new(chip.x + 20.0, chip.cy() - 7.0, 14.0, 14.0),
            7.0,
            12.0,
            dot.with_alpha(0.7 * beat * live),
        );
        list.circle(chip.x + 27.0, chip.cy(), 7.0, dot);
        self.caps(
            list,
            "LIVE",
            chip.x + 48.0,
            chip.cy() + 6.0,
            17.0,
            INK.with_alpha(live),
            Align::Left,
        );
        self.caps(
            list,
            "PAUSED",
            chip.x + 48.0,
            chip.cy() + 6.0,
            17.0,
            INK.with_alpha(1.0 - live),
            Align::Left,
        );
        list.pop_opacity();
    }

    fn draw_hints(&self, frame: &mut Frame, open: f32) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let square = if self.live { "Pause" } else { "Resume" };
        // The two rows cross-fade as the detail view takes over.
        let grid = self.tile_in(TILE_COUNT) * (1.0 - clamp01(open * 2.0));
        if grid > 0.01 {
            frame.scene.push_opacity(grid);
            let hints = [
                Hint {
                    button: Button::Dpad,
                    label: "Move",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Expand",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Square,
                    label: square,
                    ..Hint::default()
                },
            ];
            draw_hints(
                &frame.scene,
                fonts,
                &style,
                &hints,
                3,
                GRID_X + GRID_W,
                true,
                HintLayout::default(),
            );
            frame.scene.pop_opacity();
        }
        let detail = clamp01(open * 2.0 - 1.0);
        if detail > 0.01 {
            frame.overlay.push_opacity(detail);
            let mut hints = [Hint::DEFAULT; 3];
            let mut count: i32 = 0;
            if !TILES[self.detail as usize].pick.is_empty() {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Dpad,
                    label: TILES[self.detail as usize].pick,
                    ..Hint::default()
                };
            }
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Square,
                label: square,
                ..Hint::default()
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Circle,
                label: "Back",
                ..Hint::default()
            };
            draw_hints(
                &frame.overlay,
                fonts,
                &style,
                &hints,
                count,
                GRID_X + GRID_W,
                true,
                HintLayout::default(),
            );
            frame.overlay.pop_opacity();
        }
    }
}

impl Concept for Dashboard {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "dashboard",
            name: "Pulse Dashboard",
            tagline: "A bento grid of live data tiles that expand into detail views",
            source: "src/concepts/dashboard.rs",
            sounds: SoundSet::Glass,
            accent: CYAN,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.expanded = false;
        for spring in &mut self.expand {
            spring.snap(0.0);
        }
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.detail_age += dt;
        if input.is_pressed(Action::West) {
            self.live = !self.live;
            feedback.play(Cue::Toggle, if self.live { 1.06 } else { 0.94 }, 0.5, 1.0);
        }
        if self.expanded {
            self.update_detail(input, feedback);
        } else {
            self.update_grid(input, feedback);
        }
        self.ingest();
        // ---- animation state ----
        let reduced = self.calm();
        for i in 0..TILE_COUNT {
            self.lift[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
            self.lift[i as usize].update(dt, 16.0);
            self.expand[i as usize].target = if self.expanded && i == self.detail {
                1.0
            } else {
                0.0
            };
            self.expand[i as usize].update(dt, if reduced { 40.0 } else { 11.0 });
        }
        self.ring.target(self.ring_rect());
        self.ring.update(dt, 20.0);
        self.ring_colour.target(accent_of(self.focus));
        self.ring_colour.update(dt, 12.0);
        self.refusal.update(dt, 9.0);
        self.live_blend.target = if self.live { 1.0 } else { 0.0 };
        self.live_blend.update(dt, 14.0);
        if detail_count(self.detail) > 0 {
            self.cursor_ring.target(detail_item_rect(
                self.detail,
                self.cursor[self.detail as usize],
            ));
        }
        self.cursor_ring.update(dt, 20.0);
        self.leader_y.target = self.leader_target();
        self.leader_y.update(dt, 16.0);
        self.inner_ring.target = self
            .item(self.ranked[self.cursor[COMPLETION as usize] as usize])
            .progress;
        self.inner_ring.update(dt, 9.0);
        self.swap.update(dt);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Dots;
        frame.backdrop.colors[0] = Color::rgb(0x05070f, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0b1122, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x2b3d66, 1.0);
        frame.backdrop.time = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            self.clock
        };
        let reduced = self.calm();
        let mut open: f32 = 0.0; // how far the most expanded tile is
        for &spring in &self.expand {
            open = open.max(spring.value);
        }
        // The grid falls back and fades while a tile is expanded. A tile in
        // flight is not drawn here: it lives in the overlay until it lands.
        let scene = &frame.scene;
        scene.push_transform(
            if reduced { 1.0 } else { 1.0 - 0.05 * open },
            960.0,
            564.0,
            0.0,
            0.0,
        );
        scene.push_opacity(1.0 - 0.7 * open);
        for i in 0..TILE_COUNT {
            if i != self.focus && (reduced || self.expand[i as usize].value <= FLIGHT) {
                self.draw_resting(scene, i);
            }
        }
        if reduced || self.expand[self.focus as usize].value <= FLIGHT {
            self.draw_resting(scene, self.focus);
        } // last: its glow and shadow sit on its neighbours
        self.draw_ring(scene, open);
        scene.pop_opacity();
        scene.pop_transform();
        if open > FLIGHT {
            scene.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x04060c, 0.5 * open),
            );
        }
        self.draw_header(scene);
        if open > FLIGHT {
            frame.glass = true;
            // Tiles still collapsing first, the one that is opening on top.
            for i in 0..TILE_COUNT {
                if i != self.detail && self.expand[i as usize].value > FLIGHT {
                    self.draw_flight(&frame.overlay, frame.glass_texture, i);
                }
            }
            if self.expand[self.detail as usize].value > FLIGHT {
                self.draw_flight(&frame.overlay, frame.glass_texture, self.detail);
            }
        }
        self.draw_hints(frame, open);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_dashboard(context: &Context) -> Box<dyn Concept> {
    Box::new(Dashboard::new(context))
}
