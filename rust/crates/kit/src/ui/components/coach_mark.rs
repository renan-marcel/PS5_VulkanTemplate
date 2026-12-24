// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: CoachMark, a first-run tour that points at things.
//!
//! The screen dims except for a spotlight on one control, and a bubble beside
//! it says what the control is for. Confirm goes on, back goes back. Between
//! steps the spotlight and the bubble glide, so the eye is led from one
//! control to the next instead of searching for the new one.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::components::overlay::{draw_overlay_panel, opaque_over, wrap_body, wrap_heading};
use crate::ui::components::tooltip::{TooltipPlaced, TooltipPlacement};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints};
use crate::ui::motion::{Pulse, SpringRect, breathe, shake};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::PI;

#[derive(Clone)]
pub struct CoachStep {
    /// what the step points at, on screen
    pub target: Rect,
    pub title: String,
    /// wraps; '\n' forces a line break
    pub text: String,
    /// preferred side for the bubble
    pub placement: TooltipPlacement,
}

impl Default for CoachStep {
    fn default() -> Self {
        Self {
            target: Rect::default(),
            title: String::new(),
            text: String::new(),
            placement: TooltipPlacement::Below,
        }
    }
}

#[derive(Clone)]
pub struct CoachMarkStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// opacity of the dim
    pub scrim: f32,
    pub scrim_color: Color,
    /// the spotlight is this much larger than the target
    pub spot_padding: f32,
    /// negative: from the theme's control radius
    pub spot_radius: f32,
    /// the ring around the spotlight; 0 for none
    pub ring_width: f32,
    /// light breathing around the ring
    pub ring_pulse: bool,
    pub width: f32,
    pub padding: f32,
    /// between the spotlight and the pointer's tip
    pub gap: f32,
    /// the pointer's length; 0 for none
    pub pointer: f32,
    /// kept free at the edges of the bounds (the safe area)
    pub screen_margin: f32,
    pub title_size: f32,
    pub text_size: f32,
    /// line height, in text sizes
    pub text_line: f32,
    pub text_lines: i32,
    /// "2 of 4" over the title
    pub counter: bool,
    pub counter_size: f32,
    /// the row of button hints under the text
    pub hints: bool,
    pub hint_size: f32,
    pub hint_text: f32,
    pub next_label: &'static str,
    pub done_label: &'static str,
    pub back_label: &'static str,
    pub skip_label: &'static str,
    pub confirm_glyph: Button,
    pub back_glyph: Button,
    /// right and left also step forward and back
    pub nav_steps: bool,
}

impl Default for CoachMarkStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            scrim: 0.66,
            scrim_color: Color::new(0.0, 0.0, 0.0, 1.0),
            spot_padding: 12.0,
            spot_radius: -1.0,
            ring_width: 3.0,
            ring_pulse: true,
            width: 460.0,
            padding: 26.0,
            gap: 16.0,
            pointer: 14.0,
            screen_margin: 96.0,
            title_size: 28.0,
            text_size: 22.0,
            text_line: 1.4,
            text_lines: 4,
            counter: true,
            counter_size: 18.0,
            hints: true,
            hint_size: 30.0,
            hint_text: 20.0,
            next_label: "Next",
            done_label: "Done",
            back_label: "Back",
            skip_label: "Skip",
            confirm_glyph: Button::Cross,
            back_glyph: Button::Circle,
            nav_steps: true,
        }
    }
}

#[derive(Clone, Default)]
pub struct CoachMarkLaid {
    pub at: TooltipPlaced,
    pub title: Vec<String>,
    pub text: Vec<String>,
    /// relative to the bubble
    pub title_top: f32,
    pub text_top: f32,
    pub hints_cy: f32,
}

impl CoachMarkLaid {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        at: TooltipPlaced::DEFAULT,
        title: Vec::new(),
        text: Vec::new(),
        title_top: 0.0,
        text_top: 0.0,
        hints_cy: 0.0,
    };
}

/// A tour over a screen's own controls.
///
///   ui::CoachMark coach;
///   coach.style.theme = theme;
///   coach.start({{play_rect, "Play", "Starts where you left off."},
///                {grid_rect, "Your library", "Everything you own.", above}}, feedback);
///   ...
///   if (coach.is_open())                       // it takes every input
///   {
///       const ui::Event event = coach.handle(input, feedback);
///       if (event == ui::Event::activated || event == ui::Event::cancelled) remember_seen();
///   }
///   coach.update(dt);
///   coach.draw(canvas);                        // last: over the whole screen
#[derive(Clone)]
pub struct CoachMark {
    pub style: CoachMarkStyle,
    steps: Vec<CoachStep>,
    bounds: Rect,
    step: i32,
    open: bool,
    hole: SpringRect,
    /// 0 closed .. 1 open
    amount: Spring,
    /// the bubble's text fades in after each step
    words: Spring,
    refusal: Pulse,
}

impl Default for CoachMark {
    fn default() -> Self {
        Self {
            style: CoachMarkStyle::default(),
            steps: Vec::new(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            step: 0,
            open: false,
            hole: SpringRect::default(),
            amount: Spring::default(),
            words: Spring::default(),
            refusal: Pulse::default(),
        }
    }
}

impl CoachMark {
    /// The area the dim covers and the bubble stays inside: the whole canvas
    /// by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens on the first step with the open cue. No steps: nothing happens.
    pub fn start(&mut self, steps: Vec<CoachStep>, feedback: &mut Feedback) {
        if steps.is_empty() {
            return;
        }
        self.steps = steps;
        self.step = 0;
        self.open = true;
        // The spotlight closes in on the first target from the whole screen.
        self.hole.snap(if self.style.base.reduced_motion {
            self.hole_for(0)
        } else {
            self.bounds
        });
        self.retarget(false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.hole_for(0).cx(),
            1.0,
            1.0,
        );
    }

    /// Closes with the close cue.
    pub fn stop(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.open = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.hole_for(self.step).cx(),
            1.0,
            1.0,
        );
    }

    /// Closes without a sound (the screen is leaving).
    pub fn dismiss(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn visible(&self) -> bool {
        self.open || self.amount.value > 0.004
    }

    pub fn step(&self) -> i32 {
        self.step
    }

    pub fn count(&self) -> i32 {
        self.steps.len() as i32
    }

    /// A target moved (the layout under the tour changed).
    pub fn set_target(&mut self, index: i32, target: Rect) {
        if index < 0 || index >= self.count() {
            return;
        }
        self.steps[index as usize].target = target;
        if index == self.step {
            self.hole.target(self.hole_for(self.step));
        }
    }

    /// The spotlight right now, and where the bubble rests for this step.
    pub fn spotlight(&self) -> Rect {
        self.hole.value()
    }

    pub fn bubble(&self, fonts: &Fonts) -> TooltipPlaced {
        self.lay(fonts).at
    }

    /// Event::changed when the step changed, Event::activated when the last
    /// step was confirmed, Event::cancelled when the tour was skipped,
    /// Event::refused at either end of left and right.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open || self.steps.is_empty() {
            return Event::None;
        }
        let x = self.hole_for(self.step).cx();
        let right = self.style.nav_steps && input.nav == Direction::Right;
        let left = self.style.nav_steps && input.nav == Direction::Left;
        let along = if self.count() > 1 {
            self.step as f32 / (self.count() - 1) as f32
        } else {
            0.0
        };
        if input.is_pressed(Action::Confirm) || right {
            if self.step + 1 < self.count() {
                self.step += 1;
                self.retarget(false);
                // Each step sounds a little higher: the tour is getting somewhere.
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.page,
                    self.hole_for(self.step).cx(),
                    lerp(1.0, 1.12, along),
                    1.0,
                );
                return Event::Changed;
            }
            // The end is a decision: a direction alone does not finish the tour.
            if right {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.open = false;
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
        if input.is_pressed(Action::Back) || left {
            if self.step > 0 {
                self.step -= 1;
                self.retarget(false);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.page,
                    self.hole_for(self.step).cx(),
                    lerp(0.94, 1.06, along),
                    1.0,
                );
                return Event::Changed;
            }
            if left {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.open = false;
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
        let omega = self.style.base.omega();
        self.amount.target = if self.open { 1.0 } else { 0.0 };
        self.amount.update(
            dt,
            if self.open {
                omega.max(12.0)
            } else {
                omega.max(12.0) * 1.5
            },
        );
        // A glide across the screen is a large move: slower than a focus ring,
        // whatever the theme's pace, but never sluggish.
        self.hole.update(
            dt,
            if self.style.base.reduced_motion {
                60.0
            } else {
                (omega * 0.7).clamp(9.0, 16.0)
            },
        );
        self.words.update(
            dt,
            if self.style.base.reduced_motion {
                60.0
            } else {
                9.0
            },
        );
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.visible() || self.steps.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let fade = clamp01(self.amount.value);
        let mut hole = self.hole.value();
        hole.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let wanted = if self.style.spot_radius >= 0.0 {
            self.style.spot_radius
        } else if theme.radius <= 0.0 {
            0.0
        } else {
            (theme.radius + self.style.spot_padding * 0.5).min(26.0)
        };
        let radius = wanted.min(hole.w.min(hole.h) * 0.5);
        self.draw_dim(canvas, hole, radius, fade);
        // No glass for the ring and the bubble: they must read against anything.
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        list.push_opacity(fade);
        let light = Color::new(
            theme.focus.r,
            theme.focus.g,
            theme.focus.b,
            theme.focus.a.max(0.9),
        );
        if self.style.ring_width > 0.0 {
            // Centred on the hole's edge, so it also covers the dim's own edge.
            let half = self.style.ring_width * 0.5;
            let ring = hole.inset(-half);
            let ring_radius = if radius > 0.0 { radius + half } else { 0.0 };
            if self.style.ring_pulse && theme.corner == Corner::Round {
                let idle = if self.style.base.reduced_motion {
                    0.5
                } else {
                    breathe(canvas.time, 2.4)
                };
                paint.halo(
                    ring,
                    ring_radius,
                    8.0 + 10.0 * idle,
                    light.with_alpha(0.22 + 0.2 * idle),
                );
            }
            paint.stroke(ring, ring_radius, self.style.ring_width, light);
        }
        let laid = self.lay(canvas.fonts);
        // The bubble travels with the spotlight: it rests where the layout says
        // and is offset by however far the spotlight still has to go.
        let rest = self.hole_for(self.step);
        let area = self.bounds.inset(self.style.screen_margin);
        let mut box_ = laid.at.bubble;
        let want_x = box_.x + hole.cx() - rest.cx();
        let want_y = box_.y + hole.cy() - rest.cy();
        let dx = want_x.max(area.x).min(area.x.max(area.x + area.w - box_.w)) - box_.x;
        let dy = want_y.max(area.y).min(area.y.max(area.y + area.h - box_.h)) - box_.y;
        box_.x += dx;
        box_.y += dy;
        let fill = opaque_over(theme.page, theme.surface);
        let line = theme.border.max(0.0);
        let tip_x = laid.at.tip_x + dx;
        let tip_y = laid.at.tip_y + dy;
        if line > 0.0 {
            draw_pointer(
                list,
                theme,
                laid.at.placement,
                tip_x,
                tip_y,
                self.style.pointer,
                opaque_over(fill, theme.outline),
            );
        }
        draw_overlay_panel(canvas, theme, box_, false, 0.55, -1.0);
        {
            // The pointer again in the panel's colour, moved in by the stroke.
            let inward = line * 1.6;
            let mut tx = tip_x;
            let mut ty = tip_y;
            if laid.at.placement == TooltipPlacement::Above {
                ty -= inward;
            } else if laid.at.placement == TooltipPlacement::Below {
                ty += inward;
            } else if laid.at.placement == TooltipPlacement::Left {
                tx -= inward;
            } else {
                tx += inward;
            }
            draw_pointer(
                list,
                theme,
                laid.at.placement,
                tx,
                ty,
                self.style.pointer,
                fill,
            );
        }
        list.push_opacity(clamp01(self.words.value));
        let x = box_.x + self.style.padding;
        if self.style.counter && self.count() > 1 {
            let text = format!("{} of {}", self.step + 1, self.count());
            paint.label(
                &text,
                x,
                box_.y + self.style.padding + self.style.counter_size * 0.9,
                self.style.counter_size,
                theme.text_muted,
                Align::Left,
            );
        }
        for i in 0..laid.title.len() {
            let top = box_.y + laid.title_top + i as f32 * self.style.title_size * TITLE_LINE;
            paint.heading_color(
                &laid.title[i],
                x,
                top + self.style.title_size * 0.9,
                self.style.title_size,
                theme.text,
                Align::Left,
            );
        }
        for i in 0..laid.text.len() {
            let top =
                box_.y + laid.text_top + i as f32 * self.style.text_size * self.style.text_line;
            paint.body(
                &laid.text[i],
                x,
                top + self.style.text_size * 0.95,
                self.style.text_size,
                theme.text_muted,
                Align::Left,
            );
        }
        list.pop_opacity();
        if self.style.hints {
            let first = self.step == 0;
            let last = self.step + 1 >= self.count();
            let hints: [Hint; 2] = [
                Hint {
                    button: self.style.confirm_glyph,
                    label: if last {
                        self.style.done_label
                    } else {
                        self.style.next_label
                    },
                    ..Hint::default()
                },
                Hint {
                    button: self.style.back_glyph,
                    label: if first {
                        self.style.skip_label
                    } else {
                        self.style.back_label
                    },
                    ..Hint::default()
                },
            ];
            let mut glyphs = if Painter::on(fill).r < 0.5 {
                GlyphStyle::light()
            } else {
                GlyphStyle::dark()
            };
            glyphs.label = theme.text;
            let row = HintLayout {
                size: self.style.hint_size,
                text_size: self.style.hint_text,
                cy: box_.y + laid.hints_cy,
                item_gap: 28.0,
                ..HintLayout::default()
            };
            draw_hints(list, canvas.fonts, &glyphs, &hints, 2, x, false, row);
        }
        list.pop_opacity();
    }

    fn lay(&self, fonts: &Fonts) -> CoachMarkLaid {
        let mut out = CoachMarkLaid::default();
        if self.steps.is_empty() {
            return out;
        }
        let theme = &self.style.base.theme;
        let scratch = DrawList::default();
        let canvas = Canvas {
            list: &scratch,
            fonts,
            glass: 0,
            time: 0.0,
        };
        let paint = Painter::new(&scratch, fonts, theme, 0);
        let now = &self.steps[self.step as usize];
        let area = self.bounds.inset(self.style.screen_margin);
        let w = self.style.width.min(area.w);
        let column = (w - 2.0 * self.style.padding).max(40.0);
        out.title = wrap_heading(&canvas, theme, &now.title, self.style.title_size, column, 2);
        out.text = wrap_body(
            &paint,
            &now.text,
            self.style.text_size,
            column,
            self.style.text_lines.max(1),
        );
        let mut y = self.style.padding;
        if self.style.counter && self.count() > 1 {
            y += self.style.counter_size * 1.6;
        }
        out.title_top = y;
        y += out.title.len() as f32 * self.style.title_size * TITLE_LINE;
        if !out.title.is_empty() && !out.text.is_empty() {
            y += 6.0;
        }
        out.text_top = y;
        y += out.text.len() as f32 * self.style.text_size * self.style.text_line;
        if self.style.hints {
            y += 18.0;
            out.hints_cy = y + self.style.hint_size * 0.5;
            y += self.style.hint_size;
        }
        let h = y + self.style.padding;
        // Placed against where the spotlight will rest, not where it is now, so
        // the side does not flip while it travels.
        let a = self.hole_for(self.step);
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
        out.at.placement = now.placement;
        for &candidate in &order(now.placement) {
            if fits(candidate, box_(candidate)) {
                out.at.placement = candidate;
                break;
            }
        }
        let mut r = box_(out.at.placement);
        r.x = r.x.max(area.x).min(area.x.max(area.x + area.w - w));
        r.y = r.y.max(area.y).min(area.y.max(area.y + area.h - h));
        let corner = theme.radius_card.min(w.min(h) * 0.5);
        let keep = corner + self.style.pointer.max(0.0) + 4.0;
        if vertical(out.at.placement) {
            out.at.tip_x = a
                .cx()
                .max(r.x + keep.min(w * 0.5))
                .min(r.x + w - keep.min(w * 0.5));
            out.at.tip_y = if out.at.placement == TooltipPlacement::Above {
                r.y + r.h + self.style.pointer
            } else {
                r.y - self.style.pointer
            };
        } else {
            out.at.tip_y = a
                .cy()
                .max(r.y + keep.min(h * 0.5))
                .min(r.y + h - keep.min(h * 0.5));
            out.at.tip_x = if out.at.placement == TooltipPlacement::Left {
                r.x + r.w + self.style.pointer
            } else {
                r.x - self.style.pointer
            };
        }
        out.at.bubble = r;
        out
    }

    fn hole_for(&self, index: i32) -> Rect {
        if index < 0 || index >= self.count() {
            return self.bounds;
        }
        self.steps[index as usize]
            .target
            .inset(-self.style.spot_padding)
    }

    fn retarget(&mut self, snap: bool) {
        let hole = self.hole_for(self.step);
        self.hole.target(hole);
        if snap {
            self.hole.snap(hole);
        }
        self.words.snap(0.0);
        self.words.target = 1.0;
    }

    fn draw_dim(&self, canvas: &Canvas<'_>, hole: Rect, radius: f32, fade: f32) {
        let list = canvas.list;
        let theme = &self.style.base.theme;
        let dim = self.style.scrim_color.with_alpha(self.style.scrim * fade);
        let b = self.bounds;
        let x0 = hole.x.max(b.x).min(b.x + b.w);
        let x1 = (hole.x + hole.w).max(x0).min(b.x + b.w);
        let y0 = hole.y.max(b.y).min(b.y + b.h);
        let y1 = (hole.y + hole.h).max(y0).min(b.y + b.h);
        // Drawn as plain polygons, not as shapes: a shape has a soft edge, and
        // two soft edges side by side leave a hairline across the screen.
        let block = |left: f32, top: f32, right: f32, bottom: f32| {
            if right <= left || bottom <= top {
                return;
            }
            let xy = [left, top, right, top, right, bottom, left, bottom];
            list.polygon(&xy, 4, dim);
        };
        block(b.x, b.y, b.x + b.w, y0);
        block(b.x, y1, b.x + b.w, b.y + b.h);
        block(b.x, y0, x0, y1);
        block(x1, y0, b.x + b.w, y1);
        let r = radius.min((x1 - x0).min(y1 - y0) * 0.5);
        if r < 1.0 {
            return;
        }
        // sx, sy: which way the corner faces (-1 left or top, 1 right or bottom).
        let corner = |px: f32, py: f32, sx: f32, sy: f32| {
            if theme.corner == Corner::Pixel {
                let n = theme.border.min(r);
                let left = if sx < 0.0 { px } else { px - n };
                let top = if sy < 0.0 { py } else { py - n };
                block(left, top, left + n, top + n);
                return;
            }
            let mut xy: [f32; 16] = [0.0; 16];
            let mut count: i32 = 0;
            xy[({
                let before = count;
                count += 1;
                before
            }) as usize] = px;
            xy[({
                let before = count;
                count += 1;
                before
            }) as usize] = py;
            if theme.corner == Corner::Chamfer {
                xy[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = px - sx * r;
                xy[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = py;
                xy[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = px;
                xy[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = py - sy * r;
            } else {
                let cx = px - sx * r;
                let cy = py - sy * r;
                for i in 0..=ARC_STEPS {
                    let t = i as f32 / ARC_STEPS as f32 * PI * 0.5;
                    xy[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = cx + sx * r * t.sin();
                    xy[({
                        let before = count;
                        count += 1;
                        before
                    }) as usize] = cy + sy * r * t.cos();
                }
            }
            list.polygon(&xy, count / 2, dim);
        };
        corner(x0, y0, -1.0, -1.0);
        corner(x1, y0, 1.0, -1.0);
        corner(x0, y1, -1.0, 1.0);
        corner(x1, y1, 1.0, 1.0);
    }
}

const TITLE_LINE: f32 = 1.2;
const ARC_STEPS: i32 = 6;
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
            TooltipPlacement::Below,
            TooltipPlacement::Above,
        ],
        TooltipPlacement::Right => [
            TooltipPlacement::Right,
            TooltipPlacement::Left,
            TooltipPlacement::Below,
            TooltipPlacement::Above,
        ],
        _ => [
            TooltipPlacement::Above,
            TooltipPlacement::Below,
            TooltipPlacement::Right,
            TooltipPlacement::Left,
        ],
    }
}

/// The bubble's pointer: a triangle whose tip is at (x, y), or two steps of
/// squares in a pixel theme, where a diagonal would be the only smooth edge.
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
