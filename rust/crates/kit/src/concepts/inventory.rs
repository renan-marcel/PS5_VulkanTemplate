// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Satchel": an inventory you handle, not a list you browse.
//!
//! A role-playing-game bag and equipment screen built around one gesture: lift
//! an item, carry it, set it down. What makes it feel finished:
//!
//!   - items are objects with a position of their own: each one springs to
//!     wherever the bag says it lives, so a swap, a sort, a filter and an equip
//!     are all the same motion and nothing ever teleports;
//!   - a lifted item grows, casts a shadow, tilts with its speed and trails the
//!     focus ring a little, while the places that would take it pulse amber;
//!   - the tooltip answers "is this better than what I am wearing?" with
//!     arrows and differences against the worn item of the same slot, and
//!     names what Cross would do right now, refusals included;
//!   - the totals count to their new values, the figure flashes and takes the
//!     colours of what it wears, and the carry bar turns warm near the limit;
//!   - every rule has its own paper sound (pickup, drop, rotate for a swap,
//!     merge pitched by the stack, connect pitched by the loadout) and every
//!     refusal says why in the line under the bag.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Spring, Timer, clamp01, cubic_in, cubic_out, inverse_lerp, quint_out, smoothstep, stagger,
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
use crate::ui::motion::{Pulse, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::cell::Cell;
use core::f32::consts::PI;

/// parchment: all text
const INK: Color = Color::rgb(0xf3e6cc, 1.0);
/// panels
const LEATHER: Color = Color::rgb(0x2a1c12, 1.0);
/// the figure, raised details
const HIDE: Color = Color::rgb(0x45301f, 1.0);
/// the inside of a slot
const WELL: Color = Color::rgb(0x120b07, 1.0);
/// its fine border
const WELL_EDGE: Color = Color::rgb(0x7a6046, 1.0);
/// the one accent
const AMBER: Color = Color::rgb(0xe9a646, 1.0);
const GOOD: Color = Color::rgb(0x7fd66b, 1.0);
const BAD: Color = Color::rgb(0xe8604c, 1.0);
/// the carry bar near its limit
const WARM: Color = Color::rgb(0xf0843a, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
const MARGIN: f32 = 96.0;
/// the three columns share a top and a bottom
const TOP: f32 = 184.0;
const BOTTOM: f32 = 900.0;
/// character panel
const CHAR_X: f32 = 96.0;
const CHAR_W: f32 = 480.0;
/// bag column
const BAG_X: f32 = 608.0;
const BAG_W: f32 = 792.0;
/// tooltip card
const TIP_X: f32 = 1432.0;
const TIP_W: f32 = 392.0;
const SLOT: f32 = 88.0;
const GAP: f32 = 8.0;
const GRID_X: f32 = BAG_X + 16.0;
const GRID_Y: f32 = 268.0;
/// slots
const RADIUS: f32 = 14.0;
/// panels and cards
const PANEL_RADIUS: f32 = 26.0;
/// an item's own tile, inside a slot
const PLATE: f32 = 80.0;
/// how far a carried item hovers above its slot
const LIFT: f32 = 16.0;
/// equipment slots, top to top: room for a label
const WEAR_PITCH: f32 = 116.0;
const LIFT_SCALE: f32 = 0.15;
const COLUMNS: i32 = 8;
const ROWS: i32 = 5;
const CELLS: i32 = COLUMNS * ROWS;
const WEAR_SLOTS: i32 = 7;
/// item objects: 40 in the bag, 7 worn, 1 carried, a few fading out
const POOL: i32 = 64;
const TABS: i32 = 6;
const SORTS: i32 = 3;
const CARRY_LIMIT: f32 = 90.0;
static TECHNIQUES: [&str; 6] = [
    "Items own a spring position: swap, sort, filter and equip are one travel animation",
    "Pick up and place: lift, shadow, speed tilt, a trailing follow and pulsing valid targets",
    "Comparing tooltip on frosted glass: arrows and differences against the worn item",
    "Icons composed from kit shapes and tinted per item; rarity as border and inner glow",
    "Paper sounds with meaning: merge pitched by the stack, connect by the loadout's power",
    "Totals that count, a carry bar that warms, refusals explained in a status line",
];
static TOUR: [TourStep; 24] = [
    TourStep {
        wait: 0.6,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Left,
        capture: "carry",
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
        nav: Direction::Up,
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
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "equip",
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
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Menu),
        nav: Direction::None,
        capture: "weapons",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "sort",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::JumpPrev),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: 0,
        nav: Direction::None,
        capture: "sorted",
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Rarity {
    #[default]
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    /// Every value, in order.
    const ALL: [Self; 5] = [
        Self::Common,
        Self::Uncommon,
        Self::Rare,
        Self::Epic,
        Self::Legendary,
    ];
}

static RARITY_NAMES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
fn rarity_color(rarity: Rarity) -> Color {
    match rarity {
        Rarity::Common => Color::rgb(0xa9a196, 1.0),
        Rarity::Uncommon => Color::rgb(0x6cc467, 1.0),
        Rarity::Rare => Color::rgb(0x58a4f2, 1.0),
        Rarity::Epic => Color::rgb(0xb47cf4, 1.0),
        Rarity::Legendary => Color::rgb(0xf5a938, 1.0),
    }
}

/// The tabs above the bag are "All" followed by these, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    #[default]
    Weapon,
    Armour,
    Consumable,
    Material,
    Quest,
}

static TAB_NAMES: [&str; 6] = [
    "All",
    "Weapons",
    "Armour",
    "Consumables",
    "Materials",
    "Quest",
];
static CATEGORY_NAMES: [&str; 5] = ["Main hand", "Worn", "Consumable", "Material", "Quest item"];
/// Where an item is worn. The first seven are also the equipment slots, in the
/// order the character panel lays them out: a column of four, a column of three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Wear {
    #[default]
    Head,
    Chest,
    Hands,
    Legs,
    MainHand,
    OffHand,
    Trinket,
    None,
}

static WEAR_NAMES: [&str; 7] = [
    "Head",
    "Chest",
    "Hands",
    "Legs",
    "Main hand",
    "Off hand",
    "Trinket",
];
static WEAR_REFUSALS: [&str; 7] = [
    "is not worn on the head",
    "is not worn on the chest",
    "is not worn on the hands",
    "is not worn on the legs",
    "is not a main-hand weapon",
    "does not go in the off hand",
    "is not a trinket",
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum StatId {
    #[default]
    None,
    Attack,
    Defence,
    Speed,
    Crit,
    Focus,
    Warding,
    Health,
    Lasts,
    Reading,
    Worth,
    Purity,
    Hardness,
}

#[derive(Clone, Copy)]
struct Stat {
    id: StatId,
    value: i32,
}

impl Stat {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        id: StatId::None,
        value: 0,
    };
}

impl Default for Stat {
    fn default() -> Self {
        Self::DEFAULT
    }
}

fn stat_name(id: StatId) -> &'static str {
    match id {
        StatId::Attack => {
            return "Attack";
        }
        StatId::Defence => {
            return "Defence";
        }
        StatId::Speed => {
            return "Speed";
        }
        StatId::Crit => {
            return "Critical";
        }
        StatId::Focus => {
            return "Focus";
        }
        StatId::Warding => {
            return "Warding";
        }
        StatId::Health => {
            return "Health";
        }
        StatId::Lasts => {
            return "Lasts";
        }
        StatId::Reading => {
            return "Reading";
        }
        StatId::Worth => {
            return "Worth";
        }
        StatId::Purity => {
            return "Purity";
        }
        StatId::Hardness => {
            return "Hardness";
        }
        StatId::None => {}
    }
    ""
}

fn format_stat(stat: Stat, consumable: bool) -> String {
    match stat.id {
        StatId::Lasts | StatId::Reading => {
            format!("{} s", stat.value)
        }
        StatId::Purity => {
            format!("{}%", stat.value)
        }
        StatId::Worth | StatId::Hardness => {
            format!("{}", stat.value)
        }
        _ => {
            if consumable || stat.value < 0 {
                format!("{:+}", stat.value)
            } else {
                format!("{}", stat.value)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Icon {
    #[default]
    Sword,
    Greatsword,
    Dagger,
    Bow,
    Axe,
    Staff,
    Shield,
    Buckler,
    Helm,
    Hood,
    Crown,
    Chest,
    ScaleChest,
    Gloves,
    Legs,
    Ring,
    Amulet,
    Potion,
    Flask,
    Bread,
    Scroll,
    Gem,
    Ore,
    Ingot,
    Scale,
    Hide,
    Feather,
    Letter,
    Key,
    Map,
}

#[derive(Clone, Copy, Default)]
struct ItemDef {
    name: &'static str,
    kind: &'static str,
    category: Category,
    wear: Wear,
    rarity: Rarity,
    icon: Icon,
    /// the icon's body colour
    tint: u32,
    /// its second colour: a guard, a gem, a trim
    accent: u32,
    stats: [Stat; 3],
    /// of one
    weight: f32,
    /// 1: does not stack
    max_stack: i32,
    flavour: &'static str,
}

const STEEL: u32 = 0xc8d0d8;
const WOOD: u32 = 0x9b6b3f;
const GOLD: u32 = 0xe7b450;
const WAYFARERS_BLADE: i32 = 0;
const TIDEWATER_SABRE: i32 = 1;
const EMBERFALL_GREATSWORD: i32 = 2;
const HOLLOWPINE_BOW: i32 = 3;
const THISTLE_DAGGER: i32 = 4;
const RUSTBITTEN_HATCHET: i32 = 5;
const STORMCALLER_STAFF: i32 = 6;
const OAKHEART_BUCKLER: i32 = 7;
const BULWARK: i32 = 8;
const TRAVELLERS_HOOD: i32 = 9;
const HELM_OF_THE_PALE_WATCH: i32 = 10;
const ANTLERED_CROWN: i32 = 11;
const QUILTED_GAMBESON: i32 = 12;
const SCALEMAIL: i32 = 13;
const BRIGANDS_JERKIN: i32 = 14;
const SMITHS_MITTS: i32 = 15;
const GAUNTLETS: i32 = 16;
const MARSH_WADERS: i32 = 17;
const GREAVES: i32 = 18;
const RING_OF_PROMISES: i32 = 19;
const MOONMOTH_AMULET: i32 = 20;
const REDCAP_TONIC: i32 = 21;
const SKYGLASS_ELIXIR: i32 = 22;
const WAYBREAD: i32 = 23;
const FIREBLOOM_FLASK: i32 = 24;
const HOMEWARD_SCROLL: i32 = 25;
const IRON_ORE: i32 = 26;
const MOONSILVER_INGOT: i32 = 27;
const WYRM_SCALE: i32 = 28;
const TANNED_HIDE: i32 = 29;
const EMBER_SHARD: i32 = 30;
const RAVEN_FEATHER: i32 = 31;
const SEALED_LETTER: i32 = 32;
const BRASS_KEY: i32 = 33;
const HALF_MAP: i32 = 34;
static ITEMS: [ItemDef; 35] = [
    ItemDef {
        name: "Wayfarer's Blade",
        kind: "Sword",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Uncommon,
        icon: Icon::Sword,
        tint: STEEL,
        accent: 0xb98d4a,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 15,
            },
            Stat {
                id: StatId::Speed,
                value: 3,
            },
            Stat::DEFAULT,
        ],
        weight: 2.6,
        max_stack: 1,
        flavour: "Notched, honest and never once left behind.",
    },
    ItemDef {
        name: "Tidewater Sabre",
        kind: "Sabre",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Rare,
        icon: Icon::Sword,
        tint: 0xb4dcf2,
        accent: 0x3f7fc4,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 22,
            },
            Stat {
                id: StatId::Speed,
                value: 6,
            },
            Stat::DEFAULT,
        ],
        weight: 3.0,
        max_stack: 1,
        flavour: "Curved like the bay it was quenched in.",
    },
    ItemDef {
        name: "Emberfall Greatsword",
        kind: "Greatsword",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Legendary,
        icon: Icon::Greatsword,
        tint: 0xf6cf8e,
        accent: 0xd9532b,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 34,
            },
            Stat {
                id: StatId::Crit,
                value: 12,
            },
            Stat {
                id: StatId::Speed,
                value: -4,
            },
        ],
        weight: 6.5,
        max_stack: 1,
        flavour: "Still warm from a forge that burned down a century ago.",
    },
    ItemDef {
        name: "Hollowpine Bow",
        kind: "Bow",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Uncommon,
        icon: Icon::Bow,
        tint: 0xb08a52,
        accent: 0xe4ecd2,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 17,
            },
            Stat {
                id: StatId::Crit,
                value: 8,
            },
            Stat::DEFAULT,
        ],
        weight: 1.8,
        max_stack: 1,
        flavour: "Hums a low note when the wind is right.",
    },
    ItemDef {
        name: "Thistle Dagger",
        kind: "Dagger",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Common,
        icon: Icon::Dagger,
        tint: STEEL,
        accent: 0x8a6a8f,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 9,
            },
            Stat {
                id: StatId::Speed,
                value: 9,
            },
            Stat::DEFAULT,
        ],
        weight: 0.8,
        max_stack: 1,
        flavour: "Small, sharp and easily mislaid.",
    },
    ItemDef {
        name: "Rustbitten Hatchet",
        kind: "Hatchet",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Common,
        icon: Icon::Axe,
        tint: 0xb98a70,
        accent: WOOD,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 11,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 2.5,
        max_stack: 1,
        flavour: "It has opened more crates than doors.",
    },
    ItemDef {
        name: "Stormcaller Staff",
        kind: "Staff",
        category: Category::Weapon,
        wear: Wear::MainHand,
        rarity: Rarity::Epic,
        icon: Icon::Staff,
        tint: 0xb99cf5,
        accent: 0x8fe3ff,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 26,
            },
            Stat {
                id: StatId::Focus,
                value: 18,
            },
            Stat::DEFAULT,
        ],
        weight: 3.2,
        max_stack: 1,
        flavour: "Best left outside during thunder.",
    },
    ItemDef {
        name: "Oakheart Buckler",
        kind: "Buckler",
        category: Category::Armour,
        wear: Wear::OffHand,
        rarity: Rarity::Uncommon,
        icon: Icon::Buckler,
        tint: WOOD,
        accent: 0xcdb67e,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 12,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 3.0,
        max_stack: 1,
        flavour: "Grown, not built. It still buds in spring.",
    },
    ItemDef {
        name: "Bulwark of the Ninth Gate",
        kind: "Tower shield",
        category: Category::Armour,
        wear: Wear::OffHand,
        rarity: Rarity::Epic,
        icon: Icon::Shield,
        tint: 0x7d6bb8,
        accent: 0xd9c7ff,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 28,
            },
            Stat {
                id: StatId::Warding,
                value: 10,
            },
            Stat {
                id: StatId::Speed,
                value: -5,
            },
        ],
        weight: 7.0,
        max_stack: 1,
        flavour: "The gate fell. The shield did not.",
    },
    ItemDef {
        name: "Traveller's Hood",
        kind: "Hood",
        category: Category::Armour,
        wear: Wear::Head,
        rarity: Rarity::Common,
        icon: Icon::Hood,
        tint: 0x8a765f,
        accent: 0x4b3d30,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 3,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.4,
        max_stack: 1,
        flavour: "Keeps off the rain and most questions.",
    },
    ItemDef {
        name: "Helm of the Pale Watch",
        kind: "Helm",
        category: Category::Armour,
        wear: Wear::Head,
        rarity: Rarity::Rare,
        icon: Icon::Helm,
        tint: 0xc4d2e2,
        accent: 0x5a93d8,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 14,
            },
            Stat {
                id: StatId::Focus,
                value: 4,
            },
            Stat::DEFAULT,
        ],
        weight: 2.8,
        max_stack: 1,
        flavour: "Its last wearer never slept on duty.",
    },
    ItemDef {
        name: "Antlered Crown",
        kind: "Circlet",
        category: Category::Armour,
        wear: Wear::Head,
        rarity: Rarity::Epic,
        icon: Icon::Crown,
        tint: 0xd9b25e,
        accent: 0xb47cf4,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 9,
            },
            Stat {
                id: StatId::Focus,
                value: 16,
            },
            Stat::DEFAULT,
        ],
        weight: 1.2,
        max_stack: 1,
        flavour: "The forest lends it. The forest will want it back.",
    },
    ItemDef {
        name: "Quilted Gambeson",
        kind: "Padded armour",
        category: Category::Armour,
        wear: Wear::Chest,
        rarity: Rarity::Common,
        icon: Icon::Chest,
        tint: 0x9a8468,
        accent: 0x6e5a44,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 8,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 2.2,
        max_stack: 1,
        flavour: "Forty layers of linen and one of stubbornness.",
    },
    ItemDef {
        name: "Scalemail of the Drowned King",
        kind: "Scale armour",
        category: Category::Armour,
        wear: Wear::Chest,
        rarity: Rarity::Legendary,
        icon: Icon::ScaleChest,
        tint: 0x4fb0a6,
        accent: 0xf2c15a,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 36,
            },
            Stat {
                id: StatId::Warding,
                value: 14,
            },
            Stat {
                id: StatId::Speed,
                value: -3,
            },
        ],
        weight: 9.0,
        max_stack: 1,
        flavour: "Every scale remembers the weight of the sea.",
    },
    ItemDef {
        name: "Brigand's Jerkin",
        kind: "Leather armour",
        category: Category::Armour,
        wear: Wear::Chest,
        rarity: Rarity::Uncommon,
        icon: Icon::Chest,
        tint: 0x8a5a36,
        accent: 0x6fae62,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 13,
            },
            Stat {
                id: StatId::Speed,
                value: 2,
            },
            Stat::DEFAULT,
        ],
        weight: 3.4,
        max_stack: 1,
        flavour: "More pockets than its maker admitted to.",
    },
    ItemDef {
        name: "Smith's Mitts",
        kind: "Gloves",
        category: Category::Armour,
        wear: Wear::Hands,
        rarity: Rarity::Common,
        icon: Icon::Gloves,
        tint: 0x8a6a4c,
        accent: 0x5b4534,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 4,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.6,
        max_stack: 1,
        flavour: "Scorched outside, soft inside.",
    },
    ItemDef {
        name: "Gauntlets of the Quiet Hand",
        kind: "Gauntlets",
        category: Category::Armour,
        wear: Wear::Hands,
        rarity: Rarity::Rare,
        icon: Icon::Gloves,
        tint: 0xb9c6d6,
        accent: 0x4f86cf,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 9,
            },
            Stat {
                id: StatId::Crit,
                value: 6,
            },
            Stat::DEFAULT,
        ],
        weight: 1.6,
        max_stack: 1,
        flavour: "They make no sound, even when clapping.",
    },
    ItemDef {
        name: "Marsh Waders",
        kind: "Boots",
        category: Category::Armour,
        wear: Wear::Legs,
        rarity: Rarity::Common,
        icon: Icon::Legs,
        tint: 0x74805a,
        accent: 0x4c5238,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 5,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 1.4,
        max_stack: 1,
        flavour: "Dry on the inside, most days.",
    },
    ItemDef {
        name: "Greaves of the Long Road",
        kind: "Greaves",
        category: Category::Armour,
        wear: Wear::Legs,
        rarity: Rarity::Uncommon,
        icon: Icon::Legs,
        tint: 0xb8b0a0,
        accent: 0x6fae62,
        stats: [
            Stat {
                id: StatId::Defence,
                value: 11,
            },
            Stat {
                id: StatId::Speed,
                value: 4,
            },
            Stat::DEFAULT,
        ],
        weight: 3.0,
        max_stack: 1,
        flavour: "Worn smooth by a thousand leagues.",
    },
    ItemDef {
        name: "Ring of Three Promises",
        kind: "Ring",
        category: Category::Armour,
        wear: Wear::Trinket,
        rarity: Rarity::Epic,
        icon: Icon::Ring,
        tint: GOLD,
        accent: 0xb47cf4,
        stats: [
            Stat {
                id: StatId::Focus,
                value: 12,
            },
            Stat {
                id: StatId::Crit,
                value: 8,
            },
            Stat::DEFAULT,
        ],
        weight: 0.1,
        max_stack: 1,
        flavour: "Two were kept.",
    },
    ItemDef {
        name: "Moonmoth Amulet",
        kind: "Amulet",
        category: Category::Armour,
        wear: Wear::Trinket,
        rarity: Rarity::Rare,
        icon: Icon::Amulet,
        tint: 0xcfd8e6,
        accent: 0x6fb1f5,
        stats: [
            Stat {
                id: StatId::Focus,
                value: 9,
            },
            Stat {
                id: StatId::Defence,
                value: 3,
            },
            Stat::DEFAULT,
        ],
        weight: 0.2,
        max_stack: 1,
        flavour: "It flutters, faintly, near an open flame.",
    },
    ItemDef {
        name: "Redcap Tonic",
        kind: "Tonic",
        category: Category::Consumable,
        wear: Wear::None,
        rarity: Rarity::Common,
        icon: Icon::Potion,
        tint: 0xd9483b,
        accent: WOOD,
        stats: [
            Stat {
                id: StatId::Health,
                value: 40,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.3,
        max_stack: 20,
        flavour: "Tastes of cherries and second chances.",
    },
    ItemDef {
        name: "Skyglass Elixir",
        kind: "Elixir",
        category: Category::Consumable,
        wear: Wear::None,
        rarity: Rarity::Rare,
        icon: Icon::Potion,
        tint: 0x5fb6f2,
        accent: WOOD,
        stats: [
            Stat {
                id: StatId::Focus,
                value: 20,
            },
            Stat {
                id: StatId::Lasts,
                value: 90,
            },
            Stat::DEFAULT,
        ],
        weight: 0.3,
        max_stack: 20,
        flavour: "Bottled on a mountain, at noon, in silence.",
    },
    ItemDef {
        name: "Waybread",
        kind: "Ration",
        category: Category::Consumable,
        wear: Wear::None,
        rarity: Rarity::Common,
        icon: Icon::Bread,
        tint: 0xd2a25e,
        accent: 0x9a6a34,
        stats: [
            Stat {
                id: StatId::Health,
                value: 15,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.2,
        max_stack: 20,
        flavour: "Keeps for a month and tastes like it.",
    },
    ItemDef {
        name: "Firebloom Flask",
        kind: "Flask",
        category: Category::Consumable,
        wear: Wear::None,
        rarity: Rarity::Uncommon,
        icon: Icon::Flask,
        tint: 0xf08a3c,
        accent: WOOD,
        stats: [
            Stat {
                id: StatId::Attack,
                value: 10,
            },
            Stat {
                id: StatId::Lasts,
                value: 60,
            },
            Stat::DEFAULT,
        ],
        weight: 0.4,
        max_stack: 20,
        flavour: "Shake well. Then stand well back.",
    },
    ItemDef {
        name: "Scroll of the Homeward Wind",
        kind: "Scroll",
        category: Category::Consumable,
        wear: Wear::None,
        rarity: Rarity::Uncommon,
        icon: Icon::Scroll,
        tint: 0x7fae6a,
        accent: 0xe9dcc0,
        stats: [
            Stat {
                id: StatId::Reading,
                value: 3,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.1,
        max_stack: 20,
        flavour: "Read it aloud and wake beside the last hearth you lit.",
    },
    ItemDef {
        name: "Iron Ore",
        kind: "Ore",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Common,
        icon: Icon::Ore,
        tint: 0x8d8176,
        accent: 0xc97b4a,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 4,
            },
            Stat {
                id: StatId::Purity,
                value: 62,
            },
            Stat::DEFAULT,
        ],
        weight: 0.5,
        max_stack: 20,
        flavour: "Heavy, dull and exactly what the smith asked for.",
    },
    ItemDef {
        name: "Moonsilver Ingot",
        kind: "Ingot",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Rare,
        icon: Icon::Ingot,
        tint: 0xcfe0f2,
        accent: 0x6fb1f5,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 85,
            },
            Stat {
                id: StatId::Purity,
                value: 97,
            },
            Stat::DEFAULT,
        ],
        weight: 0.8,
        max_stack: 20,
        flavour: "Cold to the touch, even fresh from the crucible.",
    },
    ItemDef {
        name: "Wyrm Scale",
        kind: "Scale",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Epic,
        icon: Icon::Scale,
        tint: 0x9a6be0,
        accent: 0xe7d2ff,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 240,
            },
            Stat {
                id: StatId::Hardness,
                value: 9,
            },
            Stat::DEFAULT,
        ],
        weight: 0.4,
        max_stack: 20,
        flavour: "Shed, the hunters say. Nobody asks them twice.",
    },
    ItemDef {
        name: "Tanned Hide",
        kind: "Leather",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Common,
        icon: Icon::Hide,
        tint: 0xa87648,
        accent: 0x6e4a2a,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 6,
            },
            Stat {
                id: StatId::Hardness,
                value: 2,
            },
            Stat::DEFAULT,
        ],
        weight: 0.6,
        max_stack: 20,
        flavour: "Supple, and only slightly fragrant.",
    },
    ItemDef {
        name: "Ember Shard",
        kind: "Gem",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Uncommon,
        icon: Icon::Gem,
        tint: 0xf07a3c,
        accent: 0xffd08a,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 30,
            },
            Stat {
                id: StatId::Purity,
                value: 80,
            },
            Stat::DEFAULT,
        ],
        weight: 0.2,
        max_stack: 20,
        flavour: "A splinter of something that refuses to cool.",
    },
    ItemDef {
        name: "Raven Feather",
        kind: "Feather",
        category: Category::Material,
        wear: Wear::None,
        rarity: Rarity::Common,
        icon: Icon::Feather,
        tint: 0x565c74,
        accent: 0xaab3d6,
        stats: [
            Stat {
                id: StatId::Worth,
                value: 1,
            },
            Stat::DEFAULT,
            Stat::DEFAULT,
        ],
        weight: 0.05,
        max_stack: 20,
        flavour: "Fletchers pay for these. Ravens do not sell them.",
    },
    ItemDef {
        name: "Sealed Letter",
        kind: "Letter",
        category: Category::Quest,
        wear: Wear::None,
        rarity: Rarity::Rare,
        icon: Icon::Letter,
        tint: 0xe9dcc0,
        accent: 0xc23b2e,
        stats: [Stat::DEFAULT; 3],
        weight: 0.1,
        max_stack: 1,
        flavour: "For the hands of the lighthouse keeper, and no others.",
    },
    ItemDef {
        name: "Brass Key of the Undercroft",
        kind: "Key",
        category: Category::Quest,
        wear: Wear::None,
        rarity: Rarity::Uncommon,
        icon: Icon::Key,
        tint: 0xd9a84a,
        accent: 0x8a6a2c,
        stats: [Stat::DEFAULT; 3],
        weight: 0.2,
        max_stack: 1,
        flavour: "Three teeth, and a fourth filed away on purpose.",
    },
    ItemDef {
        name: "Cartographer's Half-Map",
        kind: "Map",
        category: Category::Quest,
        wear: Wear::None,
        rarity: Rarity::Epic,
        icon: Icon::Map,
        tint: 0xe2cfa4,
        accent: 0xc23b2e,
        stats: [Stat::DEFAULT; 3],
        weight: 0.1,
        max_stack: 1,
        flavour: "The useful half is, naturally, the other one.",
    },
];
#[derive(Clone, Copy, Default)]
struct Start {
    cell: i32,
    id: i32,
    count: i32,
}

/// A lived-in bag: mixed kinds, a few gaps, two stacks of the same tonic.
static START_BAG: [Start; 30] = [
    Start {
        cell: 0,
        id: TIDEWATER_SABRE,
        count: 1,
    },
    Start {
        cell: 1,
        id: REDCAP_TONIC,
        count: 5,
    },
    Start {
        cell: 2,
        id: HELM_OF_THE_PALE_WATCH,
        count: 1,
    },
    Start {
        cell: 3,
        id: IRON_ORE,
        count: 14,
    },
    Start {
        cell: 4,
        id: EMBERFALL_GREATSWORD,
        count: 1,
    },
    Start {
        cell: 6,
        id: WAYBREAD,
        count: 8,
    },
    Start {
        cell: 7,
        id: SEALED_LETTER,
        count: 1,
    },
    Start {
        cell: 8,
        id: HOLLOWPINE_BOW,
        count: 1,
    },
    Start {
        cell: 9,
        id: REDCAP_TONIC,
        count: 3,
    },
    Start {
        cell: 10,
        id: SCALEMAIL,
        count: 1,
    },
    Start {
        cell: 11,
        id: MOONSILVER_INGOT,
        count: 3,
    },
    Start {
        cell: 12,
        id: RING_OF_PROMISES,
        count: 1,
    },
    Start {
        cell: 13,
        id: FIREBLOOM_FLASK,
        count: 1,
    },
    Start {
        cell: 15,
        id: BRASS_KEY,
        count: 1,
    },
    Start {
        cell: 16,
        id: THISTLE_DAGGER,
        count: 1,
    },
    Start {
        cell: 17,
        id: SKYGLASS_ELIXIR,
        count: 2,
    },
    Start {
        cell: 18,
        id: BRIGANDS_JERKIN,
        count: 1,
    },
    Start {
        cell: 19,
        id: WYRM_SCALE,
        count: 2,
    },
    Start {
        cell: 20,
        id: BULWARK,
        count: 1,
    },
    Start {
        cell: 22,
        id: RAVEN_FEATHER,
        count: 12,
    },
    Start {
        cell: 23,
        id: HALF_MAP,
        count: 1,
    },
    Start {
        cell: 24,
        id: RUSTBITTEN_HATCHET,
        count: 1,
    },
    Start {
        cell: 25,
        id: HOMEWARD_SCROLL,
        count: 2,
    },
    Start {
        cell: 26,
        id: GAUNTLETS,
        count: 1,
    },
    Start {
        cell: 27,
        id: TANNED_HIDE,
        count: 9,
    },
    Start {
        cell: 28,
        id: MOONMOTH_AMULET,
        count: 1,
    },
    Start {
        cell: 29,
        id: ANTLERED_CROWN,
        count: 1,
    },
    Start {
        cell: 32,
        id: STORMCALLER_STAFF,
        count: 1,
    },
    Start {
        cell: 33,
        id: GREAVES,
        count: 1,
    },
    Start {
        cell: 34,
        id: EMBER_SHARD,
        count: 4,
    },
];
/// What the character wears when the screen opens; the trinket slot is free.
static START_WORN: [i32; 6] = [
    TRAVELLERS_HOOD,
    QUILTED_GAMBESON,
    SMITHS_MITTS,
    MARSH_WADERS,
    WAYFARERS_BLADE,
    OAKHEART_BUCKLER,
];
static SORT_NAMES: [&str; 3] = ["By kind", "By rarity", "By name"];
fn darker(c: Color, amount: f32) -> Color {
    mix(c, BLACK.with_alpha(c.a), amount)
}

fn lighter(c: Color, amount: f32) -> Color {
    mix(c, Color::rgb(0xffffff, c.a), amount)
}

/// Draws in a 64-unit square centred on (cx, cy). `flat` paints every part in
/// one colour and leaves the highlights out: the ghost of an empty slot.
struct Pen<'a> {
    list: &'a DrawList,
    cx: f32,
    cy: f32,
    /// virtual pixels per unit
    u: f32,
    flat: bool,
    flat_color: Color,
}

impl<'a> Pen<'a> {
    fn pick(&self, c: Color) -> Color {
        if self.flat { self.flat_color } else { c }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        self.list.rounded_rect(
            Rect::new(
                self.cx + x * self.u,
                self.cy + y * self.u,
                w * self.u,
                h * self.u,
            ),
            r * self.u,
            self.pick(c),
        );
    }

    /// Centre-based, turned clockwise by `angle`.
    fn turned(&self, x: f32, y: f32, w: f32, h: f32, r: f32, angle: f32, c: Color) {
        self.list.rotated_rect(
            Rect::new(
                self.cx + (x - w * 0.5) * self.u,
                self.cy + (y - h * 0.5) * self.u,
                w * self.u,
                h * self.u,
            ),
            r * self.u,
            angle,
            self.pick(c),
        );
    }

    fn disc(&self, x: f32, y: f32, r: f32, c: Color) {
        self.list.circle(
            self.cx + x * self.u,
            self.cy + y * self.u,
            r * self.u,
            self.pick(c),
        );
    }

    fn hoop(&self, x: f32, y: f32, r: f32, t: f32, c: Color) {
        self.list.ring(
            self.cx + x * self.u,
            self.cy + y * self.u,
            r * self.u,
            t * self.u,
            self.pick(c),
        );
    }

    fn tri(&self, x: f32, y: f32, w: f32, h: f32, angle: f32, c: Color) {
        self.list.triangle(
            Rect::new(
                self.cx + (x - w * 0.5) * self.u,
                self.cy + (y - h * 0.5) * self.u,
                w * self.u,
                h * self.u,
            ),
            self.pick(c),
            0.0,
            angle,
        );
    }

    fn stroke(&self, x1: f32, y1: f32, x2: f32, y2: f32, t: f32, c: Color) {
        self.list.line(
            self.cx + x1 * self.u,
            self.cy + y1 * self.u,
            self.cx + x2 * self.u,
            self.cy + y2 * self.u,
            t * self.u,
            self.pick(c),
        );
    }

    fn arc(&self, x: f32, y: f32, r: f32, t: f32, start: f32, sweep: f32, c: Color, caps: bool) {
        self.list.arc(
            self.cx + x * self.u,
            self.cy + y * self.u,
            r * self.u,
            t * self.u,
            start,
            sweep,
            self.pick(c),
            caps,
        );
    }

    fn cut(&self, x: f32, y: f32, w: f32, h: f32, corner: f32, c: Color) {
        self.list.chamfer_rect(
            Rect::new(
                self.cx + x * self.u,
                self.cy + y * self.u,
                w * self.u,
                h * self.u,
            ),
            corner * self.u,
            self.pick(c),
            0.0,
            Color::new(0.0, 0.0, 0.0, 1.0),
        );
    }

    /// Highlights only exist on the real thing.
    fn shine_disc(&self, x: f32, y: f32, r: f32, alpha: f32) {
        if !self.flat {
            self.list.circle(
                self.cx + x * self.u,
                self.cy + y * self.u,
                r * self.u,
                Color::rgb(0xffffff, alpha),
            );
        }
    }

    fn shine_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, alpha: f32) {
        if !self.flat {
            self.list.rounded_rect(
                Rect::new(
                    self.cx + x * self.u,
                    self.cy + y * self.u,
                    w * self.u,
                    h * self.u,
                ),
                r * self.u,
                Color::rgb(0xffffff, alpha),
            );
        }
    }
}

/// A blade on the diagonal: a turned rectangle, a triangle for the point, a
/// cross-guard turned the same way, a grip and a pommel.
fn draw_blade(pen: &Pen<'_>, width: f32, length: f32, guard: f32, steel: Color, trim: Color) {
    const ANGLE: f32 = core::f32::consts::FRAC_PI_4;
    const DIR: f32 = core::f32::consts::FRAC_1_SQRT_2;
    // The hilt sits bottom-left; everything is placed along the diagonal.
    let base: f32 = -11.0; // where blade meets guard, along the diagonal from the centre
    let along = |d: f32| -> f32 { d * DIR };
    let mid = base + length * 0.5;
    pen.turned(along(mid), -along(mid), width, length, 1.5, ANGLE, steel);
    let tip = base + length + width * 0.5;
    pen.tri(along(tip), -along(tip), width, width, ANGLE, steel);
    if !pen.flat {
        pen.turned(
            along(mid) - 0.9,
            -along(mid) - 0.9,
            width * 0.22,
            length * 0.9,
            0.5,
            ANGLE,
            lighter(steel, 0.55),
        );
    }
    pen.turned(
        along(base - 6.0),
        -along(base - 6.0),
        5.5,
        12.0,
        2.0,
        ANGLE,
        Color::rgb(0x5a3d28, 1.0),
    );
    pen.turned(along(base), -along(base), guard, 5.5, 2.5, ANGLE, trim);
    pen.disc(along(base - 13.5), -along(base - 13.5), 4.2, trim);
}

fn draw_torso(pen: &Pen<'_>, body: Color, trim: Color) {
    // Short sleeves: two turned rectangles behind the body.
    pen.turned(-20.0, -9.0, 13.0, 24.0, 5.0, 0.55, trim);
    pen.turned(20.0, -9.0, 13.0, 24.0, 5.0, -0.55, trim);
    pen.cut(-18.0, -19.0, 36.0, 43.0, 8.0, body);
    pen.tri(0.0, -14.0, 16.0, 10.0, PI, darker(body, 0.55));
    pen.rect(-18.0, 9.0, 36.0, 5.0, 1.0, trim);
}

fn draw_icon(
    list: &DrawList,
    def: &ItemDef,
    cx: f32,
    cy: f32,
    size: f32,
    flat: bool,
    flat_color: Color,
) {
    let pen = Pen {
        list,
        cx,
        cy,
        u: size / 64.0,
        flat,
        flat_color,
    };
    let tint = Color::rgb(def.tint, 1.0);
    let accent = Color::rgb(def.accent, 1.0);
    match def.icon {
        Icon::Sword => {
            draw_blade(&pen, 8.0, 38.0, 22.0, tint, accent);
        }
        Icon::Greatsword => {
            draw_blade(&pen, 12.5, 40.0, 30.0, tint, accent);
        }
        Icon::Dagger => {
            draw_blade(&pen, 8.0, 24.0, 18.0, tint, accent);
        }
        Icon::Bow => {
            pen.arc(-12.0, 0.0, 27.0, 5.0, 0.38, 2.38, tint, true);
            pen.stroke(-2.5, -22.5, -2.5, 22.5, 1.4, accent);
            pen.stroke(-18.0, 0.0, 19.0, 0.0, 2.2, Color::rgb(WOOD, 1.0));
            pen.tri(
                23.0,
                0.0,
                10.0,
                9.0,
                core::f32::consts::FRAC_PI_2,
                Color::rgb(STEEL, 1.0),
            );
        }
        Icon::Axe => {
            pen.turned(1.0, 3.0, 6.0, 50.0, 3.0, 0.5, accent);
            pen.arc(9.0, -13.0, 21.0, 14.0, -2.0, 1.75, tint, false);
            if !flat {
                pen.arc(9.0, -13.0, 21.0, 3.0, -2.0, 1.75, lighter(tint, 0.5), false);
            }
        }
        Icon::Staff => {
            pen.turned(-3.0, 5.0, 5.0, 50.0, 2.5, 0.35, Color::rgb(WOOD, 1.0));
            if !flat {
                list.glow(
                    Rect::new(
                        cx + 0.0 * pen.u,
                        cy - 30.0 * pen.u,
                        16.0 * pen.u,
                        16.0 * pen.u,
                    ),
                    8.0 * pen.u,
                    9.0 * pen.u,
                    accent.with_alpha(0.45),
                );
            }
            pen.hoop(8.0, -22.0, 11.5, 2.2, tint);
            pen.disc(8.0, -22.0, 6.5, accent);
            pen.shine_disc(6.0, -24.0, 2.2, 0.7);
        }
        Icon::Shield => {
            pen.cut(-20.0, -25.0, 40.0, 50.0, 12.0, accent);
            pen.cut(-16.5, -21.5, 33.0, 43.0, 10.0, tint);
            pen.rect(-3.0, -21.0, 6.0, 42.0, 1.0, darker(tint, 0.35));
            pen.rect(-16.0, -5.0, 32.0, 6.0, 1.0, darker(tint, 0.35));
            pen.disc(0.0, -2.0, 6.5, accent);
            pen.shine_disc(-1.5, -3.5, 2.2, 0.6);
        }
        Icon::Buckler => {
            pen.disc(0.0, 0.0, 25.0, accent);
            pen.disc(0.0, 0.0, 21.5, tint);
            pen.hoop(0.0, 0.0, 14.0, 2.0, darker(tint, 0.35));
            pen.disc(0.0, 0.0, 7.0, accent);
            for i in 0_i32..4 {
                let a = core::f32::consts::FRAC_PI_4 + core::f32::consts::FRAC_PI_2 * i as f32;
                pen.disc(a.sin() * 17.5, -a.cos() * 17.5, 2.2, accent);
            }
            pen.shine_disc(-2.0, -2.0, 2.4, 0.55);
        }
        Icon::Helm => {
            pen.arc(
                0.0,
                0.0,
                24.0,
                24.0,
                -core::f32::consts::FRAC_PI_2,
                core::f32::consts::PI,
                tint,
                false,
            );
            pen.rect(-24.0, -2.0, 48.0, 23.0, 7.0, tint);
            pen.rect(-15.0, 5.0, 30.0, 5.5, 2.0, darker(tint, 0.72));
            pen.rect(-2.8, 5.0, 5.6, 16.0, 2.0, darker(tint, 0.72));
            pen.rect(-26.0, -5.0, 52.0, 6.5, 3.0, accent);
            pen.shine_rect(-14.0, -19.0, 5.0, 11.0, 2.5, 0.3);
        }
        Icon::Hood => {
            pen.arc(
                0.0,
                -1.0,
                24.0,
                24.0,
                -core::f32::consts::FRAC_PI_2,
                core::f32::consts::PI,
                tint,
                false,
            );
            pen.rect(-24.0, -2.0, 48.0, 24.0, 9.0, tint);
            pen.disc(0.0, 3.0, 13.0, darker(accent, 0.45));
            pen.rect(-13.0, 3.0, 26.0, 14.0, 5.0, darker(accent, 0.45));
            pen.rect(-17.0, 15.0, 34.0, 8.0, 4.0, darker(tint, 0.22));
        }
        Icon::Crown => {
            pen.tri(-15.0, -7.0, 13.0, 22.0, -0.25, tint);
            pen.tri(0.0, -11.0, 14.0, 28.0, 0.0, tint);
            pen.tri(15.0, -7.0, 13.0, 22.0, 0.25, tint);
            pen.rect(-23.0, 4.0, 46.0, 13.0, 3.0, tint);
            pen.rect(-23.0, 13.0, 46.0, 4.0, 2.0, darker(tint, 0.3));
            pen.disc(-13.0, 9.5, 3.0, accent);
            pen.disc(0.0, 9.5, 3.6, accent);
            pen.disc(13.0, 9.5, 3.0, accent);
        }
        Icon::Chest => {
            draw_torso(&pen, tint, accent);
            pen.stroke(0.0, -6.0, 0.0, 8.0, 1.6, darker(tint, 0.4));
        }
        Icon::ScaleChest => {
            draw_torso(&pen, tint, accent);
            {
                let mut row: i32 = 0;
                while row < 3 && !flat {
                    for i in 0..4 - (row & 1) {
                        let x = -10.5 + 7.0 * i as f32 + 3.5 * (row & 1) as f32;
                        pen.disc(x, -5.0 + 6.0 * row as f32, 3.6, lighter(tint, 0.35));
                        pen.disc(x, -6.2 + 6.0 * row as f32, 3.4, tint);
                    }
                    row += 1;
                }
            }
        }
        Icon::Gloves => {
            for i in 0_i32..4 {
                pen.rect(
                    -12.0 + 6.2 * i as f32,
                    if i == 0 || i == 3 { -19.0 } else { -23.0 },
                    5.4,
                    20.0,
                    2.7,
                    tint,
                );
            }
            pen.turned(-17.0, 2.0, 6.5, 17.0, 3.2, -0.6, tint);
            pen.rect(-13.0, -6.0, 26.0, 24.0, 7.0, tint);
            pen.rect(-14.0, 14.0, 28.0, 9.0, 3.0, accent);
            pen.shine_rect(-8.0, -1.0, 16.0, 3.0, 1.5, 0.18);
        }
        Icon::Legs => {
            pen.rect(-17.0, -25.0, 14.0, 40.0, 5.0, tint);
            pen.rect(3.0, -25.0, 14.0, 40.0, 5.0, tint);
            pen.rect(-22.0, 11.0, 19.0, 12.0, 5.0, accent);
            pen.rect(3.0, 11.0, 19.0, 12.0, 5.0, accent);
            pen.disc(-10.0, -7.0, 4.5, accent);
            pen.disc(10.0, -7.0, 4.5, accent);
        }
        Icon::Ring => {
            pen.hoop(0.0, 7.0, 18.0, 5.5, tint);
            if !flat {
                pen.arc(0.0, 7.0, 18.0, 2.0, -2.2, 1.6, lighter(tint, 0.55), true);
            }
            pen.turned(
                0.0,
                -13.0,
                14.0,
                14.0,
                2.0,
                core::f32::consts::FRAC_PI_4,
                accent,
            );
            pen.shine_disc(-2.0, -15.0, 2.2, 0.7);
        }
        Icon::Amulet => {
            pen.arc(
                0.0,
                -16.0,
                21.0,
                2.4,
                core::f32::consts::FRAC_PI_2,
                core::f32::consts::PI,
                Color::rgb(GOLD, 1.0),
                true,
            );
            pen.disc(0.0, 9.0, 12.5, Color::rgb(GOLD, 1.0));
            pen.disc(0.0, 9.0, 9.5, tint);
            pen.turned(
                0.0,
                9.0,
                9.5,
                9.5,
                1.0,
                core::f32::consts::FRAC_PI_4,
                accent,
            );
            pen.shine_disc(-2.5, 6.5, 2.0, 0.7);
        }
        Icon::Potion => {
            pen.rect(-5.5, -19.0, 11.0, 16.0, 2.0, Color::rgb(0xd8e6ea, 0.85));
            pen.rect(-7.5, -20.0, 15.0, 4.0, 2.0, Color::rgb(0xd8e6ea, 1.0));
            pen.rect(-5.0, -27.0, 10.0, 8.0, 2.5, accent);
            pen.disc(0.0, 8.0, 18.0, Color::rgb(0xd8e6ea, 0.9));
            pen.disc(0.0, 8.0, 15.5, tint);
            if !flat {
                pen.arc(
                    0.0,
                    8.0,
                    15.5,
                    15.5,
                    -core::f32::consts::FRAC_PI_2,
                    core::f32::consts::PI,
                    darker(tint, 0.3),
                    false,
                );
            }
            pen.shine_disc(-7.0, 12.0, 4.0, 0.4);
            pen.shine_disc(4.0, 16.0, 1.8, 0.3);
        }
        Icon::Flask => {
            pen.rect(-5.0, -21.0, 10.0, 16.0, 2.0, Color::rgb(0xd8e6ea, 0.85));
            pen.rect(-7.0, -22.0, 14.0, 4.0, 2.0, Color::rgb(0xd8e6ea, 1.0));
            pen.rect(-4.5, -28.0, 9.0, 7.0, 2.5, accent);
            pen.tri(0.0, 7.0, 42.0, 34.0, 0.0, Color::rgb(0xd8e6ea, 0.9));
            pen.tri(0.0, 9.5, 31.0, 25.0, 0.0, tint);
            pen.shine_disc(-5.0, 15.0, 3.0, 0.4);
            pen.shine_disc(3.0, 11.0, 1.8, 0.35);
        }
        Icon::Bread => {
            pen.rect(-24.0, -11.0, 48.0, 25.0, 12.0, accent);
            pen.rect(-22.0, -12.0, 44.0, 21.0, 10.5, tint);
            for i in 0_i32..3 {
                pen.turned(
                    -11.0 + 11.0 * i as f32,
                    -2.0,
                    3.0,
                    13.0,
                    1.5,
                    0.5,
                    darker(tint, 0.3),
                );
            }
        }
        Icon::Scroll => {
            pen.rect(-17.0, -14.0, 34.0, 28.0, 2.0, accent);
            {
                let mut i: i32 = 0;
                while i < 3 && !flat {
                    pen.rect(
                        -9.0,
                        -7.0 + 6.0 * i as f32,
                        if i == 2 { 11.0 } else { 18.0 },
                        2.0,
                        1.0,
                        Color::rgb(0x5a4632, 0.55),
                    );
                    i += 1;
                }
            }
            pen.rect(-24.0, -18.0, 9.0, 36.0, 4.5, tint);
            pen.rect(15.0, -18.0, 9.0, 36.0, 4.5, tint);
            pen.shine_rect(-22.0, -14.0, 2.0, 28.0, 1.0, 0.3);
            pen.shine_rect(17.0, -14.0, 2.0, 28.0, 1.0, 0.3);
        }
        Icon::Gem => {
            pen.turned(
                0.0,
                0.0,
                30.0,
                30.0,
                3.0,
                core::f32::consts::FRAC_PI_4,
                tint,
            );
            if !flat {
                pen.tri(0.0, -10.5, 21.0, 21.0, 0.0, lighter(tint, 0.3));
                pen.tri(0.0, 10.5, 21.0, 21.0, PI, darker(tint, 0.25));
                pen.turned(
                    0.0,
                    0.0,
                    14.0,
                    14.0,
                    1.5,
                    core::f32::consts::FRAC_PI_4,
                    accent.with_alpha(0.75),
                );
            }
            pen.shine_disc(-4.0, -6.0, 2.2, 0.8);
        }
        Icon::Ore => {
            pen.turned(-9.0, 7.0, 24.0, 20.0, 6.0, 0.25, darker(tint, 0.25));
            pen.turned(9.0, 5.0, 22.0, 22.0, 6.0, -0.3, tint);
            pen.turned(-1.0, -9.0, 20.0, 17.0, 5.0, 0.5, lighter(tint, 0.15));
            pen.disc(-3.0, -9.0, 2.6, accent);
            pen.disc(10.0, 3.0, 3.2, accent);
            pen.disc(-10.0, 9.0, 2.2, accent);
        }
        Icon::Ingot => {
            pen.cut(-17.0, -15.0, 40.0, 17.0, 5.0, darker(tint, 0.35));
            pen.cut(-23.0, -3.0, 46.0, 19.0, 6.0, tint);
            pen.shine_rect(-16.0, 1.0, 32.0, 3.5, 1.5, 0.45);
            pen.rect(-16.0, 10.0, 32.0, 2.5, 1.0, darker(tint, 0.3));
        }
        Icon::Scale => {
            pen.tri(0.0, 12.0, 31.0, 24.0, PI, tint);
            pen.disc(0.0, -6.0, 17.0, tint);
            if !flat {
                pen.arc(
                    0.0,
                    -6.0,
                    17.0,
                    3.0,
                    -1.9,
                    2.2,
                    accent.with_alpha(0.8),
                    true,
                );
                pen.stroke(0.0, -14.0, 0.0, 18.0, 1.8, darker(tint, 0.35));
            }
        }
        Icon::Hide => {
            pen.disc(-18.0, -13.0, 6.5, tint);
            pen.disc(18.0, -13.0, 6.5, tint);
            pen.disc(-18.0, 13.0, 6.5, tint);
            pen.disc(18.0, 13.0, 6.5, tint);
            pen.rect(-20.0, -17.0, 40.0, 34.0, 10.0, tint);
            pen.rect(-13.0, -10.0, 26.0, 20.0, 6.0, lighter(tint, 0.14));
            {
                let mut i: i32 = 0;
                while i < 4 && !flat {
                    pen.rect(-10.5 + 6.0 * i as f32, -1.0, 3.5, 2.0, 1.0, accent);
                    i += 1;
                }
            }
        }
        Icon::Feather => {
            pen.turned(2.0, -2.0, 15.0, 44.0, 7.5, 0.62, tint);
            if !flat {
                pen.turned(4.5, -4.0, 5.0, 38.0, 2.5, 0.62, lighter(tint, 0.22));
            }
            pen.stroke(-21.0, 23.0, 15.0, -19.0, 1.8, accent);
        }
        Icon::Letter => {
            pen.rect(-23.0, -15.0, 46.0, 30.0, 3.0, tint);
            if !flat {
                pen.stroke(-21.0, -13.0, 0.0, 3.0, 1.4, Color::rgb(0x6a5540, 0.6));
                pen.stroke(21.0, -13.0, 0.0, 3.0, 1.4, Color::rgb(0x6a5540, 0.6));
            }
            pen.disc(0.0, 3.0, 6.5, accent);
            pen.shine_disc(-1.5, 1.5, 1.8, 0.4);
        }
        Icon::Key => {
            pen.hoop(-13.0, 13.0, 10.5, 4.2, tint);
            pen.stroke(-6.0, 6.0, 19.0, -19.0, 4.2, tint);
            pen.stroke(12.0, -12.0, 17.5, -6.5, 3.6, tint);
            pen.stroke(18.0, -18.0, 23.5, -12.5, 3.6, tint);
            pen.shine_disc(-17.0, 9.0, 1.6, 0.6);
        }
        Icon::Map => {
            pen.rect(-23.0, -17.0, 46.0, 34.0, 3.0, tint);
            if !flat {
                pen.rect(-8.0, -17.0, 1.5, 34.0, 0.0, Color::rgb(0x6a5540, 0.3));
                pen.rect(7.0, -17.0, 1.5, 34.0, 0.0, Color::rgb(0x6a5540, 0.3));
                for i in 0_i32..5 {
                    // A dotted trail wandering up to the cross.
                    let t = i as f32;
                    pen.disc(
                        -16.0 + 5.6 * t,
                        8.0 - 4.0 * (t * 0.9).sin() - 2.0 * t,
                        1.3,
                        Color::rgb(0x6a5540, 0.8),
                    );
                }
                pen.stroke(11.0, -9.0, 17.0, -3.0, 2.0, accent);
                pen.stroke(17.0, -9.0, 11.0, -3.0, 2.0, accent);
            }
        }
    }
}

fn cell_rect(cell: i32) -> Rect {
    let column = cell % COLUMNS;
    let row = cell / COLUMNS;
    Rect::new(
        GRID_X + column as f32 * (SLOT + GAP),
        GRID_Y + row as f32 * (SLOT + GAP),
        SLOT,
        SLOT,
    )
}

/// Head, chest, hands and legs down the left of the figure; the two hands and
/// the trinket down its right.
fn wear_rect(slot: i32) -> Rect {
    if slot < 4 {
        return Rect::new(CHAR_X + 24.0, 240.0 + slot as f32 * WEAR_PITCH, SLOT, SLOT);
    }
    Rect::new(
        CHAR_X + CHAR_W - 24.0 - SLOT,
        298.0 + (slot - 4) as f32 * WEAR_PITCH,
        SLOT,
        SLOT,
    )
}

/// A focusable place: a cell of the bag view or an equipment slot.
#[derive(Clone, Copy, Default)]
struct Place {
    worn: bool,
    index: i32,
}

fn place_rect(place: Place) -> Rect {
    if place.worn {
        wear_rect(place.index)
    } else {
        cell_rect(place.index)
    }
}

/// One item object. It lives in a bag slot, an equipment slot or the hand, and
/// its drawn position chases wherever that is.
#[derive(Clone, Copy, Default)]
struct Stack {
    alive: bool,
    /// fading out after a merge or the last use
    dying: bool,
    def: i32,
    count: i32,
    /// centre
    x: Spring,
    y: Spring,
    /// 0 hidden by the filter, 1 visible
    show: Spring,
    /// 1 while carried
    lift: Spring,
    /// count changed
    pop: Pulse,
    /// seconds before it starts travelling (sort stagger)
    delay: f32,
}

impl Stack {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        alive: false,
        dying: false,
        def: 0,
        count: 0,
        x: Spring::DEFAULT,
        y: Spring::DEFAULT,
        show: Spring::DEFAULT,
        lift: Spring::DEFAULT,
        pop: Pulse::DEFAULT,
        delay: 0.0,
    };
}

#[derive(Clone, Copy)]
struct Puff {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    /// 0..1; 1 is spent
    age: f32,
    size: f32,
    color: Color,
}

impl Puff {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        x: 0.0,
        y: 0.0,
        dx: 0.0,
        dy: 0.0,
        age: 1.0,
        size: 0.0,
        color: Color::DEFAULT,
    };
}

impl Default for Puff {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What Cross would do with the carried item on the focused place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict {
    #[default]
    Nothing,
    SetDown,
    Swap,
    Merge,
    Equip,
    WrongSlot,
    WrongTab,
    NoRoom,
    StackFull,
}

fn is_refusal(verdict: Verdict) -> bool {
    verdict >= Verdict::WrongSlot
}

/// What the tooltip shows. Two tips are equal when they describe the same
/// thing; the count may change without a cross-fade.
#[derive(Clone, Copy)]
struct Tip {
    /// -1: an empty place
    def: i32,
    count: i32,
    /// the equipment slot under the focus, if any
    wear: i32,
    worn: bool,
}

impl Tip {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        def: -1,
        count: 0,
        wear: -1,
        worn: false,
    };
}

impl Default for Tip {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Tip {
    fn same(&self, other: Tip) -> bool {
        self.def == other.def && self.wear == other.wear && self.worn == other.worn
    }
}

/// Two digits that count, without zeros at the end.
fn two_digits(value: f32) -> String {
    let text = if value >= 10.0 {
        format!("{value:.0}")
    } else if value >= 1.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

/// A line of actions.
#[derive(Clone)]
struct Line {
    button: Button,
    text: String,
    bad: bool,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            button: Button::None,
            text: String::new(),
            bad: false,
        }
    }
}

fn glyph_style() -> GlyphStyle {
    GlyphStyle {
        body: Color::rgb(0x1a110b, 0.92),
        edge: Color::rgb(0x8f7658, 0.9),
        ink: INK,
        label: INK.with_alpha(0.86),
        tinted_faces: true,
    }
}

struct Inventory {
    context: Context,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// The model: item objects, and which of them each place holds.
    stacks: [Stack; POOL as usize],
    /// bag slot -> item, -1 empty
    bag: [i32; CELLS as usize],
    /// equipment slot -> item
    worn: [i32; WEAR_SLOTS as usize],
    /// shown cell -> bag slot
    view: [i32; CELLS as usize],
    /// bag slot -> shown cell
    cell_of: [i32; CELLS as usize],
    /// the carried item
    held: i32,
    /// where it was lifted from (a bag slot, not a cell)
    origin: Place,
    focus: Place,
    tab: i32,
    sort: i32,
    menu_open: bool,
    /// Animation state.
    ring: SpringRect,
    ring_color: SpringColor,
    tab_ring: SpringRect,
    tab_rects: [Rect; TABS as usize],
    tab_nudge: Pulse,
    nudge: Pulse,
    nudge_x: f32,
    nudge_y: f32,
    deny: Pulse,
    deny_rect: Rect,
    figure_flash: Pulse,
    flash_color: Color,
    /// 1 while something is in the hand
    carry: Spring,
    attack: Spring,
    defence: Spring,
    weight: Spring,
    shown: Tip,
    previous: Tip,
    tip_timer: Timer,
    tip_color: SpringColor,
    menu: Spring,
    menu_position: Spring,
    puffs: [Puff; 7],
    float: String,
    float_x: f32,
    float_y: f32,
    float_timer: Timer,
    notice: String,
    notice_bad: bool,
    notice_age: f32,
}

impl Inventory {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            stacks: [Stack::DEFAULT; 64],
            bag: [0; 40],
            worn: [0; 7],
            view: [0; 40],
            cell_of: [0; 40],
            held: -1,
            origin: Place::default(),
            focus: Place::default(),
            tab: 0,
            sort: 0,
            menu_open: false,
            ring: SpringRect::default(),
            ring_color: SpringColor::default(),
            tab_ring: SpringRect::default(),
            tab_rects: [Rect::DEFAULT; 6],
            tab_nudge: Pulse::default(),
            nudge: Pulse::default(),
            nudge_x: 0.0,
            nudge_y: 0.0,
            deny: Pulse::default(),
            deny_rect: Rect::default(),
            figure_flash: Pulse::default(),
            flash_color: AMBER,
            carry: Spring::default(),
            attack: Spring::default(),
            defence: Spring::default(),
            weight: Spring::default(),
            shown: Tip::default(),
            previous: Tip::default(),
            tip_timer: Timer::default(),
            tip_color: SpringColor::default(),
            menu: Spring::default(),
            menu_position: Spring::default(),
            puffs: [Puff::DEFAULT; 7],
            float: String::new(),
            float_x: 0.0,
            float_y: 0.0,
            float_timer: Timer::default(),
            notice: String::new(),
            notice_bad: false,
            notice_age: 10.0,
        };
        this.bag.fill(-1);
        this.worn.fill(-1);
        for &start in &START_BAG {
            this.bag[start.cell as usize] = this.spawn(start.id, start.count);
        }
        for &id in &START_WORN {
            this.worn[ITEMS[id as usize].wear as usize] = this.spawn(id, 1);
        }
        this.layout_tabs();
        this.rebuild_view();
        this.aim_stacks();
        for stack in &mut this.stacks {
            stack.x.snap(stack.x.target);
            stack.y.snap(stack.y.target);
            stack.show.snap(1.0);
        }
        this.ring.snap(place_rect(this.focus).inset(-4.0));
        this.ring_color.snap(this.focus_color());
        this.tab_ring.snap(this.tab_rects[0]);
        this.attack.snap(this.total(StatId::Attack) as f32);
        this.defence.snap(this.total(StatId::Defence) as f32);
        this.weight.snap(this.carried_weight());
        let value = this.current_tip();
        this.previous = value;
        this.shown = value;
        this.tip_color.snap(Self::tip_accent(this.shown));
        this
    }

    fn def_of(stack: &Stack) -> &'static ItemDef {
        &ITEMS[stack.def as usize]
    }

    fn stack(&self, index: i32) -> &Stack {
        &self.stacks[index as usize]
    }

    fn stack_mut(&mut self, index: i32) -> &mut Stack {
        &mut self.stacks[index as usize]
    }

    fn spawn(&mut self, def: i32, count: i32) -> i32 {
        for i in 0..POOL {
            let s = i as usize;
            if self.stacks[s].alive {
                continue;
            }
            self.stacks[s] = Stack {
                x: Spring::default(),
                y: Spring::default(),
                show: Spring::default(),
                lift: Spring::default(),
                pop: Pulse::default(),
                ..Stack::default()
            };
            self.stacks[s].alive = true;
            self.stacks[s].def = def;
            self.stacks[s].count = count;
            self.stacks[s].show.snap(1.0);
            return i;
        }
        -1
    }

    fn tab_of(def: &ItemDef) -> i32 {
        def.category as i32 + 1
    }

    /// The view maps cells to bag slots. "All" shows every slot in place; a
    /// category shows its items packed from the first cell, in bag order.
    fn rebuild_view(&mut self) {
        self.view.fill(-1);
        self.cell_of.fill(-1);
        let mut next: i32 = 0;
        for slot in 0..CELLS {
            let item = self.bag[slot as usize];
            if self.tab == 0 {
                self.view[slot as usize] = slot;
                self.cell_of[slot as usize] = slot;
            } else if item >= 0 && Self::tab_of(Self::def_of(self.stack(item))) == self.tab {
                self.view[next as usize] = slot;
                self.cell_of[slot as usize] = {
                    let before = next;
                    next += 1;
                    before
                };
            }
        }
    }

    fn stack_at(&self, place: Place) -> i32 {
        if place.worn {
            return self.worn[place.index as usize];
        }
        let slot = self.view[place.index as usize];
        if slot >= 0 {
            self.bag[slot as usize]
        } else {
            -1
        }
    }

    fn first_free(&self, except: i32) -> i32 {
        for slot in 0..CELLS {
            if slot != except && self.bag[slot as usize] < 0 {
                return slot;
            }
        }
        -1
    }

    /// The empty slot closest to a cell of the "All" view.
    fn nearest_free(&self, cell: i32) -> i32 {
        let mut best: i32 = -1;
        let mut best_distance = 1 << 20;
        for slot in 0..CELLS {
            if self.bag[slot as usize] >= 0 {
                continue;
            }
            let dx = slot % COLUMNS - cell % COLUMNS;
            let dy = slot / COLUMNS - cell / COLUMNS;
            if dx * dx + dy * dy < best_distance {
                best_distance = dx * dx + dy * dy;
                best = slot;
            }
        }
        best
    }

    fn used_slots(&self) -> i32 {
        let mut used: i32 = 0;
        for &item in &self.bag {
            used += if item >= 0 { 1 } else { 0 };
        }
        used
    }

    fn total(&self, id: StatId) -> i32 {
        let mut sum: i32 = 0;
        for &item in &self.worn {
            if item < 0 {
                continue;
            }
            for &stat in &Self::def_of(self.stack(item)).stats {
                sum += if stat.id == id { stat.value } else { 0 };
            }
        }
        sum
    }

    /// Everything on the character: bag, gear and whatever is in the hand.
    fn carried_weight(&self) -> f32 {
        let mut sum: f32 = 0.0;
        for s in &self.stacks {
            if s.alive && !s.dying {
                sum += Self::def_of(s).weight * s.count as f32;
            }
        }
        sum
    }

    fn verdict(&self) -> Verdict {
        if self.held < 0 {
            return Verdict::Nothing;
        }
        let held = self.stack(self.held);
        let def = Self::def_of(held);
        if self.focus.worn {
            return if def.wear as i32 == self.focus.index {
                Verdict::Equip
            } else {
                Verdict::WrongSlot
            };
        }
        // A filtered bag only takes what it shows.
        if self.tab != 0 && Self::tab_of(def) != self.tab {
            return Verdict::WrongTab;
        }
        let slot = self.view[self.focus.index as usize];
        let other = if slot >= 0 {
            self.bag[slot as usize]
        } else {
            -1
        };
        if other < 0 {
            if self.tab == 0 || !self.origin.worn {
                return Verdict::SetDown;
            }
            return if self.first_free(-1) >= 0 {
                Verdict::SetDown
            } else {
                Verdict::NoRoom
            };
        }
        if self.stack(other).def == held.def && def.max_stack > 1 {
            return if self.stack(other).count < def.max_stack {
                Verdict::Merge
            } else {
                Verdict::StackFull
            };
        }
        // The displaced item goes where the carried one came from. Gear that
        // was lifted off the character leaves a slot only its own kind fits.
        if !self.origin.worn || Self::def_of(self.stack(other)).wear as i32 == self.origin.index {
            return Verdict::Swap;
        }
        if self.first_free(slot) >= 0 {
            Verdict::Swap
        } else {
            Verdict::NoRoom
        }
    }

    fn update_field(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav != Direction::None {
            self.move_focus(input, feedback);
        }
        if input.is_pressed(Action::JumpPrev) || input.is_pressed(Action::JumpNext) {
            self.change_tab(
                if input.is_pressed(Action::JumpNext) {
                    1
                } else {
                    -1
                },
                feedback,
            );
        }
        if input.is_pressed(Action::Confirm) {
            if self.held < 0 {
                self.pick_up(feedback);
            } else {
                self.place(feedback);
            }
        }
        if input.is_pressed(Action::Back) {
            if self.held >= 0 {
                // The item flies home; the focus stays where the player left it.
                self.return_held();
                feedback.play(Cue::Back, 1.0, self.focus_pan(), 1.0);
                self.notice("Put back where it came from.", false);
            } else if self.tab != 0 {
                self.change_tab(-self.tab, feedback);
            }
        }
        if input.is_pressed(Action::North) {
            if self.held >= 0 {
                self.refuse(feedback, "Set the item down first.");
            } else {
                self.quick_action(feedback);
            }
        }
        if input.is_pressed(Action::West) {
            if self.held >= 0 {
                self.refuse(feedback, "Set the item down first.");
            } else {
                self.split(feedback);
            }
        }
        if input.is_pressed(Action::Menu) {
            if self.held >= 0 {
                self.refuse(feedback, "Set the item down before sorting.");
            } else {
                self.menu_open = true;
                self.menu_position.snap(self.sort as f32);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            }
        }
    }

    fn update_menu(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.sort + (if input.nav == Direction::Down { 1 } else { -1 });
            if (0..SORTS).contains(&next) {
                self.sort = next;
                feedback.play(Cue::Focus, 1.05 - 0.05 * self.sort as f32, 0.3, 1.0);
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.3, 0.6);
                self.nudge.trigger(1.0);
                self.nudge_x = 0.0;
                self.nudge_y = if input.nav == Direction::Down {
                    1.0
                } else {
                    -1.0
                };
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.sort_bag();
            self.menu_open = false;
            // One sound for the whole shuffle, not a chain of ticks.
            feedback.play(Cue::Cascade, 1.0, 0.0, 1.0);
            let text = format!(
                "Sorted {}.",
                if self.sort == 0 {
                    "by kind"
                } else if self.sort == 1 {
                    "by rarity"
                } else {
                    "by name"
                }
            );
            self.notice(&text, false);
        } else if input.is_pressed(Action::Back) || input.is_pressed(Action::Menu) {
            self.menu_open = false;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn focus_pan(&self) -> f32 {
        pan_for_x(place_rect(self.focus).cx())
    }

    /// The slot of [first, last] whose centre is closest in height.
    fn nearest_wear(first: i32, last: i32, cy: f32) -> i32 {
        let mut best = first;
        for slot in first..=last {
            if (wear_rect(slot).cy() - cy).abs() < (wear_rect(best).cy() - cy).abs() {
                best = slot;
            }
        }
        best
    }

    fn move_focus(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let mut next = self.focus;
        let mut moved = false;
        let cy = place_rect(self.focus).cy();
        if !self.focus.worn {
            let column = self.focus.index % COLUMNS;
            let row = self.focus.index / COLUMNS;
            match input.nav {
                Direction::Left => {
                    next = if column > 0 {
                        Place {
                            worn: false,
                            index: self.focus.index - 1,
                        }
                    } else {
                        Place {
                            worn: true,
                            index: Self::nearest_wear(4, 6, cy),
                        }
                    };
                    moved = true;
                }
                Direction::Right => {
                    moved = column < COLUMNS - 1;
                    next.index = self.focus.index + 1;
                }
                Direction::Up => {
                    moved = row > 0;
                    next.index = self.focus.index - COLUMNS;
                }
                Direction::Down => {
                    moved = row < ROWS - 1;
                    next.index = self.focus.index + COLUMNS;
                }
                Direction::None => {}
            }
        } else {
            let left_column = self.focus.index < 4;
            let first = if left_column { 0 } else { 4 };
            let last = if left_column { 3 } else { 6 };
            match input.nav {
                Direction::Left => {
                    moved = !left_column;
                    next.index = Self::nearest_wear(0, 3, cy);
                }
                Direction::Right => {
                    moved = true;
                    if left_column {
                        next.index = Self::nearest_wear(4, 6, cy);
                    } else {
                        // Back into the bag, on the row level with this slot.
                        let row = (cy - GRID_Y - SLOT * 0.5) / (SLOT + GAP);
                        next = Place {
                            worn: false,
                            index: (row.round() as i64 as i32).max(0).min(ROWS - 1) * COLUMNS,
                        };
                    }
                }
                Direction::Up => {
                    moved = self.focus.index > first;
                    next.index = self.focus.index - 1;
                }
                Direction::Down => {
                    moved = self.focus.index < last;
                    next.index = self.focus.index + 1;
                }
                Direction::None => {}
            }
        }
        if moved {
            self.focus = next;
            let r = place_rect(self.focus);
            // Carrying sounds different from looking: the item slides along.
            if self.held >= 0 {
                feedback.play(Cue::Slide, 1.0, pan_for_x(r.cx()), 0.7);
            } else {
                feedback.play(Cue::Focus, 1.06 - 0.00016 * r.cy(), pan_for_x(r.cx()), 1.0);
            }
        } else if !input.nav_repeat {
            feedback.play(Cue::Error, 1.0, self.focus_pan(), 0.6);
            feedback.rumble(0.25, 0.05);
            self.nudge.trigger(1.0);
            self.nudge_x = if input.nav == Direction::Left {
                -1.0
            } else if input.nav == Direction::Right {
                1.0
            } else {
                0.0
            };
            self.nudge_y = if input.nav == Direction::Up {
                -1.0
            } else if input.nav == Direction::Down {
                1.0
            } else {
                0.0
            };
        }
    }

    fn change_tab(&mut self, step: i32, feedback: &mut Feedback) {
        let next = self.tab + step;
        if !(0..TABS).contains(&next) {
            feedback.play(Cue::Error, 1.0, 0.0, 0.6);
            self.tab_nudge.trigger(1.0);
            return;
        }
        self.tab = next;
        self.rebuild_view();
        feedback.play(
            Cue::Tab,
            0.94 + 0.03 * self.tab as f32,
            pan_for_x(self.tab_rects[self.tab as usize].cx()),
            1.0,
        );
    }

    fn pick_up(&mut self, feedback: &mut Feedback) {
        let item = self.stack_at(self.focus);
        if item < 0 {
            self.refuse(feedback, "Nothing here to lift.");
            return;
        }
        if self.focus.worn {
            self.origin = self.focus;
            self.worn[self.focus.index as usize] = -1;
        } else {
            let slot = self.view[self.focus.index as usize];
            self.origin = Place {
                worn: false,
                index: slot,
            };
            self.bag[slot as usize] = -1;
        }
        self.held = item;
        self.rebuild_view();
        feedback.play(Cue::Pickup, 1.0, self.focus_pan(), 1.0);
    }

    /// Puts the carried item back where it was lifted from.
    fn return_held(&mut self) {
        if self.origin.worn {
            self.worn[self.origin.index as usize] = self.held;
        } else {
            self.bag[self.origin.index as usize] = self.held;
        }
        self.held = -1;
        self.rebuild_view();
    }

    fn place(&mut self, feedback: &mut Feedback) {
        let what = self.verdict();
        let held = self.held as usize;
        let def = Self::def_of(&self.stacks[held]);
        let pan = self.focus_pan();
        match what {
            Verdict::WrongSlot => {
                let text = format!("{} {}.", def.name, WEAR_REFUSALS[self.focus.index as usize]);
                self.refuse(feedback, &text);
                return;
            }
            Verdict::WrongTab => {
                let text = format!(
                    "This view holds {} only. Switch to All.",
                    TAB_NAMES[self.tab as usize]
                );
                self.refuse(feedback, &text);
                return;
            }
            Verdict::NoRoom => {
                self.refuse(feedback, "The bag is full.");
                return;
            }
            Verdict::StackFull => {
                self.refuse(feedback, "That stack is full.");
                return;
            }
            Verdict::Nothing => {
                return;
            }
            Verdict::Equip => {
                // What was worn travels to the slot the new piece came from.
                let before = self.worn[self.focus.index as usize];
                self.worn[self.focus.index as usize] = self.held;
                if before >= 0 {
                    self.bag[self.origin.index as usize] = before;
                }
                self.held = -1;
                self.equipped(def, pan, feedback);
            }
            Verdict::SetDown => {
                let mut slot = self.focus.index;
                if self.tab != 0 {
                    slot = if self.origin.worn {
                        self.first_free(-1)
                    } else {
                        self.origin.index
                    };
                }
                self.bag[slot as usize] = self.held;
                self.held = -1;
                feedback.play(Cue::Drop, 1.0, pan, 1.0);
            }
            Verdict::Merge => {
                let other = self.stack_at(self.focus) as usize;
                let moved = self.stacks[held]
                    .count
                    .min(def.max_stack - self.stacks[other].count);
                self.stacks[other].count += moved;
                self.stacks[held].count -= moved;
                self.stacks[other].pop.trigger(1.0);
                // The pitch climbs with the stack: a bigger pile sounds fuller.
                feedback.play(
                    Cue::Merge,
                    Self::merge_pitch(self.stacks[other].count),
                    pan,
                    1.0,
                );
                let text = format!("Stacked: {} {}.", self.stacks[other].count, def.name);
                self.notice(&text, false);
                if self.stacks[held].count == 0 {
                    // The carried stack sinks into the other one and is gone.
                    self.stacks[held].dying = true;
                    self.stacks[held].x.target = self.stacks[other].x.target;
                    self.stacks[held].y.target = self.stacks[other].y.target;
                    self.held = -1;
                }
            }
            Verdict::Swap => {
                let slot = self.view[self.focus.index as usize];
                let other = self.bag[slot as usize];
                self.bag[slot as usize] = self.held;
                self.held = -1;
                if !self.origin.worn {
                    self.bag[self.origin.index as usize] = other;
                    feedback.play(Cue::Rotate, 1.0, pan, 1.0);
                } else if Self::def_of(self.stack(other)).wear as i32 == self.origin.index {
                    self.worn[self.origin.index as usize] = other;
                    self.equipped(Self::def_of(self.stack(other)), pan, feedback);
                } else {
                    self.bag[self.first_free(slot) as usize] = other;
                    feedback.play(Cue::Rotate, 1.0, pan, 1.0);
                }
            }
        }
        self.rebuild_view();
    }

    fn merge_pitch(count: i32) -> f32 {
        (0.8 + 0.02 * count as f32).min(1.4)
    }

    /// A stronger loadout answers higher.
    fn power_pitch(&self) -> f32 {
        let power = (self.total(StatId::Attack) + self.total(StatId::Defence)) as f32;
        (0.8 + power / 250.0).clamp(0.8, 1.4)
    }

    fn equipped(&mut self, def: &ItemDef, pan: f32, feedback: &mut Feedback) {
        feedback.play(Cue::Connect, self.power_pitch(), pan, 1.0);
        self.figure_flash.trigger(1.0);
        self.flash_color = rarity_color(def.rarity);
        let text = format!("{} equipped.", def.name);
        self.notice(&text, false);
    }

    /// Triangle: the obvious thing to do with what is under the focus.
    fn quick_action(&mut self, feedback: &mut Feedback) {
        let item = self.stack_at(self.focus);
        if item < 0 {
            self.refuse(feedback, "Nothing here to use.");
            return;
        }
        let s = item as usize;
        let def = Self::def_of(&self.stacks[s]);
        let pan = self.focus_pan();
        if self.focus.worn {
            let slot = self.first_free(-1);
            if slot < 0 {
                self.refuse(feedback, "The bag is full.");
                return;
            }
            self.worn[self.focus.index as usize] = -1;
            self.bag[slot as usize] = item;
            feedback.play(Cue::Drop, 1.0, pan, 1.0);
            let text = format!("{} taken off.", def.name);
            self.notice(&text, false);
        } else if def.wear != Wear::None {
            // Quick-equip: trade places with whatever is worn there.
            let wear = def.wear as usize;
            let slot = self.view[self.focus.index as usize];
            self.bag[slot as usize] = self.worn[wear];
            self.worn[wear] = item;
            self.equipped(def, pan, feedback);
        } else if def.category == Category::Consumable {
            self.stacks[s].count -= 1;
            self.stacks[s].pop.trigger(1.0);
            self.float_text(def, self.stacks[s].x.value, self.stacks[s].y.value);
            let text = if self.stacks[s].count > 0 {
                feedback.play(Cue::Reveal, 1.0, pan, 1.0);
                format!("Used one {}. {} left.", def.name, self.stacks[s].count)
            } else {
                // The last one: the stack disappears in a puff.
                let slot = self.view[self.focus.index as usize];
                self.bag[slot as usize] = -1;
                self.stacks[s].dying = true;
                self.puff(
                    self.stacks[s].x.value,
                    self.stacks[s].y.value,
                    rarity_color(def.rarity),
                );
                feedback.play(Cue::Flip, 1.0, pan, 1.0);
                format!("Used the last {}.", def.name)
            };
            self.notice(&text, false);
        } else {
            self.refuse(
                feedback,
                if def.category == Category::Quest {
                    "Quest items cannot be used, only carried."
                } else {
                    "Materials are for the forge, not for the road."
                },
            );
            return;
        }
        self.rebuild_view();
    }

    /// Square: half of a stack goes to the nearest empty slot.
    fn split(&mut self, feedback: &mut Feedback) {
        let item = if self.focus.worn {
            -1
        } else {
            self.stack_at(self.focus)
        };
        if item < 0 || Self::def_of(self.stack(item)).max_stack <= 1 || self.stack(item).count < 2 {
            self.refuse(
                feedback,
                if item >= 0 && Self::def_of(self.stack(item)).category == Category::Quest {
                    "Quest items cannot be split."
                } else {
                    "Only a stack of two or more can be split."
                },
            );
            return;
        }
        let slot = if self.tab == 0 {
            self.nearest_free(self.focus.index)
        } else {
            self.first_free(-1)
        };
        let half = if slot >= 0 {
            self.spawn(self.stack(item).def, self.stack(item).count / 2)
        } else {
            -1
        };
        if half < 0 {
            self.refuse(feedback, "No empty slot for the other half.");
            return;
        }
        let from = item as usize;
        let to = half as usize;
        self.stacks[from].count -= self.stacks[to].count;
        self.stacks[from].pop.trigger(1.0);
        self.stacks[to].pop.trigger(1.0);
        // The new half starts on top of its parent and travels out of it.
        self.stacks[to].x.snap(self.stacks[from].x.value);
        self.stacks[to].y.snap(self.stacks[from].y.value);
        self.bag[slot as usize] = half;
        self.rebuild_view();
        feedback.play(Cue::Place, 1.0, self.focus_pan(), 1.0);
        let text = format!(
            "Split into {} and {}.",
            self.stacks[from].count, self.stacks[to].count
        );
        self.notice(&text, false);
    }

    fn sort_bag(&mut self) {
        let mut items = [0; 40];
        let mut count: i32 = 0;
        for &item in &self.bag {
            if item >= 0 {
                items[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = item;
            }
        }
        let mode = self.sort;
        crate::order_values(&mut items[..(count) as usize], |a: i32, b: i32| -> bool {
            let da = Self::def_of(self.stack(a));
            let db = Self::def_of(self.stack(b));
            if mode == 0 {
                if da.category != db.category {
                    return da.category < db.category;
                }
                if da.wear != db.wear {
                    return da.wear < db.wear;
                }
            }
            if mode != 2 && da.rarity != db.rarity {
                return da.rarity > db.rarity;
            }
            let order = da.name.cmp(db.name) as i32;
            if order != 0 {
                return order < 0;
            }
            self.stack(a).count > self.stack(b).count
        });
        self.bag.fill(-1);
        for i in 0..count {
            let item = items[i as usize];
            self.bag[i as usize] = item;
            // Items leave one after the other, in the order they will lie.
            self.stack_mut(item).delay = if self.context.settings.get().reduced_motion {
                0.0
            } else {
                0.016 * i as f32
            };
        }
        self.rebuild_view();
    }

    fn refuse(&mut self, feedback: &mut Feedback, why: &str) {
        feedback.play(Cue::Invalid, 1.0, self.focus_pan(), 0.85);
        feedback.rumble(0.25, 0.05);
        self.deny.trigger(1.0);
        self.deny_rect = place_rect(self.focus);
        self.notice(why, true);
    }

    fn notice(&mut self, text: &str, bad: bool) {
        self.notice = text.to_string();
        self.notice_bad = bad;
        self.notice_age = 0.0;
    }

    fn puff(&mut self, x: f32, y: f32, color: Color) {
        for i in 0..self.puffs.len() as i32 {
            let angle = i as f32 * 0.898 + 0.4;
            let reach = 44.0 + 9.0 * (i % 3) as f32;
            let p = &mut self.puffs[i as usize];
            *p = Puff {
                x,
                y,
                dx: angle.sin() * reach,
                dy: -angle.cos() * reach,
                age: 0.0,
                size: 5.0 + 2.0 * (i % 3) as f32,
                color,
            };
        }
    }

    fn float_text(&mut self, def: &ItemDef, x: f32, y: f32) {
        let stat = def.stats[0];
        if stat.id == StatId::Health || stat.id == StatId::Attack || stat.id == StatId::Focus {
            self.float = format!("{:+} {}", stat.value, stat_name(stat.id));
        } else {
            self.float = String::from("Used");
        }
        self.float_x = x;
        self.float_y = y;
        self.float_timer.start(0.9);
    }

    fn aim(s: &mut Stack, r: Rect) {
        if s.delay > 0.0 {
            return;
        }
        s.x.target = r.cx();
        s.y.target = r.cy();
    }

    /// Tells every item where it lives now. Hidden items keep their place and
    /// fade, so they travel from it when the filter lets them back in.
    fn aim_stacks(&mut self) {
        for slot in 0..CELLS {
            let item = self.bag[slot as usize];
            if item < 0 {
                continue;
            }
            let s = item as usize;
            let cell = self.cell_of[slot as usize];
            self.stacks[s].show.target = if cell >= 0 { 1.0 } else { 0.0 };
            self.stacks[s].lift.target = 0.0;
            if cell >= 0 {
                Self::aim(&mut self.stacks[s], cell_rect(cell));
            }
        }
        for slot in 0..WEAR_SLOTS {
            let item = self.worn[slot as usize];
            if item < 0 {
                continue;
            }
            let s = item as usize;
            self.stacks[s].show.target = 1.0;
            self.stacks[s].lift.target = 0.0;
            Self::aim(&mut self.stacks[s], wear_rect(slot));
        }
        if self.held >= 0 {
            let s = self.held as usize;
            self.stacks[s].show.target = 1.0;
            self.stacks[s].lift.target = 1.0;
            self.stacks[s].delay = 0.0;
            Self::aim(&mut self.stacks[s], place_rect(self.focus));
        }
    }

    fn focus_color(&self) -> Color {
        if is_refusal(self.verdict()) {
            return BAD;
        }
        let item = if self.held >= 0 {
            self.held
        } else {
            self.stack_at(self.focus)
        };
        if item >= 0 {
            mix(
                rarity_color(Self::def_of(self.stack(item)).rarity),
                INK,
                0.35,
            )
        } else {
            INK
        }
    }

    fn current_tip(&self) -> Tip {
        let mut tip = Tip::default();
        let mut item = self.stack_at(self.focus);
        tip.wear = if self.focus.worn {
            self.focus.index
        } else {
            -1
        };
        // Over an empty place, and over any equipment slot, the tooltip keeps
        // describing the carried item: that is where its comparison matters.
        if self.held >= 0 && (item < 0 || self.focus.worn) {
            item = self.held;
        }
        tip.worn = self.focus.worn && item >= 0 && item != self.held;
        if item >= 0 {
            tip.def = self.stack(item).def;
            tip.count = self.stack(item).count;
        }
        tip
    }

    fn tip_accent(tip: Tip) -> Color {
        if tip.def >= 0 {
            rarity_color(ITEMS[tip.def as usize].rarity)
        } else {
            Color::rgb(0x8a7a66, 1.0)
        }
    }

    fn animate(&mut self, dt: f32) {
        let calm = self.context.settings.get().reduced_motion;
        self.aim_stacks();
        for i in 0..POOL {
            let s = i as usize;
            if !self.stacks[s].alive {
                continue;
            }
            self.stacks[s].delay = (self.stacks[s].delay - dt).max(0.0);
            if self.stacks[s].dying {
                self.stacks[s].show.target = 0.0;
                self.stacks[s].lift.target = 0.0;
            }
            // The carried item is softer than the ring, so it trails behind it.
            let omega = if calm {
                60.0
            } else if i == self.held {
                13.0
            } else {
                15.0
            };
            self.stacks[s].x.update(dt, omega);
            self.stacks[s].y.update(dt, omega);
            self.stacks[s]
                .show
                .update(dt, if self.stacks[s].dying { 16.0 } else { 12.0 });
            self.stacks[s]
                .lift
                .update(dt, if calm { 60.0 } else { 20.0 });
            self.stacks[s].pop.update(dt, 7.0);
            if self.stacks[s].dying && self.stacks[s].show.value < 0.03 {
                self.stacks[s].alive = false;
            }
        }
        self.ring.target(place_rect(self.focus).inset(-4.0));
        self.ring.update(dt, if calm { 60.0 } else { 22.0 });
        self.ring_color.target(self.focus_color());
        self.ring_color.update(dt, 14.0);
        self.tab_ring.target(self.tab_rects[self.tab as usize]);
        self.tab_ring.update(dt, if calm { 60.0 } else { 18.0 });
        self.tab_nudge.update(dt, 9.0);
        self.nudge.update(dt, 9.0);
        self.deny.update(dt, 5.0);
        self.figure_flash.update(dt, 3.5);
        self.carry.target = if self.held >= 0 { 1.0 } else { 0.0 };
        self.carry.update(dt, 10.0);
        // The totals count to their new values instead of jumping.
        self.attack.target = self.total(StatId::Attack) as f32;
        self.defence.target = self.total(StatId::Defence) as f32;
        self.weight.target = self.carried_weight();
        let counting = if calm { 60.0 } else { 7.0 };
        self.attack.update(dt, counting);
        self.defence.update(dt, counting);
        self.weight.update(dt, counting);
        let tip = self.current_tip();
        if !tip.same(self.shown) {
            self.previous = self.shown;
            self.tip_timer.start(if calm { 0.12 } else { 0.3 });
            self.tip_color.target(Self::tip_accent(tip));
        }
        self.shown = tip;
        self.tip_timer.update(dt);
        self.tip_color.update(dt, 9.0);
        self.menu.target = if self.menu_open { 1.0 } else { 0.0 };
        self.menu.update(dt, if calm { 40.0 } else { 14.0 });
        self.menu_position.target = self.sort as f32;
        self.menu_position.update(dt, 22.0);
        for p in &mut self.puffs {
            p.age = (p.age + dt / 0.55).min(1.0);
        }
        self.float_timer.update(dt);
    }

    /// The screen assembles as a diagonal sweep from the top-left corner.
    fn arrive(&self, x: f32, y: f32) -> f32 {
        let index = ((x - MARGIN) / 150.0 + (y - 120.0) / 150.0) as i32;
        stagger(self.age, index.max(0), 0.045, 0.45)
    }

    fn rise(&self, in_: f32) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.0
        } else {
            22.0 * (1.0 - in_)
        }
    }

    fn panel(list: &DrawList, r: Rect) {
        list.shadow(
            Rect::new(r.x, r.y + 12.0, r.w, r.h),
            PANEL_RADIUS,
            34.0,
            Color::rgb(0x000000, 0.4),
        );
        list.gradient_rect(
            r,
            PANEL_RADIUS,
            LEATHER.with_alpha(0.86),
            darker(LEATHER, 0.3).with_alpha(0.9),
        );
        list.bordered_rect(r, PANEL_RADIUS, CLEAR, 1.5, INK.with_alpha(0.1));
    }

    /// An inset well: darker than the panel, shaded from the top, fine border.
    fn well(list: &DrawList, r: Rect, edge: f32) {
        list.rounded_rect(r, RADIUS, WELL.with_alpha(0.82));
        list.gradient_rect(
            Rect::new(r.x, r.y, r.w, r.h * 0.6),
            RADIUS,
            Color::rgb(0x000000, 0.42),
            CLEAR,
        );
        list.bordered_rect(r, RADIUS, CLEAR, 1.5, WELL_EDGE.with_alpha(edge));
    }

    fn label(&self, list: &DrawList, words: &str, x: f32, y: f32, color: Color, align: Align) {
        text(
            list,
            &self.context.fonts.semibold,
            words,
            x,
            y,
            16.0,
            color,
            align,
            3.0,
        );
    }

    fn draw_header(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.05, 0.5);
        list.push_opacity(in_);
        let y = 136.0 - self.rise(in_) * 0.5;
        let w = text(
            list,
            &fonts.display,
            "Satchel",
            MARGIN - 3.0,
            y,
            62.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Wren Ashdale  ·  Wayfarer of the ninth road",
            MARGIN + w + 28.0,
            y,
            24.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        // The purse, top right: a coin from two discs.
        text(
            list,
            &fonts.semibold,
            "1,284",
            1824.0,
            y,
            28.0,
            INK,
            Align::Right,
            0.0,
        );
        let coin = 1824.0 - fonts.semibold.measure("1,284", 28.0, 0.0) - 28.0;
        list.circle(coin, y - 10.0, 15.0, Color::rgb(0xb07a2a, 1.0));
        list.circle(coin, y - 11.5, 13.5, Color::rgb(GOLD, 1.0));
        list.ring(coin, y - 11.5, 9.0, 1.6, Color::rgb(0xb07a2a, 0.8));
        list.pop_opacity();
    }

    /// The silhouette takes the colour of what it wears and lights the part
    /// that belongs to the focused equipment slot.
    fn part_color(&self, wear: Wear) -> Color {
        let mut color = HIDE;
        let item = self.worn[wear as usize];
        if item >= 0 {
            color = mix(
                color,
                rarity_color(Self::def_of(self.stack(item)).rarity),
                0.34,
            );
        }
        if self.focus.worn && self.focus.index == wear as i32 {
            color = lighter(color, 0.28 + 0.1 * breathe(self.clock, 2.4));
        }
        mix(color, self.flash_color, 0.5 * self.figure_flash.value)
    }

    fn draw_figure(&self, list: &DrawList) {
        let cx = CHAR_X + CHAR_W * 0.5;
        let calm = self.context.settings.get().reduced_motion;
        // A slow breath: the shoulders rise a pixel or two.
        let breath = if calm {
            0.0
        } else {
            (self.clock * 1.3).sin() * 1.5
        };
        if self.figure_flash.value > 0.01 {
            list.glow(
                Rect::new(cx - 70.0, 300.0, 140.0, 330.0),
                70.0,
                70.0,
                self.flash_color.with_alpha(0.45 * self.figure_flash.value),
            );
        }
        let legs = self.part_color(Wear::Legs);
        let body = self.part_color(Wear::Chest);
        let hands = self.part_color(Wear::Hands);
        list.shadow(
            Rect::new(cx - 84.0, 662.0, 168.0, 14.0),
            7.0,
            20.0,
            Color::rgb(0x000000, 0.55),
        );
        list.rounded_rect(
            Rect::new(cx - 52.0, 652.0, 50.0, 22.0),
            10.0,
            darker(legs, 0.18),
        );
        list.rounded_rect(
            Rect::new(cx + 2.0, 652.0, 50.0, 22.0),
            10.0,
            darker(legs, 0.18),
        );
        list.rounded_rect(Rect::new(cx - 44.0, 500.0, 40.0, 166.0), 16.0, legs);
        list.rounded_rect(Rect::new(cx + 4.0, 500.0, 40.0, 166.0), 16.0, legs);
        // Arms are turned rectangles hanging from the shoulders.
        list.rotated_rect(
            Rect::new(cx - 87.0, 356.0 - breath, 26.0, 138.0),
            13.0,
            0.15,
            darker(body, 0.12),
        );
        list.rotated_rect(
            Rect::new(cx + 61.0, 356.0 - breath, 26.0, 138.0),
            13.0,
            -0.15,
            darker(body, 0.12),
        );
        list.circle(cx - 85.0, 494.0 - breath, 15.0, hands);
        list.circle(cx + 85.0, 494.0 - breath, 15.0, hands);
        list.rounded_rect(
            Rect::new(cx - 46.0, 478.0, 92.0, 44.0),
            18.0,
            darker(legs, 0.1),
        );
        list.rounded_rect(
            Rect::new(cx - 10.0, 322.0 - breath, 20.0, 30.0),
            6.0,
            darker(HIDE, 0.1),
        );
        // Shoulders wider than the waist, and a belt where body and legs meet.
        list.rounded_rect(
            Rect::new(cx - 62.0, 342.0 - breath, 124.0, 64.0),
            28.0,
            body,
        );
        list.rounded_rect(
            Rect::new(cx - 50.0, 362.0 - breath, 100.0, 132.0),
            22.0,
            body,
        );
        list.rounded_rect(
            Rect::new(cx - 50.0, 480.0, 100.0, 11.0),
            4.0,
            darker(body, 0.32),
        );
        list.rounded_rect(
            Rect::new(cx - 8.0, 479.0, 16.0, 13.0),
            3.0,
            mix(HIDE, AMBER, 0.45),
        );
        list.circle(cx, 298.0 - breath, 34.0, self.part_color(Wear::Head));
        // What the hands hold and the trinket at the collar, in the items' own colours.
        let weapon = self.worn[Wear::MainHand as usize];
        let on_weapon = self.focus.worn && self.focus.index == Wear::MainHand as i32;
        if weapon >= 0 {
            list.rotated_rect(
                Rect::new(cx + 95.0, 414.0 - breath, 7.0, 92.0),
                3.0,
                0.2,
                Color::rgb(Self::def_of(self.stack(weapon)).tint, 1.0),
            );
        } else if on_weapon {
            list.ring(cx + 85.0, 494.0 - breath, 21.0, 2.0, INK.with_alpha(0.5));
        }
        let shield = self.worn[Wear::OffHand as usize];
        let on_shield = self.focus.worn && self.focus.index == Wear::OffHand as i32;
        if shield >= 0 {
            list.circle(
                cx - 88.0,
                478.0 - breath,
                27.0,
                Color::rgb(Self::def_of(self.stack(shield)).accent, 1.0),
            );
            list.circle(
                cx - 88.0,
                478.0 - breath,
                23.0,
                Color::rgb(Self::def_of(self.stack(shield)).tint, 1.0),
            );
            list.circle(
                cx - 88.0,
                478.0 - breath,
                6.0,
                Color::rgb(Self::def_of(self.stack(shield)).accent, 1.0),
            );
        } else if on_shield {
            list.ring(cx - 85.0, 494.0 - breath, 21.0, 2.0, INK.with_alpha(0.5));
        }
        let trinket = self.worn[Wear::Trinket as usize];
        let on_trinket = self.focus.worn && self.focus.index == Wear::Trinket as i32;
        if trinket >= 0 {
            list.circle(
                cx,
                366.0 - breath,
                7.0,
                Color::rgb(Self::def_of(self.stack(trinket)).accent, 1.0),
            );
        } else if on_trinket {
            list.ring(cx, 366.0 - breath, 9.0, 2.0, INK.with_alpha(0.5));
        }
    }

    /// The two leather panels and, on top of them, the light of the focus
    /// ring. A glow fills its interior, so it has to lie under the wells: an
    /// empty focused slot then stays a dark well with light around it.
    fn draw_panels(&self, list: &DrawList) {
        let left = stagger(self.age, 1, 0.06, 0.5);
        list.push_opacity(left);
        Self::panel(
            list,
            Rect::new(CHAR_X, TOP + self.rise(left), CHAR_W, BOTTOM - TOP),
        );
        list.pop_opacity();
        list.push_opacity(stagger(self.age, 2, 0.06, 0.5));
        Self::panel(
            list,
            Rect::new(
                BAG_X,
                GRID_Y - 16.0,
                BAG_W,
                ROWS as f32 * (SLOT + GAP) - GAP + 32.0,
            ),
        );
        list.pop_opacity();
        let ring = self.focus_ring();
        list.glow(
            ring,
            RADIUS + 4.0,
            20.0,
            self.ring_color
                .value((0.26 + 0.12 * breathe(self.clock, 2.4)) * self.arrive(ring.x, ring.y)),
        );
        if self.deny.value > 0.01 {
            list.glow(
                self.deny_rect,
                RADIUS,
                26.0,
                BAD.with_alpha(0.7 * self.deny.value),
            );
        }
    }

    fn draw_character(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let card = Rect::new(CHAR_X, TOP, CHAR_W, BOTTOM - TOP);
        let in_ = stagger(self.age, 1, 0.06, 0.5);
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, self.rise(in_));
        // Centred over the figure, clear of an item lifted off the top slots.
        self.label(
            list,
            "EQUIPMENT",
            card.cx(),
            card.y + 40.0,
            AMBER,
            Align::Center,
        );
        self.draw_figure(list);
        for slot in 0..WEAR_SLOTS {
            let r = wear_rect(slot);
            // The slot a carried item belongs in pulses: it would take it.
            let wanted = self.held >= 0 && Self::def_of(self.stack(self.held)).wear as i32 == slot;
            if wanted {
                list.glow(r, RADIUS, 18.0, self.target_light(0.3, 0.4));
            }
            Self::well(list, r, 0.55);
            if wanted {
                list.bordered_rect(r, RADIUS, CLEAR, 2.0, self.target_light(0.5, 0.5));
            }
            if self.worn[slot as usize] < 0 {
                Self::draw_ghost(list, slot, r.cx(), r.cy(), 50.0);
            }
            let focused = self.focus.worn && self.focus.index == slot;
            self.label(
                list,
                &upper(WEAR_NAMES[slot as usize]),
                r.cx(),
                r.y + r.h + 19.0,
                INK.with_alpha(if focused { 0.95 } else { 0.5 }),
                Align::Center,
            );
        }
        // Totals.
        let y: f32 = 720.0;
        list.rounded_rect(
            Rect::new(card.x + 24.0, y - 14.0, card.w - 48.0, 1.5),
            0.0,
            INK.with_alpha(0.1),
        );
        self.draw_total(
            list,
            Rect::new(card.x + 24.0, y, 208.0, 84.0),
            "ATTACK",
            self.attack,
            Wear::MainHand,
        );
        self.draw_total(
            list,
            Rect::new(card.x + 248.0, y, 208.0, 84.0),
            "DEFENCE",
            self.defence,
            Wear::OffHand,
        );
        // The carry bar warms from parchment to amber as the limit comes near.
        let fraction = self.weight.value / CARRY_LIMIT;
        let bar_color = mix(INK.with_alpha(0.75), WARM, inverse_lerp(0.7, 0.9, fraction));
        self.label(
            list,
            "CARRY WEIGHT",
            card.x + 24.0,
            842.0,
            INK.with_alpha(0.55),
            Align::Left,
        );
        let words = format!("{:.1} / {:.0}", self.weight.value, CARRY_LIMIT);
        text(
            list,
            &fonts.mono,
            &words,
            card.x + card.w - 24.0,
            843.0,
            21.0,
            bar_color,
            Align::Right,
            0.0,
        );
        let bar = Rect::new(card.x + 24.0, 858.0, card.w - 48.0, 10.0);
        list.rounded_rect(bar, 5.0, WELL.with_alpha(0.85));
        if fraction > 0.8 {
            list.glow(
                Rect::new(bar.x, bar.y, bar.w * clamp01(fraction), bar.h),
                5.0,
                10.0,
                WARM.with_alpha(0.25 + 0.12 * self.pulse()),
            );
        }
        list.gradient_rect_h(
            Rect::new(bar.x, bar.y, (bar.w * clamp01(fraction)).max(10.0), bar.h),
            5.0,
            darker(bar_color, 0.25),
            bar_color,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_total(&self, list: &DrawList, r: Rect, name: &str, value: Spring, emblem: Wear) {
        let fonts = &self.context.fonts;
        list.rounded_rect(r, 18.0, WELL.with_alpha(0.5));
        self.label(
            list,
            name,
            r.x + 20.0,
            r.y + 32.0,
            INK.with_alpha(0.55),
            Align::Left,
        );
        // While the number is still counting it glows the colour of the change.
        let moving = clamp01((value.target - value.value).abs() / 3.0);
        let color = mix(
            INK,
            if value.target > value.value {
                GOOD
            } else {
                BAD
            },
            moving,
        );
        let words = format!("{}", value.value.round() as i64 as i32);
        text(
            list,
            &fonts.mono,
            &words,
            r.x + 19.0,
            r.y + 70.0,
            36.0,
            color,
            Align::Left,
            0.0,
        );
        Self::draw_ghost(list, emblem as i32, r.x + r.w - 44.0, r.cy(), 44.0);
    }

    /// The emblem of an equipment slot: the icon of a typical piece, flat.
    fn draw_ghost(list: &DrawList, slot: i32, cx: f32, cy: f32, size: f32) {
        const TYPICAL: [i32; 7] = [
            HELM_OF_THE_PALE_WATCH,
            QUILTED_GAMBESON,
            GAUNTLETS,
            GREAVES,
            WAYFARERS_BLADE,
            BULWARK,
            RING_OF_PROMISES,
        ];
        draw_icon(
            list,
            &ITEMS[TYPICAL[slot as usize] as usize],
            cx,
            cy,
            size,
            true,
            Color::rgb(0x4a3929, 1.0),
        );
    }

    /// Shared slow pulse for everything that says "this can go here".
    fn pulse(&self) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.5
        } else {
            breathe(self.clock, 1.3)
        }
    }

    /// The amber light of a place that would take the carried item. It fades
    /// in with the lift and breathes between `low` and `low + swing`.
    fn target_light(&self, low: f32, swing: f32) -> Color {
        AMBER.with_alpha(self.carry.value * (low + swing * self.pulse()))
    }

    fn layout_tabs(&mut self) {
        let glyph = button_width(Button::L2, 36.0) + 14.0;
        let room = BAG_W - 2.0 * glyph;
        let mut sum: f32 = 0.0;
        let mut widths: [f32; 6] = [0.0; 6];
        for i in 0..TABS {
            widths[i as usize] =
                self.context
                    .fonts
                    .semibold
                    .measure(TAB_NAMES[i as usize], 22.0, 0.0);
            sum += widths[i as usize];
        }
        // The spare width is shared out as padding, so the row fills the column.
        let pad = (room - sum) / TABS as f32;
        let mut x = BAG_X + glyph;
        for i in 0..TABS {
            self.tab_rects[i as usize] = Rect::new(x, TOP, widths[i as usize] + pad, 48.0);
            x += widths[i as usize] + pad;
        }
    }

    fn draw_tabs(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 2, 0.06, 0.5);
        list.push_opacity(in_);
        let style = glyph_style();
        let nudge = shake(self.tab_nudge.value, self.clock, 8.0, 9.0);
        draw_button(list, fonts, &style, Button::L2, BAG_X, TOP + 24.0, 36.0);
        draw_button(
            list,
            fonts,
            &style,
            Button::R2,
            BAG_X + BAG_W - button_width(Button::R2, 36.0),
            TOP + 24.0,
            36.0,
        );
        let mut pill = self.tab_ring.value();
        pill.x += nudge;
        list.rounded_rect(pill.inset(2.0), 22.0, INK.with_alpha(0.1));
        list.rounded_rect(
            Rect::new(pill.x + 18.0, pill.y + pill.h - 5.0, pill.w - 36.0, 3.0),
            1.5,
            AMBER,
        );
        for i in 0..TABS {
            let r = self.tab_rects[i as usize];
            let active = i == self.tab;
            text(
                list,
                if active {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                TAB_NAMES[i as usize],
                r.cx(),
                r.y + 32.0 - self.rise(in_) * 0.4,
                22.0,
                INK.with_alpha(if active { 1.0 } else { 0.58 }),
                Align::Center,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_bag(&self, list: &DrawList) {
        let what = self.verdict();
        for cell in 0..CELLS {
            let r = cell_rect(cell);
            let appear = self.arrive(r.x, r.y);
            list.push_opacity(appear);
            let item = self.stack_at(Place {
                worn: false,
                index: cell,
            });
            // A carried stack makes its twins pulse: they would take it in.
            let twin = self.held >= 0
                && item >= 0
                && self.stack(item).def == self.stack(self.held).def
                && Self::def_of(self.stack(item)).max_stack > 1;
            if twin {
                list.glow(r, RADIUS, 18.0, self.target_light(0.3, 0.4));
            }
            // Empty cells brighten a little while something is in the hand.
            let open = self.held >= 0
                && item < 0
                && !is_refusal(what)
                && what != Verdict::Nothing
                && (self.tab == 0 || cell == self.packed_count());
            Self::well(
                list,
                r,
                if open {
                    0.55 + 0.3 * self.carry.value * self.pulse()
                } else {
                    0.55
                },
            );
            if twin {
                list.bordered_rect(r, RADIUS, CLEAR, 2.0, self.target_light(0.5, 0.5));
            }
            list.pop_opacity();
        }
        // Where the carried item came from: a dashed-looking mark in its slot.
        if self.held >= 0 && !self.origin.worn && self.tab == 0 {
            let r = cell_rect(self.origin.index).inset(30.0);
            list.bordered_rect(r, 8.0, CLEAR, 2.0, INK.with_alpha(0.22 * self.carry.value));
        } else if self.held >= 0 && self.origin.worn {
            let r = wear_rect(self.origin.index).inset(4.0);
            list.bordered_rect(r, 11.0, CLEAR, 2.0, INK.with_alpha(0.16 * self.carry.value));
        }
    }

    /// In a filtered view, the cell after the last shown item.
    fn packed_count(&self) -> i32 {
        let mut count: i32 = 0;
        for &slot in &self.view {
            count += if slot >= 0 { 1 } else { 0 };
        }
        count
    }

    /// One item: its own tile (rarity border, glow rising from below), the icon
    /// and the count. A lifted item grows, tilts and casts a shadow.
    fn draw_stack(&self, list: &DrawList, s: &Stack, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let def = Self::def_of(s);
        let rarity = rarity_color(def.rarity);
        let lift = s.lift.value;
        let scale = 1.0 + LIFT_SCALE * lift + 0.16 * s.pop.value
            - (if s.dying {
                0.4 * (1.0 - s.show.value)
            } else {
                0.0
            });
        let mut cx = s.x.value;
        let cy = s.y.value - LIFT * lift;
        let calm = self.context.settings.get().reduced_motion;
        if lift > 0.5 {
            cx += shake(self.deny.value, self.clock, 10.0, 11.0);
        }
        let tile = Rect::new(cx - PLATE * 0.5, cy - PLATE * 0.5, PLATE, PLATE);
        let fill = mix(Color::rgb(0x1b120b, 1.0), rarity, 0.1);
        list.push_opacity(alpha);
        list.push_transform(scale, cx, cy, 0.0, 0.0);
        if lift > 0.02 {
            // The tile leans into its movement: a turned backing under an
            // upright icon reads as the whole item tilting.
            let lean = (s.x.velocity * 0.00028).clamp(-0.14, 0.14);
            let tilt = if calm { 0.0 } else { lift * (lean - 0.05) };
            list.shadow(
                Rect::new(
                    tile.x,
                    tile.y + (10.0 + 16.0 * lift) / scale,
                    tile.w,
                    tile.h,
                ),
                12.0,
                18.0 + 20.0 * lift,
                Color::rgb(0x000000, 0.3 + 0.3 * lift),
            );
            list.rotated_rect(tile.inset(-1.5), 13.0, tilt, rarity);
            list.rotated_rect(tile.inset(1.5), 10.5, tilt, mix(fill, rarity, 0.08));
            list.rotated_rect(
                Rect::new(
                    tile.x + 4.0,
                    tile.y + tile.h * 0.5,
                    tile.w - 8.0,
                    tile.h * 0.5 - 4.0,
                ),
                9.0,
                tilt,
                rarity.with_alpha(0.16),
            );
        } else {
            list.rounded_rect(tile, 11.0, fill);
            list.gradient_rect(tile, 11.0, rarity.with_alpha(0.0), rarity.with_alpha(0.3));
            list.bordered_rect(tile, 11.0, CLEAR, 2.0, rarity.with_alpha(0.9));
        }
        draw_icon(
            list,
            def,
            cx,
            cy - (if def.max_stack > 1 { 3.0 } else { 0.0 }),
            56.0,
            false,
            Color::new(0.0, 0.0, 0.0, 1.0),
        );
        // Quest items carry a small amber diamond in the corner.
        if def.category == Category::Quest {
            list.rotated_rect(
                Rect::new(tile.x + 7.0, tile.y + 7.0, 10.0, 10.0),
                2.0,
                core::f32::consts::FRAC_PI_4,
                AMBER,
            );
        }
        if def.max_stack > 1 && s.count > 0 {
            // The count sits on a dark plate, in the face whose digits share
            // one width, so it does not jitter as it changes.
            let words = format!("{}", s.count);
            let w = fonts.mono.measure(&words, 20.0, 0.0);
            list.rounded_rect(
                Rect::new(
                    tile.x + tile.w - w - 15.0,
                    tile.y + tile.h - 28.0,
                    w + 11.0,
                    24.0,
                ),
                8.0,
                Color::rgb(0x0e0805, 0.86),
            );
            text(
                list,
                &fonts.mono,
                &words,
                tile.x + tile.w - 9.5,
                tile.y + tile.h - 9.5,
                20.0,
                INK,
                Align::Right,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn in_motion(s: &Stack) -> bool {
        (s.x.value - s.x.target).abs() + (s.y.value - s.y.target).abs() > 1.0
            || s.lift.value > 0.02
            || s.pop.value > 0.01
    }

    fn draw_stacks(&self, list: &DrawList) {
        let ring = self.focus_ring();
        let ring_in = self.arrive(ring.x, ring.y);
        if self.deny.value > 0.01 {
            // A refused place flashes red.
            list.rounded_rect(
                self.deny_rect,
                RADIUS,
                BAD.with_alpha(0.4 * self.deny.value),
            );
            list.bordered_rect(
                self.deny_rect,
                RADIUS,
                CLEAR,
                3.0,
                BAD.with_alpha(self.deny.value),
            );
        }
        // Resting items first, travelling ones above them, the carried one last.
        for pass in 0_i32..2 {
            for i in 0..POOL {
                let s = self.stack(i);
                if !s.alive || i == self.held || Self::in_motion(s) != (pass == 1) {
                    continue;
                }
                self.draw_stack(
                    list,
                    s,
                    s.show.value * self.arrive(s.x.value - 44.0, s.y.value - 44.0),
                );
            }
        }
        // The ring's border goes over the items, under the one in the hand.
        list.bordered_rect(
            ring,
            RADIUS + 4.0,
            CLEAR,
            3.0,
            self.ring_color.value(ring_in),
        );
        if self.held >= 0 {
            self.draw_stack(list, self.stack(self.held), 1.0);
        }
    }

    fn focus_ring(&self) -> Rect {
        let mut ring = self.ring.value();
        let amount = shake(self.nudge.value, self.clock, 10.0, 9.0);
        ring.x += amount * self.nudge_x;
        ring.y += amount * self.nudge_y;
        ring
    }

    fn draw_effects(&self, list: &DrawList) {
        // The puff of a used-up stack: small discs that spread, grow and fade.
        for p in &self.puffs {
            if p.age >= 1.0 {
                continue;
            }
            let t = cubic_out(p.age);
            list.circle(
                p.x + p.dx * t,
                p.y + p.dy * t,
                p.size * (0.6 + 1.2 * t),
                mix(p.color, INK, 0.4).with_alpha(0.7 * (1.0 - p.age)),
            );
        }
        if self.float_timer.running {
            let t = self.float_timer.progress();
            let alpha = clamp01(t * 6.0) * (1.0 - cubic_in(t));
            let y = self.float_y - 52.0 - 34.0 * cubic_out(t);
            let w = self.context.fonts.semibold.measure(&self.float, 24.0, 0.0) + 28.0;
            list.rounded_rect(
                Rect::new(self.float_x - w * 0.5, y - 25.0, w, 36.0),
                18.0,
                Color::rgb(0x120b07, 0.85 * alpha),
            );
            text(
                list,
                &self.context.fonts.semibold,
                &self.float,
                self.float_x,
                y,
                24.0,
                GOOD.with_alpha(alpha),
                Align::Center,
                0.0,
            );
        }
    }

    /// The strip under the bag: how full it is, the rarity key, and one line
    /// that explains the last thing that happened or was refused.
    fn draw_footer(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let card = Rect::new(BAG_X, 788.0, BAG_W, BOTTOM - 788.0);
        let in_ = stagger(self.age, 6, 0.06, 0.5);
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, self.rise(in_));
        Self::panel(list, card);
        self.label(
            list,
            "BAG",
            card.x + 24.0,
            card.y + 38.0,
            INK.with_alpha(0.55),
            Align::Left,
        );
        let words = format!("{} / {}", self.used_slots(), CELLS);
        text(
            list,
            &fonts.mono,
            &words,
            card.x + 78.0,
            card.y + 39.0,
            21.0,
            INK,
            Align::Left,
            0.0,
        );
        let mut x = card.x + card.w - 24.0;
        for i in (0..=4_i32).rev() {
            let c = rarity_color(Rarity::ALL[i as usize]);
            x -= text(
                list,
                &fonts.regular,
                RARITY_NAMES[i as usize],
                x,
                card.y + 38.0,
                20.0,
                INK.with_alpha(0.62),
                Align::Right,
                0.0,
            );
            list.circle(x - 13.0, card.y + 31.0, 5.5, c);
            x -= 40.0;
        }
        list.rounded_rect(
            Rect::new(card.x + 24.0, card.y + 56.0, card.w - 48.0, 1.5),
            0.0,
            INK.with_alpha(0.1),
        );
        // The notice fades over the standing line and gives it back later.
        // The standing line is gone before the notice arrives, so the two are
        // never legible on top of each other.
        let gone = 1.0 - smoothstep((self.notice_age - 3.2) / 0.5);
        let noticed = !self.notice.is_empty();
        let show = if noticed {
            clamp01((self.notice_age - 0.07) / 0.16) * gone
        } else {
            0.0
        };
        let rest = if noticed {
            1.0 - clamp01(self.notice_age / 0.07) * gone
        } else {
            1.0
        };
        let base = card.y + 92.0;
        if rest > 0.01 {
            text(
                list,
                &fonts.regular,
                &fonts
                    .regular
                    .font
                    .fit(&self.standing_line(), 24.0, card.w - 48.0, 0.0),
                card.x + 24.0,
                base,
                24.0,
                INK.with_alpha(0.62 * rest * rest),
                Align::Left,
                0.0,
            );
        }
        if show > 0.01 {
            let c = if self.notice_bad { BAD } else { AMBER };
            list.circle(card.x + 31.0, base - 8.0, 5.0, c.with_alpha(show));
            text(
                list,
                &fonts.regular,
                &fonts
                    .regular
                    .font
                    .fit(&self.notice, 24.0, card.w - 76.0, 0.0),
                card.x + 48.0,
                base + 4.0 * (1.0 - show),
                24.0,
                mix(INK, c, if self.notice_bad { 0.35 } else { 0.0 }).with_alpha(show),
                Align::Left,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn standing_line(&self) -> String {
        if self.held >= 0 {
            let def = Self::def_of(self.stack(self.held));
            return format!(
                "{}{}{}",
                "Carrying ",
                def.name,
                if def.wear != Wear::None {
                    ". Its slot on the figure is lit."
                } else if def.max_stack > 1 {
                    ". Matching stacks are lit."
                } else {
                    ". Set it down anywhere."
                }
            );
        }
        if self.tab != 0 {
            return format!(
                "{}{} only. Items keep their place in the bag.",
                "Showing ", TAB_NAMES[self.tab as usize]
            );
        }
        "Lift an item, carry it and set it down. Like kinds stack.".to_string()
    }

    /// The worn item a tip is compared with, or -1.
    fn rival(&self, tip: Tip) -> i32 {
        if tip.def < 0 || tip.worn || ITEMS[tip.def as usize].wear == Wear::None {
            return -1;
        }
        let item = self.worn[ITEMS[tip.def as usize].wear as usize];
        if item >= 0 { self.stack(item).def } else { -1 }
    }

    fn stat_value(def: &ItemDef, id: StatId) -> i32 {
        for &stat in &def.stats {
            if stat.id == id {
                return stat.value;
            }
        }
        0
    }

    /// The lines of actions under the tooltip: what each button would do now.
    fn actions(&self, lines: &mut [Line]) -> i32 {
        let count: Cell<i32> = Cell::new(0);
        let mut add = |button: Button, text: &str, bad: bool| {
            let line = &mut lines[({
                let before = count.get();
                count.set(before + 1);
                before
            }) as usize];
            line.button = button;
            line.bad = bad;
            line.text = text.to_string();
        };
        if self.held >= 0 {
            match self.verdict() {
                Verdict::SetDown => {
                    add(Button::Cross, "Set down here", false);
                }
                Verdict::Swap => {
                    add(Button::Cross, "Swap the two", false);
                }
                Verdict::Merge => {
                    add(Button::Cross, "Add to this stack", false);
                }
                Verdict::Equip => {
                    add(Button::Cross, "Equip", false);
                }
                Verdict::WrongSlot => {
                    add(Button::Cross, "Does not belong here", true);
                }
                Verdict::WrongTab => {
                    add(Button::Cross, "Not in this view", true);
                }
                Verdict::NoRoom => {
                    add(Button::Cross, "The bag is full", true);
                }
                Verdict::StackFull => {
                    add(Button::Cross, "Stack is full", true);
                }
                Verdict::Nothing => {}
            }
            add(Button::Circle, "Put it back", false);
            return count.get();
        }
        let item = self.stack_at(self.focus);
        if item < 0 {
            return 0;
        }
        let def = Self::def_of(self.stack(item));
        add(Button::Cross, "Lift and carry", false);
        if self.focus.worn {
            add(Button::Triangle, "Take off", false);
        } else if def.wear != Wear::None {
            let worn = self.worn[def.wear as usize];
            let text = if worn >= 0 {
                String::from("Equip, swapping with worn")
            } else {
                String::from("Equip")
            };
            add(Button::Triangle, &text, false);
        } else if def.category == Category::Consumable {
            add(Button::Triangle, "Use one", false);
        }
        if !self.focus.worn && def.max_stack > 1 && self.stack(item).count >= 2 {
            add(Button::Square, "Split the stack in half", false);
        }
        count.get()
    }

    /// One tip's content, drawn at an opacity and a slide so two can cross-fade.
    fn draw_tip(&self, list: &DrawList, tip: Tip, card: Rect, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let x = card.x + 28.0 + slide;
        let w = card.w - 56.0;
        let mut y = card.y + 28.0;
        list.push_opacity(alpha);
        Self::well(list, Rect::new(x, y, 76.0, 76.0), 0.55);
        if tip.def < 0 {
            if tip.wear >= 0 {
                Self::draw_ghost(list, tip.wear, x + 38.0, y + 38.0, 46.0);
            }
            self.label(
                list,
                if tip.wear >= 0 {
                    "EQUIPMENT SLOT"
                } else {
                    "BAG SLOT"
                },
                x + 96.0,
                y + 20.0,
                INK.with_alpha(0.55),
                Align::Left,
            );
            text(
                list,
                &fonts.regular,
                "Empty",
                x + 96.0,
                y + 48.0,
                22.0,
                INK.with_alpha(0.7),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.display,
                if tip.wear >= 0 {
                    WEAR_NAMES[tip.wear as usize]
                } else {
                    "Empty slot"
                },
                x,
                y + 122.0,
                30.0,
                INK.with_alpha(0.85),
                Align::Left,
                0.0,
            );
            paragraph(
                list,
                &fonts.regular,
                if tip.wear >= 0 {
                    "Nothing is worn here. Carry a fitting piece over and set it down to equip it."
                } else {
                    "Room for one more thing. Carry an item here and set it down."
                },
                x,
                y + 170.0,
                22.0,
                w,
                30.0,
                INK.with_alpha(0.5),
                4,
                Align::Left,
            );
            list.pop_opacity();
            return;
        }
        let def = &ITEMS[tip.def as usize];
        let rarity = rarity_color(def.rarity);
        let consumable = def.category == Category::Consumable;
        let tile = Rect::new(x + 3.0, y + 3.0, 70.0, 70.0);
        list.rounded_rect(tile, 10.0, mix(Color::rgb(0x1b120b, 1.0), rarity, 0.12));
        list.gradient_rect(tile, 10.0, rarity.with_alpha(0.0), rarity.with_alpha(0.3));
        list.bordered_rect(tile, 10.0, CLEAR, 2.0, rarity.with_alpha(0.9));
        draw_icon(
            list,
            def,
            x + 38.0,
            y + 38.0,
            50.0,
            false,
            Color::new(0.0, 0.0, 0.0, 1.0),
        );
        // Rarity and kind beside the icon, then the name in the rarity colour.
        self.label(
            list,
            &upper(RARITY_NAMES[def.rarity as i32 as usize]),
            x + 96.0,
            y + 20.0,
            rarity,
            Align::Left,
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(def.kind, 22.0, w - 96.0, 0.0),
            x + 96.0,
            y + 48.0,
            22.0,
            INK.with_alpha(0.85),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            if def.wear != Wear::None {
                WEAR_NAMES[def.wear as i32 as usize]
            } else {
                CATEGORY_NAMES[def.category as i32 as usize]
            },
            x + 96.0,
            y + 74.0,
            20.0,
            INK.with_alpha(0.55),
            Align::Left,
            0.0,
        );
        y = paragraph(
            list,
            &fonts.display,
            def.name,
            x,
            y + 122.0,
            30.0,
            w,
            36.0,
            rarity,
            2,
            Align::Left,
        );
        y -= 12.0;
        list.rounded_rect(Rect::new(x, y, w, 1.5), 0.0, INK.with_alpha(0.12));
        y += 40.0;
        // Stats, each against the worn item of the same slot.
        let other = self.rival(tip);
        let compare = !tip.worn && def.wear != Wear::None;
        let mut rows = [Stat::DEFAULT; 4];
        let mut count: i32 = 0;
        for &stat in &def.stats {
            if stat.id != StatId::None {
                rows[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = stat;
            }
        }
        if other >= 0 {
            // What the worn piece has and this one lacks is a loss worth showing.
            for &stat in &ITEMS[other as usize].stats {
                if stat.id != StatId::None && Self::stat_value(def, stat.id) == 0 && count < 4 {
                    rows[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Stat {
                        id: stat.id,
                        value: 0,
                    };
                }
            }
        }
        for i in 0..count {
            let stat = rows[i as usize];
            text(
                list,
                &fonts.regular,
                stat_name(stat.id),
                x,
                y,
                24.0,
                INK.with_alpha(0.72),
                Align::Left,
                0.0,
            );
            let words = if stat.value == 0 && compare {
                String::from("–")
            } else {
                format_stat(stat, consumable)
            };
            text(
                list,
                &fonts.semibold,
                &words,
                x + w - (if compare { 92.0 } else { 0.0 }),
                y,
                24.0,
                INK,
                Align::Right,
                0.0,
            );
            if compare {
                let difference = stat.value
                    - (if other >= 0 {
                        Self::stat_value(&ITEMS[other as usize], stat.id)
                    } else {
                        0
                    });
                if difference != 0 {
                    // Up and green for better, down and red for worse.
                    let better = difference > 0;
                    let c = if better { GOOD } else { BAD };
                    list.triangle(
                        Rect::new(x + w - 76.0, y - 17.0, 16.0, 14.0),
                        c,
                        0.0,
                        if better { 0.0 } else { PI },
                    );
                    let words = format!("{}", difference.abs());
                    text(
                        list,
                        &fonts.semibold,
                        &words,
                        x + w - 52.0,
                        y,
                        22.0,
                        c,
                        Align::Left,
                        0.0,
                    );
                } else {
                    list.rounded_rect(
                        Rect::new(x + w - 76.0, y - 11.0, 16.0, 3.0),
                        1.5,
                        INK.with_alpha(0.35),
                    );
                }
            }
            y += 36.0;
        }
        if def.category == Category::Quest {
            text(
                list,
                &fonts.regular,
                "Cannot be used, split or equipped.",
                x,
                y,
                22.0,
                AMBER.with_alpha(0.9),
                Align::Left,
                0.0,
            );
            y += 36.0;
        }
        if compare || tip.worn {
            let words = if tip.worn {
                String::from("Worn now")
            } else if other >= 0 {
                format!("Against {}", ITEMS[other as usize].name)
            } else {
                String::from("Nothing worn in this slot yet")
            };
            text(
                list,
                &fonts.regular,
                &fonts.regular.font.fit(&words, 20.0, w, 0.0),
                x,
                y - 4.0,
                20.0,
                INK.with_alpha(0.5),
                Align::Left,
                0.0,
            );
            y += 30.0;
        }
        // Weight: of the stack, with the sum spelled out.
        y += 2.0;
        text(
            list,
            &fonts.regular,
            "Weight",
            x,
            y,
            24.0,
            INK.with_alpha(0.72),
            Align::Left,
            0.0,
        );
        let weight = def.weight * tip.count as f32;
        let words = format!("{:.1}", weight);
        let number = text(
            list,
            &fonts.semibold,
            &words,
            x + w,
            y,
            24.0,
            INK,
            Align::Right,
            0.0,
        );
        if tip.count > 1 {
            let words = format!("{} × {}", tip.count, two_digits(def.weight));
            text(
                list,
                &fonts.regular,
                &words,
                x + w - number - 14.0,
                y,
                20.0,
                INK.with_alpha(0.5),
                Align::Right,
                0.0,
            );
        }
        y += 20.0;
        list.rounded_rect(Rect::new(x, y, w, 1.5), 0.0, INK.with_alpha(0.12));
        y += 34.0;
        // No italic face exists: the flavour line is the regular one, quieter.
        paragraph(
            list,
            &fonts.regular,
            def.flavour,
            x,
            y,
            22.0,
            w,
            30.0,
            INK.with_alpha(0.56),
            3,
            Align::Left,
        );
        list.pop_opacity();
    }

    fn draw_tooltip(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 5, 0.06, 0.55);
        let calm = self.context.settings.get().reduced_motion;
        let card = Rect::new(
            TIP_X + (if calm { 0.0 } else { 40.0 * (1.0 - in_) }),
            TOP,
            TIP_W,
            BOTTOM - TOP,
        );
        let accent = self.tip_color.value(1.0);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(card.x, card.y + 16.0, card.w, card.h),
            PANEL_RADIUS,
            44.0,
            Color::rgb(0x000000, 0.5),
        );
        // Frosted glass: the blurred firelight, a leather tint, a light edge
        // and a wash of the item's rarity colour from the top.
        list.glass(glass, card, PANEL_RADIUS, Color::rgb(0xffffff, 1.0));
        list.rounded_rect(card, PANEL_RADIUS, Color::rgb(0x241710, 0.66));
        list.gradient_rect(
            Rect::new(card.x, card.y, card.w, 210.0),
            PANEL_RADIUS,
            accent.with_alpha(0.2),
            accent.with_alpha(0.0),
        );
        list.bordered_rect(
            card,
            PANEL_RADIUS,
            CLEAR,
            1.5,
            mix(INK, accent, 0.5).with_alpha(0.3),
        );
        list.push_clip(card);
        if self.tip_timer.running {
            // The old item leaves quickly; the new one arrives a beat later.
            let t = self.tip_timer.progress();
            let move_ = if calm { 0.0 } else { 1.0 };
            self.draw_tip(
                list,
                self.previous,
                card,
                1.0 - smoothstep(t * 2.4),
                -24.0 * move_ * cubic_in(clamp01(t * 2.4)),
            );
            let arriving = clamp01((t - 0.25) / 0.75);
            self.draw_tip(
                list,
                self.shown,
                card,
                smoothstep(arriving),
                30.0 * move_ * (1.0 - quint_out(arriving)),
            );
        } else {
            self.draw_tip(list, self.shown, card, 1.0, 0.0);
        }
        list.pop_clip();
        // The actions sit at the foot of the card and always tell the truth
        // about this very moment, so they are not part of the cross-fade.
        let mut lines: [Line; 4] = Default::default();
        let count = self.actions(&mut lines);
        let style = glyph_style();
        let x = card.x + 28.0;
        let mut y = card.y + card.h - 26.0 - 40.0 * count as f32;
        if count > 0 {
            list.rounded_rect(
                Rect::new(x, y - 8.0, card.w - 56.0, 1.5),
                0.0,
                INK.with_alpha(0.12),
            );
        }
        for i in 0..count {
            let cy = y + 22.0;
            draw_button(list, fonts, &style, lines[i as usize].button, x, cy, 30.0);
            text(
                list,
                if lines[i as usize].bad {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                &fonts
                    .regular
                    .font
                    .fit(&lines[i as usize].text, 22.0, card.w - 56.0 - 44.0, 0.0),
                x + 44.0,
                cy + 8.0,
                22.0,
                if lines[i as usize].bad {
                    BAD
                } else {
                    INK.with_alpha(0.9)
                },
                Align::Left,
                0.0,
            );
            y += 40.0;
        }
        list.pop_opacity();
    }

    fn draw_menu(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let t = self.menu.value;
        let row: f32 = 60.0;
        let card = Rect::new(
            BAG_X + BAG_W - 340.0,
            TOP + 60.0 - 18.0 * (1.0 - t),
            340.0,
            64.0 + row * SORTS as f32 + 16.0,
        );
        list.push_opacity(clamp01(t * 1.4));
        list.shadow(
            Rect::new(card.x, card.y + 18.0, card.w, card.h),
            PANEL_RADIUS,
            50.0,
            Color::rgb(0x000000, 0.6),
        );
        list.glass(glass, card, PANEL_RADIUS, Color::rgb(0xffffff, 1.0));
        list.rounded_rect(card, PANEL_RADIUS, Color::rgb(0x2a1b11, 0.7));
        list.bordered_rect(card, PANEL_RADIUS, CLEAR, 1.5, INK.with_alpha(0.24));
        self.label(
            list,
            "SORT THE BAG",
            card.x + 28.0,
            card.y + 42.0,
            AMBER,
            Align::Left,
        );
        // One highlight that springs between the rows.
        let nudge = shake(self.nudge.value, self.clock, 6.0, 9.0) * self.nudge_y;
        let bar = Rect::new(
            card.x + 12.0,
            card.y + 64.0 + self.menu_position.value * row + nudge,
            card.w - 24.0,
            row - 8.0,
        );
        list.glow(bar, 18.0, 14.0, AMBER.with_alpha(0.25));
        list.rounded_rect(bar, 18.0, INK);
        for i in 0..SORTS {
            let focused = i == self.sort;
            let appear = stagger(t, i, 0.1, 0.6);
            text(
                list,
                &fonts.semibold,
                SORT_NAMES[i as usize],
                card.x + 36.0,
                card.y + 64.0 + row * i as f32 + 35.0 + 10.0 * (1.0 - appear),
                25.0,
                if focused {
                    Color::rgb(0x1d120b, 1.0)
                } else {
                    INK.with_alpha(0.88 * appear)
                },
                Align::Left,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = glyph_style();
        let menu = self.menu.value;
        if menu > 0.5 {
            list.push_opacity((menu - 0.5) * 2.0);
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Sort",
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
                &hints,
                2,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
            return;
        }
        list.push_opacity(stagger(self.age, 8, 0.06, 0.5) * (1.0 - menu * 2.0));
        let mut hints = [Hint::DEFAULT; 5];
        let mut count: i32 = 0;
        if self.held >= 0 {
            let what = self.verdict();
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Cross,
                label: if is_refusal(what) {
                    "Not here"
                } else if what == Verdict::Equip {
                    "Equip"
                } else if what == Verdict::Swap {
                    "Swap"
                } else if what == Verdict::Merge {
                    "Stack"
                } else {
                    "Set down"
                },
                ..Hint::default()
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Circle,
                label: "Put back",
                ..Hint::default()
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::L2,
                label: "Category",
                second: Button::R2,
            };
        } else {
            let item = self.stack_at(self.focus);
            if item >= 0 {
                let def = Self::def_of(self.stack(item));
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Cross,
                    label: "Lift",
                    ..Hint::default()
                };
                if self.focus.worn {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Triangle,
                        label: "Take off",
                        ..Hint::default()
                    };
                } else if def.wear != Wear::None {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Triangle,
                        label: "Equip",
                        ..Hint::default()
                    };
                } else if def.category == Category::Consumable {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Triangle,
                        label: "Use",
                        ..Hint::default()
                    };
                }
                if !self.focus.worn && def.max_stack > 1 && self.stack(item).count >= 2 {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Square,
                        label: "Split",
                        ..Hint::default()
                    };
                }
            }
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::L2,
                label: "Category",
                second: Button::R2,
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Options,
                label: "Sort",
                ..Hint::default()
            };
        }
        draw_hints(
            list,
            fonts,
            &style,
            &hints,
            count,
            1824.0,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }
}

impl Concept for Inventory {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "inventory",
            name: "Satchel",
            tagline: "An inventory you handle: lift, carry, swap, stack and equip, with a comparing tooltip",
            source: "src/concepts/inventory.rs",
            sounds: SoundSet::Paper,
            accent: AMBER,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.menu_open = false;
        // Coming back with an item in the air would be a puzzle: put it home.
        if self.held >= 0 {
            self.return_held();
        }
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.notice_age += dt;
        if self.menu_open {
            self.update_menu(input, feedback);
        } else {
            self.update_field(input, feedback);
        }
        self.animate(dt);
    }

    fn draw(&self, frame: &mut Frame) {
        // Firelight: slow amber discs over dark leather.
        frame.backdrop.mode = BackdropMode::Bokeh;
        frame.backdrop.colors[0] = Color::rgb(0x1d130c, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0c0705, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0xa85f26, 1.0);
        frame.backdrop.colors[3] = Color::rgb(0x6e2f16, 1.0);
        frame.backdrop.time = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            self.clock
        };
        let list = &frame.scene;
        let back = self.menu.value;
        list.push_transform(1.0 - 0.02 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_header(list);
        self.draw_panels(list);
        self.draw_character(list);
        self.draw_tabs(list);
        self.draw_bag(list);
        self.draw_stacks(list);
        self.draw_effects(list);
        self.draw_footer(list);
        list.pop_transform();
        // The tooltip is glass, so the frame always asks for the blurred copy.
        // It lives in the overlay but belongs to the screen: it steps back with
        // the scene when the sort menu opens.
        frame.glass = true;
        frame
            .overlay
            .push_transform(1.0 - 0.02 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_tooltip(&frame.overlay, frame.glass_texture);
        frame.overlay.pop_transform();
        if back > 0.01 {
            frame.overlay.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x080403, 0.5 * back),
            );
            self.draw_menu(&frame.overlay, frame.glass_texture);
        }
        self.draw_hints(&frame.overlay);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_inventory(context: &Context) -> Box<dyn Concept> {
    Box::new(Inventory::new(context))
}
