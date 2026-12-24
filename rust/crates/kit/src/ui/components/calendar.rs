// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Calendar, a month grid with a gliding focus.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::components::data_common::{
    draw_block, draw_focus, draw_marker, draw_number, inks, visible_on,
};
use crate::ui::components::progress::{Status, status_color};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

/// A day of the proleptic Gregorian calendar.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub struct CalendarDate {
    pub year: i32,
    /// 1..12
    pub month: i32,
    /// 1..31
    pub day: i32,
}

impl CalendarDate {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        year: 2026,
        month: 1,
        day: 1,
    };
}

impl Default for CalendarDate {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && year % 100 != 0 || year % 400 == 0
}

pub fn days_in_month(year: i32, month: i32) -> i32 {
    const DAYS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=12).contains(&month) {
        return 30;
    }
    if month == 2 && is_leap_year(year) {
        29
    } else {
        DAYS[(month - 1) as usize]
    }
}

/// 0 is Sunday, 6 is Saturday.
pub fn weekday_of(date: CalendarDate) -> i32 {
    // 1970-01-01 was a Thursday.
    let days = days_from_civil(date.year, date.month, date.day);
    ((days % 7 + 11) % 7) as i32
}

/// The date `days` after (or, negative, before) a date.
pub fn add_days(date: CalendarDate, days: i32) -> CalendarDate {
    civil_from_days(days_from_civil(date.year, date.month, date.day) + days as i64)
}

/// Days from a to b; negative when b is earlier.
pub fn days_between(a: CalendarDate, b: CalendarDate) -> i32 {
    (days_from_civil(b.year, b.month, b.day) - days_from_civil(a.year, a.month, a.day)) as i32
}

/// A dot under a day: something happens then.
#[derive(Clone, Copy)]
pub struct CalendarMark {
    pub date: CalendarDate,
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
}

impl CalendarMark {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        date: CalendarDate::DEFAULT,
        status: Status::Accent,
        color: Color::new(0.0, 0.0, 0.0, 0.0),
    };
}

impl Default for CalendarMark {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CalendarSelect {
    /// confirm returns Event::activated
    #[default]
    None,
    /// confirm selects the focused day
    Single,
    /// confirm sets the start, the next confirm the end
    Range,
}

impl CalendarSelect {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::None, Self::Single, Self::Range];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum WeekStart {
    #[default]
    Sunday,
    Monday,
}

impl WeekStart {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Sunday, Self::Monday];
}

#[derive(Clone)]
pub struct CalendarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub week_start: WeekStart,
    pub select: CalendarSelect,
    /// edges of the grid that hand the focus back instead of changing month
    pub exits: EdgeExits,
    /// between the panel and the grid (panel = true)
    pub padding: f32,
    /// the month and year
    pub title_height: f32,
    /// the row of weekday names
    pub weekday_height: f32,
    /// between days
    pub cell_gap: f32,
    /// how far a month travels when it changes
    pub slide: f32,
    pub title_size: f32,
    pub weekday_size: f32,
    pub day_size: f32,
    pub highlight: HighlightStyle,
    /// a themed panel behind the calendar
    pub panel: bool,
    /// show the neighbouring months' days in the grid's spare cells
    pub outside_days: bool,
    /// a ring round today
    pub mark_today: bool,
    /// dots shown under one day
    pub max_marks: i32,
    /// a dot's diameter
    pub mark_size: f32,
    pub months: [String; 12],
    /// Sunday first, whatever week_start is.
    pub weekdays: [String; 7],
}

impl Default for CalendarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            week_start: WeekStart::Monday,
            select: CalendarSelect::Single,
            exits: EdgeExits::default(),
            padding: 14.0,
            title_height: 40.0,
            weekday_height: 26.0,
            cell_gap: 4.0,
            slide: 36.0,
            title_size: 22.0,
            weekday_size: 15.0,
            day_size: 20.0,
            highlight: HighlightStyle {
                kind: HighlightKind::Ring,
                ..HighlightStyle::default()
            },
            panel: true,
            outside_days: true,
            mark_today: true,
            max_marks: 3,
            mark_size: 5.0,
            months: [
                "January".to_string(),
                "February".to_string(),
                "March".to_string(),
                "April".to_string(),
                "May".to_string(),
                "June".to_string(),
                "July".to_string(),
                "August".to_string(),
                "September".to_string(),
                "October".to_string(),
                "November".to_string(),
                "December".to_string(),
            ],
            weekdays: [
                "Su".to_string(),
                "Mo".to_string(),
                "Tu".to_string(),
                "We".to_string(),
                "Th".to_string(),
                "Fr".to_string(),
                "Sa".to_string(),
            ],
        }
    }
}

/// A month: days moved through in two dimensions under one gliding focus,
/// today marked, one day or a range selected, dots under days that have
/// something, days that cannot be chosen. Moving past the first or last day
/// shown slides to the next month.
///
///   ui::Calendar calendar;
///   calendar.set_today({2026, 10, 2});
///   calendar.style.select = ui::CalendarSelect::range;
///   calendar.set_marks({{{2026, 10, 9}}, {{2026, 10, 17}, ui::Status::danger}});
///   calendar.set_bounds({96, 300, 430, 330});
///   ...
///   if (calendar.handle(input, feedback) == ui::Event::changed) use(calendar.range_start());
#[derive(Clone)]
pub struct Calendar {
    pub style: CalendarStyle,
    /// days that refuse confirm (they stay focusable, dimmed)
    pub disabled: Option<Rc<dyn Fn(CalendarDate) -> bool>>,
    /// draws a day instead of its number and dots
    pub day: Option<Rc<dyn Fn(&Canvas<'_>, Rect, CalendarDate, f32, bool)>>,
    bounds: Rect,
    today: CalendarDate,
    focus: CalendarDate,
    start: CalendarDate,
    end: CalendarDate,
    has_start: bool,
    has_end: bool,
    first_limit: CalendarDate,
    last_limit: CalendarDate,
    limited: bool,
    marks: Vec<CalendarMark>,
    active: bool,
    age: f32,
    exit: Direction,
    /// The month that is leaving, and which way: +1 when time moved forward.
    old_year: i32,
    old_month: i32,
    travel: f32,
    /// 1 just changed .. 0 settled
    slide: Spring,
    highlight: Highlight,
    active_amount: Spring,
    press: Pulse,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            style: CalendarStyle::default(),
            disabled: None,
            day: None,
            bounds: Rect::new(0.0, 0.0, 430.0, 330.0),
            today: CalendarDate::default(),
            focus: CalendarDate::default(),
            start: CalendarDate::default(),
            end: CalendarDate::default(),
            has_start: false,
            has_end: false,
            first_limit: CalendarDate::default(),
            last_limit: CalendarDate::default(),
            limited: false,
            marks: Vec::new(),
            active: true,
            age: 10.0,
            exit: Direction::None,
            old_year: 2026,
            old_month: 1,
            travel: 0.0,
            slide: Spring::default(),
            highlight: Highlight::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl Calendar {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Which day is "today"; it is also where the focus starts.
    pub fn set_today(&mut self, date: CalendarDate) {
        self.today = date;
        self.focus = date;
        self.slide.snap(0.0);
        self.retarget(true);
    }

    pub fn today(&self) -> CalendarDate {
        self.today
    }

    pub fn set_marks(&mut self, marks: Vec<CalendarMark>) {
        self.marks = marks;
    }

    /// The focus cannot leave [first, last]. Clear the limits with clear_limits().
    pub fn set_limits(&mut self, first: CalendarDate, last: CalendarDate) {
        let a = first;
        let b = last;
        self.first_limit = if a < b { a } else { b };
        self.last_limit = if a < b { b } else { a };
        self.limited = true;
        if self.focus < self.first_limit {
            self.set_focus(self.first_limit, true);
        } else if self.last_limit < self.focus {
            self.set_focus(self.last_limit, true);
        }
    }

    pub fn clear_limits(&mut self) {
        self.limited = false;
    }

    pub fn focus(&self) -> CalendarDate {
        self.focus
    }

    /// Moves the focus (and the month shown) without sound.
    pub fn set_focus(&mut self, date: CalendarDate, snap: bool) {
        let before = self.focus;
        self.focus = date;
        self.focus.month = self.focus.month.clamp(1, 12);
        self.focus.day = self
            .focus
            .day
            .max(1)
            .min(days_in_month(self.focus.year, self.focus.month));
        if !same_month(before, self.focus) && !snap {
            self.old_year = before.year;
            self.old_month = before.month;
            self.travel = if before < self.focus { 1.0 } else { -1.0 };
            self.slide.snap(1.0);
            self.slide.target = 0.0;
        } else if snap {
            self.slide.snap(0.0);
        }
        self.retarget(snap);
    }

    /// The month on show.
    pub fn year(&self) -> i32 {
        self.focus.year
    }

    pub fn month(&self) -> i32 {
        self.focus.month
    }

    /// single: the selected day. range: the start and the end; while only the
    /// start is set, has_range() is false and range_end() is the start.
    pub fn has_selection(&self) -> bool {
        self.has_start
    }

    pub fn has_range(&self) -> bool {
        self.has_start && self.has_end
    }

    pub fn selected(&self) -> CalendarDate {
        self.start
    }

    pub fn range_start(&self) -> CalendarDate {
        self.start
    }

    pub fn range_end(&self) -> CalendarDate {
        if self.has_end { self.end } else { self.start }
    }

    pub fn select(&mut self, date: CalendarDate) {
        self.start = date;
        self.has_start = true;
        self.has_end = false;
    }

    pub fn select_range(&mut self, first: CalendarDate, last: CalendarDate) {
        // Copies: `first` may be the calendar's own start.
        let a = first;
        let b = last;
        self.start = if a < b { a } else { b };
        self.end = if a < b { b } else { a };
        self.has_start = true;
        self.has_end = true;
    }

    pub fn clear_selection(&mut self) {
        self.has_start = false;
        self.has_end = false;
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let cell = self.day_rect(self.focus);
        let x = cell.cx();
        if input.nav != Direction::None {
            let index = days_between(
                self.first_cell(self.focus.year, self.focus.month),
                self.focus,
            );
            let column = index % COLUMNS;
            let length = days_in_month(self.focus.year, self.focus.month);
            // An edge of the month's own days: the first and last column, the
            // first week, and the last day of each weekday.
            let mut at_edge = false;
            let mut delta: i32 = 0;
            match input.nav {
                Direction::Left => {
                    at_edge = column == 0;
                    delta = -1;
                }
                Direction::Right => {
                    at_edge = column == COLUMNS - 1;
                    delta = 1;
                }
                Direction::Up => {
                    at_edge = self.focus.day <= 7;
                    delta = -7;
                }
                Direction::Down => {
                    at_edge = self.focus.day + 7 > length;
                    delta = 7;
                }
                Direction::None => {}
            }
            if at_edge && self.style.exits.allows(input.nav) {
                self.exit = input.nav;
                return Event::None;
            }
            let next = add_days(self.focus, delta);
            if self.limited && (next < self.first_limit || self.last_limit < next) {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            let turned = !same_month(next, self.focus);
            self.set_focus(next, false);
            if turned {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.page,
                    self.bounds.cx(),
                    if delta > 0 { 1.05 } else { 0.95 },
                    1.0,
                );
            } else {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    self.day_rect(self.focus).cx(),
                    lerp(1.06, 0.95, self.focus.day as f32 / 31.0),
                    1.0,
                );
            }
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if self.is_disabled(self.focus) {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.press.trigger(1.0);
            if self.style.select == CalendarSelect::None {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                return Event::Activated;
            }
            if self.style.select == CalendarSelect::Single {
                self.select(self.focus);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    1.0,
                    1.0,
                );
                return Event::Changed;
            }
            // A range: the first confirm (or one after a finished range) sets the
            // start, the second the end; picked backwards, the two swap.
            if !self.has_start || self.has_end {
                self.select(self.focus);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    0.96,
                    1.0,
                );
            } else {
                self.select_range(self.start, self.focus);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    1.08,
                    1.0,
                );
            }
            return Event::Changed;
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

    /// The edge the focus left through on the last handle(), or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.slide
            .update(dt, (self.style.base.omega() * 0.8).max(10.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let in_ = self.inner();
        let ink = inks(&paint, self.style.panel);
        let shown = cubic_out(self.age / 0.3);
        list.push_opacity(shown);
        // The weekday names stay put while the months slide under them.
        let area = self.grid();
        let column = (area.w - self.style.cell_gap * (COLUMNS - 1) as f32) / COLUMNS as f32;
        for i in 0..COLUMNS {
            let weekday = ((self.start_column() + i) % 7) as usize;
            let cx = area.x + i as f32 * (column + self.style.cell_gap) + column * 0.5;
            paint.label(
                &fit_label(
                    &paint,
                    &self.style.weekdays[weekday],
                    self.style.weekday_size,
                    column,
                ),
                cx,
                in_.y
                    + self.style.title_height
                    + self.style.weekday_height * 0.5
                    + self.style.weekday_size * 0.35,
                self.style.weekday_size,
                ink.muted,
                Align::Center,
            );
        }
        // The months move inside the calendar, never over its neighbours.
        let moving = self.slide.value;
        let clipped = moving > 0.01 && !self.style.base.reduced_motion;
        if clipped {
            list.push_clip(Rect::new(
                in_.x - 2.0,
                in_.y - 2.0,
                in_.w + 4.0,
                in_.h + 4.0,
            ));
        }
        let travel = if self.style.base.reduced_motion {
            0.0
        } else {
            self.style.slide * self.travel
        };
        if moving > 0.01 {
            self.draw_month(
                canvas,
                &paint,
                self.old_year,
                self.old_month,
                -travel * (1.0 - moving),
                clamp01(moving * 2.0 - 1.0),
                false,
            );
        }
        self.draw_month(
            canvas,
            &paint,
            self.focus.year,
            self.focus.month,
            travel * moving,
            if moving > 0.01 {
                clamp01(2.0 - moving * 2.0)
            } else {
                1.0
            },
            true,
        );
        if clipped {
            list.pop_clip();
        }
        // The focus goes over the plates and bands; a ring leaves the number
        // under it readable.
        let mut look = self.style.highlight;
        look.grow -= 2.0 * self.press.value;
        // A ring normally stands off the thing it surrounds; between days there
        // is no room for that, so it is drawn on the day's own edge.
        // (A hard-shadow theme's ring also wraps the shadow it has no room for:
        // there the focus is a tinted, outlined plate.)
        if look.kind == HighlightKind::Ring && theme.style == SurfaceStyle::Hard {
            look.kind = HighlightKind::Tint;
        } else if look.kind == HighlightKind::Ring && theme.style == SurfaceStyle::Bevel {
            look.grow += 5.0;
        } else if look.kind == HighlightKind::Ring && theme.style != SurfaceStyle::Bevel {
            look.grow -= (if theme.style == SurfaceStyle::Glow {
                5.0
            } else {
                theme.focus_gap + theme.focus_width
            })
            .min(10.0);
        }
        draw_focus(
            canvas,
            &self.style.base,
            &self.highlight,
            look,
            self.active_amount.value,
            1.0,
        );
        if look.kind == HighlightKind::Fill && self.active_amount.value > 0.5 {
            // A filled highlight covers the number: draw it again on the plate.
            let text = format!("{}", self.focus.day);
            let cell = self.highlight.rect(canvas.time);
            draw_number(
                &paint,
                list,
                &text,
                cell.cx(),
                cell.cy() + self.style.day_size * 0.35,
                self.style.day_size,
                Highlight::text_color_resting(
                    &self.style.base,
                    look,
                    self.active_amount.value,
                    ink.text,
                ),
                Align::Center,
            );
        }
        list.pop_opacity();
    }

    /// Where a day of the month on show is on screen.
    pub fn day_rect(&self, date: CalendarDate) -> Rect {
        let index = days_between(self.first_cell(self.focus.year, self.focus.month), date);
        self.cell_rect(index.max(0).min(COLUMNS * ROWS - 1))
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.padding)
        } else {
            self.bounds
        }
    }

    fn grid(&self) -> Rect {
        let in_ = self.inner();
        let top = self.style.title_height + self.style.weekday_height;
        Rect::new(in_.x, in_.y + top, in_.w, (in_.h - top).max(0.0))
    }

    fn start_column(&self) -> i32 {
        if self.style.week_start == WeekStart::Monday {
            1
        } else {
            0
        }
    }

    fn first_cell(&self, year: i32, month: i32) -> CalendarDate {
        let first = CalendarDate {
            year,
            month,
            day: 1,
        };
        let lead = (weekday_of(first) - self.start_column() + 7) % 7;
        add_days(first, -lead)
    }

    fn cell_rect(&self, index: i32) -> Rect {
        let area = self.grid();
        let w = (area.w - self.style.cell_gap * (COLUMNS - 1) as f32) / COLUMNS as f32;
        let h = (area.h - self.style.cell_gap * (ROWS - 1) as f32) / ROWS as f32;
        let column = index % COLUMNS;
        let row = index / COLUMNS;
        Rect::new(
            area.x + column as f32 * (w + self.style.cell_gap),
            area.y + row as f32 * (h + self.style.cell_gap),
            w,
            h,
        )
    }

    fn is_disabled(&self, date: CalendarDate) -> bool {
        if self.limited && (date < self.first_limit || self.last_limit < date) {
            return true;
        }
        self.disabled.is_some() && (self.disabled.as_ref().unwrap())(date)
    }

    fn retarget(&mut self, snap: bool) {
        let cell = self.day_rect(self.focus);
        self.highlight.target(cell);
        if snap {
            self.highlight.snap(cell);
        }
    }

    fn draw_month(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        year: i32,
        month: i32,
        dx: f32,
        alpha: f32,
        current: bool,
    ) {
        if alpha <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let ink = inks(paint, self.style.panel);
        let in_ = self.inner();
        let tone = visible_on(theme, theme.primary, self.style.panel);
        let today_tone = visible_on(
            theme,
            if theme.focus.a > 0.6 {
                theme.accent
            } else {
                theme.primary
            },
            self.style.panel,
        );
        list.push_opacity(alpha);
        list.push_transform(1.0, 0.0, 0.0, dx, 0.0);
        let title = format!(
            "{} {}",
            &self.style.months[(month.clamp(1, 12) - 1) as usize],
            year
        );
        paint.heading_color(
            &fit_label(paint, &title, self.style.title_size, in_.w),
            in_.x + 4.0,
            in_.y + self.style.title_height * 0.5 + self.style.title_size * 0.3,
            self.style.title_size,
            ink.text,
            Align::Left,
        );
        let first = self.first_cell(year, month);
        // In range mode with only the start set, the range runs to the focus:
        // the player sees what the second confirm would select.
        let preview = self.style.select == CalendarSelect::Range && self.has_start && !self.has_end;
        let mut from = self.start;
        let mut to = if self.has_end {
            self.end
        } else if preview {
            self.focus
        } else {
            self.start
        };
        if to < from {
            core::mem::swap(&mut from, &mut to);
        }
        let ranged = self.style.select == CalendarSelect::Range && self.has_start && from != to;
        for i in 0..COLUMNS * ROWS {
            let date = add_days(first, i);
            let inside = date.month == month;
            if !inside && !self.style.outside_days {
                continue;
            }
            let cell = self.cell_rect(i);
            let off = self.is_disabled(date);
            let chosen = self.style.select != CalendarSelect::None
                && self.has_start
                && (date == self.start || self.has_end && date == self.end);
            let between = ranged && from < date && date < to;
            let end_cap = ranged && (date == from || date == to);
            let radius = paint.control_radius(cell);
            // The band of a range runs through the gaps, so it reads as one.
            if between || end_cap {
                let mut band = cell;
                let column = i % COLUMNS;
                let half = self.style.cell_gap * 0.5 + 0.5;
                if date != from && column > 0 {
                    band.x -= half;
                    band.w += half;
                }
                if date != to && column < COLUMNS - 1 {
                    band.w += half;
                }
                if end_cap {
                    // Under an end's plate only the half toward the range shows.
                    if date == from {
                        band.x += band.w * 0.5;
                        band.w *= 0.5;
                    } else {
                        band.w *= 0.5;
                    }
                }
                list.rounded_rect(
                    band,
                    0.0,
                    tone.with_alpha(if preview { 0.16 } else { 0.24 }),
                );
            }
            if chosen {
                draw_block(
                    canvas,
                    theme,
                    cell,
                    radius,
                    theme.primary.with_alpha(if inside { 1.0 } else { 0.55 }),
                );
            }
            if self.style.mark_today && date == self.today {
                paint.stroke(
                    cell.inset(if chosen { 3.0 } else { 0.0 }),
                    (radius - (if chosen { 3.0 } else { 0.0 })).max(0.0),
                    2.0,
                    if chosen { theme.on_primary } else { today_tone },
                );
            }
            let focus = if current && date == self.focus {
                self.highlight.coverage(cell) * self.active_amount.value
            } else {
                0.0
            };
            let number = if chosen {
                theme.on_primary
            } else {
                Highlight::text_color_resting(
                    &self.style.base,
                    self.style.highlight,
                    focus,
                    ink.text,
                )
            };
            let mut strength: f32 = 1.0;
            if off {
                strength = 0.3;
            } else if !inside {
                strength = 0.42;
            }
            if self.day.is_some() {
                list.push_opacity(strength);
                (self.day.as_ref().unwrap())(canvas, cell, date, focus, chosen);
                list.pop_opacity();
                continue;
            }
            // Dots under the number, for days with something on.
            let mut dots: i32 = 0;
            let mut dot_colors = [Color::DEFAULT; 8];
            for &mark in &self.marks {
                if mark.date != date || dots >= self.style.max_marks.min(8) {
                    continue;
                }
                let base = if mark.color.a > 0.0 {
                    mark.color
                } else {
                    status_color(theme, mark.status)
                };
                dot_colors[({
                    let before = dots;
                    dots += 1;
                    before
                }) as usize] = if chosen {
                    theme.on_primary
                } else {
                    visible_on(theme, base, self.style.panel)
                };
            }
            let text = format!("{}", date.day);
            let lift = if dots > 0 {
                self.style.mark_size * 0.5 + 1.0
            } else {
                0.0
            };
            draw_number(
                paint,
                list,
                &text,
                cell.cx(),
                cell.cy() + self.style.day_size * 0.35 - lift,
                self.style.day_size,
                number.with_alpha(strength),
                Align::Center,
            );
            if off && inside {
                list.rounded_rect(
                    Rect::new(
                        cell.cx() - self.style.day_size * 0.6,
                        cell.cy() - lift,
                        self.style.day_size * 1.2,
                        1.5,
                    ),
                    0.0,
                    number.with_alpha(0.4),
                );
            }
            let step = self.style.mark_size + 3.0;
            let dots_x = cell.cx() - step * (dots - 1) as f32 * 0.5;
            for d in 0..dots {
                draw_marker(
                    canvas,
                    theme,
                    dots_x + step * d as f32,
                    cell.y + cell.h - self.style.mark_size * 0.5 - 3.0,
                    self.style.mark_size * 0.5,
                    dot_colors[d as usize].with_alpha(strength),
                );
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }
}

const COLUMNS: i32 = 7;
/// always six, so the grid's height never jumps
const ROWS: i32 = 6;
/// Days since 1970-01-01 and back: the standard civil-calendar arithmetic,
/// exact for every Gregorian date (no tables, no loops over years).
fn days_from_civil(mut year: i32, month: i32, day: i32) -> i64 {
    year -= if month <= 2 { 1 } else { 0 };
    let era = ((if year >= 0 { year } else { year - 399 }) / 400) as i64;
    let of_era = year as i64 - era * 400;
    let of_year = ((153 * (month + (if month > 2 { -3 } else { 9 })) + 2) / 5 + day - 1) as i64;
    let day_of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146097 + day_of_era - 719468
}

fn civil_from_days(mut days: i64) -> CalendarDate {
    days += 719468;
    let era = (if days >= 0 { days } else { days - 146096 }) / 146097;
    let day_of_era = days - era * 146097;
    let of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let of_year = day_of_era - (365 * of_era + of_era / 4 - of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as i32;
    let month = (if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    }) as i32;
    let year = (of_era + era * 400) as i32 + (if month <= 2 { 1 } else { 0 });
    CalendarDate { year, month, day }
}

fn same_month(a: CalendarDate, b: CalendarDate) -> bool {
    a.year == b.year && a.month == b.month
}
