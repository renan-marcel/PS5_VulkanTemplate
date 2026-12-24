// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The font set every screen draws with.

use crate::gfx::draw_list::{Color, DrawList};
use crate::gfx::font::{Align, Font};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;

/// A loaded font and the texture holding its atlas.
#[derive(Clone, Default)]
pub struct FontRef {
    pub font: Rc<Font>,
    pub texture: u32,
}

impl FontRef {
    pub fn measure(&self, text: &str, size: f32, tracking: f32) -> f32 {
        self.font.measure(text, size, tracking)
    }
}

#[derive(Clone, Default)]
pub struct Fonts {
    /// Inter Regular: body text
    pub regular: FontRef,
    /// Inter SemiBold: titles, labels, buttons
    pub semibold: FontRef,
    /// Montserrat Medium: wide geometric headlines
    pub display: FontRef,
    /// DejaVu Sans Mono: numbers that must not jump, terminals
    pub mono: FontRef,
    /// Press Start 2P: an 8x8 bitmap face (the Pixel theme)
    pub pixel: FontRef,
    /// Patrick Hand: handwriting (the Sketch theme)
    pub hand: FontRef,
}

/// Draws one line with its baseline at y; x is the left edge, centre or right
/// edge depending on align. Returns the width.
#[allow(clippy::too_many_arguments)]
pub fn text(
    list: &DrawList,
    font: &FontRef,
    value: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
    tracking: f32,
) -> f32 {
    list.text(
        &font.font,
        font.texture,
        value,
        x,
        baseline,
        size,
        color,
        align,
        tracking,
    )
}

/// ASCII upper case, for small tracked labels ("CONTINUE PLAYING").
pub fn upper(value: &str) -> String {
    value.to_ascii_uppercase()
}

/// Draws word-wrapped text from its first baseline at y, at most max_lines
/// lines (the last one ends in an ellipsis if text remains). Returns the
/// baseline after the last line drawn.
#[allow(clippy::too_many_arguments)]
pub fn paragraph(
    list: &DrawList,
    font: &FontRef,
    value: &str,
    x: f32,
    mut y: f32,
    size: f32,
    width: f32,
    line_height: f32,
    color: Color,
    max_lines: i32,
    align: Align,
) -> f32 {
    let lines = font.font.wrap(value, size, width);
    // The first line is always drawn.
    let max_lines = max_lines.max(1) as usize;
    for (at, line) in lines.iter().take(max_lines).enumerate() {
        if at + 1 == max_lines && lines.len() > max_lines {
            let line = font.font.fit(&format!("{line} …"), size, width, 0.0);
            text(list, font, &line, x, y, size, color, align, 0.0);
        } else {
            text(list, font, line, x, y, size, color, align, 0.0);
        }
        y += line_height;
    }
    y
}
