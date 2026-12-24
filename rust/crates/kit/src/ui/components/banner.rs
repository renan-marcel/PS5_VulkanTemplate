// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Banner, a message that stays until it is answered.
//!
//! A toast passes; a banner stays. It lies across the top of an area, says
//! what is the matter and offers up to two actions and a way to dismiss it.
//! It slides in and pushes the content under it down: ask it how far.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::button::{ButtonRole, draw_button_face, draw_button_ring};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::overlay::{StatusKind, draw_status_icon, status_color, wrap_body};
use crate::ui::components::progress::solid_surface;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BannerLook {
    /// the status colour, text in the colour that reads on it
    #[default]
    Filled,
    /// the theme's surface washed with the status colour
    Tinted,
    /// the theme's surface inside a stroke in the status colour
    Outlined,
    /// the theme's surface with a bar in the status colour at its leading edge
    Accent,
}

impl BannerLook {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Filled, Self::Tinted, Self::Outlined, Self::Accent];
}

#[derive(Clone, Copy)]
pub struct BannerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// which colour and icon
    pub kind: StatusKind,
    pub look: BannerLook,
    /// between the panel's edge and its content
    pub padding: f32,
    /// between the icon, the text and the controls
    pub gap: f32,
    /// 0 hides the icon
    pub icon_size: f32,
    pub min_height: f32,
    /// negative: the theme's card radius
    pub radius: f32,
    /// BannerLook::accent
    pub bar_width: f32,
    /// BannerLook::tinted: how much status colour is in the surface
    pub tint: f32,
    pub title_size: f32,
    pub body_size: f32,
    /// body line height, in body sizes
    pub body_line: f32,
    /// the body wraps to this many lines, then ends in "..."
    pub body_lines: i32,
    pub button_height: f32,
    pub button_text: f32,
    /// left and right of a label
    pub button_padding: f32,
    /// 0: as wide as the label needs
    pub button_width: f32,
    pub button_gap: f32,
    /// the action buttons
    pub action_role: ButtonRole,
    /// ... except the first, which is primary
    pub emphasize_first: bool,
    /// the dismiss control
    pub close_size: f32,
    /// shows the dismiss control
    pub dismissable: bool,
    /// back hides a dismissable banner
    pub back_dismisses: bool,
    /// edges that hand the focus on
    pub exits: EdgeExits,
    /// it arrives from this many of its own heights above
    pub slide: f32,
}

impl Default for BannerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: StatusKind::Info,
            look: BannerLook::Tinted,
            padding: 22.0,
            gap: 16.0,
            icon_size: 40.0,
            min_height: 84.0,
            radius: -1.0,
            bar_width: 6.0,
            tint: 0.16,
            title_size: 24.0,
            body_size: 21.0,
            body_line: 1.4,
            body_lines: 2,
            button_height: 48.0,
            button_text: 20.0,
            button_padding: 20.0,
            button_width: 0.0,
            button_gap: 12.0,
            action_role: ButtonRole::Secondary,
            emphasize_first: true,
            close_size: 44.0,
            dismissable: true,
            back_dismisses: true,
            exits: EdgeExits::default(),
            slide: 1.0,
        }
    }
}

#[derive(Clone, Default)]
pub struct BannerLayout {
    /// on screen, at rest
    pub panel: Rect,
    /// the rest is relative to the panel
    pub icon_cx: f32,
    pub text_x: f32,
    pub text_top: f32,
    pub title: String,
    pub body: Vec<String>,
    pub controls: [Rect; 3],
    pub count: i32,
    pub actions: i32,
}

/// A persistent inline message.
///
///   ui::Banner banner;
///   banner.style.kind = ui::StatusKind::warning;
///   banner.title = "Storage almost full";
///   banner.body = "2.1 GB left. Captures will stop saving when it runs out.";
///   banner.set_actions({"Manage", "Later"});
///   banner.set_bounds({96, 240, 1728, 0});      // its height is its own
///   banner.show(feedback);
///   ...
///   if (banner_has_focus)
///   {
///       const ui::Event event = banner.handle(input, feedback);
///       if (event == ui::Event::activated) run(banner.choice());
///   }
///   banner.update(dt);
///   const float top = area.y + banner.pushed(fonts);  // content starts under it
///   banner.draw(canvas);
#[derive(Clone)]
pub struct Banner {
    pub style: BannerStyle,
    pub title: String,
    pub body: String,
    actions: Vec<String>,
    bounds: Rect,
    shown: bool,
    active: bool,
    focus: i32,
    choice: i32,
    exit: Direction,
    /// 0 hidden .. 1 shown
    amount: Spring,
    active_amount: Spring,
    /// the focus ring's place, as a control index
    glide: Spring,
    press: Pulse,
    refusal: Pulse,
}

impl Default for Banner {
    fn default() -> Self {
        Self {
            style: BannerStyle::default(),
            title: String::new(),
            body: String::new(),
            actions: Vec::new(),
            bounds: Rect::new(96.0, 96.0, 1728.0, 0.0),
            shown: false,
            active: false,
            focus: 0,
            choice: -1,
            exit: Direction::None,
            amount: Spring::default(),
            active_amount: Spring::default(),
            glide: Spring::default(),
            press: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl Banner {
    /// Up to two action buttons; more are dropped.
    pub fn set_actions(&mut self, mut labels: Vec<String>) {
        if labels.len() > 2 {
            labels.resize_with(2, Default::default);
        }
        self.actions = labels;
        self.focus = self.focus.max(0).min((self.controls() - 1).max(0));
    }

    pub fn actions(&self) -> &[String] {
        &self.actions
    }

    /// The top of the area it lies across: x, y and width. The height is ignored.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Slides in with the notify cue / out with the close cue.
    pub fn show(&mut self, feedback: &mut Feedback) {
        if self.shown {
            return;
        }
        self.shown = true;
        self.focus = 0;
        self.glide.snap(0.0);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.notify,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    pub fn hide(&mut self, feedback: &mut Feedback) {
        if !self.shown {
            return;
        }
        self.shown = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// The same without sound; snap skips the slide.
    pub fn set_shown(&mut self, shown: bool, snap: bool) {
        self.shown = shown;
        if snap {
            self.amount.snap(if shown { 1.0 } else { 0.0 });
        }
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// Something of it is still on screen.
    pub fn visible(&self) -> bool {
        self.shown || self.amount.value > 0.004
    }

    /// Whether it has the screen's focus.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The things the focus can rest on: the actions, then the dismiss control.
    pub fn controls(&self) -> i32 {
        self.actions.len() as i32 + (if self.style.dismissable { 1 } else { 0 })
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32) {
        self.focus = index.max(0).min((self.controls() - 1).max(0));
    }

    /// The action the last Event::activated came from.
    pub fn choice(&self) -> i32 {
        self.choice
    }

    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Its height at rest, and how far it pushes the content under it right
    /// now (0 hidden .. its height, plus a hard shadow where the theme has one).
    pub fn height(&self, fonts: &Fonts) -> f32 {
        self.layout(fonts).panel.h
    }

    pub fn pushed(&self, fonts: &Fonts) -> f32 {
        // A hard shadow is part of the body: the content under it clears that too.
        let shadow = if self.style.base.theme.style == SurfaceStyle::Hard {
            self.style.base.theme.shadow_offset
        } else {
            0.0
        };
        (self.height(fonts) + shadow) * clamp01(self.amount.value)
    }

    /// Where it rests, and where one of its controls is.
    pub fn rect(&self, fonts: &Fonts) -> Rect {
        self.layout(fonts).panel
    }

    pub fn control_rect(&self, fonts: &Fonts, index: i32) -> Rect {
        let at = self.layout(fonts);
        if index < 0 || index >= at.count {
            return at.panel;
        }
        let local = at.controls[index as usize];
        Rect::new(at.panel.x + local.x, at.panel.y + local.y, local.w, local.h)
    }

    /// Event::moved between controls, Event::activated on an action,
    /// Event::cancelled when it was dismissed, Event::refused at an edge.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if !self.shown {
            return Event::None;
        }
        let count = self.controls();
        // The controls sit at the far end; near enough to pan the cues by.
        let x = self.bounds.x + self.bounds.w * 0.8;
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.focus + (if input.nav == Direction::Right { 1 } else { -1 });
            if count == 0 || next < 0 || next >= count {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.focus = next;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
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
        if input.is_pressed(Action::Confirm) && count > 0 {
            if self.focus < self.actions.len() as i32 {
                self.choice = self.focus;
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
            self.hide(feedback);
            return Event::Cancelled;
        }
        if input.is_pressed(Action::Back) && self.style.dismissable && self.style.back_dismisses {
            self.hide(feedback);
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        let omega = self.style.base.omega().max(12.0);
        self.amount.target = if self.shown { 1.0 } else { 0.0 };
        // Leaving is quicker than arriving.
        self.amount
            .update(dt, if self.shown { omega } else { omega * 1.4 });
        self.active_amount.target = if self.active && self.shown { 1.0 } else { 0.0 };
        self.active_amount.update(dt, omega.max(18.0));
        self.focus = self.focus.max(0).min((self.controls() - 1).max(0));
        self.glide.target = self.focus as f32;
        self.glide.update(dt, omega.max(18.0));
        self.press.update(dt, 9.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let amount = clamp01(self.amount.value);
        if amount <= 0.004 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let at = self.layout(canvas.fonts);
        let panel = at.panel;
        let moving = amount < 0.999;
        let dy = if self.style.base.reduced_motion {
            0.0
        } else {
            -(1.0 - amount) * panel.h * self.style.slide
        };
        // It comes out from under the top of its area, not from over what is
        // above it. The clip costs a draw call, so only while it moves.
        if moving {
            list.push_clip(Rect::new(
                panel.x - 60.0,
                self.bounds.y - 28.0,
                panel.w + 120.0,
                panel.h + 120.0,
            ));
        }
        list.push_opacity(amount);
        list.push_transform(1.0, 0.0, 0.0, 0.0, dy);
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        // Everything inside the panel is drawn without glass: it would show the
        // screen behind the banner instead of the banner.
        let flat = Painter::new(list, canvas.fonts, theme, 0);
        let inside = Canvas {
            list,
            fonts: canvas.fonts,
            glass: 0,
            time: canvas.time,
        };
        let tone = status_color(theme, self.style.kind);
        let radius = (if self.style.radius < 0.0 {
            theme.radius_card
        } else {
            self.style.radius
        })
        .min(panel.w.min(panel.h) * 0.5);
        let filled = self.style.look == BannerLook::Filled;
        let glassy = theme.style == SurfaceStyle::Glass;
        let base = if glassy {
            theme.surface
        } else {
            solid_surface(theme)
        };
        let round = theme.corner == Corner::Round && theme.radius >= 2.0;
        let body;
        let mut ink = theme.text;
        let mut quiet = theme.text_muted;
        match self.style.look {
            BannerLook::Filled => {
                body = flat.surface(
                    panel,
                    radius,
                    tone,
                    if framed(theme) { theme.outline } else { tone },
                    1.0,
                    -1.0,
                );
                ink = if self.style.kind == StatusKind::Success
                    || self.style.kind == StatusKind::Warning
                    || self.style.kind == StatusKind::Danger
                {
                    Painter::on(tone)
                } else {
                    Color::new(
                        theme.on_primary.r,
                        theme.on_primary.g,
                        theme.on_primary.b,
                        1.0,
                    )
                };
                quiet = ink.with_alpha(0.86);
            }
            BannerLook::Tinted => {
                body = paint.surface(
                    panel,
                    radius,
                    mix(
                        base,
                        Color::new(tone.r, tone.g, tone.b, base.a),
                        self.style.tint,
                    ),
                    if framed(theme) {
                        theme.outline
                    } else {
                        mix(theme.outline, tone, 0.5)
                    },
                    1.0,
                    -1.0,
                );
            }
            BannerLook::Outlined => {
                body = paint.surface(panel, radius, base, theme.outline, 1.0, -1.0);
                // A bevel has edges of its own: the stroke goes inside them.
                let in_ = if theme.style == SurfaceStyle::Bevel {
                    theme.border
                } else {
                    0.0
                };
                flat.stroke(body.inset(in_), radius, theme.border.max(2.5), tone);
            }
            BannerLook::Accent => {
                body = paint.surface(panel, radius, base, theme.outline, 1.0, -1.0);
                flat.fill(
                    Rect::new(
                        body.x + BAR_INSET,
                        body.y + BAR_INSET,
                        self.style.bar_width,
                        body.h - 2.0 * BAR_INSET,
                    ),
                    if round {
                        self.style.bar_width * 0.5
                    } else {
                        0.0
                    },
                    tone,
                );
            }
        }
        if self.style.icon_size > 0.0 && self.style.kind != StatusKind::None {
            if filled {
                // On its own colour the icon would vanish: draw it in the ink.
                let mut inverted = *theme;
                let solid = Color::new(ink.r, ink.g, ink.b, 1.0);
                inverted.primary = solid;
                inverted.success = solid;
                inverted.warning = solid;
                inverted.danger = solid;
                draw_status_icon(
                    &inside,
                    &inverted,
                    self.style.kind,
                    body.x + at.icon_cx,
                    body.cy(),
                    self.style.icon_size,
                );
            } else {
                draw_status_icon(
                    &inside,
                    theme,
                    self.style.kind,
                    body.x + at.icon_cx,
                    body.cy(),
                    self.style.icon_size,
                );
            }
        }
        let mut y = body.y + at.text_top;
        if !at.title.is_empty() {
            flat.label(
                &at.title,
                body.x + at.text_x,
                y + self.style.title_size * 0.9,
                self.style.title_size,
                ink,
                Align::Left,
            );
            y += self.style.title_size * TITLE_LINE;
        }
        for line in &at.body {
            flat.body(
                line,
                body.x + at.text_x,
                y + self.style.body_size * 0.95,
                self.style.body_size,
                quiet,
                Align::Left,
            );
            y += self.style.body_size * self.style.body_line;
        }
        // ---- controls ----
        let active = clamp01(self.active_amount.value);
        let glide = self.glide.value.max(0.0).min((at.count - 1).max(0) as f32);
        let placed = |i: i32| -> Rect {
            let local = at.controls[i as usize];
            Rect::new(body.x + local.x, body.y + local.y, local.w, local.h)
        };
        let focus_of = |i: i32| -> f32 { clamp01(1.0 - (glide - i as f32).abs()) * active };
        let pen = theme.border.clamp(2.0, 3.0);
        for i in 0..at.actions {
            let r = placed(i);
            let focus = focus_of(i);
            let press = if i == self.choice {
                clamp01(self.press.value)
            } else {
                0.0
            };
            let label = fit_label(
                &flat,
                &self.actions[i as usize],
                self.style.button_text,
                r.w - 16.0,
            );
            let scale = if self.style.base.reduced_motion {
                1.0
            } else {
                1.0 - 0.04 * press
            };
            list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
            if filled {
                // On the status colour a themed button could vanish; these are
                // cut from the ink: outlined at rest, solid under the focus.
                let corner = flat.control_radius(r);
                flat.fill(r, corner, ink.with_alpha(0.12 + 0.88 * focus));
                flat.stroke(r, corner, pen, ink.with_alpha(0.75));
                flat.label(
                    &label,
                    r.cx(),
                    r.cy() + self.style.button_text * 0.35,
                    self.style.button_text,
                    mix(ink, tone, focus),
                    Align::Center,
                );
            } else {
                let look = Look {
                    press,
                    ..Look::default()
                };
                let role = if i == 0 && self.style.emphasize_first {
                    ButtonRole::Primary
                } else {
                    self.style.action_role
                };
                let face = draw_button_face(&inside, theme, r, role, look, -1.0, false);
                flat.label(
                    &label,
                    face.content.cx(),
                    face.content.cy() + self.style.button_text * 0.35,
                    self.style.button_text,
                    face.ink,
                    Align::Center,
                );
            }
            list.pop_transform();
        }
        if self.style.dismissable && at.count > 0 {
            let r = placed(at.count - 1);
            let focus = focus_of(at.count - 1);
            let corner = flat.control_radius(r);
            let cross = if filled {
                flat.fill(r, corner, ink.with_alpha(focus));
                mix(ink, tone, focus)
            } else {
                flat.fill(r, corner, ink.with_alpha(0.08 * focus));
                mix(quiet, ink, focus)
            };
            let reach = r.w * 0.17;
            list.line(
                r.cx() - reach,
                r.cy() - reach,
                r.cx() + reach,
                r.cy() + reach,
                3.0,
                cross,
            );
            list.line(
                r.cx() + reach,
                r.cy() - reach,
                r.cx() - reach,
                r.cy() + reach,
                3.0,
                cross,
            );
        }
        // One ring that glides between the controls. A filled banner needs none:
        // its focused control is the solid one.
        if !filled && active > 0.01 && at.count > 0 {
            let from = glide as i32;
            let to = (from + 1).min(at.count - 1);
            let mut ring = lerp_rect(placed(from), placed(to), glide - from as f32);
            ring.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
            // The ring of the control it is nearest to: the cross has no body.
            let nearest = (glide + 0.5) as i32;
            let mut role = self.style.action_role;
            if nearest >= at.actions {
                role = ButtonRole::Ghost;
            } else if nearest == 0 && self.style.emphasize_first {
                role = ButtonRole::Primary;
            }
            draw_button_ring(&inside, theme, ring, role, active, -1.0, false);
        }
        list.pop_transform();
        list.pop_opacity();
        if moving {
            list.pop_clip();
        }
    }

    fn layout(&self, fonts: &Fonts) -> BannerLayout {
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let mut out = BannerLayout {
            actions: self.actions.len() as i32,
            count: self.controls(),
            ..BannerLayout::default()
        };
        let mut left = self.style.padding;
        if self.style.look == BannerLook::Accent {
            left += self.style.bar_width + BAR_INSET;
        }
        let icon = self.style.icon_size > 0.0 && self.style.kind != StatusKind::None;
        if icon {
            out.icon_cx = left + self.style.icon_size * 0.5;
            left += self.style.icon_size + self.style.gap;
        }
        // The controls are laid from the far edge inward; the text takes the rest.
        let mut right = self.bounds.w - self.style.padding;
        if self.style.dismissable {
            // The cross has no body: half of its box may sit in the padding.
            right += self.style.padding.min(self.style.close_size) * 0.4;
            out.controls[(out.count - 1) as usize] = Rect::new(
                right - self.style.close_size,
                0.0,
                self.style.close_size,
                self.style.close_size,
            );
            right -= self.style.close_size + self.style.button_gap * 0.5;
        }
        for i in (0..=out.actions - 1).rev() {
            let label = &self.actions[i as usize];
            let w = if self.style.button_width > 0.0 {
                self.style.button_width
            } else {
                paint.label_width(label, self.style.button_text) + 2.0 * self.style.button_padding
            };
            out.controls[i as usize] = Rect::new(right - w, 0.0, w, self.style.button_height);
            right -= w + self.style.button_gap;
        }
        if out.count > 0 {
            right -= self.style.gap - self.style.button_gap;
        }
        out.text_x = left;
        let text_w = (right - left).max(60.0);
        if !self.title.is_empty() {
            out.title = fit_label(&paint, &self.title, self.style.title_size, text_w);
        }
        if !self.body.is_empty() {
            out.body = wrap_body(
                &paint,
                &self.body,
                self.style.body_size,
                text_w,
                self.style.body_lines.max(1),
            );
        }
        let text_h = (if out.title.is_empty() {
            0.0
        } else {
            self.style.title_size * TITLE_LINE
        }) + out.body.len() as f32 * self.style.body_size * self.style.body_line;
        let mut inner = text_h.max(if icon { self.style.icon_size } else { 0.0 });
        if out.actions > 0 {
            inner = inner.max(self.style.button_height);
        }
        let h = self.style.min_height.max(inner + 2.0 * self.style.padding);
        out.panel = Rect::new(self.bounds.x, self.bounds.y, self.bounds.w, h);
        out.text_top = (h - text_h) * 0.5;
        {
            let mut i: i32 = 0;
            while i < out.count {
                out.controls[i as usize].y = (h - out.controls[i as usize].h) * 0.5;
                i += 1;
            }
        }
        out
    }
}

/// the title's line height, in title sizes
const TITLE_LINE: f32 = 1.25;
/// the accent bar floats this far inside the panel
const BAR_INSET: f32 = 10.0;
fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
        || theme.style == SurfaceStyle::Sketch
}
