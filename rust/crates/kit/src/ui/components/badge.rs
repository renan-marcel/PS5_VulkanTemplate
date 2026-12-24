// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: Badge, Chip, Avatar and AvatarStack.
//!
//! Small things that sit on or beside other things: a count on a button, a
//! label with a dot, a person. They take no input; a change of value answers
//! with a small bounce so the eye catches it.

use crate::core::tween::{Bounce, Spring, clamp01, cubic_out};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle};
use crate::ui::components::progress::{Status, solid_surface, status_color, status_ink};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BadgeFill {
    /// the kind's colour, text in the colour that reads on it
    #[default]
    Solid,
    /// a wash of the kind's colour, bordered by it
    Tinted,
    /// the surface colour, bordered by the kind's colour
    Outline,
}

impl BadgeFill {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Solid, Self::Tinted, Self::Outline];
}

#[derive(Clone, Copy)]
pub struct BadgeStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: Status,
    pub fill: BadgeFill,
    /// no text: a dot of dot_size
    pub dot: bool,
    /// the pill
    pub height: f32,
    pub dot_size: f32,
    pub text_size: f32,
    /// left and right of the text
    pub padding: f32,
    /// above it the badge shows "99+"
    pub max_count: i32,
    /// a count of 0 hides the badge
    pub hide_zero: bool,
    /// where the pill sits in the bounds
    pub align: Align,
    /// a rim in the backing colour, to part it from what it overlaps
    pub cutout: f32,
    /// alpha 0: the surface, made opaque
    pub backing: Color,
    /// dot: a halo that breathes
    pub pulse: bool,
    /// how hard a change bounces; 0 for none
    pub pop: f32,
}

impl Default for BadgeStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: Status::Primary,
            fill: BadgeFill::Solid,
            dot: false,
            height: 30.0,
            dot_size: 14.0,
            text_size: 18.0,
            padding: 10.0,
            max_count: 99,
            hide_zero: true,
            align: Align::Center,
            cutout: 0.0,
            backing: Color::new(0.0, 0.0, 0.0, 0.0),
            pulse: false,
            pop: 1.0,
        }
    }
}

/// A count or a short word in a pill, or just a dot.
///
///   ui::Badge badge;
///   badge.style.kind = ui::Status::danger;
///   badge.set_bounds({x, y, 40, 30});
///   badge.set_count(3);   // pops
#[derive(Clone)]
pub struct Badge {
    pub style: BadgeStyle,
    bounds: Rect,
    count: i32,
    text: String,
    scale: Bounce,
    shown: Spring,
    started: bool,
    phase: f32,
}

impl Default for Badge {
    fn default() -> Self {
        Self {
            style: BadgeStyle::default(),
            bounds: Rect::new(0.0, 0.0, 40.0, 30.0),
            count: 0,
            text: String::new(),
            scale: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            shown: Spring::default(),
            started: false,
            phase: 0.0,
        }
    }
}

impl Badge {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_count(&mut self, mut count: i32) {
        count = count.max(0);
        if count == self.count {
            return;
        }
        self.count = count;
        if self.text.is_empty() {
            self.bump();
        }
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    /// A word instead of a number ("NEW"); an empty word returns to the count.
    pub fn set_text(&mut self, text: &str) {
        if text == self.text {
            return;
        }
        self.text = text.to_string();
        self.bump();
    }

    /// What the pill says right now.
    pub fn text(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }

        if self.count > self.style.max_count {
            format!("{}+", self.style.max_count)
        } else {
            format!("{}", self.count)
        }
    }

    pub fn visible(&self) -> bool {
        self.style.dot || !self.text.is_empty() || self.count > 0 || !self.style.hide_zero
    }

    /// The pill's width in this theme, for laying things out beside it.
    pub fn width(&self, paint: &Painter<'_>) -> f32 {
        if self.style.dot {
            return self.style.dot_size;
        }
        self.style
            .height
            .max(paint.label_width(&self.text(), self.style.text_size) + 2.0 * self.style.padding)
    }

    pub fn update(&mut self, dt: f32) {
        settle(&mut self.scale, dt, &self.style.base);
        self.shown.target = if self.visible() { 1.0 } else { 0.0 };
        // The first frame shows the badge as it is; only later changes animate.
        if !self.started {
            self.shown.snap(self.shown.target);
        }
        self.started = true;
        self.shown.update(dt, self.style.base.omega().max(16.0));
        self.phase = (self.phase + dt) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let shown = if self.started {
            clamp01(self.shown.value)
        } else if self.visible() {
            1.0
        } else {
            0.0
        };
        if shown <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let tone = status_color(theme, self.style.kind);
        let backing = if self.style.backing.a > 0.0 {
            self.style.backing
        } else {
            solid_surface(theme)
        };
        let neutral = self.style.kind == Status::Neutral;
        let w = self.width(&paint);
        let h = if self.style.dot {
            self.style.dot_size
        } else {
            self.style.height
        };
        let pill = Rect::new(
            aligned_x(self.bounds, w, self.style.align),
            self.bounds.cy() - h * 0.5,
            w,
            h,
        );
        // A dot is round wherever the theme has round corners at all.
        let round_dot = self.style.dot && theme.corner == Corner::Round && theme.radius >= 2.0;
        let radius = if theme.pill_chips || round_dot {
            h * 0.5
        } else {
            theme.radius.min(h * 0.5)
        };
        // It grows from nothing when it appears and bounces when its value changes.
        let scale = self.scale.value.max(0.0)
            * (if self.style.base.reduced_motion {
                1.0
            } else {
                0.5 + 0.5 * shown
            });
        list.push_opacity(shown);
        list.push_transform(scale, pill.cx(), pill.cy(), 0.0, 0.0);
        if self.style.dot && self.style.pulse && !self.style.base.reduced_motion {
            let t = self.phase / 1.6 - (self.phase / 1.6).floor();
            let reach = h * 0.5 * (1.0 + 1.3 * cubic_out(t));
            list.circle(
                pill.cx(),
                pill.cy(),
                reach,
                tone.with_alpha(0.45 * (1.0 - t)),
            );
        }
        if self.style.cutout > 0.0 {
            paint.fill(
                pill.inset(-self.style.cutout),
                radius + self.style.cutout,
                backing,
            );
        }
        if theme.style == SurfaceStyle::Glow && !neutral {
            list.glow(pill, radius, 10.0, tone.with_alpha(0.45));
        }
        let mut ink = theme.text;
        let line = theme.border.min(3.0);
        match self.style.fill {
            BadgeFill::Solid => {
                paint.fill(
                    pill,
                    radius,
                    if neutral { theme.surface_high } else { tone },
                );
                paint.stroke(pill, radius, line, theme.outline);
                ink = if neutral {
                    theme.text
                } else {
                    status_ink(theme, self.style.kind)
                };
            }
            BadgeFill::Tinted => {
                paint.fill(pill, radius, mix(backing, tone, 0.22));
                paint.stroke(pill, radius, line.max(1.5), tone);
            }
            BadgeFill::Outline => {
                paint.fill(pill, radius, backing);
                paint.stroke(pill, radius, line.max(2.0), tone);
            }
        }
        if !self.style.dot {
            paint.label(
                &self.text(),
                pill.cx(),
                pill.cy() + self.style.text_size * 0.35,
                self.style.text_size,
                ink,
                Align::Center,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn bump(&mut self) {
        pop(&mut self.scale, &self.style.base, self.style.pop);
    }
}

#[derive(Clone, Copy)]
pub struct ChipStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub height: f32,
    pub text_size: f32,
    /// left and right of the content
    pub padding: f32,
    /// a status dot before the label
    pub leading_dot: bool,
    /// ... in this colour
    pub dot: Status,
    /// a small "x" after the label
    pub removable: bool,
    /// where the chip sits in the bounds
    pub align: Align,
}

impl Default for ChipStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            height: 40.0,
            text_size: 19.0,
            padding: 16.0,
            leading_dot: false,
            dot: Status::Success,
            removable: false,
            align: Align::Left,
        }
    }
}

/// A label in a capsule: a tag, a filter, a state. It only displays; the
/// screen that owns it decides what selecting or removing means.
#[derive(Clone)]
pub struct Chip {
    pub style: ChipStyle,
    pub label: String,
    bounds: Rect,
    selected: Bounce,
    focus: Spring,
}

impl Default for Chip {
    fn default() -> Self {
        Self {
            style: ChipStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 120.0, 40.0),
            selected: Bounce::default(),
            focus: Spring::default(),
        }
    }
}

impl Chip {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_selected(&mut self, selected: bool, snap: bool) {
        self.selected.target = if selected { 1.0 } else { 0.0 };
        if snap {
            self.selected.snap(self.selected.target);
        }
    }

    pub fn selected(&self) -> bool {
        self.selected.target > 0.5
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focus.target = if focused { 1.0 } else { 0.0 };
    }

    pub fn width(&self, paint: &Painter<'_>) -> f32 {
        let mut width =
            paint.label_width(&self.label, self.style.text_size) + 2.0 * self.style.padding;
        if self.style.leading_dot {
            width += CHIP_DOT + CHIP_GAP;
        }
        if self.style.removable {
            width += CHIP_CROSS + CHIP_GAP + 2.0;
        }
        width
    }

    pub fn update(&mut self, dt: f32) {
        self.selected.update(
            dt,
            self.style.base.omega().min(60.0),
            self.style.base.damping(),
        );
        self.focus.update(dt, self.style.base.omega().max(18.0));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let selected = clamp01(self.selected.value);
        let w = self.width(&paint);
        let r = Rect::new(
            aligned_x(self.bounds, w, self.style.align),
            self.bounds.cy() - self.style.height * 0.5,
            w,
            self.style.height,
        );
        let radius = if theme.pill_chips {
            r.h * 0.5
        } else {
            paint.control_radius(r)
        };
        let strokes = stroke_only(theme);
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
        // Pills stay round whatever corner type the language uses, as the
        // painter's own chips do.
        if theme.pill_chips {
            list.rounded_rect(r, radius, body);
            if theme.border > 0.0 {
                list.bordered_rect(
                    r,
                    radius,
                    Color::new(0.0, 0.0, 0.0, 0.0),
                    theme.border,
                    edge,
                );
            }
        } else {
            paint.fill(r, radius, body);
            paint.stroke(r, radius, theme.border.min(3.0), edge);
        }
        let ink = if strokes {
            mix(theme.text_muted, theme.accent, selected)
        } else {
            mix(theme.text, Painter::on(theme.accent), selected)
        };
        let mut x = r.x + self.style.padding;
        if self.style.leading_dot {
            let dot = status_color(theme, self.style.dot);
            if theme.corner == Corner::Round && theme.radius >= 2.0 {
                list.circle(x + CHIP_DOT * 0.5, r.cy(), CHIP_DOT * 0.5, dot);
            } else {
                list.rounded_rect(
                    Rect::new(x, r.cy() - CHIP_DOT * 0.5, CHIP_DOT, CHIP_DOT),
                    0.0,
                    dot,
                );
            }
            x += CHIP_DOT + CHIP_GAP;
        }
        x += paint.label(
            &self.label,
            x,
            r.cy() + self.style.text_size * 0.35,
            self.style.text_size,
            ink,
            Align::Left,
        );
        if self.style.removable {
            // The cross is drawn, not typed: not every face has the glyph.
            let cx = x + CHIP_GAP + CHIP_CROSS * 0.5;
            let half = CHIP_CROSS * 0.5 - 1.0;
            let quiet = ink.with_alpha(0.7);
            list.line(
                cx - half,
                r.cy() - half,
                cx + half,
                r.cy() + half,
                2.2,
                quiet,
            );
            list.line(
                cx - half,
                r.cy() + half,
                cx + half,
                r.cy() - half,
                2.2,
                quiet,
            );
        }
        paint.focus_ring(r, radius, self.focus.value);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum AvatarShape {
    #[default]
    Circle,
    /// a square with the theme's corners
    Rounded,
}

impl AvatarShape {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Circle, Self::Rounded];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Presence {
    #[default]
    None,
    /// success
    Online,
    /// warning
    Away,
    /// danger
    Busy,
    /// a hollow dot
    Offline,
}

impl Presence {
    /// Every value, in order.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Online,
        Self::Away,
        Self::Busy,
        Self::Offline,
    ];
}

#[derive(Clone, Copy)]
pub struct AvatarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub shape: AvatarShape,
    /// 0: the smaller side of the bounds
    pub size: f32,
    /// initials, as a share of the size
    pub text_scale: f32,
    /// of the colour made from the name
    pub saturation: f32,
    pub brightness: f32,
    /// the presence dot, as a share of the size
    pub status_scale: f32,
    /// a rim in the backing colour around the avatar
    pub cutout: f32,
    /// alpha 0: the surface, made opaque
    pub backing: Color,
}

impl Default for AvatarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            shape: AvatarShape::Circle,
            size: 0.0,
            text_scale: 0.38,
            saturation: 0.55,
            brightness: 0.72,
            status_scale: 0.28,
            cutout: 0.0,
            backing: Color::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

/// A person: a picture, or initials on a colour that both come from the name,
/// so the same person looks the same everywhere.
#[derive(Clone)]
pub struct Avatar {
    pub style: AvatarStyle,
    bounds: Rect,
    name: String,
    initials: String,
    image: u32,
    uv: Rect,
    presence: Presence,
    dot: Bounce,
}

impl Default for Avatar {
    fn default() -> Self {
        Self {
            style: AvatarStyle::default(),
            bounds: Rect::new(0.0, 0.0, 64.0, 64.0),
            name: String::new(),
            initials: String::new(),
            image: 0,
            uv: CANVAS_UV,
            presence: Presence::None,
            dot: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        }
    }
}

impl Avatar {
    /// "Mara Voss" -> "MV"; one word gives one letter.
    pub fn initials_of(name: &str) -> String {
        // The first character of the first and of the last word, whole UTF-8
        // characters, ASCII letters in capitals.
        let letter = |at: usize| -> String {
            name[at..]
                .chars()
                .take(1)
                .map(|c| c.to_ascii_uppercase())
                .collect()
        };
        let mut first = usize::MAX;
        let mut last = usize::MAX;
        for i in 0..name.len() {
            if name.as_bytes()[i] != b' ' && (i == 0 || name.as_bytes()[i - 1] == b' ') {
                if first == usize::MAX {
                    first = i;
                } else {
                    last = i;
                }
            }
        }
        if first == usize::MAX {
            return "?".to_string();
        }
        let mut out = letter(first);
        if last != usize::MAX {
            out.push_str(&letter(last));
        }
        out
    }

    pub fn color_of(name: &str, saturation: f32, brightness: f32) -> Color {
        // FNV-1a: small, stable across platforms, and spreads similar names.
        let mut hash: u32 = 2166136261;
        for c in name.bytes() {
            hash ^= c as u32;
            hash = hash.wrapping_mul(16777619);
        }
        hsv((hash % 360) as f32, saturation, brightness)
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
        self.initials = Self::initials_of(name);
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn initials(&self) -> &str {
        &self.initials
    }

    /// texture 0 returns to the initials.
    pub fn set_image(&mut self, texture: u32, uv: Rect) {
        self.image = texture;
        self.uv = uv;
    }

    pub fn set_presence(&mut self, presence: Presence) {
        if presence == self.presence {
            return;
        }
        self.presence = presence;
        pop(&mut self.dot, &self.style.base, 1.0);
    }

    pub fn presence(&self) -> Presence {
        self.presence
    }

    pub fn update(&mut self, dt: f32) {
        settle(&mut self.dot, dt, &self.style.base);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let size = if self.style.size > 0.0 {
            self.style.size
        } else {
            self.bounds.w.min(self.bounds.h)
        };
        if size < 4.0 {
            return;
        }
        let r = Rect::new(
            self.bounds.cx() - size * 0.5,
            self.bounds.cy() - size * 0.5,
            size,
            size,
        );
        draw_avatar(
            canvas,
            &paint,
            &self.style,
            r,
            &self.initials,
            Self::color_of(&self.name, self.style.saturation, self.style.brightness),
            self.image,
            self.uv,
        );
        if self.presence == Presence::None {
            return;
        }
        // On a circle the dot sits on the rim at 45 degrees; on a square, in the
        // corner.
        let dot = (size * self.style.status_scale).max(10.0) * self.dot.value.max(0.0);
        let reach = if self.style.shape == AvatarShape::Circle {
            size * 0.5 * core::f32::consts::FRAC_1_SQRT_2
        } else {
            size * 0.5 - dot * 0.2
        };
        let cx = r.cx() + reach;
        let cy = r.cy() + reach;
        let backing = if self.style.backing.a > 0.0 {
            self.style.backing
        } else {
            solid_surface(theme)
        };
        let mut tone = theme.text_muted;
        if self.presence == Presence::Online {
            tone = theme.success;
        } else if self.presence == Presence::Away {
            tone = theme.warning;
        } else if self.presence == Presence::Busy {
            tone = theme.danger;
        }
        list.circle(cx, cy, dot * 0.5 + 3.0, backing);
        if self.presence == Presence::Offline {
            list.ring(cx, cy, dot * 0.5, (dot * 0.2).max(2.0), tone);
        } else {
            list.circle(cx, cy, dot * 0.5, tone);
        }
    }
}

#[derive(Clone)]
pub struct AvatarPerson {
    pub name: String,
    /// a texture, or 0 for initials
    pub image: u32,
    pub uv: Rect,
}

impl Default for AvatarPerson {
    fn default() -> Self {
        Self {
            name: String::new(),
            image: 0,
            uv: CANVAS_UV,
        }
    }
}

#[derive(Clone, Copy)]
pub struct AvatarStackStyle {
    /// What it shares with others.
    pub base: AvatarStyle,
    /// how much of each avatar the next one covers
    pub overlap: f32,
    /// the rest become "+N"
    pub max_shown: i32,
}

impl Default for AvatarStackStyle {
    fn default() -> Self {
        let mut this = Self {
            base: AvatarStyle::default(),
            overlap: 0.22,
            max_shown: 4,
        };
        // Smaller initials than a lone avatar: part of each one is covered.
        this.base.text_scale = 0.32;
        this.base.cutout = 3.0;
        this
    }
}

/// People in a row, overlapping, with the overflow counted.
#[derive(Clone)]
pub struct AvatarStack {
    pub style: AvatarStackStyle,
    bounds: Rect,
    people: Vec<AvatarPerson>,
    more: Bounce,
}

impl Default for AvatarStack {
    fn default() -> Self {
        Self {
            style: AvatarStackStyle::default(),
            bounds: Rect::new(0.0, 0.0, 240.0, 48.0),
            people: Vec::new(),
            more: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        }
    }
}

impl AvatarStack {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_people(&mut self, people: Vec<AvatarPerson>) {
        let before = self.hidden();
        self.people = people;
        if self.hidden() != before {
            pop(&mut self.more, &self.style.base.base, 1.0);
        }
    }

    pub fn people(&self) -> &[AvatarPerson] {
        &self.people
    }

    /// How many are behind the "+N".
    pub fn hidden(&self) -> i32 {
        (self.people.len() as i32 - self.style.max_shown.max(0)).max(0)
    }

    pub fn width(&self) -> f32 {
        let extra = self.hidden();
        let slots = self.people.len() as i32 - extra + (if extra > 0 { 1 } else { 0 });
        if slots <= 0 {
            return 0.0;
        }
        let size = self.diameter();
        size + size * (1.0 - self.style.overlap) * (slots - 1) as f32
    }

    pub fn update(&mut self, dt: f32) {
        settle(&mut self.more, dt, &self.style.base.base);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let size = self.diameter();
        if size < 4.0 || self.people.is_empty() {
            return;
        }
        let step = size * (1.0 - self.style.overlap);
        let extra = self.hidden();
        let shown = self.people.len() as i32 - extra;
        // Every avatar wears a rim in the backing colour, so each one reads as
        // cut out of its neighbour.
        let mut each = self.style.base;
        each.cutout = self.style.base.cutout.max(3.0);
        let mut x = self.bounds.x;
        let y = self.bounds.cy() - size * 0.5;
        for i in 0..shown {
            let person = &self.people[i as usize];
            draw_avatar(
                canvas,
                &paint,
                &each,
                Rect::new(x, y, size, size),
                &Avatar::initials_of(&person.name),
                Avatar::color_of(
                    &person.name,
                    self.style.base.saturation,
                    self.style.base.brightness,
                ),
                person.image,
                person.uv,
            );
            x += step;
        }
        if extra <= 0 {
            return;
        }
        let more = format!("+{}", extra.min(99));
        let r = Rect::new(x, y, size, size);
        let circle = self.style.base.shape == AvatarShape::Circle;
        let radius = if circle {
            size * 0.5
        } else {
            theme.radius_card.min(size * 0.28)
        };
        let backing = if self.style.base.backing.a > 0.0 {
            self.style.base.backing
        } else {
            solid_surface(theme)
        };
        list.push_transform(self.more.value.max(0.0), r.cx(), r.cy(), 0.0, 0.0);
        if circle {
            list.circle(r.cx(), r.cy(), radius + each.cutout, backing);
            list.circle(r.cx(), r.cy(), radius, theme.surface_high);
            list.ring(
                r.cx(),
                r.cy(),
                radius,
                theme.border.clamp(1.5, 3.0),
                theme.text_muted.with_alpha(0.5),
            );
        } else {
            paint.fill(r.inset(-each.cutout), radius + each.cutout, backing);
            paint.fill(r, radius, theme.surface_high);
            paint.stroke(
                r,
                radius,
                theme.border.clamp(1.5, 3.0),
                theme.text_muted.with_alpha(0.5),
            );
        }
        let text = size * 0.34;
        paint.label(
            &more,
            r.cx(),
            r.cy() + text * 0.35,
            text,
            theme.text,
            Align::Center,
        );
        list.pop_transform();
    }

    fn diameter(&self) -> f32 {
        if self.style.base.size > 0.0 {
            self.style.base.size
        } else {
            self.bounds.h
        }
    }
}

const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
fn stroke_only(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Outline || theme.style == SurfaceStyle::Glow
}

/// A pop: the value is thrown above 1 and springs back, ringing a little.
/// With reduced motion nothing moves, so nothing is thrown.
fn pop(scale: &mut Bounce, style: &ComponentStyle, strength: f32) {
    if style.reduced_motion || strength <= 0.0 {
        return;
    }
    scale.value = 1.0 + 0.3 * strength;
    scale.velocity = 0.0;
}

fn settle(scale: &mut Bounce, dt: f32, style: &ComponentStyle) {
    scale.update(
        dt,
        style.omega().clamp(14.0, 40.0),
        if style.reduced_motion {
            1.0
        } else {
            style.theme.damping.min(0.5)
        },
    );
}

fn aligned_x(bounds: Rect, width: f32, align: Align) -> f32 {
    if align == Align::Left {
        return bounds.x;
    }
    if align == Align::Right {
        return bounds.x + bounds.w - width;
    }
    bounds.cx() - width * 0.5
}

fn hsv(hue: f32, saturation: f32, value: f32) -> Color {
    let h = hue / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = value - c;
    let mut r: f32 = 0.0;
    let mut g: f32 = 0.0;
    let mut b: f32 = 0.0;
    match h as i32 % 6 {
        0 => {
            r = c;
            g = x;
        }
        1 => {
            r = x;
            g = c;
        }
        2 => {
            g = c;
            b = x;
        }
        3 => {
            g = x;
            b = c;
        }
        4 => {
            r = x;
            b = c;
        }
        _ => {
            r = c;
            b = x;
        }
    }
    Color::new(r + m, g + m, b + m, 1.0)
}

/// One avatar, shared by Avatar and AvatarStack.
fn draw_avatar(
    canvas: &Canvas<'_>,
    paint: &Painter<'_>,
    style: &AvatarStyle,
    r: Rect,
    initials: &str,
    color: Color,
    image: u32,
    uv: Rect,
) {
    let theme = &style.base.theme;
    let list = canvas.list;
    let circle = style.shape == AvatarShape::Circle;
    let radius = if circle {
        r.w * 0.5
    } else {
        theme.radius_card.min(r.w * 0.28)
    };
    let backing = if style.backing.a > 0.0 {
        style.backing
    } else {
        solid_surface(theme)
    };
    if style.cutout > 0.0 {
        let rim = r.inset(-style.cutout);
        if circle {
            list.circle(rim.cx(), rim.cy(), rim.w * 0.5, backing);
        } else {
            paint.fill(rim, radius + style.cutout, backing);
        }
    }
    if image != 0 {
        list.image(image, r, uv, WHITE, radius);
    } else {
        if circle {
            list.circle(r.cx(), r.cy(), radius, color);
        } else {
            paint.fill(r, radius, color);
        }
        let size = r.w * style.text_scale;
        paint.label(
            initials,
            r.cx(),
            r.cy() + size * 0.35,
            size,
            Painter::on(color),
            Align::Center,
        );
    }
    let line = theme.border.min(3.0);
    if line > 0.0 && theme.outline.a > 0.0 {
        if circle {
            list.ring(r.cx(), r.cy(), radius, line, theme.outline);
        } else {
            paint.stroke(r, radius, line, theme.outline);
        }
    }
}

const CHIP_DOT: f32 = 10.0;
const CHIP_CROSS: f32 = 10.0;
const CHIP_GAP: f32 = 9.0;
