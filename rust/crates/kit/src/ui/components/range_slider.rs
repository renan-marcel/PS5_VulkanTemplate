// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: Slider and RangeSlider, one or two thumbs on a track.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use core::f32::consts::PI;

/// When the value bubble over a thumb is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BubbleMode {
    #[default]
    Always,
    /// it pops up while the slider has the focus
    Focused,
    Never,
}

impl BubbleMode {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Always, Self::Focused, Self::Never];
}

/// Both sliders share one style, so a screen can give them the same look.
#[derive(Clone, Copy)]
pub struct SliderStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// the thumb's size; the bar is the theme's
    pub track_height: f32,
    /// between the label line and what is under it
    pub label_gap: f32,
    pub bubble_height: f32,
    /// left and right of the bubble's text
    pub bubble_padding: f32,
    /// the bubble's pointer
    pub pointer_size: f32,
    /// between the pointer's tip and the thumb
    pub bubble_gap: f32,
    pub tick_height: f32,
    pub label_size: f32,
    /// in the bubble and on the label line
    pub value_size: f32,
    /// the minimum and maximum under the track
    pub end_label_size: f32,
    pub bubble: BubbleMode,
    /// the value at the end of the label line when there is no
    pub value_in_label: bool,
    /// bubble (BubbleMode::never)
    /// marks under the track, both ends included; 0 for none
    pub ticks: i32,
    /// the minimum and the maximum under the track's ends
    pub end_labels: bool,
    /// labels sit on the page, not on a panel
    pub on_page: bool,
    /// presses from one end to the other when the step is 0
    pub continuous_steps: i32,
    /// held repeats before the stride grows; 0 never
    pub fast_after: i32,
    /// steps taken at once from then on
    pub fast_factor: i32,
    /// the step cue rises with the value
    pub pitch_by_value: bool,
    /// RangeSlider only:
    /// confirm changes which thumb left and right move
    pub confirm_switches: bool,
    /// ... and so do up and down
    pub vertical_switches: bool,
    /// thumbs too close for two bubbles share one ("18 - 23")
    pub merge_bubbles: bool,
}

impl Default for SliderStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            track_height: 34.0,
            label_gap: 8.0,
            bubble_height: 32.0,
            bubble_padding: 12.0,
            pointer_size: 7.0,
            bubble_gap: 4.0,
            tick_height: 8.0,
            label_size: 20.0,
            value_size: 20.0,
            end_label_size: 18.0,
            bubble: BubbleMode::Always,
            value_in_label: true,
            ticks: 0,
            end_labels: false,
            on_page: false,
            continuous_steps: 50,
            fast_after: 6,
            fast_factor: 4,
            pitch_by_value: true,
            confirm_switches: true,
            vertical_switches: false,
            merge_bubbles: true,
        }
    }
}

/// One value on a track, with what the slider row of a Form leaves out: a
/// label, a bubble that follows the thumb, tick marks and end labels.
///
///   ui::Slider volume;
///   volume.style.theme = theme;
///   volume.set_label("Voice volume");
///   volume.set_range(0, 100, 5);
///   volume.set_unit(" %");
///   volume.set_value(70);
///   volume.set_bounds({96, 300, 480, volume.preferred_height()});
///   ...
///   volume.set_active(focused);
///   if (focused && volume.handle(input, feedback) == ui::Event::changed) apply(volume.value());
///   volume.update(dt);
///   volume.draw(canvas);
#[derive(Clone)]
pub struct Slider {
    pub style: SliderStyle,
    /// the text of a value (bubble, label line, end labels)
    pub format: Option<Rc<dyn Fn(f32) -> String>>,
    label: String,
    unit: String,
    bounds: Rect,
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    held: i32,
    active: bool,
    placed: bool,
    /// the thumb, 0..1
    shown: Spring,
    focus: Spring,
    press: Pulse,
    refusal: Pulse,
}

impl Default for Slider {
    fn default() -> Self {
        Self {
            style: SliderStyle::default(),
            format: None,
            label: String::new(),
            unit: String::new(),
            bounds: Rect::new(0.0, 0.0, 480.0, 110.0),
            min: 0.0,
            max: 100.0,
            step: 1.0,
            value: 0.0,
            held: 0,
            active: false,
            placed: false,
            shown: Spring::default(),
            focus: Spring::default(),
            press: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl Slider {
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    /// step 0 is continuous (style.continuous_steps presses end to end).
    pub fn set_range(&mut self, minimum: f32, maximum: f32, step: f32) {
        self.min = minimum.min(maximum);
        self.max = minimum.max(maximum);
        self.step = step.max(0.0);
        self.value = self.value.max(self.min).min(self.max);
    }

    /// Appended to the number when there is no format slot.
    pub fn set_unit(&mut self, unit: String) {
        self.unit = unit;
    }

    /// Silent; the thumb eases to the new value.
    pub fn set_value(&mut self, value: f32) {
        self.value = value.max(self.min).min(self.max);
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn fraction(&self) -> f32 {
        if self.max > self.min {
            (self.value - self.min) / (self.max - self.min)
        } else {
            0.0
        }
    }

    pub fn text(&self) -> String {
        self.text_for(self.value)
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn preferred_height(&self) -> f32 {
        measure(&self.style, self.bounds, &self.label).height
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Left / right step (changed / refused); back is cancelled. Up, down and
    /// confirm are none: they are the screen's.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let parts = measure(&self.style, self.bounds, &self.label);
        let x = thumb_x(parts.track, self.fraction());
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let direction = if input.nav == Direction::Right {
                1.0
            } else {
                -1.0
            };
            self.held = if input.nav_repeat { self.held + 1 } else { 0 };
            let span = self.max - self.min;
            let mut stride = if self.step > 0.0 {
                self.step
            } else {
                span / self.style.continuous_steps.max(1) as f32
            };
            if self.style.fast_after > 0 && self.held >= self.style.fast_after {
                stride *= self.style.fast_factor.max(1) as f32;
            }
            let mut next = self.value + direction * stride;
            // Stay on the step grid, so 0.1 added ten times is exactly 1.
            if self.step > 0.0 {
                next = self.min + ((next - self.min) / self.step).round() * self.step;
            }
            next = next.max(self.min).min(self.max);
            if next == self.value {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.value = next;
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.step,
                x,
                if self.style.pitch_by_value {
                    0.9 + 0.3 * self.fraction()
                } else {
                    1.0
                },
                1.0,
            );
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

    pub fn update(&mut self, dt: f32) {
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        self.shown.target = self.fraction();
        if !self.placed {
            self.shown.snap(self.shown.target);
        }
        self.placed = true;
        self.shown
            .update(dt, self.style.base.omega().max(16.0) * 1.3);
        self.press.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
        let resting = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let parts = measure(&self.style, self.bounds, &self.label);
        let focus = self.focus.value;
        if parts.label_baseline > 0.0 {
            let mut room = self.bounds.w;
            if self.style.bubble == BubbleMode::Never && self.style.value_in_label {
                room -= paint.label(
                    &self.text(),
                    self.bounds.x + self.bounds.w,
                    parts.label_baseline,
                    self.style.value_size,
                    resting,
                    Align::Right,
                ) + 16.0;
            }
            paint.label(
                &fit_label(&paint, &self.label, self.style.label_size, room.max(40.0)),
                self.bounds.x,
                parts.label_baseline,
                self.style.label_size,
                mix(quiet, resting, focus * 0.5),
                Align::Left,
            );
        }
        let mut track = parts.track;
        track.x += if self.style.base.reduced_motion {
            0.0
        } else {
            shake(self.refusal.value, canvas.time, 6.0, 9.0)
        };
        let look = Look {
            focus,
            press: self.press.value,
            ..Look::default()
        };
        paint.slider(track, self.shown.value, look);
        draw_ticks(canvas, &self.style, &parts, quiet.with_alpha(0.6));
        if parts.ends_baseline > 0.0 {
            paint.body(
                &self.text_for(self.min),
                self.bounds.x,
                parts.ends_baseline,
                self.style.end_label_size,
                quiet,
                Align::Left,
            );
            paint.body(
                &self.text_for(self.max),
                self.bounds.x + self.bounds.w,
                parts.ends_baseline,
                self.style.end_label_size,
                quiet,
                Align::Right,
            );
        }
        if self.style.bubble != BubbleMode::Never {
            draw_bubble(
                canvas,
                &self.style,
                thumb_x(track, self.shown.value),
                parts.bubble_tip,
                &self.text(),
                focus,
                if self.style.bubble == BubbleMode::Always {
                    1.0
                } else {
                    focus
                },
                self.bounds.x,
                self.bounds.x + self.bounds.w,
            );
        }
    }

    fn text_for(&self, value: f32) -> String {
        if self.format.is_some() {
            (self.format.as_ref().unwrap())(value)
        } else {
            number_text(value, self.step, self.max - self.min, &self.unit)
        }
    }
}

/// Two thumbs on one track: a low and a high value with the range between
/// them filled. Left and right move the active thumb, confirm switches thumb,
/// and a thumb stops at the other one (less the minimum gap) with a soft refusal.
///
///   ui::RangeSlider hours;
///   hours.set_label("Play window");
///   hours.set_range(0, 24, 1);
///   hours.set_min_gap(1);
///   hours.set_values(18, 23);
///   hours.format = [](float v) { return std::to_string(static_cast<int>(v)) + ":00"; };
#[derive(Clone)]
pub struct RangeSlider {
    pub style: SliderStyle,
    pub format: Option<Rc<dyn Fn(f32) -> String>>,
    label: String,
    unit: String,
    bounds: Rect,
    min: f32,
    max: f32,
    step: f32,
    gap: f32,
    value: [f32; 2],
    thumb: i32,
    held: i32,
    active: bool,
    placed: bool,
    shown: [Spring; 2],
    /// how lit each thumb is
    focus: [Spring; 2],
    press: Pulse,
    refusal: Pulse,
}

impl Default for RangeSlider {
    fn default() -> Self {
        Self {
            style: SliderStyle::default(),
            format: None,
            label: String::new(),
            unit: String::new(),
            bounds: Rect::new(0.0, 0.0, 480.0, 110.0),
            min: 0.0,
            max: 100.0,
            step: 1.0,
            gap: 0.0,
            value: [25.0, 75.0],
            thumb: 0,
            held: 0,
            active: false,
            placed: false,
            shown: [Spring::DEFAULT; 2],
            focus: [Spring::DEFAULT; 2],
            press: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl RangeSlider {
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    pub fn set_range(&mut self, minimum: f32, maximum: f32, step: f32) {
        self.min = minimum.min(maximum);
        self.max = minimum.max(maximum);
        self.step = step.max(0.0);
        self.set_values(self.value[0], self.value[1]);
    }

    pub fn set_unit(&mut self, unit: String) {
        self.unit = unit;
    }

    /// The least distance the two values keep.
    pub fn set_min_gap(&mut self, gap: f32) {
        self.gap = gap.max(0.0).min(self.max - self.min);
        self.set_values(self.value[0], self.value[1]);
    }

    /// Silent; put in order and kept the minimum gap apart.
    pub fn set_values(&mut self, mut low: f32, mut high: f32) {
        if low > high {
            core::mem::swap(&mut low, &mut high);
        }
        low = low.max(self.min).min(self.max - self.gap);
        high = high.max(low + self.gap).min(self.max);
        self.value[0] = low;
        self.value[1] = high;
    }

    pub fn low(&self) -> f32 {
        self.value[0]
    }

    pub fn high(&self) -> f32 {
        self.value[1]
    }

    /// "18 - 23", with the format slot applied to both.
    pub fn text(&self) -> String {
        format!(
            "{} - {}",
            self.text_for(self.value[0]),
            self.text_for(self.value[1])
        )
    }

    /// The thumb left and right move: 0 the low one, 1 the high one.
    pub fn thumb(&self) -> i32 {
        self.thumb
    }

    pub fn set_thumb(&mut self, thumb: i32) {
        self.thumb = if thumb == 1 { 1 } else { 0 };
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn preferred_height(&self) -> f32 {
        measure(&self.style, self.bounds, &self.label).height
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Left / right move the active thumb (changed / refused); confirm (and up
    /// / down with style.vertical_switches) switches thumb (moved); back is
    /// cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let parts = measure(&self.style, self.bounds, &self.label);
        let x = thumb_x(
            parts.track,
            self.fraction_of(self.value[self.thumb as usize]),
        );
        let vertical = input.nav == Direction::Up || input.nav == Direction::Down;
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let direction = if input.nav == Direction::Right {
                1.0
            } else {
                -1.0
            };
            self.held = if input.nav_repeat { self.held + 1 } else { 0 };
            let span = self.max - self.min;
            let mut stride = if self.step > 0.0 {
                self.step
            } else {
                span / self.style.continuous_steps.max(1) as f32
            };
            if self.style.fast_after > 0 && self.held >= self.style.fast_after {
                stride *= self.style.fast_factor.max(1) as f32;
            }
            let value = self.value[self.thumb as usize];
            let mut next = value + direction * stride;
            if self.step > 0.0 {
                next = self.min + ((next - self.min) / self.step).round() * self.step;
            }
            // The other thumb, less the gap, is this one's wall.
            let wall_low = if self.thumb == 0 {
                self.min
            } else {
                self.value[0] + self.gap
            };
            let wall_high = if self.thumb == 0 {
                self.value[1] - self.gap
            } else {
                self.max
            };
            next = next.max(wall_low).min(wall_high);
            if next == value {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.value[self.thumb as usize] = next;
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.step,
                x,
                if self.style.pitch_by_value {
                    0.9 + 0.3 * self.fraction_of(next)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Changed;
        }
        if self.style.confirm_switches && input.is_pressed(Action::Confirm)
            || self.style.vertical_switches && vertical
        {
            self.thumb = 1 - self.thumb;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                thumb_x(
                    parts.track,
                    self.fraction_of(self.value[self.thumb as usize]),
                ),
                if self.thumb == 1 { 1.05 } else { 0.95 },
                1.0,
            );
            return Event::Moved;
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
        let omega = self.style.base.omega().max(16.0) * 1.3;
        for i in 0_i32..2 {
            self.focus[i as usize].target = if self.active && self.thumb == i {
                1.0
            } else {
                0.0
            };
            self.focus[i as usize].update(dt, 18.0);
            self.shown[i as usize].target = self.fraction_of(self.value[i as usize]);
            if !self.placed {
                let to = self.shown[i as usize].target;
                self.shown[i as usize].snap(to);
            }
            self.shown[i as usize].update(dt, omega);
        }
        self.placed = true;
        self.press.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let resting = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let parts = measure(&self.style, self.bounds, &self.label);
        let active = self.focus[0].value.max(self.focus[1].value);
        if parts.label_baseline > 0.0 {
            let mut room = self.bounds.w;
            if self.style.bubble == BubbleMode::Never && self.style.value_in_label {
                room -= paint.label(
                    &self.text(),
                    self.bounds.x + self.bounds.w,
                    parts.label_baseline,
                    self.style.value_size,
                    resting,
                    Align::Right,
                ) + 16.0;
            }
            paint.label(
                &fit_label(&paint, &self.label, self.style.label_size, room.max(40.0)),
                self.bounds.x,
                parts.label_baseline,
                self.style.label_size,
                mix(quiet, resting, active * 0.5),
                Align::Left,
            );
        }
        // ---- the track, as Painter::slider builds it ----
        let r = parts.track;
        let chunky = theme.style == SurfaceStyle::Hard
            || theme.style == SurfaceStyle::Bevel
            || theme.style == SurfaceStyle::Pixel;
        let bar_h = if chunky {
            2.0 * theme.border + 8.0
        } else {
            8.0
        };
        let size = thumb_size(r);
        let bar = Rect::new(r.x + size * 0.5, r.cy() - bar_h * 0.5, r.w - size, bar_h);
        let bar_radius = theme.radius.min(bar_h * 0.5);
        let nudge = if self.style.base.reduced_motion {
            0.0
        } else {
            shake(self.refusal.value, canvas.time, 6.0, 9.0)
        };
        let x0 = thumb_x(r, self.shown[0].value) + (if self.thumb == 0 { nudge } else { 0.0 });
        let x1 = thumb_x(r, self.shown[1].value) + (if self.thumb == 1 { nudge } else { 0.0 });
        if theme.style == SurfaceStyle::Sketch {
            // A pen line for the track and a marker stroke for the chosen part.
            list.line(
                bar.x,
                r.cy() - 1.0,
                bar.x + bar.w,
                r.cy() + 1.0,
                theme.border,
                theme.outline,
            );
            if x1 - x0 > 1.0 {
                list.line(x0, r.cy(), x1, r.cy(), 9.0, theme.accent.with_alpha(0.85));
            }
        } else {
            paint.well(bar, bar_radius, theme.surface_high);
            let inset = if chunky { theme.border } else { 0.0 };
            if x1 - x0 > 1.0 {
                list.rounded_rect(
                    Rect::new(x0, bar.y + inset, x1 - x0, bar.h - 2.0 * inset),
                    0.0,
                    theme.accent,
                );
            }
        }
        draw_ticks(canvas, &self.style, &parts, quiet.with_alpha(0.6));
        // The active thumb is drawn last, so it is the one on top when they meet.
        let thumb_radius = theme.radius.min(size * 0.5);
        let order = [1 - self.thumb, self.thumb];
        for &i in &order {
            let x = if i == 0 { x0 } else { x1 };
            let thumb = Rect::new(x - size * 0.5, r.cy() - size * 0.5, size, size);
            draw_thumb(
                list,
                &paint,
                thumb,
                if self.thumb == i {
                    self.press.value
                } else {
                    0.0
                },
            );
            paint.focus_ring(thumb, thumb_radius, self.focus[i as usize].value);
        }
        if parts.ends_baseline > 0.0 {
            paint.body(
                &self.text_for(self.min),
                self.bounds.x,
                parts.ends_baseline,
                self.style.end_label_size,
                quiet,
                Align::Left,
            );
            paint.body(
                &self.text_for(self.max),
                self.bounds.x + self.bounds.w,
                parts.ends_baseline,
                self.style.end_label_size,
                quiet,
                Align::Right,
            );
        }
        if self.style.bubble == BubbleMode::Never {
            return;
        }
        let shown = if self.style.bubble == BubbleMode::Always {
            1.0
        } else {
            active
        };
        let left = self.bounds.x;
        let right = self.bounds.x + self.bounds.w;
        let low = self.text_for(self.value[0]);
        let high = self.text_for(self.value[1]);
        let width_of = |text: &str| -> f32 {
            (paint.label_width(text, self.style.value_size) + 2.0 * self.style.bubble_padding)
                .max(self.style.bubble_height * 1.5)
        };
        // Two bubbles that would touch become one over the middle of the range.
        let merged =
            self.style.merge_bubbles && x1 - x0 < (width_of(&low) + width_of(&high)) * 0.5 + 6.0;
        if merged {
            draw_bubble(
                canvas,
                &self.style,
                (x0 + x1) * 0.5,
                parts.bubble_tip,
                &format!("{} - {}", low, high),
                active,
                shown,
                left,
                right,
            );
            return;
        }
        // Apart, each keeps to its own side so they never cross.
        let middle = (x0 + x1) * 0.5;
        draw_bubble(
            canvas,
            &self.style,
            x0,
            parts.bubble_tip,
            &low,
            self.focus[0].value,
            shown,
            left,
            middle,
        );
        draw_bubble(
            canvas,
            &self.style,
            x1,
            parts.bubble_tip,
            &high,
            self.focus[1].value,
            shown,
            middle,
            right,
        );
    }

    fn text_for(&self, value: f32) -> String {
        if self.format.is_some() {
            (self.format.as_ref().unwrap())(value)
        } else {
            number_text(value, self.step, self.max - self.min, &self.unit)
        }
    }

    fn fraction_of(&self, value: f32) -> f32 {
        if self.max > self.min {
            (value - self.min) / (self.max - self.min)
        } else {
            0.0
        }
    }
}

/// Where the parts of a slider are, top to bottom, inside its bounds.
#[derive(Clone, Copy, Default)]
struct Parts {
    /// 0 when there is no label line
    label_baseline: f32,
    /// where a bubble's pointer ends
    bubble_tip: f32,
    /// what Painter::slider is given
    track: Rect,
    ticks_top: f32,
    ends_baseline: f32,
    height: f32,
}

fn has_label_line(look: &SliderStyle, label: &str) -> bool {
    !label.is_empty() || look.bubble == BubbleMode::Never && look.value_in_label
}

fn measure(look: &SliderStyle, bounds: Rect, label: &str) -> Parts {
    let mut out = Parts::default();
    let mut y = bounds.y;
    if has_label_line(look, label) {
        out.label_baseline = y + look.label_size * 0.82;
        y += look.label_size + look.label_gap;
    }
    if look.bubble != BubbleMode::Never {
        y += look.bubble_height + look.pointer_size + look.bubble_gap;
    }
    out.bubble_tip = y - look.bubble_gap;
    out.track = Rect::new(bounds.x, y, bounds.w, look.track_height);
    y += look.track_height;
    if look.ticks > 1 {
        out.ticks_top = y + 2.0;
        y += 2.0 + look.tick_height;
    }
    if look.end_labels {
        // Far enough down that a focus ring around a thumb at either end
        // does not cross the words.
        out.ends_baseline = y + 14.0 + look.end_label_size * 0.82;
        y += 14.0 + look.end_label_size;
    }
    out.height = y - bounds.y;
    out
}

/// The same geometry Painter::slider uses: a thumb no larger than 34, and a
/// bar that stops half a thumb short of both ends.
fn thumb_size(track: Rect) -> f32 {
    track.h.min(34.0)
}

fn thumb_x(track: Rect, fraction: f32) -> f32 {
    let size = thumb_size(track);
    track.x + size * 0.5 + (track.w - size) * clamp01(fraction)
}

fn number_text(value: f32, step: f32, span: f32, unit: &str) -> String {
    let mut decimals: i32 = 0;
    if step <= 0.0 {
        decimals = if span <= 10.0 { 2 } else { 0 };
    } else if step < 0.1 {
        decimals = 2;
    } else if step < 1.0 || (step - step.round()).abs() > 0.0001 {
        decimals = 1;
    }
    let text = format!("{:.digits$}", value, digits = decimals as usize);
    format!("{}{}", text, unit)
}

/// A small plate over a thumb with the value in it. `lit` is how much it takes
/// the primary colour (the thumb that has the focus); `shown` fades and grows
/// it in. It stays between `left` and `right`; its pointer stays on the thumb.
fn draw_bubble(
    canvas: &Canvas<'_>,
    look: &SliderStyle,
    cx: f32,
    tip: f32,
    text: &str,
    mut lit: f32,
    shown: f32,
    left: f32,
    right: f32,
) {
    if shown <= 0.01 {
        return;
    }
    let theme = &look.base.theme;
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
    let width = (paint.label_width(text, look.value_size) + 2.0 * look.bubble_padding)
        .max(look.bubble_height * 1.5);
    let x = (cx - width * 0.5).max(left).min(left.max(right - width));
    let plate = Rect::new(
        x,
        tip - look.pointer_size - look.bubble_height,
        width,
        look.bubble_height,
    );
    let radius = paint.control_radius(plate);
    lit = clamp01(lit);
    let fill = mix(theme.surface_high, theme.primary, lit);
    let ink = mix(theme.text, theme.on_primary, lit);
    list.push_opacity(clamp01(shown));
    list.push_transform(
        if look.base.reduced_motion {
            1.0
        } else {
            lerp(0.8, 1.0, shown)
        },
        cx,
        tip,
        0.0,
        0.0,
    );
    paint.fill(plate, radius, fill);
    paint.stroke(plate, radius, theme.border.min(3.0), theme.outline);
    let p = look.pointer_size;
    if p > 0.5 {
        let reach = radius.min(plate.w * 0.5 - p) + p;
        let px = cx.max(plate.x + reach).min(plate.x + plate.w - reach);
        // Pixel and bevel looks have no diagonals: a short stem instead.
        if theme.corner == Corner::Pixel || theme.style == SurfaceStyle::Bevel {
            list.rounded_rect(
                Rect::new(px - 3.0, plate.y + plate.h - 1.0, 6.0, p + 1.0),
                0.0,
                fill,
            );
        } else {
            list.triangle(
                Rect::new(px - p, plate.y + plate.h - 1.0, 2.0 * p, p + 1.0),
                fill,
                0.0,
                PI,
            );
        }
    }
    paint.label(
        text,
        plate.cx(),
        plate.cy() + look.value_size * 0.35,
        look.value_size,
        ink,
        Align::Center,
    );
    list.pop_transform();
    list.pop_opacity();
}

fn draw_ticks(canvas: &Canvas<'_>, look: &SliderStyle, parts: &Parts, color: Color) {
    if look.ticks < 2 {
        return;
    }
    let size = thumb_size(parts.track);
    let x0 = parts.track.x + size * 0.5;
    let run = parts.track.w - size;
    for i in 0..look.ticks {
        let x = x0 + run * i as f32 / (look.ticks - 1) as f32;
        canvas.list.rounded_rect(
            Rect::new(x - 1.0, parts.ticks_top, 2.0, look.tick_height),
            0.0,
            color,
        );
    }
}

/// A thumb as Painter::slider builds it. The painter draws track, fill and
/// one thumb in a single call, which a track with two thumbs cannot use, so
/// the construction is repeated here theme by theme.
fn draw_thumb(list: &DrawList, paint: &Painter<'_>, thumb: Rect, press: f32) {
    let theme = paint.theme();
    let radius = theme.radius.min(thumb.w * 0.5);
    let white = Color::new(1.0, 1.0, 1.0, 1.0);
    match theme.style {
        SurfaceStyle::Outline | SurfaceStyle::Glow => {
            paint.fill(thumb, radius, theme.accent);
        }
        SurfaceStyle::Hard | SurfaceStyle::Pixel | SurfaceStyle::Sketch => {
            paint.fill(thumb, radius, white);
            paint.stroke(thumb, radius, theme.border.min(4.0), theme.outline);
        }
        SurfaceStyle::Neumorphic | SurfaceStyle::Bevel | SurfaceStyle::Gloss => {
            paint.surface(
                thumb,
                radius,
                theme.surface,
                theme.outline,
                1.0 - press,
                -1.0,
            );
        }
        _ => {
            list.shadow(
                Rect::new(thumb.x, thumb.y + 3.0, thumb.w, thumb.h),
                radius,
                7.0,
                Color::new(0.0, 0.0, 0.0, 0.28),
            );
            paint.fill(thumb, radius, white);
            paint.stroke(thumb, radius, 3.0, theme.accent);
        }
    }
}
