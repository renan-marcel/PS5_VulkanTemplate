// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: StatTile and EmptyState.

use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_body, fit_label};
use crate::ui::components::counter::{Counter, CounterFace, CounterFormat};
use crate::ui::components::progress::{Status, solid_surface, status_color};
use crate::ui::glyphs::{Button, GlyphStyle, button_width, draw_button};
use crate::ui::motion::breathe;
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;
use core::f32::consts::PI;

#[derive(Clone)]
pub struct StatTileStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub padding: f32,
    pub label_size: f32,
    /// shrinks if the figure would not fit
    pub value_size: f32,
    pub delta_size: f32,
    pub spark_height: f32,
    /// the line's thickness
    pub spark_width: f32,
    /// a themed panel behind the tile
    pub panel: bool,
    /// the built-in line, or the `sparkline` slot
    pub sparkline: bool,
    /// a dot on the newest value
    pub spark_dot: bool,
    pub spark_status: Status,
    /// alpha > 0 overrides spark_status
    pub spark_color: Color,
    pub format: CounterFormat,
    pub decimals: i32,
    pub prefix: String,
    pub suffix: String,
    pub rolling: bool,
    pub show_delta: bool,
    /// false for figures that should fall (errors, latency)
    pub up_is_good: bool,
    pub delta_decimals: i32,
    /// muted text after the delta ("this week")
    pub delta_note: String,
}

impl Default for StatTileStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            padding: 22.0,
            label_size: 20.0,
            value_size: 48.0,
            delta_size: 20.0,
            spark_height: 54.0,
            spark_width: 3.0,
            panel: true,
            sparkline: true,
            spark_dot: true,
            spark_status: Status::Accent,
            spark_color: Color::new(0.0, 0.0, 0.0, 0.0),
            format: CounterFormat::Integer,
            decimals: 1,
            prefix: String::new(),
            suffix: String::new(),
            rolling: false,
            show_delta: true,
            up_is_good: true,
            delta_decimals: 1,
            delta_note: String::new(),
        }
    }
}

/// One figure and its story: what it is, how much, which way it is going.
///
///   ui::StatTile tile;
///   tile.label = "Players online";
///   tile.set_bounds({96, 300, 280, 230});
///   tile.set_value(12480);
///   tile.set_delta(4.2f);                  // percent
///   tile.set_series(history);              // a std::span<const float>
#[derive(Clone)]
pub struct StatTile {
    pub style: StatTileStyle,
    pub label: String,
    /// replaces the built-in line
    pub sparkline: Option<Rc<dyn Fn(&Canvas<'_>, Rect)>>,
    bounds: Rect,
    counter: Counter,
    delta: f32,
    arrow: Bounce,
    series: Vec<f32>,
    previous: Vec<f32>,
    morph: Spring,
    reveal: Spring,
}

impl Default for StatTile {
    fn default() -> Self {
        Self {
            style: StatTileStyle::default(),
            label: String::new(),
            sparkline: None,
            bounds: Rect::new(0.0, 0.0, 280.0, 230.0),
            counter: Counter::default(),
            delta: 0.0,
            arrow: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            series: Vec::new(),
            previous: Vec::new(),
            morph: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            reveal: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        }
    }
}

impl StatTile {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_value(&mut self, value: f64, snap: bool) {
        self.sync();
        self.counter.set_value(value, snap);
    }

    pub fn value(&self) -> f64 {
        self.counter.value()
    }

    /// The change in percent; its sign picks the arrow and the colour.
    pub fn set_delta(&mut self, percent: f32) {
        let turned = (percent > 0.0) != (self.delta > 0.0) || (percent < 0.0) != (self.delta < 0.0);
        self.delta = percent;
        if turned && !self.style.base.reduced_motion {
            self.arrow.value = 1.4;
            self.arrow.velocity = 0.0;
        }
    }

    pub fn delta(&self) -> f32 {
        self.delta
    }

    /// The values of the built-in sparkline, oldest first. A series of the
    /// same length as the last one morphs into place; another length redraws.
    pub fn set_series(&mut self, values: &[f32]) {
        if !values.is_empty() && values.len() == self.series.len() {
            // Same length: every point travels from where it is drawn now.
            let t = clamp01(self.morph.value);
            for i in 0..self.series.len() {
                self.previous[i] = lerp(self.previous[i], self.series[i], t);
            }
            self.series = values.to_vec();
            self.morph.value = 0.0;
            self.morph.velocity = 0.0;
            return;
        }
        self.series = values.to_vec();
        self.previous = self.series.clone();
        self.morph.snap(1.0);
        self.reveal.value = 0.0;
        self.reveal.velocity = 0.0;
    }

    /// The figure, for reading its text in tests and tools.
    pub fn counter(&self) -> &Counter {
        &self.counter
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.counter.update(dt);
        self.arrow.update(
            dt,
            self.style.base.omega().clamp(14.0, 40.0),
            if self.style.base.reduced_motion {
                1.0
            } else {
                self.style.base.theme.damping.min(0.5)
            },
        );
        self.morph
            .update(dt, (self.style.base.omega() * 0.6).clamp(4.0, 60.0));
        self.reveal
            .update(dt, (self.style.base.omega() * 0.3).clamp(3.0, 60.0));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let in_ = self.bounds.inset(self.style.padding);
        paint.label(
            &fit_label(&paint, &self.label, self.style.label_size, in_.w),
            in_.x,
            in_.y + self.style.label_size * 0.8,
            self.style.label_size,
            theme.text_muted,
            Align::Left,
        );
        // The figure is the tile's own Counter wearing the tile's current style:
        // a copy, because draw() may not change the tile.
        let mut figure = self.counter.clone();
        figure.style.base = self.style.base;
        figure.style.format = self.style.format;
        figure.style.decimals = self.style.decimals;
        figure.style.rolling = self.style.rolling;
        figure.style.prefix = self.style.prefix.clone();
        figure.style.suffix = self.style.suffix.clone();
        figure.style.face = CounterFace::Heading;
        figure.style.size = self.style.value_size;
        let wanted = figure.width(&paint);
        if wanted > in_.w && wanted > 0.0 {
            figure.style.size = self.style.value_size * in_.w / wanted;
        }
        let value_top = in_.y + self.style.label_size * 1.45;
        let value_height = self.style.value_size * 1.12;
        figure.set_bounds(Rect::new(in_.x, value_top, in_.w, value_height));
        figure.draw(canvas);
        let mut bottom = value_top + value_height;
        if self.style.show_delta {
            let size = self.style.delta_size;
            let baseline = bottom + size * 1.05;
            let cy = baseline - size * 0.35;
            let up = self.delta > 0.0;
            let flat = self.delta == 0.0;
            let tone = if flat {
                theme.text_muted
            } else if up == self.style.up_is_good {
                theme.success
            } else {
                theme.danger
            };
            let arrow = size * 0.62 * self.arrow.value.max(0.0);
            let ax = in_.x + size * 0.36;
            if flat {
                list.line(ax - size * 0.25, cy, ax + size * 0.25, cy, 3.0, tone);
            } else {
                list.triangle(
                    Rect::new(ax - arrow * 0.58, cy - arrow * 0.5, arrow * 1.16, arrow),
                    tone,
                    0.0,
                    if up { 0.0 } else { PI },
                );
            }
            let text = format!(
                "{:+.digits$}%",
                self.delta,
                digits = self.style.delta_decimals.clamp(0, 3) as usize
            );
            let mut x = in_.x + size * 0.92;
            x += paint.label(&text, x, baseline, size, tone, Align::Left);
            if !self.style.delta_note.is_empty() {
                let room = in_.x + in_.w - x - 10.0;
                if room > 40.0 {
                    paint.body(
                        &fit_body(&paint, &self.style.delta_note, size, room),
                        x + 10.0,
                        baseline,
                        size,
                        theme.text_muted,
                        Align::Left,
                    );
                }
            }
            bottom = baseline + size * 0.3;
        }
        if !self.style.sparkline {
            return;
        }
        let spark_bottom = self.bounds.y + self.bounds.h - self.style.padding;
        let spark_top = (spark_bottom - self.style.spark_height).max(bottom + 8.0);
        let area = Rect::new(in_.x, spark_top, in_.w, spark_bottom - spark_top);
        if area.h < 12.0 {
            return;
        }
        if self.sparkline.is_some() {
            (self.sparkline.as_ref().unwrap())(canvas, area);
            return;
        }
        let count = self.series.len();
        if count < 2 {
            return;
        }
        let t = clamp01(self.morph.value);
        let mut low: f32 = 0.0;
        let mut high: f32 = 0.0;
        let mut values = vec![0.0; count];
        for i in 0..count {
            values[i] = lerp(self.previous[i], self.series[i], t);
            low = if i == 0 {
                values[i]
            } else {
                low.min(values[i])
            };
            high = if i == 0 {
                values[i]
            } else {
                high.max(values[i])
            };
        }
        let range = high - low;
        let margin = self.style.spark_width * 2.0 + 2.0; // room for the dot
        let point_x = |i: usize| -> f32 {
            area.x + margin + (area.w - 2.0 * margin) * i as f32 / (count - 1) as f32
        };
        let point_y = |i: usize| -> f32 {
            // A flat series draws through the middle.
            let level = if range > 0.000001 {
                (values[i] - low) / range
            } else {
                0.5
            };
            area.y + area.h - margin - (area.h - 2.0 * margin) * level
        };
        let ink = if self.style.spark_color.a > 0.0 {
            self.style.spark_color
        } else {
            status_color(theme, self.style.spark_status)
        };
        list.rounded_rect(
            Rect::new(area.x, area.y + area.h - 1.5, area.w, 1.5),
            0.0,
            theme.text_muted.with_alpha(0.22),
        );
        // The line draws itself from the oldest value to the newest.
        let drawn = clamp01(self.reveal.value) * (count - 1) as f32;
        let mut end_x = point_x(0);
        let mut end_y = point_y(0);
        let lit = theme.style == SurfaceStyle::Glow;
        {
            let mut i: usize = 0;
            while i + 1 < count {
                let part = clamp01(drawn - i as f32);
                if part <= 0.0 {
                    break;
                }
                let x0 = point_x(i);
                let y0 = point_y(i);
                end_x = lerp(x0, point_x(i + 1), part);
                end_y = lerp(y0, point_y(i + 1), part);
                if lit {
                    list.line(
                        x0,
                        y0,
                        end_x,
                        end_y,
                        self.style.spark_width * 3.0,
                        ink.with_alpha(0.22),
                    );
                }
                list.line(x0, y0, end_x, end_y, self.style.spark_width, ink);
                i += 1;
            }
        }
        if self.style.spark_dot {
            list.circle(
                end_x,
                end_y,
                self.style.spark_width * 2.0 + 1.0,
                solid_surface(theme),
            );
            list.circle(end_x, end_y, self.style.spark_width * 1.5, ink);
        }
    }

    fn sync(&mut self) {
        self.counter.style.base = self.style.base;
        self.counter.style.format = self.style.format;
        self.counter.style.decimals = self.style.decimals;
        self.counter.style.rolling = self.style.rolling;
    }
}

#[derive(Clone, Copy)]
pub struct EmptyStateStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub icon_size: f32,
    pub title_size: f32,
    pub body_size: f32,
    pub hint_size: f32,
    /// between icon, title, body and hint
    pub gap: f32,
    pub max_text_width: f32,
    /// of the body
    pub max_lines: i32,
    pub padding: f32,
    /// a themed panel behind it
    pub panel: bool,
    /// the icon drifts a few pixels while idle
    pub float_icon: bool,
}

impl Default for EmptyStateStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            icon_size: 96.0,
            title_size: 30.0,
            body_size: 22.0,
            hint_size: 22.0,
            gap: 16.0,
            max_text_width: 520.0,
            max_lines: 3,
            padding: 24.0,
            panel: false,
            float_icon: true,
        }
    }
}

/// "Nothing here yet", said kindly: an icon, a title, a line or two on what
/// would fill the space, and the button that does it.
#[derive(Clone)]
pub struct EmptyState {
    pub style: EmptyStateStyle,
    pub title: String,
    pub body: String,
    /// "Add a game"; empty for no hint
    pub action: String,
    /// the glyph before the action
    pub action_button: Button,
    /// replaces the built-in icon
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect)>>,
    bounds: Rect,
    age: f32,
    phase: f32,
}

impl Default for EmptyState {
    fn default() -> Self {
        Self {
            style: EmptyStateStyle::default(),
            title: String::new(),
            body: String::new(),
            action: String::new(),
            action_button: Button::Cross,
            icon: None,
            bounds: Rect::new(0.0, 0.0, 560.0, 360.0),
            age: 10.0,
            phase: 0.0,
        }
    }
}

impl EmptyState {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Replays the entrance.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.phase = (self.phase + dt) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let in_ = self.bounds.inset(self.style.padding);
        let cx = in_.cx();
        let width = self.style.max_text_width.min(in_.w);
        let lines = wrap_body(
            &paint,
            &self.body,
            self.style.body_size,
            width,
            self.style.max_lines,
        );
        let line_height = self.style.body_size * 1.36;
        let hint_height: f32 = 34.0;
        let mut total = self.style.icon_size;
        if !self.title.is_empty() {
            total += self.style.gap + self.style.title_size;
        }
        if !lines.is_empty() {
            total += self.style.gap * 0.6 + line_height * lines.len() as f32;
        }
        if !self.action.is_empty() {
            total += self.style.gap + hint_height;
        }
        let mut y = in_.cy() - total * 0.5;
        // The parts arrive one after the other, each rising a little.
        let part: Cell<i32> = Cell::new(0);
        let begin = || {
            let shown = if self.style.base.reduced_motion {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, part.get(), 0.07, 0.36)
            };
            part.set(part.get() + 1);
            list.push_opacity(shown);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.style.base.reduced_motion {
                    0.0
                } else {
                    14.0 * (1.0 - shown)
                },
            );
        };
        let end = || {
            list.pop_transform();
            list.pop_opacity();
        };
        begin();
        {
            let size = self.style.icon_size;
            let drift = if self.style.float_icon && !self.style.base.reduced_motion {
                4.0 * (breathe(self.phase, 3.6) - 0.5)
            } else {
                0.0
            };
            let area = Rect::new(cx - size * 0.5, y + drift, size, size);
            if self.icon.is_some() {
                (self.icon.as_ref().unwrap())(canvas, area);
            } else {
                // An open, empty box on a quiet disc.
                let round = theme.corner == Corner::Round && theme.radius >= 2.0;
                let quiet = theme.text_muted;
                let mid = area.cy();
                paint.fill(
                    area,
                    if round { size * 0.5 } else { 0.0 },
                    quiet.with_alpha(0.12),
                );
                let box_ = Rect::new(
                    cx - size * 0.24,
                    mid - size * 0.02,
                    size * 0.48,
                    size * 0.24,
                );
                let pen = (size * 0.035).max(2.5);
                paint.stroke(box_, theme.radius.min(5.0), pen, quiet);
                list.line(
                    box_.x,
                    box_.y,
                    box_.x - size * 0.09,
                    box_.y - size * 0.13,
                    pen,
                    quiet,
                );
                list.line(
                    box_.x + box_.w,
                    box_.y,
                    box_.x + box_.w + size * 0.09,
                    box_.y - size * 0.13,
                    pen,
                    quiet,
                );
                for i in -1_i32..=1 {
                    list.circle(
                        cx + i as f32 * size * 0.1,
                        mid - size * 0.2,
                        pen * 0.75,
                        quiet.with_alpha(0.6),
                    );
                }
            }
            y += size;
        }
        end();
        if !self.title.is_empty() {
            begin();
            y += self.style.gap + self.style.title_size;
            paint.label(
                &fit_label(&paint, &self.title, self.style.title_size, width),
                cx,
                y - self.style.title_size * 0.2,
                self.style.title_size,
                theme.text,
                Align::Center,
            );
            end();
        }
        if !lines.is_empty() {
            begin();
            y += self.style.gap * 0.6;
            for line in &lines {
                paint.body(
                    line,
                    cx,
                    y + self.style.body_size,
                    self.style.body_size,
                    theme.text_muted,
                    Align::Center,
                );
                y += line_height;
            }
            end();
        }
        if !self.action.is_empty() {
            begin();
            y += self.style.gap;
            let glyph: f32 = 32.0;
            let button = if self.action_button == Button::None {
                0.0
            } else {
                button_width(self.action_button, glyph) + 10.0
            };
            let text = paint.label_width(&self.action, self.style.hint_size);
            let x = cx - (button + text) * 0.5;
            let cy = y + hint_height * 0.5;
            if self.action_button != Button::None {
                draw_button(
                    list,
                    canvas.fonts,
                    &(if theme.dark {
                        GlyphStyle::dark()
                    } else {
                        GlyphStyle::light()
                    }),
                    self.action_button,
                    x,
                    cy,
                    glyph,
                );
            }
            paint.label(
                &self.action,
                x + button,
                cy + self.style.hint_size * 0.35,
                self.style.hint_size,
                theme.text,
                Align::Left,
            );
            end();
        }
    }
}

/// Greedy word wrap in the theme's body face. The painter scales that face
/// per theme, so the widths must come from the painter too.
fn wrap_once(
    paint: &Painter<'_>,
    text: &str,
    size: f32,
    width: f32,
    max_lines: i32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut at: usize = 0;
    while at < text.len() && max_lines > 0 {
        while at < text.len() && text.as_bytes()[at] == b' ' {
            at += 1;
        }
        if at >= text.len() {
            break;
        }
        let mut end = text[at..].find(' ').map_or(usize::MAX, |found| found + at);
        if end == usize::MAX {
            end = text.len();
        }
        let word = text[at..at + (end - at)].to_string();
        let joined = if current.is_empty() {
            word.clone()
        } else {
            format!("{} {}", current, word)
        };
        if current.is_empty() || paint.body_width(&joined, size) <= width {
            current = joined.clone();
            at = end;
            continue;
        }
        if lines.len() as i32 + 1 >= max_lines {
            // The last line takes the rest and ends in an ellipsis.
            lines.push(fit_body(
                paint,
                &format!("{} {}", current, (&text[at..])),
                size,
                width,
            ));
            return lines;
        }
        lines.push(core::mem::take(&mut current));
    }
    if !current.is_empty() {
        lines.push(fit_body(paint, &current, size, width));
    }
    lines
}

/// The same, with lines of similar length: wrapping to the full width often
/// leaves one word alone on the last line. The narrowest width that keeps the
/// number of lines gives a block that looks set, not spilled.
fn wrap_body(
    paint: &Painter<'_>,
    text: &str,
    size: f32,
    width: f32,
    max_lines: i32,
) -> Vec<String> {
    let mut best = wrap_once(paint, text, size, width, max_lines);
    if best.len() < 2 {
        return best;
    }
    for step in 1_i32..=10 {
        let narrower = width * (1.0 - 0.05 * step as f32);
        let lines = wrap_once(paint, text, size, narrower, max_lines + 1);
        if lines.len() != best.len() {
            break;
        }
        best = lines;
    }
    best
}
