// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Stepper, a whole number between a minus and a plus.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum StepperButtons {
    /// two small buttons in the theme's surface style
    #[default]
    Surface,
    /// bare minus and plus signs
    Plain,
}

impl StepperButtons {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Surface, Self::Plain];
}

#[derive(Clone, Copy)]
pub struct StepperStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// the square minus and plus buttons (capped by the height)
    pub button_size: f32,
    /// half the length of a sign's stroke
    pub sign_size: f32,
    /// its thickness
    pub sign_width: f32,
    /// between the well and the buttons (boxed = true)
    pub box_padding: f32,
    pub value_size: f32,
    pub buttons: StepperButtons,
    /// a sunken well behind the whole control
    pub boxed: bool,
    /// the theme's ring around the bounds when focused
    pub focus_ring: bool,
    /// the sign that can go no further fades
    pub dim_at_limit: bool,
    /// drawn straight on the page, not on a panel
    pub on_page: bool,
    /// the number's colour; alpha 0: the theme's
    pub ink: Color,
    /// past the maximum comes the minimum
    pub wrap: bool,
    /// held repeats before the stride grows; 0: never
    pub fast_after: i32,
    /// ... to this many steps at once
    pub fast_factor: i32,
    /// how far the number travels when it changes
    pub roll: f32,
    /// the step cue rises with the value
    pub pitch_by_value: bool,
}

impl Default for StepperStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            button_size: 44.0,
            sign_size: 9.0,
            sign_width: 3.0,
            box_padding: 5.0,
            value_size: 26.0,
            buttons: StepperButtons::Surface,
            boxed: false,
            focus_ring: true,
            dim_at_limit: true,
            on_page: false,
            ink: Color::new(0.0, 0.0, 0.0, 0.0),
            wrap: false,
            fast_after: 8,
            fast_factor: 5,
            roll: 14.0,
            pitch_by_value: true,
        }
    }
}

/// An integer with a minimum, a maximum and a step, drawn as "-  12  +". Left
/// and right change it; holding a direction speeds up; the limits refuse softly.
///
///   ui::Stepper players;
///   players.style.theme = theme;
///   players.set_range(1, 4);
///   players.set_value(2);
///   players.set_bounds({1200, 400, 220, 56});
///   ...
///   players.set_active(focused);
///   if (focused && players.handle(input, feedback) == ui::Event::changed)
///       apply(players.value());
///   players.update(dt);
///   players.draw(canvas);
#[derive(Clone)]
pub struct Stepper {
    pub style: StepperStyle,
    /// the text of a value; without it, the number and the suffix
    pub format: Option<Rc<dyn Fn(i32) -> String>>,
    bounds: Rect,
    suffix: String,
    value: i32,
    previous: i32,
    min: i32,
    max: i32,
    step: i32,
    direction: i32,
    held: i32,
    active: bool,
    focus: Spring,
    /// 1 just after a change, easing to 0
    roll: Spring,
    press_minus: Pulse,
    press_plus: Pulse,
    refusal: Pulse,
}

impl Default for Stepper {
    fn default() -> Self {
        Self {
            style: StepperStyle::default(),
            format: None,
            bounds: Rect::new(0.0, 0.0, 220.0, 56.0),
            suffix: String::new(),
            value: 0,
            previous: 0,
            min: 0,
            max: 10,
            step: 1,
            direction: 1,
            held: 0,
            active: false,
            focus: Spring::default(),
            roll: Spring::default(),
            press_minus: Pulse::default(),
            press_plus: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl Stepper {
    pub fn set_range(&mut self, minimum: i32, maximum: i32, step: i32) {
        self.min = minimum.min(maximum);
        self.max = minimum.max(maximum);
        self.step = step.max(1);
        self.set_value(self.value);
    }

    /// Silent and without animation: for loading a stored value.
    pub fn set_value(&mut self, value: i32) {
        self.value = value.max(self.min).min(self.max);
        self.previous = self.value;
        self.roll.snap(0.0);
    }

    pub fn set_suffix(&mut self, suffix: String) {
        self.suffix = suffix;
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn minimum(&self) -> i32 {
        self.min
    }

    pub fn maximum(&self) -> i32 {
        self.max
    }

    pub fn step(&self) -> i32 {
        self.step
    }

    /// Where the value sits between the limits, 0..1.
    pub fn fraction(&self) -> f32 {
        if self.max > self.min {
            (self.value - self.min) as f32 / (self.max - self.min) as f32
        } else {
            0.0
        }
    }

    /// What is shown for the current value.
    pub fn text(&self) -> String {
        self.text_for(self.value)
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Focused or not; the amount eases, so the ring fades in and out.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Left and right change the value (changed / refused); back is cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let look = self.style;
            let mut refusal = core::mem::take(&mut self.refusal);
            let event = self.step_input(input, feedback, &look, x, &mut refusal);
            self.refusal = refusal;
            return event;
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
        let look = self.style.base;
        self.update_look(dt, &look);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_look(canvas, &self.style, self.bounds, self.focus.value);
    }

    /// ui::Form keeps one Stepper per row and styles them all alike, so these
    /// take the style, the place and the focus from the host instead of from
    /// the members above. `refusal` is the pulse a refused input shakes.
    pub fn step_input(
        &mut self,
        input: &InputFrame,
        feedback: &mut Feedback,
        look: &StepperStyle,
        x: f32,
        refusal: &mut Pulse,
    ) -> Event {
        if input.nav != Direction::Left && input.nav != Direction::Right {
            return Event::None;
        }
        let direction = if input.nav == Direction::Right { 1 } else { -1 };
        self.held = if input.nav_repeat { self.held + 1 } else { 0 };
        let mut stride = self.step;
        if look.fast_after > 0 && self.held >= look.fast_after {
            stride *= look.fast_factor.max(1);
        }
        // A value the limits pushed off the step grid returns to the grid first,
        // so 30 (the maximum) steps down to 28 and not to 26.
        let offset = (self.value - self.min) % self.step;
        let mut next = self.value + direction * stride;
        if offset != 0 {
            next = if direction > 0 {
                self.value - offset + stride
            } else {
                self.value - offset - (stride - self.step)
            };
        }
        // A long stride lands on the limit instead of stopping short of it.
        next = next.max(self.min).min(self.max);
        if next == self.value {
            if !look.wrap || input.nav_repeat || self.min == self.max {
                return refuse(feedback, &look.base, input, refusal, x);
            }
            next = if direction > 0 { self.min } else { self.max };
        }
        self.previous = self.value;
        self.value = next;
        self.direction = direction;
        self.roll.value = if look.base.reduced_motion { 0.0 } else { 1.0 };
        self.roll.velocity = 0.0;
        self.roll.target = 0.0;
        (if direction > 0 {
            &mut self.press_plus
        } else {
            &mut self.press_minus
        })
        .trigger(1.0);
        play_cue(
            feedback,
            &look.base,
            look.base.sounds.step,
            x,
            if look.pitch_by_value {
                lerp(0.9, 1.2, self.fraction())
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    pub fn update_look(&mut self, dt: f32, look: &ComponentStyle) {
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        self.roll.update(dt, look.omega().max(14.0) * 1.3);
        self.press_minus.update(dt, 10.0);
        self.press_plus.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw_look(&self, canvas: &Canvas<'_>, look: &StepperStyle, rect: Rect, focus: f32) {
        let theme = &look.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let nudge = if look.base.reduced_motion {
            0.0
        } else {
            shake(self.refusal.value, canvas.time, 8.0, 9.0)
        };
        let box_ = Rect::new(rect.x + nudge, rect.y, rect.w, rect.h);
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
        let inset = if look.boxed { look.box_padding } else { 0.0 };
        let size = look.button_size.min(box_.h - 2.0 * inset).max(8.0);
        let square = theme.corner != Corner::Round || theme.radius < 2.0;
        let button = |plus: bool| {
            let body = Rect::new(
                if plus {
                    box_.x + box_.w - inset - size
                } else {
                    box_.x + inset
                },
                box_.cy() - size * 0.5,
                size,
                size,
            );
            let press = if plus {
                self.press_plus.value
            } else {
                self.press_minus.value
            };
            let open = look.wrap
                || (if plus {
                    self.value < self.max
                } else {
                    self.value > self.min
                });
            list.push_opacity(if open || !look.dim_at_limit {
                1.0
            } else {
                0.32
            });
            let mut content = body;
            let sign;
            if look.buttons == StepperButtons::Surface {
                // The recipe of Painter::button's secondary kind, without a label.
                let hollow = theme.secondary.a <= 0.01;
                let framed = theme.style == SurfaceStyle::Hard
                    || theme.style == SurfaceStyle::Pixel
                    || theme.style == SurfaceStyle::Bevel;
                let line = if theme.button_border < 0.0 {
                    theme.border
                } else {
                    theme.button_border
                };
                content = paint.surface(
                    body,
                    paint.control_radius(body),
                    theme.secondary,
                    if hollow {
                        theme.on_secondary
                    } else {
                        theme.outline
                    },
                    1.0 - press,
                    if hollow {
                        theme.border.max(1.5)
                    } else if framed {
                        theme.border
                    } else {
                        line
                    },
                );
                sign = theme.on_secondary;
            } else {
                // No body to push in: the sign leans away from the number instead.
                sign = mix(ink.with_alpha(0.6), ink, focus);
                content.x += (if plus { 3.0 } else { -3.0 }) * press;
            }
            let half = look.sign_size.min(size * 0.3);
            let thick = look.sign_width;
            let round = if square { 0.0 } else { thick * 0.5 };
            list.rounded_rect(
                Rect::new(
                    content.cx() - half,
                    content.cy() - thick * 0.5,
                    2.0 * half,
                    thick,
                ),
                round,
                sign,
            );
            if plus {
                list.rounded_rect(
                    Rect::new(
                        content.cx() - thick * 0.5,
                        content.cy() - half,
                        thick,
                        2.0 * half,
                    ),
                    round,
                    sign,
                );
            }
            list.pop_opacity();
        };
        button(false);
        button(true);
        // The number rolls like a counter: up when it grows, down when it shrinks.
        let baseline = box_.cy() + look.value_size * 0.35;
        let room = (box_.w - 2.0 * (inset + size) - 12.0).max(8.0);
        let t = clamp01(self.roll.value.abs());
        let travel = look.roll * self.direction as f32;
        let number = |value: i32, dy: f32, opacity: f32| {
            list.push_opacity(opacity);
            paint.label(
                &fit_label(&paint, &self.text_for(value), look.value_size, room),
                box_.cx(),
                baseline + dy,
                look.value_size,
                ink,
                Align::Center,
            );
            list.pop_opacity();
        };
        if t > 0.01 {
            number(self.previous, -travel * (1.0 - t), t);
        }
        number(self.value, travel * t, 1.0 - t);
        if look.focus_ring && !ring_first {
            focus_frame(canvas, theme, box_, radius, focus, look.boxed);
        }
    }

    fn text_for(&self, value: i32) -> String {
        if self.format.is_some() {
            return (self.format.as_ref().unwrap())(value);
        }
        let number = format!("{}", value);
        format!("{}{}", number, self.suffix)
    }
}
