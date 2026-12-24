// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ProfilePicker, "Who is playing?".

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, stagger};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::badge::{Avatar, AvatarShape};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

/// One player.
#[derive(Clone)]
pub struct Profile {
    pub name: String,
    /// under the name ("Played 2 hours ago")
    pub detail: String,
    /// shown only while the card has the focus ("Level 12, 63 h")
    pub extra: String,
    /// the avatar's picture; 0 draws initials
    pub image: u32,
    pub uv: Rect,
    /// alpha 0: a colour made from the name
    pub accent: Color,
    /// 1..4: signed in on that controller; 0: not signed in
    pub controller: i32,
    /// yours
    pub tag: i32,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            detail: String::new(),
            extra: String::new(),
            image: 0,
            uv: CANVAS_UV,
            accent: Color::new(0.0, 0.0, 0.0, 0.0),
            controller: 0,
            tag: 0,
        }
    }
}

#[derive(Clone)]
pub struct ProfilePickerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// 0: one row; otherwise a grid this wide
    pub columns: i32,
    pub card_width: f32,
    pub card_height: f32,
    /// between cards, both ways
    pub gap: f32,
    pub avatar_size: f32,
    pub avatar_shape: AvatarShape,
    /// where the cards and the title sit in the bounds
    pub align: Align,
    /// empty for none
    pub title: String,
    pub title_size: f32,
    pub name_size: f32,
    pub detail_size: f32,
    /// the picker sits on a panel: the title takes the panel's ink
    pub on_surface: bool,
    /// the focused card's size
    pub focus_scale: f32,
    /// pixels it rises
    pub lift: f32,
    /// pixels it grows downward to show `extra`; 0 keeps its height
    pub expand: f32,
    /// light and avatar ring in the profile's own colour
    pub accent_by_profile: bool,
    /// 0..1: how far the other cards fade
    pub dim: f32,
    /// a last card that adds a profile
    pub add_card: bool,
    pub add_label: String,
    /// a "P1".."P4" tag on profiles signed in on a controller
    pub slots: bool,
    pub slot_size: f32,
    pub slot_prefix: String,
    /// past the last card of a row comes the first
    pub wrap: bool,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
    /// seconds between cards arriving; 0 for none
    pub entrance_step: f32,
}

impl Default for ProfilePickerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            columns: 0,
            card_width: 230.0,
            card_height: 252.0,
            gap: 28.0,
            avatar_size: 116.0,
            avatar_shape: AvatarShape::Circle,
            align: Align::Center,
            title: "Who is playing?".to_string(),
            title_size: 40.0,
            name_size: 25.0,
            detail_size: 19.0,
            on_surface: false,
            focus_scale: 1.1,
            lift: 12.0,
            expand: 38.0,
            accent_by_profile: true,
            dim: 0.0,
            add_card: true,
            add_label: "Add profile".to_string(),
            slots: true,
            slot_size: 30.0,
            slot_prefix: "P".to_string(),
            wrap: false,
            exits: EdgeExits::default(),
            entrance_step: 0.06,
        }
    }
}

/// The profile select every console game opens with: a row (or grid) of cards,
/// each a person, and one more to add a person. The focused card rises, grows
/// and shows more about its player.
///
///   ui::ProfilePicker who;
///   who.style.theme = theme;
///   who.set_profiles({{"Mara Voss", "Played today"}, {"Guest", "New here"}});
///   who.set_bounds({96, 300, 1728, 480});
///   ...
///   if (who.handle(input, feedback) == ui::Event::activated)
///   {
///       if (who.add_focused()) create_profile(); else sign_in(who.focus());
///   }
///   who.update(dt);
///   who.draw(canvas);
#[derive(Clone)]
pub struct ProfilePicker {
    pub style: ProfilePickerStyle,
    /// draws a profile's picture instead of the ui::Avatar
    pub avatar: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &Profile, i32, f32)>>,
    profiles: Vec<Profile>,
    avatars: Vec<Avatar>,
    /// per card, 0..1
    amounts: Vec<Spring>,
    bounds: Rect,
    focus: i32,
    active: bool,
    age: f32,
    exit: Direction,
    highlight: Highlight,
    scroll: Scroller,
    press: Pulse,
}

impl Default for ProfilePicker {
    fn default() -> Self {
        Self {
            style: ProfilePickerStyle::default(),
            avatar: None,
            profiles: Vec::new(),
            avatars: Vec::new(),
            amounts: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 1200.0, 420.0),
            focus: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            press: Pulse::default(),
        }
    }
}

impl ProfilePicker {
    pub fn set_profiles(&mut self, profiles: Vec<Profile>) {
        self.profiles = profiles;
        self.avatars = vec![Avatar::default(); self.profiles.len()];
        for i in 0..self.profiles.len() {
            self.avatars[i].set_name(&self.profiles[i].name);
            self.avatars[i].set_image(self.profiles[i].image, self.profiles[i].uv);
        }
        self.amounts = vec![Spring::default(); self.count() as usize];
        self.focus = self.focus.max(0).min((self.count() - 1).max(0));
        self.layout(true);
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn profile(&mut self, index: i32) -> &mut Profile {
        &mut self.profiles[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.layout(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Cards, the "add" card included.
    pub fn count(&self) -> i32 {
        self.profiles.len() as i32 + (if self.style.add_card { 1 } else { 0 })
    }

    /// The focused card; equal to profiles().size() on the "add" card.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn add_focused(&self) -> bool {
        self.style.add_card && self.focus == self.profiles.len() as i32
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.count() == 0 {
            return;
        }
        self.focus = index.max(0).min(self.count() - 1);
        self.layout(snap);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.count() == 0 {
            return Event::None;
        }
        let x = self.card_rect(self.focus).cx();
        if input.nav != Direction::None {
            let across = self.columns();
            let row = self.focus / across;
            let mut next: i32 = -1;
            if input.nav == Direction::Left || input.nav == Direction::Right {
                let first = row * across;
                let last = first + self.row_length(row) - 1;
                next = self.focus + (if input.nav == Direction::Right { 1 } else { -1 });
                if next < first || next > last {
                    // An exit beats the wrap: the screen asked for that edge.
                    if self.style.wrap && !input.nav_repeat && !self.style.exits.allows(input.nav) {
                        next = if next < first { last } else { first };
                    } else {
                        next = -1;
                    }
                }
            } else {
                let target = row + (if input.nav == Direction::Down { 1 } else { -1 });
                if target >= 0 && target < self.row_count() {
                    next = self.nearest_in_row(target, self.rest_rect(self.focus).cx());
                }
            }
            if next < 0 || next == self.focus {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.focus = next;
            self.layout(false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.card_rect(self.focus).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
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
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.layout(false);
        let omega = self.style.base.omega().max(14.0);
        {
            let mut i: usize = 0;
            while i < self.amounts.len() {
                self.amounts[i].target = if i as i32 == self.focus {
                    if self.active { 1.0 } else { 0.3 }
                } else {
                    0.0
                };
                self.amounts[i].update(dt, omega);
                i += 1;
            }
        }
        for face in &mut self.avatars {
            face.update(dt);
        }
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        if !self.style.title.is_empty() {
            let in_ = cubic_out(self.age / 0.3);
            let mut x = self.bounds.cx();
            if self.style.align == Align::Left {
                x = self.bounds.x;
            } else if self.style.align == Align::Right {
                x = self.bounds.x + self.bounds.w;
            }
            list.push_opacity(in_);
            paint.heading_color(
                &self.style.title,
                x,
                self.bounds.y + self.style.title_size * 0.84,
                self.style.title_size,
                if self.style.on_surface {
                    theme.text
                } else {
                    paint.page_text()
                },
                self.style.align,
            );
            list.pop_opacity();
        }
        let n = self.count();
        if n == 0 {
            return;
        }
        let pad = self.style.card_width * (self.style.focus_scale - 1.0) * 0.5 + 12.0;
        let overflow = self.row_count() == 1 && self.content_width() > self.bounds.w - 2.0 * pad;
        if overflow {
            list.push_clip(Rect::new(
                self.bounds.x,
                self.bounds.y,
                self.bounds.w,
                self.bounds.h + 40.0,
            ));
        }
        list.push_transform(1.0, 0.0, 0.0, -self.scroll.offset(), 0.0);
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || calm {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.36)
        };
        // The chosen card is drawn last: grown, it overlaps its neighbours.
        for i in 0..n {
            if i != self.focus {
                self.draw_card(canvas, i, entrance(i));
            }
        }
        self.draw_card(canvas, self.focus, entrance(self.focus));
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            radius: theme.radius_card,
            grow: -1.5 * self.press.value,
            ..HighlightStyle::default()
        };
        self.highlight.draw(
            canvas,
            &self.style.base,
            ring,
            entrance(self.focus) * (if self.active { 1.0 } else { 0.4 }),
        );
        list.pop_transform();
        if overflow {
            list.pop_clip();
        }
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// style.exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Where a card rests (scroll applied, before its focus scale).
    pub fn card_rect(&self, index: i32) -> Rect {
        let mut r = self.rest_rect(index);
        r.x -= self.scroll.offset();
        r
    }

    /// The height the picker needs in this style, title included.
    pub fn height(&self) -> f32 {
        let rows = self.row_count() as f32;
        let grown = self.style.card_height * (self.style.focus_scale - 1.0);
        self.head()
            + self.style.lift
            + grown
            + 12.0
            + rows * self.style.card_height
            + (rows - 1.0) * (self.style.gap + self.style.expand + grown)
            + self.style.expand
            + 12.0
    }

    fn columns(&self) -> i32 {
        let n = self.count().max(1);
        if self.style.columns > 0 {
            self.style.columns.min(n)
        } else {
            n
        }
    }

    fn row_count(&self) -> i32 {
        let across = self.columns();
        (self.count().max(1) + across - 1) / across
    }

    fn row_length(&self, row: i32) -> i32 {
        (self.count() - row * self.columns())
            .max(0)
            .min(self.columns())
    }

    fn head(&self) -> f32 {
        if self.style.title.is_empty() {
            0.0
        } else {
            self.style.title_size + TITLE_GAP
        }
    }

    fn content_width(&self) -> f32 {
        let across = self.columns() as f32;
        across * self.style.card_width + (across - 1.0) * self.style.gap
    }

    fn rest_rect(&self, index: i32) -> Rect {
        let across = self.columns();
        let row = index / across;
        let column = index % across;
        let length = self.row_length(row).max(1) as f32;
        let row_width = length * self.style.card_width + (length - 1.0) * self.style.gap;
        // Room at the sides for the focused card's growth and its ring.
        let pad = self.style.card_width * (self.style.focus_scale - 1.0) * 0.5 + 12.0;
        let overflow = self.content_width() > self.bounds.w - 2.0 * pad;
        let mut x = self.bounds.x + pad;
        if !overflow && self.style.align == Align::Center {
            x = self.bounds.cx() - row_width * 0.5;
        } else if !overflow && self.style.align == Align::Right {
            x = self.bounds.x + self.bounds.w - pad - row_width;
        }
        let top = self.bounds.y
            + self.head()
            + self.style.lift
            + self.style.card_height * (self.style.focus_scale - 1.0) * 0.5
            + 12.0;
        Rect::new(
            x + column as f32 * (self.style.card_width + self.style.gap),
            top + row as f32
                * (self.style.card_height * self.style.focus_scale
                    + self.style.gap
                    + self.style.expand),
            self.style.card_width,
            self.style.card_height,
        )
    }

    fn focused_rect(&self, index: i32) -> Rect {
        let mut r = self.rest_rect(index);
        let cy = r.cy();
        let rest_height = r.h;
        r.h += self.style.expand;
        if self.style.base.reduced_motion {
            return r;
        }
        // draw_card() scales about the resting centre, so the top edge moves up by
        // half the growth and the extra height opens downward.
        let s = self.style.focus_scale;
        Rect::new(
            r.cx() - r.w * s * 0.5,
            cy - rest_height * s * 0.5 - self.style.lift,
            r.w * s,
            r.h * s,
        )
    }

    fn nearest_in_row(&self, row: i32, x: f32) -> i32 {
        let mut best: i32 = -1;
        let mut best_distance: f32 = 0.0;
        let across = self.columns();
        for i in row * across..row * across + self.row_length(row) {
            let distance = (self.rest_rect(i).cx() - x).abs();
            if best < 0 || distance < best_distance {
                best = i;
                best_distance = distance;
            }
        }
        best
    }

    fn accent_of(&self, index: i32) -> Color {
        let theme = &self.style.base.theme;
        let fallback = Color::new(theme.focus.r, theme.focus.g, theme.focus.b, 1.0);
        if !self.style.accent_by_profile || index >= self.profiles.len() as i32 {
            return fallback;
        }
        let who = &self.profiles[index as usize];
        if who.accent.a > 0.0 {
            return who.accent;
        }
        Avatar::color_of(&who.name, 0.6, 0.8)
    }

    fn layout(&mut self, snap: bool) {
        if self.amounts.len() != self.count() as usize {
            self.amounts = vec![Spring::default(); self.count() as usize];
        }
        for i in 0..self.avatars.len() {
            let card = self.rest_rect(i as i32);
            let face = &mut self.avatars[i];
            face.style.base = self.style.base;
            face.style.shape = self.style.avatar_shape;
            face.set_bounds(Rect::new(
                card.cx() - self.style.avatar_size * 0.5,
                card.y + AVATAR_TOP,
                self.style.avatar_size,
                self.style.avatar_size,
            ));
        }
        if self.count() == 0 {
            return;
        }
        self.focus = self.focus.max(0).min(self.count() - 1);
        let at = self.rest_rect(self.focus);
        let pad = self.style.card_width * (self.style.focus_scale - 1.0) * 0.5 + 12.0;
        if self.row_count() == 1 && self.content_width() > self.bounds.w - 2.0 * pad {
            self.scroll.reveal(
                at.x - self.bounds.x - pad,
                at.x + at.w - self.bounds.x - pad,
                self.bounds.w - 2.0 * pad,
                self.style.gap,
                self.content_width(),
            );
        } else {
            self.scroll.position.target = 0.0;
        }
        self.highlight.target(self.focused_rect(self.focus));
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
            self.highlight.snap(self.focused_rect(self.focus));
            {
                let mut i: usize = 0;
                while i < self.amounts.len() {
                    self.amounts[i].snap(if i as i32 == self.focus { 1.0 } else { 0.0 });
                    i += 1;
                }
            }
        }
    }

    fn draw_card(&self, canvas: &Canvas<'_>, index: i32, entrance: f32) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        let slot = index as usize;
        let f = if slot < self.amounts.len() {
            clamp01(self.amounts[slot].value)
        } else {
            0.0
        };
        let is_add = index >= self.profiles.len() as i32;
        let mut card = self.rest_rect(index);
        let cx = card.cx();
        let avatar_cy = card.y + AVATAR_TOP + self.style.avatar_size * 0.5;
        card.h += self.style.expand * f;
        let press = if index == self.focus {
            self.press.value
        } else {
            0.0
        };
        let scale = if calm {
            1.0
        } else {
            1.0 + (self.style.focus_scale - 1.0) * f - 0.03 * press
        };
        let rise = if calm {
            0.0
        } else {
            24.0 * (1.0 - entrance) - self.style.lift * f
        };
        list.push_opacity(entrance * (1.0 - self.style.dim * (1.0 - f)));
        // Grow about the resting centre, so the extra height opens downward.
        list.push_transform(scale, cx, self.rest_rect(index).cy(), 0.0, rise);
        let radius = theme.radius_card.min(card.w.min(card.h) * 0.5);
        let accent = self.accent_of(index);
        if f > 0.02 && lit_theme(theme) {
            paint.halo(
                card,
                if theme.corner == Corner::Round {
                    radius
                } else {
                    0.0
                },
                26.0,
                accent.with_alpha(0.38 * f),
            );
        }
        let name_y =
            card.y + AVATAR_TOP + self.style.avatar_size + 20.0 + self.style.name_size * 0.8;
        let room = card.w - 28.0;
        if is_add {
            // An empty seat: a well instead of a card, and a plus where a face
            // would be.
            paint.well(card, radius, theme.surface_high);
            let ink = mix(theme.text_muted, theme.text, f);
            let reach = self.style.avatar_size * 0.36;
            let seat = Rect::new(cx - reach, avatar_cy - reach, 2.0 * reach, 2.0 * reach);
            if square_theme(theme) {
                paint.stroke(seat, theme.radius.min(reach), 3.0, ink);
            } else {
                list.ring(cx, avatar_cy, reach, 3.0, ink);
            }
            let arm = reach * 0.42;
            list.line(cx - arm, avatar_cy, cx + arm, avatar_cy, 4.0, ink);
            list.line(cx, avatar_cy - arm, cx, avatar_cy + arm, 4.0, ink);
            paint.label(
                &fit_label(&paint, &self.style.add_label, self.style.name_size, room),
                cx,
                name_y,
                self.style.name_size,
                ink,
                Align::Center,
            );
        } else {
            let who = &self.profiles[slot];
            // On a panel a flat, borderless theme would lose the card: it takes a
            // step toward the well colour there.
            let body = if self.style.on_surface {
                mix(theme.surface, theme.surface_high, 0.5)
            } else {
                theme.surface
            };
            paint.surface(card, radius, body, theme.outline, 1.0, -1.0);
            let face = Rect::new(
                cx - self.style.avatar_size * 0.5,
                card.y + AVATAR_TOP,
                self.style.avatar_size,
                self.style.avatar_size,
            );
            if self.avatar.is_some() {
                (self.avatar.as_ref().unwrap())(canvas, face, who, index, f);
            } else {
                self.avatars[slot].draw(canvas);
            }
            // The player's own colour rings the face while the card is chosen.
            if f > 0.02 {
                if self.style.avatar_shape == AvatarShape::Circle {
                    list.ring(
                        cx,
                        avatar_cy,
                        self.style.avatar_size * 0.5 + 7.0,
                        3.0,
                        accent.with_alpha(f),
                    );
                } else {
                    paint.stroke(
                        face.inset(-6.0),
                        theme.radius.min(face.w * 0.5) + 6.0,
                        3.0,
                        accent.with_alpha(f),
                    );
                }
            }
            paint.label(
                &fit_label(&paint, &who.name, self.style.name_size, room),
                cx,
                name_y,
                self.style.name_size,
                theme.text,
                Align::Center,
            );
            let detail_y = name_y + self.style.detail_size + 10.0;
            if !who.detail.is_empty() {
                paint.body(
                    &fit_body(&paint, &who.detail, self.style.detail_size, room),
                    cx,
                    detail_y,
                    self.style.detail_size,
                    theme.text_muted,
                    Align::Center,
                );
            }
            if !who.extra.is_empty() && f > 0.02 && self.style.expand > 0.0 {
                list.push_opacity(clamp01(f * 1.6 - 0.6));
                paint.body(
                    &fit_body(&paint, &who.extra, self.style.detail_size, room),
                    cx,
                    detail_y + self.style.detail_size + 12.0,
                    self.style.detail_size,
                    mix(theme.text_muted, theme.text, 0.6),
                    Align::Center,
                );
                list.pop_opacity();
            }
            if self.style.slots && who.controller >= 1 && who.controller <= 4 {
                // Signed in: the controller that owns this profile.
                let text = format!("{}{}", &self.style.slot_prefix, who.controller);
                let size = self.style.slot_size * 0.56;
                let width = paint.label_width(&text, size) + 18.0;
                let tag = Rect::new(
                    card.x + card.w - width - 12.0,
                    card.y + 12.0,
                    width,
                    self.style.slot_size,
                );
                paint.fill(
                    tag,
                    if theme.pill_chips {
                        tag.h * 0.5
                    } else {
                        theme.radius.min(tag.h * 0.5)
                    },
                    Color::new(theme.primary.r, theme.primary.g, theme.primary.b, 1.0),
                );
                paint.label(
                    &text,
                    tag.cx(),
                    tag.cy() + size * 0.36,
                    size,
                    theme.on_primary,
                    Align::Center,
                );
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }
}

/// from the card's top edge to the avatar
const AVATAR_TOP: f32 = 24.0;
/// under the title
const TITLE_GAP: f32 = 34.0;
fn lit_theme(theme: &Theme) -> bool {
    theme.style != SurfaceStyle::Hard
        && theme.style != SurfaceStyle::Pixel
        && theme.style != SurfaceStyle::Bevel
        && theme.style != SurfaceStyle::Sketch
        && theme.style != SurfaceStyle::Neumorphic
}

fn square_theme(theme: &Theme) -> bool {
    theme.corner != Corner::Round || theme.radius < 2.0
}
