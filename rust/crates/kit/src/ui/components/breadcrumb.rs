// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Breadcrumb, the path to where the player is.

use crate::core::tween::{Spring, clamp01};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_label};
use crate::ui::theme::{Corner, FontRole, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CrumbSeparator {
    /// >
    #[default]
    Chevron,
    /// /
    Slash,
    /// a small dot
    Dot,
}

impl CrumbSeparator {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Chevron, Self::Slash, Self::Dot];
}

#[derive(Clone, Copy)]
pub struct BreadcrumbStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// between a segment and the separator beside it
    pub gap: f32,
    /// the separator's height
    pub separator_size: f32,
    /// chips = true
    pub chip_height: f32,
    /// inside a chip, left and right
    pub chip_padding: f32,
    pub text_size: f32,
    pub separator: CrumbSeparator,
    /// every segment sits on a chip; the last one is selected
    pub chips: bool,
    /// drawn straight on the page: use the page's text colours
    pub on_page: bool,
    /// more segments than this fold into "..."; 0: only when too long
    pub max_segments: i32,
    /// how far a new segment slides in
    pub travel: f32,
}

impl Default for BreadcrumbStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            gap: 12.0,
            separator_size: 16.0,
            chip_height: 40.0,
            chip_padding: 14.0,
            text_size: 24.0,
            separator: CrumbSeparator::Chevron,
            chips: false,
            on_page: true,
            max_segments: 0,
            travel: 26.0,
        }
    }
}

#[derive(Clone)]
pub struct BreadcrumbSegment {
    pub text: String,
    /// 0 absent .. 1 present
    pub shown: Spring,
    /// 1: inside the ellipsis
    pub fold: Spring,
    /// 1: the end of the path, where the player is
    pub last: Spring,
    pub leaving: bool,
    /// The label's width in the theme's face. Only drawing has the fonts,
    /// so draw() notes it here and the next update() lays the path out
    /// with it. It is a measurement, not state: drawing twice notes the
    /// same number.
    pub width: Cell<f32>,
}

impl Default for BreadcrumbSegment {
    fn default() -> Self {
        Self {
            text: String::new(),
            shown: Spring::default(),
            fold: Spring::default(),
            last: Spring::default(),
            leaving: false,
            width: Cell::new(-1.0),
        }
    }
}

/// A path of segments: "Home > Library > Saves". It takes no input: the screen
/// sets the path, and the component animates the difference. A new segment
/// slides in, a removed one fades where it stood, and when the path is longer
/// than the bounds the middle folds into an ellipsis.
///
///   ui::Breadcrumb crumbs;
///   crumbs.style.theme = theme;
///   crumbs.set_bounds({400, 240, 700, 40});
///   crumbs.set_path({"Home", "Library"}, false);
///   ...
///   crumbs.push("Saves");      // the player went deeper
///   crumbs.pop();              // ... and came back
///   crumbs.update(dt);
///   crumbs.draw(canvas);
#[derive(Clone)]
pub struct Breadcrumb {
    pub style: BreadcrumbStyle,
    segments: Vec<BreadcrumbSegment>,
    bounds: Rect,
    ellipsis: Spring,
    folded: i32,
    /// the next measured layout appears without animating
    settle: bool,
}

impl Default for Breadcrumb {
    fn default() -> Self {
        Self {
            style: BreadcrumbStyle::default(),
            segments: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 600.0, 40.0),
            ellipsis: Spring::default(),
            folded: 0,
            settle: true,
        }
    }
}

impl Breadcrumb {
    /// Replaces the path. Segments both paths start with stay where they are;
    /// with animate the rest fades out and the new ones slide in.
    pub fn set_path(&mut self, path: &[String], animate: bool) {
        // Keep what both paths start with; everything after the first difference
        // leaves, and the rest of the new path arrives.
        let mut kept: usize = 0;
        let mut same = true;
        for segment in &mut self.segments {
            if segment.leaving {
                continue;
            }
            if same && kept < path.len() && segment.text == path[kept] {
                kept += 1;
            } else {
                same = false;
                segment.leaving = true;
            }
        }
        for i in kept..path.len() {
            self.push(&path[i]);
        }
        if animate {
            return;
        }
        self.segments.retain(|segment| !(segment.leaving));
        for segment in &mut self.segments {
            segment.shown.snap(1.0);
        }
        self.settle = true;
    }

    pub fn push(&mut self, text: &str) {
        let mut segment = BreadcrumbSegment {
            text: text.to_string(),
            ..BreadcrumbSegment::default()
        };
        segment.shown.target = 1.0;
        self.segments.push(segment);
    }

    /// Removes the last segment. Returns false when the path was empty.
    pub fn pop(&mut self) -> bool {
        let last = self.segments.iter_mut().rfind(|segment| !segment.leaving);
        match last {
            Some(segment) => {
                segment.leaving = true;
                true
            }
            None => false,
        }
    }

    pub fn path(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for segment in &self.segments {
            if !segment.leaving {
                out.push(segment.text.clone());
            }
        }
        out
    }

    pub fn depth(&self) -> i32 {
        self.segments.iter().filter(|s| !s.leaving).count() as i32
    }

    /// How many segments are folded into the ellipsis. Labels are measured when
    /// the component is drawn (a segment not drawn yet counts with an estimate),
    /// so this is exact from the frame after a segment first appears.
    pub fn folded(&self) -> i32 {
        self.folded
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn update(&mut self, dt: f32) {
        let omega = self.style.base.omega().max(14.0);
        let alive: Vec<usize> = (0..self.segments.len())
            .filter(|&i| !self.segments[i].leaving)
            .collect();
        let count = alive.len() as i32;
        let measured = alive.iter().all(|&i| self.segments[i].width.get() >= 0.0);
        // Fold the segments after the first, one more at a time, until the path
        // fits. The first and the last always stay: where it starts and where
        // the player is.
        let separator = self.separator_advance();
        let total = |folded: i32| -> f32 {
            let mut width: f32 = 0.0;
            let mut pieces: i32 = 0;
            for i in 0..count {
                if i >= 1 && i <= folded {
                    continue;
                }
                // A segment that has not been drawn yet has no measured width:
                // until it has one, an average glyph stands in for its letters, so
                // a path too long for the bounds folds on the frame it is set.
                let segment = &self.segments[alive[i as usize]];
                let guess = segment.text.len() as f32
                    * (self.style.text_size * 0.56 + self.style.base.theme.tracking)
                    + (if self.style.chips {
                        2.0 * self.style.chip_padding
                    } else {
                        0.0
                    });
                width += if segment.width.get() >= 0.0 {
                    segment.width.get()
                } else {
                    guess
                };
                pieces += 1;
            }
            if folded > 0 {
                width += self.ellipsis_width();
                pieces += 1;
            }
            width + separator * (pieces - 1).max(0) as f32
        };
        let most = (count - 2).max(0);
        let mut folded: i32 = 0;
        if self.style.max_segments >= 2 && count > self.style.max_segments {
            folded = count - self.style.max_segments;
        }
        while folded < most && total(folded) > self.bounds.w {
            folded += 1;
        }
        self.folded = folded.max(0).min(most);
        self.ellipsis.target = if self.folded > 0 { 1.0 } else { 0.0 };
        for i in 0..count {
            let segment = &mut self.segments[alive[i as usize]];
            segment.fold.target = if i >= 1 && i <= self.folded { 1.0 } else { 0.0 };
            segment.last.target = if i == count - 1 { 1.0 } else { 0.0 };
        }
        // A path set without animation appears already folded.
        if self.settle && measured {
            self.ellipsis.snap(self.ellipsis.target);
            for &i in &alive {
                let segment = &mut self.segments[i];
                segment.fold.snap(segment.fold.target);
                segment.last.snap(segment.last.target);
            }
            self.settle = false;
        }
        self.ellipsis.update(dt, omega);
        for segment in &mut self.segments {
            if segment.leaving {
                segment.shown.target = 0.0;
            }
            // Leaving is quicker than arriving.
            segment
                .shown
                .update(dt, if segment.leaving { omega * 1.4 } else { omega });
            segment.fold.update(dt, omega);
            segment.last.update(dt, omega);
        }
        self.segments
            .retain(|s| !(s.leaving && s.shown.value < 0.01));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let strong = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let muted = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let cy = self.bounds.cy();
        let baseline = cy + self.style.text_size * 0.35;
        let separator = self.separator_advance();
        let right = self.bounds.x + self.bounds.w;
        let inset = if self.style.chips {
            self.style.chip_padding
        } else {
            0.0
        };
        // One segment's body: its chip (when it has one) and its label.
        let piece = |segment: &BreadcrumbSegment, x: f32, alpha: f32, room: f32| {
            if alpha <= 0.01 {
                return;
            }
            list.push_opacity(alpha);
            let label = fit_label(
                &paint,
                &segment.text,
                self.style.text_size,
                (room - 2.0 * inset).max(30.0),
            );
            let mut ink = mix(muted, strong, segment.last.value);
            if self.style.chips {
                let width = paint.label_width(&label, self.style.text_size) + 2.0 * inset;
                ink = draw_chip(
                    &paint,
                    list,
                    theme,
                    Rect::new(
                        x,
                        cy - self.style.chip_height * 0.5,
                        width,
                        self.style.chip_height,
                    ),
                    segment.last.value,
                );
            }
            paint.label(
                &label,
                x + inset,
                baseline,
                self.style.text_size,
                ink,
                Align::Left,
            );
            list.pop_opacity();
        };
        let mut x = self.bounds.x;
        let mut ghost = x; // where a leaving segment is drawn: after what remains
        let mut alive: i32 = 0; // segments of the path passed so far
        let mut any = false; // something stands to the left: a separator is due
        for segment in &self.segments {
            segment
                .width
                .set(paint.label_width(&segment.text, self.style.text_size) + 2.0 * inset);
            let shown = clamp01(segment.shown.value);
            if segment.leaving {
                // It fades where it stood and drifts on, taking no room: what
                // replaces it can arrive in the same place.
                let drift = if self.style.base.reduced_motion {
                    0.0
                } else {
                    self.style.travel * 0.35 * (1.0 - shown)
                };
                if any {
                    self.draw_separator(
                        canvas,
                        ghost + separator * 0.5 + drift,
                        cy,
                        muted.with_alpha(0.7 * shown),
                    );
                    ghost += separator;
                }
                piece(segment, ghost + drift, shown, right - ghost);
                ghost += segment.width.get();
                any = true;
                continue;
            }
            if alive == 1 {
                // The ellipsis stands right after the first segment.
                let amount = clamp01(self.ellipsis.value);
                if amount > 0.01 {
                    self.draw_separator(
                        canvas,
                        x + separator * amount * 0.5,
                        cy,
                        muted.with_alpha(0.7 * amount),
                    );
                    x += separator * amount;
                    list.push_opacity(amount);
                    let mut dots_x = x;
                    if self.style.chips {
                        draw_chip(
                            &paint,
                            list,
                            theme,
                            Rect::new(
                                x,
                                cy - self.style.chip_height * 0.5,
                                self.ellipsis_width(),
                                self.style.chip_height,
                            ),
                            0.0,
                        );
                        dots_x += inset;
                    }
                    let r = self.style.text_size * 0.075;
                    let pitch = self.style.text_size * 0.3;
                    let dots_y = if self.style.chips { cy } else { baseline - r };
                    for dot in 0_i32..3 {
                        let cx = dots_x + r + pitch * dot as f32;
                        if theme.corner == Corner::Pixel || theme.label == FontRole::Pixel {
                            list.rounded_rect(
                                Rect::new(cx - r, dots_y - r, 2.0 * r, 2.0 * r),
                                0.0,
                                if self.style.chips { theme.text } else { muted },
                            );
                        } else {
                            list.circle(
                                cx,
                                dots_y,
                                r,
                                if self.style.chips { theme.text } else { muted },
                            );
                        }
                    }
                    list.pop_opacity();
                    x += self.ellipsis_width() * amount;
                }
            }
            let fold = clamp01(segment.fold.value);
            let presence = shown * (1.0 - fold);
            if alive > 0 {
                self.draw_separator(
                    canvas,
                    x + separator * presence * 0.5,
                    cy,
                    muted.with_alpha(0.7 * presence),
                );
                x += separator * presence;
            }
            // A folding label fades before its room is gone, so it never sits
            // on top of its neighbour.
            let slide = if self.style.base.reduced_motion {
                0.0
            } else {
                -self.style.travel * (1.0 - shown)
            };
            piece(
                segment,
                x + slide,
                shown * clamp01(1.0 - fold * 1.6),
                right - x,
            );
            x += segment.width.get() * presence;
            ghost = x;
            any = true;
            alive += 1;
        }
    }

    fn separator_advance(&self) -> f32 {
        let glyph = if self.style.separator == CrumbSeparator::Dot {
            self.style.separator_size * 0.3
        } else {
            self.style.separator_size * 0.5
        };
        2.0 * self.style.gap + glyph
    }

    fn ellipsis_width(&self) -> f32 {
        let dots = self.style.text_size * 0.75;
        if self.style.chips {
            dots + 2.0 * self.style.chip_padding
        } else {
            dots
        }
    }

    fn draw_separator(&self, canvas: &Canvas<'_>, x: f32, cy: f32, ink: Color) {
        let list = canvas.list;
        let half = self.style.separator_size * 0.5;
        let reach = self.style.separator_size * 0.25;
        match self.style.separator {
            CrumbSeparator::Chevron => {
                list.line(x - reach, cy - half, x + reach, cy, 2.2, ink);
                list.line(x + reach, cy, x - reach, cy + half, 2.2, ink);
            }
            CrumbSeparator::Slash => {
                list.line(x + reach, cy - half, x - reach, cy + half, 2.2, ink);
            }
            CrumbSeparator::Dot => {
                let r = self.style.separator_size * 0.15;
                if self.style.base.theme.corner == Corner::Round
                    && self.style.base.theme.radius >= 2.0
                {
                    list.circle(x, cy, r, ink);
                } else {
                    list.rounded_rect(Rect::new(x - r, cy - r, 2.0 * r, 2.0 * r), 0.0, ink);
                }
            }
        }
    }
}

/// A chip's body the way Painter::chip builds it, without its fixed label, so
/// the text size stays a knob. Returns the colour of text on it.
fn draw_chip(paint: &Painter<'_>, list: &DrawList, theme: &Theme, r: Rect, selected: f32) -> Color {
    let strokes = theme.style == SurfaceStyle::Outline || theme.style == SurfaceStyle::Glow;
    let radius = if theme.pill_chips {
        r.h * 0.5
    } else {
        paint.control_radius(r)
    };
    let body = if strokes {
        theme.surface_high
    } else {
        mix(theme.surface_high, theme.accent, selected)
    };
    let edge = if strokes {
        mix(theme.outline, theme.accent, selected)
    } else {
        theme.outline
    };
    if theme.pill_chips {
        // Pills are always round, whatever corner type the language uses.
        list.rounded_rect(r, radius, body);
        if theme.border > 0.0 {
            list.bordered_rect(
                r,
                radius,
                Color::new(0.0, 0.0, 0.0, 0.0),
                theme.border,
                mix(theme.outline, theme.accent, selected),
            );
        }
    } else {
        paint.fill(r, radius, body);
        paint.stroke(
            r,
            radius,
            if theme.style == SurfaceStyle::Hard {
                theme.border - 1.0
            } else {
                theme.border
            },
            edge,
        );
    }
    if strokes {
        mix(theme.text_muted, theme.accent, selected)
    } else {
        mix(theme.text, Painter::on(theme.accent), selected)
    }
}
