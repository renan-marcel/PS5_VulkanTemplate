// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: UnlockPopup, the achievement or reward pop-up.

use crate::audio::cues::Cue;
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, smoothstep};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_body, fit_label, play_cue};
use crate::ui::components::overlay::draw_overlay_panel;
use crate::ui::components::progress::draw_sweep;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::upper;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_4, PI};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnlockTier {
    #[default]
    Bronze,
    Silver,
    Gold,
    /// the rare one: the theme's primary colour unless you name another
    Special,
}

impl UnlockTier {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Bronze, Self::Silver, Self::Gold, Self::Special];
}

pub const UNLOCK_TIERS: i32 = 4;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PopupAnchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl PopupAnchor {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];
}

/// One thing the player earned.
#[derive(Clone)]
pub struct Unlock {
    pub title: String,
    pub subtitle: String,
    pub tier: UnlockTier,
    /// 0 hides the points
    pub points: i32,
    /// the small line above the title; empty uses style.kicker
    pub kicker: String,
    /// draw the `icon` slot instead of the medal
    pub icon: bool,
    /// time on screen; 0 uses style.hold
    pub seconds: f32,
    /// yours
    pub tag: i32,
}

impl Default for Unlock {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            tier: UnlockTier::Bronze,
            points: 0,
            kicker: String::new(),
            icon: false,
            seconds: 0.0,
            tag: 0,
        }
    }
}

#[derive(Clone)]
pub struct UnlockPopupStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub anchor: PopupAnchor,
    pub width: f32,
    pub height: f32,
    /// from the edges of the bounds
    pub margin: f32,
    /// inside the plate
    pub padding: f32,
    /// the medal, or the icon slot's square
    pub medal_size: f32,
    pub kicker_size: f32,
    pub title_size: f32,
    pub subtitle_size: f32,
    pub points_size: f32,
    pub kicker: String,
    /// The metals. They are content, not interface: a bronze medal is bronze
    /// in every theme. Alpha 0 uses the theme's primary colour.
    pub tier_colors: [Color; 4],
    /// the blurred screen behind (needs canvas.glass), else solid
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// light in the tier's colour around the plate
    pub tier_glow: bool,
    /// a band of light crosses the plate once
    pub shine: bool,
    /// seconds after it lands
    pub shine_delay: f32,
    /// seconds the band takes to cross
    pub shine_time: f32,
    /// a burst from the medal as it lands
    pub sparks: bool,
    pub spark_count: i32,
    /// seconds on screen
    pub hold: f32,
    /// seconds between one pop-up leaving and the next arriving
    pub gap: f32,
    /// Bronze and silver play sounds.notify, pitched by tier; gold and special
    /// play these. audio::Cue::count falls back to sounds.notify.
    pub gold_cue: Cue,
    pub special_cue: Cue,
}

impl Default for UnlockPopupStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            anchor: PopupAnchor::TopRight,
            width: 560.0,
            height: 116.0,
            margin: 48.0,
            padding: 20.0,
            medal_size: 76.0,
            kicker_size: 16.0,
            title_size: 27.0,
            subtitle_size: 20.0,
            points_size: 26.0,
            kicker: "Achievement unlocked".to_string(),
            tier_colors: [
                Color::rgb(0xc8733a, 1.0),
                Color::rgb(0xb9c2cf, 1.0),
                Color::rgb(0xf0bd3c, 1.0),
                Color::new(0.0, 0.0, 0.0, 0.0),
            ],
            frosted: true,
            frost: 0.6,
            tier_glow: true,
            shine: true,
            shine_delay: 0.4,
            shine_time: 0.75,
            sparks: true,
            spark_count: 14,
            hold: 4.0,
            gap: 0.3,
            gold_cue: Cue::Complete,
            special_cue: Cue::NewRecord,
        }
    }
}

/// The pop-up that says "you earned this": it slides in from a corner, the
/// medal lands with a burst of sparks, a shine crosses the plate, it holds and
/// leaves. Several unlocks queue and show one after another. It never takes
/// the focus: there is no handle(). update() needs the feedback because a
/// queued pop-up sounds when it appears, which is later than push().
///
///   ui::UnlockPopup unlocks;
///   unlocks.style.theme = theme;
///   unlocks.push("First light", "Reach the summit before dawn", ui::UnlockTier::gold, 50);
///   ...
///   unlocks.update(dt, feedback);
///   unlocks.draw(canvas); // after everything else
#[derive(Clone)]
pub struct UnlockPopup {
    pub style: UnlockPopupStyle,
    /// drawn for unlocks with `icon` set
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &Unlock, f32)>>,
    bounds: Rect,
    queue: Vec<Unlock>,
    current: Unlock,
    active: bool,
    leaving: bool,
    /// since the current one appeared
    age: f32,
    /// before the next one may appear
    wait: f32,
    /// 0 off screen .. 1 in place
    enter: Bounce,
    /// 0 in place .. 1 gone
    leave: Spring,
    /// the medal's own landing
    medal: Bounce,
}

impl Default for UnlockPopup {
    fn default() -> Self {
        Self {
            style: UnlockPopupStyle::default(),
            icon: None,
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            queue: Vec::new(),
            current: Unlock::default(),
            active: false,
            leaving: false,
            age: 0.0,
            wait: 0.0,
            enter: Bounce::default(),
            leave: Spring::default(),
            medal: Bounce::default(),
        }
    }
}

impl UnlockPopup {
    /// The screen the pop-up is anchored in: the whole canvas by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Queues an unlock; it shows as soon as the ones before it are gone.
    pub fn push(&mut self, unlock: Unlock) {
        self.queue.push(unlock);
    }

    /// The same for the common case.
    pub fn push_title(&mut self, title: String, subtitle: String, tier: UnlockTier, points: i32) {
        let unlock = Unlock {
            title,
            subtitle,
            tier,
            points,
            ..Unlock::default()
        };
        self.queue.push(unlock);
    }

    /// Sends the current one away and empties the queue; `now` skips the exit.
    pub fn clear(&mut self, now: bool) {
        self.queue.clear();
        if now {
            self.active = false;
            self.wait = 0.0;
        } else if self.active {
            self.leaving = true;
        }
    }

    /// Something is on screen (arriving, holding or leaving).
    pub fn showing(&self) -> bool {
        self.active
    }

    pub fn queued(&self) -> i32 {
        self.queue.len() as i32
    }

    pub fn empty(&self) -> bool {
        !self.active && self.queue.is_empty()
    }

    /// The unlock on screen; `None` when there is none.
    pub fn current(&self) -> Option<&Unlock> {
        if self.active {
            Some(&self.current)
        } else {
            None
        }
    }

    /// The colour a tier is drawn in, in this style.
    pub fn tier_color(&self, tier: UnlockTier) -> Color {
        let color = self.style.tier_colors[tier as usize];
        if color.a > 0.0 {
            return color;
        }
        Color::new(
            self.style.base.theme.primary.r,
            self.style.base.theme.primary.g,
            self.style.base.theme.primary.b,
            1.0,
        )
    }

    /// Where the plate rests.
    pub fn rect(&self) -> Rect {
        let width = self
            .style
            .width
            .min(self.bounds.w - 2.0 * self.style.margin);
        let mut x = self.bounds.cx() - width * 0.5;
        if on_left(self.style.anchor) {
            x = self.bounds.x + self.style.margin;
        } else if on_right(self.style.anchor) {
            x = self.bounds.x + self.bounds.w - self.style.margin - width;
        }
        let y = if on_top(self.style.anchor) {
            self.bounds.y + self.style.margin
        } else {
            self.bounds.y + self.bounds.h - self.style.margin - self.style.height
        };
        Rect::new(x, y, width, self.style.height)
    }

    pub fn update(&mut self, dt: f32, feedback: &mut Feedback) {
        if !self.active {
            self.wait -= dt;
            if self.queue.is_empty() || self.wait > 0.0 {
                return;
            }
            self.current = core::mem::take(&mut self.queue[0]);
            self.queue.remove(0);
            self.active = true;
            self.leaving = false;
            self.age = 0.0;
            self.enter.snap(0.0);
            self.leave.snap(0.0);
            self.medal.snap(0.0);
            // The better the medal, the brighter the sound.
            let x = self.rect().cx();
            let tier = self.current.tier as i32;
            let mut cue = self.style.base.sounds.notify;
            if self.current.tier == UnlockTier::Gold && self.style.gold_cue != Cue::Count {
                cue = self.style.gold_cue;
            } else if self.current.tier == UnlockTier::Special
                && self.style.special_cue != Cue::Count
            {
                cue = self.style.special_cue;
            }
            let plain = cue == self.style.base.sounds.notify;
            play_cue(
                feedback,
                &self.style.base,
                cue,
                x,
                if plain { 1.0 + 0.07 * tier as f32 } else { 1.0 },
                1.0,
            );
            if tier >= UnlockTier::Gold as i32 && self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.08);
            }
            return;
        }
        self.age += dt;
        let calm = self.style.base.reduced_motion;
        let omega = self.style.base.omega().max(10.0);
        self.enter.target = 1.0;
        self.enter.update(
            dt,
            omega,
            if calm {
                1.0
            } else {
                self.style.base.damping().max(0.68)
            },
        );
        if self.age >= MEDAL_DELAY {
            self.medal.target = 1.0;
        }
        self.medal.update(dt, 17.0, if calm { 1.0 } else { 0.48 });
        let hold = if self.current.seconds > 0.0 {
            self.current.seconds
        } else {
            self.style.hold
        };
        if self.age >= hold {
            self.leaving = true;
        }
        self.leave.target = if self.leaving { 1.0 } else { 0.0 };
        self.leave.update(dt, omega * 1.3);
        if self.leaving && self.leave.value > 0.985 {
            self.active = false;
            self.wait = self.style.gap;
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.active {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        let r = self.rect();
        let in_ = self.enter.value;
        let out = clamp01(self.leave.value);
        let tier = self.tier_color(self.current.tier);
        // It comes from the nearest edge and leaves the way it came.
        let away = if calm { 0.0 } else { 1.0 - in_ + out };
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 0.0;
        if on_left(self.style.anchor) {
            dx = -(r.w + self.style.margin + 40.0) * away;
        } else if on_right(self.style.anchor) {
            dx = (r.w + self.style.margin + 40.0) * away;
        } else {
            dy = (if on_top(self.style.anchor) { -1.0 } else { 1.0 })
                * (r.h + self.style.margin + 40.0)
                * away;
        }
        list.push_opacity(clamp01(in_ * 2.5) * (1.0 - out));
        list.push_transform(1.0, 0.0, 0.0, dx, dy);
        let radius = theme.radius_card.min(r.h * 0.5);
        if self.style.tier_glow && lit_theme(theme) {
            // Brightest as it lands, then a steady rim of light.
            let flash = if calm { 0.0 } else { (-2.2 * self.age).exp() };
            paint.halo(
                r,
                if theme.corner == Corner::Round {
                    radius
                } else {
                    0.0
                },
                22.0,
                tier.with_alpha(0.22 + 0.4 * flash),
            );
        }
        draw_overlay_panel(canvas, theme, r, self.style.frosted, self.style.frost, -1.0);
        // ---- the medal, or the caller's icon ----
        let size = self.style.medal_size.min(r.h - 16.0);
        let mx = r.x + self.style.padding + size * 0.5;
        let my = r.cy();
        let landed = if calm {
            clamp01(self.medal.value)
        } else {
            self.medal.value.max(0.0)
        };
        if self.current.icon && self.icon.is_some() {
            list.push_transform(if calm { 1.0 } else { landed }, mx, my, 0.0, 0.0);
            list.push_opacity(clamp01(landed * 2.0));
            (self.icon.as_ref().unwrap())(
                canvas,
                Rect::new(mx - size * 0.5, my - size * 0.5, size, size),
                &self.current,
                clamp01(landed),
            );
            list.pop_opacity();
            list.pop_transform();
        } else if landed > 0.01 {
            list.push_transform(if calm { 1.0 } else { landed }, mx, my, 0.0, 0.0);
            list.push_opacity(clamp01(landed * 2.0));
            self.draw_medal(canvas, mx, my, size, self.current.tier);
            list.pop_opacity();
            list.pop_transform();
        }
        // ---- the words ----
        let left = mx + size * 0.5 + 18.0;
        let mut right = r.x + r.w - self.style.padding;
        if self.current.points > 0 {
            let text = format!("+{}", self.current.points);
            let width = paint.label_width(&text, self.style.points_size) + 26.0;
            let height = self.style.points_size + 16.0;
            let pill = Rect::new(right - width, r.cy() - height * 0.5, width, height);
            let corner = if theme.pill_chips {
                height * 0.5
            } else {
                theme.radius.min(height * 0.5)
            };
            if stroke_only(theme) {
                paint.stroke(pill, corner, 2.0, tier);
            } else {
                paint.fill(pill, corner, tier);
            }
            paint.label(
                &text,
                pill.cx(),
                pill.cy() + self.style.points_size * 0.35,
                self.style.points_size,
                if stroke_only(theme) {
                    tier
                } else {
                    Painter::on(tier)
                },
                Align::Center,
            );
            right = pill.x - 16.0;
        }
        let room = (right - left).max(40.0);
        let kicker = if self.current.kicker.is_empty() {
            &self.style.kicker
        } else {
            &self.current.kicker
        };
        let has_kicker = !kicker.is_empty();
        let has_subtitle = !self.current.subtitle.is_empty();
        let block = (if has_kicker {
            self.style.kicker_size + 8.0
        } else {
            0.0
        }) + self.style.title_size
            + (if has_subtitle {
                self.style.subtitle_size + 8.0
            } else {
                0.0
            });
        let mut y = r.cy() - block * 0.5;
        if has_kicker {
            paint.label(
                &fit_label(&paint, &upper(kicker), self.style.kicker_size, room),
                left,
                y + self.style.kicker_size * 0.84,
                self.style.kicker_size,
                theme.text_muted,
                Align::Left,
            );
            y += self.style.kicker_size + 8.0;
        }
        paint.label(
            &fit_label(&paint, &self.current.title, self.style.title_size, room),
            left,
            y + self.style.title_size * 0.82,
            self.style.title_size,
            theme.text,
            Align::Left,
        );
        y += self.style.title_size + 8.0;
        if has_subtitle {
            paint.body(
                &fit_body(
                    &paint,
                    &self.current.subtitle,
                    self.style.subtitle_size,
                    room,
                ),
                left,
                y + self.style.subtitle_size * 0.82,
                self.style.subtitle_size,
                theme.text_muted,
                Align::Left,
            );
        }
        // ---- the shine: one narrow band of light crossing the plate ----
        if self.style.shine && !calm && self.style.shine_time > 0.0 {
            let run = (self.age - self.style.shine_delay) / self.style.shine_time;
            if run > 0.0 && run < 1.0 {
                // It fades in and out at the ends, so it never shows a hard edge
                // against the plate's corners.
                let strength = (run * PI).sin();
                let inset = if theme.corner == Corner::Round {
                    (radius * 0.3).min(5.0)
                } else {
                    4.0
                };
                let cx = lerp(r.x - 40.0, r.x + r.w + 40.0, smoothstep(run));
                draw_sweep(
                    list,
                    cx,
                    80.0,
                    r.x + inset,
                    r.x + r.w - inset,
                    r.y + 3.0,
                    r.h - 6.0,
                    mix(tier, WHITE, 0.6).with_alpha(0.36 * strength),
                );
            }
        }
        // ---- sparks: thrown from the medal as it lands, pulled down a little ----
        let t = (self.age - MEDAL_DELAY) / SPARK_TIME;
        if self.style.sparks && !calm && t > 0.0 && t < 1.0 {
            let travel = cubic_out(t);
            let count = self.style.spark_count.clamp(0, 64);
            for i in 0..count {
                let angle = i as f32 * 2.399963 + scatter(i, 1.0);
                let reach = size * (0.75 + 0.9 * scatter(i, 2.0));
                let x = mx + angle.sin() * reach * travel;
                let sy = my - angle.cos() * reach * travel + 46.0 * t * t;
                let dot = (2.5 + 3.5 * scatter(i, 3.0)) * (1.0 - 0.5 * t);
                let color = mix(tier, WHITE, 0.25 + 0.5 * scatter(i, 4.0)).with_alpha(1.0 - t * t);
                if i % 3 == 0 {
                    list.star(x, sy, dot * 1.7, color, 0.0);
                } else if square_theme(theme) {
                    list.rounded_rect(
                        Rect::new(x - dot, sy - dot, dot * 2.0, dot * 2.0),
                        0.0,
                        color,
                    );
                } else {
                    list.circle(x, sy, dot, color);
                }
            }
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_medal(&self, canvas: &Canvas<'_>, cx: f32, cy: f32, size: f32, tier: UnlockTier) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        let base = self.tier_color(tier);
        let light = mix(base, WHITE, 0.55);
        let dark = mix(base, BLACK, 0.36);
        let deep = mix(base, BLACK, 0.62);
        let half = size * 0.5;
        let plate = Rect::new(cx - half, cy - half, size, size);
        let mut mark = deep;
        let mut engraved = true;
        if stroke_only(theme) {
            let pen = (size * 0.05).max(3.0);
            if square_theme(theme) {
                paint.stroke(plate, theme.radius.min(half), pen, base);
            } else {
                list.ring(cx, cy, half, pen, base);
            }
            mark = base;
            engraved = false;
        } else if square_theme(theme) {
            let radius = theme.radius.min(half);
            let rim = (size * 0.07).max(theme.border);
            paint.fill(plate, radius, dark);
            paint.fill(plate.inset(rim), (radius - rim).max(0.0), base);
            list.rounded_rect(
                Rect::new(plate.x + rim, plate.y + rim, size - 2.0 * rim, rim),
                0.0,
                light,
            );
        } else {
            list.shadow(
                Rect::new(plate.x, plate.y + size * 0.08, size, size),
                half,
                size * 0.18,
                BLACK.with_alpha(0.4),
            );
            list.gradient_rect(plate, half, light, dark);
            let groove = plate.inset(size * 0.06);
            list.gradient_rect(groove, groove.w * 0.5, dark, mix(base, light, 0.4));
            let face = plate.inset(size * 0.11);
            list.gradient_rect(
                face,
                face.w * 0.5,
                mix(base, light, 0.38),
                mix(base, dark, 0.3),
            );
            // The rim catches the lamp at its upper left.
            list.arc(
                cx,
                cy,
                half * 0.985,
                size * 0.035,
                -1.15,
                1.0,
                WHITE.with_alpha(0.6),
                true,
            );
        }
        let e = size * 0.2;
        let pen = (size * 0.075).max(3.0);
        let emblem = |dy: f32, color: Color| {
            let y = cy + dy;
            let chevron = |at: f32| {
                list.line(cx - e, at + e * 0.45, cx, at - e * 0.45, pen, color);
                list.line(cx, at - e * 0.45, cx + e, at + e * 0.45, pen, color);
            };
            match tier {
                UnlockTier::Bronze => {
                    chevron(y);
                }
                UnlockTier::Silver => {
                    chevron(y - e * 0.42);
                    chevron(y + e * 0.42);
                }
                UnlockTier::Gold => {
                    list.star(cx, y + size * 0.01, e * 1.3, color, 0.0);
                }
                UnlockTier::Special => {
                    let d = e * 1.5;
                    list.rotated_rect(
                        Rect::new(cx - d * 0.5, y - d * 0.5, d, d),
                        1.5,
                        FRAC_PI_4,
                        color,
                    );
                }
            }
        };
        // Engraved: a light lip below the cut, the cut itself in the dark tone.
        if engraved {
            emblem((size * 0.025).max(1.5), light.with_alpha(0.8));
        }
        emblem(0.0, mark);
    }
}

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
/// the medal lands a beat after the plate
const MEDAL_DELAY: f32 = 0.12;
const SPARK_TIME: f32 = 0.9;
fn stroke_only(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Outline || theme.style == SurfaceStyle::Glow
}

fn square_theme(theme: &Theme) -> bool {
    theme.corner != Corner::Round || theme.radius < 2.0
}

/// Themes built from hard edges have no soft light to spend on a glow.
fn lit_theme(theme: &Theme) -> bool {
    theme.style != SurfaceStyle::Hard
        && theme.style != SurfaceStyle::Pixel
        && theme.style != SurfaceStyle::Bevel
        && theme.style != SurfaceStyle::Sketch
        && theme.style != SurfaceStyle::Neumorphic
}

/// A repeatable 0..1 per spark, so draw() needs no particle state.
fn scatter(index: i32, salt: f32) -> f32 {
    let value = (index as f32 * 12.9898 + salt * 78.233).sin() * 43758.5;
    value - value.floor()
}

fn on_left(anchor: PopupAnchor) -> bool {
    anchor == PopupAnchor::TopLeft || anchor == PopupAnchor::BottomLeft
}

fn on_right(anchor: PopupAnchor) -> bool {
    anchor == PopupAnchor::TopRight || anchor == PopupAnchor::BottomRight
}

fn on_top(anchor: PopupAnchor) -> bool {
    anchor == PopupAnchor::TopLeft
        || anchor == PopupAnchor::TopCenter
        || anchor == PopupAnchor::TopRight
}
