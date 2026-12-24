// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: KeyBinder, rows that remap controller buttons.

use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::action_glyph::{action_glyph_width, draw_action_glyph};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, Scroller, breathe, shake};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::TAU;

#[derive(Clone)]
pub struct KeyBinding {
    /// yours; reported by changed_id()
    pub id: i32,
    /// "Jump"
    pub label: String,
    /// The input this is bound to; Action::count while it has none.
    pub action: Action,
    /// What "Reset to defaults" restores. Leave it at Action::count to take
    /// the action the binding had when it was given to set_bindings().
    pub fallback: Action,
    /// shown, but cannot be changed
    pub locked: bool,
}

impl Default for KeyBinding {
    fn default() -> Self {
        Self {
            id: 0,
            label: String::new(),
            action: Action::Count,
            fallback: Action::Count,
            locked: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BindConflict {
    /// the row that had the button takes this row's old one; both flash
    #[default]
    Swap,
    /// the press is refused and the row keeps listening
    Refuse,
    /// two rows may share a button
    Allow,
}

impl BindConflict {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Swap, Self::Refuse, Self::Allow];
}

#[derive(Clone)]
pub struct KeyBinderStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    /// between rows
    pub gap: f32,
    /// inside a row, left and right
    pub padding: f32,
    /// between the panel and the rows (panel = true)
    pub panel_padding: f32,
    /// the controller glyph of a binding
    pub glyph_size: f32,
    pub label_size: f32,
    /// "Press a button..." and "Not set"
    pub hint_size: f32,
    pub highlight: HighlightStyle,
    /// a themed panel behind the rows
    pub panel: bool,
    /// hairlines between rows
    pub dividers: bool,
    /// rows without a panel sit on the page
    pub on_page: bool,
    /// a last row that restores every fallback
    pub reset_row: bool,
    pub reset_label: String,
    pub listening_text: String,
    pub unbound_text: String,
    /// action bits a row accepts
    pub allowed: u32,
    pub conflict: BindConflict,
    /// a row stops listening after this long
    pub listen_seconds: f32,
    /// back ends listening; false: back can be bound
    pub cancel_with_back: bool,
    /// mirror the player's setting: which glyph confirm shows
    pub swap_confirm: bool,
    /// past the last row comes the first
    pub wrap: bool,
    /// edges that hand the focus back
    pub exits: EdgeExits,
}

impl Default for KeyBinderStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 60.0,
            gap: 4.0,
            padding: 22.0,
            panel_padding: 12.0,
            glyph_size: 38.0,
            label_size: 25.0,
            hint_size: 20.0,
            highlight: HighlightStyle::default(),
            panel: false,
            dividers: true,
            on_page: false,
            reset_row: true,
            reset_label: "Reset to defaults".to_string(),
            listening_text: "Press a button...".to_string(),
            unbound_text: "Not set".to_string(),
            allowed: KeyBinderStyle::DEFAULT_ALLOWED,
            conflict: BindConflict::Swap,
            listen_seconds: 4.0,
            cancel_with_back: true,
            swap_confirm: false,
            wrap: false,
            exits: EdgeExits::default(),
        }
    }
}

impl KeyBinderStyle {
    /// The inputs a row may be bound to: the face buttons, the D-pad and the
    /// stick clicks. The shoulder buttons, the triggers, Options and the
    /// touchpad are left to the application.
    pub const DEFAULT_ALLOWED: u32 = action_bit(Action::Confirm)
        | action_bit(Action::Back)
        | action_bit(Action::North)
        | action_bit(Action::West)
        | action_bit(Action::Up)
        | action_bit(Action::Down)
        | action_bit(Action::Left)
        | action_bit(Action::Right)
        | action_bit(Action::L3)
        | action_bit(Action::R3);
}

/// Controller remapping: a list of actions, each with the button it is bound
/// to. Confirm on a row makes it listen: it pulses, counts down and takes the
/// next button the player presses.
///
///   ui::KeyBinder binder;
///   binder.style.theme = theme;
///   binder.set_bindings({{kJump, "Jump", Action::confirm},
///                        {kDodge, "Dodge", Action::back},
///                        {kMap, "Open the map", Action::north}});
///   binder.set_bounds({1200, 300, 520, 400});
///   ...
///   // While binder.listening() give it every input: it is waiting for one.
///   if (binder.handle(input, feedback) == ui::Event::changed)
///       save(binder.changed_id(), binder.action_of(binder.changed_id()));
///   binder.update(dt);
///   binder.draw(canvas);
#[derive(Clone)]
pub struct KeyBinder {
    pub style: KeyBinderStyle,
    rows: Vec<KeyBinding>,
    /// one per row
    flashes: Vec<Pulse>,
    bounds: Rect,
    focus: i32,
    listening: i32,
    listen_time: f32,
    changed_id: i32,
    active: bool,
    exit: Direction,
    clock: f32,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    listen_amount: Spring,
    press: Pulse,
    /// the listening row refused a button
    shake: Pulse,
}

impl Default for KeyBinder {
    fn default() -> Self {
        Self {
            style: KeyBinderStyle::default(),
            rows: Vec::new(),
            flashes: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 520.0, 400.0),
            focus: 0,
            listening: -1,
            listen_time: 0.0,
            changed_id: 0,
            active: true,
            exit: Direction::None,
            clock: 0.0,
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            listen_amount: Spring::default(),
            press: Pulse::default(),
            shake: Pulse::default(),
        }
    }
}

impl KeyBinder {
    /// changed_id() after "Reset to defaults".
    pub const RESET_ID: i32 = -1;

    pub fn set_bindings(&mut self, bindings: Vec<KeyBinding>) {
        self.rows = bindings;
        for row in &mut self.rows {
            if row.fallback == Action::Count {
                row.fallback = row.action;
            }
        }
        self.flashes = vec![Pulse::default(); self.rows.len()];
        self.listening = -1;
        self.focus = self.focus.max(0).min((self.count() - 1).max(0));
        self.retarget(true);
    }

    pub fn bindings(&self) -> &[KeyBinding] {
        &self.rows
    }

    /// The action a binding has now; Action::count for an unknown id.
    pub fn action_of(&self, id: i32) -> Action {
        for row in &self.rows {
            if row.id == id {
                return row.action;
            }
        }
        Action::Count
    }

    /// Silent. False for an unknown id.
    pub fn set_action(&mut self, id: i32, action: Action) -> bool {
        for row in &mut self.rows {
            if row.id == id {
                row.action = action;
                return true;
            }
        }
        false
    }

    /// Puts every binding back to its fallback, silently. True if any changed.
    pub fn restore_defaults(&mut self) -> bool {
        let mut changed = false;
        {
            let mut i: usize = 0;
            while i < self.rows.len() {
                'next1: {
                    if self.rows[i].action == self.rows[i].fallback {
                        break 'next1;
                    }
                    self.rows[i].action = self.rows[i].fallback;
                    self.flash(i as i32);
                    changed = true;
                }
                i += 1;
            }
        }
        changed
    }

    pub fn is_default(&self) -> bool {
        for row in &self.rows {
            if row.action != row.fallback {
                return false;
            }
        }
        true
    }

    /// The row under the focus; the reset row is bindings().size().
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.count() == 0 {
            return;
        }
        self.focus = index.max(0).min(self.count() - 1);
        self.retarget(snap);
    }

    /// True while a row waits for a button.
    pub fn listening(&self) -> bool {
        self.listening >= 0
    }

    /// Seconds left before the listening row gives up.
    pub fn listen_left(&self) -> f32 {
        if self.listening() {
            (self.style.listen_seconds - self.listen_time).max(0.0)
        } else {
            0.0
        }
    }

    pub fn stop_listening(&mut self) {
        self.listening = -1;
    }

    /// The binding the last Event::changed was about, or kResetId.
    pub fn changed_id(&self) -> i32 {
        self.changed_id
    }

    pub fn exit(&self) -> Direction {
        self.exit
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

    pub fn preferred_height(&self) -> f32 {
        let rows = self.count() as f32;
        rows * self.style.row_height
            + (rows - 1.0).max(0.0) * self.style.gap
            + (if self.style.panel {
                2.0 * self.style.panel_padding
            } else {
                0.0
            })
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// activated: a row began to listen. changed: a binding changed (or the
    /// defaults came back). cancelled: back, or the listening ended unanswered.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let n = self.count();
        if n == 0 {
            return Event::None;
        }
        self.focus = self.focus.max(0).min(n - 1);
        if self.listening() {
            return self.listen(input, feedback);
        }
        let x = self.bounds.cx();
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let mut next = self.focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if next < 0 || next >= n {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                if !self.style.wrap || input.nav_repeat || n < 2 {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                next = if next < 0 { n - 1 } else { 0 };
            }
            self.focus = next;
            self.retarget(false);
            let along = if n > 1 {
                self.focus as f32 / (n - 1) as f32
            } else {
                0.0
            };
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
            // The rows have no use for left and right: a screen may take them.
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        if input.is_pressed(Action::Confirm) {
            let reset = self.focus >= self.rows.len() as i32;
            if reset {
                if !self.restore_defaults() {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                self.changed_id = KeyBinder::RESET_ID;
                self.press.trigger(1.0);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    0.94,
                    1.0,
                );
                return Event::Changed;
            }
            if self.rows[self.focus as usize].locked {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.listening = self.focus;
            self.listen_time = 0.0;
            self.press.trigger(1.0);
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
        self.clock += dt;
        if self.listening() {
            self.listen_time += dt;
            // handle() ends an unanswered wait with its cue. If the screen
            // stopped calling it, the row must not listen for ever.
            if self.listen_time > self.style.listen_seconds + 0.5 {
                self.listening = -1;
            }
        }
        for pulse in &mut self.flashes {
            pulse.update(dt, 4.5);
        }
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.listen_amount.target = if self.listening() { 1.0 } else { 0.0 };
        self.listen_amount.update(dt, 16.0);
        self.press.update(dt, 10.0);
        self.shake.update(dt, 8.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let n = self.count();
        if n == 0 {
            return;
        }
        let in_ = self.inner();
        let still = self.style.base.reduced_motion;
        let scroll = self.scroll.offset();
        let content = self.row_top(n - 1) + self.style.row_height;
        let overflow = content > in_.h + 0.5;
        let on_page = !self.style.panel && self.style.on_page;
        let base_ink = if on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let base_quiet = if on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let lit = Color::new(theme.accent.r, theme.accent.g, theme.accent.b, 1.0);
        let listen = clamp01(self.listen_amount.value);
        let active = self.active_amount.value;
        let rows = self.rows.len() as i32;
        list.push_clip(Rect::new(
            in_.x - 12.0,
            in_.y - 10.0,
            in_.w + 24.0,
            in_.h + 20.0,
        ));
        if self.style.dividers {
            {
                let mut i: i32 = 0;
                while i + 1 < n {
                    let row = self.row_rect(i);
                    list.rounded_rect(
                        Rect::new(
                            row.x + self.style.padding,
                            row.y + row.h + self.style.gap * 0.5 - 0.75,
                            row.w - 2.0 * self.style.padding,
                            1.5,
                        ),
                        0.0,
                        base_quiet.with_alpha(0.22),
                    );
                    i += 1;
                }
            }
        }
        // The highlight steps back while a row listens: that row has a look of
        // its own, and two frames around one row would argue.
        let mut look = self.style.highlight;
        look.grow -= 2.0 * self.press.value;
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
        self.highlight.draw(
            canvas,
            &self.style.base,
            look,
            (0.35 + 0.65 * active) * (1.0 - listen),
        );
        list.pop_transform();
        for i in 0..n {
            let mut row = self.row_rect(i);
            if row.y > in_.y + in_.h || row.y + row.h < in_.y {
                continue;
            }
            let hears = i == self.listening;
            if hears && !still {
                row.x += shake(self.shake.value, canvas.time, 9.0, 9.0);
            }
            let radius = paint.control_radius(row);
            let cy = row.cy();
            let focus = self
                .highlight
                .coverage(Rect::new(0.0, self.row_top(i), in_.w, row.h))
                * active
                * (1.0 - listen);
            let ink = Highlight::text_color_resting(&self.style.base, look, focus, base_ink);
            let quiet = Highlight::text_color_resting(&self.style.base, look, focus, base_quiet);
            let flashed = if i < rows {
                clamp01(self.flashes[i as usize].value)
            } else {
                0.0
            };
            if flashed > 0.01 {
                paint.fill(row, radius, lit.with_alpha(0.4 * flashed));
            }
            let left = row.x + self.style.padding;
            let mut right = row.x + row.w - self.style.padding;
            if i >= rows {
                // The reset row is dimmed while there is nothing to restore.
                let strength = if self.is_default() { 0.5 } else { 1.0 };
                draw_reset(list, right - 14.0, cy, 13.0, quiet.with_alpha(strength));
                right -= 44.0;
                paint.label(
                    &fit_label(
                        &paint,
                        &self.style.reset_label,
                        self.style.label_size,
                        right - left,
                    ),
                    left,
                    cy + self.style.label_size * 0.35,
                    self.style.label_size,
                    ink.with_alpha(strength),
                    Align::Left,
                );
                continue;
            }
            let binding = &self.rows[i as usize];
            if hears && listen > 0.01 {
                // The listening row: a plate and an outline that pulse, a ring
                // that empties as the time runs out, and what to do.
                let pulse = if still { 0.5 } else { breathe(self.clock, 1.0) };
                paint.fill(row, radius, lit.with_alpha((0.12 + 0.12 * pulse) * listen));
                paint.stroke(
                    row,
                    radius,
                    theme.border.max(2.0),
                    lit.with_alpha((0.55 + 0.45 * pulse) * listen),
                );
                let cx = right - RING;
                let left_time = self.listen_left();
                let share = if self.style.listen_seconds > 0.0 {
                    clamp01(left_time / self.style.listen_seconds)
                } else {
                    0.0
                };
                list.push_opacity(listen);
                list.ring(cx, cy, RING, 3.5, base_quiet.with_alpha(0.25));
                if share > 0.005 {
                    list.arc(cx, cy, RING, 3.5, 0.0, TWO_PI * share, lit, true);
                }
                let number = format!("{}", left_time.ceil() as i32);
                paint.label(&number, cx, cy + 16.0 * 0.35, 16.0, base_ink, Align::Center);
                right -= 2.0 * RING + 14.0;
                let label_room =
                    paint.label_width(&binding.label, self.style.label_size) + self.style.padding;
                let room = right - left - label_room;
                if room > 60.0 {
                    paint.body(
                        &fit_body(
                            &paint,
                            &self.style.listening_text,
                            self.style.hint_size,
                            room,
                        ),
                        right,
                        cy + self.style.hint_size * 0.35,
                        self.style.hint_size,
                        base_quiet,
                        Align::Right,
                    );
                }
                list.pop_opacity();
                paint.label(
                    &fit_label(&paint, &binding.label, self.style.label_size, right - left),
                    left,
                    cy + self.style.label_size * 0.35,
                    self.style.label_size,
                    base_ink,
                    Align::Left,
                );
                continue;
            }
            list.push_opacity(if binding.locked { 0.45 } else { 1.0 });
            if binding.action == Action::Count {
                right -= paint.body(
                    &self.style.unbound_text,
                    right,
                    cy + self.style.hint_size * 0.35,
                    self.style.hint_size,
                    quiet,
                    Align::Right,
                );
            } else {
                // A binding that just changed pops, so the eye finds what moved.
                let width = action_glyph_width(
                    binding.action,
                    self.style.glyph_size,
                    self.style.swap_confirm,
                );
                list.push_transform(
                    if still { 1.0 } else { 1.0 + 0.22 * flashed },
                    right - width * 0.5,
                    cy,
                    0.0,
                    0.0,
                );
                draw_action_glyph(
                    canvas,
                    theme,
                    binding.action,
                    right - width,
                    cy,
                    self.style.glyph_size,
                    self.style.swap_confirm,
                );
                list.pop_transform();
                right -= width;
            }
            right -= 18.0;
            paint.label(
                &fit_label(&paint, &binding.label, self.style.label_size, right - left),
                left,
                cy + self.style.label_size * 0.35,
                self.style.label_size,
                ink,
                Align::Left,
            );
            list.pop_opacity();
        }
        list.pop_clip();
        if overflow {
            let track = in_.h - 16.0;
            let size = (track * in_.h / content).max(36.0);
            let at = scroll / (content - in_.h).max(1.0);
            let x = in_.x + in_.w + 8.0;
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0, 4.0, track),
                2.0,
                base_quiet.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                base_quiet.with_alpha(0.7),
            );
        }
    }

    pub fn row_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y + self.row_top(index) - self.scroll.offset(),
            in_.w,
            self.style.row_height,
        )
    }

    fn count(&self) -> i32 {
        self.rows.len() as i32
            + (if self.style.reset_row && !self.rows.is_empty() {
                1
            } else {
                0
            })
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        }
    }

    fn row_top(&self, index: i32) -> f32 {
        index as f32 * (self.style.row_height + self.style.gap)
    }

    fn retarget(&mut self, snap: bool) {
        let n = self.count();
        if n == 0 {
            return;
        }
        self.focus = self.focus.max(0).min(n - 1);
        let in_ = self.inner();
        let top = self.row_top(self.focus);
        self.scroll.reveal(
            top,
            top + self.style.row_height,
            in_.h,
            self.style.row_height * 0.5,
            self.row_top(n - 1) + self.style.row_height,
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
        }
        // The highlight lives in content space: scrolling must not make it lag.
        let target = Rect::new(0.0, top, in_.w, self.style.row_height);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn flash(&mut self, index: i32) {
        if index >= 0 && index < self.flashes.len() as i32 {
            self.flashes[index as usize].trigger(1.0);
        }
    }

    fn listen(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        let timed_out = self.listen_time >= self.style.listen_seconds;
        if timed_out || self.style.cancel_with_back && input.is_pressed(Action::Back) {
            self.listening = -1;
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
        let mut captured = Action::Count;
        let bits = input.pressed & self.style.allowed;
        for action in 0..Action::Count as u32 {
            if bits & 1 << action != 0 {
                captured = Action::ALL[action as usize];
                break;
            }
        }
        // A D-pad press arrives as an action bit; a scripted input may carry the
        // direction alone. The stick is not the D-pad, and a repeat is not a press.
        if captured == Action::Count
            && input.nav != Direction::None
            && !input.nav_repeat
            && !input.nav_from_stick
        {
            let direction = action_for(input.nav);
            if self.style.allowed & action_bit(direction) != 0 {
                captured = direction;
            }
        }
        if captured == Action::Count {
            // A button the application keeps for itself.
            if input.pressed != 0 {
                return refuse(feedback, &self.style.base, input, &mut self.shake, x);
            }
            return Event::None;
        }
        let at = self.listening as usize;
        if self.rows[at].action != captured {
            let mut other: i32 = -1;
            for i in 0..self.rows.len() {
                if i as i32 != self.listening && self.rows[i].action == captured {
                    other = i as i32;
                }
            }
            if other >= 0 && self.style.conflict != BindConflict::Allow {
                if self.style.conflict == BindConflict::Refuse || self.rows[other as usize].locked {
                    // The row that has the button answers for it.
                    self.flash(other);
                    return refuse(feedback, &self.style.base, input, &mut self.shake, x);
                }
                self.rows[other as usize].action = self.rows[at].action;
                self.flash(other);
            }
            self.rows[at].action = captured;
        }
        self.flash(self.listening);
        self.changed_id = self.rows[at].id;
        self.listening = -1;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
        }
        Event::Changed
    }
}

const TWO_PI: f32 = TAU;
/// radius of the countdown ring
const RING: f32 = 17.0;
fn action_for(direction: Direction) -> Action {
    match direction {
        Direction::Up => Action::Up,
        Direction::Down => Action::Down,
        Direction::Left => Action::Left,
        Direction::Right => Action::Right,
        _ => Action::Count,
    }
}

/// "Put it back": most of a circle and an arrow head on its end.
fn draw_reset(list: &DrawList, cx: f32, cy: f32, r: f32, ink: Color) {
    const START: f32 = 0.9;
    const SWEEP: f32 = 4.5;
    let pen = (r * 0.24).max(2.5);
    list.arc(cx, cy, r, pen, START, SWEEP, ink, false);
    let end = START + SWEEP;
    let mid = r - pen * 0.5;
    let ex = cx + mid * end.sin();
    let ey = cy - mid * end.cos();
    let head = pen * 3.6;
    // The tangent of a clockwise arc at angle `end` points at `end` + 90 degrees.
    list.triangle(
        Rect::new(ex - head * 0.5, ey - head * 0.5, head, head),
        ink,
        0.0,
        end + core::f32::consts::FRAC_PI_2,
    );
}
