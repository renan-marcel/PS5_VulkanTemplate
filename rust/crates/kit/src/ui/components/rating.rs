// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Rating, stars that fill, for display and for input.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::components::progress::{Status, solid_surface, status_color};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::FRAC_PI_4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RatingGlyph {
    #[default]
    Star,
    Heart,
    Dot,
}

impl RatingGlyph {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Star, Self::Heart, Self::Dot];
}

#[derive(Clone, Copy)]
pub struct RatingStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub glyph: RatingGlyph,
    /// how many glyphs
    pub count: i32,
    /// of one glyph
    pub size: f32,
    /// between glyphs
    pub gap: f32,
    /// the filled colour (stars are gold)
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// unfilled glyphs; alpha 0: a muted surface tone
    pub empty: Color,
    /// "3.5" after the glyphs
    pub show_value: bool,
    pub value_size: f32,
    /// between the glyphs and that text
    pub value_gap: f32,
    /// digits after the point in that text
    pub value_decimals: i32,
    /// how hard a glyph bounces as it fills; 0 for none
    pub pop: f32,
    /// false: handle() ignores everything
    pub interactive: bool,
    /// what one press changes; 0.5 gives half stars
    pub step: f32,
    /// may the value go down to none
    pub allow_zero: bool,
    pub pitch_by_value: bool,
}

impl Default for RatingStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            glyph: RatingGlyph::Star,
            count: 5,
            size: 36.0,
            gap: 8.0,
            status: Status::Warning,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            empty: Color::new(0.0, 0.0, 0.0, 0.0),
            show_value: false,
            value_size: 22.0,
            value_gap: 18.0,
            value_decimals: 0,
            pop: 1.0,
            interactive: true,
            step: 1.0,
            allow_zero: true,
            pitch_by_value: true,
        }
    }
}

/// A score out of N. For display it fills fractions ("4.3 of 5"); with the
/// focus, left and right change it, each glyph pops as it fills and the cue
/// climbs with the value.
///
///   ui::Rating rating;
///   rating.set_bounds({96, 300, 240, 44});
///   rating.set_value(3.0f);
///   if (rating.handle(input, feedback) == ui::Event::changed) save(rating.value());
#[derive(Clone)]
pub struct Rating {
    pub style: RatingStyle,
    bounds: Rect,
    value: f32,
    shown: Spring,
    pops: Vec<Bounce>,
    full: Vec<bool>,
    active: bool,
    focus: Spring,
    refusal: Pulse,
    started: bool,
}

impl Default for Rating {
    fn default() -> Self {
        Self {
            style: RatingStyle::default(),
            bounds: Rect::new(0.0, 0.0, 240.0, 44.0),
            value: 0.0,
            shown: Spring::default(),
            pops: Vec::new(),
            full: Vec::new(),
            active: false,
            focus: Spring::default(),
            refusal: Pulse::default(),
            started: false,
        }
    }
}

impl Rating {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// 0..count; fractions are drawn as partly filled glyphs.
    pub fn set_value(&mut self, value: f32, snap: bool) {
        self.value = value.max(0.0).min(self.style.count.max(0) as f32);
        self.shown.target = self.value;
        if snap {
            self.shown.snap(self.value);
            self.started = false; // glyphs that are already full must not pop
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    /// Shows the theme's focus ring around it while it has the focus.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The width of the glyph row (without the value text).
    pub fn width(&self) -> f32 {
        let count = self.style.count.max(0);
        if count == 0 {
            return 0.0;
        }
        count as f32 * self.style.size + (count - 1) as f32 * self.style.gap
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.style.interactive {
            return Event::None;
        }
        let x = self.bounds.x + self.width() * 0.5;
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let step = if self.style.step > 0.0 {
                self.style.step
            } else {
                1.0
            };
            let top = self.style.count.max(0) as f32;
            let lowest = if self.style.allow_zero {
                0.0
            } else {
                step.min(top)
            };
            // Move to the next step on the grid, so a displayed 4.3 goes to 5 or
            // to 4 and never to 5.3.
            let cells = self.value / step;
            let next = (if input.nav == Direction::Right {
                ((cells + 0.001).floor() + 1.0) * step
            } else {
                ((cells - 0.001).ceil() - 1.0) * step
            })
            .max(lowest)
            .min(top);
            if (next - self.value).abs() < 0.0001 {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.value = next;
            self.shown.target = self.value;
            let along = if top > 0.0 { self.value / top } else { 0.0 };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.step,
                self.bounds.x + self.width() * along,
                if self.style.pitch_by_value {
                    lerp(0.85, 1.3, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Changed;
        }
        if input.is_pressed(Action::Confirm) {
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
        let count = self.style.count.max(0) as usize;
        if self.pops.len() != count {
            self.pops = vec![
                Bounce {
                    value: 1.0,
                    velocity: 0.0,
                    target: 1.0
                };
                count
            ];
            self.full = vec![false; count];
            self.started = false;
            self.set_value(self.value, false);
        }
        self.shown.update(dt, self.style.base.omega().min(60.0));
        let damping = if self.style.base.reduced_motion {
            1.0
        } else {
            self.style.base.theme.damping.min(0.45)
        };
        for i in 0..count {
            // The eased value sweeps through the glyphs, so they pop in turn.
            let now = self.shown.value >= i as f32 + 0.97;
            if now
                && !self.full[i]
                && self.started
                && !self.style.base.reduced_motion
                && self.style.pop > 0.0
            {
                self.pops[i].value = 1.0 + 0.32 * self.style.pop;
                self.pops[i].velocity = 0.0;
            }
            self.full[i] = now;
            self.pops[i].update(dt, self.style.base.omega().clamp(14.0, 40.0), damping);
        }
        self.started = true;
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, self.style.base.omega().max(18.0));
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let count = self.style.count.max(0);
        let size = self.style.size;
        let cy = self.bounds.cy();
        let left = self.bounds.x + shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let fill = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            status_color(theme, self.style.status)
        };
        let mut hollow = self.style.empty;
        if hollow.a <= 0.0 {
            let mut muted = theme.text_muted;
            muted.a = 1.0;
            hollow = mix(solid_surface(theme), muted, 0.36);
        }
        let shown = if self.started {
            self.shown.value
        } else {
            self.value
        };
        // The ring goes under the glyphs: some themes' rings light their inside.
        let row = self.width();
        if self.focus.value > 0.01 {
            let ring = Rect::new(left - 12.0, cy - size * 0.5 - 9.0, row + 24.0, size + 18.0);
            paint.focus_ring(ring, paint.control_radius(ring), self.focus.value);
        }
        for i in 0..count {
            let cx = left + size * 0.5 + i as f32 * (size + self.style.gap);
            draw_glyph(canvas, theme, self.style.glyph, cx, cy, size, hollow);
            let part = clamp01(shown - i as f32);
            if part <= 0.004 {
                continue;
            }
            let at = i as usize;
            let scale = if at < self.pops.len() {
                self.pops[at].value.max(0.0)
            } else {
                1.0
            };
            // A fraction is the full glyph seen through a clip of that width.
            let partial = part < 0.996;
            if partial {
                list.push_clip(Rect::new(
                    cx - size * 0.5,
                    cy - size,
                    size * part,
                    size * 2.0,
                ));
            }
            list.push_transform(scale, cx, cy, 0.0, 0.0);
            if theme.style == SurfaceStyle::Glow && !partial {
                list.glow(
                    Rect::new(cx - size * 0.25, cy - size * 0.25, size * 0.5, size * 0.5),
                    size * 0.25,
                    size * 0.4,
                    fill.with_alpha(0.4),
                );
            }
            draw_glyph(canvas, theme, self.style.glyph, cx, cy, size, fill);
            list.pop_transform();
            if partial {
                list.pop_clip();
            }
        }
        if self.style.show_value {
            let number = format!(
                "{:.digits$}",
                self.value,
                digits = self.style.value_decimals.clamp(0, 3) as usize
            );
            paint.label(
                &number,
                left + row + self.style.value_gap,
                cy + self.style.value_size * 0.35,
                self.style.value_size,
                theme.text,
                Align::Left,
            );
        }
    }
}

/// One glyph of `size`, centred. Every glyph is drawn opaque: the heart is
/// three overlapping shapes, and a translucent one would show its seams.
fn draw_glyph(
    canvas: &Canvas<'_>,
    theme: &Theme,
    glyph: RatingGlyph,
    cx: f32,
    cy: f32,
    size: f32,
    color: Color,
) {
    let list = canvas.list;
    match glyph {
        RatingGlyph::Star => {
            list.star(cx, cy + size * 0.02, size * 0.52, color, 0.0);
        }
        RatingGlyph::Heart => {
            // A square stood on its corner, with a disc on each upper edge.
            let a = size * 0.56;
            let y = cy + a * 0.0735;
            let off = a * 0.35355;
            list.rotated_rect(
                Rect::new(cx - a * 0.5, y - a * 0.5, a, a),
                a * 0.07,
                FRAC_PI_4,
                color,
            );
            list.circle(cx - off, y - off, a * 0.5, color);
            list.circle(cx + off, y - off, a * 0.5, color);
        }
        RatingGlyph::Dot => {
            if theme.corner == Corner::Round && theme.radius >= 2.0 {
                list.circle(cx, cy, size * 0.34, color);
            } else {
                list.rounded_rect(
                    Rect::new(cx - size * 0.3, cy - size * 0.3, size * 0.6, size * 0.6),
                    0.0,
                    color,
                );
            }
        }
    }
}
