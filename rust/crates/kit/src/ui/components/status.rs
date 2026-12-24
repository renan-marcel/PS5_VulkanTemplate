// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: Countdown, StorageBar and StatusBar.
//!
//! The small status widgets a console screen keeps in a corner: how long is
//! left, how full the drive is, what time it is, how the controller and the
//! connection are doing and who is playing. Every glyph is drawn from shapes.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::chart::{Legend, LegendItem};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::data_common::{
    draw_block, draw_marker, draw_number, format_value, ground_color, inks, number_width,
    series_color, visible_on,
};
use crate::ui::components::progress::{Status, status_color};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, SpringColor, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CountdownShape {
    /// the time as m:ss
    #[default]
    Text,
    /// a ring that drains, with the time inside
    Ring,
}

impl CountdownShape {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Text, Self::Ring];
}

#[derive(Clone, Copy)]
pub struct CountdownStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub shape: CountdownShape,
    /// the figure (text shape); the ring sizes its own
    pub text_size: f32,
    /// the caption
    pub label_size: f32,
    /// the ring's stroke
    pub thickness: f32,
    /// of the text shape inside its bounds
    pub align: Align,
    /// the ring's and the figure's colour while calm
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// the calm figure takes the status colour too
    pub tint_text: bool,
    /// which text colours to use
    pub on_panel: bool,
    /// seconds left from which it shows the warning colour
    pub warning_at: f32,
    /// ... and from which the danger colour
    pub danger_at: f32,
    /// the figure pulses once a second from here
    pub pulse_at: f32,
    /// always show hours (h:mm:ss); otherwise only when needed
    pub hours: bool,
}

impl Default for CountdownStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            shape: CountdownShape::Text,
            text_size: 36.0,
            label_size: 17.0,
            thickness: 7.0,
            align: Align::Left,
            status: Status::Accent,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            tint_text: false,
            on_panel: false,
            warning_at: 30.0,
            danger_at: 10.0,
            pulse_at: 5.0,
            hours: false,
        }
    }
}

/// Time remaining. It counts down by itself between start() and zero; the
/// colour warns, the last seconds pulse and tick, and finished() says when it
/// is over.
///
///   ui::Countdown timer;
///   timer.label = "Next match";
///   timer.set_bounds({96, 96, 200, 56});
///   timer.start(90.0f);
///   ...
///   timer.update(dt, feedback);      // ticks the last seconds
///   if (timer.finished()) begin();
#[derive(Clone)]
pub struct Countdown {
    pub style: CountdownStyle,
    /// a caption: beside the figure (text) or under it (ring)
    pub label: String,
    bounds: Rect,
    total: f32,
    remaining: f32,
    running: bool,
    started: bool,
    ink: SpringColor,
    ink_set: bool,
    /// once a second near the end
    beat: Pulse,
    /// when it reaches zero
    finish: Pulse,
}

impl Default for Countdown {
    fn default() -> Self {
        Self {
            style: CountdownStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 200.0, 56.0),
            total: 0.0,
            remaining: 0.0,
            running: false,
            started: false,
            ink: SpringColor::default(),
            ink_set: false,
            beat: Pulse::default(),
            finish: Pulse::default(),
        }
    }
}

impl Countdown {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Starts counting down from `seconds`.
    pub fn start(&mut self, seconds: f32) {
        self.total = seconds.max(0.0);
        self.remaining = self.total;
        self.running = self.total > 0.0;
        self.started = true;
    }

    /// Changes the time left without restarting (a server correction).
    pub fn set_remaining(&mut self, seconds: f32) {
        self.remaining = seconds.max(0.0);
        self.total = self.total.max(self.remaining);
        self.started = true;
    }

    pub fn pause(&mut self) {
        self.running = false;
    }

    pub fn resume(&mut self) {
        self.running = self.remaining > 0.0;
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn remaining(&self) -> f32 {
        self.remaining
    }

    pub fn total(&self) -> f32 {
        self.total
    }

    /// It was started and has reached zero.
    pub fn finished(&self) -> bool {
        self.started && self.remaining <= 0.0
    }

    /// What a time left counts as: neutral (calm), warning or danger.
    pub fn zone(&self) -> Status {
        if self.remaining <= self.style.danger_at {
            return Status::Danger;
        }
        if self.remaining <= self.style.warning_at {
            return Status::Warning;
        }
        Status::Neutral
    }

    /// The figure as it is shown: "1:05", "0:09", "1:02:00".
    pub fn text(&self) -> String {
        // Rounded up: "0:01" stays until the time is really over.
        let seconds = (self.remaining - 0.0001).ceil() as i32;
        let whole = seconds.max(0);

        if self.style.hours || whole >= 3600 {
            format!("{}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60)
        } else {
            format!("{}:{:02}", whole / 60, whole % 60)
        }
    }

    /// Without feedback it is silent; with it, each of the last seconds
    /// plays the step cue (rising) and zero the notify cue.
    pub fn update(&mut self, dt: f32) {
        self.advance(dt, None);
    }

    pub fn update_feedback(&mut self, dt: f32, feedback: &mut Feedback) {
        self.advance(dt, Some(feedback));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = inks(&paint, self.style.on_panel);
        let tone = if self.ink_set {
            self.ink.value(1.0)
        } else {
            visible_on(
                theme,
                status_color(theme, self.style.status),
                self.style.on_panel,
            )
        };
        let alarmed = self.started && self.zone() != Status::Neutral;
        let figure = if alarmed || self.style.tint_text {
            tone
        } else {
            base_text(theme, self.style.on_panel)
        };
        let time = self.text();
        let bump = if self.style.base.reduced_motion {
            0.0
        } else {
            0.14 * self.beat.value + 0.1 * self.finish.value
        };
        if self.style.shape == CountdownShape::Ring && self.bounds.w > self.bounds.h * 1.6 {
            // A strip: the ring at the leading end, the figure beside it, at
            // its full size.
            let ring = self.bounds.h;
            let size = self.style.text_size;
            let group = ring + 14.0 + number_width(&paint, &time, size);
            let mut x = self.bounds.x;
            if self.style.align == Align::Right {
                x = self.bounds.x + self.bounds.w - group;
            } else if self.style.align == Align::Center {
                x = self.bounds.cx() - group * 0.5;
            }
            let cx = x + ring * 0.5;
            let cy = self.bounds.cy();
            let left = if self.total > 0.0 {
                clamp01(self.remaining / self.total)
            } else {
                0.0
            };
            list.ring(
                cx,
                cy,
                ring * 0.5,
                self.style.thickness,
                ink.muted.with_alpha(0.22),
            );
            if self.finish.value > 0.01 {
                list.ring(
                    cx,
                    cy,
                    ring * 0.5 + 6.0 * (1.0 - self.finish.value),
                    self.style.thickness,
                    tone.with_alpha(self.finish.value),
                );
            }
            if left > 0.002 {
                list.arc(
                    cx,
                    cy,
                    ring * 0.5,
                    self.style.thickness,
                    0.0,
                    TAU * left,
                    tone,
                    rounded(theme),
                );
            }
            let text_x = x + ring + 14.0;
            list.push_transform(
                1.0 + bump,
                text_x + (group - ring - 14.0) * 0.5,
                cy,
                0.0,
                0.0,
            );
            draw_number(
                &paint,
                list,
                &time,
                text_x,
                cy + size * 0.35,
                size,
                figure,
                Align::Left,
            );
            list.pop_transform();
            return;
        }
        if self.style.shape == CountdownShape::Ring {
            let caption = if self.label.is_empty() {
                0.0
            } else {
                self.style.label_size + 8.0
            };
            let size = self.bounds.w.min(self.bounds.h - caption).max(16.0);
            let cx = self.bounds.cx();
            let cy = self.bounds.y + size * 0.5;
            let radius = size * 0.5;
            let left = if self.total > 0.0 {
                clamp01(self.remaining / self.total)
            } else {
                0.0
            };
            list.ring(
                cx,
                cy,
                radius,
                self.style.thickness,
                ink.muted.with_alpha(0.22),
            );
            if self.finish.value > 0.01 {
                list.ring(
                    cx,
                    cy,
                    radius + 6.0 * (1.0 - self.finish.value),
                    self.style.thickness,
                    tone.with_alpha(self.finish.value),
                );
            }
            if left > 0.002 {
                list.arc(
                    cx,
                    cy,
                    radius,
                    self.style.thickness,
                    0.0,
                    TAU * left,
                    tone,
                    rounded(theme),
                );
            }
            let text_size = (size * 0.26).clamp(13.0, 40.0);
            list.push_transform(1.0 + bump, cx, cy, 0.0, 0.0);
            // The figure shrinks to the hole rather than being cut.
            let hole = size - 2.0 * self.style.thickness - 10.0;
            let width = number_width(&paint, &time, text_size);
            let fitted = if width > hole {
                (text_size * hole / width).max(10.0)
            } else {
                text_size
            };
            draw_number(
                &paint,
                list,
                &time,
                cx,
                cy + fitted * 0.35,
                fitted,
                figure,
                Align::Center,
            );
            list.pop_transform();
            if !self.label.is_empty() {
                paint.label(
                    &fit_label(&paint, &self.label, self.style.label_size, self.bounds.w),
                    cx,
                    self.bounds.y + size + self.style.label_size + 4.0,
                    self.style.label_size,
                    ink.muted,
                    Align::Center,
                );
            }
            return;
        }
        // Text: the caption, then the figure, as one group.
        let size = self.style.text_size;
        let time_width = number_width(&paint, &time, size);
        let room = (self.bounds.w - time_width - 12.0).max(0.0);
        let caption = if self.label.is_empty() || room < 30.0 {
            String::new()
        } else {
            fit_label(&paint, &self.label, self.style.label_size, room)
        };
        let caption_width = if caption.is_empty() {
            0.0
        } else {
            paint.label_width(&caption, self.style.label_size) + 12.0
        };
        let group = caption_width + time_width;
        let mut x = self.bounds.x;
        if self.style.align == Align::Right {
            x = self.bounds.x + self.bounds.w - group;
        } else if self.style.align == Align::Center {
            x = self.bounds.cx() - group * 0.5;
        }
        let cy = self.bounds.cy();
        if !caption.is_empty() {
            paint.label(
                &caption,
                x,
                cy + self.style.label_size * 0.35,
                self.style.label_size,
                ink.muted,
                Align::Left,
            );
        }
        let figure_cx = x + caption_width + time_width * 0.5;
        list.push_transform(1.0 + bump, figure_cx, cy, 0.0, 0.0);
        draw_number(
            &paint,
            list,
            &time,
            x + caption_width,
            cy + size * 0.35,
            size,
            figure,
            Align::Left,
        );
        list.pop_transform();
    }

    fn advance(&mut self, dt: f32, feedback: Option<&mut Feedback>) {
        if self.running {
            let before = self.remaining;
            self.remaining = (self.remaining - dt).max(0.0);
            let new_second = before.ceil() != self.remaining.ceil();
            if self.remaining <= 0.0 {
                self.running = false;
                self.finish.trigger(1.0);
                if let Some(feedback) = feedback {
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.notify,
                        self.bounds.cx(),
                        1.0,
                        1.0,
                    );
                }
            } else if new_second && self.remaining <= self.style.pulse_at {
                if !self.style.base.reduced_motion {
                    self.beat.trigger(1.0);
                }
                // The ticks climb as the end comes closer.
                if let Some(feedback) = feedback {
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.step,
                        self.bounds.cx(),
                        lerp(
                            1.22,
                            0.96,
                            clamp01(self.remaining / self.style.pulse_at.max(1.0)),
                        ),
                        0.8,
                    );
                }
            }
        }

        let now = self.zone();
        let calm = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            status_color(&self.style.base.theme, self.style.status)
        };
        let wanted = visible_on(
            &self.style.base.theme,
            if self.started && now != Status::Neutral {
                status_color(&self.style.base.theme, now)
            } else {
                calm
            },
            self.style.on_panel,
        );
        self.ink.target(wanted);
        if !self.ink_set {
            self.ink.snap(wanted);
            self.ink_set = true;
        }
        self.ink.update(dt, 10.0);
        self.beat.update(dt, 5.0);
        self.finish.update(dt, 2.5);
    }
}

#[derive(Clone)]
pub struct StorageCategory {
    pub label: String,
    /// in the unit of the capacity
    pub value: f32,
    /// alpha 0: the theme's nth series colour
    pub color: Color,
}

impl Default for StorageCategory {
    fn default() -> Self {
        Self {
            label: String::new(),
            value: 0.0,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

#[derive(Clone)]
pub struct StorageBarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// the bar
    pub height: f32,
    /// between categories
    pub segment_gap: f32,
    /// the focused segment is this much taller
    pub focus_grow: f32,
    /// title and figures
    pub text_size: f32,
    pub legend_size: f32,
    /// between the title line, the bar and the legend
    pub spacing: f32,
    /// the title and "used of capacity" on a line above the bar
    pub header: bool,
    /// the categories under the bar
    pub legend: bool,
    /// ... with their sizes
    pub legend_values: bool,
    /// "Free" as the legend's last entry
    pub show_free: bool,
    /// which text colours to use
    pub on_panel: bool,
    /// appended to sizes
    pub unit: String,
    pub free_label: String,
    /// of sizes; negative: none for whole numbers, one otherwise
    pub decimals: i32,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
}

impl Default for StorageBarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            height: 16.0,
            segment_gap: 3.0,
            focus_grow: 5.0,
            text_size: 20.0,
            legend_size: 17.0,
            spacing: 10.0,
            header: true,
            legend: true,
            legend_values: true,
            show_free: true,
            on_panel: false,
            unit: " GB".to_string(),
            free_label: "Free".to_string(),
            decimals: -1,
            exits: EdgeExits::default(),
        }
    }
}

/// A drive's capacity, split by what fills it. Segments ease when the sizes
/// change; left and right move a focus that lifts one category's segment and
/// its legend entry.
///
///   ui::StorageBar storage;
///   storage.title = "Console storage";
///   storage.set_capacity(825.0f);
///   storage.set_categories({{"Games", 412}, {"Media", 96}, {"Saves", 12}});
///   storage.set_bounds({96, 300, 760, 84});
#[derive(Clone)]
pub struct StorageBar {
    pub style: StorageBarStyle,
    pub title: String,
    categories: Vec<StorageCategory>,
    values: Vec<Bounce>,
    /// 0..1 per category: how focused
    lifts: Vec<Spring>,
    legend: Legend,
    bounds: Rect,
    capacity: f32,
    focus: i32,
    active: bool,
    age: f32,
    exit: Direction,
    active_amount: Spring,
    refusal: Pulse,
}

impl Default for StorageBar {
    fn default() -> Self {
        Self {
            style: StorageBarStyle::default(),
            title: String::new(),
            categories: Vec::new(),
            values: Vec::new(),
            lifts: Vec::new(),
            legend: Legend::default(),
            bounds: Rect::new(0.0, 0.0, 600.0, 84.0),
            capacity: 100.0,
            focus: 0,
            active: false,
            age: 10.0,
            exit: Direction::None,
            active_amount: Spring::default(),
            refusal: Pulse::default(),
        }
    }
}

impl StorageBar {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_capacity(&mut self, capacity: f32) {
        self.capacity = capacity.max(0.0);
        self.sync_legend();
    }

    pub fn capacity(&self) -> f32 {
        self.capacity
    }

    pub fn set_categories(&mut self, categories: Vec<StorageCategory>, snap: bool) {
        let old = core::mem::take(&mut self.values);
        self.categories = categories;
        self.values = vec![Bounce::default(); self.categories.len()];
        for i in 0..self.categories.len() {
            if i < old.len() {
                self.values[i] = old[i];
            }
            self.values[i].target = self.categories[i].value.max(0.0);
            if snap {
                let to = self.values[i].target;
                self.values[i].snap(to);
            }
        }
        self.lifts
            .resize_with(self.categories.len(), Default::default);
        self.focus = self
            .focus
            .max(0)
            .min((self.categories.len() as i32 - 1).max(0));
        self.sync_legend();
    }

    pub fn categories(&self) -> &[StorageCategory] {
        &self.categories
    }

    pub fn used(&self) -> f32 {
        let mut sum: f32 = 0.0;
        for category in &self.categories {
            sum += category.value.max(0.0);
        }
        sum
    }

    pub fn free(&self) -> f32 {
        (self.capacity - self.used()).max(0.0)
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, category: i32) {
        self.focus = category
            .max(0)
            .min((self.categories.len() as i32 - 1).max(0));
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let count = self.categories.len() as i32;
        if count == 0 {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let mut next: i32 = -1;
            if input.nav == Direction::Right {
                next = self.focus + 1;
            } else if input.nav == Direction::Left {
                next = self.focus - 1;
            }
            if next < 0 || next >= count {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.focus = next;
            let along = if count > 1 {
                self.focus as f32 / (count - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.bounds.x + self.bounds.w * along,
                lerp(0.96, 1.06, along),
                1.0,
            );
            return Event::Moved;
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

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        let omega = (self.style.base.omega() * 0.6).max(8.0).min(60.0);
        for value in &mut self.values {
            value.update(dt, omega, self.style.base.damping().max(0.85));
        }
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        {
            let mut i: usize = 0;
            while i < self.lifts.len() {
                self.lifts[i].target = if self.active && i as i32 == self.focus {
                    1.0
                } else {
                    0.0
                };
                self.lifts[i].update(dt, self.style.base.omega().max(16.0));
                i += 1;
            }
        }
        self.refusal.update(dt, 9.0);
        self.sync_legend();
        self.legend.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = inks(&paint, self.style.on_panel);
        let mut y = self.bounds.y;
        if self.style.header {
            let size = self.style.text_size;
            let figures = format!(
                "{} / {}{}",
                format_value(self.used() as f64, self.style.decimals),
                format_value(self.capacity as f64, self.style.decimals),
                self.style.unit
            );
            let width = draw_number(
                &paint,
                list,
                &figures,
                self.bounds.x + self.bounds.w,
                y + size * 0.86,
                size,
                ink.muted,
                Align::Right,
            );
            paint.label(
                &fit_label(
                    &paint,
                    &self.title,
                    size,
                    (self.bounds.w - width - 16.0).max(20.0),
                ),
                self.bounds.x,
                y + size * 0.86,
                size,
                ink.text,
                Align::Left,
            );
            y += size + self.style.spacing;
        }
        // ---- the bar ----
        let bar = Rect::new(
            self.bounds.x + shake(self.refusal.value, canvas.time, 8.0, 9.0),
            y + self.style.focus_grow,
            self.bounds.w,
            self.style.height,
        );
        let radius = if theme.style == SurfaceStyle::Bevel {
            0.0
        } else {
            theme.radius.min(self.style.height * 0.5)
        };
        paint.well(bar, radius, theme.surface_high);
        let inset = if framed(theme) {
            theme.border.min(self.style.height * 0.25)
        } else {
            0.0
        };
        let track = bar.w - 2.0 * inset;
        let grow = if self.style.base.reduced_motion {
            1.0
        } else {
            cubic_out(self.age / 0.6)
        };
        let fade = if self.style.base.reduced_motion {
            cubic_out(self.age / 0.2)
        } else {
            1.0
        };
        let count = self.categories.len() as i32;
        let mut x = bar.x + inset;
        let end = bar.x + inset + track;
        {
            let mut i: i32 = 0;
            while i < count && self.capacity > 0.0 {
                'next1: {
                    let at = i as usize;
                    let share = self.values[at].value.max(0.0) / self.capacity;
                    let width = (track * share * grow).min(end - x);
                    if width <= 0.5 {
                        break 'next1;
                    }
                    let lift = if at < self.lifts.len() {
                        self.lifts[at].value
                    } else {
                        0.0
                    };
                    let tall = if self.style.base.reduced_motion {
                        0.0
                    } else {
                        self.style.focus_grow * lift
                    };
                    let dim = 1.0 - 0.25 * self.active_amount.value * (1.0 - lift);
                    let color = (if self.categories[at].color.a > 0.0 {
                        visible_on(theme, self.categories[at].color, self.style.on_panel)
                    } else {
                        series_color(theme, i, self.style.on_panel)
                    })
                    .with_alpha(dim * fade);
                    // The gap is cut from each segment's end, so the segments' starts
                    // stay where the sizes put them.
                    let gap = if width > self.style.segment_gap + 2.0 {
                        self.style.segment_gap
                    } else {
                        0.0
                    };
                    draw_block(
                        canvas,
                        theme,
                        Rect::new(
                            x,
                            bar.y + inset - tall,
                            width - gap,
                            bar.h - 2.0 * inset + 2.0 * tall,
                        ),
                        radius.min(4.0),
                        color,
                    );
                    x += width;
                }
                i += 1;
            }
        }
        y += self.style.height + 2.0 * self.style.focus_grow + self.style.spacing;
        if !self.style.legend {
            return;
        }
        let room = Rect::new(
            self.bounds.x,
            y,
            self.bounds.w,
            (self.bounds.y + self.bounds.h - y).max(0.0),
        );
        if self.legend.height(&paint, room.w) <= room.h + 4.0 || !self.style.legend_values {
            self.legend.draw_at(canvas, room);
            return;
        }
        // A wide face: the names alone fit where names and sizes do not.
        let mut names = self.legend.clone();
        let mut items = self.legend.items().to_vec();
        for item in &mut items {
            item.value.clear();
        }
        names.set_items(items);
        names.draw_at(canvas, room);
    }

    fn sync_legend(&mut self) {
        let mut items: Vec<LegendItem> = Vec::new();
        for i in 0..self.categories.len() {
            let category = &self.categories[i];
            let color = if category.color.a > 0.0 {
                visible_on(&self.style.base.theme, category.color, self.style.on_panel)
            } else {
                series_color(&self.style.base.theme, i as i32, self.style.on_panel)
            };
            items.push(LegendItem {
                label: category.label.clone(),
                color,
                value: if self.style.legend_values {
                    format!(
                        "{}{}",
                        format_value(category.value as f64, self.style.decimals),
                        self.style.unit
                    )
                } else {
                    String::new()
                },
            });
        }
        if self.style.show_free {
            let ground = ground_color(&self.style.base.theme, self.style.on_panel);
            let quiet = if !self.style.on_panel && self.style.base.theme.page_text_muted.a > 0.0 {
                self.style.base.theme.page_text_muted
            } else {
                self.style.base.theme.text_muted
            };
            items.push(LegendItem {
                label: self.style.free_label.clone(),
                color: mix(ground, Color::new(quiet.r, quiet.g, quiet.b, 1.0), 0.45),
                value: if self.style.legend_values {
                    format!(
                        "{}{}",
                        format_value(self.free() as f64, self.style.decimals),
                        self.style.unit
                    )
                } else {
                    String::new()
                },
            });
        }
        self.legend.set_items(items);
        self.legend.style.base.theme = self.style.base.theme;
        self.legend.style.text_size = self.style.legend_size;
        self.legend.style.on_panel = self.style.on_panel;
        self.legend
            .set_highlight(if self.active { self.focus } else { -1 });
    }
}

#[derive(Clone, Copy)]
pub struct PlayerSlot {
    pub connected: bool,
    /// alpha 0: the theme's nth series colour
    pub color: Color,
}

impl PlayerSlot {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        connected: false,
        color: Color::new(0.0, 0.0, 0.0, 0.0),
    };
}

impl Default for PlayerSlot {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct StatusBarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub show_players: bool,
    pub show_signal: bool,
    pub show_battery: bool,
    pub show_clock: bool,
    /// the level as a number beside the glyph
    pub battery_percent: bool,
    /// inside the strip, left and right
    pub padding: f32,
    /// between the groups
    pub gap: f32,
    /// the title and the clock
    pub text_size: f32,
    /// the height of the battery, bars and player marks
    pub glyph_size: f32,
    pub signal_bars: i32,
    /// a themed strip behind it
    pub panel: bool,
    /// from here down the battery shows the danger colour
    pub low_battery: f32,
}

impl Default for StatusBarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            show_players: true,
            show_signal: true,
            show_battery: true,
            show_clock: true,
            battery_percent: false,
            padding: 20.0,
            gap: 24.0,
            text_size: 22.0,
            glyph_size: 22.0,
            signal_bars: 4,
            panel: true,
            low_battery: 0.2,
        }
    }
}

/// The strip along the top of a screen: a title at one end and, at the other,
/// who is playing, the connection, the controller's battery and the clock.
/// It takes no input. The screen supplies the clock text: the kit does not
/// know the time zone or the format the player chose.
///
///   ui::StatusBar bar;
///   bar.title = "Lantern Pass";
///   bar.clock = "21:47";
///   bar.set_battery(0.64f, false);
///   bar.set_signal(3);
///   bar.set_player(0, true);
///   bar.set_bounds({96, 60, 1728, 52});
#[derive(Clone)]
pub struct StatusBar {
    pub style: StatusBarStyle,
    /// at the leading end
    pub title: String,
    /// "21:47"
    pub clock: String,
    bounds: Rect,
    battery: Spring,
    charging: bool,
    /// 0..1: the bolt
    charge: Spring,
    signal: i32,
    signal_shown: Spring,
    players: [PlayerSlot; StatusBar::PLAYERS as usize],
    /// 0..1 per slot
    joined: [Bounce; StatusBar::PLAYERS as usize],
    phase: f32,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self {
            style: StatusBarStyle::default(),
            title: String::new(),
            clock: String::new(),
            bounds: Rect::new(0.0, 0.0, 900.0, 52.0),
            battery: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            charging: false,
            charge: Spring::default(),
            signal: 0,
            signal_shown: Spring::default(),
            players: Default::default(),
            joined: Default::default(),
            phase: 0.0,
        }
    }
}

impl StatusBar {
    pub const PLAYERS: i32 = 4;

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// level is 0..1.
    pub fn set_battery(&mut self, level: f32, charging: bool) {
        self.battery.target = clamp01(level);
        self.charging = charging;
    }

    pub fn battery(&self) -> f32 {
        self.battery.target
    }

    pub fn charging(&self) -> bool {
        self.charging
    }

    /// How many bars are lit, 0..style.signal_bars; 0 reads as "no connection".
    pub fn set_signal(&mut self, bars: i32) {
        self.signal = bars.max(0).min(self.style.signal_bars.max(0));
    }

    pub fn signal(&self) -> i32 {
        self.signal
    }

    pub fn set_player(&mut self, index: i32, connected: bool, color: Color) {
        if !(0..StatusBar::PLAYERS).contains(&index) {
            return;
        }
        let at = index as usize;
        self.players[at].connected = connected;
        self.players[at].color = color;
    }

    pub fn player(&self, index: i32) -> PlayerSlot {
        self.players[index.max(0).min(StatusBar::PLAYERS - 1) as usize]
    }

    pub fn update(&mut self, dt: f32) {
        self.phase += dt;
        self.battery.update(dt, 8.0);
        self.charge.target = if self.charging { 1.0 } else { 0.0 };
        self.charge.update(dt, 14.0);
        self.signal_shown.target = self.signal as f32;
        self.signal_shown.update(dt, 12.0);
        for i in 0..self.players.len() {
            self.joined[i].target = if self.players[i].connected { 1.0 } else { 0.0 };
            self.joined[i].update(
                dt,
                self.style.base.omega().max(14.0),
                self.style.base.damping().max(0.6),
            );
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let ink = inks(&paint, self.style.panel);
        let cy = self.bounds.cy();
        let glyph = self.style.glyph_size;
        let round_ = rounded(theme);
        let mut right = self.bounds.x + self.bounds.w - self.style.padding;
        if self.style.show_clock && !self.clock.is_empty() {
            right -= draw_number(
                &paint,
                list,
                &self.clock,
                right,
                cy + self.style.text_size * 0.35,
                self.style.text_size,
                ink.text,
                Align::Right,
            );
            right -= self.style.gap;
        }
        if self.style.show_battery {
            // A body with a contact on its end; the charge fills it from the left.
            let h = (glyph * 0.74).round();
            let w = (h * 1.9).round();
            let nub: f32 = 3.0;
            let body = Rect::new(right - nub - w, cy - h * 0.5, w, h);
            let level = clamp01(self.battery.value);
            let low = self.battery.target <= self.style.low_battery && !self.charging;
            let fill = mix(
                if low {
                    visible_on(theme, theme.danger, self.style.panel)
                } else {
                    ink.text
                },
                visible_on(theme, theme.success, self.style.panel),
                self.charge.value,
            );
            let corner = if round_ { 4.0 } else { 0.0 };
            list.bordered_rect(
                body,
                corner,
                Color::new(ink.text.r, ink.text.g, ink.text.b, 0.0),
                2.0,
                ink.text,
            );
            list.rounded_rect(
                Rect::new(body.x + body.w + 1.0, cy - h * 0.22, nub, h * 0.44),
                if round_ { 1.5 } else { 0.0 },
                ink.text,
            );
            let inside = body.inset(4.0);
            if level > 0.01 {
                list.rounded_rect(
                    Rect::new(inside.x, inside.y, (inside.w * level).max(2.0), inside.h),
                    if round_ { 1.5 } else { 0.0 },
                    fill,
                );
            }
            right = body.x;
            if self.charge.value > 0.01 {
                // A bolt beside the battery: two strokes meeting at a step.
                let s = h * 0.5 * self.charge.value;
                let bx = right - 10.0;
                let bolt = visible_on(theme, theme.success, self.style.panel)
                    .with_alpha(self.charge.value);
                list.line(
                    bx + s * 0.35,
                    cy - s,
                    bx - s * 0.35,
                    cy + s * 0.1,
                    2.5,
                    bolt,
                );
                list.line(
                    bx - s * 0.35,
                    cy + s * 0.1,
                    bx + s * 0.35,
                    cy - s * 0.1,
                    2.5,
                    bolt,
                );
                list.line(
                    bx + s * 0.35,
                    cy - s * 0.1,
                    bx - s * 0.35,
                    cy + s,
                    2.5,
                    bolt,
                );
                right -= 18.0 * self.charge.value;
            }
            if self.style.battery_percent {
                let text = format!("{}%", (self.battery.target * 100.0).round() as i64 as i32);
                right -= 8.0;
                right -= draw_number(
                    &paint,
                    list,
                    &text,
                    right,
                    cy + self.style.text_size * 0.3,
                    self.style.text_size * 0.82,
                    ink.muted,
                    Align::Right,
                );
            }
            right -= self.style.gap;
        }
        if self.style.show_signal && self.style.signal_bars > 0 {
            let bars = self.style.signal_bars;
            let w = (glyph * 0.2).round().max(3.0);
            let step = w + 3.0;
            let total = step * bars as f32 - 3.0;
            let base = cy + glyph * 0.4;
            let x0 = right - total;
            for i in 0..bars {
                let h = glyph * 0.8 * (0.3 + 0.7 * (i + 1) as f32 / bars as f32);
                let lit = clamp01(self.signal_shown.value - i as f32);
                list.rounded_rect(
                    Rect::new(x0 + step * i as f32, base - h, w, h),
                    if round_ { 1.5 } else { 0.0 },
                    mix(ink.muted.with_alpha(0.35), ink.text, lit),
                );
            }
            if self.signal == 0 {
                // No connection: a stroke through the bars.
                let cut = visible_on(theme, theme.danger, self.style.panel);
                list.line(
                    x0 - 2.0,
                    base - glyph * 0.8,
                    x0 + total + 2.0,
                    base + 1.0,
                    2.5,
                    cut,
                );
            }
            right = x0 - self.style.gap;
        }
        if self.style.show_players {
            let size = glyph;
            let step = size + 8.0;
            let x0 = right - step * StatusBar::PLAYERS as f32 + 8.0;
            for i in 0..StatusBar::PLAYERS {
                let at = i as usize;
                let cx = x0 + step * i as f32 + size * 0.5;
                let on = clamp01(self.joined[at].value);
                let color = if self.players[at].color.a > 0.0 {
                    visible_on(theme, self.players[at].color, self.style.panel)
                } else {
                    series_color(theme, i, self.style.panel)
                };
                // A slot is an outline until someone takes it; the fill pops in.
                let radius = size * 0.5;
                if round_ {
                    list.ring(cx, cy, radius, 2.0, ink.muted.with_alpha(0.5 * (1.0 - on)));
                } else {
                    list.bordered_rect(
                        Rect::new(cx - radius, cy - radius, size, size),
                        0.0,
                        Color::new(ink.muted.r, ink.muted.g, ink.muted.b, 0.0),
                        2.0,
                        ink.muted.with_alpha(0.5 * (1.0 - on)),
                    );
                }
                let scale = if self.style.base.reduced_motion {
                    1.0
                } else {
                    self.joined[at].value.max(0.0)
                };
                if on > 0.01 {
                    draw_marker(canvas, theme, cx, cy, radius * scale, color.with_alpha(on));
                }
                let text = format!("{}", i + 1);
                let number = size * 0.62;
                draw_number(
                    &paint,
                    list,
                    &text,
                    cx,
                    cy + number * 0.35,
                    number,
                    mix(ink.muted.with_alpha(0.7), Painter::on(color), on),
                    Align::Center,
                );
            }
            right = x0 - self.style.gap;
        }
        let left = self.bounds.x + self.style.padding;
        if !self.title.is_empty() && right - left > 40.0 {
            paint.label(
                &fit_label(&paint, &self.title, self.style.text_size, right - left),
                left,
                cy + self.style.text_size * 0.35,
                self.style.text_size,
                ink.text,
                Align::Left,
            );
        }
    }
}

fn rounded(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}

/// Themes whose wells have a thick frame: what fills a well sits inside it.
fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

fn base_text(theme: &Theme, on_panel: bool) -> Color {
    if !on_panel && theme.page_text.a > 0.0 {
        theme.page_text
    } else {
        theme.text
    }
}
