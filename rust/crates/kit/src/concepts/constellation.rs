// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Constellation": a skill tree drawn as a star map.
//!
//! A progression screen that is larger than the TV: twenty-four stars in three
//! branches, laid out by hand in a world of about 3000 x 1800, seen through a
//! camera that glides after the focus. What makes it feel finished:
//!
//!   - the focus moves freely in two dimensions: one small scoring function
//!     picks the best star in the pressed direction, and a compile-time check
//!     proves that no star can be stranded by the layout;
//!   - the camera is a soft spring on the focused star, the sky behind it moves
//!     in parallax, and L2 / R2 step between three zoom levels down to a view
//!     of the whole tree with the branch names written across it;
//!   - unlocking is a small event: light runs along the link from the star it
//!     came from, the star ignites with a ripple, the points count down, and
//!     the cue climbs one step of a scale for every star lit in that branch;
//!   - a frosted card explains the focused star and cross-fades as the focus
//!     moves; refusals say why, in the card, for two seconds. The HUD and the
//!     hint row are glass too, because the map slides under all of them;
//!   - refunding asks first (the safe choice is focused), then the stars go
//!     dark one after another, newest first, as the points come back.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Spring, Timer, clamp01, cubic_in, cubic_out, inverse_lerp, lerp, ping, quint_out, smoothstep,
    stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, SpringColor, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::TAU;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
/// text and resting line work
const INK: Color = Color::rgb(0xe9eeff, 1.0);
/// secondary text
const MUTED: Color = Color::rgb(0x93a0d0, 1.0);
/// the inside of an unlit star
const VOID: Color = Color::rgb(0x090d20, 1.0);
/// refusals and the refund prompt
const WARM: Color = Color::rgb(0xff9f7a, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const MARGIN: f32 = 96.0;
/// Where the camera's target lands on screen: left of centre, because the
/// info card owns the right-hand quarter.
const ANCHOR_X: f32 = 730.0;
const ANCHOR_Y: f32 = 548.0;
/// The middle of the tree, which the far zoom looks at instead of the focus.
const TREE_X: f32 = 1500.0;
const TREE_Y: f32 = 895.0;
static ZOOM_LEVELS: [f32; 3] = [0.48, 0.9, 1.3];
const ZOOM_COUNT: i32 = 3;
/// soft: travel should feel like gliding
const CAMERA_OMEGA: f32 = 6.0;
const ZOOM_OMEGA: f32 = 7.0;
/// Backdrop units per world pixel. The star layers scale this by 0.05 to 0.25,
/// so the far sky moves at about a third of the speed of the map.
const PARALLAX: f32 = 1.4 / 1080.0;
const STAR_RADIUS: f32 = 30.0;
const KEYSTONE_RADIUS: f32 = 44.0;
const ORIGIN_RADIUS: f32 = 38.0;
/// keystones: distance to the second ring
const OUTER_RING: f32 = 10.0;
/// seconds for light to run along a link
const TRAVEL: f32 = 0.55;
/// seconds the unlock ripple lives
const RIPPLE: f32 = 0.9;
/// seconds between stars going dark
const REFUND_STEP: f32 = 0.085;
/// how long a refusal explains itself
const REASON_SECONDS: f32 = 2.0;
/// the counter moves one point at a time
const POINT_STEP: f32 = 0.07;
const START_POINTS: i32 = 9;
const CARD: Rect = Rect::new(1396.0, 172.0, 428.0, 664.0);
const CARD_RADIUS: f32 = 36.0;
const CARD_PAD: f32 = 36.0;
const ROW_HEIGHT: f32 = 64.0;
const ROW_GAP: f32 = 12.0;
const HUD: Rect = Rect::new(64.0, 40.0, 652.0, 148.0);
const HUD_RADIUS: f32 = 30.0;
/// glass around the hint row
const HINT_PAD: f32 = 28.0;
/// where that glass can be, to the edge
const HINT_ROW: Rect = Rect::new(900.0, 976.0, 952.0, 104.0);
static TECHNIQUES: [&str; 6] = [
    "Free-form focus navigation: one scoring function, proven complete by a static_assert",
    "A spring camera inside push_transform, with the star backdrop moving in parallax",
    "Three zoom levels on a spring; line widths divided by the zoom so they stay crisp",
    "Unlocks that travel: light runs along the link, then the star ignites with a ripple",
    "A cue that climbs a scale as a branch fills, panned by where the star is on screen",
    "A frosted info card that cross-fades, explains refusals and hosts the refund prompt",
];
static TOUR: [TourStep; 16] = [
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.36,
        press: 0,
        nav: Direction::None,
        capture: "unlock",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.45,
        press: 0,
        nav: Direction::None,
        capture: "refusal",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: action_bit(Action::JumpNext),
        nav: Direction::None,
        capture: "overview",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "refund",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::None,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct Branch {
    name: &'static str,
    colour: Color,
    /// where the far zoom writes the name, in world space
    label_x: f32,
    label_y: f32,
}

static BRANCHES: [Branch; 4] = [
    Branch {
        name: "Origin",
        colour: Color::rgb(0xffe7b0, 1.0),
        label_x: 0.0,
        label_y: 0.0,
    },
    Branch {
        name: "Voyager",
        colour: Color::rgb(0x5ad1ff, 1.0),
        label_x: 560.0,
        label_y: 1320.0,
    },
    Branch {
        name: "Artisan",
        colour: Color::rgb(0xffb152, 1.0),
        label_x: 2440.0,
        label_y: 1320.0,
    },
    Branch {
        name: "Sentinel",
        colour: Color::rgb(0xb596ff, 1.0),
        label_x: 1500.0,
        label_y: 1790.0,
    },
];
const BRANCH_COUNT: i32 = 4;
#[derive(Clone, Copy, Default)]
struct Node {
    name: &'static str,
    effect: &'static str,
    /// world position, placed by hand
    x: f32,
    y: f32,
    branch: i32,
    cost: i32,
    keystone: bool,
    /// prerequisites: any one of them opens the star (-1: none)
    needs: [i32; 2],
}

/// Listed so that a star's prerequisites always come before it. Columns:
/// name, effect / x, y, branch, cost, keystone, prerequisites.
/// clang-format off
static NODES: [Node; 24] = [
    Node {
        name: "First Light",
        effect: "Where every path begins. Three roads lead out from here.",
        x: 1500.0,
        y: 900.0,
        branch: 0,
        cost: 0,
        keystone: false,
        needs: [-1, -1],
    },
    Node {
        name: "Drift Sails",
        effect: "Move 10% faster outside of combat.",
        x: 1210.0,
        y: 800.0,
        branch: 1,
        cost: 1,
        keystone: false,
        needs: [0, -1],
    },
    Node {
        name: "Star Chart",
        effect: "Unexplored regions appear on the map.",
        x: 960.0,
        y: 610.0,
        branch: 1,
        cost: 1,
        keystone: false,
        needs: [1, -1],
    },
    Node {
        name: "Slipstream",
        effect: "Sprinting costs no stamina for the first 4 seconds.",
        x: 940.0,
        y: 940.0,
        branch: 1,
        cost: 1,
        keystone: false,
        needs: [1, -1],
    },
    Node {
        name: "Far Horizon",
        effect: "Fast travel from anywhere to any beacon you have lit.",
        x: 660.0,
        y: 770.0,
        branch: 1,
        cost: 3,
        keystone: true,
        needs: [2, 3],
    },
    Node {
        name: "Tidal Lock",
        effect: "Dodging toward a target closes the gap twice as fast.",
        x: 760.0,
        y: 370.0,
        branch: 1,
        cost: 2,
        keystone: false,
        needs: [2, -1],
    },
    Node {
        name: "Dark Passage",
        effect: "Travel unseen at night until you strike.",
        x: 430.0,
        y: 520.0,
        branch: 1,
        cost: 2,
        keystone: false,
        needs: [4, 5],
    },
    Node {
        name: "Wayfinder",
        effect: "Hidden paths glow faintly when you are near.",
        x: 540.0,
        y: 1060.0,
        branch: 1,
        cost: 1,
        keystone: false,
        needs: [4, -1],
    },
    Node {
        name: "Long Night",
        effect: "Night lasts twice as long, and the dark makes you faster.",
        x: 360.0,
        y: 310.0,
        branch: 1,
        cost: 3,
        keystone: true,
        needs: [6, -1],
    },
    Node {
        name: "Steady Hands",
        effect: "Crafting uses 10% fewer materials.",
        x: 1790.0,
        y: 790.0,
        branch: 2,
        cost: 1,
        keystone: false,
        needs: [0, -1],
    },
    Node {
        name: "Tempered Edge",
        effect: "Blades you forge keep their edge twice as long.",
        x: 2030.0,
        y: 590.0,
        branch: 2,
        cost: 1,
        keystone: false,
        needs: [9, -1],
    },
    Node {
        name: "Fine Tools",
        effect: "Every tool gains a second trinket slot.",
        x: 2080.0,
        y: 920.0,
        branch: 2,
        cost: 1,
        keystone: false,
        needs: [9, -1],
    },
    Node {
        name: "Masterwork",
        effect: "Once a day, forge an item with no flaws at all.",
        x: 2350.0,
        y: 740.0,
        branch: 2,
        cost: 3,
        keystone: true,
        needs: [10, 11],
    },
    Node {
        name: "Hidden Seams",
        effect: "Armour you repair gains a concealed pocket.",
        x: 2240.0,
        y: 350.0,
        branch: 2,
        cost: 2,
        keystone: false,
        needs: [10, -1],
    },
    Node {
        name: "Rare Alloys",
        effect: "Ore veins sometimes yield starmetal.",
        x: 2600.0,
        y: 480.0,
        branch: 2,
        cost: 2,
        keystone: false,
        needs: [12, 13],
    },
    Node {
        name: "Salvager",
        effect: "Broken gear returns half of its materials.",
        x: 2480.0,
        y: 1040.0,
        branch: 2,
        cost: 1,
        keystone: false,
        needs: [12, -1],
    },
    Node {
        name: "Living Forge",
        effect: "Your forge keeps working while you are away.",
        x: 2700.0,
        y: 250.0,
        branch: 2,
        cost: 3,
        keystone: true,
        needs: [14, -1],
    },
    Node {
        name: "Watchfire",
        effect: "Camps you build warn you of danger nearby.",
        x: 1500.0,
        y: 1130.0,
        branch: 3,
        cost: 1,
        keystone: false,
        needs: [0, -1],
    },
    Node {
        name: "Bulwark",
        effect: "Blocking absorbs 15% more force.",
        x: 1230.0,
        y: 1270.0,
        branch: 3,
        cost: 1,
        keystone: false,
        needs: [17, -1],
    },
    Node {
        name: "Second Wind",
        effect: "Recover a little health after every guard break.",
        x: 1770.0,
        y: 1270.0,
        branch: 3,
        cost: 1,
        keystone: false,
        needs: [17, -1],
    },
    Node {
        name: "Iron Vigil",
        effect: "Nothing staggers you while you hold your ground.",
        x: 1500.0,
        y: 1370.0,
        branch: 3,
        cost: 2,
        keystone: true,
        needs: [18, 19],
    },
    Node {
        name: "Stone Skin",
        effect: "The first hit of every fight does less damage.",
        x: 960.0,
        y: 1420.0,
        branch: 3,
        cost: 1,
        keystone: false,
        needs: [18, -1],
    },
    Node {
        name: "Riposte",
        effect: "A perfect block opens the attacker to a counter.",
        x: 2040.0,
        y: 1420.0,
        branch: 3,
        cost: 1,
        keystone: false,
        needs: [19, -1],
    },
    Node {
        name: "Last Stand",
        effect: "At death's door, hold on for five more seconds.",
        x: 1500.0,
        y: 1610.0,
        branch: 3,
        cost: 2,
        keystone: true,
        needs: [20, -1],
    },
];
/// clang-format on
const NODE_COUNT: i32 = NODES.len() as i32;
fn linked(a: i32, b: i32) -> bool {
    for &need in &NODES[a as usize].needs {
        if need == b {
            return true;
        }
    }
    for &need in &NODES[b as usize].needs {
        if need == a {
            return true;
        }
    }
    false
}

///
/// Which star does "left" mean, when the stars sit anywhere? Split the vector
/// to each candidate into the distance travelled `along` the pressed direction
/// and the `side` offset across it, then:
///
///   1. drop everything behind the focus (along <= 0);
///   2. drop everything outside a cone: side / along is the tangent of the
///      angle off the axis. Strangers get 45 degrees; stars linked to the focus
///      get about 65, because following a drawn line is what the player means;
///   3. pick the lowest score = along + kSideCost * side. Counting the side
///      offset double prefers "nearly straight ahead, a little further" over
///      "closer, but well off to the side". Linked stars score at a discount,
///      so the tree's own edges win ties against a star from another branch.
///
/// Returns -1 when nothing lies that way; the caller refuses softly.
/// tan(45 degrees)
const STRANGER_CONE: f32 = 1.0;
/// tan(about 65 degrees)
const LINKED_CONE: f32 = 2.2;
const SIDE_COST: f32 = 2.0;
const LINKED_DISCOUNT: f32 = 0.45;
fn neighbour(from: i32, direction: Direction) -> i32 {
    if direction == Direction::None {
        return -1;
    }
    let dx = if direction == Direction::Right {
        1.0
    } else if direction == Direction::Left {
        -1.0
    } else {
        0.0
    };
    let dy = if direction == Direction::Down {
        1.0
    } else if direction == Direction::Up {
        -1.0
    } else {
        0.0
    };
    let mut best: i32 = -1;
    let mut best_score: f32 = 0.0;
    for i in 0..NODE_COUNT {
        if i == from {
            continue;
        }
        let vx = NODES[i as usize].x - NODES[from as usize].x;
        let vy = NODES[i as usize].y - NODES[from as usize].y;
        let along = vx * dx + vy * dy;
        let cross = vx * dy - vy * dx;
        let side = if cross < 0.0 { -cross } else { cross };
        if along <= 0.0 {
            continue;
        }
        let is_linked = linked(from, i);
        if side
            > along
                * (if is_linked {
                    LINKED_CONE
                } else {
                    STRANGER_CONE
                })
        {
            continue;
        }
        let score = (along + SIDE_COST * side) * (if is_linked { LINKED_DISCOUNT } else { 1.0 });
        if best < 0 || score < best_score {
            best = i;
            best_score = score;
        }
    }
    best
}

/// A hand-placed layout can strand a star: reachable on paper, but no
/// direction from any neighbour selects it. So a test checks the layout:
/// every star must be reachable from the origin, and the origin
/// from every star, using nothing but neighbour().
#[cfg(test)]
fn every_star_is_reachable() -> bool {
    const DIRECTIONS: [Direction; 4] = [
        Direction::Up,
        Direction::Down,
        Direction::Left,
        Direction::Right,
    ];
    let mut next = [[0; 4]; 24];
    for i in 0..NODE_COUNT {
        for d in 0_i32..4 {
            next[i as usize][d as usize] = neighbour(i, DIRECTIONS[d as usize]);
        }
    }
    for pass in 0_i32..2 {
        let mut seen = [false; 24];
        seen[0] = true;
        for _ in 0..NODE_COUNT {
            for a in 0..NODE_COUNT {
                for d in 0_i32..4 {
                    let b = next[a as usize][d as usize];
                    if b < 0 {
                        continue;
                    }
                    if pass == 0 && seen[a as usize] {
                        seen[b as usize] = true;
                    }
                    if pass == 1 && seen[b as usize] {
                        seen[a as usize] = true;
                    }
                }
            }
        }
        for &reached in &seen {
            if !reached {
                return false;
            }
        }
    }
    true
}

fn branch_size(branch: i32) -> i32 {
    let mut count: i32 = 0;
    for node in &NODES {
        count += if node.branch == branch { 1 } else { 0 };
    }
    count
}

const fn radius_of(index: i32) -> f32 {
    if index == 0 {
        ORIGIN_RADIUS
    } else if NODES[index as usize].keystone {
        KEYSTONE_RADIUS
    } else {
        STAR_RADIUS
    }
}

/// The edge of everything a star draws: where links stop and the reticle sits.
const fn extent_of(index: i32) -> f32 {
    radius_of(index)
        + (if NODES[index as usize].keystone {
            OUTER_RING
        } else {
            0.0
        })
}

/// A major scale starting low, so eight steps stay inside a pleasant range
/// (0.7 to 1.4): each star lit in a branch plays the next degree.
fn scale_pitch(step: i32) -> f32 {
    const SEMITONES: [i32; 8] = [0, 2, 4, 5, 7, 9, 11, 12];
    let index = step.clamp(0, 7);
    0.7 * 2.0_f32.powf(SEMITONES[index as usize] as f32 / 12.0)
}

fn disc(cx: f32, cy: f32, radius: f32) -> Rect {
    Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0)
}

struct Constellation {
    context: Context,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// the backdrop's clock: stops under reduced motion
    sky_time: f32,
    /// Progression.
    unlocked: [bool; 24],
    /// unlock order, so a refund can run backwards
    order: [i32; 24],
    order_count: i32,
    points: i32,
    /// what the counter says while it catches up
    shown_points: i32,
    point_step: f32,
    refunding: bool,
    refund_clock: f32,
    refund_index: i32,
    /// Per-star animation.
    /// links from the origin: entrance order
    depth: [i32; 24],
    /// seconds since each star was unlocked
    unlock_age: [f32; 24],
    /// 0 dark .. 1 burning
    lit: [Spring; 24],
    gauge: [Spring; 4],
    /// a branch was completed
    flash: [Pulse; 4],
    /// Focus, camera, card.
    focus: i32,
    zoom_level: i32,
    camera_x: Spring,
    camera_y: Spring,
    zoom: Spring,
    reticle_x: Spring,
    reticle_y: Spring,
    reticle_r: Spring,
    nebula: SpringColor,
    /// the star the card describes
    shown: i32,
    /// ... and the one it is fading out
    previous: i32,
    card: Timer,
    points_pop: Pulse,
    /// a refusal shakes the reticle
    nudge: Pulse,
    nudge_horizontal: bool,
    /// a press with nothing to do
    tap: Pulse,
    reason: String,
    /// seconds the refusal stays in the card
    reason_time: f32,
    /// The refund prompt.
    prompt_open: bool,
    prompt: Spring,
    choice: i32,
    choice_position: Spring,
}

impl Constellation {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            sky_time: 0.0,
            unlocked: [false; 24],
            order: [0; 24],
            order_count: 0,
            points: START_POINTS,
            shown_points: START_POINTS,
            point_step: 0.0,
            refunding: false,
            refund_clock: 0.0,
            refund_index: 0,
            depth: [0; 24],
            unlock_age: [0.0; 24],
            lit: [Spring::DEFAULT; 24],
            gauge: [Spring::DEFAULT; 4],
            flash: [Pulse::DEFAULT; 4],
            focus: 0,
            zoom_level: 1,
            camera_x: Spring::default(),
            camera_y: Spring::default(),
            zoom: Spring::default(),
            reticle_x: Spring::default(),
            reticle_y: Spring::default(),
            reticle_r: Spring::default(),
            nebula: SpringColor::default(),
            shown: 0,
            previous: 0,
            card: Timer::default(),
            points_pop: Pulse::default(),
            nudge: Pulse::default(),
            nudge_horizontal: true,
            tap: Pulse::default(),
            reason: String::new(),
            reason_time: 0.0,
            prompt_open: false,
            prompt: Spring::default(),
            choice: 0,
            choice_position: Spring::default(),
        };
        for i in 1..NODE_COUNT {
            this.depth[i as usize] = this.depth[NODES[i as usize].needs[0] as usize] + 1;
        }
        this.unlocked[0] = true;
        this.unlock_age[0] = 60.0;
        this.lit[0].snap(1.0);
        this.camera_x.snap(NODES[0].x);
        this.camera_y.snap(NODES[0].y);
        this.zoom.snap(ZOOM_LEVELS[this.zoom_level as usize]);
        this.reticle_x.snap(NODES[0].x);
        this.reticle_y.snap(NODES[0].y);
        this.reticle_r.snap(extent_of(0));
        this.nebula.snap(Self::nebula_for(0));
        this
    }

    fn available(&self, index: i32) -> bool {
        if self.unlocked[index as usize] {
            return false;
        }
        for &need in &NODES[index as usize].needs {
            if need >= 0 && self.unlocked[need as usize] {
                return true;
            }
        }
        false
    }

    fn count_unlocked(&self, branch: i32) -> i32 {
        let mut count: i32 = 0;
        for i in 0..NODE_COUNT {
            count += if self.unlocked[i as usize] && NODES[i as usize].branch == branch {
                1
            } else {
                0
            };
        }
        count
    }

    fn nebula_for(branch: i32) -> Color {
        // The backdrop adds this colour, so keep it well below full strength.
        mix(
            Color::rgb(0x0a1030, 1.0),
            BRANCHES[branch as usize].colour,
            0.42,
        )
    }

    fn zoom_value(&self) -> f32 {
        self.zoom.value.max(0.2)
    }

    fn screen_x(&self, world_x: f32) -> f32 {
        ANCHOR_X + (world_x - self.camera_x.value) * self.zoom_value()
    }

    fn screen_y(&self, world_y: f32) -> f32 {
        ANCHOR_Y + (world_y - self.camera_y.value) * self.zoom_value()
    }

    /// 0 while a star is under the HUD or the hint row, 1 in the open. The
    /// glass hides the star but its name would hang out below the panel, an
    /// orphan; so the name fades as its star slides under.
    fn clear_of_panels(&self, world_x: f32, world_y: f32) -> f32 {
        let sx = self.screen_x(world_x);
        let sy = self.screen_y(world_y);
        let outside = |r: Rect| -> f32 {
            let dx = (r.x - sx).max(sx - (r.x + r.w));
            let dy = (r.y - sy).max(sy - (r.y + r.h));
            clamp01(dx.max(dy) / 30.0)
        };
        outside(HUD).min(outside(HINT_ROW))
    }

    fn pan_of(&self, index: i32) -> f32 {
        pan_for_x(self.screen_x(NODES[index as usize].x))
    }

    fn update_map(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav != Direction::None {
            let next = neighbour(self.focus, input.nav);
            if next >= 0 {
                self.focus = next;
                self.reason_time = 0.0;
                // Panned by where the star is now, before the camera catches
                // up: the tick comes from the side the focus flew to. Stars
                // higher on the map sound a little higher.
                feedback.play(
                    Cue::Focus,
                    1.08 - 0.14 * NODES[next as usize].y / 1800.0,
                    self.pan_of(next),
                    1.0,
                );
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                feedback.rumble(0.25, 0.05);
                self.nudge(input.nav == Direction::Left || input.nav == Direction::Right);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.finish_refund(); // a press never waits for the cascade
            self.try_unlock(feedback);
        }
        if input.is_pressed(Action::North) {
            self.finish_refund();
            if self.order_count > 0 {
                self.prompt_open = true;
                self.choice = 0; // the safe choice
                self.choice_position.snap(0.0);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            } else {
                self.refuse("Nothing to refund yet", feedback);
            }
        }
        if input.is_pressed(Action::Back) {
            if self.focus != 0 {
                self.focus = 0;
                self.reason_time = 0.0;
                feedback.play(Cue::Back, 1.0, self.pan_of(0), 1.0);
            } else {
                self.tap.trigger(1.0);
            }
        }
        let step = (if input.is_pressed(Action::JumpNext) {
            1
        } else {
            0
        }) - (if input.is_pressed(Action::JumpPrev) {
            1
        } else {
            0
        });
        if step != 0 {
            let next = self.zoom_level + step;
            if (0..ZOOM_COUNT).contains(&next) {
                self.zoom_level = next;
                feedback.play(Cue::Slide, 0.9 + 0.1 * next as f32, 0.0, 1.0);
            } else {
                // The end of the zoom range answers like the end of a list,
                // and the lens gives a little in the direction it was pushed.
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                if !self.context.settings.get().reduced_motion {
                    self.zoom.velocity += 0.7 * step as f32 * self.zoom.target;
                }
            }
        }
    }

    fn update_prompt(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next =
                (self.choice + (if input.nav == Direction::Down { 1 } else { -1 })).clamp(0, 1);
            if next != self.choice {
                self.choice = next;
                feedback.play(Cue::Focus, 1.0, 0.4, 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.4, 0.6);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.prompt_open = false;
            if self.choice == 1 {
                self.refunding = true;
                self.refund_clock = 0.0;
                self.refund_index = 0;
                feedback.play(Cue::Undo, 1.0, 0.0, 1.0);
                feedback.rumble(0.35, 0.08);
            } else {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
            }
        } else if input.is_pressed(Action::Back) {
            self.prompt_open = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn try_unlock(&mut self, feedback: &mut Feedback) {
        let node = &NODES[self.focus as usize];
        if self.unlocked[self.focus as usize] {
            // Nothing to do, but the press is still acknowledged.
            self.tap.trigger(1.0);
            feedback.play(Cue::Tick, 1.0, self.pan_of(self.focus), 1.0);
            return;
        }
        if !self.available(self.focus) {
            let text = if node.needs[1] >= 0 {
                format!(
                    "Unlock {} or {} first",
                    NODES[node.needs[0] as usize].name, NODES[node.needs[1] as usize].name
                )
            } else {
                format!("Unlock {} first", NODES[node.needs[0] as usize].name)
            };
            self.refuse(&text, feedback);
            return;
        }
        if self.points < node.cost {
            let missing = node.cost - self.points;
            let text = format!(
                "{} more point{} needed",
                missing,
                if missing == 1 { "" } else { "s" }
            );
            self.refuse(&text, feedback);
            return;
        }
        let step = self.count_unlocked(node.branch);
        self.unlocked[self.focus as usize] = true;
        self.unlock_age[self.focus as usize] = 0.0;
        self.order[({
            let before = self.order_count;
            self.order_count += 1;
            before
        }) as usize] = self.focus;
        self.points -= node.cost;
        self.reason_time = 0.0;
        if step + 1 == branch_size(node.branch) {
            // The last star of a branch: the fanfare replaces the scale note.
            feedback.play(Cue::Complete, 1.0, 0.0, 1.0);
            feedback.rumble(0.7, 0.18);
            self.flash[node.branch as usize].trigger(1.0);
        } else {
            feedback.play(
                Cue::Connect,
                scale_pitch(step),
                self.pan_of(self.focus),
                1.0,
            );
            feedback.rumble(0.45, 0.08);
        }
    }

    fn refuse(&mut self, reason: &str, feedback: &mut Feedback) {
        self.reason = reason.to_string();
        self.reason_time = REASON_SECONDS;
        feedback.play(Cue::Invalid, 1.0, self.pan_of(self.focus), 0.8);
        feedback.rumble(0.25, 0.05);
        self.nudge(true);
    }

    fn nudge(&mut self, horizontal: bool) {
        self.nudge.trigger(1.0);
        self.nudge_horizontal = horizontal;
    }

    /// The reverse cascade: the newest star goes dark first, one per step, and
    /// its points come back with it.
    fn update_refund(&mut self, dt: f32, feedback: &mut Feedback) {
        if !self.refunding {
            return;
        }
        if self.context.settings.get().reduced_motion {
            self.finish_refund();
            return;
        }
        self.refund_clock -= dt;
        while self.refunding && self.refund_clock <= 0.0 {
            let index = self.order[(self.order_count - 1) as usize];
            // Each star answers as it dims, falling in pitch: the scale the
            // player climbed, walked back down.
            feedback.play(
                Cue::Tick,
                1.25 - 0.06 * self.refund_index as f32,
                self.pan_of(index),
                0.7,
            );
            self.refund_one();
            self.refund_index += 1;
            self.refund_clock += REFUND_STEP;
        }
    }

    fn refund_one(&mut self) {
        let index = self.order[({
            self.order_count -= 1;
            self.order_count
        }) as usize];
        self.unlocked[index as usize] = false;
        self.points += NODES[index as usize].cost;
        if self.order_count == 0 {
            self.refunding = false;
        }
    }

    fn finish_refund(&mut self) {
        while self.refunding {
            self.refund_one();
        }
    }

    fn appear(&self, index: i32) -> f32 {
        stagger(self.age, self.depth[index as usize], 0.07, 0.5)
    }

    /// The branch colour, washed toward white while the branch celebrates.
    fn tinted(&self, branch: i32) -> Color {
        mix(
            BRANCHES[branch as usize].colour,
            WHITE,
            0.75 * self.flash[branch as usize].value,
        )
    }

    fn travel(&self, age: f32) -> f32 {
        if self.context.settings.get().reduced_motion {
            1.0
        } else {
            smoothstep(age / TRAVEL)
        }
    }

    fn draw_branch_names(&self, list: &DrawList, overview: f32) {
        if overview <= 0.01 {
            return;
        }
        let in_ = stagger(self.age, 3, 0.08, 0.6);
        for b in 1..BRANCH_COUNT {
            let branch = &BRANCHES[b as usize];
            // World units: at the far zoom this is about 50 px on screen.
            text(
                list,
                &self.context.fonts.display,
                &upper(branch.name),
                branch.label_x,
                branch.label_y,
                100.0,
                self.tinted(b)
                    .with_alpha((0.42 + 0.5 * self.flash[b as usize].value) * overview * in_),
                Align::Center,
                16.0,
            );
        }
    }

    fn draw_links(&self, list: &DrawList, overview: f32) {
        // Widths are given in screen pixels and divided by the zoom, so a
        // line is as crisp at the far zoom as it is up close.
        let px = 1.0 / self.zoom_value();
        let calm = self.context.settings.get().reduced_motion;
        for n in 1..NODE_COUNT {
            let child = &NODES[n as usize];
            let colour = self.tinted(child.branch);
            for &p in &child.needs {
                if p < 0 {
                    continue;
                }
                let parent = &NODES[p as usize];
                let in_ = self.appear(n);
                // Links run from rim to rim, not centre to centre.
                let dx = child.x - parent.x;
                let dy = child.y - parent.y;
                let length = (dx * dx + dy * dy).sqrt();
                let ux = dx / length;
                let uy = dy / length;
                // A link that leaves a star steeply downward would run through
                // the name written under it, so it starts below the name.
                let steep = 64.0 * (1.0 - overview) * smoothstep((uy.abs() - 0.75) / 0.2);
                let gap_p = extent_of(p) + 9.0 + (if uy > 0.0 { steep } else { 0.0 });
                let gap_n = extent_of(n) + 9.0 + (if uy < 0.0 { steep } else { 0.0 });
                let ax = parent.x + ux * gap_p;
                let ay = parent.y + uy * gap_p;
                let bx = child.x - ux * gap_n;
                let by = child.y - uy * gap_n;
                list.line(ax, ay, bx, by, 2.0 * px, INK.with_alpha(0.14 * in_));
                if self.unlocked[p as usize] && self.unlocked[n as usize] {
                    // Light runs from the star that was lit first to the one
                    // just unlocked: a line whose far end is animated.
                    let forward = self.unlock_age[p as usize] >= self.unlock_age[n as usize];
                    let t =
                        self.travel(self.unlock_age[p as usize].min(self.unlock_age[n as usize]));
                    let sx = if forward { ax } else { bx };
                    let sy = if forward { ay } else { by };
                    let hx = lerp(sx, if forward { bx } else { ax }, t);
                    let hy = lerp(sy, if forward { by } else { ay }, t);
                    list.line(sx, sy, hx, hy, 10.0 * px, colour.with_alpha(0.2 * in_));
                    list.line(
                        sx,
                        sy,
                        hx,
                        hy,
                        3.5 * px,
                        mix(colour, WHITE, 0.25).with_alpha(in_),
                    );
                    if t < 1.0 {
                        list.glow(
                            disc(hx, hy, 5.0 * px),
                            5.0 * px,
                            22.0 * px,
                            colour.with_alpha(0.9),
                        );
                        list.circle(hx, hy, 5.0 * px, WHITE);
                    }
                    continue;
                }
                // A refunded link fades with the star that went dark.
                let fade = self.lit[p as usize].value.min(self.lit[n as usize].value);
                if fade > 0.01 {
                    list.line(ax, ay, bx, by, 3.5 * px, colour.with_alpha(fade * in_));
                } else if self.unlocked[p as usize] {
                    // An open road: tinted, with a slow comet travelling
                    // toward the star it would unlock.
                    list.line(ax, ay, bx, by, 2.0 * px, colour.with_alpha(0.5 * in_));
                    if calm {
                        continue;
                    }
                    let phase = self.clock * 0.42 + n as f32 * 0.37;
                    let t = phase - phase.floor();
                    for tail in (0..=2_i32).rev() {
                        let u = clamp01(t - 0.035 * tail as f32);
                        let alpha = ping(u) * (1.0 - 0.33 * tail as f32);
                        let size = (4.5 - tail as f32) * px;
                        list.circle(
                            lerp(ax, bx, u),
                            lerp(ay, by, u),
                            size,
                            mix(colour, WHITE, if tail == 0 { 0.7 } else { 0.2 })
                                .with_alpha(alpha * in_),
                        );
                    }
                }
            }
        }
    }

    /// The mark inside a lit star: one shape per branch, a star for keystones.
    fn draw_icon(&self, list: &DrawList, index: i32, cx: f32, cy: f32, r: f32, ink: Color) {
        let node = &NODES[index as usize];
        if node.keystone || index == 0 {
            list.star(cx, cy, r * 0.56, ink, 0.0);
            return;
        }
        match node.branch {
            1 => {
                list.triangle(
                    Rect::new(cx - r * 0.4, cy - r * 0.46, r * 0.8, r * 0.8),
                    ink,
                    0.0,
                    0.0,
                );
            }
            2 => {
                list.rotated_rect(disc(cx, cy, r * 0.32), r * 0.06, TAU / 8.0, ink);
            }
            _ => {
                list.ring(cx, cy, r * 0.44, r * 0.16, ink);
                list.circle(cx, cy, r * 0.12, ink);
            }
        }
    }

    fn draw_stars(&self, list: &DrawList, overview: f32) {
        let near = 1.0 - overview;
        let fonts = &self.context.fonts;
        let px = 1.0 / self.zoom_value();
        let calm = self.context.settings.get().reduced_motion;
        let breath = if calm { 0.5 } else { breathe(self.clock, 2.6) };
        for i in 0..NODE_COUNT {
            let node = &NODES[i as usize];
            let in_ = self.appear(i);
            if in_ <= 0.01 {
                continue;
            }
            let colour = self.tinted(node.branch);
            let lit = self.lit[i as usize].value;
            // A star just bought keeps its open look until the light arrives.
            let open = self.available(i) || self.unlocked[i as usize];
            let r = radius_of(i) * (0.7 + 0.3 * in_);
            list.push_opacity(in_);
            // The ripple: one ring leaving the star as it ignites.
            let ripple = (self.unlock_age[i as usize] - TRAVEL * 0.85) / RIPPLE;
            if self.unlocked[i as usize] && !calm && ripple > 0.0 && ripple < 1.0 {
                let grow = cubic_out(ripple);
                list.ring(
                    node.x,
                    node.y,
                    r + 12.0 + 110.0 * grow,
                    (1.0 + 4.0 * (1.0 - grow)) * px,
                    colour.with_alpha((1.0 - ripple) * (1.0 - ripple)),
                );
            }
            if i == self.focus && self.tap.value > 0.01 {
                list.ring(
                    node.x,
                    node.y,
                    r + 8.0 + 22.0 * (1.0 - self.tap.value),
                    2.0 * px,
                    colour.with_alpha(0.7 * self.tap.value),
                );
            }
            // Light: lit stars glow steadily, open ones breathe.
            let glow = (0.55 * lit).max(if open { 0.14 + 0.16 * breath } else { 0.0 });
            if glow > 0.01 {
                list.glow(
                    disc(node.x, node.y, r),
                    r,
                    30.0 + 14.0 * lit,
                    colour.with_alpha(glow),
                );
            }
            // The body: dark glass that fills with the branch colour.
            let body = mix(VOID, colour, if open { 0.12 } else { 0.0 });
            list.gradient_rect(
                disc(node.x, node.y, r),
                r,
                mix(body, mix(colour, WHITE, 0.45), lit),
                mix(body, colour, lit),
            );
            let rim = mix(
                if open {
                    colour.with_alpha(0.62 + 0.38 * breath)
                } else {
                    INK.with_alpha(0.26)
                },
                mix(colour, WHITE, 0.7),
                lit,
            );
            list.ring(node.x, node.y, r, 3.0 * px, rim);
            if node.keystone {
                list.ring(
                    node.x,
                    node.y,
                    r + OUTER_RING,
                    2.0 * px,
                    rim.with_alpha(0.75),
                );
            }
            // Inside: the cost while it can still be bought, the mark once lit.
            if lit < 0.99 && node.cost > 0 && near > 0.01 {
                let words = format!("{}", node.cost);
                text(
                    list,
                    &fonts.semibold,
                    &words,
                    node.x,
                    node.y + 0.35 * 28.0,
                    28.0,
                    (if open { colour } else { INK.with_alpha(0.42) })
                        .with_alpha((1.0 - lit) * near),
                    Align::Center,
                    0.0,
                );
            }
            if lit > 0.01 {
                self.draw_icon(list, i, node.x, node.y, r, VOID.with_alpha(0.86 * lit));
            }
            // The name, under the star; hidden at the far zoom, where it
            // would be too small to read.
            if near > 0.01 {
                // The reticle needs the space right under the star: the name
                // steps down as the reticle closes in, and back as it leaves.
                let rx = self.reticle_x.value - node.x;
                let ry = self.reticle_y.value - node.y;
                let held = 1.0 - smoothstep((rx * rx + ry * ry).sqrt() / 90.0);
                let rest = if self.unlocked[i as usize] {
                    1.0
                } else if self.available(i) {
                    0.82
                } else {
                    0.5
                };
                let strength = held.max(rest) * near * self.clear_of_panels(node.x, node.y);
                let baseline = node.y + extent_of(i) + 36.0 + 24.0 * held * px;
                // A soft dark halo, as on a printed map: links that pass
                // behind a name go under it instead of striking it through.
                let width = fonts.semibold.measure(node.name, 24.0, 0.0);
                list.shadow(
                    Rect::new(node.x - width * 0.5, baseline - 20.0, width, 24.0),
                    12.0,
                    12.0,
                    Color::rgb(0x04060f, 0.85 * strength),
                );
                text(
                    list,
                    &fonts.semibold,
                    node.name,
                    node.x,
                    baseline,
                    24.0,
                    INK.with_alpha(strength),
                    Align::Center,
                    0.0,
                );
            }
            list.pop_opacity();
        }
    }

    /// The focus: a ring and four ticks (short arcs) that turn slowly, drawn in
    /// the world so it flies between the stars and grows to fit the one it
    /// lands on.
    fn draw_reticle(&self, list: &DrawList) {
        let px = 1.0 / self.zoom_value();
        let calm = self.context.settings.get().reduced_motion;
        let in_ = stagger(self.age, 2, 0.08, 0.5);
        let shake_ = shake(self.nudge.value, self.clock, 12.0, 9.0) * px;
        let cx = self.reticle_x.value + (if self.nudge_horizontal { shake_ } else { 0.0 });
        let cy = self.reticle_y.value + (if self.nudge_horizontal { 0.0 } else { shake_ });
        let breath = if calm { 0.5 } else { breathe(self.clock, 2.4) };
        let r = self.reticle_r.value + (15.0 + 2.5 * breath) * px;
        let spin = if calm { 0.0 } else { self.clock * 0.45 };
        let colour = self.tinted(NODES[self.focus as usize].branch);
        list.push_opacity(in_);
        list.glow(
            disc(cx, cy, r),
            r,
            26.0 * px,
            colour.with_alpha(0.16 + 0.1 * breath),
        );
        list.ring(cx, cy, r, 1.5 * px, WHITE.with_alpha(0.4));
        const SWEEP: f32 = 0.44;
        for k in 0_i32..4 {
            // arc() takes the outer radius: the ticks ride just outside the ring.
            let angle = spin + k as f32 * TAU / 4.0 - SWEEP * 0.5;
            list.arc(cx, cy, r + 10.0 * px, 5.0 * px, angle, SWEEP, WHITE, true);
        }
        list.pop_opacity();
    }

    /// A frosted panel: the blurred map, a tint, then a hairline of light.
    fn draw_glass(
        list: &DrawList,
        glass: u32,
        r: Rect,
        radius: f32,
        top: Color,
        bottom: Color,
        edge: Color,
    ) {
        list.glass(glass, r, radius, WHITE);
        list.gradient_rect(r, radius, top, bottom);
        list.bordered_rect(r, radius, CLEAR, 1.5, edge);
    }

    fn draw_hud(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let mut in_ = stagger(self.age, 0, 0.08, 0.5);
        // The prompt is the only thing to read while it is up.
        list.push_opacity(1.0 - 0.55 * self.prompt.value);
        list.push_opacity(in_);
        let plate = Rect::new(HUD.x, HUD.y - 24.0 * (1.0 - in_), HUD.w, HUD.h);
        list.shadow(
            Rect::new(plate.x, plate.y + 12.0, plate.w, plate.h),
            HUD_RADIUS,
            36.0,
            Color::rgb(0x000000, 0.4),
        );
        Self::draw_glass(
            list,
            glass,
            plate,
            HUD_RADIUS,
            Color::rgb(0x0c1230, 0.62),
            Color::rgb(0x070a1c, 0.72),
            WHITE.with_alpha(0.16),
        );
        text(
            list,
            &fonts.semibold,
            "SKILL POINTS",
            MARGIN,
            82.0,
            16.0,
            MUTED,
            Align::Left,
            3.5,
        );
        // The number pops about its own centre each time it changes.
        let words = format!("{}", self.shown_points);
        let pop = self.points_pop.value;
        list.push_transform(1.0 + 0.22 * pop, MARGIN + 20.0, 128.0, 0.0, 0.0);
        text(
            list,
            &fonts.mono,
            &words,
            MARGIN - 3.0,
            152.0,
            68.0,
            mix(
                if self.shown_points > 0 { INK } else { MUTED },
                BRANCHES[0].colour,
                pop,
            ),
            Align::Left,
            0.0,
        );
        list.pop_transform();
        text(
            list,
            &fonts.regular,
            "to spend",
            MARGIN + 54.0,
            152.0,
            22.0,
            MUTED,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        // One gauge per branch: how much of it is lit.
        for b in 1..BRANCH_COUNT {
            in_ = stagger(self.age, b, 0.08, 0.5);
            let cx = 286.0 + b as f32 * 116.0;
            let cy = 106.0 - 10.0 * (1.0 - in_);
            let colour = self.tinted(b);
            list.push_opacity(in_);
            if self.flash[b as usize].value > 0.01 {
                list.glow(
                    disc(cx, cy, 34.0),
                    34.0,
                    26.0,
                    colour.with_alpha(0.6 * self.flash[b as usize].value),
                );
            }
            list.arc(cx, cy, 34.0, 6.0, 0.0, TAU, INK.with_alpha(0.14), true);
            list.arc(
                cx,
                cy,
                34.0,
                6.0,
                0.0,
                TAU * self.gauge[b as usize].value * in_,
                colour,
                true,
            );
            let words = format!("{}", self.count_unlocked(b));
            text(
                list,
                &fonts.semibold,
                &words,
                cx,
                cy + 0.35 * 26.0,
                26.0,
                INK,
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.semibold,
                &upper(BRANCHES[b as usize].name),
                cx + 1.0,
                cy + 60.0,
                15.0,
                colour.with_alpha(0.9),
                Align::Center,
                2.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    /// One star's description, drawn at an opacity and a horizontal offset so
    /// two of them can cross-fade.
    fn draw_info(&self, list: &DrawList, card: Rect, index: i32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let node = &NODES[index as usize];
        let colour = BRANCHES[node.branch as usize].colour;
        let x = card.x + CARD_PAD + slide;
        let w = card.w - 2.0 * CARD_PAD;
        let lit = self.unlocked[index as usize];
        let open = self.available(index);
        let affordable = self.points >= node.cost;
        let mut words;
        list.push_opacity(alpha);
        let cursor = x + text(
            list,
            &fonts.semibold,
            &upper(BRANCHES[node.branch as usize].name),
            x,
            card.y + 64.0,
            17.0,
            colour,
            Align::Left,
            4.0,
        );
        if node.keystone {
            list.star(cursor + 20.0, card.y + 58.0, 8.0, colour, 0.0);
            text(
                list,
                &fonts.semibold,
                "KEYSTONE",
                cursor + 38.0,
                card.y + 64.0,
                17.0,
                INK.with_alpha(0.62),
                Align::Left,
                4.0,
            );
        }
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(node.name, 46.0, w, 0.0),
            x - 2.0,
            card.y + 124.0,
            46.0,
            WHITE,
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(x, card.y + 150.0, w, 1.5),
            0.75,
            INK.with_alpha(0.16),
        );
        paragraph(
            list,
            &fonts.regular,
            node.effect,
            x,
            card.y + 200.0,
            25.0,
            w,
            36.0,
            INK.with_alpha(0.88),
            3,
            Align::Left,
        );
        // Cost: one pip per point, then the words.
        text(
            list,
            &fonts.semibold,
            "COST",
            x,
            card.y + 344.0,
            15.0,
            MUTED,
            Align::Left,
            3.5,
        );
        for i in 0_i32..3 {
            let px = x + 10.0 + i as f32 * 28.0;
            if i < node.cost {
                list.circle(
                    px,
                    card.y + 374.0,
                    9.0,
                    if lit || affordable { colour } else { MUTED },
                );
            } else {
                list.ring(px, card.y + 374.0, 9.0, 2.0, INK.with_alpha(0.2));
            }
        }
        words = if node.cost > 0 {
            format!(
                "{} point{}",
                node.cost,
                if node.cost == 1 { "" } else { "s" }
            )
        } else {
            String::from("Free")
        };
        text(
            list,
            &fonts.semibold,
            &words,
            x + 100.0,
            card.y + 383.0,
            26.0,
            INK,
            Align::Left,
            0.0,
        );
        // State: a lamp, a word, and one line of detail. A refusal takes the
        // detail line over for two seconds, then hands it back.
        text(
            list,
            &fonts.semibold,
            "STATE",
            x,
            card.y + 446.0,
            15.0,
            MUTED,
            Align::Left,
            3.5,
        );
        let lamp = if lit {
            colour
        } else if open {
            WHITE
        } else {
            MUTED
        };
        if lit {
            list.glow(
                disc(x + 10.0, card.y + 476.0, 8.0),
                8.0,
                12.0,
                colour.with_alpha(0.7),
            );
        }
        if lit || open {
            list.circle(x + 10.0, card.y + 476.0, 8.0, lamp);
        } else {
            list.ring(x + 10.0, card.y + 476.0, 8.0, 2.0, lamp);
        }
        text(
            list,
            &fonts.semibold,
            if lit {
                "Unlocked"
            } else if open {
                "Available"
            } else {
                "Locked"
            },
            x + 32.0,
            card.y + 485.0,
            26.0,
            if lit {
                colour
            } else if open {
                WHITE
            } else {
                INK.with_alpha(0.7)
            },
            Align::Left,
            0.0,
        );
        let reason = if index == self.focus {
            clamp01((REASON_SECONDS - self.reason_time) / 0.12).min(clamp01(self.reason_time / 0.3))
        } else {
            0.0
        };
        if lit {
            if index == 0 {
                words = String::from("Always lit");
            } else {
                words = String::from("Active on your path");
            }
        } else if open && affordable {
            words = String::from("Linked to your path");
        } else if open {
            words = String::from("Not enough points");
        } else if node.needs[1] >= 0 {
            words = format!(
                "Requires: {} or {}",
                NODES[node.needs[0] as usize].name, NODES[node.needs[1] as usize].name
            );
        } else {
            words = format!("Requires: {}", NODES[node.needs[0] as usize].name);
        }
        paragraph(
            list,
            &fonts.regular,
            &words,
            x,
            card.y + 524.0,
            22.0,
            w,
            30.0,
            INK.with_alpha(0.72 * (1.0 - reason)),
            2,
            Align::Left,
        );
        if reason > 0.01 {
            paragraph(
                list,
                &fonts.semibold,
                &self.reason,
                x,
                card.y + 524.0,
                22.0,
                w,
                30.0,
                WARM.with_alpha(reason),
                2,
                Align::Left,
            );
        }
        // The action. Only a star that can be bought gets the bright button.
        let pill = Rect::new(x, card.y + card.h - CARD_PAD - ROW_HEIGHT, w, ROW_HEIGHT);
        if open && affordable {
            list.glow(pill, 32.0, 18.0, colour.with_alpha(0.35));
            list.rounded_rect(pill, 32.0, WHITE);
            draw_button(
                list,
                fonts,
                &GlyphStyle::light(),
                Button::Cross,
                pill.x + 20.0,
                pill.cy(),
                34.0,
            );
            text(
                list,
                &fonts.semibold,
                "Unlock",
                pill.x + 68.0,
                pill.cy() + 10.0,
                28.0,
                Color::rgb(0x0a0e20, 1.0),
                Align::Left,
                0.0,
            );
        } else {
            list.bordered_rect(
                pill,
                32.0,
                WHITE.with_alpha(0.05),
                1.5,
                WHITE.with_alpha(0.16),
            );
            text(
                list,
                &fonts.semibold,
                if lit {
                    "Unlocked  ✓"
                } else if open {
                    "Not enough points"
                } else {
                    "Locked"
                },
                pill.cx(),
                pill.cy() + 9.0,
                26.0,
                if lit { colour } else { INK.with_alpha(0.5) },
                Align::Center,
                0.0,
            );
        }
        list.pop_opacity();
    }

    /// The refund question, in the same card: the scene dims, the hints
    /// change, and the highlight starts on the choice that changes nothing.
    fn draw_prompt(&self, list: &DrawList, card: Rect, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let x = card.x + CARD_PAD;
        let w = card.w - 2.0 * CARD_PAD;
        list.push_opacity(alpha);
        text(
            list,
            &fonts.semibold,
            "REFUND",
            x,
            card.y + 64.0,
            17.0,
            WARM,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            "Start over?",
            x - 2.0,
            card.y + 124.0,
            46.0,
            WHITE,
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(x, card.y + 150.0, w, 1.5),
            0.75,
            INK.with_alpha(0.16),
        );
        let spent = START_POINTS - self.points;
        let words = format!(
            "{} star{} will go dark and {} point{} will come back to you.",
            self.order_count,
            if self.order_count == 1 { "" } else { "s" },
            spent,
            if spent == 1 { "" } else { "s" }
        );
        paragraph(
            list,
            &fonts.regular,
            &words,
            x,
            card.y + 200.0,
            25.0,
            w,
            36.0,
            INK.with_alpha(0.88),
            3,
            Align::Left,
        );
        // What comes back, branch by branch.
        text(
            list,
            &fonts.semibold,
            "COMES BACK",
            x,
            card.y + 344.0,
            15.0,
            MUTED,
            Align::Left,
            3.5,
        );
        let mut row_y = card.y + 386.0;
        for b in 1..BRANCH_COUNT {
            let mut cost: i32 = 0;
            for i in 0..NODE_COUNT {
                cost += if self.unlocked[i as usize] && NODES[i as usize].branch == b {
                    NODES[i as usize].cost
                } else {
                    0
                };
            }
            if cost == 0 {
                continue;
            }
            list.circle(x + 10.0, row_y - 8.0, 7.0, BRANCHES[b as usize].colour);
            text(
                list,
                &fonts.regular,
                BRANCHES[b as usize].name,
                x + 32.0,
                row_y,
                24.0,
                INK.with_alpha(0.9),
                Align::Left,
                0.0,
            );
            let words = format!("+{}", cost);
            text(
                list,
                &fonts.mono,
                &words,
                x + w,
                row_y,
                24.0,
                BRANCHES[b as usize].colour,
                Align::Right,
                0.0,
            );
            row_y += 38.0;
        }
        let choices = ["Keep my path", "Refund everything"];
        let top = card.y + card.h - CARD_PAD - 2.0 * ROW_HEIGHT - ROW_GAP;
        list.rounded_rect(
            Rect::new(
                x,
                top + self.choice_position.value * (ROW_HEIGHT + ROW_GAP),
                w,
                ROW_HEIGHT,
            ),
            32.0,
            WHITE,
        );
        for i in 0_i32..2 {
            let focused = i == self.choice;
            let row = Rect::new(x, top + i as f32 * (ROW_HEIGHT + ROW_GAP), w, ROW_HEIGHT);
            if !focused {
                list.bordered_rect(
                    row,
                    32.0,
                    WHITE.with_alpha(0.05),
                    1.5,
                    WHITE.with_alpha(0.18),
                );
            }
            text(
                list,
                &fonts.semibold,
                choices[i as usize],
                row.x + 30.0,
                row.cy() + 9.0,
                26.0,
                if focused {
                    Color::rgb(0x0a0e20, 1.0)
                } else {
                    INK.with_alpha(0.9)
                },
                Align::Left,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_card(&self, list: &DrawList, glass: u32) {
        let in_ = stagger(self.age, 4, 0.08, 0.55);
        let prompt = self.prompt.value;
        let mut card = CARD;
        card.x += 56.0 * (1.0 - in_);
        let colour = mix(
            BRANCHES[NODES[self.shown as usize].branch as usize].colour,
            WARM,
            prompt,
        );
        list.push_opacity(in_);
        list.shadow(
            Rect::new(card.x, card.y + 18.0, card.w, card.h),
            CARD_RADIUS,
            50.0,
            Color::rgb(0x000000, 0.5),
        );
        // The tint leans toward the branch of the star it describes.
        Self::draw_glass(
            list,
            glass,
            card,
            CARD_RADIUS,
            mix(Color::rgb(0x0c1230, 1.0), colour, 0.16).with_alpha(0.7),
            Color::rgb(0x070a1c, 0.8),
            mix(WHITE, colour, 0.4).with_alpha(0.24 + 0.2 * prompt),
        );
        let info = 1.0 - smoothstep(prompt * 1.6);
        if self.card.running {
            // The old star leaves quickly; the new one arrives a beat later.
            let t = self.card.progress();
            self.draw_info(
                list,
                card,
                self.previous,
                info * (1.0 - smoothstep(t * 2.4)),
                -24.0 * cubic_in(clamp01(t * 2.4)),
            );
            let arrive = clamp01((t - 0.22) / 0.78);
            self.draw_info(
                list,
                card,
                self.shown,
                info * smoothstep(arrive),
                30.0 * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_info(list, card, self.shown, info, 0.0);
        }
        self.draw_prompt(list, card, smoothstep((prompt - 0.35) / 0.65));
        list.pop_opacity();
    }

    /// The width ui::draw_hints will take. The plate behind the row has to be
    /// drawn before the row, so the row is measured the way the kit lays it out.
    fn hints_width(&self, hints: &[Hint], count: i32) -> f32 {
        let layout = HintLayout::default();
        let mut total: f32 = 0.0;
        for i in 0..count {
            let hint = hints[i as usize];
            total += button_width(hint.button, layout.size)
                + 12.0
                + self
                    .context
                    .fonts
                    .regular
                    .measure(hint.label, layout.text_size, 0.0);
            if hint.second != Button::None {
                total += 6.0 + button_width(hint.second, layout.size);
            }
            if i + 1 < count {
                total += layout.item_gap;
            }
        }
        total
    }

    fn draw_hints(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let layout = HintLayout::default();
        let map_hints = [
            Hint {
                button: Button::Dpad,
                label: "Move",
                ..Hint::default()
            },
            Hint {
                button: Button::Cross,
                label: "Unlock",
                ..Hint::default()
            },
            Hint {
                button: Button::Triangle,
                label: "Refund",
                ..Hint::default()
            },
            Hint {
                button: Button::L2,
                label: "Zoom",
                second: Button::R2,
            },
            Hint {
                button: Button::Circle,
                label: "Origin",
                ..Hint::default()
            },
        ];
        let prompt_hints = [
            Hint {
                button: Button::Cross,
                label: "Choose",
                ..Hint::default()
            },
            Hint {
                button: Button::Circle,
                label: "Back",
                ..Hint::default()
            },
        ];
        // One plate for both rows: it changes width as they cross-fade.
        let prompt = smoothstep(self.prompt.value);
        let width = lerp(
            self.hints_width(&map_hints, 5),
            self.hints_width(&prompt_hints, 2),
            prompt,
        );
        let in_ = stagger(self.age, 7, 0.08, 0.5);
        let right = VIRTUAL_WIDTH - MARGIN;
        let plate = Rect::new(
            right - width - HINT_PAD,
            layout.cy - 34.0 + 24.0 * (1.0 - in_),
            width + 2.0 * HINT_PAD,
            68.0,
        );
        list.push_opacity(in_);
        Self::draw_glass(
            list,
            glass,
            plate,
            34.0,
            Color::rgb(0x0c1230, 0.6),
            Color::rgb(0x070a1c, 0.7),
            WHITE.with_alpha(0.14),
        );
        list.push_opacity(1.0 - clamp01(prompt * 2.0));
        draw_hints(
            list,
            fonts,
            &style,
            &map_hints,
            5,
            right,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
        list.push_opacity(clamp01(prompt * 2.0 - 1.0));
        draw_hints(
            list,
            fonts,
            &style,
            &prompt_hints,
            2,
            right,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
        list.pop_opacity();
    }
}

impl Concept for Constellation {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "constellation",
            name: "Constellation",
            tagline: "A skill tree as a star map: free 2D focus, a gliding camera, progression",
            source: "src/concepts/constellation.rs",
            sounds: SoundSet::Paper,
            accent: Color::rgb(0x5ad1ff, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.prompt_open = false;
        self.reason_time = 0.0;
        // Arrive from a little further out, so the map settles toward the
        // player as the stars appear.
        if !self.context.settings.get().reduced_motion {
            self.zoom.value = self.zoom.target * 0.84;
        }
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let calm = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        if !calm {
            self.sky_time += dt;
        }
        if self.prompt_open {
            self.update_prompt(input, feedback);
        } else {
            self.update_map(input, feedback);
        }
        self.update_refund(dt, feedback);
        // ---- animation state ----
        if self.focus != self.shown {
            self.previous = self.shown;
            self.shown = self.focus;
            self.card.start(if calm { 0.12 } else { 0.36 });
            self.nebula
                .target(Self::nebula_for(NODES[self.focus as usize].branch));
        }
        self.card.update(dt);
        self.nebula.update(dt, 2.5);
        // The camera chases the focus; at the far zoom it rests on the middle
        // of the tree instead, so the whole map is in view.
        let far = self.zoom_level == 0;
        self.camera_x.target = if far {
            TREE_X
        } else {
            NODES[self.focus as usize].x
        };
        self.camera_y.target = if far {
            TREE_Y
        } else {
            NODES[self.focus as usize].y
        };
        self.camera_x
            .update(dt, if calm { 30.0 } else { CAMERA_OMEGA });
        self.camera_y
            .update(dt, if calm { 30.0 } else { CAMERA_OMEGA });
        self.zoom.target = ZOOM_LEVELS[self.zoom_level as usize];
        self.zoom.update(dt, if calm { 30.0 } else { ZOOM_OMEGA });
        self.reticle_x.target = NODES[self.focus as usize].x;
        self.reticle_y.target = NODES[self.focus as usize].y;
        self.reticle_r.target = extent_of(self.focus);
        self.reticle_x.update(dt, 17.0);
        self.reticle_y.update(dt, 17.0);
        self.reticle_r.update(dt, 17.0);
        for i in 0..NODE_COUNT {
            if self.unlocked[i as usize] {
                self.unlock_age[i as usize] += dt;
            }
            // A star ignites when the light running along its link arrives.
            let arrived =
                self.unlocked[i as usize] && (calm || self.unlock_age[i as usize] >= TRAVEL * 0.85);
            self.lit[i as usize].target = if arrived { 1.0 } else { 0.0 };
            self.lit[i as usize].update(dt, 10.0);
        }
        for b in 1..BRANCH_COUNT {
            self.gauge[b as usize].target = self.count_unlocked(b) as f32 / branch_size(b) as f32;
            self.gauge[b as usize].update(dt, 8.0);
            self.flash[b as usize].update(dt, 1.6);
        }
        // The counter walks to the real value one point at a time, popping on
        // each step, so spending three points reads as three.
        if self.shown_points != self.points {
            self.point_step -= dt;
            if self.point_step <= 0.0 {
                self.shown_points += if self.points > self.shown_points {
                    1
                } else {
                    -1
                };
                self.points_pop.trigger(1.0);
                self.point_step = if calm { 0.0 } else { POINT_STEP };
            }
        } else {
            self.point_step = 0.0;
        }
        self.points_pop.update(dt, 7.0);
        self.nudge.update(dt, 9.0);
        self.tap.update(dt, 6.0);
        self.reason_time = (self.reason_time - dt).max(0.0);
        self.prompt.target = if self.prompt_open { 1.0 } else { 0.0 };
        self.prompt.update(dt, if calm { 40.0 } else { 13.0 });
        self.choice_position.target = self.choice as f32;
        self.choice_position.update(dt, 22.0);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Stars;
        frame.backdrop.colors[0] = Color::rgb(0x03050d, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0a1026, 1.0);
        frame.backdrop.colors[2] = self.nebula.value(1.0);
        frame.backdrop.colors[3] = Color::rgb(0x2c2f86, 1.0);
        // The sky is told where the camera is: its three star layers slide at
        // different fractions of that, which is all parallax is.
        frame.backdrop.params[0] = self.camera_x.value * PARALLAX;
        frame.backdrop.params[1] = self.camera_y.value * PARALLAX;
        frame.backdrop.time = self.sky_time;
        let list = &frame.scene;
        let zoom = self.zoom_value();
        // 1 at the far zoom, 0 from the middle zoom inward: names and costs
        // hand over to the branch labels as the map shrinks.
        let overview = 1.0 - inverse_lerp(ZOOM_LEVELS[0] + 0.06, ZOOM_LEVELS[1] - 0.1, zoom);
        // World layer: everything inside is in world coordinates. The camera
        // is one transform: scale about the origin, then move the camera's
        // position onto the anchor.
        list.push_transform(
            zoom,
            0.0,
            0.0,
            ANCHOR_X - self.camera_x.value * zoom,
            ANCHOR_Y - self.camera_y.value * zoom,
        );
        self.draw_branch_names(list, overview);
        self.draw_links(list, overview);
        self.draw_stars(list, overview);
        self.draw_reticle(list);
        list.pop_transform();
        // The map runs off every edge of the screen: shade the top and bottom
        // so it sinks away there, and dim all of it under the refund prompt.
        list.gradient_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, 220.0),
            0.0,
            Color::rgb(0x03050d, 0.6),
            Color::rgb(0x03050d, 0.0),
        );
        list.gradient_rect(
            Rect::new(0.0, 900.0, VIRTUAL_WIDTH, 180.0),
            0.0,
            Color::rgb(0x03050d, 0.0),
            Color::rgb(0x03050d, 0.6),
        );
        let prompt = self.prompt.value;
        if prompt > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x03050d, 0.5 * prompt),
            );
        }
        // Screen layer. Stars pass under all three panels as the camera
        // moves, so each one is frosted glass in the overlay: the map stays
        // visible as blurred light, and never tangles with the text.
        frame.glass = true;
        self.draw_hud(&frame.overlay, frame.glass_texture);
        self.draw_card(&frame.overlay, frame.glass_texture);
        self.draw_hints(&frame.overlay, frame.glass_texture);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_constellation(context: &Context) -> Box<dyn Concept> {
    Box::new(Constellation::new(context))
}

#[cfg(test)]
mod tests {
    #[test]
    fn directions_reach_every_star() {
        assert!(super::every_star_is_reachable());
    }
}
