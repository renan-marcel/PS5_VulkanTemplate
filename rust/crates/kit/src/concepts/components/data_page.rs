// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the data components on one dashboard.
//!
//! A dashboard is the honest test of data components: a leaderboard table,
//! three charts, a calendar, an activity feed and a spec sheet share one
//! screen under a strip of status widgets, and each must stay readable at
//! that size in every theme. The page owns only the focus between them: a
//! component handles the D-pad itself and reports the edge the focus left
//! through (ui::EdgeExits), and the page hands it to the neighbour on that
//! side. Triangle sorts the table or deals the charts new data, which eases
//! in; Square swaps a whole set of knobs at once.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::Page;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::cubic_out;
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::calendar::{
    Calendar, CalendarDate, CalendarMark, CalendarSelect, WeekStart,
};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::chart::{
    BarChart, BarLayout, ChartSeries, DonutChart, DonutSlice, LegendPlacement, LineChart, LineShape,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, default_theme,
    fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::data_common::{draw_marker, inks, visible_on};
use crate::ui::components::detail_list::DetailItem;
use crate::ui::components::detail_list::{DetailLayout, DetailList};
use crate::ui::components::progress::Status;
use crate::ui::components::status::{
    Countdown, CountdownShape, StatusBar, StorageBar, StorageCategory,
};
use crate::ui::components::table::TableColumn;
use crate::ui::components::table::{SortOrder, Table, TableCell, TableLines, TableRow};
use crate::ui::components::timeline::{Timeline, TimelineEntry, TimelineNode, TimelineTime};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

const STATUS: Rect = Rect::new(96.0, 240.0, 650.0, 52.0);
const TIMER: Rect = Rect::new(762.0, 240.0, 252.0, 52.0);
const STORAGE: Rect = Rect::new(1030.0, 240.0, 794.0, 58.0);
/// caption baselines
const CAPTION_A: f32 = 326.0;
const CAPTION_B: f32 = 644.0;
const TABLE: Rect = Rect::new(96.0, 338.0, 600.0, 276.0);
const BAR: Rect = Rect::new(716.0, 338.0, 356.0, 276.0);
const LINE: Rect = Rect::new(1092.0, 338.0, 356.0, 276.0);
const DONUT: Rect = Rect::new(1468.0, 338.0, 356.0, 276.0);
const CALENDAR: Rect = Rect::new(96.0, 656.0, 420.0, 292.0);
const TIMELINE: Rect = Rect::new(536.0, 656.0, 560.0, 292.0);
const DETAILS: Rect = Rect::new(1116.0, 656.0, 708.0, 292.0);
const ITEM_STORAGE: i32 = 0;
const ITEM_TABLE: i32 = 1;
const ITEM_BAR: i32 = 2;
const ITEM_LINE: i32 = 3;
const ITEM_DONUT: i32 = 4;
const ITEM_CALENDAR: i32 = 5;
const ITEM_TIMELINE: i32 = 6;
const ITEM_DETAILS: i32 = 7;
const ITEMS: i32 = 8;
static ITEM_RECTS: [Rect; 8] = [
    STORAGE, TABLE, BAR, LINE, DONUT, CALENDAR, TIMELINE, DETAILS,
];
static CAPTIONS: [&str; 8] = [
    "",
    "Table",
    "BarChart",
    "LineChart",
    "DonutChart",
    "Calendar",
    "Timeline",
    "DetailList",
];
/// Who is beside whom: [item][up, down, left, right], -1 where the page ends.
static NEIGHBOURS: [[i32; 4]; 8] = [
    [-1, ITEM_LINE, -1, -1],
    [ITEM_STORAGE, ITEM_CALENDAR, -1, ITEM_BAR],
    [ITEM_STORAGE, ITEM_TIMELINE, ITEM_TABLE, ITEM_LINE],
    [ITEM_STORAGE, ITEM_DETAILS, ITEM_BAR, ITEM_DONUT],
    [ITEM_STORAGE, ITEM_DETAILS, ITEM_LINE, -1],
    [ITEM_TABLE, -1, -1, ITEM_TIMELINE],
    [ITEM_BAR, -1, ITEM_CALENDAR, ITEM_DETAILS],
    [ITEM_LINE, -1, ITEM_TIMELINE, -1],
];
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    lines: TableLines,
    highlight: HighlightKind,
    /// the table marks rows instead of activating them
    marks: bool,
    horizontal: bool,
    bars: BarLayout,
    value_labels: bool,
    line: LineShape,
    area: bool,
    points: bool,
    donut_thickness: f32,
    percent: bool,
    select: CalendarSelect,
    week: WeekStart,
    details: DetailLayout,
    time: TimelineTime,
    node: TimelineNode,
    timer: CountdownShape,
    chart_panels: bool,
}

static VARIANTS: [Variant; 3] = [
    Variant {
        name: "Zebra, grouped bars, one day, rows",
        lines: TableLines::Zebra,
        highlight: HighlightKind::Tint,
        marks: false,
        horizontal: false,
        bars: BarLayout::Grouped,
        value_labels: false,
        line: LineShape::Theme,
        area: true,
        points: false,
        donut_thickness: 0.3,
        percent: false,
        select: CalendarSelect::Single,
        week: WeekStart::Monday,
        details: DetailLayout::Rows,
        time: TimelineTime::Column,
        node: TimelineNode::Filled,
        timer: CountdownShape::Text,
        chart_panels: true,
    },
    Variant {
        name: "Marks, stacked bars, a range, grid",
        lines: TableLines::Dividers,
        highlight: HighlightKind::Bar,
        marks: true,
        horizontal: false,
        bars: BarLayout::Stacked,
        value_labels: true,
        line: LineShape::Stepped,
        area: false,
        points: true,
        donut_thickness: 0.46,
        percent: true,
        select: CalendarSelect::Range,
        week: WeekStart::Sunday,
        details: DetailLayout::Grid,
        time: TimelineTime::Line,
        node: TimelineNode::Hollow,
        timer: CountdownShape::Ring,
        chart_panels: true,
    },
    Variant {
        name: "Plain, bars across, no panels, stacked",
        lines: TableLines::Plain,
        highlight: HighlightKind::Fill,
        marks: false,
        horizontal: true,
        bars: BarLayout::Grouped,
        value_labels: true,
        line: LineShape::Straight,
        area: true,
        points: true,
        donut_thickness: 0.2,
        percent: false,
        select: CalendarSelect::Single,
        week: WeekStart::Monday,
        details: DetailLayout::Stacked,
        time: TimelineTime::None,
        node: TimelineNode::Filled,
        timer: CountdownShape::Text,
        chart_panels: false,
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move; past an edge, the next panel",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Select",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Sort / new data",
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
const TRIANGLE: u32 = action_bit(Action::North);
static TOUR: [TourStep; 23] = [
    TourStep {
        wait: 1.2,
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
        wait: 0.8,
        press: TRIANGLE,
        nav: Direction::None,
        capture: "data",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: TRIANGLE,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: 0,
        nav: Direction::Down,
        capture: "data-charts",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Down,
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
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: SQUARE,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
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
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: SQUARE,
        nav: Direction::None,
        capture: "data-range",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: SQUARE,
        nav: Direction::None,
        capture: "data-plain",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
];
static PLAYERS: [&str; 9] = [
    "Mara Voss",
    "Tobi Okafor",
    "Lin Chen",
    "Ada Brandt",
    "Rui Sato",
    "Noor Haddad",
    "Eli Marsh",
    "Ines Duarte",
    "Kofi Mensah",
];
/// the id of the pinned row
const YOU: i32 = 100;
static DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
static HOURS: [&str; 8] = ["00", "03", "06", "09", "12", "15", "18", "21"];
struct DataPage {
    context: Context,
    theme: Theme,
    /// what the drawn cells need: the theme, and whether the table has a panel
    shared: Rc<Cell<(Theme, bool)>>,
    /// the page's own cues
    own_base: ComponentStyle,
    variant: i32,
    focus: i32,
    clock: f32,
    age: f32,
    edge: Pulse,
    status: StatusBar,
    timer: Countdown,
    storage: StorageBar,
    table: Table,
    bars: BarChart,
    line: LineChart,
    donut: DonutChart,
    calendar: Calendar,
    feed: Timeline,
    details: DetailList,
    /// The pretend world's state.
    rng: u32,
    battery: f32,
    charging: bool,
    rest: f32,
    ranged: bool,
    note: String,
    note_time: f32,
}

impl DataPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            shared: Rc::new(Cell::new((*default_theme(), true))),
            own_base: ComponentStyle::default(),
            variant: 0,
            focus: ITEM_TABLE,
            clock: 0.0,
            age: 0.0,
            edge: Pulse::default(),
            status: StatusBar::default(),
            timer: Countdown::default(),
            storage: StorageBar::default(),
            table: Table::default(),
            bars: BarChart::default(),
            line: LineChart::default(),
            donut: DonutChart::default(),
            calendar: Calendar::default(),
            feed: Timeline::default(),
            details: DetailList::default(),
            rng: 0x51d3a7,
            battery: 0.34,
            charging: false,
            rest: 0.0,
            ranged: false,
            note: String::new(),
            note_time: 0.0,
        };
        this.fill();
        this.restyle(default_theme(), false);
        this
    }

    fn fill(&mut self) {
        self.status.set_bounds(STATUS);
        self.status.set_battery(0.34, false);
        self.status.set_signal(4);
        self.status
            .set_player(0, true, Color::new(0.0, 0.0, 0.0, 0.0));
        self.storage.set_bounds(STORAGE);
        self.storage.set_capacity(825.0);
        self.timer.label = "Next match".to_string();
        self.timer.start(40.0);
        // The leaderboard. The last column is drawn by the page: the results
        // of a player's last five matches, kept in the row's tag.
        let mut columns: Vec<TableColumn> = (0..4).map(|_| Default::default()).collect();
        columns[0].title = "Player".to_string();
        columns[0].flex = 1.0;
        columns[0].strong = true;
        columns[1].title = "Score".to_string();
        columns[1].width = 96.0;
        columns[1].align = Align::Right;
        columns[1].numeric = true;
        columns[2].title = "Time".to_string();
        columns[2].width = 104.0;
        columns[2].align = Align::Right;
        columns[2].numeric = true;
        columns[3].title = "Form".to_string();
        columns[3].width = 86.0;
        columns[3].sortable = false;
        let shared = self.shared.clone();
        columns[3].cell = Some(Rc::new(
            move |canvas: &Canvas<'_>, cell: Rect, row: &TableRow, _: f32| {
                let (theme, panel) = &shared.get();
                for i in 0_i32..5 {
                    let won = row.tag >> i & 1 != 0;
                    let tone = visible_on(
                        theme,
                        if won { theme.success } else { theme.danger },
                        *panel,
                    );
                    draw_marker(
                        canvas,
                        theme,
                        cell.x + 7.0 + i as f32 * 17.0,
                        cell.cy(),
                        if won { 6.0 } else { 4.0 },
                        tone.with_alpha(if won { 1.0 } else { 0.75 }),
                    );
                }
            },
        ));
        self.table.set_columns(columns);
        self.table.set_bounds(TABLE);
        self.table.style.pinned_id = YOU;
        self.table.set_rows(Self::leaderboard());
        self.table.sort_by(1, SortOrder::Descending, false);
        self.table.set_focus(0, true);
        self.bars.title = "Hours played".to_string();
        self.bars.style.axis.unit = "h".to_string();
        self.bars.set_bounds(BAR);
        self.bars.set_categories(DAYS.map(String::from).to_vec());
        self.line.title = "Players online".to_string();
        self.line.set_bounds(LINE);
        self.line.set_labels(HOURS.map(String::from).to_vec());
        self.donut.title = "Library".to_string();
        self.donut.style.center_label = "Titles".to_string();
        self.donut.set_bounds(DONUT);
        self.deal(true);
        self.calendar.set_bounds(CALENDAR);
        self.calendar.set_today(CalendarDate {
            year: 2026,
            month: 10,
            day: 2,
        });
        self.calendar.set_marks(vec![
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 2,
                },
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 9,
                },
                status: Status::Success,
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 9,
                },
                status: Status::Warning,
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 14,
                },
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 17,
                },
                status: Status::Danger,
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 10,
                    day: 23,
                },
                status: Status::Success,
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 11,
                    day: 5,
                },
                ..CalendarMark::default()
            },
            CalendarMark {
                date: CalendarDate {
                    year: 2026,
                    month: 9,
                    day: 26,
                },
                status: Status::Warning,
                ..CalendarMark::default()
            },
        ]);
        // Maintenance windows: nothing can be booked then.
        self.calendar.disabled = Some(Rc::new(|date: CalendarDate| -> bool {
            date.day == 13 || date.day == 27
        }));
        let mut entries: Vec<TimelineEntry> = (0..7).map(|_| Default::default()).collect();
        entries[0].title = "Today".to_string();
        entries[0].group = true;
        entries[1].time = "21:14".to_string();
        entries[1].title = "Trophy earned".to_string();
        entries[1].body = "First light: finish a chapter without a lantern.".to_string();
        entries[1].status = Status::Success;
        entries[2].time = "20:02".to_string();
        entries[2].title = format!("{}{}", "Played ", self.context.catalog.at(1).title);
        entries[2].card_height = 52.0;
        entries[2].status = Status::Primary;
        entries[3].time = "18:40".to_string();
        entries[3].title = "Download stalled".to_string();
        entries[3].body = "The connection dropped at 62%. It resumes by itself.".to_string();
        entries[3].status = Status::Danger;
        entries[4].title = "Earlier".to_string();
        entries[4].group = true;
        entries[5].time = "Tue".to_string();
        entries[5].title = "Tobi Okafor joined your party".to_string();
        entries[5].status = Status::Accent;
        entries[6].time = "Mon".to_string();
        entries[6].title = "Update 1.4.2 installed".to_string();
        entries[6].body = "Faster loading and two new challenges.".to_string();
        entries[6].status = Status::Warning;
        self.feed.set_entries(entries);
        self.feed.set_bounds(TIMELINE);
        let mut about: Vec<DetailItem> = (0..9).map(|_| Default::default()).collect();
        about[0].label = "Application".to_string();
        about[0].header = true;
        about[1].label = "Version".to_string();
        about[1].value = "1.4.2".to_string();
        about[1].focusable = true;
        about[1].numeric = true;
        about[2].label = "Build".to_string();
        about[2].value = "8841".to_string();
        about[2].focusable = true;
        about[2].numeric = true;
        about[3].label = "Renderer".to_string();
        about[3].value = "OpenGL 4.6 core, instanced signed-distance shapes".to_string();
        about[4].label = "Licence".to_string();
        about[4].value = "GPL-3.0-or-later".to_string();
        about[5].label = "Session".to_string();
        about[5].header = true;
        about[6].label = "Signed in as".to_string();
        about[6].value = PLAYERS[0].to_string();
        about[7].label = "Save folder".to_string();
        about[7].value = "/data/homebrew/lantern-pass/saves/slot-3".to_string();
        about[7].focusable = true;
        about[8].label = "Connection".to_string();
        about[8].value = "Wired, 940 Mbps".to_string();
        about[8].color = default_theme().success;
        self.details.set_items(about);
        self.details.set_bounds(DETAILS);
    }

    fn leaderboard() -> Vec<TableRow> {
        const SCORES: [i32; 9] = [
            48210, 44975, 41300, 39880, 36420, 33150, 30990, 27640, 21875,
        ];
        const SECONDS: [i32; 9] = [6127, 5980, 7214, 6630, 8042, 5411, 7790, 9020, 6808];
        const FORM: [i32; 9] = [27, 23, 14, 28, 7, 21, 11, 6, 17];
        let mut rows: Vec<TableRow> = Vec::new();
        let mut add = |id: i32, name: &str, score: i32, seconds: i32, form: i32| {
            let mut row = TableRow {
                id,
                tag: form,
                ..TableRow::default()
            };
            row.cells.push(TableCell {
                text: name.to_string(),
                number: 0.0,
            });
            let text = format!("{}", score);
            row.cells.push(TableCell {
                text,
                number: score as f64,
            });
            let text = format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            );
            row.cells.push(TableCell {
                text,
                number: seconds as f64,
            });
            row.cells.push(TableCell {
                text: "".to_string(),
                number: 0.0,
            });
            rows.push(row);
        };
        for i in 0..PLAYERS.len() {
            add(i as i32, PLAYERS[i], SCORES[i], SECONDS[i], FORM[i]);
        }
        add(YOU, "You", 35010, 6394, 29);
        rows
    }

    /// The same components, another set of knobs.
    fn apply_variant(&mut self) {
        let v = &VARIANTS[self.variant as usize];
        let mut highlight = HighlightStyle::default();
        highlight.kind = v.highlight;

        self.table.style.lines = v.lines;
        self.table.style.highlight = highlight;
        self.table.style.multi_select = v.marks;
        self.table.style.rank = !v.marks;
        self.table.style.row_height = 40.0;
        self.table.style.header_height = 40.0;
        self.table.style.text_size = 21.0;
        self.table.style.header_size = 16.0;
        self.table.style.exits = EdgeExits {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        // Sizes changed: have the table lay its rows out again.
        let (rows, column, order) = (
            self.table.rows().to_vec(),
            self.table.sort_column(),
            self.table.sort_order(),
        );
        self.table.set_rows(rows);
        self.table.sort_by(column, order, false);
        for chart in [
            &mut self.bars.style.base,
            &mut self.line.style.base,
            &mut self.donut.style.base,
        ] {
            chart.panel = v.chart_panels;
            chart.exits = EdgeExits {
                up: true,
                down: true,
                left: true,
                right: true,
            };
        }
        self.bars.style.horizontal = v.horizontal;
        self.bars.style.layout = v.bars;
        self.bars.style.value_labels = v.value_labels && v.bars == BarLayout::Stacked;
        self.bars.style.highlight = highlight;
        if v.highlight == HighlightKind::Fill || v.highlight == HighlightKind::Bar {
            self.bars.style.highlight.kind = HighlightKind::Tint;
        } // a plate behind bars stays faint
        self.line.style.shape = v.line;
        self.line.style.area = v.area;
        self.line.style.points = v.points;
        self.donut.style.thickness = v.donut_thickness;
        self.donut.style.percent = v.percent;
        self.donut.style.base.legend = if self.variant == 2 {
            LegendPlacement::Bottom
        } else {
            LegendPlacement::Side
        };
        self.calendar.style.select = v.select;
        self.calendar.style.week_start = v.week;
        self.calendar.style.exits = EdgeExits {
            up: true,
            down: false,
            left: false,
            right: true,
        };
        self.calendar.style.highlight.kind = if v.highlight == HighlightKind::Bar {
            HighlightKind::Tint
        } else {
            HighlightKind::Ring
        };
        self.calendar.style.title_height = 38.0;
        self.calendar.style.weekday_height = 24.0;
        self.calendar.style.padding = 12.0;
        // A range and a single day are different answers: changing the
        // question starts again.
        if (v.select == CalendarSelect::Range) != self.ranged {
            self.calendar.clear_selection();
        }
        self.ranged = v.select == CalendarSelect::Range;
        self.feed.style.time = v.time;
        self.feed.style.node = v.node;
        self.feed.style.highlight = highlight;
        self.feed.style.panel = v.chart_panels;
        self.feed.style.exits = EdgeExits {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        self.feed.style.title_size = 21.0;
        self.feed.style.padding_y = 8.0;
        self.feed.style.group_height = 34.0;
        self.details.style.layout = v.details;
        self.details.style.highlight = highlight;
        self.details.style.panel = v.chart_panels;
        self.details.style.exits = EdgeExits {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        self.details.style.columns = 3;
        self.details.style.row_height = 40.0;
        self.details.style.header_height = 36.0;
        self.details.style.value_size = 21.0;
        self.details.style.padding_y = 6.0;
        self.details.set_items(self.details.items().to_vec());
        // Both wrap text, and wrapping needs the fonts: lay them out now so
        // the first frame after a restyle is already right.
        self.feed.measure(&self.context.fonts);
        self.details.measure(&self.context.fonts);
        let (context, theme, feed) = (self.context.clone(), self.theme, self.feed.style);
        self.feed.card = Some(Rc::new(
            move |canvas: &Canvas<'_>, area: Rect, _: &TimelineEntry, _: i32, focus: f32| {
                // The card of the "played" entry: a cover and two lines.
                let paint = Painter::new(canvas.list, canvas.fonts, &theme, canvas.glass);
                let item = context.catalog.at(1);
                let art = Rect::new(area.x, area.y, area.h, area.h);
                let radius = theme.radius.min(8.0);
                if item.cover != 0 {
                    canvas.list.image(
                        item.cover,
                        art,
                        CANVAS_UV,
                        Color::rgb(0xffffff, 1.0),
                        radius,
                    );
                } else {
                    canvas.list.gradient_rect(art, radius, item.mid, item.dark);
                }
                let on_panel = feed.panel;
                let ink = inks(&paint, on_panel);
                let strong =
                    Highlight::text_color_resting(&feed.base, feed.highlight, focus, ink.text);
                let x = art.x + art.w + 14.0;
                let room = area.x + area.w - x;
                paint.body(
                    &fit_body(
                        &paint,
                        &format!("{}, {}", item.genre, item.studio),
                        19.0,
                        room,
                    ),
                    x,
                    area.y + 21.0,
                    19.0,
                    mix(ink.muted, strong, focus * 0.6),
                    Align::Left,
                );
                let text = format!("{} h played, chapter 4 of 9", item.hours);
                paint.body(
                    &fit_body(&paint, &text, 19.0, room),
                    x,
                    area.y + 45.0,
                    19.0,
                    mix(ink.muted, strong, focus * 0.6),
                    Align::Left,
                );
            },
        ));
        self.shared.set((self.theme, self.table.style.panel));
        self.timer.style.shape = v.timer;
        self.timer.style.align = Align::Center;
        self.timer.style.warning_at = 30.0;
        self.timer.set_bounds(TIMER);
        self.storage.style.header = false;
        self.storage.style.spacing = 6.0;
        self.storage.style.exits = EdgeExits {
            up: false,
            down: true,
            left: false,
            right: false,
        };
        self.status.style.battery_percent = self.variant == 1;
        self.status.style.panel = self.variant != 2;
        self.activate();
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng >> 8) as f32 / 16777216.0
    }

    /// New figures for the charts and the drive. Nothing is redrawn: each
    /// component is told the new values and eases to them.
    fn deal(&mut self, snap: bool) {
        let mut solo = ChartSeries {
            name: "Solo".to_string(),
            ..ChartSeries::default()
        };
        let mut shared = ChartSeries {
            name: "Co-op".to_string(),
            ..ChartSeries::default()
        };
        for i in 0..DAYS.len() {
            let weekend = if i >= 5 { 2.0 } else { 0.0 };
            solo.values
                .push((1.0 + weekend + 4.0 * self.random()).round());
            shared.values.push((weekend + 3.0 * self.random()).round());
        }
        self.bars
            .set_series(vec![solo.clone(), shared.clone()], snap);
        let mut today = ChartSeries {
            name: "Today".to_string(),
            ..ChartSeries::default()
        };
        let mut before = ChartSeries {
            name: "Last week".to_string(),
            ..ChartSeries::default()
        };
        let mut level = 500.0 + 400.0 * self.random();
        for i in 0..HOURS.len() {
            // Quiet at night, busy in the evening.
            let daytime = 0.35 + 0.65 * i as f32 / 7.0;
            level = (level + (self.random() - 0.35) * 700.0).clamp(200.0, 2600.0);
            today.values.push((level * daytime).round());
            before
                .values
                .push(((900.0 + 900.0 * self.random()) * daytime).round());
        }
        self.line
            .set_series(vec![today.clone(), before.clone()], snap);
        let slices = vec![
            DonutSlice {
                label: "Action".to_string(),
                value: (8.0 + 10.0 * self.random()).round(),
                ..DonutSlice::default()
            },
            DonutSlice {
                label: "Racing".to_string(),
                value: (3.0 + 6.0 * self.random()).round(),
                ..DonutSlice::default()
            },
            DonutSlice {
                label: "Puzzle".to_string(),
                value: (4.0 + 8.0 * self.random()).round(),
                ..DonutSlice::default()
            },
            DonutSlice {
                label: "RPG".to_string(),
                value: (2.0 + 5.0 * self.random()).round(),
                ..DonutSlice::default()
            },
        ];
        self.donut.set_slices(slices, snap);
        let categories = vec![
            StorageCategory {
                label: "Games".to_string(),
                value: (280.0 + 180.0 * self.random()).round(),
                ..StorageCategory::default()
            },
            StorageCategory {
                label: "Media".to_string(),
                value: (60.0 + 70.0 * self.random()).round(),
                ..StorageCategory::default()
            },
            StorageCategory {
                label: "Captures".to_string(),
                value: (30.0 + 50.0 * self.random()).round(),
                ..StorageCategory::default()
            },
            StorageCategory {
                label: "Saves".to_string(),
                value: (6.0 + 12.0 * self.random()).round(),
                ..StorageCategory::default()
            },
        ];
        self.storage.set_categories(categories, snap);
    }

    fn advance(&mut self, dt: f32) {
        // The controller runs down, is plugged in, fills up, and again.
        if self.charging {
            self.battery += 0.07 * dt;
            self.charging = self.battery < 0.98;
        } else {
            self.battery -= 0.018 * dt;
            self.charging = self.battery < 0.12;
        }
        self.status.set_battery(self.battery, self.charging);
        const SIGNAL: [i32; 8] = [4, 3, 4, 2, 3, 0, 3, 4];
        self.status
            .set_signal(SIGNAL[((self.clock / 3.5) as i32 % 8) as usize]);
        self.status
            .set_player(1, self.clock > 1.5, Color::new(0.0, 0.0, 0.0, 0.0));
        self.status
            .set_player(2, self.clock % 14.0 > 7.0, Color::new(0.0, 0.0, 0.0, 0.0));
        let minutes = 21 * 60 + 47 + (self.clock / 60.0) as i32;
        let text = format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60);
        self.status.clock = text.clone();
        // What a component last reported stays in the strip for a moment.
        self.note_time -= dt;
        self.status.title = if self.note_time > 0.0 {
            self.note.clone()
        } else {
            "Lantern Pass".to_string()
        };
        // The match starts, and the next one is announced.
        if self.timer.finished() {
            self.rest += dt;
            if self.rest > 3.0 {
                self.rest = 0.0;
                self.timer.start(40.0);
            }
        }
    }

    fn say(&mut self, text: String) {
        self.note = text;
        self.note_time = 3.0;
    }

    fn say_sort(&mut self) {
        let column = self.table.sort_column();
        if column < 0 {
            self.say("Table: unsorted".to_string());
            return;
        }
        self.say(format!(
            "{}{}{}",
            "Sorted by ",
            self.table.columns()[column as usize].title,
            if self.table.sort_order() == SortOrder::Ascending {
                ", ascending"
            } else {
                ", descending"
            }
        ));
    }

    fn activate(&mut self) {
        self.storage.set_active(self.focus == ITEM_STORAGE);
        self.table.set_active(self.focus == ITEM_TABLE);
        self.bars.set_active(self.focus == ITEM_BAR);
        self.line.set_active(self.focus == ITEM_LINE);
        self.donut.set_active(self.focus == ITEM_DONUT);
        self.calendar.set_active(self.focus == ITEM_CALENDAR);
        self.feed.set_active(self.focus == ITEM_TIMELINE);
        self.details.set_active(self.focus == ITEM_DETAILS);
    }

    /// The focused component takes the input; when it reports that the focus
    /// left through an edge, the neighbour on that side gets it.
    fn route(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let mut event = Event::None;
        let mut exit = Direction::None;
        match self.focus {
            it if it == ITEM_STORAGE => {
                event = self.storage.handle(input, feedback);
                exit = self.storage.exit();
            }
            it if it == ITEM_TABLE => {
                event = self.table.handle(input, feedback);
                exit = self.table.exit();
                if event == Event::Changed && !self.table.in_header() {
                    let text = format!("Table: {} marked", self.table.selected_count());
                    self.say(text);
                } else if event == Event::Changed {
                    self.say_sort();
                } else if event == Event::Activated {
                    self.say(format!(
                        "{}{}",
                        "Activated: ",
                        self.table.rows()[self.table.focus() as usize].cells[0].text
                    ));
                }
            }
            it if it == ITEM_BAR => {
                event = self.bars.handle(input, feedback);
                exit = self.bars.exit();
            }
            it if it == ITEM_LINE => {
                event = self.line.handle(input, feedback);
                exit = self.line.exit();
            }
            it if it == ITEM_DONUT => {
                event = self.donut.handle(input, feedback);
                exit = self.donut.exit();
            }
            it if it == ITEM_CALENDAR => {
                event = self.calendar.handle(input, feedback);
                exit = self.calendar.exit();
                if event == Event::Changed {
                    self.say_selection();
                }
            }
            it if it == ITEM_TIMELINE => {
                event = self.feed.handle(input, feedback);
                exit = self.feed.exit();
                if event == Event::Activated {
                    self.say(format!(
                        "{}{}",
                        "Opened: ",
                        self.feed.entries()[self.feed.focus() as usize].title
                    ));
                }
            }
            it if it == ITEM_DETAILS => {
                event = self.details.handle(input, feedback);
                exit = self.details.exit();
                if event == Event::Activated {
                    self.say(format!(
                        "{}{}",
                        "Copied: ",
                        self.details.items()[self.details.focus() as usize].value
                    ));
                }
            }
            _ => {}
        }
        if event != Event::None || exit == Direction::None {
            return;
        }
        let side = exit as i32 - Direction::Up as i32;
        let next = NEIGHBOURS[self.focus as usize][side as usize];
        if next < 0 {
            let at = ITEM_RECTS[self.focus as usize].cx();
            refuse(feedback, &self.own_base, input, &mut self.edge, at);
            return;
        }
        self.focus = next;
        self.arrive(exit);
        self.activate();
        play_cue(
            feedback,
            &self.own_base,
            self.own_base.sounds.move_,
            ITEM_RECTS[self.focus as usize].cx(),
            if self.focus < ITEM_CALENDAR {
                1.04
            } else {
                0.96
            },
            1.0,
        );
    }

    /// A chart entered from one side starts at that side, so crossing the
    /// dashboard is one unbroken walk.
    fn arrive(&mut self, travel: Direction) {
        let forward = travel == Direction::Right || travel == Direction::Down;
        let along_bars = if self.bars.style.horizontal {
            travel == Direction::Up || travel == Direction::Down
        } else {
            travel == Direction::Left || travel == Direction::Right
        };
        if self.focus == ITEM_BAR && along_bars {
            self.bars
                .set_focus(if forward { 0 } else { 99 }, if forward { 0 } else { 99 });
        } else if self.focus == ITEM_LINE
            && (travel == Direction::Left || travel == Direction::Right)
        {
            self.line.set_focus(if forward { 0 } else { 99 });
        } else if self.focus == ITEM_DONUT && travel == Direction::Right {
            self.donut.set_focus(0);
        }
    }

    fn say_selection(&mut self) {
        let name = |date: CalendarDate| -> String {
            let text = format!("{}-{:02}-{:02}", date.year, date.month, date.day);
            text
        };
        if self.calendar.has_range() {
            self.say(format!(
                "Range: {} to {}",
                name(self.calendar.range_start()),
                name(self.calendar.range_end())
            ));
        } else if self.calendar.style.select == CalendarSelect::Range {
            self.say(format!(
                "Range starts {}; confirm the end",
                name(self.calendar.selected())
            ));
        } else {
            self.say(format!("Selected: {}", name(self.calendar.selected())));
        }
    }
}

impl Page for DataPage {
    fn title(&self) -> &'static str {
        "Data"
    }

    fn summary(&self) -> &'static str {
        "A table, charts, a calendar, a feed, a spec sheet and status widgets"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        let base = |style: &mut ComponentStyle| {
            style.theme = *theme;
            style.reduced_motion = reduced_motion;
        };
        base(&mut self.own_base);
        base(&mut self.status.style.base);
        base(&mut self.timer.style.base);
        base(&mut self.storage.style.base);
        base(&mut self.table.style.base);
        base(&mut self.bars.style.base.base);
        base(&mut self.line.style.base.base);
        base(&mut self.donut.style.base.base);
        base(&mut self.calendar.style.base);
        base(&mut self.feed.style.base);
        base(&mut self.details.style.base);
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.storage.enter();
        self.table.enter();
        self.bars.enter();
        self.line.enter();
        self.donut.enter();
        self.calendar.enter();
        self.feed.enter();
        self.details.enter();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.age += dt;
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
        } else if input.is_pressed(Action::North) {
            if self.focus == ITEM_TABLE {
                if self.table.cycle_sort(feedback) == Event::Changed {
                    self.say_sort();
                }
            } else {
                self.deal(false);
                self.feed.enter();
                play_cue(
                    feedback,
                    &self.own_base,
                    self.own_base.sounds.activate,
                    ITEM_RECTS[self.focus as usize].cx(),
                    1.0,
                    1.0,
                );
                self.say("New data: the values ease to it".to_string());
            }
        } else {
            self.route(input, feedback);
        }
        self.advance(dt);
        self.status.update(dt);
        self.timer.update_feedback(dt, feedback);
        self.storage.update(dt);
        self.table.update(dt);
        self.bars.update(dt);
        self.line.update(dt);
        self.donut.update(dt);
        self.calendar.update(dt);
        self.feed.update(dt);
        self.details.update(dt);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let shown = cubic_out(self.age / 0.3);
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        canvas.list.push_opacity(shown);
        for item in ITEM_TABLE..ITEMS {
            let active = item == self.focus;
            let r = ITEM_RECTS[item as usize];
            paint.label(
                &fit_label(&paint, CAPTIONS[item as usize], 20.0, r.w),
                r.x + (if active { nudge } else { 0.0 }),
                if item < ITEM_CALENDAR {
                    CAPTION_A
                } else {
                    CAPTION_B
                },
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
        }
        canvas.list.pop_opacity();
        self.status.draw(canvas);
        self.timer.draw(canvas);
        self.storage.draw(canvas);
        self.table.draw(canvas);
        self.calendar.draw(canvas);
        self.feed.draw(canvas);
        self.details.draw(canvas);
        self.donut.draw(canvas);
        // The charts with a readout go last: the bubble may reach past its
        // panel, and must not slip under a neighbour.
        if self.focus == ITEM_BAR {
            self.line.draw(canvas);
            self.bars.draw(canvas);
        } else {
            self.bars.draw(canvas);
            self.line.draw(canvas);
        }
    }

    fn hints(&self) -> &[Hint] {
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_data_page(context: &Context) -> Box<dyn Page> {
    Box::new(DataPage::new(context))
}
