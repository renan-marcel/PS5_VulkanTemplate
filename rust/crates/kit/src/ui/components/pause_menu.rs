// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: PauseMenu, the overlay a game shows when it stops.

use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, HighlightStyle, fit_body, fit_label, play_cue,
};
use crate::ui::components::list::{ListItem, ListView};
use crate::ui::components::overlay::{draw_overlay_panel, wrap_heading};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::upper;
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PauseLayout {
    /// the menu on the left, the side panel on the right
    #[default]
    Left,
    /// the menu in the middle (beside the side panel when there is one)
    Center,
    /// mirrored
    Right,
}

impl PauseLayout {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
}

#[derive(Clone, Copy)]
pub struct PauseMenuStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub layout: PauseLayout,
    /// the menu panel
    pub width: f32,
    /// from the edges of the bounds (left and right layouts)
    pub margin: f32,
    /// inside the panels
    pub padding: f32,
    /// the side panel, drawn only when the slot is set
    pub side_width: f32,
    /// between the two panels (centre layout)
    pub side_gap: f32,
    /// 0: as tall as the menu panel
    pub side_height: f32,
    pub row_height: f32,
    pub row_gap: f32,
    /// the small word above the title ("PAUSED")
    pub kicker_size: f32,
    pub title_size: f32,
    pub subtitle_size: f32,
    pub item_size: f32,
    /// the menu's gliding highlight; a filled plate by default
    pub highlight: HighlightStyle,
    /// hairlines between the rows
    pub dividers: bool,
    /// panels show the blurred game (needs canvas.glass), else solid
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// The whole screen behind goes out of focus (needs canvas.glass). Turn it
    /// off when the game is not in the blurred layer: the blur would hide it.
    pub backdrop_blur: bool,
    /// opacity of the veil over the game
    pub scrim: f32,
    pub scrim_color: Color,
    /// seconds between the rows arriving
    pub entrance_step: f32,
    /// how far the panels slide in from their side
    pub travel: f32,
    /// leaving is this much quicker than arriving
    pub exit_speed: f32,
    /// past the last row comes the first
    pub wrap: bool,
    /// back resumes: closes and reports `cancelled`
    pub close_on_back: bool,
}

impl Default for PauseMenuStyle {
    fn default() -> Self {
        let mut this = Self {
            base: ComponentStyle::default(),
            layout: PauseLayout::Left,
            width: 560.0,
            margin: 96.0,
            padding: 36.0,
            side_width: 560.0,
            side_gap: 36.0,
            side_height: 0.0,
            row_height: 66.0,
            row_gap: 6.0,
            kicker_size: 18.0,
            title_size: 46.0,
            subtitle_size: 22.0,
            item_size: 27.0,
            highlight: HighlightStyle::default(),
            dividers: false,
            frosted: true,
            frost: 0.55,
            backdrop_blur: true,
            scrim: 0.6,
            scrim_color: Color::new(0.0, 0.0, 0.0, 1.0),
            entrance_step: 0.05,
            travel: 90.0,
            exit_speed: 1.8,
            wrap: true,
            close_on_back: true,
        };
        this.highlight.kind = HighlightKind::Fill;
        this
    }
}

/// The standard pause overlay: a scrim over the game, a panel with a title and
/// a vertical menu (a ui::ListView) whose rows arrive one after another, and
/// room beside it for whatever the game wants to show (objective, map, stats).
/// While it is open it should receive every input.
///
///   ui::PauseMenu pause;
///   pause.style.theme = theme;
///   pause.title = "Hollow Reach";
///   pause.set_items({{"Resume"}, {"Options"}, {"Quit to title"}});
///   pause.side = [&](ui::Canvas &canvas, const gfx::Rect &area, float) { draw_map(area); };
///   ...
///   if (menu_pressed) pause.open(feedback);
///   if (pause.is_open())
///   {
///       const ui::Event event = pause.handle(input, feedback);
///       if (event == ui::Event::activated) act(pause.focus());
///       if (event == ui::Event::cancelled) resume();
///   }
///   pause.update(dt);
///   pause.draw(canvas); // last, so it is on top
#[derive(Clone)]
pub struct PauseMenu {
    pub style: PauseMenuStyle,
    /// empty for none
    pub kicker: String,
    pub title: String,
    pub subtitle: String,
    /// the side panel's content; unset: no side panel
    pub side: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    list: ListView,
    bounds: Rect,
    open: bool,
    age: f32,
    /// the row geometry the list was last laid out with
    applied_row: f32,
    applied_gap: f32,
    fade: Spring,
    pop: Bounce,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self {
            style: PauseMenuStyle::default(),
            kicker: "Paused".to_string(),
            title: String::new(),
            subtitle: String::new(),
            side: None,
            list: ListView::default(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            open: false,
            age: 10.0,
            applied_row: -1.0,
            applied_gap: -1.0,
            fade: Spring::default(),
            pop: Bounce::default(),
        }
    }
}

impl PauseMenu {
    pub fn set_items(&mut self, items: Vec<ListItem>) {
        self.applied_row = self.style.row_height;
        self.applied_gap = self.style.row_gap;
        self.list.style.row_height = self.style.row_height;
        self.list.style.gap = self.style.row_gap;
        self.list.style.header_height = HEADER_ROW;
        self.list.set_items(items);
        self.sync();
    }

    pub fn items(&self) -> &[ListItem] {
        self.list.items()
    }

    pub fn item(&mut self, index: i32) -> &mut ListItem {
        self.list.item(index)
    }

    /// The area the scrim covers and the panels are placed in: the whole
    /// canvas unless you say otherwise.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.sync();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens on the first row, replays the entrance and plays sounds.open.
    pub fn open(&mut self, feedback: &mut Feedback) {
        self.sync();
        if !self.visible() {
            self.fade.snap(0.0);
            self.pop.snap(0.0);
        }
        self.open = true;
        self.age = 0.0;
        let mut first: i32 = 0;
        let rows = self.list.items();
        while first + 1 < rows.len() as i32 && rows[first as usize].header {
            first += 1;
        }
        self.list.set_focus(first, true);
        self.list.enter();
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
        self.pop.snap(0.0);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Still on screen: open, or animating out.
    pub fn visible(&self) -> bool {
        self.open || self.fade.value > 0.004
    }

    pub fn focus(&self) -> i32 {
        self.list.focus()
    }

    pub fn set_focus(&mut self, index: i32) {
        self.list.set_focus(index, true);
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open {
            return Event::None;
        }
        self.sync();
        if input.is_pressed(Action::Back) {
            // Back means "resume": one step up from a pause menu is the game.
            if self.style.close_on_back {
                self.close(feedback);
            } else {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.cancel,
                    self.panel_rect().cx(),
                    1.0,
                    1.0,
                );
            }
            return Event::Cancelled;
        }
        self.list.handle(input, feedback)
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.sync();
        self.list.set_active(self.open);
        self.list.update(dt);
        let omega = self.style.base.omega().max(10.0);
        if self.open {
            self.fade.target = 1.0;
            self.fade.update(dt, omega * 1.2);
            self.pop.target = 1.0;
            self.pop
                .update(dt, omega, self.style.base.damping().max(0.7));
        } else {
            let out = omega * self.style.exit_speed.max(0.1);
            self.fade.target = 0.0;
            self.fade.update(dt, out);
            self.pop.target = 0.0;
            self.pop.update(dt, out, 1.0);
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.side.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(&self, canvas: &Canvas<'_>, side: Option<&dyn Fn(&Canvas<'_>, Rect, f32)>) {
        if !self.visible() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        let fade = clamp01(self.fade.value);
        // The game behind goes out of focus, then dark.
        if self.style.backdrop_blur && canvas.glass != 0 {
            list.glass(
                canvas.glass,
                self.bounds,
                0.0,
                Color::new(1.0, 1.0, 1.0, fade),
            );
        }
        list.rounded_rect(
            self.bounds,
            0.0,
            self.style.scrim_color.with_alpha(self.style.scrim * fade),
        );
        let panel = self.panel_rect();
        let away = if calm {
            0.0
        } else {
            self.style.travel * (1.0 - self.pop.value)
        };
        let side_sign = if self.style.layout == PauseLayout::Right {
            1.0
        } else {
            -1.0
        };
        let centred = self.style.layout == PauseLayout::Center;
        let scale = if centred && !calm {
            lerp(0.94, 1.0, self.pop.value)
        } else {
            1.0
        };
        list.push_opacity(clamp01(fade * 1.5));
        list.push_transform(
            scale,
            panel.cx(),
            panel.cy(),
            if centred { 0.0 } else { side_sign * away },
            if centred { away * 0.3 } else { 0.0 },
        );
        draw_overlay_panel(
            canvas,
            theme,
            panel,
            self.style.frosted,
            self.style.frost,
            -1.0,
        );
        let x = panel.x + self.style.padding;
        let room = panel.w - 2.0 * self.style.padding;
        let mut y = panel.y + self.style.padding;
        let piece: Cell<i32> = Cell::new(0);
        // The header assembles top to bottom, a beat ahead of the rows.
        let arrive = || {
            let in_ = if calm {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, piece.get(), self.style.entrance_step, 0.32)
            };
            piece.set(piece.get() + 1);
            list.push_opacity(if self.open { in_ } else { 1.0 });
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if calm || !self.open {
                    0.0
                } else {
                    14.0 * (1.0 - in_)
                },
            );
        };
        let leave = || {
            list.pop_transform();
            list.pop_opacity();
        };
        if !self.kicker.is_empty() {
            arrive();
            let mark = self.style.kicker_size * 0.8;
            paint.fill(
                Rect::new(x, y + self.style.kicker_size * 0.1, 4.0, mark),
                if theme.corner == Corner::Round {
                    2.0
                } else {
                    0.0
                },
                theme.accent,
            );
            paint.label(
                &fit_label(
                    &paint,
                    &upper(&self.kicker),
                    self.style.kicker_size,
                    room - 14.0,
                ),
                x + 14.0,
                y + self.style.kicker_size * 0.84,
                self.style.kicker_size,
                theme.text_muted,
                Align::Left,
            );
            leave();
            y += self.style.kicker_size + 14.0;
        }
        if !self.title.is_empty() {
            arrive();
            let lines = wrap_heading(canvas, theme, &self.title, self.style.title_size, room, 1);
            if !lines.is_empty() {
                paint.heading_color(
                    &lines[0],
                    x - 1.0,
                    y + self.style.title_size * 0.84,
                    self.style.title_size,
                    theme.text,
                    Align::Left,
                );
            }
            leave();
            y += self.style.title_size + 8.0;
        }
        if !self.subtitle.is_empty() {
            arrive();
            paint.body(
                &fit_body(&paint, &self.subtitle, self.style.subtitle_size, room),
                x,
                y + self.style.subtitle_size * 0.9,
                self.style.subtitle_size,
                theme.text_muted,
                Align::Left,
            );
            leave();
            y += self.style.subtitle_size + 10.0;
        }
        list.rounded_rect(
            Rect::new(x, y + RULE * 0.4, room, 1.5),
            0.0,
            theme.text_muted.with_alpha(0.25),
        );
        self.list.draw(canvas);
        list.pop_transform();
        if let Some(side) = side {
            let beside = self.side_rect();
            if beside.w > 80.0 && beside.h > 80.0 {
                // The side panel comes from the other edge, a little later.
                let late = if calm {
                    1.0
                } else {
                    cubic_out((self.age - 0.08) / 0.4)
                };
                let shown = if self.open { late } else { 1.0 };
                list.push_opacity(shown);
                list.push_transform(
                    scale,
                    beside.cx(),
                    beside.cy(),
                    if centred {
                        0.0
                    } else {
                        -side_sign * (away + 40.0 * (1.0 - shown))
                    },
                    if centred {
                        away * 0.3 + 20.0 * (1.0 - shown)
                    } else {
                        0.0
                    },
                );
                draw_overlay_panel(
                    canvas,
                    theme,
                    beside,
                    self.style.frosted,
                    self.style.frost,
                    -1.0,
                );
                side(canvas, beside.inset(self.style.padding), fade * shown);
                list.pop_transform();
                list.pop_opacity();
            }
        }
        list.pop_opacity();
    }

    /// Where the panels rest.
    pub fn panel_rect(&self) -> Rect {
        let width = self.style.width.min(self.bounds.w - 48.0);
        let wanted = self.head_height() + self.rows_height() + self.style.padding;
        let height = wanted.min(self.bounds.h - 80.0);
        let y = self.bounds.cy() - height * 0.5;
        let mut x = self.bounds.x + self.style.margin;
        if self.style.layout == PauseLayout::Right {
            x = self.bounds.x + self.bounds.w - self.style.margin - width;
        } else if self.style.layout == PauseLayout::Center {
            let pair = width
                + (if self.side.is_some() {
                    self.style.side_gap + self.style.side_width
                } else {
                    0.0
                });
            x = self.bounds.cx() - pair.min(self.bounds.w - 48.0) * 0.5;
        }
        Rect::new(x, y, width, height)
    }

    pub fn side_rect(&self) -> Rect {
        if self.side.is_none() {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        }
        let menu = self.panel_rect();
        let height = if self.style.side_height > 0.0 {
            self.style.side_height.min(self.bounds.h - 80.0)
        } else {
            menu.h
        };
        let y = self.bounds.cy() - height * 0.5;
        if self.style.layout == PauseLayout::Right {
            let x = self.bounds.x + self.style.margin;
            return Rect::new(
                x,
                y,
                self.style
                    .side_width
                    .min(menu.x - self.style.side_gap - x)
                    .max(0.0),
                height,
            );
        }
        if self.style.layout == PauseLayout::Center {
            let x = menu.x + menu.w + self.style.side_gap;
            return Rect::new(
                x,
                y,
                self.style
                    .side_width
                    .min(self.bounds.x + self.bounds.w - 24.0 - x)
                    .max(0.0),
                height,
            );
        }
        let edge = self.bounds.x + self.bounds.w - self.style.margin;
        let x = (edge - self.style.side_width).max(menu.x + menu.w + self.style.side_gap);
        Rect::new(x, y, (edge - x).max(0.0), height)
    }

    fn head_height(&self) -> f32 {
        let mut height = self.style.padding;
        if !self.kicker.is_empty() {
            height += self.style.kicker_size + 14.0;
        }
        if !self.title.is_empty() {
            height += self.style.title_size + 8.0;
        }
        if !self.subtitle.is_empty() {
            height += self.style.subtitle_size + 10.0;
        }
        height + RULE
    }

    fn rows_height(&self) -> f32 {
        let mut height: f32 = 0.0;
        for item in self.list.items() {
            height += (if item.header {
                HEADER_ROW
            } else {
                self.style.row_height
            }) + self.style.row_gap;
        }
        (height - self.style.row_gap).max(0.0)
    }

    fn sync(&mut self) {
        self.list.style.base = self.style.base;
        // The rows sit on this menu's panel, not on the page: give the list the
        // panel's text colours (it has no "on a surface" switch of its own).
        self.list.style.base.theme.page_text = self.style.base.theme.text;
        self.list.style.base.theme.page_text_muted = self.style.base.theme.text_muted;
        self.list.style.row_height = self.style.row_height;
        self.list.style.gap = self.style.row_gap;
        self.list.style.header_height = HEADER_ROW;
        self.list.style.title_size = self.style.item_size;
        self.list.style.subtitle_size = self.style.item_size * 0.72;
        self.list.style.value_size = self.style.item_size * 0.82;
        self.list.style.padding = self.style.padding * 0.5;
        self.list.style.highlight = self.style.highlight;
        self.list.style.dividers = self.style.dividers;
        self.list.style.wrap = self.style.wrap;
        self.list.style.entrance_step = self.style.entrance_step;
        self.list.style.panel = false;
        self.list.style.cards = false;
        if self.applied_row != self.style.row_height || self.applied_gap != self.style.row_gap {
            self.applied_row = self.style.row_height;
            self.applied_gap = self.style.row_gap;
            self.list.set_items(self.list.items().to_vec());
        }
        let panel = self.panel_rect();
        let top = panel.y + self.head_height();
        let area = Rect::new(
            panel.x + self.style.padding * 0.5,
            top,
            panel.w - self.style.padding,
            (panel.y + panel.h - self.style.padding - top).max(self.style.row_height),
        );
        let now = self.list.bounds();
        if now.x != area.x || now.y != area.y || now.w != area.w || now.h != area.h {
            self.list.set_bounds(area);
        }
    }
}

/// a section title inside the menu
const HEADER_ROW: f32 = 52.0;
/// the room the hairline under the header takes
const RULE: f32 = 22.0;
