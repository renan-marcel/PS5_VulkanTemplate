// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: WheelPicker, and DatePicker and TimePicker built on it.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, smoothstep};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct WheelColumn {
    pub values: Vec<String>,
    /// its share of the width
    pub weight: f32,
    /// drawn before the column on the centre line (":" in a time)
    pub separator: String,
    /// goes round when style.wrap is on (a year column says false)
    pub wrap: bool,
}

impl Default for WheelColumn {
    fn default() -> Self {
        Self::new(Vec::new(), 1.0)
    }
}

impl WheelColumn {
    pub fn new(texts: Vec<String>, share: f32) -> Self {
        Self {
            values: texts,
            weight: share,
            separator: String::new(),
            wrap: true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct WheelStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// rows shown; the middle one is the value
    pub visible: i32,
    pub row_height: f32,
    /// inside the well, left and right
    pub padding: f32,
    /// between columns
    pub column_gap: f32,
    /// the room a column's separator takes
    pub separator_width: f32,
    pub value_size: f32,
    pub title_size: f32,
    pub title_gap: f32,
    /// how far rows fade toward the top and bottom (0..1)
    pub fade: f32,
    /// how far they shrink (0..1)
    pub shrink: f32,
    /// a sunken well behind the wheels
    pub boxed: bool,
    /// a quiet band across the middle row of every column
    pub band: bool,
    /// the focus: glides between the columns' middle rows
    pub highlight: HighlightStyle,
    /// the theme's ring around the well while active but not engaged
    pub focus_ring: bool,
    /// drawn straight on the page (with boxed off)
    pub on_page: bool,
    /// past the last value comes the first (columns that allow it)
    pub wrap: bool,
    /// held repeats before the wheel takes longer strides; 0 never
    pub fast_after: i32,
    /// values passed at once from then on
    pub fast_factor: i32,
    /// left and right edges that hand the focus back
    pub exits: EdgeExits,
    /// the tick is higher going down the list than up
    pub pitch_by_direction: bool,
    /// one value passing the middle row
    pub tick: Cue,
}

impl Default for WheelStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            visible: 5,
            row_height: 36.0,
            padding: 10.0,
            column_gap: 6.0,
            separator_width: 16.0,
            value_size: 25.0,
            title_size: 20.0,
            title_gap: 10.0,
            fade: 0.8,
            shrink: 0.22,
            boxed: true,
            band: true,
            highlight: HighlightStyle::default(),
            focus_ring: true,
            on_page: false,
            wrap: false,
            fast_after: 6,
            fast_factor: 3,
            exits: EdgeExits::default(),
            pitch_by_direction: true,
            tick: Cue::Tick,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct WheelPickerState {
    pub index: i32,
    /// Where the wheel is, in values. It is not wrapped, so going round
    /// from the last value to the first turns one step, not all the way back.
    pub position: Bounce,
}

impl WheelPickerState {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        index: 0,
        position: Bounce::DEFAULT,
    };
}

/// Columns of values that spin: up and down turn the active column one value
/// (longer strides when held), left and right change column. Values fade and
/// shrink away from the middle row; the wheel overshoots a little and settles,
/// and bulges against its end instead of stopping dead.
///
///   ui::WheelPicker size;
///   size.style.theme = theme;
///   size.set_columns({{{"XS", "S", "M", "L", "XL"}}, {{"Slim", "Regular", "Loose"}, 1.6f}});
///   size.set_index(0, 2);
///   size.set_bounds({96, 300, 360, size.preferred_height()});
///   ...
///   size.set_active(focused);
///   if (focused && size.handle(input, feedback) == ui::Event::changed) apply(size.index(0));
///   size.update(dt);
///   size.draw(canvas);
#[derive(Clone)]
pub struct WheelPicker {
    pub style: WheelStyle,
    /// draws a value instead of its text
    pub item: Option<Rc<dyn Fn(&Canvas<'_>, Rect, i32, i32, f32)>>,
    columns: Vec<WheelColumn>,
    states: Vec<WheelPickerState>,
    title: String,
    bounds: Rect,
    column: i32,
    changed: i32,
    held: i32,
    active: bool,
    engaged: bool,
    placed: bool,
    exit: Direction,
    highlight: Highlight,
    active_amount: Spring,
    engaged_amount: Spring,
    /// refuse() wants a pulse; the wheel bulges instead of shaking
    unused: Pulse,
}

impl Default for WheelPicker {
    fn default() -> Self {
        Self {
            style: WheelStyle::default(),
            item: None,
            columns: Vec::new(),
            states: Vec::new(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 360.0, 220.0),
            column: 0,
            changed: 0,
            held: 0,
            active: false,
            engaged: true,
            placed: false,
            exit: Direction::None,
            highlight: Highlight::default(),
            active_amount: Spring::default(),
            engaged_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            unused: Pulse::default(),
        }
    }
}

impl WheelPicker {
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub fn set_columns(&mut self, columns: Vec<WheelColumn>) {
        self.columns = columns;
        self.states
            .resize_with(self.columns.len(), Default::default);
        for i in 0..self.columns.len() {
            let count = self.columns[i].values.len() as i32;
            self.states[i].index = self.states[i].index.max(0).min((count - 1).max(0));
            let to = self.states[i].index as f32;
            self.states[i].position.snap(to);
        }
        self.column = self.column.max(0).min((self.column_count() - 1).max(0));
        self.placed = false;
    }

    pub fn column_count(&self) -> i32 {
        self.columns.len() as i32
    }

    pub fn column_at(&self, column: i32) -> &WheelColumn {
        &self.columns[column as usize]
    }

    /// Replaces a column's values. The index is kept (clamped), and the wheel
    /// turns to it when it had to move: a month that got shorter.
    pub fn set_values(&mut self, column: i32, values: Vec<String>) {
        if column < 0 || column >= self.column_count() {
            return;
        }

        let before = self.columns[column as usize].values.len() as i32;
        self.columns[column as usize].values = values;
        let count = self.columns[column as usize].values.len() as i32;
        let index = self.states[column as usize]
            .index
            .max(0)
            .min((count - 1).max(0));
        // Where the wheel shows itself now, as a position in the old values.
        let mut shown = self.states[column as usize].position.value
            - self.states[column as usize].position.target
            + self.states[column as usize].index as f32;
        if before > 0 && self.wraps(column) {
            shown = (shown % before as f32 + before as f32) % before as f32;
        }
        self.states[column as usize].index = index;
        self.states[column as usize].position.target = index as f32;
        self.states[column as usize].position.value = shown.min((count - 1).max(0) as f32 + 0.5);
    }

    /// Silent and without animation: for loading a stored value.
    pub fn set_index(&mut self, column: i32, index: i32) {
        if column < 0 || column >= self.column_count() {
            return;
        }

        let count = self.columns[column as usize].values.len() as i32;
        self.states[column as usize].index = index.max(0).min((count - 1).max(0));
        let to = self.states[column as usize].index as f32;
        self.states[column as usize].position.snap(to);
    }

    pub fn index(&self, column: i32) -> i32 {
        self.states[column as usize].index
    }

    /// The selected value's text; empty for a column without values.
    pub fn value(&self, column: i32) -> &str {
        let entry = &self.columns[column as usize];
        if entry.values.is_empty() {
            ""
        } else {
            &entry.values[self.states[column as usize].index as usize]
        }
    }

    /// The column the D-pad turns.
    pub fn column(&self) -> i32 {
        self.column
    }

    pub fn set_column(&mut self, column: i32) {
        self.column = column.max(0).min((self.column_count() - 1).max(0));
    }

    /// The column the last `changed` event was about.
    pub fn changed_column(&self) -> i32 {
        self.changed
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn preferred_height(&self) -> f32 {
        wheel_height(&self.style, !self.title.is_empty())
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// A screen that makes the player "enter" the picker before the D-pad
    /// turns it says so here: while not engaged the focus is a ring around the
    /// whole picker instead of the highlight on one column.
    pub fn set_engaged(&mut self, engaged: bool) {
        self.engaged = engaged;
    }

    /// The edge the last handle() left through (style.exits), or none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Up / down turn (changed / refused), left / right change column (moved,
    /// refused, or none with exit() set), confirm is activated, back cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let x = if self.columns.is_empty() {
            self.bounds.cx()
        } else {
            self.bounds.x + self.column_rect(self.column).cx()
        };
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.column + (if input.nav == Direction::Right { 1 } else { -1 });
            if next < 0 || next >= self.column_count() {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.column = next;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.bounds.x + self.column_rect(self.column).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if (input.nav == Direction::Up || input.nav == Direction::Down) && !self.columns.is_empty()
        {
            let wraps = self.wraps(self.column);
            let state = &mut self.states[self.column as usize];
            let count = self.columns[self.column as usize].values.len() as i32;
            let direction = if input.nav == Direction::Down { 1 } else { -1 };
            self.held = if input.nav_repeat { self.held + 1 } else { 0 };
            let mut stride: i32 = 1;
            if self.style.fast_after > 0 && self.held >= self.style.fast_after {
                stride = self.style.fast_factor.max(1);
            }
            let mut moved = direction * stride;
            if count < 2 {
                moved = 0;
            } else if !wraps {
                // A long stride lands on the end instead of stopping short of it.
                moved = (state.index + moved).max(0).min(count - 1) - state.index;
            }
            if moved == 0 {
                // The wheel pushes against its end and comes back.
                if !self.style.base.reduced_motion && !input.nav_repeat {
                    state.position.kick(direction as f32 * 5.0);
                }
                return refuse(feedback, &self.style.base, input, &mut self.unused, x);
            }
            state.index = wrapped(state.index + moved, count);
            state.position.target += moved as f32;
            self.changed = self.column;
            play_cue(
                feedback,
                &self.style.base,
                self.style.tick,
                x,
                if self.style.pitch_by_direction {
                    if direction > 0 { 1.05 } else { 0.95 }
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Changed;
        }
        if input.is_pressed(Action::Confirm) {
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

    pub fn update(&mut self, dt: f32) {
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.engaged_amount.target = if self.engaged { 1.0 } else { 0.0 };
        self.engaged_amount.update(dt, 18.0);
        self.unused.update(dt, 9.0);
        if self.columns.is_empty() {
            return;
        }
        let target = self.middle_rect(self.column);
        self.highlight.target(target);
        if !self.placed {
            self.highlight.snap(target);
        }
        self.placed = true;
        self.highlight.update(dt, &self.style.base);
        let omega = self.style.base.omega().max(14.0);
        let damping = self.style.base.damping().min(0.8);
        for state in &mut self.states {
            if self.style.base.reduced_motion {
                state.position.snap(state.position.target);
            } else {
                state.position.update(dt, omega, damping);
            }
            // At rest the position returns to the index, so it never grows large.
            if state.position.value == state.position.target && state.position.velocity == 0.0 {
                state.position.snap(state.index as f32);
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let on_page = self.style.on_page && !self.style.boxed;
        let resting = if on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        if !self.title.is_empty() {
            paint.label(
                &fit_label(&paint, &self.title, self.style.title_size, self.bounds.w),
                self.bounds.x,
                self.bounds.y + self.style.title_size * 0.82,
                self.style.title_size,
                if self.style.on_page {
                    paint.page_text_muted()
                } else {
                    theme.text_muted
                },
                Align::Left,
            );
        }
        let placed =
            |r: Rect| -> Rect { Rect::new(self.bounds.x + r.x, self.bounds.y + r.y, r.w, r.h) };
        let well = placed(self.well_rect());
        let radius = theme.radius.min(16.0);
        let active = self.active_amount.value;
        let engaged = self.engaged_amount.value;
        let ring = active * (1.0 - engaged);
        let ring_first = focus_frame_goes_under(theme);
        if self.style.focus_ring && ring_first {
            focus_frame(canvas, theme, well, radius, ring, self.style.boxed);
        }
        if self.style.boxed {
            paint.well(well, radius, theme.surface_high);
        }
        if self.columns.is_empty() {
            return;
        }
        let count = self.column_count();
        if self.style.band {
            for c in 0..count {
                let mid = placed(self.middle_rect(c));
                paint.fill(
                    mid,
                    paint.control_radius(mid),
                    quiet.with_alpha(0.13 * quiet.a),
                );
            }
        }
        list.push_transform(1.0, 0.0, 0.0, self.bounds.x, self.bounds.y);
        self.highlight.draw(
            canvas,
            &self.style.base,
            self.style.highlight,
            active * engaged,
        );
        list.pop_transform();
        // Rows leaving through the top and bottom are cut by the well's edge.
        let rim = theme.border.max(1.0) + 1.0;
        list.push_clip(Rect::new(well.x, well.y + rim, well.w, well.h - 2.0 * rim));
        let half = self.style.visible.max(1) / 2;
        let reach = half as f32 + 0.5;
        for c in 0..count {
            let entry = &self.columns[c as usize];
            let state = self.states[c as usize];
            let values = entry.values.len() as i32;
            if values == 0 {
                continue;
            }
            let full = placed(self.column_rect(c));
            let focus = self.highlight.coverage(self.middle_rect(c)) * active * engaged;
            let strong = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                resting,
            );
            let position = state.position.value;
            let base = position.floor() as i32;
            let round = self.wraps(c);
            for k in base - half - 1..=base + half + 2 {
                let d = k as f32 - position;
                let away = d.abs();
                if away > reach + 0.5 || !round && (k < 0 || k >= values) {
                    continue;
                }
                let index = if round { wrapped(k, values) } else { k };
                let t = (away / reach).min(1.0);
                let emphasis = 1.0 - t;
                let size = self.style.value_size * (1.0 - self.style.shrink * t);
                let cy = full.cy() + d * self.style.row_height;
                list.push_opacity(1.0 - clamp01(self.style.fade) * smoothstep(t));
                if self.item.is_some() {
                    (self.item.as_ref().unwrap())(
                        canvas,
                        Rect::new(
                            full.x,
                            cy - self.style.row_height * 0.5,
                            full.w,
                            self.style.row_height,
                        ),
                        c,
                        index,
                        emphasis,
                    );
                } else {
                    let ink = mix(strong, quiet, clamp01(away));
                    paint.label(
                        &fit_label(&paint, &entry.values[index as usize], size, full.w),
                        full.cx(),
                        cy + size * 0.35,
                        size,
                        ink,
                        Align::Center,
                    );
                }
                list.pop_opacity();
            }
            if !entry.separator.is_empty() {
                paint.label(
                    &entry.separator,
                    full.x - self.style.separator_width * 0.5,
                    full.cy() + self.style.value_size * 0.33,
                    self.style.value_size,
                    quiet,
                    Align::Center,
                );
            }
        }
        list.pop_clip();
        if self.style.focus_ring && !ring_first {
            focus_frame(canvas, theme, well, radius, ring, self.style.boxed);
        }
    }

    fn wraps(&self, column: i32) -> bool {
        let entry = &self.columns[column as usize];
        self.style.wrap && entry.wrap && entry.values.len() as i32 >= self.style.visible
    }

    fn well_rect(&self) -> Rect {
        let top = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        Rect::new(
            0.0,
            top,
            self.bounds.w,
            self.style.visible.max(1) as f32 * self.style.row_height + 2.0 * WELL_PAD,
        )
    }

    fn column_rect(&self, column: i32) -> Rect {
        let well = self.well_rect();
        let mut fixed: f32 = 0.0;
        let mut weights: f32 = 0.0;
        for i in 0..self.columns.len() {
            if !self.columns[i].separator.is_empty() {
                fixed += self.style.separator_width;
            } else if i > 0 {
                fixed += self.style.column_gap;
            }
            weights += self.columns[i].weight.max(0.01);
        }
        let room = (well.w - 2.0 * self.style.padding - fixed).max(1.0);
        let mut x = well.x + self.style.padding;
        for i in 0..=column {
            let entry = &self.columns[i as usize];
            if !entry.separator.is_empty() {
                x += self.style.separator_width;
            } else if i > 0 {
                x += self.style.column_gap;
            }
            let w = room * entry.weight.max(0.01) / weights;
            if i == column {
                return Rect::new(x, well.y, w, well.h);
            }
            x += w;
        }
        well
    }

    fn middle_rect(&self, column: i32) -> Rect {
        let full = self.column_rect(column);
        Rect::new(
            full.x,
            full.cy() - self.style.row_height * 0.5,
            full.w,
            self.style.row_height,
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DateOrder {
    #[default]
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
}

impl DateOrder {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::DayMonthYear, Self::MonthDayYear, Self::YearMonthDay];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MonthStyle {
    /// 03
    #[default]
    Number,
    /// Mar
    ShortName,
    /// March
    FullName,
}

impl MonthStyle {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Number, Self::ShortName, Self::FullName];
}

#[derive(Clone, Copy)]
pub struct DatePickerStyle {
    /// What it shares with others.
    pub base: WheelStyle,
    pub order: DateOrder,
    pub months: MonthStyle,
}

impl Default for DatePickerStyle {
    fn default() -> Self {
        Self {
            base: WheelStyle::default(),
            order: DateOrder::DayMonthYear,
            months: MonthStyle::ShortName,
        }
    }
}

pub const DAY: i32 = 0;
pub const MONTH: i32 = 1;
pub const YEAR: i32 = 2;
/// A date on three wheels. The day wheel always has as many days as the month
/// has in that year: turning to February (or away from a leap year) turns the
/// day back to the last one that exists.
///
///   ui::DatePicker born;
///   born.style.theme = theme;
///   born.set_years(1950, 2030);
///   born.set_date(1998, 3, 14);
///   born.set_bounds({96, 300, 360, born.preferred_height()});
///   if (born.handle(input, feedback) == ui::Event::changed) store(born.year(), ...);
#[derive(Clone)]
pub struct DatePicker {
    pub style: DatePickerStyle,
    wheel: WheelPicker,
    first_year: i32,
    last_year: i32,
    year: i32,
    month: i32,
    day: i32,
    /// the length the day wheel was built with
    day_count: i32,
    built_order: DateOrder,
    built_months: MonthStyle,
    built: bool,
}

impl Default for DatePicker {
    fn default() -> Self {
        let mut this = Self {
            style: DatePickerStyle::default(),
            wheel: WheelPicker::default(),
            first_year: 1950,
            last_year: 2040,
            year: 2000,
            month: 1,
            day: 1,
            day_count: 0,
            built_order: DateOrder::DayMonthYear,
            built_months: MonthStyle::ShortName,
            built: false,
        };
        this.rebuild();
        this
    }
}

impl DatePicker {
    pub fn is_leap_year(year: i32) -> bool {
        year % 4 == 0 && year % 100 != 0 || year % 400 == 0
    }

    pub fn days_in_month(year: i32, mut month: i32) -> i32 {
        const DAYS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        month = month.clamp(1, 12);
        if month == 2 && Self::is_leap_year(year) {
            29
        } else {
            DAYS[(month - 1) as usize]
        }
    }

    pub fn set_title(&mut self, title: String) {
        self.wheel.set_title(title);
    }

    /// The first and last year of the year wheel.
    pub fn set_years(&mut self, first: i32, last: i32) {
        self.first_year = first.min(last);
        self.last_year = first.max(last);
        self.year = self.year.max(self.first_year).min(self.last_year);
        self.day = self.day.min(Self::days_in_month(self.year, self.month));
        self.rebuild();
    }

    /// Silent; clamped to the years and to the month's length.
    pub fn set_date(&mut self, year: i32, month: i32, day: i32) {
        self.year = year.max(self.first_year).min(self.last_year);
        self.month = month.clamp(1, 12);
        self.day = day.max(1).min(Self::days_in_month(self.year, self.month));
        self.rebuild();
    }

    pub fn year(&self) -> i32 {
        self.year
    }

    pub fn month(&self) -> i32 {
        self.month
    }

    pub fn day(&self) -> i32 {
        self.day
    }

    /// "14 Mar 1998", "Mar 14, 1998" or "1998-03-14", by style.order.
    pub fn text(&self) -> String {
        let buffer;
        let name = MONTHS_SHORT[(self.month - 1) as usize];
        if self.style.order == DateOrder::MonthDayYear {
            buffer = format!("{} {}, {}", name, self.day, self.year);
        } else if self.style.order == DateOrder::YearMonthDay {
            buffer = format!("{:04}-{:02}-{:02}", self.year, self.month, self.day);
        } else {
            buffer = format!("{} {} {}", self.day, name, self.year);
        }
        buffer
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.wheel.set_bounds(bounds);
    }

    pub fn bounds(&self) -> Rect {
        self.wheel.bounds()
    }

    pub fn preferred_height(&self) -> f32 {
        // The wheel's own style may not have been synchronised yet.
        self.wheel.preferred_height() - wheel_height(&self.wheel.style, false)
            + wheel_height(&self.style.base, false)
    }

    pub fn set_active(&mut self, active: bool) {
        self.wheel.set_active(active);
    }

    pub fn set_engaged(&mut self, engaged: bool) {
        self.wheel.set_engaged(engaged);
    }

    pub fn exit(&self) -> Direction {
        self.wheel.exit()
    }

    /// The wheels themselves, for reading (which column is active, ...).
    pub fn wheel(&self) -> &WheelPicker {
        &self.wheel
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.sync();
        let event = self.wheel.handle(input, feedback);
        if event == Event::Changed {
            self.day = self.wheel.index(self.column_of(DAY)) + 1;
            self.month = self.wheel.index(self.column_of(MONTH)) + 1;
            self.year = self.first_year + self.wheel.index(self.column_of(YEAR));
            self.fit_days();
        }
        event
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.wheel.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.wheel.draw(canvas);
    }

    fn column_of(&self, part: i32) -> i32 {
        match self.built_order {
            DateOrder::MonthDayYear => {
                if part == MONTH {
                    0
                } else if part == DAY {
                    1
                } else {
                    2
                }
            }
            DateOrder::YearMonthDay => {
                if part == YEAR {
                    0
                } else if part == MONTH {
                    1
                } else {
                    2
                }
            }
            _ => {
                if part == DAY {
                    0
                } else if part == MONTH {
                    1
                } else {
                    2
                }
            }
        }
    }

    fn sync(&mut self) {
        self.wheel.style = self.style.base;
        if !self.built
            || self.built_order != self.style.order
            || self.built_months != self.style.months
        {
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        let had = self.built;
        let mut active = DAY;
        if had {
            for part in [DAY, MONTH, YEAR] {
                if self.column_of(part) == self.wheel.column() {
                    active = part;
                }
            }
        }
        self.built_order = self.style.order;
        self.built_months = self.style.months;
        self.built = true;
        let mut days = WheelColumn::default();
        self.day_count = Self::days_in_month(self.year, self.month);
        for d in 1..=self.day_count {
            days.values.push(number(d));
        }
        days.weight = 0.8;
        let mut months = WheelColumn::default();
        for m in 0_i32..12 {
            months
                .values
                .push(if self.style.months == MonthStyle::Number {
                    two_digits(m + 1)
                } else {
                    (if self.style.months == MonthStyle::ShortName {
                        MONTHS_SHORT[m as usize]
                    } else {
                        MONTHS_FULL[m as usize]
                    })
                    .to_string()
                });
        }
        months.weight = if self.style.months == MonthStyle::FullName {
            2.0
        } else {
            1.0
        };
        let mut years = WheelColumn::default();
        for y in self.first_year..=self.last_year {
            years.values.push(number(y));
        }
        years.weight = 1.2;
        years.wrap = false; // after the last year does not come the first
        let mut columns: Vec<WheelColumn> = (0..3).map(|_| Default::default()).collect();
        columns[self.column_of(DAY) as usize] = days;
        columns[self.column_of(MONTH) as usize] = months;
        columns[self.column_of(YEAR) as usize] = years;
        self.wheel.set_columns(columns);
        self.wheel.set_index(self.column_of(DAY), self.day - 1);
        self.wheel.set_index(self.column_of(MONTH), self.month - 1);
        self.wheel
            .set_index(self.column_of(YEAR), self.year - self.first_year);
        if had {
            self.wheel.set_column(self.column_of(active));
        }
    }

    fn fit_days(&mut self) {
        let days = Self::days_in_month(self.year, self.month);
        self.day = self.day.min(days);
        if days == self.day_count {
            return;
        }
        self.day_count = days;
        let mut values: Vec<String> = Vec::new();
        for d in 1..=days {
            values.push(number(d));
        }
        self.wheel.set_values(self.column_of(DAY), values);
    }
}

#[derive(Clone)]
pub struct TimePickerStyle {
    /// What it shares with others.
    pub base: WheelStyle,
    /// 1..12 and an AM / PM wheel instead of 00..23
    pub twelve_hour: bool,
    /// 5 gives 00, 05, 10, ...
    pub minute_step: i32,
    pub am: String,
    pub pm: String,
}

impl Default for TimePickerStyle {
    fn default() -> Self {
        Self {
            base: WheelStyle::default(),
            twelve_hour: false,
            minute_step: 1,
            am: "AM".to_string(),
            pm: "PM".to_string(),
        }
    }
}

/// A time of day on two wheels, or three with AM / PM.
///
///   ui::TimePicker alarm;
///   alarm.style.twelve_hour = true;
///   alarm.style.minute_step = 5;
///   alarm.set_time(19, 30);
#[derive(Clone)]
pub struct TimePicker {
    pub style: TimePickerStyle,
    wheel: WheelPicker,
    hour: i32,
    minute: i32,
    built_twelve: bool,
    built_step: i32,
    built_am: String,
    built_pm: String,
    built: bool,
}

impl Default for TimePicker {
    fn default() -> Self {
        let mut this = Self {
            style: TimePickerStyle::default(),
            wheel: WheelPicker::default(),
            hour: 12,
            minute: 0,
            built_twelve: false,
            built_step: 1,
            built_am: String::new(),
            built_pm: String::new(),
            built: false,
        };
        this.rebuild();
        this
    }
}

impl TimePicker {
    pub fn set_title(&mut self, title: String) {
        self.wheel.set_title(title);
    }

    /// Silent. hour is 0..23 whatever the wheels show.
    pub fn set_time(&mut self, hour: i32, minute: i32) {
        self.hour = hour.clamp(0, 23);
        self.minute = minute.clamp(0, 59);
        self.rebuild();
    }

    pub fn hour(&self) -> i32 {
        self.hour
    }

    pub fn minute(&self) -> i32 {
        self.minute
    }

    /// "19:30" or "7:30 PM".
    pub fn text(&self) -> String {
        if self.style.twelve_hour {
            format!(
                "{}:{:02} {}",
                if self.hour % 12 == 0 {
                    12
                } else {
                    self.hour % 12
                },
                self.minute,
                if self.hour >= 12 {
                    &self.style.pm
                } else {
                    &self.style.am
                }
            )
        } else {
            format!("{:02}:{:02}", self.hour, self.minute)
        }
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.wheel.set_bounds(bounds);
    }

    pub fn bounds(&self) -> Rect {
        self.wheel.bounds()
    }

    pub fn preferred_height(&self) -> f32 {
        self.wheel.preferred_height() - wheel_height(&self.wheel.style, false)
            + wheel_height(&self.style.base, false)
    }

    pub fn set_active(&mut self, active: bool) {
        self.wheel.set_active(active);
    }

    pub fn set_engaged(&mut self, engaged: bool) {
        self.wheel.set_engaged(engaged);
    }

    pub fn exit(&self) -> Direction {
        self.wheel.exit()
    }

    pub fn wheel(&self) -> &WheelPicker {
        &self.wheel
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.sync();
        let event = self.wheel.handle(input, feedback);
        if event == Event::Changed {
            if self.built_twelve {
                self.hour = self.wheel.index(0) + (if self.wheel.index(2) == 1 { 12 } else { 0 });
            } else {
                self.hour = self.wheel.index(0);
            }
            self.minute = self.wheel.index(1) * self.built_step;
        }
        event
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.wheel.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.wheel.draw(canvas);
    }

    fn sync(&mut self) {
        self.wheel.style = self.style.base;
        if !self.built
            || self.built_twelve != self.style.twelve_hour
            || self.built_step != self.style.minute_step.clamp(1, 30)
            || (self.built_am != self.style.am)
            || (self.built_pm != self.style.pm)
        {
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        let active = if self.built { self.wheel.column() } else { 0 };
        self.built_twelve = self.style.twelve_hour;
        self.built_step = self.style.minute_step.clamp(1, 30);
        self.built_am = self.style.am.clone();
        self.built_pm = self.style.pm.clone();
        self.built = true;
        let mut columns: Vec<WheelColumn> = (0..(if self.style.twelve_hour { 3 } else { 2 })
            as usize)
            .map(|_| Default::default())
            .collect();
        if self.style.twelve_hour {
            // A clock face starts at twelve.
            for h in 0_i32..12 {
                columns[0].values.push(number(if h == 0 { 12 } else { h }));
            }
            columns[2].values = vec![self.style.am.clone(), self.style.pm.clone()];
            columns[2].weight = 1.1;
        } else {
            for h in 0_i32..24 {
                columns[0].values.push(two_digits(h));
            }
        }
        {
            let mut m: i32 = 0;
            while m < 60 {
                columns[1].values.push(two_digits(m));
                m += self.built_step;
            }
        }
        columns[1].separator = ":".to_string();
        self.wheel.set_columns(columns);
        self.wheel.set_index(
            0,
            if self.style.twelve_hour {
                self.hour % 12
            } else {
                self.hour
            },
        );
        self.wheel.set_index(1, self.minute / self.built_step);
        if self.style.twelve_hour {
            self.wheel.set_index(2, if self.hour >= 12 { 1 } else { 0 });
        }
        self.wheel.set_column(active);
    }
}

/// between the well's edge and the first and last row
const WELL_PAD: f32 = 6.0;
static MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
static MONTHS_FULL: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
fn wrapped(value: i32, count: i32) -> i32 {
    (value % count + count) % count
}

fn two_digits(value: i32) -> String {
    let text = format!("{:02}", value);
    text
}

fn number(value: i32) -> String {
    let text = format!("{}", value);
    text
}

fn wheel_height(look: &WheelStyle, titled: bool) -> f32 {
    (if titled {
        look.title_size + look.title_gap
    } else {
        0.0
    }) + look.visible.max(1) as f32 * look.row_height
        + 2.0 * WELL_PAD
}
