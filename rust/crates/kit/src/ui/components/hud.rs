// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: HUD pieces that sit over gameplay.
//!
//! A HUD is read in a glance while the picture behind it changes every frame,
//! so its pieces cannot count on the page colour of a theme. Each one carries
//! its own backing (HudBacking): a soft dark under-glow with light ink, or a
//! plate in the theme's surface with the theme's ink. Marks, fills and shapes
//! still come from the theme, so a HUD belongs to the menus around it.
//!
//! HUD pieces take no input: there is no handle(). The game sets their values
//! and they animate the change (a ghost of lost health, a tick that draws
//! itself, a heading that turns the short way round).

use crate::audio::cues::Cue;
use crate::core::tween::{Spring, clamp01, cubic_out, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_body, fit_label, play_cue};
use crate::ui::components::overlay::draw_overlay_panel;
use crate::ui::components::progress::{Status, solid_surface, status_color};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, breathe, shake};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum HudBacking {
    /// nothing behind the piece: text keeps a shadow
    #[default]
    None,
    /// a soft dark light under the piece; ink is light whatever the theme
    Glow,
    /// a panel in the theme's surface; ink is the theme's text colour
    Plate,
}

impl HudBacking {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::None, Self::Glow, Self::Plate];
}

/// What every HUD piece shares.
#[derive(Clone, Copy)]
pub struct HudStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub backing: HudBacking,
    /// how far the under-glow reaches past the piece
    pub glow_spread: f32,
    /// The under-glow, bare tracks and text shadows (glow and none).
    pub shade: Color,
    /// Text and marks over the game; alpha 0: near white (plates use the theme's text).
    pub ink: Color,
    /// between a plate's edge and the piece
    pub plate_padding: f32,
    /// plates show the blurred game when canvas.glass is set
    pub frosted: bool,
    /// glow and none: a dark copy under every text
    pub text_shadow: bool,
}

impl Default for HudStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            backing: HudBacking::Glow,
            glow_spread: 34.0,
            shade: Color::rgb(0x05080d, 0.62),
            ink: Color::new(0.0, 0.0, 0.0, 0.0),
            plate_padding: 16.0,
            frosted: true,
            text_shadow: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum HealthKind {
    #[default]
    Continuous,
    /// style.segments cells; the last lit one fills partly
    Segmented,
}

impl HealthKind {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Continuous, Self::Segmented];
}

#[derive(Clone, Copy)]
pub struct HealthBarStyle {
    /// What it shares with others.
    pub base: HudStyle,
    pub kind: HealthKind,
    pub segments: i32,
    pub segment_gap: f32,
    /// the bar sits at the bottom of the bounds
    pub bar_height: f32,
    pub title_size: f32,
    pub value_size: f32,
    /// "72 / 100" at the right of the title line
    pub show_value: bool,
    /// the fill
    pub status: Status,
    /// ... at or under `low`
    pub low_status: Status,
    /// the shield strip
    pub shield_status: Status,
    /// share of the maximum that counts as low health
    pub low: f32,
    /// a low bar breathes and glows
    pub low_pulse: bool,
    /// the part just lost stays for a moment, then drains
    pub ghost: bool,
    /// seconds before it starts to drain
    pub ghost_delay: f32,
    /// how fast it drains, as a share of the theme's speed
    pub ghost_rate: f32,
    /// the shield strip, as a share of the bar's height
    pub shield_height: f32,
    /// pixels the bar jolts on a hit; 0 for none
    pub shake: f32,
}

impl Default for HealthBarStyle {
    fn default() -> Self {
        Self {
            base: HudStyle::default(),
            kind: HealthKind::Continuous,
            segments: 10,
            segment_gap: 4.0,
            bar_height: 22.0,
            title_size: 18.0,
            value_size: 22.0,
            show_value: true,
            status: Status::Success,
            low_status: Status::Danger,
            shield_status: Status::Primary,
            low: 0.25,
            low_pulse: true,
            ghost: true,
            ghost_delay: 0.45,
            ghost_rate: 0.3,
            shield_height: 0.38,
            shake: 8.0,
        }
    }
}

/// Health that shows how hard a hit was: the fill drops at once and a pale
/// ghost of the lost part drains after it.
///
///   ui::HealthBar health;
///   health.style.theme = theme;
///   health.title = "Warden";
///   health.set_bounds({96, 64, 420, 56});
///   health.set_value(72);          // from 100: the ghost shows the 28 lost
#[derive(Clone)]
pub struct HealthBar {
    pub style: HealthBarStyle,
    /// above the bar; empty for none
    pub title: String,
    bounds: Rect,
    max: f32,
    value: f32,
    shield_value: f32,
    ghost_hold: f32,
    fill: Spring,
    ghost: Spring,
    shield: Spring,
    /// 0 healthy .. 1 low: the fill's colour eases between the two
    danger: Spring,
    hit: Pulse,
    heal: Pulse,
}

impl Default for HealthBar {
    fn default() -> Self {
        Self {
            style: HealthBarStyle::default(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 420.0, 56.0),
            max: 100.0,
            value: 100.0,
            shield_value: 0.0,
            ghost_hold: 0.0,
            fill: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            ghost: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            shield: Spring::default(),
            danger: Spring::default(),
            hit: Pulse::default(),
            heal: Pulse::default(),
        }
    }
}

impl HealthBar {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_max(&mut self, max_: f32) {
        self.max = max_.max(1.0);
        self.value = self.value.max(0.0).min(self.max);
        self.shield_value = self.shield_value.max(0.0).min(self.max);
    }

    pub fn max(&self) -> f32 {
        self.max
    }

    /// snap shows the value at once: no ghost, no flash (use it at start-up).
    pub fn set_value(&mut self, mut value: f32, snap: bool) {
        value = value.max(0.0).min(self.max);
        let share = value / self.max;
        if snap {
            self.value = value;
            self.fill.snap(share);
            self.ghost.snap(share);
            self.danger.snap(if self.low() { 1.0 } else { 0.0 });
            self.ghost_hold = 0.0;
            self.hit.value = 0.0;
            self.heal.value = 0.0;
            return;
        }
        if value < self.value {
            // A harder hit jolts harder; the ghost waits again from the new blow.
            self.hit
                .trigger((0.35 + 3.0 * (self.value - value) / self.max).min(1.0));
            self.ghost_hold = self.style.ghost_delay;
        } else if value > self.value {
            self.heal.trigger(1.0);
        }
        self.value = value;
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn set_shield(&mut self, shield: f32, snap: bool) {
        self.shield_value = shield.max(0.0).min(self.max);
        if snap {
            self.shield.snap(self.shield_value / self.max);
        }
    }

    pub fn shield(&self) -> f32 {
        self.shield_value
    }

    pub fn low(&self) -> bool {
        self.value <= self.max * self.style.low
    }

    /// What is drawn right now, as shares of the maximum.
    pub fn shown(&self) -> f32 {
        self.fill.value
    }

    pub fn ghost(&self) -> f32 {
        self.ghost.value
    }

    pub fn update(&mut self, dt: f32) {
        let share = self.value / self.max;
        self.fill.target = share;
        // Losing health is immediate (the ghost tells the story); gaining it grows.
        self.fill.update(
            dt,
            if self.fill.value > share {
                46.0
            } else {
                self.style.base.base.omega().max(9.0)
            },
        );
        if self.ghost_hold > 0.0 {
            self.ghost_hold -= dt;
        } else {
            self.ghost.target = share;
            self.ghost.update(
                dt,
                (self.style.base.base.omega() * self.style.ghost_rate).max(3.0),
            );
        }
        if !self.style.ghost || self.ghost.value < self.fill.value {
            self.ghost.snap(self.fill.value);
        }
        self.shield.target = self.shield_value / self.max;
        self.shield
            .update(dt, self.style.base.base.omega().max(9.0));
        self.danger.target = if self.low() { 1.0 } else { 0.0 };
        self.danger.update(dt, 10.0);
        self.hit.update(dt, 7.0);
        self.heal.update(dt, 3.5);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.base.reduced_motion;
        draw_backing(canvas, &self.style.base, self.bounds);
        let jolt = if calm {
            0.0
        } else {
            shake(self.hit.value, canvas.time, self.style.shake, 11.0)
        };
        list.push_transform(1.0, 0.0, 0.0, jolt, 0.0);
        let ink = ink_of(&self.style.base);
        let quiet = quiet_of(&self.style.base);
        let height = self.style.bar_height.min(self.bounds.h);
        let bar = Rect::new(
            self.bounds.x,
            self.bounds.y + self.bounds.h - height,
            self.bounds.w,
            height,
        );
        let danger = clamp01(self.danger.value);
        let low_color = status_color(theme, self.style.low_status);
        let base = mix(
            tone(theme, &self.style.base, self.style.status),
            low_color,
            danger,
        );
        // ---- the line above the bar ----
        let baseline = bar.y - 11.0;
        let mut value_room: f32 = 0.0;
        if self.style.show_value && baseline - self.style.value_size * 0.7 >= self.bounds.y - 1.0 {
            let mut text = format!(" / {}", (self.max + 0.5) as i32);
            let small = self.style.value_size * 0.8;
            let of = tabular_width(&paint, Face::Label, &text, small);
            hud_tabular(
                &paint,
                &self.style.base,
                Face::Label,
                &text,
                bar.x + bar.w - of,
                baseline,
                small,
                quiet,
                0,
            );
            text = format!("{}", (self.value + 0.5) as i32);
            let now = tabular_width(&paint, Face::Label, &text, self.style.value_size);
            hud_tabular(
                &paint,
                &self.style.base,
                Face::Label,
                &text,
                bar.x + bar.w - of - now,
                baseline,
                self.style.value_size,
                mix(
                    ink,
                    if plated(&self.style.base) {
                        low_color
                    } else {
                        ink
                    },
                    danger,
                ),
                0,
            );
            value_room = of + now + 16.0;
        }
        if !self.title.is_empty() && baseline - self.style.title_size * 0.7 >= self.bounds.y - 1.0 {
            hud_text(
                &paint,
                &self.style.base,
                Face::Label,
                &fit_label(
                    &paint,
                    &self.title,
                    self.style.title_size,
                    (bar.w - value_room).max(40.0),
                ),
                bar.x,
                baseline,
                self.style.title_size,
                quiet,
                Align::Left,
            );
        }
        // ---- the bar ----
        let fill = clamp01(self.fill.value);
        let ghost = clamp01(self.ghost.value);
        let shield = clamp01(self.shield.value);
        let breath = danger
            * (if self.style.low_pulse {
                if calm { 0.5 } else { breathe(canvas.time, 0.7) }
            } else {
                0.0
            });
        let body = mix(base, WHITE, 0.3 * breath + 0.45 * self.heal.value);
        let pale = mix(base, WHITE, 0.66);
        let guard = legible(
            &self.style.base,
            status_color(theme, self.style.shield_status),
        );
        let inset = track_inset(&self.style.base);
        if self.style.kind == HealthKind::Segmented {
            let count = self.style.segments.max(1);
            let n = count as f32;
            let width = (bar.w - self.style.segment_gap * (n - 1.0)) / n;
            for i in 0..count {
                let at = i as f32;
                let cell = Rect::new(
                    bar.x + at * (width + self.style.segment_gap),
                    bar.y,
                    width,
                    bar.h,
                );
                let radius = corner_for(theme, cell, 6.0);
                let lit = clamp01(fill * n - at);
                if breath > 0.01 && lit > 0.0 {
                    paint.halo(cell, radius, 12.0, low_color.with_alpha(0.42 * breath));
                }
                draw_track(&paint, &self.style.base, cell, radius);
                let in_ = cell.inset(inset);
                let inner = (radius - inset).max(0.0);
                let lost = clamp01(ghost * n - at);
                if lost > lit + 0.01 {
                    fill_share(&paint, in_, inner, lost, pale);
                }
                fill_share(&paint, in_, inner, lit, body);
                let held = clamp01(shield * n - at);
                fill_share(
                    &paint,
                    Rect::new(
                        in_.x,
                        in_.y,
                        in_.w,
                        (in_.h * self.style.shield_height).max(3.0),
                    ),
                    inner,
                    held,
                    guard,
                );
            }
        } else {
            let radius = corner_for(theme, bar, bar.h * 0.5);
            if breath > 0.01 {
                paint.halo(bar, radius, 16.0, low_color.with_alpha(0.45 * breath));
            }
            draw_track(&paint, &self.style.base, bar, radius);
            let in_ = bar.inset(inset);
            let inner = (radius - inset).max(0.0);
            if ghost > fill + 0.002 {
                fill_share(&paint, in_, inner, ghost, pale);
            }
            fill_share(&paint, in_, inner, fill, body);
            fill_share(
                &paint,
                Rect::new(
                    in_.x,
                    in_.y,
                    in_.w,
                    (in_.h * self.style.shield_height).max(3.0),
                ),
                inner,
                shield,
                guard,
            );
            // Quarter marks: a hit is judged against them.
            for i in 1_i32..4 {
                list.rounded_rect(
                    Rect::new(in_.x + in_.w * 0.25 * i as f32 - 1.0, in_.y, 2.0, in_.h),
                    0.0,
                    deep_shade(&self.style.base).with_alpha(0.4),
                );
            }
        }
        if self.hit.value > 0.02 {
            paint.stroke(
                bar.inset(-3.0),
                corner_for(theme, bar, bar.h * 0.5) + 3.0,
                2.0,
                mix(low_color, WHITE, 0.5).with_alpha(self.hit.value),
            );
        }
        list.pop_transform();
    }
}

#[derive(Clone)]
pub struct AmmoStyle {
    /// What it shares with others.
    pub base: HudStyle,
    /// the rounds in the magazine
    pub digits_size: f32,
    /// "/ 120"
    pub reserve_size: f32,
    pub label_size: f32,
    /// a small word above the reserve ("9 MM"); empty for none
    pub label: String,
    /// which side of the bounds the block hugs
    pub align: Align,
    /// the count is padded to this many cells
    pub min_digits: i32,
    /// share of the capacity at or under which it warns
    pub low: f32,
    /// a ring: magazine level, and the reload as it runs
    pub ring: bool,
    pub ring_size: f32,
    pub ring_thickness: f32,
    /// one small bar per round under the digits
    pub pips: bool,
    pub pip_height: f32,
}

impl Default for AmmoStyle {
    fn default() -> Self {
        Self {
            base: HudStyle::default(),
            digits_size: 60.0,
            reserve_size: 26.0,
            label_size: 16.0,
            label: String::new(),
            align: Align::Right,
            min_digits: 2,
            low: 0.25,
            ring: true,
            ring_size: 64.0,
            ring_thickness: 7.0,
            pips: false,
            pip_height: 10.0,
        }
    }
}

/// Rounds in the magazine over rounds in reserve, in fixed-width cells so the
/// number never jitters while it counts down.
///
///   ui::AmmoCounter ammo;
///   ammo.set_capacity(30);
///   ammo.set_bounds({1500, 900, 320, 80});
///   ammo.set_ammo(29, 120);        // one fired: the digits kick
///   ammo.set_reload(0.4f);         // while reloading; negative when done
#[derive(Clone)]
pub struct AmmoCounter {
    pub style: AmmoStyle,
    bounds: Rect,
    capacity: i32,
    current: i32,
    reserve: i32,
    reload: f32,
    level: Spring,
    reloading: Spring,
    kick: Pulse,
}

impl Default for AmmoCounter {
    fn default() -> Self {
        Self {
            style: AmmoStyle::default(),
            bounds: Rect::new(0.0, 0.0, 320.0, 80.0),
            capacity: 30,
            current: 30,
            reserve: 0,
            reload: -1.0,
            level: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            reloading: Spring::default(),
            kick: Pulse::default(),
        }
    }
}

impl AmmoCounter {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_capacity(&mut self, capacity: i32) {
        self.capacity = capacity.max(1);
    }

    pub fn capacity(&self) -> i32 {
        self.capacity
    }

    pub fn set_ammo(&mut self, mut current: i32, reserve: i32) {
        current = current.max(0);
        if current < self.current {
            self.kick.trigger(1.0);
        }
        self.current = current;
        self.reserve = reserve.max(0);
    }

    pub fn current(&self) -> i32 {
        self.current
    }

    pub fn reserve(&self) -> i32 {
        self.reserve
    }

    /// progress 0..1 while a reload runs; negative: not reloading.
    pub fn set_reload(&mut self, progress: f32) {
        self.reload = if progress < 0.0 {
            -1.0
        } else {
            clamp01(progress)
        };
    }

    pub fn reloading(&self) -> bool {
        self.reload >= 0.0
    }

    /// The status the count is drawn in: neutral, warning (low) or danger (empty).
    pub fn level(&self) -> Status {
        if self.current <= 0 {
            return Status::Danger;
        }
        let share = self.current as f32 / self.capacity as f32;
        if share <= self.style.low {
            Status::Warning
        } else {
            Status::Neutral
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.level.target = clamp01(self.current as f32 / self.capacity as f32);
        self.level.update(dt, 24.0);
        self.reloading.target = if self.reloading() { 1.0 } else { 0.0 };
        self.reloading.update(dt, 16.0);
        self.kick.update(dt, 14.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let ink = ink_of(&self.style.base);
        let quiet = quiet_of(&self.style.base);
        let digits = format!(
            "{:0width$}",
            self.current,
            width = self.style.min_digits.clamp(1, 6) as usize
        );
        // The last digit always counts.
        let zeros = digits[1..]
            .len()
            .min(digits.bytes().take_while(|&c| c == b'0').count()) as i32;
        let of = format!("/ {}", self.reserve);
        let ring = if self.style.ring {
            self.style.ring_size
        } else {
            0.0
        };
        let digits_w = tabular_width(&paint, Face::Heading, &digits, self.style.digits_size);
        let of_w = tabular_width(&paint, Face::Label, &of, self.style.reserve_size)
            .max(paint.label_width(&self.style.label, self.style.label_size));
        let total = ring + (if ring > 0.0 { 18.0 } else { 0.0 }) + digits_w + 12.0 + of_w;
        let mut x = self.bounds.x;
        if self.style.align == Align::Right {
            x = self.bounds.x + self.bounds.w - total;
        } else if self.style.align == Align::Center {
            x = self.bounds.cx() - total * 0.5;
        }
        draw_backing(
            canvas,
            &self.style.base,
            Rect::new(x, self.bounds.y, total, self.bounds.h),
        );
        let with_pips = self.style.pips && self.capacity <= 60;
        let block = self.bounds.h
            - (if with_pips {
                self.style.pip_height + 8.0
            } else {
                0.0
            });
        let cy = self.bounds.y + block * 0.5;
        let baseline = cy + self.style.digits_size * 0.35;
        let busy = clamp01(self.reloading.value);
        let count = mix(
            tone(theme, &self.style.base, self.level()),
            quiet,
            0.5 * busy,
        );
        let flat_caps = square_theme(theme);
        if self.style.ring {
            let rx = x + ring * 0.5;
            let radius = ring * 0.5;
            if !plated(&self.style.base) {
                list.circle(rx, cy, radius, deep_shade(&self.style.base).with_alpha(0.7));
            }
            list.arc(
                rx,
                cy,
                radius,
                self.style.ring_thickness,
                0.0,
                TAU,
                if plated(&self.style.base) {
                    theme.surface_high
                } else {
                    ink.with_alpha(0.18)
                },
                false,
            );
            // The magazine drains round the ring; a reload sweeps over it.
            let level = clamp01(self.level.value);
            if level > 0.004 {
                list.arc(
                    rx,
                    cy,
                    radius,
                    self.style.ring_thickness,
                    0.0,
                    TAU * level,
                    count.with_alpha(1.0 - busy),
                    !flat_caps,
                );
            }
            if self.reload > 0.004 {
                list.arc(
                    rx,
                    cy,
                    radius,
                    self.style.ring_thickness,
                    0.0,
                    TAU * self.reload,
                    legible(&self.style.base, theme.accent).with_alpha(busy),
                    !flat_caps,
                );
            }
            // A round, standing: the ring says what it counts.
            let tall = ring * 0.3;
            let round = Rect::new(rx - tall * 0.2, cy - tall * 0.5, tall * 0.4, tall);
            list.rounded_rect(round, if flat_caps { 0.0 } else { tall * 0.2 }, quiet);
            x += ring + 18.0;
        }
        let pop = if self.style.base.base.reduced_motion {
            0.0
        } else {
            0.09 * self.kick.value
        };
        list.push_transform(
            1.0 + pop,
            x + digits_w * 0.5,
            baseline - self.style.digits_size * 0.35,
            0.0,
            0.0,
        );
        hud_tabular(
            &paint,
            &self.style.base,
            Face::Heading,
            &digits,
            x,
            baseline,
            self.style.digits_size,
            count,
            zeros,
        );
        list.pop_transform();
        let digits_left = x;
        x += digits_w + 12.0;
        hud_tabular(
            &paint,
            &self.style.base,
            Face::Label,
            &of,
            x,
            baseline,
            self.style.reserve_size,
            quiet,
            0,
        );
        if !self.style.label.is_empty() {
            hud_text(
                &paint,
                &self.style.base,
                Face::Label,
                &self.style.label,
                x,
                baseline - self.style.reserve_size - 8.0,
                self.style.label_size,
                quiet,
                Align::Left,
            );
        }
        if with_pips {
            let span = digits_w + 12.0 + of_w;
            let n = self.capacity as f32;
            let gap = if self.capacity > 30 { 2.0 } else { 3.0 };
            let width = ((span - gap * (n - 1.0)) / n).max(1.5);
            let y = self.bounds.y + self.bounds.h - self.style.pip_height;
            for i in 0..self.capacity {
                let pip = Rect::new(
                    digits_left + i as f32 * (width + gap),
                    y,
                    width,
                    self.style.pip_height,
                );
                list.rounded_rect(
                    pip,
                    if flat_caps {
                        0.0
                    } else {
                        (width * 0.5).min(2.0)
                    },
                    if i < self.current {
                        count
                    } else {
                        quiet.with_alpha(0.3)
                    },
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct ObjectiveStyle {
    /// What it shares with others.
    pub base: HudStyle,
    pub title_size: f32,
    pub text_size: f32,
    pub distance_size: f32,
    pub row_height: f32,
    pub check_size: f32,
    /// more than this wait their turn
    pub max_rows: i32,
    /// seconds a ticked objective stays; negative: it stays
    pub linger: f32,
    /// how far a new objective travels in
    pub slide: f32,
    /// seconds the tick takes to draw itself
    pub tick_time: f32,
    pub done_status: Status,
    pub complete_cue: Cue,
    /// silent unless you name one
    pub add_cue: Cue,
}

impl Default for ObjectiveStyle {
    fn default() -> Self {
        Self {
            base: HudStyle::default(),
            title_size: 17.0,
            text_size: 23.0,
            distance_size: 19.0,
            row_height: 38.0,
            check_size: 22.0,
            max_rows: 5,
            linger: 1.6,
            slide: 36.0,
            tick_time: 0.4,
            done_status: Status::Success,
            complete_cue: Cue::Mark,
            add_cue: Cue::Count,
        }
    }
}

#[derive(Clone, Default)]
pub struct ObjectiveTrackerRow {
    pub id: i32,
    pub text: String,
    pub distance: String,
    pub done: bool,
    pub leaving: bool,
    pub shown: bool,
    /// since it became visible
    pub age: f32,
    /// 0..1
    pub tick: f32,
    /// of the linger
    pub left: f32,
    /// share of a row it takes: 0 gone .. 1 in place
    pub slot: Spring,
}

/// The current goals: a title and a checklist. A new objective slides in, a
/// completed one ticks itself, is struck through and leaves; the rest close
/// the gap.
///
///   ui::ObjectiveTracker goals;
///   goals.title = "The Lantern Pass";
///   const int id = goals.add("Reach the signal tower", "240 m");
///   ...
///   goals.complete(id, &feedback);
#[derive(Clone)]
pub struct ObjectiveTracker {
    pub style: ObjectiveStyle,
    pub title: String,
    bounds: Rect,
    rows: Vec<ObjectiveTrackerRow>,
    next_id: i32,
}

impl Default for ObjectiveTracker {
    fn default() -> Self {
        Self {
            style: ObjectiveStyle::default(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 420.0, 240.0),
            rows: Vec::new(),
            next_id: 1,
        }
    }
}

impl ObjectiveTracker {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Returns the objective's id. With feedback, style.add_cue plays.
    pub fn add(&mut self, text: String, distance: String, feedback: Option<&mut Feedback>) -> i32 {
        let row = ObjectiveTrackerRow {
            id: {
                let before = self.next_id;
                self.next_id += 1;
                before
            },
            text,
            distance,
            ..ObjectiveTrackerRow::default()
        };
        self.rows.push(row);
        if let Some(feedback) = feedback {
            play_cue(
                feedback,
                &self.style.base.base,
                self.style.add_cue,
                self.bounds.cx(),
                1.0,
                1.0,
            );
        }
        self.rows[self.rows.len() - 1].id
    }

    /// Ticks it. False when the id is unknown or already done.
    pub fn complete(&mut self, id: i32, feedback: Option<&mut Feedback>) -> bool {
        for row in &mut self.rows {
            if row.id != id || row.done {
                continue;
            }
            row.done = true;
            row.left = self.style.linger;
            if let Some(feedback) = feedback {
                play_cue(
                    feedback,
                    &self.style.base.base,
                    self.style.complete_cue,
                    self.bounds.cx(),
                    1.0,
                    1.0,
                );
            }
            return true;
        }
        false
    }

    pub fn set_distance(&mut self, id: i32, distance: String) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.distance = distance;
        }
    }

    /// `now` skips the exits.
    pub fn clear(&mut self, now: bool) {
        if now {
            self.rows.clear();
            return;
        }
        for row in &mut self.rows {
            row.leaving = true;
        }
    }

    /// Objectives listed (leaving ones excluded) and those still open.
    pub fn count(&self) -> i32 {
        let mut count: i32 = 0;
        for row in &self.rows {
            count += if row.leaving { 0 } else { 1 };
        }
        count
    }

    pub fn remaining(&self) -> i32 {
        let mut count: i32 = 0;
        for row in &self.rows {
            count += if row.leaving || row.done { 0 } else { 1 };
        }
        count
    }

    pub fn done(&self, id: i32) -> bool {
        for row in &self.rows {
            if row.id == id {
                return row.done;
            }
        }
        false
    }

    pub fn update(&mut self, dt: f32) {
        let mut listed: i32 = 0;
        for row in &mut self.rows {
            // Only the first max_rows have room; the others wait, unseen.
            row.shown = row.shown || listed < self.style.max_rows;
            if !row.leaving {
                listed += 1;
            }
            if !row.shown {
                continue;
            }
            row.age += dt;
            if row.done {
                row.tick = (row.tick + dt / self.style.tick_time.max(0.01)).min(1.0);
                if row.tick >= 1.0 && self.style.linger >= 0.0 {
                    row.left -= dt;
                    if row.left <= 0.0 {
                        row.leaving = true;
                    }
                }
            }
            row.slot.target = if row.leaving { 0.0 } else { 1.0 };
            row.slot.update(dt, self.style.base.base.omega().max(12.0));
        }
        self.rows
            .retain(|row| !(row.leaving && row.slot.value < 0.01));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.base.reduced_motion;
        let ink = ink_of(&self.style.base);
        let quiet = quiet_of(&self.style.base);
        let done_color = status_color(theme, self.style.done_status);
        let head = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + 16.0
        };
        let mut used = head;
        for row in &self.rows {
            used += self.style.row_height * clamp01(row.slot.value);
        }
        if used <= 0.5 {
            return;
        }
        draw_backing(
            canvas,
            &self.style.base,
            Rect::new(
                self.bounds.x,
                self.bounds.y,
                self.bounds.w,
                used.min(self.bounds.h),
            ),
        );
        let mut y = self.bounds.y;
        if !self.title.is_empty() {
            // A short bar in the accent colour marks the block as "the mission".
            let mark = self.style.title_size * 0.8;
            paint.fill(
                Rect::new(self.bounds.x, y + 1.0, 4.0, mark),
                if square_theme(theme) { 0.0 } else { 2.0 },
                legible(&self.style.base, theme.accent),
            );
            hud_text(
                &paint,
                &self.style.base,
                Face::Label,
                &fit_label(
                    &paint,
                    &self.title,
                    self.style.title_size,
                    self.bounds.w - 14.0,
                ),
                self.bounds.x + 14.0,
                y + self.style.title_size * 0.8,
                self.style.title_size,
                quiet,
                Align::Left,
            );
            y += head;
        }
        list.push_clip(Rect::new(
            self.bounds.x - 40.0,
            self.bounds.y - 8.0,
            self.bounds.w + 80.0,
            self.bounds.h + 16.0,
        ));
        let mut first_open = true;
        for row in &self.rows {
            let slot = clamp01(row.slot.value);
            if !row.shown || slot <= 0.004 {
                continue;
            }
            let appear = cubic_out(row.age / (if calm { 0.2 } else { 0.36 }));
            let r = Rect::new(self.bounds.x, y, self.bounds.w, self.style.row_height);
            y += self.style.row_height * slot;
            if r.y + r.h > self.bounds.y + self.bounds.h + 1.0 {
                break;
            }
            list.push_opacity(appear * (if row.leaving { slot } else { 1.0 }));
            list.push_transform(
                1.0,
                0.0,
                0.0,
                if calm {
                    0.0
                } else {
                    self.style.slide * (1.0 - appear)
                },
                0.0,
            );
            let p = row.tick;
            let size = self.style.check_size;
            let box_ = Rect::new(r.x, r.cy() - size * 0.5, size, size);
            let radius = corner_for(theme, box_, size * 0.28);
            if !plated(&self.style.base) {
                paint.fill(box_, radius, deep_shade(&self.style.base).with_alpha(0.6));
            }
            paint.fill(box_, radius, done_color.with_alpha(p));
            paint.stroke(box_, radius, 2.0, mix(quiet, done_color, p));
            // The tick is two strokes that grow one after the other: the short
            // down-stroke first, then the long one up.
            let first = clamp01(p / 0.35);
            let second = cubic_out((p - 0.35) / 0.65);
            let mark = Painter::on(done_color);
            let pen = (size * 0.14).max(2.5);
            let ax = box_.x + size * 0.25;
            let ay = box_.y + size * 0.52;
            let bx = box_.x + size * 0.43;
            let by = box_.y + size * 0.7;
            let cx = box_.x + size * 0.77;
            let cy = box_.y + size * 0.3;
            if first > 0.0 {
                list.line(ax, ay, lerp(ax, bx, first), lerp(ay, by, first), pen, mark);
            }
            if second > 0.0 {
                list.line(
                    bx,
                    by,
                    lerp(bx, cx, second),
                    lerp(by, cy, second),
                    pen,
                    mark,
                );
            }
            let left = box_.x + size + 14.0;
            let mut right = r.x + r.w;
            let baseline = r.cy() + self.style.text_size * 0.35;
            if !row.distance.is_empty() && p < 0.99 {
                list.push_opacity(1.0 - p);
                right -= hud_text(
                    &paint,
                    &self.style.base,
                    Face::Label,
                    &row.distance,
                    right,
                    baseline,
                    self.style.distance_size,
                    quiet,
                    Align::Right,
                ) + 14.0;
                list.pop_opacity();
            }
            // The next thing to do is the brightest line of the list.
            let current = !row.done && first_open;
            if !row.done {
                first_open = false;
            }
            let rest = if current { ink } else { mix(quiet, ink, 0.5) };
            let text = fit_body(
                &paint,
                &row.text,
                self.style.text_size,
                (right - left).max(40.0),
            );
            let width = hud_text(
                &paint,
                &self.style.base,
                Face::Body,
                &text,
                left,
                baseline,
                self.style.text_size,
                mix(rest, quiet, p),
                Align::Left,
            );
            if p > 0.0 {
                list.rounded_rect(
                    Rect::new(left - 2.0, r.cy() - 1.0, (width + 4.0) * cubic_out(p), 2.0),
                    0.0,
                    quiet,
                );
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MinimapShape {
    #[default]
    Round,
    Square,
}

impl MinimapShape {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Round, Self::Square];
}

/// A point of interest, relative to the player.
#[derive(Clone, Copy)]
pub struct MapPip {
    /// radians clockwise from north
    pub angle: f32,
    /// 0 centre .. 1 the frame's range; beyond sits on the rim
    pub distance: f32,
    /// alpha 0: the theme's accent
    pub color: Color,
    /// a diamond that pulses
    pub objective: bool,
    /// yours
    pub tag: i32,
}

impl MapPip {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        angle: 0.0,
        distance: 0.5,
        color: Color::new(0.0, 0.0, 0.0, 0.0),
        objective: false,
        tag: 0,
    };
}

impl Default for MapPip {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct MinimapStyle {
    /// What it shares with others.
    pub base: HudStyle,
    pub shape: MinimapShape,
    /// the map turns under a fixed arrow; false: north stays up
    pub rotate: bool,
    /// the frame's stroke
    pub rim: f32,
    /// between the rim and the content
    pub inset: f32,
    pub pip_size: f32,
    /// the "N" marker; 0 hides it
    pub north_size: f32,
    /// the arrow in the middle; 0 hides it
    pub player_size: f32,
    /// range rings and a cross when there is no content slot
    pub grid: bool,
}

impl Default for MinimapStyle {
    fn default() -> Self {
        Self {
            base: HudStyle::default(),
            shape: MinimapShape::Round,
            rotate: true,
            rim: 4.0,
            inset: 8.0,
            pip_size: 12.0,
            north_size: 26.0,
            player_size: 22.0,
            grid: true,
        }
    }
}

/// The frame of a minimap: you draw the map (the `content` slot), it draws the
/// rim, the north marker, the player and the pips, and turns with the heading.
///
///   ui::MinimapFrame map;
///   map.set_bounds({1600, 64, 220, 220});
///   map.set_pips({{0.6f, 0.4f}, {2.1f, 1.4f, {}, true}});
///   map.set_heading(player.yaw);
#[derive(Clone)]
pub struct MinimapFrame {
    pub style: MinimapStyle,
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32, MinimapShape)>>,
    bounds: Rect,
    pips: Vec<MapPip>,
    /// unwrapped, so it never spins the long way
    heading: Spring,
}

impl Default for MinimapFrame {
    fn default() -> Self {
        Self {
            style: MinimapStyle::default(),
            content: None,
            bounds: Rect::new(0.0, 0.0, 220.0, 220.0),
            pips: Vec::new(),
            heading: Spring::default(),
        }
    }
}

impl MinimapFrame {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Radians clockwise from north. The frame turns the short way round.
    pub fn set_heading(&mut self, radians: f32, snap: bool) {
        // Go to the nearest turn of the circle that shows this heading.
        self.heading.target += crate::math::remainder(radians - self.heading.target, TAU);
        if snap {
            self.heading.snap(self.heading.target);
        }
    }

    pub fn heading(&self) -> f32 {
        let wrapped = self.heading.target % TAU;
        if wrapped < 0.0 {
            wrapped + TAU
        } else {
            wrapped
        }
    }

    pub fn set_pips(&mut self, pips: Vec<MapPip>) {
        self.pips = pips;
    }

    pub fn pips(&self) -> &[MapPip] {
        &self.pips
    }

    /// The square the frame occupies inside the bounds, and the map's inside it.
    pub fn frame(&self) -> Rect {
        let side = self.bounds.w.min(self.bounds.h).max(0.0);
        Rect::new(
            self.bounds.cx() - side * 0.5,
            self.bounds.cy() - side * 0.5,
            side,
            side,
        )
    }

    pub fn inner(&self) -> Rect {
        self.frame().inset(self.style.rim + self.style.inset)
    }

    /// Where a pip is drawn right now.
    pub fn pip_position(&self, pip: MapPip, x: &mut f32, y: &mut f32) {
        let in_ = self.inner();
        let reach = (in_.w * 0.5 - self.style.pip_size * 0.5).max(1.0);
        let angle = pip.angle
            - (if self.style.rotate {
                self.heading.value
            } else {
                0.0
            });
        let mut dx = angle.sin();
        let mut dy = -angle.cos();
        if self.style.shape == MinimapShape::Round {
            let d = pip.distance.clamp(0.0, 1.0) * reach;
            dx *= d;
            dy *= d;
        } else {
            // A square has more room toward its corners: clamp per axis.
            let d = pip.distance.max(0.0) * reach;
            dx = (dx * d).max(-reach).min(reach);
            dy = (dy * d).max(-reach).min(reach);
        }
        *x = in_.cx() + dx;
        *y = in_.cy() + dy;
    }

    pub fn update(&mut self, dt: f32) {
        self.heading
            .update(dt, self.style.base.base.omega().max(10.0));
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let f = self.frame();
        if f.w < 24.0 {
            return;
        }
        let round = self.style.shape == MinimapShape::Round;
        let plate = plated(&self.style.base);
        let calm = self.style.base.base.reduced_motion;
        let cx = f.cx();
        let cy = f.cy();
        let radius = f.w * 0.5;
        let corner = if round {
            radius
        } else {
            theme.radius_card.min(radius)
        };
        let ink = ink_of(&self.style.base);
        let deep = deep_shade(&self.style.base);
        let turned = if self.style.rotate {
            self.heading.value
        } else {
            0.0
        };
        // ---- the ground the map lies on ----
        if self.style.base.backing == HudBacking::Glow {
            list.shadow(
                f,
                corner,
                self.style.base.glow_spread,
                self.style.base.shade,
            );
        }
        if plate {
            let solid = solid_surface(theme);
            if round {
                if theme.shadow.a > 0.0 {
                    list.shadow(
                        Rect::new(f.x, f.y + theme.shadow_offset * 0.5, f.w, f.h),
                        radius,
                        theme.shadow_blur.max(12.0),
                        theme.shadow,
                    );
                }
                let frost = self.style.base.frosted && canvas.glass != 0;
                if frost {
                    list.glass(canvas.glass, f, radius, WHITE);
                }
                list.circle(
                    cx,
                    cy,
                    radius,
                    if frost { solid.with_alpha(0.55) } else { solid },
                );
            } else {
                draw_overlay_panel(
                    canvas,
                    theme,
                    f,
                    self.style.base.frosted && canvas.glass != 0,
                    0.55,
                    corner,
                );
            }
        } else if round {
            list.circle(cx, cy, radius, deep.with_alpha(0.86));
        } else {
            paint.fill(f, corner, deep.with_alpha(0.86));
        }
        // ---- the map ----
        let in_ = self.inner();
        if self.content.is_some() {
            (self.content.as_ref().unwrap())(canvas, in_, turned, self.style.shape);
        } else if self.style.grid {
            let line = (if plate { theme.text_muted } else { ink }).with_alpha(if plate {
                0.3
            } else {
                0.16
            });
            let reach = in_.w * 0.5;
            if round {
                list.ring(cx, cy, reach, 1.5, line);
                list.ring(cx, cy, reach * 0.55, 1.5, line);
            } else {
                paint.stroke(in_.inset(reach * 0.45), 0.0, 1.5, line);
            }
            // A cross that turns with the map shows the turn even without pips.
            list.push_clip(in_);
            let span = if round { reach } else { reach * 1.5 };
            for i in 0_i32..2 {
                let angle = -turned + i as f32 * TAU * 0.25;
                let dx = angle.sin() * span;
                let dy = -angle.cos() * span;
                list.line(cx - dx, cy - dy, cx + dx, cy + dy, 1.5, line);
            }
            list.pop_clip();
        }
        // ---- points of interest ----
        let squares = square_theme(theme);
        for &pip in &self.pips {
            let mut x: f32 = 0.0;
            let mut y: f32 = 0.0;
            self.pip_position(pip, &mut x, &mut y);
            let color = legible(
                &self.style.base,
                if pip.color.a > 0.0 {
                    pip.color
                } else {
                    theme.accent
                },
            );
            // Out of range: it sits on the rim, smaller, and only says "that way".
            let far = pip.distance > 1.0;
            let size = self.style.pip_size * (if far { 0.72 } else { 1.0 });
            let half = size * 0.5;
            if pip.objective {
                if !calm {
                    let beat = breathe(canvas.time, 1.6);
                    list.ring(
                        x,
                        y,
                        half + 4.0 + 6.0 * beat,
                        2.0,
                        color.with_alpha(0.7 * (1.0 - beat)),
                    );
                }
                list.rotated_rect(
                    Rect::new(x - half - 2.0, y - half - 2.0, size + 4.0, size + 4.0),
                    1.0,
                    TAU * 0.125,
                    deep,
                );
                list.rotated_rect(
                    Rect::new(x - half, y - half, size, size),
                    1.0,
                    TAU * 0.125,
                    color,
                );
            } else if squares {
                list.rounded_rect(
                    Rect::new(x - half - 2.0, y - half - 2.0, size + 4.0, size + 4.0),
                    0.0,
                    deep,
                );
                list.rounded_rect(Rect::new(x - half, y - half, size, size), 0.0, color);
            } else {
                list.circle(x, y, half + 2.0, deep);
                list.circle(x, y, half, color);
            }
        }
        // ---- the player ----
        if self.style.player_size > 0.0 {
            let s = self.style.player_size;
            let angle = if self.style.rotate {
                0.0
            } else {
                self.heading.value
            };
            list.triangle(
                Rect::new(cx - s * 0.5 - 2.5, cy - s * 0.5 - 3.0, s + 5.0, s + 5.0),
                deep,
                0.0,
                angle,
            );
            list.triangle(
                Rect::new(cx - s * 0.5, cy - s * 0.5, s, s),
                if plate {
                    legible(&self.style.base, theme.primary)
                } else {
                    ink
                },
                0.0,
                angle,
            );
        }
        // ---- the rim and north ----
        let rim = if plate {
            mix(theme.text_muted, theme.text, 0.25)
        } else {
            ink.with_alpha(0.85)
        };
        if round {
            list.ring(cx, cy, radius, self.style.rim, rim);
        } else {
            paint.stroke(f, corner, self.style.rim, rim);
        }
        if self.style.north_size > 0.0 {
            let north = -turned;
            let mut dx = north.sin();
            let mut dy = -north.cos();
            let reach = radius - self.style.rim * 0.5;
            if !round {
                // Slide along the square's edge instead of cutting its corners.
                let longest = dx.abs().max(dy.abs());
                dx /= longest.max(0.001);
                dy /= longest.max(0.001);
            }
            let nx = cx + dx * reach;
            let ny = cy + dy * reach;
            let size = self.style.north_size;
            let tag = Rect::new(nx - size * 0.5, ny - size * 0.5, size, size);
            let marker = legible(&self.style.base, theme.primary);
            if squares {
                paint.fill(tag.inset(-2.0), 0.0, deep);
                paint.fill(tag, 0.0, marker);
            } else {
                list.circle(nx, ny, size * 0.5 + 2.0, deep);
                list.circle(nx, ny, size * 0.5, marker);
            }
            let text = size * 0.62;
            paint.label(
                "N",
                nx,
                ny + text * 0.36,
                text,
                Painter::on(marker),
                Align::Center,
            );
        }
    }
}

const LIGHT_INK: Color = Color::rgb(0xf5f7fb, 1.0);
const WHITE: Color = Color::rgb(0xffffff, 1.0);
fn plated(style: &HudStyle) -> bool {
    style.backing == HudBacking::Plate
}

fn ink_of(style: &HudStyle) -> Color {
    if style.ink.a > 0.0 {
        return style.ink;
    }
    if plated(style) {
        style.base.theme.text
    } else {
        LIGHT_INK
    }
}

fn quiet_of(style: &HudStyle) -> Color {
    if style.ink.a <= 0.0 && plated(style) {
        return style.base.theme.text_muted;
    }
    ink_of(style).with_alpha(0.74)
}

/// The shade made nearly opaque: what tracks and outlines of marks use.
fn deep_shade(style: &HudStyle) -> Color {
    Color::new(
        style.shade.r,
        style.shade.g,
        style.shade.b,
        (style.shade.a + 0.24).min(1.0),
    )
}

fn luminance(color: Color) -> f32 {
    0.299 * color.r + 0.587 * color.g + 0.114 * color.b
}

/// What a mark is drawn on: the plate, or the dark of the glow.
fn ground_of(style: &HudStyle) -> Color {
    if plated(style) {
        solid_surface(&style.base.theme)
    } else {
        deep_shade(style)
    }
}

/// A theme colour that must be seen on the HUD ground. Some themes use a main
/// colour as dark as the glow (navy) or as light as their surface (white): it
/// is then pulled toward the ink until it stands out.
fn legible(style: &HudStyle, mut color: Color) -> Color {
    color.a = 1.0;
    if (luminance(color) - luminance(ground_of(style))).abs() >= 0.24 {
        return color;
    }
    mix(color, ink_of(style), 0.62)
}

fn square_theme(theme: &Theme) -> bool {
    theme.corner != Corner::Round || theme.radius < 2.0
}

fn corner_for(theme: &Theme, r: Rect, limit: f32) -> f32 {
    theme.radius.min(limit).min(r.w.min(r.h) * 0.5)
}

fn draw_backing(canvas: &Canvas<'_>, style: &HudStyle, r: Rect) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if style.backing == HudBacking::Glow {
        // A soft pool of dark, wider than the piece: it lowers the contrast
        // of whatever the game shows there without drawing a box. The
        // falloff straddles the edge, so most of it is gradient, not plate.
        let reach = style.glow_spread;
        canvas
            .list
            .shadow(r.inset(-reach * 0.5), 22.0, reach * 1.5, style.shade);
    } else if style.backing == HudBacking::Plate {
        draw_overlay_panel(
            canvas,
            &style.base.theme,
            r.inset(-style.plate_padding),
            style.frosted && canvas.glass != 0,
            0.55,
            -1.0,
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Face {
    #[default]
    Label,
    Body,
    Heading,
}

fn measure(paint: &Painter<'_>, face: Face, text: &str, size: f32) -> f32 {
    if face == Face::Heading {
        return paint.heading_width(text, size);
    }
    if face == Face::Body {
        paint.body_width(text, size)
    } else {
        paint.label_width(text, size)
    }
}

fn put(
    paint: &Painter<'_>,
    face: Face,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    if face == Face::Heading {
        return paint.heading_color(text, x, baseline, size, color, align);
    }
    if face == Face::Body {
        return paint.body(text, x, baseline, size, color, align);
    }
    paint.label(text, x, baseline, size, color, align)
}

fn shadow_ink(style: &HudStyle, over: Color) -> Color {
    Color::new(
        style.shade.r,
        style.shade.g,
        style.shade.b,
        (style.shade.a + 0.2).min(1.0) * over.a,
    )
}

/// Text with a dark copy under it when there is no plate: the cheapest way to
/// keep a word readable over a bright sky.
fn hud_text(
    paint: &Painter<'_>,
    style: &HudStyle,
    face: Face,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    if !plated(style) && style.text_shadow {
        put(
            paint,
            face,
            text,
            x,
            baseline + (size * 0.06).max(1.5),
            size,
            shadow_ink(style, color),
            align,
        );
    }
    put(paint, face, text, x, baseline, size, color, align)
}

/// The width of one digit cell: as wide as the widest digit in this face.
fn digit_cell(paint: &Painter<'_>, face: Face, size: f32) -> f32 {
    let mut width: f32 = 0.0;
    for digit in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"] {
        width = width.max(measure(paint, face, digit, size));
    }
    width
}

fn tabular_width(paint: &Painter<'_>, face: Face, text: &str, size: f32) -> f32 {
    let cell = digit_cell(paint, face, size);
    let mut width: f32 = 0.0;
    for c in text.chars() {
        width += if c.is_ascii_digit() {
            cell
        } else {
            measure(paint, face, c.encode_utf8(&mut [0; 4]), size)
        };
    }
    width
}

/// Digits in fixed cells, from x to the right. `dim` leading characters are
/// drawn faint (the zeros that pad a count).
fn hud_tabular(
    paint: &Painter<'_>,
    style: &HudStyle,
    face: Face,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    dim: i32,
) -> f32 {
    let cell = digit_cell(paint, face, size);
    let mut at = x;
    for (index, c) in (0..).zip(text.chars()) {
        let mut bytes = [0; 4];
        let one = c.encode_utf8(&mut bytes);
        let digit = c.is_ascii_digit();
        let width = if digit {
            cell
        } else {
            measure(paint, face, one, size)
        };
        let tone = if index < dim {
            color.with_alpha(0.32)
        } else {
            color
        };
        hud_text(
            paint,
            style,
            face,
            one,
            at + width * 0.5,
            baseline,
            size,
            tone,
            Align::Center,
        );
        at += width;
    }
    at - x
}

/// The channel a bar or a cell runs in.
fn draw_track(paint: &Painter<'_>, style: &HudStyle, r: Rect, radius: f32) {
    if plated(style) {
        paint.well(r, radius, style.base.theme.surface_high);
        return;
    }
    paint.fill(r, radius, deep_shade(style));
    paint.stroke(r, radius, 1.5, ink_of(style).with_alpha(0.3));
}

/// How far a fill stays inside its track.
fn track_inset(style: &HudStyle) -> f32 {
    if plated(style) {
        style.base.theme.border.max(0.0)
    } else {
        2.5
    }
}

/// The left `share` of r, with a corner that shrinks with it so a sliver of a
/// fill does not turn into a lozenge wider than itself.
fn fill_share(paint: &Painter<'_>, r: Rect, radius: f32, share: f32, color: Color) {
    let width = r.w * clamp01(share);
    if width < 1.5 {
        return;
    }
    paint.fill(
        Rect::new(r.x, r.y, width, r.h),
        radius.min(width * 0.5),
        color,
    );
}

fn tone(theme: &Theme, style: &HudStyle, status: Status) -> Color {
    if status == Status::Neutral {
        ink_of(style)
    } else {
        status_color(theme, status)
    }
}
