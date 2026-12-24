// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Baked SDF font: loading, measuring and glyph layout.
//!
//! Little-endian file layout, written by the original kit's tools/font-baker:
//!
//!   Header
//!   Glyph[glyph_count]      sorted by codepoint
//!   Kern[kern_count]        sorted by (first, second)
//!   u8 atlas[atlas_width * atlas_height]   single-channel SDF, row-major
//!
//! Metrics are in atlas pixels at `pixel_size`; scale by size / pixel_size.
//! The SDF stores 128 on the glyph edge and falls by 128 / sdf_range per pixel
//! outward.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const MAGIC: u32 = 0x46505a50; // "PZPF"
const VERSION: u32 = 1;
const HEADER_SIZE: usize = 40;
const GLYPH_SIZE: usize = 24;
const KERN_SIZE: usize = 12;

#[derive(Clone, Copy)]
struct Glyph {
    codepoint: u32,
    /// atlas rectangle
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    /// quad top-left relative to the pen on the baseline
    offset_x: f32,
    offset_y: f32,
    advance: f32,
}

#[derive(Clone, Copy)]
struct Kern {
    pair: (u32, u32),
    amount: f32,
}

/// One positioned glyph quad in output pixels, with its atlas UV rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphQuad {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
}

/// A font. The one that `default` makes has no glyphs.
#[derive(Clone)]
pub struct Font {
    atlas_width: u16,
    atlas_height: u16,
    pixel_size: f32,
    sdf_range: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
    glyphs: Vec<Glyph>,
    kerns: Vec<Kern>,
    atlas: Vec<u8>,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            atlas_width: 1,
            atlas_height: 1,
            pixel_size: 1.0,
            sdf_range: 0.0,
            ascent: 0.0,
            descent: 0.0,
            line_gap: 0.0,
            glyphs: Vec::new(),
            kerns: Vec::new(),
            atlas: Vec::from([0]),
        }
    }
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn f32_at(data: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(data, at))
}

impl Font {
    /// Parses a .huifont file.
    pub fn load(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() < HEADER_SIZE {
            return Err("font too small");
        }
        let (header, rest) = data.split_at(HEADER_SIZE);
        let (atlas_width, atlas_height) = (u16_at(header, 8), u16_at(header, 10));
        let pixel_size = f32_at(header, 12);
        if u32_at(header, 0) != MAGIC
            || u32_at(header, 4) != VERSION
            || !pixel_size.is_normal()
            || pixel_size < 0.0
        {
            return Err("not a huifont v1");
        }
        let atlas_size = usize::from(atlas_width) * usize::from(atlas_height);
        let glyph_size = (u32_at(header, 32) as usize).checked_mul(GLYPH_SIZE);
        let kern_size = (u32_at(header, 36) as usize).checked_mul(KERN_SIZE);
        let (Some(glyph_size), Some(kern_size)) = (glyph_size, kern_size) else {
            return Err("font size mismatch");
        };
        let expected = glyph_size
            .checked_add(kern_size)
            .and_then(|size| size.checked_add(atlas_size));
        if atlas_size == 0 || expected != Some(rest.len()) {
            return Err("font size mismatch");
        }
        // A font may have no glyphs or (monospaced faces) no kerning pairs.
        let (glyphs, rest) = rest.split_at(glyph_size);
        let (kerns, atlas) = rest.split_at(kern_size);
        let glyphs: Vec<Glyph> = glyphs
            .chunks_exact(GLYPH_SIZE)
            .map(|glyph| Glyph {
                codepoint: u32_at(glyph, 0),
                x: u16_at(glyph, 4),
                y: u16_at(glyph, 6),
                w: u16_at(glyph, 8),
                h: u16_at(glyph, 10),
                offset_x: f32_at(glyph, 12),
                offset_y: f32_at(glyph, 16),
                advance: f32_at(glyph, 20),
            })
            .collect();
        let kerns = kerns
            .chunks_exact(KERN_SIZE)
            .map(|kern| Kern {
                pair: (u32_at(kern, 0), u32_at(kern, 4)),
                amount: f32_at(kern, 8),
            })
            .collect();
        let inside =
            |at: u16, size: u16, all: u16| u32::from(at) + u32::from(size) <= u32::from(all);
        if !glyphs
            .iter()
            .all(|g| inside(g.x, g.w, atlas_width) && inside(g.y, g.h, atlas_height))
        {
            return Err("glyph outside atlas");
        }
        Ok(Self {
            atlas_width,
            atlas_height,
            pixel_size,
            sdf_range: f32_at(header, 16),
            ascent: f32_at(header, 20),
            descent: f32_at(header, 24),
            line_gap: f32_at(header, 28),
            glyphs,
            kerns,
            atlas: atlas.to_vec(),
        })
    }

    /// Whether this is the font without glyphs that `default` makes.
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }

    /// Calls `each` with every glyph that has a picture or a width, and with the
    /// kerning before it.
    fn shape(&self, text: &str, mut each: impl FnMut(&Glyph, f32)) {
        let mut previous = None;
        for character in text.chars() {
            // An unknown character shows as a question mark, or not at all.
            let Some(glyph) = self
                .find(character as u32)
                .or_else(|| self.find('?' as u32))
            else {
                continue;
            };
            let kern = previous.map_or(0.0, |first| self.kern(first, glyph.codepoint));
            each(glyph, kern);
            previous = Some(glyph.codepoint);
        }
    }

    /// Width in pixels of one line of text at the given pixel size.
    /// tracking is extra space between glyphs, in pixels.
    pub fn measure(&self, text: &str, size: f32, tracking: f32) -> f32 {
        let scale = size / self.pixel_size;
        let mut width = 0.0;
        let mut glyphs = 0;
        self.shape(text, |glyph, kern| {
            if kern != 0.0 {
                width += kern * scale;
            }
            width += glyph.advance * scale;
            glyphs += 1;
        });
        if glyphs > 1 {
            width + tracking * (glyphs - 1) as f32
        } else {
            width
        }
    }

    /// text, or its longest prefix plus an ellipsis that fits max_width.
    pub fn fit(&self, text: &str, size: f32, max_width: f32, tracking: f32) -> String {
        if self.measure(text, size, tracking) <= max_width {
            return text.to_string();
        }
        let mark = if self.has_glyph('…' as u32) {
            "…"
        } else {
            "..."
        };
        let mut best = String::new();
        for (start, _) in text.char_indices() {
            let candidate = format!("{}{mark}", text[..start].trim_end_matches(' '));
            if self.measure(&candidate, size, tracking) > max_width {
                break;
            }
            best = candidate;
        }
        best
    }

    pub fn ascent(&self, size: f32) -> f32 {
        self.ascent * size / self.pixel_size
    }

    pub fn descent(&self, size: f32) -> f32 {
        -self.descent * size / self.pixel_size
    }

    pub fn line_height(&self, size: f32) -> f32 {
        (self.ascent - self.descent + self.line_gap) * size / self.pixel_size
    }

    /// Distance-field spread in output pixels at a size (for shader anti-aliasing).
    pub fn sdf_range(&self, size: f32) -> f32 {
        self.sdf_range * size / self.pixel_size
    }

    /// Lays out one line with its baseline at y. x is the left edge, centre or
    /// right edge depending on align. Appends to quads; returns the advance.
    #[allow(clippy::too_many_arguments)]
    pub fn layout(
        &self,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        align: Align,
        quads: &mut Vec<GlyphQuad>,
        tracking: f32,
    ) -> f32 {
        let scale = size / self.pixel_size;
        let width = self.measure(text, size, tracking);
        let mut pen = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let inverse_w = 1.0 / f32::from(self.atlas_width);
        let inverse_h = 1.0 / f32::from(self.atlas_height);
        self.shape(text, |glyph, kern| {
            if kern != 0.0 {
                pen += kern * scale;
            }
            if glyph.w > 0 && glyph.h > 0 {
                let x0 = pen + glyph.offset_x * scale;
                let y0 = y + glyph.offset_y * scale;
                quads.push(GlyphQuad {
                    x0,
                    y0,
                    x1: x0 + f32::from(glyph.w) * scale,
                    y1: y0 + f32::from(glyph.h) * scale,
                    u0: f32::from(glyph.x) * inverse_w,
                    v0: f32::from(glyph.y) * inverse_h,
                    u1: (u32::from(glyph.x) + u32::from(glyph.w)) as f32 * inverse_w,
                    v1: (u32::from(glyph.y) + u32::from(glyph.h)) as f32 * inverse_h,
                });
            }
            pen += glyph.advance * scale + tracking;
        });
        width
    }

    /// Breaks text into lines no wider than max_width (at word boundaries).
    pub fn wrap(&self, text: &str, size: f32, max_width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split(' ') {
                let candidate = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if !line.is_empty() && self.measure(&candidate, size, 0.0) > max_width {
                    lines.push(line);
                    line = word.to_string();
                } else {
                    line = candidate;
                }
            }
            lines.push(line);
        }
        lines
    }

    pub fn atlas_width(&self) -> u16 {
        self.atlas_width
    }

    pub fn atlas_height(&self) -> u16 {
        self.atlas_height
    }

    /// One byte per pixel, the top row first.
    pub fn atlas(&self) -> &[u8] {
        &self.atlas
    }

    pub fn has_glyph(&self, codepoint: u32) -> bool {
        self.find(codepoint).is_some()
    }

    fn find(&self, codepoint: u32) -> Option<&Glyph> {
        let at = self
            .glyphs
            .binary_search_by_key(&codepoint, |glyph| glyph.codepoint)
            .ok()?;
        Some(&self.glyphs[at])
    }

    fn kern(&self, first: u32, second: u32) -> f32 {
        let at = self
            .kerns
            .binary_search_by_key(&(first, second), |kern| kern.pair);
        at.map_or(0.0, |at| self.kerns[at].amount)
    }
}
