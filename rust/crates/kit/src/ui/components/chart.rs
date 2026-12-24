// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: BarChart, LineChart, DonutChart and Legend.
//!
//! Charts drawn with the kit's own shapes, so they take a theme like any
//! other component: series colours come from its palette, bars are built in
//! its material, grid lines and labels use its muted text colour and its
//! faces. Values never jump: new data eases in with the theme's spring, and
//! enter() lets bars grow, lines draw themselves and a donut sweep round.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_label, play_cue, refuse,
};
use crate::ui::components::data_common::{
    draw_block, draw_marker, draw_number, draw_readout, format_value, ground_color, inks,
    number_width, rule_color, series_color, visible_on,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::TAU;

/// One line of a line chart, or one bar per category of a bar chart.
#[derive(Clone)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f32>,
    /// alpha 0: the theme's nth series colour
    pub color: Color,
}

impl Default for ChartSeries {
    fn default() -> Self {
        Self {
            name: String::new(),
            values: Vec::new(),
            color: Color::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

/// The value axis of a chart: where it starts, where it ends and how far
/// apart its ticks are.
#[derive(Clone, Copy)]
pub struct ChartScale {
    pub low: f32,
    pub high: f32,
    pub step: f32,
}

impl ChartScale {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        low: 0.0,
        high: 1.0,
        step: 0.25,
    };
}

impl Default for ChartScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The "nice" distance between ticks for a range: 1, 2, 2.5 or 5 times a
/// power of ten, giving about `ticks` intervals.
pub fn nice_step(range: f32, ticks: i32) -> f32 {
    if range <= 0.0 || !range.is_finite() {
        return 1.0;
    }
    let raw = range / ticks.max(1) as f32;
    let magnitude = 10.0_f32.powf(raw.log10().floor());
    let scaled = raw / magnitude;
    let mut nice: f32 = 10.0;
    if scaled <= 1.0 {
        nice = 1.0;
    } else if scaled <= 2.0 {
        nice = 2.0;
    } else if scaled <= 2.5 {
        nice = 2.5;
    } else if scaled <= 5.0 {
        nice = 5.0;
    }
    nice * magnitude
}

/// A scale that holds [low, high] and ends on ticks.
pub fn nice_scale(mut low: f32, mut high: f32, ticks: i32) -> ChartScale {
    if !low.is_finite() || !high.is_finite() {
        return ChartScale::default();
    }
    if high < low {
        core::mem::swap(&mut low, &mut high);
    }
    if high - low < 0.000001 {
        high = low + 1.0;
    }
    let mut scale = ChartScale {
        step: nice_step(high - low, ticks),
        ..ChartScale::default()
    };
    // A hair of slack keeps 30 / 10 from rounding up to a fourth tick.
    scale.low = (low / scale.step + 0.0001).floor() * scale.step;
    scale.high = (high / scale.step - 0.0001).ceil() * scale.step;
    if scale.high <= scale.low {
        scale.high = scale.low + scale.step;
    }
    scale
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LegendPlacement {
    /// on the title's line, at its end
    #[default]
    Top,
    /// a row under the plot
    Bottom,
    /// a column beside the plot (the donut's default)
    Side,
    None,
}

impl LegendPlacement {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Side, Self::None];
}

#[derive(Clone)]
pub struct AxisStyle {
    /// lines across the plot at each tick
    pub grid: bool,
    /// tick values and category names
    pub labels: bool,
    /// about this many intervals
    pub ticks: i32,
    pub label_size: f32,
    /// the scale includes zero
    pub from_zero: bool,
    /// appended to tick values and readouts ("h", "%")
    pub unit: String,
}

impl Default for AxisStyle {
    fn default() -> Self {
        Self {
            grid: true,
            labels: true,
            ticks: 4,
            label_size: 16.0,
            from_zero: true,
            unit: String::new(),
        }
    }
}

/// What the three charts have in common.
#[derive(Clone, Copy)]
pub struct ChartStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// a themed panel behind the chart
    pub panel: bool,
    /// between the panel and the chart (panel = true)
    pub padding: f32,
    pub title_size: f32,
    pub legend: LegendPlacement,
    pub legend_size: f32,
    /// the bubble over the focused bar, point or slice
    pub readout: bool,
    pub readout_size: f32,
    /// seconds bars take to grow, a line to draw, a donut to sweep
    pub entrance: f32,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
}

impl Default for ChartStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            panel: true,
            padding: 16.0,
            title_size: 20.0,
            legend: LegendPlacement::Top,
            legend_size: 17.0,
            readout: true,
            readout_size: 18.0,
            entrance: 0.6,
            exits: EdgeExits::default(),
        }
    }
}

#[derive(Clone, Default)]
pub struct LegendItem {
    pub label: String,
    pub color: Color,
    /// optional, after the label
    pub value: String,
}

#[derive(Clone, Copy)]
pub struct LegendStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub text_size: f32,
    /// the colour mark's size
    pub swatch: f32,
    /// between items in a row
    pub gap: f32,
    /// between rows
    pub row_gap: f32,
    /// one item per row, values at the right edge
    pub vertical: bool,
    /// which text colours to use
    pub on_panel: bool,
    /// of a horizontal legend inside its bounds
    pub align: Align,
    /// opacity of the items that are not highlighted
    pub dim: f32,
}

impl Default for LegendStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            text_size: 17.0,
            swatch: 12.0,
            gap: 20.0,
            row_gap: 8.0,
            vertical: false,
            on_panel: true,
            align: Align::Left,
            dim: 0.45,
        }
    }
}

/// What the colours of a chart mean. The charts draw one themselves; use it
/// alone to label anything else that is colour coded.
#[derive(Clone)]
pub struct Legend {
    pub style: LegendStyle,
    items: Vec<LegendItem>,
    emphasis: Vec<Spring>,
    bounds: Rect,
    highlight: i32,
}

impl Default for Legend {
    fn default() -> Self {
        Self {
            style: LegendStyle::default(),
            items: Vec::new(),
            emphasis: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 300.0, 24.0),
            highlight: -1,
        }
    }
}

impl Legend {
    pub fn set_items(&mut self, items: Vec<LegendItem>) {
        self.items = items;
        if self.emphasis.len() != self.items.len() {
            self.emphasis = vec![
                Spring {
                    value: 1.0,
                    velocity: 0.0,
                    target: 1.0
                };
                self.items.len()
            ];
        }
    }

    pub fn items(&self) -> &[LegendItem] {
        &self.items
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Dims every item but this one; -1 shows them all alike.
    pub fn set_highlight(&mut self, index: i32) {
        self.highlight = index;
    }

    /// The width one row of all the items takes, for placing it.
    pub fn width(&self, paint: &Painter<'_>) -> f32 {
        let mut total: f32 = 0.0;
        for i in 0..self.items.len() {
            total += self.item_width(paint, i) + self.style.gap;
        }
        (total - self.style.gap).max(0.0)
    }

    /// The height it takes in a space this wide (a horizontal legend wraps).
    pub fn height(&self, paint: &Painter<'_>, width: f32) -> f32 {
        if self.items.is_empty() {
            return 0.0;
        }
        if self.style.vertical {
            return self.items.len() as f32 * self.row_height();
        }
        let mut rows: i32 = 1;
        let mut used: f32 = 0.0;
        for i in 0..self.items.len() {
            let item = self.item_width(paint, i).min(width);
            if used > 0.0 && used + self.style.gap + item > width + 0.5 {
                rows += 1;
                used = 0.0;
            }
            used += (if used > 0.0 { self.style.gap } else { 0.0 }) + item;
        }
        rows as f32 * self.row_height() - self.style.row_gap
    }

    pub fn update(&mut self, dt: f32) {
        {
            let mut i: usize = 0;
            while i < self.emphasis.len() {
                let lit = self.highlight < 0 || i as i32 == self.highlight;
                self.emphasis[i].target = if lit { 1.0 } else { 0.0 };
                self.emphasis[i].update(dt, 16.0);
                i += 1;
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_at(canvas, self.bounds);
    }

    /// The same, somewhere else than its bounds.
    pub fn draw_at(&self, canvas: &Canvas<'_>, bounds: Rect) {
        if self.items.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = inks(&paint, self.style.on_panel);
        let size = self.style.text_size;
        let row = self.row_height();
        let alpha = |i: usize| -> f32 {
            let lit = if i < self.emphasis.len() {
                self.emphasis[i].value
            } else {
                1.0
            };
            lerp(self.style.dim, 1.0, lit)
        };
        let swatch = |x: f32, cy: f32, item: &LegendItem, a: f32| {
            let half = self.style.swatch * 0.5;
            draw_marker(canvas, theme, x + half, cy, half, item.color.with_alpha(a));
        };
        if self.style.vertical {
            for i in 0..self.items.len() {
                let item = &self.items[i];
                let cy = bounds.y + (i as f32 + 0.5) * row;
                if cy + row * 0.5 > bounds.y + bounds.h + 1.0 {
                    break;
                }
                let a = alpha(i);
                swatch(bounds.x, cy, item, a);
                let mut right = bounds.x + bounds.w;
                if !item.value.is_empty() {
                    right -= draw_number(
                        &paint,
                        list,
                        &item.value,
                        right,
                        cy + size * 0.35,
                        size,
                        ink.text.with_alpha(a),
                        Align::Right,
                    ) + 10.0;
                }
                let left = bounds.x + self.style.swatch + 10.0;
                paint.label(
                    &fit_label(&paint, &item.label, size, (right - left).max(20.0)),
                    left,
                    cy + size * 0.35,
                    size,
                    ink.muted.with_alpha(a),
                    Align::Left,
                );
            }
            return;
        }
        // Rows of items; a row that would overflow wraps.
        let mut widths = vec![0.0; self.items.len()];
        for i in 0..self.items.len() {
            widths[i] = self.item_width(&paint, i).min(bounds.w);
        }
        let mut first: usize = 0;
        let mut y = bounds.y;
        while first < self.items.len() && y + row <= bounds.y + bounds.h + row * 0.5 {
            let mut end = first;
            let mut used: f32 = 0.0;
            while end < self.items.len()
                && (end == first || used + self.style.gap + widths[end] <= bounds.w + 0.5)
            {
                used += (if end == first { 0.0 } else { self.style.gap }) + widths[end];
                end += 1;
            }
            let mut x = bounds.x;
            if self.style.align == Align::Right {
                x = bounds.x + bounds.w - used;
            } else if self.style.align == Align::Center {
                x = bounds.x + (bounds.w - used) * 0.5;
            }
            let cy = y + row * 0.5 - self.style.row_gap * 0.5;
            for i in first..end {
                let item = &self.items[i];
                let a = alpha(i);
                swatch(x, cy, item, a);
                let mut text_x = x + self.style.swatch + 8.0;
                // Half a pixel of slack: the room is a difference of sums, and a
                // label must not lose its end to rounding.
                let mut room = widths[i] - self.style.swatch - 8.0 + 0.5;
                if !item.value.is_empty() {
                    room -= 8.0 + number_width(&paint, &item.value, size);
                }
                text_x += paint.label(
                    &fit_label(&paint, &item.label, size, room.max(16.0)),
                    text_x,
                    cy + size * 0.35,
                    size,
                    ink.muted.with_alpha(a),
                    Align::Left,
                );
                if !item.value.is_empty() {
                    draw_number(
                        &paint,
                        list,
                        &item.value,
                        text_x + 8.0,
                        cy + size * 0.35,
                        size,
                        ink.text.with_alpha(a),
                        Align::Left,
                    );
                }
                x += widths[i] + self.style.gap;
            }
            first = end;
            y += row;
        }
    }

    fn item_width(&self, paint: &Painter<'_>, index: usize) -> f32 {
        let item = &self.items[index];
        let mut width =
            self.style.swatch + 8.0 + paint.label_width(&item.label, self.style.text_size);
        if !item.value.is_empty() {
            width += 8.0 + number_width(paint, &item.value, self.style.text_size);
        }
        width
    }

    fn row_height(&self) -> f32 {
        self.style.text_size + self.style.row_gap + 4.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BarLayout {
    /// a category's bars stand side by side; each bar takes the focus
    #[default]
    Grouped,
    /// ... on top of each other; the focus takes a whole category
    Stacked,
}

impl BarLayout {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Grouped, Self::Stacked];
}

#[derive(Clone)]
pub struct BarChartStyle {
    /// What it shares with others.
    pub base: ChartStyle,
    /// bars run left to right, categories top to bottom
    pub horizontal: bool,
    pub layout: BarLayout,
    /// the share of a category's room its bars take
    pub slot_fill: f32,
    /// between the bars of a group
    pub bar_gap: f32,
    /// corner of a bar, at most the theme's control radius
    pub radius: f32,
    /// each bar's value at its end
    pub value_labels: bool,
    /// seconds between categories starting to grow
    pub grow_step: f32,
    /// the plate behind the focused bar or category
    pub highlight: HighlightStyle,
    pub axis: AxisStyle,
}

impl Default for BarChartStyle {
    fn default() -> Self {
        Self {
            base: ChartStyle::default(),
            horizontal: false,
            layout: BarLayout::Grouped,
            slot_fill: 0.68,
            bar_gap: 3.0,
            radius: 5.0,
            value_labels: false,
            grow_step: 0.045,
            highlight: HighlightStyle::default(),
            axis: AxisStyle::default(),
        }
    }
}

/// Bars per category, vertical or horizontal, grouped or stacked.
///
///   ui::BarChart chart;
///   chart.title = "Hours played";
///   chart.set_categories({"Mon", "Tue", "Wed"});
///   chart.set_series({{"Solo", {2, 4, 3}}, {"Co-op", {1, 0, 2}}});
///   chart.set_bounds({96, 300, 420, 280});
///   chart.enter();
///   ...
///   chart.set_series(next_week);      // the bars ease to the new values
#[derive(Clone)]
pub struct BarChart {
    pub style: BarChartStyle,
    pub title: String,
    categories: Vec<String>,
    series: Vec<ChartSeries>,
    /// series * categories, eased
    values: Vec<Bounce>,
    legend: Legend,
    bounds: Rect,
    scale: ChartScale,
    /// the eased end of the scale
    high: Spring,
    low: Spring,
    scale_set: bool,
    category: i32,
    member: i32,
    active: bool,
    age: f32,
    exit: Direction,
    /// the focus along the categories, eased
    cursor: Spring,
    active_amount: Spring,
    refusal: Pulse,
    press: Pulse,
}

impl Default for BarChart {
    fn default() -> Self {
        Self {
            style: BarChartStyle::default(),
            title: String::new(),
            categories: Vec::new(),
            series: Vec::new(),
            values: Vec::new(),
            legend: Legend::default(),
            bounds: Rect::new(0.0, 0.0, 420.0, 280.0),
            scale: ChartScale::default(),
            high: Spring::default(),
            low: Spring::default(),
            scale_set: false,
            category: 0,
            member: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            cursor: Spring::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            refusal: Pulse::default(),
            press: Pulse::default(),
        }
    }
}

impl BarChart {
    pub fn set_categories(&mut self, categories: Vec<String>) {
        let before = self.categories();
        self.categories = categories;
        let count = self.categories();
        if count != before {
            // Another number of categories: the bars cannot be matched up, so
            // they start again from their values.
            let rows = self.series.len() as i32;
            self.values = vec![Bounce::default(); (rows * count) as usize];
            for s in 0..rows {
                for c in 0..count {
                    let to = self.target(s, c);
                    self.values[(s * count + c) as usize].snap(to);
                }
            }
            self.category = self.category.max(0).min((count - 1).max(0));
        }
        self.retarget();
    }

    /// snap places the bars at once instead of easing them.
    pub fn set_series(&mut self, series: Vec<ChartSeries>, snap: bool) {
        let old_series = self.series.len() as i32;
        let old_categories = self.categories();
        let old = core::mem::take(&mut self.values);
        self.series = series;
        let count = self.categories();
        let rows = self.series.len() as i32;
        self.values = vec![Bounce::default(); (rows * count) as usize];
        for s in 0..rows {
            for c in 0..count {
                let to = self.target(s, c);
                let value = &mut self.values[(s * count + c) as usize];
                // A bar that was there keeps its height and eases to the new one;
                // a new bar grows from nothing.
                if s < old_series && c < old_categories {
                    *value = old[(s * old_categories + c) as usize];
                }
                value.target = to;
                if snap {
                    value.snap(value.target);
                }
            }
        }
        self.category = self.category.max(0).min((count - 1).max(0));
        self.member = self.member.max(0).min((rows - 1).max(0));
        self.retarget();
        if snap || !self.scale_set {
            self.high.snap(self.scale.high);
            self.low.snap(self.scale.low);
            self.scale_set = true;
            self.cursor.snap(self.cursor.target);
        }
    }

    pub fn series(&self) -> &[ChartSeries] {
        &self.series
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The focused category, and the focused series inside it (0 when stacked).
    pub fn focus(&self) -> i32 {
        self.category
    }

    pub fn focus_series(&self) -> i32 {
        if self.style.layout == BarLayout::Stacked {
            0
        } else {
            self.member
        }
    }

    pub fn set_focus(&mut self, category: i32, series: i32) {
        self.category = category.max(0).min((self.categories() - 1).max(0));
        self.member = series.max(0).min((self.series.len() as i32 - 1).max(0));
        self.retarget();
        self.cursor.snap(self.cursor.target);
    }

    /// The value under the focus: a bar's, or a category's total when stacked.
    pub fn focused_value(&self) -> f32 {
        if self.series.is_empty() || self.categories() == 0 {
            return 0.0;
        }
        if self.style.layout == BarLayout::Grouped {
            return self.target(self.member, self.category);
        }
        let mut sum: f32 = 0.0;
        for s in 0..self.series.len() as i32 {
            sum += self.target(s, self.category).max(0.0);
        }
        sum
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let count = self.categories();
        let rows = self.series.len() as i32;
        if count == 0 || rows == 0 {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let forward = if self.style.horizontal {
                Direction::Down
            } else {
                Direction::Right
            };
            let backward = if self.style.horizontal {
                Direction::Up
            } else {
                Direction::Left
            };
            let stacked = self.style.layout == BarLayout::Stacked;
            let total = if stacked { count } else { count * rows };
            let index = if stacked {
                self.category
            } else {
                self.category * rows + self.member
            };
            let mut next: i32 = -1;
            if input.nav == forward {
                next = index + 1;
            } else if input.nav == backward {
                next = index - 1;
            }
            if next < 0 || next >= total {
                if self.style.base.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(feedback, &self.style.base.base, input, &mut self.refusal, x);
            }
            self.category = if stacked { next } else { next / rows };
            self.member = if stacked { self.member } else { next % rows };
            self.retarget();
            // A taller bar sounds higher.
            let range = (self.scale.high - self.scale.low).max(0.000001);
            let level = clamp01((self.focused_value() - self.scale.low) / range);
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.move_,
                x,
                lerp(0.94, 1.1, level),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.retarget(); // a knob (layout, ticks, theme) may have changed
        for value in &mut self.values {
            ease(value, dt, &self.style.base.base);
        }
        let omega = (self.style.base.base.omega() * 0.6).max(8.0).min(60.0);
        self.high.update(dt, omega);
        self.low.update(dt, omega);
        self.cursor
            .update(dt, self.style.base.base.omega().max(18.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.refusal.update(dt, 9.0);
        self.press.update(dt, 10.0);
        self.legend.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let count = self.categories();
        let rows = self.series.len() as i32;
        let frame = begin_chart(
            canvas,
            &paint,
            &self.style.base,
            self.bounds,
            &self.title,
            &self.legend,
            rows > 1,
        );
        if frame.legend_shown {
            self.legend.draw_at(canvas, frame.legend);
        }
        if count == 0 || rows == 0 {
            return;
        }
        let ink = inks(&paint, self.style.base.panel);
        let axis = &self.style.axis;
        let mut scale = Axis::default();
        scale.low = self.low.value;
        scale.high = self.high.value.max(self.low.value + 0.000001);
        scale.ticks = self.scale;
        let stacked = self.style.layout == BarLayout::Stacked;
        let across = self.style.horizontal;
        // ---- the plot, inside the room the axis text takes ----
        let mut plot = frame.plot;
        if across {
            let mut names: f32 = 0.0;
            if axis.labels {
                for name in &self.categories {
                    names = names.max(paint.label_width(name, axis.label_size));
                }
                names = names.min(plot.w * 0.3) + 10.0;
            }
            let below = if axis.labels {
                axis.label_size + 10.0
            } else {
                0.0
            };
            // Half a tick label hangs past each end of the axis.
            let half = if axis.labels {
                widest_tick(&paint, axis, self.scale) * 0.5
            } else {
                0.0
            };
            plot = Rect::new(
                plot.x + names.max(half),
                plot.y + 2.0,
                plot.w - names.max(half) - half - 2.0,
                plot.h - below - 2.0,
            );
            draw_value_axis_x(canvas, &paint, axis, self.style.base.panel, plot, scale);
        } else {
            let left = if axis.labels {
                widest_tick(&paint, axis, self.scale) + 10.0
            } else {
                0.0
            };
            let below = if axis.labels {
                axis.label_size + 10.0
            } else {
                0.0
            };
            // A figure over the tallest bar needs room above the plot.
            let above = if self.style.value_labels {
                axis.label_size + 8.0
            } else {
                axis.label_size * 0.5
            };
            plot = Rect::new(
                plot.x + left,
                plot.y + above,
                plot.w - left,
                plot.h - below - above,
            );
            draw_value_axis_y(canvas, &paint, axis, self.style.base.panel, plot, scale);
        }
        if plot.w < 8.0 || plot.h < 8.0 {
            return;
        }
        let along = if across { plot.h } else { plot.w };
        let slot = along / count as f32;
        let fill = slot * self.style.slot_fill.clamp(0.1, 1.0);
        let members = if stacked { 1 } else { rows };
        let bar = ((fill - self.style.bar_gap * (members - 1) as f32) / members as f32).max(2.0);
        let start = if across { plot.y } else { plot.x };
        // Where bar `member` of category `c` starts along the category axis.
        let bar_start = |c: i32, member: i32| -> f32 {
            start
                + c as f32 * slot
                + (slot - fill) * 0.5
                + member as f32 * (bar + self.style.bar_gap)
        };
        // A bar from value v0 to v1 at `from` along the category axis.
        let bar_rect = |from: f32, v0: f32, v1: f32| -> Rect {
            let a = clamp01(scale.at(v0.min(v1)));
            let b = clamp01(scale.at(v0.max(v1)));
            if across {
                return Rect::new(plot.x + plot.w * a, from, plot.w * (b - a), bar);
            }
            Rect::new(from, plot.y + plot.h * (1.0 - b), bar, plot.h * (b - a))
        };
        let grow = |c: i32| -> f32 {
            if self.style.base.base.reduced_motion || self.style.base.entrance <= 0.0 {
                return 1.0;
            }
            stagger(self.age, c, self.style.grow_step, self.style.base.entrance)
        };
        let fade = if self.style.base.base.reduced_motion {
            cubic_out(self.age / 0.2)
        } else {
            1.0
        };
        // ---- the plate behind the focus ----
        let cursor = self
            .cursor
            .value
            .max(0.0)
            .min((if stacked { count - 1 } else { count * rows - 1 }) as f32);
        let cursor_start = |at: f32| -> f32 {
            let index = at as i32;
            if stacked {
                bar_start(index, 0)
            } else {
                bar_start(index / rows, index % rows)
            }
        };
        let lower = cursor.floor();
        let focus_start = lerp(
            cursor_start(lower),
            cursor_start(cursor.ceil()),
            cursor - lower,
        ) + shake(self.refusal.value, canvas.time, 8.0, 9.0);
        {
            let grow_by = 5.0 - 2.0 * self.press.value;
            let plate = if across {
                Rect::new(plot.x, focus_start - grow_by, plot.w, bar + 2.0 * grow_by)
            } else {
                Rect::new(focus_start - grow_by, plot.y, bar + 2.0 * grow_by, plot.h)
            };
            draw_plate(
                canvas,
                &self.style.base.base,
                self.style.highlight,
                plate,
                (0.25 + 0.75 * self.active_amount.value) * fade,
            );
        }
        // ---- the bars ----
        let radius = self.style.radius.min(theme.radius);
        let base_value = 0.0_f32.max(scale.low).min(scale.high);
        list.push_opacity(fade);
        for c in 0..count {
            let g = grow(c);
            let mut stack: f32 = 0.0;
            for s in 0..rows {
                let value = self.shown(s, c) * g;
                let index = if stacked { c } else { c * rows + s };
                let lit = clamp01(1.0 - (cursor - index as f32).abs());
                // The bars beside the focus step back a little while the chart
                // has it, so the focused one reads first.
                let dim = 1.0 - 0.26 * self.active_amount.value * (1.0 - lit);
                let color = series_ink(
                    &self.style.base.base,
                    self.series[s as usize].color,
                    s,
                    self.style.base.panel,
                )
                .with_alpha(dim);
                let mut r;
                if stacked {
                    let top = stack + value.max(0.0);
                    r = bar_rect(bar_start(c, 0), stack, top);
                    stack = top;
                    // A hairline of the ground between the parts of a stack.
                    if s > 0 && (if across { r.w } else { r.h }) > 3.0 {
                        if across {
                            r.x += 1.5;
                            r.w -= 1.5;
                        } else {
                            r.h -= 1.5;
                        }
                    }
                } else {
                    r = bar_rect(bar_start(c, s), base_value, value);
                }
                draw_block(canvas, theme, r, radius, color);
                if self.style.value_labels && (!stacked || s == rows - 1) {
                    let figure = if stacked { stack } else { value };
                    let text = with_unit((figure * 10.0).round() / 10.0, &axis.unit);
                    let size = axis.label_size;
                    let tone = mix(ink.muted, ink.text, lit * self.active_amount.value);
                    if across {
                        draw_number(
                            &paint,
                            list,
                            &text,
                            r.x + r.w + 6.0,
                            r.cy() + size * 0.35,
                            size,
                            tone.with_alpha(g),
                            Align::Left,
                        );
                    } else if number_width(&paint, &text, size)
                        <= (if stacked { fill } else { bar }) + 10.0
                    {
                        draw_number(
                            &paint,
                            list,
                            &text,
                            r.cx(),
                            r.y - 6.0,
                            size,
                            tone.with_alpha(g),
                            Align::Center,
                        );
                    }
                }
            }
        }
        list.pop_opacity();
        // ---- category names ----
        // Names that do not fit their slot are shortened together, to three
        // letters, two or one: "Mon Tue W..." would be worse than "M T W".
        let mut letters: usize = 64;
        if axis.labels && !across {
            for limit in [64, 3, 2, 1] {
                letters = limit;
                let mut fits = true;
                for name in &self.categories {
                    fits = fits
                        && paint.label_width(&first_letters(name, limit), axis.label_size)
                            <= slot - 5.0;
                }
                if fits {
                    break;
                }
            }
        }
        if axis.labels {
            {
                let mut c: i32 = 0;
                while c < count && c < self.categories.len() as i32 {
                    let lit = if c == self.category { 1.0 } else { 0.0 };
                    let tone = mix(ink.muted, ink.text, lit * self.active_amount.value);
                    let name = first_letters(&self.categories[c as usize], letters);
                    let centre = start + (c as f32 + 0.5) * slot;
                    if across {
                        paint.label(
                            &fit_label(&paint, &name, axis.label_size, plot.x - frame.plot.x - 8.0),
                            plot.x - 10.0,
                            centre + axis.label_size * 0.35,
                            axis.label_size,
                            tone,
                            Align::Right,
                        );
                    } else {
                        paint.label(
                            &name,
                            centre,
                            plot.y + plot.h + axis.label_size + 6.0,
                            axis.label_size,
                            tone,
                            Align::Center,
                        );
                    }
                    c += 1;
                }
            }
        }
        // ---- the readout ----
        if self.style.base.readout && self.active_amount.value > 0.01 {
            let c = self.category;
            let mut text = String::new();
            if !stacked && rows > 1 {
                text = format!("{} ", self.series[self.member as usize].name);
            }
            if c < self.categories.len() as i32 {
                text.push_str(&format!("{}: ", self.categories[c as usize]));
            }
            text.push_str(&with_unit(self.focused_value(), &axis.unit));
            let mut value: f32 = 0.0;
            if stacked {
                for s in 0..rows {
                    value += self.shown(s, c).max(0.0);
                }
            } else {
                value = self.shown(self.member, c);
            }
            let r = bar_rect(focus_start, base_value, value * grow(c));
            let keep = if self.style.base.panel {
                self.bounds.inset(4.0)
            } else {
                self.bounds
            };
            if across {
                draw_readout(
                    canvas,
                    &self.style.base.base,
                    &text,
                    (r.x + r.w + 40.0).min(plot.x + plot.w),
                    r.y,
                    self.style.base.readout_size,
                    keep,
                    self.active_amount.value * fade,
                );
            } else {
                draw_readout(
                    canvas,
                    &self.style.base.base,
                    &text,
                    r.cx(),
                    r.y - 4.0,
                    self.style.base.readout_size,
                    keep,
                    self.active_amount.value * fade,
                );
            }
        }
    }

    fn categories(&self) -> i32 {
        let mut count = self.categories.len();
        for series in &self.series {
            count = count.max(series.values.len());
        }
        count as i32
    }

    fn target(&self, series: i32, category: i32) -> f32 {
        let s = &self.series[series as usize];
        if category < s.values.len() as i32 {
            s.values[category as usize]
        } else {
            0.0
        }
    }

    fn shown(&self, series: i32, category: i32) -> f32 {
        let at = (series * self.categories() + category) as usize;
        if at < self.values.len() {
            self.values[at].value
        } else {
            0.0
        }
    }

    fn retarget(&mut self) {
        let count = self.categories();
        let rows = self.series.len() as i32;
        let mut low: f32 = 0.0;
        let mut high: f32 = 0.0;
        let mut first = true;
        for c in 0..count {
            let mut sum: f32 = 0.0;
            for s in 0..rows {
                let value = self.target(s, c);
                sum += value.max(0.0);
                if self.style.layout == BarLayout::Grouped {
                    low = if first { value } else { low.min(value) };
                    high = if first { value } else { high.max(value) };
                    first = false;
                }
            }
            if self.style.layout == BarLayout::Stacked {
                low = if first { sum } else { low.min(sum) };
                high = if first { sum } else { high.max(sum) };
                first = false;
            }
        }
        if self.style.axis.from_zero || self.style.layout == BarLayout::Stacked {
            low = low.min(0.0);
            high = high.max(0.0);
        }
        self.scale = nice_scale(low, high, self.style.axis.ticks);
        self.high.target = self.scale.high;
        self.low.target = self.scale.low;
        self.cursor.target = if self.style.layout == BarLayout::Stacked {
            self.category as f32
        } else {
            (self.category * rows.max(1) + self.member) as f32
        };
        let mut items: Vec<LegendItem> = Vec::new();
        for s in 0..rows {
            items.push(LegendItem {
                label: self.series[s as usize].name.clone(),
                color: series_ink(
                    &self.style.base.base,
                    self.series[s as usize].color,
                    s,
                    self.style.base.panel,
                ),
                value: "".to_string(),
            });
        }
        self.legend.set_items(items);
        self.legend.style.base.theme = self.style.base.base.theme;
        self.legend.style.text_size = self.style.base.legend_size;
        self.legend.style.on_panel = self.style.base.panel;
        self.legend.style.align = if self.style.base.legend == LegendPlacement::Bottom {
            Align::Center
        } else {
            Align::Right
        };
        self.legend.set_highlight(
            if self.style.layout == BarLayout::Grouped && rows > 1 && self.active {
                self.member
            } else {
                -1
            },
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LineShape {
    /// straight, or stepped in a pixel-art theme
    #[default]
    Theme,
    /// point to point
    Straight,
    /// level until the next point, then a jump
    Stepped,
}

impl LineShape {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Theme, Self::Straight, Self::Stepped];
}

#[derive(Clone)]
pub struct LineChartStyle {
    /// What it shares with others.
    pub base: ChartStyle,
    pub shape: LineShape,
    pub line_width: f32,
    /// a fill fading down from each line
    pub area: bool,
    /// its opacity under the line
    pub area_alpha: f32,
    /// width of the strips the fill is built from
    pub area_step: f32,
    /// a dot on every value
    pub points: bool,
    /// its radius; the cursor's dots are a little larger
    pub point_size: f32,
    pub axis: AxisStyle,
}

impl Default for LineChartStyle {
    fn default() -> Self {
        Self {
            base: ChartStyle::default(),
            shape: LineShape::Theme,
            line_width: 3.5,
            area: true,
            area_alpha: 0.34,
            area_step: 4.0,
            points: false,
            point_size: 5.0,
            axis: AxisStyle::default(),
        }
    }
}

/// One or more series over the same steps, with a cursor that left and right
/// move from step to step and a readout of the values under it.
///
///   ui::LineChart chart;
///   chart.title = "Frame time";
///   chart.set_labels({"0", "10", "20", "30"});
///   chart.set_series({{"ms", {16.6f, 17.1f, 16.4f, 18.0f}}});
#[derive(Clone)]
pub struct LineChart {
    pub style: LineChartStyle,
    pub title: String,
    labels: Vec<String>,
    series: Vec<ChartSeries>,
    /// series * steps, eased
    values: Vec<Bounce>,
    legend: Legend,
    bounds: Rect,
    scale: ChartScale,
    high: Spring,
    low: Spring,
    scale_set: bool,
    cursor: i32,
    active: bool,
    age: f32,
    exit: Direction,
    /// the cursor along the steps, eased
    cursor_x: Spring,
    active_amount: Spring,
    refusal: Pulse,
}

impl Default for LineChart {
    fn default() -> Self {
        Self {
            style: LineChartStyle::default(),
            title: String::new(),
            labels: Vec::new(),
            series: Vec::new(),
            values: Vec::new(),
            legend: Legend::default(),
            bounds: Rect::new(0.0, 0.0, 420.0, 280.0),
            scale: ChartScale::default(),
            high: Spring::default(),
            low: Spring::default(),
            scale_set: false,
            cursor: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            cursor_x: Spring::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            refusal: Pulse::default(),
        }
    }
}

impl LineChart {
    pub fn set_labels(&mut self, labels: Vec<String>) {
        self.labels = labels;
    }

    pub fn set_series(&mut self, series: Vec<ChartSeries>, snap: bool) {
        let old_series = self.series.len() as i32;
        let old_steps = self.steps();
        let old = core::mem::take(&mut self.values);
        self.series = series;
        let count = self.steps();
        let rows = self.series.len() as i32;
        self.values = vec![Bounce::default(); (rows * count) as usize];
        for s in 0..rows {
            let given = &self.series[s as usize].values;
            for i in 0..count {
                let target = if i < given.len() as i32 {
                    given[i as usize]
                } else if given.is_empty() {
                    0.0
                } else {
                    given[given.len() - 1]
                };
                let value = &mut self.values[(s * count + i) as usize];
                // A new line rises from where the old one was, or from its own
                // level when there was none: a line growing out of zero would
                // read as a spike.
                if s < old_series && i < old_steps {
                    *value = old[(s * old_steps + i) as usize];
                } else {
                    value.snap(target);
                }
                value.target = target;
                if snap {
                    value.snap(target);
                }
            }
        }
        self.rescale();
        self.cursor = self.cursor.max(0).min((count - 1).max(0));
        self.cursor_x.target = self.cursor as f32;
        if snap || !self.scale_set {
            self.high.snap(self.scale.high);
            self.low.snap(self.scale.low);
            self.cursor_x.snap(self.cursor_x.target);
            self.scale_set = true;
        }
        self.sync_legend();
    }

    pub fn series(&self) -> &[ChartSeries] {
        &self.series
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The step the cursor is on.
    pub fn focus(&self) -> i32 {
        self.cursor
    }

    pub fn set_focus(&mut self, step: i32) {
        self.cursor = step.max(0).min((self.steps() - 1).max(0));
        self.cursor_x.snap(self.cursor as f32);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let count = self.steps();
        if count == 0 {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let mut next: i32 = -1;
            if input.nav == Direction::Right {
                next = self.cursor + 1;
            } else if input.nav == Direction::Left {
                next = self.cursor - 1;
            }
            if next < 0 || next >= count {
                if self.style.base.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(feedback, &self.style.base.base, input, &mut self.refusal, x);
            }
            self.cursor = next;
            self.cursor_x.target = self.cursor as f32;
            // The tick follows the first line: up the chart, up the scale.
            let range = (self.scale.high - self.scale.low).max(0.000001);
            let level =
                clamp01((self.values[self.cursor as usize].target - self.scale.low) / range);
            let along = if count > 1 {
                self.cursor as f32 / (count - 1) as f32
            } else {
                0.5
            };
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.move_,
                self.bounds.x + self.bounds.w * lerp(0.2, 0.9, along),
                lerp(0.94, 1.1, level),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.rescale(); // a knob (ticks, from_zero) may have changed
        for value in &mut self.values {
            ease(value, dt, &self.style.base.base);
        }
        let omega = (self.style.base.base.omega() * 0.6).max(8.0).min(60.0);
        self.high.update(dt, omega);
        self.low.update(dt, omega);
        self.cursor_x
            .update(dt, self.style.base.base.omega().max(18.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.refusal.update(dt, 9.0);
        self.sync_legend();
        self.legend.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let count = self.steps();
        let rows = self.series.len() as i32;
        let frame = begin_chart(
            canvas,
            &paint,
            &self.style.base,
            self.bounds,
            &self.title,
            &self.legend,
            rows > 1,
        );
        if frame.legend_shown {
            self.legend.draw_at(canvas, frame.legend);
        }
        if count == 0 || rows == 0 {
            return;
        }
        let ink = inks(&paint, self.style.base.panel);
        let axis = &self.style.axis;
        let mut scale = Axis::default();
        scale.low = self.low.value;
        scale.high = self.high.value.max(self.low.value + 0.000001);
        scale.ticks = self.scale;
        let left = if axis.labels {
            widest_tick(&paint, axis, self.scale) + 10.0
        } else {
            0.0
        };
        let below = if axis.labels {
            axis.label_size + 10.0
        } else {
            0.0
        };
        let plot = Rect::new(
            frame.plot.x + left,
            frame.plot.y + axis.label_size * 0.5,
            frame.plot.w - left,
            frame.plot.h - below - axis.label_size * 0.5,
        );
        if plot.w < 8.0 || plot.h < 8.0 {
            return;
        }
        draw_value_axis_y(canvas, &paint, axis, self.style.base.panel, plot, scale);
        // The first and last points sit a little inside the plot, so their dots
        // and the line's round ends are not cut by it.
        const INSET: f32 = 8.0;
        let x0 = plot.x + INSET;
        let span = (plot.w - 2.0 * INSET).max(1.0);
        let x_at = |step: f32| -> f32 {
            if count > 1 {
                x0 + span * step / (count - 1) as f32
            } else {
                plot.cx()
            }
        };
        let y_at = |value: f32| -> f32 { plot.y + plot.h * (1.0 - clamp01(scale.at(value))) };
        let stepped = self.style.shape == LineShape::Stepped
            || self.style.shape == LineShape::Theme && theme.corner == Corner::Pixel;
        // The value of a series at a fractional step.
        let value_at = |s: i32, step: f32| -> f32 {
            let clamped = step.max(0.0).min((count - 1) as f32);
            let lower = clamped as i32;
            let upper = (lower + 1).min(count - 1);
            if stepped {
                return self.shown(s, lower);
            }
            lerp(
                self.shown(s, lower),
                self.shown(s, upper),
                clamped - lower as f32,
            )
        };
        let plain = self.style.base.base.reduced_motion || self.style.base.entrance <= 0.0;
        let reveal = if plain {
            1.0
        } else {
            cubic_out(self.age / (self.style.base.entrance * 1.3))
        };
        let fade = if self.style.base.base.reduced_motion {
            cubic_out(self.age / 0.2)
        } else {
            1.0
        };
        let limit = x0 + span * reveal; // nothing is drawn right of this yet
        list.push_opacity(fade);
        // ---- the fills, under every line ----
        if self.style.area && count > 1 {
            let base = plot.y + plot.h;
            let width = self.style.area_step.max(1.0);
            let strips = ((limit - x0) / width).ceil() as i32;
            for s in 0..rows {
                let color = series_ink(
                    &self.style.base.base,
                    self.series[s as usize].color,
                    s,
                    self.style.base.panel,
                );
                // More lines, fainter fills: they overlap.
                let strength = self.style.area_alpha / (1.0 + 0.5 * (rows - 1) as f32);
                for k in 0..strips {
                    let x = x0 + k as f32 * width;
                    let w = width.min(limit - x);
                    let step = (x + w * 0.5 - x0) / span * (count - 1) as f32;
                    let y = y_at(value_at(s, step));
                    if base - y > 0.5 && w > 0.0 {
                        list.gradient_rect(
                            Rect::new(x, y, w + 0.5, base - y),
                            0.0,
                            color.with_alpha(strength),
                            color.with_alpha(0.0),
                        );
                    }
                }
            }
        }
        // ---- the lines ----
        for s in 0..rows {
            let color = series_ink(
                &self.style.base.base,
                self.series[s as usize].color,
                s,
                self.style.base.panel,
            );
            let width = self.style.line_width;
            if count == 1 {
                draw_marker(
                    canvas,
                    theme,
                    plot.cx(),
                    y_at(self.shown(s, 0)),
                    self.style.point_size,
                    color,
                );
                continue;
            }
            {
                let mut i: i32 = 0;
                while i + 1 < count {
                    let xa = x_at(i as f32);
                    let mut xb = x_at((i + 1) as f32);
                    if xa >= limit {
                        break;
                    }
                    let ya = y_at(self.shown(s, i));
                    let mut yb = y_at(self.shown(s, i + 1));
                    let cut = xb > limit;
                    if cut {
                        yb = lerp(ya, yb, (limit - xa) / (xb - xa));
                        xb = limit;
                    }
                    if stepped {
                        // Level, then a jump: axis-aligned pieces stay crisp.
                        list.rounded_rect(
                            Rect::new(xa - width * 0.5, ya - width * 0.5, xb - xa + width, width),
                            0.0,
                            color,
                        );
                        if !cut {
                            let jump = y_at(self.shown(s, i + 1));
                            list.rounded_rect(
                                Rect::new(
                                    xb - width * 0.5,
                                    ya.min(jump) - width * 0.5,
                                    width,
                                    (jump - ya).abs() + width,
                                ),
                                0.0,
                                color,
                            );
                        }
                    } else {
                        list.line(xa, ya, xb, yb, width, color);
                    }
                    i += 1;
                }
            }
            if self.style.points {
                for i in 0..count {
                    let x = x_at(i as f32);
                    if x <= limit + 0.5 {
                        draw_marker(
                            canvas,
                            theme,
                            x,
                            y_at(self.shown(s, i)),
                            self.style.point_size,
                            color,
                        );
                    }
                }
            }
        }
        list.pop_opacity();
        // ---- step names: as many as fit ----
        if axis.labels && !self.labels.is_empty() {
            let mut widest: f32 = 0.0;
            for label in &self.labels {
                widest = widest.max(paint.label_width(label, axis.label_size));
            }
            let fit = ((plot.w / (widest + 18.0)) as i32).max(1);
            let every = ((count + fit - 1) / fit).max(1);
            {
                let mut i: i32 = 0;
                while i < count && i < self.labels.len() as i32 {
                    let lit = clamp01(1.0 - (self.cursor_x.value - i as f32).abs());
                    let half = paint.label_width(&self.labels[i as usize], axis.label_size) * 0.5;
                    let x = x_at(i as f32)
                        .max(plot.x + half)
                        .min(plot.x + plot.w - half);
                    paint.label(
                        &self.labels[i as usize],
                        x,
                        plot.y + plot.h + axis.label_size + 6.0,
                        axis.label_size,
                        mix(ink.muted, ink.text, lit * self.active_amount.value),
                        Align::Center,
                    );
                    i += every;
                }
            }
        }
        // ---- the cursor ----
        let amount = self.active_amount.value * fade;
        if amount > 0.01 {
            let at = self.cursor_x.value.max(0.0).min((count - 1) as f32);
            let x = x_at(at) + shake(self.refusal.value, canvas.time, 8.0, 9.0);
            list.rounded_rect(
                Rect::new(x - 1.0, plot.y, 2.0, plot.h),
                0.0,
                ink.muted.with_alpha(0.7 * amount),
            );
            let ground = ground_color(theme, self.style.base.panel);
            let mut top = plot.y + plot.h;
            for s in 0..rows {
                let color = series_ink(
                    &self.style.base.base,
                    self.series[s as usize].color,
                    s,
                    self.style.base.panel,
                );
                let y = y_at(value_at(s, at));
                top = top.min(y);
                // A rim in the ground colour parts the dot from the line.
                draw_marker(
                    canvas,
                    theme,
                    x,
                    y,
                    self.style.point_size + 5.0,
                    ground.with_alpha(amount),
                );
                draw_marker(
                    canvas,
                    theme,
                    x,
                    y,
                    self.style.point_size + 2.0,
                    color.with_alpha(amount),
                );
            }
            if self.style.base.readout {
                let mut text = String::new();
                if self.cursor < self.labels.len() as i32 {
                    text = format!("{}: ", self.labels[self.cursor as usize]);
                }
                for s in 0..rows {
                    if s > 0 {
                        text.push_str(" / ");
                    }
                    let value = self.values[(s * count + self.cursor) as usize].target;
                    text.push_str(&with_unit((value * 10.0).round() / 10.0, &axis.unit));
                }
                draw_readout(
                    canvas,
                    &self.style.base.base,
                    &text,
                    x,
                    top - self.style.point_size - 8.0,
                    self.style.base.readout_size,
                    if self.style.base.panel {
                        self.bounds.inset(4.0)
                    } else {
                        self.bounds
                    },
                    amount,
                );
            }
        }
    }

    fn steps(&self) -> i32 {
        let mut count: usize = 0;
        for series in &self.series {
            count = count.max(series.values.len());
        }
        count as i32
    }

    fn shown(&self, series: i32, step: i32) -> f32 {
        let at = (series * self.steps() + step) as usize;
        if at < self.values.len() {
            self.values[at].value
        } else {
            0.0
        }
    }

    fn rescale(&mut self) {
        let mut low: f32 = 0.0;
        let mut high: f32 = 0.0;
        let mut first = true;
        for &value in &self.values {
            low = if first {
                value.target
            } else {
                low.min(value.target)
            };
            high = if first {
                value.target
            } else {
                high.max(value.target)
            };
            first = false;
        }
        if self.style.axis.from_zero {
            low = low.min(0.0);
            high = high.max(0.0);
        }
        self.scale = nice_scale(low, high, self.style.axis.ticks);
        self.high.target = self.scale.high;
        self.low.target = self.scale.low;
    }

    fn sync_legend(&mut self) {
        let mut items: Vec<LegendItem> = Vec::new();
        for s in 0..self.series.len() {
            items.push(LegendItem {
                label: self.series[s].name.clone(),
                color: series_ink(
                    &self.style.base.base,
                    self.series[s].color,
                    s as i32,
                    self.style.base.panel,
                ),
                value: "".to_string(),
            });
        }
        self.legend.set_items(items);
        self.legend.style.base.theme = self.style.base.base.theme;
        self.legend.style.text_size = self.style.base.legend_size;
        self.legend.style.on_panel = self.style.base.panel;
        self.legend.style.align = if self.style.base.legend == LegendPlacement::Bottom {
            Align::Center
        } else {
            Align::Right
        };
    }
}

#[derive(Clone)]
pub struct DonutSlice {
    pub label: String,
    pub value: f32,
    /// alpha 0: the theme's nth series colour
    pub color: Color,
}

impl Default for DonutSlice {
    fn default() -> Self {
        Self {
            label: String::new(),
            value: 0.0,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

#[derive(Clone)]
pub struct DonutChartStyle {
    /// What it shares with others.
    pub base: ChartStyle,
    /// the ring's width as a share of its radius
    pub thickness: f32,
    /// pixels between slices
    pub gap: f32,
    /// how far the focused slice moves out
    pub pop: f32,
    /// radians, clockwise from 12 o'clock
    pub start_angle: f32,
    /// a figure in the middle: the total, or the focused slice
    pub center: bool,
    /// under the total
    pub center_label: String,
    /// of the figure; 0: sized from the ring
    pub center_size: f32,
    /// the legend and the readout show shares, not values
    pub percent: bool,
    /// past the last slice comes the first (an exit beats it)
    pub wrap: bool,
    /// appended to values
    pub unit: String,
}

impl Default for DonutChartStyle {
    fn default() -> Self {
        let mut this = Self {
            base: ChartStyle::default(),
            thickness: 0.3,
            gap: 4.0,
            pop: 8.0,
            start_angle: 0.0,
            center: true,
            center_label: "Total".to_string(),
            center_size: 0.0,
            percent: false,
            wrap: true,
            unit: String::new(),
        };
        this.base.legend = LegendPlacement::Side;
        this
    }
}

/// Shares of a whole as arcs with gaps, a figure in the middle and a legend.
/// Left and right walk round the slices; the focused one moves out.
///
///   ui::DonutChart chart;
///   chart.title = "Storage";
///   chart.set_slices({{"Games", 412}, {"Media", 96}, {"Saves", 12}});
#[derive(Clone)]
pub struct DonutChart {
    pub style: DonutChartStyle,
    pub title: String,
    slices: Vec<DonutSlice>,
    /// eased
    values: Vec<Bounce>,
    /// 0..1 per slice: how far out it is
    pops: Vec<Spring>,
    legend: Legend,
    bounds: Rect,
    focus: i32,
    active: bool,
    age: f32,
    exit: Direction,
    active_amount: Spring,
    refusal: Pulse,
    press: Pulse,
}

impl Default for DonutChart {
    fn default() -> Self {
        Self {
            style: DonutChartStyle::default(),
            title: String::new(),
            slices: Vec::new(),
            values: Vec::new(),
            pops: Vec::new(),
            legend: Legend::default(),
            bounds: Rect::new(0.0, 0.0, 420.0, 280.0),
            focus: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            refusal: Pulse::default(),
            press: Pulse::default(),
        }
    }
}

impl DonutChart {
    pub fn set_slices(&mut self, slices: Vec<DonutSlice>, snap: bool) {
        let old = core::mem::take(&mut self.values);
        self.slices = slices;
        self.values = vec![Bounce::default(); self.slices.len()];
        for i in 0..self.slices.len() {
            if i < old.len() {
                self.values[i] = old[i];
            }
            self.values[i].target = self.slices[i].value.max(0.0);
            if snap {
                let to = self.values[i].target;
                self.values[i].snap(to);
            }
        }
        self.pops.resize_with(self.slices.len(), Default::default);
        self.focus = self.focus.max(0).min((self.slices.len() as i32 - 1).max(0));
        self.sync_legend();
    }

    pub fn slices(&self) -> &[DonutSlice] {
        &self.slices
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, slice: i32) {
        self.focus = slice.max(0).min((self.slices.len() as i32 - 1).max(0));
    }

    /// The sum of the slices' values.
    pub fn total(&self) -> f32 {
        let mut sum: f32 = 0.0;
        for slice in &self.slices {
            sum += slice.value.max(0.0);
        }
        sum
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let count = self.slices.len() as i32;
        if count == 0 {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let sideways = input.nav == Direction::Left || input.nav == Direction::Right;
            let mut next = if sideways {
                self.focus + (if input.nav == Direction::Right { 1 } else { -1 })
            } else {
                -1
            };
            if !sideways || next < 0 || next >= count {
                if self.style.base.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                if !sideways || !self.style.wrap || count < 2 || input.nav_repeat {
                    return refuse(feedback, &self.style.base.base, input, &mut self.refusal, x);
                }
                next = (next + count) % count;
            }
            self.focus = next;
            // A larger share sounds lower: a bigger thing.
            let sum = self.total();
            let share = if sum > 0.0 {
                self.slices[self.focus as usize].value / sum
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.move_,
                x,
                lerp(1.08, 0.92, share),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.base.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        for value in &mut self.values {
            ease(value, dt, &self.style.base.base);
        }
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        {
            let mut i: usize = 0;
            while i < self.pops.len() {
                self.pops[i].target = if self.active && i as i32 == self.focus {
                    1.0
                } else {
                    0.0
                };
                self.pops[i].update(dt, self.style.base.base.omega().max(16.0));
                i += 1;
            }
        }
        self.refusal.update(dt, 9.0);
        self.press.update(dt, 10.0);
        self.sync_legend();
        self.legend.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let count = self.slices.len() as i32;
        let side = self.style.base.legend == LegendPlacement::Side;
        let frame = begin_chart(
            canvas,
            &paint,
            &self.style.base,
            self.bounds,
            &self.title,
            &self.legend,
            count > 0 && !side,
        );
        let ink = inks(&paint, self.style.base.panel);
        let mut area = frame.plot;
        if frame.legend_shown {
            self.legend.draw_at(canvas, frame.legend);
        }
        if side && count > 0 {
            // The ring takes a square on the left, the legend the rest.
            let size = area.h.min(area.w * 0.5);
            let row = self.style.base.legend_size + self.legend.style.row_gap + 4.0;
            let height = (count as f32 * row).min(area.h);
            let column = Rect::new(
                area.x + size + 16.0,
                area.cy() - height * 0.5,
                area.w - size - 16.0,
                height,
            );
            if column.w > 40.0 {
                self.legend.draw_at(canvas, column);
            }
            area = Rect::new(area.x, area.y, size, area.h);
        }
        let shown_sum = {
            let mut sum: f32 = 0.0;
            for &value in &self.values {
                sum += value.value.max(0.0);
            }
            sum
        };
        let outer = (area.w.min(area.h) * 0.5 - self.style.pop - 2.0).max(8.0);
        let thickness = (outer * self.style.thickness).max(4.0).min(outer - 2.0);
        let cx = area.cx() + shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let cy = area.cy();
        let fade = if self.style.base.base.reduced_motion {
            cubic_out(self.age / 0.2)
        } else {
            1.0
        };
        let plain = self.style.base.base.reduced_motion || self.style.base.entrance <= 0.0;
        let turn = TAU
            * (if plain {
                1.0
            } else {
                cubic_out(self.age / (self.style.base.entrance * 1.4))
            });
        list.push_opacity(fade);
        if count == 0 || shown_sum <= 0.000001 {
            list.ring(cx, cy, outer, thickness, ink.muted.with_alpha(0.2));
        } else {
            let gap = if count > 1 {
                self.style.gap / (outer - thickness * 0.5).max(1.0)
            } else {
                0.0
            };
            let mut angle = self.style.start_angle;
            for i in 0..count {
                let share = self.values[i as usize].value.max(0.0) / shown_sum;
                let sweep = share * turn;
                let pop = self.pops[i as usize].value;
                let lift = if self.style.base.base.reduced_motion {
                    0.0
                } else {
                    self.style.pop * pop - 2.0 * self.press.value * pop
                };
                let mid = angle + sweep * 0.5;
                let dim = 1.0 - 0.22 * self.active_amount.value * (1.0 - pop);
                let color = series_ink(
                    &self.style.base.base,
                    self.slices[i as usize].color,
                    i,
                    self.style.base.panel,
                )
                .with_alpha(dim);
                if sweep - gap > 0.004 {
                    list.arc(
                        cx + mid.sin() * lift,
                        cy - mid.cos() * lift,
                        outer + 1.5 * pop,
                        thickness + 3.0 * pop,
                        angle + gap * 0.5,
                        sweep - gap,
                        color,
                        false,
                    );
                }
                angle += sweep;
            }
        }
        list.pop_opacity();
        // ---- the figure in the middle ----
        if self.style.center && count > 0 {
            let hole = (outer - thickness) * 2.0 - 12.0;
            let size = if self.style.center_size > 0.0 {
                self.style.center_size
            } else {
                (outer * 0.4).clamp(18.0, 44.0)
            };
            let small = (size * 0.5).clamp(14.0, 18.0);
            let sum = self.total();
            let figure = |value: &str, label: &str, amount: f32| {
                if amount <= 0.01 || hole < 30.0 {
                    return;
                }
                list.push_opacity(amount * fade);
                // The figure shrinks to the hole rather than being cut: half a
                // number is a wrong number.
                let mut fitted = size;
                let width = number_width(&paint, value, size);
                if width > hole {
                    fitted = (size * hole / width).max(12.0);
                }
                // A caption that does not fit the hole is left out, not cut.
                let labelled = !label.is_empty() && paint.label_width(label, small) <= hole;
                draw_number(
                    &paint,
                    list,
                    value,
                    cx,
                    cy + fitted * 0.35 - (if labelled { small * 0.6 } else { 0.0 }),
                    fitted,
                    ink.text,
                    Align::Center,
                );
                if labelled {
                    paint.label(
                        label,
                        cx,
                        cy + fitted * 0.5 + small * 0.7,
                        small,
                        ink.muted,
                        Align::Center,
                    );
                }
                list.pop_opacity();
            };
            let focused = self.active_amount.value;
            figure(
                &format!(
                    "{}{}",
                    format_value(((sum * 10.0).round() / 10.0) as f64, -1),
                    self.style.unit
                ),
                &self.style.center_label,
                1.0 - focused,
            );
            let slice = &self.slices[self.focus as usize];
            figure(&self.value_text(slice.value, sum), &slice.label, focused);
        }
    }

    fn value_text(&self, value: f32, sum: f32) -> String {
        if self.style.percent {
            let text = format!(
                "{:.0}%",
                if sum > 0.0 {
                    (100.0 * value / sum) as f64
                } else {
                    0.0
                }
            );
            return text;
        }
        format!(
            "{}{}",
            format_value(((value * 10.0).round() / 10.0) as f64, -1),
            self.style.unit
        )
    }

    fn sync_legend(&mut self) {
        let sum = self.total();
        let mut items: Vec<LegendItem> = Vec::new();
        for i in 0..self.slices.len() {
            items.push(LegendItem {
                label: self.slices[i].label.clone(),
                color: series_ink(
                    &self.style.base.base,
                    self.slices[i].color,
                    i as i32,
                    self.style.base.panel,
                ),
                value: self.value_text(self.slices[i].value, sum),
            });
        }
        self.legend.set_items(items);
        self.legend.style.base.theme = self.style.base.base.theme;
        self.legend.style.text_size = self.style.base.legend_size;
        self.legend.style.on_panel = self.style.base.panel;
        self.legend.style.vertical = self.style.base.legend == LegendPlacement::Side;
        self.legend.style.align = if self.style.base.legend == LegendPlacement::Bottom {
            Align::Center
        } else {
            Align::Right
        };
        self.legend
            .set_highlight(if self.active { self.focus } else { -1 });
    }
}

/// A value travels a little slower than a focus ring does, and may keep a
/// little of the theme's bounce: a bar that overshoots says "it grew".
fn ease(value: &mut Bounce, dt: f32, style: &ComponentStyle) {
    value.update(
        dt,
        (style.omega() * 0.6).max(8.0).min(60.0),
        style.damping().max(0.72),
    );
}

fn series_ink(style: &ComponentStyle, given: Color, index: i32, on_panel: bool) -> Color {
    if given.a > 0.0 {
        return visible_on(&style.theme, given, on_panel);
    }
    series_color(&style.theme, index, on_panel)
}

/// The first `count` characters of a name, whole UTF-8 characters only.
fn first_letters(name: &str, count: usize) -> String {
    let mut end: usize = 0;
    {
        let mut seen: usize = 0;
        while end < name.len() && seen < count {
            end += 1;
            while end < name.len() && name.as_bytes()[end] as i32 & 0xc0 == 0x80 {
                end += 1;
            }
            seen += 1;
        }
    }
    name[..end].to_string()
}

fn with_unit(value: f32, unit: &str) -> String {
    format!("{}{}", format_value(value as f64, -1), unit)
}

/// Where the parts of a chart go once the panel and the title are drawn.
#[derive(Default)]
struct Frame {
    plot: Rect,
    legend: Rect,
    legend_shown: bool,
}

fn begin_chart(
    canvas: &Canvas<'_>,
    paint: &Painter<'_>,
    style: &ChartStyle,
    bounds: Rect,
    title: &str,
    legend: &Legend,
    wants_legend: bool,
) -> Frame {
    if style.panel {
        paint.panel(bounds);
    }
    let in_ = if style.panel {
        bounds.inset(style.padding)
    } else {
        bounds
    };
    let ink = inks(paint, style.panel);
    let mut frame = Frame {
        plot: in_,
        ..Frame::default()
    };
    let mut placement = if wants_legend {
        style.legend
    } else {
        LegendPlacement::None
    };
    let legend_width = if placement == LegendPlacement::None {
        0.0
    } else {
        legend.width(paint)
    };
    let line = style.title_size + 14.0;
    // The legend shares the title's line when both fit; in a wide face it
    // gets a row of its own under the plot and the title keeps the line.
    let title_width = if title.is_empty() {
        0.0
    } else {
        paint.label_width(title, style.title_size).min(in_.w)
    };
    if placement == LegendPlacement::Top && legend_width > in_.w - title_width - 18.0 {
        placement = LegendPlacement::Bottom;
    }
    if !title.is_empty() {
        paint.label(
            &fit_label(paint, title, style.title_size, in_.w),
            in_.x,
            in_.y + style.title_size * 0.9,
            style.title_size,
            ink.text,
            Align::Left,
        );
    }
    if !title.is_empty() || placement == LegendPlacement::Top {
        frame.plot.y += line;
        frame.plot.h -= line;
    }
    if placement == LegendPlacement::Top {
        frame.legend = Rect::new(
            in_.x + in_.w - legend_width,
            in_.y,
            legend_width,
            style.title_size + 4.0,
        );
        frame.legend_shown = true;
    } else if placement == LegendPlacement::Bottom {
        let h = legend.height(paint, in_.w);
        frame.legend = Rect::new(in_.x, in_.y + in_.h - h, in_.w, h);
        frame.plot.h -= h + 8.0;
        frame.legend_shown = true;
    }
    let _ = canvas;
    frame
}

/// The scale as it is drawn: the eased ends, and the ticks of the target.
#[derive(Clone, Copy)]
struct Axis {
    low: f32,
    high: f32,
    ticks: ChartScale,
}

impl Axis {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        low: 0.0,
        high: 1.0,
        ticks: ChartScale::DEFAULT,
    };
}

impl Default for Axis {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Axis {
    fn at(&self, value: f32) -> f32 {
        if self.high > self.low {
            (value - self.low) / (self.high - self.low)
        } else {
            0.0
        }
    }
}

fn tick_count(scale: ChartScale) -> i32 {
    if scale.step <= 0.0 {
        return 0;
    }
    (((scale.high - scale.low) / scale.step).round() as i64 as i32).clamp(0, 24)
}

fn widest_tick(paint: &Painter<'_>, axis: &AxisStyle, scale: ChartScale) -> f32 {
    let mut widest: f32 = 0.0;
    for k in 0..=tick_count(scale) {
        widest = widest.max(number_width(
            paint,
            &with_unit(scale.low + k as f32 * scale.step, &axis.unit),
            axis.label_size,
        ));
    }
    widest
}

/// Grid lines and tick values for values running up the plot.
fn draw_value_axis_y(
    canvas: &Canvas<'_>,
    paint: &Painter<'_>,
    axis: &AxisStyle,
    on_panel: bool,
    plot: Rect,
    scale: Axis,
) {
    let ink = inks(paint, on_panel);
    for k in 0..=tick_count(scale.ticks) {
        let value = scale.ticks.low + k as f32 * scale.ticks.step;
        let t = scale.at(value);
        if !(-0.01..=1.01).contains(&t) {
            continue;
        }
        let y = plot.y + plot.h * (1.0 - t);
        // The line values grow from is the firm one.
        let base = value.abs() < scale.ticks.step * 0.01 || k == 0;
        if axis.grid || base {
            canvas.list.rounded_rect(
                Rect::new(plot.x, y - 0.75, plot.w, 1.5),
                0.0,
                rule_color(paint, on_panel, if base { 2.2 } else { 1.0 }),
            );
        }
        if axis.labels {
            draw_number(
                paint,
                canvas.list,
                &with_unit(value, &axis.unit),
                plot.x - 8.0,
                y + axis.label_size * 0.35,
                axis.label_size,
                ink.muted,
                Align::Right,
            );
        }
    }
}

/// The same for values running along the plot (horizontal bars).
fn draw_value_axis_x(
    canvas: &Canvas<'_>,
    paint: &Painter<'_>,
    axis: &AxisStyle,
    on_panel: bool,
    plot: Rect,
    scale: Axis,
) {
    let ink = inks(paint, on_panel);
    for k in 0..=tick_count(scale.ticks) {
        let value = scale.ticks.low + k as f32 * scale.ticks.step;
        let t = scale.at(value);
        if !(-0.01..=1.01).contains(&t) {
            continue;
        }
        let x = plot.x + plot.w * t;
        let base = value.abs() < scale.ticks.step * 0.01 || k == 0;
        if axis.grid || base {
            canvas.list.rounded_rect(
                Rect::new(x - 0.75, plot.y, 1.5, plot.h),
                0.0,
                rule_color(paint, on_panel, if base { 2.2 } else { 1.0 }),
            );
        }
        if axis.labels {
            draw_number(
                paint,
                canvas.list,
                &with_unit(value, &axis.unit),
                x,
                plot.y + plot.h + axis.label_size + 6.0,
                axis.label_size,
                ink.muted,
                Align::Center,
            );
        }
    }
}

/// The plate behind what has the focus, in the component's highlight style.
fn draw_plate(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    look: HighlightStyle,
    r: Rect,
    amount: f32,
) {
    if amount <= 0.01 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    // A Highlight draws every kind; it is placed where the chart's own
    // eased cursor says, so it needs no springs of its own.
    let mut plate = Highlight::default();
    plate.snap(r);
    plate.draw(canvas, style, look, amount);
}
