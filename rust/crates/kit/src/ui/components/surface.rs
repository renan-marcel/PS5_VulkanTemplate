// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: Panel, Divider, SectionHeader and Spacer.
//!
//! The furniture of a screen: the surface content sits on, the line between
//! two groups, the title above one. None of them takes input; they are placed
//! by the layout helpers (layout.rs) and made focusable, when a screen wants
//! that, by a ui::FocusGroup.
//!
//!   ui::Panel panel;
//!   panel.style.kind = ui::PanelKind::titled;
//!   panel.title = "Storage";
//!   panel.set_bounds(rect);
//!   panel.draw(canvas);
//!   draw_my_content(panel.content_rect());
//!
//! A panel, a divider and a section header can also be drawn "at" a rectangle
//! without set_bounds(), so one object serves a whole column of them.

use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::badge::{Badge, BadgeFill};
use crate::ui::components::component::{Canvas, ComponentStyle, fit_body, fit_label};
use crate::ui::components::layout::LayoutChild;
use crate::ui::components::progress::Status;
use crate::ui::fonts::upper;
use crate::ui::glyphs::{Button, GlyphStyle, button_width, draw_button};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DividerLine {
    #[default]
    Solid,
    Dashed,
    /// a groove: a dark line beside a light one, as if pressed into the surface
    Inset,
}

impl DividerLine {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Inset];
}

#[derive(Clone, Copy)]
pub struct DividerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub vertical: bool,
    pub line: DividerLine,
    /// 0: the theme's stroke (1.5 at least, 4 at most)
    pub thickness: f32,
    /// length of a dash ...
    pub dash: f32,
    /// ... and of the space after it
    pub dash_gap: f32,
    /// the line stops this far short of both ends
    pub inset: f32,
    /// alpha 0: the theme's stroke, or a muted text tone
    pub color: Color,
    /// it lies on a themed surface, not on the page
    pub on_panel: bool,
    pub label_size: f32,
    /// between the label and the line either side of it
    pub label_gap: f32,
}

impl Default for DividerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            vertical: false,
            line: DividerLine::Solid,
            thickness: 0.0,
            dash: 12.0,
            dash_gap: 8.0,
            inset: 0.0,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            on_panel: false,
            label_size: 18.0,
            label_gap: 14.0,
        }
    }
}

/// The width the line takes across its direction in this style and theme.
pub fn divider_thickness(style: &DividerStyle) -> f32 {
    if style.thickness > 0.0 {
        return style.thickness;
    }
    let theme = &style.base.theme;
    if theme.corner == Corner::Pixel {
        return theme.border.max(4.0);
    } // one pixel of the art, never thinner
    theme.border.clamp(1.5, 4.0)
}

/// A line through the middle of `bounds`, along its length; a label breaks it
/// in the centre. The theme decides what a line is: a pen stroke in the sketch
/// theme, square dashes in the pixel theme, a groove where surfaces are
/// bevelled or soft, a lit stroke on the sci-fi console.
pub fn draw_divider(canvas: &Canvas<'_>, style: &DividerStyle, bounds: Rect, label: &str) {
    let paint = Painter::new(canvas.list, canvas.fonts, &style.base.theme, canvas.glass);
    let upright = style.vertical;
    let a0 = (if upright { bounds.y } else { bounds.x }) + style.inset;
    let a1 = (if upright {
        bounds.y + bounds.h
    } else {
        bounds.x + bounds.w
    }) - style.inset;
    let c = if upright { bounds.cx() } else { bounds.cy() };
    if a1 <= a0 {
        return;
    }
    if label.is_empty() {
        draw_run(canvas, style, &paint, a0, a1, c);
        return;
    }
    // The label sits in the middle and the line stops either side of it.
    let size = style.label_size;
    let room = if upright {
        size
    } else {
        paint.label_width(label, size)
    };
    let middle = (a0 + a1) * 0.5;
    let hole = room * 0.5 + style.label_gap;
    draw_run(canvas, style, &paint, a0, middle - hole, c);
    draw_run(canvas, style, &paint, middle + hole, a1, c);
    let ink = if style.on_panel {
        style.base.theme.text_muted
    } else {
        paint.page_text_muted()
    };
    if upright {
        paint.label(label, c, middle + size * 0.35, size, ink, Align::Center);
    } else {
        paint.label(label, middle, c + size * 0.35, size, ink, Align::Center);
    }
}

/// A line between two groups, with an optional word in the middle ("OR").
#[derive(Clone)]
pub struct Divider {
    pub style: DividerStyle,
    pub label: String,
    bounds: Rect,
}

impl Default for Divider {
    fn default() -> Self {
        Self {
            style: DividerStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 400.0, 16.0),
        }
    }
}

impl Divider {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        draw_divider(canvas, &self.style, self.bounds, &self.label);
    }

    pub fn draw_bounds(&self, canvas: &Canvas<'_>, bounds: Rect) {
        draw_divider(canvas, &self.style, bounds, &self.label);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelKind {
    /// the theme's panel
    #[default]
    Plain,
    /// the same with a title bar
    Titled,
    /// sunk into what is behind it: a region inside a panel, a quiet group
    Well,
}

impl PanelKind {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Plain, Self::Titled, Self::Well];
}

#[derive(Clone, Copy)]
pub struct PanelStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: PanelKind,
    /// between the panel's edge and its content
    pub padding_x: f32,
    /// ...
    pub padding_y: f32,
    /// negative: the theme's card radius
    pub radius: f32,
    /// the title bar; 0 fits the title and the subtitle
    pub header_height: f32,
    /// room for the `footer` slot; 0: no footer
    pub footer_height: f32,
    /// width kept at the right of the title bar for `header_right`
    pub header_slot: f32,
    pub title_size: f32,
    pub subtitle_size: f32,
    /// false: no surface, only the title bar, rules and slots
    pub surface: bool,
    /// (the panel is laid on a surface drawn by something else)
    /// a line under the title bar (and over the footer)
    pub header_rule: bool,
    pub rule: DividerLine,
    /// a short bar in the accent colour before the title
    pub accent_bar: bool,
}

impl Default for PanelStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: PanelKind::Plain,
            padding_x: 24.0,
            padding_y: 20.0,
            radius: -1.0,
            header_height: 0.0,
            footer_height: 0.0,
            header_slot: 120.0,
            title_size: 24.0,
            subtitle_size: 19.0,
            surface: true,
            header_rule: true,
            rule: DividerLine::Solid,
            accent_bar: false,
        }
    }
}

/// A themed surface for a group of content: plain, with a title bar, or sunk.
/// It draws itself and tells you where the content goes.
#[derive(Clone)]
pub struct Panel {
    pub style: PanelStyle,
    /// PanelKind::titled
    pub title: String,
    /// a quieter line under the title
    pub subtitle: String,
    /// drawn at the right end of the title bar (a count, a switch)
    pub header_right: Option<Rc<dyn Fn(&Canvas<'_>, Rect)>>,
    /// drawn in the footer (style.footer_height > 0)
    pub footer: Option<Rc<dyn Fn(&Canvas<'_>, Rect)>>,
    bounds: Rect,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            style: PanelStyle::default(),
            title: String::new(),
            subtitle: String::new(),
            header_right: None,
            footer: None,
            bounds: Rect::new(0.0, 0.0, 480.0, 320.0),
        }
    }
}

impl Panel {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Where the content goes: inside the padding, under the title bar, above
    /// the footer.
    pub fn content_rect(&self) -> Rect {
        self.content_rect_bounds(self.bounds)
    }

    pub fn header_rect(&self) -> Rect {
        self.header_rect_bounds(self.bounds)
    }

    pub fn footer_rect(&self) -> Rect {
        self.footer_rect_bounds(self.bounds)
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_bounds(canvas, self.bounds);
    }

    /// The same for a rectangle given on the spot: one Panel object can draw
    /// every panel of a list.
    pub fn content_rect_bounds(&self, bounds: Rect) -> Rect {
        let head = self.header_size();
        let foot = self.style.footer_height.max(0.0);
        let top = bounds.y + head + self.style.padding_y;
        let bottom = bounds.y + bounds.h - foot - self.style.padding_y;
        Rect::new(
            bounds.x + self.style.padding_x,
            top,
            (bounds.w - 2.0 * self.style.padding_x).max(0.0),
            (bottom - top).max(0.0),
        )
    }

    pub fn header_rect_bounds(&self, bounds: Rect) -> Rect {
        Rect::new(
            bounds.x,
            bounds.y,
            bounds.w,
            self.header_size().min(bounds.h),
        )
    }

    pub fn footer_rect_bounds(&self, bounds: Rect) -> Rect {
        let height = self.style.footer_height.max(0.0).min(bounds.h);
        Rect::new(
            bounds.x + self.style.padding_x,
            bounds.y + bounds.h - height,
            (bounds.w - 2.0 * self.style.padding_x).max(0.0),
            height,
        )
    }

    pub fn draw_bounds(&self, canvas: &Canvas<'_>, bounds: Rect) {
        self.draw_bounds_with(canvas, bounds, self.footer.as_deref());
    }

    /// draw_bounds() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_bounds_with(
        &self,
        canvas: &Canvas<'_>,
        bounds: Rect,
        footer: Option<&dyn Fn(&Canvas<'_>, Rect)>,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let radius = (if self.style.radius >= 0.0 {
            self.style.radius
        } else {
            theme.radius_card
        })
        .min(bounds.w.min(bounds.h) * 0.5);
        if !self.style.surface {
            // Someone else drew what this panel lies on.
        } else if self.style.kind == PanelKind::Well {
            paint.well(bounds, radius, theme.surface_high);
        } else if self.style.radius < 0.0 {
            paint.panel(bounds);
        } else {
            // Painter::panel with a radius of our own.
            if theme.style == SurfaceStyle::Flat && theme.shadow.a > 0.0 && theme.shadow_blur > 0.0
            {
                list.shadow(
                    Rect::new(bounds.x, bounds.y + theme.shadow_offset, bounds.w, bounds.h),
                    radius,
                    theme.shadow_blur,
                    theme.shadow,
                );
            }
            paint.surface(bounds, radius, theme.surface, theme.outline, 1.0, -1.0);
        }
        let mut rule = DividerStyle::default();
        rule.base.theme = *theme;
        rule.line = self.style.rule;
        rule.on_panel = true;
        let left = bounds.x + self.style.padding_x;
        let width = (bounds.w - 2.0 * self.style.padding_x).max(0.0);
        if self.style.kind == PanelKind::Titled {
            let head = self.header_rect_bounds(bounds);
            let block = self.style.title_size * 1.15
                + (if self.subtitle.is_empty() {
                    0.0
                } else {
                    self.style.subtitle_size * 1.3
                });
            let top = head.y + (head.h - block) * 0.5;
            let mut x = left;
            if self.style.accent_bar {
                paint.fill(
                    Rect::new(x, top + 2.0, 5.0, block - 4.0),
                    if theme.corner == Corner::Round && theme.radius >= 6.0 {
                        2.5
                    } else {
                        0.0
                    },
                    theme.accent,
                );
                x += 17.0;
            }
            let slot = if self.header_right.is_some() {
                self.style.header_slot.min(width * 0.5)
            } else {
                0.0
            };
            let room = (left + width - slot - x - (if slot > 0.0 { 12.0 } else { 0.0 })).max(20.0);
            let baseline = top + self.style.title_size * 0.86;
            paint.label(
                &fit_label(&paint, &self.title, self.style.title_size, room),
                x,
                baseline,
                self.style.title_size,
                theme.text,
                Align::Left,
            );
            if !self.subtitle.is_empty() {
                paint.body(
                    &fit_body(&paint, &self.subtitle, self.style.subtitle_size, room),
                    x,
                    baseline + self.style.subtitle_size * 1.3,
                    self.style.subtitle_size,
                    theme.text_muted,
                    Align::Left,
                );
            }
            if self.header_right.is_some() {
                (self.header_right.as_ref().unwrap())(
                    canvas,
                    Rect::new(left + width - slot, head.y, slot, head.h),
                );
            }
            if self.style.header_rule {
                draw_divider(
                    canvas,
                    &rule,
                    Rect::new(left, head.y + head.h - 1.0, width, 2.0),
                    "",
                );
            }
        }
        if self.style.footer_height > 0.0 {
            let foot = self.footer_rect_bounds(bounds);
            if self.style.header_rule {
                draw_divider(
                    canvas,
                    &rule,
                    Rect::new(foot.x, foot.y - 1.0, foot.w, 2.0),
                    "",
                );
            }
            if let Some(footer) = footer {
                footer(canvas, foot);
            }
        }
    }

    fn header_size(&self) -> f32 {
        if self.style.kind != PanelKind::Titled {
            return 0.0;
        }
        if self.style.header_height > 0.0 {
            return self.style.header_height;
        }
        let block = self.style.title_size * 1.15
            + (if self.subtitle.is_empty() {
                0.0
            } else {
                self.style.subtitle_size * 1.3
            });
        block + self.style.padding_y * 1.2
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SectionRule {
    #[default]
    None,
    /// a line from the title to the action: the header rules its own row
    Trailing,
    /// a line along the bottom of the bounds
    Under,
}

impl SectionRule {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::None, Self::Trailing, Self::Under];
}

#[derive(Clone, Copy)]
pub struct SectionHeaderStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub title_size: f32,
    /// the title in capitals, whatever the theme does with labels
    pub caps: bool,
    /// between the title, the count, the line and the action
    pub gap: f32,
    pub count_kind: Status,
    pub count_fill: BadgeFill,
    pub count_height: f32,
    pub count_size: f32,
    /// a count of 0 hides the badge (a negative one always does)
    pub hide_zero: bool,
    /// the action's words
    pub hint_size: f32,
    /// the controller glyph before them
    pub glyph_size: f32,
    pub rule: SectionRule,
    pub line: DividerLine,
    /// it lies on a themed surface, not on the page
    pub on_panel: bool,
}

impl Default for SectionHeaderStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            title_size: 26.0,
            caps: false,
            gap: 14.0,
            count_kind: Status::Neutral,
            count_fill: BadgeFill::Tinted,
            count_height: 28.0,
            count_size: 17.0,
            hide_zero: false,
            hint_size: 20.0,
            glyph_size: 30.0,
            rule: SectionRule::Trailing,
            line: DividerLine::Solid,
            on_panel: false,
        }
    }
}

/// The title of a group: a name, how many things are in it, and what a button
/// does with them ("Triangle: sort").
///
///   ui::SectionHeader header;
///   header.title = "Recently played";
///   header.set_count(12);                    // pops when it changes
///   header.action = "Sort";
///   header.action_button = ui::Button::triangle;
///   header.set_bounds({96, 240, 800, 44});
#[derive(Clone)]
pub struct SectionHeader {
    pub style: SectionHeaderStyle,
    pub title: String,
    /// empty: no action hint
    pub action: String,
    /// the glyph before the action
    pub action_button: Button,
    bounds: Rect,
    count: i32,
    badge: Badge,
}

impl Default for SectionHeader {
    fn default() -> Self {
        Self {
            style: SectionHeaderStyle::default(),
            title: String::new(),
            action: String::new(),
            action_button: Button::None,
            bounds: Rect::new(0.0, 0.0, 600.0, 44.0),
            count: -1,
            badge: Badge::default(),
        }
    }
}

impl SectionHeader {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// A negative count hides the badge.
    pub fn set_count(&mut self, count: i32) {
        self.count = count;
        self.badge.set_count(count.max(0));
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    pub fn update(&mut self, dt: f32) {
        // The badge animates in the header's own style.
        self.badge.style.base.reduced_motion = self.style.base.reduced_motion;
        self.badge.style.base.theme = self.style.base.theme;
        self.badge.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_bounds(canvas, self.bounds);
    }

    pub fn draw_bounds(&self, canvas: &Canvas<'_>, bounds: Rect) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = if self.style.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let cy = bounds.cy();
        let mut right = bounds.x + bounds.w;
        // From the right: the action hint, a controller glyph and its words.
        if !self.action.is_empty() {
            let glyph = if self.action_button == Button::None {
                0.0
            } else {
                button_width(self.action_button, self.style.glyph_size) + 10.0
            };
            let limit = (bounds.w * 0.5 - glyph).max(20.0);
            let words = fit_label(&paint, &self.action, self.style.hint_size, limit);
            let text = paint.label_width(&words, self.style.hint_size);
            right -= text;
            paint.label(
                &words,
                right,
                cy + self.style.hint_size * 0.35,
                self.style.hint_size,
                quiet,
                Align::Left,
            );
            if self.action_button != Button::None {
                right -= glyph;
                let glyphs = if theme.dark {
                    GlyphStyle::dark()
                } else {
                    GlyphStyle::light()
                };
                draw_button(
                    list,
                    canvas.fonts,
                    &glyphs,
                    self.action_button,
                    right,
                    cy,
                    self.style.glyph_size,
                );
            }
            right -= self.style.gap;
        }
        let counted = self.count >= 0 && !(self.count == 0 && self.style.hide_zero);
        let mut badge = self.badge.clone();
        badge.style.base.theme = *theme;
        badge.style.base.reduced_motion = self.style.base.reduced_motion;
        badge.style.kind = self.style.count_kind;
        badge.style.fill = self.style.count_fill;
        badge.style.height = self.style.count_height;
        badge.style.text_size = self.style.count_size;
        badge.style.hide_zero = false;
        badge.style.align = Align::Left;
        if !self.style.on_panel {
            badge.style.backing = Color::new(theme.page.r, theme.page.g, theme.page.b, 1.0);
        }
        let badge_width = if counted {
            badge.width(&paint) + self.style.gap
        } else {
            0.0
        };
        let room = (right - bounds.x - badge_width).max(20.0);
        let words = fit_label(
            &paint,
            &(if self.style.caps {
                upper(&self.title)
            } else {
                self.title.clone()
            }),
            self.style.title_size,
            room,
        );
        let mut x = bounds.x;
        x += paint.label(
            &words,
            x,
            cy + self.style.title_size * 0.35,
            self.style.title_size,
            ink,
            Align::Left,
        );
        if counted {
            x += self.style.gap;
            badge.set_bounds(Rect::new(
                x,
                cy - self.style.count_height * 0.5,
                badge_width,
                self.style.count_height,
            ));
            badge.draw(canvas);
            x += badge_width - self.style.gap;
        }
        if self.style.rule == SectionRule::None {
            return;
        }
        let mut rule = DividerStyle::default();
        rule.base.theme = *theme;
        rule.line = self.style.line;
        rule.on_panel = self.style.on_panel;
        if self.style.rule == SectionRule::Trailing {
            x += self.style.gap;
            if right - x > 24.0 {
                draw_divider(canvas, &rule, Rect::new(x, cy - 1.0, right - x, 2.0), "");
            }
        } else {
            draw_divider(
                canvas,
                &rule,
                Rect::new(bounds.x, bounds.y + bounds.h - 2.0, bounds.w, 2.0),
                "",
            );
        }
    }
}

/// Empty children for a Row or a Column, named for what they are for:
///
///   const ui::LayoutChild bar[] = {ui::LayoutChild::fixed(160),   // a button
///                                  ui::Spacer::flex(),            // pushes the rest right
///                                  ui::LayoutChild::fixed(160)};
#[derive(Clone, Copy, Default)]
pub struct Spacer {}

impl Spacer {
    /// A gap of a fixed size.
    pub const fn fixed(size: f32) -> LayoutChild {
        LayoutChild::fixed(size, -1.0)
    }

    /// A gap that takes what is left (several share it by weight).
    pub const fn flex(weight: f32) -> LayoutChild {
        LayoutChild::flexible(weight, 0.0, 1000000000.0)
    }
}

/// The kit's spacing grid: multiples of 8 (and 4 for half a step), so gaps
/// between related things and between groups come from one scale.
pub const fn space(steps: f32) -> f32 {
    8.0 * steps
}

/// A repeatable "random" offset in -1..1 for hand-drawn lines. It depends on
/// the length of the line only, so a divider keeps its wobble while it moves.
fn wobble(length: f32, index: i32) -> f32 {
    let seed = length * 12.9898 + index as f32 * 37.719;
    let value = seed.sin() * 43758.547;
    (value - value.floor()) * 2.0 - 1.0
}

/// Surfaces that are lit from one side draw their lines as grooves.
fn grooved(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Neumorphic
}

fn divider_color(style: &DividerStyle, paint: &Painter<'_>) -> Color {
    if style.color.a > 0.0 {
        return style.color;
    }
    let theme = &style.base.theme;
    // Themes that draw borders have a colour for lines; the others get a
    // quiet tone of the text that is read where the line lies.
    if theme.border > 0.0 && theme.outline.a > 0.05 && theme.style != SurfaceStyle::Glass {
        return theme.outline;
    }
    if style.on_panel {
        theme.text_muted.with_alpha(0.32)
    } else {
        paint.page_text_muted().with_alpha(0.4)
    }
}

/// One straight run of the line from a0 to a1 along its direction, centred on
/// c across it.
fn draw_run(
    canvas: &Canvas<'_>,
    style: &DividerStyle,
    paint: &Painter<'_>,
    a0: f32,
    a1: f32,
    c: f32,
) {
    if a1 - a0 < 1.0 {
        return;
    }
    let theme = &style.base.theme;
    let list = canvas.list;
    let t = divider_thickness(style);
    let ink = divider_color(style, paint);
    let upright = style.vertical;
    let bar = |from: f32, to: f32, across: f32, width: f32, color: Color| {
        let r = if upright {
            Rect::new(across - width * 0.5, from, width, to - from)
        } else {
            Rect::new(from, across - width * 0.5, to - from, width)
        };
        // Thin lines keep square ends; a thick one in a round theme is a pill.
        let round_ = theme.corner == Corner::Round && theme.radius >= 6.0 && width >= 3.0;
        list.rounded_rect(r, if round_ { width * 0.5 } else { 0.0 }, color);
    };
    let pen = |from: f32, to: f32, seed: i32, color: Color| {
        // A ruled-by-hand stroke: its ends miss the line by a pixel or so.
        let lift = ((to - from) * 0.04).min(1.6);
        let j0 = wobble(a1 - a0, seed) * lift;
        let j1 = wobble(a1 - a0, seed + 1) * lift;
        if upright {
            list.line(c + j0, from, c + j1, to, t, color);
        } else {
            list.line(from, c + j0, to, c + j1, t, color);
        }
    };
    let sketch = theme.style == SurfaceStyle::Sketch;
    if style.line == DividerLine::Dashed {
        let mut dash = style.dash.max(2.0);
        let mut gap = style.dash_gap.max(1.0);
        if theme.corner == Corner::Pixel {
            // Dashes on the pixel grid: whole blocks, whole gaps.
            dash = t.max((dash / t).round() * t);
            gap = t.max((gap / t).round() * t);
        }
        let length = a1 - a0;
        let count = (((length + gap) / (dash + gap)) as i32).max(1);
        // Centre the pattern, so both ends finish on a whole dash.
        let used = count as f32 * dash + (count - 1) as f32 * gap;
        let start = a0 + (length - used).max(0.0) * 0.5;
        for i in 0..count {
            let from = start + i as f32 * (dash + gap);
            let to = (from + dash).min(a1);
            if sketch {
                pen(from, to, i * 2, ink);
            } else {
                bar(from, to, c, t, ink);
            }
        }
        return;
    }
    if style.line == DividerLine::Inset || grooved(theme) && style.color.a <= 0.0 {
        // Dark above (or left of) light: the edge a groove would shade and
        // the edge it would catch the light on.
        let dark = Color::new(
            theme.shadow.r,
            theme.shadow.g,
            theme.shadow.b,
            theme.shadow.a.clamp(0.3, 0.7),
        );
        let quiet = if style.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let light = if theme.light.a > 0.05 {
            theme.light
        } else {
            quiet.with_alpha(0.14)
        };
        let half = (t * 0.5).max(1.25);
        bar(a0, a1, c - half * 0.5, half, dark);
        bar(a0, a1, c + half * 0.5, half, light);
        return;
    }
    if sketch {
        pen(a0, a1, 0, ink);
        return;
    }
    if theme.style == SurfaceStyle::Glow {
        let lit = if upright {
            Rect::new(c - t * 0.5, a0, t, a1 - a0)
        } else {
            Rect::new(a0, c - t * 0.5, a1 - a0, t)
        };
        list.glow(lit, 0.0, 8.0, ink.with_alpha(0.3));
    }
    bar(a0, a1, c, t, ink);
}
