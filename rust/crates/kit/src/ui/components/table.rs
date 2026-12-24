// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Table, a sortable data grid.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::components::data_common::{
    Inks, draw_focus, draw_number, fit_number, ground_color, inks, row_visibility, rule_color,
    visible_on,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;

/// One column, as data.
#[derive(Clone)]
pub struct TableColumn {
    pub title: String,
    /// fixed width in pixels; 0 shares what is left by `flex`
    pub width: f32,
    /// this column's share of the width the fixed ones leave
    pub flex: f32,
    pub align: Align,
    /// set in the number face; sorts by TableCell::number
    pub numeric: bool,
    /// the label face instead of the body face (a name column)
    pub strong: bool,
    pub sortable: bool,
    /// draws the cell instead of its text
    pub cell: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TableRow, f32)>>,
}

impl Default for TableColumn {
    fn default() -> Self {
        Self {
            title: String::new(),
            width: 0.0,
            flex: 1.0,
            align: Align::Left,
            numeric: false,
            strong: false,
            sortable: true,
            cell: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct TableCell {
    pub text: String,
    /// what a numeric column sorts by
    pub number: f64,
}

#[derive(Clone, Default)]
pub struct TableRow {
    /// stable across set_rows(): keys the row's position, focus and mark
    pub id: i32,
    pub cells: Vec<TableCell>,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl TableRow {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        id: 0,
        cells: Vec::new(),
        disabled: false,
        tag: 0,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SortOrder {
    #[default]
    None,
    Ascending,
    Descending,
}

impl SortOrder {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::None, Self::Ascending, Self::Descending];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TableLines {
    /// nothing between rows
    #[default]
    Plain,
    /// every second row on a faint band
    Zebra,
    /// hairlines between rows
    Dividers,
}

impl TableLines {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Plain, Self::Zebra, Self::Dividers];
}

#[derive(Clone, Copy)]
pub struct TableStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    pub header_height: f32,
    /// inside the table, left and right
    pub padding: f32,
    /// between columns
    pub column_gap: f32,
    /// between the panel and the rows (panel = true)
    pub panel_padding: f32,
    /// the leading rank column (rank = true)
    pub rank_width: f32,
    /// the selection mark column (multi_select = true)
    pub mark_width: f32,
    /// between the rows and the pinned row
    pub pinned_gap: f32,
    pub text_size: f32,
    pub header_size: f32,
    pub highlight: HighlightStyle,
    pub lines: TableLines,
    /// a themed panel behind the table
    pub panel: bool,
    /// the sticky header row
    pub header: bool,
    /// a leading column with each row's place in the order
    pub rank: bool,
    /// shown only when the rows overflow
    pub scroll_thumb: bool,
    /// a row cut by the view is hidden until this share of it shows
    pub edge_fade: f32,
    /// confirm marks a row (Event::changed) instead of activating it
    pub multi_select: bool,
    /// the id of a row repeated under the others ("you"); -1: none
    pub pinned_id: i32,
    /// cycling a column's order passes through "unsorted"
    pub unsorted_step: bool,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
}

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 52.0,
            header_height: 46.0,
            padding: 18.0,
            column_gap: 18.0,
            panel_padding: 12.0,
            rank_width: 52.0,
            mark_width: 44.0,
            pinned_gap: 8.0,
            text_size: 22.0,
            header_size: 17.0,
            highlight: HighlightStyle::default(),
            lines: TableLines::Zebra,
            panel: true,
            header: true,
            rank: false,
            scroll_thumb: true,
            edge_fade: 0.5,
            multi_select: false,
            pinned_id: -1,
            unsorted_step: false,
            exits: EdgeExits::default(),
            entrance_step: 0.03,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct TableColumnSpot {
    pub x: f32,
    pub w: f32,
}

impl TableColumnSpot {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { x: 0.0, w: 0.0 };
}

/// A data grid for leaderboards and file lists: columns as data, a header
/// that stays put, rows that scroll under one gliding highlight, and sorting
/// that moves every row to its new place instead of redrawing the list.
///
///   ui::Table table;
///   table.style.theme = theme;
///   table.style.rank = true;
///   table.set_columns({{"Player", 0, 2}, {"Score", 120, 1, gfx::Align::right, true}});
///   table.set_rows(rows);                    // ids key the rows
///   table.set_bounds({96, 300, 620, 400});
///   table.sort_by(1, ui::SortOrder::descending, false);
///   ...
///   if (input.is_pressed(Action::north)) table.cycle_sort(feedback);
///   else if (table.handle(input, feedback) == ui::Event::activated) open(table.focus());
///
/// Up from the first row enters the header: there left and right move a column
/// cursor and confirm sorts by that column.
#[derive(Clone)]
pub struct Table {
    pub style: TableStyle,
    columns: Vec<TableColumn>,
    rows: Vec<TableRow>,
    /// place -> row
    order: Vec<i32>,
    /// per row: its top in content space
    tops: Vec<Bounce>,
    /// per row: 0..1 selected
    marks: Vec<Spring>,
    selected: Vec<bool>,
    bounds: Rect,
    place: i32,
    cursor: i32,
    in_header: bool,
    sort_column: i32,
    sort_order: SortOrder,
    active: bool,
    age: f32,
    exit: Direction,
    /// over the rows, in content space
    highlight: Highlight,
    /// over the header cells
    column: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    header_amount: Spring,
    /// 0 points up (ascending), 1 down
    arrow: Spring,
    press: Pulse,
    /// a flash on the header when the order changes
    sorted: Pulse,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            style: TableStyle::default(),
            columns: Vec::new(),
            rows: Vec::new(),
            order: Vec::new(),
            tops: Vec::new(),
            marks: Vec::new(),
            selected: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 640.0, 400.0),
            place: 0,
            cursor: 0,
            in_header: false,
            sort_column: -1,
            sort_order: SortOrder::None,
            active: true,
            age: 10.0,
            exit: Direction::None,
            highlight: Highlight::default(),
            column: Highlight::default(),
            scroll: Scroller::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            header_amount: Spring::default(),
            arrow: Spring::default(),
            press: Pulse::default(),
            sorted: Pulse::default(),
        }
    }
}

impl Table {
    pub fn set_columns(&mut self, columns: Vec<TableColumn>) {
        self.columns = columns;
        if self.sort_column >= self.columns.len() as i32 {
            self.sort_column = -1;
            self.sort_order = SortOrder::None;
        }
        self.cursor = self.next_sortable(-1, 1).max(0);
        self.reorder(false);
        self.retarget(true);
    }

    pub fn columns(&self) -> &[TableColumn] {
        &self.columns
    }

    /// Rows whose id was there before keep their position on screen, their
    /// mark and the focus, so new data slides into place.
    pub fn set_rows(&mut self, rows: Vec<TableRow>) {
        let focused = self.focus();
        let focused_id = if focused >= 0 {
            self.rows[focused as usize].id
        } else {
            -1
        };
        let had_rows = !self.rows.is_empty();
        let mut tops = vec![Bounce::default(); rows.len()];
        let mut marks = vec![Spring::default(); rows.len()];
        let mut selected = vec![false; rows.len()];
        let mut known = vec![false; rows.len()];
        let mut focus_row: i32 = -1;
        for i in 0..rows.len() {
            for old in 0..self.rows.len() {
                if self.rows[old].id != rows[i].id {
                    continue;
                }
                tops[i] = self.tops[old];
                marks[i] = self.marks[old];
                selected[i] = self.selected[old];
                known[i] = true;
                break;
            }
            if rows[i].id == focused_id && focus_row < 0 {
                focus_row = i as i32;
            }
        }
        self.rows = rows;
        self.tops = tops;
        self.marks = marks;
        self.selected = selected;
        self.place = self.place.max(0).min((self.rows.len() as i32 - 1).max(0));
        self.order.clear();
        self.reorder(had_rows);
        // A row that was not there before has no old place to come from.
        for i in 0..self.rows.len() {
            if !known[i] {
                let to = self.tops[i].target;
                self.tops[i].snap(to);
            }
        }
        if focus_row >= 0 {
            self.place = self.place_of(focus_row);
        }
        self.retarget(!had_rows);
    }

    pub fn rows(&self) -> &[TableRow] {
        &self.rows
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The focused row, as an index into rows(); -1 when there are none.
    pub fn focus(&self) -> i32 {
        if self.order.is_empty() || self.place < 0 || self.place >= self.order.len() as i32 {
            return -1;
        }
        self.order[self.place as usize]
    }

    /// Its place in the shown order, from 0.
    pub fn focus_place(&self) -> i32 {
        self.place
    }

    /// Where a row is in the shown order, from 0.
    pub fn place_of(&self, row: i32) -> i32 {
        for i in 0..self.order.len() {
            if self.order[i] == row {
                return i as i32;
            }
        }
        -1
    }

    /// Moves the focus to a row without sound; snap skips the glide.
    pub fn set_focus(&mut self, row: i32, snap: bool) {
        let place = self.place_of(row);
        if place < 0 {
            return;
        }
        self.place = place;
        self.in_header = false;
        self.retarget(snap);
    }

    pub fn in_header(&self) -> bool {
        self.in_header
    }

    pub fn column_cursor(&self) -> i32 {
        self.cursor
    }

    pub fn sort_column(&self) -> i32 {
        self.sort_column
    }

    pub fn sort_order(&self) -> SortOrder {
        self.sort_order
    }

    /// Sorts without sound. animate = false places the rows at once.
    pub fn sort_by(&mut self, column: i32, mut order: SortOrder, animate: bool) {
        if column < 0 || column >= self.columns.len() as i32 {
            order = SortOrder::None;
        }
        self.sort_order = order;
        self.sort_column = if order == SortOrder::None { -1 } else { column };
        if order != SortOrder::None {
            self.arrow.target = if order == SortOrder::Descending {
                1.0
            } else {
                0.0
            };
        }
        if !animate {
            self.arrow.snap(self.arrow.target);
        }
        self.reorder(animate && !self.style.base.reduced_motion);
        self.retarget(!animate);
    }

    /// The dedicated sort action: in the header it turns the cursor's column
    /// over; among the rows it steps through every sortable column and order.
    pub fn cycle_sort(&mut self, feedback: &mut Feedback) -> Event {
        if self.in_header {
            return self.turn(self.cursor, feedback);
        }
        if self.sort_column < 0 {
            return self.turn(self.next_sortable(-1, 1).max(0), feedback);
        }
        let column = &self.columns[self.sort_column as usize];
        if self.sort_order == first_order(column) {
            return self.turn(self.sort_column, feedback);
        }
        let mut next = self.next_sortable(self.sort_column, 1);
        if next < 0 {
            next = self.next_sortable(-1, 1);
        }
        if next == self.sort_column {
            return self.turn(next, feedback);
        }
        // Another column always starts with its first order.
        self.sort_column = -1;
        self.turn(next, feedback)
    }

    pub fn selected(&self, row: i32) -> bool {
        row >= 0 && row < self.selected.len() as i32 && self.selected[row as usize]
    }

    pub fn set_selected(&mut self, row: i32, selected: bool) {
        if row >= 0 && row < self.selected.len() as i32 {
            self.selected[row as usize] = selected;
        }
    }

    pub fn selected_count(&self) -> i32 {
        self.selected.iter().filter(|x| **x).count() as i32
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// A move past the edge: out, where the style allows it, or refused.
    fn leave(&mut self, input: &InputFrame, feedback: &mut Feedback, x: f32) -> Event {
        if self.style.exits.allows(input.nav) {
            self.exit = input.nav;
            return Event::None;
        }
        let pulse = if self.in_header {
            self.column.refusal()
        } else {
            self.highlight.refusal()
        };
        refuse(feedback, &self.style.base, input, pulse, x)
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.rows.is_empty() || self.columns.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();
        if self.in_header {
            if input.nav == Direction::Left || input.nav == Direction::Right {
                let next = self.next_sortable(
                    self.cursor,
                    if input.nav == Direction::Right { 1 } else { -1 },
                );
                if next < 0 {
                    return self.leave(input, feedback, x);
                }
                self.cursor = next;
                self.retarget(false);
                let along = self.cursor as f32 / ((self.columns.len() - 1) as f32).max(1.0);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    self.column.rect(0.0).x,
                    lerp(0.97, 1.05, along),
                    1.0,
                );
                return Event::Moved;
            }
            if input.nav == Direction::Down {
                self.in_header = false;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    x,
                    1.0,
                    1.0,
                );
                return Event::Moved;
            }
            if input.nav == Direction::Up {
                return self.leave(input, feedback, x);
            }
            if input.is_pressed(Action::Confirm) {
                return self.turn(self.cursor, feedback);
            }
        } else {
            if input.nav == Direction::Up || input.nav == Direction::Down {
                let next = self.place + (if input.nav == Direction::Down { 1 } else { -1 });
                if next < 0 && self.style.header && self.next_sortable(-1, 1) >= 0 {
                    // The header is the row above the first: the cursor starts on
                    // the column the table is sorted by.
                    self.in_header = true;
                    if self.sort_column >= 0 {
                        self.cursor = self.sort_column;
                    }
                    self.retarget(false);
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.move_,
                        x,
                        1.08,
                        1.0,
                    );
                    return Event::Moved;
                }
                if next < 0 || next >= self.rows.len() as i32 {
                    return self.leave(input, feedback, x);
                }
                self.place = next;
                self.retarget(false);
                let along = self.place as f32 / ((self.rows.len() - 1) as f32).max(1.0);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    x,
                    lerp(1.05, 0.95, along),
                    1.0,
                );
                return Event::Moved;
            }
            if input.nav == Direction::Left || input.nav == Direction::Right {
                return self.leave(input, feedback, x);
            }
            if input.is_pressed(Action::Confirm) {
                let row = self.focus();
                if row < 0 || self.rows[row as usize].disabled {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                self.press.trigger(1.0);
                if self.style.multi_select {
                    let now = !self.selected[row as usize];
                    self.selected[row as usize] = now;
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.change,
                        x,
                        if now { 1.06 } else { 0.94 },
                        1.0,
                    );
                    return Event::Changed;
                }
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                if self.style.base.sounds.rumble > 0.0 {
                    feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
                }
                return Event::Activated;
            }
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    /// The edge the focus left through on the last handle() (see
    /// TableStyle::exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        // A knob (the row height, the panel) may have changed since the rows
        // were placed: their targets and the highlight's follow the style.
        for place in 0..self.order.len() {
            self.tops[self.order[place] as usize].target = place as f32 * self.style.row_height;
        }
        if !self.rows.is_empty() && !self.columns.is_empty() {
            self.retarget(false);
        }
        self.highlight.update(dt, &self.style.base);
        self.column.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.header_amount.target = if self.in_header { 1.0 } else { 0.0 };
        self.header_amount.update(dt, 20.0);
        self.arrow.update(dt, 16.0);
        // Rows travel a little slower than the focus does, so the eye can follow
        // them, and never so bouncy that two rows swap twice.
        let omega = (self.style.base.omega() * 0.6).max(9.0).min(60.0);
        let damping = self.style.base.damping().max(0.8);
        for top in &mut self.tops {
            top.update(dt, omega, damping);
        }
        {
            let mut i: usize = 0;
            while i < self.marks.len() {
                self.marks[i].target = if self.selected[i] { 1.0 } else { 0.0 };
                self.marks[i].update(dt, 20.0);
                i += 1;
            }
        }
        self.press.update(dt, 10.0);
        self.sorted.update(dt, 5.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.columns.is_empty() {
            return;
        }
        let in_ = self.inner();
        let area = self.view();
        let columns = self.layout();
        let ink = inks(&paint, self.style.panel);
        let rows = self.rows.len() as f32;
        let content = rows * self.style.row_height;
        let scroll = self.scroll.offset();
        let overflow = content > area.h + 0.5;
        let count = self.order.len() as i32;
        let mark = visible_on(
            theme,
            if theme.focus.a > 0.6 {
                theme.focus
            } else {
                theme.primary
            },
            self.style.panel,
        );
        let entrance = |place: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, place, self.style.entrance_step, 0.32)
        };
        // ---- header ----
        if self.style.header {
            let header = self.header_rect();
            let size = self.style.header_size;
            let baseline = header.cy() + size * 0.35;
            if self.sort_column >= 0 && self.sorted.value > 0.01 {
                let column = columns[self.sort_column as usize];
                paint.fill(
                    Rect::new(
                        column.x - 8.0,
                        header.y + 4.0,
                        column.w + 16.0,
                        header.h - 8.0,
                    ),
                    theme.radius.min(8.0),
                    mark.with_alpha(0.3 * self.sorted.value),
                );
            }
            let mut look = self.style.highlight;
            if look.kind != HighlightKind::Ring {
                look.kind = HighlightKind::Tint;
            }
            self.column.draw(
                canvas,
                &self.style.base,
                look,
                self.header_amount.value * self.active_amount.value,
            );
            if self.style.rank {
                let x = in_.x
                    + self.style.padding
                    + (if self.style.multi_select {
                        self.style.mark_width
                    } else {
                        0.0
                    });
                paint.label(
                    "#",
                    x + (self.style.rank_width - 14.0) * 0.5,
                    baseline,
                    size,
                    ink.muted,
                    Align::Center,
                );
            }
            for c in 0..self.columns.len() {
                let column = &self.columns[c];
                let at = columns[c];
                if at.w <= 1.0 {
                    continue;
                }
                let sorted = c as i32 == self.sort_column;
                const ARROW: f32 = 20.0; // the arrow and its gap
                let title = fit_label(
                    &paint,
                    &column.title,
                    size,
                    at.w - (if sorted { ARROW } else { 0.0 }),
                );
                let width = paint.label_width(&title, size);
                let color = if sorted { ink.text } else { ink.muted };
                // The arrow follows the title, on the side the column is not
                // aligned to, so right-aligned figures keep their edge.
                let mut text_x = at.x;
                let mut arrow_x = at.x + width + 12.0;
                if column.align == Align::Right {
                    text_x = at.x + at.w;
                    arrow_x = at.x + at.w - width - 12.0;
                } else if column.align == Align::Center {
                    text_x = at.x + at.w * 0.5 - (if sorted { ARROW * 0.5 } else { 0.0 });
                    arrow_x = text_x + width * 0.5 + 12.0;
                }
                paint.label(&title, text_x, baseline, size, color, column.align);
                if sorted {
                    list.triangle(
                        Rect::new(arrow_x - 6.0, header.cy() - 5.0, 12.0, 10.0),
                        mark,
                        0.0,
                        self.arrow.value * PI,
                    );
                }
            }
            list.rounded_rect(
                Rect::new(in_.x + 4.0, header.y + header.h - 1.5, in_.w - 8.0, 1.5),
                0.0,
                rule_color(&paint, self.style.panel, 1.6),
            );
        }
        // ---- rows ----
        let visibility = |row: Rect| -> f32 { row_visibility(row, area, self.style.edge_fade) };
        let bleed = if self.style.highlight.kind == HighlightKind::Glow {
            30.0
        } else {
            10.0
        };
        // Above, the header is in the way; below, a ring may need the room.
        list.push_clip(Rect::new(
            in_.x - bleed,
            area.y - 1.0,
            in_.w + 2.0 * bleed,
            area.h + 1.0 + (if overflow { 2.0 } else { bleed }),
        ));
        let pinned = self.pinned_row();
        for place in 0..count {
            let slot = Rect::new(
                in_.x,
                area.y + place as f32 * self.style.row_height - scroll,
                in_.w,
                self.style.row_height,
            );
            let alpha = visibility(slot) * entrance(place);
            if alpha <= 0.0 || slot.y > area.y + area.h || slot.y + slot.h < area.y {
                continue;
            }
            if self.style.lines == TableLines::Zebra && place % 2 == 1 {
                paint.fill(
                    slot,
                    theme.radius.min(8.0),
                    ink.muted.with_alpha(0.1 * alpha),
                );
            } else if self.style.lines == TableLines::Dividers && place + 1 < count {
                list.rounded_rect(
                    Rect::new(
                        slot.x + self.style.padding,
                        slot.y + slot.h - 0.75,
                        slot.w - 2.0 * self.style.padding,
                        1.5,
                    ),
                    0.0,
                    rule_color(&paint, self.style.panel, alpha),
                );
            }
        }
        if pinned >= 0 {
            // The pinned row is also marked where it stands among the others.
            let row = self.row_rect(pinned);
            let alpha = visibility(row) * entrance(self.place_of(pinned));
            if alpha > 0.0 && row.y < area.y + area.h && row.y + row.h > area.y {
                paint.fill(row, theme.radius.min(8.0), mark.with_alpha(0.16 * alpha));
            }
        }
        // The highlight is kept in content space; bring it to the screen here.
        list.push_transform(1.0, 0.0, 0.0, in_.x, area.y - scroll);
        if count > 0 {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value;
            // In the header the rows keep a faint mark of where the focus was.
            draw_focus(
                canvas,
                &self.style.base,
                &self.highlight,
                look,
                self.active_amount.value * (1.0 - self.header_amount.value),
                entrance(self.place),
            );
        }
        list.pop_transform();
        for place in 0..count {
            let row = self.order[place as usize];
            let rect = self.row_rect(row);
            let shown = entrance(place);
            let alpha = visibility(rect) * shown;
            if alpha <= 0.0 || rect.y > area.y + area.h || rect.y + rect.h < area.y {
                continue;
            }
            list.push_opacity(alpha);
            let slide = if self.style.base.reduced_motion {
                0.0
            } else {
                14.0 * (1.0 - shown)
            };
            list.push_transform(1.0, 0.0, 0.0, 0.0, slide);
            let focus = self.highlight.coverage(Rect::new(
                0.0,
                self.tops[row as usize].value,
                in_.w,
                self.style.row_height,
            )) * self.active_amount.value
                * (1.0 - self.header_amount.value);
            self.draw_cells(canvas, &paint, &columns, rect, row, place, focus, ink);
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        // ---- the pinned row ----
        if pinned >= 0 {
            let rect = self.pinned_rect();
            let radius = paint.control_radius(rect).min(12.0);
            list.push_opacity(cubic_out(self.age / 0.3));
            paint.well(rect, radius, theme.surface_high);
            let inset = theme.border.max(0.0) + 4.0;
            paint.fill(
                Rect::new(
                    rect.x + inset,
                    rect.y + inset + 4.0,
                    5.0,
                    rect.h - 2.0 * inset - 8.0,
                ),
                if theme.corner == Corner::Round && theme.radius >= 2.0 {
                    2.5
                } else {
                    0.0
                },
                visible_on(
                    theme,
                    if theme.focus.a > 0.6 {
                        theme.focus
                    } else {
                        theme.primary
                    },
                    true,
                ),
            );
            // A well may be lighter or darker than the panel: take the colour
            // that reads on it, whatever the theme's text colour is.
            let ground = ground_color(theme, true);
            let face = mix(
                ground,
                theme.surface_high,
                if theme.style == SurfaceStyle::Bevel {
                    1.0
                } else {
                    clamp01(theme.surface_high.a)
                },
            );
            let light = |c: Color| -> f32 { 0.299 * c.r + 0.587 * c.g + 0.114 * c.b };
            let on_well = if (light(face) - light(theme.text)).abs() < 0.3 {
                Painter::on(Color::new(face.r, face.g, face.b, 1.0))
            } else {
                theme.text
            };
            let resting = Inks {
                text: on_well,
                muted: mix(on_well, theme.text_muted, 0.5),
            };
            self.draw_cells(
                canvas,
                &paint,
                &columns,
                rect,
                pinned,
                self.place_of(pinned),
                0.0,
                resting,
            );
            list.pop_opacity();
        }
        if self.style.scroll_thumb && overflow {
            let track = area.h - 12.0;
            let size = (track * area.h / content).max(30.0);
            let at = scroll / (content - area.h).max(1.0);
            let x = in_.x + in_.w + 3.0;
            list.rounded_rect(
                Rect::new(x, area.y + 6.0, 4.0, track),
                2.0,
                ink.muted.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, area.y + 6.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                ink.muted.with_alpha(0.7),
            );
        }
    }

    /// Where a row is on screen right now (scroll and sort motion applied).
    pub fn row_rect(&self, row: i32) -> Rect {
        let area = self.view();
        if row < 0 || row >= self.tops.len() as i32 {
            return Rect::new(area.x, area.y, area.w, self.style.row_height);
        }
        Rect::new(
            area.x,
            area.y + self.tops[row as usize].value - self.scroll.offset(),
            area.w,
            self.style.row_height,
        )
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            return self.bounds.inset(self.style.panel_padding);
        }
        // Without a panel's padding the scroll thumb needs room of its own.
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w - (if self.style.scroll_thumb { 10.0 } else { 0.0 }),
            self.bounds.h,
        )
    }

    fn header_rect(&self) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y,
            in_.w,
            if self.style.header {
                self.style.header_height
            } else {
                0.0
            },
        )
    }

    fn view(&self) -> Rect {
        let in_ = self.inner();
        let top = if self.style.header {
            self.style.header_height
        } else {
            0.0
        };
        let bottom = if self.pinned_row() >= 0 {
            self.style.row_height + self.style.pinned_gap
        } else {
            0.0
        };
        Rect::new(in_.x, in_.y + top, in_.w, (in_.h - top - bottom).max(0.0))
    }

    fn pinned_rect(&self) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y + in_.h - self.style.row_height,
            in_.w,
            self.style.row_height,
        )
    }

    fn pinned_row(&self) -> i32 {
        if self.style.pinned_id < 0 {
            return -1;
        }
        for i in 0..self.rows.len() {
            if self.rows[i].id == self.style.pinned_id {
                return i as i32;
            }
        }
        -1
    }

    fn layout(&self) -> Vec<TableColumnSpot> {
        let in_ = self.inner();
        let mut left = in_.x + self.style.padding;
        if self.style.multi_select {
            left += self.style.mark_width;
        }
        if self.style.rank {
            left += self.style.rank_width;
        }
        let right = in_.x + in_.w - self.style.padding;
        let count = self.columns.len() as f32;
        let mut fixed: f32 = 0.0;
        let mut flex: f32 = 0.0;
        for column in &self.columns {
            if column.width > 0.0 {
                fixed += column.width;
            } else {
                flex += column.flex.max(0.0);
            }
        }
        let shared =
            (right - left - fixed - self.style.column_gap * (count - 1.0).max(0.0)).max(0.0);
        let mut columns: Vec<TableColumnSpot> = Vec::new();
        let mut x = left;
        for column in &self.columns {
            let w = if column.width > 0.0 {
                column.width
            } else if flex > 0.0 {
                shared * column.flex.max(0.0) / flex
            } else {
                0.0
            };
            columns.push(TableColumnSpot { x, w });
            x += w + self.style.column_gap;
        }
        columns
    }

    fn next_sortable(&self, from: i32, direction: i32) -> i32 {
        let count = self.columns.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if self.columns[i as usize].sortable {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn reorder(&mut self, animate: bool) {
        let focused = self.focus();
        self.order.resize_with(self.rows.len(), Default::default);
        {
            let mut i: usize = 0;
            while i < self.order.len() {
                self.order[i] = i as i32;
                i += 1;
            }
        }
        if self.sort_order != SortOrder::None
            && self.sort_column >= 0
            && self.sort_column < self.columns.len() as i32
        {
            let c = self.sort_column as usize;
            let numeric = self.columns[c].numeric;
            let descending = self.sort_order == SortOrder::Descending;
            // Stable, so rows that tie keep the order they were given in.
            let mut order = core::mem::take(&mut self.order);
            crate::order_values(&mut order, |a: i32, b: i32| -> bool {
                if c >= self.rows[a as usize].cells.len() || c >= self.rows[b as usize].cells.len()
                {
                    return false;
                }
                if numeric {
                    return if descending {
                        self.rows[a as usize].cells[c].number
                            > self.rows[b as usize].cells[c].number
                    } else {
                        self.rows[a as usize].cells[c].number
                            < self.rows[b as usize].cells[c].number
                    };
                }
                let order = compare_text(
                    &self.rows[a as usize].cells[c].text,
                    &self.rows[b as usize].cells[c].text,
                );
                if descending { order > 0 } else { order < 0 }
            });
            self.order = order;
        }
        for place in 0..self.order.len() {
            let top = &mut self.tops[self.order[place] as usize];
            top.target = place as f32 * self.style.row_height;
            if !animate {
                top.snap(top.target);
            }
        }
        if focused >= 0 && focused < self.rows.len() as i32 {
            self.place = self.place_of(focused).max(0);
        }
    }

    fn retarget(&mut self, snap: bool) {
        let in_ = self.inner();
        let area = self.view();
        let count = self.rows.len() as f32;
        let top = self.place as f32 * self.style.row_height;
        self.scroll.reveal(
            top,
            top + self.style.row_height,
            area.h,
            self.style.row_height * 0.3,
            count * self.style.row_height,
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
        }
        // The row highlight lives in content space: scrolling must not make it lag.
        let target = Rect::new(0.0, top, in_.w, self.style.row_height);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
        if self.cursor >= 0 && self.cursor < self.columns.len() as i32 {
            let columns = self.layout();
            let column = columns[self.cursor as usize];
            let header = self.header_rect();
            let grow = (self.style.column_gap * 0.5).min(10.0);
            let cell = Rect::new(
                column.x - grow,
                header.y + 4.0,
                column.w + 2.0 * grow,
                header.h - 8.0,
            );
            self.column.target(cell);
            if snap || !self.in_header {
                self.column.snap(cell);
            }
        }
    }

    fn turn(&mut self, column: i32, feedback: &mut Feedback) -> Event {
        if column < 0
            || column >= self.columns.len() as i32
            || !self.columns[column as usize].sortable
            || self.rows.is_empty()
        {
            return Event::Refused;
        }
        let first = first_order(&self.columns[column as usize]);
        let mut next = first;
        if self.sort_column == column && self.sort_order == first {
            next = other_order(first);
        } else if self.sort_column == column && self.style.unsorted_step {
            next = SortOrder::None;
        }
        self.sort_by(column, next, true);
        self.sorted.trigger(1.0);
        // The cue says which way the list now runs.
        let pitch = if next == SortOrder::Ascending {
            1.06
        } else if next == SortOrder::Descending {
            0.94
        } else {
            1.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            self.bounds.cx(),
            pitch,
            1.0,
        );
        Event::Changed
    }

    fn draw_cells(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        columns: &[TableColumnSpot],
        area: Rect,
        row: i32,
        place: i32,
        focus: f32,
        resting: Inks,
    ) {
        let data = &self.rows[row as usize];
        let list = canvas.list;
        let mut ink = Highlight::text_color_resting(
            &self.style.base,
            self.style.highlight,
            focus,
            resting.text,
        );
        let mut quiet = mix(resting.muted, ink, focus * 0.6);
        if data.disabled {
            ink = ink.with_alpha(0.42);
            quiet = quiet.with_alpha(0.42);
        }
        let baseline = area.cy() + self.style.text_size * 0.35;
        let mut x = area.x + self.style.padding;
        if self.style.multi_select {
            let size = (area.h - 12.0).min(26.0);
            let look = Look {
                disabled: data.disabled,
                ..Look::default()
            };
            paint.checkbox(
                Rect::new(x + 2.0, area.cy() - size * 0.5, size, size),
                self.marks[row as usize].value,
                look,
            );
            x += self.style.mark_width;
        }
        if self.style.rank {
            let text = format!("{}", place + 1);
            // The podium reads in the full text colour, the rest quieter.
            draw_number(
                paint,
                list,
                &text,
                x + (self.style.rank_width - 14.0) * 0.5,
                baseline,
                self.style.text_size,
                if place < 3 { ink } else { quiet },
                Align::Center,
            );
        }
        {
            let mut c: usize = 0;
            while c < self.columns.len() && c < columns.len() {
                'next1: {
                    let column = &self.columns[c];
                    let cell = Rect::new(columns[c].x, area.y, columns[c].w, area.h);
                    if cell.w <= 1.0 {
                        break 'next1;
                    }
                    if column.cell.is_some() {
                        (column.cell.as_ref().unwrap())(canvas, cell, data, focus);
                        break 'next1;
                    }
                    if c >= data.cells.len() {
                        break 'next1;
                    }
                    let text = &data.cells[c].text;
                    let at = if column.align == Align::Left {
                        cell.x
                    } else if column.align == Align::Right {
                        cell.x + cell.w
                    } else {
                        cell.cx()
                    };
                    if column.numeric {
                        draw_number(
                            paint,
                            list,
                            &fit_number(paint, text, self.style.text_size, cell.w),
                            at,
                            baseline,
                            self.style.text_size,
                            ink,
                            column.align,
                        );
                    } else if column.strong {
                        paint.label(
                            &fit_label(paint, text, self.style.text_size, cell.w),
                            at,
                            baseline,
                            self.style.text_size,
                            ink,
                            column.align,
                        );
                    } else {
                        paint.body(
                            &fit_body(paint, text, self.style.text_size, cell.w),
                            at,
                            baseline,
                            self.style.text_size,
                            quiet,
                            column.align,
                        );
                    }
                }
                c += 1;
            }
        }
    }
}

fn lower(c: u8) -> u8 {
    if c.is_ascii_uppercase() {
        (c as i32 - b'A' as i32 + b'a' as i32) as u8
    } else {
        c
    }
}

/// Negative, zero or positive, ignoring ASCII case: "apple" sorts next to
/// "Apple", as a person expects of a list of names.
fn compare_text(a: &str, b: &str) -> i32 {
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

/// The order a column takes first: figures start with the largest (a
/// leaderboard), text with A.
fn first_order(column: &TableColumn) -> SortOrder {
    if column.numeric {
        SortOrder::Descending
    } else {
        SortOrder::Ascending
    }
}

fn other_order(order: SortOrder) -> SortOrder {
    if order == SortOrder::Ascending {
        SortOrder::Descending
    } else {
        SortOrder::Ascending
    }
}
