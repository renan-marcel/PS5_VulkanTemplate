// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Sheet, a drawer that slides in from an edge.

use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::components::overlay::{draw_overlay_panel, wrap_heading};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SheetEdge {
    #[default]
    Left,
    Right,
    Bottom,
}

impl SheetEdge {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];
}

#[derive(Clone, Copy)]
pub struct SheetStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub edge: SheetEdge,
    /// width of a side sheet, height of a bottom sheet
    pub size: f32,
    /// above 0 the sheet floats this far from the edges, fully rounded
    pub margin: f32,
    /// between the panel's edge and the title and content
    pub padding: f32,
    /// margin 0: how far the panel continues off screen (see below)
    pub overhang: f32,
    /// room left free at the bottom of the bounds, for a hint row:
    pub footer: f32,
    /// the panel stops above it, the scrim still covers it
    pub title_size: f32,
    /// a short grab bar on the inner edge
    pub handle: bool,
    /// a hairline under the title
    pub divider: bool,
    /// the blurred screen behind (needs canvas.glass), else solid
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// opacity of the veil over the screen
    pub scrim: f32,
    pub scrim_color: Color,
    /// leaving is this much quicker than arriving
    pub exit_speed: f32,
    /// back closes it; false refuses softly
    pub dismissable: bool,
}

impl Default for SheetStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            edge: SheetEdge::Right,
            size: 560.0,
            margin: 0.0,
            padding: 36.0,
            overhang: 96.0,
            footer: 0.0,
            title_size: 34.0,
            handle: true,
            divider: true,
            frosted: true,
            frost: 0.55,
            scrim: 0.5,
            scrim_color: Color::new(0.0, 0.0, 0.0, 1.0),
            exit_speed: 1.6,
            dismissable: true,
        }
    }
}

/// A drawer over a scrim with a title and room for anything. The kit rounds
/// all four corners of a shape or none, so an attached sheet (margin 0) is a
/// whole themed panel pushed partly off screen: only its inner edge shows, and
/// a spring that overshoots never opens a gap at the screen's edge.
///
///   ui::Sheet sheet;
///   sheet.style.theme = theme;
///   sheet.set_title("Queue");
///   sheet.content = [&](ui::Canvas &canvas, const gfx::Rect &, float) { list.draw(canvas); };
///   list.set_bounds(sheet.content_rect());
///   sheet.open(feedback);
///   ...
///   if (sheet.is_open() && sheet.handle(input, feedback) == ui::Event::none)
///       list.handle(input, feedback); // the sheet only wants back
///   sheet.update(dt);
///   sheet.draw(canvas);
#[derive(Clone)]
pub struct Sheet {
    pub style: SheetStyle,
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    title: String,
    bounds: Rect,
    open: bool,
    fade: Spring,
    slide: Bounce,
    refusal: Pulse,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            style: SheetStyle::default(),
            content: None,
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            open: false,
            fade: Spring::default(),
            slide: Bounce::default(),
            refusal: Pulse::default(),
        }
    }
}

impl Sheet {
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// The screen the sheet is attached to: the whole canvas by default. The
    /// panel never draws outside it.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens and plays sounds.open.
    pub fn open(&mut self, feedback: &mut Feedback) {
        if !self.visible() {
            self.fade.snap(0.0);
            self.slide.snap(0.0);
        }
        self.open = true;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.panel_rect().cx(),
            1.0,
            1.0,
        );
    }

    /// Closes and plays sounds.close. Does nothing when already closed.
    pub fn close(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.open = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.panel_rect().cx(),
            1.0,
            1.0,
        );
    }

    /// Closes without a sound or an exit animation (a screen change).
    pub fn dismiss(&mut self) {
        self.open = false;
        self.fade.snap(0.0);
        self.slide.snap(0.0);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Still on screen: open, or animating out.
    pub fn visible(&self) -> bool {
        self.open || self.fade.value > 0.004
    }

    /// Back closes the sheet (Event::cancelled). Everything else is yours:
    /// forward the input to what lives inside when this returns Event::none.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open || !input.is_pressed(Action::Back) {
            return Event::None;
        }
        if !self.style.dismissable {
            let at = self.panel_rect().cx();
            return refuse(feedback, &self.style.base, input, &mut self.refusal, at);
        }
        self.close(feedback);
        Event::Cancelled
    }

    pub fn update(&mut self, dt: f32) {
        let omega = self.style.base.omega();
        if self.open {
            self.fade.target = 1.0;
            self.fade.update(dt, omega * 1.2);
            self.slide.target = 1.0;
            // A drawer is a large thing: a hard bounce on it reads as a glitch.
            self.slide
                .update(dt, omega, self.style.base.damping().max(0.7));
        } else {
            let out = omega * self.style.exit_speed.max(0.1);
            self.fade.target = 0.0;
            self.fade.update(dt, out);
            self.slide.target = 0.0;
            self.slide.update(dt, out, 1.0);
        }
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.content.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(&self, canvas: &Canvas<'_>, content: Option<&dyn Fn(&Canvas<'_>, Rect, f32)>) {
        if !self.visible() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let fade = clamp01(self.fade.value);
        list.rounded_rect(
            self.bounds,
            0.0,
            self.style.scrim_color.with_alpha(self.style.scrim * fade),
        );
        let panel = self.panel_rect();
        let attached = self.style.margin <= 0.0;
        let over = if attached {
            self.style.overhang.max(0.0)
        } else {
            0.0
        };
        let shape = match self.style.edge {
            SheetEdge::Left => Rect::new(
                panel.x - over,
                panel.y - over,
                panel.w + over,
                panel.h + 2.0 * over,
            ),
            SheetEdge::Right => Rect::new(
                panel.x,
                panel.y - over,
                panel.w + over,
                panel.h + 2.0 * over,
            ),
            SheetEdge::Bottom => Rect::new(
                panel.x - over,
                panel.y,
                panel.w + 2.0 * over,
                panel.h + over,
            ),
        };
        // Closed, the sheet is one whole size (and its shadow) beyond the edge.
        let still = self.style.base.reduced_motion;
        let hidden = if still { 0.0 } else { 1.0 - self.slide.value };
        let travel = (if self.style.edge == SheetEdge::Bottom {
            panel.h
        } else {
            panel.w
        }) + self.style.margin.max(0.0)
            + 48.0;
        let mut dx = shake(self.refusal.value, canvas.time, 10.0, 9.0);
        let mut dy: f32 = 0.0;
        if self.style.edge == SheetEdge::Left {
            dx -= hidden * travel;
        } else if self.style.edge == SheetEdge::Right {
            dx += hidden * travel;
        } else {
            dy += hidden * travel;
        }
        // The slide carries the motion; the fade only softens its first frames.
        let opacity = if still { fade } else { clamp01(fade * 3.0) };
        // Cut at the bounds: an attached panel overhangs them on purpose, and a
        // footer below must stay clear.
        list.push_clip(self.room());
        list.push_opacity(opacity);
        list.push_transform(1.0, 0.0, 0.0, dx, dy);
        draw_overlay_panel(
            canvas,
            theme,
            shape,
            self.style.frosted,
            self.style.frost,
            -1.0,
        );
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.handle {
            let bar = theme.text_muted.with_alpha(0.45);
            let radius = if theme.corner == Corner::Round {
                HANDLE_THICKNESS * 0.5
            } else {
                0.0
            };
            if self.style.edge == SheetEdge::Bottom {
                paint.fill(
                    Rect::new(
                        panel.cx() - HANDLE_LENGTH * 0.5,
                        panel.y + HANDLE_INSET,
                        HANDLE_LENGTH,
                        HANDLE_THICKNESS,
                    ),
                    radius,
                    bar,
                );
            } else if self.style.edge == SheetEdge::Left {
                paint.fill(
                    Rect::new(
                        panel.x + panel.w - HANDLE_INSET - HANDLE_THICKNESS,
                        panel.cy() - HANDLE_LENGTH * 0.5,
                        HANDLE_THICKNESS,
                        HANDLE_LENGTH,
                    ),
                    radius,
                    bar,
                );
            } else {
                paint.fill(
                    Rect::new(
                        panel.x + HANDLE_INSET,
                        panel.cy() - HANDLE_LENGTH * 0.5,
                        HANDLE_THICKNESS,
                        HANDLE_LENGTH,
                    ),
                    radius,
                    bar,
                );
            }
        }
        let area = self.content_rect();
        if !self.title.is_empty() {
            let title = wrap_heading(canvas, theme, &self.title, self.style.title_size, area.w, 1);
            let top = area.y - self.style.title_size * 1.25 - self.style.padding * 0.55;
            if !title.is_empty() {
                paint.heading_color(
                    &title[0],
                    area.x,
                    top + self.style.title_size * 0.9,
                    self.style.title_size,
                    theme.text,
                    Align::Left,
                );
            }
            if self.style.divider {
                list.rounded_rect(
                    Rect::new(area.x, area.y - self.style.padding * 0.3, area.w, 1.5),
                    0.0,
                    theme.text_muted.with_alpha(0.25),
                );
            }
        }
        if let Some(content) = content {
            content(canvas, area, opacity);
        }
        list.pop_transform();
        list.pop_opacity();
        list.pop_clip();
    }

    /// The part of the panel that is on screen once it has settled.
    pub fn panel_rect(&self) -> Rect {
        let m = self.style.margin.max(0.0);
        let b = self.room();
        match self.style.edge {
            SheetEdge::Left => {
                return Rect::new(
                    b.x + m,
                    b.y + m,
                    self.style.size.min(b.w - 2.0 * m),
                    b.h - 2.0 * m,
                );
            }
            SheetEdge::Right => {
                let width = self.style.size.min(b.w - 2.0 * m);
                return Rect::new(b.x + b.w - m - width, b.y + m, width, b.h - 2.0 * m);
            }
            SheetEdge::Bottom => {}
        }
        let height = self.style.size.min(b.h - 2.0 * m);
        Rect::new(b.x + m, b.y + b.h - m - height, b.w - 2.0 * m, height)
    }

    /// Where the content slot draws: give it to the component inside.
    pub fn content_rect(&self) -> Rect {
        let panel = self.panel_rect();
        let top = panel.y + self.style.padding + self.header_height();
        Rect::new(
            panel.x + self.style.padding,
            top,
            (panel.w - 2.0 * self.style.padding).max(0.0),
            (panel.y + panel.h - self.style.padding - top).max(0.0),
        )
    }

    fn header_height(&self) -> f32 {
        let mut height: f32 = 0.0;
        // The grab bar of a bottom sheet sits above the title.
        if self.style.handle && self.style.edge == SheetEdge::Bottom {
            height += HANDLE_INSET + HANDLE_THICKNESS;
        }
        if !self.title.is_empty() {
            height += self.style.title_size * 1.25 + self.style.padding * 0.55;
        }
        height
    }

    /// The bounds without the footer: where the panel may be.
    fn room(&self) -> Rect {
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w,
            (self.bounds.h - self.style.footer.max(0.0)).max(0.0),
        )
    }
}

const HANDLE_LENGTH: f32 = 56.0;
const HANDLE_THICKNESS: f32 = 5.0;
const HANDLE_INSET: f32 = 12.0;
