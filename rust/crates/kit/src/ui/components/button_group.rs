// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: ButtonGroup and SplitButton.
//!
//! Buttons that belong together and are navigated as one thing: a toolbar, a
//! "one of these" selector, a set of filters; and a button with a second part
//! that opens a menu of alternatives.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::button::{
    ButtonMetrics, ButtonRole, ButtonSize, button_face, button_metrics_height, button_paint,
    draw_button_face, draw_button_ring,
};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, fit_label, play_cue, refuse,
};
use crate::ui::components::menu::{Menu, MenuItem};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupMode {
    /// confirm fires the focused button: Event::activated
    #[default]
    Actions,
    /// one stays selected, like radio buttons: Event::changed
    Exclusive,
    /// each toggles on its own, like check boxes: Event::changed
    Multiple,
}

impl GroupMode {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Actions, Self::Exclusive, Self::Multiple];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupLayout {
    /// left and right move the focus
    #[default]
    Row,
    /// up and down do
    Column,
}

impl GroupLayout {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Row, Self::Column];
}

#[derive(Clone, Default)]
pub struct GroupItem {
    pub label: String,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// exclusive and multiple
    pub selected: bool,
    /// yours
    pub tag: i32,
}

#[derive(Clone, Copy)]
pub struct ButtonGroupStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub mode: GroupMode,
    pub layout: GroupLayout,
    /// one body with dividers, like a toolbar; false: separate buttons
    pub joined: bool,
    /// between separate buttons
    pub gap: f32,
    /// row: each button's width; 0 shares the bounds equally
    pub item_width: f32,
    pub size: ButtonSize,
    /// 0: from the size
    pub height: f32,
    /// 0: from the size
    pub text_size: f32,
    /// 0: from the size
    pub padding: f32,
    /// room reserved before each label for the `icon` slot
    pub icon_width: f32,
    /// a button at rest
    pub role: ButtonRole,
    /// a selected one
    pub selected_role: ButtonRole,
    /// ghost buttons sit on the page
    pub on_page: bool,
    /// past the last button comes the first
    pub wrap: bool,
    /// exclusive: confirm on the selected button clears it
    pub allow_none: bool,
    /// edges that hand the focus on instead of refusing
    pub exits: EdgeExits,
    pub pitch_by_position: bool,
    /// separate buttons shrink this much when pressed
    pub press_scale: f32,
}

impl Default for ButtonGroupStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            mode: GroupMode::Actions,
            layout: GroupLayout::Row,
            joined: false,
            gap: 12.0,
            item_width: 0.0,
            size: ButtonSize::Medium,
            height: 0.0,
            text_size: 0.0,
            padding: 0.0,
            icon_width: 0.0,
            role: ButtonRole::Secondary,
            selected_role: ButtonRole::Primary,
            on_page: true,
            wrap: false,
            allow_none: false,
            exits: EdgeExits::default(),
            pitch_by_position: true,
            press_scale: 0.03,
        }
    }
}

/// A row or a column of buttons with one focus.
///
///   ui::ButtonGroup view;
///   view.style.mode = ui::GroupMode::exclusive;
///   view.style.joined = true;
///   view.set_items({{"Grid"}, {"List"}, {"Shelf"}});
///   view.set_selected(0);
///   view.set_bounds({96, 300, 540, 64});
///   ...
///   if (view.handle(input, feedback) == ui::Event::changed) show(view.selected());
///   view.update(dt);
///   view.draw(canvas);
#[derive(Clone)]
pub struct ButtonGroup {
    pub style: ButtonGroupStyle,
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &GroupItem, i32, Color, f32)>>,
    items: Vec<GroupItem>,
    /// how selected each button looks, 0..1
    chosen: Vec<Spring>,
    bounds: Rect,
    focus: i32,
    pressed: i32,
    active: bool,
    exit: Direction,
    active_amount: Spring,
    highlight: Highlight,
    press: Pulse,
}

impl Default for ButtonGroup {
    fn default() -> Self {
        Self {
            style: ButtonGroupStyle::default(),
            icon: None,
            items: Vec::new(),
            chosen: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 480.0, 64.0),
            focus: 0,
            pressed: -1,
            active: false,
            exit: Direction::None,
            active_amount: Spring::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
        }
    }
}

impl ButtonGroup {
    pub fn set_items(&mut self, items: Vec<GroupItem>) {
        self.items = items;
        self.chosen = vec![Spring::default(); self.items.len()];
        for i in 0..self.items.len() {
            self.chosen[i].snap(if self.items[i].selected { 1.0 } else { 0.0 });
        }
        self.focus = self.focus.max(0).min((self.count() - 1).max(0));
        self.pressed = -1;
        self.retarget(true);
    }

    pub fn items(&self) -> &[GroupItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut GroupItem {
        &mut self.items[index as usize]
    }

    pub fn count(&self) -> i32 {
        self.items.len() as i32
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        // A screen may place its components every frame: the same bounds again
        // must not stop the ring's glide.
        if bounds.x == self.bounds.x
            && bounds.y == self.bounds.y
            && bounds.w == self.bounds.w
            && bounds.h == self.bounds.h
        {
            return;
        }
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.count() - 1);
        self.retarget(snap);
    }

    /// Whether the group has the screen's focus.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Exclusive: the selected index, or -1. Multiple: the first selected one.
    pub fn selected(&self) -> i32 {
        for i in 0..self.count() {
            if self.items[i as usize].selected {
                return i;
            }
        }
        -1
    }

    /// Exclusive: selects this one and clears the others (-1 clears all).
    /// Multiple: turns this one on.
    pub fn set_selected(&mut self, index: i32, snap: bool) {
        for i in 0..self.count() {
            let item = &mut self.items[i as usize];
            if self.style.mode == GroupMode::Multiple {
                item.selected = item.selected || i == index;
            } else {
                item.selected = i == index;
            }
            if snap {
                self.chosen[i as usize].snap(if item.selected { 1.0 } else { 0.0 });
            }
        }
    }

    pub fn is_selected(&self, index: i32) -> bool {
        index >= 0 && index < self.count() && self.items[index as usize].selected
    }

    /// The edge the focus left through on the last handle(), or none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Where a button is, and the rectangle around all of them.
    pub fn item_rect(&self, index: i32) -> Rect {
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let n = self.count().max(1);
        let gap = if self.style.joined {
            0.0
        } else {
            self.style.gap
        };
        let at = index as f32;
        if self.style.layout == GroupLayout::Row {
            let w = if self.style.item_width > 0.0 {
                self.style.item_width
            } else {
                (self.bounds.w - gap * (n - 1) as f32) / n as f32
            };
            return Rect::new(
                self.bounds.x + at * (w + gap),
                self.bounds.cy() - m.height * 0.5,
                w,
                m.height,
            );
        }
        let w = if self.style.item_width > 0.0 {
            self.style.item_width.min(self.bounds.w)
        } else {
            self.bounds.w
        };
        Rect::new(
            self.bounds.x,
            self.bounds.y + at * (m.height + gap),
            w,
            m.height,
        )
    }

    pub fn rect(&self) -> Rect {
        let first = self.item_rect(0);
        let last = self.item_rect((self.count() - 1).max(0));
        Rect::new(
            first.x,
            first.y,
            last.x + last.w - first.x,
            last.y + last.h - first.y,
        )
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.items.is_empty() {
            return Event::None;
        }
        let row = self.style.layout == GroupLayout::Row;
        let before = if row { Direction::Left } else { Direction::Up };
        let after = if row {
            Direction::Right
        } else {
            Direction::Down
        };
        let x = self.item_rect(self.focus).cx();
        if input.nav == before || input.nav == after {
            let mut next = self.focus + (if input.nav == after { 1 } else { -1 });
            if next < 0 || next >= self.count() {
                if self.style.wrap && !input.nav_repeat && self.count() > 1 {
                    next = if next < 0 { self.count() - 1 } else { 0 };
                } else if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                } else {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
            }
            self.focus = next;
            self.retarget(false);
            let along = if self.count() > 1 {
                self.focus as f32 / (self.count() - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.item_rect(self.focus).cx(),
                if self.style.pitch_by_position {
                    lerp(0.96, 1.06, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        if input.nav != Direction::None {
            // Across the group there is nothing to move to: the screen decides.
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        if !input.is_pressed(Action::Confirm) {
            return Event::None;
        }
        let item = &mut self.items[self.focus as usize];
        if item.disabled {
            return refuse(
                feedback,
                &self.style.base,
                input,
                self.highlight.refusal(),
                x,
            );
        }
        self.pressed = self.focus;
        self.press.trigger(1.0);
        if self.style.mode == GroupMode::Actions {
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
            return Event::Activated;
        }
        if self.style.mode == GroupMode::Exclusive {
            if item.selected && !self.style.allow_none {
                return Event::None;
            } // already the choice: the press shows, nothing changes
            let on = !item.selected;
            for (i, other) in self.items.iter_mut().enumerate() {
                other.selected = on && i as i32 == self.focus;
            }
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.change,
                x,
                if on { 1.04 } else { 0.94 },
                1.0,
            );
            return Event::Changed;
        }
        item.selected = !item.selected;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            if item.selected { 1.06 } else { 0.94 },
            1.0,
        );
        Event::Changed
    }

    pub fn update(&mut self, dt: f32) {
        // The knobs may have changed since the last frame: follow them.
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount
            .update(dt, self.style.base.omega().max(18.0));
        self.press.update(dt, 9.0);
        let omega = self.style.base.omega().clamp(14.0, 60.0);
        {
            let mut i: usize = 0;
            while i < self.items.len() && i < self.chosen.len() {
                self.chosen[i].target = if self.items[i].selected { 1.0 } else { 0.0 };
                self.chosen[i].update(dt, omega);
                i += 1;
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.items.is_empty() {
            return;
        }
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        if !self.style.joined {
            self.draw_separate(canvas, m);
            return;
        }
        let paint = Painter::new(
            canvas.list,
            canvas.fonts,
            &self.style.base.theme,
            canvas.glass,
        );
        self.draw_joined(canvas, &paint, m);
    }

    fn draw_joined(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, m: ButtonMetrics) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let row = self.style.layout == GroupLayout::Row;
        let n = self.count();
        let all = self.rect();
        let rest = button_paint(theme, self.style.role, self.style.on_page);
        let chosen = button_paint(theme, self.style.selected_role, self.style.on_page);
        let amount = clamp01(self.active_amount.value);
        let glide = self.highlight.rect(canvas.time);
        if theme.style == SurfaceStyle::Bevel {
            // The classic toolbar: every button its own bevel, edge to edge; a
            // selected one stays pushed in on a lighter face.
            for i in 0..n {
                let on = clamp01(self.chosen[i as usize].value);
                let down = on > 0.5 || i == self.pressed && self.press.value > 0.5;
                let content = paint.surface(
                    self.item_rect(i),
                    0.0,
                    mix(
                        rest.fill,
                        theme.light,
                        if self.style.role == ButtonRole::Ghost {
                            0.0
                        } else {
                            0.55 * on
                        },
                    ),
                    rest.edge,
                    if down { 0.0 } else { 1.0 },
                    -1.0,
                );
                self.draw_content(canvas, paint, m, i, content, rest.ink);
            }
            draw_button_ring(
                canvas,
                theme,
                glide,
                self.style.role,
                amount,
                0.0,
                self.style.on_page,
            );
            return;
        }
        let radius = paint.control_radius(all);
        let square = square_joints(theme);
        let line = rest.border.max(0.0);
        if self.style.role != ButtonRole::Ghost {
            paint.surface(all, radius, rest.fill, rest.edge, 1.0, rest.border);
        }
        // The plate of a selected button: it reaches the border in square
        // languages and floats inside the body in round ones.
        let inset = (line + 3.0).max(4.0);
        let plate_of = |i: i32| -> Rect {
            let seg = self.item_rect(i);
            if !square {
                return seg.inset(inset);
            }
            let half = line * 0.5;
            let x0 = seg.x + (if row && i > 0 { half } else { line });
            let x1 = seg.x + seg.w - (if row && i + 1 < n { half } else { line });
            let y0 = seg.y + (if !row && i > 0 { half } else { line });
            let y1 = seg.y + seg.h - (if !row && i + 1 < n { half } else { line });
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        };
        let plate_radius = if square {
            0.0
        } else {
            (radius - inset).max(2.0)
        };
        for i in 0..n {
            let on = clamp01(self.chosen[i as usize].value);
            let press = if i == self.pressed {
                clamp01(self.press.value)
            } else {
                0.0
            };
            let plate = plate_of(i);
            if on > 0.01 {
                list.push_opacity(on);
                if theme.style == SurfaceStyle::Glow {
                    // Lit consoles select with light, not with a block of colour.
                    list.rounded_rect(plate, plate_radius, chosen.ink.with_alpha(0.18));
                    list.bordered_rect(
                        plate,
                        plate_radius,
                        chosen.ink.with_alpha(0.0),
                        2.0,
                        chosen.ink,
                    );
                } else if square {
                    // Inside the body a plate is a plain block: the theme's
                    // notches and cuts belong to the body's own corners.
                    list.rounded_rect(plate, 0.0, chosen.fill);
                } else {
                    paint.fill(plate, plate_radius, chosen.fill);
                }
                list.pop_opacity();
            }
            if press > 0.01 {
                list.rounded_rect(plate, plate_radius, rest.ink.with_alpha(0.14 * press));
            }
        }
        // Dividers. Round languages shorten them and drop the ones beside a plate.
        let own_edge = self.style.role == ButtonRole::Secondary
            && theme.secondary.a > 0.01
            && rest.edge.a > 0.01
            && rest.border > 0.0;
        let rule = if own_edge {
            rest.edge
        } else {
            rest.ink.with_alpha(0.28)
        };
        let rule_width = if own_edge { rest.border } else { 1.5 };
        {
            let mut i: i32 = 0;
            while i + 1 < n {
                let seg = self.item_rect(i);
                let beside = self.chosen[i as usize]
                    .value
                    .max(self.chosen[(i + 1) as usize].value);
                let alpha = if square { 1.0 } else { 1.0 - clamp01(beside) };
                let trim = if square { line } else { 12.0 };
                if row {
                    list.rounded_rect(
                        Rect::new(
                            seg.x + seg.w - rule_width * 0.5,
                            seg.y + trim,
                            rule_width,
                            seg.h - 2.0 * trim,
                        ),
                        0.0,
                        rule.with_alpha(alpha),
                    );
                } else {
                    list.rounded_rect(
                        Rect::new(
                            seg.x + trim,
                            seg.y + seg.h - rule_width * 0.5,
                            seg.w - 2.0 * trim,
                            rule_width,
                        ),
                        0.0,
                        rule.with_alpha(alpha),
                    );
                }
                i += 1;
            }
        }
        // The focus: a ring inside the button it is on, since a ring around it
        // would lie across its neighbours. On a selected plate it takes the
        // plate's text colour, or it would vanish where focus and plate match.
        if amount > 0.01 && n > 0 {
            let on = clamp01(self.chosen[self.focus as usize].value);
            let solid = Color::new(
                theme.focus.r,
                theme.focus.g,
                theme.focus.b,
                theme.focus.a.max(0.85),
            );
            let ring = if theme.style == SurfaceStyle::Glow {
                solid
            } else {
                mix(solid, chosen.ink, on)
            };
            let gap = if square { line + 3.0 } else { inset };
            let width = theme.focus_width.clamp(3.0, 5.0);
            list.push_opacity(amount);
            paint.stroke(glide.inset(gap), plate_radius, width, ring);
            list.pop_opacity();
        }
        for i in 0..n {
            let on = clamp01(self.chosen[i as usize].value);
            let ink = mix(rest.ink, chosen.ink, on);
            self.draw_content(canvas, paint, m, i, self.item_rect(i), ink);
        }
    }

    fn draw_separate(&self, canvas: &Canvas<'_>, m: ButtonMetrics) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let state = |i: i32, look: &mut Look, role: &mut ButtonRole, scale: &mut f32| {
            let item = &self.items[i as usize];
            let chosen = clamp01(self.chosen[i as usize].value);
            look.press = if i == self.pressed {
                clamp01(self.press.value)
            } else {
                0.0
            };
            look.disabled = item.disabled;
            *role = if chosen > 0.5 {
                self.style.selected_role
            } else {
                self.style.role
            };
            *scale = if self.style.base.reduced_motion {
                1.0
            } else {
                1.0 - self.style.press_scale * look.press
            };
        };
        for i in 0..self.count() {
            let mut look = Look::default();
            let mut role = self.style.role;
            let mut scale: f32 = 1.0;
            state(i, &mut look, &mut role, &mut scale);
            let r = self.item_rect(i);
            list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
            draw_button_face(canvas, theme, r, role, look, -1.0, self.style.on_page);
            list.pop_transform();
        }
        // One ring for the whole group, under the words.
        {
            let on = clamp01(self.chosen[self.focus as usize].value) > 0.5;
            draw_button_ring(
                canvas,
                theme,
                self.highlight.rect(canvas.time),
                if on {
                    self.style.selected_role
                } else {
                    self.style.role
                },
                self.active_amount.value,
                -1.0,
                self.style.on_page,
            );
        }
        for i in 0..self.count() {
            let mut look = Look::default();
            let mut role = self.style.role;
            let mut scale: f32 = 1.0;
            state(i, &mut look, &mut role, &mut scale);
            let r = self.item_rect(i);
            let face = button_face(theme, r, role, look, -1.0, self.style.on_page);
            list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
            self.draw_content(canvas, &paint, m, i, face.content, face.ink);
            list.pop_transform();
        }
    }

    fn draw_content(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        m: ButtonMetrics,
        index: i32,
        content: Rect,
        ink: Color,
    ) {
        let item = &self.items[index as usize];
        let focus = self.highlight.coverage(self.item_rect(index)) * self.active_amount.value;
        canvas
            .list
            .push_opacity(if item.disabled { 0.4 } else { 1.0 });
        let lead = if self.style.icon_width > 0.0 {
            self.style.icon_width
        } else {
            0.0
        };
        let lead_gap = if lead > 0.0 && !item.label.is_empty() {
            ICON_GAP
        } else {
            0.0
        };
        let room = (content.w - 2.0 * m.padding - lead - lead_gap).max(0.0);
        let text = fit_label(paint, &item.label, m.text_size, room);
        let text_w = if item.label.is_empty() {
            0.0
        } else {
            paint.label_width(&text, m.text_size)
        };
        let x = content.cx() - (lead + lead_gap + text_w) * 0.5;
        if lead > 0.0 && self.icon.is_some() {
            (self.icon.as_ref().unwrap())(
                canvas,
                Rect::new(x, content.cy() - lead * 0.5, lead, lead),
                item,
                index,
                ink,
                focus,
            );
        }
        if !item.label.is_empty() {
            let baseline = baseline_for(content.cy(), m.text_size);
            paint.label(
                &text,
                x + lead + lead_gap,
                baseline,
                m.text_size,
                ink,
                Align::Left,
            );
            if self.style.role == ButtonRole::Ghost
                && !self.style.joined
                && !self.is_selected(index)
            {
                canvas.list.rounded_rect(
                    Rect::new(
                        x + lead + lead_gap,
                        baseline + m.text_size * 0.42,
                        text_w,
                        2.0,
                    ),
                    0.0,
                    ink.with_alpha(0.45),
                );
            }
        }
        canvas.list.pop_opacity();
    }

    fn retarget(&mut self, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        let target = self.item_rect(self.focus);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }
}

#[derive(Clone, Copy)]
pub struct SplitButtonStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub role: ButtonRole,
    pub size: ButtonSize,
    /// 0: from the size
    pub height: f32,
    /// 0: from the size
    pub text_size: f32,
    /// 0: from the size
    pub padding: f32,
    /// the second part; 0: as wide as the button is tall
    pub chevron_width: f32,
    /// the line between the parts, as a share of the height
    pub divider: f32,
    /// 0: the button's width, at least 300
    pub menu_width: f32,
    /// a chosen alternative becomes the main action
    pub swap_on_choose: bool,
    /// left and right edges that hand the focus on
    pub exits: EdgeExits,
    pub press_scale: f32,
}

impl Default for SplitButtonStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            role: ButtonRole::Primary,
            size: ButtonSize::Medium,
            height: 0.0,
            text_size: 0.0,
            padding: 0.0,
            chevron_width: 0.0,
            divider: 0.56,
            menu_width: 0.0,
            swap_on_choose: false,
            exits: EdgeExits::default(),
            press_scale: 0.03,
        }
    }
}

/// A main action with a chevron that opens a menu of alternatives: "Save" and,
/// behind the chevron, "Save as copy", "Save and quit". Left and right move
/// between the two parts.
///
///   ui::SplitButton save;
///   save.label = "Save";
///   save.set_alternatives({{"Save as copy"}, {"Save and quit"}});
///   save.set_bounds({96, 400, 360, 64});
///   ...
///   if (save.handle(input, feedback) == ui::Event::activated)
///       run(save.choice());            // -1: the main action, else the alternative
///   save.update(dt);
///   save.draw(canvas);
///   save.draw_menu(canvas);            // last: the menu floats over the screen
#[derive(Clone)]
pub struct SplitButton {
    pub style: SplitButtonStyle,
    pub label: String,
    bounds: Rect,
    menu: Menu,
    part: i32,
    choice: i32,
    active: bool,
    exit: Direction,
    focus: Spring,
    /// 0 on the main part .. 1 on the chevron
    part_amount: Spring,
    /// the chevron turns over while the menu is open
    open_amount: Spring,
    press: Pulse,
    refusal: Pulse,
}

impl Default for SplitButton {
    fn default() -> Self {
        Self {
            style: SplitButtonStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 360.0, 64.0),
            menu: Menu::default(),
            part: 0,
            choice: -1,
            active: false,
            exit: Direction::None,
            focus: Spring::default(),
            part_amount: Spring::default(),
            open_amount: Spring::default(),
            press: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl SplitButton {
    /// The menu is a ui::Menu: style it, or read its items, through this.
    pub fn menu_mut(&mut self) -> &mut Menu {
        &mut self.menu
    }

    pub fn menu_2(&self) -> &Menu {
        &self.menu
    }

    pub fn set_alternatives(&mut self, items: Vec<MenuItem>) {
        self.menu.set_items(items);
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The part of the screen the menu may use.
    pub fn set_menu_bounds(&mut self, bounds: Rect) {
        self.menu.set_bounds(bounds);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// 0: the main action has the focus, 1: the chevron.
    pub fn part(&self) -> i32 {
        self.part
    }

    pub fn set_part(&mut self, part: i32) {
        self.part = part.clamp(0, 1);
    }

    /// While the menu is open the button wants every input.
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Closes the menu without a sound (the screen is leaving).
    pub fn dismiss(&mut self) {
        self.menu.dismiss();
    }

    /// What the last Event::activated was: -1 the main action, else the index
    /// of the alternative.
    pub fn choice(&self) -> i32 {
        self.choice
    }

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn rect(&self) -> Rect {
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        Rect::new(
            self.bounds.x,
            self.bounds.cy() - m.height * 0.5,
            self.bounds.w,
            m.height,
        )
    }

    pub fn part_rect(&self, part: i32) -> Rect {
        let r = self.rect();
        let chevron = (if self.style.chevron_width > 0.0 {
            self.style.chevron_width
        } else {
            r.h
        })
        .min(r.w * 0.5);
        if part == 0 {
            return Rect::new(r.x, r.y, r.w - chevron, r.h);
        }
        Rect::new(r.x + r.w - chevron, r.y, chevron, r.h)
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.menu.is_open() {
            let event = self.menu.handle(input, feedback);
            if event == Event::Activated {
                self.choice = self.menu.focus();
                if self.style.swap_on_choose {
                    core::mem::swap(&mut self.label, &mut self.menu.item(self.choice).label);
                }
            }
            return event;
        }
        let x = self.part_rect(self.part).cx();
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.part + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..=1).contains(&next) {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.part = next;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.part_rect(self.part).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.nav != Direction::None {
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        if !input.is_pressed(Action::Confirm) {
            return Event::None;
        }
        if self.part == 0 {
            self.choice = -1;
            self.press.trigger(1.0);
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
            return Event::Activated;
        }
        if self.menu.items().is_empty() {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.press.trigger(1.0);
        self.menu.open(self.rect(), feedback);
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        // The menu is this button's: it follows the button's look and voice.
        self.menu.style.base.theme = self.style.base.theme;
        self.menu.style.base.reduced_motion = self.style.base.reduced_motion;
        self.menu.style.base.sounds = self.style.base.sounds;
        self.menu.style.width = if self.style.menu_width > 0.0 {
            self.style.menu_width
        } else {
            self.rect().w.max(300.0)
        };
        self.menu.update(dt);
        let omega = self.style.base.omega().max(18.0);
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, omega);
        self.part_amount.target = self.part as f32;
        self.part_amount.update(dt, omega);
        self.open_amount.target = if self.menu.is_open() { 1.0 } else { 0.0 };
        self.open_amount.update(dt, omega);
        self.press.update(dt, 9.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let mut r = self.rect();
        r.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let focus = clamp01(self.focus.value);
        let press = clamp01(self.press.value);
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            1.0 - self.style.press_scale * press
        };
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        let look = Look {
            focus,
            press,
            ..Look::default()
        };
        let face = draw_button_face(canvas, theme, r, self.style.role, look, -1.0, true);
        let dx = face.content.x - self.rect().x;
        let dy = face.content.y - self.rect().y;
        let main = self.part_rect(0);
        let arrow = self.part_rect(1);
        // Which part confirm will fire: a plate that glides between the two.
        if focus > 0.01 {
            let t = clamp01(self.part_amount.value);
            let inset = theme.border.max(0.0) + 5.0;
            let at = Rect::new(
                lerp(main.x, arrow.x, t) + dx,
                main.y + dy,
                lerp(main.w, arrow.w, t),
                main.h,
            )
            .inset(inset);
            let radius = (face.radius.min(at.h * 0.5) - inset * 0.5).max(0.0);
            paint.fill(at, radius, face.ink.with_alpha(0.14 * focus));
            paint.stroke(at, radius, 2.0, face.ink.with_alpha(0.6 * focus));
        }
        let rule = r.h * clamp01(self.style.divider);
        list.rounded_rect(
            Rect::new(arrow.x + dx - 0.75, r.cy() + dy - rule * 0.5, 1.5, rule),
            0.0,
            face.ink.with_alpha(0.35),
        );
        let room = (main.w - 2.0 * m.padding).max(0.0);
        paint.label(
            &fit_label(&paint, &self.label, m.text_size, room),
            main.cx() + dx,
            baseline_for(main.cy() + dy, m.text_size),
            m.text_size,
            face.ink,
            Align::Center,
        );
        // The chevron turns over while the menu is open.
        let size = m.text_size * 0.62;
        let depth = size * 0.28 * (1.0 - 2.0 * clamp01(self.open_amount.value));
        let cx = arrow.cx() + dx;
        let cy = arrow.cy() + dy;
        list.line(cx - size * 0.5, cy - depth, cx, cy + depth, 3.0, face.ink);
        list.line(cx, cy + depth, cx + size * 0.5, cy - depth, 3.0, face.ink);
        list.pop_transform();
    }

    pub fn draw_menu(&self, canvas: &Canvas<'_>) {
        // ui::Menu backs its panel with the page colour only in glass themes. In
        // any other theme whose surface is translucent, what lies under the menu
        // would be read through its rows: give it the same backing here.
        let theme = &self.style.base.theme;
        let open = clamp01(self.open_amount.value);
        if self.menu.visible()
            && open > 0.01
            && theme.style != SurfaceStyle::Glass
            && theme.surface.a < 0.95
        {
            let panel = self.menu.panel_rect();
            let paint = Painter::new(canvas.list, canvas.fonts, theme, 0);
            paint.fill(
                panel,
                theme.radius_card.min(panel.w.min(panel.h) * 0.5),
                Color::new(theme.page.r, theme.page.g, theme.page.b, open),
            );
        }
        self.menu.draw(canvas);
    }
}

const ICON_GAP: f32 = 10.0;
fn baseline_for(cy: f32, size: f32) -> f32 {
    cy + size * 0.35
}

/// Where square plates reach the group's own border instead of floating
/// inside it: every language without a real corner radius.
fn square_joints(theme: &Theme) -> bool {
    theme.corner != Corner::Round || theme.radius < 5.0 || theme.style == SurfaceStyle::Hard
}
