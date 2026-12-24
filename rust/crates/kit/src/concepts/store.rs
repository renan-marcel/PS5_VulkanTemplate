// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Storefront": browse, inspect and buy titles.
//!
//! A digital shop window on deep charcoal: a featured banner, filter chips and
//! a grid of product cards, a full-screen product page, a cart drawer and a
//! checkout. Nothing is sold: the prices are invented "credits" derived from
//! each title's name. What makes it feel finished:
//!
//!   - commerce clarity: one function draws every price, so a discount (badge,
//!     old price struck through, new price in the accent), "Free" and "Owned"
//!     look the same on a card, in the banner, on the page and in the cart;
//!   - the banner cross-fades every six seconds over a wide crop of the cover
//!     that drifts slowly (its uv rectangle is animated, not its position), and
//!     waits while it is focused or while anything is open over it;
//!   - Cross opens the product page with a shared element: the card's cover
//!     grows into the page's preview, its crop opening up to the whole cover,
//!     while the rest of the page fades in around it (and back on Circle);
//!   - "Add to cart" throws a small copy of the cover along an arc into the
//!     cart counter, which bumps and rolls to its new number when it lands;
//!   - the cart is a frosted drawer: rows collapse with a spring when removed,
//!     the subtotal counts to its new value in the mono face, and the checkout
//!     asks first, with the focus on Cancel;
//!   - one focus highlight glides between banner, chips and cards, the grid
//!     scrolls as a page with the chips sticking under the top bar, and every
//!     edge answers with a soft refusal.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in, cubic_in_out, cubic_out, lerp, quint_out, smoothstep,
    stagger,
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
use crate::ui::motion::{Pulse, Scroller, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
/// warm white: all text
const INK: Color = Color::rgb(0xf4efe6, 1.0);
/// prices that changed, calls to action
const ACCENT: Color = Color::rgb(0xff9f43, 1.0);
/// text on the accent
const ON_ACCENT: Color = Color::rgb(0x201407, 1.0);
/// backdrop, top
const COAL: Color = Color::rgb(0x0e0f12, 1.0);
/// backdrop, bottom
const COAL_LOW: Color = Color::rgb(0x17181d, 1.0);
/// plates and panels
const PANEL: Color = Color::rgb(0x202228, 1.0);
/// "this is yours"
const OWNED: Color = Color::rgb(0x8fdab2, 1.0);
const STAR: Color = Color::rgb(0xffcf70, 1.0);
const WIDTH: f32 = VIRTUAL_WIDTH;
const HEIGHT: f32 = VIRTUAL_HEIGHT;
const MARGIN: f32 = 96.0;
const RIGHT: f32 = WIDTH - MARGIN;
/// The home page scrolls as one sheet under the top bar.
const PAGE_TOP: f32 = 104.0;
const BANNER_Y: f32 = 116.0;
const BANNER_H: f32 = 412.0;
/// the artwork fills the banner's right side
const BANNER_ART_W: f32 = 820.0;
const BANNER_RADIUS: f32 = 28.0;
const BANNER_SECONDS: f32 = 6.0;
const FEATURED: i32 = 5;
const CHIPS_Y: f32 = 552.0;
const CHIP_H: f32 = 48.0;
/// where the chips stop when the banner scrolls away
const STICK_Y: f32 = 116.0;
const GRID_Y: f32 = 628.0;
const COLUMNS: i32 = 5;
const CARD_GAP: f32 = 24.0;
const CARD_W: f32 = (WIDTH - 2.0 * MARGIN - (COLUMNS - 1) as f32 * CARD_GAP) / COLUMNS as f32;
const COVER_H: f32 = 184.0;
const CARD_H: f32 = 272.0;
const CARD_RADIUS: f32 = 14.0;
const ROW_PITCH: f32 = 300.0;
/// how much the focused card grows
const LIFT: f32 = 0.05;
/// the grid ends above the hint row
const VIEW_BOTTOM: f32 = 968.0;
/// ... and fades out over this distance
const FADE_FOOT: f32 = 72.0;
/// the fade under the chips
const FADE_HEAD: f32 = 24.0;
/// top of the focused row when scrolled
const STUCK_TOP: f32 = STICK_Y + CHIP_H + 28.0;
/// The product page.
const PREVIEW: Rect = Rect::new(96.0, 128.0, 600.0, 600.0);
const PREVIEW_RADIUS: f32 = 28.0;
const SHOTS: i32 = 3;
const THUMB_Y: f32 = 752.0;
const THUMB_H: f32 = 112.0;
const THUMB_GAP: f32 = 16.0;
const THUMB_W: f32 = (600.0 - 2.0 * THUMB_GAP) / 3.0;
const INFO_X: f32 = 768.0;
/// the text column beside the buy box
const INFO_W: f32 = 520.0;
const BUY_BOX: Rect = Rect::new(1336.0, 392.0, 488.0, 472.0);
const BUY_BUTTON: Rect = Rect::new(1368.0, 600.0, 424.0, 72.0);
const WISH_BUTTON: Rect = Rect::new(1368.0, 688.0, 424.0, 64.0);
const BUTTON_RADIUS: f32 = 18.0;
/// The cart: its counter in the top bar and the drawer.
const CART_X: f32 = 1776.0;
const CART_Y: f32 = 78.0;
const DRAWER_W: f32 = 640.0;
const LINES_TOP: f32 = 200.0;
const LINE_H: f32 = 100.0;
const LINES_VIEW: f32 = 600.0;
const FLY_SECONDS: f32 = 0.62;
const DIALOG: Rect = Rect::new(600.0, 340.0, 720.0, 400.0);
const TOAST_SECONDS: f32 = 3.6;
/// The part of a square cover a card shows: a band above the printed title.
/// Covers are canvases (bottom row first), so v runs upward: see crop().
const CARD_CROP_Y: f32 = 0.129;
static TECHNIQUES: [&str; 7] = [
    "Shared-element transition: the card's cover and its uv crop grow into the product page",
    "Featured banner: cross-fade plus a slow uv-rectangle drift, paused while focused",
    "Add to cart: an arc flight into the counter, which bumps and rolls its number",
    "Frosted cart drawer: spring-collapsed rows, a counting subtotal, cancel-first checkout",
    "One price routine everywhere: badge, struck-through old price, Free and Owned",
    "A page that scrolls as one sheet with sticky filter chips and per-pixel edge fades",
    "Cards drawn layer by layer (covers, shapes, each font) to keep the draw calls low",
];
static TOUR: [TourStep; 17] = [
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "product",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.28,
        press: 0,
        nav: Direction::None,
        capture: "flight",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.1,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.1,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "cart",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Right,
        capture: "confirm",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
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
        wait: 0.9,
        press: 0,
        nav: Direction::None,
        capture: "purchased",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
];
const FILTER_ALL: i32 = 0;
const FILTER_SALE: i32 = 1;
const FILTER_NEW: i32 = 2;
const FILTER_FREE: i32 = 3;
const FILTER_OWNED: i32 = 4;
const FILTERS: i32 = 5;
static FILTER_NAMES: [&str; 5] = ["All", "On sale", "New", "Free", "Owned"];
const IMAGES: i32 = 1;
const SHAPES: i32 = 2;
const SEMIBOLD: i32 = 4;
const REGULAR: i32 = 8;
const MONO: i32 = 16;
const ALL_LAYERS: i32 = 31;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Zone {
    #[default]
    Banner,
    Chips,
    Grid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum PageFocus {
    #[default]
    Buy,
    Wishlist,
    Shots,
}

/// One line per catalogue entry, in its order: what the banner says under the
/// title. A banner has room for a sentence fragment, not for the whole blurb.
static PITCHES: [&str; 24] = [
    "The city rebuilds itself every lap.",
    "Chart a drowned coast, one tide at a time.",
    "Bend light. Grow impossible trees.",
    "One stolen ferry. One very long night.",
    "Fold, glide and unfold across unsent letters.",
    "The radio was switched off years ago.",
    "Small parcels, large distances.",
    "Two smiths, one forge, one prophecy.",
    "A valley of patient robots awaits orders.",
    "No map, no engine. Read the water.",
    "Keep one flower alive all winter.",
    "Four runners. Never drop the beat.",
    "A mountain, a volcano and a clock.",
    "Roads that hum when you find the line.",
    "You are the moth. The lantern has opinions.",
    "Spin a tiny moon just fast enough for rain.",
    "Late-night calls from a town under water.",
    "Every door is a little bit alive.",
    "Carry the last candle across a dark continent.",
    "Pottery for very specific dreams.",
    "One staircase, rebuilt every climb.",
    "Twenty minutes of perfect light.",
    "Light the right beacon at the right moment.",
    "Learn the forest floor by name.",
];
const PITCH_COUNT: i32 = PITCHES.len() as i32;
/// What the shop asks for a title. Everything is derived from the title's
/// name, so the same title costs the same on every run and on every screen.
#[derive(Clone, Copy, Default)]
struct Offer {
    /// list price in credits; 0 is a free title
    base: i32,
    /// discount, 0 when there is none
    percent: i32,
    starts_owned: bool,
    /// how many players rated it
    ratings: i32,
    size_gb: i32,
}

impl Offer {
    fn free(&self) -> bool {
        self.base == 0
    }

    /// What is charged now: the discount applied, rounded down to ten credits.
    fn price(&self) -> i32 {
        self.base * (100 - self.percent) / 100 / 10 * 10
    }
}

fn make_offer(title: &str) -> Offer {
    // FNV-1a over the title; the salt picks a pleasant spread for the sample
    // catalogue (a few free and owned titles, about a quarter on sale).
    let mut hash: u32 = 2166136261 ^ 2906;
    for c in title.bytes() {
        hash ^= c as u32;
        hash = hash.wrapping_mul(16777619);
    }
    const BASE: [i32; 8] = [1490, 1990, 2490, 2990, 3490, 3990, 4990, 5990];
    const PERCENT: [i32; 4] = [20, 30, 40, 50];
    let mut offer = Offer::default();
    let free = hash.is_multiple_of(8);
    offer.base = if free {
        0
    } else {
        BASE[((hash >> 13) % 8) as usize]
    };
    offer.starts_owned = !free && (hash >> 3).is_multiple_of(6);
    offer.percent = if !free && (hash >> 7).is_multiple_of(3) {
        PERCENT[((hash >> 11) % 4) as usize]
    } else {
        0
    };
    offer.ratings = 180 + ((hash >> 5) % 4200) as i32;
    offer.size_gb = 4 + ((hash >> 17) % 44) as i32;
    offer
}

/// "2,490": credits with a thousands separator.
fn format_credits(amount: i32) -> String {
    if amount >= 1000 {
        format!("{},{:03}", amount / 1000, amount % 1000)
    } else {
        format!("{}", amount)
    }
}

/// A cover's uv rectangle from a top-left based crop in 0..1.
const fn crop(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, 1.0 - y, w, -h)
}

const COVER_UV: Rect = crop(0.0, 0.0, 1.0, 1.0);
const CARD_CROP: Rect = crop(0.0, CARD_CROP_Y, 1.0, COVER_H / CARD_W);
fn mix_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

fn scaled(r: Rect, scale: f32) -> Rect {
    Rect::new(
        r.cx() - r.w * scale * 0.5,
        r.cy() - r.h * scale * 0.5,
        r.w * scale,
        r.h * scale,
    )
}

/// Baseline that centres a line of the given size on cy.
fn centred(cy: f32, size: f32) -> f32 {
    cy + size * 0.35
}

fn draw_check(list: &DrawList, cx: f32, cy: f32, size: f32, colour: Color) {
    let stroke = (size * 0.16).max(2.0);
    list.line(
        cx - size * 0.42,
        cy + size * 0.02,
        cx - size * 0.12,
        cy + size * 0.32,
        stroke,
        colour,
    );
    list.line(
        cx - size * 0.12,
        cy + size * 0.32,
        cx + size * 0.44,
        cy - size * 0.3,
        stroke,
        colour,
    );
}

/// The mark of the invented currency: a ring with a small diamond in it.
fn draw_coin(list: &DrawList, cx: f32, cy: f32, radius: f32, colour: Color) {
    list.ring(cx, cy, radius, (radius * 0.24).max(1.5), colour);
    let d = radius * 0.62;
    list.rotated_rect(
        Rect::new(cx - d * 0.5, cy - d * 0.5, d, d),
        1.0,
        core::f32::consts::FRAC_PI_4,
        colour,
    );
}

/// A shopping cart from five strokes and two wheels: handle, basket, rim.
fn draw_cart(list: &DrawList, cx: f32, cy: f32, size: f32, colour: Color) {
    let stroke = (size * 0.095).max(2.0);
    let s = size;
    list.line(
        cx - 0.54 * s,
        cy - 0.38 * s,
        cx - 0.36 * s,
        cy - 0.38 * s,
        stroke,
        colour,
    );
    list.line(
        cx - 0.36 * s,
        cy - 0.38 * s,
        cx - 0.2 * s,
        cy + 0.14 * s,
        stroke,
        colour,
    );
    list.line(
        cx - 0.2 * s,
        cy + 0.14 * s,
        cx + 0.36 * s,
        cy + 0.14 * s,
        stroke,
        colour,
    );
    list.line(
        cx + 0.36 * s,
        cy + 0.14 * s,
        cx + 0.48 * s,
        cy - 0.2 * s,
        stroke,
        colour,
    );
    list.line(
        cx + 0.48 * s,
        cy - 0.2 * s,
        cx - 0.3 * s,
        cy - 0.2 * s,
        stroke,
        colour,
    );
    list.circle(cx - 0.12 * s, cy + 0.38 * s, 0.085 * s, colour);
    list.circle(cx + 0.28 * s, cy + 0.38 * s, 0.085 * s, colour);
}

/// A cart row. It stays in the list while it leaves, so the rows below it
/// can close the gap smoothly.
#[derive(Clone, Copy, Default)]
struct StoreLine {
    item: i32,
    /// 1 at rest; the row's height and opacity
    open: Spring,
    leaving: bool,
    /// leaving because it was bought: slides out too
    sold: bool,
    /// seconds before it starts to leave
    delay: f32,
}

/// Line counts of a title's page copy, measured once.
#[derive(Clone, Copy)]
struct StoreCopy {
    pitch_lines: i32,
    blurb_lines: i32,
    pitch_width: f32,
}

impl StoreCopy {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        pitch_lines: 1,
        blurb_lines: 1,
        pitch_width: INFO_W,
    };
}

impl Default for StoreCopy {
    fn default() -> Self {
        Self::DEFAULT
    }
}

struct Store {
    context: Context,
    /// per catalogue entry
    offers: Vec<Offer>,
    owned: Vec<bool>,
    wished: Vec<bool>,
    /// fitted to a card once
    card_titles: Vec<String>,
    /// ... and to a cart row
    line_titles: Vec<String>,
    /// how each title's text wraps on its page
    copy: Vec<StoreCopy>,
    /// catalogue indices the banner shows
    featured: Vec<i32>,
    newest_year: i32,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running: idle glows and shakes
    clock: f32,
    /// The home page.
    zone: Zone,
    filter: i32,
    counts: [i32; 5],
    /// what the grid shows, in order
    visible: Vec<i32>,
    /// ... and what it showed before the filter changed
    previous_visible: Vec<i32>,
    previous_scroll: f32,
    swap: Timer,
    /// index into visible_
    focus: i32,
    scroll: Spring,
    /// the focus highlight, in page coordinates
    ring: SpringRect,
    ring_radius: Spring,
    /// 1 while the highlight is a card's plate
    plate: Spring,
    glow: SpringColor,
    /// per catalogue entry: 1 when its card is focused
    lift: Vec<Spring>,
    chip_pill: SpringRect,
    nudge: Pulse,
    nudge_x: f32,
    nudge_y: f32,
    chip_nudge: Pulse,
    chip_nudge_x: f32,
    palette: [SpringColor; 3],
    /// the banner's plate
    tone: SpringColor,
    /// The banner.
    /// index into featured_
    banner: i32,
    banner_previous: i32,
    banner_direction: f32,
    /// seconds this banner has been up
    banner_clock: f32,
    banner_fade: Timer,
    /// seconds of artwork drift, current banner
    drift: f32,
    /// ... and the one fading out
    drift_previous: f32,
    banner_focus: Spring,
    /// The product page.
    page_open: bool,
    page_from_banner: bool,
    page_item: i32,
    page: Spring,
    page_focus: PageFocus,
    shot: i32,
    shot_previous: i32,
    shot_fade: Timer,
    page_ring: SpringRect,
    page_ring_radius: Spring,
    /// 0 buy, 1 in cart, 2 owned: the button's face
    stock: Spring,
    press: Pulse,
    page_nudge: Pulse,
    wish_pop: Pulse,
    preview_pop: Pulse,
    /// The cart.
    lines: Vec<StoreLine>,
    flight_active: bool,
    flight_item: i32,
    flight: Timer,
    /// what the counter says (it waits for the flight)
    count_shown: i32,
    count_previous: i32,
    count_roll: Timer,
    bump: Bounce,
    badge: Spring,
    drawer_open: bool,
    drawer: Spring,
    /// nth live line; the line count means the button
    drawer_focus: i32,
    drawer_scroll: Scroller,
    drawer_ring: SpringRect,
    drawer_nudge: Pulse,
    /// the "cart is empty" note
    empty: Spring,
    /// the count the drawer shows runs from here ...
    subtotal_from: i32,
    /// ... to here
    subtotal_to: i32,
    subtotal_count: Timer,
    /// The checkout.
    dialog_open: bool,
    dialog: Spring,
    /// 0 Cancel, 1 Buy now
    dialog_choice: i32,
    dialog_position: Spring,
    dialog_nudge: Pulse,
    /// bought rows are still leaving
    settling: bool,
    bought: i32,
    toast_count: i32,
    toast_left: f32,
    toast_age: f32,
    toast: Spring,
}

impl Store {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            offers: Vec::new(),
            owned: Vec::new(),
            wished: Vec::new(),
            card_titles: Vec::new(),
            line_titles: Vec::new(),
            copy: Vec::new(),
            featured: Vec::new(),
            newest_year: 0,
            age: 0.0,
            clock: 0.0,
            zone: Zone::Grid,
            filter: FILTER_ALL,
            counts: [0; 5],
            visible: Vec::new(),
            previous_visible: Vec::new(),
            previous_scroll: 0.0,
            swap: Timer::default(),
            focus: 0,
            scroll: Spring::default(),
            ring: SpringRect::default(),
            ring_radius: Spring::default(),
            plate: Spring::default(),
            glow: SpringColor::default(),
            lift: Vec::new(),
            chip_pill: SpringRect::default(),
            nudge: Pulse::default(),
            nudge_x: 0.0,
            nudge_y: 0.0,
            chip_nudge: Pulse::default(),
            chip_nudge_x: 0.0,
            palette: [SpringColor::DEFAULT; 3],
            tone: SpringColor::default(),
            banner: 0,
            banner_previous: 0,
            banner_direction: 1.0,
            banner_clock: 0.0,
            banner_fade: Timer::default(),
            drift: 0.0,
            drift_previous: 0.0,
            banner_focus: Spring::default(),
            page_open: false,
            page_from_banner: false,
            page_item: 0,
            page: Spring::default(),
            page_focus: PageFocus::Buy,
            shot: 0,
            shot_previous: 0,
            shot_fade: Timer::default(),
            page_ring: SpringRect::default(),
            page_ring_radius: Spring::default(),
            stock: Spring::default(),
            press: Pulse::default(),
            page_nudge: Pulse::default(),
            wish_pop: Pulse::default(),
            preview_pop: Pulse::default(),
            lines: Vec::new(),
            flight_active: false,
            flight_item: 0,
            flight: Timer::default(),
            count_shown: 0,
            count_previous: 0,
            count_roll: Timer::default(),
            bump: Bounce::default(),
            badge: Spring::default(),
            drawer_open: false,
            drawer: Spring::default(),
            drawer_focus: 0,
            drawer_scroll: Scroller::default(),
            drawer_ring: SpringRect::default(),
            drawer_nudge: Pulse::default(),
            empty: Spring::default(),
            subtotal_from: 0,
            subtotal_to: 0,
            subtotal_count: Timer::default(),
            dialog_open: false,
            dialog: Spring::default(),
            dialog_choice: 0,
            dialog_position: Spring::default(),
            dialog_nudge: Pulse::default(),
            settling: false,
            bought: 0,
            toast_count: 0,
            toast_left: 0.0,
            toast_age: 10.0,
            toast: Spring::default(),
        };
        let items = context.catalog.items();
        let count = items.len() as i32;
        for i in 0..count {
            let it = &items[i as usize];
            let offer = make_offer(it.title);
            this.offers.push(offer);
            this.owned.push(offer.starts_owned);
            this.newest_year = this.newest_year.max(it.year);
            // Wrapping and fitting allocate: do it once, not per frame.
            this.card_titles.push(context.fonts.semibold.font.fit(
                it.title,
                24.0,
                CARD_W - 24.0,
                0.0,
            ));
            this.line_titles.push(context.fonts.semibold.font.fit(
                it.title,
                24.0,
                DRAWER_W - 334.0,
                0.0,
            ));
            let mut copy = StoreCopy::default();
            let lead = &context.fonts.semibold.font;
            copy.pitch_lines = (lead.wrap(this.pitch(i), 30.0, INFO_W).len() as i32).min(2);
            // A lead line that wraps is narrowed until its two lines are
            // about even: no single word left alone on the second one.
            while copy.pitch_lines == 2
                && copy.pitch_width > 260.0
                && lead
                    .wrap(this.pitch(i), 30.0, copy.pitch_width - 20.0)
                    .len()
                    == 2
            {
                copy.pitch_width -= 20.0;
            }
            copy.blurb_lines = (context
                .fonts
                .regular
                .font
                .wrap(it.blurb, 26.0, INFO_W)
                .len() as i32)
                .min(4);
            this.copy.push(copy);
        }
        this.wished = vec![false; count as usize];
        this.lift.resize_with(count as usize, Default::default);
        // The banner features the best-rated titles the player does not own,
        // the deepest discounts first.
        let mut order: Vec<i32> = Vec::new();
        for i in 0..count {
            if !this.offers[i as usize].starts_owned {
                order.push(i);
            }
        }
        crate::order_values(&mut order, |a: i32, b: i32| -> bool {
            items[a as usize].rating > items[b as usize].rating
        });
        if order.len() > FEATURED as usize {
            order.resize_with(FEATURED as usize, Default::default);
        }
        crate::order_values(&mut order, |a: i32, b: i32| -> bool {
            this.offers[a as usize].percent > this.offers[b as usize].percent
        });
        if order.is_empty() {
            order.push(0);
        }
        this.featured = order.clone();
        this.rebuild_visible();
        this.apply_palette(true);
        this.ring.snap(this.focus_target());
        this.ring_radius.snap(this.focus_radius());
        this.plate.snap(1.0);
        this.glow.snap(if this.visible.is_empty() {
            ACCENT
        } else {
            this.item(this.visible[0]).accent
        });
        let mut chips = [Rect::DEFAULT; 5];
        this.chip_layout(&mut chips);
        this.chip_pill.snap(chips[this.filter as usize]);
        this.page_ring.snap(BUY_BUTTON.inset(-6.0));
        this.page_ring_radius.snap(BUTTON_RADIUS + 6.0);
        this.drawer_ring.snap(this.checkout_rect());
        this
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(index as usize)
    }

    /// The short line that sells a title; the blurb stands in for titles the
    /// table above does not know.
    fn pitch(&self, index: i32) -> &'static str {
        if index < PITCH_COUNT {
            PITCHES[index as usize]
        } else {
            self.item(index).blurb
        }
    }

    fn offer(&self, index: i32) -> Offer {
        self.offers[index as usize]
    }

    fn owned(&self, index: i32) -> bool {
        self.owned[index as usize]
    }

    fn calm(&self) -> bool {
        self.context.settings.get().reduced_motion
    }

    /// Spring speed: plain, near-instant fades under "Reduce motion".
    fn omega(&self, normal: f32) -> f32 {
        if self.calm() { 40.0 } else { normal }
    }

    /// Scales every decorative slide: nothing travels under "Reduce motion".
    fn travel(&self) -> f32 {
        if self.calm() { 0.0 } else { 1.0 }
    }

    /// The idle pulse of whatever has the focus; a steady light when calm.
    fn breathe(&self) -> f32 {
        if self.calm() {
            0.5
        } else {
            breathe(self.clock, 2.4)
        }
    }

    fn matches(&self, filter: i32, index: i32) -> bool {
        let o = self.offer(index);
        match filter {
            FILTER_SALE => o.percent > 0 && !self.owned(index),
            FILTER_NEW => self.item(index).year == self.newest_year,
            FILTER_FREE => o.free() && !self.owned(index),
            FILTER_OWNED => self.owned(index),
            _ => true,
        }
    }

    fn rebuild_visible(&mut self) {
        self.visible.clear();
        for count in &mut self.counts {
            *count = 0;
        }
        for i in 0..self.offers.len() as i32 {
            for f in 0..FILTERS {
                self.counts[f as usize] += if self.matches(f, i) { 1 } else { 0 };
            }
            if self.matches(self.filter, i) {
                self.visible.push(i);
            }
        }
        let count = self.visible.len() as i32;
        self.focus = self.focus.max(0).min((count - 1).max(0));
        if count == 0 && self.zone == Zone::Grid {
            self.zone = Zone::Chips;
        }
    }

    fn live_lines(&self) -> i32 {
        let mut count: i32 = 0;
        for &line in &self.lines {
            count += if line.leaving { 0 } else { 1 };
        }
        count
    }

    /// Index into lines_ of the nth row that is not leaving, or -1.
    fn live_line(&self, mut nth: i32) -> i32 {
        for i in 0..self.lines.len() as i32 {
            if !self.lines[i as usize].leaving
                && ({
                    let before = nth;
                    nth -= 1;
                    before
                }) == 0
            {
                return i;
            }
        }
        -1
    }

    fn in_cart(&self, index: i32) -> bool {
        for &line in &self.lines {
            if !line.leaving && line.item == index {
                return true;
            }
        }
        false
    }

    fn subtotal(&self) -> i32 {
        let mut sum: i32 = 0;
        for &line in &self.lines {
            sum += if line.leaving {
                0
            } else {
                self.offer(line.item).price()
            };
        }
        sum
    }

    /// The subtotal as the drawer shows it: on its way to the real one.
    fn subtotal_shown(&self) -> i32 {
        let t = cubic_out(self.subtotal_count.progress());
        lerp(self.subtotal_from as f32, self.subtotal_to as f32, t).round() as i64 as i32
    }

    fn banner_rect() -> Rect {
        Rect::new(MARGIN, BANNER_Y, WIDTH - 2.0 * MARGIN, BANNER_H)
    }

    fn banner_art() -> Rect {
        let b = Self::banner_rect();
        Rect::new(b.x + b.w - BANNER_ART_W, b.y, BANNER_ART_W, b.h)
    }

    /// A card's place on the unscrolled page.
    fn card_rect(index: i32) -> Rect {
        Rect::new(
            MARGIN + (index % COLUMNS) as f32 * (CARD_W + CARD_GAP),
            GRID_Y + (index / COLUMNS) as f32 * ROW_PITCH,
            CARD_W,
            CARD_H,
        )
    }

    /// The chips scroll with the page until they reach the top bar, then stay.
    fn chips_y(&self) -> f32 {
        (CHIPS_Y - self.scroll.value).max(STICK_Y)
    }

    /// Chip rectangles on screen, left to right; widths follow their labels.
    fn chip_layout(&self, out: &mut [Rect]) {
        let fonts = &self.context.fonts;
        let mut x = MARGIN + button_width(Button::L2, 30.0) + 16.0;
        for i in 0..FILTERS {
            let number = format!("{}", self.counts[i as usize]);
            let w = 48.0
                + fonts.semibold.measure(FILTER_NAMES[i as usize], 22.0, 0.0)
                + 10.0
                + fonts.mono.measure(&number, 18.0, 0.0);
            out[i as usize] = Rect::new(x, self.chips_y(), w, CHIP_H);
            x += w + 12.0;
        }
    }

    fn thumb_rect(shot: i32) -> Rect {
        Rect::new(
            PREVIEW.x + shot as f32 * (THUMB_W + THUMB_GAP),
            THUMB_Y,
            THUMB_W,
            THUMB_H,
        )
    }

    fn checkout_rect(&self) -> Rect {
        Rect::new(WIDTH - DRAWER_W + 44.0, 904.0, DRAWER_W - 88.0, 68.0)
    }

    /// Top of a cart row inside the list (before scrolling): the rows above
    /// it, each as tall as it is open.
    fn line_offset(&self, index: i32) -> f32 {
        let mut y: f32 = 0.0;
        {
            let mut i: i32 = 0;
            while i < index && i < self.lines.len() as i32 {
                y += self.lines[i as usize].open.value * LINE_H;
                i += 1;
            }
        }
        y
    }

    /// What the home page's focus highlight surrounds, in page coordinates
    /// (the scroll offset is taken off when it is drawn, so the highlight
    /// rides with the page instead of chasing it).
    fn focus_target(&self) -> Rect {
        if self.zone == Zone::Banner {
            return Self::banner_rect().inset(-7.0);
        }
        if self.zone == Zone::Chips || self.visible.is_empty() {
            let mut chips = [Rect::DEFAULT; 5];
            self.chip_layout(&mut chips);
            let mut chip = chips[self.filter as usize].inset(-6.0);
            chip.y += self.scroll.value;
            return chip;
        }
        Self::card_rect(self.focus).inset(-14.0)
    }

    fn focus_radius(&self) -> f32 {
        if self.zone == Zone::Banner {
            return BANNER_RADIUS + 7.0;
        }
        if self.zone == Zone::Chips || self.visible.is_empty() {
            return CHIP_H * 0.5 + 6.0;
        }
        24.0
    }

    /// Where the page scroll should rest for the current focus.
    fn scroll_target(&self) -> f32 {
        if self.zone != Zone::Grid || self.visible.is_empty() || self.focus < COLUMNS {
            return 0.0;
        }
        // Any row but the first sends the banner away and parks the chips
        // under the top bar; from there the page moves only as far as needed
        // to keep the focused row whole and clear of the fade at the bottom.
        let top = Self::card_rect(self.focus).y;
        let lowest = (CHIPS_Y - STICK_Y).max(top + CARD_H + FADE_FOOT - VIEW_BOTTOM);
        let highest = top - STUCK_TOP;
        self.scroll.target.max(lowest).min(lowest.max(highest))
    }

    /// The banner artwork's crop of the square cover. It widens and slides a
    /// little over the banner's life: the picture moves inside a still frame.
    fn banner_uv(&self, slot: i32, seconds: f32) -> Rect {
        let mut t = if self.calm() {
            0.5
        } else {
            clamp01(seconds / 9.0)
        };
        if slot % 2 == 1 {
            t = 1.0 - t;
        } // every other banner drifts the opposite way
        let w = 1.0 / (1.05 + 0.11 * t);
        let h = w * BANNER_H / BANNER_ART_W;
        let x = (1.0 - w) * (0.25 + 0.5 * t);
        // Vertically it stays on the band between the studio's name and the
        // printed title: the banner sets the title itself.
        let y = 0.125 + (0.54 - h) * (0.2 + 0.6 * t);
        crop(x, y, w, h)
    }

    /// The three "screenshots" of a title: the cover and two crops of it.
    fn shot_uv(shot: i32, thumb: bool) -> Rect {
        let mut r = Rect::new(0.0, 0.0, 1.0, 1.0);
        if shot == 1 {
            r = Rect::new(0.18, 0.12, 0.56, 0.56);
        } else if shot == 2 {
            r = Rect::new(0.44, 0.1, 0.5, 0.5);
        }
        if thumb {
            // A thumbnail is wider than tall: keep the width, take a band.
            let h = r.w * THUMB_H / THUMB_W;
            r.y += (r.h - h) * (if shot == 0 { 0.32 } else { 0.5 });
            r.h = h;
        }
        crop(r.x, r.y, r.w, r.h)
    }

    fn shot_tint(&self, shot: i32) -> Color {
        if shot == 2 {
            mix(WHITE, self.item(self.page_item).accent, 0.5)
        } else {
            WHITE
        }
    }

    /// Where the product page's cover starts its journey: the card it was
    /// opened on, or the banner artwork. False when neither is on screen.
    fn page_source(&self, rect: &mut Rect, uv: &mut Rect, radius: &mut f32) -> bool {
        if self.page_from_banner {
            *rect = Self::banner_art();
            rect.y -= self.scroll.value;
            *uv = self.banner_uv(self.banner, self.drift);
            *radius = BANNER_RADIUS;
            return true;
        }
        for k in 0..self.visible.len() as i32 {
            if self.visible[k as usize] != self.page_item {
                continue;
            }
            let mut card = Self::card_rect(k);
            card.y -= self.scroll.value;
            let grow = 1.0 + LIFT * self.lift[self.page_item as usize].value;
            let lifted = scaled(card, grow);
            *rect = Rect::new(lifted.x, lifted.y, lifted.w, COVER_H * grow);
            *uv = CARD_CROP;
            *radius = CARD_RADIUS;
            return true;
        }
        false
    }

    /// The edge of something: a quiet "no" (and nothing at all for a held
    /// direction, which only means the player has not let go yet).
    fn refuse(&mut self, feedback: &mut Feedback, repeat: bool, dx: f32, dy: f32) {
        if repeat {
            return;
        }
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_x = dx;
        self.nudge_y = dy;
    }

    fn tick_card(&self, feedback: &mut Feedback) {
        // Rows further down sound a little lower.
        let pitch = (1.06 - 0.04 * (self.focus / COLUMNS) as f32).max(0.82);
        feedback.play(
            Cue::Focus,
            pitch,
            pan_for_x(Self::card_rect(self.focus).cx()),
            1.0,
        );
    }

    fn update_home(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::West) {
            self.open_drawer(feedback);
            return;
        }
        if input.is_pressed(Action::JumpPrev) {
            self.step_filter(-1, false, feedback);
        } else if input.is_pressed(Action::JumpNext) {
            self.step_filter(1, false, feedback);
        }
        if input.nav != Direction::None {
            if self.zone == Zone::Grid && !self.visible.is_empty() {
                self.navigate_grid(input, feedback);
            } else if self.zone == Zone::Banner {
                self.navigate_banner(input, feedback);
            } else {
                self.navigate_chips(input, feedback);
            }
        }
        if input.is_pressed(Action::Confirm) {
            if self.zone == Zone::Grid && !self.visible.is_empty() {
                self.open_page(self.visible[self.focus as usize], false, feedback);
            } else if self.zone == Zone::Banner {
                self.open_page(self.featured[self.banner as usize], true, feedback);
            } else if !self.visible.is_empty() {
                self.zone = Zone::Grid;
                feedback.play(Cue::Select, 1.0, 0.0, 1.0);
            } else {
                self.refuse(feedback, false, 0.0, 1.0);
            }
        }
        // Back has one step to take here: from deep in the grid to its top.
        if input.is_pressed(Action::Back) && self.zone == Zone::Grid && self.focus >= COLUMNS {
            self.focus %= COLUMNS;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn navigate_grid(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.visible.len() as i32;
        let column = self.focus % COLUMNS;
        let row = self.focus / COLUMNS;
        match input.nav {
            Direction::Left => {
                if column == 0 {
                    self.refuse(feedback, input.nav_repeat, -1.0, 0.0);
                    return;
                }
                self.focus -= 1;
            }
            Direction::Right => {
                if column == COLUMNS - 1 || self.focus + 1 >= count {
                    self.refuse(feedback, input.nav_repeat, 1.0, 0.0);
                    return;
                }
                self.focus += 1;
            }
            Direction::Up => {
                if row == 0 {
                    self.zone = Zone::Chips;
                    feedback.play(Cue::Focus, 1.1, pan_for_x(self.ring.x.value), 1.0);
                    return;
                }
                self.focus -= COLUMNS;
            }
            Direction::Down => {
                if self.focus + COLUMNS < count {
                    self.focus += COLUMNS;
                } else if (count - 1) / COLUMNS > row {
                    self.focus = count - 1;
                } else {
                    self.refuse(feedback, input.nav_repeat, 0.0, 1.0);
                    return;
                }
            }
            Direction::None => {
                return;
            }
        }
        self.tick_card(feedback);
    }

    fn navigate_chips(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match input.nav {
            Direction::Left => {
                self.step_filter(-1, input.nav_repeat, feedback);
            }
            Direction::Right => {
                self.step_filter(1, input.nav_repeat, feedback);
            }
            Direction::Up => {
                self.zone = Zone::Banner;
                feedback.play(Cue::Focus, 1.16, 0.0, 1.0);
            }
            Direction::Down => {
                if self.visible.is_empty() {
                    self.refuse(feedback, input.nav_repeat, 0.0, 1.0);
                    return;
                }
                self.zone = Zone::Grid;
                self.tick_card(feedback);
            }
            Direction::None => {}
        }
    }

    fn navigate_banner(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.featured.len() as i32;
        match input.nav {
            Direction::Left | Direction::Right => {
                // The banner is a loop: it has no ends to refuse at.
                let step = if input.nav == Direction::Right { 1 } else { -1 };
                self.show_banner((self.banner + step + count) % count, step as f32);
                feedback.play(
                    Cue::Slider,
                    1.0 + 0.04 * self.banner as f32,
                    0.3 * step as f32,
                    1.0,
                );
            }
            Direction::Up => {
                self.refuse(feedback, input.nav_repeat, 0.0, -1.0);
            }
            Direction::Down => {
                self.zone = Zone::Chips;
                feedback.play(Cue::Focus, 1.1, 0.0, 1.0);
            }
            Direction::None => {}
        }
    }

    fn step_filter(&mut self, delta: i32, repeat: bool, feedback: &mut Feedback) {
        let next = self.filter + delta;
        if !(0..FILTERS).contains(&next) {
            if !repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                feedback.rumble(0.25, 0.05);
                self.chip_nudge.trigger(1.0);
                self.chip_nudge_x = delta as f32;
            }
            return;
        }
        // The cards on screen fade out as the new shelf arrives.
        self.previous_visible = self.visible.clone();
        self.previous_scroll = self.scroll.value;
        self.filter = next;
        self.focus = 0;
        self.rebuild_visible();
        self.swap.start(if self.calm() { 0.15 } else { 0.5 });
        let mut chips = [Rect::DEFAULT; 5];
        self.chip_layout(&mut chips);
        feedback.play(
            Cue::Tab,
            0.92 + 0.04 * next as f32,
            pan_for_x(chips[next as usize].cx()),
            1.0,
        );
    }

    fn show_banner(&mut self, slot: i32, direction: f32) {
        if slot == self.banner {
            return;
        }
        self.banner_previous = self.banner;
        self.banner = slot;
        self.banner_direction = direction;
        self.banner_fade.start(if self.calm() { 0.2 } else { 0.7 });
        self.banner_clock = 0.0;
        self.drift_previous = self.drift;
        self.drift = 0.0;
    }

    fn open_page(&mut self, index: i32, from_banner: bool, feedback: &mut Feedback) {
        self.page_open = true;
        self.page_item = index;
        self.page_from_banner = from_banner;
        self.page_focus = PageFocus::Buy;
        self.shot_previous = 0;
        self.shot = 0;
        self.shot_fade = Timer::default();
        self.page_ring.snap(BUY_BUTTON.inset(-6.0));
        self.page_ring_radius.snap(BUTTON_RADIUS + 6.0);
        self.stock.snap(self.stock_target());
        feedback.play(Cue::Open, 1.0, 0.0, 1.0);
    }

    /// 0: can be bought, 1: waiting in the cart, 2: owned.
    fn stock_target(&self) -> f32 {
        if self.owned(self.page_item) {
            2.0
        } else if self.in_cart(self.page_item) {
            1.0
        } else {
            0.0
        }
    }

    fn page_refuse(&mut self, feedback: &mut Feedback, repeat: bool) {
        if repeat {
            return;
        }
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.page_nudge.trigger(1.0);
    }

    fn show_shot(&mut self, shot: i32) {
        if shot == self.shot {
            return;
        }
        self.shot_previous = self.shot;
        self.shot = shot;
        self.shot_fade.start(if self.calm() { 0.12 } else { 0.32 });
    }

    fn update_page(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::West) {
            self.open_drawer(feedback);
            return;
        }
        if input.is_pressed(Action::Back) {
            self.page_open = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            return;
        }
        let button_pan = pan_for_x(BUY_BUTTON.cx());
        match input.nav {
            Direction::Left => {
                if self.page_focus != PageFocus::Shots {
                    // Into the thumbnails, at the one the preview is showing.
                    self.page_focus = PageFocus::Shots;
                    feedback.play(
                        Cue::Focus,
                        1.0,
                        pan_for_x(Self::thumb_rect(self.shot).cx()),
                        1.0,
                    );
                } else if self.shot > 0 {
                    self.show_shot(self.shot - 1);
                    feedback.play(
                        Cue::Focus,
                        1.0,
                        pan_for_x(Self::thumb_rect(self.shot).cx()),
                        1.0,
                    );
                } else {
                    self.page_refuse(feedback, input.nav_repeat);
                }
            }
            Direction::Right => {
                if self.page_focus != PageFocus::Shots {
                    self.page_refuse(feedback, input.nav_repeat);
                } else if self.shot + 1 < SHOTS {
                    self.show_shot(self.shot + 1);
                    feedback.play(
                        Cue::Focus,
                        1.0,
                        pan_for_x(Self::thumb_rect(self.shot).cx()),
                        1.0,
                    );
                } else {
                    self.page_focus = PageFocus::Buy;
                    feedback.play(Cue::Focus, 1.0, button_pan, 1.0);
                }
            }
            Direction::Up => {
                if self.page_focus == PageFocus::Wishlist {
                    self.page_focus = PageFocus::Buy;
                    feedback.play(Cue::Focus, 1.04, button_pan, 1.0);
                } else {
                    self.page_refuse(feedback, input.nav_repeat);
                }
            }
            Direction::Down => {
                if self.page_focus == PageFocus::Buy {
                    self.page_focus = PageFocus::Wishlist;
                    feedback.play(Cue::Focus, 0.96, button_pan, 1.0);
                } else {
                    self.page_refuse(feedback, input.nav_repeat);
                }
            }
            Direction::None => {}
        }
        if !input.is_pressed(Action::Confirm) {
            return;
        }
        if self.page_focus == PageFocus::Buy {
            self.add_to_cart(feedback);
        } else if self.page_focus == PageFocus::Wishlist {
            let index = self.page_item as usize;
            self.wished[index] = !self.wished[index];
            // The glass set has no "favorite" recording: its switch, pitched
            // up for on and down for off, says the same thing.
            feedback.play(
                Cue::Toggle,
                if self.wished[index] { 1.12 } else { 0.9 },
                button_pan,
                1.0,
            );
            if self.wished[index] {
                self.wish_pop.trigger(1.0);
            }
        } else {
            // A thumbnail is already shown when it is focused: Cross gives
            // the preview a small push so the press is not swallowed.
            self.preview_pop.trigger(1.0);
            feedback.play(
                Cue::Select,
                1.1,
                pan_for_x(Self::thumb_rect(self.shot).cx()),
                0.7,
            );
        }
    }

    fn add_to_cart(&mut self, feedback: &mut Feedback) {
        if self.owned(self.page_item) || self.in_cart(self.page_item) {
            // Nothing to buy twice. The line under the buttons says why.
            self.page_refuse(feedback, false);
            return;
        }
        let mut line = StoreLine {
            item: self.page_item,
            ..StoreLine::default()
        };
        line.open.snap(1.0);
        self.lines.push(line);
        self.press.trigger(1.0);
        // Each title in the cart sounds a step higher than the one before.
        let step = self.live_lines().min(7) as f32;
        feedback.play(
            Cue::Select,
            0.96 + 0.05 * step,
            pan_for_x(BUY_BUTTON.cx()),
            1.0,
        );
        self.flight_item = self.page_item;
        self.flight_active = true;
        self.flight
            .start(if self.calm() { 0.2 } else { FLY_SECONDS });
    }

    fn open_drawer(&mut self, feedback: &mut Feedback) {
        self.drawer_open = true;
        // Straight to the point: the focus opens on Checkout, the lines are
        // one step up.
        self.drawer_focus = self.live_lines();
        self.drawer_ring.snap(self.drawer_focus_target());
        feedback.play(Cue::Open, 1.0, 0.5, 1.0);
    }

    fn drawer_refuse(&mut self, feedback: &mut Feedback, repeat: bool) {
        if repeat {
            return;
        }
        feedback.play(Cue::Error, 1.0, 0.4, 0.6);
        feedback.rumble(0.25, 0.05);
        self.drawer_nudge.trigger(1.0);
    }

    fn update_drawer(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Back) || input.is_pressed(Action::West) {
            self.drawer_open = false;
            feedback.play(Cue::Back, 1.0, 0.5, 1.0);
            return;
        }
        let live = self.live_lines();
        self.drawer_focus = self.drawer_focus.max(0).min(live);
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.drawer_focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if next < 0 || next > live {
                self.drawer_refuse(feedback, input.nav_repeat);
            } else {
                self.drawer_focus = next;
                feedback.play(Cue::Focus, 1.08 - 0.03 * next.min(8) as f32, 0.45, 1.0);
            }
        }
        if input.is_pressed(Action::North) {
            let index = if self.drawer_focus < live {
                self.live_line(self.drawer_focus)
            } else {
                -1
            };
            if index < 0 {
                self.drawer_refuse(feedback, false);
            } else {
                self.lines[index as usize].leaving = true;
                // The glass set has no "erase": a switch going off, low.
                feedback.play(Cue::Toggle, 0.84, 0.45, 1.0);
            }
        }
        if input.is_pressed(Action::Confirm) {
            if self.drawer_focus < live {
                // Cross on a line is "I am done looking": on to the button.
                self.drawer_focus = live;
                feedback.play(Cue::Focus, 0.9, 0.45, 1.0);
            } else if live == 0 {
                self.drawer_refuse(feedback, false);
            } else {
                self.dialog_open = true;
                self.dialog_choice = 0; // a purchase is confirmed, never defaulted
                self.dialog_position.snap(0.0);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            }
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = if input.nav == Direction::Right { 1 } else { 0 };
            if next != self.dialog_choice {
                self.dialog_choice = next;
                feedback.play(Cue::Focus, 1.0, if next == 0 { -0.12 } else { 0.12 }, 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                self.dialog_nudge.trigger(1.0);
            }
        }
        if input.is_pressed(Action::Back)
            || input.is_pressed(Action::Confirm) && self.dialog_choice == 0
        {
            self.dialog_open = false;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
            return;
        }
        if input.is_pressed(Action::Confirm) {
            self.purchase(feedback);
        }
    }

    fn purchase(&mut self, feedback: &mut Feedback) {
        self.dialog_open = false;
        self.bought = 0;
        for at1 in 0..self.lines.len() {
            if self.lines[at1].leaving {
                continue;
            }
            self.owned[self.lines[at1].item as usize] = true;
            self.lines[at1].leaving = true;
            self.lines[at1].sold = true;
            // The rows leave one after the other, top first.
            self.lines[at1].delay = if self.calm() {
                0.0
            } else {
                0.07 * self.bought as f32
            };
            self.bought += 1;
        }
        self.settling = true;
        self.drawer_focus = 0;
        // Ownership changed what the filters hold: the shelves follow.
        self.previous_visible = self.visible.clone();
        self.previous_scroll = self.scroll.value;
        self.rebuild_visible();
        self.swap.start(if self.calm() { 0.15 } else { 0.5 });
        feedback.play(Cue::Saved, 1.0, 0.0, 1.0);
        feedback.rumble(0.5, 0.12);
    }

    fn apply_palette(&mut self, snap: bool) {
        // The page takes its own title's colours while it is open.
        let it = self.item(if self.page_open {
            self.page_item
        } else {
            self.featured[self.banner as usize]
        });
        let targets = [
            mix(COAL, it.dark, 0.3),
            mix(COAL_LOW, it.dark, 0.12),
            mix(it.mid, it.accent, 0.15),
        ];
        for i in 0_i32..3 {
            if snap {
                self.palette[i as usize].snap(targets[i as usize]);
            } else {
                self.palette[i as usize].target(targets[i as usize]);
            }
        }
        let shown = self.item(self.featured[self.banner as usize]);
        let tone = mix(PANEL, shown.dark, 0.5);
        if snap {
            self.tone.snap(tone);
        } else {
            self.tone.target(tone);
        }
    }

    fn animate(&mut self, dt: f32, feedback: &mut Feedback) {
        // The banner turns its own pages, except while the player is on it
        // or busy with something in front of it.
        let covered = self.page_open || self.drawer_open || self.dialog_open;
        if self.zone != Zone::Banner && !covered {
            self.banner_clock += dt;
            if self.banner_clock >= BANNER_SECONDS {
                self.show_banner((self.banner + 1) % self.featured.len() as i32, 1.0);
            }
        }
        if !covered && !self.calm() {
            self.drift += dt;
            self.drift_previous += dt;
        }
        self.banner_fade.update(dt);
        self.banner_focus.target = if self.zone == Zone::Banner { 1.0 } else { 0.0 };
        self.banner_focus.update(dt, 16.0);
        self.apply_palette(false);
        for colour in &mut self.palette {
            colour.update(dt, 3.0);
        }
        self.tone.update(dt, 4.0);
        // The page scroll, then everything that rides on it.
        self.scroll.target = self.scroll_target();
        self.scroll.update(dt, self.omega(11.0));
        self.swap.update(dt);
        let focused = if self.zone == Zone::Grid && !self.visible.is_empty() {
            self.visible[self.focus as usize]
        } else {
            -1
        };
        {
            let mut i: i32 = 0;
            while i < self.lift.len() as i32 {
                self.lift[i as usize].target = if i == focused { 1.0 } else { 0.0 };
                self.lift[i as usize].update(dt, 18.0);
                i += 1;
            }
        }
        self.ring.target(self.focus_target());
        self.ring.update(dt, 20.0);
        self.ring_radius.target = self.focus_radius();
        self.ring_radius.update(dt, 20.0);
        self.plate.target = if focused >= 0 { 1.0 } else { 0.0 };
        self.plate.update(dt, 16.0);
        self.glow.target(if focused >= 0 {
            self.item(focused).accent
        } else {
            ACCENT
        });
        self.glow.update(dt, 10.0);
        let mut chips = [Rect::DEFAULT; 5];
        self.chip_layout(&mut chips);
        self.chip_pill.target(chips[self.filter as usize]);
        self.chip_pill.update(dt, 20.0);
        // The chips stick instantly: their pill must not lag behind them.
        self.chip_pill.y.snap(chips[self.filter as usize].y);
        self.nudge.update(dt, 9.0);
        self.chip_nudge.update(dt, 9.0);
        // The product page.
        self.page.target = if self.page_open { 1.0 } else { 0.0 };
        self.page
            .update(dt, self.omega(if self.page_open { 9.5 } else { 12.0 }));
        self.shot_fade.update(dt);
        let mut ring = BUY_BUTTON.inset(-6.0);
        let mut radius = BUTTON_RADIUS + 6.0;
        if self.page_focus == PageFocus::Wishlist {
            ring = WISH_BUTTON.inset(-6.0);
        } else if self.page_focus == PageFocus::Shots {
            ring = Self::thumb_rect(self.shot).inset(-6.0);
            radius = 20.0;
        }
        self.page_ring.target(ring);
        self.page_ring.update(dt, 20.0);
        self.page_ring_radius.target = radius;
        self.page_ring_radius.update(dt, 20.0);
        self.stock.target = self.stock_target();
        self.stock.update(dt, 14.0);
        self.press.update(dt, 9.0);
        self.page_nudge.update(dt, 9.0);
        self.wish_pop.update(dt, 6.0);
        self.preview_pop.update(dt, 7.0);
        // The flight into the cart, and the counter it lands in.
        if self.flight_active {
            self.flight.update(dt);
            if !self.flight.running {
                self.flight_active = false;
                self.bump.kick(if self.calm() { 0.0 } else { 9.0 });
                let step = self.live_lines().min(7) as f32;
                feedback.play(Cue::Notify, 0.96 + 0.05 * step, pan_for_x(CART_X), 1.0);
            }
        }
        let count = self.live_lines();
        if !self.flight_active && count != self.count_shown {
            self.count_previous = self.count_shown;
            self.count_shown = count;
            self.count_roll.start(0.28);
        }
        self.count_roll.update(dt);
        self.bump.update(dt, 20.0, 0.42);
        self.badge.target = if self.count_shown > 0 { 1.0 } else { 0.0 };
        self.badge.update(dt, 16.0);
        // The drawer: rows close, the list keeps the focus in view, the
        // subtotal counts while somebody can watch it.
        self.drawer.target = if self.drawer_open { 1.0 } else { 0.0 };
        self.drawer.update(dt, self.omega(12.0));
        let omega = self.omega(10.0);
        for at1 in 0..self.lines.len() {
            if self.lines[at1].leaving && self.lines[at1].delay > 0.0 {
                self.lines[at1].delay -= dt;
            }
            self.lines[at1].open.target = if self.lines[at1].leaving && self.lines[at1].delay <= 0.0
            {
                0.0
            } else {
                1.0
            };
            self.lines[at1].open.update(dt, omega);
        }
        self.lines
            .retain(|line| !(line.leaving && line.open.value < 0.01));
        let live = self.live_lines();
        self.drawer_focus = self.drawer_focus.max(0).min(live);
        if self.drawer_focus < live {
            let start = self.line_offset(self.live_line(self.drawer_focus));
            self.drawer_scroll.reveal(
                start,
                start + LINE_H,
                LINES_VIEW,
                0.0,
                self.line_offset(self.lines.len() as i32),
            );
        } else {
            // On the button: show the end of the list, where the total is.
            let end = self.line_offset(self.lines.len() as i32);
            self.drawer_scroll.position.target = (end - LINES_VIEW).max(0.0);
        }
        self.drawer_scroll.update(dt, self.omega(14.0));
        self.empty.target = if self.lines.is_empty() { 1.0 } else { 0.0 };
        self.empty.update(dt, self.omega(10.0));
        self.drawer_ring.target(self.drawer_focus_target());
        self.drawer_ring.update(dt, 20.0);
        self.drawer_nudge.update(dt, 9.0);
        // A one-shot count (not a spring): it must arrive on the exact
        // number at a known moment, not creep toward it.
        if self.drawer.value > 0.5 {
            if self.subtotal() != self.subtotal_to {
                self.subtotal_from = self.subtotal_shown();
                self.subtotal_to = self.subtotal();
                self.subtotal_count
                    .start(if self.calm() { 0.15 } else { 0.55 });
            }
            self.subtotal_count.update(dt);
        }
        // The checkout: when the last bought row has left, say so.
        self.dialog.target = if self.dialog_open { 1.0 } else { 0.0 };
        self.dialog.update(dt, self.omega(14.0));
        self.dialog_position.target = self.dialog_choice as f32;
        self.dialog_position.update(dt, 22.0);
        self.dialog_nudge.update(dt, 9.0);
        if self.settling {
            let mut busy = false;
            for &line in &self.lines {
                busy = busy || line.sold;
            }
            if !busy {
                self.settling = false;
                self.toast_left = TOAST_SECONDS;
                self.toast_age = 0.0;
                self.toast_count = self.bought;
                feedback.play(Cue::Notify, 1.12, 0.0, 1.0);
            }
        }
        self.toast_left = (self.toast_left - dt).max(0.0);
        self.toast_age += dt;
        self.toast.target = if self.toast_left > 0.0 { 1.0 } else { 0.0 };
        self.toast.update(dt, self.omega(13.0));
    }

    fn drawer_focus_target(&self) -> Rect {
        let live = self.live_lines();
        if self.drawer_focus >= live {
            return self.checkout_rect().inset(-6.0);
        }
        let x = WIDTH - DRAWER_W;
        let y = LINES_TOP + self.line_offset(self.live_line(self.drawer_focus))
            - self.drawer_scroll.offset();
        Rect::new(x + 24.0, y + 4.0, DRAWER_W - 48.0, LINE_H - 8.0)
    }

    /// A price: the coin mark, then the number in the mono face, so the
    /// digits keep their places while a total counts. Returns the width.
    ///
    /// Like every price routine it takes the layers to draw (see Layer): the
    /// geometry is the same in each pass, only some of it is recorded.
    fn amount(
        &self,
        list: &DrawList,
        credits: i32,
        x: f32,
        baseline: f32,
        size: f32,
        colour: Color,
        right_align: bool,
        layers: u32,
    ) -> f32 {
        let words = format_credits(credits);
        let radius = size * 0.28;
        let gap = size * 0.24;
        let width = radius * 2.0 + gap + self.context.fonts.mono.measure(&words, size, 0.0);
        let left = if right_align { x - width } else { x };
        if layers & SHAPES as u32 != 0 {
            draw_coin(list, left + radius, baseline - size * 0.35, radius, colour);
        }
        if layers & MONO as u32 != 0 {
            text(
                list,
                &self.context.fonts.mono,
                &words,
                left + radius * 2.0 + gap,
                baseline,
                size,
                colour,
                Align::Left,
                0.0,
            );
        }
        width
    }

    /// The price that no longer applies: dimmer, with a thin line through it.
    fn struck(
        &self,
        list: &DrawList,
        credits: i32,
        x: f32,
        baseline: f32,
        size: f32,
        colour: Color,
        right_align: bool,
        layers: u32,
    ) -> f32 {
        let words = format_credits(credits);
        let width = self.context.fonts.mono.measure(&words, size, 0.0);
        let left = if right_align { x - width } else { x };
        if layers & MONO as u32 != 0 {
            text(
                list,
                &self.context.fonts.mono,
                &words,
                left,
                baseline,
                size,
                colour,
                Align::Left,
                0.0,
            );
        }
        let y = baseline - size * 0.34;
        if layers & SHAPES as u32 != 0 {
            list.line(
                left - 3.0,
                y,
                left + width + 3.0,
                y,
                (size * 0.08).max(1.6),
                colour.with_alpha(1.4),
            );
        }
        width
    }

    /// "-30%" on the accent. Returns the width.
    fn discount_badge(
        &self,
        list: &DrawList,
        percent: i32,
        x: f32,
        cy: f32,
        height: f32,
        alpha: f32,
        layers: u32,
    ) -> f32 {
        let words = format!("-{}%", percent);
        let size = height * 0.6;
        let width = self.context.fonts.semibold.measure(&words, size, 0.0) + height * 0.8;
        if layers & SHAPES as u32 != 0 {
            list.rounded_rect(
                Rect::new(x, cy - height * 0.5, width, height),
                height * 0.32,
                ACCENT.with_alpha(alpha),
            );
        }
        if layers & SEMIBOLD as u32 != 0 {
            text(
                list,
                &self.context.fonts.semibold,
                &words,
                x + width * 0.5,
                centred(cy, size),
                size,
                ON_ACCENT.with_alpha(alpha),
                Align::Center,
                0.0,
            );
        }
        width
    }

    /// What a title costs, the same way everywhere: "Owned" for what the
    /// player has, "Free", a plain price, or the new price in the accent
    /// followed by the old one struck through. Returns the width.
    fn price_line(
        &self,
        list: &DrawList,
        index: i32,
        x: f32,
        baseline: f32,
        size: f32,
        alpha: f32,
        badge: bool,
        layers: u32,
    ) -> f32 {
        let fonts = &self.context.fonts;
        let o = self.offer(index);
        if self.owned(index) {
            let s = size * 0.94;
            if layers & SHAPES as u32 != 0 {
                draw_check(
                    list,
                    x + s * 0.45,
                    baseline - s * 0.36,
                    s * 0.78,
                    OWNED.with_alpha(alpha),
                );
            }
            if layers & SEMIBOLD as u32 != 0 {
                text(
                    list,
                    &fonts.semibold,
                    "Owned",
                    x + s * 1.2,
                    baseline,
                    s,
                    OWNED.with_alpha(alpha),
                    Align::Left,
                    0.0,
                );
            }
            return s * 1.2 + fonts.semibold.measure("Owned", s, 0.0);
        }
        if o.free() {
            if layers & SEMIBOLD as u32 != 0 {
                text(
                    list,
                    &fonts.semibold,
                    "Free",
                    x,
                    baseline,
                    size,
                    INK.with_alpha(alpha),
                    Align::Left,
                    0.0,
                );
            }
            return fonts.semibold.measure("Free", size, 0.0);
        }
        if o.percent == 0 {
            return self.amount(
                list,
                o.price(),
                x,
                baseline,
                size,
                INK.with_alpha(alpha),
                false,
                layers,
            );
        }
        let mut cursor = x + self.amount(
            list,
            o.price(),
            x,
            baseline,
            size,
            ACCENT.with_alpha(alpha),
            false,
            layers,
        );
        cursor += size * 0.55;
        cursor += self.struck(
            list,
            o.base,
            cursor,
            baseline,
            (size * 0.58).max(17.0),
            INK.with_alpha(0.5 * alpha),
            false,
            layers,
        );
        if badge {
            cursor += size * 0.5;
            cursor += self.discount_badge(
                list,
                o.percent,
                cursor,
                baseline - size * 0.36,
                size * 0.84,
                alpha,
                layers,
            );
        }
        cursor - x
    }

    fn draw_top_bar(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.07, 0.5);
        list.push_opacity(in_);
        let y = CART_Y - 8.0 * (1.0 - in_) * self.travel();
        list.rotated_rect(
            Rect::new(MARGIN + 2.0, y - 11.0, 22.0, 22.0),
            5.0,
            core::f32::consts::FRAC_PI_4,
            ACCENT,
        );
        list.rotated_rect(
            Rect::new(MARGIN + 8.0, y - 5.0, 10.0, 10.0),
            2.0,
            core::f32::consts::FRAC_PI_4,
            COAL,
        );
        text(
            list,
            &fonts.semibold,
            "STOREFRONT",
            MARGIN + 42.0,
            centred(y, 22.0),
            22.0,
            INK,
            Align::Left,
            5.0,
        );
        list.pop_opacity();
    }

    /// One featured title's words and price, at an opacity and an offset so
    /// two of them can cross-fade.
    fn draw_banner_text(&self, list: &DrawList, slot: i32, b: Rect, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let index = self.featured[slot as usize];
        let it = self.item(index);
        let o = self.offer(index);
        let x = b.x + 56.0 + slide;
        let kicker = if self.owned(index) {
            "IN YOUR LIBRARY"
        } else if o.percent >= 40 {
            "DEAL OF THE WEEK"
        } else if o.percent > 0 {
            "ON SALE"
        } else if o.free() {
            "FREE TO KEEP"
        } else if it.year == self.newest_year {
            "NEW RELEASE"
        } else {
            "FEATURED"
        };
        list.push_opacity(alpha);
        list.rounded_rect(Rect::new(x, b.y + 71.0, 28.0, 3.0), 1.5, ACCENT);
        text(
            list,
            &fonts.semibold,
            kicker,
            x + 40.0,
            b.y + 80.0,
            18.0,
            ACCENT,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.title, 66.0, 700.0, 0.0),
            x - 3.0,
            b.y + 164.0,
            66.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(self.pitch(index), 27.0, 660.0, 0.0),
            x,
            b.y + 212.0,
            27.0,
            INK.with_alpha(0.78),
            Align::Left,
            0.0,
        );
        self.price_line(
            list,
            index,
            x,
            b.y + 296.0,
            46.0,
            1.0,
            true,
            ALL_LAYERS as u32,
        );
        list.pop_opacity();
    }

    fn draw_banner(&self, list: &DrawList) {
        // The banner fades as the page scrolls it under the top bar; once it
        // is gone it costs nothing.
        let scroll = self.scroll.value;
        let in_ = stagger(self.age, 1, 0.07, 0.6);
        let visible = in_ * clamp01(1.0 - scroll / 360.0);
        if visible <= 0.004 {
            return;
        }
        let fonts = &self.context.fonts;
        let mut b = Self::banner_rect();
        b.y += 28.0 * (1.0 - in_) * self.travel() - scroll;
        let index = self.featured[self.banner as usize];
        let before = self.featured[self.banner_previous as usize];
        let fade = if self.banner_fade.running {
            self.banner_fade.progress()
        } else {
            1.0
        };
        let tone = self.tone.value(1.0);
        list.push_opacity(visible);
        list.shadow(
            Rect::new(b.x, b.y + 18.0, b.w, b.h),
            BANNER_RADIUS,
            44.0,
            BLACK.with_alpha(0.5),
        );
        list.rounded_rect(b, BANNER_RADIUS, tone);
        // The artwork: the old one stays whole under the new one fading in,
        // so the plate never shows through in the middle of the change.
        let art = Rect::new(b.x + b.w - BANNER_ART_W, b.y, BANNER_ART_W, b.h);
        if fade < 1.0 {
            list.image(
                self.item(before).cover,
                art,
                self.banner_uv(self.banner_previous, self.drift_previous),
                WHITE,
                BANNER_RADIUS,
            );
        }
        list.image(
            self.item(index).cover,
            art,
            self.banner_uv(self.banner, self.drift),
            WHITE.with_alpha(smoothstep(fade)),
            BANNER_RADIUS,
        );
        // The plate's own colour runs into the picture, so the words sit on
        // a calm surface and the artwork has no left edge.
        list.gradient_rect_h(
            Rect::new(art.x - 1.0, b.y, 360.0, b.h),
            0.0,
            tone,
            tone.with_alpha(0.0),
        );
        // A little of the title's own light behind the words.
        list.glow(
            Rect::new(b.x + 180.0, b.y + 170.0, 420.0, 80.0),
            40.0,
            130.0,
            self.item(index).accent.with_alpha(0.07 * smoothstep(fade)),
        );
        list.bordered_rect(b, BANNER_RADIUS, CLEAR, 1.5, INK.with_alpha(0.1));
        if fade < 1.0 {
            // The old words leave quickly; the new ones arrive a beat later.
            let side = self.banner_direction * self.travel();
            self.draw_banner_text(
                list,
                self.banner_previous,
                b,
                1.0 - smoothstep(fade * 2.4),
                -40.0 * side * cubic_in(clamp01(fade * 2.4)),
            );
            let arrive = clamp01((fade - 0.3) / 0.7);
            self.draw_banner_text(
                list,
                self.banner,
                b,
                smoothstep(arrive),
                48.0 * side * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_banner_text(list, self.banner, b, 1.0, 0.0);
        }
        // The call to action lights up when the banner has the focus.
        let lit = self.banner_focus.value;
        let action = Rect::new(b.x + 56.0, b.y + 324.0, 214.0, 52.0);
        list.bordered_rect(
            action,
            26.0,
            mix(INK.with_alpha(0.06), ACCENT, lit),
            1.5,
            mix(INK.with_alpha(0.3), ACCENT, lit),
        );
        text(
            list,
            &fonts.semibold,
            "View details",
            action.cx(),
            centred(action.cy(), 22.0),
            22.0,
            mix(INK.with_alpha(0.86), ON_ACCENT, lit),
            Align::Center,
            0.0,
        );
        // Page dots: the current one is a small bar that fills as its six
        // seconds pass, and stops filling while the banner waits.
        let count = self.featured.len() as i32;
        let dots_w = (count - 1) as f32 * 20.0 + 44.0;
        let mut x = b.x + b.w - 44.0 - dots_w;
        let cy = b.y + b.h - 34.0;
        list.rounded_rect(
            Rect::new(x - 14.0, cy - 13.0, dots_w + 28.0, 26.0),
            13.0,
            BLACK.with_alpha(0.38),
        );
        for i in 0..count {
            if i == self.banner {
                list.rounded_rect(Rect::new(x, cy - 4.0, 44.0, 8.0), 4.0, INK.with_alpha(0.3));
                let filled = 8.0 + 36.0 * clamp01(self.banner_clock / BANNER_SECONDS);
                list.rounded_rect(Rect::new(x, cy - 4.0, filled, 8.0), 4.0, INK);
                x += 56.0;
            } else {
                list.circle(x + 4.0, cy, 4.0, INK.with_alpha(0.42));
                x += 20.0;
            }
        }
        list.pop_opacity();
    }

    fn draw_chips(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let glyphs = GlyphStyle::dark();
        let in_ = stagger(self.age, 3, 0.07, 0.5);
        let mut chips = [Rect::DEFAULT; 5];
        self.chip_layout(&mut chips);
        let cy = self.chips_y() + CHIP_H * 0.5;
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, 16.0 * (1.0 - in_) * self.travel());
        draw_button(list, fonts, &glyphs, Button::L2, MARGIN, cy, 30.0);
        // The active filter is one pill that glides between the chips.
        let mut pill = self.chip_pill.value();
        pill.x += shake(self.chip_nudge.value, self.clock, 14.0, 9.0) * self.chip_nudge_x;
        list.rounded_rect(pill, CHIP_H * 0.5, INK);
        // Outlines, then labels, then counts: three draw calls for the row.
        for pass in 0_i32..3 {
            for i in 0..FILTERS {
                let chip = chips[i as usize];
                // How much of this chip the pill covers decides its ink.
                let overlap = (pill.x + pill.w).min(chip.x + chip.w) - pill.x.max(chip.x);
                let on = clamp01(overlap / chip.w);
                let ink = mix(INK.with_alpha(0.78), COAL, on);
                let label = fonts.semibold.measure(FILTER_NAMES[i as usize], 22.0, 0.0);
                if pass == 0 {
                    list.bordered_rect(
                        chip,
                        CHIP_H * 0.5,
                        CLEAR,
                        1.5,
                        INK.with_alpha(0.2 * (1.0 - on)),
                    );
                } else if pass == 1 {
                    text(
                        list,
                        &fonts.semibold,
                        FILTER_NAMES[i as usize],
                        chip.x + 24.0,
                        centred(cy, 22.0),
                        22.0,
                        ink,
                        Align::Left,
                        0.0,
                    );
                } else {
                    let number = format!("{}", self.counts[i as usize]);
                    text(
                        list,
                        &fonts.mono,
                        &number,
                        chip.x + 34.0 + label,
                        centred(cy, 18.0),
                        18.0,
                        ink.with_alpha(0.6),
                        Align::Left,
                        0.0,
                    );
                }
            }
        }
        let last = chips[(FILTERS - 1) as usize];
        draw_button(
            list,
            fonts,
            &glyphs,
            Button::R2,
            last.x + last.w + 16.0,
            cy,
            30.0,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    /// The grid's window: from just under the chips to above the hint row.
    fn window_top(&self) -> f32 {
        self.chips_y() + CHIP_H + 4.0
    }

    /// How visible something at screen height y is inside the grid's window:
    /// it fades in under the chips and out toward the hint row.
    fn fade_at(&self, y: f32) -> f32 {
        clamp01((y - self.window_top()) / FADE_HEAD).min(clamp01((VIEW_BOTTOM - y) / FADE_FOOT))
    }

    /// A line of text: gone when its top reaches the window's top edge or its
    /// foot the bottom one.
    fn fade_text(&self, baseline: f32, size: f32) -> f32 {
        self.fade_at(baseline - size * 0.8)
            .min(self.fade_at(baseline + 4.0))
    }

    /// The same for a picture spanning y0..y1, as the opacity at its two ends.
    /// An image's tint can only run linearly from top to bottom, so the line
    /// is laid through "nothing at the window's edge": the far end may come
    /// out below zero, but that part lies outside the clip and is never drawn.
    fn fade_span(&self, y0: f32, y1: f32, a0: &mut f32, a1: &mut f32) {
        let top = self.window_top();
        *a1 = 1.0;
        *a0 = 1.0;
        if y0 < top + FADE_HEAD {
            let full = y1.max(top + FADE_HEAD);
            *a0 = (y0 - top) / (full - top);
            *a1 = (y1 - top) / (full - top);
        } else if y1 > VIEW_BOTTOM - FADE_FOOT {
            let full = y0.min(VIEW_BOTTOM - FADE_FOOT);
            *a0 = (VIEW_BOTTOM - y0) / (VIEW_BOTTOM - full);
            *a1 = (VIEW_BOTTOM - y1) / (VIEW_BOTTOM - full);
        }
    }

    /// One product card: cover, badges, title, price. The cover's tint runs
    /// from the visibility at its top to the one at its bottom, which gives
    /// the grid a per-pixel soft edge without painting over the backdrop.
    fn draw_card(&self, list: &DrawList, index: i32, r: Rect, alpha: f32, layers: u32) {
        let mut top: f32 = 1.0;
        let mut foot: f32 = 1.0;
        self.fade_span(r.y, r.y + COVER_H, &mut top, &mut foot);
        if top <= 0.01 && foot <= 0.01 {
            return;
        }
        top *= alpha;
        foot *= alpha;
        let fonts = &self.context.fonts;
        let o = self.offer(index);
        let lift = self.lift[index as usize].value;
        let cover = Rect::new(r.x, r.y, r.w, COVER_H);
        // While the page is open the cover has left its card: an empty slot.
        let travelling = self.page.value > 0.01
            && !self.page_from_banner
            && index == self.page_item
            && !self.calm();
        if travelling && layers & SHAPES as u32 != 0 {
            list.gradient_rect(
                cover,
                CARD_RADIUS,
                INK.with_alpha(0.05 * top),
                INK.with_alpha(0.05 * foot),
            );
        } else if !travelling && layers & IMAGES as u32 != 0 {
            let light = 0.84 + 0.16 * lift; // resting covers sit back a little
            list.image_gradient(
                self.item(index).cover,
                cover,
                CARD_CROP,
                Color::new(light, light, light, top),
                Color::new(light, light, light, foot),
                CARD_RADIUS,
            );
        }
        let marks = alpha * self.fade_at(r.y + 8.0);
        if marks > 0.01 {
            if o.percent > 0 && !self.owned(index) {
                self.discount_badge(list, o.percent, r.x + 10.0, r.y + 26.0, 32.0, marks, layers);
            }
            let mut mark = r.x + r.w - 26.0;
            if self.in_cart(index) && layers & SHAPES as u32 != 0 {
                list.circle(mark, r.y + 26.0, 17.0, ACCENT.with_alpha(marks));
                draw_cart(list, mark, r.y + 26.0, 17.0, ON_ACCENT.with_alpha(marks));
                mark -= 40.0;
            }
            if self.wished[index as usize] && layers & SHAPES as u32 != 0 {
                list.circle(mark, r.y + 26.0, 17.0, BLACK.with_alpha(0.5 * marks));
                list.star(mark, r.y + 26.0, 10.0, STAR.with_alpha(marks), 0.0);
            }
        }
        // On the focus plate the words step in from its edge.
        let x = r.x + 2.0 + 10.0 * lift;
        let title = alpha * self.fade_text(r.y + COVER_H + 38.0, 24.0);
        if title > 0.01 && layers & SEMIBOLD as u32 != 0 {
            text(
                list,
                &fonts.semibold,
                &self.card_titles[index as usize],
                x,
                r.y + COVER_H + 38.0,
                24.0,
                INK.with_alpha(title * (0.84 + 0.16 * lift)),
                Align::Left,
                0.0,
            );
        }
        let price = alpha * self.fade_text(r.y + COVER_H + 74.0, 22.0);
        if price > 0.01 {
            self.price_line(
                list,
                index,
                x,
                r.y + COVER_H + 74.0,
                22.0,
                price,
                false,
                layers,
            );
        }
    }

    fn draw_grid(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let scroll = self.scroll.value;
        let window = Rect::new(
            0.0,
            self.window_top(),
            WIDTH,
            VIEW_BOTTOM - self.window_top(),
        );
        let count = self.visible.len() as i32;
        let focused = if self.zone == Zone::Grid && count > 0 {
            self.focus
        } else {
            -1
        };
        // A change of filter: the old shelf fades where it stood while the
        // new one arrives card by card.
        let swapping = self.swap.running;
        let swap_age = if swapping {
            self.swap.elapsed - 0.1
        } else {
            10.0
        };
        list.push_clip(window);
        if swapping {
            let leave = 1.0 - smoothstep(self.swap.progress() * 3.0);
            for k in 0..self.previous_visible.len() as i32 {
                let mut r = Self::card_rect(k);
                r.y -= self.previous_scroll;
                if r.y < VIEW_BOTTOM && r.y + r.h > window.y {
                    self.draw_card(
                        list,
                        self.previous_visible[k as usize],
                        r,
                        leave,
                        ALL_LAYERS as u32,
                    );
                }
            }
        }
        // Layer by layer across the cards, not card by card (see Layer).
        for layer in [IMAGES, SHAPES, SEMIBOLD, MONO] {
            for k in 0..count {
                if k != focused {
                    self.draw_grid_card(list, k, scroll, swap_age, layer as u32);
                }
            }
        }
        if count == 0 {
            let in_ = clamp01(swap_age / 0.3) * stagger(self.age, 5, 0.07, 0.5);
            text(
                list,
                &fonts.semibold,
                "Nothing on this shelf right now",
                960.0,
                760.0,
                30.0,
                INK.with_alpha(0.86 * in_),
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "Everything it held is already yours. Try another filter.",
                960.0,
                802.0,
                24.0,
                INK.with_alpha(0.6 * in_),
                Align::Center,
                0.0,
            );
        }
        list.pop_clip();
        // The focus highlight: one object that glides between the banner,
        // the chips and the cards. On a card it is also the plate, the
        // shadow and the light under it.
        let in_ = stagger(self.age, 4, 0.07, 0.5);
        let mut ring = self.ring.value();
        let shake_ = shake(self.nudge.value, self.clock, 14.0, 9.0);
        ring.x += shake_ * self.nudge_x;
        ring.y += shake_ * self.nudge_y - scroll;
        let radius = self.ring_radius.value;
        let plate = self.plate.value * in_;
        if plate > 0.01 {
            list.shadow(
                Rect::new(ring.x, ring.y + 16.0, ring.w, ring.h),
                radius,
                38.0,
                BLACK.with_alpha(0.55 * plate),
            );
            list.glow(
                ring,
                radius,
                30.0,
                self.glow.value((0.26 + 0.12 * self.breathe()) * plate),
            );
            list.rounded_rect(ring, radius, PANEL.with_alpha(plate));
        }
        list.bordered_rect(ring, radius, CLEAR, 3.0, INK.with_alpha(0.94 * in_));
        if focused >= 0 {
            list.push_clip(window);
            self.draw_grid_card(list, focused, scroll, swap_age, ALL_LAYERS as u32);
            list.pop_clip();
        }
    }

    fn draw_grid_card(&self, list: &DrawList, k: i32, scroll: f32, swap_age: f32, layers: u32) {
        let mut r = Self::card_rect(k);
        r.y -= scroll;
        if r.y > VIEW_BOTTOM || r.y + r.h < PAGE_TOP {
            return;
        }
        let index = self.visible[k as usize];
        let in_ = stagger(self.age - 0.3, k % COLUMNS + 2 * (k / COLUMNS), 0.05, 0.45)
            * stagger(swap_age, k, 0.03, 0.3);
        let lift = self.lift[index as usize].value;
        let nudge = if k == self.focus && self.zone == Zone::Grid {
            shake(self.nudge.value, self.clock, 14.0, 9.0)
        } else {
            0.0
        };
        list.push_transform(
            1.0 + LIFT * lift,
            r.cx(),
            r.cy(),
            nudge * self.nudge_x,
            nudge * self.nudge_y + 26.0 * (1.0 - in_) * self.travel(),
        );
        self.draw_card(list, index, r, in_, layers);
        list.pop_transform();
    }

    fn draw_page(&self, list: &DrawList, glass: u32) {
        let t = self.page.value;
        if t <= 0.004 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = self.item(self.page_item);
        let o = self.offer(self.page_item);
        // The whole home page, blurred and darkened, is the page's wall.
        let full = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let veil = clamp01(t * 1.7);
        list.glass(glass, full, 0.0, WHITE.with_alpha(veil));
        list.rounded_rect(full, 0.0, mix(COAL, it.dark, 0.3).with_alpha(0.87 * veil));
        list.glow(
            PREVIEW.inset(60.0),
            60.0,
            220.0,
            it.accent.with_alpha(0.1 * veil),
        );
        // Everything but the cover fades in once the cover is well on its way.
        let content = smoothstep((t - 0.45) / 0.55);
        // Thumbnails rise in one after the other once the cover is nearly
        // home; the shown one is lit.
        let settled = clamp01((t - 0.6) / 0.4);
        for i in 0..SHOTS {
            let in_ = stagger(settled, i, 0.14, 0.7);
            let mut thumb = Self::thumb_rect(i);
            thumb.y += 22.0 * (1.0 - in_) * self.travel();
            let light = if i == self.shot { 1.0 } else { 0.7 };
            let tint = self.shot_tint(i);
            list.image(
                it.cover,
                thumb,
                Self::shot_uv(i, true),
                Color::new(
                    tint.r * light,
                    tint.g * light,
                    tint.b * light,
                    in_ * content,
                ),
                14.0,
            );
            if i == self.shot {
                list.rounded_rect(
                    Rect::new(
                        thumb.x + thumb.w * 0.5 - 18.0,
                        thumb.y + thumb.h + 10.0,
                        36.0,
                        4.0,
                    ),
                    2.0,
                    INK.with_alpha(0.8 * in_ * content),
                );
            }
        }
        // The words slide in a little from the right.
        let slide = if self.calm() {
            0.0
        } else {
            56.0 * (1.0 - cubic_out(t))
        };
        list.push_opacity(content);
        list.push_transform(1.0, 0.0, 0.0, slide, 0.0);
        text(
            list,
            &fonts.semibold,
            &upper(it.genre),
            INFO_X,
            170.0,
            20.0,
            it.accent,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.title, 76.0, RIGHT - INFO_X, 0.0),
            INFO_X - 4.0,
            252.0,
            76.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = format!("{}  ·  {}", it.studio, it.year);
        text(
            list,
            &fonts.regular,
            &words,
            INFO_X,
            302.0,
            26.0,
            INK.with_alpha(0.72),
            Align::Left,
            0.0,
        );
        // Rating: five outlines, filled as far as the rating reaches. The
        // partly filled star is a full one behind a clip.
        let mut x = INFO_X + 14.0;
        for i in 0_i32..5 {
            let fill = clamp01(it.rating - i as f32);
            list.star(x, 346.0, 14.0, STAR.with_alpha(0.3), 2.0);
            if fill >= 0.99 {
                list.star(x, 346.0, 14.0, STAR, 0.0);
            } else if fill > 0.01 {
                list.push_clip(Rect::new(x - 14.0, 332.0, 28.0 * fill, 28.0));
                list.star(x, 346.0, 14.0, STAR, 0.0);
                list.pop_clip();
            }
            x += 34.0;
        }
        let words = format!("{:.1}", it.rating);
        x += text(
            list,
            &fonts.semibold,
            &words,
            x + 2.0,
            355.0,
            26.0,
            INK,
            Align::Left,
            0.0,
        ) + 16.0;
        let number = format_credits(o.ratings);
        let words = format!("{} ratings", number);
        text(
            list,
            &fonts.regular,
            &words,
            x,
            355.0,
            22.0,
            INK.with_alpha(0.56),
            Align::Left,
            0.0,
        );
        // Tags as chips.
        let players = if it.players == 1 {
            String::from("Single player")
        } else {
            format!("1–{} players", it.players)
        };
        let tags = [
            it.genre,
            players.as_str(),
            if it.year == self.newest_year {
                "New this year"
            } else {
                ""
            },
        ];
        for words in [false, true] {
            x = INFO_X;
            for &tag in &tags {
                if tag.is_empty() {
                    continue;
                }
                let w = fonts.semibold.measure(tag, 20.0, 0.0) + 36.0;
                if words {
                    text(
                        list,
                        &fonts.semibold,
                        tag,
                        x + 18.0,
                        centred(420.0, 20.0),
                        20.0,
                        INK.with_alpha(0.86),
                        Align::Left,
                        0.0,
                    );
                } else {
                    list.bordered_rect(
                        Rect::new(x, 400.0, w, 40.0),
                        20.0,
                        INK.with_alpha(0.07),
                        1.5,
                        INK.with_alpha(0.2),
                    );
                }
                x += w + 10.0;
            }
        }
        // The copy: the pitch as a lead line, then the blurb. The block sits
        // centred between the tags and the facts, however its lines wrap.
        let copy = self.copy[self.page_item as usize];
        let block = (copy.pitch_lines + copy.blurb_lines) as f32 * 40.0 + 12.0;
        let mut y = 602.0 - block * 0.5 + 30.0;
        y = paragraph(
            list,
            &fonts.semibold,
            self.pitch(self.page_item),
            INFO_X,
            y,
            30.0,
            copy.pitch_width,
            40.0,
            INK,
            2,
            Align::Left,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            INFO_X,
            y + 12.0,
            26.0,
            INFO_W,
            40.0,
            INK.with_alpha(0.74),
            4,
            Align::Left,
        );
        // Three facts along the foot of the column.
        list.rounded_rect(
            Rect::new(INFO_X, 764.0, INFO_W, 1.5),
            0.0,
            INK.with_alpha(0.12),
        );
        let released = format!("{}", it.year);
        let size = format!("{} GB", o.size_gb);
        let labels = ["RELEASED", "DOWNLOAD", "STUDIO"];
        let studio = fonts.semibold.font.fit(it.studio, 24.0, 216.0, 0.0);
        let values = [released.as_str(), &size, &studio];
        let columns = [INFO_X, INFO_X + 150.0, INFO_X + 300.0];
        for i in 0_i32..3 {
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                columns[i as usize],
                808.0,
                15.0,
                INK.with_alpha(0.5),
                Align::Left,
                3.0,
            );
            text(
                list,
                &fonts.semibold,
                values[i as usize],
                columns[i as usize],
                846.0,
                24.0,
                INK.with_alpha(0.92),
                Align::Left,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
        self.draw_buy_box(list, glass, content);
        // The shared element, drawn last so it passes over the words: the
        // cover travels from where it was opened to the preview, and its crop
        // opens up to the whole picture on the way.
        let mut from = Rect::default();
        let mut from_uv = Rect::default();
        let mut from_radius = PREVIEW_RADIUS;
        let shared = !self.calm() && self.page_source(&mut from, &mut from_uv, &mut from_radius);
        let way = if shared { t } else { 1.0 };
        let cover = if shared {
            mix_rect(from, PREVIEW, way)
        } else {
            PREVIEW
        };
        let uv = if shared {
            mix_rect(from_uv, COVER_UV, way)
        } else {
            COVER_UV
        };
        let radius = lerp(from_radius, PREVIEW_RADIUS, way);
        let cover_alpha = if shared { clamp01(t * 14.0) } else { content };
        let pop = 1.0 + 0.022 * self.preview_pop.value;
        list.push_transform(pop, PREVIEW.cx(), PREVIEW.cy(), 0.0, 0.0);
        list.shadow(
            Rect::new(cover.x, cover.y + 26.0 * way, cover.w, cover.h),
            radius,
            56.0,
            BLACK.with_alpha(0.55 * veil),
        );
        list.image(it.cover, cover, uv, WHITE.with_alpha(cover_alpha), radius);
        // The other screenshots cross-fade over the landed cover.
        let landed = clamp01((t - 0.9) / 0.1);
        if landed > 0.0 {
            let fade = if self.shot_fade.running {
                smoothstep(self.shot_fade.progress())
            } else {
                1.0
            };
            if fade < 1.0 && self.shot_previous != 0 {
                list.image(
                    it.cover,
                    PREVIEW,
                    Self::shot_uv(self.shot_previous, false),
                    self.shot_tint(self.shot_previous).with_alpha(landed),
                    PREVIEW_RADIUS,
                );
            }
            if self.shot != 0 || fade < 1.0 {
                list.image(
                    it.cover,
                    PREVIEW,
                    Self::shot_uv(self.shot, false),
                    self.shot_tint(self.shot).with_alpha(landed * fade),
                    PREVIEW_RADIUS,
                );
            }
        }
        list.bordered_rect(
            cover,
            radius,
            CLEAR,
            1.5,
            INK.with_alpha(0.16 * cover_alpha),
        );
        list.pop_transform();
    }

    fn draw_buy_box(&self, list: &DrawList, glass: u32, content: f32) {
        if content <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = self.item(self.page_item);
        let o = self.offer(self.page_item);
        let mine = self.owned(self.page_item);
        let carted = !mine && self.in_cart(self.page_item);
        let rise = 30.0 * (1.0 - content) * self.travel();
        let mut box_ = BUY_BOX;
        box_.y += rise;
        list.push_opacity(content);
        list.shadow(
            Rect::new(box_.x, box_.y + 20.0, box_.w, box_.h),
            30.0,
            50.0,
            BLACK.with_alpha(0.45),
        );
        // Frosted glass: the blurred screen, a tint, then a hairline of light.
        list.glass(glass, box_, 30.0, WHITE);
        list.rounded_rect(box_, 30.0, mix(PANEL, it.mid, 0.12).with_alpha(0.6));
        list.bordered_rect(box_, 30.0, CLEAR, 1.5, INK.with_alpha(0.2));
        // The price block.
        let x = box_.x + 32.0;
        text(
            list,
            &fonts.semibold,
            "PRICE",
            x,
            box_.y + 52.0,
            16.0,
            INK.with_alpha(0.55),
            Align::Left,
            3.5,
        );
        let line = box_.y + 130.0;
        let note = box_.y + 172.0;
        let quiet = INK.with_alpha(0.62);
        if mine {
            draw_check(list, x + 20.0, line - 17.0, 34.0, OWNED);
            text(
                list,
                &fonts.display,
                "Owned",
                x + 52.0,
                line,
                48.0,
                OWNED,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "In your library, ready to play",
                x,
                note,
                21.0,
                quiet,
                Align::Left,
                0.0,
            );
        } else if o.free() {
            text(
                list,
                &fonts.display,
                "Free",
                x - 2.0,
                line,
                56.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "No credits needed",
                x,
                note,
                21.0,
                quiet,
                Align::Left,
                0.0,
            );
        } else if o.percent > 0 {
            let w = self.amount(
                list,
                o.price(),
                x,
                line,
                56.0,
                ACCENT,
                false,
                ALL_LAYERS as u32,
            );
            self.struck(
                list,
                o.base,
                x + w + 20.0,
                line,
                26.0,
                INK.with_alpha(0.5),
                false,
                ALL_LAYERS as u32,
            );
            let words = format!("-{}%", o.percent);
            let badge = fonts.semibold.measure(&words, 21.0, 0.0) + 28.0;
            self.discount_badge(
                list,
                o.percent,
                box_.x + box_.w - 32.0 - badge,
                box_.y + 46.0,
                35.0,
                1.0,
                ALL_LAYERS as u32,
            );
            let mut cursor = x + text(
                list,
                &fonts.regular,
                "You save ",
                x,
                note,
                21.0,
                quiet,
                Align::Left,
                0.0,
            );
            let saved = format_credits(o.base - o.price());
            cursor += text(
                list,
                &fonts.mono,
                &saved,
                cursor,
                note,
                20.0,
                INK.with_alpha(0.86),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                " credits",
                cursor,
                note,
                21.0,
                quiet,
                Align::Left,
                0.0,
            );
        } else {
            self.amount(
                list,
                o.price(),
                x,
                line,
                56.0,
                INK,
                false,
                ALL_LAYERS as u32,
            );
            text(
                list,
                &fonts.regular,
                "Credits, paid once",
                x,
                note,
                21.0,
                quiet,
                Align::Left,
                0.0,
            );
        }
        // The primary button has three faces that cross-fade: buy, in cart,
        // owned. A press dips it; a refused press shakes it.
        let buy = clamp01(1.0 - self.stock.value);
        let waiting = clamp01(1.0 - (self.stock.value - 1.0).abs());
        let kept = clamp01(self.stock.value - 1.0);
        let mut button = BUY_BUTTON;
        button.y += rise;
        button.x += shake(self.page_nudge.value, self.clock, 10.0, 9.0);
        list.push_transform(
            1.0 - 0.035 * self.press.value,
            button.cx(),
            button.cy(),
            0.0,
            0.0,
        );
        if buy > 0.01 {
            if self.page_focus == PageFocus::Buy {
                list.glow(
                    button,
                    BUTTON_RADIUS,
                    22.0,
                    ACCENT.with_alpha((0.22 + 0.1 * self.breathe()) * buy),
                );
            }
            list.rounded_rect(button, BUTTON_RADIUS, ACCENT.with_alpha(buy));
            draw_cart(
                list,
                button.x + 44.0,
                button.cy(),
                24.0,
                ON_ACCENT.with_alpha(buy),
            );
            text(
                list,
                &fonts.semibold,
                if o.free() {
                    "Add to cart, free"
                } else {
                    "Add to cart"
                },
                button.x + 78.0,
                centred(button.cy(), 28.0),
                28.0,
                ON_ACCENT.with_alpha(buy),
                Align::Left,
                0.0,
            );
        }
        if waiting > 0.01 {
            list.bordered_rect(
                button,
                BUTTON_RADIUS,
                ACCENT.with_alpha(0.1 * waiting),
                2.0,
                ACCENT.with_alpha(waiting),
            );
            draw_check(
                list,
                button.x + 44.0,
                button.cy(),
                24.0,
                ACCENT.with_alpha(waiting),
            );
            text(
                list,
                &fonts.semibold,
                "In your cart",
                button.x + 78.0,
                centred(button.cy(), 28.0),
                28.0,
                ACCENT.with_alpha(waiting),
                Align::Left,
                0.0,
            );
        }
        if kept > 0.01 {
            list.rounded_rect(button, BUTTON_RADIUS, INK.with_alpha(0.08 * kept));
            text(
                list,
                &fonts.semibold,
                "In your library",
                button.x + 32.0,
                centred(button.cy(), 28.0),
                28.0,
                INK.with_alpha(0.45 * kept),
                Align::Left,
                0.0,
            );
        }
        if self.press.value > 0.01 {
            list.rounded_rect(
                button,
                BUTTON_RADIUS,
                WHITE.with_alpha(0.3 * self.press.value),
            );
        }
        list.pop_transform();
        let mut wish = WISH_BUTTON;
        wish.y += rise;
        let wished = self.wished[self.page_item as usize];
        list.bordered_rect(
            wish,
            BUTTON_RADIUS,
            INK.with_alpha(0.06),
            1.5,
            INK.with_alpha(0.28),
        );
        list.star(
            wish.x + 44.0,
            wish.cy(),
            14.0 + 7.0 * self.wish_pop.value,
            if wished { STAR } else { INK.with_alpha(0.86) },
            if wished { 0.0 } else { 2.2 },
        );
        text(
            list,
            &fonts.semibold,
            if wished {
                "On your wishlist"
            } else {
                "Wishlist"
            },
            wish.x + 78.0,
            centred(wish.cy(), 26.0),
            26.0,
            INK.with_alpha(0.92),
            Align::Left,
            0.0,
        );
        // A button that cannot be used says why while it has the focus.
        let mut reason = "Demo shop: no real money changes hands";
        let mut reason_ink = INK.with_alpha(0.45);
        if self.page_focus == PageFocus::Buy && (mine || carted) {
            reason = if mine {
                "You already own this title"
            } else {
                "Already in your cart: Square opens it"
            };
            reason_ink = INK.with_alpha(0.86);
        }
        text(
            list,
            &fonts.regular,
            reason,
            box_.x + 32.0,
            box_.y + 422.0,
            20.0,
            reason_ink,
            Align::Left,
            0.0,
        );
        // The page's own focus highlight glides between buttons and thumbs.
        let mut ring = self.page_ring.value();
        if self.page_focus != PageFocus::Shots {
            ring.y += rise;
        }
        ring.x += shake(self.page_nudge.value, self.clock, 10.0, 9.0);
        list.bordered_rect(
            ring,
            self.page_ring_radius.value,
            CLEAR,
            3.0,
            INK.with_alpha(0.95),
        );
        list.pop_opacity();
    }

    fn draw_cart_counter(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.07, 0.5);
        list.push_opacity(in_);
        // The bump: a kicked, underdamped spring, so it overshoots and rings.
        list.push_transform(1.0 + self.bump.value, CART_X, CART_Y, 0.0, 0.0);
        draw_cart(list, CART_X, CART_Y, 30.0, INK.with_alpha(0.92));
        let badge = self.badge.value;
        if badge > 0.01 {
            let bx = CART_X + 20.0;
            let by = CART_Y - 18.0;
            list.circle(bx, by, 15.0 * badge, ACCENT);
            // The number rolls: the old one leaves upward as the new one
            // comes up from below. Mono digits keep the roll in place.
            let roll = if self.count_roll.running {
                cubic_out(self.count_roll.progress())
            } else {
                1.0
            };
            let base = centred(by, 18.0);
            if roll < 1.0 && self.count_previous > 0 {
                let words = format!("{}", self.count_previous);
                text(
                    list,
                    &fonts.mono,
                    &words,
                    bx,
                    base - 9.0 * roll,
                    18.0,
                    ON_ACCENT.with_alpha((1.0 - roll) * badge),
                    Align::Center,
                    0.0,
                );
            }
            if self.count_shown > 0 {
                let words = format!("{}", self.count_shown);
                text(
                    list,
                    &fonts.mono,
                    &words,
                    bx,
                    base + 9.0 * (1.0 - roll),
                    18.0,
                    ON_ACCENT.with_alpha(roll * badge),
                    Align::Center,
                    0.0,
                );
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// The small copy of the cover on its way to the cart: a quadratic curve
    /// that rises first, shrinking as it goes, with two fainter echoes behind.
    fn draw_flight(&self, list: &DrawList) {
        if !self.flight_active {
            return;
        }
        let it = self.item(self.flight_item);
        let t = self.flight.progress();
        if self.calm() {
            // No flight: the copy just fades where it stands.
            let still = scaled(PREVIEW, 0.3);
            list.image(it.cover, still, COVER_UV, WHITE.with_alpha(1.0 - t), 16.0);
            return;
        }
        let from_x = PREVIEW.cx();
        let from_y = PREVIEW.cy();
        let bend_x = lerp(from_x, CART_X, 0.45);
        let bend_y = CART_Y - 30.0;
        for echo in (0..=3_i32).rev() {
            let u = cubic_in_out(clamp01(t - 0.014 * echo as f32));
            let v = 1.0 - u;
            let x = v * v * from_x + 2.0 * v * u * bend_x + u * u * CART_X;
            let y = v * v * from_y + 2.0 * v * u * bend_y + u * u * CART_Y;
            let size = lerp(190.0, 26.0, u);
            let alpha = clamp01(t * 10.0)
                * clamp01((1.0 - u) * 9.0)
                * (if echo == 0 { 1.0 } else { 0.26 / echo as f32 });
            let r = Rect::new(x - size * 0.5, y - size * 0.5, size, size);
            if echo == 0 {
                list.shadow(
                    Rect::new(r.x, r.y + size * 0.1, r.w, r.h),
                    size * 0.16,
                    size * 0.3,
                    BLACK.with_alpha(0.5 * alpha),
                );
                list.glow(
                    r,
                    size * 0.16,
                    size * 0.25,
                    it.accent.with_alpha(0.3 * alpha),
                );
            }
            list.image(it.cover, r, COVER_UV, WHITE.with_alpha(alpha), size * 0.16);
        }
    }

    /// One cart row centred on cy: cover, title, genre and the price at the
    /// right edge. A removed row closes like a drawer; a bought one also
    /// slides away to the right, toward the library.
    fn draw_line(&self, list: &DrawList, line: StoreLine, x0: f32, cy: f32, layers: u32) {
        let fonts = &self.context.fonts;
        let it = self.item(line.item);
        let o = self.offer(line.item);
        let open = line.open.value;
        let slide = if line.sold {
            90.0 * (1.0 - open) * self.travel()
        } else {
            0.0
        };
        let x = x0 + 44.0 + slide;
        let right = x0 + DRAWER_W - 44.0 + slide;
        list.push_opacity(clamp01(open * 1.4 - 0.4));
        if layers & IMAGES as u32 != 0 {
            list.image(
                it.cover,
                Rect::new(x, cy - 38.0, 76.0, 76.0),
                COVER_UV,
                WHITE,
                12.0,
            );
        }
        if layers & SEMIBOLD as u32 != 0 {
            text(
                list,
                &fonts.semibold,
                &self.line_titles[line.item as usize],
                x + 96.0,
                cy - 4.0,
                24.0,
                INK,
                Align::Left,
                0.0,
            );
        }
        if layers & REGULAR as u32 != 0 {
            text(
                list,
                &fonts.regular,
                it.genre,
                x + 96.0,
                cy + 26.0,
                20.0,
                INK.with_alpha(0.58),
                Align::Left,
                0.0,
            );
        }
        if o.free() {
            if layers & SEMIBOLD as u32 != 0 {
                text(
                    list,
                    &fonts.semibold,
                    "Free",
                    right,
                    cy + 8.0,
                    24.0,
                    INK,
                    Align::Right,
                    0.0,
                );
            }
        } else if o.percent > 0 {
            self.amount(list, o.price(), right, cy - 2.0, 24.0, ACCENT, true, layers);
            self.struck(
                list,
                o.base,
                right,
                cy + 26.0,
                17.0,
                INK.with_alpha(0.5),
                true,
                layers,
            );
        } else {
            self.amount(list, o.price(), right, cy + 8.0, 24.0, INK, true, layers);
        }
        list.pop_opacity();
    }

    fn draw_drawer(&self, list: &DrawList, glass: u32) {
        let t = self.drawer.value;
        if t <= 0.004 {
            return;
        }
        let fonts = &self.context.fonts;
        let x0 = WIDTH - DRAWER_W * (if self.calm() { 1.0 } else { t });
        let panel = Rect::new(x0, 0.0, DRAWER_W + 80.0, HEIGHT);
        let right = x0 + DRAWER_W - 44.0;
        list.rounded_rect(
            Rect::new(0.0, 0.0, WIDTH, HEIGHT),
            0.0,
            BLACK.with_alpha(0.5 * t),
        );
        list.push_opacity(clamp01(t * 1.5));
        list.shadow(
            Rect::new(panel.x - 10.0, panel.y, panel.w, panel.h),
            0.0,
            70.0,
            BLACK.with_alpha(0.55),
        );
        list.glass(glass, panel, 0.0, WHITE);
        list.rounded_rect(panel, 0.0, mix(COAL, PANEL, 0.6).with_alpha(0.74));
        list.rounded_rect(Rect::new(x0, 0.0, 1.5, HEIGHT), 0.0, INK.with_alpha(0.22));
        let live = self.live_lines();
        text(
            list,
            &fonts.display,
            "Your cart",
            x0 + 44.0,
            130.0,
            42.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = if live == 1 {
            String::from("One title")
        } else if live == 0 {
            String::from("Empty")
        } else {
            format!("{} titles", live)
        };
        text(
            list,
            &fonts.regular,
            &words,
            x0 + 46.0,
            168.0,
            22.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        // The focus highlight, under the rows it lights.
        let mut ring = self.drawer_ring.value();
        ring.x += x0 - (WIDTH - DRAWER_W) + shake(self.drawer_nudge.value, self.clock, 10.0, 9.0);
        let on_button = self.drawer_focus >= live;
        if !on_button {
            list.rounded_rect(ring, 18.0, INK.with_alpha(0.08));
        }
        // The rows, layer by layer like the grid's cards (see Layer).
        list.push_clip(Rect::new(x0, LINES_TOP, DRAWER_W, LINES_VIEW));
        for layer in [IMAGES, SHAPES, SEMIBOLD, REGULAR, MONO] {
            let mut y = LINES_TOP - self.drawer_scroll.offset();
            for &line in &self.lines {
                let height = LINE_H * line.open.value;
                if y + height > LINES_TOP && y < LINES_TOP + LINES_VIEW && line.open.value > 0.02 {
                    self.draw_line(list, line, x0, y + height * 0.5, layer as u32);
                }
                y += height;
            }
        }
        list.pop_clip();
        if !on_button {
            list.bordered_rect(ring, 18.0, CLEAR, 2.5, INK.with_alpha(0.9));
        }
        let empty = self.empty.value;
        if empty > 0.01 {
            let cx = x0 + DRAWER_W * 0.5;
            let rise = 16.0 * (1.0 - empty) * self.travel();
            draw_cart(list, cx, 420.0 + rise, 64.0, INK.with_alpha(0.3 * empty));
            text(
                list,
                &fonts.semibold,
                "Your cart is empty",
                cx,
                520.0 + rise,
                28.0,
                INK.with_alpha(0.9 * empty),
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "Titles you add will wait here.",
                cx,
                560.0 + rise,
                24.0,
                INK.with_alpha(0.6 * empty),
                Align::Center,
                0.0,
            );
        }
        // The total counts toward its new value instead of jumping to it.
        list.rounded_rect(
            Rect::new(x0 + 44.0, 820.0, DRAWER_W - 88.0, 1.5),
            0.0,
            INK.with_alpha(0.14),
        );
        text(
            list,
            &fonts.semibold,
            "SUBTOTAL",
            x0 + 44.0,
            872.0,
            17.0,
            INK.with_alpha(0.6),
            Align::Left,
            3.5,
        );
        self.amount(
            list,
            self.subtotal_shown(),
            right,
            878.0,
            40.0,
            INK,
            true,
            ALL_LAYERS as u32,
        );
        let mut button = self.checkout_rect();
        button.x += x0 - (WIDTH - DRAWER_W);
        if on_button {
            button.x += shake(self.drawer_nudge.value, self.clock, 10.0, 9.0);
        }
        if live > 0 {
            if on_button {
                list.glow(
                    button,
                    BUTTON_RADIUS,
                    22.0,
                    ACCENT.with_alpha(0.22 + 0.1 * self.breathe()),
                );
            }
            list.rounded_rect(button, BUTTON_RADIUS, ACCENT);
            text(
                list,
                &fonts.semibold,
                "Checkout",
                button.cx(),
                centred(button.cy(), 28.0),
                28.0,
                ON_ACCENT,
                Align::Center,
                0.0,
            );
        } else {
            list.rounded_rect(button, BUTTON_RADIUS, INK.with_alpha(0.08));
            text(
                list,
                &fonts.semibold,
                "Checkout",
                button.cx(),
                centred(button.cy(), 28.0),
                28.0,
                INK.with_alpha(0.4),
                Align::Center,
                0.0,
            );
        }
        if on_button {
            list.bordered_rect(
                button.inset(-6.0),
                BUTTON_RADIUS + 6.0,
                CLEAR,
                3.0,
                INK.with_alpha(0.95),
            );
        }
        list.pop_opacity();
    }

    fn draw_dialog(&self, list: &DrawList, glass: u32) {
        let t = self.dialog.value;
        if t <= 0.004 {
            return;
        }
        let fonts = &self.context.fonts;
        list.rounded_rect(
            Rect::new(0.0, 0.0, WIDTH, HEIGHT),
            0.0,
            BLACK.with_alpha(0.5 * t),
        );
        let d = DIALOG;
        list.push_opacity(clamp01(t * 1.4));
        list.push_transform(
            if self.calm() { 1.0 } else { 0.94 + 0.06 * t },
            d.cx(),
            d.cy(),
            0.0,
            0.0,
        );
        list.shadow(
            Rect::new(d.x, d.y + 24.0, d.w, d.h),
            34.0,
            60.0,
            BLACK.with_alpha(0.55),
        );
        list.glass(glass, d, 34.0, WHITE);
        list.rounded_rect(d, 34.0, mix(COAL, PANEL, 0.7).with_alpha(0.8));
        list.bordered_rect(d, 34.0, CLEAR, 1.5, INK.with_alpha(0.22));
        let live = self.live_lines();
        text(
            list,
            &fonts.display,
            "Complete the purchase?",
            d.x + 56.0,
            d.y + 88.0,
            42.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = if live == 1 {
            String::from("One title joins your library.")
        } else {
            format!("{} titles join your library.", live)
        };
        text(
            list,
            &fonts.regular,
            &words,
            d.x + 56.0,
            d.y + 140.0,
            26.0,
            INK.with_alpha(0.8),
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(d.x + 56.0, d.y + 172.0, d.w - 112.0, 1.5),
            0.0,
            INK.with_alpha(0.14),
        );
        text(
            list,
            &fonts.semibold,
            "TOTAL",
            d.x + 56.0,
            d.y + 226.0,
            17.0,
            INK.with_alpha(0.6),
            Align::Left,
            3.5,
        );
        self.amount(
            list,
            self.subtotal(),
            d.x + d.w - 56.0,
            d.y + 232.0,
            40.0,
            INK,
            true,
            ALL_LAYERS as u32,
        );
        // Two choices and one highlight that slides between them. It opens
        // on Cancel: spending is never the default.
        let cancel = Rect::new(d.x + 56.0, d.y + 284.0, 292.0, 68.0);
        let buy = Rect::new(d.x + 372.0, d.y + 284.0, 292.0, 68.0);
        let position = self.dialog_position.value;
        let mut pill = mix_rect(cancel, buy, position);
        pill.x += shake(self.dialog_nudge.value, self.clock, 10.0, 9.0);
        list.bordered_rect(
            cancel,
            34.0,
            INK.with_alpha(0.05),
            1.5,
            INK.with_alpha(0.22),
        );
        list.bordered_rect(
            buy,
            34.0,
            ACCENT.with_alpha(0.08),
            1.5,
            ACCENT.with_alpha(0.6),
        );
        list.rounded_rect(pill, 34.0, mix(INK, ACCENT, position));
        text(
            list,
            &fonts.semibold,
            "Cancel",
            cancel.cx(),
            centred(cancel.cy(), 26.0),
            26.0,
            mix(COAL, INK.with_alpha(0.9), position),
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "Buy now",
            buy.cx(),
            centred(buy.cy(), 26.0),
            26.0,
            mix(ACCENT, ON_ACCENT, position),
            Align::Center,
            0.0,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    /// "Purchase complete": a frosted pill that drops in under the top edge,
    /// with a check mark that draws itself.
    fn draw_toast(&self, list: &DrawList, glass: u32) {
        let t = self.toast.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let words = if self.toast_count == 1 {
            String::from("One title added to your library")
        } else {
            format!("{} titles added to your library", self.toast_count)
        };
        let w: f32 = 600.0;
        let pill = Rect::new(
            960.0 - w * 0.5,
            34.0 - (if self.calm() { 0.0 } else { 110.0 * (1.0 - t) }),
            w,
            84.0,
        );
        list.push_opacity(clamp01(t * 1.3));
        list.shadow(
            Rect::new(pill.x, pill.y + 14.0, pill.w, pill.h),
            42.0,
            36.0,
            BLACK.with_alpha(0.5),
        );
        list.glass(glass, pill, 42.0, WHITE);
        list.rounded_rect(pill, 42.0, mix(COAL, PANEL, 0.7).with_alpha(0.8));
        list.bordered_rect(pill, 42.0, CLEAR, 1.5, OWNED.with_alpha(0.5));
        let cx = pill.x + 46.0;
        let cy = pill.cy();
        list.circle(cx, cy, 22.0, OWNED);
        let stroke = clamp01(self.toast_age / 0.3);
        let first = clamp01(stroke / 0.4);
        let second = clamp01((stroke - 0.4) / 0.6);
        list.line(
            cx - 9.5,
            cy + 0.5,
            cx - 9.5 + 6.5 * first,
            cy + 0.5 + 6.5 * first,
            3.6,
            COAL,
        );
        if second > 0.0 {
            list.line(
                cx - 3.0,
                cy + 7.0,
                cx - 3.0 + 12.5 * second,
                cy + 7.0 - 13.5 * second,
                3.6,
                COAL,
            );
        }
        text(
            list,
            &fonts.semibold,
            "Purchase complete",
            pill.x + 86.0,
            cy - 4.0,
            26.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &words,
            pill.x + 86.0,
            cy + 24.0,
            20.0,
            INK.with_alpha(0.66),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// The hint row of one layer: 0 home, 1 product page, 2 cart, 3 dialog.
    fn draw_hints(&self, list: &DrawList, layer: i32, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        list.push_opacity(alpha);
        if layer == 0 {
            let confirm = if self.zone == Zone::Chips {
                "Browse"
            } else {
                "Details"
            };
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: confirm,
                    ..Hint::default()
                },
                Hint {
                    button: Button::Square,
                    label: "Cart",
                    ..Hint::default()
                },
                Hint {
                    button: Button::L2,
                    label: "Filter",
                    second: Button::R2,
                },
            ];
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                3,
                RIGHT,
                true,
                HintLayout::default(),
            );
        } else if layer == 1 {
            let confirm = if self.page_focus == PageFocus::Shots {
                "Look"
            } else if self.page_focus == PageFocus::Wishlist {
                "Wishlist"
            } else {
                "Add to cart"
            };
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: confirm,
                    ..Hint::default()
                },
                Hint {
                    button: Button::Square,
                    label: "Cart",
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
                3,
                RIGHT,
                true,
                HintLayout::default(),
            );
        } else if layer == 2 {
            // Only what works from where the focus is: Triangle on a line,
            // Cross on the button, and nothing but Close in an empty cart.
            let live = self.live_lines();
            let on_line = [
                Hint {
                    button: Button::Triangle,
                    label: "Remove",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Checkout",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Close",
                    ..Hint::default()
                },
            ];
            let on_button = [
                Hint {
                    button: Button::Cross,
                    label: "Checkout",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Close",
                    ..Hint::default()
                },
            ];
            if self.drawer_focus < live {
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &on_line,
                    3,
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            } else {
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &on_button[(if live > 0 { 0 } else { 1 }) as usize..],
                    if live > 0 { 2 } else { 1 },
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            }
        } else {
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

impl Concept for Store {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "store",
            name: "Storefront",
            tagline: "A shop window: featured banner, product pages, a cart and a checkout",
            source: "src/concepts/store.rs",
            sounds: SoundSet::Glass,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.dialog_open = false;
        self.drawer_open = false;
        self.page_open = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        // The topmost layer takes the input; the layers under it only animate.
        if self.dialog_open {
            self.update_dialog(input, feedback);
        } else if self.drawer_open {
            self.update_drawer(input, feedback);
        } else if self.page_open {
            self.update_page(input, feedback);
        } else {
            self.update_home(input, feedback);
        }
        self.animate(dt, feedback);
    }

    fn draw(&self, frame: &mut Frame) {
        // The backdrop stays charcoal; only its undertone and one soft light
        // behind the banner take the featured title's colours.
        let away = clamp01(self.scroll.value / (CHIPS_Y - STICK_Y));
        frame.backdrop.mode = BackdropMode::Gradient;
        frame.backdrop.colors[0] = self.palette[0].value(1.0);
        frame.backdrop.colors[1] = self.palette[1].value(1.0);
        frame.backdrop.colors[2] = self.palette[2].value(1.0);
        frame.backdrop.params[0] = 0.72;
        frame.backdrop.params[1] = 0.3 - 0.25 * away;
        frame.backdrop.params[2] = 0.26 - 0.12 * away;
        frame.backdrop.time = self.clock;
        let page = self.page.value;
        let drawer = self.drawer.value;
        let dialog = self.dialog.value;
        // Anything opened over the home page pushes it back a little.
        let scene = &frame.scene;
        scene.push_transform(
            1.0 - 0.03 * page.max(0.6 * drawer) * self.travel(),
            960.0,
            540.0,
            0.0,
            0.0,
        );
        self.draw_top_bar(scene);
        scene.push_clip(Rect::new(0.0, PAGE_TOP, WIDTH, HEIGHT - PAGE_TOP));
        self.draw_banner(scene);
        self.draw_grid(scene);
        self.draw_chips(scene);
        scene.pop_clip();
        scene.pop_transform();
        // Each layer has its own hint row in the same corner. A row leaves
        // during the first third of the next layer's arrival and that layer's
        // row comes in afterwards, so two rows are never legible at once.
        let leaving = |above: f32| -> f32 { 1.0 - clamp01(above * 3.0) };
        let arriving = |value: f32| -> f32 { clamp01((value - 0.4) / 0.6) };
        self.draw_hints(
            scene,
            0,
            stagger(self.age, 10, 0.07, 0.5) * leaving(page.max(drawer)),
        );
        let overlay = &frame.overlay;
        frame.glass = page > 0.004 || drawer > 0.004 || dialog > 0.004 || self.toast.value > 0.01;
        self.draw_page(overlay, frame.glass_texture);
        self.draw_drawer(overlay, frame.glass_texture);
        // The counter lives above the page and the drawer: a flight must be
        // able to land in it from either.
        self.draw_cart_counter(overlay);
        self.draw_dialog(overlay, frame.glass_texture);
        self.draw_flight(overlay);
        self.draw_toast(overlay, frame.glass_texture);
        self.draw_hints(overlay, 1, arriving(page) * leaving(drawer));
        self.draw_hints(overlay, 2, arriving(drawer) * leaving(dialog));
        self.draw_hints(overlay, 3, arriving(dialog));
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_store(context: &Context) -> Box<dyn Concept> {
    Box::new(Store::new(context))
}
