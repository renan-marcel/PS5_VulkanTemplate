// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Counter, a number that counts to its target.

use crate::core::tween::{clamp01, lerp, smoothstep};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle};
use crate::ui::pixel_font::pixel_text_width;
use crate::ui::theme::FontRole;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CounterFormat {
    /// 1,234,567
    #[default]
    Integer,
    /// 1,234.5 (style.decimals digits after the point)
    Decimal,
    /// 64.2%
    Percent,
    /// seconds as mm:ss, or h:mm:ss from one hour up
    Time,
}

impl CounterFormat {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Integer, Self::Decimal, Self::Percent, Self::Time];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CounterFace {
    /// the theme's label face
    #[default]
    Label,
    /// the theme's heading face: big figures
    Heading,
}

impl CounterFace {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Label, Self::Heading];
}

#[derive(Clone)]
pub struct CounterStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub format: CounterFormat,
    /// decimal and percent: digits after the point
    pub decimals: i32,
    /// between thousands; 0 for none
    pub separator: u8,
    /// the decimal mark
    pub point: u8,
    /// drawn before the number, smaller ("$")
    pub prefix: String,
    /// drawn after it, smaller ("pts")
    pub suffix: String,
    pub size: f32,
    pub face: CounterFace,
    /// alpha 0: the theme's text colour
    pub color: Color,
    /// prefix and suffix, as a share of size
    pub affix_scale: f32,
    /// where the number sits in the bounds
    pub align: Align,
    /// digits roll vertically, like an odometer
    pub rolling: bool,
    /// how fast it counts, as a share of the theme's speed
    pub rate: f32,
}

impl Default for CounterStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            format: CounterFormat::Integer,
            decimals: 1,
            separator: b',',
            point: b'.',
            prefix: String::new(),
            suffix: String::new(),
            size: 48.0,
            face: CounterFace::Heading,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            affix_scale: 0.5,
            align: Align::Left,
            rolling: false,
            rate: 0.35,
        }
    }
}

/// A figure that never jumps and never jitters: it counts toward the value
/// you set, and every digit has a cell as wide as the widest digit, so the
/// number keeps its width while it changes.
///
///   ui::Counter score;
///   score.style.rolling = true;
///   score.set_bounds({96, 300, 400, 60});
///   score.set_value(12480);   // counts there
#[derive(Clone)]
pub struct Counter {
    pub style: CounterStyle,
    bounds: Rect,
    /// A critically damped spring in double precision: a float one loses its
    /// last digits on large numbers. A counter is often given a new target
    /// while it still moves, and the spring keeps its speed when that happens.
    shown: f64,
    velocity: f64,
    to: f64,
}

impl Default for Counter {
    fn default() -> Self {
        Self {
            style: CounterStyle::default(),
            bounds: Rect::new(0.0, 0.0, 300.0, 60.0),
            shown: 0.0,
            velocity: 0.0,
            to: 0.0,
        }
    }
}

impl Counter {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// snap shows the value at once (use it when the counter appears).
    pub fn set_value(&mut self, value: f64, snap: bool) {
        self.to = value;
        if snap {
            self.shown = value;
            self.velocity = 0.0;
        }
    }

    pub fn value(&self) -> f64 {
        self.to
    }

    /// The number on screen right now, on its way to value().
    pub fn shown(&self) -> f64 {
        self.shown
    }

    /// The settled text ("1,234", "03:25") for a value in this style's format.
    pub fn format(&self, value: f64) -> String {
        self.format_units(self.units(value).round() as i64)
    }

    /// What is drawn right now, without prefix and suffix (the rolling
    /// variant shows the digit it is leaving).
    pub fn text(&self) -> String {
        let rolls = self.style.rolling && !self.style.base.reduced_motion;
        let goal = self.units(self.to);
        let at = self.units(self.shown()) + (if rolls { goal.round() - goal } else { 0.0 });
        self.format_units(if rolls {
            (at + 0.000000001).floor() as i64
        } else {
            at.round() as i64
        })
    }

    /// The width draw() will use at its settled value, in this theme.
    pub fn width(&self, paint: &Painter<'_>) -> f32 {
        let digit = digit_width(paint, self.style.face, self.style.size);
        let mut total: f32 = 0.0;
        for c in self.format(self.to).bytes() {
            total += if is_digit(c) {
                digit
            } else {
                glyph_width(paint, self.style.face, c, self.style.size)
            };
        }
        let small = self.style.size * self.style.affix_scale;
        if !self.style.prefix.is_empty() {
            total += paint.label_width(&self.style.prefix, small) + self.style.size * 0.1;
        }
        if !self.style.suffix.is_empty() {
            total += paint.label_width(&self.style.suffix, small) + self.style.size * 0.1;
        }
        total
    }

    pub fn update(&mut self, dt: f32) {
        // The exact solution of the critically damped oscillator over dt, as in
        // tween::Spring.
        let omega = (self.style.base.omega() * self.style.rate).clamp(2.0, 60.0) as f64;
        let step = dt as f64;
        let x = self.shown - self.to;
        let e = (-omega * step).exp();
        let next = (x + (self.velocity + omega * x) * step) * e;
        self.velocity = (self.velocity - omega * (self.velocity + omega * x) * step) * e;
        self.shown = self.to + next;
        // Close enough that no digit can differ: stop, so the text is exact.
        let unit = 1.0 / self.units(1.0).max(1.0);
        if next.abs() < unit * 0.004 && self.velocity.abs() < unit * 0.05 {
            self.shown = self.to;
            self.velocity = 0.0;
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            theme.text
        };
        let size = self.style.size;
        let digit = digit_width(&paint, self.style.face, size);
        let cell = |c: u8| -> f32 {
            if is_digit(c) {
                digit
            } else {
                glyph_width(&paint, self.style.face, c, size)
            }
        };
        // An odometer shows the number it is leaving and the next one, each
        // digit that differs between them part-way through its roll. Formatting
        // both and comparing them serves every format: a carry, a new thousands
        // separator and the seconds of a clock all fall out of it.
        let rolls = self.style.rolling && !self.style.base.reduced_motion;
        // Shifted so that the roll ends on the rounded target: a target between
        // two digits must not leave the wheels resting half-way.
        let goal = self.units(self.to);
        let at = self.units(self.shown()) + (if rolls { goal.round() - goal } else { 0.0 });
        let whole = if rolls {
            (at + 0.000000001).floor() as i64
        } else {
            at.round() as i64
        };
        let part = if rolls {
            clamp01((at - whole as f64) as f32)
        } else {
            0.0
        };
        let moving = part > 0.001;
        let mut from = self.format_units(whole);
        let mut to = if moving {
            self.format_units(whole + 1)
        } else {
            from.clone()
        };
        if from.len() < to.len() {
            from.insert_str(0, &" ".repeat(to.len() - from.len()));
        }
        if to.len() < from.len() {
            to.insert_str(0, &" ".repeat(from.len() - to.len()));
        }
        let small = size * self.style.affix_scale;
        let affix_gap = size * 0.1;
        let prefix = if self.style.prefix.is_empty() {
            0.0
        } else {
            paint.label_width(&self.style.prefix, small) + affix_gap
        };
        let suffix = if self.style.suffix.is_empty() {
            0.0
        } else {
            paint.label_width(&self.style.suffix, small) + affix_gap
        };
        let mut number: f32 = 0.0;
        let cell_width = |i: usize| -> f32 {
            // A cell that appears or disappears grows or shrinks with the roll,
            // so a left-aligned number does not jump when it gains a digit.
            if from.as_bytes()[i] == b' ' || to.as_bytes()[i] == b' ' {
                return lerp(
                    cell(from.as_bytes()[i]),
                    cell(to.as_bytes()[i]),
                    smoothstep(part),
                );
            }
            cell(from.as_bytes()[i]).max(cell(to.as_bytes()[i]))
        };
        for i in 0..from.len() {
            number += cell_width(i);
        }
        let total = prefix + number + suffix;
        let mut x = self.bounds.x;
        if self.style.align == Align::Center {
            x = self.bounds.cx() - total * 0.5;
        } else if self.style.align == Align::Right {
            x = self.bounds.x + self.bounds.w - total;
        }
        let baseline = self.bounds.cy() + size * 0.35;
        let quiet = ink.with_alpha(0.7);
        if !self.style.prefix.is_empty() {
            paint.label(&self.style.prefix, x, baseline, small, quiet, Align::Left);
        }
        x += prefix;
        let glyph = |c: u8, cx: f32, dy: f32, alpha: f32| {
            if c == b' ' || alpha <= 0.01 {
                return;
            }
            let mut buffer = [0; 4];
            let text = (c as char).encode_utf8(&mut buffer);
            if self.style.face == CounterFace::Heading {
                paint.heading_color(
                    text,
                    cx,
                    baseline + dy,
                    size,
                    ink.with_alpha(alpha),
                    Align::Center,
                );
            } else {
                paint.label(
                    text,
                    cx,
                    baseline + dy,
                    size,
                    ink.with_alpha(alpha),
                    Align::Center,
                );
            }
        };
        let travel = size * 1.05;
        if moving {
            list.push_clip(Rect::new(
                x - 2.0,
                baseline - size * 0.9,
                number + 4.0,
                size * 1.16,
            ));
        }
        for i in 0..from.len() {
            let width = cell_width(i);
            let cx = x + width * 0.5;
            if from.as_bytes()[i] == to.as_bytes()[i] {
                glyph(from.as_bytes()[i], cx, 0.0, 1.0);
            } else {
                glyph(from.as_bytes()[i], cx, -part * travel, 1.0 - part);
                glyph(to.as_bytes()[i], cx, (1.0 - part) * travel, part);
            }
            x += width;
        }
        if moving {
            list.pop_clip();
        }
        if !self.style.suffix.is_empty() {
            paint.label(
                &self.style.suffix,
                x + affix_gap,
                baseline,
                small,
                quiet,
                Align::Left,
            );
        }
    }

    fn units(&self, value: f64) -> f64 {
        if self.style.format == CounterFormat::Decimal
            || self.style.format == CounterFormat::Percent
        {
            return value
                * [1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6][self.style.decimals.clamp(0, 6) as usize];
        }
        value
    }

    fn format_units(&self, units: i64) -> String {
        let negative = units < 0;
        // Negated as unsigned: the most negative value has no positive twin.
        let n = units.unsigned_abs();
        let grouped = |value: u64| -> String {
            let digits = value.to_string();
            let length = digits.len();
            let mut out = String::new();
            for i in 0..length {
                if i > 0 && (length - i).is_multiple_of(3) && self.style.separator != b'\0' {
                    out.push(self.style.separator as char);
                }
                out.push(digits.as_bytes()[i] as char);
            }
            out
        };
        let mut out;
        let buffer;
        match self.style.format {
            CounterFormat::Integer => {
                out = grouped(n);
            }
            CounterFormat::Decimal | CounterFormat::Percent => {
                let decimals = self.style.decimals.clamp(0, 6);
                let mut scale: u64 = 1;
                for _ in 0..decimals {
                    scale = scale.wrapping_mul(10);
                }
                out = grouped(n / scale);
                if decimals > 0 {
                    buffer = format!("{:0width$}", n % scale, width = decimals as usize);
                    out.push(self.style.point as char);
                    out.push_str(&buffer);
                }
                if self.style.format == CounterFormat::Percent {
                    out.push(b'%' as char);
                }
            }
            CounterFormat::Time => {
                if n >= 3600 {
                    buffer = format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60);
                } else {
                    buffer = format!("{:02}:{:02}", n / 60, n % 60);
                }
                out = buffer.clone();
            }
        }
        if negative {
            format!("-{}", out)
        } else {
            out.clone()
        }
    }
}

/// The painter measures labels but not headings; this mirrors how
/// Painter::heading() picks a face and a size.
fn heading_width(paint: &Painter<'_>, text: &str, size: f32) -> f32 {
    let theme = paint.theme();
    if theme.heading == FontRole::Pixel {
        let pixel = paint.font(FontRole::Pixel);
        // Without the bitmap face the painter falls back to the mono one
        // here, and heading() draws the 5x7 rectangle face instead.
        if Rc::ptr_eq(&pixel.font, &paint.font(FontRole::Mono).font) {
            return pixel_text_width(text, size * 0.66);
        }
        return pixel.measure(text, Painter::pixel_em(size * 0.7), 0.0);
    }
    if theme.heading == FontRole::Hand {
        return paint.font(theme.heading).measure(text, size * 1.16, 0.0);
    }
    paint.font(theme.heading).measure(text, size, 0.0)
}

fn glyph_width(paint: &Painter<'_>, face: CounterFace, c: u8, size: f32) -> f32 {
    if c == b' ' {
        return 0.0;
    }
    let mut buffer = [0; 4];
    let text = (c as char).encode_utf8(&mut buffer);
    if face == CounterFace::Heading {
        heading_width(paint, text, size)
    } else {
        paint.label_width(text, size)
    }
}

/// A digit's cell is as wide as the widest digit, so "1" and "8" take the
/// same room and a changing number keeps its width.
fn digit_width(paint: &Painter<'_>, face: CounterFace, size: f32) -> f32 {
    let mut widest: f32 = 0.0;
    {
        let mut c = b'0';
        while c <= b'9' {
            widest = widest.max(glyph_width(paint, face, c, size));
            c += 1;
        }
    }
    widest
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}
