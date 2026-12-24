// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ColorPicker, preset swatches or a hue / saturation / value field.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, SpringColor};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ColorPickerKind {
    /// a grid of preset colours
    #[default]
    Swatches,
    /// a saturation / value field over a hue strip
    Hsv,
}

impl ColorPickerKind {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Swatches, Self::Hsv];
}

#[derive(Clone, Copy)]
pub struct ColorPickerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: ColorPickerKind,
    pub columns: i32,
    /// capped by what the width allows; 0 fills the width
    pub swatch_size: f32,
    pub swatch_gap: f32,
    /// negative: the theme's control radius
    pub swatch_radius: f32,
    /// moving the focus picks the colour at once
    pub select_on_move: bool,
    /// only for preferred_height(): the field fills the bounds
    pub sv_height: f32,
    /// the hue strip
    pub hue_height: f32,
    /// between the field and the strip
    pub hue_gap: f32,
    /// the marker on the field
    pub cursor_size: f32,
    /// one D-pad step of saturation or value (0..1)
    pub sv_step: f32,
    /// one D-pad step of hue, in degrees
    pub hue_step: f32,
    /// share of the range a full stick tilt crosses per second
    pub stick_speed: f32,
    /// held repeats before D-pad steps grow; 0 never
    pub fast_after: i32,
    /// steps taken at once from then on
    pub fast_factor: i32,
    /// the stick moving the marker
    pub tick: Cue,
    /// a swatch of the current colour beside the picker
    pub preview: bool,
    pub preview_width: f32,
    pub preview_gap: f32,
    /// "#3E9EFF" under the preview
    pub hex: bool,
    pub hex_size: f32,
    pub title_size: f32,
    pub title_gap: f32,
    pub focus_ring: bool,
    /// title and hex text sit on the page, not on a panel
    pub on_page: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    /// cues rise along the palette, the hue and the value
    pub pitch_by_value: bool,
}

impl Default for ColorPickerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: ColorPickerKind::Swatches,
            columns: 6,
            swatch_size: 44.0,
            swatch_gap: 12.0,
            swatch_radius: -1.0,
            select_on_move: false,
            sv_height: 150.0,
            hue_height: 24.0,
            hue_gap: 14.0,
            cursor_size: 20.0,
            sv_step: 0.05,
            hue_step: 10.0,
            stick_speed: 0.9,
            fast_after: 8,
            fast_factor: 3,
            tick: Cue::Tick,
            preview: true,
            preview_width: 150.0,
            preview_gap: 20.0,
            hex: true,
            hex_size: 22.0,
            title_size: 20.0,
            title_gap: 10.0,
            focus_ring: true,
            on_page: false,
            exits: EdgeExits::default(),
            pitch_by_value: true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct ColorPickerLayout {
    /// the picker itself, relative to the bounds' corner
    pub area: Rect,
    /// w 0 when there is none
    pub preview: Rect,
    pub sv: Rect,
    pub hue: Rect,
    pub cell: f32,
    pub cols: i32,
}

impl ColorPickerLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        area: Rect::DEFAULT,
        preview: Rect::DEFAULT,
        sv: Rect::DEFAULT,
        hue: Rect::DEFAULT,
        cell: 0.0,
        cols: 1,
    };
}

impl Default for ColorPickerLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Picks a colour, in one of two ways (style.kind):
///
///   swatches  a grid of presets. Directions move a gliding ring, confirm picks
///             the colour under it; the picked one carries a check.
///   hsv       a saturation / value field and a hue strip. The D-pad steps the
///             one that is active and confirm switches between them; the left
///             stick moves the marker smoothly, the right stick turns the hue.
///
/// The colour is kept across both, so the kind can change at any time.
///
///   ui::ColorPicker accent;
///   accent.style.theme = theme;
///   accent.set_title("Accent colour");
///   accent.set_color(gfx::Color::rgb(0x3e9eff));
///   accent.set_bounds({96, 300, 560, 220});
///   ...
///   accent.set_active(focused);
///   if (focused && accent.handle(input, feedback) == ui::Event::changed) apply(accent.color());
///   accent.update(dt);
///   accent.draw(canvas);
#[derive(Clone)]
pub struct ColorPicker {
    pub style: ColorPickerStyle,
    palette: Vec<Color>,
    /// how picked each swatch looks
    checks: Vec<Spring>,
    title: String,
    bounds: Rect,
    color: Color,
    h: f32,
    s: f32,
    v: f32,
    index: i32,
    focus: i32,
    zone: i32,
    held: i32,
    active: bool,
    engaged: bool,
    placed: bool,
    exit: Direction,
    /// The sticks, as the last handle() saw them; update() moves the colour.
    stick_x: f32,
    stick_y: f32,
    stick_hue: f32,
    stick_live: bool,
    stick_changed: bool,
    travelled: f32,
    /// the ring: a swatch, a zone or the whole picker
    highlight: Highlight,
    active_amount: Spring,
    shown_s: Spring,
    shown_v: Spring,
    shown_h: Spring,
    shown_color: SpringColor,
    press: Pulse,
}

impl Default for ColorPicker {
    fn default() -> Self {
        let mut this = Self {
            style: ColorPickerStyle::default(),
            palette: Vec::new(),
            checks: Vec::new(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 560.0, 220.0),
            color: Color::default(),
            h: 0.0,
            s: 0.0,
            v: 1.0,
            index: -1,
            focus: 0,
            zone: 0,
            held: 0,
            active: false,
            engaged: true,
            placed: false,
            exit: Direction::None,
            stick_x: 0.0,
            stick_y: 0.0,
            stick_hue: 0.0,
            stick_live: false,
            stick_changed: false,
            travelled: 0.0,
            highlight: Highlight::default(),
            active_amount: Spring::default(),
            shown_s: Spring::default(),
            shown_v: Spring::default(),
            shown_h: Spring::default(),
            shown_color: SpringColor::default(),
            press: Pulse::default(),
        };
        for &hex in &PALETTE {
            this.palette.push(Color::rgb(hex, 1.0));
        }
        this.checks = vec![Spring::default(); this.palette.len()];
        this.set_index(8);
        this
    }
}

impl ColorPicker {
    /// h in degrees (0..360), s and v in 0..1.
    pub fn from_hsv(mut h: f32, mut s: f32, mut v: f32) -> Color {
        h = wrap_degrees(h) / 60.0;
        s = clamp01(s);
        v = clamp01(v);
        let sector = h as i32 % 6;
        let f = h - h.floor();
        let p = v * (1.0 - s);
        let q = v * (1.0 - s * f);
        let t = v * (1.0 - s * (1.0 - f));
        match sector {
            0 => Color::new(v, t, p, 1.0),
            1 => Color::new(q, v, p, 1.0),
            2 => Color::new(p, v, t, 1.0),
            3 => Color::new(p, q, v, 1.0),
            4 => Color::new(t, p, v, 1.0),
            _ => Color::new(v, p, q, 1.0),
        }
    }

    pub fn to_hsv(color: Color, h: &mut f32, s: &mut f32, v: &mut f32) {
        let high = color.r.max(color.g.max(color.b));
        let low = color.r.min(color.g.min(color.b));
        let span = high - low;
        *v = high;
        *s = if high > 0.0 { span / high } else { 0.0 };
        if span <= 0.00001 {
            *h = 0.0;
            return;
        }
        let hue: f32 = if high == color.r {
            (color.g - color.b) / span
        } else if high == color.g {
            2.0 + (color.b - color.r) / span
        } else {
            4.0 + (color.r - color.g) / span
        };
        *h = wrap_degrees(hue * 60.0);
    }

    pub fn hex_of(color: Color) -> String {
        let byte = |value: f32| -> i32 { (clamp01(value) * 255.0).round() as i64 as i32 };

        let text = format!(
            "#{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        );
        text
    }

    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    /// The presets of the swatch grid (there is a default set of eighteen).
    pub fn set_palette(&mut self, colors: Vec<Color>) {
        self.palette = colors;
        self.checks = vec![Spring::default(); self.palette.len()];
        self.focus = self
            .focus
            .max(0)
            .min((self.palette.len() as i32 - 1).max(0));
        self.set_color(self.color);
    }

    pub fn palette(&self) -> &[Color] {
        &self.palette
    }

    /// Silent. A colour that is in the palette also becomes the picked swatch.
    pub fn set_color(&mut self, color: Color) {
        self.color = Color::new(color.r, color.g, color.b, 1.0);
        // A grey has no hue of its own: it keeps the strip where it was.
        let mut hue = self.h;
        Self::to_hsv(self.color, &mut hue, &mut self.s, &mut self.v);
        if self.s > 0.001 && self.v > 0.001 {
            self.h = hue;
        }
        self.index = -1;
        for i in 0..self.palette.len() {
            if same(self.palette[i], self.color) {
                self.index = i as i32;
            }
        }
        if self.index >= 0 {
            self.focus = self.index;
        }
        self.shown_h.snap(self.h);
        self.placed = false;
    }

    pub fn color(&self) -> Color {
        self.color
    }

    pub fn hex(&self) -> String {
        Self::hex_of(self.color)
    }

    /// The picked swatch, or -1 when the colour is not one of the presets.
    pub fn index(&self) -> i32 {
        self.index
    }

    pub fn set_index(&mut self, index: i32) {
        if index < 0 || index >= self.palette.len() as i32 {
            return;
        }
        self.set_color(self.palette[index as usize]);
        self.index = index;
        self.focus = index;
    }

    pub fn hue(&self) -> f32 {
        self.h
    }

    pub fn saturation(&self) -> f32 {
        self.s
    }

    pub fn value(&self) -> f32 {
        self.v
    }

    /// hsv: 0 while the field is active, 1 for the hue strip.
    pub fn zone(&self) -> i32 {
        self.zone
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn preferred_height(&self) -> f32 {
        let top = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        if self.style.kind == ColorPickerKind::Hsv {
            return top + self.style.sv_height + self.style.hue_gap + self.style.hue_height;
        }
        let at = self.layout();
        let count = self.palette.len() as i32;
        let rows = (count + at.cols - 1) / at.cols.max(1);
        top + rows as f32 * at.cell + (rows - 1).max(0) as f32 * self.style.swatch_gap
    }

    /// The swatch under the focus ring.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32) {
        self.focus = index.max(0).min((self.palette.len() as i32 - 1).max(0));
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// A screen that makes the player "enter" the picker before the D-pad
    /// edits it says so here: while not engaged the ring surrounds the whole
    /// picker instead of one swatch or zone.
    pub fn set_engaged(&mut self, engaged: bool) {
        self.engaged = engaged;
    }

    /// The edge the last handle() left through (style.exits), or none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let event = if self.style.kind == ColorPickerKind::Hsv {
            self.handle_hsv(input, feedback)
        } else {
            self.handle_swatches(input, feedback)
        };
        if event != Event::None || self.exit != Direction::None {
            return event;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                self.center_x(),
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        if self.stick_live && self.style.kind == ColorPickerKind::Hsv {
            let move_ = self.style.stick_speed * dt;
            let before_s = self.s;
            let before_v = self.v;
            let before_h = self.h;
            let mut turn = self.stick_hue * move_ * 360.0;
            if self.zone == 0 {
                self.s = clamp01(self.s + self.stick_x * move_);
                self.v = clamp01(self.v - self.stick_y * move_);
            } else {
                turn += self.stick_x * move_ * 360.0;
            }
            if turn != 0.0 {
                self.h = wrap_degrees(self.h + turn);
                self.shown_h.target += turn;
            }
            if self.s != before_s || self.v != before_v || self.h != before_h {
                self.apply_hsv();
                self.stick_changed = true;
                self.travelled +=
                    (self.s - before_s).abs() + (self.v - before_v).abs() + turn.abs() / 360.0;
            }
        }
        self.stick_live = false;
        let at = self.layout();
        let mut target = at.area;
        if self.style.kind == ColorPickerKind::Swatches {
            let count = self.palette.len() as i32;
            let rows = (count + at.cols - 1) / at.cols.max(1);
            let pitch = at.cell + self.style.swatch_gap;
            target = Rect::new(
                at.area.x,
                at.area.y,
                at.cols as f32 * pitch - self.style.swatch_gap,
                rows as f32 * pitch - self.style.swatch_gap,
            );
            if self.engaged && count > 0 {
                target = self.swatch_rect(&at, self.focus);
            }
        } else if self.engaged {
            target = if self.zone == 1 { at.hue } else { at.sv };
        }
        self.highlight.target(target);
        let omega = self.style.base.omega().max(16.0) * 1.2;
        self.shown_s.target = self.s;
        self.shown_v.target = self.v;
        self.shown_color.target(self.color);
        {
            let mut i: usize = 0;
            while i < self.checks.len() {
                self.checks[i].target = if i as i32 == self.index { 1.0 } else { 0.0 };
                i += 1;
            }
        }
        if !self.placed {
            self.highlight.snap(target);
            self.shown_s.snap(self.s);
            self.shown_v.snap(self.v);
            self.shown_color.snap(self.color);
            for check in &mut self.checks {
                check.snap(check.target);
            }
            self.placed = true;
        }
        self.highlight.update(dt, &self.style.base);
        self.shown_s.update(dt, omega);
        self.shown_v.update(dt, omega);
        self.shown_h.update(dt, omega);
        self.shown_color.update(dt, omega);
        for check in &mut self.checks {
            check.update(dt, omega);
        }
        // The hue is kept unwrapped while it eases, so 350 to 10 goes the short
        // way round; pull both ends back before the numbers grow.
        if self.shown_h.target.abs() > 3600.0 {
            let shift = self.shown_h.target - wrap_degrees(self.shown_h.target);
            self.shown_h.target -= shift;
            self.shown_h.value -= shift;
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let resting = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        if !self.title.is_empty() {
            paint.label(
                &fit_label(&paint, &self.title, self.style.title_size, self.bounds.w),
                self.bounds.x,
                self.bounds.y + self.style.title_size * 0.82,
                self.style.title_size,
                quiet,
                Align::Left,
            );
        }
        let at = self.layout();
        let placed =
            |r: Rect| -> Rect { Rect::new(self.bounds.x + r.x, self.bounds.y + r.y, r.w, r.h) };
        let edge = edge_color(theme);
        let line = theme.border.max(1.5);
        let square = theme.corner != Corner::Round || theme.radius < 2.0;
        let active = self.active_amount.value;
        let pop = if self.style.base.reduced_motion {
            0.0
        } else {
            self.press.value
        };
        let glide = placed(self.highlight.rect(canvas.time));
        let mut ring_radius: f32 = 0.0;
        if self.style.kind == ColorPickerKind::Swatches {
            for i in 0..self.palette.len() {
                let r = placed(self.swatch_rect(&at, i as i32));
                let radius = if self.style.swatch_radius < 0.0 {
                    paint.control_radius(r)
                } else {
                    self.style.swatch_radius.min(r.w * 0.5)
                };
                ring_radius = radius;
                let pressed = i as i32 == self.focus && pop > 0.01;
                if pressed {
                    list.push_transform(1.0 - 0.1 * pop, r.cx(), r.cy(), 0.0, 0.0);
                }
                if self.style.swatch_radius < 0.0 {
                    paint.fill(r, radius, self.palette[i]);
                    paint.stroke(r, radius, line, edge);
                } else {
                    // A radius of the caller's own is a shape of the caller's
                    // own: round stays round in themes that cut or notch corners.
                    list.rounded_rect(r, radius, self.palette[i]);
                    list.bordered_rect(r, radius, edge.with_alpha(0.0), line, edge);
                }
                draw_check(list, r, self.checks[i].value, Painter::on(self.palette[i]));
                if pressed {
                    list.pop_transform();
                }
            }
            // Around the whole grid the ring is a panel's, around a swatch its own.
            if !self.engaged {
                ring_radius = theme.radius.min(12.0);
            }
        } else {
            let sv = placed(at.sv);
            let strip = placed(at.hue);
            let radius = if square { 0.0 } else { theme.radius.min(10.0) };
            ring_radius = radius;
            let hue = wrap_degrees(self.shown_h.value);
            let pure = Self::from_hsv(hue, 1.0, 1.0);
            let white = Self::from_hsv(0.0, 0.0, 1.0);
            let black = Self::from_hsv(0.0, 0.0, 0.0);
            // Saturation runs left to right from white to the pure hue; value is
            // a veil of black that thickens toward the bottom. Two gradients
            // give every colour of the hue exactly.
            // (A pixel-art frame has no corner dots: the colours stay inside it.)
            let notch = if theme.corner == Corner::Pixel {
                line
            } else {
                0.0
            };
            list.gradient_rect_h(sv.inset(notch), radius, white, pure);
            list.gradient_rect(sv.inset(notch), radius, black.with_alpha(0.0), black);
            paint.stroke(sv, radius, line, edge);
            // Hue is linear between the six primaries, so six gradients are the
            // whole wheel. Both ends are red: a rounded red base gives the strip
            // its caps and the gradients fill the straight part.
            let cap = radius.min(strip.h * 0.5).max(notch);
            list.rounded_rect(
                strip.inset(notch),
                if notch > 0.0 { 0.0 } else { cap },
                Self::from_hsv(0.0, 1.0, 1.0),
            );
            let run = strip.w - 2.0 * cap;
            for i in 0_i32..6 {
                let x0 = strip.x + cap + run * i as f32 / 6.0;
                // Half a pixel of overlap hides the seams between the pieces.
                list.gradient_rect_h(
                    Rect::new(
                        x0,
                        strip.y + notch,
                        run / 6.0 + (if i < 5 { 0.5 } else { 0.0 }),
                        strip.h - 2.0 * notch,
                    ),
                    0.0,
                    Self::from_hsv(60.0 * i as f32, 1.0, 1.0),
                    Self::from_hsv(60.0 * (i + 1) as f32, 1.0, 1.0),
                );
            }
            paint.stroke(strip, cap, line, edge);
            // ---- the markers: the one whose zone is active is the larger ----
            let in_field = if self.engaged && self.zone == 0 {
                active
            } else {
                0.0
            };
            let in_strip = if self.engaged && self.zone == 1 {
                active
            } else {
                0.0
            };
            let shown = Self::from_hsv(hue, self.shown_s.value, self.shown_v.value);
            let rim = Painter::on(shown);
            let size = self.style.cursor_size * (1.0 + 0.3 * in_field - 0.1 * pop);
            let half = size * 0.5;
            let mx = (sv.x + sv.w * clamp01(self.shown_s.value))
                .max(sv.x + half)
                .min(sv.x + sv.w - half);
            let my = (sv.y + sv.h * (1.0 - clamp01(self.shown_v.value)))
                .max(sv.y + half)
                .min(sv.y + sv.h - half);
            list.shadow(
                Rect::new(mx - half, my - half + 2.0, size, size),
                if square { 0.0 } else { half },
                6.0,
                black.with_alpha(0.35),
            );
            if square {
                list.rounded_rect(Rect::new(mx - half, my - half, size, size), 0.0, rim);
                list.rounded_rect(
                    Rect::new(mx - half + 3.0, my - half + 3.0, size - 6.0, size - 6.0),
                    0.0,
                    shown,
                );
            } else {
                list.circle(mx, my, half, rim);
                list.circle(mx, my, half - 3.0, shown);
            }
            let grip = 14.0 + 4.0 * in_strip;
            let reach = 4.0 + 2.0 * in_strip;
            let hx = strip.x + cap + run * hue / 360.0;
            let thumb = Rect::new(
                hx - grip * 0.5,
                strip.y - reach,
                grip,
                strip.h + 2.0 * reach,
            );
            let thumb_radius = if square { 0.0 } else { grip * 0.5 };
            list.shadow(
                Rect::new(thumb.x, thumb.y + 2.0, thumb.w, thumb.h),
                thumb_radius,
                6.0,
                black.with_alpha(0.35),
            );
            list.rounded_rect(thumb, thumb_radius, Painter::on(pure));
            list.rounded_rect(thumb.inset(3.0), (thumb_radius - 3.0).max(0.0), pure);
            if !self.engaged {
                ring_radius = theme.radius.min(12.0);
            }
        }
        if self.style.focus_ring {
            paint.focus_ring(glide, ring_radius.min(glide.w.min(glide.h) * 0.5), active);
        }
        // ---- the preview ----
        if at.preview.w > 0.0 {
            let column = placed(at.preview);
            let lines = if self.style.hex {
                self.style.hex_size * 1.5 + 20.0 * 1.4
            } else {
                0.0
            };
            let box_ = Rect::new(
                column.x,
                column.y,
                column.w,
                (column.h - lines - 6.0).max(24.0),
            );
            let radius = theme.radius_card.min(box_.w.min(box_.h) * 0.3);
            paint.fill(box_, radius, self.shown_color.value(1.0));
            paint.stroke(box_, radius, line, edge);
            if self.style.hex {
                let first = box_.y + box_.h + 6.0 + self.style.hex_size;
                paint.label(
                    &fit_label(&paint, &self.hex(), self.style.hex_size, column.w),
                    column.x,
                    first,
                    self.style.hex_size,
                    resting,
                    Align::Left,
                );
                let mut text;
                if self.style.kind == ColorPickerKind::Hsv {
                    let h = self.h.round() as i64 as i32 % 360;
                    let s = (self.s * 100.0).round() as i64 as i32;
                    let v = (self.v * 100.0).round() as i64 as i32;
                    text = format!("H {} S {} V {}", h, s, v);
                    // Wide faces have no room for the letters: the numbers alone.
                    if paint.body_width(&text, 19.0) > column.w {
                        text = format!("{} {} {}", h, s, v);
                    }
                } else if self.index >= 0 {
                    text = format!("Preset {} of {}", self.index + 1, self.palette.len() as i32);
                    if paint.body_width(&text, 19.0) > column.w {
                        text = format!("{} of {}", self.index + 1, self.palette.len() as i32);
                    }
                } else {
                    text = String::from("Custom");
                }
                paint.body(
                    &fit_body(&paint, &text, 19.0, column.w),
                    column.x,
                    first + 19.0 * 1.4,
                    19.0,
                    quiet,
                    Align::Left,
                );
            }
        }
    }

    fn layout(&self) -> ColorPickerLayout {
        let mut out = ColorPickerLayout::default();
        let top = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        let mut area = Rect::new(0.0, top, self.bounds.w, (self.bounds.h - top).max(1.0));
        if self.style.preview && self.bounds.w > self.style.preview_width * 2.0 {
            area.w -= self.style.preview_width + self.style.preview_gap;
            out.preview = Rect::new(
                area.x + area.w + self.style.preview_gap,
                top,
                self.style.preview_width,
                area.h,
            );
        }
        out.area = area;
        let count = self.palette.len() as i32;
        out.cols = self.style.columns.max(1).min(count.max(1));
        let fit = (area.w - (out.cols - 1) as f32 * self.style.swatch_gap) / out.cols as f32;
        out.cell = if self.style.swatch_size > 0.0 {
            self.style.swatch_size.min(fit)
        } else {
            fit
        };
        let strip = self.style.hue_height.min(area.h * 0.4);
        out.sv = Rect::new(
            area.x,
            area.y,
            area.w,
            (area.h - strip - self.style.hue_gap).max(1.0),
        );
        out.hue = Rect::new(area.x, area.y + area.h - strip, area.w, strip);
        out
    }

    fn swatch_rect(&self, at: &ColorPickerLayout, index: i32) -> Rect {
        let pitch = at.cell + self.style.swatch_gap;
        Rect::new(
            at.area.x + (index % at.cols) as f32 * pitch,
            at.area.y + (index / at.cols) as f32 * pitch,
            at.cell,
            at.cell,
        )
    }

    fn handle_swatches(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let count = self.palette.len() as i32;
        let at = self.layout();
        if input.nav != Direction::None {
            let d = input.nav;
            let mut next: i32 = -1;
            if count > 0 {
                let col = self.focus % at.cols;
                if d == Direction::Left && col > 0 {
                    next = self.focus - 1;
                } else if d == Direction::Right && col < at.cols - 1 && self.focus + 1 < count {
                    next = self.focus + 1;
                } else if d == Direction::Up && self.focus - at.cols >= 0 {
                    next = self.focus - at.cols;
                } else if d == Direction::Down && self.focus + at.cols < count {
                    next = self.focus + at.cols;
                }
            }
            let x = if count > 0 {
                self.bounds.x + self.swatch_rect(&at, self.focus).cx()
            } else {
                self.bounds.cx()
            };
            if next < 0 {
                if self.style.exits.allows(d) {
                    self.exit = d;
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
            if self.style.select_on_move {
                return self.pick(self.focus, feedback);
            }
            let along = if count > 1 {
                self.focus as f32 / (count - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.bounds.x + self.swatch_rect(&at, self.focus).cx(),
                if self.style.pitch_by_value {
                    lerp(0.95, 1.1, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) && count > 0 {
            if self.index == self.focus {
                if !self.style.base.reduced_motion {
                    self.press.trigger(0.6);
                }
                return Event::None;
            }
            return self.pick(self.focus, feedback);
        }
        Event::None
    }

    fn handle_hsv(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.center_x();
        self.stick_x = input.stick_x;
        self.stick_y = input.stick_y;
        self.stick_hue = input.stick2_x;
        self.stick_live = true;
        // What the sticks did since the last frame is reported now: update() has
        // the time step, handle() has the feedback.
        let mut event = Event::None;
        if self.stick_changed {
            self.stick_changed = false;
            event = Event::Changed;
            if self.travelled >= 0.05 {
                self.travelled = 0.0;
                let pitch = if self.zone == 1 {
                    0.9 + 0.3 * self.h / 360.0
                } else {
                    0.9 + 0.3 * self.v
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.tick,
                    x,
                    if self.style.pitch_by_value {
                        pitch
                    } else {
                        1.0
                    },
                    0.7,
                );
            }
        }
        // A step that came from the stick is the same tilt that already moves
        // the marker smoothly.
        if input.nav != Direction::None && !input.nav_from_stick {
            let d = input.nav;
            self.held = if input.nav_repeat { self.held + 1 } else { 0 };
            let stride = if self.style.fast_after > 0 && self.held >= self.style.fast_after {
                self.style.fast_factor.max(1) as f32
            } else {
                1.0
            };
            let sideways = d == Direction::Left || d == Direction::Right;
            let sign = if d == Direction::Right || d == Direction::Up {
                1.0
            } else {
                -1.0
            };
            if self.zone == 1 {
                if sideways {
                    let turn = sign * self.style.hue_step * stride;
                    self.h = wrap_degrees(self.h + turn);
                    self.shown_h.target += turn;
                    self.apply_hsv();
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.step,
                        x,
                        if self.style.pitch_by_value {
                            0.9 + 0.3 * self.h / 360.0
                        } else {
                            1.0
                        },
                        1.0,
                    );
                    return Event::Changed;
                }
                if d == Direction::Up {
                    self.zone = 0;
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.move_,
                        x,
                        1.04,
                        1.0,
                    );
                    return Event::Moved;
                }
            } else {
                let channel = if sideways { &mut self.s } else { &mut self.v };
                let next = clamp01(*channel + sign * self.style.sv_step * stride);
                if next != *channel {
                    *channel = next;
                    self.apply_hsv();
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.step,
                        x,
                        if self.style.pitch_by_value {
                            0.9 + 0.3 * (self.s + self.v) * 0.5
                        } else {
                            1.0
                        },
                        1.0,
                    );
                    return Event::Changed;
                }
                // The strip lies under the field: down from the bottom reaches it.
                if d == Direction::Down && !input.nav_repeat {
                    self.zone = 1;
                    play_cue(
                        feedback,
                        &self.style.base,
                        self.style.base.sounds.move_,
                        x,
                        0.96,
                        1.0,
                    );
                    return Event::Moved;
                }
            }
            if self.style.exits.allows(d) {
                self.exit = d;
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
        if input.is_pressed(Action::Confirm) {
            self.zone = 1 - self.zone;
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                if self.zone == 1 { 0.96 } else { 1.04 },
                1.0,
            );
            return Event::Moved;
        }
        event
    }

    fn pick(&mut self, index: i32, feedback: &mut Feedback) -> Event {
        let count = self.palette.len() as i32;
        let at = self.layout();
        // set_color asks for a snap, which is right for a colour loaded from
        // storage; a pick must ease from where things are.
        let was_placed = self.placed;
        self.set_index(index);
        self.placed = was_placed;
        self.press.trigger(1.0);
        let along = if count > 1 {
            index as f32 / (count - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            self.bounds.x + self.swatch_rect(&at, index).cx(),
            if self.style.pitch_by_value {
                lerp(0.92, 1.14, along)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    fn apply_hsv(&mut self) {
        self.color = Self::from_hsv(self.h, self.s, self.v);
        self.index = -1;
        for i in 0..self.palette.len() {
            if same(self.palette[i], self.color) {
                self.index = i as i32;
            }
        }
    }

    fn center_x(&self) -> f32 {
        let at = self.layout();
        self.bounds.x + at.area.cx()
    }
}

/// The presets a picker starts with: content, like the options of a list.
static PALETTE: [u32; 18] = [
    0xe5484d, 0xff7a59, 0xf5a524, 0xf2d024, 0x8ccf3f, 0x30a46c, 0x12a594, 0x22b8cf, 0x3e9eff,
    0x4263eb, 0x6e56cf, 0xab4aba, 0xe64980, 0xa5673f, 0xffffff, 0xb5bac4, 0x5c6370, 0x16181d,
];
fn wrap_degrees(mut h: f32) -> f32 {
    h %= 360.0;
    if h < 0.0 { h + 360.0 } else { h }
}

fn same(a: Color, b: Color) -> bool {
    (a.r - b.r).abs() < 0.002 && (a.g - b.g).abs() < 0.002 && (a.b - b.b).abs() < 0.002
}

/// The check mark of Painter::checkbox, on its own.
fn draw_check(list: &DrawList, r: Rect, value: f32, ink: Color) {
    if value <= 0.01 {
        return;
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
    let width = (s * 0.1).max(3.0);
    list.line(
        x0,
        y0,
        x0 + (x1 - x0) * first,
        y0 + (y1 - y0) * first,
        width,
        ink,
    );
    if second > 0.0 {
        list.line(
            x1,
            y1,
            x1 + (x2 - x1) * second,
            y1 + (y2 - y1) * second,
            width,
            ink,
        );
    }
}

/// The line that parts a colour from the surface it lies on. Some themes have
/// no outline colour at all; a white swatch on a white panel still needs one.
fn edge_color(theme: &Theme) -> Color {
    if theme.outline.a > 0.2 {
        theme.outline
    } else {
        theme.text_muted.with_alpha(0.4)
    }
}
