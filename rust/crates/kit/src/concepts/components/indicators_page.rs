// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the indicators, alive on one dashboard.
//!
//! Indicators show state, so the page gives them state to show: a pretend
//! download that runs, stalls now and then, finishes and starts over; a signal
//! that swings and spikes; a score and a clock that tick. Seven captioned
//! groups hold every component of the group. Four things take input (the
//! rating and one button under each of the lower groups); one focus ring
//! glides between them. Square restyles everything at once: spinner kind, bar
//! and ring geometry, counter style, rating glyph, badge fill.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::Page;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{clamp01, cubic_out, stagger};
use crate::demo::catalog::Item;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::badge::{
    Avatar, AvatarPerson, AvatarShape, AvatarStack, Badge, BadgeFill, Chip, Presence,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Highlight, HighlightKind, HighlightStyle, default_theme, fit_body,
    fit_label, play_cue, refuse,
};
use crate::ui::components::counter::{Counter, CounterFace, CounterFormat};
use crate::ui::components::progress::{
    LabelPlacement, Meter, MeterShape, ProgressBar, ProgressMode, ProgressRing, RadiusSource,
    RingCaps, Spinner, SpinnerKind, Status, TrackStyle, status_color,
};
use crate::ui::components::rating::{Rating, RatingGlyph};
use crate::ui::components::skeleton::{Skeleton, SkeletonKind};
use crate::ui::components::stat::{EmptyState, StatTile};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::Pulse;
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::f32::consts::TAU;

/// caption baselines
const CAPTION1: f32 = 268.0;
const CAPTION2: f32 = 610.0;
const ROW1: f32 = 284.0;
const ROW1_HEIGHT: f32 = 288.0;
const ROW2: f32 = 626.0;
const ROW2_HEIGHT: f32 = 236.0;
const BUTTON_Y: f32 = 884.0;
const BUTTON_WIDTH: f32 = 220.0;
const BUTTON_HEIGHT: f32 = 56.0;
const PAD: f32 = 22.0;
/// four columns in the first row
const NARROW: f32 = 414.0;
/// three in the second
const WIDE: f32 = 560.0;
/// two tiles share a wide column
const TILE: f32 = 268.0;
static COLUMNS4: [f32; 4] = [96.0, 534.0, 972.0, 1410.0];
static COLUMNS3: [f32; 3] = [96.0, 680.0, 1264.0];
const INNER: f32 = NARROW - 2.0 * PAD;
static CAPTIONS: [&str; 7] = [
    "Progress bars",
    "Rings and spinners",
    "Meters",
    "Rating and counters",
    "Badges, chips, avatars",
    "Stat tiles",
    "Skeleton and empty state",
];
const ADD: i32 = 0;
const RANDOMISE: i32 = 1;
const LOAD: i32 = 2;
const RATING: i32 = 3;
const BUTTONS: i32 = 3;
static BUTTON_NOTES: [&str; 3] = [
    "Pops when it changes",
    "New values and series",
    "Cross-fades to content",
];
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    spinner: SpinnerKind,
    bar_height: f32,
    radius: RadiusSource,
    track: TrackStyle,
    sheen: bool,
    ring_thickness: f32,
    ring_ticks: i32,
    caps: RingCaps,
    rolling: bool,
    face: CounterFace,
    glyph: RatingGlyph,
    rating_step: f32,
    badge_fill: BadgeFill,
    /// bars, rings and badges take the status colours
    statuses: bool,
    skeleton: SkeletonKind,
    avatar: AvatarShape,
}

static VARIANTS: [Variant; 4] = [
    Variant {
        name: "Standard",
        spinner: SpinnerKind::Arc,
        bar_height: 14.0,
        radius: RadiusSource::Theme,
        track: TrackStyle::Well,
        sheen: true,
        ring_thickness: 12.0,
        ring_ticks: 0,
        caps: RingCaps::Theme,
        rolling: false,
        face: CounterFace::Heading,
        glyph: RatingGlyph::Star,
        rating_step: 1.0,
        badge_fill: BadgeFill::Solid,
        statuses: false,
        skeleton: SkeletonKind::ListRow,
        avatar: AvatarShape::Circle,
    },
    Variant {
        name: "Slim, hearts, rolling digits",
        spinner: SpinnerKind::Dots,
        bar_height: 8.0,
        radius: RadiusSource::Pill,
        track: TrackStyle::Flat,
        sheen: false,
        ring_thickness: 7.0,
        ring_ticks: 12,
        caps: RingCaps::Round,
        rolling: true,
        face: CounterFace::Heading,
        glyph: RatingGlyph::Heart,
        rating_step: 1.0,
        badge_fill: BadgeFill::Tinted,
        statuses: false,
        skeleton: SkeletonKind::Card,
        avatar: AvatarShape::Circle,
    },
    Variant {
        name: "Chunky, dots, outlined badges",
        spinner: SpinnerKind::Bars,
        bar_height: 22.0,
        radius: RadiusSource::Square,
        track: TrackStyle::Well,
        sheen: false,
        ring_thickness: 20.0,
        ring_ticks: 0,
        caps: RingCaps::Flat,
        rolling: false,
        face: CounterFace::Label,
        glyph: RatingGlyph::Dot,
        rating_step: 1.0,
        badge_fill: BadgeFill::Outline,
        statuses: false,
        skeleton: SkeletonKind::ListRow,
        avatar: AvatarShape::Rounded,
    },
    Variant {
        name: "Status colours, half stars",
        spinner: SpinnerKind::Orbit,
        bar_height: 14.0,
        radius: RadiusSource::Theme,
        track: TrackStyle::None,
        sheen: true,
        ring_thickness: 12.0,
        ring_ticks: 8,
        caps: RingCaps::Theme,
        rolling: true,
        face: CounterFace::Label,
        glyph: RatingGlyph::Star,
        rating_step: 0.5,
        badge_fill: BadgeFill::Solid,
        statuses: true,
        skeleton: SkeletonKind::Card,
        avatar: AvatarShape::Rounded,
    },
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
        label: "Press",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const SQUARE: u32 = action_bit(Action::West);
static TOUR: [TourStep; 20] = [
    TourStep {
        wait: 1.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Down,
        capture: "indicators",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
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
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: SQUARE,
        nav: Direction::None,
        capture: "indicators-loaded",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: SQUARE,
        nav: Direction::None,
        capture: "indicators-slim",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: SQUARE,
        nav: Direction::None,
        capture: "indicators-chunky",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: SQUARE,
        nav: Direction::None,
        capture: "indicators-status",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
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
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
];
static PEOPLE: [&str; 7] = [
    "Mara Voss",
    "Tobi Okafor",
    "Lin Chen",
    "Ada Brandt",
    "Rui Sato",
    "Noor Haddad",
    "Eli Marsh",
];
struct IndicatorsPage {
    context: Context,
    theme: Theme,
    /// the page's own cues and its focus ring
    own_base: ComponentStyle,
    variant: i32,
    focus: i32,
    last_button: i32,
    clock: f32,
    age: f32,
    highlight: Highlight,
    pressed: [Pulse; BUTTONS as usize],
    /// for measuring only
    scratch: DrawList,
    bars: [ProgressBar; 5],
    rings: [ProgressRing; 3],
    spinners: [Spinner; 4],
    featured: Spinner,
    meters: [Meter; 4],
    rating: Rating,
    review: Rating,
    counters: [Counter; 3],
    inbox: Badge,
    badges: [Badge; 7],
    chips: [Chip; 4],
    chips_shown: i32,
    avatars: [Avatar; 3],
    stack: AvatarStack,
    tiles: [StatTile; 2],
    skeleton: Skeleton,
    empty: EmptyState,
    /// The pretend world's state.
    rng: u32,
    run: i32,
    download: f32,
    rate: f32,
    stall_at: f32,
    stall: f32,
    hold: f32,
    spike: f32,
    spike_timer: f32,
    score_timer: f32,
}

impl IndicatorsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            own_base: ComponentStyle::default(),
            variant: 0,
            focus: RATING,
            last_button: LOAD,
            clock: 0.0,
            age: 0.0,
            highlight: Highlight::default(),
            pressed: [Pulse::DEFAULT; BUTTONS as usize],
            scratch: DrawList::default(),
            bars: Default::default(),
            rings: Default::default(),
            spinners: Default::default(),
            featured: Spinner::default(),
            meters: Default::default(),
            rating: Rating::default(),
            review: Rating::default(),
            counters: Default::default(),
            inbox: Badge::default(),
            badges: Default::default(),
            chips: Default::default(),
            chips_shown: 0,
            avatars: Default::default(),
            stack: AvatarStack::default(),
            tiles: Default::default(),
            skeleton: Skeleton::default(),
            empty: EmptyState::default(),
            rng: 0x2f6e2b1,
            run: -1,
            download: 0.0,
            rate: 0.12,
            stall_at: 2.0,
            stall: 0.0,
            hold: 0.0,
            spike: 0.0,
            spike_timer: 1.5,
            score_timer: 1.0,
        };
        this.layout();
        this.fill();
        this.restyle(default_theme(), false);
        this.highlight.snap(this.item_rect(this.focus));
        this
    }

    fn layout(&mut self) {
        let x1 = COLUMNS4[0] + PAD;
        self.bars[0].set_bounds(Rect::new(x1, 306.0, INNER, 44.0));
        self.bars[1].set_bounds(Rect::new(x1, 360.0, INNER, 24.0));
        self.bars[2].set_bounds(Rect::new(x1, 400.0, INNER, 44.0));
        self.bars[3].set_bounds(Rect::new(x1, 458.0, INNER, 30.0));
        self.bars[4].set_bounds(Rect::new(x1, 504.0, INNER, 44.0));
        self.featured
            .set_bounds(Rect::new(x1 + INNER - 24.0, 496.0, 24.0, 24.0));
        let x2 = COLUMNS4[1] + PAD;
        for i in 0_i32..3 {
            self.rings[i as usize].set_bounds(Rect::new(
                x2 + i as f32 * 133.0,
                304.0,
                104.0,
                104.0,
            ));
        }
        for i in 0_i32..4 {
            self.spinners[i as usize].set_bounds(Rect::new(
                x2 + INNER * (i as f32 + 0.5) / 4.0 - 22.0,
                464.0,
                44.0,
                44.0,
            ));
        }
        let x3 = COLUMNS4[2] + PAD;
        self.meters[0].set_bounds(Rect::new(x3, 304.0, 156.0, 156.0));
        self.meters[1].set_bounds(Rect::new(x3 + 182.0, 310.0, INNER - 182.0, 54.0));
        self.meters[2].set_bounds(Rect::new(x3 + 182.0, 392.0, INNER - 182.0, 54.0));
        self.meters[3].set_bounds(Rect::new(x3, 492.0, INNER, 56.0));
        let x4 = COLUMNS4[3] + PAD;
        self.rating
            .set_bounds(Rect::new(x4 + 12.0, 312.0, 250.0, 44.0));
        self.review.set_bounds(Rect::new(x4, 376.0, 150.0, 28.0));
        self.counters[0].set_bounds(Rect::new(x4, 440.0, INNER, 52.0));
        self.counters[1].set_bounds(Rect::new(x4, 518.0, 170.0, 34.0));
        self.counters[2].set_bounds(Rect::new(x4 + 190.0, 518.0, INNER - 190.0, 34.0));
        for i in 0_i32..2 {
            self.tiles[i as usize].set_bounds(Rect::new(
                COLUMNS3[1] + i as f32 * (TILE + 24.0),
                ROW2,
                TILE,
                ROW2_HEIGHT,
            ));
        }
        self.skeleton
            .set_bounds(Rect::new(COLUMNS3[2], ROW2, TILE, ROW2_HEIGHT));
        self.empty.set_bounds(Rect::new(
            COLUMNS3[2] + TILE + 24.0,
            ROW2,
            TILE,
            ROW2_HEIGHT,
        ));
    }

    fn fill(&mut self) {
        self.bars[1].label = "Stream".to_string();
        self.bars[3].label = "Level 7".to_string();
        self.bars[4].label = "Waiting for players".to_string();
        self.rings[1].label = "".to_string();

        self.rings[2].label = "Heat".to_string();
        self.meters[0].label = "Load".to_string();
        self.meters[1].label = "Signal".to_string();
        self.meters[2].label = "Level".to_string();
        self.meters[3].label = "Engine".to_string();
        for meter in &mut self.meters {
            meter.set_value(0.4, true);
        }
        self.rating.set_value(4.0, true);
        self.review
            .set_value(self.context.catalog.at(0).rating, true);
        self.counters[0].set_value(12480.0, true);
        self.counters[1].set_value(0.0, true);
        self.counters[2].set_value(0.0, true);
        self.inbox.set_count(3);
        self.badges[0].set_text("NEW");
        self.badges[1].set_count(3);
        self.badges[2].set_text("LIVE");
        self.badges[3].set_text("v1.4");
        self.badges[4].set_count(12);
        self.chips[0].label = "Online".to_string();
        self.chips[1].label = "Co-op".to_string();
        self.chips[2].label = "Racing".to_string();
        self.chips[3].label = "4 players".to_string();
        self.chips[1].set_selected(true, true);
        self.avatars[0].set_name(PEOPLE[0]);
        self.avatars[0].set_presence(Presence::Online);
        self.avatars[1].set_name(PEOPLE[1]);
        self.avatars[1].set_presence(Presence::Busy);
        self.avatars[2].set_name(self.context.catalog.at(1).studio);
        self.avatars[2].set_image(self.context.catalog.at(1).cover, CANVAS_UV);
        self.avatars[2].set_presence(Presence::Away);
        let mut people: Vec<AvatarPerson> = Vec::new();
        for &name in &PEOPLE {
            people.push(AvatarPerson {
                name: name.to_string(),
                ..AvatarPerson::default()
            });
        }
        self.stack.set_people(people);
        self.tiles[0].label = "Players online".to_string();
        self.tiles[1].label = "Frame time".to_string();
        self.randomise(true);

        self.empty.title = "No saves yet".to_string();
        self.empty.body = "Finish a chapter to see it here.".to_string();
        self.empty.action = "New game".to_string();
        self.restart_download();
    }

    /// Badges and chips are as wide as their text, and that depends on the
    /// theme's face: their rows are laid out again whenever a width may have
    /// changed. Measuring needs a painter, and a painter needs a list to draw
    /// into; nothing is drawn into this one.
    fn place_small(&mut self) {
        let paint = Painter::new(&self.scratch, &self.context.fonts, &self.theme, 0);
        let left = COLUMNS3[0] + PAD;
        let mut x = left;
        for badge in &mut self.badges {
            let width = badge.width(&paint);
            badge.set_bounds(Rect::new(x, 652.0, width, 30.0));
            x += width + (if badge.style.dot { 18.0 } else { 12.0 });
        }
        x = left;
        self.chips_shown = 0;
        for chip in &mut self.chips {
            // A wide face may not fit them all: the row ends with the panel.
            let width = chip.width(&paint);
            if x + width > COLUMNS3[0] + WIDE - PAD {
                break;
            }
            chip.set_bounds(Rect::new(x, 704.0, width, 40.0));
            x += width + 12.0;
            self.chips_shown += 1;
        }
        x = left;
        for avatar in &mut self.avatars {
            avatar.set_bounds(Rect::new(x, 772.0, 64.0, 64.0));
            x += 64.0 + 18.0;
        }
        self.stack
            .set_bounds(Rect::new(x + 24.0, 778.0, 260.0, 52.0));
        let add = Self::button_rect(ADD);
        self.inbox
            .set_bounds(Rect::new(add.x + add.w - 26.0, add.y - 14.0, 40.0, 30.0));
    }

    /// The same components, another set of knobs.
    fn apply_variant(&mut self) {
        let v = &VARIANTS[self.variant as usize];

        for bar in &mut self.bars {
            bar.style.height = v.bar_height;
            bar.style.radius_source = v.radius;
            bar.style.track = v.track;
            bar.style.sheen = false;
        }
        self.bars[0].style.sheen = v.sheen;
        self.bars[1].style.mode = ProgressMode::Buffered;
        self.bars[1].style.placement = LabelPlacement::Right;
        self.bars[1].style.status = if v.statuses {
            Status::Success
        } else {
            Status::Accent
        };
        self.bars[2].style.mode = ProgressMode::Segmented;
        self.bars[2].style.percent = false;
        self.bars[2].style.status = if v.statuses {
            Status::Warning
        } else {
            Status::Primary
        };
        self.bars[3].style.placement = LabelPlacement::Inside;
        self.bars[3].style.height = (v.bar_height + 8.0).max(26.0);
        self.bars[3].style.text_size = 18.0;
        // Text inside a bar needs a track to read on.
        self.bars[3].style.track = TrackStyle::Well;
        self.bars[3].style.status = if v.statuses {
            Status::Danger
        } else {
            Status::Accent
        };
        self.bars[4].style.mode = ProgressMode::Indeterminate;
        self.featured.style.kind = v.spinner;
        for ring in &mut self.rings {
            ring.style.thickness = v.ring_thickness;
            ring.style.caps = v.caps;
            ring.style.track = if v.track == TrackStyle::None {
                TrackStyle::Flat
            } else {
                v.track
            };
            ring.style.ticks = 0;
            ring.style.start_angle = 0.0;
            ring.style.sweep = TAU;
        }
        self.rings[0].style.mode = if self.variant == 2 {
            ProgressMode::Segmented
        } else {
            ProgressMode::Determinate
        };
        self.rings[0].style.status = if v.statuses {
            Status::Success
        } else {
            Status::Accent
        };
        self.rings[1].style.mode = ProgressMode::Buffered;
        self.rings[1].style.status = if v.statuses {
            Status::Warning
        } else {
            Status::Accent
        };
        self.rings[2].style.two_tone = true;
        self.rings[2].style.ticks = v.ring_ticks;
        self.rings[2].style.status = if v.statuses {
            Status::Danger
        } else {
            Status::Accent
        };
        // The tip fades toward the text colour: a gradient in any palette.
        self.rings[2].style.color_to = mix(
            status_color(&self.theme, self.rings[2].style.status),
            self.theme.text,
            0.55,
        );
        if self.variant == 3 {
            // A ring that is not a whole turn is a gauge.
            self.rings[2].style.start_angle = -2.3561945;
            self.rings[2].style.sweep = 4.712389;
        }
        const KINDS: [SpinnerKind; 4] = [
            SpinnerKind::Arc,
            SpinnerKind::Dots,
            SpinnerKind::Bars,
            SpinnerKind::Orbit,
        ];
        const TONES: [Status; 4] = [
            Status::Success,
            Status::Warning,
            Status::Danger,
            Status::Accent,
        ];
        for i in 0_usize..4 {
            self.spinners[i].style.kind = KINDS[i];
            self.spinners[i].style.status = if v.statuses { TONES[i] } else { Status::Accent };
            self.spinners[i].style.speed = if self.variant == 1 { 0.7 } else { 1.0 };
            self.spinners[i].style.size = if self.variant == 2 { 44.0 } else { 38.0 };
        }
        self.meters[0].style.shape = MeterShape::Radial;
        self.meters[0].style.thickness = v.ring_thickness + 2.0;
        self.meters[0].style.text_size = 18.0;
        self.meters[1].style.height = v.bar_height;
        self.meters[1].style.radius_source = v.radius;
        self.meters[2].style.segments = if self.variant == 2 { 8 } else { 12 };
        self.meters[2].style.height = v.bar_height.max(14.0);
        self.meters[2].style.zone_strip = false;
        self.meters[3].style.height = v.bar_height;
        self.meters[3].style.radius_source = v.radius;
        self.meters[3].style.value_scale = 9000.0;
        self.meters[3].style.unit = " rpm".to_string();
        self.meters[3].style.zone_strip = self.variant != 1;
        self.rating.style.glyph = v.glyph;
        self.rating.style.step = v.rating_step;
        self.rating.style.size = 40.0;
        self.rating.style.gap = 10.0;
        self.rating.style.show_value = true;
        self.rating.style.value_size = 26.0;
        self.rating.style.value_gap = 32.0; // clear of the page's focus ring
        self.rating.style.value_decimals = if v.rating_step < 1.0 { 1 } else { 0 };
        self.rating.style.status = if v.glyph == RatingGlyph::Heart {
            Status::Danger
        } else if v.glyph == RatingGlyph::Dot {
            Status::Accent
        } else {
            Status::Warning
        };
        self.review.style = self.rating.style;
        self.review.style.interactive = false;
        self.review.style.size = 24.0;
        self.review.style.gap = 5.0;
        self.review.style.value_size = 21.0;
        self.review.style.value_decimals = 1;
        for counter in &mut self.counters {
            counter.style.rolling = v.rolling;
            counter.style.face = v.face;
        }
        self.counters[0].style.size = 44.0;
        self.counters[0].style.suffix = "pts".to_string();
        self.counters[0].style.rate = 0.7;
        self.counters[1].style.format = CounterFormat::Time;
        self.counters[1].style.size = 28.0;
        self.counters[1].style.rate = 1.0; // a clock's second must land within its second
        self.counters[2].style.format = CounterFormat::Percent;
        self.counters[2].style.size = 28.0;
        self.counters[2].style.decimals = 0;
        self.counters[2].style.rate = 1.0;
        self.inbox.style.kind = Status::Danger;
        self.inbox.style.cutout = 3.0;
        self.inbox.style.backing =
            Color::new(self.theme.page.r, self.theme.page.g, self.theme.page.b, 1.0);
        const KINDS_A: [Status; 5] = [
            Status::Primary,
            Status::Success,
            Status::Danger,
            Status::Neutral,
            Status::Warning,
        ];
        const KINDS_B: [Status; 5] = [
            Status::Danger,
            Status::Warning,
            Status::Success,
            Status::Primary,
            Status::Neutral,
        ];
        {
            let mut i: usize = 0;
            while i < self.badges.len() {
                // Five pills, then two dots.
                if i < 5 {
                    self.badges[i].style.kind = if v.statuses { KINDS_B[i] } else { KINDS_A[i] };
                }
                self.badges[i].style.fill = v.badge_fill;
                self.badges[i].style.align = Align::Left;
                i += 1;
            }
        }
        self.badges[5].style.dot = true;
        self.badges[5].style.kind = Status::Success;
        self.badges[6].style.dot = true;
        self.badges[6].style.pulse = true;
        self.badges[6].style.kind = Status::Danger;
        self.chips[0].style.leading_dot = true;
        self.chips[2].style.removable = true;
        self.chips[3].style.leading_dot = v.statuses;
        self.chips[3].style.dot = Status::Warning;
        for avatar in &mut self.avatars {
            avatar.style.shape = v.avatar;
        }
        self.stack.style.base.shape = v.avatar;
        self.tiles[0].style.rolling = v.rolling;
        self.tiles[0].style.delta_note = "this week".to_string();
        self.tiles[1].style.rolling = v.rolling;
        self.tiles[1].style.format = CounterFormat::Decimal;
        self.tiles[1].style.suffix = "ms".to_string();
        self.tiles[1].style.up_is_good = false;
        self.tiles[1].style.spark_status = if v.statuses {
            Status::Warning
        } else {
            Status::Primary
        };
        self.tiles[1].style.spark_dot = self.variant != 2;
        self.skeleton.style.kind = v.skeleton;
        self.skeleton.style.panel = true;
        self.skeleton.style.padding = 20.0;
        self.skeleton.style.rows = 3;
        self.skeleton.style.row_height = 52.0;
        self.skeleton.style.row_gap = 20.0;
        self.skeleton.style.lines = 2;
        self.skeleton.style.picture = 0.46;
        self.empty.style.panel = true;
        self.empty.style.padding = 16.0;
        self.empty.style.icon_size = 58.0;
        self.empty.style.title_size = 24.0;
        self.empty.style.body_size = 20.0;
        self.empty.style.hint_size = 20.0;
        self.empty.style.gap = 10.0;
        self.empty.style.max_lines = 2;
        self.place_small();
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng >> 8) as f32 / 16777216.0
    }

    fn restart_download(&mut self) {
        self.download = 0.0;
        self.hold = 0.0;
        self.stall = 0.0;
        self.run += 1;
        // Every second run stalls once, somewhere in the middle.
        self.stall_at = if self.run % 2 == 0 {
            0.35 + 0.4 * self.random()
        } else {
            2.0
        };
        self.rate = 0.1 + 0.06 * self.random();
        let item = self.context.catalog.at(self.run as usize);
        self.review.set_value(item.rating, false);
    }

    fn randomise(&mut self, snap: bool) {
        let mut series = [0.0; 16];
        let mut level: f32 = 0.5;
        for value in &mut series {
            level = (level + (self.random() - 0.45) * 0.3).clamp(0.05, 1.0);
            *value = level;
        }
        let players = (8000.0 + 16000.0 * self.random()).floor() as f64;
        self.tiles[0].set_value(players, snap);
        let change = ((self.random() * 21.0 - 9.0) * 10.0).round() / 10.0;
        self.tiles[0].set_delta(change);
        self.tiles[0].set_series(&series);
        for value in &mut series {
            level = (level + (self.random() - 0.5) * 0.4).clamp(0.05, 1.0);
            *value = level;
        }
        let time = 14.0 + (self.random() * 59.0).round() as f64 / 10.0;
        self.tiles[1].set_value(time, snap);
        let change = ((self.random() * 14.0 - 7.0) * 10.0).round() / 10.0;
        self.tiles[1].set_delta(change);
        self.tiles[1].set_series(&series);
    }

    fn advance(&mut self, dt: f32) {
        // The download: runs, stalls once on some runs, rests when done.
        let mut stalled = false;
        if self.hold > 0.0 {
            self.hold -= dt;
            if self.hold <= 0.0 {
                self.restart_download();
            }
        } else if self.stall > 0.0 {
            self.stall -= dt;
            stalled = true;
        } else {
            self.download += self.rate * dt;
            if self.download >= self.stall_at {
                self.stall_at = 2.0;
                self.stall = 2.4;
            }
            if self.download >= 1.0 {
                self.download = 1.0;
                self.hold = 2.2;
            }
        }
        let done = self.download >= 1.0;
        let item = self.context.catalog.at(self.run as usize);
        self.bars[0].label = if done {
            format!("{}{}", "Installed ", item.title)
        } else if stalled {
            "Stalled, retrying".to_string()
        } else {
            format!("{}{}", "Downloading ", item.title)
        };
        self.bars[0].style.status = if done {
            Status::Success
        } else if stalled {
            Status::Warning
        } else {
            Status::Accent
        };
        self.bars[0].set_value(self.download, false);
        self.rings[0].set_value(self.download, false);
        let step = (self.download * 5.0 + 0.001).floor();
        let text = format!("Step {} of 5", (step as i32 + 1).min(5));
        self.bars[2].label = text.clone();
        self.bars[2].set_value(if done { 1.0 } else { (step + 0.5) / 5.0 }, false);
        // A stream: the played part and, ahead of it, the loaded part.
        let played = self.clock / 16.0 % 1.0;
        self.bars[1].set_value(played, false);
        self.bars[1].set_buffer(played + 0.22 + 0.08 * (self.clock * 0.9).sin(), false);
        self.rings[1].set_value(played, false);
        self.rings[1].set_buffer(played + 0.22 + 0.08 * (self.clock * 0.9).sin(), false);
        self.bars[3].set_value((0.32 + self.clock * 0.045) % 1.0, false);
        self.rings[2].set_value(self.clock / 7.0 % 1.0, false);
        // A signal: a slow swing, a faster ripple, and a spike now and then.
        self.spike *= (-2.6 * dt).exp();
        self.spike_timer -= dt;
        if self.spike_timer <= 0.0 {
            self.spike = 0.45;
            self.spike_timer = 2.6 + 2.0 * self.random();
        }
        let signal = |phase: f32| -> f32 {
            clamp01(
                0.42 + 0.26 * (self.clock * 1.1 + phase).sin()
                    + 0.08 * (self.clock * 3.1 + phase * 2.0).sin()
                    + self.spike,
            )
        };
        self.meters[0].set_value(signal(0.0), false);
        self.meters[1].set_value(signal(1.4), false);
        self.meters[2].set_value(signal(2.6), false);
        self.meters[3].set_value(signal(4.1), false);
        // Figures that tick.
        self.score_timer -= dt;
        if self.score_timer <= 0.0 {
            self.score_timer = 1.1;
            let score = self.counters[0].value() + (40.0 + 900.0 * self.random()).floor() as f64;
            self.counters[0].set_value(score, false);
            if self.random() > 0.6 {
                let count = self.badges[4].count() % 40 + 1;
                self.badges[4].set_count(count);
            }
        }
        self.counters[1].set_value(self.clock.floor() as f64, false);
        self.counters[2].set_value((self.download * 100.0).floor() as f64, false);
        // One person comes and goes.
        const CYCLE: [Presence; 4] = [
            Presence::Online,
            Presence::Away,
            Presence::Busy,
            Presence::Offline,
        ];
        self.avatars[0].set_presence(CYCLE[((self.clock / 3.0) as i32 % 4) as usize]);
    }

    fn button_rect(index: i32) -> Rect {
        Rect::new(
            COLUMNS3[index as usize],
            BUTTON_Y,
            BUTTON_WIDTH,
            BUTTON_HEIGHT,
        )
    }

    fn item_rect(&self, item: i32) -> Rect {
        if item != RATING {
            return Self::button_rect(item);
        }
        let r = self.rating.bounds();
        Rect::new(r.x - 12.0, r.cy() - 29.0, self.rating.width() + 24.0, 58.0)
    }

    fn move_(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let mut next: i32 = -1;
        if self.focus == RATING {
            next = if input.nav == Direction::Down {
                self.last_button
            } else {
                -1
            };
        } else if input.nav == Direction::Up {
            next = RATING;
        } else if input.nav == Direction::Left && self.focus > 0 {
            next = self.focus - 1;
        } else if input.nav == Direction::Right && self.focus < BUTTONS - 1 {
            next = self.focus + 1;
        }
        let x = self.item_rect(self.focus).cx();
        if next < 0 {
            refuse(feedback, &self.own_base, input, self.highlight.refusal(), x);
            return;
        }
        self.focus = next;
        if self.focus != RATING {
            self.last_button = self.focus;
        }
        play_cue(
            feedback,
            &self.own_base,
            self.own_base.sounds.move_,
            self.item_rect(self.focus).cx(),
            if self.focus == RATING { 1.05 } else { 0.97 },
            1.0,
        );
    }

    fn press(&mut self, feedback: &mut Feedback) {
        if self.focus == RATING {
            return;
        }
        let x = Self::button_rect(self.focus).cx();
        self.pressed[self.focus as usize].trigger(1.0);
        if self.focus == ADD {
            self.inbox.set_count(if self.inbox.count() >= 104 {
                1
            } else {
                self.inbox.count() + 1
            });
            // The cue climbs with the count, like a streak.
            play_cue(
                feedback,
                &self.own_base,
                self.own_base.sounds.step,
                x,
                0.9 + 0.03 * (self.inbox.count() % 12) as f32,
                1.0,
            );
        } else if self.focus == RANDOMISE {
            self.randomise(false);
            play_cue(
                feedback,
                &self.own_base,
                self.own_base.sounds.activate,
                x,
                1.0,
                1.0,
            );
        } else {
            self.skeleton.set_loaded(!self.skeleton.loaded(), false);
            play_cue(
                feedback,
                &self.own_base,
                self.own_base.sounds.change,
                x,
                if self.skeleton.loaded() { 1.06 } else { 0.94 },
                1.0,
            );
        }
    }

    /// Groups arrive one after the other when the page opens.
    fn entrance(&self, group: i32) -> f32 {
        if self.own_base.reduced_motion {
            return cubic_out(self.age / 0.2);
        }
        stagger(self.age, group, 0.05, 0.36)
    }

    fn begin(&self, canvas: &Canvas<'_>, group: i32) {
        let shown = self.entrance(group);
        canvas.list.push_opacity(shown);
        canvas.list.push_transform(
            1.0,
            0.0,
            0.0,
            0.0,
            if self.own_base.reduced_motion {
                0.0
            } else {
                16.0 * (1.0 - shown)
            },
        );
    }

    fn end(canvas: &Canvas<'_>) {
        canvas.list.pop_transform();
        canvas.list.pop_opacity();
    }

    fn draw_bars(&self, canvas: &Canvas<'_>) {
        self.begin(canvas, 0);
        for bar in &self.bars {
            bar.draw(canvas);
        }
        self.featured.draw(canvas);
        Self::end(canvas);
    }

    fn draw_rings(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        self.begin(canvas, 1);
        const RINGS: [&str; 3] = ["Value", "Buffered", "Two-tone"];
        const SPINNERS: [&str; 4] = ["Arc", "Dots", "Bars", "Orbit"];
        for i in 0..self.rings.len() {
            self.rings[i].draw(canvas);
            paint.label(
                RINGS[i],
                self.rings[i].bounds().cx(),
                438.0,
                17.0,
                self.theme.text_muted,
                Align::Center,
            );
        }
        for i in 0..self.spinners.len() {
            self.spinners[i].draw(canvas);
            paint.label(
                SPINNERS[i],
                self.spinners[i].bounds().cx(),
                540.0,
                17.0,
                self.theme.text_muted,
                Align::Center,
            );
        }
        Self::end(canvas);
    }

    fn draw_meters(&self, canvas: &Canvas<'_>) {
        self.begin(canvas, 2);
        for meter in &self.meters {
            meter.draw(canvas);
        }
        Self::end(canvas);
    }

    fn draw_numbers(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        self.begin(canvas, 3);
        let x = COLUMNS4[3] + PAD;
        self.rating.draw(canvas);
        self.review.draw(canvas);
        let item = self.context.catalog.at(self.run as usize);
        let room = INNER - 222.0;
        paint.body(
            &fit_body(paint, item.title, 20.0, room),
            x + INNER,
            397.0,
            20.0,
            self.theme.text_muted,
            Align::Right,
        );
        paint.label("Score", x, 434.0, 17.0, self.theme.text_muted, Align::Left);
        paint.label(
            "Session",
            x,
            512.0,
            17.0,
            self.theme.text_muted,
            Align::Left,
        );
        paint.label(
            "Download",
            x + 190.0,
            512.0,
            17.0,
            self.theme.text_muted,
            Align::Left,
        );
        for counter in &self.counters {
            counter.draw(canvas);
        }
        Self::end(canvas);
    }

    fn draw_small(&self, canvas: &Canvas<'_>) {
        self.begin(canvas, 4);
        for badge in &self.badges {
            badge.draw(canvas);
        }
        for i in 0..self.chips_shown {
            self.chips[i as usize].draw(canvas);
        }
        for avatar in &self.avatars {
            avatar.draw(canvas);
        }
        self.stack.draw(canvas);
        Self::end(canvas);
    }

    fn draw_stats(&self, canvas: &Canvas<'_>) {
        self.begin(canvas, 5);
        for tile in &self.tiles {
            tile.draw(canvas);
        }
        Self::end(canvas);
    }

    fn draw_loading(&self, canvas: &Canvas<'_>) {
        self.begin(canvas, 6);
        self.skeleton.draw_with(
            canvas,
            Some(&|canvas: &Canvas<'_>, area: Rect, _: f32| self.draw_content(canvas, area)),
        );
        self.empty.draw(canvas);
        Self::end(canvas);
    }

    /// What the skeleton turns into: the same shapes, now with content.
    fn draw_content(&self, canvas: &Canvas<'_>, area: Rect) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let cover = |item: &Item, r: Rect, uv: Rect, radius: f32| {
            if item.cover != 0 {
                canvas
                    .list
                    .image(item.cover, r, uv, Color::rgb(0xffffff, 1.0), radius);
            } else {
                canvas.list.gradient_rect(r, radius, item.mid, item.dark);
            }
        };
        let radius = self.theme.radius.min(10.0);
        if self.skeleton.style.kind == SkeletonKind::Card {
            let item = self.context.catalog.at(2);
            let picture = Rect::new(area.x, area.y, area.w, area.h * self.skeleton.style.picture);
            // The cover is square: show a centred band of it, undistorted.
            let band = picture.h / picture.w;
            cover(
                item,
                picture,
                Rect::new(0.0, 0.5 + band * 0.5, 1.0, -band),
                radius,
            );
            let mut y = picture.y + picture.h + 34.0;
            paint.label(
                &fit_label(&paint, item.title, 22.0, area.w),
                area.x,
                y,
                22.0,
                self.theme.text,
                Align::Left,
            );
            y += 28.0;
            paint.body(
                &fit_body(&paint, item.genre, 19.0, area.w),
                area.x,
                y,
                19.0,
                self.theme.text_muted,
                Align::Left,
            );
            y += 26.0;
            paint.body(
                &fit_body(&paint, item.studio, 19.0, area.w),
                area.x,
                y,
                19.0,
                self.theme.text_muted,
                Align::Left,
            );
            return;
        }
        let size = self.skeleton.style.row_height;
        for i in 0..self.skeleton.style.rows {
            let item = self.context.catalog.at((i + 2) as usize);
            let top = area.y + i as f32 * (size + self.skeleton.style.row_gap);
            cover(item, Rect::new(area.x, top, size, size), CANVAS_UV, radius);
            let x = area.x + size + 16.0;
            let room = area.w - size - 16.0;
            paint.label(
                &fit_label(&paint, item.title, 21.0, room),
                x,
                top + 22.0,
                21.0,
                self.theme.text,
                Align::Left,
            );
            paint.body(
                &fit_body(&paint, item.genre, 18.0, room),
                x,
                top + 46.0,
                18.0,
                self.theme.text_muted,
                Align::Left,
            );
        }
    }

    fn draw_buttons(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let shown = self.entrance(7);
        canvas.list.push_opacity(shown);
        let labels = [
            "Add one",
            "Randomise",
            if self.skeleton.loaded() {
                "Unload"
            } else {
                "Load"
            },
        ];
        for i in 0..BUTTONS {
            let r = Self::button_rect(i);
            let look = Look {
                press: self.pressed[i as usize].value,
                ..Look::default()
            };
            paint.button(r, labels[i as usize], ButtonKind::Secondary, look);
            let room = WIDE - BUTTON_WIDTH - 48.0;
            paint.body(
                &fit_body(paint, BUTTON_NOTES[i as usize], 20.0, room),
                r.x + r.w + 24.0,
                r.cy() + 7.0,
                20.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        // The count sits on the button's corner, parted from it by a rim in
        // the page's colour.
        self.inbox.draw(canvas);
        canvas.list.pop_opacity();
    }
}

impl Page for IndicatorsPage {
    fn title(&self) -> &'static str {
        "Indicators"
    }

    fn summary(&self) -> &'static str {
        "Progress, meters, badges, ratings, counters and placeholders, in motion"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        let ink = theme.text;
        self.rings[1].center = Some(Rc::new(move |canvas: &Canvas<'_>, inner: Rect, _: f32| {
            // A slot: the page draws a play mark where the number would be.
            let size = inner.w * 0.5;
            canvas.list.triangle(
                Rect::new(inner.cx() - size * 0.4, inner.cy() - size * 0.5, size, size),
                ink,
                0.0,
                core::f32::consts::FRAC_PI_2,
            );
        }));
        let base = |style: &mut ComponentStyle| {
            style.theme = *theme;
            style.reduced_motion = reduced_motion;
        };
        base(&mut self.own_base);
        for bar in &mut self.bars {
            base(&mut bar.style.base);
        }
        for ring in &mut self.rings {
            base(&mut ring.style.base);
        }
        for spinner in &mut self.spinners {
            base(&mut spinner.style.base);
        }
        base(&mut self.featured.style.base);
        for meter in &mut self.meters {
            base(&mut meter.style.base);
        }
        base(&mut self.rating.style.base);
        base(&mut self.review.style.base);
        for counter in &mut self.counters {
            base(&mut counter.style.base);
        }
        base(&mut self.inbox.style.base);
        for badge in &mut self.badges {
            base(&mut badge.style.base);
        }
        for chip in &mut self.chips {
            base(&mut chip.style.base);
        }
        for avatar in &mut self.avatars {
            base(&mut avatar.style.base);
        }
        base(&mut self.stack.style.base.base);
        for tile in &mut self.tiles {
            base(&mut tile.style.base);
        }
        base(&mut self.skeleton.style.base);
        base(&mut self.empty.style.base);
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.empty.enter();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.age += dt;
        let for_rating = self.focus == RATING
            && (input.nav == Direction::Left
                || input.nav == Direction::Right
                || input.is_pressed(Action::Confirm)
                || input.is_pressed(Action::Back));
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant();
            play_cue(
                feedback,
                &self.own_base,
                self.own_base.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else if for_rating {
            self.rating.handle(input, feedback);
        } else if input.nav != Direction::None {
            self.move_(input, feedback);
        } else if input.is_pressed(Action::Confirm) {
            self.press(feedback);
        }
        self.advance(dt);
        self.place_small(); // counts changed, so widths may have
        for bar in &mut self.bars {
            bar.update(dt);
        }
        for ring in &mut self.rings {
            ring.update(dt);
        }
        for spinner in &mut self.spinners {
            spinner.update(dt);
        }
        self.featured.update(dt);
        for meter in &mut self.meters {
            meter.update(dt);
        }
        self.rating.update(dt);
        self.review.update(dt);
        for counter in &mut self.counters {
            counter.update(dt);
        }
        self.inbox.update(dt);
        for badge in &mut self.badges {
            badge.update(dt);
        }
        for chip in &mut self.chips {
            chip.update(dt);
        }
        for avatar in &mut self.avatars {
            avatar.update(dt);
        }
        self.stack.update(dt);
        for tile in &mut self.tiles {
            tile.update(dt);
        }
        self.skeleton.update(dt);
        self.empty.update(dt);
        self.highlight.target(self.item_rect(self.focus));
        self.highlight.update(dt, &self.own_base);
        for pulse in &mut self.pressed {
            pulse.update(dt, 9.0);
        }
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        // Back to front: captions and panels, the focus ring, the content.
        // The ring goes under the content because some themes' rings light
        // the area inside them; a bevelled theme draws its ring inside the
        // control, so there it must come last.
        const PANELS: [bool; 7] = [true, true, true, true, true, false, false];
        for group in 0_i32..7 {
            let first_row = group < 4;
            let x = if first_row {
                COLUMNS4[group as usize]
            } else {
                COLUMNS3[(group - 4) as usize]
            };
            self.begin(canvas, group);
            paint.label(
                CAPTIONS[group as usize],
                x,
                if first_row { CAPTION1 } else { CAPTION2 },
                20.0,
                paint.page_text_muted(),
                Align::Left,
            );
            if PANELS[group as usize] {
                paint.panel(Rect::new(
                    x,
                    if first_row { ROW1 } else { ROW2 },
                    if first_row { NARROW } else { WIDE },
                    if first_row { ROW1_HEIGHT } else { ROW2_HEIGHT },
                ));
            }
            Self::end(canvas);
        }
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        let inside = self.theme.style == SurfaceStyle::Bevel;
        if !inside {
            self.highlight
                .draw(canvas, &self.own_base, ring, cubic_out(self.age / 0.4));
        }
        self.draw_bars(canvas);
        self.draw_rings(canvas, &paint);
        self.draw_meters(canvas);
        self.draw_numbers(canvas, &paint);
        self.draw_small(canvas);
        self.draw_stats(canvas);
        self.draw_loading(canvas);
        self.draw_buttons(canvas, &paint);
        if inside {
            self.highlight
                .draw(canvas, &self.own_base, ring, cubic_out(self.age / 0.4));
        }
    }

    fn hints(&self) -> &[Hint] {
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_indicators_page(context: &Context) -> Box<dyn Page> {
    Box::new(IndicatorsPage::new(context))
}
