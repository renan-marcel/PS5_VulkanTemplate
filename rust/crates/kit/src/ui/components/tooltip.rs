// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Tooltip, a small label bubble pointing at something.

use crate::core::tween::{Spring, clamp01, cubic_out};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle};
use crate::ui::components::overlay::{opaque_over, wrap_body};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::string::String;
use core::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TooltipPlacement {
    #[default]
    Above,
    Below,
    Left,
    Right,
}

impl TooltipPlacement {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Above, Self::Below, Self::Left, Self::Right];
}

#[derive(Clone, Copy)]
pub struct TooltipStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// preferred; flips to stay on screen
    pub placement: TooltipPlacement,
    /// between the anchor and the pointer's tip
    pub gap: f32,
    /// the pointer's length; 0 for none
    pub pointer: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    /// longer text wraps
    pub max_width: f32,
    /// kept free at the edges of the bounds
    pub screen_margin: f32,
    pub text_size: f32,
    pub max_lines: i32,
    /// a bubble in the text colour; false: a themed surface
    pub inverted: bool,
    /// seconds between show() and the bubble appearing
    pub delay: f32,
    /// it arrives from this far nearer the anchor
    pub slide: f32,
}

impl Default for TooltipStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            placement: TooltipPlacement::Above,
            gap: 8.0,
            pointer: 10.0,
            padding_x: 18.0,
            padding_y: 11.0,
            max_width: 440.0,
            screen_margin: 24.0,
            text_size: 20.0,
            max_lines: 3,
            inverted: true,
            delay: 0.0,
            slide: 10.0,
        }
    }
}

/// Where a bubble ends up: its box, the side it took and its pointer's tip.
#[derive(Clone, Copy)]
pub struct TooltipPlaced {
    pub bubble: Rect,
    pub placement: TooltipPlacement,
    pub tip_x: f32,
    pub tip_y: f32,
}

impl TooltipPlaced {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        bubble: Rect::DEFAULT,
        placement: TooltipPlacement::Above,
        tip_x: 0.0,
        tip_y: 0.0,
    };
}

impl Default for TooltipPlaced {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Default)]
pub struct TooltipBubble {
    pub anchor: Rect,
    pub text: String,
}

/// A label that explains the thing it points at. It takes no input and plays
/// no sound. Calling show() again with another anchor cross-fades to it, so
/// it can simply follow the focus.
///
///   ui::Tooltip tip;
///   tip.style.theme = theme;
///   tip.style.delay = 0.4f;
///   if (focus_changed) tip.show(focused_rect, "Opens the save menu");
///   ...
///   tip.update(dt);
///   tip.draw(canvas); // after the things it may cover
#[derive(Clone)]
pub struct Tooltip {
    pub style: TooltipStyle,
    bounds: Rect,
    now: TooltipBubble,
    /// the bubble being replaced, fading out
    before: TooltipBubble,
    shown: bool,
    wait: f32,
    amount: Spring,
    before_amount: Spring,
}

impl Default for Tooltip {
    fn default() -> Self {
        Self {
            style: TooltipStyle::default(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            now: TooltipBubble::default(),
            before: TooltipBubble::default(),
            shown: false,
            wait: 0.0,
            amount: Spring::default(),
            before_amount: Spring::default(),
        }
    }
}

impl Tooltip {
    /// The area the bubble must stay inside: the whole canvas by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Shows text at an anchor after style.delay. The same text again only
    /// moves the anchor, so it is safe to call every frame.
    pub fn show(&mut self, anchor: Rect, text: String) {
        if text == self.now.text && (self.shown || same(anchor, self.now.anchor)) {
            // The same label: follow the anchor, or come back if it was leaving.
            self.now.anchor = anchor;
            if !self.shown {
                self.wait = if self.amount.value > 0.01 {
                    0.0
                } else {
                    self.style.delay.max(0.0)
                };
            }
            self.shown = true;
            return;
        }
        // What was showing fades out where it was while the new one arrives.
        if self.amount.value > 0.01 {
            self.before = self.now.clone();
            self.before_amount.snap(self.amount.value);
        }
        self.now.anchor = anchor;
        self.now.text = text;
        self.shown = true;
        self.wait = self.style.delay.max(0.0);
        self.amount.snap(0.0);
    }

    pub fn hide(&mut self) {
        self.shown = false;
    }

    /// Asked to show (it may still be waiting for its delay).
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// Something of it is on screen.
    pub fn visible(&self) -> bool {
        self.amount.value > 0.004 || self.before_amount.value > 0.004
    }

    pub fn text(&self) -> &str {
        &self.now.text
    }

    pub fn update(&mut self, dt: f32) {
        if self.shown && self.wait > 0.0 {
            self.wait -= dt;
        }
        self.amount.target = if self.shown && self.wait <= 0.0 && !self.now.text.is_empty() {
            1.0
        } else {
            0.0
        };
        // A label must not trail behind the focus, whatever the theme's pace.
        let omega = self.style.base.omega().max(16.0);
        self.amount.update(
            dt,
            if self.amount.target > 0.5 {
                omega
            } else {
                omega * 1.6
            },
        );
        self.before_amount.target = 0.0;
        self.before_amount.update(dt, omega * 1.8);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_bubble(canvas, &self.before, self.before_amount.value, false);
        self.draw_bubble(canvas, &self.now, self.amount.value, true);
    }

    /// Where the current bubble rests. Its size follows the text: needs fonts.
    pub fn place(&self, canvas: &Canvas<'_>) -> TooltipPlaced {
        self.place_bubble(canvas, &self.now)
    }

    fn place_bubble(&self, canvas: &Canvas<'_>, bubble: &TooltipBubble) -> TooltipPlaced {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.style.base.theme, 0);
        let column = (self.style.max_width - 2.0 * self.style.padding_x).max(40.0);
        let lines = wrap_body(
            &paint,
            &bubble.text,
            self.style.text_size,
            column,
            self.style.max_lines.max(1),
        );
        let mut widest: f32 = 0.0;
        for line in &lines {
            widest = widest.max(paint.body_width(line, self.style.text_size));
        }
        let w = widest + 2.0 * self.style.padding_x;
        let h =
            lines.len().max(1) as f32 * self.style.text_size * LINE + 2.0 * self.style.padding_y;
        let a = bubble.anchor;
        let area = self.bounds.inset(self.style.screen_margin);
        let reach = self.style.gap + self.style.pointer.max(0.0);
        let box_ = |placement: TooltipPlacement| -> Rect {
            match placement {
                TooltipPlacement::Above => {
                    return Rect::new(a.cx() - w * 0.5, a.y - reach - h, w, h);
                }
                TooltipPlacement::Below => {
                    return Rect::new(a.cx() - w * 0.5, a.y + a.h + reach, w, h);
                }
                TooltipPlacement::Left => {
                    return Rect::new(a.x - reach - w, a.cy() - h * 0.5, w, h);
                }
                TooltipPlacement::Right => {}
            }
            Rect::new(a.x + a.w + reach, a.cy() - h * 0.5, w, h)
        };
        let fits = |placement: TooltipPlacement, r: Rect| -> bool {
            match placement {
                TooltipPlacement::Above => {
                    return r.y >= area.y;
                }
                TooltipPlacement::Below => {
                    return r.y + r.h <= area.y + area.h;
                }
                TooltipPlacement::Left => {
                    return r.x >= area.x;
                }
                TooltipPlacement::Right => {}
            }
            r.x + r.w <= area.x + area.w
        };
        let mut out = TooltipPlaced {
            placement: self.style.placement,
            ..TooltipPlaced::default()
        };
        for &candidate in &order(self.style.placement) {
            if fits(candidate, box_(candidate)) {
                out.placement = candidate;
                break;
            }
        }
        let mut r = box_(out.placement);
        // Along the other axis the bubble slides to stay inside; the pointer
        // keeps aiming at the anchor as far as the bubble's corners allow.
        let corner = self.style.base.theme.radius.min(12.0).min(h * 0.5);
        let keep = corner + self.style.pointer.max(0.0);
        if vertical(out.placement) {
            r.x = r.x.max(area.x).min(area.x.max(area.x + area.w - w));
            out.tip_x = a
                .cx()
                .max(r.x + keep.min(w * 0.5))
                .min(r.x + w - keep.min(w * 0.5));
            out.tip_y = if out.placement == TooltipPlacement::Above {
                a.y - self.style.gap
            } else {
                a.y + a.h + self.style.gap
            };
        } else {
            r.y = r.y.max(area.y).min(area.y.max(area.y + area.h - h));
            out.tip_y = a
                .cy()
                .max(r.y + keep.min(h * 0.5))
                .min(r.y + h - keep.min(h * 0.5));
            out.tip_x = if out.placement == TooltipPlacement::Left {
                a.x - self.style.gap
            } else {
                a.x + a.w + self.style.gap
            };
        }
        out.bubble = r;
        out
    }

    fn draw_bubble(
        &self,
        canvas: &Canvas<'_>,
        bubble: &TooltipBubble,
        mut amount: f32,
        arriving: bool,
    ) {
        amount = clamp01(amount);
        if amount <= 0.004 || bubble.text.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let at = self.place_bubble(canvas, bubble);
        let r = at.bubble;
        // It arrives from a little nearer the thing it describes.
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 0.0;
        if arriving && !self.style.base.reduced_motion {
            let d = self.style.slide * (1.0 - cubic_out(amount));
            if at.placement == TooltipPlacement::Above {
                dy = d;
            } else if at.placement == TooltipPlacement::Below {
                dy = -d;
            } else if at.placement == TooltipPlacement::Left {
                dx = d;
            } else {
                dx = -d;
            }
        }
        list.push_opacity(amount);
        list.push_transform(1.0, 0.0, 0.0, dx, dy);
        // No glass here: a label must read against anything.
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        let radius = theme.radius.min(12.0).min(r.h * 0.5);
        let mut ink = theme.text;
        if self.style.inverted {
            let fill = Color::new(theme.text.r, theme.text.g, theme.text.b, 1.0);
            ink = Painter::on(fill);
            draw_pointer(
                list,
                theme,
                at.placement,
                at.tip_x,
                at.tip_y,
                self.style.pointer,
                fill,
            );
            paint.fill(r, radius, fill);
        } else {
            let fill = opaque_over(theme.page, theme.surface_high);
            let edge = opaque_over(fill, theme.outline);
            // The pointer is drawn twice: in the stroke's colour under the
            // bubble, then in the fill's over the stroke, moved in by its width.
            let line = theme.border.max(0.0);
            if line > 0.0 {
                draw_pointer(
                    list,
                    theme,
                    at.placement,
                    at.tip_x,
                    at.tip_y,
                    self.style.pointer,
                    edge,
                );
            }
            let body = paint.surface(r, radius, fill, theme.outline, 1.0, -1.0);
            let inward = line * 1.6;
            let mut tx = at.tip_x + (body.x - r.x);
            let mut ty = at.tip_y + (body.y - r.y);
            if at.placement == TooltipPlacement::Above {
                ty -= inward;
            } else if at.placement == TooltipPlacement::Below {
                ty += inward;
            } else if at.placement == TooltipPlacement::Left {
                tx -= inward;
            } else {
                tx += inward;
            }
            draw_pointer(list, theme, at.placement, tx, ty, self.style.pointer, fill);
        }
        let column = (self.style.max_width - 2.0 * self.style.padding_x).max(40.0);
        let lines = wrap_body(
            &paint,
            &bubble.text,
            self.style.text_size,
            column,
            self.style.max_lines.max(1),
        );
        for i in 0..lines.len() {
            let top = r.y + self.style.padding_y + i as f32 * self.style.text_size * LINE;
            paint.body(
                &lines[i],
                r.x + self.style.padding_x,
                top + self.style.text_size * 0.96,
                self.style.text_size,
                ink,
                Align::Left,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }
}

/// line height, in text sizes
const LINE: f32 = 1.3;
fn vertical(placement: TooltipPlacement) -> bool {
    placement == TooltipPlacement::Above || placement == TooltipPlacement::Below
}

/// The preferred side, its opposite, then the two sides of the other axis.
fn order(wanted: TooltipPlacement) -> [TooltipPlacement; 4] {
    match wanted {
        TooltipPlacement::Below => [
            TooltipPlacement::Below,
            TooltipPlacement::Above,
            TooltipPlacement::Right,
            TooltipPlacement::Left,
        ],
        TooltipPlacement::Left => [
            TooltipPlacement::Left,
            TooltipPlacement::Right,
            TooltipPlacement::Above,
            TooltipPlacement::Below,
        ],
        TooltipPlacement::Right => [
            TooltipPlacement::Right,
            TooltipPlacement::Left,
            TooltipPlacement::Above,
            TooltipPlacement::Below,
        ],
        _ => [
            TooltipPlacement::Above,
            TooltipPlacement::Below,
            TooltipPlacement::Right,
            TooltipPlacement::Left,
        ],
    }
}

fn same(a: Rect, b: Rect) -> bool {
    a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h
}

/// The pointer: a triangle whose tip is at (x, y), or two steps of squares in
/// a pixel theme, where a diagonal would be the only smooth edge on screen.
fn draw_pointer(
    list: &DrawList,
    theme: &Theme,
    placement: TooltipPlacement,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
) {
    if size <= 0.0 {
        return;
    }
    // The side the bubble is on, as a direction from the tip.
    let mut ux: f32 = 0.0;
    let mut uy: f32 = 0.0;
    let mut angle: f32 = 0.0;
    match placement {
        TooltipPlacement::Above => {
            uy = -1.0;
            angle = PI;
        }
        TooltipPlacement::Below => {
            uy = 1.0;
        }
        TooltipPlacement::Left => {
            ux = -1.0;
            angle = PI * 0.5;
        }
        TooltipPlacement::Right => {
            ux = 1.0;
            angle = PI * 1.5;
        }
    }
    if theme.corner == Corner::Pixel {
        let step = size * 0.5;
        for i in 0_i32..2 {
            let along = (i as f32 + 0.5) * step;
            let half = step * (i + 1) as f32;
            let cx = x + ux * along;
            let cy = y + uy * along;
            let w = if ux != 0.0 { step } else { 2.0 * half };
            let h = if ux != 0.0 { 2.0 * half } else { step };
            list.rounded_rect(Rect::new(cx - w * 0.5, cy - h * 0.5, w, h), 0.0, color);
        }
        return;
    }
    // One pixel longer, so no seam shows between the pointer and the bubble.
    let length = size + 1.0;
    let cx = x + ux * length * 0.5;
    let cy = y + uy * length * 0.5;
    list.triangle(
        Rect::new(cx - size, cy - length * 0.5, 2.0 * size, length),
        color,
        0.0,
        angle,
    );
}
