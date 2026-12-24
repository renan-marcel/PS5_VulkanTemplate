// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Menu, a context menu that springs from what it is about.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;

#[derive(Clone, Default)]
pub struct MenuItem {
    pub label: String,
    /// quiet text at the end of the row ("R3", "Hold")
    pub shortcut: String,
    /// a line between groups; skipped by the focus
    pub separator: bool,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// destructive: drawn in the theme's danger colour
    pub danger: bool,
    /// confirm flips `checked` instead of activating
    pub checkable: bool,
    pub checked: bool,
    /// yours
    pub tag: i32,
}

/// Which side of the anchor the menu opens on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenuSide {
    /// below, or above when there is no room below
    #[default]
    Automatic,
    Below,
    Above,
    Right,
    Left,
}

impl MenuSide {
    /// Every value, in order.
    pub const ALL: [Self; 5] = [
        Self::Automatic,
        Self::Below,
        Self::Above,
        Self::Right,
        Self::Left,
    ];
}

#[derive(Clone, Copy)]
pub struct MenuStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub width: f32,
    pub row_height: f32,
    /// the room a separator takes
    pub separator_height: f32,
    /// between the panel and its rows
    pub padding: f32,
    /// inside a row, left and right
    pub row_padding: f32,
    /// room reserved for the `glyph` slot
    pub glyph_width: f32,
    /// the pointer's length; 0 for none
    pub pointer_size: f32,
    /// between the anchor and the pointer's tip
    pub offset: f32,
    pub text_size: f32,
    pub shortcut_size: f32,
    pub highlight: HighlightStyle,
    /// scales the shadow the menu floats on; 0 for none
    pub elevation: f32,
    /// darkens everything behind the menu by this much (0..1)
    pub scrim: f32,
    /// Glass themes only: a layer of the page colour under the translucent
    /// panel, this opaque, so the rows stay readable over busy content.
    pub backing: f32,
    /// flips to the opposite side when it does not fit
    pub side: MenuSide,
    /// past the last item comes the first
    pub wrap: bool,
    /// confirm on an ordinary item closes the menu
    pub close_on_activate: bool,
    /// ... and so does flipping a checkable one
    pub close_on_check: bool,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
    pub pitch_by_position: bool,
}

impl Default for MenuStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            width: 380.0,
            row_height: 56.0,
            separator_height: 18.0,
            padding: 8.0,
            row_padding: 18.0,
            glyph_width: 0.0,
            pointer_size: 14.0,
            offset: 10.0,
            text_size: 24.0,
            shortcut_size: 19.0,
            highlight: HighlightStyle::default(),
            elevation: 1.0,
            scrim: 0.0,
            backing: 0.8,
            side: MenuSide::Automatic,
            wrap: true,
            close_on_activate: true,
            close_on_check: false,
            entrance_step: 0.018,
            pitch_by_position: true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct MenuPlacement {
    pub panel: Rect,
    pub side: MenuSide,
    /// the pointer's tip
    pub tip_x: f32,
    pub tip_y: f32,
}

impl MenuPlacement {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        panel: Rect::DEFAULT,
        side: MenuSide::Below,
        tip_x: 0.0,
        tip_y: 0.0,
    };
}

impl Default for MenuPlacement {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A popover menu anchored to a rectangle (a row, a card, a tab). It opens with
/// a spring from the anchor, points at it, and moves or flips to stay inside
/// its bounds, which are the part of the screen it may use.
///
///   ui::Menu menu;
///   menu.style.theme = theme;
///   ui::MenuItem pin{"Pin to home"};
///   pin.checkable = true;
///   ui::MenuItem line;
///   line.separator = true;
///   ui::MenuItem remove{"Remove", "Hold"};
///   remove.danger = true;
///   menu.set_items({{"Open"}, pin, line, remove});
///   ...
///   if (input.is_pressed(Action::north)) menu.open(card_rect, feedback);
///   if (menu.is_open())
///   {
///       const ui::Event event = menu.handle(input, feedback);
///       if (event == ui::Event::activated) run(menu.items()[menu.focus()].tag);
///   }
///   menu.update(dt);
///   menu.draw(canvas);     // last, so it is on top; it draws nothing when closed
#[derive(Clone)]
pub struct Menu {
    pub style: MenuStyle,
    /// draws before the label, in style.glyph_width pixels
    pub glyph: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &MenuItem, i32, f32, Color)>>,
    items: Vec<MenuItem>,
    /// how checked each item looks, 0..1
    checks: Vec<Spring>,
    bounds: Rect,
    anchor: Rect,
    focus: i32,
    open: bool,
    age: f32,
    /// 0 closed .. 1 open
    amount: Bounce,
    /// 1 while the focus is on a destructive item
    danger: Spring,
    highlight: Highlight,
    press: Pulse,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            style: MenuStyle::default(),
            glyph: None,
            items: Vec::new(),
            checks: Vec::new(),
            bounds: Rect::new(48.0, 48.0, VIRTUAL_WIDTH - 96.0, VIRTUAL_HEIGHT - 96.0),
            anchor: Rect::new(0.0, 0.0, 0.0, 0.0),
            focus: 0,
            open: false,
            age: 10.0,
            amount: Bounce::default(),
            danger: Spring::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
        }
    }
}

impl Menu {
    pub fn set_items(&mut self, items: Vec<MenuItem>) {
        self.items = items;
        self.checks = vec![Spring::default(); self.items.len()];
        for i in 0..self.items.len() {
            self.checks[i].snap(if self.items[i].checked { 1.0 } else { 0.0 });
        }
        self.focus = self.focus.max(0).min((self.items.len() as i32 - 1).max(0));
        if !self.items.is_empty() && self.items[self.focus as usize].separator {
            self.focus = self.step(-1, 1).max(0);
        }
        self.retarget(true);
    }

    pub fn items(&self) -> &[MenuItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut MenuItem {
        &mut self.items[index as usize]
    }

    /// The part of the screen the menu must stay inside.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens at an anchor with the open cue; the focus starts on the first item.
    pub fn open(&mut self, anchor: Rect, feedback: &mut Feedback) {
        self.anchor = anchor;
        self.open = true;
        self.age = 0.0;
        self.focus = self.step(-1, 1).max(0);
        self.retarget(true);
        self.danger.snap(
            if !self.items.is_empty() && self.items[self.focus as usize].danger {
                1.0
            } else {
                0.0
            },
        );
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            anchor.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes with the close cue. handle() calls it on back.
    pub fn close(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.open = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.anchor.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes without a sound (the screen is leaving, or something else spoke).
    pub fn dismiss(&mut self) {
        self.open = false;
    }

    /// Open: it takes input. Visible: it is still drawn (it fades out closed).
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn visible(&self) -> bool {
        self.open || self.amount.value > 0.01
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.items.len() as i32 - 1);
        self.retarget(snap);
    }

    /// Where the panel is, and the side of the anchor it ended up on.
    pub fn panel_rect(&self) -> Rect {
        self.place().panel
    }

    pub fn side(&self) -> MenuSide {
        self.place().side
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open || self.items.is_empty() {
            return Event::None;
        }
        let x = self.place().panel.cx();
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let direction = if input.nav == Direction::Down { 1 } else { -1 };
            let mut next = self.step(self.focus, direction);
            if next < 0 && self.style.wrap && !input.nav_repeat {
                next = self.step(
                    if direction > 0 {
                        -1
                    } else {
                        self.items.len() as i32
                    },
                    direction,
                );
            }
            if next < 0 || next == self.focus {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.focus = next;
            self.retarget(false);
            let along = if self.items.len() > 1 {
                self.focus as f32 / (self.items.len() - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                if self.style.pitch_by_position {
                    lerp(1.05, 0.95, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            let item = &mut self.items[self.focus as usize];
            if item.disabled || item.separator {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.press.trigger(1.0);
            if item.checkable {
                item.checked = !item.checked;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if item.checked { 1.05 } else { 0.95 },
                    1.0,
                );
                if self.style.close_on_check {
                    self.open = false;
                }
                return Event::Changed;
            }
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
            }
            if self.style.close_on_activate {
                self.open = false;
            }
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            self.close(feedback);
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        // Opening springs past its size and settles; closing is quicker and does
        // not bounce: a thing that leaves should not draw the eye.
        self.amount.target = if self.open { 1.0 } else { 0.0 };
        let omega = self.style.base.omega().max(14.0);
        if self.open {
            self.amount.update(
                dt,
                omega,
                if self.style.base.reduced_motion {
                    1.0
                } else {
                    self.style.base.damping().clamp(0.55, 0.8)
                },
            );
        } else {
            self.amount.update(dt, omega * 1.5, 1.0);
        }
        self.highlight.update(dt, &self.style.base);
        self.press.update(dt, 10.0);
        let on_danger = !self.items.is_empty() && self.items[self.focus as usize].danger;
        self.danger.target = if on_danger { 1.0 } else { 0.0 };
        self.danger.update(dt, 18.0);
        {
            let mut i: usize = 0;
            while i < self.items.len() && i < self.checks.len() {
                self.checks[i].target = if self.items[i].checked { 1.0 } else { 0.0 };
                self.checks[i].update(dt, 20.0);
                i += 1;
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.visible() || self.items.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let at = self.place();
        let panel = at.panel;
        let amount = self.amount.value;
        let alpha = clamp01(amount * 1.8);
        if self.style.scrim > 0.0 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x000000, clamp01(self.style.scrim) * clamp01(amount)),
            );
        }
        // It grows out of the pointer's tip, so it reads as coming from the anchor.
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            lerp(0.8, 1.0, amount)
        };
        list.push_opacity(alpha);
        list.push_transform(scale, at.tip_x, at.tip_y, 0.0, 0.0);
        let radius = theme.radius_card.min(panel.w.min(panel.h) * 0.5);
        if self.style.elevation > 0.0 && !own_depth(theme.style) {
            list.shadow(
                Rect::new(
                    panel.x,
                    panel.y + 12.0 * self.style.elevation,
                    panel.w,
                    panel.h,
                ),
                radius,
                34.0 * self.style.elevation,
                Color::rgb(0x000000, if theme.dark { 0.45 } else { 0.22 }),
            );
        }
        if theme.surface.a < 0.99 && self.style.backing > 0.0 {
            list.rounded_rect(
                panel,
                radius,
                theme.page.with_alpha(clamp01(self.style.backing)),
            );
        }
        paint.panel(panel);
        self.draw_pointer(canvas, at);
        let in_ = panel.inset(self.style.padding);
        let checks = self
            .items
            .iter()
            .any(|item: &MenuItem| -> bool { item.checkable });
        // The highlight takes the danger colour while it rests on a destructive
        // item; alpha 0 leaves it the theme's own.
        let mut look = self.style.highlight;
        if self.danger.value > 0.01 {
            let base = if look.color.a > 0.0 {
                look.color
            } else if look.kind == HighlightKind::Fill {
                theme.primary
            } else {
                theme.focus
            };
            look.color = mix(base, theme.danger, self.danger.value);
        }
        look.grow -= 2.0 * self.press.value;
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y);
        self.highlight.draw(canvas, &self.style.base, look, 1.0);
        list.pop_transform();
        let on_plate = Highlight::text_color(&self.style.base, look, 1.0);
        let count = self.items.len() as i32;
        let mut row_index: i32 = 0;
        for i in 0..count {
            let item = &self.items[i as usize];
            let row = Rect::new(in_.x, in_.y + self.item_top(i), in_.w, self.item_height(i));
            if item.separator {
                list.rounded_rect(
                    Rect::new(row.x + 10.0, row.cy() - 0.75, row.w - 20.0, 1.5),
                    0.0,
                    theme.text_muted.with_alpha(0.26),
                );
                continue;
            }
            let arrive = if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                1.0
            } else {
                stagger(self.age, row_index, self.style.entrance_step, 0.22)
            };
            row_index += 1;
            list.push_opacity(arrive * (if item.disabled { 0.42 } else { 1.0 }));
            let focus = self
                .highlight
                .coverage(Rect::new(0.0, self.item_top(i), in_.w, row.h));
            let filled = look.kind == HighlightKind::Fill;
            let base = if item.danger {
                theme.danger
            } else {
                theme.text
            };
            let ink = if filled {
                mix(base, on_plate, focus)
            } else {
                base
            };
            let quiet = if filled {
                mix(theme.text_muted, on_plate, focus * 0.9)
            } else {
                theme.text_muted
            };
            let mut left = row.x + self.style.row_padding;
            let mut right = row.x + row.w - self.style.row_padding;
            let cy = row.cy();
            if checks {
                // The mark draws itself: the short stroke, then the long one.
                let value = if item.checkable {
                    self.checks[i as usize].value
                } else {
                    0.0
                };
                if value > 0.01 {
                    let s: f32 = 22.0;
                    let x = left - 2.0;
                    let y = cy - s * 0.5;
                    let first = clamp01(value * 2.5);
                    let second = clamp01((value - 0.4) / 0.6);
                    list.line(
                        x + s * 0.16,
                        y + s * 0.54,
                        x + s * (0.16 + 0.24 * first),
                        y + s * (0.54 + 0.24 * first),
                        3.0,
                        ink,
                    );
                    if second > 0.0 {
                        list.line(
                            x + s * 0.4,
                            y + s * 0.78,
                            x + s * (0.4 + 0.46 * second),
                            y + s * (0.78 - 0.56 * second),
                            3.0,
                            ink,
                        );
                    }
                }
                left += CHECK_COLUMN;
            }
            if self.style.glyph_width > 0.0 {
                if self.glyph.is_some() {
                    (self.glyph.as_ref().unwrap())(
                        canvas,
                        Rect::new(left, row.y, self.style.glyph_width, row.h),
                        item,
                        i,
                        focus,
                        ink,
                    );
                }
                left += self.style.glyph_width + GLYPH_GAP;
            }
            if !item.shortcut.is_empty() {
                right -= paint.label(
                    &item.shortcut,
                    right,
                    cy + self.style.shortcut_size * 0.35,
                    self.style.shortcut_size,
                    quiet,
                    Align::Right,
                );
                right -= 16.0;
            }
            paint.label(
                &fit_label(
                    &paint,
                    &item.label,
                    self.style.text_size,
                    (right - left).max(40.0),
                ),
                left,
                cy + self.style.text_size * 0.35,
                self.style.text_size,
                ink,
                Align::Left,
            );
            list.pop_opacity();
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn place(&self) -> MenuPlacement {
        let mut out = MenuPlacement::default();
        let w = self.style.width;
        let h = self.content_height() + 2.0 * self.style.padding;
        let reach = self.style.pointer_size + self.style.offset;
        let right = self.bounds.x + self.bounds.w;
        let bottom = self.bounds.y + self.bounds.h;
        let corner = self.style.base.theme.radius_card.min(w.min(h) * 0.5);
        let keep = corner + self.style.pointer_size + 4.0;
        let mut side = if self.style.side == MenuSide::Automatic {
            MenuSide::Below
        } else {
            self.style.side
        };
        let below = bottom - (self.anchor.y + self.anchor.h) - reach;
        let above = self.anchor.y - self.bounds.y - reach;
        let after = right - (self.anchor.x + self.anchor.w) - reach;
        let before = self.anchor.x - self.bounds.x - reach;
        if side == MenuSide::Below && below < h && above > below {
            side = MenuSide::Above;
        } else if side == MenuSide::Above && above < h && below > above {
            side = MenuSide::Below;
        } else if side == MenuSide::Right && after < w && before > after {
            side = MenuSide::Left;
        } else if side == MenuSide::Left && before < w && after > before {
            side = MenuSide::Right;
        }
        out.side = side;
        let max_x = (right - w).max(self.bounds.x);
        let max_y = (bottom - h).max(self.bounds.y);
        if side == MenuSide::Below || side == MenuSide::Above {
            out.panel = Rect::new(
                (self.anchor.cx() - w * 0.5).max(self.bounds.x).min(max_x),
                if side == MenuSide::Below {
                    self.anchor.y + self.anchor.h + reach
                } else {
                    self.anchor.y - reach - h
                },
                w,
                h,
            );
            out.panel.y = out.panel.y.max(self.bounds.y).min(max_y);
            out.tip_x = self
                .anchor
                .cx()
                .max(out.panel.x + keep.min(w * 0.5))
                .min(out.panel.x + w - keep.min(w * 0.5));
            out.tip_y = if side == MenuSide::Below {
                out.panel.y - self.style.pointer_size
            } else {
                out.panel.y + h + self.style.pointer_size
            };
        } else {
            out.panel = Rect::new(
                if side == MenuSide::Right {
                    self.anchor.x + self.anchor.w + reach
                } else {
                    self.anchor.x - reach - w
                },
                (self.anchor.cy() - h * 0.5).max(self.bounds.y).min(max_y),
                w,
                h,
            );
            out.panel.x = out.panel.x.max(self.bounds.x).min(max_x);
            out.tip_y = self
                .anchor
                .cy()
                .max(out.panel.y + keep.min(h * 0.5))
                .min(out.panel.y + h - keep.min(h * 0.5));
            out.tip_x = if side == MenuSide::Right {
                out.panel.x - self.style.pointer_size
            } else {
                out.panel.x + w + self.style.pointer_size
            };
        }
        out
    }

    fn item_height(&self, index: i32) -> f32 {
        if self.items[index as usize].separator {
            self.style.separator_height
        } else {
            self.style.row_height
        }
    }

    fn item_top(&self, index: i32) -> f32 {
        let mut y: f32 = 0.0;
        for i in 0..index {
            y += self.item_height(i);
        }
        y
    }

    fn content_height(&self) -> f32 {
        self.item_top(self.items.len() as i32)
    }

    fn step(&self, from: i32, direction: i32) -> i32 {
        let count = self.items.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if !self.items[i as usize].separator {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn retarget(&mut self, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        let target = Rect::new(
            0.0,
            self.item_top(self.focus),
            self.style.width - 2.0 * self.style.padding,
            self.item_height(self.focus),
        );
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn draw_pointer(&self, canvas: &Canvas<'_>, at: MenuPlacement) {
        let size = self.style.pointer_size;
        if size <= 0.5 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let mut fill = theme.surface;
        let mut edge = theme.outline;
        if theme.style == SurfaceStyle::Gloss {
            // A glossy panel is a gradient: match the end the pointer is on.
            if at.side == MenuSide::Below {
                fill = shade(theme.surface, 0.2);
            } else if at.side == MenuSide::Above {
                fill = shade(theme.surface, -0.16);
            }
            edge = shade(theme.surface, -0.5);
        } else if theme.style == SurfaceStyle::Glass {
            edge = theme.light;
        } else if theme.style == SurfaceStyle::Bevel {
            // The pointer leaves through a lit or a shaded edge.
            edge = if at.side == MenuSide::Below || at.side == MenuSide::Right {
                theme.light
            } else {
                theme.shadow
            };
        }
        let line = if theme.style == SurfaceStyle::Neumorphic {
            0.0
        } else {
            theme.border
        };
        let sink = line + 1.0;
        let height = size + sink;
        let half = height; // sides at 45 degrees: the base widens as it sinks
        // (dx, dy) points from the tip into the panel.
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 1.0;
        let mut angle: f32 = 0.0;
        if at.side == MenuSide::Above {
            dy = -1.0;
            angle = PI;
        } else if at.side == MenuSide::Right {
            dx = 1.0;
            dy = 0.0;
            angle = -PI * 0.5;
        } else if at.side == MenuSide::Left {
            dx = -1.0;
            dy = 0.0;
            angle = PI * 0.5;
        }
        let cx = at.tip_x + dx * height * 0.5;
        let cy = at.tip_y + dy * height * 0.5;
        let box_ = Rect::new(cx - half, cy - height * 0.5, 2.0 * half, height);
        if theme.surface.a < 0.99 && self.style.backing > 0.0 {
            list.triangle(
                box_,
                theme.page.with_alpha(clamp01(self.style.backing)),
                0.0,
                angle,
            );
        }
        list.triangle(box_, fill, 0.0, angle);
        if line > 0.0 {
            // The base corners, on the panel's edge, to either side of the tip.
            let base_x = at.tip_x + dx * size;
            let base_y = at.tip_y + dy * size;
            list.line(
                base_x - dy * size,
                base_y + dx * size,
                at.tip_x,
                at.tip_y,
                line,
                edge,
            );
            list.line(
                base_x + dy * size,
                base_y - dx * size,
                at.tip_x,
                at.tip_y,
                line,
                edge,
            );
        }
    }
}

/// the room a check mark takes before the label
const CHECK_COLUMN: f32 = 34.0;
const GLYPH_GAP: f32 = 12.0;
/// amount > 0 lightens toward white, < 0 darkens toward black.
fn shade(c: Color, amount: f32) -> Color {
    let target = if amount > 0.0 {
        Color::new(1.0, 1.0, 1.0, c.a)
    } else {
        Color::new(0.0, 0.0, 0.0, c.a)
    };
    mix(c, target, amount.abs())
}

/// Design languages whose surfaces carry their own depth cue (a solid offset
/// shadow, bevelled edges, paired light and dark shadows): a soft drop shadow
/// under them would belong to another language.
fn own_depth(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Hard
        || style == SurfaceStyle::Bevel
        || style == SurfaceStyle::Pixel
        || style == SurfaceStyle::Neumorphic
        || style == SurfaceStyle::Sketch
}
