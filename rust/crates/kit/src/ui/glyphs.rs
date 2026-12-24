// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Controller button glyphs and on-screen hint rows.

use crate::gfx::draw_list::{Color, DrawList, Rect};
use crate::gfx::font::Align;
use crate::ui::fonts::{FontRef, Fonts, text};

/// Every controller input the hints show. The glyphs are drawn from shapes,
/// so they stay sharp at any size and take the colours of the active design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    #[default]
    None,
    Cross,
    Circle,
    Square,
    Triangle,
    L1,
    R1,
    L2,
    R2,
    Options,
    LeftStick,
    RightStick,
    Dpad,
    Touchpad,
}

impl Button {
    /// Every value, in order.
    pub const ALL: [Self; 14] = [
        Self::None,
        Self::Cross,
        Self::Circle,
        Self::Square,
        Self::Triangle,
        Self::L1,
        Self::R1,
        Self::L2,
        Self::R2,
        Self::Options,
        Self::LeftStick,
        Self::RightStick,
        Self::Dpad,
        Self::Touchpad,
    ];
}

/// How glyphs are coloured. dark() suits dark screens, light() light ones;
/// mono() draws the face symbols in the ink colour for strict palettes.
#[derive(Clone, Copy)]
pub struct GlyphStyle {
    /// the button's cap
    pub body: Color,
    /// its outline
    pub edge: Color,
    /// lettering and symbols
    pub ink: Color,
    /// the text beside a glyph in a hint row
    pub label: Color,
    /// face symbols in their DualSense colours
    pub tinted_faces: bool,
}

impl GlyphStyle {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        body: Color::DEFAULT,
        edge: Color::DEFAULT,
        ink: Color::DEFAULT,
        label: Color::DEFAULT,
        tinted_faces: true,
    };
}

impl Default for GlyphStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl GlyphStyle {
    pub fn dark() -> GlyphStyle {
        GlyphStyle {
            body: Color::rgb(0x11131f, 0.92),
            edge: Color::rgb(0x6c7196, 0.9),
            ink: Color::rgb(0xe4e3f5, 1.0),
            label: Color::rgb(0xf5f3ff, 0.86),
            tinted_faces: true,
        }
    }

    pub fn light() -> GlyphStyle {
        GlyphStyle {
            body: Color::rgb(0x1b1d2b, 1.0),
            edge: Color::rgb(0x1b1d2b, 0.0),
            ink: Color::rgb(0xf4f1ea, 1.0),
            label: Color::rgb(0x1b1d2b, 0.8),
            tinted_faces: true,
        }
    }

    pub fn mono(ink: Color, body: Color) -> GlyphStyle {
        GlyphStyle {
            body,
            edge: ink.with_alpha(0.7),
            ink,
            label: ink.with_alpha(0.85),
            tinted_faces: false,
        }
    }
}

/// Width of a glyph drawn at the given height.
pub fn button_width(button: Button, size: f32) -> f32 {
    match button {
        Button::L1 | Button::R1 => size * 1.45,
        Button::L2 | Button::R2 => size * 1.3,
        Button::Options => size * 1.05,
        Button::Touchpad => size * 1.6,
        Button::None => 0.0,
        _ => size,
    }
}

/// Draws a glyph with its left edge at x, vertically centred on cy.
pub fn draw_button(
    list: &DrawList,
    fonts: &Fonts,
    style: &GlyphStyle,
    button: Button,
    x: f32,
    cy: f32,
    size: f32,
) {
    let w = button_width(button, size);
    let cx = x + w * 0.5;
    match button {
        Button::None => {}
        Button::Cross | Button::Circle | Button::Square | Button::Triangle => {
            face(list, style, button, cx, cy, size);
        }
        Button::L1 | Button::R1 => {
            // Bumper: a low, wide key with a bright top lip.
            let h = size * 0.74;
            let r = Rect::new(x, cy - h * 0.5, w, h);
            list.bordered_rect(r, h * 0.34, style.body, 1.5, style.edge);
            list.line(
                x + h * 0.45,
                r.y + 3.0,
                x + w - h * 0.45,
                r.y + 3.0,
                2.0,
                style.ink.with_alpha(0.5),
            );
            label(
                list,
                fonts,
                style,
                if button == Button::L1 { "L1" } else { "R1" },
                cx,
                cy + 1.0,
                size * 0.4,
            );
        }
        Button::L2 | Button::R2 => {
            // Trigger: taller, with a lit, rounded top like the DualSense trigger.
            let h = size * 0.92;
            let r = Rect::new(x, cy - h * 0.5, w, h);
            list.bordered_rect(r, h * 0.32, style.body, 1.5, style.edge);
            list.rounded_rect(
                Rect::new(x + 4.0, r.y + 4.0, w - 8.0, h * 0.24),
                h * 0.12,
                style.ink.with_alpha(0.16),
            );
            label(
                list,
                fonts,
                style,
                if button == Button::L2 { "L2" } else { "R2" },
                cx,
                cy + 3.0,
                size * 0.4,
            );
        }
        Button::Options => {
            // Options: a small pill carrying the three-line menu mark.
            let h = size * 0.7;
            list.bordered_rect(
                Rect::new(x, cy - h * 0.5, w, h),
                h * 0.5,
                style.body,
                1.5,
                style.edge,
            );
            let half = w * 0.2;
            let stroke = size * 0.07;
            for i in -1_i32..=1 {
                let y = cy + i as f32 * size * 0.13;
                list.line(cx - half, y, cx + half, y, stroke, style.ink);
            }
        }
        Button::LeftStick => {
            stick(list, fonts, style, "L", cx, cy, size);
        }
        Button::RightStick => {
            stick(list, fonts, style, "R", cx, cy, size);
        }
        Button::Dpad => {
            let half = size * 0.5;
            list.circle(cx, cy, half, style.body);
            list.ring(cx, cy, half - 1.0, 1.5, style.edge);
            let arm = size * 0.3;
            let thick = size * 0.2;
            list.rounded_rect(
                Rect::new(cx - thick * 0.5, cy - arm, thick, arm * 2.0),
                thick * 0.3,
                style.ink,
            );
            list.rounded_rect(
                Rect::new(cx - arm, cy - thick * 0.5, arm * 2.0, thick),
                thick * 0.3,
                style.ink,
            );
            list.circle(cx, cy, thick * 0.22, style.body);
        }
        Button::Touchpad => {
            let h = size * 0.72;
            list.bordered_rect(
                Rect::new(x, cy - h * 0.5, w, h),
                h * 0.22,
                style.body,
                1.5,
                style.edge,
            );
            list.line(cx, cy - h * 0.3, cx, cy + h * 0.3, 1.5, style.edge);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Hint {
    pub button: Button,
    pub label: &'static str,
    /// pairs such as L2 / R2
    pub second: Button,
}

impl Hint {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        button: Button::None,
        label: "",
        second: Button::None,
    };
}

impl Default for Hint {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Geometry of a hint row: glyph height, text size and the centre line.
#[derive(Clone, Copy)]
pub struct HintLayout<'a> {
    pub size: f32,
    pub text_size: f32,
    pub cy: f32,
    pub item_gap: f32,
    /// label face; the regular one when null
    pub font: Option<&'a FontRef>,
}

impl<'a> HintLayout<'a> {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        size: 40.0,
        text_size: 26.0,
        cy: 1010.0,
        item_gap: 44.0,
        font: None,
    };
}

impl Default for HintLayout<'_> {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The width draw_hints would draw, for placing a plate behind the row.
pub fn measure_hints(fonts: &Fonts, hints: &[Hint], count: i32, layout: HintLayout<'_>) -> f32 {
    let face = if layout.font.is_some() {
        layout.font.unwrap()
    } else {
        &fonts.regular
    };
    let mut total: f32 = 0.0;
    for i in 0..count {
        let h = hints[i as usize];
        total += button_width(h.button, layout.size)
            + ICON_GAP
            + face.measure(h.label, layout.text_size, 0.0);
        if h.second != Button::None {
            total += PAIR_GAP + button_width(h.second, layout.size);
        }
        if i + 1 < count {
            total += layout.item_gap;
        }
    }
    total
}

/// Draws a row of [glyph label] hints. With right_align the row ends at x;
/// otherwise it starts there. Returns its width.
pub fn draw_hints(
    list: &DrawList,
    fonts: &Fonts,
    style: &GlyphStyle,
    hints: &[Hint],
    count: i32,
    x: f32,
    right_align: bool,
    layout: HintLayout<'_>,
) -> f32 {
    let face = if layout.font.is_some() {
        layout.font.unwrap()
    } else {
        &fonts.regular
    };
    let total = measure_hints(fonts, hints, count, layout);
    let mut cursor = if right_align { x - total } else { x };
    for i in 0..count {
        let h = hints[i as usize];
        draw_button(list, fonts, style, h.button, cursor, layout.cy, layout.size);
        cursor += button_width(h.button, layout.size);
        if h.second != Button::None {
            cursor += PAIR_GAP;
            draw_button(list, fonts, style, h.second, cursor, layout.cy, layout.size);
            cursor += button_width(h.second, layout.size);
        }
        cursor += ICON_GAP;
        text(
            list,
            face,
            h.label,
            cursor,
            layout.cy + layout.text_size * 0.35,
            layout.text_size,
            style.label,
            Align::Left,
            0.0,
        );
        cursor += face.measure(h.label, layout.text_size, 0.0) + layout.item_gap;
    }
    total
}

/// DualSense face-button colours.
const CROSS: Color = Color::rgb(0x7fa7ff, 1.0);
const CIRCLE: Color = Color::rgb(0xff6b7d, 1.0);
const SQUARE: Color = Color::rgb(0xe98fd8, 1.0);
const TRIANGLE: Color = Color::rgb(0x46d6b0, 1.0);
fn label(
    list: &DrawList,
    fonts: &Fonts,
    style: &GlyphStyle,
    value: &str,
    cx: f32,
    cy: f32,
    size: f32,
) {
    text(
        list,
        &fonts.semibold,
        value,
        cx,
        cy + size * 0.36,
        size,
        style.ink,
        Align::Center,
        0.0,
    );
}

fn face(list: &DrawList, style: &GlyphStyle, button: Button, cx: f32, cy: f32, size: f32) {
    let half = size * 0.5;
    let stroke = size * 0.11;
    // A disc behind the symbol, like the physical button. Single-colour
    // styles add a rim, or the disc would vanish on a page of its own colour.
    list.circle(cx, cy, half, style.body);
    if !style.tinted_faces {
        list.ring(cx, cy, half, 1.5, style.edge);
    }
    let inner = half * 0.52;
    let colour = |tint: Color| -> Color { if style.tinted_faces { tint } else { style.ink } };
    match button {
        Button::Cross => {
            list.line(
                cx - inner,
                cy - inner,
                cx + inner,
                cy + inner,
                stroke,
                colour(CROSS),
            );
            list.line(
                cx - inner,
                cy + inner,
                cx + inner,
                cy - inner,
                stroke,
                colour(CROSS),
            );
        }
        Button::Circle => {
            list.ring(cx, cy, inner + stroke * 0.3, stroke, colour(CIRCLE));
        }
        Button::Square => {
            let s = inner * 1.7;
            list.bordered_rect(
                Rect::new(cx - s * 0.5, cy - s * 0.5, s, s),
                stroke * 0.3,
                colour(SQUARE).with_alpha(0.0),
                stroke,
                colour(SQUARE),
            );
        }
        _ => {
            let w = inner * 2.1;
            let h = inner * 1.85;
            list.triangle(
                Rect::new(cx - w * 0.5, cy - h * 0.58, w, h),
                colour(TRIANGLE),
                stroke,
                0.0,
            );
        }
    }
}

/// A thumbstick seen from above: cap, grip ring and four direction ticks.
fn stick(
    list: &DrawList,
    fonts: &Fonts,
    style: &GlyphStyle,
    letter: &str,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let half = size * 0.5;
    list.circle(cx, cy, half, style.body);
    list.ring(cx, cy, half - 1.0, 1.5, style.edge);
    list.ring(cx, cy, half * 0.6, size * 0.055, style.ink.with_alpha(0.85));
    let t = size * 0.075; // tick half-width
    let r = half * 0.9; // tick tip distance
    let b = r - t * 1.3; // tick base distance
    let tick = style.ink.with_alpha(0.75);
    let up = [cx, cy - r, cx + t, cy - b, cx - t, cy - b];
    let down = [cx, cy + r, cx - t, cy + b, cx + t, cy + b];
    let left = [cx - r, cy, cx - b, cy - t, cx - b, cy + t];
    let right = [cx + r, cy, cx + b, cy + t, cx + b, cy - t];
    list.polygon(&up, 3, tick);
    list.polygon(&down, 3, tick);
    list.polygon(&left, 3, tick);
    list.polygon(&right, 3, tick);
    label(list, fonts, style, letter, cx, cy, size * 0.34);
}

const ICON_GAP: f32 = 12.0;
const PAIR_GAP: f32 = 6.0;
