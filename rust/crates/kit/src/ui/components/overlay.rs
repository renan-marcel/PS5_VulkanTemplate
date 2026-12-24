// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: what the overlay components share.
//!
//! Dialog, Sheet, ToastStack and Tooltip all float above a screen. They share
//! a panel that stays readable whatever is behind it, the status symbols and
//! text wrapped in the theme's own faces.

use crate::core::tween::clamp01;
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::ui::components::component::Canvas;
use crate::ui::pixel_font::pixel_text_width;
use crate::ui::theme::{Corner, FontRole, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

/// What an overlay reports. The colour comes from the theme: primary for info
/// and question, and the theme's success, warning and danger colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum StatusKind {
    #[default]
    None,
    Info,
    Success,
    Warning,
    Danger,
    Question,
}

impl StatusKind {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Info,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Question,
    ];
}

pub fn status_color(theme: &Theme, kind: StatusKind) -> Color {
    match kind {
        StatusKind::Success => theme.success,
        StatusKind::Warning => theme.warning,
        StatusKind::Danger => theme.danger,
        _ => Color::new(theme.primary.r, theme.primary.g, theme.primary.b, 1.0),
    }
}

/// A status symbol drawn from shapes, `size` across, centred on (cx, cy).
/// Stroke-only themes get an outlined symbol, square themes a square plate.
pub fn draw_status_icon(
    canvas: &Canvas<'_>,
    theme: &Theme,
    kind: StatusKind,
    cx: f32,
    cy: f32,
    size: f32,
) {
    if kind == StatusKind::None || size <= 0.0 {
        return;
    }
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, 0);
    let color = status_color(theme, kind);
    let strokes = stroke_only(theme);
    let half = size * 0.5;
    let pen = (size * 0.085).max(3.0);
    let edge = (size * 0.06).max(2.5);
    // On a filled plate the symbol takes whichever of black and white reads;
    // on an outlined one it is the status colour itself.
    let ink = if strokes { color } else { Painter::on(color) };
    if kind == StatusKind::Warning {
        // The triangle's centre of mass sits low: the mark moves with it.
        let plate = Rect::new(cx - half, cy - size * 0.46, size, size * 0.92);
        list.triangle(plate, color, if strokes { edge } else { 0.0 }, 0.0);
        let y = cy + size * 0.07;
        list.line(cx, y - size * 0.16, cx, y + size * 0.07, pen, ink);
        list.circle(cx, y + size * 0.23, pen * 0.62, ink);
        return;
    }
    let square = theme.corner != Corner::Round || theme.radius < 2.0;
    if square {
        let plate = Rect::new(cx - half, cy - half, size, size);
        let radius = theme.radius.min(half);
        if strokes {
            paint.stroke(plate, radius, edge, color);
        } else {
            paint.fill(plate, radius, color);
        }
    } else if strokes {
        list.ring(cx, cy, half, edge, color);
    } else {
        list.circle(cx, cy, half, color);
    }
    match kind {
        StatusKind::Info => {
            list.circle(cx, cy - size * 0.21, pen * 0.66, ink);
            list.line(cx, cy - size * 0.03, cx, cy + size * 0.23, pen, ink);
        }
        StatusKind::Success => {
            list.line(
                cx - size * 0.21,
                cy + size * 0.02,
                cx - size * 0.06,
                cy + size * 0.17,
                pen,
                ink,
            );
            list.line(
                cx - size * 0.06,
                cy + size * 0.17,
                cx + size * 0.22,
                cy - size * 0.15,
                pen,
                ink,
            );
        }
        StatusKind::Danger => {
            let reach = size * 0.17;
            list.line(cx - reach, cy - reach, cx + reach, cy + reach, pen, ink);
            list.line(cx + reach, cy - reach, cx - reach, cy + reach, pen, ink);
        }
        StatusKind::Question => {
            // A hook from nine o'clock round to five, a short stem and a dot.
            let hook = size * 0.15;
            let hook_cy = cy - size * 0.11;
            list.arc(cx, hook_cy, hook + pen * 0.5, pen, 4.712389, 4.1, ink, true);
            list.line(
                cx + hook * 0.45,
                hook_cy + hook * 0.9,
                cx,
                cy + size * 0.11,
                pen,
                ink,
            );
            list.circle(cx, cy + size * 0.28, pen * 0.66, ink);
        }
        _ => {}
    }
}

/// `color` as it looks on top of `base`, made opaque.
pub fn opaque_over(base: Color, color: Color) -> Color {
    let mixed = mix(base, color, clamp01(color.a));
    Color::new(mixed.r, mixed.g, mixed.b, 1.0)
}

/// The panel of something that floats. Frosted, it shows the blurred screen
/// behind it (canvas.glass) under a tint of the surface colour; that needs a
/// glass texture and a theme with round corners, and falls back to solid
/// otherwise. Solid, it is the theme's own panel made opaque, so a theme with
/// translucent surfaces still hides what is under an overlay.
/// radius < 0 uses the theme's card radius; tint is the opacity of the frost.
pub fn draw_overlay_panel(
    canvas: &Canvas<'_>,
    theme: &Theme,
    r: Rect,
    frosted: bool,
    tint: f32,
    radius: f32,
) {
    let list = canvas.list;
    let corner = (if radius < 0.0 {
        theme.radius_card
    } else {
        radius
    })
    .min(r.w.min(r.h) * 0.5);
    let frost = frosted && can_frost(canvas, theme);
    if frost && theme.style == SurfaceStyle::Glass {
        // The theme's own surface already is frosted glass.
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        paint.surface(r, corner, theme.surface, theme.outline, 1.0, -1.0);
        return;
    }
    let paint = Painter::new(list, canvas.fonts, theme, 0);
    let solid = opaque_over(theme.page, theme.surface);
    if frost {
        if theme.shadow.a > 0.0 {
            list.shadow(
                Rect::new(r.x, r.y + theme.shadow_offset, r.w, r.h),
                corner,
                theme.shadow_blur.max(24.0),
                theme.shadow,
            );
        }
        list.glass(canvas.glass, r, corner, Color::new(1.0, 1.0, 1.0, 1.0));
        paint.fill(r, corner, solid.with_alpha(clamp01(tint)));
        paint.stroke(r, corner, theme.border.max(1.5), theme.outline);
        return;
    }
    // Flat languages keep their buttons flat but may still float a card
    // (Painter::panel does the same).
    if theme.style == SurfaceStyle::Flat && theme.shadow.a > 0.0 && theme.shadow_blur > 0.0 {
        list.shadow(
            Rect::new(r.x, r.y + theme.shadow_offset, r.w, r.h),
            corner,
            theme.shadow_blur,
            theme.shadow,
        );
    }
    paint.surface(r, corner, solid, theme.outline, 1.0, -1.0);
}

/// Width of a heading as Painter::heading draws it (the painter cannot say).
pub fn heading_width(canvas: &Canvas<'_>, theme: &Theme, text: &str, size: f32) -> f32 {
    // Mirrors Painter::heading, face by face.
    let paint = Painter::new(canvas.list, canvas.fonts, theme, 0);
    if theme.heading == FontRole::Pixel {
        if canvas.fonts.pixel.font.is_empty() {
            return pixel_text_width(text, size * 0.66);
        }
        return canvas
            .fonts
            .pixel
            .measure(text, Painter::pixel_em(size * 0.7), 0.0);
    }
    if theme.heading == FontRole::Hand {
        return paint.font(theme.heading).measure(text, size * 1.16, 0.0);
    }
    paint.font(theme.heading).measure(text, size, 0.0)
}

/// Text broken into at most max_lines lines no wider than width, in the face
/// Painter::body / Painter::heading / Painter::label uses. A '\n' forces a
/// break; the last line ends in "..." when text was left over.
pub fn wrap_body(
    paint: &Painter<'_>,
    text: &str,
    size: f32,
    width: f32,
    max_lines: i32,
) -> Vec<String> {
    wrap(text, width, max_lines, &|s: &str| -> f32 {
        paint.body_width(s, size)
    })
}

pub fn wrap_heading(
    canvas: &Canvas<'_>,
    theme: &Theme,
    text: &str,
    size: f32,
    width: f32,
    max_lines: i32,
) -> Vec<String> {
    wrap(text, width, max_lines, &|s: &str| -> f32 {
        heading_width(canvas, theme, s, size)
    })
}

fn stroke_only(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Outline || theme.style == SurfaceStyle::Glow
}

/// Frost needs a rounded shape (the blurred copy cannot be chamfered or
/// notched) and a surface construction that is a plain fill.
fn can_frost(canvas: &Canvas<'_>, theme: &Theme) -> bool {
    if canvas.glass == 0 || theme.corner != Corner::Round {
        return false;
    }
    theme.style == SurfaceStyle::Glass
        || theme.style == SurfaceStyle::Flat
        || theme.style == SurfaceStyle::Soft
        || theme.style == SurfaceStyle::Outline
        || theme.style == SurfaceStyle::Glow
}

/// Removes whole UTF-8 characters from the end until the line and "..." fit.
fn ellipsize(mut line: String, width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    while !line.is_empty() && measure(&format!("{}...", line)) > width {
        line.pop();
        while line.ends_with(' ') {
            line.pop();
        }
    }
    format!("{}...", line)
}

/// Greedy word wrap. Measuring is the caller's, so one routine serves every
/// face a theme may pick for its body, label and heading.
fn wrap(text: &str, width: f32, max_lines: i32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if max_lines <= 0 {
        return lines;
    }
    let limit = max_lines as usize;
    let mut line = String::new();
    let mut cut = false; // text was left over after the last line
    let mut at: usize = 0;
    while at < text.len() {
        let c = text.as_bytes()[at];
        if c == b' ' {
            at += 1;
            continue;
        }
        if c == b'\n' {
            if lines.len() + 1 >= limit {
                cut = at + 1 < text.len();
                break;
            }
            lines.push(core::mem::take(&mut line));
            at += 1;
            continue;
        }
        let end = text[at..]
            .find([' ', '\n'])
            .map_or(text.len(), |length| at + length);
        let word = &text[at..end];
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", line, word)
        };
        if line.is_empty() || measure(&candidate) <= width {
            line = candidate;
        } else {
            if lines.len() + 1 >= limit {
                cut = true;
                break;
            }
            lines.push(line);
            line = word.to_string();
        }
        at = end;
    }
    if !line.is_empty() || cut {
        lines.push(line);
    }
    {
        let mut i: usize = 0;
        while i < lines.len() {
            let last = i + 1 == lines.len();
            // A single word wider than the column is cut as well.
            if last && cut || measure(&lines[i]) > width {
                lines[i] = ellipsize(lines[i].clone(), width, measure);
            }
            i += 1;
        }
    }
    lines
}
