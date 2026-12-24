// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: HoldButton, hold to confirm.
//!
//! For actions that should not happen by accident: delete, reset, quit. The
//! player keeps the button down while it fills; letting go early drains it
//! back. No dialog interrupts, and a stray press does nothing.

use crate::audio::cues::Cue;
use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::button::{
    ButtonRole, ButtonSize, button_metrics_height, button_paint, draw_button_face, glyph_style_on,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, button_width, draw_button};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::{Look, Painter};
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoldVariant {
    /// a wash sweeps across the button
    #[default]
    Fill,
    /// a ring closes around the controller glyph
    Ring,
    /// a line grows along the bottom of the button
    Underline,
}

impl HoldVariant {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Fill, Self::Ring, Self::Underline];
}

#[derive(Clone, Copy)]
pub struct HoldButtonStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub role: ButtonRole,
    pub size: ButtonSize,
    pub variant: HoldVariant,
    pub height: f32,
    pub text_size: f32,
    pub padding: f32,
    /// between the glyph and the label
    pub gap: f32,
    /// 0: from the text size
    pub glyph_size: f32,
    /// HoldVariant::ring
    pub ring_width: f32,
    /// HoldVariant::underline
    pub line_height: f32,
    /// HoldVariant::fill: how strong the sweep is over the body
    pub wash: f32,
    /// the input that is held
    pub action: Action,
    /// the glyph that stands for it (none hides it)
    pub glyph: Button,
    /// false: the glyph in the label's colour
    pub glyph_tinted: bool,
    /// how long a full hold takes
    pub hold_seconds: f32,
    /// letting go empties it this many times faster
    pub drain_speed: f32,
    /// released sooner than this, it was a tap: the hint shows
    pub tap_seconds: f32,
    /// how long the hint stays
    pub hint_seconds: f32,
    /// see PushButtonStyle
    pub on_page: bool,
    /// the stronger cue at the end of a hold
    pub complete_cue: Cue,
    /// a rising tick at each quarter of the hold
    pub ticks: bool,
    /// rumble while holding ramps between these
    pub rumble_from: f32,
    pub rumble_to: f32,
    /// the pulse when it completes
    pub rumble_done: f32,
    /// it sinks this much while held
    pub press_scale: f32,
}

impl Default for HoldButtonStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            role: ButtonRole::Danger,
            size: ButtonSize::Medium,
            variant: HoldVariant::Fill,
            height: 0.0,
            text_size: 0.0,
            padding: 0.0,
            gap: 12.0,
            glyph_size: 0.0,
            ring_width: 4.0,
            line_height: 6.0,
            wash: 0.3,
            action: Action::Confirm,
            glyph: Button::Cross,
            glyph_tinted: true,
            hold_seconds: 1.2,
            drain_speed: 3.5,
            tap_seconds: 0.22,
            hint_seconds: 1.5,
            on_page: true,
            complete_cue: Cue::Launch,
            ticks: true,
            rumble_from: 0.08,
            rumble_to: 0.55,
            rumble_done: 0.8,
            press_scale: 0.03,
        }
    }
}

/// A button that must be held.
///
///   ui::HoldButton erase;
///   erase.label = "Delete save";
///   erase.hint = "Hold to delete";
///   erase.set_bounds({96, 400, 360, 64});
///   erase.set_active(true);
///   ...
///   if (erase.handle(input, feedback) == ui::Event::activated) erase_save();
///   erase.update(dt);
///   erase.draw(canvas);
///
/// handle() must be called every frame while it has the focus: the hold is
/// read from input.is_held(), and a frame without handle() releases it.
#[derive(Clone)]
pub struct HoldButton {
    pub style: HoldButtonStyle,
    pub label: String,
    /// replaces the label for a moment after a tap
    pub hint: String,
    bounds: Rect,
    active: bool,
    disabled: bool,
    /// the action went down here and is still held
    armed: bool,
    /// handle() saw the hold this frame
    renewed: bool,
    progress: f32,
    held_for: f32,
    hint_left: f32,
    /// quarters already announced
    ticks: i32,
    focus: Spring,
    down: Spring,
    hint_amount: Spring,
    done: Pulse,
    refusal: Pulse,
}

impl Default for HoldButton {
    fn default() -> Self {
        Self {
            style: HoldButtonStyle::default(),
            label: String::new(),
            hint: "Hold".to_string(),
            bounds: Rect::new(0.0, 0.0, 360.0, 64.0),
            active: false,
            disabled: false,
            armed: false,
            renewed: false,
            progress: 0.0,
            held_for: 0.0,
            hint_left: 0.0,
            ticks: 0,
            focus: Spring::default(),
            down: Spring::default(),
            hint_amount: Spring::default(),
            done: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl HoldButton {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn rect(&self) -> Rect {
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        Rect::new(
            self.bounds.x,
            self.bounds.cy() - m.height * 0.5,
            self.bounds.w,
            m.height,
        )
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.armed = false;
        }
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// How full it is, 0..1, and whether it is being held right now.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    pub fn holding(&self) -> bool {
        self.armed
    }

    /// True while the hint is showing.
    pub fn hinting(&self) -> bool {
        self.hint_left > 0.0
    }

    /// Empties it and forgets the hold (the screen is leaving).
    pub fn reset(&mut self) {
        self.armed = false;
        self.renewed = false;
        self.progress = 0.0;
        self.held_for = 0.0;
        self.hint_left = 0.0;
        self.ticks = 0;
    }

    /// Event::activated once when a hold completes; Event::refused for a tap
    /// or a press while disabled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if input.is_pressed(self.style.action) {
            if self.disabled {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            if !self.armed {
                self.armed = true;
                self.held_for = 0.0;
                self.hint_left = 0.0;
                // A hold that restarts before it drained continues from there.
                self.ticks = (self.progress * 4.0) as i32;
            }
        }
        if !self.armed {
            return Event::None;
        }
        if !input.is_held(self.style.action) || input.focus_lost {
            self.armed = false;
            if self.held_for < self.style.tap_seconds && !input.focus_lost {
                // A tap: say what the button wants instead of doing nothing.
                self.hint_left = self.style.hint_seconds;
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            return Event::None;
        }
        self.renewed = true;
        if self.progress >= 1.0 {
            self.armed = false;
            self.renewed = false;
            self.done.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.complete_cue,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(self.style.rumble_done * self.style.base.sounds.rumble, 0.14);
            }
            return Event::Activated;
        }
        // The pad tightens as the button fills.
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(
                lerp(self.style.rumble_from, self.style.rumble_to, self.progress)
                    * self.style.base.sounds.rumble,
                0.05,
            );
        }
        let quarter = (self.progress * 4.0) as i32;
        if quarter > self.ticks {
            self.ticks = quarter;
            if self.style.ticks {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.step,
                    x,
                    0.92 + 0.1 * quarter as f32,
                    0.7,
                );
            }
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        let seconds = self.style.hold_seconds.max(0.05);
        if self.armed && self.renewed {
            self.held_for += dt;
            self.progress = (self.progress + dt / seconds).min(1.0);
        } else {
            // No handle() this frame: the focus went elsewhere, the hold is over.
            self.armed = false;
            self.progress =
                (self.progress - dt * self.style.drain_speed.max(0.1) / seconds).max(0.0);
        }
        self.renewed = false;
        self.hint_left = (self.hint_left - dt).max(0.0);
        let omega = self.style.base.omega().max(18.0);
        self.hint_amount.target = if self.hint_left > 0.0 { 1.0 } else { 0.0 };
        self.hint_amount.update(dt, omega);
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, omega);
        self.down.target = if self.armed { 1.0 } else { 0.0 };
        self.down.update(dt, self.style.base.omega().max(26.0));
        self.done.update(dt, 4.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let mut r = self.rect();
        r.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let focus = clamp01(self.focus.value);
        let down = clamp01(self.down.value);
        let done = clamp01(self.done.value);
        let p = clamp01(self.progress);
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            1.0 - self.style.press_scale * down + 0.05 * done
        };
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        let tone = button_paint(theme, self.style.role, self.style.on_page);
        // The moment it completes, light leaves the button.
        if done > 0.01 {
            let glow = if tone.fill.a > 0.5 && theme.style != SurfaceStyle::Glow {
                Color::new(tone.fill.r, tone.fill.g, tone.fill.b, 1.0)
            } else {
                tone.ink
            };
            paint.halo(
                r,
                paint.control_radius(r),
                10.0 + 22.0 * (1.0 - done),
                glow.with_alpha(0.7 * done),
            );
        }
        let look = Look {
            focus,
            press: down,
            disabled: self.disabled,
        };
        let face = draw_button_face(
            canvas,
            theme,
            r,
            self.style.role,
            look,
            -1.0,
            self.style.on_page,
        );
        let content = face.content;
        let ink = face.ink;
        let line = tone.border.max(0.0);
        let inner = content.inset(line);
        let inner_radius = (face.radius - line).max(0.0);
        let round = theme.corner == Corner::Round && theme.radius >= 2.0;
        list.push_opacity(if self.disabled { 0.4 } else { 1.0 });
        if self.style.variant == HoldVariant::Fill && p > 0.001 {
            // The sweep keeps the body's corners: it starts as wide as they need
            // and fades in, so a pill fills as a pill and nothing pokes out.
            let least = (2.0 * inner_radius).max(8.0).min(inner.w);
            let sweep = Rect::new(inner.x, inner.y, lerp(least, inner.w, p), inner.h);
            let wash = ink.with_alpha(self.style.wash * clamp01(p * 10.0));
            // A hand-drawn fill tilts by its size: one that grows would wobble.
            if theme.style == SurfaceStyle::Sketch {
                list.rounded_rect(sweep, inner_radius, wash);
            } else {
                paint.fill(sweep, inner_radius, wash);
            }
        }
        if done > 0.01 {
            paint.fill(inner, inner_radius, ink.with_alpha(0.3 * done));
        }
        // The label and, after a tap, the hint: both start where the glyph ends.
        let hinting = clamp01(self.hint_amount.value);
        let glyph_size = if self.style.glyph_size > 0.0 {
            self.style.glyph_size
        } else {
            m.text_size * 1.3
        };
        let ring = self.style.variant == HoldVariant::Ring;
        let ring_reach = if ring {
            self.style.ring_width + 4.0
        } else {
            0.0
        };
        let has_glyph = self.style.glyph != Button::None || ring;
        let glyph_w = if self.style.glyph != Button::None {
            button_width(self.style.glyph, glyph_size)
        } else if ring {
            glyph_size
        } else {
            0.0
        };
        let lead = if has_glyph {
            glyph_w + 2.0 * ring_reach
        } else {
            0.0
        };
        let lead_gap = if has_glyph { self.style.gap } else { 0.0 };
        let room = (content.w - 2.0 * m.padding - lead - lead_gap).max(0.0);
        let text = fit_label(&paint, &self.label, m.text_size, room);
        let nudge = fit_label(&paint, &self.hint, m.text_size, room);
        let text_w = lerp(
            paint.label_width(&text, m.text_size),
            paint.label_width(&nudge, m.text_size),
            hinting,
        );
        let x = content.cx() - (lead + lead_gap + text_w) * 0.5;
        let lined = self.style.variant == HoldVariant::Underline;
        let cy = content.cy()
            - (if lined {
                self.style.line_height * 0.5 + 1.0
            } else {
                0.0
            });
        if has_glyph {
            let gx = x + ring_reach;
            if self.style.glyph != Button::None {
                draw_button(
                    list,
                    canvas.fonts,
                    &glyph_style_on(&face, self.style.glyph_tinted),
                    self.style.glyph,
                    gx,
                    cy,
                    glyph_size,
                );
            } else {
                list.circle(gx + glyph_w * 0.5, cy, glyph_size * 0.14, ink);
            }
            if ring {
                let outer = glyph_w * 0.5 + ring_reach;
                let ccx = gx + glyph_w * 0.5;
                list.ring(ccx, cy, outer, self.style.ring_width, ink.with_alpha(0.25));
                if p > 0.001 {
                    list.arc(
                        ccx,
                        cy,
                        outer,
                        self.style.ring_width,
                        0.0,
                        TAU * p,
                        ink,
                        round,
                    );
                }
            }
        }
        let text_x = x + lead + lead_gap;
        let baseline = baseline_for(cy, m.text_size);
        if hinting < 0.99 {
            paint.label(
                &text,
                text_x,
                baseline,
                m.text_size,
                ink.with_alpha(1.0 - hinting),
                Align::Left,
            );
        }
        if hinting > 0.01 {
            paint.label(
                &nudge,
                text_x,
                baseline,
                m.text_size,
                ink.with_alpha(hinting),
                Align::Left,
            );
        }
        if lined {
            let margin = (face.radius * 0.75).max(14.0) + line;
            let y = content.y + content.h - line - 8.0 - self.style.line_height;
            let track = Rect::new(
                content.x + margin,
                y,
                (content.w - 2.0 * margin).max(0.0),
                self.style.line_height,
            );
            let cap = if round {
                self.style.line_height * 0.5
            } else {
                0.0
            };
            list.rounded_rect(track, cap, ink.with_alpha(0.22));
            if p > 0.001 {
                list.rounded_rect(
                    Rect::new(track.x, track.y, (track.w * p).max(2.0 * cap), track.h),
                    cap,
                    ink,
                );
            }
        }
        list.pop_opacity();
        list.pop_transform();
    }
}

fn baseline_for(cy: f32, size: f32) -> f32 {
    cy + size * 0.35
}
