// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Trophy Room": an achievements screen with ceremony.
//!
//! The screen every game needs, built as a dark display cabinet: a summary of
//! one game on the left, its achievements as a scrolling list of medals on the
//! right. The subject is reward, so the work went into three things: metal
//! that looks like metal, numbers that count, and an unlock that is an event.
//! What makes it feel finished:
//!
//!   - a medal is an object, not an icon: a rim and a face lit from above, a
//!     groove lit the other way, an embossed emblem and specular streaks whose
//!     length follows the chord of the face, so they can travel across it;
//!   - the focused medal grows and its streak moves, as if it were tilted to
//!     catch the light; in the detail sheet the medal turns: its width and its
//!     streak follow the same angle, and the narrowed disc is a true ellipse
//!     built from polygon bands with anti-aliased edges;
//!   - one highlight glides between the rows and takes the colour of the
//!     focused tier; rows are keyed by achievement, so a new sort makes them
//!     travel to their places and a new filter re-flows them with a stagger;
//!   - Triangle earns the focused achievement: a toast with a shine sweep, a
//!     burst of sparks, the row regains its colour, and the ring, the tier
//!     counter, the points and the level bar all count up to the new state;
//!   - every number that changes is set in fixed-width cells, so it counts
//!     without jittering; the unlock fanfare climbs in pitch as the cabinet
//!     fills, and a hidden achievement uncovers its name a beat later.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Spring, Timer, back_out, clamp01, cubic_out, lerp, ping, smoothstep, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::confetti::Confetti;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, paragraph, text, upper};
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, Scroller, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::{PI, TAU};

/// warm white: all text
const INK: Color = Color::rgb(0xf6eee2, 1.0);
/// hairlines, the ring, the one accent
const GOLD: Color = Color::rgb(0xe6bd6a, 1.0);
/// highlights on gold
const GOLD_PALE: Color = Color::rgb(0xffe9b8, 1.0);
/// the cabinet's darkness
const VOID: Color = Color::rgb(0x080706, 1.0);
/// the recess the list sits in
const CASE_TOP: Color = Color::rgb(0x0f0c0a, 1.0);
const CASE_LOW: Color = Color::rgb(0x080706, 1.0);
/// a row's panel, lit from above
const ROW_TOP: Color = Color::rgb(0x221c16, 1.0);
const ROW_LOW: Color = Color::rgb(0x16120e, 1.0);
/// the spotlights
const SPOT: Color = Color::rgb(0xffc98a, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
const WHITE: Color = Color::rgb(0xffffff, 1.0);
const MARGIN: f32 = 96.0;
/// the summary column, about 34 %
const LEFT_WIDTH: f32 = 588.0;
/// the recess the list sits in
const CASE_X: f32 = 716.0;
const CASE_WIDTH: f32 = 1108.0;
const CASE_RADIUS: f32 = 22.0;
/// the rows inside it
const LIST_X: f32 = 732.0;
const LIST_WIDTH: f32 = 1056.0;
/// the recess is the list's clipped viewport
const LIST_TOP: f32 = 184.0;
const LIST_HEIGHT: f32 = 784.0;
/// room for the lifted first row inside the clip
const LIST_PAD: f32 = 10.0;
const ROW_HEIGHT: f32 = 116.0;
const ROW_PITCH: f32 = 128.0;
const ROW_RADIUS: f32 = 18.0;
/// a row medal's radius at rest
const MEDAL: f32 = 36.0;
const TAB_Y: f32 = 68.0;
const TAB_HEIGHT: f32 = 48.0;
const RING_X: f32 = MARGIN + LEFT_WIDTH * 0.5;
const RING_Y: f32 = 476.0;
const RING_RADIUS: f32 = 142.0;
const TOAST_WIDTH: f32 = 540.0;
const TOAST_HEIGHT: f32 = 112.0;
/// seconds a toast stays
const TOAST_HOLD: f32 = 3.4;
/// an earned row leaves the "Locked" list after this
const REFLOW_DELAY: f32 = 1.6;
/// a hidden name uncovers a beat after the fanfare
const REVEAL_DELAY: f32 = 0.45;
const TWO_PI: f32 = TAU;
/// The cosine and the sine of the lean are below, for constants.
/// The specular streak leans like a "/" (clockwise from 12 o'clock) and moves
/// along its own normal.
const STREAK_ANGLE: f32 = 0.56;
const STREAK_NX: f32 = 0.847_255_1;
const STREAK_NY: f32 = 0.531_186_2;
static TECHNIQUES: [&str; 8] = [
    "Medals built from gradients: rim, reversed groove, face, embossed emblem, light streaks",
    "A specular streak that moves with focus and time, so the metal seems to catch the light",
    "A turning medal: an ellipse from polygon bands, its edges redrawn as anti-aliased lines",
    "An opaque recess behind the list, so its edge fades match whatever the backdrop does",
    "Rows keyed by achievement: position springs make a new sort travel and a filter re-flow",
    "Unlock ceremony: glass toast with a clipped shine sweep, sparks with gravity, confetti",
    "Tabular numerals drawn in fixed cells so counting numbers never jitter",
    "Fanfare pitch climbs with completion; hidden names uncover with their own cue",
];
static TOUR: [TourStep; 16] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpNext),
        nav: Direction::None,
        capture: "cabinet",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "unlock",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "earned",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "detail",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.6,
        press: 0,
        nav: Direction::None,
        capture: "rarest",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
];
const EMBER: i32 = 0;
const SILVER: i32 = 1;
const GOLD_TIER: i32 = 2;
const PRISM: i32 = 3;
const TIERS: i32 = 4;
static TIER_NAMES: [&str; 4] = ["Ember", "Silver", "Gold", "Prism"];
static TIER_POINTS: [i32; 4] = [10, 25, 50, 150];
const POINTS_PER_LEVEL: i32 = 100;
/// The six tones a medal is painted with.
#[derive(Clone, Copy, Default)]
struct Metal {
    /// where the light lands
    light: Color,
    mid: Color,
    dark: Color,
    /// engraved lines, the emblem's shadow
    deep: Color,
    face_top: Color,
    face_low: Color,
}

static METALS: [Metal; 4] = [
    Metal {
        light: Color::rgb(0xffd0a8, 1.0),
        mid: Color::rgb(0xdd7b3f, 1.0),
        dark: Color::rgb(0x8a3c17, 1.0),
        deep: Color::rgb(0x3a1507, 1.0),
        face_top: Color::rgb(0xf0a068, 1.0),
        face_low: Color::rgb(0xa9501f, 1.0),
    },
    Metal {
        light: Color::rgb(0xffffff, 1.0),
        mid: Color::rgb(0xb7c2d0, 1.0),
        dark: Color::rgb(0x5b6676, 1.0),
        deep: Color::rgb(0x222933, 1.0),
        face_top: Color::rgb(0xdfe6ee, 1.0),
        face_low: Color::rgb(0x8793a3, 1.0),
    },
    Metal {
        light: Color::rgb(0xfff4c2, 1.0),
        mid: Color::rgb(0xedbb40, 1.0),
        dark: Color::rgb(0x8f5f10, 1.0),
        deep: Color::rgb(0x3d2604, 1.0),
        face_top: Color::rgb(0xf8d873, 1.0),
        face_low: Color::rgb(0xb98220, 1.0),
    },
    Metal {
        light: Color::rgb(0xffffff, 1.0),
        mid: Color::rgb(0xbfe4ff, 1.0),
        dark: Color::rgb(0x6f5fd0, 1.0),
        deep: Color::rgb(0x261c58, 1.0),
        face_top: Color::rgb(0xc4f4ff, 1.0),
        face_low: Color::rgb(0xc9a0ff, 1.0),
    },
];
/// The light a medal throws: the highlight and the glows take it.
static TIER_GLOW: [Color; 4] = [
    Color::rgb(0xff8a4c, 1.0),
    Color::rgb(0xcfe0ff, 1.0),
    Color::rgb(0xffd05a, 1.0),
    Color::rgb(0xb9a6ff, 1.0),
];
#[derive(Clone, Copy, Default)]
struct Entry {
    name: &'static str,
    text: &'static str,
    /// how to earn it (shown while locked)
    hint: &'static str,
    tier: i32,
    /// per cent of players
    rarity: f32,
    /// name and text stay secret until earned
    hidden: bool,
    /// null: not earned yet
    date: &'static str,
    /// sort key of the date
    day: i32,
    /// progress, for the locked ones
    have: i32,
    need: i32,
}

/// One invented game ("Ember and Ash": two rival smiths, one forge, one
/// prophecy) with 28 invented achievements, 17 of them earned.
static ENTRIES: [Entry; 28] = [
    Entry {
        name: "First Spark",
        text: "Light the forge for the first time.",
        hint: "",
        tier: EMBER,
        rarity: 96.2,
        hidden: false,
        date: "2 Feb 2026",
        day: 33,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Apprentice Marks",
        text: "Finish your first blade without cracking it.",
        hint: "",
        tier: EMBER,
        rarity: 88.4,
        hidden: false,
        date: "2 Feb 2026",
        day: 33,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Bellows Lungs",
        text: "Keep the fire at white heat for a full minute.",
        hint: "",
        tier: EMBER,
        rarity: 71.0,
        hidden: false,
        date: "3 Feb 2026",
        day: 34,
        have: 1,
        need: 1,
    },
    Entry {
        name: "A City of Customers",
        text: "Fill ten orders from the market square.",
        hint: "",
        tier: EMBER,
        rarity: 64.5,
        hidden: false,
        date: "5 Feb 2026",
        day: 36,
        have: 10,
        need: 10,
    },
    Entry {
        name: "Shared Anvil",
        text: "Finish a piece your rival started.",
        hint: "",
        tier: SILVER,
        rarity: 52.3,
        hidden: false,
        date: "8 Feb 2026",
        day: 39,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Quench",
        text: "Temper five blades in a row without a warp.",
        hint: "",
        tier: EMBER,
        rarity: 47.9,
        hidden: false,
        date: "9 Feb 2026",
        day: 40,
        have: 5,
        need: 5,
    },
    Entry {
        name: "Ore Whisperer",
        text: "Find a seam in every district of the old quarry.",
        hint: "",
        tier: EMBER,
        rarity: 41.2,
        hidden: false,
        date: "14 Feb 2026",
        day: 45,
        have: 6,
        need: 6,
    },
    Entry {
        name: "Night Shift",
        text: "Work the forge from dusk until the morning bell.",
        hint: "",
        tier: EMBER,
        rarity: 38.6,
        hidden: false,
        date: "15 Feb 2026",
        day: 46,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Folded Thirty Times",
        text: "Forge a blade with thirty layers.",
        hint: "",
        tier: SILVER,
        rarity: 29.4,
        hidden: false,
        date: "21 Feb 2026",
        day: 52,
        have: 30,
        need: 30,
    },
    Entry {
        name: "The First Verse",
        text: "Hear the opening line of the prophecy.",
        hint: "",
        tier: SILVER,
        rarity: 58.8,
        hidden: true,
        date: "22 Feb 2026",
        day: 53,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Guild Colours",
        text: "Be admitted to the Hammerwrights' Guild.",
        hint: "",
        tier: EMBER,
        rarity: 44.0,
        hidden: false,
        date: "27 Feb 2026",
        day: 58,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Truce at the Trough",
        text: "Share a meal with your rival.",
        hint: "",
        tier: SILVER,
        rarity: 26.7,
        hidden: false,
        date: "3 Mar 2026",
        day: 62,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Heirloom",
        text: "Reforge the broken sword of the founders.",
        hint: "",
        tier: GOLD_TIER,
        rarity: 17.3,
        hidden: false,
        date: "9 Mar 2026",
        day: 68,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Soot and Starlight",
        text: "Watch the comet from the chimney roof.",
        hint: "",
        tier: EMBER,
        rarity: 33.1,
        hidden: false,
        date: "10 Mar 2026",
        day: 69,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Master's Stamp",
        text: "Earn the right to sign your own work.",
        hint: "",
        tier: GOLD_TIER,
        rarity: 12.8,
        hidden: false,
        date: "18 Mar 2026",
        day: 77,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Two Hammers, One Song",
        text: "Forge a whole piece in rhythm with your rival.",
        hint: "",
        tier: SILVER,
        rarity: 8.4,
        hidden: true,
        date: "24 Mar 2026",
        day: 83,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Ash to Ash",
        text: "Rebuild the forge after the great fire.",
        hint: "",
        tier: EMBER,
        rarity: 35.9,
        hidden: false,
        date: "29 Mar 2026",
        day: 88,
        have: 1,
        need: 1,
    },
    Entry {
        name: "Thousand Strikes",
        text: "Land one thousand hammer blows.",
        hint: "Every blow on hot metal counts, in the story and in the free forge.",
        tier: EMBER,
        rarity: 31.5,
        hidden: false,
        date: "",
        day: 0,
        have: 742,
        need: 1000,
    },
    Entry {
        name: "Collector of Edges",
        text: "Forge one of every blade pattern.",
        hint: "New patterns are sold by the travelling tinker and hidden in the quarry.",
        tier: EMBER,
        rarity: 14.2,
        hidden: false,
        date: "",
        day: 0,
        have: 23,
        need: 36,
    },
    Entry {
        name: "No Wasted Iron",
        text: "Finish every chapter without scrapping a piece.",
        hint: "Replay a chapter from the ledger; a piece saved at the last heat still counts.",
        tier: SILVER,
        rarity: 6.1,
        hidden: false,
        date: "",
        day: 0,
        have: 3,
        need: 7,
    },
    Entry {
        name: "Patron of the Square",
        text: "Fill one hundred orders from the market square.",
        hint: "Orders refresh every morning bell. Rush orders count twice.",
        tier: EMBER,
        rarity: 21.7,
        hidden: false,
        date: "",
        day: 0,
        have: 37,
        need: 100,
    },
    Entry {
        name: "Cold Iron",
        text: "Refuse the prophecy when it is offered.",
        hint: "A choice late in the story. Listen to the whole offer before you answer.",
        tier: GOLD_TIER,
        rarity: 4.2,
        hidden: true,
        date: "",
        day: 0,
        have: 0,
        need: 1,
    },
    Entry {
        name: "Rival's Respect",
        text: "Win all five forge duels.",
        hint: "Duels open at the guild hall once you carry the master's stamp.",
        tier: SILVER,
        rarity: 9.6,
        hidden: false,
        date: "",
        day: 0,
        have: 2,
        need: 5,
    },
    Entry {
        name: "Song of the Seam",
        text: "Collect every miner's verse.",
        hint: "Miners hum near a seam they have not shown you yet. Follow the sound.",
        tier: EMBER,
        rarity: 18.9,
        hidden: false,
        date: "",
        day: 0,
        have: 11,
        need: 24,
    },
    Entry {
        name: "The Last Verse",
        text: "Hear the prophecy to its end.",
        hint: "The story will bring you here if you let it.",
        tier: GOLD_TIER,
        rarity: 7.7,
        hidden: true,
        date: "",
        day: 0,
        have: 0,
        need: 1,
    },
    Entry {
        name: "What the Ash Remembers",
        text: "Find the letter under the hearthstone.",
        hint: "Something in the forge was never meant to burn. Look when the fire is out.",
        tier: SILVER,
        rarity: 3.4,
        hidden: true,
        date: "",
        day: 0,
        have: 0,
        need: 1,
    },
    Entry {
        name: "Unbroken",
        text: "Finish the story without a single cracked blade.",
        hint: "Slow heats and patient quenches. The ledger marks every crack.",
        tier: GOLD_TIER,
        rarity: 1.9,
        hidden: false,
        date: "",
        day: 0,
        have: 0,
        need: 1,
    },
    Entry {
        name: "The Prism Blade",
        text: "Forge the blade of the prophecy from all seven ores.",
        hint: "Two ores remain: one under the lighthouse, one the rival keeps.",
        tier: PRISM,
        rarity: 0.8,
        hidden: false,
        date: "",
        day: 0,
        have: 5,
        need: 7,
    },
];
const COUNT: i32 = ENTRIES.len() as i32;
const HIDDEN_NAME: &str = "Hidden achievement";
const HIDDEN_TEXT: &str = "Keep playing to uncover this one.";
const ALL: i32 = 0;
const UNLOCKED: i32 = 1;
const LOCKED: i32 = 2;
/// + tier
const FIRST_TIER: i32 = 3;
const FILTERS: i32 = 7;
static FILTER_NAMES: [&str; 7] = [
    "All", "Unlocked", "Locked", "Ember", "Silver", "Gold", "Prism",
];
static FILTER_NOUNS: [&str; 7] = [
    "achievements",
    "earned",
    "still to earn",
    "in the Ember tier",
    "in the Silver tier",
    "in the Gold tier",
    "in the Prism tier",
];
const RECENT: i32 = 0;
const RARITY: i32 = 1;
const BY_TIER: i32 = 2;
const SORTS: i32 = 3;
static SORT_NAMES: [&str; 3] = ["Recent", "Rarity", "Tier"];
#[derive(Clone, Copy, Default)]
struct RarityClass {
    /// per cent
    below: f32,
    name: &'static str,
    colour: u32,
}

static RARITIES: [RarityClass; 5] = [
    RarityClass {
        below: 1.5,
        name: "Mythic",
        colour: 0xff8fb0,
    },
    RarityClass {
        below: 5.0,
        name: "Scarce",
        colour: 0xc9a2ff,
    },
    RarityClass {
        below: 15.0,
        name: "Rare",
        colour: 0x7fc4ff,
    },
    RarityClass {
        below: 40.0,
        name: "Uncommon",
        colour: 0x8fe0b0,
    },
    RarityClass {
        below: 1000.0,
        name: "Common",
        colour: 0xb8b0a4,
    },
];
fn rarity_class(percent: f32) -> RarityClass {
    for &entry in &RARITIES {
        if percent < entry.below {
            return entry;
        }
    }
    RARITIES[4]
}

/// Takes the colour out of a metal: the locked medals are pewter, a little dim
/// and a little cold, but keep the modelling so they still read as objects.
fn toned(c: Color, lit: f32) -> Color {
    let l = 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
    let pewter = Color::new(l * 0.58 + 0.03, l * 0.58 + 0.03, l * 0.63 + 0.04, c.a);
    mix(pewter, c, lit)
}

/// A hairline that fades out toward both ends: two gradients meeting in the
/// middle. Fine gold lines organise the cabinet without boxing it in.
fn hairline_h(list: &DrawList, x: f32, y: f32, w: f32, c: Color) {
    list.gradient_rect_h(Rect::new(x, y, w * 0.5, 1.5), 0.0, c.with_alpha(0.0), c);
    list.gradient_rect_h(
        Rect::new(x + w * 0.5, y, w * 0.5, 1.5),
        0.0,
        c,
        c.with_alpha(0.0),
    );
}

/// One line of text whose digits all take the width of a zero. A proportional
/// face can then show a number that counts without the line shifting about.
fn tabular(
    list: &DrawList,
    font: &FontRef,
    value: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    let cell = font.measure("0", size, 0.0);
    let mut width: f32 = 0.0;
    for c in value.chars() {
        width += if c.is_ascii_digit() {
            cell
        } else {
            font.measure(c.encode_utf8(&mut [0; 4]), size, 0.0)
        };
    }
    let mut cursor = x;
    if align == Align::Right {
        cursor = x - width;
    } else if align == Align::Center {
        cursor = x - width * 0.5;
    }
    for c in value.chars() {
        let mut bytes = [0; 4];
        let one = c.encode_utf8(&mut bytes);
        if c.is_ascii_digit() {
            text(
                list,
                font,
                one,
                cursor + cell * 0.5,
                baseline,
                size,
                color,
                Align::Center,
                0.0,
            );
            cursor += cell;
        } else {
            cursor += text(
                list,
                font,
                one,
                cursor,
                baseline,
                size,
                color,
                Align::Left,
                0.0,
            );
        }
    }
    width
}

/// A padlock from three shapes: body, shackle (half an arc) and keyhole.
fn draw_lock(list: &DrawList, cx: f32, cy: f32, size: f32, metal: Color, hole: Color) {
    list.arc(
        cx,
        cy - size * 0.06,
        size * 0.27,
        size * 0.1,
        -core::f32::consts::FRAC_PI_2,
        core::f32::consts::PI,
        metal,
        false,
    );
    list.rounded_rect(
        Rect::new(cx - size * 0.36, cy - size * 0.08, size * 0.72, size * 0.52),
        size * 0.1,
        metal,
    );
    list.circle(cx, cy + size * 0.17, size * 0.08, hole);
}

fn draw_check(list: &DrawList, cx: f32, cy: f32, size: f32, color: Color) {
    list.line(
        cx - size * 0.5,
        cy,
        cx - size * 0.12,
        cy + size * 0.38,
        size * 0.22,
        color,
    );
    list.line(
        cx - size * 0.12,
        cy + size * 0.38,
        cx + size * 0.5,
        cy - size * 0.4,
        size * 0.22,
        color,
    );
}

/// The kit draws circles, not ellipses, and a transform scales both axes
/// alike. A medal seen at an angle therefore gets its own shape: a stack of
/// polygon bands (thin near the poles, where the outline bends fastest), each
/// in the gradient's colour for its height. Polygon edges are not anti-aliased,
/// so every band's two outer edges are drawn again as lines, which are.
fn ellipse(list: &DrawList, cx: f32, cy: f32, a: f32, b: f32, top: Color, low: Color) {
    const BANDS: i32 = 30;
    let mut xs: [f32; 31] = [0.0; 31];
    let mut ys: [f32; 31] = [0.0; 31];
    for i in 0..=BANDS {
        let angle = PI * i as f32 / BANDS as f32;
        xs[i as usize] = a * angle.sin();
        ys[i as usize] = -b * angle.cos();
    }
    let shade = |i: i32| -> Color {
        mix(
            top,
            low,
            ((ys[i as usize] + ys[(i + 1) as usize]) * 0.5 + b) / (2.0 * b),
        )
    };
    for i in 0..BANDS {
        if i == 0 {
            let xy = [
                cx,
                cy + ys[0],
                cx + xs[1],
                cy + ys[1],
                cx - xs[1],
                cy + ys[1],
            ];
            list.polygon(&xy, 3, shade(i));
        } else if i == BANDS - 1 {
            let xy = [
                cx - xs[i as usize],
                cy + ys[i as usize],
                cx + xs[i as usize],
                cy + ys[i as usize],
                cx,
                cy + ys[(i + 1) as usize],
            ];
            list.polygon(&xy, 3, shade(i));
        } else {
            let xy = [
                cx - xs[i as usize],
                cy + ys[i as usize],
                cx + xs[i as usize],
                cy + ys[i as usize],
                cx + xs[(i + 1) as usize],
                cy + ys[(i + 1) as usize],
                cx - xs[(i + 1) as usize],
                cy + ys[(i + 1) as usize],
            ];
            list.polygon(&xy, 4, shade(i));
        }
    }
    for i in 0..BANDS {
        let c = shade(i);
        list.line(
            cx + xs[i as usize],
            cy + ys[i as usize],
            cx + xs[(i + 1) as usize],
            cy + ys[(i + 1) as usize],
            2.0,
            c,
        );
        list.line(
            cx - xs[i as usize],
            cy + ys[i as usize],
            cx - xs[(i + 1) as usize],
            cy + ys[(i + 1) as usize],
            2.0,
            c,
        );
    }
}

/// The outline of an ellipse, from short lines. The colour must be opaque:
/// the round caps overlap at every joint.
fn ellipse_ring(list: &DrawList, cx: f32, cy: f32, a: f32, b: f32, thickness: f32, color: Color) {
    const SEGMENTS: i32 = 56;
    let mut px: f32 = 0.0;
    let mut py = -b;
    for i in 1..=SEGMENTS {
        let angle = TWO_PI * i as f32 / SEGMENTS as f32;
        let x = a * angle.sin();
        let y = -b * angle.cos();
        list.line(cx + px, cy + py, cx + x, cy + y, thickness, color);
        px = x;
        py = y;
    }
}

fn draw_bar(list: &DrawList, bar: Rect, fraction: f32, top: Color, low: Color) {
    list.rounded_rect(bar, bar.h * 0.5, WHITE.with_alpha(0.12));
    if fraction > 0.0 {
        list.gradient_rect(
            Rect::new(bar.x, bar.y, bar.h.max(bar.w * clamp01(fraction)), bar.h),
            bar.h * 0.5,
            top,
            low,
        );
    }
}

/// How a medal is shown.
#[derive(Clone, Copy)]
struct MedalLook {
    tier: i32,
    /// 0 pewter (locked) .. 1 full colour
    lit: f32,
    /// where the streak sits across the face, -1 .. 1
    sheen: f32,
    /// width factor: the medal turned a little away
    squash: f32,
    /// 1: a question mark instead of the emblem
    secret: f32,
    /// 1: the padlock badge
    lock: f32,
}

impl MedalLook {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        tier: EMBER,
        lit: 1.0,
        sheen: -0.4,
        squash: 1.0,
        secret: 0.0,
        lock: 0.0,
    };
}

impl Default for MedalLook {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One spark of an unlock burst.
#[derive(Clone, Copy, Default)]
struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    size: f32,
    color: Color,
}

/// What changes about one achievement while the screen runs.
#[derive(Clone, Copy, Default)]
struct Row {
    unlocked: bool,
    /// earned in this session
    today: bool,
    /// recency: higher is newer
    order: i32,
    /// part of the current filter
    present: bool,
    /// its place in the list
    slot: i32,
    /// stagger: seconds before it starts toward its slot
    delay: f32,
    reveal_wait: f32,
    /// list coordinates (before scrolling)
    y: Spring,
    alpha: Spring,
    /// colour of the medal and brightness of the row
    lit: Spring,
    focus: Spring,
    /// 0: "Hidden achievement", 1: the real name
    reveal: Spring,
    flash: Pulse,
}

impl Row {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        unlocked: false,
        today: false,
        order: 0,
        present: false,
        slot: 0,
        delay: 0.0,
        reveal_wait: 0.0,
        y: Spring::DEFAULT,
        alpha: Spring::DEFAULT,
        lit: Spring::DEFAULT,
        focus: Spring::DEFAULT,
        reveal: Spring::DEFAULT,
        flash: Pulse::DEFAULT,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Reflow {
    /// new set: stagger, newcomers slide in, the focus returns to the top
    #[default]
    Filter,
    /// same set, new order: rows travel, the focus stays on its achievement
    Sort,
    /// an earned row leaves the "Locked" list: the focus keeps its place
    Shrink,
}

struct Trophies {
    context: Context,
    /// the catalogue title these achievements belong to
    game: usize,
    rows: [Row; COUNT as usize],
    /// the achievements the filter shows, in sort order
    view: Vec<i32>,
    filter: i32,
    sort: i32,
    previous_sort: i32,
    /// a slot in view_
    focus: i32,
    /// unlocks in this session
    earned_now: i32,
    reflow_in: f32,
    /// Totals, recomputed when something is earned.
    unlocked: i32,
    points_now: i32,
    points_all: i32,
    level: i32,
    tier_unlocked: [i32; TIERS as usize],
    tier_total: [i32; TIERS as usize],
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    tabs: [Rect; FILTERS as usize],
    tabs_end: f32,
    tab_pill: SpringRect,
    tab_nudge: Pulse,
    tab_nudge_direction: f32,
    sort_fade: Timer,
    scroll: Scroller,
    /// list coordinates
    highlight: SpringRect,
    highlight_alpha: Spring,
    glow: SpringColor,
    /// a list end refused
    bump: Pulse,
    bump_direction: f32,
    /// Triangle refused
    shake: Pulse,
    /// The numbers the summary shows, chasing the totals above.
    ring: Spring,
    points: Spring,
    count: Spring,
    shown: Spring,
    level_fill: Spring,
    tier_pop: [Pulse; TIERS as usize],
    ring_flash: Pulse,
    level_pulse: Pulse,
    /// the achievement the toast announces
    toast: i32,
    toast_age: f32,
    toast_complete: bool,
    toast_in: Spring,
    sparks: Vec<Spark>,
    seed: u32,
    confetti: Confetti,
    detail_open: bool,
    detail_entry: i32,
    detail: Spring,
}

impl Trophies {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            game: 7,
            rows: [Row::DEFAULT; COUNT as usize],
            view: Vec::new(),
            filter: ALL,
            sort: RECENT,
            previous_sort: RECENT,
            focus: 0,
            earned_now: 0,
            reflow_in: 0.0,
            unlocked: 0,
            points_now: 0,
            points_all: 0,
            level: 0,
            tier_unlocked: [0; 4],
            tier_total: [0; 4],
            age: 0.0,
            clock: 0.0,
            tabs: [Rect::DEFAULT; 7],
            tabs_end: 0.0,
            tab_pill: SpringRect::default(),
            tab_nudge: Pulse::default(),
            tab_nudge_direction: 0.0,
            sort_fade: Timer::default(),
            scroll: Scroller::default(),
            highlight: SpringRect::default(),
            highlight_alpha: Spring::default(),
            glow: SpringColor::default(),
            bump: Pulse::default(),
            bump_direction: 0.0,
            shake: Pulse::default(),
            ring: Spring::default(),
            points: Spring::default(),
            count: Spring::default(),
            shown: Spring::default(),
            level_fill: Spring::default(),
            tier_pop: [Pulse::DEFAULT; TIERS as usize],
            ring_flash: Pulse::default(),
            level_pulse: Pulse::default(),
            toast: -1,
            toast_age: 0.0,
            toast_complete: false,
            toast_in: Spring::default(),
            sparks: Vec::new(),
            seed: 0x51f15e5d,
            confetti: Confetti::default(),
            detail_open: false,
            detail_entry: 0,
            detail: Spring::default(),
        };
        let items = context.catalog.items();
        for (i, item) in items.iter().enumerate() {
            if item.title == "Ember and Ash" {
                this.game = i;
            }
        }
        for i in 0..COUNT {
            let state = &mut this.rows[i as usize];
            state.unlocked = !ENTRIES[i as usize].date.is_empty();
            state.order = ENTRIES[i as usize].day;
            state.lit.snap(if state.unlocked { 1.0 } else { 0.0 });
            state
                .reveal
                .snap(if ENTRIES[i as usize].hidden && !state.unlocked {
                    0.0
                } else {
                    1.0
                });
        }
        this.recount();
        this.level = this.points_now / POINTS_PER_LEVEL;
        // The tabs never change, so their rectangles are measured once.
        let fonts = &context.fonts;
        let mut x = LIST_X + button_width(Button::L2, 34.0) + 18.0;
        for i in 0..FILTERS {
            let dot = if i >= FIRST_TIER { 24.0 } else { 0.0 };
            let w = 40.0 + dot + fonts.semibold.measure(FILTER_NAMES[i as usize], 24.0, 0.0);
            this.tabs[i as usize] = Rect::new(x, TAB_Y, w, TAB_HEIGHT);
            x += w + 4.0;
        }
        this.tabs_end = x + 14.0;
        this.rebuild(Reflow::Filter);
        this.settle_rows();
        this.highlight.snap(Self::slot_rect(0));
        this.tab_pill.snap(this.tabs[0]);
        this.glow.snap(this.focus_glow());
        this.ring.snap(this.fraction_done());
        this.points.snap(this.points_now as f32);
        this.count.snap(this.unlocked as f32);
        this.shown.snap(this.view.len() as f32);
        this.level_fill.snap(this.level_fraction());
        this
    }

    fn row(&self, index: i32) -> &Row {
        &self.rows[index as usize]
    }

    fn focused_entry(&self) -> i32 {
        if self.view.is_empty() {
            -1
        } else {
            self.view[self.focus as usize]
        }
    }

    fn progress(index: i32) -> f32 {
        let e = &ENTRIES[index as usize];
        if e.need > 0 {
            e.have as f32 / e.need as f32
        } else {
            0.0
        }
    }

    fn fraction_done(&self) -> f32 {
        self.unlocked as f32 / COUNT as f32
    }

    fn level_fraction(&self) -> f32 {
        (self.points_now % POINTS_PER_LEVEL) as f32 / POINTS_PER_LEVEL as f32
    }

    fn focus_glow(&self) -> Color {
        let index = self.focused_entry();
        if index < 0 {
            return GOLD;
        }
        // A locked medal throws no coloured light: its highlight stays gold.
        mix(
            GOLD,
            TIER_GLOW[ENTRIES[index as usize].tier as usize],
            if self.row(index).unlocked { 0.75 } else { 0.2 },
        )
    }

    fn matches(&self, index: i32) -> bool {
        match self.filter {
            ALL => true,
            UNLOCKED => self.row(index).unlocked,
            LOCKED => !self.row(index).unlocked,
            _ => ENTRIES[index as usize].tier == self.filter - FIRST_TIER,
        }
    }

    /// A slot's rectangle in list coordinates (before scrolling).
    fn slot_rect(slot: i32) -> Rect {
        Rect::new(0.0, slot as f32 * ROW_PITCH, LIST_WIDTH, ROW_HEIGHT)
    }

    /// List coordinates to the screen.
    fn on_screen(&self, list_y: f32) -> Rect {
        Rect::new(
            LIST_X,
            LIST_TOP + LIST_PAD + list_y - self.scroll.offset(),
            LIST_WIDTH,
            ROW_HEIGHT,
        )
    }

    fn recount(&mut self) {
        self.unlocked = 0;
        self.points_now = 0;
        self.points_all = 0;
        self.tier_unlocked.fill(0);
        self.tier_total.fill(0);
        for i in 0..COUNT {
            let tier = ENTRIES[i as usize].tier as usize;
            self.tier_total[tier] += 1;
            self.points_all += TIER_POINTS[tier];
            if self.row(i).unlocked {
                self.unlocked += 1;
                self.tier_unlocked[tier] += 1;
                self.points_now += TIER_POINTS[tier];
            }
        }
    }

    fn rebuild(&mut self, reason: Reflow) {
        let keep = self.focused_entry();
        self.view.clear();
        for i in 0..COUNT {
            if self.matches(i) {
                self.view.push(i);
            }
        }
        // stable_sort over ascending indices: ties keep the table's order.
        let mut order = core::mem::take(&mut self.view);
        crate::order_values(&mut order, |a: i32, b: i32| -> bool {
            let ra = self.row(a);
            let rb = self.row(b);
            match self.sort {
                RARITY => ENTRIES[a as usize].rarity < ENTRIES[b as usize].rarity,
                BY_TIER => {
                    if ENTRIES[a as usize].tier != ENTRIES[b as usize].tier {
                        return ENTRIES[a as usize].tier > ENTRIES[b as usize].tier;
                    }
                    ENTRIES[a as usize].rarity < ENTRIES[b as usize].rarity
                }
                _ => {
                    if ra.unlocked != rb.unlocked {
                        return ra.unlocked;
                    }
                    if ra.unlocked {
                        return ra.order > rb.order;
                    }
                    Self::progress(a) > Self::progress(b)
                }
            }
        });
        self.view = order;
        let count = self.view.len() as i32;
        let mut focus = if reason == Reflow::Shrink {
            self.focus
        } else {
            0
        };
        if reason == Reflow::Sort {
            for k in 0..count {
                if self.view[k as usize] == keep {
                    focus = k;
                }
            }
        }
        self.focus = focus.max(0).min((count - 1).max(0));
        let mut was = [false; 28];
        for i in 0..COUNT {
            was[i as usize] = self.rows[i as usize].present;
            self.rows[i as usize].present = false;
        }
        let reduced = self.context.settings.get().reduced_motion;
        // The stagger is a delay before each row leaves for its new slot: a
        // filter change ripples down the list, a sort starts almost together.
        let step = if reduced {
            0.0
        } else if reason == Reflow::Filter {
            0.035
        } else {
            0.012
        };
        for k in 0..count {
            let index = self.view[k as usize] as usize;

            self.rows[index].present = true;
            self.rows[index].slot = k;
            self.rows[index].delay = k.min(10) as f32 * step;
            if !was[index] || self.rows[index].alpha.value < 0.02 {
                // A newcomer has no old place to travel from: it rises into
                // its slot from just below.
                self.rows[index]
                    .y
                    .snap(k as f32 * ROW_PITCH + (if reduced { 0.0 } else { 34.0 }));
                self.rows[index].alpha.snap(0.0);
            }
        }
    }

    /// Puts every row where it belongs, with no travel (start-up and enter()).
    fn settle_rows(&mut self) {
        for r in &mut self.rows {
            r.delay = 0.0;
            r.y.snap(r.slot as f32 * ROW_PITCH);
            r.alpha.snap(if r.present { 1.0 } else { 0.0 });
        }
        self.scroll.position.snap(self.scroll.position.target);
    }

    fn refuse(&self, feedback: &mut Feedback) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
    }

    fn update_list(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let prev = input.is_pressed(Action::JumpPrev);
        let next = input.is_pressed(Action::JumpNext);
        if prev || next {
            let wanted = self.filter + (if next { 1 } else { -1 });
            if (0..FILTERS).contains(&wanted) {
                self.filter = wanted;
                self.reflow_in = 0.0;
                self.rebuild(Reflow::Filter);
                feedback.play(
                    Cue::Tab,
                    0.94 + 0.03 * wanted as f32,
                    pan_for_x(self.tabs[wanted as usize].cx()),
                    1.0,
                );
            } else {
                self.refuse(feedback);
                self.tab_nudge.trigger(1.0);
                self.tab_nudge_direction = if next { 1.0 } else { -1.0 };
            }
        }
        if input.is_pressed(Action::West) {
            self.previous_sort = self.sort;
            self.sort = (self.sort + 1) % SORTS;
            self.sort_fade
                .start(if self.context.settings.get().reduced_motion {
                    0.1
                } else {
                    0.3
                });
            self.reflow_in = 0.0;
            self.rebuild(Reflow::Sort);
            feedback.play(Cue::Cascade, 1.0, pan_for_x(LIST_X + LIST_WIDTH), 1.0);
        }
        let count = self.view.len() as i32;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let step = if input.nav == Direction::Down { 1 } else { -1 };
            let wanted = self.focus + step;
            if count > 0 && wanted >= 0 && wanted < count {
                self.focus = wanted;
                // Precious metal rings higher: the tick tells the tier.
                let tier = ENTRIES[self.focused_entry() as usize].tier;
                feedback.play(
                    Cue::Focus,
                    0.94 + 0.06 * tier as f32,
                    pan_for_x(LIST_X + LIST_WIDTH * 0.5),
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(feedback);
                self.bump.trigger(1.0);
                self.bump_direction = step as f32;
            }
        }
        if input.is_pressed(Action::Confirm) {
            if count > 0 {
                self.detail_open = true;
                self.detail_entry = self.focused_entry();
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            } else {
                self.refuse(feedback);
            }
        }
        if input.is_pressed(Action::North) {
            self.earn(feedback);
        }
    }

    /// The sheet owns the input until it is closed.
    fn update_detail(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Back) || input.is_pressed(Action::Confirm) {
            self.detail_open = false;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    /// Triangle: the focused achievement is earned, as the game would report it.
    fn earn(&mut self, feedback: &mut Feedback) {
        let index = self.focused_entry();
        if index < 0 || self.row(index).unlocked {
            self.refuse(feedback);
            self.shake.trigger(1.0);
            return;
        }
        let reduced = self.context.settings.get().reduced_motion;
        let entry = &ENTRIES[index as usize];

        self.rows[index as usize].unlocked = true;
        self.rows[index as usize].today = true;
        self.rows[index as usize].order = 1000
            + ({
                self.earned_now += 1;
                self.earned_now
            });
        self.rows[index as usize].flash.trigger(1.0);
        if entry.hidden {
            self.rows[index as usize].reveal_wait = REVEAL_DELAY;
        }
        self.recount();
        let complete = self.unlocked == COUNT;
        let grand = complete || entry.tier == PRISM;
        let at = self.on_screen(self.rows[index as usize].y.value);
        // One fanfare per unlock, and it climbs as the cabinet fills.
        feedback.play(
            if grand { Cue::Complete } else { Cue::NewRecord },
            0.96 + 0.12 * self.fraction_done(),
            pan_for_x(at.x + 74.0),
            1.0,
        );
        feedback.rumble(
            if grand { 0.8 } else { 0.5 },
            if grand { 0.3 } else { 0.16 },
        );
        self.tier_pop[entry.tier as usize].trigger(1.0);
        self.ring_flash.trigger(1.0);
        let level = self.points_now / POINTS_PER_LEVEL;
        if level != self.level {
            // The bar rolls over: it restarts from empty on the new level.
            self.level = level;
            self.level_fill.snap(0.0);
            self.level_pulse.trigger(1.0);
        }
        self.toast = index;
        self.toast_age = 0.0;
        self.toast_complete = complete;
        if !reduced {
            self.burst(
                at.x + 74.0,
                at.cy(),
                entry.tier,
                if grand { 34 } else { 22 },
            );
        }
        if complete {
            self.confetti
                .burst(GOLD, 0x7a3f91 + self.earned_now as u32, reduced);
        }
        if !self.matches(index) {
            self.reflow_in = REFLOW_DELAY;
        }
    }

    fn random(&mut self, low: f32, high: f32) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        low + (high - low) * (self.seed & 0xffffff) as f32 / 16777215.0
    }

    fn burst(&mut self, x: f32, y: f32, tier: i32, count: i32) {
        for _ in 0..count {
            let angle = self.random(0.0, TWO_PI);
            let speed = self.random(180.0, 620.0);
            let mut s = Spark {
                color: Color::new(0.0, 0.0, 0.0, 1.0),
                ..Spark::default()
            };
            s.x = x;
            s.y = y;
            s.vx = angle.sin() * speed;
            s.vy = -angle.cos() * speed - 220.0; // thrown mostly upward
            s.life = self.random(0.7, 1.3);
            s.size = self.random(7.0, 17.0);
            s.color = mix(TIER_GLOW[tier as usize], WHITE, self.random(0.3, 0.95));
            self.sparks.push(s);
        }
    }

    /// A medal is five stacked discs and a few streaks. Light comes from above,
    /// so the rim runs light to dark; the groove inside it runs the other way,
    /// which is what makes it read as cut into the metal; the face repeats the
    /// rim's direction more gently. With squash below 1 the discs become a
    /// little narrower than tall: the medal turned away from the viewer.
    fn draw_medal(&self, list: &DrawList, cx: f32, cy: f32, radius: f32, look: MedalLook) {
        let base = &METALS[look.tier as usize];
        let lit = look.lit;
        let light = toned(base.light, lit);
        let mid = toned(base.mid, lit);
        let dark = toned(base.dark, lit);
        let deep = toned(base.deep, lit);
        let half = radius * look.squash;
        let round = look.squash > 0.999;
        let gleam = 0.45 + 0.55 * lit; // pewter still glints, only less
        let disc = |k: f32, top: Color, low: Color| {
            let w = half * k;
            let h = radius * k;
            if round {
                list.gradient_rect(Rect::new(cx - w, cy - h, 2.0 * w, 2.0 * h), w, top, low);
            } else {
                ellipse(list, cx, cy, w, h, top, low);
            }
        };
        let face_top = toned(base.face_top, lit);
        let face_low = toned(base.face_low, lit);
        list.shadow(
            Rect::new(
                cx - half,
                cy - radius + radius * 0.18,
                2.0 * half,
                2.0 * radius,
            ),
            half,
            radius * 0.34,
            BLACK.with_alpha(0.55),
        );
        disc(1.0, light, dark);
        disc(0.9, dark, mix(mid, light, 0.4));
        disc(0.83, face_top, face_low);
        // An engraved circle: a dark line with a light one just below it.
        let line = (radius * 0.022).max(1.0);
        let engraved: f32 = 0.68;
        if round {
            list.ring(
                cx,
                cy + line,
                radius * engraved,
                line,
                light.with_alpha(0.35),
            );
            list.ring(cx, cy, radius * engraved, line, deep.with_alpha(0.45));
            // The rim catches the lamp at its upper left and a little bounce
            // light at its lower right.
            list.arc(
                cx,
                cy,
                radius * 0.985,
                radius * 0.05,
                -1.15,
                1.0,
                WHITE.with_alpha(0.55 * gleam),
                true,
            );
            list.arc(
                cx,
                cy,
                radius * 0.985,
                radius * 0.04,
                2.2,
                0.7,
                light.with_alpha(0.3 * gleam),
                true,
            );
        } else {
            let face_mid = mix(face_top, face_low, 0.5);
            ellipse_ring(
                list,
                cx,
                cy + line,
                half * engraved,
                radius * engraved,
                line,
                mix(face_mid, light, 0.35),
            );
            ellipse_ring(
                list,
                cx,
                cy,
                half * engraved,
                radius * engraved,
                line,
                mix(face_mid, deep, 0.45),
            );
        }
        // The emblem, embossed: a shadow below, a highlight above, the body
        // between them. One shape per tier, so the tier reads without colour.
        let e = radius * 0.4;
        let lift = (radius * 0.035).max(1.0);
        let body = mix(mix(light, mid, 0.25), WHITE, 0.6 * look.secret);
        let emblem = |dy: f32, c: Color| {
            let y = cy + dy;
            match look.tier {
                EMBER => {
                    list.circle(cx, y + e * 0.3, e * 0.6, c);
                    list.triangle(
                        Rect::new(cx - e * 0.56, y - e * 1.05, e * 1.12, e * 1.2),
                        c,
                        0.0,
                        0.0,
                    );
                }
                SILVER => {
                    list.rotated_rect(
                        Rect::new(cx - e * 0.68, y - e * 0.68, e * 1.36, e * 1.36),
                        e * 0.12,
                        core::f32::consts::FRAC_PI_4,
                        c,
                    );
                }
                GOLD_TIER => {
                    list.star(cx, y, e * 1.15, c, 0.0);
                }
                _ => {
                    list.triangle(
                        Rect::new(cx - e * 0.95, y - e * 0.9, e * 1.9, e * 1.65),
                        c,
                        0.0,
                        0.0,
                    );
                }
            }
        };
        if look.secret < 1.0 {
            list.push_opacity(1.0 - look.secret);
            emblem(lift, deep.with_alpha(0.7));
            emblem(-lift * 0.6, WHITE.with_alpha(0.55 * gleam));
            emblem(0.0, body);
            if look.tier == EMBER {
                list.circle(cx, cy + e * 0.36, e * 0.26, dark.with_alpha(0.55));
            } else if look.tier == SILVER {
                list.rotated_rect(
                    Rect::new(cx - e * 0.3, cy - e * 0.3, e * 0.6, e * 0.6),
                    e * 0.06,
                    core::f32::consts::FRAC_PI_4,
                    dark.with_alpha(0.45),
                );
            } else if look.tier == PRISM {
                list.triangle(
                    Rect::new(cx - e * 0.42, cy - e * 0.2, e * 0.84, e * 0.72),
                    dark.with_alpha(0.5),
                    0.0,
                    0.0,
                );
            }
            list.pop_opacity();
        }
        if look.secret > 0.0 {
            let size = radius * 0.95;
            list.push_opacity(look.secret);
            text(
                list,
                &self.context.fonts.semibold,
                "?",
                cx,
                cy + size * 0.36 + lift,
                size,
                deep.with_alpha(0.7),
                Align::Center,
                0.0,
            );
            text(
                list,
                &self.context.fonts.semibold,
                "?",
                cx,
                cy + size * 0.36,
                size,
                body,
                Align::Center,
                0.0,
            );
            list.pop_opacity();
        }
        // Specular streaks, over everything: the emblem is metal too. Each is
        // a thin rounded bar leaning across the face; its length is the chord
        // of the face at its distance from the centre, so it can slide from
        // edge to edge without ever leaving the disc.
        let face = radius * 0.8;
        let streak = |at: f32, thickness: f32, c: Color| {
            let d = at * face;
            let edge = d.abs() + thickness * 0.5;
            let reach = face * face - edge * edge;
            if reach <= 0.0 {
                return;
            }
            let length = 2.0 * reach.sqrt() * 0.94;
            if length <= thickness {
                return;
            }
            let fade = 1.0 - d / face * (d / face);
            let x = cx + STREAK_NX * d * look.squash;
            let y = cy + STREAK_NY * d;
            list.rotated_rect(
                Rect::new(x - thickness * 0.5, y - length * 0.5, thickness, length),
                thickness * 0.5,
                STREAK_ANGLE,
                c.with_alpha(fade * gleam),
            );
        };
        if look.tier == PRISM {
            // Glass splits the light: coloured bands ride beside the white one.
            streak(
                look.sheen - 0.5,
                radius * 0.16,
                Color::rgb(0xff8ad8, 0.4 * lit),
            );
            streak(
                look.sheen + 0.62,
                radius * 0.14,
                Color::rgb(0x7dffd6, 0.38 * lit),
            );
        }
        streak(look.sheen, radius * 0.34, WHITE.with_alpha(0.14));
        streak(look.sheen, radius * 0.16, WHITE.with_alpha(0.2));
        streak(look.sheen + 0.32, radius * 0.05, WHITE.with_alpha(0.38));
        if look.lock > 0.01 {
            // The padlock sits on its own small plate at the medal's shoulder.
            let bx = cx + half * 0.68;
            let by = cy + radius * 0.66;
            let br = radius * 0.36;
            list.push_opacity(look.lock);
            list.circle(bx, by, br + 2.0, VOID);
            list.gradient_rect(
                Rect::new(bx - br, by - br, 2.0 * br, 2.0 * br),
                br,
                Color::rgb(0x3a352f, 1.0),
                Color::rgb(0x1c1915, 1.0),
            );
            draw_lock(
                list,
                bx,
                by,
                br * 1.25,
                Color::rgb(0xd8cfc0, 1.0),
                Color::rgb(0x1c1915, 1.0),
            );
            list.pop_opacity();
        }
    }

    fn draw_ambience(&self, list: &DrawList) {
        // Two more spotlights (glows fill their interior, so each is a pool
        // of light) and the hairline that separates the two columns.
        let in_ = stagger(self.age, 0, 0.05, 0.9);
        list.glow(
            Rect::new(RING_X - 40.0, RING_Y - 40.0, 80.0, 80.0),
            40.0,
            300.0,
            SPOT.with_alpha((0.1 + 0.1 * self.ring_flash.value) * in_),
        );
        list.glow(
            Rect::new(1100.0, -140.0, 420.0, 60.0),
            30.0,
            360.0,
            SPOT.with_alpha(0.075 * in_),
        );
    }

    fn draw_summary(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let game = self.context.catalog.at(self.game);
        let right = MARGIN + LEFT_WIDTH;
        // The game: cover, title, studio.
        let mut in_ = stagger(self.age, 0, 0.07, 0.5);
        list.push_opacity(in_);
        let slide = 18.0 * (1.0 - in_);
        text(
            list,
            &fonts.semibold,
            "TROPHY ROOM",
            MARGIN,
            92.0 - slide,
            16.0,
            GOLD,
            Align::Left,
            4.0,
        );
        let cover = Rect::new(MARGIN, 118.0 - slide, 128.0, 128.0);
        list.shadow(
            Rect::new(cover.x, cover.y + 12.0, cover.w, cover.h),
            14.0,
            26.0,
            BLACK.with_alpha(0.6),
        );
        list.image(game.cover, cover, CANVAS_UV, WHITE, 14.0);
        list.bordered_rect(cover.inset(-3.0), 17.0, CLEAR, 1.5, GOLD.with_alpha(0.7));
        let tx = cover.x + cover.w + 26.0;
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(game.title, 42.0, right - tx, 0.0),
            tx,
            166.0 - slide,
            42.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = format!("{}  ·  {}", game.studio, game.genre);
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(&words, 22.0, right - tx, 0.0),
            tx,
            202.0 - slide,
            22.0,
            INK.with_alpha(0.7),
            Align::Left,
            0.0,
        );
        let words = format!("{} h at the forge", game.hours);
        text(
            list,
            &fonts.regular,
            &words,
            tx,
            234.0 - slide,
            22.0,
            INK.with_alpha(0.5),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        // The completion ring: a track, the arc, a pale inner line that gives
        // the arc a bevel, and one tick per achievement around it.
        in_ = stagger(self.age, 1, 0.07, 0.6);
        list.push_opacity(in_);
        let done = self.ring.value;
        let flash = self.ring_flash.value;
        list.arc(
            RING_X,
            RING_Y,
            RING_RADIUS,
            16.0,
            0.0,
            TWO_PI,
            WHITE.with_alpha(0.07),
            false,
        );
        if done > 0.002 {
            list.arc(
                RING_X,
                RING_Y,
                RING_RADIUS,
                16.0,
                0.0,
                TWO_PI * done,
                mix(GOLD, GOLD_PALE, 0.6 * flash),
                true,
            );
            list.arc(
                RING_X,
                RING_Y,
                RING_RADIUS - 3.0,
                3.5,
                0.0,
                TWO_PI * done,
                GOLD_PALE.with_alpha(0.75),
                true,
            );
            // The leading end of the arc is the brightest point on the ring.
            let a = TWO_PI * done;
            let ex = RING_X + a.sin() * (RING_RADIUS - 8.0);
            let ey = RING_Y - a.cos() * (RING_RADIUS - 8.0);
            list.glow(
                Rect::new(ex - 4.0, ey - 4.0, 8.0, 8.0),
                4.0,
                22.0 + 26.0 * flash,
                GOLD_PALE.with_alpha(0.5 + 0.4 * flash),
            );
        }
        for i in 0..COUNT {
            let a = TWO_PI * (i as f32 + 0.5) / COUNT as f32;
            let lit = clamp01(self.count.value - i as f32);
            let sx = a.sin();
            let sy = -a.cos();
            list.line(
                RING_X + sx * (RING_RADIUS + 14.0),
                RING_Y + sy * (RING_RADIUS + 14.0),
                RING_X + sx * (RING_RADIUS + 24.0),
                RING_Y + sy * (RING_RADIUS + 24.0),
                3.0,
                mix(WHITE.with_alpha(0.14), GOLD, lit),
            );
        }
        let words = format!("{}", (done * 100.0 + 0.5) as i32);
        // The big figure is set right-aligned against a fixed edge (as wide
        // as that many zeros), so the per cent sign stands still while the
        // digits count and the pair stays properly kerned once they stop.
        let number = words.len() as f32 * fonts.display.measure("0", 84.0, 0.0);
        let sign = fonts.display.measure("%", 40.0, 0.0);
        let edge = RING_X + (number - 8.0 - sign) * 0.5;
        text(
            list,
            &fonts.display,
            &words,
            edge,
            RING_Y + 18.0,
            84.0,
            INK,
            Align::Right,
            0.0,
        );
        text(
            list,
            &fonts.display,
            "%",
            edge + 8.0,
            RING_Y + 18.0,
            40.0,
            GOLD,
            Align::Left,
            0.0,
        );
        let full = self.unlocked == COUNT;
        text(
            list,
            &fonts.semibold,
            if full { "CABINET COMPLETE" } else { "COMPLETE" },
            RING_X,
            RING_Y + 54.0,
            (if full { 14 } else { 16 }) as f32,
            if full { GOLD_PALE } else { INK.with_alpha(0.6) },
            Align::Center,
            if full { 2.5 } else { 4.0 },
        );
        let words = format!("{} / {}", (self.count.value + 0.5) as i32, COUNT);
        text(
            list,
            &fonts.mono,
            &words,
            RING_X,
            RING_Y + 90.0,
            20.0,
            INK.with_alpha(0.6),
            Align::Center,
            0.0,
        );
        list.pop_opacity();
        // Four tier counters, each under a small medal of its metal.
        let cell = LEFT_WIDTH / TIERS as f32;
        for t in 0..TIERS {
            in_ = stagger(self.age, 3 + t, 0.07, 0.5);
            let pop = self.tier_pop[t as usize].value;
            let cx = MARGIN + cell * (t as f32 + 0.5);
            let rise = 20.0 * (1.0 - in_);
            list.push_opacity(in_);
            if pop > 0.01 {
                list.glow(
                    Rect::new(cx - 10.0, (716 - 10) as f32, 20.0, 20.0),
                    10.0,
                    46.0,
                    TIER_GLOW[t as usize].with_alpha(0.5 * pop),
                );
            }
            let look = MedalLook {
                tier: t,
                sheen: -0.4 + 1.2 * pop,
                ..MedalLook::default()
            };
            self.draw_medal(list, cx, 716.0 + rise, 26.0 * (1.0 + 0.3 * pop), look);
            let words = format!(
                "{} / {}",
                self.tier_unlocked[t as usize], self.tier_total[t as usize]
            );
            text(
                list,
                &fonts.mono,
                &words,
                cx,
                780.0 + rise,
                22.0,
                mix(INK, GOLD_PALE, clamp01(pop * 2.0)),
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.semibold,
                &upper(TIER_NAMES[t as usize]),
                cx + 1.5,
                806.0 + rise,
                15.0,
                INK.with_alpha(0.55),
                Align::Center,
                3.0,
            );
            list.pop_opacity();
        }
        // Points and the level bar.
        in_ = stagger(self.age, 7, 0.07, 0.5);
        list.push_opacity(in_);
        hairline_h(list, MARGIN, 836.0, LEFT_WIDTH, GOLD.with_alpha(0.35));
        let words = format!("{}", (self.points.value + 0.5) as i32);
        let w = tabular(
            list,
            &fonts.semibold,
            &words,
            MARGIN,
            898.0,
            48.0,
            GOLD_PALE,
            Align::Left,
        );
        let words = format!("of {} points", self.points_all);
        text(
            list,
            &fonts.regular,
            &words,
            MARGIN + w + 14.0,
            898.0,
            22.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        let up = self.level_pulse.value;
        let words = format!("LEVEL {}", self.level + 1);
        text(
            list,
            &fonts.semibold,
            &words,
            right,
            896.0,
            16.0 + 4.0 * up,
            mix(GOLD, WHITE, up),
            Align::Right,
            3.5,
        );
        let bar = Rect::new(MARGIN, 918.0, LEFT_WIDTH, 8.0);
        if up > 0.01 {
            list.glow(bar, 4.0, 18.0, GOLD_PALE.with_alpha(0.5 * up));
        }
        draw_bar(list, bar, self.level_fill.value, GOLD_PALE, GOLD);
        let words = format!(
            "{} / {} to level {}",
            self.points_now % POINTS_PER_LEVEL,
            POINTS_PER_LEVEL,
            self.level + 2
        );
        text(
            list,
            &fonts.mono,
            &words,
            MARGIN,
            958.0,
            20.0,
            INK.with_alpha(0.55),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_tabs(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let in_ = stagger(self.age, 2, 0.07, 0.5);
        let cy = TAB_Y + TAB_HEIGHT * 0.5;
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, -14.0 * (1.0 - in_));
        draw_button(list, fonts, &style, Button::L2, LIST_X, cy, 34.0);
        draw_button(list, fonts, &style, Button::R2, self.tabs_end, cy, 34.0);
        // One pill glides between the tabs; at either end it nudges instead.
        let mut pill = self.tab_pill.value();
        pill.x += self.tab_nudge_direction * 10.0 * self.tab_nudge.value;
        list.gradient_rect(
            pill,
            pill.h * 0.5,
            GOLD.with_alpha(0.26),
            GOLD.with_alpha(0.1),
        );
        list.bordered_rect(pill, pill.h * 0.5, CLEAR, 1.5, GOLD.with_alpha(0.85));
        for i in 0..FILTERS {
            let tab = self.tabs[i as usize];
            let active = i == self.filter;
            let mut x = tab.x + 20.0;
            if i >= FIRST_TIER {
                let metal = &METALS[(i - FIRST_TIER) as usize];
                list.gradient_rect(
                    Rect::new(x, cy - 7.0, 14.0, 14.0),
                    7.0,
                    metal.light,
                    metal.dark,
                );
                x += 24.0;
            }
            text(
                list,
                if active {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                FILTER_NAMES[i as usize],
                x,
                cy + 8.5,
                24.0,
                INK.with_alpha(if active { 1.0 } else { 0.58 }),
                Align::Left,
                0.0,
            );
        }
        // Under the tabs: how many rows the filter shows, and the sort order.
        let base: f32 = 158.0;
        let words = format!("{}", (self.shown.value + 0.5) as i32);
        let w = tabular(
            list,
            &fonts.semibold,
            &words,
            LIST_X,
            base,
            22.0,
            INK,
            Align::Left,
        );
        text(
            list,
            &fonts.regular,
            FILTER_NOUNS[self.filter as usize],
            LIST_X + w + 10.0,
            base,
            22.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        let right = LIST_X + LIST_WIDTH;
        let t = if self.sort_fade.running {
            self.sort_fade.progress()
        } else {
            1.0
        };
        if t < 0.5 {
            text(
                list,
                &fonts.semibold,
                SORT_NAMES[self.previous_sort as usize],
                right,
                base - 14.0 * t,
                22.0,
                GOLD_PALE.with_alpha(1.0 - t * 2.0),
                Align::Right,
                0.0,
            );
        } else {
            text(
                list,
                &fonts.semibold,
                SORT_NAMES[self.sort as usize],
                right,
                base + 14.0 * (1.0 - t),
                22.0,
                GOLD_PALE.with_alpha(t * 2.0 - 1.0),
                Align::Right,
                0.0,
            );
        }
        text(
            list,
            &fonts.semibold,
            "SORTED BY",
            right - 92.0,
            base - 1.0,
            15.0,
            INK.with_alpha(0.5),
            Align::Right,
            3.0,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    /// The entrance progress of the row in a slot.
    fn row_entrance(&self, slot: i32) -> f32 {
        stagger(self.age, 3 + slot.min(8), 0.06, 0.5)
    }

    fn draw_row_panel(&self, list: &DrawList, r: Rect) {
        list.gradient_rect(r, ROW_RADIUS, ROW_TOP, ROW_LOW);
        list.bordered_rect(r, ROW_RADIUS, CLEAR, 1.0, GOLD.with_alpha(0.14));
    }

    fn draw_row_content(&self, list: &DrawList, index: i32, r: Rect) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let entry = &ENTRIES[index as usize];
        let state = self.row(index);
        let focus = state.focus.value;
        let lit = state.lit.value;
        let flash = state.flash.value;
        // The lift: the focused row comes a little toward the viewer.
        list.push_transform(1.0 + 0.016 * focus, r.cx(), r.cy(), 0.0, -2.0 * focus);
        if flash > 0.01 {
            list.glow(
                r,
                ROW_RADIUS,
                30.0,
                TIER_GLOW[entry.tier as usize].with_alpha(0.5 * flash),
            );
            list.rounded_rect(r, ROW_RADIUS, GOLD_PALE.with_alpha(0.3 * flash));
        }
        // The medal. At rest its streak sits high on the left; with focus it
        // crosses toward the centre and then sways, as if held and turned
        // under the lamp. On an unlock it sweeps in from the edge.
        let mut look = MedalLook {
            tier: entry.tier,
            lit,
            secret: 1.0 - smoothstep(state.reveal.value * 2.0),
            lock: 1.0 - clamp01(lit * 2.5),
            ..MedalLook::default()
        };
        let sway = if reduced {
            0.0
        } else {
            0.2 * (self.clock * 1.7).sin()
        };
        let rest = lerp(-0.42, 0.16, focus) + focus * sway;
        look.sheen = if state.unlocked {
            lerp(-1.2, rest, cubic_out(lit))
        } else {
            rest
        };
        let mx = r.x + 74.0;
        if lit > 0.5 && focus > 0.01 {
            list.glow(
                Rect::new(mx - 14.0, r.cy() - 14.0, 28.0, 28.0),
                14.0,
                44.0,
                TIER_GLOW[entry.tier as usize].with_alpha(0.3 * focus * lit),
            );
        }
        self.draw_medal(
            list,
            mx,
            r.cy(),
            MEDAL * (1.0 + 0.14 * focus + 0.25 * ping(flash)),
            look,
        );
        // Locked rows are dimmed; the focused one comes up enough to read.
        list.push_opacity(lerp(lerp(0.6, 0.88, focus), 1.0, lit));
        // Right block: rarity above, then the date or the progress. It is
        // drawn first because its two widths decide how much room the name
        // and the description get before they are cut with an ellipsis.
        let right = r.x + r.w - 28.0;
        let rarity = rarity_class(entry.rarity);
        let words = format!("{}, {:.1}% of players", rarity.name, entry.rarity);
        let rw = text(
            list,
            &fonts.regular,
            &words,
            right,
            r.y + 48.0,
            20.0,
            INK.with_alpha(0.72),
            Align::Right,
            0.0,
        );
        list.rotated_rect(
            Rect::new(right - rw - 22.0, r.y + 36.0, 10.0, 10.0),
            2.0,
            core::f32::consts::FRAC_PI_4,
            Color::rgb(rarity.colour, 1.0),
        );
        let mut second: f32 = 0.0; // the wider of the two things the lower line may show
        let earned = clamp01(lit * 2.0 - 1.0);
        if earned > 0.0 {
            list.push_opacity(earned);
            let words = if state.today {
                String::from("Earned today")
            } else {
                format!(
                    "Earned {}",
                    if !entry.date.is_empty() {
                        entry.date
                    } else {
                        ""
                    }
                )
            };
            let dw = text(
                list,
                &fonts.regular,
                &words,
                right,
                r.y + 86.0,
                20.0,
                GOLD_PALE,
                Align::Right,
                0.0,
            );
            draw_check(list, right - dw - 20.0, r.y + 79.0, 14.0, GOLD);
            second = dw + 28.0;
            list.pop_opacity();
        }
        if lit < 0.5 {
            list.push_opacity(1.0 - lit * 2.0);
            if entry.hidden {
                second = second.max(text(
                    list,
                    &fonts.semibold,
                    "SECRET",
                    right,
                    r.y + 85.0,
                    16.0,
                    INK.with_alpha(0.6),
                    Align::Right,
                    3.5,
                ));
            } else {
                let words = format!("{} / {}", entry.have, entry.need);
                let fw = text(
                    list,
                    &fonts.mono,
                    &words,
                    right,
                    r.y + 86.0,
                    20.0,
                    INK.with_alpha(0.9),
                    Align::Right,
                    0.0,
                );
                draw_bar(
                    list,
                    Rect::new(right - fw - 16.0 - 130.0, r.y + 76.0, 130.0, 6.0),
                    Self::progress(index),
                    GOLD_PALE,
                    GOLD,
                );
                second = second.max(fw + 16.0 + 130.0);
            }
            list.pop_opacity();
        }
        let tx = r.x + 136.0;
        let name_width = right - rw - 22.0 - 32.0 - tx;
        let text_width = right - second - 32.0 - tx;
        let real = smoothstep(state.reveal.value * 2.0 - 1.0);
        if real < 1.0 {
            // Still secret: the placeholder leaves upward as the name arrives.
            let gone = smoothstep(state.reveal.value * 2.0);
            list.push_opacity(1.0 - gone);
            text(
                list,
                &fonts.semibold,
                HIDDEN_NAME,
                tx,
                r.y + 50.0 - 10.0 * gone,
                28.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                HIDDEN_TEXT,
                tx,
                r.y + 86.0 - 10.0 * gone,
                24.0,
                INK.with_alpha(0.68),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        if real > 0.0 {
            list.push_opacity(real);
            let rise = 12.0 * (1.0 - real);
            text(
                list,
                &fonts.semibold,
                &fonts.semibold.font.fit(entry.name, 28.0, name_width, 0.0),
                tx,
                r.y + 50.0 + rise,
                28.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                &fonts.regular.font.fit(entry.text, 24.0, text_width, 0.0),
                tx,
                r.y + 86.0 + rise,
                24.0,
                INK.with_alpha(0.68),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
        list.pop_transform();
    }

    fn draw_list(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let focused = self.focused_entry();
        let bottom = LIST_TOP + LIST_HEIGHT;
        // The recess: an opaque, darker box let into the cabinet. Because it
        // is opaque, the fades at its ends can be painted in exactly its own
        // colours, whatever the backdrop is doing behind it.
        let recess = Rect::new(CASE_X, LIST_TOP, CASE_WIDTH, LIST_HEIGHT);
        let case_in = stagger(self.age, 2, 0.07, 0.6);
        list.push_opacity(case_in);
        list.gradient_rect(recess, CASE_RADIUS, CASE_TOP, CASE_LOW);
        list.pop_opacity();
        // One clip for the whole list (a clip per row would be a draw call
        // per row).
        list.push_clip(recess);
        let placed = |index: i32, r: &mut Rect, alpha: &mut f32| -> bool {
            let state = self.row(index);
            let in_ = self.row_entrance(state.slot);
            *alpha = state.alpha.value * in_;
            *r = self.on_screen(state.y.value);
            r.y += 30.0 * (1.0 - in_);
            *alpha > 0.01 && r.y + r.h > LIST_TOP - 30.0 && r.y < bottom + 30.0
        };
        let mut r = Rect::default();
        let mut alpha: f32 = 0.0;
        for i in 0..COUNT {
            if !placed(i, &mut r, &mut alpha) {
                continue;
            }
            list.push_opacity(alpha);
            self.draw_row_panel(list, r);
            list.pop_opacity();
        }
        // The highlight is its own object. It lives in list coordinates, so
        // it scrolls with the rows and only its own glide is visible.
        if self.highlight_alpha.value > 0.01 {
            let mut h = self.on_screen(self.highlight.y.value).inset(-5.0);
            h.x += shake(self.shake.value, self.clock, 14.0, 9.0);
            h.y += self.bump_direction * 12.0 * self.bump.value;
            let breath = if self.context.settings.get().reduced_motion {
                0.5
            } else {
                breathe(self.clock, 2.8)
            };
            let glow = self.glow.value(1.0);
            list.push_opacity(
                self.highlight_alpha.value
                    * self.row_entrance(self.focus)
                    * (1.0 - 0.6 * self.detail.value),
            );
            list.shadow(
                Rect::new(h.x, h.y + 16.0, h.w, h.h),
                ROW_RADIUS + 5.0,
                32.0,
                BLACK.with_alpha(0.7),
            );
            list.glow(
                h,
                ROW_RADIUS + 5.0,
                24.0,
                glow.with_alpha(0.22 + 0.1 * breath),
            );
            list.gradient_rect(
                h,
                ROW_RADIUS + 5.0,
                Color::rgb(0x40321f, 0.86),
                Color::rgb(0x211911, 0.86),
            );
            list.bordered_rect(h, ROW_RADIUS + 5.0, CLEAR, 2.0, mix(GOLD, glow, 0.35));
            hairline_h(
                list,
                h.x + 30.0,
                h.y + 3.0,
                h.w - 60.0,
                GOLD_PALE.with_alpha(0.55),
            );
            list.pop_opacity();
        }
        for pass in 0_i32..2 {
            // The focused row is drawn last, on top of its neighbours.
            for i in 0..COUNT {
                if (i == focused) != (pass == 1) || !placed(i, &mut r, &mut alpha) {
                    continue;
                }
                if i == focused {
                    r.x += shake(self.shake.value, self.clock, 14.0, 9.0);
                    r.y += self.bump_direction * 12.0 * self.bump.value;
                }
                list.push_opacity(alpha);
                self.draw_row_content(list, i, r);
                list.pop_opacity();
            }
        }
        list.pop_clip();
        // Edge fades say "there is more": only where there is.
        let offset = self.scroll.offset();
        let limit = (self.view.len() as f32 * ROW_PITCH
            - (ROW_PITCH - ROW_HEIGHT)
            - (LIST_HEIGHT - 2.0 * LIST_PAD))
            .max(0.0);
        let above = clamp01(offset / 40.0);
        let below = clamp01((limit - offset) / 40.0);
        const FADE: f32 = 44.0;
        list.push_opacity(case_in);
        // A little shadow under the top lip, always: the box has depth.
        list.gradient_rect(
            Rect::new(recess.x, recess.y, recess.w, 30.0),
            CASE_RADIUS,
            BLACK.with_alpha(0.4),
            BLACK.with_alpha(0.0),
        );
        if above > 0.0 {
            list.gradient_rect(
                Rect::new(recess.x, recess.y, recess.w, FADE),
                CASE_RADIUS,
                CASE_TOP.with_alpha(above),
                CASE_TOP.with_alpha(0.0),
            );
        }
        if below > 0.0 {
            list.gradient_rect(
                Rect::new(recess.x, bottom - FADE, recess.w, FADE),
                CASE_RADIUS,
                CASE_LOW.with_alpha(0.0),
                CASE_LOW.with_alpha(below),
            );
        }
        list.bordered_rect(recess, CASE_RADIUS, CLEAR, 1.5, GOLD.with_alpha(0.24));
        list.pop_opacity();
        // A thin scroll thumb in the gutter.
        if limit > 0.0 {
            let in_ = self.row_entrance(0);
            let track = Rect::new(
                LIST_X + LIST_WIDTH + 15.0,
                LIST_TOP + LIST_PAD + 8.0,
                4.0,
                LIST_HEIGHT - 2.0 * LIST_PAD - 16.0,
            );
            let view = LIST_HEIGHT - 2.0 * LIST_PAD;
            let size = track.h * view / (view + limit);
            list.rounded_rect(track, 2.0, WHITE.with_alpha(0.07 * in_));
            list.rounded_rect(
                Rect::new(
                    track.x,
                    track.y + (track.h - size) * clamp01(offset / limit),
                    track.w,
                    size,
                ),
                2.0,
                GOLD.with_alpha(0.7 * in_),
            );
        }
        // The empty state: only "Locked" can run dry, when everything is won.
        let empty = 1.0 - self.highlight_alpha.value;
        if self.view.is_empty() && empty > 0.01 {
            let cx = LIST_X + LIST_WIDTH * 0.5;
            let cy = LIST_TOP + 300.0 + 20.0 * (1.0 - empty);
            list.push_opacity(empty);
            list.glow(
                Rect::new(cx - 30.0, cy - 30.0, 60.0, 60.0),
                30.0,
                120.0,
                SPOT.with_alpha(0.14),
            );
            list.ring(cx, cy, 62.0, 2.0, GOLD.with_alpha(0.8));
            list.ring(cx, cy, 52.0, 1.0, GOLD.with_alpha(0.35));
            draw_check(list, cx, cy, 44.0, GOLD_PALE);
            text(
                list,
                &fonts.display,
                "Nothing left to earn",
                cx,
                cy + 128.0,
                40.0,
                INK,
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "Every medal in this cabinet is yours.",
                cx,
                cy + 172.0,
                24.0,
                INK.with_alpha(0.65),
                Align::Center,
                0.0,
            );
            list.pop_opacity();
        }
    }

    fn draw_sparks(&self, list: &DrawList) {
        for s in &self.sparks {
            let t = s.age / s.life;
            let size = s.size * (1.0 - t * t);
            let alpha = 1.0 - t * t;
            // A spark is a glint: a soft point of light, a thin cross through
            // it and a small star at its heart.
            list.glow(
                Rect::new(s.x - 1.0, s.y - 1.0, 2.0, 2.0),
                1.0,
                size * 2.2,
                s.color.with_alpha(0.5 * alpha),
            );
            list.line(
                s.x - size * 1.3,
                s.y,
                s.x + size * 1.3,
                s.y,
                size * 0.14,
                WHITE.with_alpha(0.8 * alpha),
            );
            list.line(
                s.x,
                s.y - size * 1.3,
                s.x,
                s.y + size * 1.3,
                size * 0.14,
                WHITE.with_alpha(0.8 * alpha),
            );
            list.star(
                s.x,
                s.y,
                size * 0.62,
                mix(s.color, WHITE, 0.5).with_alpha(alpha),
                0.0,
            );
        }
    }

    fn draw_toast(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let entry = &ENTRIES[self.toast as usize];
        let in_ = self.toast_in.value;
        let age = self.toast_age;
        let toast = Rect::new(
            1824.0 - TOAST_WIDTH
                + (if reduced {
                    0.0
                } else {
                    (TOAST_WIDTH + 120.0) * (1.0 - in_)
                }),
            64.0,
            TOAST_WIDTH,
            TOAST_HEIGHT,
        );
        let radius: f32 = 24.0;
        list.push_opacity(clamp01(in_ * 1.5));
        list.shadow(
            Rect::new(toast.x, toast.y + 16.0, toast.w, toast.h),
            radius,
            40.0,
            BLACK.with_alpha(0.6),
        );
        list.glow(
            toast,
            radius,
            26.0,
            TIER_GLOW[entry.tier as usize].with_alpha(0.22),
        );
        list.glass(glass, toast, radius, WHITE);
        list.gradient_rect(
            toast,
            radius,
            Color::rgb(0x33281a, 0.8),
            Color::rgb(0x18130d, 0.86),
        );
        list.bordered_rect(toast, radius, CLEAR, 1.5, GOLD.with_alpha(0.8));
        // The medal pops in with overshoot, and its streak crosses once.
        let pop = if reduced {
            1.0
        } else {
            back_out((age - 0.12) / 0.45)
        };
        let look = MedalLook {
            tier: entry.tier,
            sheen: if reduced {
                -0.3
            } else {
                lerp(-1.1, 0.25, cubic_out((age - 0.3) / 0.9))
            },
            ..MedalLook::default()
        };
        if pop > 0.02 {
            self.draw_medal(list, toast.x + 64.0, toast.cy(), 36.0 * pop, look);
        }
        let tx = toast.x + 122.0;
        let tw = toast.w - 122.0 - 24.0;
        text(
            list,
            &fonts.semibold,
            if self.toast_complete {
                "CABINET COMPLETE"
            } else {
                "ACHIEVEMENT EARNED"
            },
            tx,
            toast.y + 34.0,
            15.0,
            GOLD,
            Align::Left,
            3.5,
        );
        text(
            list,
            &fonts.semibold,
            &fonts.semibold.font.fit(entry.name, 28.0, tw, 0.0),
            tx,
            toast.y + 69.0,
            28.0,
            INK,
            Align::Left,
            0.0,
        );
        let words = format!(
            "{}  ·  +{} points",
            TIER_NAMES[entry.tier as usize], TIER_POINTS[entry.tier as usize]
        );
        text(
            list,
            &fonts.regular,
            &words,
            tx,
            toast.y + 97.0,
            20.0,
            INK.with_alpha(0.72),
            Align::Left,
            0.0,
        );
        // The shine: a narrow bright band crossing the whole plate, left to
        // right, over the medal and the text like a reflection on glass. A
        // soft edge is built from nested bars, each adding a little light.
        // The clip is a rectangle, so it is pulled in past the rounded
        // corners, and the band fades in and out at the ends of its run.
        let run = clamp01((age - 0.3) / 0.8);
        if !reduced && run > 0.0 && run < 1.0 {
            let x = lerp(toast.x - 30.0, toast.x + toast.w + 30.0, smoothstep(run));
            let strength = clamp01(ping(run) * 2.2);
            list.push_clip(Rect::new(
                toast.x + radius * 0.6,
                toast.y + 1.5,
                toast.w - radius * 1.2,
                toast.h - 3.0,
            ));
            for i in 0_i32..6 {
                let w = 90.0 - 15.0 * i as f32;
                list.rotated_rect(
                    Rect::new(x - w * 0.5, toast.y - 40.0, w, toast.h + 80.0),
                    0.0,
                    0.42,
                    GOLD_PALE.with_alpha(0.075 * strength),
                );
            }
            list.rotated_rect(
                Rect::new(x + 56.0, toast.y - 40.0, 4.0, toast.h + 80.0),
                0.0,
                0.42,
                WHITE.with_alpha(0.26 * strength),
            );
            list.pop_clip();
        }
        list.pop_opacity();
    }

    fn draw_detail(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let index = self.detail_entry;
        let entry = &ENTRIES[index as usize];
        let state = self.row(index);
        let secret = entry.hidden && !state.unlocked;
        let t = self.detail.value;
        let panel = Rect::new(330.0, 192.0 + 44.0 * (1.0 - t), 1260.0, 700.0);
        let radius: f32 = 40.0;
        list.push_opacity(clamp01(t * 1.4));
        list.shadow(
            Rect::new(panel.x, panel.y + 24.0, panel.w, panel.h),
            radius,
            70.0,
            BLACK.with_alpha(0.6),
        );
        // Frosted glass: the blurred cabinet, a warm dark tint, a gold hairline.
        list.glass(glass, panel, radius, WHITE);
        list.gradient_rect(
            panel,
            radius,
            Color::rgb(0x2a2118, 0.74),
            Color::rgb(0x120e0a, 0.84),
        );
        list.bordered_rect(panel, radius, CLEAR, 1.5, GOLD.with_alpha(0.55));
        hairline_h(
            list,
            panel.x + 60.0,
            panel.y + 3.0,
            panel.w - 120.0,
            GOLD_PALE.with_alpha(0.5),
        );
        // The medal turns slowly about its vertical axis: the width follows
        // the cosine of the angle and the streak follows its sine, so the two
        // agree and the eye reads one rotating object.
        let turn = if reduced {
            0.0
        } else {
            0.5 * (self.clock * 0.9).sin()
        };
        let mx = panel.x + 230.0;
        let my = panel.y + 290.0;
        let look = MedalLook {
            tier: entry.tier,
            lit: state.lit.value,
            squash: turn.cos(),
            sheen: if reduced { -0.3 } else { turn.sin() * 1.75 },
            secret: if secret { 1.0 } else { 0.0 },
            lock: 1.0 - clamp01(state.lit.value * 2.5),
        };
        let appear = stagger(t, 0, 0.1, 0.7);
        let tier_light = toned(
            TIER_GLOW[entry.tier as usize],
            0.35 + 0.65 * state.lit.value,
        );
        list.glow(
            Rect::new(mx - 50.0, my - 50.0, 100.0, 100.0),
            50.0,
            150.0,
            tier_light.with_alpha(0.1 + 0.14 * state.lit.value),
        );
        self.draw_medal(list, mx, my, 132.0 * (0.86 + 0.14 * appear), look);
        text(
            list,
            &fonts.semibold,
            &upper(TIER_NAMES[entry.tier as usize]),
            mx + 3.0,
            panel.y + 492.0,
            20.0,
            tier_light,
            Align::Center,
            6.0,
        );
        let words = format!("{} points", TIER_POINTS[entry.tier as usize]);
        text(
            list,
            &fonts.regular,
            &words,
            mx,
            panel.y + 530.0,
            24.0,
            INK.with_alpha(0.75),
            Align::Center,
            0.0,
        );
        // A status plate under the medal.
        let plate = Rect::new(mx - 92.0, panel.y + 566.0, 184.0, 44.0);
        if state.unlocked {
            list.gradient_rect(plate, 22.0, GOLD_PALE, GOLD);
            draw_check(
                list,
                plate.x + 34.0,
                plate.cy(),
                16.0,
                Color::rgb(0x2a1c06, 1.0),
            );
            text(
                list,
                &fonts.semibold,
                "EARNED",
                plate.x + 58.0,
                plate.cy() + 6.5,
                17.0,
                Color::rgb(0x2a1c06, 1.0),
                Align::Left,
                3.0,
            );
        } else {
            list.bordered_rect(
                plate,
                22.0,
                WHITE.with_alpha(0.06),
                1.5,
                INK.with_alpha(0.35),
            );
            draw_lock(
                list,
                plate.x + 36.0,
                plate.cy() - 2.0,
                22.0,
                INK.with_alpha(0.8),
                Color::rgb(0x1c1915, 1.0),
            );
            text(
                list,
                &fonts.semibold,
                "LOCKED",
                plate.x + 60.0,
                plate.cy() + 6.5,
                17.0,
                INK.with_alpha(0.8),
                Align::Left,
                3.0,
            );
        }
        // The text column arrives a beat after the panel, top to bottom.
        let x = panel.x + 470.0;
        let w = panel.w - 470.0 - 64.0;
        let section = |order: i32| -> f32 {
            let a = stagger(t, order, 0.1, 0.6);
            list.push_opacity(a);
            22.0 * (1.0 - a)
        };
        let mut dy = section(1);
        let words = format!("{} ACHIEVEMENT", &upper(TIER_NAMES[entry.tier as usize]));
        text(
            list,
            &fonts.semibold,
            &words,
            x,
            panel.y + 92.0 + dy,
            17.0,
            tier_light,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts
                .display
                .font
                .fit(if secret { HIDDEN_NAME } else { entry.name }, 52.0, w, 0.0),
            x - 2.0,
            panel.y + 158.0 + dy,
            52.0,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            if secret {
                "This one stays secret until it is earned."
            } else {
                entry.text
            },
            x,
            panel.y + 212.0 + dy,
            26.0,
            w,
            38.0,
            INK.with_alpha(0.85),
            2,
            Align::Left,
        );
        list.pop_opacity();
        dy = section(2);
        let rarity = rarity_class(entry.rarity);
        text(
            list,
            &fonts.semibold,
            "RARITY",
            x,
            panel.y + 322.0 + dy,
            15.0,
            INK.with_alpha(0.55),
            Align::Left,
            3.5,
        );
        // An honest bar: its length is the share of players, however small.
        draw_bar(
            list,
            Rect::new(x, panel.y + 340.0 + dy, w, 10.0),
            entry.rarity / 100.0 * appear,
            mix(Color::rgb(rarity.colour, 1.0), WHITE, 0.35),
            Color::rgb(rarity.colour, 1.0),
        );
        let words = format!("{}, {:.1}% of players", rarity.name, entry.rarity);
        list.rotated_rect(
            Rect::new(x + 2.0, panel.y + 373.0 + dy, 12.0, 12.0),
            2.0,
            core::f32::consts::FRAC_PI_4,
            Color::rgb(rarity.colour, 1.0),
        );
        text(
            list,
            &fonts.regular,
            &words,
            x + 28.0,
            panel.y + 388.0 + dy,
            24.0,
            INK.with_alpha(0.9),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        dy = section(3);
        hairline_h(
            list,
            x - 20.0,
            panel.y + 428.0,
            w + 40.0,
            GOLD.with_alpha(0.3),
        );
        if state.unlocked {
            text(
                list,
                &fonts.semibold,
                "EARNED",
                x,
                panel.y + 480.0 + dy,
                15.0,
                INK.with_alpha(0.55),
                Align::Left,
                3.5,
            );
            text(
                list,
                &fonts.semibold,
                if state.today { "Today" } else { entry.date },
                x,
                panel.y + 528.0 + dy,
                36.0,
                GOLD_PALE,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                if state.today {
                    "Fresh from the forge. It joins the cabinet now."
                } else {
                    "It has been in the cabinet ever since."
                },
                x,
                panel.y + 574.0 + dy,
                24.0,
                INK.with_alpha(0.65),
                Align::Left,
                0.0,
            );
        } else {
            text(
                list,
                &fonts.semibold,
                "HOW TO EARN IT",
                x,
                panel.y + 480.0 + dy,
                15.0,
                INK.with_alpha(0.55),
                Align::Left,
                3.5,
            );
            paragraph(
                list,
                &fonts.regular,
                entry.hint,
                x,
                panel.y + 520.0 + dy,
                24.0,
                w,
                34.0,
                INK.with_alpha(0.85),
                2,
                Align::Left,
            );
            if secret {
                text(
                    list,
                    &fonts.regular,
                    "Progress stays hidden too.",
                    x,
                    panel.y + 630.0 + dy,
                    22.0,
                    INK.with_alpha(0.5),
                    Align::Left,
                    0.0,
                );
            } else {
                let words = format!("{} / {}", entry.have, entry.need);
                let fw = text(
                    list,
                    &fonts.mono,
                    &words,
                    x + w,
                    panel.y + 632.0 + dy,
                    24.0,
                    INK,
                    Align::Right,
                    0.0,
                );
                draw_bar(
                    list,
                    Rect::new(x, panel.y + 618.0 + dy, w - fw - 24.0, 10.0),
                    Self::progress(index) * appear,
                    GOLD_PALE,
                    GOLD,
                );
            }
        }
        list.pop_opacity();
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        if self.detail_open {
            list.push_opacity(self.detail.value);
            let hints = [Hint {
                button: Button::Circle,
                label: "Close",
                ..Hint::default()
            }];
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                1,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        } else {
            list.push_opacity(stagger(self.age, 9, 0.07, 0.5) * (1.0 - self.detail.value));
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Details",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: "Earn it",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Square,
                    label: "Sort",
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
                4,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        }
    }
}

impl Concept for Trophies {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "trophies",
            name: "Trophy Room",
            tagline: "An achievements cabinet: metal medals, counting numbers, an unlock with ceremony",
            source: "src/concepts/trophies.rs",
            sounds: SoundSet::Paper,
            accent: GOLD,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.detail_open = false;
        self.toast = -1;
        self.toast_in.snap(0.0);
        self.sparks.clear();
        self.settle_rows();
        // The summary counts up from nothing every time the cabinet opens.
        self.ring.snap(0.0);
        self.points.snap(0.0);
        self.count.snap(0.0);
        self.level_fill.snap(0.0);
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        if self.detail_open {
            self.update_detail(input, feedback);
        } else {
            self.update_list(input, feedback);
        }
        // An earned row stays in the "Locked" list long enough to be seen
        // changing, then leaves and the rows below close the gap.
        if self.reflow_in > 0.0 {
            self.reflow_in -= dt;
            if self.reflow_in <= 0.0 {
                self.rebuild(Reflow::Shrink);
            }
        }
        // ---- rows ----
        let focused = self.focused_entry();
        for i in 0..COUNT {
            let state = &mut self.rows[i as usize];
            if state.delay > 0.0 {
                state.delay -= dt;
            }
            if state.present && state.delay <= 0.0 {
                state.y.target = state.slot as f32 * ROW_PITCH;
                state.alpha.target = 1.0;
            } else if !state.present {
                state.alpha.target = 0.0;
            }
            if reduced {
                state.y.snap(state.y.target);
            } else {
                state.y.update(dt, 13.0);
            }
            state
                .alpha
                .update(dt, if state.present { 12.0 } else { 24.0 });
            state.lit.target = if state.unlocked { 1.0 } else { 0.0 };
            state.lit.update(dt, 5.0);
            state.focus.target = if i == focused { 1.0 } else { 0.0 };
            state.focus.update(dt, if reduced { 40.0 } else { 15.0 });
            if state.reveal_wait > 0.0 {
                state.reveal_wait -= dt;
                if state.reveal_wait <= 0.0 {
                    // The name uncovers a beat after the fanfare, with its
                    // own small sound: a second event, not a second fanfare.
                    state.reveal.target = 1.0;
                    feedback.play(Cue::Reveal, 1.0, pan_for_x(LIST_X + 300.0), 1.0);
                }
            }
            state.reveal.update(dt, 7.0);
            state.flash.update(dt, 2.4);
        }
        // ---- list furniture ----
        let count = self.view.len() as i32;
        if count > 0 {
            let start = self.focus as f32 * ROW_PITCH;
            self.scroll.reveal(
                start,
                start + ROW_HEIGHT,
                LIST_HEIGHT - 2.0 * LIST_PAD,
                ROW_PITCH * 0.4,
                count as f32 * ROW_PITCH - (ROW_PITCH - ROW_HEIGHT),
            );
            self.highlight.target(Self::slot_rect(self.focus));
            self.glow.target(self.focus_glow());
        } else {
            self.scroll.position.target = 0.0;
        }
        self.scroll.update(dt, if reduced { 40.0 } else { 13.0 });
        self.highlight.update(dt, if reduced { 60.0 } else { 20.0 });
        self.highlight_alpha.target = if count > 0 { 1.0 } else { 0.0 };
        self.highlight_alpha.update(dt, 12.0);
        self.glow.update(dt, 7.0);
        self.tab_pill.target(self.tabs[self.filter as usize]);
        self.tab_pill.update(dt, if reduced { 60.0 } else { 18.0 });
        self.sort_fade.update(dt);
        // The count under the tabs is the truth, not the number of rows: an
        // earned row that has not left the "Locked" list yet no longer counts.
        self.shown.target = self.view.iter().filter(|&&i| self.matches(i)).count() as f32;
        self.shown.update(dt, 9.0);
        self.bump.update(dt, 9.0);
        self.shake.update(dt, 9.0);
        self.tab_nudge.update(dt, 9.0);
        // ---- summary: everything counts toward the real state ----
        let counting = if reduced { 16.0 } else { 5.5 };
        self.ring.target = self.fraction_done();
        self.ring.update(dt, counting);
        self.points.target = self.points_now as f32;
        self.points.update(dt, counting);
        self.count.target = self.unlocked as f32;
        self.count.update(dt, counting);
        self.level_fill.target = self.level_fraction();
        self.level_fill.update(dt, counting);
        for pop in &mut self.tier_pop {
            pop.update(dt, 5.0);
        }
        self.ring_flash.update(dt, 2.2);
        self.level_pulse.update(dt, 3.0);
        // ---- ceremony ----
        if self.toast >= 0 {
            self.toast_age += dt;
            self.toast_in.target = if self.toast_age < TOAST_HOLD {
                1.0
            } else {
                0.0
            };
            self.toast_in.update(dt, if reduced { 30.0 } else { 11.0 });
            if self.toast_age >= TOAST_HOLD && self.toast_in.value < 0.01 {
                self.toast = -1;
            }
        }
        for spark in &mut self.sparks {
            spark.vy += 1500.0 * dt;
            spark.vx *= (-1.8 * dt).exp();
            spark.x += spark.vx * dt;
            spark.y += spark.vy * dt;
            spark.age += dt;
        }
        self.sparks.retain(|s| s.age < s.life);
        self.confetti.update(dt);
        self.detail.target = if self.detail_open { 1.0 } else { 0.0 };
        self.detail.update(dt, if reduced { 40.0 } else { 13.0 });
    }

    fn draw(&self, frame: &mut Frame) {
        // The cabinet: near-black, with one warm light the shader paints
        // behind the completion ring. The other spotlights are glows in the
        // scene, so they can sit exactly where the content is.
        let reduced = self.context.settings.get().reduced_motion;
        frame.backdrop.mode = BackdropMode::Gradient;
        frame.backdrop.colors[0] = Color::rgb(0x120e0a, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x050404, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x6a4420, 1.0);
        frame.backdrop.params[0] = 0.2
            + (if reduced {
                0.0
            } else {
                0.008 * (self.clock * 0.31).sin()
            });
        frame.backdrop.params[1] = 0.4;
        frame.backdrop.params[2] = 0.5 + 0.25 * self.ring_flash.value;
        frame.backdrop.time = self.clock;
        let list = &frame.scene;
        let back = self.detail.value;
        list.push_transform(1.0 - 0.03 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_ambience(list);
        self.draw_summary(list);
        self.draw_tabs(list);
        self.draw_list(list);
        self.draw_sparks(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                VOID.with_alpha(0.6 * back),
            );
        }
        if back > 0.01 || self.toast >= 0 {
            frame.glass = true;
        }
        if back > 0.01 {
            self.draw_detail(&frame.overlay, frame.glass_texture);
        }
        if self.toast >= 0 {
            self.draw_toast(&frame.overlay, frame.glass_texture);
        }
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

pub fn make_trophies(context: &Context) -> Box<dyn Concept> {
    Box::new(Trophies::new(context))
}
