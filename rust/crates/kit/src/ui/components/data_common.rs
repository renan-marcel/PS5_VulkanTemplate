// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: what the data components share.
//!
//! Table, DetailList, Timeline, the charts, Calendar and the status widgets
//! all show figures and all sit either on a themed panel or straight on the
//! page. They share the face numbers are set in, the two text colours of each
//! ground, the colours of chart series and the small bubble a readout uses.

use crate::core::tween::clamp01;
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Highlight, HighlightKind, HighlightStyle,
};
use crate::ui::components::progress::solid_surface;
use crate::ui::fonts::text;
use crate::ui::theme::{Corner, FontRole, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::PI;

/// Figures that change or line up in a column are set in the monospaced face
/// so they do not jitter. A theme whose label face is a bitmap or handwriting
/// keeps its own face: a second face would break its look, and the bitmap one
/// is monospaced already.
pub fn number_width(paint: &Painter<'_>, text: &str, size: f32) -> f32 {
    if own_face(paint.theme()) {
        return paint.label_width(text, size);
    }
    paint.font(FontRole::Mono).measure(text, size * 0.92, 0.0)
}

pub fn draw_number(
    paint: &Painter<'_>,
    list: &DrawList,
    words: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    if own_face(paint.theme()) {
        return paint.label(words, x, baseline, size, color, align);
    }
    text(
        list,
        paint.font(FontRole::Mono),
        words,
        x,
        baseline,
        size * 0.92,
        color,
        align,
        0.0,
    )
}

pub fn fit_number(paint: &Painter<'_>, text: &str, size: f32, width: f32) -> String {
    if number_width(paint, text, size) <= width {
        return text.to_string();
    }
    let mut cut = text.to_string();
    while !cut.is_empty() {
        cut.pop();
        if number_width(paint, &format!("{}...", cut), size) <= width {
            break;
        }
    }
    format!("{}...", cut)
}

/// A value as short text: 950, 1.2k, 3.4M. decimals < 0 picks none for whole
/// numbers and one otherwise.
pub fn format_value(value: f64, mut decimals: i32) -> String {
    let size = value.abs();
    let mut scaled = value;
    let mut suffix = "";
    if size >= 1000000.0 {
        scaled = value / 1000000.0;
        suffix = "M";
    } else if size >= 1000.0 {
        scaled = value / 1000.0;
        suffix = "k";
    }
    if decimals < 0 {
        decimals = if (scaled - scaled.round()).abs() < 0.05 {
            0
        } else {
            1
        };
    }
    let text = format!(
        "{:.digits$}{}",
        scaled,
        suffix,
        digits = decimals.clamp(0, 6) as usize
    );
    text
}

/// The two text colours of where a component sits: on a themed panel, or on
/// the page (some themes use other text colours there).
#[derive(Clone, Copy, Default)]
pub struct Inks {
    pub text: Color,
    pub muted: Color,
}

impl Inks {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        text: Color::DEFAULT,
        muted: Color::DEFAULT,
    };
}

pub fn inks(paint: &Painter<'_>, on_panel: bool) -> Inks {
    if on_panel {
        return Inks {
            text: paint.theme().text,
            muted: paint.theme().text_muted,
        };
    }
    Inks {
        text: paint.page_text(),
        muted: paint.page_text_muted(),
    }
}

/// The opaque colour under a component: the panel's surface or the page.
pub fn ground_color(theme: &Theme, on_panel: bool) -> Color {
    if on_panel {
        return solid_surface(theme);
    }
    Color::new(theme.page.r, theme.page.g, theme.page.b, 1.0)
}

/// A hairline colour that shows on that ground in every theme.
pub fn rule_color(paint: &Painter<'_>, on_panel: bool, strength: f32) -> Color {
    inks(paint, on_panel).muted.with_alpha(0.24 * strength)
}

/// The nth colour for a chart series, a storage category or a calendar mark:
/// the theme's primary, accent, success, warning and danger colours and mixes
/// of them, with duplicates removed (many themes use one colour for primary
/// and accent) and anything too close to the ground pulled toward the text
/// colour until it shows.
pub fn series_color(theme: &Theme, index: i32, on_panel: bool) -> Color {
    let ground = ground_color(theme, on_panel);
    let primary = visible_on(theme, theme.primary, on_panel);
    let accent = opaque(ground, theme.accent);
    let candidates = [
        primary,
        accent,
        theme.success,
        theme.warning,
        theme.danger,
        mix(primary, opaque(ground, theme.text), 0.5),
        mix(accent, theme.danger, 0.5),
        mix(theme.success, primary, 0.5),
    ];

    let mut chosen = [Color::DEFAULT; 8];
    let mut count: i32 = 0;
    for &candidate in &candidates {
        let c = pull_to_text(theme, ground, opaque(ground, candidate), on_panel);
        let mut fresh = true;
        for i in 0..count {
            fresh = fresh && distance(chosen[i as usize], c) > 0.25;
        }
        if fresh {
            chosen[({
                let before = count;
                count += 1;
                before
            }) as usize] = c;
        }
    }
    if count == 0 {
        return opaque(ground, theme.text);
    }
    let wanted = index.max(0);
    let base = chosen[(wanted % count) as usize];
    // Past the end of the palette the colours come round again, paler.
    let lap = wanted / count;
    if lap == 0 {
        base
    } else {
        mix(base, ground, (0.3 * lap as f32).min(0.6))
    }
}

/// `color` made visible on the ground, by the same rule.
pub fn visible_on(theme: &Theme, color: Color, on_panel: bool) -> Color {
    let ground = ground_color(theme, on_panel);
    let solid = opaque(ground, color);
    // A primary that is a pale tint (a hand-drawn theme's buttons) carries
    // its real colour in the text drawn on it.
    if distance(color, theme.primary) < 0.01
        && (luminance(solid) - luminance(ground)).abs() < CONTRAST
    {
        return pull_to_text(theme, ground, opaque(ground, theme.on_primary), on_panel);
    }
    pull_to_text(theme, ground, solid, on_panel)
}

/// Draws a component's gliding highlight. `active` is 0..1: how much the
/// component has the screen's focus. Without it the highlight stays as a faint
/// reminder of where the focus will return; a filled plate does not fade well
/// (half a plate is mud), so there it gives way to a tint.
pub fn draw_focus(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    highlight: &Highlight,
    mut look: HighlightStyle,
    mut active: f32,
    amount: f32,
) {
    active = clamp01(active);
    if look.kind != HighlightKind::Fill {
        highlight.draw(canvas, style, look, (0.3 + 0.7 * active) * amount);
        return;
    }
    highlight.draw(canvas, style, look, active * amount);
    look.kind = HighlightKind::Tint;
    highlight.draw(canvas, style, look, (1.0 - active) * 0.6 * amount);
}

/// How visible a row is in a scrolling view: 1 when all of it shows, 0 until
/// `hidden` of it does (half a line of text is worse than none), fading in
/// between. hidden <= 0 never fades.
pub fn row_visibility(row: Rect, view: Rect, hidden: f32) -> f32 {
    if hidden <= 0.0 || row.h <= 0.0 {
        return 1.0;
    }
    let shown = (row.y + row.h - view.y).min(view.y + view.h - row.y) / row.h.min(view.h);
    let from = hidden.min(0.9);
    clamp01((shown - from) / (0.97 - from))
}

/// A block in the theme's material: bars of a chart, segments of a capacity
/// bar. Glossy themes shade it, lit themes make it glow, outlined languages
/// (brutal, pixel, sketch) frame it.
pub fn draw_block(canvas: &Canvas<'_>, theme: &Theme, r: Rect, radius: f32, color: Color) {
    if r.w < 0.5 || r.h < 0.5 || color.a <= 0.0 {
        return;
    }
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, 0);
    let corner = radius.min(r.w.min(r.h) * 0.5);
    if theme.style == SurfaceStyle::Gloss {
        let light = mix(color, Color::new(1.0, 1.0, 1.0, color.a), 0.25);
        let dark = mix(color, Color::new(0.0, 0.0, 0.0, color.a), 0.15);
        list.gradient_rect(r, corner, light, dark);
        list.gradient_rect(
            Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h * 0.45),
            corner,
            theme.light.with_alpha(color.a),
            theme.light.with_alpha(0.1 * color.a),
        );
        return;
    }
    if theme.style == SurfaceStyle::Glow {
        list.glow(r, corner, 10.0, color.with_alpha(0.45));
    }
    paint.fill(r, corner, color);
    let framed = theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Pixel
        || theme.style == SurfaceStyle::Sketch;
    let line = theme.border.min(3.0);
    if framed && r.w.min(r.h) > 2.0 * line + 2.0 {
        paint.stroke(r, corner, line, theme.outline.with_alpha(color.a));
    }
}

/// A dot in the theme's shape: round, or square in square languages.
pub fn draw_marker(
    canvas: &Canvas<'_>,
    theme: &Theme,
    cx: f32,
    cy: f32,
    radius: f32,
    color: Color,
) {
    if theme.corner == Corner::Round && theme.radius >= 2.0 {
        canvas.list.circle(cx, cy, radius, color);
    } else {
        canvas.list.rounded_rect(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            0.0,
            color,
        );
    }
}

/// A small bubble in the text colour with one line of text, centred on cx
/// with its lower edge at `bottom`, kept inside `keep`. amount fades it and
/// lets it rise a few pixels. It is what a focused bar, point or slice says.
pub fn draw_readout(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    text: &str,
    cx: f32,
    bottom: f32,
    size: f32,
    keep: Rect,
    amount: f32,
) {
    if amount <= 0.01 || text.is_empty() {
        return;
    }
    let theme = &style.theme;
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, 0);
    // The text colour made opaque is the one fill certain to stand out from
    // whatever the chart drew under the bubble, in any theme.
    let fill = opaque(
        Color::new(theme.page.r, theme.page.g, theme.page.b, 1.0),
        theme.text,
    );
    let ink = Painter::on(fill);
    let pad = size * 0.6;
    let width = paint.label_width(text, size) + 2.0 * pad;
    let height = size + 16.0;
    const POINTER: f32 = 7.0;
    let mut bubble = Rect::new(cx - width * 0.5, bottom - POINTER - height, width, height);
    bubble.x = bubble
        .x
        .max(keep.x)
        .min(keep.x.max(keep.x + keep.w - width));
    bubble.y = bubble.y.max(keep.y);
    let rise = if style.reduced_motion {
        0.0
    } else {
        8.0 * (1.0 - amount)
    };
    list.push_opacity(clamp01(amount));
    list.push_transform(1.0, 0.0, 0.0, 0.0, rise);
    paint.fill(bubble, theme.radius.min(8.0), fill);
    let tip = cx.max(bubble.x + 12.0).min(bubble.x + bubble.w - 12.0);
    list.triangle(
        Rect::new(
            tip - POINTER,
            bubble.y + bubble.h - 1.0,
            2.0 * POINTER,
            POINTER + 1.0,
        ),
        fill,
        0.0,
        PI,
    );
    paint.label(
        text,
        bubble.cx(),
        bubble.cy() + size * 0.35,
        size,
        ink,
        Align::Center,
    );
    list.pop_transform();
    list.pop_opacity();
}

fn own_face(theme: &Theme) -> bool {
    theme.label == FontRole::Pixel || theme.label == FontRole::Hand
}

fn luminance(c: Color) -> f32 {
    0.299 * c.r + 0.587 * c.g + 0.114 * c.b
}

fn opaque(ground: Color, c: Color) -> Color {
    let mixed = mix(ground, c, clamp01(c.a));
    Color::new(mixed.r, mixed.g, mixed.b, 1.0)
}

fn distance(a: Color, b: Color) -> f32 {
    (a.r - b.r)
        .abs()
        .max((a.g - b.g).abs())
        .max((a.b - b.b).abs())
}

/// How far apart in lightness a mark and its ground must be to read as a
/// shape from the sofa. Hue alone does not carry at that distance.
const CONTRAST: f32 = 0.17;
fn pull_to_text(theme: &Theme, ground: Color, mut c: Color, on_panel: bool) -> Color {
    // Toward the text that reads on this ground: a theme's page may be dark
    // where its panels are light.
    let text = opaque(
        ground,
        if !on_panel && theme.page_text.a > 0.0 {
            theme.page_text
        } else {
            theme.text
        },
    );
    {
        let mut i: i32 = 0;
        while i < 3 && (luminance(c) - luminance(ground)).abs() < CONTRAST {
            c = mix(c, text, 0.4);
            i += 1;
        }
    }
    c
}
