// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: PinEntry, a row of boxes for a numeric code.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, smoothstep, stagger};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, breathe, shake};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::Painter;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PinState {
    #[default]
    Neutral,
    /// the code was rejected: cleared, shaken, outlined in the danger colour
    Error,
    /// the code was accepted: the boxes fill with the success colour in turn
    Success,
}

impl PinState {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Neutral, Self::Error, Self::Success];
}

#[derive(Clone, Copy)]
pub struct PinEntryStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// boxes, 1 to 12
    pub length: i32,
    pub box_width: f32,
    pub box_height: f32,
    /// between boxes
    pub gap: f32,
    /// more than 0: a wider gap after every `group` boxes
    pub group: i32,
    /// ... this much wider
    pub group_gap: f32,
    /// between the label line and the boxes
    pub label_gap: f32,
    pub message_gap: f32,
    /// the row is centred in the bounds instead of leading
    pub centered: bool,
    pub digit_size: f32,
    pub label_size: f32,
    pub message_size: f32,
    /// a digit turns into a dot ...
    pub masked: bool,
    /// ... this long after it was set (0: at once)
    pub mask_delay: f32,
    /// arrows over and under the current box (spin = true)
    pub chevrons: bool,
    /// label and message sit on the page, not on a panel
    pub on_page: bool,
    /// seconds between boxes filling on accept()
    pub success_step: f32,
    /// up / down change the current digit, 9 wraps to 0
    pub spin: bool,
    /// an inserted digit moves on to the next box
    pub auto_advance: bool,
    /// left / right (and up / down when spin is off)
    pub exits: EdgeExits,
    /// a digit was typed
    pub enter: Cue,
    /// a digit was removed
    pub erase: Cue,
    /// accept()
    pub success: Cue,
}

impl Default for PinEntryStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            length: 4,
            box_width: 64.0,
            box_height: 76.0,
            gap: 12.0,
            group: 0,
            group_gap: 18.0,
            label_gap: 12.0,
            message_gap: 14.0,
            centered: false,
            digit_size: 36.0,
            label_size: 20.0,
            message_size: 20.0,
            masked: false,
            mask_delay: 0.7,
            chevrons: true,
            on_page: false,
            success_step: 0.07,
            spin: true,
            auto_advance: true,
            exits: EdgeExits::default(),
            enter: Cue::Type,
            erase: Cue::Erase,
            success: Cue::Saved,
        }
    }
}

/// N boxes for a numeric code, usable with a pad alone (up and down spin the
/// current digit, left and right change box, confirm moves on and submits) and
/// with a keyboard (insert() and backspace()).
///
///   ui::PinEntry pin;
///   pin.style.theme = theme;
///   pin.style.length = 4;
///   pin.style.masked = true;
///   pin.set_label("Parental code");
///   pin.set_bounds({760, 480, 400, pin.preferred_height()});
///   ...
///   pin.set_active(focused);
///   if (pin.handle(input, feedback) == ui::Event::activated)   // every box is set
///   {
///       if (pin.value() == secret) pin.accept(feedback);
///       else pin.reject(feedback, "That is not the code");
///   }
///   // from a keyboard:  pin.insert('7', feedback);  pin.backspace(feedback);
///   pin.update(dt);
///   pin.draw(canvas);
#[derive(Clone)]
pub struct PinEntry {
    pub style: PinEntryStyle,
    label: String,
    message: String,
    error: String,
    bounds: Rect,
    digits: [i32; PinEntry::MAX_LENGTH as usize],
    /// seconds since each box was set
    age: [f32; PinEntry::MAX_LENGTH as usize],
    pop: [Pulse; PinEntry::MAX_LENGTH as usize],
    cursor: i32,
    state: PinState,
    active: bool,
    exit: Direction,
    /// The digit that is rolling out of the current box, and which way.
    previous: i32,
    roll_box: i32,
    roll_way: i32,
    roll: Spring,
    clock: f32,
    success_age: f32,
    focus: Spring,
    error_amount: Spring,
    highlight: Highlight,
    shake: Pulse,
    press_up: Pulse,
    press_down: Pulse,
}

impl Default for PinEntry {
    fn default() -> Self {
        Self {
            style: PinEntryStyle::default(),
            label: String::new(),
            message: String::new(),
            error: String::new(),
            bounds: Rect::new(0.0, 0.0, 400.0, 140.0),
            digits: [-1; PinEntry::MAX_LENGTH as usize],
            age: [0.0; PinEntry::MAX_LENGTH as usize],
            pop: Default::default(),
            cursor: 0,
            state: PinState::Neutral,
            active: false,
            exit: Direction::None,
            previous: -1,
            roll_box: -1,
            roll_way: 1,
            roll: Spring::default(),
            clock: 0.0,
            success_age: 0.0,
            focus: Spring::default(),
            error_amount: Spring::default(),
            highlight: Highlight::default(),
            shake: Pulse::default(),
            press_up: Pulse::default(),
            press_down: Pulse::default(),
        }
    }
}

impl PinEntry {
    pub const MAX_LENGTH: i32 = 12;

    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    /// A quiet line under the boxes; reject() replaces it until the next edit.
    pub fn set_message(&mut self, message: String) {
        self.message = message;
    }

    /// The digits that are set, in box order (empty boxes are left out).
    pub fn value(&self) -> String {
        let mut out = String::new();
        for i in 0..self.count() {
            if self.digit(i) >= 0 {
                out.push((b'0' as i32 + self.digit(i)) as u8 as char);
            }
        }
        out
    }

    /// The digit of one box, or -1 while it is empty.
    pub fn digit(&self, index: i32) -> i32 {
        if index < 0 || index >= self.count() {
            return -1;
        }
        self.digits[index as usize]
    }

    pub fn complete(&self) -> bool {
        for i in 0..self.count() {
            if self.digit(i) < 0 {
                return false;
            }
        }
        true
    }

    /// Silent. Characters that are not digits are skipped.
    pub fn set_value(&mut self, digits: &str) {
        self.clear();
        let mut at: i32 = 0;
        for c in digits.bytes() {
            if !c.is_ascii_digit() || at >= self.count() {
                continue;
            }
            self.set_digit(
                {
                    let before = at;
                    at += 1;
                    before
                },
                c as i32 - b'0' as i32,
            );
        }
        // A value set by code is not something the player just typed: mask it.
        self.age.fill(self.style.mask_delay + MASK_FADE);
        self.cursor = at.min(self.count() - 1);
        self.retarget(true);
    }

    pub fn clear(&mut self) {
        self.digits.fill(-1);
        self.cursor = 0;
        self.roll_box = -1;
        self.retarget(false);
    }

    pub fn cursor(&self) -> i32 {
        self.cursor
    }

    pub fn set_cursor(&mut self, index: i32) {
        self.cursor = index.max(0).min(self.count() - 1);
        self.retarget(true);
    }

    pub fn state(&self) -> PinState {
        self.state
    }

    /// Typing, for a keyboard. A digit goes into the current box and the
    /// cursor moves on: changed, or activated when that completed the code.
    /// Anything that is not a digit is refused.
    pub fn insert(&mut self, c: u8, feedback: &mut Feedback) -> Event {
        let n = self.count();
        self.cursor = self.cursor.max(0).min(n - 1);
        let x = self.box_rect(self.cursor).cx();
        if !c.is_ascii_digit() || self.state == PinState::Success {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                x,
            );
        }
        self.edited();
        self.set_digit(self.cursor, c as i32 - b'0' as i32);
        self.roll_box = -1;
        if !self.style.base.reduced_motion {
            self.pop[self.cursor as usize].trigger(1.0);
        }
        // The code climbs as it fills.
        let along = if n > 1 {
            self.cursor as f32 / (n - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.enter,
            x,
            lerp(0.96, 1.08, along),
            1.0,
        );
        if self.complete() {
            return Event::Activated;
        }
        if self.style.auto_advance && self.cursor < n - 1 {
            self.cursor += 1;
            self.retarget(false);
        }
        Event::Changed
    }

    pub fn insert_digits(&mut self, digits: &str, feedback: &mut Feedback) -> Event {
        let mut result = Event::None;
        for c in digits.bytes() {
            result = self.insert(c, feedback);
            if result == Event::Activated {
                break;
            }
        }
        result
    }

    pub fn backspace(&mut self, feedback: &mut Feedback) -> Event {
        self.cursor = self.cursor.max(0).min(self.count() - 1);
        let here = self.digit(self.cursor) >= 0;
        if self.state == PinState::Success || !here && self.cursor == 0 {
            let at = self.box_rect(self.cursor).cx();
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                at,
            );
        }
        // An empty box has nothing to delete: the one before it goes.
        if !here {
            self.cursor -= 1;
        }
        self.edited();
        self.set_digit(self.cursor, -1);
        self.roll_box = -1;
        self.retarget(false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.erase,
            self.box_rect(self.cursor).cx(),
            1.0,
            1.0,
        );
        Event::Changed
    }

    /// The owner's verdict on a complete code.
    pub fn reject(&mut self, feedback: &mut Feedback, message: String) {
        self.state = PinState::Error;
        self.error = message;
        self.clear();
        if !self.style.base.reduced_motion {
            self.shake.trigger(1.0);
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.refuse,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.4 * self.style.base.sounds.rumble, 0.08);
        }
    }

    pub fn accept(&mut self, feedback: &mut Feedback) {
        self.state = PinState::Success;
        self.error.clear();
        self.success_age = 0.0;
        play_cue(
            feedback,
            &self.style.base,
            self.style.success,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Back to neutral and empty, without a sound.
    pub fn reset(&mut self) {
        self.state = PinState::Neutral;
        self.error.clear();
        self.clear();
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        let changed = bounds.x != self.bounds.x
            || bounds.y != self.bounds.y
            || bounds.w != self.bounds.w
            || bounds.h != self.bounds.h;
        self.bounds = bounds;
        if changed {
            self.retarget(true);
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn preferred_width(&self) -> f32 {
        self.row_width()
    }

    pub fn preferred_height(&self) -> f32 {
        let mut height = self.boxes_top() - self.bounds.y + self.style.box_height;
        if self.style.spin && self.style.chevrons {
            height += CHEVRON_ROOM;
        }
        if !self.message.is_empty() || !self.error.is_empty() {
            height += self.style.message_gap + self.style.message_size * 1.2;
        }
        height
    }

    pub fn box_rect(&self, index: i32) -> Rect {
        let start = if self.style.centered {
            self.bounds.cx() - self.row_width() * 0.5
        } else {
            self.bounds.x
        };
        let mut x = start + index as f32 * (self.style.box_width + self.style.gap);
        if self.style.group > 0 {
            x += (index / self.style.group) as f32 * self.style.group_gap;
        }
        Rect::new(
            x,
            self.boxes_top(),
            self.style.box_width,
            self.style.box_height,
        )
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The edge the focus left through when handle() returned none on a
    /// direction (style.exits).
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let n = self.count();
        self.cursor = self.cursor.max(0).min(n - 1);
        let x = self.box_rect(self.cursor).cx();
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
        // An accepted code is settled: nothing edits it until reset().
        if self.state == PinState::Success {
            return Event::None;
        }
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.cursor + (if input.nav == Direction::Right { 1 } else { -1 });
            if next < 0 || next >= n {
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
            self.cursor = next;
            self.retarget(false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.box_rect(self.cursor).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.nav == Direction::Up || input.nav == Direction::Down {
            if !self.style.spin {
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
            let up = input.nav == Direction::Up;
            let old = self.digit(self.cursor);
            // An empty box starts at 0 going up and at 9 going down.
            let next = if old < 0 {
                if up { 0 } else { 9 }
            } else {
                (old + (if up { 1 } else { 9 })) % 10
            };
            self.edited();
            self.previous = old;
            self.roll_box = self.cursor;
            self.roll_way = if up { 1 } else { -1 };
            self.roll.snap(1.0);
            self.roll.target = 0.0;
            self.set_digit(self.cursor, next);
            (if up {
                &mut self.press_up
            } else {
                &mut self.press_down
            })
            .trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.step,
                x,
                0.92 + 0.016 * next as f32,
                1.0,
            );
            return Event::Changed;
        }
        if input.is_pressed(Action::Confirm) {
            if self.complete() {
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
            // Confirm is "next" until the code is whole.
            if self.digit(self.cursor) < 0 || self.cursor >= n - 1 {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.cursor += 1;
            self.retarget(false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.box_rect(self.cursor).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.clock += dt;
        self.success_age += dt;
        for age in &mut self.age {
            *age += dt;
        }
        for pop in &mut self.pop {
            pop.update(dt, 11.0);
        }
        // The knobs may have changed since the last frame: follow them.
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        self.error_amount.target = if self.state == PinState::Error {
            1.0
        } else {
            0.0
        };
        self.error_amount.update(dt, 14.0);
        self.roll
            .update(dt, self.style.base.omega().max(14.0) * 1.3);
        self.shake.update(dt, 7.0);
        self.press_up.update(dt, 10.0);
        self.press_down.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let n = self.count();
        let still = self.style.base.reduced_motion;
        let focus = self.focus.value;
        let wrong = clamp01(self.error_amount.value);
        let done = self.state == PinState::Success;
        let page_ink = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let page_quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        // The boxes are small text fields and take the field look of the theme:
        // a line where fields are lines, a white face in the bevel and hard looks.
        let line = theme.underline_fields;
        let white =
            !line && (theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Hard);
        let face = if white {
            theme.light
        } else {
            theme.surface_high
        };
        let ink = if line {
            page_ink
        } else if white {
            Painter::on(face)
        } else {
            theme.text
        };
        let radius = theme.radius.min(12.0);
        let square = theme.corner != Corner::Round || theme.radius < 2.0;
        list.push_transform(
            1.0,
            0.0,
            0.0,
            if still {
                0.0
            } else {
                shake(self.shake.value, canvas.time, 10.0, 9.0)
            },
            0.0,
        );
        if !self.label.is_empty() {
            paint.label(
                &fit_label(&paint, &self.label, self.style.label_size, self.bounds.w),
                self.bounds.x,
                self.bounds.y + self.style.label_size * 0.82,
                self.style.label_size,
                mix(page_quiet, page_ink, focus),
                Align::Left,
            );
        }
        // How far the success colour has reached a box.
        let filled = |index: i32| -> f32 {
            if !done {
                return 0.0;
            }
            if still || self.style.success_step <= 0.0 {
                return cubic_out(self.success_age / 0.2);
            }
            stagger(self.success_age, index, self.style.success_step, 0.28)
        };
        let ring = self.highlight.rect(canvas.time);
        let under = !line && focus_frame_goes_under(theme);
        let ring_amount = if done { 0.0 } else { focus };
        if under {
            focus_frame(canvas, theme, ring, radius, ring_amount, true);
        }
        for i in 0..n {
            let box_ = self.box_rect(i);
            let here = self.highlight.coverage(box_) * focus;
            if line {
                let thick = 3.0 + 1.5 * here;
                list.rounded_rect(
                    Rect::new(box_.x, box_.y + box_.h - thick, box_.w, thick),
                    0.0,
                    mix(page_quiet, theme.primary, here),
                );
            } else {
                paint.well(box_, radius, face);
            }
            let fill = filled(i);
            if fill > 0.01 {
                paint.fill(box_, radius, theme.success.with_alpha(fill));
            }
            if wrong > 0.01 {
                paint.stroke(
                    box_,
                    radius,
                    theme.border.max(2.5),
                    theme.danger.with_alpha(wrong),
                );
            }
        }
        if !under {
            focus_frame(canvas, theme, ring, radius, ring_amount, !line);
        }
        for i in 0..n {
            let box_ = self.box_rect(i);
            let value = self.digit(i);
            let colour = mix(ink, Painter::on(theme.success), filled(i));
            if value < 0 {
                // An empty box shows where the next digit goes: a caret under
                // the cursor, a faint dot elsewhere.
                let here = self.highlight.coverage(box_) * focus;
                let blink = if still {
                    1.0
                } else {
                    0.45 + 0.55 * breathe(self.clock, 1.1)
                };
                list.rounded_rect(
                    Rect::new(box_.cx() - 11.0, box_.y + box_.h - 18.0, 22.0, 3.0),
                    if square { 0.0 } else { 1.5 },
                    colour.with_alpha(here * blink),
                );
                if square {
                    list.rounded_rect(
                        Rect::new(box_.cx() - 3.0, box_.cy() - 3.0, 6.0, 6.0),
                        0.0,
                        colour.with_alpha(0.28 * (1.0 - here)),
                    );
                } else {
                    list.circle(
                        box_.cx(),
                        box_.cy(),
                        3.5,
                        colour.with_alpha(0.28 * (1.0 - here)),
                    );
                }
                continue;
            }
            let age = self.age[i as usize];
            let hidden = if self.style.masked {
                smoothstep((age - self.style.mask_delay) / MASK_FADE)
            } else {
                0.0
            };
            let pop = self.pop[i as usize].value;
            list.push_transform(1.0 + 0.22 * pop, box_.cx(), box_.cy(), 0.0, 0.0);
            if hidden < 0.99 {
                let baseline = box_.cy() + self.style.digit_size * 0.35;
                let number = |shown: i32, dy: f32, alpha: f32| {
                    if shown < 0 || alpha <= 0.01 {
                        return;
                    }
                    paint.label(
                        &shown.to_string(),
                        box_.cx(),
                        baseline + dy,
                        self.style.digit_size,
                        colour.with_alpha(alpha * (1.0 - hidden)),
                        Align::Center,
                    );
                };
                // A spun digit rolls like a counter: up when it grows.
                let t = if i == self.roll_box {
                    clamp01(self.roll.value.abs())
                } else {
                    0.0
                };
                let travel = if still {
                    0.0
                } else {
                    ROLL * self.roll_way as f32
                };
                if t > 0.01 {
                    number(self.previous, -travel * (1.0 - t), t);
                }
                number(value, travel * t, 1.0 - t);
            }
            if hidden > 0.01 {
                let dot = self.style.digit_size * 0.2;
                if square {
                    list.rounded_rect(
                        Rect::new(box_.cx() - dot, box_.cy() - dot, 2.0 * dot, 2.0 * dot),
                        0.0,
                        colour.with_alpha(hidden),
                    );
                } else {
                    list.circle(box_.cx(), box_.cy(), dot, colour.with_alpha(hidden));
                }
            }
            list.pop_transform();
        }
        if self.style.spin && self.style.chevrons && !done && focus > 0.01 {
            // The arrows say "up and down change this digit"; each one jumps
            // when its direction is pressed.
            let lift = if still { 0.0 } else { 4.0 };
            let arrow = page_quiet.with_alpha(focus);
            // Clear of the focus ring, whatever its reach in this theme.
            let away = theme.focus_gap + theme.focus_width + 6.0;
            list.triangle(
                Rect::new(
                    ring.cx() - 8.0,
                    ring.y - away - 9.0 - lift * self.press_up.value,
                    16.0,
                    9.0,
                ),
                arrow,
                0.0,
                0.0,
            );
            list.triangle(
                Rect::new(
                    ring.cx() - 8.0,
                    ring.y + ring.h + away + lift * self.press_down.value,
                    16.0,
                    9.0,
                ),
                arrow,
                0.0,
                PI,
            );
        }
        let baseline = self.boxes_top()
            + self.style.box_height
            + (if self.style.spin && self.style.chevrons {
                CHEVRON_ROOM
            } else {
                0.0
            })
            + self.style.message_gap
            + self.style.message_size * 0.82;
        if !self.error.is_empty() {
            paint.body(
                &fit_body(&paint, &self.error, self.style.message_size, self.bounds.w),
                self.bounds.x,
                baseline,
                self.style.message_size,
                theme.danger.with_alpha(wrong),
                Align::Left,
            );
        }
        if !self.message.is_empty() && wrong < 0.99 {
            paint.body(
                &fit_body(
                    &paint,
                    &self.message,
                    self.style.message_size,
                    self.bounds.w,
                ),
                self.bounds.x,
                baseline,
                self.style.message_size,
                page_quiet.with_alpha(1.0 - wrong),
                Align::Left,
            );
        }
        list.pop_transform();
    }

    fn count(&self) -> i32 {
        self.style.length.max(1).min(PinEntry::MAX_LENGTH)
    }

    fn row_width(&self) -> f32 {
        let n = self.count();
        let mut width = n as f32 * self.style.box_width + (n - 1) as f32 * self.style.gap;
        if self.style.group > 0 {
            width += ((n - 1) / self.style.group) as f32 * self.style.group_gap;
        }
        width
    }

    fn boxes_top(&self) -> f32 {
        let mut top = self.bounds.y;
        if !self.label.is_empty() {
            top += self.style.label_size + self.style.label_gap;
        }
        if self.style.spin && self.style.chevrons {
            top += CHEVRON_ROOM;
        }
        top
    }

    fn set_digit(&mut self, index: i32, value: i32) {
        self.digits[index as usize] = value;
        self.age[index as usize] = 0.0;
    }

    fn retarget(&mut self, snap: bool) {
        self.cursor = self.cursor.max(0).min(self.count() - 1);
        let target = self.box_rect(self.cursor);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn edited(&mut self) {
        if self.state != PinState::Error {
            return;
        }
        self.state = PinState::Neutral;
        self.error.clear();
    }
}

/// kept free over and under the boxes for the arrows
const CHEVRON_ROOM: f32 = 26.0;
/// how far a spun digit travels
const ROLL: f32 = 14.0;
/// seconds a digit takes to become a dot
const MASK_FADE: f32 = 0.16;
