// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Themeable widgets: one set of controls, many design languages.

use crate::core::tween::{back_out, clamp01};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::fonts::{FontRef, Fonts, text, upper};
use crate::ui::pixel_font::{pixel_text, pixel_text_width};
use crate::ui::theme::{Corner, FontRole, SurfaceStyle, Theme};

/// The animated state of one widget. The owner eases these (a Spring or a
/// Pulse per widget) and the painter only draws them, so the same widget code
/// serves every theme and every kind of motion.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// 0..1: how focused it is
    pub focus: f32,
    /// 0..1: how far it is pushed in
    pub press: f32,
    pub disabled: bool,
}

impl Look {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        focus: 0.0,
        press: 0.0,
        disabled: false,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ButtonKind {
    /// the main action: filled in the theme's primary colour
    #[default]
    Primary,
    /// an ordinary action: a surface
    Secondary,
    /// a quiet action: text only
    Ghost,
}

impl ButtonKind {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Ghost];
}

/// Draws widgets in a theme. Stateless: make one where you draw.
///
///   ui::Painter paint(list, fonts, theme, frame.glass_texture);
///   paint.panel(card);
///   paint.button(rect, "Continue", ui::ButtonKind::primary, look);
///
/// Widgets do not handle input or keep values: a toggle is given how "on" it
/// is (0..1) and draws that. See src/concepts/themes.rs for a screen built
/// from them, and docs/THEMES.md for how the styles are constructed.
pub struct Painter<'a> {
    list: &'a DrawList,
    fonts: &'a Fonts,
    theme: &'a Theme,
    glass: u32,
}

impl<'a> Painter<'a> {
    pub const fn new(
        list: &'a DrawList,
        fonts: &'a Fonts,
        theme: &'a Theme,
        glass_texture: u32,
    ) -> Self {
        Self {
            list,
            fonts,
            theme,
            glass: glass_texture,
        }
    }

    pub fn theme(&self) -> &Theme {
        self.theme
    }

    pub fn font(&self, role: FontRole) -> &FontRef {
        match role {
            FontRole::Semibold => &self.fonts.semibold,
            FontRole::Display => &self.fonts.display,
            FontRole::Mono => &self.fonts.mono,
            FontRole::Pixel => {
                if !self.fonts.pixel.font.is_empty() {
                    &self.fonts.pixel
                } else {
                    &self.fonts.mono
                }
            }
            FontRole::Hand => {
                if !self.fonts.hand.font.is_empty() {
                    &self.fonts.hand
                } else {
                    &self.fonts.regular
                }
            }
            _ => &self.fonts.regular,
        }
    }

    pub fn pixel_em(size: f32) -> f32 {
        ((size / 4.0).round() * 4.0).max(12.0)
    }

    /// Heading in the theme's heading face, in the text colour (or another).
    pub fn heading(&self, value: &str, x: f32, baseline: f32, size: f32, align: Align) -> f32 {
        self.heading_color(value, x, baseline, size, self.theme.text, align)
    }

    pub fn heading_color(
        &self,
        value: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) -> f32 {
        if self.theme.heading == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text(self.list, value, x, baseline, size * 0.66, color, align);
            }
            return text(
                self.list,
                &self.fonts.pixel,
                value,
                x,
                baseline,
                Self::pixel_em(size * 0.7),
                color,
                align,
                0.0,
            );
        }
        if self.theme.heading == FontRole::Hand {
            return text(
                self.list,
                self.font(self.theme.heading),
                value,
                x,
                baseline,
                size * 1.16,
                color,
                align,
                0.0,
            );
        }
        text(
            self.list,
            self.font(self.theme.heading),
            value,
            x,
            baseline,
            size,
            color,
            align,
            0.0,
        )
    }

    pub fn heading_width(&self, value: &str, size: f32) -> f32 {
        if self.theme.heading == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text_width(value, size * 0.66);
            }
            return self
                .fonts
                .pixel
                .measure(value, Self::pixel_em(size * 0.7), 0.0);
        }
        if self.theme.heading == FontRole::Hand {
            return self
                .font(self.theme.heading)
                .measure(value, size * 1.16, 0.0);
        }
        self.font(self.theme.heading).measure(value, size, 0.0)
    }

    /// Control label: the theme's label face, capitals and tracking.
    pub fn label(
        &self,
        value: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) -> f32 {
        if self.theme.label == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text(
                    self.list,
                    value,
                    x,
                    baseline - size * 0.04,
                    size * 0.62,
                    color,
                    align,
                );
            }
            return text(
                self.list,
                &self.fonts.pixel,
                value,
                x,
                baseline - size * 0.04,
                Self::pixel_em(size * 0.62),
                color,
                align,
                0.0,
            );
        }
        if self.theme.label == FontRole::Hand {
            return text(
                self.list,
                self.font(self.theme.label),
                value,
                x,
                baseline,
                size * 1.18,
                color,
                align,
                0.0,
            );
        }
        // Capitals read larger than mixed case: shrink them a little.
        if self.theme.caps {
            return text(
                self.list,
                self.font(self.theme.label),
                &upper(value),
                x,
                baseline,
                size * 0.86,
                color,
                align,
                self.theme.tracking,
            );
        }
        text(
            self.list,
            self.font(self.theme.label),
            value,
            x,
            baseline,
            size,
            color,
            align,
            self.theme.tracking,
        )
    }

    pub fn label_width(&self, value: &str, size: f32) -> f32 {
        if self.theme.label == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text_width(value, size * 0.62);
            }
            return self
                .fonts
                .pixel
                .measure(value, Self::pixel_em(size * 0.62), 0.0);
        }
        if self.theme.label == FontRole::Hand {
            return self.font(self.theme.label).measure(value, size * 1.18, 0.0);
        }
        if self.theme.caps {
            return self.font(self.theme.label).measure(
                &upper(value),
                size * 0.86,
                self.theme.tracking,
            );
        }
        self.font(self.theme.label)
            .measure(value, size, self.theme.tracking)
    }

    /// Running text: always the regular face, as written.
    pub fn body(
        &self,
        value: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) -> f32 {
        if self.theme.label == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text(
                    self.list,
                    value,
                    x,
                    baseline - size * 0.04,
                    size * 0.58,
                    color,
                    align,
                );
            }
            return text(
                self.list,
                &self.fonts.pixel,
                value,
                x,
                baseline - size * 0.04,
                Self::pixel_em(size * 0.62),
                color,
                align,
                0.0,
            );
        }
        if self.theme.label == FontRole::Hand {
            return text(
                self.list,
                self.font(self.theme.label),
                value,
                x,
                baseline,
                size * 1.14,
                color,
                align,
                0.0,
            );
        }
        if self.theme.label == FontRole::Mono {
            return text(
                self.list,
                &self.fonts.mono,
                value,
                x,
                baseline,
                size * 0.92,
                color,
                align,
                0.0,
            );
        }
        text(
            self.list,
            &self.fonts.regular,
            value,
            x,
            baseline,
            size,
            color,
            align,
            0.0,
        )
    }

    pub fn body_width(&self, value: &str, size: f32) -> f32 {
        if self.theme.label == FontRole::Pixel {
            if self.fonts.pixel.font.is_empty() {
                return pixel_text_width(value, size * 0.58);
            }
            return self
                .fonts
                .pixel
                .measure(value, Self::pixel_em(size * 0.62), 0.0);
        }
        if self.theme.label == FontRole::Hand {
            return self.font(self.theme.label).measure(value, size * 1.14, 0.0);
        }
        if self.theme.label == FontRole::Mono {
            return self.fonts.mono.measure(value, size * 0.92, 0.0);
        }
        self.fonts.regular.measure(value, size, 0.0)
    }

    /// The corner size for a control of this rectangle ("pill" resolved).
    pub fn control_radius(&self, r: Rect) -> f32 {
        self.theme.radius.min(r.w.min(r.h) * 0.5)
    }

    /// A raised surface in the theme's style. raise 1 is at rest, 0 is fully
    /// pressed. Returns where its content sits (some styles move when pressed).
    /// border overrides the theme's stroke width (negative: use the theme's).
    pub fn surface(
        &self,
        r: Rect,
        radius: f32,
        fill_color: Color,
        edge: Color,
        mut raise: f32,
        border: f32,
    ) -> Rect {
        raise = clamp01(raise);
        let offset = self.theme.shadow_offset;
        let line = if border < 0.0 {
            self.theme.border
        } else {
            border
        };
        match self.theme.style {
            SurfaceStyle::Flat => {
                self.fill(r, radius, shade(fill_color, -0.12 * (1.0 - raise)));
                self.stroke(r, radius, line, edge);
                r
            }
            SurfaceStyle::Soft => {
                if self.theme.shadow.a > 0.0 {
                    self.list.shadow(
                        Rect::new(r.x, r.y + offset * raise, r.w, r.h),
                        radius,
                        self.theme.shadow_blur * (0.35 + 0.65 * raise),
                        self.theme.shadow,
                    );
                }
                self.fill(r, radius, shade(fill_color, -0.08 * (1.0 - raise)));
                self.stroke(r, radius, line, edge);
                r
            }
            SurfaceStyle::Hard => {
                // The body sits up-left of a solid shadow and travels into it.
                let travel = offset * (1.0 - raise);
                let body = Rect::new(r.x + travel, r.y + travel, r.w, r.h);
                self.fill(
                    Rect::new(r.x + offset, r.y + offset, r.w, r.h),
                    radius,
                    self.theme.shadow,
                );
                self.fill(body, radius, fill_color);
                self.stroke(body, radius, line, edge);
                body
            }
            SurfaceStyle::Neumorphic => {
                // Raised: lit from the top-left, shaded bottom-right. Pressed: the
                // outer shadows fade and the face darkens toward the light source.
                self.list.shadow(
                    Rect::new(r.x - offset, r.y - offset, r.w, r.h),
                    radius,
                    self.theme.shadow_blur,
                    self.theme.light.with_alpha(raise),
                );
                self.list.shadow(
                    Rect::new(r.x + offset, r.y + offset, r.w, r.h),
                    radius,
                    self.theme.shadow_blur,
                    self.theme.shadow.with_alpha(raise),
                );
                let dark = Color::new(
                    self.theme.shadow.r,
                    self.theme.shadow.g,
                    self.theme.shadow.b,
                    fill_color.a,
                );
                self.list.gradient_rect(
                    r,
                    radius,
                    mix(fill_color, dark, 0.45 * (1.0 - raise)),
                    shade(fill_color, 0.25 * (1.0 - raise)),
                );
                r
            }
            SurfaceStyle::Bevel => {
                // Two edges catch the light, two are in shade; pressing swaps them.
                let down = raise < 0.5;
                let b = self.theme.border;
                let top_left = if down {
                    self.theme.shadow
                } else {
                    self.theme.light
                };
                let bottom_right = if down {
                    self.theme.light
                } else {
                    self.theme.shadow
                };
                self.list.rounded_rect(r, 0.0, fill_color);
                self.list
                    .rounded_rect(Rect::new(r.x, r.y, r.w, b), 0.0, top_left);
                self.list
                    .rounded_rect(Rect::new(r.x, r.y, b, r.h), 0.0, top_left);
                self.list
                    .rounded_rect(Rect::new(r.x, r.y + r.h - b, r.w, b), 0.0, bottom_right);
                self.list
                    .rounded_rect(Rect::new(r.x + r.w - b, r.y, b, r.h), 0.0, bottom_right);
                // The black outer line on the shaded side gives the classic chisel.
                self.list.rounded_rect(
                    Rect::new(r.x, r.y + r.h - 1.5, r.w, 1.5),
                    0.0,
                    if down { self.theme.light } else { edge },
                );
                self.list.rounded_rect(
                    Rect::new(r.x + r.w - 1.5, r.y, 1.5, r.h),
                    0.0,
                    if down { self.theme.light } else { edge },
                );
                let nudge = if down { 2.0 } else { 0.0 };
                Rect::new(r.x + nudge, r.y + nudge, r.w, r.h)
            }
            SurfaceStyle::Gloss => {
                self.list.shadow(
                    Rect::new(r.x, r.y + offset * raise, r.w, r.h),
                    radius,
                    self.theme.shadow_blur,
                    self.theme.shadow.with_alpha(0.4 + 0.6 * raise),
                );
                let base = shade(fill_color, -0.14 * (1.0 - raise));
                self.list
                    .gradient_rect(r, radius, shade(base, 0.2), shade(base, -0.16));
                // The glassy highlight: a lighter band over the top half.
                self.list.gradient_rect(
                    Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h * 0.48),
                    (radius - 2.0).max(0.0),
                    self.theme.light,
                    self.theme.light.with_alpha(0.12),
                );
                self.stroke(r, radius, line, shade(fill_color, -0.5));
                r
            }
            SurfaceStyle::Glass => {
                self.list.shadow(
                    Rect::new(r.x, r.y + offset * raise, r.w, r.h),
                    radius,
                    self.theme.shadow_blur,
                    self.theme.shadow.with_alpha(0.5 * raise),
                );
                if self.glass != 0 {
                    self.list.glass(self.glass, r, radius, WHITE);
                }
                self.list
                    .rounded_rect(r, radius, shade(fill_color, -0.2 * (1.0 - raise)));
                self.stroke(r, radius, line, self.theme.light);
                r
            }
            SurfaceStyle::Outline => {
                self.fill(r, radius, shade(fill_color, -0.2 * (1.0 - raise)));
                self.stroke(r, radius, line, edge);
                r
            }
            SurfaceStyle::Glow => {
                self.list
                    .glow(r, radius, 16.0, edge.with_alpha(0.3 * raise));
                self.fill(r, radius, shade(fill_color, -0.2 * (1.0 - raise)));
                self.stroke(r, radius, line, edge);
                r
            }
            SurfaceStyle::Pixel => {
                // A darker band inside the bottom and right edges is the whole depth
                // cue of 8-bit buttons; pressed, the band jumps to the top and left.
                let b = self.theme.border;
                let band = shade(fill_color, -0.3);
                self.fill(r, radius, fill_color);
                if raise >= 0.5 {
                    self.list.rounded_rect(
                        Rect::new(r.x + b, r.y + r.h - 2.0 * b, r.w - 2.0 * b, b),
                        0.0,
                        band,
                    );
                    self.list.rounded_rect(
                        Rect::new(r.x + r.w - 2.0 * b, r.y + b, b, r.h - 2.0 * b),
                        0.0,
                        band,
                    );
                } else {
                    self.list.rounded_rect(
                        Rect::new(r.x + b, r.y + b, r.w - 2.0 * b, b),
                        0.0,
                        band,
                    );
                    self.list.rounded_rect(
                        Rect::new(r.x + b, r.y + b, b, r.h - 2.0 * b),
                        0.0,
                        band,
                    );
                }
                self.stroke(r, radius, b, edge);
                r
            }
            SurfaceStyle::Sketch => {
                // A soft shadow that leans down and right, as under a lifted sheet.
                self.list.shadow(
                    Rect::new(r.x + 4.0, r.y + offset * raise * 0.7, r.w - 8.0, r.h),
                    6.0,
                    self.theme.shadow_blur,
                    self.theme.shadow.with_alpha(0.7 * raise),
                );
                let body = Rect::new(r.x, r.y + 2.0 * (1.0 - raise), r.w, r.h);
                self.fill(body, radius, fill_color);
                self.stroke(body, radius, line, edge);
                body
            }
        }
    }

    /// A sunken surface: tracks, fields, check boxes.
    pub fn well(&self, r: Rect, radius: f32, fill_color: Color) {
        match self.theme.style {
            SurfaceStyle::Neumorphic => {
                // Pressed into the page: dark at the top, light at the bottom.
                let dark = Color::new(
                    self.theme.shadow.r,
                    self.theme.shadow.g,
                    self.theme.shadow.b,
                    1.0,
                );
                self.list.gradient_rect(
                    r,
                    radius,
                    mix(fill_color, dark, 0.5),
                    shade(fill_color, 0.35),
                );
            }
            SurfaceStyle::Bevel => {
                let b = self.theme.border;
                self.list.rounded_rect(r, 0.0, fill_color);
                self.list
                    .rounded_rect(Rect::new(r.x, r.y, r.w, b), 0.0, self.theme.shadow);
                self.list
                    .rounded_rect(Rect::new(r.x, r.y, b, r.h), 0.0, self.theme.shadow);
                self.list.rounded_rect(
                    Rect::new(r.x, r.y + r.h - b, r.w, b),
                    0.0,
                    self.theme.light,
                );
                self.list.rounded_rect(
                    Rect::new(r.x + r.w - b, r.y, b, r.h),
                    0.0,
                    self.theme.light,
                );
            }
            SurfaceStyle::Gloss => {
                self.list.gradient_rect(
                    r,
                    radius,
                    shade(fill_color, -0.22),
                    shade(fill_color, 0.1),
                );
                self.stroke(r, radius, self.theme.border, shade(fill_color, -0.45));
            }
            SurfaceStyle::Glass => {
                self.list.rounded_rect(r, radius, fill_color);
                self.stroke(r, radius, self.theme.border, self.theme.outline);
            }
            _ => {
                self.fill(r, radius, fill_color);
                self.stroke(r, radius, self.theme.border, self.theme.outline);
            }
        }
    }

    /// The theme's focus indicator around r, at an opacity.
    pub fn focus_ring(&self, r: Rect, radius: f32, amount: f32) {
        if amount <= 0.01 {
            return;
        }
        self.list.push_opacity(clamp01(amount));
        let reach = self.theme.focus_gap + self.theme.focus_width;
        let ring_radius = if radius > 0.0 { radius + reach } else { 0.0 };
        match self.theme.style {
            SurfaceStyle::Bevel => {
                // The dotted rectangle inside the control.
                let in_ = r.inset(7.0);
                let across = ((in_.w - 3.0) / 6.0).ceil() as i32;
                for i in 0..across {
                    let x = in_.x + i as f32 * 6.0;
                    self.list
                        .rounded_rect(Rect::new(x, in_.y, 3.0, 1.5), 0.0, self.theme.focus);
                    self.list.rounded_rect(
                        Rect::new(x, in_.y + in_.h - 1.5, 3.0, 1.5),
                        0.0,
                        self.theme.focus,
                    );
                    // A light dot in every gap: the pair reads on any fill.
                    self.list.rounded_rect(
                        Rect::new(x + 3.0, in_.y, 3.0, 1.5),
                        0.0,
                        self.theme.light.with_alpha(0.7),
                    );
                    self.list.rounded_rect(
                        Rect::new(x + 3.0, in_.y + in_.h - 1.5, 3.0, 1.5),
                        0.0,
                        self.theme.light.with_alpha(0.7),
                    );
                }
                let down = ((in_.h - 3.0) / 6.0).ceil() as i32;
                for i in 0..down {
                    let y = in_.y + i as f32 * 6.0;
                    self.list
                        .rounded_rect(Rect::new(in_.x, y, 1.5, 3.0), 0.0, self.theme.focus);
                    self.list.rounded_rect(
                        Rect::new(in_.x + in_.w - 1.5, y, 1.5, 3.0),
                        0.0,
                        self.theme.focus,
                    );
                    self.list.rounded_rect(
                        Rect::new(in_.x, y + 3.0, 1.5, 3.0),
                        0.0,
                        self.theme.light.with_alpha(0.7),
                    );
                    self.list.rounded_rect(
                        Rect::new(in_.x + in_.w - 1.5, y + 3.0, 1.5, 3.0),
                        0.0,
                        self.theme.light.with_alpha(0.7),
                    );
                }
            }
            SurfaceStyle::Hard => {
                // The ring wraps the body and its shadow together.
                let gap = self.theme.border + 3.0;
                let o = self.theme.shadow_offset;
                self.stroke(
                    Rect::new(
                        r.x - gap,
                        r.y - gap,
                        r.w + 2.0 * gap + o,
                        r.h + 2.0 * gap + o,
                    ),
                    radius,
                    self.theme.border,
                    self.theme.focus,
                );
            }
            SurfaceStyle::Glow => {
                self.halo(
                    r.inset(-5.0),
                    radius + 4.0,
                    20.0,
                    self.theme.focus.with_alpha(0.5),
                );
                self.stroke(r.inset(-5.0), radius + 4.0, 2.0, self.theme.focus);
            }
            SurfaceStyle::Soft | SurfaceStyle::Gloss | SurfaceStyle::Glass => {
                if self.theme.focus.a > 0.9 {
                    self.halo(
                        r.inset(-reach),
                        ring_radius,
                        12.0,
                        self.theme.focus.with_alpha(0.32),
                    );
                }
                self.stroke(
                    r.inset(-reach),
                    ring_radius,
                    self.theme.focus_width,
                    self.theme.focus,
                );
            }
            _ => {
                self.stroke(
                    r.inset(-reach),
                    ring_radius,
                    self.theme.focus_width,
                    self.theme.focus,
                );
            }
        }
        self.list.pop_opacity();
    }

    /// Light spreading outward from a shape's edge; its inside stays clear.
    pub fn halo(&self, r: Rect, radius: f32, spread: f32, color: Color) {
        const STEPS: i32 = 5;
        let width = spread / STEPS as f32;
        for i in 0..STEPS {
            let out = width * (i + 1) as f32;
            let fall = 1.0 - i as f32 / STEPS as f32;
            self.list.bordered_rect(
                r.inset(-out),
                if radius > 0.0 { radius + out } else { 0.0 },
                Color::new(0.0, 0.0, 0.0, 0.0),
                width + 0.75,
                color.with_alpha(fall * fall),
            );
        }
    }

    /// A plain filled or stroked shape with the theme's corner type.
    pub fn fill(&self, r: Rect, radius: f32, color: Color) {
        if color.a <= 0.0 {
            return;
        }
        if self.theme.corner == Corner::Chamfer {
            self.list
                .chamfer_rect(r, radius, color, 0.0, Color::new(0.0, 0.0, 0.0, 1.0));
        } else if self.theme.corner == Corner::Pixel {
            // A plus-shaped fill leaves one notch in every corner.
            let n = self.theme.border.min(r.w.min(r.h) * 0.25);
            self.list
                .rounded_rect(Rect::new(r.x + n, r.y, r.w - 2.0 * n, r.h), 0.0, color);
            self.list
                .rounded_rect(Rect::new(r.x, r.y + n, n, r.h - 2.0 * n), 0.0, color);
            self.list.rounded_rect(
                Rect::new(r.x + r.w - n, r.y + n, n, r.h - 2.0 * n),
                0.0,
                color,
            );
        } else if self.theme.style == SurfaceStyle::Sketch {
            // Paper cut by hand is never quite square to the page.
            self.list
                .rotated_rect(r, radius, wobble(r, 0) * 0.006, color);
        } else {
            self.list.rounded_rect(r, radius, color);
        }
    }

    pub fn stroke(&self, r: Rect, radius: f32, width: f32, color: Color) {
        if color.a <= 0.0 || width <= 0.0 {
            return;
        }
        if self.theme.corner == Corner::Chamfer {
            self.list.chamfer_rect(r, radius, CLEAR, width, color);
        } else if self.theme.corner == Corner::Pixel {
            // Four bars that stop short of the corners: the outline of a
            // pixel-art box, one dot missing at each corner.
            let n = width.min(r.w.min(r.h) * 0.25);
            self.list
                .rounded_rect(Rect::new(r.x + n, r.y, r.w - 2.0 * n, width), 0.0, color);
            self.list.rounded_rect(
                Rect::new(r.x + n, r.y + r.h - width, r.w - 2.0 * n, width),
                0.0,
                color,
            );
            self.list
                .rounded_rect(Rect::new(r.x, r.y + n, width, r.h - 2.0 * n), 0.0, color);
            self.list.rounded_rect(
                Rect::new(r.x + r.w - width, r.y + n, width, r.h - 2.0 * n),
                0.0,
                color,
            );
        } else if self.theme.style == SurfaceStyle::Sketch {
            // Four pen strokes. Each end misses its corner by a pixel or two and
            // overshoots a little, the way ruled-by-hand lines cross.
            let small = r.w.min(r.h);
            let j = (small * 0.05).min(2.2);
            let over = (small * 0.07).min(3.0);
            let x0 = r.x;
            let y0 = r.y;
            let x1 = r.x + r.w;
            let y1 = r.y + r.h;
            self.list.line(
                x0 - over,
                y0 + wobble(r, 1) * j,
                x1 + over,
                y0 + wobble(r, 2) * j,
                width,
                color,
            );
            self.list.line(
                x1 + wobble(r, 3) * j,
                y0 - over,
                x1 + wobble(r, 4) * j,
                y1 + over,
                width,
                color,
            );
            self.list.line(
                x1 + over,
                y1 + wobble(r, 5) * j,
                x0 - over,
                y1 + wobble(r, 6) * j,
                width,
                color,
            );
            self.list.line(
                x0 + wobble(r, 7) * j,
                y1 + over,
                x0 + wobble(r, 8) * j,
                y0 - over,
                width,
                color,
            );
        } else {
            self.list.bordered_rect(
                r,
                radius,
                Color::new(color.r, color.g, color.b, 0.0),
                width,
                color,
            );
        }
    }

    pub fn panel(&self, r: Rect) {
        let radius = self.theme.radius_card.min(r.w.min(r.h) * 0.5);
        // Flat languages keep their buttons flat but may still float a card.
        if self.theme.style == SurfaceStyle::Flat
            && self.theme.shadow.a > 0.0
            && self.theme.shadow_blur > 0.0
        {
            self.list.shadow(
                Rect::new(r.x, r.y + self.theme.shadow_offset, r.w, r.h),
                radius,
                self.theme.shadow_blur,
                self.theme.shadow,
            );
        }
        self.surface(r, radius, self.theme.surface, self.theme.outline, 1.0, -1.0);
    }

    pub fn button(&self, r: Rect, value: &str, kind: ButtonKind, look: Look) {
        if look.disabled {
            self.list.push_opacity(0.4);
        }
        let radius = self.control_radius(r);
        let line = if self.theme.button_border < 0.0 {
            self.theme.border
        } else {
            self.theme.button_border
        };
        let framed = self.theme.style == SurfaceStyle::Hard
            || self.theme.style == SurfaceStyle::Pixel
            || self.theme.style == SurfaceStyle::Bevel;
        let mut content = r;
        let mut ink;
        if kind == ButtonKind::Primary {
            if self.theme.style == SurfaceStyle::Glow {
                // On lit consoles the edge carries the colour, not the fill.
                content = self.surface(
                    r,
                    radius,
                    self.theme.surface,
                    self.theme.primary,
                    1.0 - look.press,
                    -1.0,
                );
                ink = self.theme.primary;
            } else {
                let edge = if framed {
                    self.theme.outline
                } else if self.theme.style == SurfaceStyle::Sketch {
                    self.theme.on_primary
                } else {
                    self.theme.primary
                };
                content = self.surface(
                    r,
                    radius,
                    self.theme.primary,
                    edge,
                    1.0 - look.press,
                    if framed || self.theme.style == SurfaceStyle::Sketch {
                        self.theme.border
                    } else {
                        line
                    },
                );
                ink = self.theme.on_primary;
            }
        } else if kind == ButtonKind::Secondary {
            // A transparent secondary is an outline button in its text colour.
            let hollow = self.theme.secondary.a <= 0.01;
            content = self.surface(
                r,
                radius,
                self.theme.secondary,
                if hollow {
                    self.theme.on_secondary
                } else {
                    self.theme.outline
                },
                1.0 - look.press,
                if hollow {
                    self.theme.border.max(1.5)
                } else if framed {
                    self.theme.border
                } else {
                    line
                },
            );
            ink = self.theme.on_secondary;
        } else {
            // A ghost has no body; pressing dims it instead.
            ink = if self.theme.style == SurfaceStyle::Bevel
                || self.theme.style == SurfaceStyle::Pixel
            {
                self.theme.text
            } else if self.theme.style == SurfaceStyle::Sketch {
                self.theme.on_primary
            } else {
                self.theme.primary
            };
            ink = ink.with_alpha(1.0 - 0.35 * look.press);
            let w = self.label_width(value, 24.0);
            self.list.rounded_rect(
                Rect::new(r.cx() - w * 0.5, r.y + r.h - 13.0, w, 2.0),
                0.0,
                ink.with_alpha(0.45),
            );
        }
        self.label(
            value,
            content.cx(),
            baseline_for(content.cy(), 24.0),
            24.0,
            ink,
            Align::Center,
        );
        self.focus_ring(r, radius, look.focus);
        if look.disabled {
            self.list.pop_opacity();
        }
    }

    /// value: 0 off .. 1 on, animated by the caller.
    pub fn toggle(&self, r: Rect, mut value: f32, look: Look) {
        value = clamp01(value);
        let radius = if self.theme.pill_switches {
            r.h * 0.5
        } else {
            self.control_radius(r)
        };
        let strokes = stroke_only(self.theme.style);
        self.well(
            r,
            radius,
            if strokes {
                self.theme.surface_high
            } else {
                mix(self.theme.surface_high, self.theme.accent, value)
            },
        );
        let framed = self.theme.style == SurfaceStyle::Hard
            || self.theme.style == SurfaceStyle::Bevel
            || self.theme.style == SurfaceStyle::Pixel;
        let pad = if framed { self.theme.border + 2.0 } else { 5.0 };
        let size = r.h - 2.0 * pad;
        let thumb = Rect::new(
            r.x + pad + (r.w - 2.0 * pad - size) * value,
            r.y + pad,
            size,
            size,
        );
        let thumb_radius = if self.theme.pill_switches {
            size * 0.5
        } else {
            self.theme.radius.min(size * 0.5)
        };
        match self.theme.style {
            SurfaceStyle::Outline | SurfaceStyle::Glow => {
                self.fill(
                    thumb,
                    thumb_radius,
                    mix(self.theme.text_muted, self.theme.accent, value),
                );
            }
            SurfaceStyle::Hard | SurfaceStyle::Pixel | SurfaceStyle::Sketch => {
                self.fill(thumb, thumb_radius, WHITE);
                self.stroke(
                    thumb,
                    thumb_radius,
                    self.theme.border.min(4.0),
                    self.theme.outline,
                );
            }
            SurfaceStyle::Neumorphic | SurfaceStyle::Bevel | SurfaceStyle::Gloss => {
                self.surface(
                    thumb,
                    thumb_radius,
                    self.theme.surface,
                    self.theme.outline,
                    1.0,
                    -1.0,
                );
            }
            _ => {
                self.list.shadow(
                    Rect::new(thumb.x, thumb.y + 2.0, thumb.w, thumb.h),
                    thumb_radius,
                    5.0,
                    Color::rgb(0x000000, 0.28),
                );
                self.fill(thumb, thumb_radius, WHITE);
            }
        }
        self.focus_ring(r, radius, look.focus);
    }

    pub fn checkbox(&self, r: Rect, mut value: f32, look: Look) {
        value = clamp01(value);
        let radius = self.theme.radius.min(8.0);
        let plain = stroke_only(self.theme.style)
            || self.theme.style == SurfaceStyle::Bevel
            || self.theme.style == SurfaceStyle::Pixel
            || self.theme.style == SurfaceStyle::Sketch;
        let box_ = if plain {
            self.theme.surface_high
        } else {
            mix(self.theme.surface_high, self.theme.accent, value)
        };
        self.well(r, radius, box_);
        if value > 0.01 {
            // The check mark draws itself: the short stroke, then the long one.
            let mut ink = Self::on(box_);
            if stroke_only(self.theme.style) {
                ink = self.theme.accent;
            } else if plain {
                ink = self.theme.text;
            }
            let s = r.w;
            let x0 = r.x + s * 0.24;
            let y0 = r.y + s * 0.52;
            let x1 = r.x + s * 0.43;
            let y1 = r.y + s * 0.7;
            let x2 = r.x + s * 0.77;
            let y2 = r.y + s * 0.31;
            let first = clamp01(value * 2.5);
            let second = clamp01((value - 0.4) / 0.6);
            let width = (s * 0.11).max(3.0);
            self.list.line(
                x0,
                y0,
                x0 + (x1 - x0) * first,
                y0 + (y1 - y0) * first,
                width,
                ink,
            );
            if second > 0.0 {
                self.list.line(
                    x1,
                    y1,
                    x1 + (x2 - x1) * second,
                    y1 + (y2 - y1) * second,
                    width,
                    ink,
                );
            }
        }
        self.focus_ring(r, radius, look.focus);
    }

    pub fn radio(&self, r: Rect, mut value: f32, look: Look) {
        value = clamp01(value);
        // Square languages keep square radio buttons; the dot says "one of many".
        let square = self.theme.radius < 2.0;
        let radius = if square { 0.0 } else { r.w * 0.5 };
        let plain = stroke_only(self.theme.style)
            || self.theme.style == SurfaceStyle::Bevel
            || self.theme.style == SurfaceStyle::Pixel
            || self.theme.style == SurfaceStyle::Sketch;
        let box_ = if plain {
            self.theme.surface_high
        } else {
            mix(self.theme.surface_high, self.theme.accent, value)
        };
        // A round well in a square-notched language would lose its notches.
        if !square
            && self.theme.style != SurfaceStyle::Sketch
            && self.theme.corner == Corner::Round
            && self.theme.style != SurfaceStyle::Neumorphic
            && self.theme.style != SurfaceStyle::Gloss
        {
            self.list.circle(r.cx(), r.cy(), radius, box_);
            if self.theme.border > 0.0 {
                self.list.ring(
                    r.cx(),
                    r.cy(),
                    radius,
                    self.theme.border,
                    self.theme.outline,
                );
            }
        } else {
            self.well(r, radius, box_);
        }
        let dot = r.w * 0.22 * back_out(value);
        if dot > 0.2 {
            let mut ink = Self::on(box_);
            if stroke_only(self.theme.style) {
                ink = self.theme.accent;
            } else if plain {
                ink = self.theme.text;
            }
            if square || self.theme.corner == Corner::Pixel {
                self.list.rounded_rect(
                    Rect::new(r.cx() - dot, r.cy() - dot, dot * 2.0, dot * 2.0),
                    0.0,
                    ink,
                );
            } else {
                self.list.circle(r.cx(), r.cy(), dot, ink);
            }
        }
        self.focus_ring(r, radius, look.focus);
    }

    /// value: 0..1 along the track.
    pub fn slider(&self, r: Rect, mut value: f32, look: Look) {
        value = clamp01(value);
        let chunky = self.theme.style == SurfaceStyle::Hard
            || self.theme.style == SurfaceStyle::Bevel
            || self.theme.style == SurfaceStyle::Pixel;
        let track_h = if chunky {
            2.0 * self.theme.border + 8.0
        } else {
            8.0
        };
        let thumb_size = r.h.min(34.0);
        let track = Rect::new(
            r.x + thumb_size * 0.5,
            r.cy() - track_h * 0.5,
            r.w - thumb_size,
            track_h,
        );
        let track_radius = self.theme.radius.min(track_h * 0.5);
        if self.theme.style == SurfaceStyle::Sketch {
            // A pen line for the track and a marker stroke for the filled part.
            self.list.line(
                track.x,
                r.cy() + wobble(r, 1) * 1.5,
                track.x + track.w,
                r.cy() + wobble(r, 2) * 1.5,
                self.theme.border,
                self.theme.outline,
            );
            if value > 0.01 {
                self.list.line(
                    track.x,
                    r.cy(),
                    track.x + track.w * value,
                    r.cy(),
                    9.0,
                    self.theme.accent.with_alpha(0.85),
                );
            }
        } else {
            self.well(track, track_radius, self.theme.surface_high);
            let inset = if chunky { self.theme.border } else { 0.0 };
            let filled = Rect::new(
                track.x + inset,
                track.y + inset,
                (track.w - 2.0 * inset) * value,
                track.h - 2.0 * inset,
            );
            if filled.w > 1.0 {
                self.list.rounded_rect(
                    filled,
                    if chunky { 0.0 } else { track_radius },
                    self.theme.accent,
                );
            }
        }
        let thumb = Rect::new(
            track.x + track.w * value - thumb_size * 0.5,
            r.cy() - thumb_size * 0.5,
            thumb_size,
            thumb_size,
        );
        let thumb_radius = self.theme.radius.min(thumb_size * 0.5);
        match self.theme.style {
            SurfaceStyle::Outline | SurfaceStyle::Glow => {
                self.fill(thumb, thumb_radius, self.theme.accent);
            }
            SurfaceStyle::Hard | SurfaceStyle::Pixel | SurfaceStyle::Sketch => {
                self.fill(thumb, thumb_radius, WHITE);
                self.stroke(
                    thumb,
                    thumb_radius,
                    self.theme.border.min(4.0),
                    self.theme.outline,
                );
            }
            SurfaceStyle::Neumorphic | SurfaceStyle::Bevel | SurfaceStyle::Gloss => {
                self.surface(
                    thumb,
                    thumb_radius,
                    self.theme.surface,
                    self.theme.outline,
                    1.0 - look.press,
                    -1.0,
                );
            }
            _ => {
                self.list.shadow(
                    Rect::new(thumb.x, thumb.y + 3.0, thumb.w, thumb.h),
                    thumb_radius,
                    7.0,
                    Color::rgb(0x000000, 0.28),
                );
                self.fill(thumb, thumb_radius, WHITE);
                self.stroke(thumb, thumb_radius, 3.0, self.theme.accent);
            }
        }
        self.focus_ring(thumb, thumb_radius, look.focus);
    }

    pub fn progress(&self, r: Rect, mut value: f32) {
        value = clamp01(value);
        let radius = self.theme.radius.min(r.h * 0.5);
        self.well(r, radius, self.theme.surface_high);
        if self.theme.style == SurfaceStyle::Bevel || self.theme.corner == Corner::Pixel {
            // Blocks, as on old installers and pixel-art health bars.
            // A thin bar keeps a visible block: the inset gives way first.
            let inset = (self.theme.border + 2.0).min(r.h * 0.25);
            let block = (r.h - 2.0 * inset).max(2.0);
            let step = block * 0.7 + 3.0;
            let count = ((r.w - 2.0 * inset) * value / step) as i32;
            for i in 0..count {
                self.list.rounded_rect(
                    Rect::new(
                        r.x + inset + i as f32 * step,
                        r.y + inset,
                        block * 0.7,
                        block,
                    ),
                    0.0,
                    if self.theme.style == SurfaceStyle::Bevel {
                        self.theme.primary
                    } else {
                        self.theme.accent
                    },
                );
            }
            return;
        }
        let inset = if self.theme.style == SurfaceStyle::Hard {
            self.theme.border
        } else {
            0.0
        };
        let filled = Rect::new(
            r.x + inset,
            r.y + inset,
            (r.w - 2.0 * inset) * value,
            r.h - 2.0 * inset,
        );
        if filled.w < 1.0 {
            return;
        }
        if self.theme.style == SurfaceStyle::Gloss {
            self.list.gradient_rect(
                filled,
                radius,
                shade(self.theme.accent, 0.25),
                shade(self.theme.accent, -0.15),
            );
            self.list.gradient_rect(
                Rect::new(
                    filled.x + 1.0,
                    filled.y + 1.0,
                    filled.w - 2.0,
                    filled.h * 0.45,
                ),
                radius,
                self.theme.light,
                self.theme.light.with_alpha(0.1),
            );
        } else if self.theme.style == SurfaceStyle::Glow {
            self.list
                .glow(filled, radius, 12.0, self.theme.accent.with_alpha(0.5));
            self.fill(filled, radius, self.theme.accent);
        } else {
            self.list
                .rounded_rect(filled, (radius - inset).max(0.0), self.theme.accent);
        }
    }

    /// active: the selected tab's index, animated (1.4 is between tabs 1 and 2).
    pub fn tabs(&self, r: Rect, labels: &[&str], active: f32, look: Look) {
        let count = labels.len() as i32;
        if count == 0 {
            return;
        }
        let seg = r.w / count as f32;
        let radius = self.control_radius(r);
        let nearest = (active + 0.5) as i32;
        let boxed = self.theme.style == SurfaceStyle::Hard
            || self.theme.style == SurfaceStyle::Bevel
            || self.theme.style == SurfaceStyle::Pixel;
        let segmented = self.theme.style == SurfaceStyle::Neumorphic
            || self.theme.style == SurfaceStyle::Glass
            || self.theme.style == SurfaceStyle::Gloss
            || self.theme.style == SurfaceStyle::Soft && self.theme.radius >= 5.0;
        if segmented {
            // A segmented control: a well with a raised piece that slides.
            self.well(r, radius, self.theme.surface_high);
            let piece = Rect::new(r.x + 4.0 + active * seg, r.y + 4.0, seg - 8.0, r.h - 8.0);
            let tinted = self.theme.style != SurfaceStyle::Neumorphic;
            self.surface(
                piece,
                (radius - 4.0).max(0.0),
                if tinted {
                    self.theme.primary
                } else {
                    self.theme.surface
                },
                self.theme.outline,
                1.0,
                0.0,
            );
            for i in 0..count {
                let ink = if i == nearest {
                    if tinted {
                        self.theme.on_primary
                    } else {
                        self.theme.primary
                    }
                } else {
                    self.theme.text_muted
                };
                self.label(
                    labels[i as usize],
                    r.x + (i as f32 + 0.5) * seg,
                    baseline_for(r.cy(), 22.0),
                    22.0,
                    ink,
                    Align::Center,
                );
            }
        } else if boxed {
            // Separate tabs; the selected one is pushed in.
            for i in 0..count {
                let selected = i == nearest;
                let tab = Rect::new(r.x + i as f32 * seg, r.y, seg - 12.0, r.h);
                let tint = selected && self.theme.style != SurfaceStyle::Bevel;
                let content = self.surface(
                    tab,
                    radius,
                    if tint {
                        self.theme.accent
                    } else {
                        self.theme.secondary
                    },
                    self.theme.outline,
                    if selected { 0.0 } else { 1.0 },
                    -1.0,
                );
                self.label(
                    labels[i as usize],
                    content.cx(),
                    baseline_for(content.cy(), 22.0),
                    22.0,
                    if tint {
                        Self::on(self.theme.accent)
                    } else {
                        self.theme.on_secondary
                    },
                    Align::Center,
                );
            }
        } else {
            // Text on a rule, with a bar that slides under the selection.
            let active_ink = if self.theme.style == SurfaceStyle::Sketch {
                self.theme.on_primary
            } else {
                self.theme.primary
            };
            self.list.rounded_rect(
                Rect::new(r.x, r.y + r.h - 2.0, r.w, 2.0),
                0.0,
                self.theme.text_muted.with_alpha(0.3),
            );
            let bar = (self.theme.border + 2.0).max(4.0);
            let under = Rect::new(r.x + active * seg + 12.0, r.y + r.h - bar, seg - 24.0, bar);
            if self.theme.style == SurfaceStyle::Glow {
                self.list.glow(under, 0.0, 10.0, active_ink.with_alpha(0.6));
            }
            self.list.rounded_rect(
                under,
                if self.theme.radius > 4.0 {
                    bar * 0.5
                } else {
                    0.0
                },
                active_ink,
            );
            for i in 0..count {
                self.label(
                    labels[i as usize],
                    r.x + (i as f32 + 0.5) * seg,
                    baseline_for(r.cy() - 4.0, 22.0),
                    22.0,
                    if i == nearest {
                        if stroke_only(self.theme.style) {
                            self.theme.text
                        } else {
                            active_ink
                        }
                    } else {
                        self.theme.text_muted
                    },
                    Align::Center,
                );
            }
        }
        self.focus_ring(r, if boxed { 0.0 } else { radius }, look.focus);
    }

    pub fn field(&self, r: Rect, value: &str, caret: bool, look: Look) {
        let radius = self.theme.radius.min(12.0);
        let baseline = baseline_for(r.cy(), 24.0);
        if self.theme.underline_fields {
            // A line that thickens and takes the primary colour when focused.
            let thick = 2.0 + 2.0 * look.focus;
            self.list.rounded_rect(
                Rect::new(r.x, r.y + r.h - thick, r.w, thick),
                0.0,
                mix(self.theme.text_muted, self.theme.primary, look.focus),
            );
            let end = self.body(
                value,
                r.x + 2.0,
                baseline,
                24.0,
                self.theme.text,
                Align::Left,
            );
            if caret {
                self.list.rounded_rect(
                    Rect::new(r.x + 5.0 + end, r.cy() - 15.0, 2.5, 30.0),
                    0.0,
                    self.theme.primary,
                );
            }
            return;
        }
        let white =
            self.theme.style == SurfaceStyle::Bevel || self.theme.style == SurfaceStyle::Hard;
        let face = if white {
            self.theme.light
        } else {
            self.theme.surface_high
        };
        self.well(r, radius, face);
        let ink = if white {
            Self::on(face)
        } else {
            self.theme.text
        };
        let end = self.body(value, r.x + 20.0, baseline, 24.0, ink, Align::Left);
        if caret {
            self.list.rounded_rect(
                Rect::new(r.x + 23.0 + end, r.cy() - 15.0, 2.5, 30.0),
                0.0,
                if white || self.theme.style == SurfaceStyle::Pixel {
                    ink
                } else {
                    self.theme.accent
                },
            );
        }
        self.focus_ring(r, radius, look.focus);
    }

    pub fn chip(&self, r: Rect, value: &str, mut selected: f32, look: Look) {
        selected = clamp01(selected);
        let radius = if self.theme.pill_chips {
            r.h * 0.5
        } else {
            self.control_radius(r)
        };
        let strokes = stroke_only(self.theme.style);
        let body_color = if strokes {
            self.theme.surface_high
        } else {
            mix(self.theme.surface_high, self.theme.accent, selected)
        };
        // Pills are always round, whatever corner type the language uses.
        if self.theme.pill_chips {
            self.list.rounded_rect(r, radius, body_color);
            if self.theme.border > 0.0 {
                self.list.bordered_rect(
                    r,
                    radius,
                    CLEAR,
                    self.theme.border,
                    mix(self.theme.outline, self.theme.accent, selected),
                );
            }
        } else {
            self.fill(r, radius, body_color);
            self.stroke(
                r,
                radius,
                if self.theme.style == SurfaceStyle::Hard {
                    self.theme.border - 1.0
                } else {
                    self.theme.border
                },
                if strokes {
                    mix(self.theme.outline, self.theme.accent, selected)
                } else {
                    self.theme.outline
                },
            );
        }
        let ink = if strokes {
            mix(self.theme.text_muted, self.theme.accent, selected)
        } else {
            mix(self.theme.text, Self::on(self.theme.accent), selected)
        };
        self.label(
            value,
            r.cx(),
            baseline_for(r.cy(), 19.0),
            19.0,
            ink,
            Align::Center,
        );
        self.focus_ring(r, radius, look.focus);
    }

    pub fn row(&self, r: Rect, value: &str, detail: &str, mut selected: f32, look: Look) {
        selected = clamp01(selected);
        let radius = self.theme.radius.min(10.0);
        let strokes = stroke_only(self.theme.style);
        if selected > 0.01 {
            if strokes {
                self.list.rounded_rect(
                    Rect::new(r.x, r.y + 6.0, 5.0, r.h - 12.0),
                    0.0,
                    self.theme.accent.with_alpha(selected),
                );
                self.list
                    .rounded_rect(r, 0.0, self.theme.accent.with_alpha(0.14 * selected));
            } else {
                self.list.rounded_rect(
                    r,
                    radius,
                    self.theme
                        .primary
                        .with_alpha(self.theme.primary.a * selected),
                );
            }
        }
        // A hairline between rows keeps a list readable without boxes.
        self.list.rounded_rect(
            Rect::new(r.x + 16.0, r.y + r.h - 1.0, r.w - 32.0, 1.5),
            0.0,
            self.theme.text_muted.with_alpha(0.22 * (1.0 - selected)),
        );
        let ink = if strokes {
            self.theme.text
        } else {
            mix(self.theme.text, self.theme.on_primary, selected)
        };
        self.body(
            value,
            r.x + 22.0,
            baseline_for(r.cy(), 23.0),
            23.0,
            ink,
            Align::Left,
        );
        self.body(
            detail,
            r.x + r.w - 22.0,
            baseline_for(r.cy(), 21.0),
            21.0,
            if strokes {
                self.theme.text_muted
            } else {
                mix(self.theme.text_muted, self.theme.on_primary, selected)
            },
            Align::Right,
        );
        self.focus_ring(r, radius, look.focus);
    }

    /// The colours of text drawn on the page rather than on a panel.
    pub fn page_text(&self) -> Color {
        if self.theme.page_text.a > 0.0 {
            self.theme.page_text
        } else {
            self.theme.text
        }
    }

    pub fn page_text_muted(&self) -> Color {
        if self.theme.page_text_muted.a > 0.0 {
            self.theme.page_text_muted
        } else {
            self.theme.text_muted
        }
    }

    /// Black or white, whichever reads on the given colour.
    pub fn on(background: Color) -> Color {
        let luminance = 0.299 * background.r + 0.587 * background.g + 0.114 * background.b;
        if luminance > 0.58 {
            Color::rgb(0x000000, 1.0)
        } else {
            Color::rgb(0xffffff, 1.0)
        }
    }
}

const CLEAR: Color = Color::new(0.0, 0.0, 0.0, 0.0);
const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
/// amount > 0 lightens toward white, < 0 darkens toward black.
fn shade(c: Color, amount: f32) -> Color {
    let target = if amount > 0.0 {
        Color::new(1.0, 1.0, 1.0, c.a)
    } else {
        Color::new(0.0, 0.0, 0.0, c.a)
    };
    mix(c, target, amount.abs())
}

/// Baseline that centres a line of text of the given size on cy.
fn baseline_for(cy: f32, size: f32) -> f32 {
    cy + size * 0.35
}

/// A repeatable "random" offset in -1..1 for hand-drawn lines. It depends on
/// the size of the shape only, so a control keeps its wobble while it moves.
fn wobble(r: Rect, index: i32) -> f32 {
    let seed = r.w * 12.9898 + r.h * 78.233 + index as f32 * 37.719;
    let value = seed.sin() * 43758.547;
    (value - value.floor()) * 2.0 - 1.0
}

fn stroke_only(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Outline || style == SurfaceStyle::Glow
}
