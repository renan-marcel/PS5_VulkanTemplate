// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ChoicePicker, one value from a list between two arrows.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct ChoiceStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// half the height of an arrow
    pub arrow_size: f32,
    /// its stroke
    pub arrow_width: f32,
    /// from the bounds' edge to an arrow's centre
    pub arrow_inset: f32,
    /// the position dots (dots = true)
    pub dot_size: f32,
    pub value_size: f32,
    /// a sunken well behind the control
    pub boxed: bool,
    /// the theme's ring around the bounds when focused
    pub focus_ring: bool,
    /// one dot per option under the value
    pub dots: bool,
    /// an arrow that leads nowhere fades (wrap = false)
    pub dim_at_limit: bool,
    /// the arrows' opacity without the focus
    pub idle_arrows: f32,
    /// drawn straight on the page, not on a panel
    pub on_page: bool,
    /// the value's colour; alpha 0: the theme's
    pub ink: Color,
    /// past the last option comes the first
    pub wrap: bool,
    /// confirm picks the next option; false: it returns activated
    pub confirm_cycles: bool,
    /// how far the value travels when it changes
    pub slide: f32,
    /// how far an arrow jumps when it is used
    pub nudge: f32,
    pub pitch_by_direction: bool,
}

impl Default for ChoiceStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            arrow_size: 9.0,
            arrow_width: 3.0,
            arrow_inset: 22.0,
            dot_size: 6.0,
            value_size: 24.0,
            boxed: true,
            focus_ring: true,
            dots: false,
            dim_at_limit: true,
            idle_arrows: 0.4,
            on_page: false,
            ink: Color::new(0.0, 0.0, 0.0, 0.0),
            wrap: true,
            confirm_cycles: true,
            slide: 26.0,
            nudge: 6.0,
            pitch_by_direction: true,
        }
    }
}

/// A value from a short list, shown as "<  Value  >". Left and right step
/// through the options: the arrow that was used jumps, the old value leaves
/// in the direction of travel and the new one follows it in.
///
///   ui::ChoicePicker difficulty;
///   difficulty.style.theme = theme;
///   difficulty.set_options({"Story", "Balanced", "Hard"});
///   difficulty.set_index(1);
///   difficulty.set_bounds({1200, 480, 360, 56});
///   ...
///   difficulty.set_active(focused);
///   if (focused && difficulty.handle(input, feedback) == ui::Event::changed)
///       apply(difficulty.index());
///   difficulty.update(dt);
///   difficulty.draw(canvas);
#[derive(Clone)]
pub struct ChoicePicker {
    pub style: ChoiceStyle,
    /// draws an option instead of its text (a swatch, an icon)
    pub option: Option<Rc<dyn Fn(&Canvas<'_>, Rect, i32, f32)>>,
    options: Vec<String>,
    bounds: Rect,
    index: i32,
    previous: i32,
    direction: i32,
    active: bool,
    focus: Spring,
    /// 1 just after a change, easing to 0
    slide: Spring,
    /// the lit dot's position
    marker: Spring,
    nudge_left: Pulse,
    nudge_right: Pulse,
    refusal: Pulse,
}

impl Default for ChoicePicker {
    fn default() -> Self {
        Self {
            style: ChoiceStyle::default(),
            option: None,
            options: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 360.0, 56.0),
            index: 0,
            previous: 0,
            direction: 1,
            active: false,
            focus: Spring::default(),
            slide: Spring::default(),
            marker: Spring::default(),
            nudge_left: Pulse::default(),
            nudge_right: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl ChoicePicker {
    pub fn set_options(&mut self, options: Vec<String>) {
        self.options = options;
        self.set_index(self.index);
    }

    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Silent and without animation: for loading a stored value.
    pub fn set_index(&mut self, index: i32) {
        let count = self.options.len() as i32;
        self.index = index.max(0).min((count - 1).max(0));
        self.previous = self.index;
        self.slide.snap(0.0);
        self.marker.snap(self.index as f32);
    }

    pub fn index(&self) -> i32 {
        self.index
    }

    /// The selected option's text; empty when there are no options.
    pub fn value(&self) -> &str {
        if self.options.is_empty() {
            ""
        } else {
            &self.options[self.index as usize]
        }
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Left and right pick (changed / refused), confirm picks the next option
    /// or returns activated (style.confirm_cycles), back is cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if input.nav == Direction::Left || input.nav == Direction::Right {
            return self.pick_own(
                if input.nav == Direction::Right { 1 } else { -1 },
                self.style.wrap,
                input,
                feedback,
                x,
            );
        }
        if input.is_pressed(Action::Confirm) {
            if self.style.confirm_cycles {
                return self.pick_own(1, true, input, feedback, x);
            }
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

    /// pick() with the style and the refusal of the picker itself.
    fn pick_own(
        &mut self,
        direction: i32,
        wrap: bool,
        input: &InputFrame,
        feedback: &mut Feedback,
        x: f32,
    ) -> Event {
        let (style, mut refusal) = (self.style, self.refusal);
        let event = self.pick(direction, wrap, input, feedback, &style, x, &mut refusal);
        self.refusal = refusal;
        event
    }

    pub fn update(&mut self, dt: f32) {
        let style = self.style.base;
        self.update_look(dt, &style);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_look(canvas, &self.style, self.bounds, self.focus.value);
    }

    /// ui::Form keeps one picker per row and styles them all alike, so these
    /// take the style, the place and the focus from the host. direction is -1
    /// or +1; `refusal` is the pulse a refused input shakes.
    pub fn pick(
        &mut self,
        direction: i32,
        may_wrap: bool,
        input: &InputFrame,
        feedback: &mut Feedback,
        look: &ChoiceStyle,
        x: f32,
        refusal: &mut Pulse,
    ) -> Event {
        let count = self.options.len() as i32;
        let mut next = self.index + direction;
        if next < 0 || next >= count {
            // A held direction stops at the end even when a press would go round.
            if !may_wrap || input.nav_repeat || count < 2 {
                return refuse(feedback, &look.base, input, refusal, x);
            }
            next = if direction > 0 { 0 } else { count - 1 };
        }
        self.previous = self.index;
        self.index = next;
        self.direction = direction;
        self.slide.value = if look.base.reduced_motion { 0.0 } else { 1.0 };
        self.slide.velocity = 0.0;
        self.slide.target = 0.0;
        self.marker.target = self.index as f32;
        if !look.base.reduced_motion {
            (if direction > 0 {
                &mut self.nudge_right
            } else {
                &mut self.nudge_left
            })
            .trigger(1.0);
        }
        let pitch = if look.pitch_by_direction {
            if direction > 0 { 1.05 } else { 0.95 }
        } else {
            1.0
        };
        play_cue(feedback, &look.base, look.base.sounds.change, x, pitch, 1.0);
        Event::Changed
    }

    pub fn update_look(&mut self, dt: f32, look: &ComponentStyle) {
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        let omega = look.omega().max(14.0);
        self.slide.update(dt, omega * 1.2);
        self.marker.update(dt, omega * 1.2);
        self.nudge_left.update(dt, 10.0);
        self.nudge_right.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw_look(&self, canvas: &Canvas<'_>, look: &ChoiceStyle, rect: Rect, focus: f32) {
        let theme = &look.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let shift = if look.base.reduced_motion {
            0.0
        } else {
            shake(self.refusal.value, canvas.time, 8.0, 9.0)
        };
        let box_ = Rect::new(rect.x + shift, rect.y, rect.w, rect.h);
        let radius = paint.control_radius(box_);
        let ring_first = focus_frame_goes_under(theme);
        if look.focus_ring && ring_first {
            focus_frame(canvas, theme, box_, radius, focus, look.boxed);
        }
        if look.boxed {
            paint.well(box_, radius, theme.surface_high);
        }
        let mut ink = look.ink;
        if ink.a <= 0.0 {
            ink = if look.on_page && !look.boxed {
                paint.page_text()
            } else {
                theme.text
            };
        }
        let count = self.options.len() as i32;
        let with_dots = look.dots && (2..=12).contains(&count);
        let cy = box_.cy()
            - (if with_dots {
                look.dot_size * 0.5 + 2.0
            } else {
                0.0
            });
        // ---- the arrows ----
        let arrows = lerp(look.idle_arrows, 1.0, clamp01(focus));
        let arrow = |direction: i32| {
            let open = look.wrap
                || !look.dim_at_limit
                || (if direction > 0 {
                    self.index < count - 1
                } else {
                    self.index > 0
                });
            let jump = (if direction > 0 {
                self.nudge_right.value
            } else {
                self.nudge_left.value
            }) * look.nudge;
            let x = if direction > 0 {
                box_.x + box_.w - look.arrow_inset + jump
            } else {
                box_.x + look.arrow_inset - jump
            };
            let a = look.arrow_size;
            let tip = x + direction as f32 * a * 0.5;
            let back = x - direction as f32 * a * 0.5;
            let color = ink.with_alpha(arrows * (if open && count > 1 { 1.0 } else { 0.3 }));
            list.line(back, cy - a, tip, cy, look.arrow_width, color);
            list.line(tip, cy, back, cy + a, look.arrow_width, color);
        };
        arrow(-1);
        arrow(1);
        // ---- the value ----
        let margin = look.arrow_inset * 2.0;
        let area = Rect::new(
            box_.x + margin,
            box_.y,
            (box_.w - 2.0 * margin).max(8.0),
            box_.h,
        );
        let baseline = cy + look.value_size * 0.35;
        let value = |index: i32, dx: f32, opacity: f32| {
            if opacity <= 0.01 || index < 0 || index >= count {
                return;
            }
            list.push_opacity(opacity);
            list.push_transform(1.0, 0.0, 0.0, dx, 0.0);
            if self.option.is_some() {
                (self.option.as_ref().unwrap())(
                    canvas,
                    Rect::new(area.x, area.y, area.w, 2.0 * (cy - area.y)),
                    index,
                    focus,
                );
            } else {
                paint.label(
                    &fit_label(
                        &paint,
                        &self.options[index as usize],
                        look.value_size,
                        area.w,
                    ),
                    area.cx(),
                    baseline,
                    look.value_size,
                    ink,
                    Align::Center,
                );
            }
            list.pop_transform();
            list.pop_opacity();
        };
        let t = clamp01(self.slide.value.abs());
        if t > 0.01 {
            // Clipped only while it moves: every clip rectangle is a draw call.
            let travel = look.slide * self.direction as f32;
            list.push_clip(area);
            value(self.previous, -travel * (1.0 - t), t);
            value(self.index, travel * t, 1.0 - t);
            list.pop_clip();
        } else {
            value(self.index, 0.0, 1.0);
        }
        // ---- the dots ----
        if with_dots {
            let size = look.dot_size;
            let pitch = size * 2.0;
            let left = box_.cx() - pitch * (count - 1) as f32 * 0.5;
            let y = box_.y + box_.h - size - 7.0;
            let round = size * 0.5;
            for i in 0..count {
                paint.fill(
                    Rect::new(left + pitch * i as f32 - size * 0.5, y, size, size),
                    round,
                    ink.with_alpha(0.28),
                );
            }
            let at = self.marker.value.max(0.0).min((count - 1) as f32);
            paint.fill(
                Rect::new(left + pitch * at - size, y, 2.0 * size, size),
                round,
                theme.accent,
            );
        }
        if look.focus_ring && !ring_first {
            focus_frame(canvas, theme, box_, radius, focus, look.boxed);
        }
    }
}
