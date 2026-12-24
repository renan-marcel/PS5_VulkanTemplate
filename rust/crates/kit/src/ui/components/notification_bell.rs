// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: NotificationBell, the status-bar indicator of unread notifications.
//!
//! A bell on a button with a count on its corner. The count pops when it
//! changes and the bell swings for a moment when something arrives, so a
//! notification the player did not look at still leaves a trace. Confirm
//! reports Event::activated: the screen opens its NotificationCenter.

use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Spring, clamp01, ping};
use crate::gfx::draw_list::{Color, Rect};
use crate::math::Math;
use crate::ui::components::badge::Badge;
use crate::ui::components::button::{ButtonRole, IconButtonShape, draw_button_face};
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue};
use crate::ui::components::progress::Status;
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Look;
use core::f32::consts::TAU;

/// A bell drawn from shapes inside `box` (a square), in one colour. swing
/// turns it about its top (radians, clockwise); waves (0..1) is the opacity of
/// the two sound lines beside it.
pub fn draw_bell(canvas: &Canvas<'_>, box_: Rect, ink: Color, swing: f32, waves: f32) {
    let list = canvas.list;
    let s = box_.w.min(box_.h);
    if s <= 0.0 {
        return;
    }
    let cx = box_.cx();
    let cy = box_.cy();
    // The kit turns rounded rectangles about their own centre only, so the
    // bell swings by moving each part's centre around the hook it hangs from.
    let pivot_y = -0.42 * s;
    let sine = swing.sin();
    let cosine = swing.cos();
    let turned = |x: f32, y: f32, out_x: &mut f32, out_y: &mut f32| {
        let dy = y - pivot_y;
        *out_x = cx + x * cosine - dy * sine;
        *out_y = cy + pivot_y + x * sine + dy * cosine;
    };
    let disc = |x: f32, y: f32, radius: f32| {
        let (mut px, mut py) = (0.0, 0.0);
        turned(x, y, &mut px, &mut py);
        list.circle(px, py, radius, ink);
    };
    let plate = |x: f32, y: f32, w: f32, h: f32, radius: f32| {
        let (mut px, mut py) = (0.0, 0.0);
        turned(x, y, &mut px, &mut py);
        list.rotated_rect(
            Rect::new(px - w * 0.5, py - h * 0.5, w, h),
            radius,
            swing,
            ink,
        );
    };
    disc(0.0, -0.36 * s, 0.06 * s); // the hook
    disc(0.0, -0.08 * s, 0.25 * s); // the dome
    plate(0.0, 0.06 * s, 0.5 * s, 0.28 * s, 0.02 * s); // the skirt
    plate(0.0, 0.215 * s, 0.74 * s, 0.11 * s, 0.055 * s); // the rim
    disc(-0.11 * sine * s, 0.36 * s, 0.085 * s); // the clapper lags behind
    if waves > 0.01 {
        let line = ink.with_alpha(ink.a * clamp01(waves));
        let pen = (0.055 * s).max(2.0);
        // Angles run clockwise from 12 o'clock: three and nine o'clock.
        for side in 0_i32..2 {
            let at = if side == 0 {
                core::f32::consts::FRAC_PI_2
            } else {
                4.7124
            };
            list.arc(cx, cy - 0.04 * s, 0.6 * s, pen, at - 0.36, 0.72, line, true);
            list.arc(
                cx,
                cy - 0.04 * s,
                0.74 * s,
                pen,
                at - 0.3,
                0.6,
                line.with_alpha(line.a * 0.55),
                true,
            );
        }
    }
}

#[derive(Clone, Copy)]
pub struct NotificationBellStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub role: ButtonRole,
    pub shape: IconButtonShape,
    /// 0: the smaller side of the bounds
    pub size: f32,
    /// the bell, as a share of the size
    pub icon_scale: f32,
    /// a ghost bell sits on the page, not on a panel
    pub on_page: bool,
    pub badge_kind: Status,
    pub badge_height: f32,
    pub badge_text: f32,
    /// above it the badge shows "99+"
    pub badge_max: i32,
    /// a rim around the badge in the surface colour
    pub badge_cutout: f32,
    /// set_count() with a higher count rings by itself
    pub ring_on_increase: bool,
    /// how long the bell swings
    pub ring_seconds: f32,
    /// the widest angle, in radians
    pub swing: f32,
    /// swings per second
    pub swing_hz: f32,
    /// sound lines beside the bell while it rings
    pub waves: bool,
    /// how far a press shrinks it (0 for none)
    pub press_scale: f32,
    /// strength of the pulse on activation
    pub rumble: f32,
}

impl Default for NotificationBellStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            role: ButtonRole::Secondary,
            shape: IconButtonShape::Round,
            size: 0.0,
            icon_scale: 0.52,
            on_page: true,
            badge_kind: Status::Danger,
            badge_height: 26.0,
            badge_text: 16.0,
            badge_max: 99,
            badge_cutout: 2.0,
            ring_on_increase: true,
            ring_seconds: 0.9,
            swing: 0.42,
            swing_hz: 3.4,
            waves: true,
            press_scale: 0.05,
            rumble: 0.3,
        }
    }
}

/// The indicator.
///
///   ui::NotificationBell bell;
///   bell.style.theme = theme;
///   bell.set_bounds({1760, 60, 64, 64});
///   bell.set_count(center.unread());        // pops, and rings when it grew
///   bell.set_active(focus == Focus::bell);
///   ...
///   if (bell.active() && bell.handle(input, feedback) == ui::Event::activated) open_center();
///   bell.update(dt);
///   bell.draw(canvas);
#[derive(Clone)]
pub struct NotificationBell {
    pub style: NotificationBellStyle,
    bounds: Rect,
    active: bool,
    /// seconds since the last ring
    ring: f32,
    focus: Spring,
    press: Pulse,
    badge: Badge,
}

impl Default for NotificationBell {
    fn default() -> Self {
        Self {
            style: NotificationBellStyle::default(),
            bounds: Rect::new(0.0, 0.0, 64.0, 64.0),
            active: false,
            ring: 1000.0,
            focus: Spring::default(),
            press: Pulse::default(),
            badge: Badge::default(),
        }
    }
}

impl NotificationBell {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The square the button is drawn in.
    pub fn rect(&self) -> Rect {
        let size = if self.style.size > 0.0 {
            self.style.size
        } else {
            self.bounds.w.min(self.bounds.h)
        };
        Rect::new(
            self.bounds.cx() - size * 0.5,
            self.bounds.cy() - size * 0.5,
            size,
            size,
        )
    }

    /// The unread count; 0 hides the badge.
    pub fn set_count(&mut self, count: i32) {
        self.sync();
        let before = self.badge.count();
        self.badge.set_count(count);
        if self.style.ring_on_increase && self.badge.count() > before {
            self.ring();
        }
    }

    pub fn count(&self) -> i32 {
        self.badge.count()
    }

    /// Swings the bell: something arrived.
    pub fn ring(&mut self) {
        self.ring = 0.0;
    }

    pub fn ringing(&self) -> bool {
        self.ring < self.style.ring_seconds
    }

    /// Whether it has the screen's focus (the ring eases in and out).
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Confirm returns Event::activated; everything else is the screen's.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !input.is_pressed(Action::Confirm) {
            return Event::None;
        }
        self.press.trigger(1.0);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 && self.style.rumble > 0.0 {
            feedback.rumble(self.style.rumble * self.style.base.sounds.rumble, 0.04);
        }
        Event::Activated
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, self.style.base.omega().max(18.0));
        self.press.update(dt, 9.0);
        self.ring = (self.ring + dt).min(1000.0);
        self.badge.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let r = self.rect();
        let press = clamp01(self.press.value);
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            1.0 - self.style.press_scale * press
        };
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        let look = Look {
            focus: clamp01(self.focus.value),
            press,
            ..Look::default()
        };
        let face = draw_button_face(
            canvas,
            theme,
            r,
            self.style.role,
            look,
            self.radius(),
            self.style.on_page,
        );
        // The swing dies away like a struck bell: widest at once, still at the end.
        let span = self.style.ring_seconds.max(0.01);
        let t = clamp01(self.ring / span);
        let fade = (1.0 - t) * (1.0 - t);
        let rings = self.ring < span;
        let angle = if rings && !self.style.base.reduced_motion {
            self.style.swing * fade * (self.ring * self.style.swing_hz * TWO_PI).sin()
        } else {
            0.0
        };
        let waves = if rings && self.style.waves {
            ping(t) * 0.8
        } else {
            0.0
        };
        let size = r.w * self.style.icon_scale;
        draw_bell(
            canvas,
            Rect::new(
                face.content.cx() - size * 0.5,
                face.content.cy() - size * 0.5,
                size,
                size,
            ),
            face.ink,
            angle,
            waves,
        );
        list.pop_transform();
        self.badge.draw(canvas);
    }

    fn sync(&mut self) {
        let r = self.rect();

        self.badge.style.base.theme = self.style.base.theme;
        self.badge.style.base.reduced_motion = self.style.base.reduced_motion;
        self.badge.style.kind = self.style.badge_kind;
        self.badge.style.height = self.style.badge_height;
        self.badge.style.text_size = self.style.badge_text;
        self.badge.style.max_count = self.style.badge_max;
        self.badge.style.cutout = self.style.badge_cutout;
        self.badge.style.padding = 7.0;
        // On a circle the badge sits on the rim at half past one; on a box, on
        // its corner.
        let circle = self.radius() >= r.w * 0.5 - 0.5;
        let cx = if circle {
            r.cx() + r.w * 0.354
        } else {
            r.x + r.w - 2.0
        };
        let cy = if circle {
            r.cy() - r.w * 0.354
        } else {
            r.y + 2.0
        };
        self.badge.set_bounds(Rect::new(
            cx - 40.0,
            cy - self.style.badge_height * 0.5,
            80.0,
            self.style.badge_height,
        ));
    }

    fn radius(&self) -> f32 {
        bell_radius(&self.style.base.theme, self.style.shape, self.rect().w)
    }
}

const TWO_PI: f32 = TAU;
/// The corner a bell button of this shape gets (negative: the theme's own).
fn bell_radius(theme: &Theme, shape: IconButtonShape, size: f32) -> f32 {
    if shape == IconButtonShape::Square {
        return -1.0;
    }
    if theme.corner == Corner::Chamfer {
        return size * 0.29;
    } // an octagon: a full cut would leave a diamond
    // Bevels, notches and pen strokes have no circle: they keep their corners.
    if theme.corner == Corner::Pixel
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
    {
        return -1.0;
    }
    size * 0.5
}
