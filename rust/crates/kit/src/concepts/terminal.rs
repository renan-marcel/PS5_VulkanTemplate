// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Phosphor": a monochrome CRT terminal.
//!
//! A text-mode interface on an old picture tube: one colour, one typeface, a
//! strict grid of 100 x 25 character cells, boxes drawn with lines. A menu of
//! commands on the left, the page of the focused command on the right. What
//! makes it feel finished is how far the conceit is carried:
//!
//!   - everything sits on the character grid: text is placed by column and
//!     row, rules run through the centres of cells like box-drawing characters,
//!     and even the controller glyphs take whole cells;
//!   - every character glows: the text is drawn twice, a soft halo first and
//!     the crisp glyphs over it, on a backdrop that is lit from the centre and
//!     under a scanline overlay; the whole picture flickers by a few percent;
//!   - the focus is an inverse-video bar that jumps from row to row, because a
//!     terminal does not ease, and the row it left keeps a fading ghost of the
//!     bar for a moment: phosphor persistence does the job a spring does in
//!     the other designs;
//!   - pages are not swapped, they are redrawn: a wipe reveals the new page
//!     row by row, each row a little brighter while it is fresh, over the
//!     afterglow of the old page;
//!   - it boots: the lines type themselves with a block cursor and quiet key
//!     sounds, and SHUTDOWN collapses the picture to a line and a dot before
//!     the boot runs again;
//!   - sounds are sparse and mechanical, placed left for the menu and right
//!     for the page, and a refused move rings the visual bell: the bar blinks.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Timer, clamp01, cubic_out, lerp, smoothstep};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, Fonts, text};
use crate::ui::glyphs::{Button, GlyphStyle, draw_button};
use crate::ui::motion::{Pulse, SpringColor, pan_for_x};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::TAU;

const COLS: i32 = 100;
const ROWS: i32 = 25;
/// the one type size on the screen
const TEXT: f32 = 28.0;
/// height of a row
const LINE: f32 = 38.0;
/// baseline below a row's top edge
const BASELINE: f32 = 28.0;
/// stroke of the box lines
const RULE: f32 = 2.0;
/// an inverse bar is this much shorter than its row
const BAR_INSET: f32 = 2.0;
/// controller glyphs: two cells wide
const GLYPH: f32 = 32.0;
const BRIGHT: f32 = 1.0;
const NORMAL: f32 = 0.8;
const DIM: f32 = 0.5;
const FAINT: f32 = 0.24;
/// strength of the glow under each glyph
const HALO: f32 = 0.2;
/// how far it spreads, in pixels
const HALO_SHIFT: f32 = 1.7;
/// backdrop: phosphor light on the glass
const GLASS_GLOW: f32 = 0.085;
const TITLE_ROW: i32 = 0;
const BOX_TOP: i32 = 2;
const BOX_BOTTOM: i32 = 22;
const STATUS_ROW: i32 = 24;
/// left box: columns 0..25
const MENU_RIGHT: i32 = 25;
/// right box: columns 27..99
const PANE_LEFT: i32 = 27;
/// row of the first command
const MENU_ROW: i32 = 4;
const MENU_STEP: i32 = 2;
/// the three-line note under the menu
const NOTE_ROW: i32 = 19;
/// first text column inside the right box
const PANE_COL: i32 = 29;
/// ... and its first text row
const PANE_ROW: i32 = 4;
const PANE_COLS: i32 = 69;
/// how long a ghost of the bar persists
const AFTERGLOW: f32 = 0.15;
/// a page is drawn one row every 22 ms
const WIPE_ROW: f32 = 0.022;
/// a new row is brighter for this long
const FRESH: f32 = 0.18;
/// the whole screen: 25 rows in 450 ms
const ENTRANCE_ROW: f32 = 0.018;
/// at most twelve key sounds a second
const TYPE_INTERVAL: f32 = 1.0 / 12.0;
const BOOT_LOGO: f32 = 0.3;
const BOOT_CHAR: f32 = 1.0 / 90.0;
const BOOT_DOT: f32 = 1.0 / 60.0;
/// before a check prints its result
const BOOT_PAUSE: f32 = 0.1;
const BOOT_LINE_GAP: f32 = 0.05;
/// the finished boot text stays this long
const BOOT_HOLD: f32 = 0.5;
const POWER_OFF: f32 = 0.7;
/// the tube stays dark before it boots again
const DARK: f32 = 0.55;
const PING: f32 = 0.9;
/// characters per second of typed details
const DETAIL_RATE: f32 = 260.0;
static TECHNIQUES: [&str; 7] = [
    "A strict 100 x 25 character grid: every glyph, rule and bar is placed in cells",
    "Phosphor glow: each line drawn as a soft halo plus crisp text, under scanlines",
    "Inverse-video focus that snaps, with an afterglow ghost instead of a spring",
    "Pages redrawn by a row-by-row wipe over the fading ghost of the old page",
    "Typed boot sequence with rate-limited key sounds; any button skips it",
    "CRT power-off: a clip rectangle collapses the picture to a line, then a dot",
    "Theme colours eased with ui::SpringColor; glyphs drawn with GlyphStyle::mono",
];
#[derive(Clone, Copy, Default)]
struct Theme {
    name: &'static str,
    colour: u32,
}

static THEMES: [Theme; 3] = [
    Theme {
        name: "GREEN",
        colour: 0x5dff9b,
    },
    Theme {
        name: "AMBER",
        colour: 0xffb648,
    },
    Theme {
        name: "ICE",
        colour: 0x9bdcff,
    },
];
const THEME_COUNT: i32 = 3;
const LIBRARY: i32 = 0;
const MESSAGES: i32 = 1;
const SYSTEM: i32 = 2;
const NETWORK: i32 = 3;
const DIAGNOSTICS: i32 = 4;
const ARCHIVE: i32 = 5;
const SHUTDOWN: i32 = 6;
const COMMANDS: i32 = 7;
#[derive(Clone, Copy, Default)]
struct CommandInfo {
    name: &'static str,
    /// shown in the prompt of the status line
    path: &'static str,
    /// the short description under the menu
    note: &'static str,
}

static COMMAND_INFO: [CommandInfo; 7] = [
    CommandInfo {
        name: "LIBRARY",
        path: "library",
        note: "Every title on the disk. Mark the ones worth keeping.",
    },
    CommandInfo {
        name: "MESSAGES",
        path: "messages",
        note: "Mail from the other machines in the lab.",
    },
    CommandInfo {
        name: "SYSTEM",
        path: "system",
        note: "Live numbers from this very program.",
    },
    CommandInfo {
        name: "NETWORK",
        path: "network",
        note: "Links, hosts and a ping to test them.",
    },
    CommandInfo {
        name: "DIAGNOSTICS",
        path: "diagnostics",
        note: "Test patterns for the picture tube.",
    },
    CommandInfo {
        name: "ARCHIVE",
        path: "archive",
        note: "Saved files, kept in a tree of folders.",
    },
    CommandInfo {
        name: "SHUTDOWN",
        path: "shutdown",
        note: "Power the display off and boot again.",
    },
];
#[derive(Clone, Copy, Default)]
struct BootLine {
    row: i32,
    label: &'static str,
    /// empty: a plain line with no check
    result: &'static str,
}

static BOOT: [BootLine; 7] = [
    BootLine {
        row: 5,
        label: "HOMEBREW UI LAB  v1.0",
        result: "",
    },
    BootLine {
        row: 7,
        label: "memory check",
        result: "16384K ok",
    },
    BootLine {
        row: 8,
        label: "video",
        result: "1920 x 1080, 60 Hz",
    },
    BootLine {
        row: 9,
        label: "controller",
        result: "connected",
    },
    BootLine {
        row: 10,
        label: "sound bank",
        result: "paper, ok",
    },
    BootLine {
        row: 11,
        label: "loading designs",
        result: "14 found",
    },
    BootLine {
        row: 12,
        label: "starting shell",
        result: "ready",
    },
];
const BOOT_LINES: i32 = 7;
const BOOT_COL: i32 = 2;
/// labels are padded with dots to this width
const BOOT_DOTS_TO: i32 = 26;
const BOOT_PROMPT_ROW: i32 = 14;
const LOGO_ROW: i32 = 1;
/// "PHOSPHOR" in a 5 x 5 pixel face; a pixel is one cell wide and half a row
/// tall, the way half-block characters double a text screen's resolution.
static LETTERS: [[u8; 5]; 5] = [
    [30, 17, 30, 16, 16],
    [17, 17, 31, 17, 17],
    [14, 17, 17, 17, 14],
    [15, 16, 14, 1, 30],
    [30, 17, 30, 18, 17],
];
static LOGO: [i32; 8] = [0, 1, 2, 3, 0, 1, 2, 4];
const LOGO_LETTERS: i32 = 8;
/// titles visible at once
const LIBRARY_ROWS: i32 = 11;
#[derive(Clone, Copy, Default)]
struct Message {
    from: &'static str,
    subject: &'static str,
    date: &'static str,
    body: &'static str,
}

static MAIL: [Message; 5] = [
    Message {
        from: "sysop",
        subject: "Welcome to the lab",
        date: "01 OCT",
        body: "This terminal is one of fourteen interface designs built on the same small kit. Nothing here can break: open every command and lean on every button.",
    },
    Message {
        from: "kiln-01",
        subject: "Firing finished",
        date: "30 SEP",
        body: "The overnight firing ended at 04:12. Peak temperature held for forty minutes. Two bowls cracked; the blue glaze came out better than anyone hoped.",
    },
    Message {
        from: "relay",
        subject: "Night shift roster",
        date: "29 SEP",
        body: "The harbor relay needs one more runner for the midnight leg. Bring a lamp and comfortable shoes. Tea is provided at the second beacon.",
    },
    Message {
        from: "orbit",
        subject: "Rain schedule changed",
        date: "27 SEP",
        body: "The garden moon now spins four percent faster. Expect light rain on the terraces every ninth hour until further notice.",
    },
    Message {
        from: "lighthouse",
        subject: "Re: the radio",
        date: "24 SEP",
        body: "It answered again last night, on the old frequency. I wrote down what it said. Come and read it before the tide turns.",
    },
];
const MESSAGE_COUNT: i32 = 5;
#[derive(Clone, Copy, Default)]
struct Host {
    name: &'static str,
    address: &'static str,
    /// 0: the host never answers
    reply_ms: i32,
}

static HOSTS: [Host; 4] = [
    Host {
        name: "gateway",
        address: "10.0.4.1",
        reply_ms: 3,
    },
    Host {
        name: "archive",
        address: "10.0.4.7",
        reply_ms: 11,
    },
    Host {
        name: "relay",
        address: "10.0.4.19",
        reply_ms: 27,
    },
    Host {
        name: "lighthouse",
        address: "10.0.4.250",
        reply_ms: 0,
    },
];
const HOST_COUNT: i32 = 4;
const HOST_ROW: i32 = 6;
#[derive(Clone, Copy, Default)]
struct Node {
    depth: i32,
    folder: bool,
    name: &'static str,
    size: &'static str,
    date: &'static str,
}

static NODES: [Node; 13] = [
    Node {
        depth: 0,
        folder: true,
        name: "saves",
        size: "",
        date: "",
    },
    Node {
        depth: 1,
        folder: false,
        name: "tidewater.sav",
        size: "412K",
        date: "28 SEP",
    },
    Node {
        depth: 1,
        folder: false,
        name: "ember-and-ash.sav",
        size: "1.2M",
        date: "30 SEP",
    },
    Node {
        depth: 1,
        folder: false,
        name: "kiln.sav",
        size: "96K",
        date: "12 AUG",
    },
    Node {
        depth: 0,
        folder: true,
        name: "captures",
        size: "",
        date: "",
    },
    Node {
        depth: 1,
        folder: true,
        name: "2026-09",
        size: "",
        date: "",
    },
    Node {
        depth: 2,
        folder: false,
        name: "harbor-0001.img",
        size: "2.4M",
        date: "19 SEP",
    },
    Node {
        depth: 2,
        folder: false,
        name: "harbor-0002.img",
        size: "2.6M",
        date: "19 SEP",
    },
    Node {
        depth: 1,
        folder: false,
        name: "index.txt",
        size: "2K",
        date: "19 SEP",
    },
    Node {
        depth: 0,
        folder: true,
        name: "logs",
        size: "",
        date: "",
    },
    Node {
        depth: 1,
        folder: false,
        name: "boot.log",
        size: "8K",
        date: "01 OCT",
    },
    Node {
        depth: 1,
        folder: false,
        name: "tour.log",
        size: "31K",
        date: "01 OCT",
    },
    Node {
        depth: 0,
        folder: false,
        name: "readme.txt",
        size: "1K",
        date: "02 JAN",
    },
];
const NODE_COUNT: i32 = 13;
/// frames shown by the SYSTEM graph
static WINDOWS: [i32; 3] = [60, 120, 240];
const MAX_FREQUENCY: i32 = 8;
static TOUR: [TourStep; 24] = [
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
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
        wait: 0.25,
        press: action_bit(Action::Confirm),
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
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "library",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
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
        press: action_bit(Action::West),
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
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "diagnostics",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: 0,
        nav: Direction::Down,
        capture: "archive",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "shutdown",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.22,
        press: 0,
        nav: Direction::None,
        capture: "poweroff",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.8,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
];
/// Number of character cells a UTF-8 string takes.
fn cells(text: &str) -> i32 {
    let mut count: i32 = 0;
    for c in text.bytes() {
        if c as i32 & 0xc0 != 0x80 {
            count += 1;
        }
    }
    count
}

/// The first `count` characters of a UTF-8 string.
fn prefix(text: &str, mut count: i32) -> &str {
    let mut end: usize = 0;
    while end < text.len() && count > 0 {
        end += 1;
        while end < text.len() && text.as_bytes()[end] as i32 & 0xc0 == 0x80 {
            end += 1;
        }
        count -= 1;
    }
    &text[..end]
}

/// Breaks plain text into lines of at most `width` characters at spaces. On a
/// character grid wrapping is counting, not measuring. Returns the line count.
fn wrap_cells<'a>(mut text: &'a str, width: i32, lines: &mut [&'a str], capacity: i32) -> i32 {
    let mut count: i32 = 0;
    while !text.is_empty() && count < capacity {
        if text.len() as i32 <= width {
            lines[({
                let before = count;
                count += 1;
                before
            }) as usize] = text;
            break;
        }
        let space = text.as_bytes()[..=width as usize]
            .iter()
            .rposition(|&c| c == b' ');
        let cut = space.filter(|&at| at > 0).unwrap_or(width as usize);
        lines[({
            let before = count;
            count += 1;
            before
        }) as usize] = &text[..cut];
        text = text[cut..].trim_start_matches(' ');
    }
    count
}

/// The picture tube: draws in one colour on the character grid. Columns and
/// rows are floats so that rules can run through the centres of cells
/// (column 3.5 is the middle of cell 3), the way box-drawing characters do.
struct Screen<'a> {
    list: &'a DrawList,
    font: &'a FontRef,
    /// width of a character
    cell: f32,
    /// x of column 0
    left: f32,
    /// y of row 0
    top: f32,
    /// the phosphor colour
    ink: Color,
    /// the unlit glass, for inverse video
    dark: Color,
}

impl<'a> Screen<'a> {
    fn x(&self, col: f32) -> f32 {
        self.left + col * self.cell
    }

    fn y(&self, row: f32) -> f32 {
        self.top + row * LINE
    }

    /// Glowing text. The halo is the same line drawn twice at low alpha, a
    /// little to the left and to the right: an electron beam smears along its
    /// scan direction. Two extra glyph runs are far cheaper than a blur pass.
    fn text(&self, col: f32, row: f32, value: &str, level: f32) {
        if level <= 0.01 || value.is_empty() {
            return;
        }
        let px = self.x(col);
        let baseline = self.y(row) + BASELINE;
        let halo = self.ink.with_alpha(level * HALO);
        text(
            self.list,
            self.font,
            value,
            px - HALO_SHIFT,
            baseline,
            TEXT,
            halo,
            Align::Left,
            0.0,
        );
        text(
            self.list,
            self.font,
            value,
            px + HALO_SHIFT,
            baseline,
            TEXT,
            halo,
            Align::Left,
            0.0,
        );
        text(
            self.list,
            self.font,
            value,
            px,
            baseline,
            TEXT,
            self.ink.with_alpha(level),
            Align::Left,
            0.0,
        );
    }

    /// The last character lands in column `col_end`.
    fn text_right(&self, col_end: f32, row: f32, value: &str, level: f32) {
        self.text(col_end + 1.0 - cells(value) as f32, row, value, level);
    }

    /// Text on an inverse bar: unlit glass, so no halo.
    fn inverse(&self, col: f32, row: f32, value: &str) {
        text(
            self.list,
            self.font,
            value,
            self.x(col),
            self.y(row) + BASELINE,
            TEXT,
            self.dark,
            Align::Left,
            0.0,
        );
    }

    fn span(&self, col: f32, row: f32, cols: f32) -> Rect {
        Rect::new(
            self.x(col),
            self.y(row) + BAR_INSET,
            cols * self.cell,
            LINE - 2.0 * BAR_INSET,
        )
    }

    /// A lit block of cells: the focus bar, its ghost, a cursor.
    fn bar(&self, r: Rect, level: f32) {
        if level <= 0.01 {
            return;
        }
        self.list
            .glow(r, 2.0, 14.0, self.ink.with_alpha(0.3 * level));
        self.list.rounded_rect(r, 0.0, self.ink.with_alpha(level));
    }

    fn rule(&self, x1: f32, y1: f32, x2: f32, y2: f32, level: f32) {
        if level > 0.7 {
            self.list.line(
                x1,
                y1,
                x2,
                y2,
                RULE + 5.0,
                self.ink.with_alpha(0.12 * level),
            );
        }
        self.list
            .line(x1, y1, x2, y2, RULE, self.ink.with_alpha(level));
    }

    fn hline(&self, row: f32, col1: f32, col2: f32, level: f32) {
        self.rule(self.x(col1), self.y(row), self.x(col2), self.y(row), level);
    }

    fn vline(&self, col: f32, row1: f32, row2: f32, level: f32) {
        self.rule(self.x(col), self.y(row1), self.x(col), self.y(row2), level);
    }
}

/// The right box while one page is being drawn. Columns and rows are relative
/// to its text area. It knows how far the wipe has come and which row, if any,
/// lies under the inverse bar.
#[derive(Clone, Copy)]
struct Pane<'a> {
    s: &'a Screen<'a>,
    /// seconds since the page started to draw
    age: f32,
    /// reduced motion: the page fades in as a whole
    reduced: bool,
    inverse_row: i32,
}

impl<'a> Pane<'a> {
    /// Brightness factor of a row: 0 before the wipe reaches it, above 1
    /// while its phosphor is fresh, then 1.
    fn gain(&self, row: i32) -> f32 {
        if self.reduced {
            return clamp01(self.age / 0.15);
        }
        let since = self.age - row as f32 * WIPE_ROW;
        if since < 0.0 {
            return 0.0;
        }
        1.0 + 0.3 * (1.0 - clamp01(since / FRESH))
    }

    fn ink(&self, row: i32, level: f32) -> Color {
        if row == self.inverse_row {
            return self.s.dark.with_alpha(level);
        }
        self.s.ink.with_alpha((level * self.gain(row)).min(1.0))
    }

    fn text(&self, col: i32, row: i32, value: &str, level: f32) {
        if row == self.inverse_row {
            self.s
                .inverse((PANE_COL + col) as f32, (PANE_ROW + row) as f32, value);
        } else {
            self.s.text(
                (PANE_COL + col) as f32,
                (PANE_ROW + row) as f32,
                value,
                (level * self.gain(row)).min(1.0),
            );
        }
    }

    fn right(&self, col_end: i32, row: i32, value: &str, level: f32) {
        self.text(col_end + 1 - cells(value), row, value, level);
    }

    fn rule(&self, row: i32, level: f32) {
        let visible = self.gain(row).min(1.0);
        if visible > 0.01 {
            self.s.hline(
                (PANE_ROW + row) as f32 + 0.5,
                PANE_COL as f32,
                (PANE_COL + PANE_COLS) as f32,
                level * visible,
            );
        }
    }

    fn x(&self, col: f32) -> f32 {
        self.s.x(PANE_COL as f32 + col)
    }

    fn y(&self, row: f32) -> f32 {
        self.s.y(PANE_ROW as f32 + row)
    }

    /// Shapes that span several rows (graphs, the scope) are revealed by the
    /// same wipe through a clip rectangle that grows a row at a time.
    fn begin_graphics(&self, row1: i32, row2: i32) -> bool {
        let mut rows = row2 - row1 + 1;
        let mut alpha: f32 = 1.0;
        if self.reduced {
            alpha = clamp01(self.age / 0.15);
        } else {
            rows = rows.min((self.age / WIPE_ROW) as i32 + 1 - row1);
        }
        if rows <= 0 || alpha <= 0.01 {
            return false;
        }
        self.s.list.push_clip(Rect::new(
            self.x(-1.5),
            self.y(row1 as f32),
            (PANE_COLS + 3) as f32 * self.s.cell,
            rows as f32 * LINE,
        ));
        self.s.list.push_opacity(alpha);
        true
    }

    fn end_graphics(&self) {
        self.s.list.pop_opacity();
        self.s.list.pop_clip();
    }
}

/// Phosphor persistence: where the bar was, fading.
#[derive(Clone, Copy)]
struct Afterglow {
    rect: Rect,
    age: f32,
}

impl Afterglow {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        rect: Rect::DEFAULT,
        age: 1.0,
    };
}

impl Default for Afterglow {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Afterglow {
    fn leave(&mut self, r: Rect) {
        self.rect = r;
        self.age = 0.0;
    }

    fn level(&self) -> f32 {
        let t = 1.0 - clamp01(self.age / AFTERGLOW);
        0.5 * t * t
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum TerminalMode {
    #[default]
    Boot,
    Main,
    PowerOff,
    Dark,
}

/// What the boot text shows at a given moment: every line before `line`
/// is complete, and `line` itself has this much of its label, its dots
/// and its result.
#[derive(Clone, Copy, Default)]
struct TerminalBootState {
    line: i32,
    label: i32,
    dots: i32,
    result: bool,
    done: bool,
}

struct Terminal {
    context: Context,
    /// every face is the terminal's: glyph lettering stays in character
    mono_fonts: Fonts,
    cell: f32,
    left: f32,
    top: f32,
    mode: TerminalMode,
    /// seconds in the current mode: boot text, entrance
    age: f32,
    /// free-running: cursor blink, flicker, uptime
    clock: f32,
    /// how much boot text had been typed last frame
    boot_key: i32,
    type_cooldown: f32,
    /// what the boot showed when it ended (its afterglow)
    boot_exit_age: f32,
    theme: i32,
    phosphor: SpringColor,
    /// the command under the bar
    focus: i32,
    /// the right pane has the input
    opened: bool,
    /// the page that is fading away
    previous: i32,
    /// drives the wipe of the page
    pane_age: f32,
    /// seconds since the page changed
    page_ghost: f32,
    /// drives the typed paragraphs
    detail_age: f32,
    prompt_age: f32,
    menu_ghost: Afterglow,
    pane_ghost: Afterglow,
    bell: Pulse,
    cursor: [i32; 7],
    library_top: i32,
    marked: Vec<bool>,
    flagged: [bool; 5],
    expanded: [bool; 13],
    tagged: [bool; 13],
    ping_host: i32,
    ping_age: f32,
    /// 0 not asked, 1 answered, 2 no reply
    ping_result: [i32; 4],
    window: i32,
    frequency: i32,
    hold: bool,
    scope_time: f32,
    /// 0 yes, 1 no
    answer: i32,
    power: Timer,
}

impl Terminal {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            mono_fonts: Fonts {
                regular: context.fonts.mono.clone(),
                semibold: context.fonts.mono.clone(),
                display: context.fonts.mono.clone(),
                mono: context.fonts.mono.clone(),
                pixel: context.fonts.mono.clone(),
                hand: context.fonts.mono.clone(),
            },
            cell: 16.0,
            left: 96.0,
            top: 65.0,
            mode: TerminalMode::Boot,
            age: 0.0,
            clock: 0.0,
            boot_key: 0,
            type_cooldown: 0.0,
            boot_exit_age: -1.0,
            theme: 0,
            phosphor: SpringColor::default(),
            focus: 0,
            opened: false,
            previous: 0,
            pane_age: 0.0,
            page_ghost: 1.0,
            detail_age: 0.0,
            prompt_age: 0.0,
            menu_ghost: Afterglow::default(),
            pane_ghost: Afterglow::default(),
            bell: Pulse::default(),
            cursor: [0; 7],
            library_top: 0,
            marked: Vec::new(),
            flagged: [false; 5],
            expanded: [false; 13],
            tagged: [false; 13],
            ping_host: -1,
            ping_age: 0.0,
            ping_result: [0; 4],
            window: 1,
            frequency: 3,
            hold: false,
            scope_time: 0.0,
            answer: 1,
            power: Timer::default(),
        };
        // The grid is derived from the font: one cell is the advance of a
        // glyph, and the 100 columns are centred on the canvas.
        this.cell = context.fonts.mono.measure("M", TEXT, 0.0);
        this.left = (VIRTUAL_WIDTH - COLS as f32 * this.cell) * 0.5;
        this.top = (VIRTUAL_HEIGHT - ROWS as f32 * LINE) * 0.5;
        this.marked = vec![false; context.catalog.size()];
        this.phosphor.snap(Color::rgb(THEMES[0].colour, 1.0));
        for i in 0..NODE_COUNT {
            this.expanded[i as usize] = i != 9;
        } // the logs folder starts closed
        this.flagged[4] = true;
        this.flagged[0] = true;
        this
    }

    fn boot_dots(line: &BootLine) -> i32 {
        if line.result.is_empty() {
            return 0;
        }
        BOOT_DOTS_TO - line.label.len() as i32 - 1
    }

    fn boot_state(mut t: f32) -> TerminalBootState {
        t -= BOOT_LOGO;
        for i in 0..BOOT_LINES {
            let mut state = TerminalBootState {
                line: i,
                ..TerminalBootState::default()
            };
            let length = BOOT[i as usize].label.len() as i32;
            let dots = Self::boot_dots(&BOOT[i as usize]);
            if t < length as f32 * BOOT_CHAR {
                state.label = ((t / BOOT_CHAR) as i32).max(0);
                return state;
            }
            state.label = length;
            t -= length as f32 * BOOT_CHAR;
            if dots > 0 {
                if t < dots as f32 * BOOT_DOT {
                    state.dots = (t / BOOT_DOT) as i32;
                    return state;
                }
                state.dots = dots;
                t -= dots as f32 * BOOT_DOT;
                if t < BOOT_PAUSE {
                    return state;
                }
                state.result = true;
                t -= BOOT_PAUSE;
            }
            if t < BOOT_LINE_GAP {
                return state;
            }
            t -= BOOT_LINE_GAP;
        }
        TerminalBootState {
            line: BOOT_LINES,
            done: true,
            ..TerminalBootState::default()
        }
    }

    fn boot_duration() -> f32 {
        let mut total = BOOT_LOGO;
        for line in &BOOT {
            total += line.label.len() as f32 * BOOT_CHAR + BOOT_LINE_GAP;
            if Self::boot_dots(line) > 0 {
                total += Self::boot_dots(line) as f32 * BOOT_DOT + BOOT_PAUSE;
            }
        }
        total
    }

    fn start_boot(&mut self) {
        self.mode = TerminalMode::Boot;
        self.age = 0.0;
        self.boot_key = 0;
        self.type_cooldown = 0.0;
    }

    fn start_main(&mut self) {
        self.boot_exit_age = self.age;
        self.mode = TerminalMode::Main;
        self.age = 0.0;
        self.pane_age = 0.0;
        self.detail_age = 0.0;
        self.previous = self.focus;
        self.pane_ghost.age = 1.0;
        self.menu_ghost.age = 1.0;
    }

    /// How bright the tube is as a whole: it warms up when the boot starts
    /// and dies with the power-off.
    fn tube_power(&self) -> f32 {
        let reduced = self.context.settings.get().reduced_motion;
        match self.mode {
            TerminalMode::Boot => {
                if reduced {
                    1.0
                } else {
                    0.25 + 0.75 * smoothstep(self.age / 0.6)
                }
            }
            TerminalMode::Main => 1.0,
            TerminalMode::PowerOff => 1.0 - smoothstep(self.power.progress() * 2.0),
            TerminalMode::Dark => 0.0,
        }
    }

    fn cell_span(&self, col: f32, row: f32, cols: f32) -> Rect {
        Rect::new(
            self.left + col * self.cell,
            self.top + row * LINE + BAR_INSET,
            cols * self.cell,
            LINE - 2.0 * BAR_INSET,
        )
    }

    fn menu_bar(&self, index: i32) -> Rect {
        self.cell_span(
            1.0,
            (MENU_ROW + index * MENU_STEP) as f32,
            (MENU_RIGHT - 1) as f32,
        )
    }

    fn has_rows(page: i32) -> bool {
        page == LIBRARY || page == MESSAGES || page == NETWORK || page == ARCHIVE
    }

    /// The pane row under the cursor of a page that has one.
    fn cursor_row(&self, page: i32) -> i32 {
        match page {
            LIBRARY => 2 + self.cursor[page as usize] - self.library_top,
            MESSAGES => 2 + self.cursor[page as usize],
            NETWORK => HOST_ROW + self.cursor[page as usize],
            _ => 1 + self.cursor[page as usize],
        }
    }

    fn pane_bar(&self, page: i32) -> Rect {
        self.cell_span(
            (PANE_LEFT + 1) as f32,
            (PANE_ROW + self.cursor_row(page)) as f32,
            (COLS - PANE_LEFT - 2) as f32,
        )
    }

    /// YES and NO of the shutdown prompt.
    fn answer_bar(&self, answer: i32) -> Rect {
        self.cell_span(
            (PANE_COL + (if answer == 0 { 2 } else { 10 })) as f32,
            (PANE_ROW + 8) as f32,
            if answer == 0 { 5.0 } else { 4.0 },
        )
    }

    fn menu_pan(&self) -> f32 {
        pan_for_x(self.left + 13.0 * self.cell)
    }

    fn pane_pan(&self) -> f32 {
        pan_for_x(self.left + 63.0 * self.cell)
    }

    fn visible_nodes(&self, out: &mut [i32]) -> i32 {
        let mut count: i32 = 0;
        let mut closed_depth: i32 = 99; // nodes deeper than this are inside a closed folder
        for i in 0..NODE_COUNT {
            if NODES[i as usize].depth > closed_depth {
                continue;
            }
            closed_depth = 99;
            out[({
                let before = count;
                count += 1;
                before
            }) as usize] = i;
            if NODES[i as usize].folder && !self.expanded[i as usize] {
                closed_depth = NODES[i as usize].depth;
            }
        }
        count
    }

    /// The visual bell. A terminal cannot nudge its cursor sideways, so a
    /// refused move blinks the bar twice instead.
    fn bar_lit(&self) -> bool {
        if self.context.settings.get().reduced_motion {
            return true;
        }
        let v = self.bell.value;
        !(v > 0.6 || v > 0.2 && v < 0.36)
    }

    fn cursor_lit(&self) -> bool {
        self.context.settings.get().reduced_motion || self.clock % 1.06 < 0.6
    }

    fn refuse(&mut self, feedback: &mut Feedback) {
        feedback.play(
            Cue::Error,
            1.0,
            if self.opened {
                self.pane_pan()
            } else {
                self.menu_pan()
            },
            0.6,
        );
        feedback.rumble(0.25, 0.05);
        self.bell.trigger(1.0);
    }

    fn update_boot(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        if input.pressed != 0 || input.nav != Direction::None {
            feedback.play(Cue::Select, 1.0, 0.0, 0.8);
            self.start_main();
            return;
        }
        let state = Self::boot_state(self.age);
        if !reduced {
            // One key sound per burst of characters, not per character: the
            // cool-down keeps it to twelve a second however fast the text runs.
            let key = state.line * 256 + state.label + state.dots;
            if key > self.boot_key && !state.done && self.type_cooldown <= 0.0 {
                let dots = state.dots > 0;
                feedback.play(
                    Cue::Type,
                    if dots { 0.86 } else { 1.0 },
                    pan_for_x(self.left + (BOOT_COL + state.label + state.dots) as f32 * self.cell),
                    0.45,
                );
                self.type_cooldown = TYPE_INTERVAL;
            }
            self.boot_key = key;
        }
        let length = if reduced {
            0.9
        } else {
            Self::boot_duration() + BOOT_HOLD
        };
        if self.age >= length {
            self.start_main();
        }
    }

    fn update_menu(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        'done1: {
            match input.nav {
                Direction::Up | Direction::Down => {
                    let next = self.focus + (if input.nav == Direction::Down { 1 } else { -1 });
                    if !(0..COMMANDS).contains(&next) {
                        if !input.nav_repeat {
                            self.refuse(feedback);
                        }
                        break 'done1;
                    }
                    // The bar jumps; what eases is the light it leaves behind.
                    self.menu_ghost.leave(self.menu_bar(self.focus));
                    self.previous = self.focus;
                    self.focus = next;
                    self.pane_age = 0.0;
                    self.page_ghost = 0.0;
                    self.detail_age = 0.0;
                    // Lower rows sound lower; the menu sits left of centre.
                    feedback.play(
                        Cue::Tick,
                        1.09 - 0.03 * self.focus as f32,
                        self.menu_pan(),
                        1.0,
                    );
                }
                Direction::Right => {
                    self.open_pane(feedback);
                    return;
                }
                Direction::Left => {
                    if !input.nav_repeat {
                        self.refuse(feedback);
                    }
                }
                Direction::None => {}
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.open_pane(feedback);
        } else if input.is_pressed(Action::Back) {
            self.refuse(feedback);
        } // nothing above the menu
    }

    fn open_pane(&mut self, feedback: &mut Feedback) {
        self.opened = true;
        self.pane_ghost.age = 1.0;
        self.detail_age = 0.0;
        if self.focus == SHUTDOWN {
            self.answer = 1; // the safe answer
            self.prompt_age = 0.0;
            feedback.play(Cue::ModalOpen, 1.0, self.pane_pan(), 1.0);
        } else {
            feedback.play(Cue::Select, 1.0, self.pane_pan(), 1.0);
        }
    }

    fn close_pane(&mut self, feedback: &mut Feedback, cue: Cue) {
        self.opened = false;
        self.pane_ghost.age = 1.0;
        feedback.play(cue, 1.0, self.menu_pan(), 1.0);
    }

    /// Up and down on a page with a row cursor.
    fn move_rows(&mut self, input: &InputFrame, feedback: &mut Feedback, count: i32) {
        if input.nav != Direction::Up && input.nav != Direction::Down {
            return;
        }
        let next =
            self.cursor[self.focus as usize] + (if input.nav == Direction::Down { 1 } else { -1 });
        if next < 0 || next >= count {
            if !input.nav_repeat {
                self.refuse(feedback);
            }
            return;
        }
        let before = self.pane_bar(self.focus);
        self.cursor[self.focus as usize] = next;
        if self.focus == LIBRARY {
            // The list scrolls a whole row at a time, keeping one title of
            // context beyond the cursor.
            if next < self.library_top + 1 {
                self.library_top = (next - 1).max(0);
            }
            if next > self.library_top + LIBRARY_ROWS - 2 {
                self.library_top = (count - LIBRARY_ROWS).min(next - (LIBRARY_ROWS - 2));
            }
            self.library_top = self.library_top.max(0);
        }
        let after = self.pane_bar(self.focus);
        if after.y != before.y {
            self.pane_ghost.leave(before);
        }
        self.detail_age = 0.0;
        feedback.play(
            Cue::Tick,
            (1.1 - 0.018 * self.cursor_row(self.focus) as f32).max(0.8),
            self.pane_pan(),
            1.0,
        );
    }

    /// Up and down on a page that changes a value instead of moving a cursor.
    fn step_value(
        &mut self,
        input: &InputFrame,
        feedback: &mut Feedback,
        value: &mut i32,
        low: i32,
        high: i32,
    ) {
        if input.nav != Direction::Up && input.nav != Direction::Down {
            return;
        }
        let next = *value + (if input.nav == Direction::Up { 1 } else { -1 });
        if next < low || next > high {
            if !input.nav_repeat {
                self.refuse(feedback);
            }
            return;
        }
        *value = next;
        feedback.play(
            Cue::Slider,
            0.85 + 0.5 * (next - low) as f32 / (high - low) as f32,
            self.pane_pan(),
            1.0,
        );
    }

    fn toggle_flag(&mut self, now: bool, feedback: &mut Feedback) {
        feedback.play(
            if now { Cue::Mark } else { Cue::Erase },
            1.0,
            self.pane_pan(),
            1.0,
        );
    }

    fn update_pane(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let prompt = self.focus == SHUTDOWN;
        if input.is_pressed(Action::Back) || !prompt && input.nav == Direction::Left {
            self.close_pane(feedback, if prompt { Cue::ModalClose } else { Cue::Back });
            return;
        }
        if !prompt && input.nav == Direction::Right && !input.nav_repeat {
            self.refuse(feedback);
        }
        let confirm = input.is_pressed(Action::Confirm);
        match self.focus {
            LIBRARY => {
                self.move_rows(input, feedback, self.context.catalog.size() as i32);
                if confirm {
                    let index = self.cursor[LIBRARY as usize] as usize;
                    self.marked[index] = !self.marked[index];
                    self.toggle_flag(self.marked[index], feedback);
                }
            }
            MESSAGES => {
                self.move_rows(input, feedback, MESSAGE_COUNT);
                if confirm {
                    let flag = &mut self.flagged[self.cursor[MESSAGES as usize] as usize];
                    *flag = !*flag;
                    let now = *flag;
                    self.toggle_flag(now, feedback);
                }
            }
            SYSTEM => {
                let mut value = self.window;
                self.step_value(input, feedback, &mut value, 0, 2);
                self.window = value;
                if confirm {
                    self.refuse(feedback);
                }
            }
            NETWORK => {
                self.move_rows(input, feedback, HOST_COUNT);
                if confirm {
                    self.ping_host = self.cursor[NETWORK as usize];
                    self.ping_age = 0.0;
                    self.ping_result[self.ping_host as usize] = 0;
                    feedback.play(Cue::Select, 1.0, self.pane_pan(), 1.0);
                }
            }
            DIAGNOSTICS => {
                let mut value = self.frequency;
                self.step_value(input, feedback, &mut value, 1, MAX_FREQUENCY);
                self.frequency = value;
                if confirm {
                    self.hold = !self.hold;
                    feedback.play(
                        Cue::Toggle,
                        if self.hold { 0.92 } else { 1.0 },
                        self.pane_pan(),
                        1.0,
                    );
                }
            }
            ARCHIVE => {
                let mut nodes: [i32; 13] = [0; 13];
                let count = self.visible_nodes(&mut nodes);
                self.cursor[ARCHIVE as usize] = self.cursor[ARCHIVE as usize].min(count - 1);
                self.move_rows(input, feedback, count);
                if confirm {
                    let node = nodes[self.cursor[ARCHIVE as usize] as usize];
                    if NODES[node as usize].folder {
                        self.expanded[node as usize] = !self.expanded[node as usize];
                        feedback.play(
                            Cue::Flip,
                            if self.expanded[node as usize] {
                                1.0
                            } else {
                                0.9
                            },
                            self.pane_pan(),
                            1.0,
                        );
                    } else {
                        self.tagged[node as usize] = !self.tagged[node as usize];
                        self.toggle_flag(self.tagged[node as usize], feedback);
                    }
                }
            }
            _ => {
                if input.nav == Direction::Left || input.nav == Direction::Right {
                    let next = if input.nav == Direction::Left { 0 } else { 1 };
                    if next != self.answer {
                        self.pane_ghost.leave(self.answer_bar(self.answer));
                        self.answer = next;
                        feedback.play(
                            Cue::Tick,
                            if next == 0 { 0.94 } else { 1.0 },
                            self.pane_pan(),
                            1.0,
                        );
                    } else if !input.nav_repeat {
                        self.refuse(feedback);
                    }
                } else if input.nav != Direction::None && !input.nav_repeat {
                    self.refuse(feedback);
                }
                if confirm && self.answer == 0 {
                    // One low thud for the relay, and the picture collapses.
                    self.opened = false;
                    self.mode = TerminalMode::PowerOff;
                    self.power
                        .start(if self.context.settings.get().reduced_motion {
                            0.3
                        } else {
                            POWER_OFF
                        });
                    feedback.play(Cue::Drop, 0.78, 0.0, 1.0);
                    feedback.rumble(0.5, 0.12);
                } else if confirm {
                    self.close_pane(feedback, Cue::ModalClose);
                }
            }
        }
    }

    fn draw_boot(&self, s: &Screen<'_>, age: f32, cursor: bool) {
        let reduced = self.context.settings.get().reduced_motion;
        // The banner appears a pixel row at a time. Each run of lit pixels is
        // one rectangle, and the rows keep a hairline between them so the
        // letters look scanned rather than printed.
        let logo_rows = if reduced {
            5
        } else {
            ((age / BOOT_LOGO * 5.0) as i32 + 1).clamp(0, 5)
        };
        let pixel = LINE * 0.5;
        s.list.glow(
            Rect::new(
                s.x(BOOT_COL as f32),
                s.y(LOGO_ROW as f32),
                47.0 * s.cell,
                logo_rows as f32 * pixel,
            ),
            4.0,
            26.0,
            s.ink.with_alpha(0.07),
        );
        for row in 0..logo_rows {
            for letter in 0..LOGO_LETTERS {
                let bits = LETTERS[LOGO[letter as usize] as usize][row as usize];
                {
                    let mut col: i32 = 0;
                    while col < 5 {
                        'next1: {
                            if bits as i32 >> (4 - col) & 1 == 0 {
                                break 'next1;
                            }
                            let mut run: i32 = 1;
                            while col + run < 5 && bits as i32 >> (4 - col - run) & 1 != 0 {
                                run += 1;
                            }
                            s.list.rounded_rect(
                                Rect::new(
                                    s.x((BOOT_COL + letter * 6 + col) as f32),
                                    s.y(LOGO_ROW as f32) + row as f32 * pixel,
                                    run as f32 * s.cell,
                                    pixel - 3.0,
                                ),
                                0.0,
                                s.ink,
                            );
                            col += run;
                        }
                        col += 1;
                    }
                }
            }
        }
        let mut state = Self::boot_state(age);
        if reduced {
            state = TerminalBootState::default();
            state.line = BOOT_LINES;
            state.done = true;
        }
        const DOTS: &str = "..............................";
        let mut cursor_col = (BOOT_COL + 2) as f32;
        let mut cursor_row = BOOT_PROMPT_ROW as f32;
        {
            let mut i: i32 = 0;
            while i < BOOT_LINES && i <= state.line {
                let line = &BOOT[i as usize];
                let complete = i < state.line;
                let length = line.label.len() as i32;
                let label = if complete { length } else { state.label };
                let dots = if complete {
                    Self::boot_dots(line)
                } else {
                    state.dots
                };
                let result = !line.result.is_empty() && (complete || state.result);
                let row = line.row as f32;
                s.text(
                    BOOT_COL as f32,
                    row,
                    prefix(line.label, label),
                    if i == 0 { BRIGHT } else { NORMAL },
                );
                s.text(
                    (BOOT_COL + length + 1) as f32,
                    row,
                    &DOTS[..dots as usize],
                    DIM,
                );
                if result {
                    s.text(
                        (BOOT_COL + BOOT_DOTS_TO + 1) as f32,
                        row,
                        line.result,
                        BRIGHT,
                    );
                }
                if !complete {
                    cursor_row = row;
                    cursor_col = (BOOT_COL + label) as f32;
                    if dots > 0 || label == length && Self::boot_dots(line) > 0 {
                        cursor_col = (BOOT_COL + length + 1 + dots) as f32;
                    }
                    if result {
                        cursor_col = (BOOT_COL + BOOT_DOTS_TO + 2 + cells(line.result)) as f32;
                    }
                }
                i += 1;
            }
        }
        if state.done {
            s.text(BOOT_COL as f32, BOOT_PROMPT_ROW as f32, ">", BRIGHT);
        }
        if cursor && self.cursor_lit() {
            s.bar(s.span(cursor_col, cursor_row, 1.0), 1.0);
        }
    }

    fn draw_main_entering(&self, s: &Screen<'_>) {
        let reduced = self.context.settings.get().reduced_motion;
        // The screen is painted from the top, a row at a time, like a slow
        // terminal receiving a page. A clip rectangle that grows in whole
        // rows does it for every shape at once.
        let rows = (self.age / ENTRANCE_ROW) as i32 + 1;
        let entering = !reduced && rows < ROWS;
        if entering {
            s.list
                .push_clip(Rect::new(0.0, 0.0, VIRTUAL_WIDTH, s.y(rows as f32)));
        }
        s.list.push_opacity(if reduced {
            clamp01(self.age / 0.2)
        } else {
            1.0
        });
        self.draw_main(s);
        s.list.pop_opacity();
        if entering {
            s.list.pop_clip();
        }
        // The boot text does not vanish: its light decays under the new page.
        let ghost = 1.0 - clamp01(self.age / AFTERGLOW);
        if ghost > 0.01 && self.boot_exit_age >= 0.0 {
            s.list.push_opacity(0.45 * ghost * ghost);
            self.draw_boot(s, self.boot_exit_age, false);
            s.list.pop_opacity();
        }
    }

    fn draw_main(&self, s: &Screen<'_>) {
        self.draw_title(s);
        self.draw_frame(s, 0, MENU_RIGHT, "COMMANDS", !self.opened);
        self.draw_frame(
            s,
            PANE_LEFT,
            COLS - 1,
            COMMAND_INFO[self.focus as usize].name,
            self.opened,
        );
        self.draw_menu(s);
        self.draw_pane(s);
        self.draw_status(s);
        self.draw_hints(s);
    }

    fn draw_title(&self, s: &Screen<'_>) {
        // A half-intensity bar: the "dim" attribute of a text screen. Full
        // inverse video is kept for the focus alone.
        s.list.rounded_rect(
            s.span(0.0, TITLE_ROW as f32, COLS as f32),
            0.0,
            s.ink.with_alpha(0.15),
        );
        s.text(1.0, TITLE_ROW as f32, "HOMEBREW UI LAB  v1.0", BRIGHT);
        s.text_right(
            (COLS - 2) as f32,
            TITLE_ROW as f32,
            "PHOSPHOR TERMINAL  TTY1",
            NORMAL,
        );
    }

    /// A box from column col1 to col2 with its title set into the top rule.
    /// The box that holds the input has a double rule and an inverse title,
    /// as the active window of a text-mode program does.
    fn draw_frame(&self, s: &Screen<'_>, col1: i32, col2: i32, title: &str, active: bool) {
        let x1 = col1 as f32 + 0.5;
        let x2 = col2 as f32 + 0.5;
        let y1 = BOX_TOP as f32 + 0.5;
        let y2 = BOX_BOTTOM as f32 + 0.5;
        let level = if active { BRIGHT } else { 0.42 };
        let gap1 = (col1 + 2) as f32;
        let gap2 = gap1 + cells(title) as f32 + 2.0;
        let passes = if active { 2 } else { 1 };
        for pass in 0..passes {
            // The two rules of a double border sit 3 px either side of the
            // cell centre; dx and dy are that offset in columns and rows.
            let offset = if active {
                if pass == 0 { -3.0 } else { 3.0 }
            } else {
                0.0
            };
            let dx = offset / s.cell;
            let dy = offset / LINE;
            s.hline(y1 + dy, x1 + dx, gap1, level);
            s.hline(y1 + dy, gap2, x2 - dx, level);
            s.hline(y2 - dy, x1 + dx, x2 - dx, level);
            s.vline(x1 + dx, y1 + dy, y2 - dy, level);
            s.vline(x2 - dx, y1 + dy, y2 - dy, level);
        }
        if active && self.bar_lit() {
            s.bar(s.span(gap1, BOX_TOP as f32, gap2 - gap1), 1.0);
            s.inverse(gap1 + 1.0, BOX_TOP as f32, title);
        } else {
            s.text(
                gap1 + 1.0,
                BOX_TOP as f32,
                title,
                if active { BRIGHT } else { NORMAL },
            );
        }
    }

    fn draw_menu(&self, s: &Screen<'_>) {
        let ghost = self.menu_ghost.level();
        if ghost > 0.0 {
            s.bar(self.menu_ghost.rect, ghost);
        }
        let mut tag = String::new();
        for i in 0..COMMANDS {
            let row = (MENU_ROW + i * MENU_STEP) as f32;
            let focused = i == self.focus;
            match i {
                LIBRARY => {
                    tag = format!("{}", self.context.catalog.size() as i32);
                }
                MESSAGES => {
                    tag = format!("{}", MESSAGE_COUNT);
                }
                SYSTEM => {
                    tag = String::from("OK");
                }
                NETWORK => {
                    tag = String::from("UP");
                }
                DIAGNOSTICS => {
                    tag = (if self.hold { "HOLD" } else { "RUN" }).to_string();
                }
                ARCHIVE => {
                    tag = format!("{}", NODE_COUNT);
                }
                _ => {
                    tag.clear();
                }
            }
            if focused && !self.opened && self.bar_lit() {
                // The focus: inverse video. It is drawn at the focused row,
                // not at an eased position: on a character display a cursor
                // is in one cell or in the next and never in between, so a
                // gliding bar would break the illusion. The afterglow above
                // gives the eye the trail a spring would have given it.
                s.bar(self.menu_bar(i), 1.0);
                s.inverse(2.0, row, ">");
                s.inverse(4.0, row, COMMAND_INFO[i as usize].name);
                s.inverse((MENU_RIGHT - 1 - cells(&tag)) as f32, row, &tag);
                continue;
            }
            if focused && self.opened {
                s.list
                    .rounded_rect(self.menu_bar(i), 0.0, s.ink.with_alpha(0.15));
            }
            if focused {
                s.text(2.0, row, ">", BRIGHT);
            }
            s.text(
                4.0,
                row,
                COMMAND_INFO[i as usize].name,
                if focused { BRIGHT } else { NORMAL },
            );
            s.text_right((MENU_RIGHT - 2) as f32, row, &tag, DIM);
        }
        // The note under the menu is redrawn with the page it describes.
        let level = if self.opened { 0.42 } else { FAINT };
        s.hline(
            NOTE_ROW as f32 - 0.5,
            0.5 + (if self.opened { 0.0 } else { 3.0 / s.cell }),
            MENU_RIGHT as f32 + 0.5 - (if self.opened { 0.0 } else { 3.0 / s.cell }),
            level,
        );
        let mut lines = [""; 3];
        let count = wrap_cells(
            COMMAND_INFO[self.focus as usize].note,
            MENU_RIGHT - 3,
            &mut lines,
            3,
        );
        let wipe = Pane {
            s,
            age: self.pane_age,
            reduced: self.context.settings.get().reduced_motion,
            inverse_row: -1,
        };
        for i in 0..count {
            s.text(
                2.0,
                (NOTE_ROW + i) as f32,
                lines[i as usize],
                (DIM * wipe.gain(i * 2)).min(1.0),
            );
        }
    }

    fn draw_pane(&self, s: &Screen<'_>) {
        let reduced = self.context.settings.get().reduced_motion;
        // The old page is not erased, it decays: for a moment both are on
        // the glass, the old one fading under the wipe of the new one.
        let ghost = 1.0 - clamp01(self.page_ghost / AFTERGLOW);
        if ghost > 0.01 && self.previous != self.focus {
            s.list.push_opacity(0.4 * ghost * ghost);
            let old = Pane {
                s,
                age: 99.0,
                reduced,
                inverse_row: -1,
            };
            self.draw_page(old, self.previous, false);
            s.list.pop_opacity();
        }
        let mut pane = Pane {
            s,
            age: self.pane_age,
            reduced,
            inverse_row: -1,
        };
        if self.opened {
            let glow = self.pane_ghost.level();
            if glow > 0.0 {
                s.bar(self.pane_ghost.rect, glow);
            }
            if Self::has_rows(self.focus) && self.bar_lit() {
                s.bar(self.pane_bar(self.focus), 1.0);
                pane.inverse_row = self.cursor_row(self.focus);
            }
        }
        self.draw_page(pane, self.focus, self.opened);
    }

    fn draw_page(&self, p: Pane<'_>, page: i32, live: bool) {
        match page {
            LIBRARY => {
                self.draw_library(p);
            }
            MESSAGES => {
                self.draw_messages(p);
            }
            SYSTEM => {
                self.draw_system(p);
            }
            NETWORK => {
                self.draw_network(p);
            }
            DIAGNOSTICS => {
                self.draw_diagnostics(p);
            }
            ARCHIVE => {
                self.draw_archive(p);
            }
            _ => {
                self.draw_shutdown(p, live);
            }
        }
    }

    /// A paragraph that types itself: `budget` characters are visible.
    fn draw_typed(
        &self,
        p: Pane<'_>,
        col: i32,
        row: i32,
        text: &str,
        width: i32,
        max_lines: i32,
        level: f32,
    ) {
        let mut lines = [""; 8];
        let count = wrap_cells(text, width, &mut lines, max_lines.min(8));
        let mut budget: i32 = 100000;
        if p.age < 50.0 && !p.reduced {
            budget = (self.detail_age * DETAIL_RATE) as i32;
        }
        {
            let mut i: i32 = 0;
            while i < count && budget > 0 {
                p.text(col, row + i, prefix(lines[i as usize], budget), level);
                budget -= lines[i as usize].len() as i32;
                i += 1;
            }
        }
    }

    fn draw_library(&self, p: Pane<'_>) {
        let mono = &self.context.fonts.mono;
        let count = self.context.catalog.size() as i32;
        p.text(2, 0, "TITLE", DIM);
        p.text(25, 0, "GENRE", DIM);
        p.right(45, 0, "HOURS", DIM);
        p.text(48, 0, "PROGRESS", DIM);
        p.rule(1, FAINT);
        {
            let mut i: i32 = 0;
            while i < LIBRARY_ROWS && self.library_top + i < count {
                let index = self.library_top + i;
                let row = 2 + i;
                let item = self.context.catalog.at(index as usize);
                if self.marked[index as usize] {
                    p.text(0, row, "*", BRIGHT);
                }
                p.text(2, row, prefix(item.title, 22), NORMAL);
                p.text(25, row, prefix(item.genre, 15), NORMAL);
                let text = format!("{}", item.hours);
                p.right(45, row, &text, NORMAL);
                // The progress bar is fourteen cells, each a block character
                // drawn as a rectangle so that lit and unlit cells line up.
                let lit = (item.progress * 14.0 + 0.5) as i32;
                for c in 0_i32..14 {
                    p.s.list.rounded_rect(
                        Rect::new(
                            p.x((48 + c) as f32) + 1.5,
                            p.y(row as f32) + 12.0,
                            p.s.cell - 3.0,
                            LINE - 24.0,
                        ),
                        0.0,
                        p.ink(row, if c < lit { NORMAL } else { 0.18 }),
                    );
                }
                let text = format!("{}%", (item.progress * 100.0 + 0.5) as i32);
                p.right(66, row, &text, NORMAL);
                i += 1;
            }
        }
        // More above, more below.
        if self.library_top > 0 && mono.font.has_glyph(0x25b2) {
            p.text(68, 2, "▲", DIM);
        }
        if self.library_top + LIBRARY_ROWS < count && mono.font.has_glyph(0x25bc) {
            p.text(68, 1 + LIBRARY_ROWS, "▼", DIM);
        }
        p.rule(13, FAINT);
        let cursor = self.cursor[LIBRARY as usize];
        let item = self.context.catalog.at(cursor as usize);
        let text = format!("{}  -  {}, {}", item.title, item.studio, item.year);
        p.text(0, 14, prefix(&text, PANE_COLS), BRIGHT);
        self.draw_typed(p, 0, 15, item.blurb, PANE_COLS, 2, NORMAL);
        let mut marks: i32 = 0;
        for &mark in &self.marked {
            marks += if mark { 1 } else { 0 };
        }
        let text = format!(
            "{:02}-{:02} OF {}",
            self.library_top + 1,
            count.min(self.library_top + LIBRARY_ROWS),
            count
        );
        p.text(0, 17, &text, DIM);
        let text = format!("{} MARKED", marks);
        p.right(68, 17, &text, DIM);
    }

    fn draw_messages(&self, p: Pane<'_>) {
        let mono = &self.context.fonts.mono;
        p.text(2, 0, "FROM", DIM);
        p.text(16, 0, "SUBJECT", DIM);
        p.right(68, 0, "DATE", DIM);
        p.rule(1, FAINT);
        let mut flags: i32 = 0;
        for i in 0..MESSAGE_COUNT {
            let message = &MAIL[i as usize];
            let row = 2 + i;
            if self.flagged[i as usize] {
                p.text(
                    0,
                    row,
                    if mono.font.has_glyph(0x25cf) {
                        "●"
                    } else {
                        "*"
                    },
                    BRIGHT,
                );
                flags += 1;
            }
            p.text(2, row, message.from, NORMAL);
            p.text(16, row, message.subject, NORMAL);
            p.right(68, row, message.date, DIM);
        }
        p.rule(7, FAINT);
        let message = &MAIL[self.cursor[MESSAGES as usize] as usize];
        p.text(0, 8, message.subject, BRIGHT);
        self.draw_typed(p, 0, 10, message.body, 60, 6, NORMAL);
        let text = format!("{} FLAGGED", flags);
        p.text(0, 17, &text, DIM);
    }

    fn draw_system(&self, p: Pane<'_>) {
        let telemetry = self.context.telemetry.borrow();

        let field = |text: &str, col: i32, row: i32, label: &str| {
            p.text(col, row, label, DIM);
            p.right(col + 28, row, text, BRIGHT);
        };
        let mut text = format!("{:.1}", telemetry.fps);
        field(&text, 0, 0, "FRAMES PER SECOND");
        text = format!("{:.2} ms", telemetry.average_ms);
        field(&text, 0, 1, "FRAME TIME");
        text = format!("{}", telemetry.voices);
        field(&text, 0, 2, "VOICES");
        text = format!("{}", telemetry.draw_calls as i32);
        field(&text, 40, 0, "DRAW CALLS");
        text = format!("{}", telemetry.instances as i32);
        field(&text, 40, 1, "SHAPES");
        text = self.format_uptime();
        field(&text, 40, 2, "UPTIME");
        p.rule(3, FAINT);
        let window = WINDOWS[self.window as usize];
        text = format!("FRAME TIME, LAST {} FRAMES", window);
        p.text(0, 4, &text, DIM);
        p.right(68, 4, "BUDGET 16.67 MS", DIM);
        p.right(3, 5, "33", DIM);
        p.right(3, 10, "16", DIM);
        p.right(3, 15, "0", DIM);
        // The graph: one rectangle per frame, newest on the right, against a
        // dashed line at the 60 Hz budget.
        if p.begin_graphics(5, 16) {
            let x1 = p.x(5.0);
            let width = 64.0 * p.s.cell;
            let base = p.y(16.0) - 14.0;
            let height = base - (p.y(5.0) + 14.0);
            p.s.vline(
                PANE_COL as f32 + 4.5,
                PANE_ROW as f32 + 5.2,
                PANE_ROW as f32 + 15.8,
                DIM,
            );
            p.s.list.line(
                x1 - p.s.cell * 0.5,
                base + 4.0,
                x1 + width,
                base + 4.0,
                RULE,
                p.s.ink.with_alpha(DIM),
            );
            let pitch = width / window as f32;
            let bar = (pitch - (if pitch > 6.0 { 3.0 } else { 1.5 })).max(1.5);
            for i in 0..window {
                let ms = telemetry.sample((window - 1 - i) as usize);
                let h = (clamp01(ms / 33.33) * height).max(2.0);
                p.s.list.rounded_rect(
                    Rect::new(x1 + i as f32 * pitch, base - h, bar, h),
                    0.0,
                    p.s.ink.with_alpha(if ms > 17.5 { BRIGHT } else { 0.62 }),
                );
            }
            let budget = base - height * 0.5;
            for dash in 0_i32..32 {
                p.s.list.line(
                    x1 + dash as f32 * 2.0 * p.s.cell,
                    budget,
                    x1 + (dash as f32 * 2.0 + 1.0) * p.s.cell,
                    budget,
                    RULE,
                    p.s.ink.with_alpha(DIM),
                );
            }
            p.end_graphics();
        }
        p.text(5, 16, "OLDER", DIM);
        p.right(68, 16, "NOW", DIM);
        text = format!("WINDOW {} FRAMES", window);
        p.text(0, 17, &text, DIM);
    }

    fn draw_network(&self, p: Pane<'_>) {
        let field = |col: i32, row: i32, label: &str, value: &str| {
            p.text(col, row, label, DIM);
            p.text(col + 12, row, value, BRIGHT);
        };
        field(0, 0, "INTERFACE", "lan0");
        field(0, 1, "ADDRESS", "10.0.4.42");
        field(0, 2, "RECEIVED", "48.6 MB");
        field(36, 0, "LINK", "UP, 1000 MBIT");
        field(36, 1, "GATEWAY", "10.0.4.1");
        field(36, 2, "SENT", "1.2 MB");
        p.rule(3, FAINT);
        p.text(2, 4, "HOST", DIM);
        p.text(22, 4, "ADDRESS", DIM);
        p.text(42, 4, "ECHO", DIM);
        p.rule(5, FAINT);
        for i in 0..HOST_COUNT {
            let host = &HOSTS[i as usize];
            let row = HOST_ROW + i;
            p.text(2, row, host.name, NORMAL);
            p.text(22, row, host.address, NORMAL);
            if i == self.ping_host {
                // Four requests go out; a dot is printed for each.
                const WAITING: &str = "waiting ....";
                let dots = ((self.ping_age / PING * 5.0) as i32).min(4);
                p.text(42, row, &WAITING[..(8 + dots) as usize], NORMAL);
            } else if self.ping_result[i as usize] == 1 {
                let text = format!("{} ms, 4 of 4", host.reply_ms);
                p.text(42, row, &text, BRIGHT);
            } else if self.ping_result[i as usize] == 2 {
                p.text(42, row, "no reply", BRIGHT);
            } else {
                p.text(42, row, "--", DIM);
            }
        }
        p.rule(11, FAINT);
        p.text(0, 12, "LAST EVENTS", DIM);
        p.text(0, 13, "21:40:02  link up, carrier at 1000 mbit", NORMAL);
        p.text(0, 14, "21:40:03  address 10.0.4.42 leased for 12 h", NORMAL);
        p.text(0, 15, "21:47:55  archive: 3 files synchronised", NORMAL);
        p.text(0, 17, "CARRIER DETECTED", DIM);
    }

    fn draw_diagnostics(&self, p: Pane<'_>) {
        let s = p.s;
        p.text(0, 0, "SCOPE  CH1", DIM);
        p.text(44, 0, "SWEEP", DIM);
        if p.begin_graphics(1, 11) {
            // Oscilloscope: a graticule of faint rules and a sine trace made
            // of short segments, each drawn wide and faint, then thin and
            // bright, like the glow under the text.
            let scope = Rect::new(p.x(0.0), p.y(1.0) + 8.0, 40.0 * s.cell, 11.0 * LINE - 16.0);
            s.list.bordered_rect(
                scope,
                0.0,
                s.ink.with_alpha(0.03),
                RULE,
                s.ink.with_alpha(DIM),
            );
            for i in 1_i32..8 {
                let gx = scope.x + scope.w * i as f32 / 8.0;
                s.list.line(
                    gx,
                    scope.y + 4.0,
                    gx,
                    scope.y + scope.h - 4.0,
                    1.5,
                    s.ink.with_alpha(if i == 4 { 0.3 } else { 0.13 }),
                );
            }
            for i in 1_i32..4 {
                let gy = scope.y + scope.h * i as f32 / 4.0;
                s.list.line(
                    scope.x + 4.0,
                    gy,
                    scope.x + scope.w - 4.0,
                    gy,
                    1.5,
                    s.ink.with_alpha(if i == 2 { 0.3 } else { 0.13 }),
                );
            }
            const SEGMENTS: i32 = 72;
            let cycles = 0.5 + 0.5 * self.frequency as f32;
            let mut last_x: f32 = 0.0;
            let mut last_y: f32 = 0.0;
            for i in 0..=SEGMENTS {
                let u = i as f32 / SEGMENTS as f32;
                let tx = scope.x + 10.0 + (scope.w - 20.0) * u;
                let ty = scope.cy()
                    - scope.h * 0.36 * (TAU * (cycles * u - self.scope_time * 0.7)).sin();
                if i > 0 {
                    s.list
                        .line(last_x, last_y, tx, ty, 9.0, s.ink.with_alpha(0.13));
                    s.list.line(last_x, last_y, tx, ty, 3.0, s.ink);
                }
                last_x = tx;
                last_y = ty;
            }
            // Radar sweep: the beam is a fan of thin sectors that fade away
            // from the leading edge, and the blips light as it passes them.
            let radius = scope.h * 0.5;
            let cx = p.x(56.5);
            let cy = scope.cy();
            for i in 1_i32..=3 {
                s.list.ring(
                    cx,
                    cy,
                    radius * i as f32 / 3.0,
                    RULE,
                    s.ink.with_alpha(if i == 3 { DIM } else { 0.2 }),
                );
            }
            s.list
                .line(cx - radius, cy, cx + radius, cy, 1.5, s.ink.with_alpha(0.2));
            s.list
                .line(cx, cy - radius, cx, cy + radius, 1.5, s.ink.with_alpha(0.2));
            let beam = self.scope_time * 1.5 % TAU;
            const FAN: i32 = 10;
            const SLICE: f32 = 0.11;
            for i in 0..FAN {
                let fade = 1.0 - i as f32 / FAN as f32;
                s.list.arc(
                    cx,
                    cy,
                    radius - 2.0,
                    radius - 2.0,
                    beam - (i + 1) as f32 * SLICE,
                    SLICE + 0.01,
                    s.ink.with_alpha(0.32 * fade * fade),
                    false,
                );
            }
            s.list.line(
                cx,
                cy,
                cx + beam.sin() * (radius - 3.0),
                cy - beam.cos() * (radius - 3.0),
                2.5,
                s.ink,
            );
            const BLIPS: [[f32; 2]; 4] = [[0.7, 0.55], [2.2, 0.8], [3.6, 0.38], [5.1, 0.7]];
            for blip in &BLIPS {
                let mut behind = beam - blip[0];
                if behind < 0.0 {
                    behind += TAU;
                }
                let lit = (-behind * 0.8).exp();
                let bx = cx + blip[0].sin() * radius * blip[1];
                let by = cy - blip[0].cos() * radius * blip[1];
                s.list.glow(
                    Rect::new(bx - 4.0, by - 4.0, 8.0, 8.0),
                    4.0,
                    12.0,
                    s.ink.with_alpha(0.5 * lit),
                );
                s.list
                    .circle(bx, by, 4.5, s.ink.with_alpha(0.15 + 0.85 * lit));
            }
            p.end_graphics();
        }
        // Sixteen steps of brightness: the classic grey-scale check.
        p.text(0, 13, "RAMP", DIM);
        for i in 0_i32..16 {
            s.list.rounded_rect(
                Rect::new(
                    p.x((8 + i * 3) as f32),
                    p.y(13.0) + 6.0,
                    3.0 * s.cell - 2.0,
                    LINE - 12.0,
                ),
                0.0,
                p.ink(13, (i + 1) as f32 / 16.0),
            );
        }
        p.right(68, 13, "16 LEVELS", DIM);
        p.text(0, 15, "RATE", DIM);
        for i in 0..MAX_FREQUENCY {
            s.list.rounded_rect(
                Rect::new(
                    p.x((8 + i * 3) as f32),
                    p.y(15.0) + 12.0,
                    3.0 * s.cell - 4.0,
                    LINE - 24.0,
                ),
                0.0,
                p.ink(15, if i < self.frequency { NORMAL } else { 0.18 }),
            );
        }
        let text = format!("{:.1} CYCLES", 0.5 + 0.5 * self.frequency as f64);
        p.text(34, 15, &text, BRIGHT);
        p.right(
            68,
            15,
            if self.hold { "HOLD" } else { "RUNNING" },
            if self.hold { BRIGHT } else { DIM },
        );
        p.text(0, 17, "TRACE AND SWEEP NOMINAL", DIM);
    }

    fn draw_archive(&self, p: Pane<'_>) {
        let s = p.s;
        let mut nodes: [i32; 13] = [0; 13];
        let count = self.visible_nodes(&mut nodes);
        let mut tags: i32 = 0;
        for &tag in &self.tagged {
            tags += if tag { 1 } else { 0 };
        }
        p.text(0, 0, "/archive", BRIGHT);
        p.right(68, 0, "SIZE     DATE", DIM);
        for k in 0..count {
            let node = &NODES[nodes[k as usize] as usize];
            let row = 1 + k;
            let visible = p.gain(row).min(1.0);
            if visible <= 0.01 {
                continue;
            }
            // The branches are rules through the centres of cells. A trunk
            // continues below this row at level l when a later row is a
            // sibling at that level, before the tree climbs above it.
            let branch = if row == p.inverse_row {
                s.dark
            } else {
                s.ink.with_alpha(DIM * visible)
            };
            let y1 = p.y(row as f32);
            for level in 0..=node.depth {
                let mut continues = false;
                for j in k + 1..count {
                    let depth = NODES[nodes[j as usize] as usize].depth;
                    if depth <= level {
                        continues = depth == level;
                        break;
                    }
                }
                let tx = p.x((level * 4) as f32 + 1.5);
                let elbow = level == node.depth;
                if continues {
                    s.list.line(tx, y1, tx, y1 + LINE, RULE, branch);
                } else if elbow {
                    s.list.line(tx, y1, tx, y1 + LINE * 0.5, RULE, branch);
                }
                if elbow {
                    s.list.line(
                        tx,
                        y1 + LINE * 0.5,
                        tx + 1.8 * s.cell,
                        y1 + LINE * 0.5,
                        RULE,
                        branch,
                    );
                }
            }
            let col = node.depth * 4 + 4;
            if node.folder {
                let text = format!(
                    "{} {}/",
                    if self.expanded[nodes[k as usize] as usize] {
                        "-"
                    } else {
                        "+"
                    },
                    node.name
                );
                p.text(col, row, &text, BRIGHT);
            } else {
                p.text(col, row, node.name, NORMAL);
                if self.tagged[nodes[k as usize] as usize] {
                    p.text(col + cells(node.name) + 1, row, "*", BRIGHT);
                }
                p.right(59, row, node.size, NORMAL);
                p.right(68, row, node.date, DIM);
            }
        }
        let text = format!("{} ITEMS, {} TAGGED", NODE_COUNT, tags);
        p.text(0, 17, &text, DIM);
    }

    fn draw_shutdown(&self, p: Pane<'_>, live: bool) {
        let s = p.s;
        p.text(0, 0, "Power off the display and restart the lab.", NORMAL);
        p.text(0, 1, "Your place in every command is kept.", NORMAL);
        p.text(0, 3, "SESSION", DIM);
        let text = self.format_uptime();
        p.text(12, 3, &text, BRIGHT);
        // The power symbol: an open ring and a bar, two primitives.
        if p.begin_graphics(4, 13) {
            let cx = p.x(54.0);
            let cy = p.y(9.0);
            let level = if live { BRIGHT } else { DIM };
            s.list.arc(
                cx,
                cy,
                104.0,
                22.0,
                0.62,
                TAU - 1.24,
                s.ink.with_alpha(0.1 * level),
                true,
            );
            s.list.arc(
                cx,
                cy,
                96.0,
                6.0,
                0.62,
                TAU - 1.24,
                s.ink.with_alpha(level),
                true,
            );
            s.list
                .line(cx, cy - 122.0, cx, cy - 44.0, 6.0, s.ink.with_alpha(level));
            p.end_graphics();
        }
        if !live {
            p.text(0, 6, "Open this command to continue.", DIM);
            return;
        }
        // The question types itself; the answers are two fields with the
        // inverse bar on one of them. N is where the bar starts.
        const QUESTION: &str = "Shut down? [Y/N]";
        let typed = if p.reduced {
            99
        } else {
            (self.prompt_age * 60.0) as i32
        };
        p.text(0, 6, prefix(QUESTION, typed), BRIGHT);
        if typed < QUESTION.len() as i32 {
            return;
        }
        let lit = self.bar_lit();
        for answer in 0_i32..2 {
            let label = if answer == 0 { "YES" } else { "NO" };
            let col = (PANE_COL + (if answer == 0 { 3 } else { 11 })) as f32;
            let row = (PANE_ROW + 8) as f32;
            if answer == self.answer && lit {
                s.bar(self.answer_bar(answer), 1.0);
                s.inverse(col, row, label);
            } else {
                s.text(
                    col,
                    row,
                    label,
                    if answer == self.answer {
                        BRIGHT
                    } else {
                        NORMAL
                    },
                );
            }
        }
    }

    fn format_uptime(&self) -> String {
        // The app's uptime when the platform reports one, this design's own
        // clock otherwise (the PC snapshot tool reports none).
        let seconds = if self.context.telemetry.borrow().uptime > 0.0 {
            self.context.telemetry.borrow().uptime
        } else {
            self.clock as f64
        };
        let total = seconds.min(359999.0) as i32;
        format!(
            "{:02}:{:02}:{:02}",
            total / 3600,
            total / 60 % 60,
            total % 60
        )
    }

    fn draw_status(&self, s: &Screen<'_>) {
        let text = self.format_uptime();
        s.text(0.0, STATUS_ROW as f32, &text, NORMAL);
        s.text(
            10.0,
            STATUS_ROW as f32,
            THEMES[self.theme as usize].name,
            DIM,
        );
        // A shell prompt that says where the input is.
        let text = format!(
            "lab:/{}>",
            if self.opened {
                COMMAND_INFO[self.focus as usize].path
            } else {
                ""
            }
        );
        s.text(17.0, STATUS_ROW as f32, &text, NORMAL);
        if self.cursor_lit() {
            s.bar(
                s.span((18 + cells(&text)) as f32, STATUS_ROW as f32, 1.0),
                1.0,
            );
        }
    }

    /// The hint row lives on the grid like everything else: a glyph takes
    /// two cells, its label follows after one more, in the terminal's face.
    fn draw_hints(&self, s: &Screen<'_>) {
        #[derive(Clone, Copy, Default)]
        struct Hint {
            button: Button,
            label: &'static str,
        }

        impl Hint {
            /// The values it starts with.
            const DEFAULT: Self = Self {
                button: Button::None,
                label: "",
            };
        }

        let mut hints = [Hint::DEFAULT; 4];
        let mut count: i32 = 0;
        if self.mode == TerminalMode::Boot {
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Cross,
                label: "SKIP",
            };
        } else if !self.opened {
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Dpad,
                label: "SELECT",
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Cross,
                label: "OPEN",
            };
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Square,
                label: "THEME",
            };
        } else {
            match self.focus {
                LIBRARY => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: "MARK",
                    };
                }
                MESSAGES => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: "FLAG",
                    };
                }
                SYSTEM => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Dpad,
                        label: "WINDOW",
                    };
                }
                NETWORK => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: "PING",
                    };
                }
                DIAGNOSTICS => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Dpad,
                        label: "RATE",
                    };
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: if self.hold { "RUN" } else { "HOLD" },
                    };
                }
                ARCHIVE => {
                    let mut nodes: [i32; 13] = [0; 13];
                    let visible = self.visible_nodes(&mut nodes);
                    let node = nodes[self.cursor[ARCHIVE as usize].min(visible - 1) as usize];
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: if !NODES[node as usize].folder {
                            "TAG"
                        } else if self.expanded[node as usize] {
                            "CLOSE"
                        } else {
                            "OPEN"
                        },
                    };
                }
                _ => {
                    hints[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = Hint {
                        button: Button::Cross,
                        label: "CONFIRM",
                    };
                }
            }
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = Hint {
                button: Button::Circle,
                label: if self.focus == SHUTDOWN {
                    "CANCEL"
                } else {
                    "MENU"
                },
            };
            if self.focus != SHUTDOWN {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Square,
                    label: "THEME",
                };
            }
        }
        let mut total: i32 = 0;
        for i in 0..count {
            total += 3 + cells(hints[i as usize].label) + (if i + 1 < count { 3 } else { 0 });
        }
        let mut col = (COLS - total) as f32;
        let style = GlyphStyle::mono(s.ink, s.dark);
        let cy = s.y(STATUS_ROW as f32) + LINE * 0.5;
        for i in 0..count {
            let gx = s.x(col) + (2.0 * s.cell - GLYPH) * 0.5;
            // In the mono style a face button is only its symbol; a ring of
            // phosphor gives it the outline of a key.
            draw_button(
                s.list,
                &self.mono_fonts,
                &style,
                hints[i as usize].button,
                gx,
                cy,
                GLYPH,
            );
            if hints[i as usize].button != Button::Dpad {
                s.list.ring(
                    gx + GLYPH * 0.5,
                    cy,
                    GLYPH * 0.5,
                    1.5,
                    s.ink.with_alpha(0.7),
                );
            }
            s.text(
                col + 3.0,
                STATUS_ROW as f32,
                hints[i as usize].label,
                NORMAL,
            );
            col += (3 + cells(hints[i as usize].label) + 3) as f32;
        }
    }

    fn draw_power_off(&self, s: &Screen<'_>) {
        let t = self.power.progress();
        if self.context.settings.get().reduced_motion {
            s.list.push_opacity(1.0 - t);
            self.draw_main(s);
            s.list.pop_opacity();
            return;
        }
        // When a tube loses its deflection the picture is squeezed into a
        // horizontal line, the line into a dot, and the dot fades. The kit
        // scales uniformly only, so the squeeze is a clip rectangle closing
        // on the centre while a bar of light, all of the picture's energy
        // in one place, grows brighter inside it.
        let squeeze = clamp01(t / 0.5);
        let shrink = clamp01((t - 0.5) / 0.35);
        let fade = clamp01((t - 0.85) / 0.15);
        let half_h = lerp(VIRTUAL_HEIGHT * 0.5, 1.5, cubic_out(squeeze));
        let half_w = lerp(VIRTUAL_WIDTH * 0.5, 4.0, cubic_out(shrink));
        let band = Rect::new(960.0 - half_w, 540.0 - half_h, 2.0 * half_w, 2.0 * half_h);
        s.list.push_clip(band);
        s.list.push_opacity(1.0 - smoothstep(squeeze * 1.3));
        self.draw_main(s);
        s.list.pop_opacity();
        s.list.pop_clip();
        let glare = smoothstep(squeeze) * (1.0 - fade);
        let radius = if shrink > 0.0 {
            half_h.min(half_w)
        } else {
            0.0
        };
        let hot = mix(s.ink, Color::rgb(0xffffff, 1.0), 0.7).with_alpha(glare);
        let rim = mix(s.ink, Color::rgb(0xffffff, 1.0), 0.25).with_alpha(0.75 * glare);
        s.list
            .glow(band, radius, 46.0, s.ink.with_alpha(0.55 * glare));
        if shrink > 0.0 {
            s.list.rounded_rect(band, radius, hot);
        } else {
            // Hottest in the middle, where the beam now spends all its time.
            let half = Rect::new(band.x, band.y, band.w * 0.5, band.h);
            s.list.gradient_rect_h(half, 0.0, rim, hot);
            s.list.gradient_rect_h(
                Rect::new(half.x + half.w, half.y, half.w, half.h),
                0.0,
                hot,
                rim,
            );
        }
    }
}

impl Concept for Terminal {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "terminal",
            name: "Phosphor",
            tagline: "A monochrome CRT terminal: character grid, glow, typed text",
            source: "src/concepts/terminal.rs",
            sounds: SoundSet::Paper,
            accent: Color::rgb(THEMES[0].colour, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.start_boot();
        self.opened = false;
        self.answer = 1;
        self.ping_host = -1;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.type_cooldown -= dt;
        match self.mode {
            TerminalMode::Boot => {
                self.update_boot(input, feedback);
            }
            TerminalMode::Main => {
                if input.is_pressed(Action::West) {
                    self.theme = (self.theme + 1) % THEME_COUNT;
                    self.phosphor
                        .target(Color::rgb(THEMES[self.theme as usize].colour, 1.0));
                    feedback.play(Cue::Toggle, 1.0 + 0.06 * self.theme as f32, 0.0, 1.0);
                }
                if self.opened {
                    self.update_pane(input, feedback);
                } else {
                    self.update_menu(input, feedback);
                }
            }
            TerminalMode::PowerOff => {
                self.power.update(dt);
                if !self.power.running {
                    self.mode = TerminalMode::Dark;
                    self.age = 0.0;
                }
            }
            TerminalMode::Dark => {
                if self.age >= DARK {
                    self.start_boot();
                    feedback.play(Cue::Restart, 1.0, 0.0, 0.7);
                }
            }
        }
        // ---- animation state ----
        self.phosphor.update(dt, 5.0);
        self.pane_age += dt;
        self.detail_age += dt;
        self.prompt_age += dt;
        self.page_ghost += dt;
        self.menu_ghost.age += dt;
        self.pane_ghost.age += dt;
        self.bell.update(dt, 9.0);
        if !self.hold {
            self.scope_time += dt;
        }
        if self.ping_host >= 0 {
            self.ping_age += dt;
            if self.ping_age >= PING {
                // The answer arrives later than the press: it gets its own sound.
                let reply = HOSTS[self.ping_host as usize].reply_ms > 0;
                self.ping_result[self.ping_host as usize] = if reply { 1 } else { 2 };
                if self.mode == TerminalMode::Main {
                    feedback.play(
                        if reply { Cue::Connect } else { Cue::Invalid },
                        1.0,
                        self.pane_pan(),
                        0.8,
                    );
                }
                self.ping_host = -1;
            }
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let reduced = self.context.settings.get().reduced_motion;
        let ink = self.phosphor.value(1.0);
        let dark = mix(Color::rgb(0x020303, 1.0), ink, 0.03);
        let power = self.tube_power();
        frame.backdrop.mode = BackdropMode::Phosphor;
        frame.backdrop.colors[0] = dark;
        frame.backdrop.colors[1] = Color::new(
            ink.r * GLASS_GLOW * power,
            ink.g * GLASS_GLOW * power,
            ink.b * GLASS_GLOW * power,
            1.0,
        );
        frame.backdrop.time = if reduced { 0.0 } else { self.clock };
        frame.post.mode = BackdropMode::Scanlines;
        frame.post.params[0] = 0.22;
        frame.post.params[1] = 0.5;
        let list = &frame.scene;
        let s = Screen {
            list,
            font: &self.context.fonts.mono,
            cell: self.cell,
            left: self.left,
            top: self.top,
            ink,
            dark,
        };
        // A tube never holds its brightness exactly: the whole picture
        // breathes by up to three percent on two slow, unrelated sines.
        let mut flicker: f32 = 1.0;
        if !reduced {
            flicker -= 0.03 * (0.5 + 0.5 * (self.clock * 5.3).sin() * (self.clock * 1.7).sin());
        }
        list.push_opacity(flicker);
        // The raster: an energised tube is never quite black.
        list.rounded_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            ink.with_alpha(0.014 * power),
        );
        match self.mode {
            TerminalMode::Boot => {
                self.draw_boot(&s, self.age, true);
                self.draw_hints(&s);
            }
            TerminalMode::Main => {
                self.draw_main_entering(&s);
            }
            TerminalMode::PowerOff => {
                self.draw_power_off(&s);
            }
            TerminalMode::Dark => {
                // The last spot of light dies away after the picture is gone.
                let t = 1.0 - clamp01(self.age / 0.3);
                list.glow(
                    Rect::new(956.0, 536.0, 8.0, 8.0),
                    4.0,
                    30.0,
                    ink.with_alpha(if reduced { 0.0 } else { 0.5 * t * t }),
                );
            }
        }
        list.pop_opacity();
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_terminal(context: &Context) -> Box<dyn Concept> {
    Box::new(Terminal::new(context))
}
