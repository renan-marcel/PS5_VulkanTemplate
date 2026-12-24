// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: QuickAction and QuickActionBar.
//!
//! An action that belongs to a face button instead of to the focus: "Triangle:
//! Search", "Square: Sort". It floats in a corner as a pill showing the glyph
//! and a label, and answers its button wherever the focus is.

use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::badge::Badge;
use crate::ui::components::button::{ButtonRole, draw_button_face, glyph_style_on};
use crate::ui::components::button_group::GroupLayout;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::progress::Status;
use crate::ui::components::toast::ToastAnchor;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::glyphs::{Button, button_width, draw_button};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct QuickActionStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub anchor: ToastAnchor,
    pub role: ButtonRole,
    /// from the edges of the bounds
    pub margin: f32,
    pub height: f32,
    /// before the glyph
    pub padding: f32,
    /// after the label
    pub text_padding: f32,
    /// between the glyph and the label
    pub gap: f32,
    pub glyph_size: f32,
    pub text_size: f32,
    /// fully round where the theme has round corners
    pub pill: bool,
    /// the glyph keeps its DualSense colours; false: the ink
    pub glyph_tinted: bool,
    /// seconds until the label folds away; 0: never
    pub collapse_after: f32,
    /// pressing it unfolds the label again
    pub expand_on_press: bool,
    pub badge_kind: Status,
    pub badge_height: f32,
    pub badge_text: f32,
    pub badge_max: i32,
    pub press_scale: f32,
    /// how far the ring of light travels on a press; 0 for none
    pub ripple: f32,
    pub rumble: f32,
}

impl Default for QuickActionStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            anchor: ToastAnchor::BottomRight,
            role: ButtonRole::Secondary,
            margin: 0.0,
            height: 56.0,
            padding: 12.0,
            text_padding: 22.0,
            gap: 10.0,
            glyph_size: 32.0,
            text_size: 22.0,
            pill: true,
            glyph_tinted: true,
            collapse_after: 0.0,
            expand_on_press: true,
            badge_kind: Status::Danger,
            badge_height: 24.0,
            badge_text: 15.0,
            badge_max: 99,
            press_scale: 0.06,
            ripple: 18.0,
            rumble: 0.3,
        }
    }
}

/// One floating action.
///
///   ui::QuickAction search;
///   search.label = "Search";
///   search.glyph = ui::Button::triangle;
///   search.action = Action::north;
///   search.set_bounds(page_area);              // it places itself in a corner
///   ...
///   if (search.handle(input, feedback) == ui::Event::activated) open_search();
///   search.update(dt);
///   search.draw(canvas);
///
/// Call handle() every frame, whatever has the focus: it only looks at its
/// own action.
#[derive(Clone)]
pub struct QuickAction {
    pub style: QuickActionStyle,
    pub label: String,
    pub glyph: Button,
    pub action: Action,
    bounds: Rect,
    enabled: bool,
    visible: bool,
    age: f32,
    collapse: Spring,
    shown: Spring,
    press: Pulse,
    refusal: Pulse,
    badge: Badge,
}

impl Default for QuickAction {
    fn default() -> Self {
        Self {
            style: QuickActionStyle::default(),
            label: String::new(),
            glyph: Button::Triangle,
            action: Action::North,
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            enabled: true,
            visible: true,
            age: 0.0,
            collapse: Spring::default(),
            shown: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
            refusal: Pulse::default(),
            badge: Badge::default(),
        }
    }
}

impl QuickAction {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Disabled: dimmed, and its button is refused.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Hidden: faded out, and its button is ignored (a dialog is open).
    pub fn set_visible(&mut self, visible: bool, snap: bool) {
        self.visible = visible;
        self.shown.target = if visible { 1.0 } else { 0.0 };
        if snap {
            self.shown.snap(self.shown.target);
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    /// A count on its corner; 0 hides it.
    pub fn set_badge(&mut self, count: i32) {
        self.badge.set_count(count);
    }

    pub fn badge(&self) -> i32 {
        self.badge.count()
    }

    /// Unfolds the label and restarts the collapse timer.
    pub fn expand(&mut self) {
        self.age = 0.0;
        self.collapse.target = 0.0;
    }

    pub fn collapsed(&self) -> bool {
        self.collapse.target > 0.5
    }

    /// Its width now (the fold is animated) and where it is drawn.
    pub fn width(&self, fonts: &Fonts) -> f32 {
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let glyph_w = button_width(self.glyph, self.style.glyph_size);
        let folded = self.style.height.max(glyph_w + 2.0 * self.style.padding);
        if self.label.is_empty() {
            return folded;
        }
        let open = self.style.padding
            + glyph_w
            + self.style.gap
            + paint.label_width(&self.label, self.style.text_size)
            + self.style.text_padding;
        lerp(open.max(folded), folded, clamp01(self.collapse.value))
    }

    pub fn rect(&self, fonts: &Fonts) -> Rect {
        let w = self.width(fonts);
        let h = self.style.height;
        let mut x = self.bounds.cx() - w * 0.5;
        if at_left(self.style.anchor) {
            x = self.bounds.x + self.style.margin;
        } else if at_right(self.style.anchor) {
            x = self.bounds.x + self.bounds.w - self.style.margin - w;
        }
        let y = if at_top(self.style.anchor) {
            self.bounds.y + self.style.margin
        } else {
            self.bounds.y + self.bounds.h - self.style.margin - h
        };
        Rect::new(x, y, w, h)
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.visible || !input.is_pressed(self.action) {
            return Event::None;
        }
        // Its place is only known with fonts; the corner is close enough to pan by.
        let x = if at_left(self.style.anchor) {
            self.bounds.x
        } else if at_right(self.style.anchor) {
            self.bounds.x + self.bounds.w
        } else {
            self.bounds.cx()
        };
        if !self.enabled {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.press.trigger(1.0);
        if self.style.expand_on_press {
            self.expand();
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            x,
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 && self.style.rumble > 0.0 {
            feedback.rumble(self.style.rumble * self.style.base.sounds.rumble, 0.04);
        }
        Event::Activated
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        let omega = self.style.base.omega().max(14.0);
        self.collapse.target =
            if self.style.collapse_after > 0.0 && self.age >= self.style.collapse_after {
                1.0
            } else {
                0.0
            };
        self.collapse.update(dt, omega);
        self.shown.update(dt, omega);
        self.press.update(dt, 7.0);
        self.refusal.update(dt, 9.0);

        self.badge.style.base.theme = self.style.base.theme;
        self.badge.style.base.reduced_motion = self.style.base.reduced_motion;
        self.badge.style.kind = self.style.badge_kind;
        self.badge.style.height = self.style.badge_height;
        self.badge.style.text_size = self.style.badge_text;
        self.badge.style.max_count = self.style.badge_max;
        self.badge.style.padding = 7.0;
        self.badge.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let shown = clamp01(self.shown.value);
        if shown <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let mut r = self.rect(canvas.fonts);
        r.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let press = clamp01(self.press.value);
        let fold = clamp01(self.collapse.value);
        let still = self.style.base.reduced_motion;
        let scale = if still {
            1.0
        } else {
            1.0 - self.style.press_scale * press
        };
        // Hidden, it leaves through the edge it sits on.
        let away = if still {
            0.0
        } else {
            (if at_top(self.style.anchor) {
                -14.0
            } else {
                14.0
            }) * (1.0 - shown)
        };
        let radius = pill_radius(theme, self.style.pill, r.h);
        list.push_opacity(shown);
        list.push_transform(scale, r.cx(), r.cy(), 0.0, away);
        if press > 0.01 && self.style.ripple > 0.0 && !still {
            // A ring of light leaves the pill: the press was heard.
            let light = Color::new(theme.focus.r, theme.focus.g, theme.focus.b, 1.0);
            paint.halo(
                r,
                if radius < 0.0 {
                    paint.control_radius(r)
                } else {
                    radius
                },
                4.0 + self.style.ripple * (1.0 - press),
                light.with_alpha(0.6 * press),
            );
        }
        let look = Look {
            press,
            disabled: !self.enabled,
            ..Look::default()
        };
        let face = draw_button_face(canvas, theme, r, self.style.role, look, radius, true);
        let content = face.content;
        list.push_opacity(if self.enabled { 1.0 } else { 0.4 });
        let glyph_w = button_width(self.glyph, self.style.glyph_size);
        let gx = content.x
            + lerp(
                self.style.padding,
                (content.w - glyph_w) * 0.5,
                if self.label.is_empty() { 1.0 } else { fold },
            );
        draw_button(
            list,
            canvas.fonts,
            &glyph_style_on(&face, self.style.glyph_tinted),
            self.glyph,
            gx,
            content.cy(),
            self.style.glyph_size,
        );
        let words = (1.0 - fold) * (1.0 - fold);
        if !self.label.is_empty() && words > 0.01 {
            let text_x = gx + glyph_w + self.style.gap;
            let room = (content.x + content.w - self.style.text_padding * 0.5 - text_x).max(0.0);
            paint.label(
                &fit_label(&paint, &self.label, self.style.text_size, room),
                text_x,
                content.cy() + self.style.text_size * 0.35,
                self.style.text_size,
                face.ink.with_alpha(words),
                Align::Left,
            );
        }
        list.pop_opacity();
        // The member keeps the count and its bounce; the copy takes today's place.
        let mut count = self.badge.clone();
        count.set_bounds(Rect::new(
            r.x + r.w - 48.0,
            r.y - self.style.badge_height * 0.4,
            60.0,
            self.style.badge_height,
        ));
        count.draw(canvas);
        list.pop_transform();
        list.pop_opacity();
    }
}

#[derive(Clone)]
pub struct QuickActionItem {
    pub label: String,
    pub glyph: Button,
    pub action: Action,
}

impl Default for QuickActionItem {
    fn default() -> Self {
        Self {
            label: String::new(),
            glyph: Button::Triangle,
            action: Action::North,
        }
    }
}

#[derive(Clone, Copy)]
pub struct QuickActionBarStyle {
    /// What it shares with others.
    pub base: QuickActionStyle,
    /// side by side, or stacked
    pub layout: GroupLayout,
    /// between the actions
    pub spacing: f32,
}

impl Default for QuickActionBarStyle {
    fn default() -> Self {
        Self {
            base: QuickActionStyle::default(),
            layout: GroupLayout::Row,
            spacing: 12.0,
        }
    }
}

/// Several quick actions kept together in one corner.
///
///   ui::QuickActionBar bar;
///   bar.set_actions({{"Search", ui::Button::triangle, Action::north},
///                    {"Sort", ui::Button::square, Action::west}});
///   bar.set_bounds(page_area);
///   ...
///   if (bar.handle(input, feedback) == ui::Event::activated) run(bar.fired());
///   bar.update(dt);
///   bar.draw(canvas);
#[derive(Clone)]
pub struct QuickActionBar {
    pub style: QuickActionBarStyle,
    actions: Vec<QuickAction>,
    bounds: Rect,
    fired: i32,
}

impl Default for QuickActionBar {
    fn default() -> Self {
        Self {
            style: QuickActionBarStyle::default(),
            actions: Vec::new(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            fired: -1,
        }
    }
}

impl QuickActionBar {
    pub fn set_actions(&mut self, items: &[QuickActionItem]) {
        self.actions.resize_with(items.len(), Default::default);
        for i in 0..items.len() {
            self.actions[i].label = items[i].label.clone();
            self.actions[i].glyph = items[i].glyph;
            self.actions[i].action = items[i].action;
        }
        self.apply_style();
    }

    pub fn count(&self) -> i32 {
        self.actions.len() as i32
    }

    /// One of its actions, for set_enabled(), set_badge(), expand().
    pub fn at_mut(&mut self, index: i32) -> &mut QuickAction {
        &mut self.actions[index as usize]
    }

    pub fn at_2(&self, index: i32) -> &QuickAction {
        &self.actions[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_visible(&mut self, visible: bool, snap: bool) {
        for action in &mut self.actions {
            action.set_visible(visible, snap);
        }
    }

    /// The action the last Event::activated or Event::refused came from.
    pub fn fired(&self) -> i32 {
        self.fired
    }

    /// Where an action is drawn.
    pub fn rect(&self, fonts: &Fonts, index: i32) -> Rect {
        let n = self.count();
        if index < 0 || index >= n {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        }
        let mut r = self.at_2(index).rect(fonts);
        if self.style.layout == GroupLayout::Column {
            let step = self.style.base.height + self.style.spacing;
            r.y += if at_top(self.style.base.anchor) {
                step * index as f32
            } else {
                -step * (n - 1 - index) as f32
            };
            return r;
        }
        let mut total: f32 = 0.0;
        let mut before: f32 = 0.0;
        for i in 0..n {
            if i == index {
                before = total;
            }
            total += self.at_2(i).width(fonts) + (if i + 1 < n { self.style.spacing } else { 0.0 });
        }
        let mut start = self.bounds.cx() - total * 0.5;
        if at_left(self.style.base.anchor) {
            start = self.bounds.x + self.style.base.margin;
        } else if at_right(self.style.base.anchor) {
            start = self.bounds.x + self.bounds.w - self.style.base.margin - total;
        }
        r.x = start + before;
        r
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        for i in 0..self.count() {
            let event = self.at_mut(i).handle(input, feedback);
            if event != Event::None {
                self.fired = i;
                return event;
            }
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.apply_style();
        for action in &mut self.actions {
            action.update(dt);
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        for i in 0..self.count() {
            let alone = self.at_2(i).rect(canvas.fonts);
            let placed = self.rect(canvas.fonts, i);
            canvas
                .list
                .push_transform(1.0, 0.0, 0.0, placed.x - alone.x, placed.y - alone.y);
            self.at_2(i).draw(canvas);
            canvas.list.pop_transform();
        }
    }

    fn apply_style(&mut self) {
        for action in &mut self.actions {
            action.style = self.style.base;
            action.set_bounds(self.bounds);
        }
    }
}

fn at_left(anchor: ToastAnchor) -> bool {
    anchor == ToastAnchor::TopLeft || anchor == ToastAnchor::BottomLeft
}

fn at_right(anchor: ToastAnchor) -> bool {
    anchor == ToastAnchor::TopRight || anchor == ToastAnchor::BottomRight
}

fn at_top(anchor: ToastAnchor) -> bool {
    anchor == ToastAnchor::TopLeft
        || anchor == ToastAnchor::TopCenter
        || anchor == ToastAnchor::TopRight
}

/// A pill needs a language that can draw a circle; the others keep their own
/// corners (a bevel, a notch, a pen stroke).
fn pill_radius(theme: &Theme, pill: bool, height: f32) -> f32 {
    if !pill
        || theme.corner != Corner::Round
        || theme.radius < 2.0
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
    {
        return -1.0;
    }
    height * 0.5
}
