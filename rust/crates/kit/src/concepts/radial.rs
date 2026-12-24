// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Radial Dial": an in-game item wheel.
//!
//! The "weapon wheel": the fastest way to pick one of eight things with a
//! thumbstick, drawn over a running game world. What makes it feel finished:
//!
//!   - the left stick's angle picks the sector, with hysteresis on both the
//!     angle and the deflection, so a thumb resting on a boundary never makes
//!     the focus flicker; the D-pad steps round the same wheel;
//!   - a needle follows the stick exactly (a spring on the angle that always
//!     takes the shortest way round) while the focused sector snaps: springs
//!     outward, takes its item's colour, glows; a ring shows the deflection;
//!   - every detent ticks, pitched by the sector and panned by where it is;
//!   - the world behind is desaturated, dimmed and slowed while the wheel is
//!     up, and returns when Circle folds the wheel into a small HUD dial;
//!   - R2 and L2 turn to a second wheel: the sectors rotate out and in one
//!     after the other; the ends of the pager refuse softly;
//!   - Cross equips: the sector flashes, a ripple leaves it, the icon flies to
//!     the frosted "Equipped" card and the previous choice slides into a
//!     short history. An empty item is dimmed, says so, and refuses.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, back_out, clamp01, cubic_in, cubic_in_out, cubic_out, lerp, ping,
    quint_out, smoothstep, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{text, upper};
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, SpringColor, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::{PI, TAU};

/// warm white: text and icon strokes
const INK: Color = Color::rgb(0xf4f0e6, 1.0);
/// resting sectors, hub, panels
const SLATE: Color = Color::rgb(0x0d131a, 1.0);
/// what dims the world
const SCRIM: Color = Color::rgb(0x060a10, 1.0);
/// the design's own accent
const AMBER: Color = Color::rgb(0xffb44a, 1.0);
/// "empty"
const ALERT: Color = Color::rgb(0xff6b5e, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
/// The wheel.
const SECTORS: i32 = 8;
const STEP: f32 = TAU / SECTORS as f32;
/// slightly left of centre: the card sits right
const CX: f32 = 760.0;
const CY: f32 = 500.0;
/// outer edge of a resting sector
const OUTER: f32 = 330.0;
const THICK: f32 = 106.0;
/// how far the focused sector springs out
const PUSH: f32 = 18.0;
/// radians between two sectors
const GAP: f32 = 0.034;
const HUB: f32 = 180.0;
/// the stick-magnitude ring, in the channel
const DEFLECTION: f32 = 204.0;
/// label distance beyond a sector's edge
const LABEL: f32 = 34.0;
const ICON: f32 = 58.0;
/// Stick selection. The deflection has two thresholds and a sector keeps the
/// focus until the direction is clearly inside another one.
const STICK_ENGAGE: f32 = 0.35;
const STICK_RELEASE: f32 = 0.22;
/// radians past the boundary, about 6 degrees
const HYSTERESIS: f32 = 0.1;
/// Turning to the other wheel.
const PAGES: i32 = 2;
const TURN_STAGGER: f32 = 0.03;
const TURN_SECTOR: f32 = 0.36;
const TURN_ANGLE: f32 = 0.55;
/// The folded wheel: a HUD dial in the bottom-left corner.
const MINI_SCALE: f32 = 0.24;
const MINI_X: f32 = 176.0;
const MINI_Y: f32 = 936.0;
/// world speed while the wheel is up
const SLOW_MOTION: f32 = 0.15;
/// The "Equipped" card.
const PANEL_X: f32 = 1400.0;
const PANEL_Y: f32 = 140.0;
const PANEL_W: f32 = 424.0;
const PANEL_H: f32 = 736.0;
const PANEL_RADIUS: f32 = 36.0;
const PANEL_PAD: f32 = 32.0;
/// centre of the big icon, from the panel top
const TILE_Y: f32 = 156.0;
const TILE: f32 = 74.0;
const ROWS_Y: f32 = 476.0;
const ROW_PITCH: f32 = 60.0;
const HISTORY: i32 = 4;
const PAGER_Y: f32 = 948.0;
static TECHNIQUES: [&str; 6] = [
    "Stick-angle selection with hysteresis on angle and deflection: no flicker at a boundary",
    "Needle and focus rim on angle springs that always take the shortest way round",
    "Sectors from DrawList::arc; icons built from circles, lines, arcs, stars and triangles",
    "Detent ticks pitched by sector and panned by its position; ripple and rumble on equip",
    "World dimmed, desaturated and slowed under the wheel; frosted card through Frame::glass",
    "Wheel folds into a HUD dial with one transform; sectors rotate out and in when paging",
];
/// The stick is held while a step waits, so the pictures show analog aiming:
/// in "stick" it rests 12 degrees off the sector's centre and the needle shows
/// it; in "empty" it points at the tonic and Cross has just been refused.
static TOUR: [TourStep; 13] = [
    TourStep {
        wait: 0.35,
        press: 0,
        nav: Direction::None,
        capture: "",
        stick_x: 0.42,
        stick_y: -0.72,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "stick",
        stick_x: 0.83,
        stick_y: 0.18,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::None,
        capture: "equip",
        stick_x: 0.83,
        stick_y: 0.18,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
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
        capture: "signals",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "",
        stick_x: -0.6,
        stick_y: 0.6,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.12,
        press: 0,
        nav: Direction::None,
        capture: "empty",
        stick_x: -0.6,
        stick_y: 0.6,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "closed",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::None,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Icon {
    #[default]
    Lantern,
    Rope,
    Map,
    Compass,
    Flare,
    Tonic,
    Hook,
    Camera,
    Beacon,
    Follow,
    Wait,
    Danger,
    Gather,
    Camp,
    Thanks,
    Cheer,
}

#[derive(Clone, Copy, Default)]
struct Item {
    name: &'static str,
    blurb: &'static str,
    /// -1: not counted; 0: none left, cannot be equipped
    count: i32,
    tint: u32,
    icon: Icon,
}

static PAGE_NAMES: [&str; 2] = ["Tools", "Signals"];
static PAGE_LINES: [&str; 2] = ["What you carry", "What you say"];
/// Sector 0 is at 12 o'clock; the others follow clockwise.
static ITEMS: [[Item; 8]; 2] = [
    [
        Item {
            name: "Lantern",
            blurb: "Lights the path for a while",
            count: -1,
            tint: 0xffc061,
            icon: Icon::Lantern,
        },
        Item {
            name: "Rope",
            blurb: "Climb down any marked ledge",
            count: 3,
            tint: 0xdcb48a,
            icon: Icon::Rope,
        },
        Item {
            name: "Map",
            blurb: "Shows the charted valley",
            count: -1,
            tint: 0x8fd694,
            icon: Icon::Map,
        },
        Item {
            name: "Compass",
            blurb: "Points to your next camp",
            count: -1,
            tint: 0x7cc4ff,
            icon: Icon::Compass,
        },
        Item {
            name: "Flare",
            blurb: "Calls friends to your spot",
            count: 5,
            tint: 0xff7a59,
            icon: Icon::Flare,
        },
        Item {
            name: "Tonic",
            blurb: "Restores a little stamina",
            count: 0,
            tint: 0xe58bd0,
            icon: Icon::Tonic,
        },
        Item {
            name: "Hook",
            blurb: "Swing across narrow gaps",
            count: 1,
            tint: 0x9fe3e0,
            icon: Icon::Hook,
        },
        Item {
            name: "Camera",
            blurb: "A picture for the journal",
            count: 12,
            tint: 0xb9a2ff,
            icon: Icon::Camera,
        },
    ],
    [
        Item {
            name: "Over here",
            blurb: "Marks where you stand",
            count: -1,
            tint: 0x7cc4ff,
            icon: Icon::Beacon,
        },
        Item {
            name: "Follow",
            blurb: "Asks the party to come",
            count: -1,
            tint: 0x8fd694,
            icon: Icon::Follow,
        },
        Item {
            name: "Wait",
            blurb: "Holds everyone in place",
            count: -1,
            tint: 0xffc061,
            icon: Icon::Wait,
        },
        Item {
            name: "Danger",
            blurb: "Warns of trouble ahead",
            count: -1,
            tint: 0xff7a59,
            icon: Icon::Danger,
        },
        Item {
            name: "Gather",
            blurb: "Brings the party together",
            count: -1,
            tint: 0x9fe3e0,
            icon: Icon::Gather,
        },
        Item {
            name: "Camp",
            blurb: "Suggests a rest by the fire",
            count: -1,
            tint: 0xffa35c,
            icon: Icon::Camp,
        },
        Item {
            name: "Thanks",
            blurb: "A warm nod to a friend",
            count: -1,
            tint: 0xff8fa8,
            icon: Icon::Thanks,
        },
        Item {
            name: "Cheer",
            blurb: "Celebrates a good moment",
            count: -1,
            tint: 0xffe07a,
            icon: Icon::Cheer,
        },
    ],
];
fn item(id: i32) -> &'static Item {
    &ITEMS[(id / SECTORS) as usize][(id % SECTORS) as usize]
}

/// Folds an angle into -pi..pi: the shortest signed way from one angle to another.
fn wrap_angle(mut angle: f32) -> f32 {
    angle = (angle + PI) % TAU;
    if angle < 0.0 {
        angle += TAU;
    }
    angle - PI
}

/// Angles are clockwise from 12 o'clock, like DrawList::arc.
fn polar_x(angle: f32, radius: f32) -> f32 {
    CX + angle.sin() * radius
}

fn polar_y(angle: f32, radius: f32) -> f32 {
    CY - angle.cos() * radius
}

fn sector_angle(sector: i32) -> f32 {
    sector as f32 * STEP
}

/// The sector a stick direction selects. The current sector's zone is widened
/// by kHysteresis on both sides, so the direction has to be clearly inside a
/// neighbour before the focus leaves.
fn pick_sector(current: i32, angle: f32) -> i32 {
    if wrap_angle(angle - sector_angle(current)).abs() <= STEP * 0.5 + HYSTERESIS {
        return current;
    }
    let nearest = (wrap_angle(angle) / STEP).round() as i64 as i32;
    (nearest % SECTORS + SECTORS) % SECTORS
}

/// The backdrop under the wheel: toward grey, then toward the scrim.
fn subdue(colour: Color, amount: f32) -> Color {
    let grey = colour.r * 0.3 + colour.g * 0.59 + colour.b * 0.11;
    let flat = mix(colour, Color::new(grey, grey, grey, 1.0), 0.5 * amount);
    mix(flat, SCRIM, 0.3 * amount)
}

/// One icon, centred on (x, y), designed in a 56 unit box and drawn `size`
/// wide. `ink` is the stroke colour, `spot` the one coloured detail. Everything
/// is a kit shape, so icons stay sharp at any scale and can take any colour.
fn draw_icon(list: &DrawList, icon: Icon, x: f32, y: f32, size: f32, ink: Color, spot: Color) {
    let k = size / 56.0;
    match icon {
        Icon::Lantern => {
            list.arc(x, y - 13.0 * k, 11.0 * k, 3.0 * k, -PI * 0.5, PI, ink, true);
            list.rounded_rect(
                Rect::new(x - 12.0 * k, y - 14.0 * k, 24.0 * k, 6.0 * k),
                2.0 * k,
                ink,
            );
            list.bordered_rect(
                Rect::new(x - 10.0 * k, y - 9.0 * k, 20.0 * k, 24.0 * k),
                4.0 * k,
                CLEAR,
                3.0 * k,
                ink,
            );
            list.circle(x, y + 4.0 * k, 5.0 * k, spot);
            list.rounded_rect(
                Rect::new(x - 13.0 * k, y + 15.0 * k, 26.0 * k, 6.0 * k),
                2.0 * k,
                ink,
            );
        }
        Icon::Rope => {
            for turn in 0_i32..3 {
                list.bordered_rect(
                    Rect::new(
                        x - 20.0 * k,
                        y - 22.0 * k + turn as f32 * 11.0 * k,
                        40.0 * k,
                        15.0 * k,
                    ),
                    7.5 * k,
                    CLEAR,
                    4.0 * k,
                    ink,
                );
            }
            list.line(
                x + 12.0 * k,
                y + 14.0 * k,
                x + 20.0 * k,
                y + 22.0 * k,
                4.0 * k,
                ink,
            );
            list.circle(x + 20.0 * k, y + 22.0 * k, 4.5 * k, spot);
        }
        Icon::Map => {
            list.bordered_rect(
                Rect::new(x - 24.0 * k, y - 18.0 * k, 48.0 * k, 36.0 * k),
                4.0 * k,
                CLEAR,
                3.0 * k,
                ink,
            );
            list.line(
                x - 8.0 * k,
                y - 14.0 * k,
                x - 8.0 * k,
                y + 14.0 * k,
                2.0 * k,
                ink.with_alpha(0.55),
            );
            list.line(
                x + 8.0 * k,
                y - 14.0 * k,
                x + 8.0 * k,
                y + 14.0 * k,
                2.0 * k,
                ink.with_alpha(0.55),
            );
            list.circle(x - 16.0 * k, y + 8.0 * k, 2.5 * k, ink);
            list.circle(x - 3.0 * k, y + 5.0 * k, 2.5 * k, ink);
            list.circle(x + 3.0 * k, y - 3.0 * k, 2.5 * k, ink);
            list.line(
                x + 12.0 * k,
                y - 11.0 * k,
                x + 19.0 * k,
                y - 4.0 * k,
                3.0 * k,
                spot,
            );
            list.line(
                x + 12.0 * k,
                y - 4.0 * k,
                x + 19.0 * k,
                y - 11.0 * k,
                3.0 * k,
                spot,
            );
        }
        Icon::Compass => {
            list.ring(x, y, 24.0 * k, 3.5 * k, ink);
            list.line(x, y, x + 9.0 * k, y - 12.0 * k, 6.0 * k, spot);
            list.line(x, y, x - 9.0 * k, y + 12.0 * k, 6.0 * k, ink);
            list.circle(x, y, 2.5 * k, SLATE);
        }
        Icon::Flare => {
            list.line(
                x - 20.0 * k,
                y + 20.0 * k,
                x + 2.0 * k,
                y - 2.0 * k,
                6.0 * k,
                ink,
            );
            list.star(x + 10.0 * k, y - 10.0 * k, 15.0 * k, spot, 0.0);
            list.circle(x + 23.0 * k, y + 8.0 * k, 2.5 * k, ink);
            list.circle(x - 9.0 * k, y - 21.0 * k, 2.5 * k, ink);
        }
        Icon::Tonic => {
            list.rounded_rect(
                Rect::new(x - 7.0 * k, y - 26.0 * k, 14.0 * k, 6.0 * k),
                2.0 * k,
                spot,
            );
            list.rounded_rect(
                Rect::new(x - 5.0 * k, y - 19.0 * k, 10.0 * k, 12.0 * k),
                1.0 * k,
                ink,
            );
            list.ring(x, y + 8.0 * k, 17.0 * k, 3.5 * k, ink);
            list.circle(x, y + 11.0 * k, 8.0 * k, spot);
        }
        Icon::Hook => {
            list.ring(x, y - 20.0 * k, 6.0 * k, 3.0 * k, ink);
            list.line(x, y - 14.0 * k, x, y + 17.0 * k, 4.5 * k, ink);
            list.arc(x, y + 2.0 * k, 18.0 * k, 4.5 * k, PI * 0.5, PI, ink, true);
            list.triangle(
                Rect::new(x - 21.75 * k, y - 10.0 * k, 12.0 * k, 12.0 * k),
                spot,
                0.0,
                0.0,
            );
            list.triangle(
                Rect::new(x + 9.75 * k, y - 10.0 * k, 12.0 * k, 12.0 * k),
                spot,
                0.0,
                0.0,
            );
        }
        Icon::Camera => {
            list.rounded_rect(
                Rect::new(x - 10.0 * k, y - 21.0 * k, 20.0 * k, 10.0 * k),
                3.0 * k,
                ink,
            );
            list.bordered_rect(
                Rect::new(x - 25.0 * k, y - 14.0 * k, 50.0 * k, 34.0 * k),
                6.0 * k,
                CLEAR,
                3.5 * k,
                ink,
            );
            list.ring(x, y + 3.0 * k, 10.0 * k, 3.5 * k, ink);
            list.circle(x, y + 3.0 * k, 3.5 * k, spot);
            list.circle(x + 17.0 * k, y - 6.0 * k, 2.5 * k, ink);
        }
        Icon::Beacon => {
            list.arc(
                x,
                y + 12.0 * k,
                34.0 * k,
                3.5 * k,
                -PI * 0.25,
                PI * 0.5,
                ink,
                true,
            );
            list.arc(
                x,
                y + 12.0 * k,
                22.0 * k,
                3.5 * k,
                -PI * 0.25,
                PI * 0.5,
                ink,
                true,
            );
            list.circle(x, y + 12.0 * k, 7.0 * k, spot);
        }
        Icon::Follow => {
            list.line(x - 17.0 * k, y - 14.0 * k, x - 3.0 * k, y, 5.0 * k, ink);
            list.line(x - 3.0 * k, y, x - 17.0 * k, y + 14.0 * k, 5.0 * k, ink);
            list.line(x + 3.0 * k, y - 14.0 * k, x + 17.0 * k, y, 5.0 * k, spot);
            list.line(x + 17.0 * k, y, x + 3.0 * k, y + 14.0 * k, 5.0 * k, spot);
        }
        Icon::Wait => {
            list.ring(x, y, 25.0 * k, 3.5 * k, ink);
            list.rounded_rect(
                Rect::new(x - 10.0 * k, y - 11.0 * k, 7.0 * k, 22.0 * k),
                2.0 * k,
                spot,
            );
            list.rounded_rect(
                Rect::new(x + 3.0 * k, y - 11.0 * k, 7.0 * k, 22.0 * k),
                2.0 * k,
                spot,
            );
        }
        Icon::Danger => {
            list.triangle(
                Rect::new(x - 26.0 * k, y - 24.0 * k, 52.0 * k, 46.0 * k),
                ink,
                4.0 * k,
                0.0,
            );
            list.line(x, y - 7.0 * k, x, y + 5.0 * k, 4.5 * k, spot);
            list.circle(x, y + 13.0 * k, 2.8 * k, spot);
        }
        Icon::Gather => {
            list.ring(x, y, 26.0 * k, 2.5 * k, ink.with_alpha(0.5));
            list.circle(x, y - 13.0 * k, 6.0 * k, ink);
            list.circle(x - 12.0 * k, y + 8.0 * k, 6.0 * k, ink);
            list.circle(x + 12.0 * k, y + 8.0 * k, 6.0 * k, ink);
            list.circle(x, y + 1.0 * k, 3.5 * k, spot);
        }
        Icon::Camp => {
            list.triangle(
                Rect::new(x - 11.0 * k, y - 24.0 * k, 22.0 * k, 30.0 * k),
                spot,
                0.0,
                0.0,
            );
            list.line(
                x - 19.0 * k,
                y + 19.0 * k,
                x + 19.0 * k,
                y + 9.0 * k,
                5.0 * k,
                ink,
            );
            list.line(
                x - 19.0 * k,
                y + 9.0 * k,
                x + 19.0 * k,
                y + 19.0 * k,
                5.0 * k,
                ink,
            );
        }
        Icon::Thanks => {
            list.rotated_rect(
                Rect::new(x - 11.0 * k, y - 8.0 * k, 22.0 * k, 22.0 * k),
                2.0 * k,
                PI * 0.25,
                spot,
            );
            list.circle(x - 7.8 * k, y - 4.8 * k, 11.0 * k, spot);
            list.circle(x + 7.8 * k, y - 4.8 * k, 11.0 * k, spot);
        }
        Icon::Cheer => {
            list.star(x - 4.0 * k, y + 3.0 * k, 21.0 * k, ink, 0.0);
            list.star(x + 18.0 * k, y - 16.0 * k, 9.0 * k, spot, 0.0);
            list.star(x + 19.0 * k, y + 16.0 * k, 5.0 * k, spot, 0.0);
        }
    }
}

/// Which wheel a sector shows while the pages turn, how far it has rotated
/// and how visible it is. Each sector runs the same out-and-in a little
/// after the one before it, so the turn travels round the wheel.
#[derive(Clone, Copy, Default)]
struct RadialPose {
    page: i32,
    rotation: f32,
    alpha: f32,
}

struct Radial {
    context: Context,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// the backdrop's clock: slows under the wheel
    world_time: f32,
    open: bool,
    /// 0 folded into the HUD, 1 open
    open_amount: Spring,
    page: i32,
    focus: i32,
    /// the stick is past the threshold and aims
    stick_engaged: bool,
    stick_angle: f32,
    /// angle: the stick's direction, or the focus
    needle: Spring,
    /// angle of the gliding focus bracket
    rim: Spring,
    /// 0..1 for the ring round the hub
    deflection: Spring,
    lift: [Bounce; 8],
    /// follows the focused item's colour
    accent: SpringColor,
    /// the item the hub describes
    hub_shown: i32,
    /// ... and the one it is fading out
    hub_previous: i32,
    hub: Timer,
    /// the page turn
    turn: Timer,
    turn_from: i32,
    turn_direction: f32,
    page_position: Spring,
    page_nudge: Pulse,
    page_nudge_direction: f32,
    flash: Pulse,
    refuse: Pulse,
    ripple: Timer,
    ripple_sector: i32,
    ripple_tint: u32,
    equipped: i32,
    equipped_previous: i32,
    /// the sector the equipped icon flies from
    equip_from: i32,
    equip: Timer,
    card_flash: Pulse,
    /// the card's slot ring, eased to the equipped item
    slot_tint: SpringColor,
    /// newest first; one spare row to fade out
    history: [i32; (HISTORY + 1) as usize],
    history_count: i32,
    history_slide: Spring,
}

impl Radial {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            world_time: 0.0,
            open: true,
            open_amount: Spring::default(),
            page: 0,
            focus: 0,
            stick_engaged: false,
            stick_angle: 0.0,
            needle: Spring::default(),
            rim: Spring::default(),
            deflection: Spring::default(),
            lift: [Bounce::DEFAULT; 8],
            accent: SpringColor::default(),
            hub_shown: 0,
            hub_previous: 0,
            hub: Timer::default(),
            turn: Timer::default(),
            turn_from: 0,
            turn_direction: 1.0,
            page_position: Spring::default(),
            page_nudge: Pulse::default(),
            page_nudge_direction: 0.0,
            flash: Pulse::default(),
            refuse: Pulse::default(),
            ripple: Timer::default(),
            ripple_sector: 0,
            ripple_tint: 0xffffff,
            equipped: 0,
            equipped_previous: 0,
            equip_from: 0,
            equip: Timer::default(),
            card_flash: Pulse::default(),
            slot_tint: SpringColor::default(),
            history: [0; 5],
            history_count: 0,
            history_slide: Spring::default(),
        };
        this.open_amount.snap(1.0);
        this.lift[0].snap(1.0);
        this.accent.snap(Color::rgb(item(0).tint, 1.0));
        this.slot_tint
            .snap(Color::rgb(item(this.equipped).tint, 1.0));
        // The slot is never empty: the player arrives mid-journey.
        this.history = [1, 8, 3, 4, 0];
        this.history_count = HISTORY;
        this
    }

    fn focused_id(&self) -> i32 {
        self.page * SECTORS + self.focus
    }

    /// Moves an angle spring toward `angle` by the shortest way round, and
    /// keeps its value near zero so it cannot lose precision over a session.
    fn chase(spring: &mut Spring, angle: f32, dt: f32, omega: f32) {
        spring.target = spring.value + wrap_angle(angle - spring.value);
        spring.update(dt, omega);
        if spring.value.abs() > PI {
            let turn = if spring.value > 0.0 { -TAU } else { TAU };
            spring.value += turn;
            spring.target += turn;
        }
    }

    /// Where a sector's icon sits at rest: used for panning and the fly-out.
    fn icon_x(sector: i32) -> f32 {
        polar_x(sector_angle(sector), OUTER - THICK * 0.5)
    }

    fn icon_y(sector: i32) -> f32 {
        polar_y(sector_angle(sector), OUTER - THICK * 0.5)
    }

    fn set_focus(&mut self, sector: i32, feedback: &mut Feedback) {
        self.focus = sector;
        // One detent of the dial: each sector has its own note and its own
        // place between the speakers.
        feedback.play(
            Cue::Tick,
            0.9 + 0.04 * sector as f32,
            pan_for_x(Self::icon_x(sector)),
            1.0,
        );
    }

    fn refuse(&mut self, feedback: &mut Feedback) {
        feedback.play(Cue::Error, 1.0, pan_for_x(Self::icon_x(self.focus)), 0.6);
        feedback.rumble(0.25, 0.05);
        self.refuse.trigger(1.0);
    }

    fn open_wheel(&mut self, feedback: &mut Feedback) {
        self.open = true;
        // The input that opens the wheel does nothing else, except that a
        // stick already points somewhere: the wheel opens on that sector.
        if self.stick_engaged {
            self.focus = pick_sector(self.focus, self.stick_angle);
        }
        feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
    }

    fn update_open(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if self.stick_engaged {
            // The stick owns the focus while it is deflected. The shell also
            // turns a pushed stick into `nav` presses; they are ignored here,
            // or one push would both aim and step.
            let sector = pick_sector(self.focus, self.stick_angle);
            if sector != self.focus {
                self.set_focus(sector, feedback);
            }
        } else if input.nav != Direction::None {
            self.step(input, feedback);
        }
        if input.is_pressed(Action::JumpNext) {
            self.turn_page(1, feedback);
        } else if input.is_pressed(Action::JumpPrev) {
            self.turn_page(-1, feedback);
        }
        if input.is_pressed(Action::Confirm) {
            self.equip(feedback);
        }
        if input.is_pressed(Action::Back) {
            self.open = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    /// D-pad: right and left turn the dial one detent and wrap, because a
    /// wheel has no end. Up and down head for the top and the bottom sector by
    /// the shorter side and refuse softly once there.
    fn step(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let mut direction: i32 = 0;
        match input.nav {
            Direction::Right => {
                direction = 1;
            }
            Direction::Left => {
                direction = -1;
            }
            Direction::Up | Direction::Down => {
                let goal = if input.nav == Direction::Up {
                    0
                } else {
                    SECTORS / 2
                };
                let clockwise = ((goal - self.focus) % SECTORS + SECTORS) % SECTORS;
                if clockwise != 0 {
                    direction = if clockwise <= SECTORS / 2 { 1 } else { -1 };
                }
            }
            Direction::None => {
                return;
            }
        }
        if direction != 0 {
            self.set_focus((self.focus + direction + SECTORS) % SECTORS, feedback);
        } else if !input.nav_repeat {
            self.refuse(feedback);
        }
    }

    fn turn_page(&mut self, direction: i32, feedback: &mut Feedback) {
        let next = self.page + direction;
        if !(0..PAGES).contains(&next) {
            feedback.play(Cue::Error, 1.0, 0.0, 0.6);
            feedback.rumble(0.25, 0.05);
            self.page_nudge.trigger(1.0);
            self.page_nudge_direction = direction as f32;
            return;
        }
        self.turn_from = self.page;
        self.turn_direction = direction as f32;
        self.page = next;
        self.turn
            .start(if self.context.settings.get().reduced_motion {
                0.2
            } else {
                TURN_STAGGER * (SECTORS - 1) as f32 + TURN_SECTOR
            });
        feedback.play(Cue::Tab, if direction > 0 { 1.06 } else { 0.94 }, 0.0, 1.0);
    }

    fn equip(&mut self, feedback: &mut Feedback) {
        let id = self.focused_id();
        if item(id).count == 0 {
            self.refuse(feedback); // nothing left: the hub already says so
            return;
        }
        self.flash.trigger(1.0);
        self.ripple.start(0.75);
        self.ripple_sector = self.focus;
        self.ripple_tint = item(id).tint;
        self.card_flash.trigger(1.0);
        feedback.play(Cue::Select, 1.0, pan_for_x(Self::icon_x(self.focus)), 1.0);
        feedback.rumble(0.3, 0.06);
        if id == self.equipped {
            return;
        }
        // The previous choice becomes the newest line of the history.
        for i in (1..=HISTORY).rev() {
            self.history[i as usize] = self.history[(i - 1) as usize];
        }
        self.history[0] = self.equipped;
        self.history_count = (self.history_count + 1).min(HISTORY + 1);
        self.history_slide.snap(-1.0);
        self.history_slide.target = 0.0;
        self.equipped_previous = self.equipped;
        self.equipped = id;
        self.equip_from = self.focus;
        self.equip
            .start(if self.context.settings.get().reduced_motion {
                0.15
            } else {
                0.5
            });
    }

    fn draw_header(&self, list: &DrawList, open: f32) {
        let fonts = &self.context.fonts;
        let calm = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 0, 0.05, 0.5) * open;
        if in_ <= 0.01 {
            return;
        }
        list.push_opacity(in_);
        let rise = if calm { 0.0 } else { 14.0 * (1.0 - in_) };
        text(
            list,
            &fonts.semibold,
            "QUICK DIAL",
            96.0,
            116.0 - rise,
            18.0,
            self.accent.value(1.0),
            Align::Left,
            4.0,
        );
        let title = |page: i32, alpha: f32, slide: f32| {
            if alpha <= 0.01 {
                return;
            }
            list.push_opacity(alpha);
            text(
                list,
                &fonts.display,
                PAGE_NAMES[page as usize],
                92.0 + slide,
                184.0 - rise,
                64.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                PAGE_LINES[page as usize],
                96.0 + slide,
                226.0 - rise,
                24.0,
                INK.with_alpha(0.7),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        };
        if self.turn.running {
            // The old name leaves the way the sectors turn; the new one follows.
            let t = self.turn.progress();
            let way = if calm { 0.0 } else { self.turn_direction };
            let arrive = clamp01((t - 0.3) / 0.7);
            title(
                self.turn_from,
                1.0 - smoothstep(t * 2.5),
                way * 30.0 * cubic_in(clamp01(t * 2.5)),
            );
            title(
                self.page,
                smoothstep(arrive),
                -way * 36.0 * (1.0 - quint_out(arrive)),
            );
        } else {
            title(self.page, 1.0, 0.0);
        }
        list.pop_opacity();
    }

    /// The whole wheel. `morph` runs from the folded HUD dial (0) to the open
    /// wheel (1): one transform moves and scales everything, and the detail a
    /// small dial cannot carry (icons, labels, hub text) fades with it.
    fn draw_wheel(&self, list: &DrawList, morph: f32, opacity: f32) {
        if opacity <= 0.01 {
            return;
        }
        let scale = lerp(MINI_SCALE, 1.0, morph);
        list.push_transform(
            scale,
            CX,
            CY,
            (MINI_X - CX) * (1.0 - morph),
            (MINI_Y - CY) * (1.0 - morph),
        );
        list.push_opacity(opacity);
        let detail = smoothstep((morph - 0.3) / 0.7);
        // A soft dark disc under everything lifts the wheel off the world.
        list.shadow(
            Rect::new(CX - OUTER, CY - OUTER + 14.0, OUTER * 2.0, OUTER * 2.0),
            OUTER,
            90.0,
            Color::rgb(0x000000, 0.42),
        );
        for i in 0..SECTORS {
            if i != self.focus {
                self.draw_sector(list, i, detail);
            }
        }
        self.draw_sector(list, self.focus, detail); // last: its glow lies over its neighbours
        self.draw_rim(list, detail);
        self.draw_ripple(list);
        self.draw_hub(list, detail);
        list.pop_opacity();
        list.pop_transform();
    }

    fn pose(&self, sector: i32) -> RadialPose {
        if !self.turn.running {
            return RadialPose {
                page: self.page,
                rotation: 0.0,
                alpha: 1.0,
            };
        }
        let calm = self.context.settings.get().reduced_motion;
        let local = if calm {
            self.turn.progress()
        } else {
            clamp01((self.turn.elapsed - sector as f32 * TURN_STAGGER) / TURN_SECTOR)
        };
        let swing = if calm {
            0.0
        } else {
            self.turn_direction * TURN_ANGLE
        };
        if local < 0.5 {
            let out = cubic_in(local * 2.0);
            return RadialPose {
                page: self.turn_from,
                rotation: swing * out,
                alpha: 1.0 - out,
            };
        }
        let in_ = cubic_out(local * 2.0 - 1.0);
        RadialPose {
            page: self.page,
            rotation: -swing * (1.0 - in_),
            alpha: in_,
        }
    }

    fn draw_sector(&self, list: &DrawList, sector: i32, detail: f32) {
        let fonts = &self.context.fonts;
        let calm = self.context.settings.get().reduced_motion;
        let p = self.pose(sector);
        let in_ = if calm {
            cubic_out(self.age / 0.25)
        } else {
            stagger(self.age - 0.12, sector, 0.045, 0.45)
        };
        if p.alpha * in_ <= 0.01 {
            return;
        }
        let it = &ITEMS[p.page as usize][sector as usize];
        let tint = Color::rgb(it.tint, 1.0);
        let focused = sector == self.focus;
        let empty = it.count == 0;
        let lift = self.lift[sector as usize].value * detail;
        let lit = clamp01(lift);
        let mut angle = sector_angle(sector) + p.rotation;
        if focused {
            angle += shake(self.refuse.value, self.clock, 0.05, 9.0);
        } // a refusal rattles it
        let outer = OUTER + PUSH * lift - (if calm { 0.0 } else { 44.0 * (1.0 - in_) });
        let start = angle - STEP * 0.5 + GAP * 0.5;
        let sweep = STEP - GAP;
        let middle = outer - THICK * 0.5;
        list.push_opacity(p.alpha * in_);
        if lit > 0.02 {
            // Light spilling from the focused sector, in its own colour: a
            // soft pool under it, then wider, fainter copies of its shape.
            let breath = if calm {
                0.85
            } else {
                0.75 + 0.25 * breathe(self.clock, 2.4)
            };
            list.glow(
                Rect::new(
                    polar_x(angle, middle) - 56.0,
                    polar_y(angle, middle) - 56.0,
                    112.0,
                    112.0,
                ),
                56.0,
                130.0,
                tint.with_alpha(0.3 * lit * breath),
            );
            const SPREAD: [f32; 3] = [6.0, 14.0, 24.0];
            const STRENGTH: [f32; 3] = [0.2, 0.11, 0.05];
            for g in 0_i32..3 {
                let wider = SPREAD[g as usize] / middle;
                list.arc(
                    CX,
                    CY,
                    outer + SPREAD[g as usize],
                    THICK + 2.0 * SPREAD[g as usize],
                    start - wider,
                    sweep + 2.0 * wider,
                    tint.with_alpha(STRENGTH[g as usize] * lit * breath),
                    false,
                );
            }
        }
        // Folded into the HUD the dial is too small for icons, so it shows
        // one thing only: which sector holds what is equipped.
        let held = p.page * SECTORS + sector == self.equipped;
        let folded = if held {
            tint
        } else {
            Color::rgb(0x3a4654, 0.92)
        };
        let mut fill = mix(
            mix(folded, SLATE.with_alpha(0.74), detail),
            tint.with_alpha(if empty { 0.6 } else { 0.97 }),
            lit,
        );
        if focused {
            fill = mix(fill, INK, 0.8 * self.flash.value);
        }
        list.arc(CX, CY, outer, THICK, start, sweep, fill, false);
        // A hairline of light on the outer edge gives the resting ring a form.
        list.arc(
            CX,
            CY,
            outer,
            2.5,
            start,
            sweep,
            INK.with_alpha(0.14 + 0.3 * lit),
            false,
        );
        if detail > 0.01 {
            // What is equipped keeps a pip on the inner edge of its sector.
            if held && lit < 0.99 {
                list.arc(
                    CX,
                    CY,
                    outer - THICK + 7.0,
                    4.0,
                    angle - 0.16,
                    0.32,
                    tint.with_alpha(detail * (1.0 - lit)),
                    true,
                );
            }
            // On the lit sector the icon turns dark and its coloured detail
            // white, so it keeps its contrast against the item's colour.
            let dim = if empty { 0.38 } else { 1.0 };
            let ink = mix(INK, SLATE, lit).with_alpha(dim);
            let spot = mix(tint, INK, lit).with_alpha(dim);
            list.push_opacity(detail);
            draw_icon(
                list,
                it.icon,
                polar_x(angle, middle),
                polar_y(angle, middle),
                ICON * (1.0 + 0.12 * lift),
                ink,
                spot,
            );
            // The label continues the sector's direction and is anchored on
            // the side facing the wheel, so no label ever grows into it.
            let side = angle.sin();
            let up = angle.cos();
            let align = if side > 0.3 {
                Align::Left
            } else if side < -0.3 {
                Align::Right
            } else {
                Align::Center
            };
            const SIZE: f32 = 24.0;
            text(
                list,
                &fonts.semibold,
                it.name,
                polar_x(angle, outer + LABEL),
                polar_y(angle, outer + LABEL) + SIZE * 0.35 * (1.0 - up),
                SIZE,
                INK.with_alpha((0.7 + 0.3 * lit) * (if empty { 0.6 } else { 1.0 })),
                align,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    /// The focus highlight is its own object: a bright bracket that glides
    /// round the rim from sector to sector, ahead of the sectors' own springs.
    fn draw_rim(&self, list: &DrawList, detail: f32) {
        let in_ = stagger(self.age, 11, 0.045, 0.4) * detail;
        if in_ <= 0.01 {
            return;
        }
        let sweep = (STEP - GAP) * 0.82;
        list.arc(
            CX,
            CY,
            OUTER + PUSH + 15.0,
            4.0,
            self.rim.value - sweep * 0.5,
            sweep,
            mix(self.accent.value(1.0), INK, 0.35).with_alpha(in_),
            true,
        );
    }

    fn draw_ripple(&self, list: &DrawList) {
        if !self.ripple.running || self.context.settings.get().reduced_motion {
            return;
        }
        let tint = mix(Color::rgb(self.ripple_tint, 1.0), INK, 0.3);
        let centre = sector_angle(self.ripple_sector);
        // Two rings, the second a beat behind: a wave rather than a flash.
        for ring in 0_i32..2 {
            let t =
                clamp01((self.ripple.progress() - 0.18 * ring as f32) / (1.0 - 0.18 * ring as f32));
            if t <= 0.0 {
                continue;
            }
            let radius = OUTER + PUSH + 20.0 + 110.0 * cubic_out(t);
            let sweep = (STEP - GAP) * (1.0 + 0.25 * t);
            list.arc(
                CX,
                CY,
                radius,
                lerp(10.0, 2.0, t),
                centre - sweep * 0.5,
                sweep,
                tint.with_alpha((1.0 - t) * (if ring == 0 { 0.85 } else { 0.5 })),
                true,
            );
        }
    }

    fn draw_hub(&self, list: &DrawList, detail: f32) {
        let calm = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 1, 0.05, 0.5);
        let accent = self.accent.value(1.0);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(CX - HUB, CY - HUB + 10.0, HUB * 2.0, HUB * 2.0),
            HUB,
            36.0,
            Color::rgb(0x000000, 0.5),
        );
        list.circle(CX, CY, HUB, SLATE.with_alpha(0.9));
        list.ring(CX, CY, HUB, 2.0, INK.with_alpha(0.14));
        list.push_opacity(detail);
        // How far the stick is pushed: an arc that grows round the needle and
        // closes into a full ring at full deflection.
        list.ring(CX, CY, DEFLECTION, 4.0, INK.with_alpha(0.1));
        let amount = clamp01(self.deflection.value);
        if amount > 0.01 {
            list.arc(
                CX,
                CY,
                DEFLECTION,
                4.0,
                self.needle.value - PI * amount,
                TAU * amount,
                accent.with_alpha(0.9),
                true,
            );
        }
        // The needle: an arrowhead in the channel between hub and sectors.
        let angle = self.needle.value;
        let tip_x = polar_x(angle, HUB + 40.0);
        let tip_y = polar_y(angle, HUB + 40.0);
        let points = [
            tip_x,
            tip_y,
            polar_x(angle + 0.07, HUB + 12.0),
            polar_y(angle + 0.07, HUB + 12.0),
            polar_x(angle - 0.07, HUB + 12.0),
            polar_y(angle - 0.07, HUB + 12.0),
        ];
        list.glow(
            Rect::new(tip_x - 10.0, tip_y - 10.0, 20.0, 20.0),
            10.0,
            22.0,
            accent.with_alpha(0.55),
        );
        list.polygon(&points, 3, INK);
        // Polygon edges are not anti-aliased; thin round lines over them are.
        for i in 0_i32..3 {
            let j = (i + 1) % 3;
            list.line(
                points[(2 * i) as usize],
                points[(2 * i + 1) as usize],
                points[(2 * j) as usize],
                points[(2 * j + 1) as usize],
                3.0,
                INK,
            );
        }
        if self.hub.running {
            // The old item leaves quickly; the new one arrives a beat later.
            let t = self.hub.progress();
            let arrive = clamp01((t - 0.2) / 0.8);
            self.draw_hub_item(
                list,
                self.hub_previous,
                1.0 - smoothstep(t * 2.4),
                if calm {
                    0.0
                } else {
                    -10.0 * cubic_in(clamp01(t * 2.4))
                },
            );
            self.draw_hub_item(
                list,
                self.hub_shown,
                smoothstep(arrive),
                if calm {
                    0.0
                } else {
                    14.0 * (1.0 - quint_out(arrive))
                },
            );
        } else {
            self.draw_hub_item(list, self.hub_shown, 1.0, 0.0);
        }
        list.pop_opacity();
        list.pop_opacity();
    }

    fn draw_hub_item(&self, list: &DrawList, id: i32, alpha: f32, let_go: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = item(id);
        let x = CX
            + (if id == self.focused_id() {
                shake(self.refuse.value, self.clock, 8.0, 9.0)
            } else {
                0.0
            });
        let y = CY + let_go;
        list.push_opacity(alpha);
        text(
            list,
            &fonts.semibold,
            &upper(PAGE_NAMES[(id / SECTORS) as usize]),
            x,
            y - 72.0,
            16.0,
            Color::rgb(it.tint, 1.0),
            Align::Center,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.name, 46.0, 300.0, 0.0),
            x,
            y - 16.0,
            46.0,
            INK,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(it.blurb, 24.0, 336.0, 0.0),
            x,
            y + 26.0,
            24.0,
            INK.with_alpha(0.78),
            Align::Center,
            0.0,
        );
        self.draw_quantity(
            list,
            id,
            x,
            y + 54.0,
            if id == self.focused_id() {
                self.refuse.value
            } else {
                0.0
            },
        );
        list.pop_opacity();
    }

    /// The quantity pill under an item's description: a count for things that
    /// run out, a word for the rest. An empty item says so in the alert colour.
    fn draw_quantity(&self, list: &DrawList, id: i32, cx: f32, top: f32, alarm: f32) {
        let fonts = &self.context.fonts;
        let it = item(id);
        const HEIGHT: f32 = 38.0;
        let counted = it.count > 0;
        let words = if counted {
            format!("× {}", it.count)
        } else if it.count == 0 {
            String::from("NONE LEFT")
        } else {
            (if id < SECTORS { "READY" } else { "SIGNAL" }).to_string()
        };
        let size = if counted { 24.0 } else { 16.0 };
        let tracking = if counted { 0.0 } else { 3.0 };
        let width = fonts.semibold.measure(&words, size, tracking) + 36.0;
        let pill = Rect::new(cx - width * 0.5, top, width, HEIGHT);
        let empty = it.count == 0;
        let base = if empty { ALERT } else { INK };
        list.bordered_rect(
            pill,
            HEIGHT * 0.5,
            base.with_alpha(if empty { 0.16 + 0.3 * alarm } else { 0.09 }),
            1.5,
            base.with_alpha(if empty { 0.55 + 0.45 * alarm } else { 0.16 }),
        );
        // Tracking also follows the last glyph: shift half of it back to centre.
        text(
            list,
            &fonts.semibold,
            &words,
            cx + tracking * 0.5,
            top + HEIGHT * 0.5 + size * 0.36,
            size,
            if empty {
                mix(ALERT, INK, 0.35)
            } else {
                INK.with_alpha(if counted { 1.0 } else { 0.8 })
            },
            Align::Center,
            tracking,
        );
    }

    /// The folded state: the wheel has flown into the corner as a small dial;
    /// what is equipped shows in its middle, and its name beside it.
    fn draw_hud(&self, list: &DrawList, closed: f32) {
        if closed <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = item(self.equipped);
        let inner = (OUTER - THICK) * MINI_SCALE;
        list.push_opacity(smoothstep((closed - 0.4) / 0.6));
        list.circle(MINI_X, MINI_Y, inner - 5.0, SLATE.with_alpha(0.9));
        draw_icon(
            list,
            it.icon,
            MINI_X,
            MINI_Y,
            52.0,
            INK,
            Color::rgb(it.tint, 1.0),
        );
        // The game draws over any scenery: a soft shade keeps the text readable.
        let x = MINI_X + OUTER * MINI_SCALE + 24.0;
        let width = fonts.semibold.measure(it.name, 30.0, 0.0).max(150.0);
        list.shadow(
            Rect::new(x, MINI_Y - 26.0, width, 52.0),
            26.0,
            48.0,
            SCRIM.with_alpha(0.38),
        );
        text(
            list,
            &fonts.semibold,
            "EQUIPPED",
            x,
            MINI_Y - 12.0,
            16.0,
            INK.with_alpha(0.7),
            Align::Left,
            3.0,
        );
        text(
            list,
            &fonts.semibold,
            it.name,
            x,
            MINI_Y + 24.0,
            30.0,
            INK,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// Two wheels, two dots: the active one is a pill that slides between
    /// them, with the triggers that turn the page on either side.
    fn draw_pager(&self, list: &DrawList, open: f32) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 12, 0.045, 0.45) * open;
        if in_ <= 0.01 {
            return;
        }
        let style = GlyphStyle::dark();
        let position = self.page_position.value;
        let x =
            CX + shake(self.page_nudge.value, self.clock, 12.0, 8.0) * self.page_nudge_direction;
        const DOT: f32 = 15.0; // half the distance between the two dots
        const NAME: f32 = 50.0;
        const GLYPH: f32 = 36.0;
        list.push_opacity(in_);
        list.circle(x - DOT, PAGER_Y, 5.0, INK.with_alpha(0.3));
        list.circle(x + DOT, PAGER_Y, 5.0, INK.with_alpha(0.3));
        list.rounded_rect(
            Rect::new(
                x - DOT - 12.0 + 2.0 * DOT * position,
                PAGER_Y - 5.0,
                24.0,
                10.0,
            ),
            5.0,
            self.accent.value(1.0),
        );
        let left = fonts.semibold.measure(PAGE_NAMES[0], 24.0, 0.0);
        let right = fonts.semibold.measure(PAGE_NAMES[1], 24.0, 0.0);
        text(
            list,
            &fonts.semibold,
            PAGE_NAMES[0],
            x - NAME,
            PAGER_Y + 8.0,
            24.0,
            INK.with_alpha(lerp(1.0, 0.5, position)),
            Align::Right,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            PAGE_NAMES[1],
            x + NAME,
            PAGER_Y + 8.0,
            24.0,
            INK.with_alpha(lerp(0.5, 1.0, position)),
            Align::Left,
            0.0,
        );
        // A trigger that has nowhere to go is dimmed: disabled is visible.
        list.push_opacity(lerp(0.35, 1.0, position));
        draw_button(
            list,
            fonts,
            &style,
            Button::L2,
            x - NAME - left - 16.0 - button_width(Button::L2, GLYPH),
            PAGER_Y,
            GLYPH,
        );
        list.pop_opacity();
        list.push_opacity(lerp(1.0, 0.35, position));
        draw_button(
            list,
            fonts,
            &style,
            Button::R2,
            x + NAME + right + 16.0,
            PAGER_Y,
            GLYPH,
        );
        list.pop_opacity();
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList, open: f32) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let in_ = stagger(self.age, 14, 0.045, 0.5);
        // The two rows share a place, so one leaves before the other arrives.
        list.push_opacity(in_ * clamp01(open * 2.0 - 1.0));
        let opened = [
            Hint {
                button: Button::LeftStick,
                label: "Aim",
                second: Button::Dpad,
            },
            Hint {
                button: Button::Cross,
                label: "Equip",
                ..Hint::default()
            },
            Hint {
                button: Button::Circle,
                label: "Close",
                ..Hint::default()
            },
        ];
        draw_hints(
            list,
            fonts,
            &style,
            &opened,
            3,
            1824.0,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
        list.push_opacity(in_ * clamp01(1.0 - open * 2.0));
        let closed = [Hint {
            button: Button::LeftStick,
            label: "Open the dial",
            second: Button::Cross,
        }];
        draw_hints(
            list,
            fonts,
            &style,
            &closed,
            1,
            1824.0,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }

    /// The frosted card: what is equipped, and what was before it. It lives in
    /// the overlay so the glass can blur the world (and the scrim) behind it.
    fn draw_panel(&self, list: &DrawList, glass: u32, open: f32) {
        let fonts = &self.context.fonts;
        let calm = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 8, 0.06, 0.5) * open;
        if in_ <= 0.01 {
            return;
        }
        let panel = Rect::new(
            PANEL_X + (if calm { 0.0 } else { 48.0 * (1.0 - in_) }),
            PANEL_Y,
            PANEL_W,
            PANEL_H,
        );
        let tint = Color::rgb(item(self.equipped).tint, 1.0);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(panel.x, panel.y + 18.0, panel.w, panel.h),
            PANEL_RADIUS,
            50.0,
            Color::rgb(0x000000, 0.45),
        );
        if self.card_flash.value > 0.01 {
            list.glow(
                panel,
                PANEL_RADIUS,
                34.0,
                tint.with_alpha(0.4 * self.card_flash.value),
            );
        }
        list.glass(glass, panel, PANEL_RADIUS, Color::rgb(0xffffff, 1.0));
        list.rounded_rect(panel, PANEL_RADIUS, SLATE.with_alpha(0.56));
        list.bordered_rect(
            panel,
            PANEL_RADIUS,
            CLEAR,
            1.5,
            mix(INK, tint, self.card_flash.value).with_alpha(0.2 + 0.5 * self.card_flash.value),
        );
        text(
            list,
            &fonts.semibold,
            "EQUIPPED",
            panel.x + PANEL_PAD,
            panel.y + 54.0,
            16.0,
            INK.with_alpha(0.62),
            Align::Left,
            4.0,
        );
        // The slot itself stays; its colour eases to the new item's.
        let cx = panel.cx();
        let cy = panel.y + TILE_Y;
        let slot = self.slot_tint.value(1.0);
        list.glow(
            Rect::new(cx - TILE * 0.7, cy - TILE * 0.7, TILE * 1.4, TILE * 1.4),
            TILE * 0.7,
            70.0,
            slot.with_alpha(0.32),
        );
        list.circle(cx, cy, TILE, SLATE.with_alpha(0.78));
        list.ring(cx, cy, TILE, 2.5, slot.with_alpha(0.8));
        if self.equip.running {
            // The words change first; the icon appears when the one flying in
            // from the wheel lands, with a small pop.
            let t = self.equip.progress();
            let landed = clamp01((t - 0.55) / 0.45);
            let gone = 1.0 - smoothstep(t * 2.6);
            self.draw_equipped(list, panel, self.equipped_previous, gone, gone, 1.0);
            self.draw_equipped(
                list,
                panel,
                self.equipped,
                smoothstep((t - 0.15) / 0.45),
                if calm {
                    smoothstep(t)
                } else {
                    clamp01(landed * 4.0)
                },
                if calm {
                    1.0
                } else {
                    0.7 + 0.3 * back_out(landed)
                },
            );
        } else {
            self.draw_equipped(list, panel, self.equipped, 1.0, 1.0, 1.0);
        }
        list.rounded_rect(
            Rect::new(
                panel.x + PANEL_PAD,
                panel.y + 412.0,
                panel.w - 2.0 * PANEL_PAD,
                1.5,
            ),
            0.75,
            INK.with_alpha(0.14),
        );
        text(
            list,
            &fonts.semibold,
            "BEFORE THAT",
            panel.x + PANEL_PAD,
            panel.y + 454.0,
            16.0,
            INK.with_alpha(0.62),
            Align::Left,
            4.0,
        );
        // A new line pushes the others down: the list is drawn one row higher
        // and slides into place; the fifth row fades as it leaves the window.
        let top = panel.y + ROWS_Y;
        let slide = self.history_slide.value;
        list.push_clip(Rect::new(panel.x, top, panel.w, ROW_PITCH * HISTORY as f32));
        for i in 0..self.history_count {
            let mut alpha = 1.0 - 0.12 * i as f32;
            if i == 0 {
                alpha *= clamp01(1.0 + slide * 1.5);
            }
            if i == HISTORY {
                alpha *= clamp01(-slide);
            }
            if alpha <= 0.01 {
                continue;
            }
            let id = self.history[i as usize];
            let it = item(id);
            let y = top + (i as f32 + slide) * ROW_PITCH;
            let cy = y + ROW_PITCH * 0.5;
            list.push_opacity(alpha);
            list.circle(panel.x + PANEL_PAD + 22.0, cy, 22.0, INK.with_alpha(0.08));
            draw_icon(
                list,
                it.icon,
                panel.x + PANEL_PAD + 22.0,
                cy,
                30.0,
                INK,
                Color::rgb(it.tint, 1.0),
            );
            text(
                list,
                &fonts.semibold,
                it.name,
                panel.x + PANEL_PAD + 62.0,
                cy + 9.0,
                24.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                PAGE_NAMES[(id / SECTORS) as usize],
                panel.x + panel.w - PANEL_PAD,
                cy + 8.0,
                20.0,
                INK.with_alpha(0.55),
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_clip();
        // The equipped icon's flight from its sector to the card.
        if self.equip.running && !calm {
            let t = clamp01(self.equip.progress() / 0.6);
            let u = cubic_in_out(t);
            let it = item(self.equipped);
            let x = lerp(Self::icon_x(self.equip_from), cx, u);
            let y = lerp(Self::icon_y(self.equip_from), cy, u) - 70.0 * ping(u); // a shallow arc, not a straight line
            let size = lerp(ICON, 92.0 * 0.7, u);
            list.push_opacity(clamp01(t * 6.0) * (1.0 - smoothstep((t - 0.9) / 0.1)));
            list.glow(
                Rect::new(x - size * 0.3, y - size * 0.3, size * 0.6, size * 0.6),
                size * 0.3,
                size * 0.6,
                Color::rgb(it.tint, 0.5),
            );
            draw_icon(list, it.icon, x, y, size, INK, Color::rgb(it.tint, 1.0));
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    /// One item's content in the card: its words at one opacity, its icon in
    /// the slot at another, so the two can change at different moments.
    fn draw_equipped(
        &self,
        list: &DrawList,
        panel: Rect,
        id: i32,
        words: f32,
        icon: f32,
        pop: f32,
    ) {
        let fonts = &self.context.fonts;
        let it = item(id);
        let cx = panel.cx();
        let width = panel.w - 2.0 * PANEL_PAD;
        if icon > 0.01 {
            list.push_opacity(icon);
            draw_icon(
                list,
                it.icon,
                cx,
                panel.y + TILE_Y,
                92.0 * pop,
                INK,
                Color::rgb(it.tint, 1.0),
            );
            list.pop_opacity();
        }
        if words <= 0.01 {
            return;
        }
        list.push_opacity(words);
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.name, 42.0, width, 0.0),
            cx,
            panel.y + 296.0,
            42.0,
            INK,
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(it.blurb, 24.0, width, 0.0),
            cx,
            panel.y + 336.0,
            24.0,
            INK.with_alpha(0.78),
            Align::Center,
            0.0,
        );
        self.draw_quantity(list, id, cx, panel.y + 354.0, 0.0);
        list.pop_opacity();
    }
}

impl Concept for Radial {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "radial",
            name: "Radial Dial",
            tagline: "An in-game item wheel: aim with the stick, equip with one press",
            source: "src/concepts/radial.rs",
            sounds: SoundSet::Paper,
            accent: AMBER,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        // The wheel is this design: coming back to it finds it open.
        self.open = true;
        self.open_amount.snap(1.0);
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let calm = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        // The world does not stop under the wheel, it slows: the player keeps
        // a sense of where they are and the wheel reads as "in the game".
        if !calm {
            self.world_time += dt * lerp(1.0, SLOW_MOTION, self.open_amount.value);
        }
        // ---- the stick ----
        let length = (input.stick_x * input.stick_x + input.stick_y * input.stick_y)
            .sqrt()
            .min(1.0);
        let was_engaged = self.stick_engaged;
        self.stick_engaged = !input.focus_lost
            && length
                > (if was_engaged {
                    STICK_RELEASE
                } else {
                    STICK_ENGAGE
                });
        if self.stick_engaged {
            self.stick_angle = input.stick_x.atan2(-input.stick_y);
        }
        if self.open {
            self.update_open(input, feedback);
        } else if self.stick_engaged && !was_engaged
            || input.nav != Direction::None
            || input.is_pressed(Action::Confirm)
        {
            self.open_wheel(feedback);
        }
        // ---- animation state ----
        self.open_amount.target = if self.open { 1.0 } else { 0.0 };
        self.open_amount.update(dt, if calm { 40.0 } else { 13.0 });
        // The needle is the stick: while it is deflected the needle shows its
        // exact direction, otherwise it rests on the focused sector. The
        // target is always the equivalent angle nearest to where the needle
        // is, so it never goes the long way round.
        let focus_angle = sector_angle(self.focus);
        Self::chase(
            &mut self.needle,
            if self.stick_engaged {
                self.stick_angle
            } else {
                focus_angle
            },
            dt,
            if self.stick_engaged { 30.0 } else { 18.0 },
        );
        Self::chase(&mut self.rim, focus_angle, dt, 20.0);
        self.deflection.target = length;
        self.deflection.update(dt, 28.0);
        for i in 0..SECTORS {
            self.lift[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
            self.lift[i as usize].update(dt, 22.0, if calm { 1.0 } else { 0.6 });
        }
        self.accent
            .target(Color::rgb(item(self.focused_id()).tint, 1.0));
        self.accent.update(dt, 12.0);
        if self.focused_id() != self.hub_shown {
            self.hub_previous = self.hub_shown;
            self.hub_shown = self.focused_id();
            self.hub.start(if calm { 0.12 } else { 0.3 });
        }
        self.hub.update(dt);
        self.turn.update(dt);
        self.ripple.update(dt);
        self.equip.update(dt);
        self.flash.update(dt, 7.0);
        self.refuse.update(dt, 9.0);
        self.page_nudge.update(dt, 9.0);
        self.card_flash.update(dt, 4.0);
        self.slot_tint
            .target(Color::rgb(item(self.equipped).tint, 1.0));
        self.slot_tint.update(dt, 9.0);
        self.page_position.target = self.page as f32;
        self.page_position.update(dt, 16.0);
        self.history_slide
            .update(dt, if calm { 40.0 } else { 13.0 });
    }

    fn draw(&self, frame: &mut Frame) {
        let calm = self.context.settings.get().reduced_motion;
        let open = clamp01(self.open_amount.value);
        // A dusk valley stands in for the game. Under the wheel its colours
        // lose saturation and light, so the wheel owns the screen without
        // hiding where the player is.
        frame.backdrop.mode = BackdropMode::Vista;
        frame.backdrop.colors[0] = subdue(Color::rgb(0x2f5f8f, 1.0), open);
        frame.backdrop.colors[1] = subdue(Color::rgb(0xf0b27a, 1.0), open);
        frame.backdrop.colors[2] = subdue(Color::rgb(0x586c8c, 1.0), open);
        frame.backdrop.colors[3] = subdue(Color::rgb(0x18283a, 1.0), open);
        frame.backdrop.params[0] = 1.0;
        frame.backdrop.time = self.world_time;
        if open > 0.01 {
            frame.post.mode = BackdropMode::Vignette;
            frame.post.colors[0] = SCRIM;
            frame.post.params[0] = 0.5 * open;
        }
        let list = &frame.scene;
        list.rounded_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            SCRIM.with_alpha(0.46 * open),
        );
        self.draw_header(list, open);
        if calm {
            // No flight between the corner and the centre: two wheels cross-fade.
            self.draw_wheel(list, 1.0, open);
            self.draw_wheel(list, 0.0, 1.0 - open);
        } else {
            self.draw_wheel(list, open, 1.0);
        }
        self.draw_hud(list, 1.0 - open);
        self.draw_pager(list, open);
        self.draw_hints(list, open);
        if open > 0.01 {
            frame.glass = true;
            self.draw_panel(&frame.overlay, frame.glass_texture, open);
        }
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_radial(context: &Context) -> Box<dyn Concept> {
    Box::new(Radial::new(context))
}
