// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ToastStack, timed notifications that never take the focus.

use crate::core::tween::{Bounce, Spring, clamp01, cubic_in};
use crate::gfx::draw_list::{Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_label, play_cue};
use crate::ui::components::overlay::{
    StatusKind, draw_overlay_panel, draw_status_icon, status_color, wrap_body,
};
use crate::ui::feedback::Feedback;
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToastAnchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl ToastAnchor {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];
}

#[derive(Clone, Copy)]
pub struct ToastStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub anchor: ToastAnchor,
    pub width: f32,
    /// from the edges of the bounds
    pub margin: f32,
    /// between toasts
    pub gap: f32,
    /// inside a toast
    pub padding: f32,
    /// 0 for no icon
    pub icon_size: f32,
    pub title_size: f32,
    pub body_size: f32,
    /// the body wraps to this many lines; 0 hides bodies
    pub body_lines: i32,
    /// a thin bar showing the time left
    pub progress: bool,
    /// its thickness
    pub progress_height: f32,
    /// the blurred screen behind (needs canvas.glass)
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// more than this wait their turn
    pub max_visible: i32,
    /// seconds on screen when push() names none
    pub duration: f32,
    /// success chimes a little higher, danger lower
    pub pitch_by_kind: bool,
}

impl Default for ToastStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            anchor: ToastAnchor::TopRight,
            width: 520.0,
            margin: 48.0,
            gap: 14.0,
            padding: 20.0,
            icon_size: 40.0,
            title_size: 24.0,
            body_size: 20.0,
            body_lines: 2,
            progress: true,
            progress_height: 4.0,
            frosted: false,
            frost: 0.6,
            max_visible: 3,
            duration: 4.0,
            pitch_by_kind: true,
        }
    }
}

#[derive(Clone)]
pub struct ToastStackToast {
    pub id: i32,
    pub kind: StatusKind,
    pub title: String,
    pub body: String,
    /// negative: stays
    pub seconds: f32,
    pub left: f32,
    pub leaving: bool,
    /// 0 off screen .. 1 in place
    pub enter: Bounce,
    /// 0 in place .. 1 gone
    pub leave: Spring,
    /// share of its room it still takes
    pub slot: Bounce,
}

impl Default for ToastStackToast {
    fn default() -> Self {
        Self {
            id: 0,
            kind: StatusKind::Info,
            title: String::new(),
            body: String::new(),
            seconds: 0.0,
            left: 0.0,
            leaving: false,
            enter: Bounce::default(),
            leave: Spring::default(),
            slot: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        }
    }
}

/// A stack of notifications in a corner. They slide in, wait, slide out, and
/// the ones behind close the gap with a spring. They take no input: there is
/// no handle(). update() needs the feedback because a toast sounds when it
/// appears, which for a queued one is later than push().
///
///   ui::ToastStack toasts;
///   toasts.style.theme = theme;
///   toasts.push(ui::StatusKind::success, "Saved", "Slot 2, Lantern Pass");
///   ...
///   toasts.update(dt, feedback);
///   toasts.draw(canvas); // after everything else
#[derive(Clone)]
pub struct ToastStack {
    pub style: ToastStyle,
    bounds: Rect,
    shown: Vec<ToastStackToast>,
    queue: Vec<ToastStackToast>,
    next_id: i32,
}

impl Default for ToastStack {
    fn default() -> Self {
        Self {
            style: ToastStyle::default(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            shown: Vec::new(),
            queue: Vec::new(),
            next_id: 1,
        }
    }
}

impl ToastStack {
    /// The screen the stack is anchored in: the whole canvas by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Queues a toast and returns its id. seconds 0 uses style.duration; a
    /// negative value keeps it until dismiss().
    pub fn push(&mut self, kind: StatusKind, title: String, body: String, seconds: f32) -> i32 {
        let toast = ToastStackToast {
            id: {
                let before = self.next_id;
                self.next_id += 1;
                before
            },
            kind,
            title,
            body,
            seconds,
            ..ToastStackToast::default()
        };
        self.queue.push(toast);
        self.queue[self.queue.len() - 1].id
    }

    /// Sends one toast away now (or drops it from the queue).
    pub fn dismiss(&mut self, id: i32) {
        for toast in &mut self.shown {
            if toast.id == id {
                toast.leaving = true;
            }
        }
        self.queue.retain(|toast| toast.id != id);
    }

    /// Sends every toast away and empties the queue; `now` skips the exits.
    pub fn clear(&mut self, now: bool) {
        self.queue.clear();
        if now {
            self.shown.clear();
        }
        for toast in &mut self.shown {
            toast.leaving = true;
        }
    }

    /// Toasts on screen and not leaving, and toasts still waiting.
    pub fn visible_count(&self) -> i32 {
        let mut count: i32 = 0;
        for toast in &self.shown {
            count += if toast.leaving { 0 } else { 1 };
        }
        count
    }

    pub fn queued_count(&self) -> i32 {
        self.queue.len() as i32
    }

    pub fn empty(&self) -> bool {
        self.shown.is_empty() && self.queue.is_empty()
    }

    /// Time left of a toast on screen, 0..1; -1 when it is not on screen.
    pub fn remaining(&self, id: i32) -> f32 {
        for toast in &self.shown {
            if toast.id != id {
                continue;
            }
            return if toast.seconds > 0.0 {
                clamp01(toast.left / toast.seconds)
            } else {
                1.0
            };
        }
        -1.0
    }

    pub fn update(&mut self, dt: f32, feedback: &mut Feedback) {
        let omega = self.style.base.omega();
        // A toast may overshoot its place a little, never wobble for long.
        let damping = self.style.base.damping().max(0.62);
        for toast in &mut self.shown {
            toast.enter.target = 1.0;
            toast.enter.update(dt, omega, damping);
            if !toast.leaving && toast.seconds >= 0.0 {
                toast.left -= dt;
                toast.leaving = toast.left <= 0.0;
            }
            if toast.leaving {
                toast.leave.target = 1.0;
                toast.leave.update(dt, omega * 1.5);
                // Its room closes once it is mostly gone, so the others do not
                // slide under a toast that is still readable.
                if toast.leave.value > 0.6 {
                    toast.slot.target = 0.0;
                }
            }
            toast.slot.update(dt, omega, damping);
        }
        self.shown.retain(|toast| {
            !(toast.leaving
                && toast.leave.value > 0.99
                && toast.slot.target == 0.0
                && toast.slot.value.abs() < 0.004
                && toast.slot.velocity.abs() < 0.05)
        });
        let room = self.style.max_visible.max(1);
        while !self.queue.is_empty() && self.visible_count() < room {
            let mut toast = core::mem::take(&mut self.queue[0]);
            self.queue.remove(0);
            if toast.seconds == 0.0 {
                toast.seconds = self.style.duration;
            }
            toast.left = toast.seconds;
            toast.enter.snap(0.0);
            toast.leave.snap(0.0);
            toast.slot.snap(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.notify,
                self.anchor_x(),
                if self.style.pitch_by_kind {
                    pitch_for(toast.kind)
                } else {
                    1.0
                },
                1.0,
            );
            self.shown.push(toast);
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.shown.is_empty() {
            return;
        }
        let list = canvas.list;
        let top = on_top(self.style.anchor);
        let where_ = side(self.style.anchor);
        let still = self.style.base.reduced_motion;
        let x = self.anchor_x() - self.style.width * 0.5;
        // The stack is laid out here, from each toast's share of its room: a
        // leaving toast gives its room up with a spring and the rest follow.
        let mut cursor: f32 = 0.0;
        for toast in &self.shown {
            let h = self.height(canvas, toast);
            let y = if top {
                self.bounds.y + self.style.margin + cursor
            } else {
                self.bounds.y + self.bounds.h - self.style.margin - cursor - h
            };
            cursor += (h + self.style.gap) * toast.slot.value;
            let in_ = toast.enter.value;
            let out = clamp01(toast.leave.value);
            let opacity = clamp01(in_ * 1.6) * (1.0 - out);
            if opacity <= 0.003 {
                continue;
            }
            let mut dx: f32 = 0.0;
            let mut dy: f32 = 0.0;
            if !still {
                // Corners slide in from their side; the centre drops in (or rises).
                if where_ != 0 {
                    dx = where_ as f32
                        * ((1.0 - in_) * (self.style.width + self.style.margin)
                            + cubic_in(out) * self.style.width * 0.35);
                } else {
                    dy = (if top { -1.0 } else { 1.0 })
                        * ((1.0 - in_) * (h + self.style.margin) + cubic_in(out) * 36.0);
                }
            }
            list.push_opacity(opacity);
            list.push_transform(1.0, 0.0, 0.0, dx, dy);
            self.draw_toast(canvas, toast, Rect::new(x, y, self.style.width, h));
            list.pop_transform();
            list.pop_opacity();
        }
    }

    fn height(&self, canvas: &Canvas<'_>, toast: &ToastStackToast) -> f32 {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.style.base.theme, 0);
        let icon = if toast.kind != StatusKind::None {
            self.style.icon_size.max(0.0)
        } else {
            0.0
        };
        let text_width = (self.style.width
            - 2.0 * self.style.padding
            - (if icon > 0.0 { icon + ICON_GAP } else { 0.0 }))
        .max(40.0);
        let mut block = self.style.title_size * TITLE_LINE;
        if !toast.body.is_empty() && self.style.body_lines > 0 {
            let lines = wrap_body(
                &paint,
                &toast.body,
                self.style.body_size,
                text_width,
                self.style.body_lines,
            )
            .len();
            block += BODY_GAP + lines as f32 * self.style.body_size * BODY_LINE;
        }
        let mut total = 2.0 * self.style.padding + icon.max(block);
        if self.style.progress && toast.seconds > 0.0 {
            total += self.style.progress_height + self.style.padding * 0.4;
        }
        total
    }

    fn draw_toast(&self, canvas: &Canvas<'_>, toast: &ToastStackToast, r: Rect) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        draw_overlay_panel(canvas, theme, r, self.style.frosted, self.style.frost, -1.0);
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let bar = self.style.progress && toast.seconds > 0.0;
        let bar_room = if bar {
            self.style.progress_height + self.style.padding * 0.4
        } else {
            0.0
        };
        let top = r.y + self.style.padding;
        let room = r.h - 2.0 * self.style.padding - bar_room;
        let icon = if toast.kind != StatusKind::None {
            self.style.icon_size.max(0.0)
        } else {
            0.0
        };
        let mut x = r.x + self.style.padding;
        if icon > 0.0 {
            draw_status_icon(
                canvas,
                theme,
                toast.kind,
                x + icon * 0.5,
                top + room * 0.5,
                icon,
            );
            x += icon + ICON_GAP;
        }
        let text_width = (r.x + r.w - self.style.padding - x).max(40.0);
        let mut body: Vec<String> = Vec::new();
        if !toast.body.is_empty() && self.style.body_lines > 0 {
            body = wrap_body(
                &paint,
                &toast.body,
                self.style.body_size,
                text_width,
                self.style.body_lines,
            );
        }
        let mut block = self.style.title_size * TITLE_LINE;
        if !body.is_empty() {
            block += BODY_GAP + body.len() as f32 * self.style.body_size * BODY_LINE;
        }
        let block_top = top + (room - block) * 0.5;
        paint.label(
            &fit_label(&paint, &toast.title, self.style.title_size, text_width),
            x,
            block_top + self.style.title_size * 0.88,
            self.style.title_size,
            theme.text,
            Align::Left,
        );
        for (i, line) in body.iter().enumerate() {
            let line_top = block_top
                + self.style.title_size * TITLE_LINE
                + BODY_GAP
                + i as f32 * self.style.body_size * BODY_LINE;
            paint.body(
                line,
                x,
                line_top + self.style.body_size * 0.9,
                self.style.body_size,
                theme.text_muted,
                Align::Left,
            );
        }
        if bar {
            let fraction = clamp01(toast.left / toast.seconds);
            let radius = if theme.corner == Corner::Round {
                self.style.progress_height * 0.5
            } else {
                0.0
            };
            let track = Rect::new(
                r.x + self.style.padding,
                r.y + r.h - self.style.padding * 0.6 - self.style.progress_height,
                r.w - 2.0 * self.style.padding,
                self.style.progress_height,
            );
            list.rounded_rect(track, radius, theme.text_muted.with_alpha(0.2));
            if fraction > 0.0 {
                list.rounded_rect(
                    Rect::new(track.x, track.y, (track.w * fraction).max(track.h), track.h),
                    radius,
                    status_color(theme, toast.kind),
                );
            }
        }
    }

    fn anchor_x(&self) -> f32 {
        let where_ = side(self.style.anchor);
        if where_ < 0 {
            return self.bounds.x + self.style.margin + self.style.width * 0.5;
        }
        if where_ > 0 {
            return self.bounds.x + self.bounds.w - self.style.margin - self.style.width * 0.5;
        }
        self.bounds.cx()
    }
}

const ICON_GAP: f32 = 16.0;
const TITLE_LINE: f32 = 1.15;
const BODY_LINE: f32 = 1.35;
const BODY_GAP: f32 = 4.0;
fn on_top(anchor: ToastAnchor) -> bool {
    anchor == ToastAnchor::TopLeft
        || anchor == ToastAnchor::TopCenter
        || anchor == ToastAnchor::TopRight
}

/// -1 left, 0 centre, 1 right.
fn side(anchor: ToastAnchor) -> i32 {
    if anchor == ToastAnchor::TopLeft || anchor == ToastAnchor::BottomLeft {
        return -1;
    }
    if anchor == ToastAnchor::TopRight || anchor == ToastAnchor::BottomRight {
        return 1;
    }
    0
}

fn pitch_for(kind: StatusKind) -> f32 {
    match kind {
        StatusKind::Success => 1.06,
        StatusKind::Warning => 0.96,
        StatusKind::Danger => 0.9,
        _ => 1.0,
    }
}
