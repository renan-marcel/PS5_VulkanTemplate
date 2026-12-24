// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "File Browser": a file manager worth looking at.
//!
//! The screen every homebrew ends up needing: places on the left, the entries
//! of one folder in the middle, a preview on the right. It works on an invented
//! tree held in memory and never touches the real file system. What makes it
//! feel finished:
//!
//!   - numbers are set in the monospaced face and right-aligned, so sizes and
//!     dates form columns the eye can run down;
//!   - entering a folder slides the list away and brings the new one in from
//!     the right, the breadcrumb grows by one segment, and going back lands on
//!     the folder you came from: every folder remembers its focus and scroll;
//!   - sorting does not redraw the list: each row keeps a spring for its slot
//!     and travels to its new place, and the focus stays on the same entry;
//!   - operations have results you can watch: a copy fills a measured bar and
//!     the entries then exist in the destination, deleted rows collapse in a
//!     stagger while the storage gauge runs down to its new value;
//!   - the context menu is a frosted popover pinned to the focused row that
//!     slides to stay on screen, and actions that make no sense for several
//!     items are dimmed and say why;
//!   - sounds carry state: rows lower in the list tick lower, marks climb with
//!     the number selected, and a finished operation sounds as full as the
//!     drive now is.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in, cubic_out, lerp, quint_out, smoothstep, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints};
use crate::ui::motion::{Pulse, Scroller, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const INK: Color = Color::rgb(0xe8ecf3, 1.0);
const GRAPHITE: Color = Color::rgb(0x14171c, 1.0);
const PANEL: Color = Color::rgb(0x191d24, 1.0);
const ACCENT: Color = Color::rgb(0x5aa9ff, 1.0);
const DANGER: Color = Color::rgb(0xff6f6f, 1.0);
const WARN: Color = Color::rgb(0xf0c463, 1.0);
const SYSTEM: Color = Color::rgb(0x5d6675, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const MARGIN: f32 = 96.0;
const RIGHT: f32 = 1824.0;
/// the places rail
const RAIL_X: f32 = MARGIN;
const RAIL_W: f32 = 264.0;
/// between the drives and the pinned folders
const RAIL_GAP: f32 = 56.0;
/// the entry list
const LIST_X: f32 = 392.0;
const LIST_W: f32 = 936.0;
const PREVIEW_X: f32 = 1360.0;
const PREVIEW_W: f32 = 464.0;
/// baseline of the column captions
const HEADER_Y: f32 = 203.0;
const LIST_TOP: f32 = 220.0;
const ROW_H: f32 = 52.0;
/// rows in view
const ROWS: i32 = 13;
const LIST_H: f32 = ROW_H * ROWS as f32;
/// Columns, as offsets from the list's left edge. Size and date are right
/// edges: mono digits line up when they end on the same pixel.
const ICON_X: f32 = 36.0;
const NAME_X: f32 = 66.0;
const NAME_W: f32 = 440.0;
const KIND_X: f32 = 556.0;
const SIZE_X: f32 = 756.0;
const DATE_X: f32 = 912.0;
/// a selected row makes room for its check
const CHECK_SHIFT: f32 = 30.0;
const NAME_SIZE: f32 = 24.0;
const MONO_SIZE: f32 = 20.0;
/// rows, buttons, small panels
const RADIUS: f32 = 10.0;
/// glass
const DIALOG_RADIUS: f32 = 22.0;
/// the selection bar, when it is up
const BAR_Y: f32 = 912.0;
/// a deleted row's collapse
const GHOST_TIME: f32 = 0.3;
const KB: u64 = 1024;
const MB: u64 = KB.wrapping_mul(1024);
const GB: u64 = MB.wrapping_mul(1024);
const MENU_W: f32 = 300.0;
const MENU_HEAD: f32 = 46.0;
const MENU_ITEM_H: f32 = 50.0;
const MENU_PAD: f32 = 10.0;
const PICK_ROW_H: f32 = 48.0;
const PICK_ROWS: i32 = 9;
static TECHNIQUES: [&str; 7] = [
    "Mono digits on shared right edges: sizes and dates read as columns",
    "Per-row slot springs: sorting and deleting move rows instead of redrawing them",
    "Folder transitions slide with the direction of travel; every folder keeps its focus",
    "Frosted context popover pinned to the focused row, kept on screen at the edges",
    "Operations with visible results: measured progress, collapsing rows, a live gauge",
    "File-kind icons assembled from kit shapes, tinted by kind",
    "Cues that carry state: row pitch, a climbing mark, a drive that sounds as full as it is",
];
static TOUR: [TourStep; 43] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Menu),
        nav: Direction::None,
        capture: "selection",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "menu",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "picker",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: 0,
        nav: Direction::None,
        capture: "copying",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.6,
        press: action_bit(Action::Menu),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.15,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.15,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.15,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Right,
        capture: "delete",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.6,
        press: action_bit(Action::Menu),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.15,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.15,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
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
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "rename",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "details",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    #[default]
    Folder,
    Image,
    Music,
    Video,
    Archive,
    Save,
    Text,
    App,
}

impl Kind {
    /// Every value, in order.
    const ALL: [Self; 8] = [
        Self::Folder,
        Self::Image,
        Self::Music,
        Self::Video,
        Self::Archive,
        Self::Save,
        Self::Text,
        Self::App,
    ];
}

const KINDS: i32 = 8;
#[derive(Clone, Copy, Default)]
struct KindStyle {
    label: &'static str,
    tint: u32,
}

static KIND_STYLES: [KindStyle; 8] = [
    KindStyle {
        label: "Folder",
        tint: 0x6fb2ff,
    },
    KindStyle {
        label: "Image",
        tint: 0x5fd6b0,
    },
    KindStyle {
        label: "Audio",
        tint: 0xb9a2ff,
    },
    KindStyle {
        label: "Video",
        tint: 0xff9479,
    },
    KindStyle {
        label: "Archive",
        tint: 0xe8c35c,
    },
    KindStyle {
        label: "Save data",
        tint: 0x63d2f2,
    },
    KindStyle {
        label: "Text",
        tint: 0xb4bdca,
    },
    KindStyle {
        label: "App",
        tint: 0xff9cc4,
    },
];
fn tint_of(kind: Kind) -> Color {
    Color::rgb(KIND_STYLES[kind as i32 as usize].tint, 1.0)
}

fn label_of(kind: Kind) -> &'static str {
    KIND_STYLES[kind as i32 as usize].label
}

#[derive(Clone)]
struct Node {
    name: String,
    kind: Kind,
    /// a file's bytes; folders are measured
    size: u64,
    /// yyyymmdd
    date: i32,
    /// hhmm
    time: i32,
    parent: i32,
    children: Vec<i32>,
    /// a catalogue cover stands in for a picture or a video frame
    cover: i32,
    /// running time of music and video
    seconds: i32,
    /// Measured by Tree::measure after every change.
    /// bytes of the entry and everything below it
    total: u64,
    /// entries below a folder
    items: i32,
    /// What a folder remembers of the last visit.
    cursor: i32,
    scroll: f32,
    /// The entry as a row of its parent's list.
    /// the name, cut to the name column
    label: String,
    selected: bool,
    /// position in the list, in rows: sorting retargets it
    slot: Spring,
    /// seconds before the slot starts to move (staggers)
    delay: f32,
    check: Bounce,
    /// lights a row that has just arrived
    flash: Pulse,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: Kind::Folder,
            size: 0,
            date: 0,
            time: 0,
            parent: -1,
            children: Vec::new(),
            cover: -1,
            seconds: 0,
            total: 0,
            items: 0,
            cursor: 0,
            scroll: 0.0,
            label: String::new(),
            selected: false,
            slot: Spring::default(),
            delay: 0.0,
            check: Bounce::default(),
            flash: Pulse::default(),
        }
    }
}

/// Entries live in one vector and are named by index. Nothing is ever erased:
/// a deleted entry is only detached, so an index stays valid while an animation
/// still shows the row.
#[derive(Clone, Default)]
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn add(
        &mut self,
        parent: i32,
        name: String,
        kind: Kind,
        size: u64,
        date: i32,
        time: i32,
    ) -> i32 {
        let node = Node {
            name,
            kind,
            size,
            date,
            time,
            parent,
            ..Node::default()
        };
        let id = self.nodes.len() as i32;
        self.nodes.push(node);
        if parent >= 0 {
            self.at_mut(parent).children.push(id);
        }
        id
    }

    fn at_mut(&mut self, id: i32) -> &mut Node {
        &mut self.nodes[id as usize]
    }

    fn at_2(&self, id: i32) -> &Node {
        &self.nodes[id as usize]
    }

    fn top_of(&self, mut id: i32) -> i32 {
        while self.at_2(id).parent >= 0 {
            id = self.at_2(id).parent;
        }
        id
    }

    /// True when id is `ancestor` or lies below it.
    fn inside(&self, mut id: i32, ancestor: i32) -> bool {
        {
            while id >= 0 {
                if id == ancestor {
                    return true;
                }
                id = self.at_2(id).parent;
            }
        }
        false
    }

    fn depth(&self, mut id: i32) -> i32 {
        let mut depth: i32 = 0;
        {
            while self.at_2(id).parent >= 0 {
                depth += 1;
                id = self.at_2(id).parent;
            }
        }
        depth
    }

    fn detach(&mut self, id: i32) {
        let parent = self.at_2(id).parent;
        if parent < 0 {
            return;
        }
        self.at_mut(parent).children.retain(|&child| child != id);
        self.at_mut(id).parent = -1;
    }

    fn attach(&mut self, id: i32, folder: i32) {
        self.at_mut(id).parent = folder;
        self.at_mut(folder).children.push(id);
    }

    /// `name`, or "name (2)" and so on when the folder already holds one.
    fn unique_name(&self, folder: i32, name: &str, ignore: i32) -> String {
        let taken = |candidate: &str| -> bool {
            for &child in &self.at_2(folder).children {
                if child != ignore && self.at_2(child).name == candidate {
                    return true;
                }
            }
            false
        };
        if !taken(name) {
            return name.to_string();
        }
        let mut stem = name.to_string();
        let mut extension = String::new();
        let dot = name.rfind('.').unwrap_or(usize::MAX);
        if dot != usize::MAX && dot > 0 {
            stem = name[..dot].to_string();
            extension = name[dot..].to_string();
        }
        {
            let mut n: i32 = 2;
            loop {
                let candidate = format!("{} ({}){}", stem, n, extension);
                if !taken(&candidate) {
                    return candidate.clone();
                }
                n += 1;
            }
        }
    }

    /// A deep copy of id inside `folder`. add() may move the vector, so
    /// nothing is held by reference across it.
    fn duplicate(&mut self, id: i32, folder: i32) -> i32 {
        let name = self.unique_name(folder, &self.at_2(id).name, -1);
        let copy = self.add(
            folder,
            name.clone(),
            self.at_2(id).kind,
            self.at_2(id).size,
            self.at_2(id).date,
            self.at_2(id).time,
        );
        self.at_mut(copy).cover = self.at_2(id).cover;
        self.at_mut(copy).seconds = self.at_2(id).seconds;
        let children = self.at_2(id).children.clone();
        for &child in &children {
            self.duplicate(child, copy);
        }
        copy
    }

    fn files_below(&self, id: i32, out: &mut Vec<i32>) {
        if self.at_2(id).kind != Kind::Folder {
            out.push(id);
            return;
        }
        for &child in &self.at_2(id).children {
            self.files_below(child, out);
        }
    }

    /// Fills total and items for id and everything below it; adds the bytes
    /// per kind to by_kind when it is given.
    fn measure(&mut self, id: i32, by_kind: &mut [u64]) {
        let node = self.at_mut(id);
        if node.kind != Kind::Folder {
            node.total = node.size;
            node.items = 0;
            if !by_kind.is_empty() {
                by_kind[node.kind as i32 as usize] += node.size;
            }
            return;
        }
        let mut total: u64 = 0;
        let mut items: i32 = 0;
        for i in 0..self.at_2(id).children.len() {
            let child = self.at_2(id).children[i];
            self.measure(child, by_kind);
            total += self.at_2(child).total;
            items += 1 + self.at_2(child).items;
        }
        self.at_mut(id).total = total;
        self.at_mut(id).items = items;
    }

    /// Bytes per kind below id, without changing anything.
    fn usage(&self, id: i32, by_kind: &mut [u64]) {
        let node = self.at_2(id);
        if node.kind != Kind::Folder {
            by_kind[node.kind as i32 as usize] += node.size;
            return;
        }
        for &child in &node.children {
            self.usage(child, by_kind);
        }
    }
}

/// A storage root: a drive with a capacity and the space the system keeps.
#[derive(Clone, Copy)]
struct Volume {
    root: i32,
    capacity: u64,
    system: u64,
    by_kind: [u64; 8],
    used: u64,
    removable: bool,
}

impl Volume {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        root: 0,
        capacity: 0,
        system: 0,
        by_kind: [0; 8],
        used: 0,
        removable: false,
    };
}

impl Default for Volume {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Volume {
    fn free_space(&self) -> u64 {
        self.capacity.saturating_sub(self.used)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    #[default]
    Name,
    Size,
    Date,
    Kind,
}

impl Sort {
    /// Every value, in order.
    const ALL: [Self; 4] = [Self::Name, Self::Size, Self::Date, Self::Kind];
}

const SORTS: i32 = 4;
static SORT_HINTS: [&str; 4] = ["Sort: Name", "Sort: Size", "Sort: Date", "Sort: Kind"];
static SORT_WORDS: [&str; 4] = ["by name", "largest first", "newest first", "by kind"];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Zone {
    #[default]
    Rail,
    List,
}

/// What has the input. Everything but `none` is drawn on glass over the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    #[default]
    None,
    Menu,
    Picker,
    Progress,
    Confirm,
    Rename,
    Details,
}

const LAYERS: i32 = 7;
const OPEN: i32 = 0;
const COPY: i32 = 1;
const MOVE: i32 = 2;
const RENAME: i32 = 3;
const DELETE: i32 = 4;
const DETAILS: i32 = 5;
const MENU_ITEMS: i32 = 6;
static MENU_LABELS: [&str; 6] = ["Open", "Copy", "Move", "Rename", "Delete", "Details"];
#[derive(Clone, Copy, Default)]
struct PickRow {
    node: i32,
    depth: i32,
    /// why it cannot be the destination; null when it can
    reason: &'static str,
}

#[derive(Clone, Default)]
struct Suggestion {
    label: &'static str,
    name: String,
}

/// A row that is gone from the tree but still collapsing on screen.
#[derive(Clone)]
struct Ghost {
    label: String,
    kind: Kind,
    /// list coordinates
    y: f32,
    /// negative while it waits its turn
    age: f32,
}

impl Default for Ghost {
    fn default() -> Self {
        Self {
            label: String::new(),
            kind: Kind::Text,
            y: 0.0,
            age: 0.0,
        }
    }
}

#[derive(Clone)]
struct Job {
    active: bool,
    move_: bool,
    sources: Vec<i32>,
    /// every file below the sources, in order
    files: Vec<i32>,
    total: u64,
    destination: i32,
    elapsed: f32,
    duration: f32,
    title: String,
    where_: String,
}

impl Default for Job {
    fn default() -> Self {
        Self {
            active: false,
            move_: false,
            sources: Vec::new(),
            files: Vec::new(),
            total: 0,
            destination: 0,
            elapsed: 0.0,
            duration: 2.0,
            title: String::new(),
            where_: String::new(),
        }
    }
}

/// Three significant digits from a megabyte up: "812 KB", "48.2 MB", "1.84 GB".
fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit: i32 = 0;
    while value >= 999.5 && unit < 4 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", bytes as i32)
    } else if unit == 1 {
        format!("{:.0} KB", value)
    } else if value < 9.995 {
        format!("{:.2} {}", value, UNITS[unit as usize])
    } else if value < 99.95 {
        format!("{:.1} {}", value, UNITS[unit as usize])
    } else {
        format!("{:.0} {}", value, UNITS[unit as usize])
    }
}

fn format_date(date: i32) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date / 10000,
        date / 100 % 100,
        date % 100
    )
}

fn format_length(seconds: i32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// "50,541,363 bytes"
fn format_bytes(bytes: u64) -> String {
    let digits = bytes.to_string();
    let count = digits.len();
    let mut grouped = String::new();
    for i in 0..count {
        if i > 0 && (count - i).is_multiple_of(3) {
            grouped.push(b',' as char);
        }
        grouped.push(digits.as_bytes()[i] as char);
    }
    format!("{} bytes", &grouped)
}

fn lower(c: u8) -> u8 {
    if c.is_ascii_uppercase() {
        (c as i32 - b'A' as i32 + b'a' as i32) as u8
    } else {
        c
    }
}

/// Case-blind comparison, so "Harbour" sorts between "changelog" and "notes".
fn compare_names(a: &str, b: &str) -> i32 {
    let count = a.len().min(b.len());
    for i in 0..count {
        let x = lower(a.as_bytes()[i]);
        let y = lower(b.as_bytes()[i]);
        if x != y {
            return if x < y { -1 } else { 1 };
        }
    }
    if a.len() == b.len() {
        0
    } else if a.len() < b.len() {
        -1
    } else {
        1
    }
}

///
/// One family: a wash of the kind's tint inside a stroke of the same tint, with
/// one telling detail. Everything is a fraction of the size s, so the 30 px
/// icon of a row and the 120 px one of the preview are the same drawing.
fn draw_icon(list: &DrawList, kind: Kind, cx: f32, cy: f32, s: f32) {
    let tint = tint_of(kind);
    let wash = tint.with_alpha(0.16);
    let h = s * 0.5;
    let stroke = (s * 0.065).max(1.5);
    let page = Rect::new(cx - s * 0.36, cy - h, s * 0.72, s);
    match kind {
        Kind::Folder => {
            // A tab behind a front flap: the only solid icon, so folders stand
            // out from files at a glance.
            let back = mix(tint, GRAPHITE, 0.38);
            list.rounded_rect(
                Rect::new(cx - h, cy - s * 0.42, s * 0.46, s * 0.3),
                s * 0.09,
                back,
            );
            list.rounded_rect(Rect::new(cx - h, cy - s * 0.3, s, s * 0.72), s * 0.1, back);
            list.gradient_rect(
                Rect::new(cx - h, cy - s * 0.19, s, s * 0.61),
                s * 0.1,
                tint,
                mix(tint, GRAPHITE, 0.2),
            );
        }
        Kind::Image => {
            let frame = Rect::new(cx - h, cy - s * 0.4, s, s * 0.8);
            list.bordered_rect(frame, s * 0.1, wash, stroke, tint);
            list.circle(cx + s * 0.2, cy - s * 0.15, s * 0.085, tint);
            let base = frame.y + frame.h - stroke - s * 0.05;
            list.triangle(
                Rect::new(cx - s * 0.36, base - s * 0.32, s * 0.46, s * 0.32),
                tint,
                0.0,
                0.0,
            );
            list.triangle(
                Rect::new(cx - s * 0.02, base - s * 0.2, s * 0.36, s * 0.2),
                tint.with_alpha(0.65),
                0.0,
                0.0,
            );
        }
        Kind::Music => {
            // A beamed pair: two heads, two stems, one slanted beam.
            let r = s * 0.13;
            let x1 = cx - s * 0.2 + r - stroke * 0.5;
            let x2 = cx + s * 0.24 + r - stroke * 0.5;
            list.circle(cx - s * 0.2, cy + s * 0.27, r, tint);
            list.circle(cx + s * 0.24, cy + s * 0.17, r, tint);
            list.line(x1, cy + s * 0.27, x1, cy - s * 0.28, stroke, tint);
            list.line(x2, cy + s * 0.17, x2, cy - s * 0.38, stroke, tint);
            list.line(x1, cy - s * 0.28, x2, cy - s * 0.38, stroke * 1.9, tint);
        }
        Kind::Video => {
            // A strip of film: sprocket holes along both edges, a play mark.
            let frame = Rect::new(cx - h, cy - s * 0.36, s, s * 0.72);
            list.bordered_rect(frame, s * 0.1, wash, stroke, tint);
            for i in 0_i32..4 {
                let x = frame.x + s * (0.15 + 0.2 * i as f32);
                let hole = s * 0.07;
                list.rounded_rect(
                    Rect::new(x, frame.y + stroke + s * 0.04, s * 0.1, hole),
                    1.0,
                    tint,
                );
                list.rounded_rect(
                    Rect::new(
                        x,
                        frame.y + frame.h - stroke - s * 0.04 - hole,
                        s * 0.1,
                        hole,
                    ),
                    1.0,
                    tint,
                );
            }
            list.triangle(
                Rect::new(cx - s * 0.1, cy - s * 0.12, s * 0.24, s * 0.24),
                tint,
                0.0,
                core::f32::consts::FRAC_PI_2,
            );
        }
        Kind::Archive => {
            // A page with a zip: alternating teeth and a pull.
            list.bordered_rect(page, s * 0.1, wash, stroke, tint);
            for i in 0_i32..5 {
                let x = cx - s * 0.08 + (i % 2) as f32 * s * 0.08;
                list.rounded_rect(
                    Rect::new(
                        x,
                        page.y + stroke + s * 0.05 + i as f32 * s * 0.1,
                        s * 0.08,
                        s * 0.08,
                    ),
                    1.0,
                    tint,
                );
            }
            list.bordered_rect(
                Rect::new(cx - s * 0.1, cy + s * 0.16, s * 0.2, s * 0.2),
                s * 0.05,
                CLEAR,
                stroke * 0.8,
                tint,
            );
        }
        Kind::Save => {
            // A memory card: a shutter at the top, a label below.
            let card = Rect::new(cx - s * 0.4, cy - s * 0.44, s * 0.8, s * 0.88);
            list.bordered_rect(card, s * 0.1, wash, stroke, tint);
            list.rounded_rect(
                Rect::new(cx - s * 0.2, card.y + stroke, s * 0.4, s * 0.24),
                s * 0.03,
                tint,
            );
            list.bordered_rect(
                Rect::new(cx - s * 0.24, cy + s * 0.04, s * 0.48, s * 0.26),
                s * 0.04,
                CLEAR,
                stroke * 0.8,
                tint,
            );
        }
        Kind::Text => {
            list.bordered_rect(page, s * 0.1, wash, stroke, tint);
            for i in 0_i32..4 {
                let y = cy - s * 0.24 + i as f32 * s * 0.16;
                list.line(
                    cx - s * 0.18,
                    y,
                    cx + (if i == 3 { s * 0.02 } else { s * 0.18 }),
                    y,
                    stroke * 0.8,
                    tint,
                );
            }
        }
        Kind::App => {
            // A rounded square with a launcher grid.
            list.gradient_rect(
                Rect::new(cx - s * 0.42, cy - s * 0.42, s * 0.84, s * 0.84),
                s * 0.24,
                tint,
                mix(tint, GRAPHITE, 0.32),
            );
            for i in 0_i32..4 {
                list.circle(
                    cx + (if i % 2 == 0 { -1.0 } else { 1.0 }) * s * 0.14,
                    cy + (if i < 2 { -1.0 } else { 1.0 }) * s * 0.14,
                    s * 0.075,
                    GRAPHITE.with_alpha(0.82),
                );
            }
        }
    }
}

/// A drive: a box with an activity light; a removable one shows its plug.
fn draw_drive(list: &DrawList, removable: bool, cx: f32, cy: f32, s: f32, tint: Color) {
    let stroke = (s * 0.065).max(1.5);
    if removable {
        list.rounded_rect(
            Rect::new(cx - s * 0.5, cy - s * 0.13, s * 0.24, s * 0.26),
            s * 0.04,
            tint,
        );
        list.bordered_rect(
            Rect::new(cx - s * 0.3, cy - s * 0.24, s * 0.8, s * 0.48),
            s * 0.1,
            tint.with_alpha(0.16),
            stroke,
            tint,
        );
        list.circle(cx + s * 0.3, cy, s * 0.06, tint);
        return;
    }
    list.bordered_rect(
        Rect::new(cx - s * 0.5, cy - s * 0.32, s, s * 0.64),
        s * 0.12,
        tint.with_alpha(0.16),
        stroke,
        tint,
    );
    list.line(
        cx - s * 0.3,
        cy + s * 0.1,
        cx + s * 0.06,
        cy + s * 0.1,
        stroke * 0.8,
        tint.with_alpha(0.6),
    );
    list.circle(cx + s * 0.3, cy + s * 0.1, s * 0.06, tint);
}

/// A filled disc with a check drawn as two strokes.
fn draw_check(list: &DrawList, cx: f32, cy: f32, r: f32, disc: Color, ink: Color) {
    if r < 0.5 {
        return;
    }
    list.circle(cx, cy, r, disc);
    let t = r * 0.24;
    list.line(
        cx - r * 0.45,
        cy + r * 0.04,
        cx - r * 0.12,
        cy + r * 0.38,
        t,
        ink,
    );
    list.line(
        cx - r * 0.12,
        cy + r * 0.38,
        cx + r * 0.46,
        cy - r * 0.3,
        t,
        ink,
    );
}

fn draw_chevron(list: &DrawList, cx: f32, cy: f32, s: f32, color: Color) {
    list.line(cx - s * 0.3, cy - s * 0.5, cx + s * 0.3, cy, 2.0, color);
    list.line(cx + s * 0.3, cy, cx - s * 0.3, cy + s * 0.5, 2.0, color);
}

/// One line of text cut to max_width. The string is only copied when it has
/// to be shortened, so the usual case costs no allocation per frame.
fn fit_text(
    list: &DrawList,
    font: &FontRef,
    value: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    max_width: f32,
    align: Align,
) -> f32 {
    if font.measure(value, size, 0.0) <= max_width {
        return text(list, font, value, x, baseline, size, color, align, 0.0);
    }
    text(
        list,
        font,
        &font.font.fit(value, size, max_width, 0.0),
        x,
        baseline,
        size,
        color,
        align,
        0.0,
    )
}

/// Frosted panel: the blurred screen, a graphite tint, a hairline of light.
fn glass_panel(list: &DrawList, glass: u32, r: Rect, radius: f32) {
    list.shadow(
        Rect::new(r.x, r.y + 18.0, r.w, r.h),
        radius,
        46.0,
        Color::rgb(0x000000, 0.55),
    );
    list.glass(glass, r, radius, WHITE);
    list.rounded_rect(r, radius, PANEL.with_alpha(0.72));
    list.bordered_rect(r, radius, CLEAR, 1.5, WHITE.with_alpha(0.14));
}

struct Files {
    context: Context,
    tree: Tree,
    volumes: Vec<Volume>,
    /// the rail: drive roots first, then pinned folders
    places: Vec<i32>,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// The browser.
    folder: i32,
    /// root .. folder_
    path: Vec<i32>,
    /// ... and the path the breadcrumb is leaving
    old_path: Vec<i32>,
    /// the folder's entries, in sort order
    rows: Vec<i32>,
    focus: i32,
    sort: Sort,
    zone: Zone,
    place: i32,
    scroll: Scroller,
    /// the highlight's glide, decaying to zero
    focus_offset: Spring,
    rail_y: Spring,
    /// 1 while the list has the input
    zone_fx: Spring,
    /// the sort arrow, gliding between captions
    arrow_x: Spring,
    nudge: Pulse,
    nudge_x: f32,
    nudge_y: f32,
    ghosts: Vec<Ghost>,
    /// The folder being left, kept for the length of the slide.
    out_rows: Vec<i32>,
    out_focus: i32,
    out_scroll: f32,
    slide_direction: i32,
    slide: Timer,
    crumb: Timer,
    /// The preview pane.
    shown: i32,
    previous: i32,
    preview: Timer,
    /// The storage gauge and the selection bar.
    gauge: [Spring; 8],
    free_gb: Spring,
    bar: Spring,
    bar_count: i32,
    bar_bytes: u64,
    /// Glass layers.
    layer: Layer,
    /// each layer's presence, so they cross-fade
    fx: [Spring; 7],
    dim: Spring,
    menu_item: i32,
    menu_single: bool,
    /// the row the menu points at
    menu_cy: f32,
    menu_title: String,
    menu_pos: Spring,
    pick_rows: Vec<PickRow>,
    pick_focus: i32,
    pick_move: bool,
    pick_what: String,
    pick_size: String,
    pick_bytes: u64,
    /// the drive the entries are on
    pick_from: i32,
    pick_pos: Spring,
    pick_scroll: Scroller,
    last_destination: i32,
    job: Job,
    confirm_title: String,
    confirm_name: String,
    confirm_body: String,
    confirm_choice: i32,
    confirm_pos: Spring,
    rename: i32,
    suggestions: Vec<Suggestion>,
    rename_choice: i32,
    rename_pos: Spring,
    /// characters of the name the field shows so far
    typed: f32,
    details: i32,
    toast_text: String,
    toast_color: Color,
    toast_left: f32,
    toast: Spring,
}

impl Files {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            tree: Tree::default(),
            volumes: Vec::new(),
            places: Vec::new(),
            age: 0.0,
            clock: 0.0,
            folder: 0,
            path: Vec::new(),
            old_path: Vec::new(),
            rows: Vec::new(),
            focus: 0,
            sort: Sort::Name,
            zone: Zone::List,
            place: 0,
            scroll: Scroller::default(),
            focus_offset: Spring::default(),
            rail_y: Spring::default(),
            zone_fx: Spring::default(),
            arrow_x: Spring::default(),
            nudge: Pulse::default(),
            nudge_x: 0.0,
            nudge_y: 0.0,
            ghosts: Vec::new(),
            out_rows: Vec::new(),
            out_focus: 0,
            out_scroll: 0.0,
            slide_direction: 0,
            slide: Timer::default(),
            crumb: Timer::default(),
            shown: 0,
            previous: 0,
            preview: Timer::default(),
            gauge: [Spring::DEFAULT; 8],
            free_gb: Spring::default(),
            bar: Spring::default(),
            bar_count: 0,
            bar_bytes: 0,
            layer: Layer::None,
            fx: [Spring::DEFAULT; 7],
            dim: Spring::default(),
            menu_item: 0,
            menu_single: true,
            menu_cy: 0.0,
            menu_title: String::new(),
            menu_pos: Spring::default(),
            pick_rows: Vec::new(),
            pick_focus: 0,
            pick_move: false,
            pick_what: String::new(),
            pick_size: String::new(),
            pick_bytes: 0,
            pick_from: 0,
            pick_pos: Spring::default(),
            pick_scroll: Scroller::default(),
            last_destination: -1,
            job: Job::default(),
            confirm_title: String::new(),
            confirm_name: String::new(),
            confirm_body: String::new(),
            confirm_choice: 0,
            confirm_pos: Spring::default(),
            rename: 0,
            suggestions: Vec::new(),
            rename_choice: 0,
            rename_pos: Spring::default(),
            typed: 0.0,
            details: 0,
            toast_text: String::new(),
            toast_color: ACCENT,
            toast_left: 0.0,
            toast: Spring::default(),
        };
        this.build_tree();
        this.measure();
        this.folder = this.volumes[0].root;
        let value = this.path_to(this.folder);
        this.old_path = value.clone();
        this.path = value;
        this.rebuild_rows(-1, true);
        let value = this.preview_target();
        this.previous = value;
        this.shown = value;
        this.rail_y.snap(this.place_rect(0).y);
        this.snap_gauge();
        this.arrow_x.snap(this.arrow_x(this.sort));
        this.zone_fx.snap(1.0);
        this
    }

    fn node_mut(&mut self, id: i32) -> &mut Node {
        self.tree.at_mut(id)
    }

    fn node_2(&self, id: i32) -> &Node {
        self.tree.at_2(id)
    }

    fn build_tree(&mut self) {
        let tree = core::cell::RefCell::new(core::mem::take(&mut self.tree));
        let dir = |parent: i32, name: &str, date: i32| -> i32 {
            return tree
                .borrow_mut()
                .add(parent, name.to_string(), Kind::Folder, 0, date, 1200);
        };
        let file = |parent: i32,
                    name: &str,
                    kind: Kind,
                    size: u64,
                    date: i32,
                    time: i32,
                    cover: i32,
                    seconds: i32|
         -> i32 {
            let id = tree
                .borrow_mut()
                .add(parent, name.to_string(), kind, size, date, time);
            tree.borrow_mut().at_mut(id).cover = cover;
            tree.borrow_mut().at_mut(id).seconds = seconds;
            id
        };
        let title =
            |index: i32| -> String { self.context.catalog.at(index as usize).title.to_string() };
        let internal = dir(-1, "Internal", 20261001);
        self.volumes.push(Volume {
            root: internal,
            capacity: GB.wrapping_mul(64),
            system: GB.wrapping_mul(11) + MB.wrapping_mul(600),
            by_kind: [0; 8],
            used: 0,
            removable: false,
        });
        let apps = dir(internal, "Apps", 20260912);
        file(
            apps,
            "Ember Chess.app",
            Kind::App,
            MB.wrapping_mul(184),
            20260811,
            932,
            -1,
            0,
        );
        file(
            apps,
            "Lantern Player.app",
            Kind::App,
            MB.wrapping_mul(96) + KB.wrapping_mul(400),
            20260702,
            1810,
            -1,
            0,
        );
        file(
            apps,
            "Pocket Atlas.app",
            Kind::App,
            MB.wrapping_mul(412),
            20260530,
            2204,
            -1,
            0,
        );
        file(
            apps,
            "Quill Notes.app",
            Kind::App,
            MB.wrapping_mul(28) + KB.wrapping_mul(100),
            20260912,
            741,
            -1,
            0,
        );
        file(
            apps,
            "Tide Transfer.app",
            Kind::App,
            MB.wrapping_mul(12) + KB.wrapping_mul(800),
            20260419,
            1356,
            -1,
            0,
        );
        let captures = dir(internal, "Captures", 20260930);
        let older = dir(captures, "2025", 20251228);
        file(
            older,
            "Saltwind 2025-11-02 2014.png",
            Kind::Image,
            KB.wrapping_mul(3400),
            20251102,
            2014,
            9,
            0,
        );
        file(
            older,
            "Kiln 2025-12-24 1820.png",
            Kind::Image,
            KB.wrapping_mul(5100),
            20251224,
            1820,
            19,
            0,
        );
        file(
            older,
            "Farlight 2025-12-28 2305.mp4",
            Kind::Video,
            MB.wrapping_mul(268),
            20251228,
            2305,
            18,
            31,
        );
        // The long folder: a year of captures named the way a console names
        // them, title first. Every fifth one is a clip.
        let year = dir(captures, "2026", 20260930);
        for i in 0_i32..31 {
            let cover = (i * 5 + 2) % 24;
            let month = 1 + i * 9 / 31;
            let day = 1 + i * 11 % 28;
            let clock = (18 + i % 5) * 100 + i * 17 % 60;
            let clip = i % 5 == 3;
            let text = format!(
                " 2026-{:02}-{:02} {:04}.{}",
                month,
                day,
                clock,
                if clip { "mp4" } else { "png" }
            );
            let size = if clip {
                ((180 + i * 97 % 760) as u64).wrapping_mul(MB)
            } else {
                ((2100 + i * 613 % 4700) as u64).wrapping_mul(KB)
            };
            file(
                year,
                &format!("{}{}", title(cover), text),
                if clip { Kind::Video } else { Kind::Image },
                size,
                20260000 + month * 100 + day,
                clock,
                cover,
                if clip { 20 + i * 13 % 70 } else { 0 },
            );
        }
        let favourites = dir(captures, "Favourites", 20260921);
        file(
            favourites,
            "Blue Hour - pier.png",
            Kind::Image,
            KB.wrapping_mul(6800),
            20260921,
            2112,
            21,
            0,
        );
        file(
            favourites,
            "Polar Bloom - first light.png",
            Kind::Image,
            KB.wrapping_mul(4900),
            20260803,
            644,
            10,
            0,
        );
        let downloads = dir(internal, "Downloads", 20260927);
        dir(downloads, "Incoming", 20260927);
        file(
            downloads,
            "controller-map.txt",
            Kind::Text,
            KB.wrapping_mul(3),
            20260611,
            1502,
            -1,
            0,
        );
        file(
            downloads,
            "firmware-notes.txt",
            Kind::Text,
            KB.wrapping_mul(14),
            20260927,
            1018,
            -1,
            0,
        );
        file(
            downloads,
            "theme-pack.zip",
            Kind::Archive,
            MB.wrapping_mul(86) + KB.wrapping_mul(400),
            20260825,
            2231,
            -1,
            0,
        );
        file(
            downloads,
            "wallpapers.zip",
            Kind::Archive,
            MB.wrapping_mul(231),
            20260718,
            1947,
            -1,
            0,
        );
        let music = dir(internal, "Music", 20260819);
        let loops = dir(music, "Loading Loops", 20260322);
        file(
            loops,
            "Loop A - warm pad.ogg",
            Kind::Music,
            KB.wrapping_mul(2400),
            20260322,
            1120,
            -1,
            64,
        );
        file(
            loops,
            "Loop B - soft keys.ogg",
            Kind::Music,
            KB.wrapping_mul(3100),
            20260322,
            1124,
            -1,
            82,
        );
        let drives = dir(music, "Night Drives", 20260819);
        file(
            drives,
            "01 Overpass.flac",
            Kind::Music,
            MB.wrapping_mul(31) + KB.wrapping_mul(200),
            20260819,
            2301,
            -1,
            221,
        );
        file(
            drives,
            "02 Sodium Lights.flac",
            Kind::Music,
            MB.wrapping_mul(28) + KB.wrapping_mul(700),
            20260819,
            2301,
            -1,
            204,
        );
        file(
            drives,
            "03 Last Exit.flac",
            Kind::Music,
            MB.wrapping_mul(36) + KB.wrapping_mul(900),
            20260819,
            2302,
            -1,
            262,
        );
        file(
            drives,
            "04 Tunnel Hum.flac",
            Kind::Music,
            MB.wrapping_mul(24) + KB.wrapping_mul(300),
            20260819,
            2302,
            -1,
            173,
        );
        file(
            music,
            "Menu Theme.ogg",
            Kind::Music,
            KB.wrapping_mul(6200),
            20260214,
            909,
            -1,
            148,
        );
        let saves = dir(internal, "Saves", 20261001);
        let backups = dir(saves, "Backups", 20260930);
        file(
            backups,
            "saves-2026-08.zip",
            Kind::Archive,
            MB.wrapping_mul(96) + KB.wrapping_mul(200),
            20260831,
            400,
            -1,
            0,
        );
        file(
            backups,
            "saves-2026-09.zip",
            Kind::Archive,
            MB.wrapping_mul(118),
            20260930,
            400,
            -1,
            0,
        );
        file(
            saves,
            &format!("{}.sav", title(7)),
            Kind::Save,
            MB.wrapping_mul(42) + KB.wrapping_mul(600),
            20261001,
            2147,
            -1,
            0,
        );
        file(
            saves,
            &format!("{}.sav", title(5)),
            Kind::Save,
            KB.wrapping_mul(7300),
            20260917,
            1932,
            -1,
            0,
        );
        file(
            saves,
            &format!("{}.sav", title(14)),
            Kind::Save,
            MB.wrapping_mul(11) + KB.wrapping_mul(900),
            20260926,
            2208,
            -1,
            0,
        );
        file(
            saves,
            &format!("{}.sav", title(1)),
            Kind::Save,
            MB.wrapping_mul(18) + KB.wrapping_mul(400),
            20260929,
            1845,
            -1,
            0,
        );
        file(
            internal,
            "changelog.txt",
            Kind::Text,
            KB.wrapping_mul(18),
            20260930,
            1614,
            -1,
            0,
        );
        file(
            internal,
            "notes.txt",
            Kind::Text,
            KB.wrapping_mul(2),
            20261001,
            918,
            -1,
            0,
        );
        file(
            internal,
            "system-report.zip",
            Kind::Archive,
            MB.wrapping_mul(44),
            20260714,
            327,
            -1,
            0,
        );
        let usb = dir(-1, "USB drive", 20260928);
        self.volumes.push(Volume {
            root: usb,
            capacity: GB.wrapping_mul(32),
            system: MB.wrapping_mul(200),
            by_kind: [0; 8],
            used: 0,
            removable: true,
        });
        let usb_backups = dir(usb, "Backups", 20260915);
        file(
            usb_backups,
            "console-2026-08.zip",
            Kind::Archive,
            MB.wrapping_mul(1900),
            20260815,
            310,
            -1,
            0,
        );
        file(
            usb_backups,
            "console-2026-09.zip",
            Kind::Archive,
            MB.wrapping_mul(2100),
            20260915,
            310,
            -1,
            0,
        );
        let photos = dir(usb, "Photos", 20260822);
        file(
            photos,
            "Harbour wall.png",
            Kind::Image,
            KB.wrapping_mul(7200),
            20260822,
            1731,
            3,
            0,
        );
        file(
            photos,
            "Orchard gate.png",
            Kind::Image,
            KB.wrapping_mul(5600),
            20260706,
            1102,
            2,
            0,
        );
        file(
            photos,
            "Signal tower.png",
            Kind::Image,
            KB.wrapping_mul(6100),
            20260511,
            2040,
            22,
            0,
        );
        dir(usb, "Transfer", 20260928);
        let videos = dir(usb, "Videos", 20260905);
        file(
            videos,
            "Harbour at dawn.mp4",
            Kind::Video,
            GB + MB.wrapping_mul(512),
            20260905,
            612,
            9,
            754,
        );
        file(
            videos,
            "Night market.mp4",
            Kind::Video,
            GB.wrapping_mul(2) + MB.wrapping_mul(256),
            20260830,
            2218,
            3,
            1131,
        );
        file(
            videos,
            "Rooftop timelapse.mp4",
            Kind::Video,
            MB.wrapping_mul(768),
            20260712,
            1954,
            12,
            386,
        );
        file(
            videos,
            "Tram ride.mp4",
            Kind::Video,
            GB.wrapping_mul(3),
            20260601,
            1640,
            6,
            1508,
        );
        file(
            usb,
            "README.txt",
            Kind::Text,
            KB.wrapping_mul(1),
            20260928,
            1203,
            -1,
            0,
        );
        // The rail: the drives, then a few folders pinned for quick access.
        self.places = vec![internal, usb, captures, music, saves, downloads];
        self.tree = tree.into_inner();
    }

    /// Recomputes folder sizes and the space each drive uses, and drops pins
    /// whose folder is gone.
    fn measure(&mut self) {
        for at1 in 0..self.volumes.len() {
            self.volumes[at1].by_kind.fill(0);
            self.tree
                .measure(self.volumes[at1].root, &mut self.volumes[at1].by_kind);
            self.volumes[at1].used =
                self.volumes[at1].system + self.node_2(self.volumes[at1].root).total;
        }
        let drives = self.volumes.len() as i32;
        for i in (drives..=self.places.len() as i32 - 1).rev() {
            if self.volume_of(self.places[i as usize]) < 0 {
                self.places.remove(i as usize);
            }
        }
        self.place = self.place.min(self.places.len() as i32 - 1);
    }

    /// The drive an entry is on, or -1 when it has been deleted.
    fn volume_of(&self, id: i32) -> i32 {
        let top = self.tree.top_of(id);
        for i in 0..self.volumes.len() {
            if self.volumes[i].root == top {
                return i as i32;
            }
        }
        -1
    }

    fn path_to(&self, mut id: i32) -> Vec<i32> {
        let mut path: Vec<i32> = Vec::new();
        {
            while id >= 0 {
                path.insert(0, id);
                id = self.node_2(id).parent;
            }
        }
        path
    }

    /// "Internal / Captures" for the folder that holds id.
    fn location_of(&self, id: i32) -> String {
        let mut text = String::new();
        for step in self.path_to(id) {
            if step == id && self.node_2(id).parent >= 0 {
                break;
            }
            if !text.is_empty() {
                text.push_str(" / ");
            }
            text.push_str(&self.node_2(step).name);
        }
        text
    }

    /// A fuller drive sounds higher: completion and deletion cues take this.
    fn level_pitch(&self, volume: i32) -> f32 {
        let v = &self.volumes[volume as usize];
        0.85 + 0.4 * (v.used as f64 / v.capacity as f64) as f32
    }

    /// Folders first, always; then the chosen order; names settle ties.
    fn ordered(&self, a: i32, b: i32) -> bool {
        let x = self.node_2(a);
        let y = self.node_2(b);
        if (x.kind == Kind::Folder) != (y.kind == Kind::Folder) {
            return x.kind == Kind::Folder;
        }
        match self.sort {
            Sort::Size => {
                if x.total != y.total {
                    return x.total > y.total;
                }
            }
            Sort::Date => {
                let p = x.date as i64 * 10000 + x.time as i64;
                let q = y.date as i64 * 10000 + y.time as i64;
                if p != q {
                    return p > q;
                }
            }
            Sort::Kind => {
                if x.kind != y.kind {
                    return x.kind < y.kind;
                }
            }
            Sort::Name => {}
        }
        let names = compare_names(&x.name, &y.name);
        if names != 0 { names < 0 } else { a < b }
    }

    fn index_of(&self, id: i32) -> i32 {
        for i in 0..self.rows.len() {
            if self.rows[i] == id {
                return i as i32;
            }
        }
        -1
    }

    /// Rebuilds the rows of the current folder in sort order. Rows that were
    /// already listed keep their slot spring and travel to the new index; new
    /// ones appear in place with a flash. `snap` places everything at once (a
    /// different folder). The focus follows `keep`, or stays at its index.
    fn rebuild_rows(&mut self, keep: i32, snap: bool) {
        let before = self.rows.clone();
        self.rows = self.node_2(self.folder).children.clone();
        let mut order = core::mem::take(&mut self.rows);
        crate::order_values(&mut order, |a: i32, b: i32| -> bool { self.ordered(a, b) });
        self.rows = order;
        let regular = self.context.fonts.regular.clone();
        for i in 0..self.rows.len() {
            let known = !snap && before.contains(&self.rows[i]);
            let row = self.node_mut(self.rows[i]);
            if !known {
                row.slot.snap(i as f32);
                row.delay = 0.0;
                row.check.snap(if row.selected { 1.0 } else { 0.0 });
                if !snap {
                    row.flash.trigger(1.0);
                }
            }
            row.label = regular.font.fit(&row.name, NAME_SIZE, NAME_W, 0.0);
        }
        let count = self.rows.len() as i32;
        let mut index = if keep >= 0 { self.index_of(keep) } else { -1 };
        if index < 0 {
            index = self.focus;
        }
        self.focus = if count > 0 {
            index.max(0).min(count - 1)
        } else {
            0
        };
    }

    fn selection(&self) -> Vec<i32> {
        let mut picked: Vec<i32> = Vec::new();
        for &id in &self.rows {
            if self.node_2(id).selected {
                picked.push(id);
            }
        }
        picked
    }

    /// What an action works on: the selection, or else the focused entry.
    fn targets(&self) -> Vec<i32> {
        let mut picked = self.selection();
        if picked.is_empty() && !self.rows.is_empty() {
            picked.push(self.rows[self.focus as usize]);
        }
        picked
    }

    fn bytes_of(&self, ids: &[i32]) -> u64 {
        let mut bytes: u64 = 0;
        for &id in ids {
            bytes += self.node_2(id).total;
        }
        bytes
    }

    /// Rows lower in the list tick lower.
    fn focus_pitch(index: i32) -> f32 {
        (1.12 - 0.01 * index as f32).max(0.74)
    }

    /// Moves the focus and lets the highlight glide: the highlight is drawn at
    /// the focused row plus an offset that springs back to zero, so it also
    /// rides along when the row itself travels.
    fn set_focus(&mut self, index: i32) {
        if self.rows.is_empty() {
            return;
        }
        let before = self.node_2(self.rows[self.focus as usize]).slot.value;
        self.focus = index;
        let after = self.node_2(self.rows[self.focus as usize]).slot.value;
        self.focus_offset.value += (before - after) * ROW_H;
    }

    fn step_focus(&mut self, delta: i32, repeat: bool, cue: Cue, feedback: &mut Feedback) {
        let count = self.rows.len() as i32;
        let next = if count > 0 {
            (self.focus + delta).max(0).min(count - 1)
        } else {
            self.focus
        };
        if count == 0 || next == self.focus {
            if !repeat {
                self.refuse(feedback, 0.0, if delta > 0 { 1.0 } else { -1.0 });
            }
            return;
        }
        self.set_focus(next);
        feedback.play(
            cue,
            Self::focus_pitch(next),
            pan_for_x(LIST_X + LIST_W * 0.5),
            1.0,
        );
    }

    /// The soft "no" of an edge: quiet error, light rumble, a nudge that way.
    fn refuse(&mut self, feedback: &mut Feedback, dx: f32, dy: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_x = dx;
        self.nudge_y = dy;
    }

    /// The "not this one" of a dimmed choice.
    fn deny(&mut self, feedback: &mut Feedback) {
        feedback.play(Cue::Invalid, 1.0, 0.0, 0.7);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_x = 1.0;
        self.nudge_y = 0.0;
    }

    /// Shows another folder. direction: 1 went deeper (the old list leaves to
    /// the left), -1 came back up, 0 jumped. focus_child puts the focus on that
    /// entry; otherwise the folder's own remembered focus is restored.
    fn show_folder(&mut self, id: i32, direction: i32, focus_child: i32) {
        if id == self.folder {
            return;
        }
        let calm = self.context.settings.get().reduced_motion;
        let (cursor, scroll) = (self.focus, self.scroll.position.target);
        let from = self.node_mut(self.folder);
        from.cursor = cursor;
        from.scroll = scroll;
        // A selection belongs to the folder it was made in.
        for at1 in 0..self.rows.len() {
            self.node_mut(self.rows[at1]).selected = false;
        }
        self.out_rows = self.rows.clone();
        self.out_focus = self.focus;
        self.out_scroll = self.scroll.offset();
        self.old_path = self.path.clone();
        self.folder = id;
        self.path = self.path_to(id);
        self.rows.clear();
        self.ghosts.clear();
        self.focus = self.node_2(id).cursor;
        self.rebuild_rows(focus_child, true);
        self.scroll.position.snap(self.node_2(id).scroll);
        self.reveal_focus();
        self.scroll.position.snap(self.scroll.position.target);
        self.focus_offset.snap(0.0);
        self.slide_direction = direction;
        self.slide.start(if calm { 0.14 } else { 0.34 });
        self.crumb.start(if calm { 0.14 } else { 0.42 });
    }

    fn reveal_focus(&mut self) {
        let count = self.rows.len() as f32;
        if self.rows.is_empty() {
            self.scroll.position.target = 0.0;
            return;
        }
        let start = self.focus as f32 * ROW_H;
        self.scroll
            .reveal(start, start + ROW_H, LIST_H, ROW_H, count * ROW_H);
    }

    fn update_list(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let empty = self.rows.is_empty();
        match input.nav {
            Direction::Up | Direction::Down => {
                self.step_focus(
                    if input.nav == Direction::Down { 1 } else { -1 },
                    input.nav_repeat,
                    Cue::Focus,
                    feedback,
                );
            }
            Direction::Left => {
                self.zone = Zone::Rail;
                self.place = self.current_place();
                feedback.play(Cue::Focus, 1.0, pan_for_x(RAIL_X + RAIL_W * 0.5), 1.0);
            }
            Direction::Right => {
                if !input.nav_repeat {
                    self.refuse(feedback, 1.0, 0.0);
                }
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            if empty {
                self.refuse(feedback, 1.0, 0.0);
            } else {
                self.open_entry(self.rows[self.focus as usize], feedback, Cue::Open);
            }
        } else if input.is_pressed(Action::Back) {
            if !self.selection().is_empty() {
                // Back leaves the innermost thing first: the selection.
                for at2 in 0..self.rows.len() {
                    self.node_mut(self.rows[at2]).selected = false;
                }
                feedback.play(Cue::Undo, 1.0, 0.0, 1.0);
            } else {
                self.go_up(feedback);
            }
        } else if input.is_pressed(Action::Menu) {
            if empty {
                self.refuse(feedback, 1.0, 0.0);
            } else {
                self.open_menu(feedback);
            }
        } else if input.is_pressed(Action::West) {
            if empty {
                self.refuse(feedback, 1.0, 0.0);
            } else {
                self.toggle_selected(feedback);
            }
        } else if input.is_pressed(Action::North) {
            self.cycle_sort(feedback);
        } else if input.is_pressed(Action::JumpPrev) {
            self.step_focus(-(ROWS - 1), false, Cue::Slide, feedback);
        } else if input.is_pressed(Action::JumpNext) {
            self.step_focus(ROWS - 1, false, Cue::Slide, feedback);
        }
    }

    /// A folder is entered; a file shows its details.
    fn open_entry(&mut self, id: i32, feedback: &mut Feedback, file_cue: Cue) {
        if self.node_2(id).kind == Kind::Folder {
            self.layer = Layer::None;
            self.show_folder(id, 1, -1);
            // Deeper sounds lower, like stairs going down.
            feedback.play(
                Cue::Open,
                1.06 - 0.04 * self.tree.depth(self.folder) as f32,
                0.0,
                1.0,
            );
            return;
        }
        self.details = id;
        self.layer = Layer::Details;
        feedback.play(
            if file_cue == Cue::Open {
                Cue::ModalOpen
            } else {
                file_cue
            },
            1.0,
            0.0,
            1.0,
        );
    }

    fn go_up(&mut self, feedback: &mut Feedback) {
        let parent = self.node_2(self.folder).parent;
        if parent < 0 {
            self.refuse(feedback, -1.0, 0.0);
            return;
        }
        let child = self.folder;
        self.show_folder(parent, -1, child);
        feedback.play(
            Cue::Back,
            1.06 - 0.04 * self.tree.depth(self.folder) as f32,
            0.0,
            1.0,
        );
    }

    fn toggle_selected(&mut self, feedback: &mut Feedback) {
        let calm = self.context.settings.get().reduced_motion;
        let row = self.node_mut(self.rows[self.focus as usize]);
        row.selected = !row.selected;
        if row.selected && !calm {
            row.check.kick(9.0);
        }
        // The mark climbs with the number selected, like a streak.
        let count = self.selection().len() as i32;
        feedback.play(
            Cue::Mark,
            1.0 + 0.04 * count.min(10) as f32,
            pan_for_x(LIST_X + ICON_X),
            1.0,
        );
    }

    fn cycle_sort(&mut self, feedback: &mut Feedback) {
        self.sort = Sort::ALL[((self.sort as i32 + 1) % SORTS) as usize];
        let keep = if self.rows.is_empty() {
            -1
        } else {
            self.rows[self.focus as usize]
        };
        self.rebuild_rows(keep, false);
        // The focus stays on its entry, which travels: no highlight jump.
        self.focus_offset.snap(0.0);
        feedback.play(
            Cue::Tab,
            1.0 + 0.05 * self.sort as i32 as f32,
            pan_for_x(self.arrow_x(self.sort)),
            1.0,
        );
    }

    /// The place the current folder belongs to: the deepest pin above it.
    fn current_place(&self) -> i32 {
        let mut best: i32 = 0;
        let mut best_depth: i32 = -1;
        for i in 0..self.places.len() {
            let depth = self.tree.depth(self.places[i]);
            if self.tree.inside(self.folder, self.places[i]) && depth > best_depth {
                best = i as i32;
                best_depth = depth;
            }
        }
        best
    }

    fn place_rect(&self, index: i32) -> Rect {
        let mut y = LIST_TOP + index as f32 * ROW_H;
        if index >= self.volumes.len() as i32 {
            y += RAIL_GAP;
        }
        Rect::new(RAIL_X, y, RAIL_W, ROW_H)
    }

    fn update_rail(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.places.len() as i32;
        match input.nav {
            Direction::Up | Direction::Down => {
                let next = self.place + (if input.nav == Direction::Down { 1 } else { -1 });
                if next >= 0 && next < count {
                    self.place = next;
                    feedback.play(
                        Cue::Focus,
                        Self::focus_pitch(next),
                        pan_for_x(RAIL_X + RAIL_W * 0.5),
                        1.0,
                    );
                } else if !input.nav_repeat {
                    self.refuse(
                        feedback,
                        0.0,
                        if input.nav == Direction::Down {
                            1.0
                        } else {
                            -1.0
                        },
                    );
                }
            }
            Direction::Right => {
                self.zone = Zone::List;
                feedback.play(Cue::Focus, 1.0, pan_for_x(LIST_X + LIST_W * 0.5), 1.0);
            }
            Direction::Left => {
                if !input.nav_repeat {
                    self.refuse(feedback, -1.0, 0.0);
                }
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            self.show_folder(self.places[self.place as usize], 0, -1);
            self.zone = Zone::List;
            feedback.play(
                Cue::Open,
                1.06 - 0.04 * self.tree.depth(self.folder) as f32,
                pan_for_x(RAIL_X + RAIL_W * 0.5),
                1.0,
            );
        } else if input.is_pressed(Action::Back) {
            self.zone = Zone::List;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        } else if input.is_pressed(Action::North) {
            self.cycle_sort(feedback);
        } else if input.is_pressed(Action::West) || input.is_pressed(Action::Menu) {
            // Places are not entries: nothing to select or act on here.
            self.deny(feedback);
        }
    }

    fn menu_rect(&self) -> Rect {
        let h = MENU_PAD * 2.0 + MENU_HEAD + MENU_ITEM_H * MENU_ITEMS as f32;
        // The first item lines up with the row; near the bottom the popover
        // slides up instead of leaving the screen.
        let y = (self.menu_cy - MENU_PAD - MENU_HEAD - MENU_ITEM_H * 0.5)
            .max(72.0)
            .min(968.0 - h);
        // It hangs over the size and date columns, so the name it acts on
        // stays readable beside it.
        Rect::new(LIST_X + LIST_W - MENU_W - 8.0, y, MENU_W, h)
    }

    /// Open, Rename and Details work on one entry at a time.
    fn menu_enabled(&self, item: i32) -> bool {
        self.menu_single || item != OPEN && item != RENAME && item != DETAILS
    }

    fn open_menu(&mut self, feedback: &mut Feedback) {
        let items = self.targets();
        self.menu_single = items.len() == 1;
        if self.menu_single {
            self.menu_title = self.node_2(items[0]).name.clone();
        } else {
            let text = format!("{} items", items.len() as i32);
            self.menu_title = text.clone();
        }
        self.menu_item = if self.menu_single { OPEN } else { COPY };
        self.menu_pos.snap(self.menu_item as f32);
        self.menu_cy = LIST_TOP + (self.focus as f32 + 0.5) * ROW_H - self.scroll.position.target;
        self.layer = Layer::Menu;
        feedback.play(Cue::ModalOpen, 1.0, pan_for_x(self.menu_rect().cx()), 1.0);
    }

    fn update_menu(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.menu_item + (if input.nav == Direction::Down { 1 } else { -1 });
            if (0..MENU_ITEMS).contains(&next) {
                self.menu_item = next;
                feedback.play(
                    Cue::Focus,
                    1.06 - 0.02 * next as f32,
                    pan_for_x(self.menu_rect().cx()),
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(
                    feedback,
                    0.0,
                    if input.nav == Direction::Down {
                        1.0
                    } else {
                        -1.0
                    },
                );
            }
        }
        if input.is_pressed(Action::Confirm) {
            if !self.menu_enabled(self.menu_item) {
                self.deny(feedback);
                return;
            }
            let items = self.targets();
            if items.is_empty() {
                self.layer = Layer::None;
                return;
            }
            match self.menu_item {
                OPEN => {
                    self.layer = Layer::None;
                    self.open_entry(items[0], feedback, Cue::Select);
                }
                COPY | MOVE => {
                    self.open_picker(self.menu_item == MOVE);
                    feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                }
                RENAME => {
                    self.open_rename(items[0]);
                    feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                }
                DELETE => {
                    self.open_confirm(&items);
                    feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                }
                _ => {
                    self.details = items[0];
                    self.layer = Layer::Details;
                    feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                }
            }
        } else if input.is_pressed(Action::Back) || input.is_pressed(Action::Menu) {
            self.layer = Layer::None;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn add_pick_rows(&mut self, id: i32, depth: i32, sources: &[i32], bytes: u64) {
        let mut row = PickRow {
            node: id,
            depth,
            ..PickRow::default()
        };
        let from = self.volume_of(sources[0]);
        let to = self.volume_of(id);
        for &source in sources {
            if self.tree.inside(id, source) {
                row.reason = "A folder cannot go inside itself";
            }
        }
        if row.reason.is_empty() && self.pick_move && id == self.folder {
            row.reason = "It is already here";
        }
        // A move on one drive needs no room; everything else does.
        if row.reason.is_empty()
            && !(self.pick_move && from == to)
            && bytes > self.volumes[to as usize].free_space()
        {
            row.reason = "Not enough free space on this drive";
        }
        self.pick_rows.push(row);
        let mut folders: Vec<i32> = Vec::new();
        for at1 in 0..self.node_2(id).children.len() {
            if self.node_2(self.node_2(id).children[at1]).kind == Kind::Folder {
                folders.push(self.node_2(id).children[at1]);
            }
        }
        crate::order_values(&mut folders, |a: i32, b: i32| -> bool {
            let names = compare_names(&self.node_2(a).name, &self.node_2(b).name);
            if names != 0 { names < 0 } else { a < b }
        });
        for &child in &folders {
            self.add_pick_rows(child, depth + 1, sources, bytes);
        }
    }

    fn open_picker(&mut self, move_: bool) {
        let sources = self.targets();
        let bytes = self.bytes_of(&sources);
        self.pick_move = move_;
        self.pick_rows.clear();
        for at1 in 0..self.volumes.len() {
            self.add_pick_rows(self.volumes[at1].root, 0, &sources, bytes);
        }
        let size = format_size(bytes);
        let text = if sources.len() == 1 {
            self.node_2(sources[0]).name.to_string()
        } else {
            format!("{} items", sources.len() as i32)
        };
        self.pick_what = text.clone();
        self.pick_size = size.clone();
        self.pick_bytes = bytes;
        self.pick_from = self.volume_of(self.folder);
        // Start on the last destination when it is still a good one, or on
        // the first folder that can take the entries.
        self.pick_focus = -1;
        let count = self.pick_rows.len() as i32;
        for i in 0..count {
            let row = self.pick_rows[i as usize];
            if row.reason.is_empty() && (self.pick_focus < 0 || row.node == self.last_destination) {
                self.pick_focus = i;
            }
        }
        self.pick_focus = self.pick_focus.max(0);
        self.pick_pos.snap(self.pick_focus as f32);
        self.pick_scroll.position.snap(0.0);
        self.reveal_pick();
        self.pick_scroll
            .position
            .snap(self.pick_scroll.position.target);
        self.layer = Layer::Picker;
    }

    fn reveal_pick(&mut self) {
        let start = self.pick_focus as f32 * PICK_ROW_H;
        self.pick_scroll.reveal(
            start,
            start + PICK_ROW_H,
            PICK_ROW_H * PICK_ROWS as f32,
            PICK_ROW_H,
            PICK_ROW_H * self.pick_rows.len() as f32,
        );
    }

    fn update_picker(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.pick_rows.len() as i32;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.pick_focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if next >= 0 && next < count {
                self.pick_focus = next;
                feedback.play(Cue::Focus, Self::focus_pitch(next), 0.0, 1.0);
            } else if !input.nav_repeat {
                self.refuse(
                    feedback,
                    0.0,
                    if input.nav == Direction::Down {
                        1.0
                    } else {
                        -1.0
                    },
                );
            }
        }
        // The triggers jump from drive to drive.
        let jump = (if input.is_pressed(Action::JumpNext) {
            1
        } else {
            0
        }) - (if input.is_pressed(Action::JumpPrev) {
            1
        } else {
            0
        });
        if jump != 0 {
            let mut next = self.pick_focus + jump;
            while next >= 0 && next < count && self.pick_rows[next as usize].depth > 0 {
                next += jump;
            }
            if next >= 0 && next < count {
                self.pick_focus = next;
                feedback.play(Cue::Slide, Self::focus_pitch(next), 0.0, 1.0);
            } else {
                self.refuse(feedback, 0.0, jump as f32);
            }
        }
        if input.is_pressed(Action::Confirm) {
            let row = self.pick_rows[self.pick_focus as usize];
            if !row.reason.is_empty() {
                self.deny(feedback);
                return;
            }
            self.start_job(row.node);
            feedback.play(Cue::Select, 1.0, 0.0, 1.0);
        } else if input.is_pressed(Action::Back) {
            self.layer = Layer::None;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn start_job(&mut self, destination: i32) {
        self.job = Job::default();
        self.job.active = true;
        self.job.move_ = self.pick_move;
        self.job.sources = self.targets();
        for &source in &self.job.sources {
            self.tree.files_below(source, &mut self.job.files);
        }
        self.job.total = self.bytes_of(&self.job.sources);
        self.job.destination = destination;
        // About two seconds, a little longer for several files. A move within
        // one drive only renames, so it is quick.
        let same_drive = self.volume_of(self.job.sources[0]) == self.volume_of(destination);
        let files = self.job.files.len() as f32;
        self.job.duration = if self.job.move_ && same_drive {
            0.9
        } else {
            (2.0 + 0.3 * (files - 1.0).max(0.0)).min(4.0)
        };
        self.job.title = format!(
            "{}{}",
            (if self.job.move_ {
                "Moving "
            } else {
                "Copying "
            }),
            self.pick_what
        );
        self.job.where_ = format!("to {}", self.location_of(destination));
        if self.node_2(destination).parent >= 0 {
            self.job
                .where_
                .push_str(&format!(" / {}", self.node_2(destination).name));
        }
        self.layer = Layer::Progress;
    }

    fn update_progress(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if !input.is_pressed(Action::Confirm) && !input.is_pressed(Action::Back) {
            return;
        }
        // Nothing has been written yet: the tree only changes on completion,
        // so cancelling leaves no half-copied folder behind.
        self.job.active = false;
        self.layer = Layer::None;
        feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        self.show_toast(
            (if self.job.move_ {
                "Move cancelled. Nothing was changed."
            } else {
                "Copy cancelled. Nothing was changed."
            })
            .to_string(),
            WARN,
        );
    }

    fn finish_job(&mut self, feedback: &mut Feedback) {
        self.job.active = false;
        let focused = if self.rows.is_empty() {
            -1
        } else {
            self.rows[self.focus as usize]
        };
        let mut first: i32 = -1;
        let mut count: i32 = 0;
        for at1 in 0..self.job.sources.len() {
            // The source may have been removed from under a queued job.
            if self.volume_of(self.job.sources[at1]) < 0 || self.volume_of(self.job.destination) < 0
            {
                continue;
            }
            count += 1;
            self.node_mut(self.job.sources[at1]).selected = false;
            if !self.job.move_ {
                self.tree
                    .duplicate(self.job.sources[at1], self.job.destination);
                continue;
            }
            let index = self.index_of(self.job.sources[at1]);
            if index >= 0 {
                first = if first < 0 { index } else { first.min(index) };
                self.add_ghost(self.job.sources[at1]);
            }
            let name = self.tree.unique_name(
                self.job.destination,
                &self.node_2(self.job.sources[at1]).name,
                -1,
            );
            self.tree.detach(self.job.sources[at1]);
            self.node_mut(self.job.sources[at1]).name = name.clone();
            self.tree
                .attach(self.job.sources[at1], self.job.destination);
        }
        self.last_destination = self.job.destination;
        self.after_change(focused, first);
        if self.layer == Layer::Progress {
            self.layer = Layer::None;
        }
        let where_ = self.context.fonts.regular.font.fit(
            &self.node_2(self.job.destination).name,
            24.0,
            260.0,
            0.0,
        );
        let text = if count == 1 {
            format!(
                "{} to {}",
                if self.job.move_ { "Moved" } else { "Copied" },
                &where_
            )
        } else {
            format!(
                "{} {} items to {}",
                if self.job.move_ { "Moved" } else { "Copied" },
                count,
                &where_
            )
        };
        self.show_toast(text, ACCENT);
        feedback.play(
            Cue::Notify,
            self.level_pitch(self.volume_of(self.job.destination)),
            0.0,
            1.0,
        );
    }

    fn open_confirm(&mut self, items: &[i32]) {
        let size = format_size(self.bytes_of(items));
        if items.len() == 1 {
            let entry = self.node_2(items[0]).clone();
            self.confirm_title = (if entry.kind == Kind::Folder {
                "Delete this folder?"
            } else {
                "Delete this file?"
            })
            .to_string();
            self.confirm_name = entry.name.clone();
        } else {
            self.confirm_title = format!("Delete {} items?", items.len());
            self.confirm_name = format!(
                "{} and {}{}",
                self.node_2(items[0]).name,
                (items.len() - 1),
                if items.len() == 2 {
                    " other"
                } else {
                    " others"
                }
            );
        }
        let text = format!(
            "Frees {} on {}. This cannot be undone.",
            size,
            &self
                .node_2(self.volumes[self.volume_of(self.folder) as usize].root)
                .name
        );
        self.confirm_body = text.clone();
        // A destructive question starts on the safe answer.
        self.confirm_choice = 0;
        self.confirm_pos.snap(0.0);
        self.layer = Layer::Confirm;
    }

    fn update_confirm(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = if input.nav == Direction::Right { 1 } else { 0 };
            if next != self.confirm_choice {
                self.confirm_choice = next;
                feedback.play(Cue::Focus, 1.0, if next == 1 { 0.12 } else { -0.12 }, 1.0);
            } else if !input.nav_repeat {
                self.refuse(feedback, if next == 1 { 1.0 } else { -1.0 }, 0.0);
            }
        }
        if input.is_pressed(Action::Confirm) && self.confirm_choice == 1 {
            self.layer = Layer::None;
            self.delete_targets(feedback);
        } else if input.is_pressed(Action::Confirm) || input.is_pressed(Action::Back) {
            self.layer = Layer::None;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn add_ghost(&mut self, id: i32) {
        let ghost = Ghost {
            label: self.node_2(id).label.clone(),
            kind: self.node_2(id).kind,
            y: self.node_2(id).slot.value * ROW_H,
            age: -0.035 * self.ghosts.len().min(8) as f32,
        };
        self.ghosts.push(ghost);
    }

    fn delete_targets(&mut self, feedback: &mut Feedback) {
        let doomed = self.targets();
        if doomed.is_empty() {
            return;
        }
        let volume = self.volume_of(self.folder);
        let freed = self.bytes_of(&doomed);
        let focused = self.rows[self.focus as usize];
        let mut first = self.rows.len() as i32;
        for &id in &doomed {
            first = first.min(self.index_of(id));
            self.add_ghost(id);
            self.node_mut(id).selected = false;
            self.tree.detach(id);
        }
        self.after_change(focused, first);
        let size = format_size(freed);
        let text = if doomed.len() == 1 {
            format!("Deleted 1 item. {} freed.", size)
        } else {
            format!("Deleted {} items. {} freed.", doomed.len() as i32, size)
        };
        self.show_toast(text, DANGER);
        // The drive is emptier now, and sounds it.
        feedback.play(Cue::Erase, self.level_pitch(volume), 0.0, 1.0);
    }

    /// The tree changed under the list: measure again and let the rows find
    /// their places. Rows from `first_gap` on close the gap one after another.
    fn after_change(&mut self, keep: i32, first_gap: i32) {
        self.measure();
        let kept = keep >= 0 && self.node_2(keep).parent == self.folder;
        self.rebuild_rows(if kept { keep } else { -1 }, false);
        self.focus_offset.snap(0.0);
        if first_gap < 0 || self.context.settings.get().reduced_motion {
            return;
        }
        for i in first_gap as usize..self.rows.len() {
            let order = (i - first_gap as usize) as f32;
            self.node_mut(self.rows[i]).delay = 0.1 + (0.025 * order).min(0.3);
        }
    }

    fn open_rename(&mut self, id: i32) {
        let entry = self.node_2(id).clone();
        let mut stem = entry.name.clone();
        let mut extension = String::new();
        let dot = stem.rfind('.').unwrap_or(usize::MAX);
        if entry.kind != Kind::Folder && dot != usize::MAX && dot > 0 {
            extension = stem[dot..].to_string();
            stem.truncate(dot);
        }
        self.suggestions.clear();
        let mut offer = |label: &'static str, name: String| {
            for known in &self.suggestions {
                if known.name == name {
                    return;
                }
            }
            self.suggestions.push(Suggestion { label, name });
        };
        let mut tidy = stem.replace('_', " ");
        if let Some(first) = tidy.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let plain = stem.replace(' ', "-").to_ascii_lowercase();
        offer("Keep", entry.name.clone());
        offer("Tidy", format!("{}{}", tidy, extension));
        offer("Dated", format!("2026-10-01 {}", entry.name));
        offer("Plain", format!("{}{}", plain, extension));
        offer("Numbered", format!("{} 01{}", stem, extension));
        offer("Archived", format!("{} (old){}", stem, extension));
        self.rename = id;
        self.rename_choice = 0;
        self.rename_pos.snap(0.0);
        self.typed = entry.name.len() as f32;
        self.layer = Layer::Rename;
    }

    fn update_rename(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.suggestions.len() as i32;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.rename_choice + (if input.nav == Direction::Down { 1 } else { -1 });
            if next >= 0 && next < count {
                // The field keeps what the two names share and retypes the
                // rest, so the change reads as an edit, not a swap.
                let from = &self.suggestions[self.rename_choice as usize].name;

                let mut shared: usize = 0;
                while shared < from.len()
                    && shared < self.suggestions[next as usize].name.len()
                    && from.as_bytes()[shared]
                        == self.suggestions[next as usize].name.as_bytes()[shared]
                {
                    shared += 1;
                }
                self.typed = self.typed.min(shared as f32);
                self.rename_choice = next;
                feedback.play(Cue::Type, 1.06 - 0.02 * next as f32, 0.0, 1.0);
            } else if !input.nav_repeat {
                self.refuse(
                    feedback,
                    0.0,
                    if input.nav == Direction::Down {
                        1.0
                    } else {
                        -1.0
                    },
                );
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.layer = Layer::None;
            let wanted = self.suggestions[self.rename_choice as usize].name.clone();
            if self.rename_choice == 0 || self.volume_of(self.rename) < 0 {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
                return;
            }
            let parent = self.node_2(self.rename).parent;
            let name = self.tree.unique_name(parent, &wanted, self.rename);
            self.node_mut(self.rename).name = name;
            if parent == self.folder {
                // The row travels to where its new name sorts.
                let focused = if self.rows.is_empty() {
                    -1
                } else {
                    self.rows[self.focus as usize]
                };
                self.rebuild_rows(focused, false);
                self.focus_offset.snap(0.0);
                self.node_mut(self.rename).flash.trigger(1.0);
            }
            self.show_toast(
                format!(
                    "Renamed to {}",
                    self.context.fonts.regular.font.fit(
                        &self.node_2(self.rename).name,
                        24.0,
                        420.0,
                        0.0
                    )
                ),
                ACCENT,
            );
            feedback.play(Cue::Place, 1.0, 0.0, 1.0);
        } else if input.is_pressed(Action::Back) {
            self.layer = Layer::None;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn update_details(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Confirm) || input.is_pressed(Action::Back) {
            self.layer = Layer::None;
            feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }
    }

    fn show_toast(&mut self, text: String, color: Color) {
        self.toast_text = text;
        self.toast_color = color;
        self.toast_left = 3.2;
    }

    fn preview_target(&self) -> i32 {
        if self.zone == Zone::Rail {
            return self.places[self.place as usize];
        }
        if self.rows.is_empty() {
            self.folder
        } else {
            self.rows[self.focus as usize]
        }
    }

    /// Gauge segments: the system's share, then one per file kind.
    fn gauge_target(&self, volume: &Volume, segment: i32) -> f32 {
        let bytes = if segment == 0 {
            volume.system
        } else {
            volume.by_kind[segment as usize]
        };
        (bytes as f64 / volume.capacity as f64) as f32
    }

    fn snap_gauge(&mut self) {
        let volume = &self.volumes[self.volume_of(self.folder) as usize];
        for i in 0..KINDS {
            self.gauge[i as usize].snap(self.gauge_target(volume, i));
        }
        self.free_gb
            .snap((volume.free_space() as f64 / GB as f64) as f32);
    }

    fn arrow_x(&self, sort: Sort) -> f32 {
        let font = &self.context.fonts.semibold;
        match sort {
            Sort::Name => LIST_X + NAME_X + font.measure("NAME", 15.0, 3.0) + 14.0,
            Sort::Kind => LIST_X + KIND_X + font.measure("KIND", 15.0, 3.0) + 14.0,
            Sort::Size => LIST_X + SIZE_X - font.measure("SIZE", 15.0, 3.0) - 16.0,
            Sort::Date => LIST_X + DATE_X - font.measure("DATE", 15.0, 3.0) - 16.0,
        }
    }

    fn advance(&mut self, dt: f32, feedback: &mut Feedback) {
        let calm = self.context.settings.get().reduced_motion;
        if self.job.active {
            self.job.elapsed += dt;
            if self.job.elapsed >= self.job.duration {
                self.finish_job(feedback);
            }
        }
        // Rows: each one chases its index, after its own delay.
        for i in 0..self.rows.len() {
            let row = self.node_mut(self.rows[i]);
            if row.delay > 0.0 {
                row.delay -= dt;
            } else {
                row.slot.target = i as f32;
            }
            row.slot.update(dt, if calm { 40.0 } else { 15.0 });
            row.check.target = if row.selected { 1.0 } else { 0.0 };
            row.check.update(dt, 18.0, if calm { 1.0 } else { 0.6 });
            row.flash.update(dt, 2.5);
        }
        for ghost in &mut self.ghosts {
            ghost.age += dt;
        }
        self.ghosts.retain(|ghost| ghost.age < GHOST_TIME);
        self.focus_offset.update(dt, if calm { 40.0 } else { 21.0 });
        self.reveal_focus();
        self.scroll.update(dt, if calm { 40.0 } else { 15.0 });
        self.slide.update(dt);
        self.crumb.update(dt);
        self.nudge.update(dt, 9.0);
        self.rail_y.target = self.place_rect(self.place).y;
        self.rail_y.update(dt, if calm { 40.0 } else { 21.0 });
        self.zone_fx.target = if self.zone == Zone::List { 1.0 } else { 0.0 };
        self.zone_fx.update(dt, 18.0);
        self.arrow_x.target = self.arrow_x(self.sort);
        self.arrow_x.update(dt, if calm { 40.0 } else { 16.0 });
        let target = self.preview_target();
        if target != self.shown {
            self.previous = self.shown;
            self.shown = target;
            self.preview.start(if calm { 0.12 } else { 0.28 });
        }
        self.preview.update(dt);
        // Layers cross-fade: each has its own presence, so the menu can leave
        // while the dialog it opened arrives.
        for i in 1..LAYERS {
            self.fx[i as usize].target = if self.layer as i32 == i { 1.0 } else { 0.0 };
            self.fx[i as usize].update(dt, if calm { 40.0 } else { 16.0 });
        }
        self.dim.target = if self.layer == Layer::None {
            0.0
        } else if self.layer == Layer::Menu {
            0.5
        } else {
            1.0
        };
        self.dim.update(dt, if calm { 40.0 } else { 13.0 });
        self.menu_pos.target = self.menu_item as f32;
        self.menu_pos.update(dt, 24.0);
        self.pick_pos.target = self.pick_focus as f32;
        self.pick_pos.update(dt, 22.0);
        if !self.pick_rows.is_empty() {
            self.reveal_pick();
        }
        self.pick_scroll.update(dt, 15.0);
        self.confirm_pos.target = self.confirm_choice as f32;
        self.confirm_pos.update(dt, 22.0);
        self.rename_pos.target = self.rename_choice as f32;
        self.rename_pos.update(dt, 22.0);
        if !self.suggestions.is_empty() {
            let full = self.suggestions[self.rename_choice as usize].name.len() as f32;
            self.typed = if calm {
                full
            } else {
                full.min(self.typed + dt * 60.0)
            };
        }
        // The selection bar keeps the last numbers while it slides away.
        let picked = self.selection();
        if !picked.is_empty() {
            self.bar_count = picked.len() as i32;
            self.bar_bytes = self.bytes_of(&picked);
        }
        self.bar.target = if picked.is_empty() { 0.0 } else { 1.0 };
        self.bar.update(dt, if calm { 40.0 } else { 14.0 });
        if self.toast_left > 0.0 {
            self.toast_left -= dt;
        }
        self.toast.target = if self.toast_left > 0.0 { 1.0 } else { 0.0 };
        self.toast.update(dt, if calm { 40.0 } else { 13.0 });
        // The gauge eases to the drive's real numbers, so a delete is seen
        // running down and a copy filling up.
        let volume = &self.volumes[self.volume_of(self.folder) as usize];
        for i in 0..KINDS {
            self.gauge[i as usize].target = self.gauge_target(volume, i);
            self.gauge[i as usize].update(dt, 5.0);
        }
        self.free_gb.target = (volume.free_space() as f64 / GB as f64) as f32;
        self.free_gb.update(dt, 5.0);
    }

    /// Entrance progress of the nth part of the screen.
    fn in_(&self, index: i32) -> f32 {
        stagger(self.age, index, 0.05, 0.45)
    }

    fn draw_top(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let enter = self.in_(0);
        list.push_opacity(enter);
        list.push_transform(1.0, 0.0, 0.0, 0.0, -12.0 * (1.0 - enter));
        // The breadcrumb. Segments the old and the new path share stay put;
        // the rest leave or arrive along the direction of travel.
        let t = if self.crumb.running {
            self.crumb.progress()
        } else {
            1.0
        };
        let way = if self.slide_direction < 0 { -1.0 } else { 1.0 };
        let mut shared: usize = 0;
        while shared < self.path.len()
            && shared < self.old_path.len()
            && self.path[shared] == self.old_path[shared]
        {
            shared += 1;
        }
        let nudge = if self.nudge_x < 0.0 && self.layer == Layer::None {
            shake(self.nudge.value, self.clock, 10.0, 9.0)
        } else {
            0.0
        };
        let segment = |id: i32, first: bool, strength: f32, alpha: f32, x: f32| -> f32 {
            if !first {
                draw_chevron(list, x + 20.0, 97.0, 14.0, INK.with_alpha(0.35 * alpha));
            }
            let left = if first { x } else { x + 40.0 };
            let width = fit_text(
                list,
                &fonts.semibold,
                &self.node_2(id).name,
                left,
                108.0,
                30.0,
                INK.with_alpha(alpha * strength),
                360.0,
                Align::Left,
            );
            left + width - x
        };
        let mut x = MARGIN + nudge;
        for i in 0..shared {
            let was = if i + 1 == self.old_path.len() {
                1.0
            } else {
                0.5
            };
            let is = if i + 1 == self.path.len() { 1.0 } else { 0.5 };
            x += segment(self.path[i], i == 0, lerp(was, is, t), 1.0, x);
        }
        if t < 1.0 {
            let leave = clamp01(t * 2.5);
            let mut old_x = x - way * 26.0 * cubic_in(leave);
            for i in shared..self.old_path.len() {
                old_x += segment(
                    self.old_path[i],
                    i == 0,
                    if i + 1 == self.old_path.len() {
                        1.0
                    } else {
                        0.5
                    },
                    1.0 - smoothstep(leave),
                    old_x,
                );
            }
        }
        let arrive = clamp01((t - 0.2) / 0.8);
        let mut new_x = x + way * 30.0 * (1.0 - quint_out(arrive));
        for i in shared..self.path.len() {
            new_x += segment(
                self.path[i],
                i == 0,
                if i + 1 == self.path.len() { 1.0 } else { 0.5 },
                smoothstep(arrive),
                new_x,
            );
        }
        // Under it, the folder in numbers.
        let folder = self.node_2(self.folder);
        let size = format_size(folder.total);
        let words = format!(
            "{} {}  ·  {}  ·  {}",
            self.rows.len() as i32,
            if self.rows.len() == 1 {
                "item"
            } else {
                "items"
            },
            size,
            SORT_WORDS[self.sort as i32 as usize]
        );
        text(
            list,
            &fonts.regular,
            &words,
            MARGIN,
            144.0,
            20.0,
            INK.with_alpha(0.5),
            Align::Left,
            0.0,
        );
        list.pop_transform();
        list.pop_opacity();
        self.draw_gauge(list);
        list.rounded_rect(
            Rect::new(MARGIN, 164.0, RIGHT - MARGIN, 1.0),
            0.0,
            WHITE.with_alpha(0.09 * enter),
        );
    }

    /// The drive's space as one bar: the system's share, one segment per kind,
    /// and what is left. The focused entry's kind lights its segment.
    fn draw_gauge(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let volume = &self.volumes[self.volume_of(self.folder) as usize];
        let enter = self.in_(1);
        list.push_opacity(enter);
        text(
            list,
            &fonts.semibold,
            &upper(&self.node_2(volume.root).name),
            PREVIEW_X,
            98.0,
            15.0,
            INK.with_alpha(0.55),
            Align::Left,
            3.0,
        );
        let words = format!(
            "{:.2} GB free of {} GB",
            self.free_gb.value,
            (volume.capacity / GB) as i32
        );
        text(
            list,
            &fonts.mono,
            &words,
            RIGHT,
            98.0,
            MONO_SIZE,
            INK.with_alpha(0.9),
            Align::Right,
            0.0,
        );
        let bar = Rect::new(PREVIEW_X, 116.0, PREVIEW_W, 10.0);
        list.rounded_rect(bar, 5.0, WHITE.with_alpha(0.08));
        let lit = self.node_2(self.shown).kind;
        let mut x = bar.x;
        for i in 0..KINDS {
            let width = self.gauge[i as usize].value * bar.w * enter;
            if width >= 1.0 {
                let focused = i > 0 && lit as i32 == i;
                let color = if i == 0 {
                    SYSTEM
                } else {
                    tint_of(Kind::ALL[i as usize])
                };
                let part = Rect::new(x, bar.y, (width - 2.0).max(1.0), bar.h);
                if focused {
                    list.glow(part, 3.0, 10.0, color.with_alpha(0.45));
                }
                list.rounded_rect(
                    part,
                    3.0,
                    color.with_alpha(if focused || i == 0 { 1.0 } else { 0.72 }),
                );
            }
            x += width;
        }
        // The legend names the lit segment, so the colours explain themselves
        // as the focus moves.
        let words = if lit != Kind::Folder {
            let size = format_size(volume.by_kind[lit as i32 as usize]);
            format!("{}  {}", label_of(lit), size)
        } else {
            let size = format_size(volume.used);
            format!("In use  {}", size)
        };
        list.circle(
            PREVIEW_X + 6.0,
            144.0,
            5.0,
            if lit != Kind::Folder {
                tint_of(lit)
            } else {
                SYSTEM
            },
        );
        text(
            list,
            &fonts.regular,
            &words,
            PREVIEW_X + 20.0,
            151.0,
            20.0,
            INK.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_rail(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let drives = self.volumes.len() as i32;
        let count = self.places.len() as i32;
        let enter = self.in_(2);
        list.push_opacity(enter);
        list.push_transform(1.0, 0.0, 0.0, -18.0 * (1.0 - enter), 0.0);
        text(
            list,
            &fonts.semibold,
            "DRIVES",
            RAIL_X + 14.0,
            HEADER_Y,
            15.0,
            INK.with_alpha(0.5),
            Align::Left,
            3.0,
        );
        if count > drives {
            text(
                list,
                &fonts.semibold,
                "PINNED",
                RAIL_X + 14.0,
                self.place_rect(drives).y - (LIST_TOP - HEADER_Y),
                15.0,
                INK.with_alpha(0.5),
                Align::Left,
                3.0,
            );
        }
        // The highlight: bright while the rail has the input, a ghost of
        // itself while the list has it.
        let active = 1.0 - self.zone_fx.value;
        if active > 0.01 {
            let mut ring = Rect::new(RAIL_X, self.rail_y.value, RAIL_W, ROW_H);
            ring = ring.inset(3.0);
            if self.zone == Zone::Rail && self.layer == Layer::None {
                ring.x += shake(self.nudge.value, self.clock, 10.0, 9.0) * self.nudge_x;
                ring.y += shake(self.nudge.value, self.clock, 6.0, 9.0) * self.nudge_y;
            }
            list.push_opacity(active);
            list.glow(
                ring,
                RADIUS,
                12.0,
                ACCENT.with_alpha(0.16 + 0.08 * self.breath()),
            );
            list.bordered_rect(ring, RADIUS, ACCENT.with_alpha(0.16), 2.0, ACCENT);
            list.pop_opacity();
        }
        let here = self.current_place();
        for i in 0..count {
            let r = self.place_rect(i);
            let id = self.places[i as usize];
            let focused = self.zone == Zone::Rail && i == self.place;
            let current = i == here;
            let cy = r.cy();
            // The place you are in keeps a quiet marker when the rail is idle.
            if current {
                list.rounded_rect(
                    Rect::new(r.x + 3.0, cy - 11.0, 3.0, 22.0),
                    1.5,
                    ACCENT.with_alpha(self.zone_fx.value),
                );
            }
            let tint = if current || focused {
                ACCENT
            } else {
                INK.with_alpha(0.6)
            };
            if i < drives {
                draw_drive(
                    list,
                    self.volumes[i as usize].removable,
                    r.x + 34.0,
                    cy,
                    26.0,
                    tint,
                );
            } else {
                draw_icon(list, Kind::Folder, r.x + 34.0, cy, 26.0);
            }
            fit_text(
                list,
                if current || focused {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                &self.node_2(id).name,
                r.x + 62.0,
                cy + NAME_SIZE * 0.35,
                NAME_SIZE,
                INK.with_alpha(if current || focused { 1.0 } else { 0.72 }),
                RAIL_W - 62.0 - (if i < drives { 80.0 } else { 16.0 }),
                Align::Left,
            );
            if i < drives {
                // A drive carries its fill level as a small meter.
                let volume = &self.volumes[i as usize];
                let used = (volume.used as f64 / volume.capacity as f64) as f32;
                let meter = Rect::new(r.x + r.w - 64.0, cy - 3.0, 46.0, 6.0);
                list.rounded_rect(meter, 3.0, WHITE.with_alpha(0.12));
                list.rounded_rect(
                    Rect::new(meter.x, meter.y, (meter.w * used * enter).max(6.0), 6.0),
                    3.0,
                    tint,
                );
            }
        }
        list.pop_transform();
        list.pop_opacity();
        list.rounded_rect(
            Rect::new(LIST_X - 16.0, LIST_TOP - 36.0, 1.0, LIST_H + 36.0),
            0.0,
            WHITE.with_alpha(0.07 * enter),
        );
    }

    fn breath(&self) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.5
        } else {
            breathe(self.clock, 2.4)
        }
    }

    fn draw_list(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let enter = self.in_(2);
        // Column captions; the sorted one is lit and carries the arrow.
        list.push_opacity(enter);
        let caption = |label: &str, x: f32, align: Align, sort: Sort| {
            let sorted = self.sort == sort;
            text(
                list,
                &fonts.semibold,
                label,
                LIST_X + x,
                HEADER_Y,
                15.0,
                if sorted { ACCENT } else { INK.with_alpha(0.5) },
                align,
                3.0,
            );
        };
        caption("NAME", NAME_X, Align::Left, Sort::Name);
        caption("KIND", KIND_X, Align::Left, Sort::Kind);
        caption("SIZE", SIZE_X, Align::Right, Sort::Size);
        caption("DATE", DATE_X, Align::Right, Sort::Date);
        // Names and kinds ascend, sizes and dates start at the top: the arrow
        // points the way the column reads.
        let descending = self.sort == Sort::Size || self.sort == Sort::Date;
        list.triangle(
            Rect::new(self.arrow_x.value - 5.0, HEADER_Y - 13.0, 10.0, 10.0),
            ACCENT,
            0.0,
            if descending { PI } else { 0.0 },
        );
        list.rounded_rect(
            Rect::new(LIST_X, LIST_TOP - 1.0, LIST_W, 1.0),
            0.0,
            WHITE.with_alpha(0.09),
        );
        list.pop_opacity();
        // Rows are clipped to the list. During a folder change the old rows
        // leave one way while the new ones arrive from the other.
        list.push_clip(Rect::new(LIST_X - 10.0, LIST_TOP, LIST_W + 20.0, LIST_H));
        if self.slide.running {
            let calm = self.context.settings.get().reduced_motion;
            let t = self.slide.progress();
            let way = if calm {
                0.0
            } else {
                self.slide_direction as f32
            };
            let leave = clamp01(t * 1.8);
            self.draw_rows(
                list,
                &self.out_rows,
                self.out_focus,
                self.out_scroll,
                1.0 - smoothstep(leave),
                -way * 220.0 * cubic_in(leave),
                false,
            );
            let arrive = clamp01((t - 0.15) / 0.85);
            self.draw_rows(
                list,
                &self.rows,
                self.focus,
                self.scroll.offset(),
                smoothstep(arrive),
                way * 240.0 * (1.0 - quint_out(arrive)),
                true,
            );
        } else {
            self.draw_rows(
                list,
                &self.rows,
                self.focus,
                self.scroll.offset(),
                1.0,
                0.0,
                true,
            );
        }
        list.pop_clip();
        // A thin thumb says where in a long folder you are.
        let content = self.rows.len() as f32 * ROW_H;
        if content > LIST_H {
            let track = Rect::new(LIST_X + LIST_W + 6.0, LIST_TOP + 4.0, 3.0, LIST_H - 8.0);
            let size = (track.h * LIST_H / content).max(40.0);
            let at = self.scroll.offset() / (content - LIST_H);
            list.rounded_rect(track, 1.5, WHITE.with_alpha(0.07 * enter));
            list.rounded_rect(
                Rect::new(track.x, track.y + (track.h - size) * clamp01(at), 3.0, size),
                1.5,
                INK.with_alpha(0.4 * enter),
            );
        }
    }

    /// One folder's rows at an opacity and a horizontal offset. `live` is the
    /// current folder: it has the highlight, the entrance and the ghosts.
    fn draw_rows(
        &self,
        list: &DrawList,
        rows: &[i32],
        focus: i32,
        scroll: f32,
        alpha: f32,
        dx: f32,
        live: bool,
    ) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        list.push_opacity(alpha);
        list.push_transform(1.0, 0.0, 0.0, dx, 0.0);
        if rows.is_empty() {
            // An empty folder is a state, not a blank: say so.
            let cx = LIST_X + LIST_W * 0.5;
            let appear = if live { self.in_(4) } else { 1.0 };
            list.push_opacity(appear);
            list.ring(cx, LIST_TOP + 236.0, 84.0, 1.5, WHITE.with_alpha(0.08));
            list.push_opacity(0.55);
            draw_icon(list, Kind::Folder, cx, LIST_TOP + 236.0, 76.0);
            list.pop_opacity();
            text(
                list,
                &fonts.semibold,
                "This folder is empty",
                cx,
                LIST_TOP + 380.0,
                28.0,
                INK,
                Align::Center,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                "Copy or move something here to fill it.",
                cx,
                LIST_TOP + 420.0,
                22.0,
                INK.with_alpha(0.55),
                Align::Center,
                0.0,
            );
            list.pop_opacity();
            list.pop_transform();
            list.pop_opacity();
            return;
        }
        // The highlight: one object under the rows. It sits on the focused
        // row's own animated slot, plus the glide offset of the last move.
        let focused = self.node_2(rows[focus as usize]);
        let mut ring = Rect::new(
            LIST_X,
            LIST_TOP + focused.slot.value * ROW_H - scroll,
            LIST_W,
            ROW_H,
        );
        if live {
            ring.y += self.focus_offset.value;
            if self.zone == Zone::List && self.layer == Layer::None {
                ring.x += shake(self.nudge.value, self.clock, 10.0, 9.0) * self.nudge_x;
                ring.y += shake(self.nudge.value, self.clock, 6.0, 9.0) * self.nudge_y;
            }
        }
        ring = ring.inset(3.0);
        let active = if live { self.zone_fx.value } else { 1.0 };
        list.shadow(
            Rect::new(ring.x, ring.y + 6.0, ring.w, ring.h),
            RADIUS,
            18.0,
            Color::rgb(0x000000, 0.35 * active),
        );
        list.glow(
            ring,
            RADIUS,
            12.0,
            ACCENT.with_alpha((0.14 + 0.08 * self.breath()) * active),
        );
        list.bordered_rect(
            ring,
            RADIUS,
            mix(WHITE.with_alpha(0.05), ACCENT.with_alpha(0.17), active),
            2.0,
            mix(WHITE.with_alpha(0.16), ACCENT, active),
        );
        // The rows in view. They are drawn in three passes (shapes, the
        // reading face, the mono face) instead of row by row: a change of
        // font texture starts a new draw call, and this way a full list costs
        // three of them, not three per row.
        #[derive(Clone, Copy, Default)]
        struct Visible<'a> {
            row: Option<&'a Node>,
            y: f32,
            appear: f32,
            focused: bool,
        }

        impl<'a> Visible<'a> {
            /// The values it starts with.
            const DEFAULT: Self = Self {
                row: None,
                y: 0.0,
                appear: 0.0,
                focused: false,
            };
        }

        let mut visible = [Visible::DEFAULT; 39];
        let mut count: i32 = 0;
        {
            let mut i: usize = 0;
            while i < rows.len() && count < ROWS * 3 {
                'next1: {
                    let row = self.node_2(rows[i]);
                    let y = LIST_TOP + row.slot.value * ROW_H - scroll;
                    if y > LIST_TOP + LIST_H || y + ROW_H < LIST_TOP {
                        break 'next1;
                    }
                    // On entry the rows arrive top to bottom, a beat apart.
                    let order = (y - LIST_TOP) / ROW_H;
                    let mut appear = if live {
                        cubic_out((self.age - 0.15 - 0.025 * order) / 0.35)
                    } else {
                        1.0
                    };
                    // A row on its way to another slot thins out while it travels, so
                    // rows that cross during a sort do not print over each other.
                    appear *= 1.0 - 0.6 * clamp01((row.slot.value - row.slot.target).abs() / 4.0);
                    if appear > 0.01 {
                        visible[({
                            let before = count;
                            count += 1;
                            before
                        }) as usize] = Visible {
                            row: Some(row),
                            y,
                            appear,
                            focused: i as i32 == focus,
                        };
                    }
                }
                i += 1;
            }
        }
        let settle = if live {
            14.0 * (1.0 - cubic_out((self.age - 0.15) / 0.6))
        } else {
            0.0
        };
        let shift_of =
            |v: Visible<'_>| -> f32 { CHECK_SHIFT * clamp01(v.row.unwrap().check.value) + settle };
        for i in 0..count {
            let v = visible[i as usize];
            let check = clamp01(v.row.unwrap().check.value);
            let cy = v.y + ROW_H * 0.5;
            let body = Rect::new(LIST_X + 3.0, v.y + 3.0, LIST_W - 6.0, ROW_H - 6.0);
            list.push_opacity(v.appear);
            if check > 0.01 {
                list.rounded_rect(body, RADIUS, ACCENT.with_alpha(0.11 * check));
            }
            if v.row.unwrap().flash.value > 0.01 {
                list.rounded_rect(
                    body,
                    RADIUS,
                    ACCENT.with_alpha(0.3 * v.row.unwrap().flash.value),
                );
            }
            if !v.focused {
                list.rounded_rect(
                    Rect::new(LIST_X + 14.0, v.y + ROW_H - 0.5, LIST_W - 28.0, 1.0),
                    0.0,
                    WHITE.with_alpha(0.045),
                );
            }
            // The check pops in (its spring overshoots) while the row's
            // content steps aside for it.
            draw_check(
                list,
                LIST_X + 24.0,
                cy,
                11.0 * v.row.unwrap().check.value.max(0.0),
                ACCENT,
                GRAPHITE,
            );
            draw_icon(
                list,
                v.row.unwrap().kind,
                LIST_X + ICON_X + shift_of(v),
                cy,
                30.0,
            );
            list.pop_opacity();
        }
        for i in 0..count {
            let v = visible[i as usize];
            let check = clamp01(v.row.unwrap().check.value);
            let cy = v.y + ROW_H * 0.5;
            let strength = (if v.focused { 1.0 } else { 0.84 }) * v.appear;
            text(
                list,
                &fonts.regular,
                &v.row.unwrap().label,
                LIST_X + NAME_X + shift_of(v),
                cy + NAME_SIZE * 0.35,
                NAME_SIZE,
                mix(INK, ACCENT, 0.35 * check).with_alpha(strength),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.regular,
                label_of(v.row.unwrap().kind),
                LIST_X + KIND_X,
                cy + 7.0,
                20.0,
                INK.with_alpha(0.5 * strength),
                Align::Left,
                0.0,
            );
        }
        for i in 0..count {
            let v = visible[i as usize];
            let cy = v.y + ROW_H * 0.5;
            let strength = (if v.focused { 1.0 } else { 0.84 }) * v.appear;
            let words = format_size(v.row.unwrap().total);
            text(
                list,
                &fonts.mono,
                &words,
                LIST_X + SIZE_X,
                cy + 7.0,
                MONO_SIZE,
                INK.with_alpha(
                    (if v.row.unwrap().kind == Kind::Folder {
                        0.5
                    } else {
                        0.86
                    }) * strength,
                ),
                Align::Right,
                0.0,
            );
            let words = format_date(v.row.unwrap().date);
            text(
                list,
                &fonts.mono,
                &words,
                LIST_X + DATE_X,
                cy + 7.0,
                MONO_SIZE,
                INK.with_alpha(0.62 * strength),
                Align::Right,
                0.0,
            );
        }
        // Deleted rows: a red wash that folds shut where the row was.
        if live {
            for ghost in &self.ghosts {
                let t = clamp01(ghost.age / GHOST_TIME);
                let fold = 1.0 - cubic_in(t);
                let y = LIST_TOP + ghost.y - scroll;
                let h = (ROW_H - 6.0) * fold;
                let r = Rect::new(
                    LIST_X + 3.0,
                    y + 3.0 + (ROW_H - 6.0 - h) * 0.5,
                    LIST_W - 6.0,
                    h,
                );
                list.rounded_rect(r, RADIUS.min(h * 0.5), DANGER.with_alpha(0.22 * fold));
                list.push_clip(r);
                list.push_opacity(fold);
                draw_icon(list, ghost.kind, LIST_X + ICON_X, y + ROW_H * 0.5, 30.0);
                text(
                    list,
                    &fonts.regular,
                    &ghost.label,
                    LIST_X + NAME_X,
                    y + ROW_H * 0.5 + NAME_SIZE * 0.35,
                    NAME_SIZE,
                    INK.with_alpha(0.8),
                    Align::Left,
                    0.0,
                );
                list.pop_opacity();
                list.pop_clip();
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// A picture or a clip shows a catalogue cover cut to 16:9; everything
    /// else shows its icon, large, on a wash of its tint.
    fn draw_art(&self, list: &DrawList, id: i32, r: Rect) {
        let fonts = &self.context.fonts;
        let entry = self.node_2(id);
        let tint = tint_of(entry.kind);
        if entry.cover >= 0 && (entry.kind == Kind::Image || entry.kind == Kind::Video) {
            // The covers are square canvases (bottom row first): take the
            // middle band whose shape matches the frame.
            let band = (r.h / r.w).min(1.0);
            let uv = Rect::new(0.0, 0.5 + band * 0.5, 1.0, -band);
            list.image(
                self.context.catalog.at(entry.cover as usize).cover,
                r,
                uv,
                WHITE,
                14.0,
            );
            if entry.kind == Kind::Video {
                list.circle(r.cx(), r.cy(), 34.0, Color::rgb(0x0b0d11, 0.62));
                list.ring(r.cx(), r.cy(), 34.0, 2.0, WHITE.with_alpha(0.8));
                list.triangle(
                    Rect::new(r.cx() - 11.0, r.cy() - 14.0, 28.0, 28.0),
                    WHITE,
                    0.0,
                    core::f32::consts::FRAC_PI_2,
                );
                let words = format_length(entry.seconds);
                let w = fonts.mono.measure(&words, 18.0, 0.0) + 20.0;
                list.rounded_rect(
                    Rect::new(r.x + r.w - w - 12.0, r.y + r.h - 42.0, w, 30.0),
                    8.0,
                    Color::rgb(0x0b0d11, 0.72),
                );
                text(
                    list,
                    &fonts.mono,
                    &words,
                    r.x + r.w - 22.0,
                    r.y + r.h - 21.0,
                    18.0,
                    WHITE,
                    Align::Right,
                    0.0,
                );
            }
        } else {
            list.gradient_rect(r, 14.0, tint.with_alpha(0.12), tint.with_alpha(0.03));
            if entry.parent < 0 {
                draw_drive(
                    list,
                    self.volumes[self.volume_of(id).max(0) as usize].removable,
                    r.cx(),
                    r.cy(),
                    (r.h * 0.5).min(120.0),
                    ACCENT,
                );
            } else {
                draw_icon(list, entry.kind, r.cx(), r.cy(), (r.h * 0.5).min(120.0));
            }
        }
        list.bordered_rect(r, 14.0, CLEAR, 1.5, WHITE.with_alpha(0.12));
    }

    /// The label/value lines under a preview. Returns the y after the last.
    fn draw_facts(&self, list: &DrawList, id: i32, x: f32, mut y: f32, w: f32, full: bool) -> f32 {
        let fonts = &self.context.fonts;
        let entry = self.node_2(id);
        let mut fact = |label: &str, value: &str, font: &FontRef| {
            text(
                list,
                &fonts.regular,
                label,
                x,
                y + 30.0,
                20.0,
                INK.with_alpha(0.5),
                Align::Left,
                0.0,
            );
            fit_text(
                list,
                font,
                value,
                x + w,
                y + 30.0,
                MONO_SIZE,
                INK.with_alpha(0.92),
                w - 130.0,
                Align::Right,
            );
            list.rounded_rect(Rect::new(x, y + 45.5, w, 1.0), 0.0, WHITE.with_alpha(0.07));
            y += 46.0;
        };
        let words = format_size(entry.total);
        fact(
            if entry.kind == Kind::Folder {
                "Total size"
            } else {
                "Size"
            },
            &words,
            &fonts.mono,
        );
        if full && entry.kind != Kind::Folder {
            let words = format_bytes(entry.total);
            fact("Exactly", &words, &fonts.mono);
        }
        if entry.kind == Kind::Folder {
            let words = format!(
                "{} {}",
                entry.items,
                if entry.items == 1 { "item" } else { "items" }
            );
            fact("Contains", &words, &fonts.mono);
        } else if entry.kind == Kind::Image {
            fact("Dimensions", "3840 x 2160", &fonts.mono);
        } else if entry.seconds > 0 {
            let words = format_length(entry.seconds);
            fact("Length", &words, &fonts.mono);
        }
        let words = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            entry.date / 10000,
            entry.date / 100 % 100,
            entry.date % 100,
            entry.time / 100,
            entry.time % 100
        );
        fact("Modified", &words, &fonts.mono);
        if self.volume_of(id) >= 0 {
            fact(
                if entry.parent < 0 { "Drive" } else { "In" },
                &self.location_of(id),
                &fonts.regular,
            );
        }
        // A folder also shows what it is made of, in the gauge's colours.
        if entry.kind == Kind::Folder && entry.total > 0 {
            let mut by_kind = [0; 8];
            self.tree.usage(id, &mut by_kind);
            let mut at = x;
            for i in 1..KINDS {
                let part = (by_kind[i as usize] as f64 / entry.total as f64) as f32 * w;
                if part >= 1.0 {
                    list.rounded_rect(
                        Rect::new(at, y + 22.0, (part - 2.0).max(1.0), 8.0),
                        3.0,
                        tint_of(Kind::ALL[i as usize]),
                    );
                }
                at += part;
            }
            y += 46.0;
        }
        y
    }

    /// One entry's preview, drawn at an opacity and an offset so two of them
    /// can cross-fade.
    fn draw_preview_item(&self, list: &DrawList, id: i32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let entry = self.node_2(id);
        let x = PREVIEW_X;
        list.push_opacity(alpha);
        self.draw_art(
            list,
            id,
            Rect::new(x, LIST_TOP - 36.0 + slide * 0.4, PREVIEW_W, 261.0),
        );
        list.push_transform(1.0, 0.0, 0.0, 0.0, slide);
        text(
            list,
            &fonts.semibold,
            &upper(if entry.parent < 0 {
                "Drive"
            } else {
                label_of(entry.kind)
            }),
            x,
            488.0,
            15.0,
            if entry.parent < 0 {
                ACCENT
            } else {
                tint_of(entry.kind)
            },
            Align::Left,
            3.0,
        );
        let after = paragraph(
            list,
            &fonts.semibold,
            &entry.name,
            x,
            528.0,
            28.0,
            PREVIEW_W,
            36.0,
            INK,
            2,
            Align::Left,
        );
        self.draw_facts(list, id, x, after - 20.0, PREVIEW_W, false);
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_preview(&self, list: &DrawList) {
        let enter = self.in_(4);
        list.rounded_rect(
            Rect::new(PREVIEW_X - 16.0, LIST_TOP - 36.0, 1.0, LIST_H + 36.0),
            0.0,
            WHITE.with_alpha(0.07 * enter),
        );
        list.push_opacity(enter);
        if self.preview.running {
            // The old entry leaves quickly; the new one arrives a beat later.
            let calm = self.context.settings.get().reduced_motion;
            let t = self.preview.progress();
            self.draw_preview_item(list, self.previous, 1.0 - smoothstep(t * 2.4), 0.0);
            let arrive = clamp01((t - 0.2) / 0.8);
            self.draw_preview_item(
                list,
                self.shown,
                smoothstep(arrive),
                if calm {
                    0.0
                } else {
                    14.0 * (1.0 - quint_out(arrive))
                },
            );
        } else {
            self.draw_preview_item(list, self.shown, 1.0, 24.0 * (1.0 - enter));
        }
        list.pop_opacity();
    }

    /// "3 selected, 48.2 MB": slides up from the bottom while anything is
    /// marked, and says which buttons act on the selection.
    fn draw_selection_bar(&self, list: &DrawList) {
        let t = self.bar.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let bar = Rect::new(LIST_X, BAR_Y + 90.0 * (1.0 - t), LIST_W, 60.0);
        list.push_opacity(clamp01(t * 1.5));
        list.shadow(
            Rect::new(bar.x, bar.y + 10.0, bar.w, bar.h),
            16.0,
            26.0,
            Color::rgb(0x000000, 0.5),
        );
        list.rounded_rect(bar, 16.0, Color::rgb(0x202a38, 1.0));
        list.bordered_rect(bar, 16.0, CLEAR, 1.5, ACCENT.with_alpha(0.55));
        draw_check(list, bar.x + 34.0, bar.cy(), 13.0, ACCENT, GRAPHITE);
        let words = format!("{} selected", self.bar_count);
        let mut x = bar.x + 60.0;
        x += text(
            list,
            &fonts.semibold,
            &words,
            x,
            bar.cy() + 9.0,
            24.0,
            INK,
            Align::Left,
            0.0,
        );
        list.rounded_rect(
            Rect::new(x + 16.0, bar.cy() - 11.0, 1.0, 22.0),
            0.0,
            WHITE.with_alpha(0.2),
        );
        let words = format_size(self.bar_bytes);
        text(
            list,
            &fonts.mono,
            &words,
            x + 34.0,
            bar.cy() + 8.0,
            22.0,
            INK.with_alpha(0.9),
            Align::Left,
            0.0,
        );
        let layout = HintLayout {
            size: 32.0,
            text_size: 22.0,
            cy: bar.cy(),
            item_gap: 30.0,
            ..HintLayout::default()
        };
        let hints = [
            Hint {
                button: Button::Options,
                label: "Copy, move, delete",
                ..Hint::default()
            },
            Hint {
                button: Button::Circle,
                label: "Clear",
                ..Hint::default()
            },
        ];
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            2,
            bar.x + bar.w - 24.0,
            true,
            layout,
        );
        list.pop_opacity();
    }

    /// A dialog arrives by growing the last few percent and rising a little.
    fn push_layer(&self, list: &DrawList, layer: Layer, panel: Rect) {
        let t = self.fx[layer as i32 as usize].value;
        let calm = self.context.settings.get().reduced_motion;
        list.push_opacity(clamp01(t * 1.5));
        list.push_transform(
            if calm { 1.0 } else { 0.95 + 0.05 * t },
            panel.cx(),
            panel.cy(),
            0.0,
            if calm { 0.0 } else { 16.0 * (1.0 - t) },
        );
    }

    fn pop_layer(list: &DrawList) {
        list.pop_transform();
        list.pop_opacity();
    }

    /// The nudge of a refusal, for whatever has the input in this layer.
    fn layer_nudge(&self, layer: Layer, horizontal: bool) -> f32 {
        if self.layer != layer {
            return 0.0;
        }
        shake(
            self.nudge.value,
            self.clock,
            if horizontal { 10.0 } else { 6.0 },
            9.0,
        ) * (if horizontal {
            self.nudge_x
        } else {
            self.nudge_y
        })
    }

    fn draw_menu(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let panel = self.menu_rect();
        let t = self.fx[Layer::Menu as i32 as usize].value;
        let calm = self.context.settings.get().reduced_motion;
        // It grows out of its pointer: the row it belongs to.
        let tip_y = self
            .menu_cy
            .max(panel.y + 26.0)
            .min(panel.y + panel.h - 26.0);
        list.push_opacity(clamp01(t * 1.6));
        list.push_transform(
            if calm { 1.0 } else { 0.9 + 0.1 * t },
            panel.x - 10.0,
            tip_y,
            0.0,
            0.0,
        );
        glass_panel(list, glass, panel, 16.0);
        // The pointer: a small triangle on the edge, aimed at the row. It
        // keeps to the row while the panel slides to stay on screen. Its two
        // free edges continue the panel's hairline.
        list.triangle(
            Rect::new(panel.x - 16.0, tip_y - 11.0, 22.0, 22.0),
            Color::rgb(0x1e232b, 1.0),
            0.0,
            -core::f32::consts::FRAC_PI_2,
        );
        list.rounded_rect(
            Rect::new(panel.x - 1.0, tip_y - 10.0, 3.0, 20.0),
            0.0,
            Color::rgb(0x1e232b, 1.0),
        );
        list.line(
            panel.x - 15.0,
            tip_y,
            panel.x,
            tip_y - 10.5,
            1.5,
            WHITE.with_alpha(0.16),
        );
        list.line(
            panel.x - 15.0,
            tip_y,
            panel.x,
            tip_y + 10.5,
            1.5,
            WHITE.with_alpha(0.16),
        );
        // The head says what the menu acts on; on a dimmed item it says why
        // that one is not available.
        let blocked = !self.menu_enabled(self.menu_item);
        if blocked {
            text(
                list,
                &fonts.regular,
                "One entry at a time",
                panel.x + 20.0,
                panel.y + MENU_PAD + 28.0,
                20.0,
                WARN,
                Align::Left,
                0.0,
            );
        } else {
            fit_text(
                list,
                &fonts.regular,
                &self.menu_title,
                panel.x + 20.0,
                panel.y + MENU_PAD + 28.0,
                20.0,
                INK.with_alpha(0.55),
                MENU_W - 40.0,
                Align::Left,
            );
        }
        list.rounded_rect(
            Rect::new(
                panel.x + 12.0,
                panel.y + MENU_PAD + MENU_HEAD - 6.0,
                panel.w - 24.0,
                1.0,
            ),
            0.0,
            WHITE.with_alpha(0.1),
        );
        let top = panel.y + MENU_PAD + MENU_HEAD;
        let mut ring = Rect::new(
            panel.x + 8.0,
            top + self.menu_pos.value * MENU_ITEM_H + 2.0,
            panel.w - 16.0,
            MENU_ITEM_H - 4.0,
        );
        ring.x += self.layer_nudge(Layer::Menu, true);
        ring.y += self.layer_nudge(Layer::Menu, false);
        list.rounded_rect(
            ring,
            RADIUS,
            if blocked {
                WHITE.with_alpha(0.1)
            } else {
                ACCENT
            },
        );
        for i in 0..MENU_ITEMS {
            let cy = top + (i as f32 + 0.5) * MENU_ITEM_H;
            let focused = i == self.menu_item;
            let enabled = self.menu_enabled(i);
            let mut ink = if i == DELETE { DANGER } else { INK };
            if focused && enabled {
                ink = Color::rgb(0x0b1220, 1.0);
            }
            text(
                list,
                if focused {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                MENU_LABELS[i as usize],
                panel.x + 24.0,
                cy + 24.0 * 0.35,
                24.0,
                ink.with_alpha(if enabled { 1.0 } else { 0.32 }),
                Align::Left,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_picker(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let view = PICK_ROW_H * PICK_ROWS as f32;
        let panel = Rect::new(600.0, 218.0, 720.0, 644.0);
        self.push_layer(list, Layer::Picker, panel);
        glass_panel(list, glass, panel, DIALOG_RADIUS);
        text(
            list,
            &fonts.semibold,
            if self.pick_move { "MOVE TO" } else { "COPY TO" },
            panel.x + 40.0,
            panel.y + 54.0,
            15.0,
            ACCENT,
            Align::Left,
            3.0,
        );
        fit_text(
            list,
            &fonts.semibold,
            &self.pick_what,
            panel.x + 40.0,
            panel.y + 96.0,
            28.0,
            INK,
            480.0,
            Align::Left,
        );
        text(
            list,
            &fonts.mono,
            &self.pick_size,
            panel.x + panel.w - 40.0,
            panel.y + 96.0,
            MONO_SIZE,
            INK.with_alpha(0.7),
            Align::Right,
            0.0,
        );
        let top = panel.y + 126.0;
        list.rounded_rect(
            Rect::new(panel.x + 24.0, top - 1.0, panel.w - 48.0, 1.0),
            0.0,
            WHITE.with_alpha(0.1),
        );
        list.rounded_rect(
            Rect::new(panel.x + 24.0, top + view, panel.w - 48.0, 1.0),
            0.0,
            WHITE.with_alpha(0.1),
        );
        // Every folder of every drive in one indented list: one press picks.
        list.push_clip(Rect::new(panel.x + 16.0, top, panel.w - 32.0, view));
        let scroll = self.pick_scroll.offset();
        let mut ring = Rect::new(
            panel.x + 24.0,
            top + self.pick_pos.value * PICK_ROW_H - scroll + 2.0,
            panel.w - 48.0,
            PICK_ROW_H - 4.0,
        );
        ring.x += self.layer_nudge(Layer::Picker, true);
        ring.y += self.layer_nudge(Layer::Picker, false);
        let blocked = !self.pick_rows[self.pick_focus as usize].reason.is_empty();
        list.bordered_rect(
            ring,
            RADIUS,
            (if blocked { WHITE } else { ACCENT }).with_alpha(0.16),
            2.0,
            if blocked {
                WHITE.with_alpha(0.35)
            } else {
                ACCENT
            },
        );
        for i in 0..self.pick_rows.len() {
            let row = self.pick_rows[i];
            let y = top + i as f32 * PICK_ROW_H - scroll;
            if y > top + view || y + PICK_ROW_H < top {
                continue;
            }
            let folder = self.node_2(row.node);
            let cy = y + PICK_ROW_H * 0.5;
            let x = panel.x + 44.0 + row.depth as f32 * 30.0;
            list.push_opacity(if row.reason.is_empty() { 1.0 } else { 0.36 });
            // Hairlines tie a folder to the one it sits in.
            for d in 1..=row.depth {
                list.rounded_rect(
                    Rect::new(panel.x + 56.0 + (d - 1) as f32 * 30.0, y, 1.0, PICK_ROW_H),
                    0.0,
                    WHITE.with_alpha(0.1),
                );
            }
            if row.depth == 0 {
                let volume = self.volume_of(row.node);
                let drive = &self.volumes[volume.max(0) as usize];
                draw_drive(list, drive.removable, x + 12.0, cy, 24.0, ACCENT);
                let size = format_size(drive.free_space());
                let words = format!("{} free", size);
                text(
                    list,
                    &fonts.mono,
                    &words,
                    panel.x + panel.w - 44.0,
                    cy + 7.0,
                    MONO_SIZE,
                    INK.with_alpha(0.6),
                    Align::Right,
                    0.0,
                );
            } else {
                draw_icon(list, Kind::Folder, x + 12.0, cy, 24.0);
            }
            fit_text(
                list,
                if row.depth == 0 {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                &folder.name,
                x + 38.0,
                cy + 24.0 * 0.35,
                24.0,
                INK,
                360.0,
                Align::Left,
            );
            list.pop_opacity();
        }
        list.pop_clip();
        let content = PICK_ROW_H * self.pick_rows.len() as f32;
        if content > view {
            let track = Rect::new(panel.x + panel.w - 14.0, top + 4.0, 3.0, view - 8.0);
            let size = (track.h * view / content).max(40.0);
            let at = clamp01(scroll / (content - view));
            list.rounded_rect(track, 1.5, WHITE.with_alpha(0.07));
            list.rounded_rect(
                Rect::new(track.x, track.y + (track.h - size) * at, 3.0, size),
                1.5,
                INK.with_alpha(0.4),
            );
        }
        // The foot answers the question the focus raises: why not, or what
        // will be left.
        let focused = self.pick_rows[self.pick_focus as usize];
        let foot = top + view + 48.0;
        if !focused.reason.is_empty() {
            text(
                list,
                &fonts.regular,
                focused.reason,
                panel.x + 40.0,
                foot,
                22.0,
                WARN,
                Align::Left,
                0.0,
            );
        } else {
            let to = self.volume_of(focused.node);
            let drive = &self.volumes[to.max(0) as usize];
            let mut left = drive.free_space();
            if !(self.pick_move && self.pick_from == to) {
                left -= left.min(self.pick_bytes);
            }
            let size = format_size(left);
            text(
                list,
                &fonts.regular,
                "Free afterwards",
                panel.x + 40.0,
                foot,
                22.0,
                INK.with_alpha(0.55),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.mono,
                &size,
                panel.x + panel.w - 40.0,
                foot,
                MONO_SIZE,
                INK.with_alpha(0.9),
                Align::Right,
                0.0,
            );
        }
        Self::pop_layer(list);
    }

    fn draw_progress(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let panel = Rect::new(540.0, 350.0, 840.0, 364.0);
        self.push_layer(list, Layer::Progress, panel);
        glass_panel(list, glass, panel, DIALOG_RADIUS);
        let x = panel.x + 44.0;
        let w = panel.w - 88.0;
        let progress = clamp01(self.job.elapsed / self.job.duration);
        fit_text(
            list,
            &fonts.semibold,
            &self.job.title,
            x,
            panel.y + 66.0,
            30.0,
            INK,
            w,
            Align::Left,
        );
        fit_text(
            list,
            &fonts.regular,
            &self.job.where_,
            x,
            panel.y + 102.0,
            22.0,
            INK.with_alpha(0.55),
            w,
            Align::Left,
        );
        // The file being written is the one whose bytes the bar is in.
        let count = self.job.files.len() as i32;
        let mut current: i32 = 0;
        if count > 0 {
            if self.job.total > 0 {
                let done = self.job.total as f64 * progress as f64;
                let mut sum: f64 = 0.0;
                while current < count - 1 {
                    sum += self.node_2(self.job.files[current as usize]).size as f64;
                    if sum > done {
                        break;
                    }
                    current += 1;
                }
            } else {
                current = (count - 1).min((progress * count as f32) as i32);
            }
            let words = format!("{} of {}", current + 1, count);
            let counter = text(
                list,
                &fonts.mono,
                &words,
                x + w,
                panel.y + 162.0,
                MONO_SIZE,
                INK.with_alpha(0.7),
                Align::Right,
                0.0,
            );
            let entry = self.node_2(self.job.files[current as usize]);
            draw_icon(list, entry.kind, x + 14.0, panel.y + 154.0, 28.0);
            fit_text(
                list,
                &fonts.regular,
                &entry.name,
                x + 42.0,
                panel.y + 162.0,
                24.0,
                INK,
                w - counter - 70.0,
                Align::Left,
            );
        }
        // The bar shows measured progress; a sheen runs along the filled part
        // so it reads as work in flight, not as a static meter.
        let bar = Rect::new(x, panel.y + 186.0, w, 12.0);
        list.rounded_rect(bar, 6.0, WHITE.with_alpha(0.1));
        let fill = Rect::new(bar.x, bar.y, (bar.w * progress).max(12.0), bar.h);
        list.glow(fill, 6.0, 10.0, ACCENT.with_alpha(0.3));
        list.gradient_rect_h(fill, 6.0, Color::rgb(0x3b86e8, 1.0), ACCENT);
        if !self.context.settings.get().reduced_motion && fill.w > 60.0 {
            let sheen = fill.x + self.clock * 420.0 % (fill.w + 120.0) - 60.0;
            list.push_clip(fill);
            list.gradient_rect_h(
                Rect::new(sheen, fill.y, 60.0, fill.h),
                0.0,
                WHITE.with_alpha(0.0),
                WHITE.with_alpha(0.4),
            );
            list.pop_clip();
        }
        // Rate and time left, in mono so the digits tick in place.
        let rate = self.job.total as f64 / self.job.duration as f64
            * (1.0 + 0.06 * (self.job.elapsed as f64 * 5.0).sin());
        let size = format_size(rate as u64);
        let words = format!("{}/s", size);
        text(
            list,
            &fonts.mono,
            &words,
            x,
            panel.y + 234.0,
            MONO_SIZE,
            INK.with_alpha(0.8),
            Align::Left,
            0.0,
        );
        let words = format!("{}%", (progress * 100.0) as i32);
        text(
            list,
            &fonts.mono,
            &words,
            bar.cx(),
            panel.y + 234.0,
            MONO_SIZE,
            ACCENT,
            Align::Center,
            0.0,
        );
        let left = (self.job.duration - self.job.elapsed).max(0.0).ceil() as i32;
        let words = format!("0:{:02} left", left);
        text(
            list,
            &fonts.mono,
            &words,
            x + w,
            panel.y + 234.0,
            MONO_SIZE,
            INK.with_alpha(0.8),
            Align::Right,
            0.0,
        );
        let cancel = Rect::new(panel.cx() - 110.0, panel.y + 268.0, 220.0, 56.0);
        list.glow(
            cancel,
            RADIUS + 4.0,
            12.0,
            ACCENT.with_alpha(0.14 + 0.08 * self.breath()),
        );
        list.bordered_rect(cancel, RADIUS + 4.0, ACCENT.with_alpha(0.16), 2.0, ACCENT);
        text(
            list,
            &fonts.semibold,
            "Cancel",
            cancel.cx(),
            cancel.cy() + 9.0,
            24.0,
            INK,
            Align::Center,
            0.0,
        );
        Self::pop_layer(list);
    }

    fn draw_confirm(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let panel = Rect::new(580.0, 390.0, 760.0, 300.0);
        self.push_layer(list, Layer::Confirm, panel);
        glass_panel(list, glass, panel, DIALOG_RADIUS);
        // A bin, from the same shapes as the file icons.
        let cx = panel.x + 78.0;
        let cy = panel.y + 100.0;
        list.circle(cx, cy, 34.0, DANGER.with_alpha(0.14));
        list.bordered_rect(
            Rect::new(cx - 12.0, cy - 9.0, 24.0, 26.0),
            4.0,
            CLEAR,
            2.5,
            DANGER,
        );
        list.line(cx - 17.0, cy - 13.0, cx + 17.0, cy - 13.0, 2.5, DANGER);
        list.line(cx - 5.0, cy - 18.0, cx + 5.0, cy - 18.0, 2.5, DANGER);
        list.line(cx - 4.0, cy - 2.0, cx - 4.0, cy + 10.0, 2.0, DANGER);
        list.line(cx + 4.0, cy - 2.0, cx + 4.0, cy + 10.0, 2.0, DANGER);
        let x = panel.x + 132.0;
        let w = panel.w - 132.0 - 44.0;
        text(
            list,
            &fonts.semibold,
            &self.confirm_title,
            x,
            panel.y + 74.0,
            30.0,
            INK,
            Align::Left,
            0.0,
        );
        fit_text(
            list,
            &fonts.regular,
            &self.confirm_name,
            x,
            panel.y + 114.0,
            24.0,
            INK.with_alpha(0.9),
            w,
            Align::Left,
        );
        fit_text(
            list,
            &fonts.regular,
            &self.confirm_body,
            x,
            panel.y + 150.0,
            22.0,
            INK.with_alpha(0.55),
            w,
            Align::Left,
        );
        // Two buttons, one highlight that glides between them.
        let bw = (panel.w - 88.0 - 20.0) * 0.5;
        let left = Rect::new(panel.x + 44.0, panel.y + 196.0, bw, 60.0);
        let right = Rect::new(left.x + bw + 20.0, left.y, bw, 60.0);
        let at = self.confirm_pos.value;
        let mut ring = Rect::new(left.x + (right.x - left.x) * at, left.y, bw, 60.0);
        ring.x += self.layer_nudge(Layer::Confirm, true);
        let hot = mix(ACCENT, DANGER, clamp01(at));
        list.bordered_rect(
            left,
            RADIUS + 4.0,
            WHITE.with_alpha(0.05),
            1.5,
            WHITE.with_alpha(0.16),
        );
        list.bordered_rect(
            right,
            RADIUS + 4.0,
            WHITE.with_alpha(0.05),
            1.5,
            WHITE.with_alpha(0.16),
        );
        list.glow(ring, RADIUS + 4.0, 14.0, hot.with_alpha(0.3));
        list.rounded_rect(ring, RADIUS + 4.0, hot);
        let dark = Color::rgb(0x0b1220, 1.0);
        text(
            list,
            &fonts.semibold,
            "Cancel",
            left.cx(),
            left.cy() + 9.0,
            26.0,
            if self.confirm_choice == 0 { dark } else { INK },
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "Delete",
            right.cx(),
            right.cy() + 9.0,
            26.0,
            if self.confirm_choice == 1 {
                dark
            } else {
                DANGER
            },
            Align::Center,
            0.0,
        );
        Self::pop_layer(list);
    }

    fn draw_rename(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let count = self.suggestions.len() as f32;
        let panel = Rect::new(
            560.0,
            540.0 - (236.0 + count * 52.0) * 0.5,
            800.0,
            236.0 + count * 52.0,
        );
        self.push_layer(list, Layer::Rename, panel);
        glass_panel(list, glass, panel, DIALOG_RADIUS);
        let x = panel.x + 44.0;
        let w = panel.w - 88.0;
        text(
            list,
            &fonts.semibold,
            "RENAME",
            x,
            panel.y + 54.0,
            15.0,
            ACCENT,
            Align::Left,
            3.0,
        );
        // The field: the name as far as it has been typed, then a caret.
        let field = Rect::new(x, panel.y + 76.0, w, 64.0);
        let entry = self.node_2(self.rename);
        let wanted = &self.suggestions[self.rename_choice as usize].name;
        let typed = wanted.len().min(self.typed as usize);
        list.bordered_rect(field, RADIUS, Color::rgb(0x0b0e13, 0.6), 2.0, ACCENT);
        draw_icon(list, entry.kind, field.x + 34.0, field.cy(), 30.0);
        let end = field.x
            + 64.0
            + fit_text(
                list,
                &fonts.regular,
                &wanted[..typed],
                field.x + 64.0,
                field.cy() + 9.0,
                26.0,
                INK,
                w - 100.0,
                Align::Left,
            );
        let typing = typed < wanted.len();
        if typing || self.clock % 1.0 < 0.55 || self.context.settings.get().reduced_motion {
            list.rounded_rect(
                Rect::new(end + 3.0, field.cy() - 15.0, 2.5, 30.0),
                1.0,
                ACCENT,
            );
        }
        text(
            list,
            &fonts.semibold,
            "SUGGESTIONS",
            x,
            panel.y + 184.0,
            15.0,
            INK.with_alpha(0.5),
            Align::Left,
            3.0,
        );
        let top = panel.y + 200.0;
        let mut ring = Rect::new(
            x - 12.0,
            top + self.rename_pos.value * 52.0 + 2.0,
            w + 24.0,
            48.0,
        );
        ring.y += self.layer_nudge(Layer::Rename, false);
        list.bordered_rect(ring, RADIUS, ACCENT.with_alpha(0.16), 2.0, ACCENT);
        for i in 0..self.suggestions.len() {
            let suggestion = &self.suggestions[i];
            let cy = top + (i as f32 + 0.5) * 52.0;
            let focused = i as i32 == self.rename_choice;
            text(
                list,
                &fonts.semibold,
                suggestion.label,
                x + 8.0,
                cy + 7.0,
                20.0,
                if focused {
                    ACCENT
                } else {
                    INK.with_alpha(0.55)
                },
                Align::Left,
                0.0,
            );
            fit_text(
                list,
                &fonts.regular,
                &suggestion.name,
                x + 150.0,
                cy + 8.0,
                22.0,
                INK.with_alpha(if focused { 1.0 } else { 0.75 }),
                w - 170.0,
                Align::Left,
            );
        }
        Self::pop_layer(list);
    }

    fn draw_details(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let panel = Rect::new(400.0, 296.0, 1120.0, 488.0);
        self.push_layer(list, Layer::Details, panel);
        glass_panel(list, glass, panel, DIALOG_RADIUS);
        let entry = self.node_2(self.details);
        self.draw_art(
            list,
            self.details,
            Rect::new(panel.x + 44.0, panel.y + 44.0, 480.0, 270.0),
        );
        let x = panel.x + 568.0;
        let w = panel.w - 568.0 - 44.0;
        text(
            list,
            &fonts.semibold,
            &upper(label_of(entry.kind)),
            x,
            panel.y + 66.0,
            15.0,
            tint_of(entry.kind),
            Align::Left,
            3.0,
        );
        let after = paragraph(
            list,
            &fonts.semibold,
            &entry.name,
            x,
            panel.y + 110.0,
            30.0,
            w,
            38.0,
            INK,
            2,
            Align::Left,
        );
        self.draw_facts(list, self.details, x, after - 18.0, w, true);
        // Under the picture: where the entry sits on its drive.
        let volume = self.volume_of(self.details);
        if volume >= 0 {
            let drive = &self.volumes[volume as usize];
            let share = (entry.total as f64 / drive.capacity as f64) as f32;
            let bar = Rect::new(panel.x + 44.0, panel.y + 396.0, 480.0, 8.0);
            text(
                list,
                &fonts.semibold,
                "SHARE OF THE DRIVE",
                bar.x,
                bar.y - 22.0,
                15.0,
                INK.with_alpha(0.5),
                Align::Left,
                3.0,
            );
            let words = format!("{:.2}%", share as f64 * 100.0);
            text(
                list,
                &fonts.mono,
                &words,
                bar.x + bar.w,
                bar.y - 20.0,
                MONO_SIZE,
                INK.with_alpha(0.9),
                Align::Right,
                0.0,
            );
            list.rounded_rect(bar, 4.0, WHITE.with_alpha(0.1));
            list.rounded_rect(
                Rect::new(bar.x, bar.y, (bar.w * share).max(8.0), bar.h),
                4.0,
                tint_of(entry.kind),
            );
            let words = format!("on {}", &self.node_2(drive.root).name);
            text(
                list,
                &fonts.regular,
                &words,
                bar.x,
                bar.y + 44.0,
                22.0,
                INK.with_alpha(0.55),
                Align::Left,
                0.0,
            );
        }
        Self::pop_layer(list);
    }

    /// A toast in the bottom-left corner, on the hint row's line: results are
    /// reported where the eye rests after an action, without covering the list.
    fn draw_toast(&self, list: &DrawList) {
        let t = self.toast.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let w = fonts
            .regular
            .measure(&self.toast_text, 24.0, 0.0)
            .min(600.0)
            + 76.0;
        let pill = Rect::new(MARGIN, 986.0 + 60.0 * (1.0 - t), w, 48.0);
        list.push_opacity(clamp01(t * 1.5));
        list.shadow(
            Rect::new(pill.x, pill.y + 8.0, pill.w, pill.h),
            24.0,
            24.0,
            Color::rgb(0x000000, 0.5),
        );
        list.rounded_rect(pill, 24.0, Color::rgb(0x222a36, 1.0));
        list.bordered_rect(pill, 24.0, CLEAR, 1.5, self.toast_color.with_alpha(0.6));
        list.circle(pill.x + 28.0, pill.cy(), 6.0, self.toast_color);
        fit_text(
            list,
            &fonts.regular,
            &self.toast_text,
            pill.x + 48.0,
            pill.cy() + 8.5,
            24.0,
            INK,
            600.0,
            Align::Left,
        );
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        match self.layer {
            Layer::None => {
                list.push_opacity(self.in_(8) * (1.0 - clamp01(self.dim.value * 2.0)));
                if self.zone == Zone::Rail {
                    let hints = [
                        Hint {
                            button: Button::Cross,
                            label: "Go to",
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Circle,
                            label: "Back to the list",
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
                } else if self.rows.is_empty() {
                    // Nothing to open, mark or act on: only the way out is offered.
                    let hints = [
                        Hint {
                            button: Button::Circle,
                            label: "Up",
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Dpad,
                            label: "Places",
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
                } else {
                    let marking = self.bar.target > 0.5;
                    let hints = [
                        Hint {
                            button: Button::Cross,
                            label: "Open",
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Circle,
                            label: if marking { "Clear" } else { "Up" },
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Square,
                            label: "Select",
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Triangle,
                            label: SORT_HINTS[self.sort as i32 as usize],
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::Options,
                            label: "Menu",
                            ..Hint::default()
                        },
                        Hint {
                            button: Button::L2,
                            label: "Page",
                            second: Button::R2,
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
                }
                list.pop_opacity();
            }
            Layer::Menu | Layer::Confirm => {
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
            Layer::Picker => {
                let hints = [
                    Hint {
                        button: Button::Cross,
                        label: if self.pick_move {
                            "Move here"
                        } else {
                            "Copy here"
                        },
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::L2,
                        label: "Drive",
                        second: Button::R2,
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
                    3,
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            }
            Layer::Progress => {
                let hints = [Hint {
                    button: Button::Cross,
                    label: "Cancel",
                    ..Hint::default()
                }];
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &hints,
                    1,
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            }
            Layer::Rename => {
                let hints = [
                    Hint {
                        button: Button::Dpad,
                        label: "Suggestion",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Cross,
                        label: "Rename",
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
                    3,
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            }
            Layer::Details => {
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
                    RIGHT,
                    true,
                    HintLayout::default(),
                );
            }
        }
    }
}

impl Concept for Files {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "files",
            name: "File Browser",
            tagline: "A file manager: aligned columns, folders that keep your place, visible results",
            source: "src/concepts/files.rs",
            sounds: SoundSet::Paper,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.layer = Layer::None;
        self.job.active = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        match self.layer {
            Layer::None => {
                if self.zone == Zone::Rail {
                    self.update_rail(input, feedback);
                } else {
                    self.update_list(input, feedback);
                }
            }
            Layer::Menu => {
                self.update_menu(input, feedback);
            }
            Layer::Picker => {
                self.update_picker(input, feedback);
            }
            Layer::Progress => {
                self.update_progress(input, feedback);
            }
            Layer::Confirm => {
                self.update_confirm(input, feedback);
            }
            Layer::Rename => {
                self.update_rename(input, feedback);
            }
            Layer::Details => {
                self.update_details(input, feedback);
            }
        }
        self.advance(dt, feedback);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Gradient;
        frame.backdrop.colors[0] = Color::rgb(0x191d24, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0e1014, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x21405f, 1.0);
        frame.backdrop.params[0] = 0.78;
        frame.backdrop.params[1] = 0.0;
        frame.backdrop.params[2] = 0.45;
        frame.backdrop.time = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            self.clock
        };
        // A dialog pushes the screen back: it shrinks a little and dims. The
        // menu is lighter than a dialog, so it only dims by half as much.
        let list = &frame.scene;
        let back = self.dim.value;
        list.push_transform(1.0 - 0.02 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_top(list);
        self.draw_rail(list);
        self.draw_list(list);
        self.draw_preview(list);
        self.draw_selection_bar(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x06080b, 0.5 * back),
            );
        }
        let overlay = &frame.overlay;
        let mut glass = false;
        for i in 1..LAYERS {
            glass = glass || self.fx[i as usize].value > 0.01;
        }
        if glass {
            frame.glass = true;
            if self.fx[Layer::Menu as i32 as usize].value > 0.01 {
                self.draw_menu(overlay, frame.glass_texture);
            }
            if self.fx[Layer::Picker as i32 as usize].value > 0.01 {
                self.draw_picker(overlay, frame.glass_texture);
            }
            if self.fx[Layer::Progress as i32 as usize].value > 0.01 {
                self.draw_progress(overlay, frame.glass_texture);
            }
            if self.fx[Layer::Confirm as i32 as usize].value > 0.01 {
                self.draw_confirm(overlay, frame.glass_texture);
            }
            if self.fx[Layer::Rename as i32 as usize].value > 0.01 {
                self.draw_rename(overlay, frame.glass_texture);
            }
            if self.fx[Layer::Details as i32 as usize].value > 0.01 {
                self.draw_details(overlay, frame.glass_texture);
            }
        }
        self.draw_toast(overlay);
        self.draw_hints(if self.layer == Layer::None {
            &frame.scene
        } else {
            &frame.overlay
        });
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_files(context: &Context) -> Box<dyn Concept> {
    Box::new(Files::new(context))
}
