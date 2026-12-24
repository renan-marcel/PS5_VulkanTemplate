// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: ProgressBar, ProgressRing, Spinner and Meter.
//!
//! The indicators show state and take no input: they have a style, a value
//! you set, update(dt) where the value eases with the theme's spring, and
//! draw(). Nothing here jumps: a bar told "0.8" travels there.

use crate::core::tween::{Bounce, Spring, clamp01, cubic_in_out, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_label};
use crate::ui::motion::{Pulse, SpringColor, breathe};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use core::f32::consts::{PI, TAU};

/// What a value means, for components that colour themselves by outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// the muted text colour
    #[default]
    Neutral,
    /// the theme's main action colour
    Primary,
    /// the theme's "on" colour: slider fills, selections
    Accent,
    Success,
    Warning,
    Danger,
}

impl Status {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::Neutral,
        Self::Primary,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];
}

/// The theme's colour for a status, and the text colour that reads on it.
pub fn status_color(theme: &Theme, status: Status) -> Color {
    match status {
        Status::Primary => {
            return theme.primary;
        }
        Status::Accent => {
            return theme.accent;
        }
        Status::Success => {
            return theme.success;
        }
        Status::Warning => {
            return theme.warning;
        }
        Status::Danger => {
            return theme.danger;
        }
        Status::Neutral => {}
    }
    theme.text_muted
}

pub fn status_ink(theme: &Theme, status: Status) -> Color {
    if status == Status::Primary {
        return theme.on_primary;
    }
    Painter::on(status_color(theme, status))
}

/// The surface colour made opaque (a glass theme's is translucent): what a
/// "cut out" rim or an unfilled glyph is painted with by default.
pub fn solid_surface(theme: &Theme) -> Color {
    let mixed = mix(theme.page, theme.surface, clamp01(theme.surface.a));
    Color::new(mixed.r, mixed.g, mixed.b, 1.0)
}

/// A band of light (clear, colour, clear) centred on cx and cut to [lo, hi]:
/// a sheen crossing a bar, a shimmer crossing a placeholder. It is cut by
/// arithmetic instead of a clip rectangle, so it costs no draw call.
pub fn draw_sweep(
    list: &DrawList,
    cx: f32,
    half_width: f32,
    lo: f32,
    hi: f32,
    y: f32,
    height: f32,
    color: Color,
) {
    if half_width <= 0.0 {
        return;
    }
    // Each half is a gradient; where the track cuts it, the alpha at the cut
    // is the one the uncut gradient would have had there.
    let piece = |x0: f32, x1: f32, a0: f32, a1: f32| {
        let from = x0.max(lo);
        let to = x1.min(hi);
        if to - from < 0.5 {
            return;
        }
        let t0 = (from - x0) / (x1 - x0);
        let t1 = (to - x0) / (x1 - x0);
        list.gradient_rect_h(
            Rect::new(from, y, to - from, height),
            0.0,
            color.with_alpha(lerp(a0, a1, t0)),
            color.with_alpha(lerp(a0, a1, t1)),
        );
    };
    piece(cx - half_width, cx, 0.0, 1.0);
    piece(cx, cx + half_width, 1.0, 0.0);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProgressMode {
    /// one value, 0..1
    #[default]
    Determinate,
    /// "working": a segment that travels
    Indeterminate,
    /// two values: played and loaded
    Buffered,
    /// N steps that fill one after the other
    Segmented,
}

impl ProgressMode {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [
        Self::Determinate,
        Self::Indeterminate,
        Self::Buffered,
        Self::Segmented,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrackStyle {
    /// the theme's sunken surface
    #[default]
    Well,
    /// a faint plain fill
    Flat,
    /// the fill alone
    None,
}

impl TrackStyle {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Well, Self::Flat, Self::None];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RadiusSource {
    /// the theme's control radius
    #[default]
    Theme,
    /// half the height
    Pill,
    /// none
    Square,
    /// style.radius
    Custom,
}

impl RadiusSource {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Theme, Self::Pill, Self::Square, Self::Custom];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LabelPlacement {
    /// label left and percentage right, on a line over the bar
    #[default]
    Above,
    /// after the bar, on its centre line
    Right,
    /// centred in the bar, recoloured where the fill is under it
    Inside,
    None,
}

impl LabelPlacement {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Above, Self::Right, Self::Inside, Self::None];
}

#[derive(Clone, Copy)]
pub struct ProgressBarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub mode: ProgressMode,
    /// of the bar itself; the bounds also hold the text
    pub height: f32,
    pub radius_source: RadiusSource,
    /// used by RadiusSource::custom
    pub radius: f32,
    /// ProgressMode::segmented
    pub segments: i32,
    /// between segments
    pub segment_gap: f32,
    /// label and percentage
    pub text_size: f32,
    /// between the text and the bar
    pub text_gap: f32,
    pub track: TrackStyle,
    /// the fill's colour
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// how strong the loaded part is
    pub buffer_alpha: f32,
    /// a band of light crossing the fill
    pub sheen: bool,
    /// seconds per crossing
    pub sheen_period: f32,
    /// a glow when the value reaches 1
    pub finish_flash: bool,
    pub placement: LabelPlacement,
    /// show the value as "64%"
    pub percent: bool,
    /// indeterminate: seconds per crossing
    pub travel_period: f32,
    /// ... and the segment's share of the track
    pub travel_width: f32,
}

impl Default for ProgressBarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            mode: ProgressMode::Determinate,
            height: 14.0,
            radius_source: RadiusSource::Theme,
            radius: 6.0,
            segments: 5,
            segment_gap: 6.0,
            text_size: 20.0,
            text_gap: 10.0,
            track: TrackStyle::Well,
            status: Status::Accent,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            buffer_alpha: 0.35,
            sheen: false,
            sheen_period: 2.2,
            finish_flash: true,
            placement: LabelPlacement::Above,
            percent: true,
            travel_period: 1.6,
            travel_width: 0.32,
        }
    }
}

/// A horizontal bar.
///
///   ui::ProgressBar bar;
///   bar.style.theme = theme;
///   bar.label = "Downloading";
///   bar.set_bounds({96, 400, 480, 44});
///   bar.set_value(0.64f);     // eases there
///   bar.update(dt);
///   bar.draw(canvas);
#[derive(Clone)]
pub struct ProgressBar {
    pub style: ProgressBarStyle,
    pub label: String,
    bounds: Rect,
    value: Bounce,
    buffer: Bounce,
    flash: Pulse,
    phase: f32,
}

impl Default for ProgressBar {
    fn default() -> Self {
        Self {
            style: ProgressBarStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 400.0, 44.0),
            value: Bounce::default(),
            buffer: Bounce::default(),
            flash: Pulse::default(),
            phase: 0.0,
        }
    }
}

impl ProgressBar {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// 0..1. snap skips the easing (use it when the bar appears).
    pub fn set_value(&mut self, value: f32, snap: bool) {
        let before = self.value.target;
        let now = snap_or_set(&mut self.value, value, snap);
        if !snap && now >= 1.0 && before < 1.0 {
            self.flash.trigger(1.0);
        }
    }

    pub fn set_buffer(&mut self, value: f32, snap: bool) {
        snap_or_set(&mut self.buffer, value, snap);
    }

    pub fn value(&self) -> f32 {
        self.value.target
    }

    /// The eased value: what is drawn right now.
    pub fn shown(&self) -> f32 {
        clamp01(self.value.value)
    }

    pub fn update(&mut self, dt: f32) {
        ease(&mut self.value, dt, &self.style.base);
        ease(&mut self.buffer, dt, &self.style.base);
        self.flash.update(dt, 2.6);
        // Wrapped where every period divides it, so the travel never jumps.
        self.phase = (self.phase + dt) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let value = self.shown();
        let busy = self.style.mode == ProgressMode::Indeterminate;
        let ink = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            status_color(theme, self.style.status)
        };
        let on_ink = if self.style.color.a > 0.0 {
            Painter::on(self.style.color)
        } else {
            status_ink(theme, self.style.status)
        };
        let mut number = String::new();
        if self.style.percent && !busy {
            number = format!("{}%", (value * 100.0).round() as i64 as i32);
        }
        let size = self.style.text_size;
        let mut bar = Rect::new(
            self.bounds.x,
            self.bounds.cy() - self.style.height * 0.5,
            self.bounds.w,
            self.style.height,
        );
        if self.style.placement == LabelPlacement::Above {
            bar.y = self.bounds.y + self.bounds.h - self.style.height;
            let baseline = bar.y - self.style.text_gap;
            let mut room = self.bounds.w;
            if !number.is_empty() {
                room -= paint.label(
                    &number,
                    self.bounds.x + self.bounds.w,
                    baseline,
                    size,
                    theme.text,
                    Align::Right,
                ) + 16.0;
            }
            if !self.label.is_empty() {
                paint.label(
                    &fit_label(&paint, &self.label, size, room.max(40.0)),
                    self.bounds.x,
                    baseline,
                    size,
                    theme.text_muted,
                    Align::Left,
                );
            }
        } else if self.style.placement == LabelPlacement::Right {
            // The room is measured with the widest number, so the bar does not
            // change length as the digits do.
            let baseline = self.bounds.cy() + size * 0.35;
            let mut right = self.bounds.x + self.bounds.w;
            let mut reserve: f32 = 0.0;
            if !number.is_empty() {
                paint.label(&number, right, baseline, size, theme.text, Align::Right);
                reserve = paint.label_width("100%", size);
                right -= reserve + 12.0;
            }
            if !self.label.is_empty() {
                let width = paint.label(
                    &self.label,
                    right,
                    baseline,
                    size,
                    theme.text_muted,
                    Align::Right,
                );
                reserve += width + (if reserve > 0.0 { 12.0 } else { 0.0 });
            }
            if reserve > 0.0 {
                bar.w = (self.bounds.w - reserve - self.style.text_gap).max(8.0);
            }
        }
        let radius = bar_radius(theme, self.style.radius_source, self.style.radius, bar.h);
        let inset = fill_inset(theme, self.style.track);
        let inner_radius = (radius - inset).max(0.0);
        if self.style.finish_flash && self.flash.value > 0.01 {
            list.glow(bar, radius, 16.0, ink.with_alpha(0.55 * self.flash.value));
        }
        let mut split = bar.x; // where the fill ends, for the text inside the bar
        if self.style.mode == ProgressMode::Segmented {
            let count = self.style.segments.max(1);
            let width = (bar.w - self.style.segment_gap * (count - 1) as f32) / count as f32;
            for i in 0..count {
                let cell = Rect::new(
                    bar.x + i as f32 * (width + self.style.segment_gap),
                    bar.y,
                    width,
                    bar.h,
                );
                draw_track(&paint, self.style.track, cell, radius);
                let part = clamp01(value * count as f32 - i as f32);
                let mut filled = cell.inset(inset);
                filled.w *= part;
                draw_fill(canvas, &paint, filled, inner_radius, ink);
                if part > 0.0 {
                    split = filled.x + filled.w;
                }
            }
        } else {
            draw_track(&paint, self.style.track, bar, radius);
            let in_ = bar.inset(inset);
            if busy && self.style.base.reduced_motion {
                // No travel: the whole track breathes instead.
                draw_fill(
                    canvas,
                    &paint,
                    in_,
                    inner_radius,
                    ink.with_alpha(0.3 + 0.45 * breathe(self.phase, 2.4)),
                );
            } else if busy {
                let period = self.style.travel_period.max(0.1);
                let half = self.style.travel_width * 0.5;
                // Half eased, half linear: a fully eased segment would spend
                // most of its time out of sight at the two ends.
                let t = fract(self.phase / period);
                let centre = lerp(-half, 1.0 + half, 0.5 * (t + cubic_in_out(t)));
                let from = clamp01(centre - half);
                let to = clamp01(centre + half);
                draw_fill(
                    canvas,
                    &paint,
                    Rect::new(in_.x + in_.w * from, in_.y, in_.w * (to - from), in_.h),
                    inner_radius,
                    ink,
                );
            } else {
                if self.style.mode == ProgressMode::Buffered {
                    let loaded = Rect::new(in_.x, in_.y, in_.w * clamp01(self.buffer.value), in_.h);
                    if loaded.w >= 1.0 {
                        paint.fill(
                            loaded,
                            inner_radius.min(loaded.w * 0.5),
                            ink.with_alpha(self.style.buffer_alpha),
                        );
                    }
                }
                let filled = Rect::new(in_.x, in_.y, in_.w * value, in_.h);
                draw_fill(canvas, &paint, filled, inner_radius, ink);
                split = filled.x + filled.w;
                if self.style.sheen && !self.style.base.reduced_motion && filled.w > 24.0 {
                    let half = (bar.w * 0.12).max(36.0);
                    let t = fract(self.phase / self.style.sheen_period.max(0.1));
                    let centre = lerp(filled.x - half, filled.x + filled.w + half, t);
                    // Stay clear of the round ends: a band has square corners.
                    let edge = inner_radius.min(filled.w * 0.5) * 0.6;
                    draw_sweep(
                        list,
                        centre,
                        half,
                        filled.x + edge,
                        filled.x + filled.w - edge,
                        filled.y,
                        filled.h,
                        WHITE.with_alpha(0.34),
                    );
                }
            }
        }
        if self.style.placement == LabelPlacement::Inside && bar.h >= 18.0 {
            let mut text = self.label.clone();
            if !number.is_empty() {
                text.push_str(&format!(
                    "{}{}",
                    if text.is_empty() { "" } else { "  " },
                    number
                ));
            }
            let fitted = size.min(bar.h - 6.0);
            let baseline = bar.cy() + fitted * 0.35;
            split = split.max(bar.x).min(bar.x + bar.w);
            // The same text twice, each copy cut to its side of the fill's edge,
            // so every letter reads on what is under it.
            if split - bar.x > 0.5 {
                list.push_clip(Rect::new(bar.x, bar.y - 4.0, split - bar.x, bar.h + 8.0));
                paint.label(&text, bar.cx(), baseline, fitted, on_ink, Align::Center);
                list.pop_clip();
            }
            if bar.x + bar.w - split > 0.5 {
                list.push_clip(Rect::new(
                    split,
                    bar.y - 4.0,
                    bar.x + bar.w - split,
                    bar.h + 8.0,
                ));
                paint.label(&text, bar.cx(), baseline, fitted, theme.text, Align::Center);
                list.pop_clip();
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RingCaps {
    /// round where the theme is round, flat where it is square
    #[default]
    Theme,
    Round,
    Flat,
}

impl RingCaps {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Theme, Self::Round, Self::Flat];
}

#[derive(Clone, Copy)]
pub struct ProgressRingStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub mode: ProgressMode,
    pub thickness: f32,
    /// radians, clockwise from 12 o'clock
    pub start_angle: f32,
    /// the whole track; less than a turn gives a gauge
    pub sweep: f32,
    /// ProgressMode::segmented
    pub segments: i32,
    /// pixels between segments
    pub segment_gap: f32,
    /// marks inside the ring; 0 for none
    pub ticks: i32,
    pub caps: RingCaps,
    pub track: TrackStyle,
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// the leading half takes a second colour
    pub two_tone: bool,
    /// ... this one
    pub status_to: Status,
    /// alpha > 0 overrides status_to
    pub color_to: Color,
    pub buffer_alpha: f32,
    /// the value as a number in the middle
    pub percent: bool,
    /// 0: sized from the ring
    pub text_size: f32,
    /// 0: sized from the ring
    pub label_size: f32,
    /// indeterminate: seconds per turn
    pub spin_period: f32,
}

impl Default for ProgressRingStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            mode: ProgressMode::Determinate,
            thickness: 12.0,
            start_angle: 0.0,
            sweep: TAU,
            segments: 8,
            segment_gap: 5.0,
            ticks: 0,
            caps: RingCaps::Theme,
            track: TrackStyle::Well,
            status: Status::Accent,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            two_tone: false,
            status_to: Status::Primary,
            color_to: Color::new(0.0, 0.0, 0.0, 0.0),
            buffer_alpha: 0.35,
            percent: true,
            text_size: 0.0,
            label_size: 0.0,
            spin_period: 1.4,
        }
    }
}

/// A ring: the same modes as the bar, drawn with arcs.
#[derive(Clone)]
pub struct ProgressRing {
    pub style: ProgressRingStyle,
    /// a small line under the number
    pub label: String,
    /// replaces the number and the label
    pub center: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    bounds: Rect,
    value: Bounce,
    buffer: Bounce,
    phase: f32,
}

impl Default for ProgressRing {
    fn default() -> Self {
        Self {
            style: ProgressRingStyle::default(),
            label: String::new(),
            center: None,
            bounds: Rect::new(0.0, 0.0, 120.0, 120.0),
            value: Bounce::default(),
            buffer: Bounce::default(),
            phase: 0.0,
        }
    }
}

impl ProgressRing {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_value(&mut self, value: f32, snap: bool) {
        snap_or_set(&mut self.value, value, snap);
    }

    pub fn set_buffer(&mut self, value: f32, snap: bool) {
        snap_or_set(&mut self.buffer, value, snap);
    }

    pub fn value(&self) -> f32 {
        self.value.target
    }

    pub fn shown(&self) -> f32 {
        clamp01(self.value.value)
    }

    pub fn update(&mut self, dt: f32) {
        ease(&mut self.value, dt, &self.style.base);
        ease(&mut self.buffer, dt, &self.style.base);
        self.phase = (self.phase + dt) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let diameter = self.bounds.w.min(self.bounds.h);
        if diameter < 8.0 {
            return;
        }
        let cx = self.bounds.cx();
        let cy = self.bounds.cy();
        let outer = diameter * 0.5;
        let thickness = self.style.thickness.min(outer * 0.6);
        let total = self.style.sweep.max(0.1).min(TAU);
        let full = total >= TAU - 0.01;
        let round = self.style.caps == RingCaps::Round
            || self.style.caps == RingCaps::Theme && rounded(theme);
        let value = self.shown();
        let ink = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            status_color(theme, self.style.status)
        };
        let lit = theme.style == SurfaceStyle::Glow;
        let fill_arc = |start: f32, sweep: f32, color: Color, caps: bool| {
            if sweep <= 0.002 {
                return;
            }
            if lit {
                list.arc(
                    cx,
                    cy,
                    outer + 5.0,
                    thickness + 10.0,
                    start,
                    sweep,
                    color.with_alpha(0.2),
                    caps,
                );
            }
            list.arc(cx, cy, outer, thickness, start, sweep, color, caps);
        };
        if self.style.mode == ProgressMode::Segmented {
            let count = self.style.segments.max(1);
            let gap = self.style.segment_gap / (outer - thickness * 0.5).max(1.0);
            let each = (total - gap * (if full { count } else { count - 1 }) as f32) / count as f32;
            for i in 0..count {
                let start = self.style.start_angle
                    + (if full { gap * 0.5 } else { 0.0 })
                    + i as f32 * (each + gap);
                // Short segments keep flat ends: round caps would close the gaps.
                draw_ring_track(
                    canvas,
                    theme,
                    self.style.track,
                    cx,
                    cy,
                    outer,
                    thickness,
                    start,
                    each,
                    false,
                );
                let part = clamp01(value * count as f32 - i as f32);
                fill_arc(start, each * part, ink, false);
            }
        } else {
            draw_ring_track(
                canvas,
                theme,
                self.style.track,
                cx,
                cy,
                outer,
                thickness,
                self.style.start_angle,
                total,
                round,
            );
            if self.style.mode == ProgressMode::Indeterminate {
                if self.style.base.reduced_motion {
                    fill_arc(
                        self.style.start_angle,
                        total * 0.3,
                        ink.with_alpha(0.35 + 0.65 * breathe(self.phase, 2.4)),
                        round,
                    );
                } else {
                    // The head runs ahead, then the tail catches up: the arc
                    // stretches and shrinks while the whole thing turns.
                    let turns = self.phase / self.style.spin_period.max(0.1);
                    let cycle = turns * 0.7;
                    let k = fract(cycle);
                    let head = cubic_in_out((k * 2.0).min(1.0));
                    let tail = cubic_in_out((k * 2.0 - 1.0).max(0.0));
                    let base = fract(turns + 0.72 * cycle.floor());
                    fill_arc(
                        self.style.start_angle + (base + 0.72 * tail) * TAU,
                        (0.08 + 0.72 * (head - tail)) * TAU,
                        ink,
                        round,
                    );
                }
            } else {
                if self.style.mode == ProgressMode::Buffered {
                    fill_arc(
                        self.style.start_angle,
                        total * clamp01(self.buffer.value),
                        ink.with_alpha(self.style.buffer_alpha),
                        round,
                    );
                }
                let sweep = total * value;
                if self.style.two_tone {
                    // Two arcs read as a gradient: the second colour over the
                    // whole value, then the first over its trailing half, so its
                    // round end laps onto the second.
                    fill_arc(
                        self.style.start_angle,
                        sweep,
                        if self.style.color_to.a > 0.0 {
                            self.style.color_to
                        } else {
                            status_color(theme, self.style.status_to)
                        },
                        round,
                    );
                    fill_arc(self.style.start_angle, sweep * 0.5, ink, round);
                } else {
                    fill_arc(self.style.start_angle, sweep, ink, round);
                }
            }
        }
        if self.style.ticks > 0 {
            let marks = if full {
                self.style.ticks
            } else {
                self.style.ticks + 1
            };
            let far = outer - thickness - 5.0;
            let near = far - (diameter * 0.05).max(5.0);
            for i in 0..marks {
                let along = i as f32 / self.style.ticks as f32;
                let angle = self.style.start_angle + total * along;
                let sx = angle.sin();
                let sy = -angle.cos();
                let passed = along <= value + 0.001 && value > 0.0;
                list.line(
                    cx + sx * near,
                    cy + sy * near,
                    cx + sx * far,
                    cy + sy * far,
                    2.0,
                    if passed {
                        ink
                    } else {
                        theme.text_muted.with_alpha(0.45)
                    },
                );
            }
        }
        let hole = outer - thickness - (if self.style.ticks > 0 { 12.0 } else { 0.0 });
        if self.center.is_some() {
            let side = (hole * 1.414 - 8.0).max(0.0);
            (self.center.as_ref().unwrap())(
                canvas,
                Rect::new(cx - side * 0.5, cy - side * 0.5, side, side),
                value,
            );
            return;
        }
        let numbered = self.style.percent && self.style.mode != ProgressMode::Indeterminate;
        if !numbered && self.label.is_empty() {
            return;
        }
        let mut size = if self.style.text_size > 0.0 {
            self.style.text_size
        } else {
            diameter * 0.25
        };
        let small = if self.style.label_size > 0.0 {
            self.style.label_size
        } else {
            (diameter * 0.13).max(14.0)
        };
        let mut number = String::new();
        if numbered {
            number = format!("{}%", (value * 100.0).round() as i64 as i32);
            // Measured with the widest text so the size does not change at 100.
            let widest = paint.label_width("100%", size);
            let room = hole * 1.7;
            if widest > room {
                size *= room / widest;
            }
        }
        // The label's line is below the centre, where the hole is narrower. A
        // label that does not fit there whole is left out: three dots under a
        // number say nothing.
        let let_go = size * 0.12 + small * 1.35;
        let chord = 2.0 * (hole * hole - let_go * let_go).max(0.0).sqrt() - 6.0;
        if numbered && !self.label.is_empty() && paint.label_width(&self.label, small) <= chord {
            paint.label(
                &number,
                cx,
                cy + size * 0.12,
                size,
                theme.text,
                Align::Center,
            );
            paint.label(
                &self.label,
                cx,
                cy + size * 0.12 + small * 1.35,
                small,
                theme.text_muted,
                Align::Center,
            );
        } else if numbered {
            paint.label(
                &number,
                cx,
                cy + size * 0.35,
                size,
                theme.text,
                Align::Center,
            );
        } else {
            paint.label(
                &fit_label(&paint, &self.label, small, hole * 1.7),
                cx,
                cy + small * 0.35,
                small,
                theme.text_muted,
                Align::Center,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpinnerKind {
    /// a rotating arc whose length breathes
    #[default]
    Arc,
    /// three dots bouncing in turn
    Dots,
    /// equaliser bars
    Bars,
    /// dots on a circle, fading in sequence
    Orbit,
}

impl SpinnerKind {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Arc, Self::Dots, Self::Bars, Self::Orbit];
}

#[derive(Clone, Copy)]
pub struct SpinnerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: SpinnerKind,
    /// 0: the smaller side of the bounds
    pub size: f32,
    /// arc only; 0: sized from the spinner
    pub thickness: f32,
    /// multiplies every rate
    pub speed: f32,
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// arc only: a faint ring under it
    pub track: bool,
}

impl Default for SpinnerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: SpinnerKind::Arc,
            size: 0.0,
            thickness: 0.0,
            speed: 1.0,
            status: Status::Accent,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            track: true,
        }
    }
}

/// "Working, for an unknown time." With reduced motion it stands still and
/// pulses slowly instead.
#[derive(Clone, Copy)]
pub struct Spinner {
    pub style: SpinnerStyle,
    bounds: Rect,
    spinning: bool,
    shown: Spring,
    phase: f32,
}

impl Default for Spinner {
    fn default() -> Self {
        Self {
            style: SpinnerStyle::default(),
            bounds: Rect::new(0.0, 0.0, 48.0, 48.0),
            spinning: true,
            shown: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            phase: 0.0,
        }
    }
}

impl Spinner {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// A stopped spinner fades out and draws nothing.
    pub fn set_spinning(&mut self, spinning: bool, snap: bool) {
        self.spinning = spinning;
        self.shown.target = if spinning { 1.0 } else { 0.0 };
        if snap {
            self.shown.snap(self.shown.target);
        }
    }

    pub fn spinning(&self) -> bool {
        self.spinning
    }

    pub fn update(&mut self, dt: f32) {
        self.shown.update(dt, self.style.base.omega().min(30.0));
        self.phase = (self.phase + dt * self.style.speed) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.shown.value <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let size = if self.style.size > 0.0 {
            self.style.size
        } else {
            self.bounds.w.min(self.bounds.h)
        };
        if size < 4.0 {
            return;
        }
        let cx = self.bounds.cx();
        let cy = self.bounds.cy();
        let ink = if self.style.color.a > 0.0 {
            self.style.color
        } else {
            status_color(theme, self.style.status)
        };
        let still = self.style.base.reduced_motion;
        // Standing still, it says "working" with a slow pulse instead.
        list.push_opacity(
            clamp01(self.shown.value)
                * (if still {
                    0.4 + 0.6 * breathe(self.phase / self.style.speed.max(0.01), 2.4)
                } else {
                    1.0
                }),
        );
        'done1: {
            match self.style.kind {
                SpinnerKind::Arc => {
                    let thickness = if self.style.thickness > 0.0 {
                        self.style.thickness
                    } else {
                        (size * 0.12).max(3.0)
                    };
                    let outer = size * 0.5;
                    let round = rounded(theme);
                    if self.style.track {
                        list.ring(cx, cy, outer, thickness, ink.with_alpha(0.18));
                    }
                    if still {
                        list.arc(cx, cy, outer, thickness, 0.0, TAU * 0.3, ink, round);
                        break 'done1;
                    }
                    let turns = self.phase * 0.9;
                    let cycle = self.phase * 0.65;
                    let k = fract(cycle);
                    let head = cubic_in_out((k * 2.0).min(1.0));
                    let tail = cubic_in_out((k * 2.0 - 1.0).max(0.0));
                    let base = fract(turns + 0.72 * cycle.floor());
                    list.arc(
                        cx,
                        cy,
                        outer,
                        thickness,
                        (base + 0.72 * tail) * TAU,
                        (0.06 + 0.72 * (head - tail)) * TAU,
                        ink,
                        round,
                    );
                }
                SpinnerKind::Dots => {
                    let radius = size * 0.13;
                    let pitch = size * 0.36;
                    for i in 0_i32..3 {
                        // Each dot is a ball that jumps a beat after its neighbour.
                        let beat = fract(self.phase * 1.25 - i as f32 * 0.16);
                        let jump = if still {
                            0.0
                        } else {
                            (beat * TAU).sin().max(0.0)
                        };
                        draw_dot(
                            canvas,
                            theme,
                            cx + (i - 1) as f32 * pitch,
                            cy + size * 0.16 - jump * size * 0.32,
                            radius,
                            ink.with_alpha(0.55 + 0.45 * jump),
                        );
                    }
                }
                SpinnerKind::Bars => {
                    const BARS: i32 = 4;
                    const RATES: [f32; 4] = [5.1, 7.3, 4.2, 6.4];
                    const REST: [f32; 4] = [0.55, 0.9, 0.4, 0.7];
                    let width = size * 0.16;
                    let pitch = size * 0.26;
                    let floor_y = cy + size * 0.42;
                    for i in 0..BARS {
                        let wave =
                            0.5 + 0.5 * (self.phase * RATES[i as usize] + i as f32 * 1.9).sin();
                        let height = size
                            * 0.84
                            * (if still {
                                REST[i as usize]
                            } else {
                                0.22 + 0.78 * wave
                            });
                        let bar = Rect::new(
                            cx + (i as f32 - 1.5) * pitch - width * 0.5,
                            floor_y - height,
                            width,
                            height,
                        );
                        list.rounded_rect(
                            bar,
                            if rounded(theme) {
                                theme.radius.min(width * 0.5)
                            } else {
                                0.0
                            },
                            ink,
                        );
                    }
                }
                SpinnerKind::Orbit => {
                    const DOTS: i32 = 8;
                    let orbit = size * 0.38;
                    for i in 0..DOTS {
                        let along = i as f32 / DOTS as f32;
                        // How long ago the lit position passed this dot, 0..1 of a turn.
                        let behind = if still {
                            0.5
                        } else {
                            fract(self.phase * 1.1 - along)
                        };
                        let glow = (1.0 - behind) * (1.0 - behind);
                        let angle = along * TAU;
                        draw_dot(
                            canvas,
                            theme,
                            cx + angle.sin() * orbit,
                            cy - angle.cos() * orbit,
                            size * (0.06 + 0.04 * glow),
                            ink.with_alpha(0.16 + 0.84 * glow),
                        );
                    }
                }
            }
        }
        list.pop_opacity();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeterShape {
    /// a bar
    #[default]
    Linear,
    /// a 270 degree arc with the value in the middle
    Radial,
}

impl MeterShape {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Linear, Self::Radial];
}

#[derive(Clone)]
pub struct MeterStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub shape: MeterShape,
    /// from here the level is in the warning zone
    pub warning_at: f32,
    /// ... and from here in the danger zone
    pub danger_at: f32,
    /// a thin scale beside the track in the zone colours
    pub zone_strip: bool,
    /// linear: the bar
    pub height: f32,
    /// radial: the arc
    pub thickness: f32,
    /// linear: more than 0 draws that many lamps
    pub segments: i32,
    pub segment_gap: f32,
    pub radius_source: RadiusSource,
    /// RadiusSource::custom
    pub radius: f32,
    pub track: TrackStyle,
    /// a marker that stays at the highest recent level
    pub peak_hold: bool,
    /// how long it stays
    pub peak_seconds: f32,
    /// then how fast it falls, in levels per second
    pub peak_fall: f32,
    pub show_value: bool,
    /// the number shown is level * value_scale
    pub value_scale: f32,
    pub unit: String,
    /// linear: label and value; radial: the label
    pub text_size: f32,
    /// radial: the number; 0: sized from the gauge
    pub value_size: f32,
    pub text_gap: f32,
}

impl Default for MeterStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            shape: MeterShape::Linear,
            warning_at: 0.6,
            danger_at: 0.85,
            zone_strip: true,
            height: 16.0,
            thickness: 14.0,
            segments: 0,
            segment_gap: 4.0,
            radius_source: RadiusSource::Theme,
            radius: 4.0,
            track: TrackStyle::Well,
            peak_hold: true,
            peak_seconds: 1.2,
            peak_fall: 0.6,
            show_value: true,
            value_scale: 100.0,
            unit: "%".to_string(),
            text_size: 20.0,
            value_size: 0.0,
            text_gap: 10.0,
        }
    }
}

/// A level with an opinion: green, amber, red.
#[derive(Clone)]
pub struct Meter {
    pub style: MeterStyle,
    pub label: String,
    bounds: Rect,
    value: Bounce,
    ink: SpringColor,
    ink_set: bool,
    peak: f32,
    peak_age: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            style: MeterStyle::default(),
            label: String::new(),
            bounds: Rect::new(0.0, 0.0, 300.0, 48.0),
            value: Bounce::default(),
            ink: SpringColor::default(),
            ink_set: false,
            peak: 0.0,
            peak_age: 0.0,
        }
    }
}

impl Meter {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_value(&mut self, mut value: f32, snap: bool) {
        value = snap_or_set(&mut self.value, value, snap);
        if snap {
            self.peak = value;
            self.peak_age = 0.0;
            self.ink
                .snap(status_color(&self.style.base.theme, self.zone(value)));
            self.ink_set = true;
        }
    }

    pub fn value(&self) -> f32 {
        self.value.target
    }

    pub fn shown(&self) -> f32 {
        clamp01(self.value.value)
    }

    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Which zone a level is in: success, warning or danger.
    pub fn zone(&self, level: f32) -> Status {
        if level >= self.style.danger_at {
            return Status::Danger;
        }
        if level >= self.style.warning_at {
            return Status::Warning;
        }
        Status::Success
    }

    pub fn update(&mut self, dt: f32) {
        // A meter follows a live signal: it moves faster than a progress bar.
        self.value.update(
            dt,
            (self.style.base.omega() * 1.2).min(60.0),
            self.style.base.damping().max(0.9),
        );
        let level = self.shown();
        if level >= self.peak {
            self.peak = level;
            self.peak_age = 0.0;
        } else {
            self.peak_age += dt;
            if self.peak_age > self.style.peak_seconds {
                self.peak = level.max(self.peak - self.style.peak_fall * dt);
            }
        }
        let target = status_color(&self.style.base.theme, self.zone(level));
        if !self.ink_set {
            self.ink.snap(target);
        }
        self.ink_set = true;
        self.ink.target(target);
        self.ink.update(
            dt,
            if self.style.base.reduced_motion {
                60.0
            } else {
                14.0
            },
        );
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(
            canvas.list,
            canvas.fonts,
            &self.style.base.theme,
            canvas.glass,
        );
        if self.style.shape == MeterShape::Radial {
            self.draw_radial(canvas, &paint);
        } else {
            self.draw_linear(canvas, &paint);
        }
    }

    fn draw_linear(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let level = self.shown();
        let ink = if self.ink_set {
            self.ink.value(1.0)
        } else {
            status_color(theme, self.zone(level))
        };
        let strip = if self.style.zone_strip { 7.0 } else { 0.0 };
        // From the bottom of the bounds up: the zone strip, the bar, the text.
        let mut bar = Rect::new(
            self.bounds.x,
            self.bounds.y + self.bounds.h - strip - self.style.height,
            self.bounds.w,
            self.style.height,
        );
        let text = !self.label.is_empty() || self.style.show_value;
        if !text {
            bar.y = self.bounds.cy() - (self.style.height + strip) * 0.5;
        } else {
            let baseline = bar.y - self.style.text_gap;
            let mut room = self.bounds.w;
            if self.style.show_value {
                let number = format!(
                    "{}{}",
                    (level * self.style.value_scale).round() as i64 as i32,
                    &self.style.unit
                );
                room -= paint.label(
                    &number,
                    self.bounds.x + self.bounds.w,
                    baseline,
                    self.style.text_size,
                    theme.text,
                    Align::Right,
                ) + 16.0;
            }
            if !self.label.is_empty() {
                paint.label(
                    &fit_label(paint, &self.label, self.style.text_size, room.max(40.0)),
                    self.bounds.x,
                    baseline,
                    self.style.text_size,
                    theme.text_muted,
                    Align::Left,
                );
            }
        }
        let radius = bar_radius(theme, self.style.radius_source, self.style.radius, bar.h);
        let inset = fill_inset(theme, self.style.track);
        if self.style.segments > 0 {
            // Lamps: each one has the colour of the zone it stands in.
            let count = self.style.segments;
            let width = (bar.w - self.style.segment_gap * (count - 1) as f32) / count as f32;
            let peak_lamp = if self.style.peak_hold {
                (self.peak * count as f32).ceil() as i32 - 1
            } else {
                -1
            };
            for i in 0..count {
                let lamp = Rect::new(
                    bar.x + i as f32 * (width + self.style.segment_gap),
                    bar.y,
                    width,
                    bar.h,
                );
                let at = (i as f32 + 0.5) / count as f32;
                let own = status_color(theme, self.zone(at));
                let corner = radius.min(width.min(bar.h) * 0.3);
                let on = at <= level + 0.5 / count as f32 && level > 0.001;
                if on && theme.style == SurfaceStyle::Glow {
                    list.glow(lamp, corner, 8.0, own.with_alpha(0.45));
                }
                paint.fill(
                    lamp,
                    corner,
                    if on {
                        own
                    } else if i == peak_lamp {
                        own.with_alpha(0.6)
                    } else {
                        own.with_alpha(0.16)
                    },
                );
            }
        } else {
            draw_track(paint, self.style.track, bar, radius);
            let in_ = bar.inset(inset);
            draw_fill(
                canvas,
                paint,
                Rect::new(in_.x, in_.y, in_.w * level, in_.h),
                (radius - inset).max(0.0),
                ink,
            );
            if self.style.peak_hold && self.peak > 0.01 {
                // The marker fades once the level has caught up with it.
                let apart = clamp01((self.peak - level) * 30.0);
                let x = in_.x + in_.w * self.peak;
                list.rounded_rect(
                    Rect::new(x.min(in_.x + in_.w - 3.0), bar.y - 3.0, 3.0, bar.h + 6.0),
                    if rounded(theme) { 1.5 } else { 0.0 },
                    status_color(theme, self.zone(self.peak)).with_alpha(apart),
                );
            }
        }
        if self.style.zone_strip {
            let y = bar.y + bar.h + 4.0;
            let warn = bar.x + bar.w * clamp01(self.style.warning_at);
            let stop = bar.x + bar.w * clamp01(self.style.danger_at);
            let end = bar.x + bar.w;
            list.rounded_rect(
                Rect::new(bar.x, y, (warn - bar.x - 2.0).max(0.0), 3.0),
                0.0,
                theme.success.with_alpha(0.75),
            );
            list.rounded_rect(
                Rect::new(warn, y, (stop - warn - 2.0).max(0.0), 3.0),
                0.0,
                theme.warning.with_alpha(0.75),
            );
            list.rounded_rect(
                Rect::new(stop, y, (end - stop).max(0.0), 3.0),
                0.0,
                theme.danger.with_alpha(0.75),
            );
        }
    }

    fn draw_radial(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let diameter = self.bounds.w.min(self.bounds.h);
        if diameter < 16.0 {
            return;
        }
        let cx = self.bounds.cx();
        let cy = self.bounds.cy();
        let level = self.shown();
        let ink = if self.ink_set {
            self.ink.value(1.0)
        } else {
            status_color(theme, self.zone(level))
        };
        // Three quarters of a turn, open at the bottom, like a dial.
        const START: f32 = -0.75 * PI;
        const SWEEP: f32 = 1.5 * PI;
        let round = rounded(theme);
        let mut outer = diameter * 0.5;
        if self.style.zone_strip {
            let warn = SWEEP * clamp01(self.style.warning_at);
            let stop = SWEEP * clamp01(self.style.danger_at);
            let gap = 2.0 / outer;
            list.arc(
                cx,
                cy,
                outer,
                3.0,
                START,
                (warn - gap).max(0.0),
                theme.success.with_alpha(0.75),
                false,
            );
            list.arc(
                cx,
                cy,
                outer,
                3.0,
                START + warn,
                (stop - warn - gap).max(0.0),
                theme.warning.with_alpha(0.75),
                false,
            );
            list.arc(
                cx,
                cy,
                outer,
                3.0,
                START + stop,
                SWEEP - stop,
                theme.danger.with_alpha(0.75),
                false,
            );
            outer -= 8.0;
        }
        let thickness = self.style.thickness.min(outer * 0.6);
        draw_ring_track(
            canvas,
            theme,
            self.style.track,
            cx,
            cy,
            outer,
            thickness,
            START,
            SWEEP,
            round,
        );
        if level > 0.002 {
            if theme.style == SurfaceStyle::Glow {
                list.arc(
                    cx,
                    cy,
                    outer + 5.0,
                    thickness + 10.0,
                    START,
                    SWEEP * level,
                    ink.with_alpha(0.2),
                    round,
                );
            }
            list.arc(cx, cy, outer, thickness, START, SWEEP * level, ink, round);
        }
        if self.style.peak_hold && self.peak > 0.01 {
            let apart = clamp01((self.peak - level) * 30.0);
            let width = 4.0 / outer.max(1.0);
            list.arc(
                cx,
                cy,
                outer + 2.0,
                thickness + 4.0,
                START + (SWEEP * self.peak).min(SWEEP - width),
                width,
                status_color(theme, self.zone(self.peak)).with_alpha(apart),
                false,
            );
        }
        let hole = outer - thickness;
        if self.style.show_value {
            let number = format!("{}", (level * self.style.value_scale).round() as i64 as i32);
            let mut size = if self.style.value_size > 0.0 {
                self.style.value_size
            } else {
                diameter * 0.26
            };
            // Three digits are the widest this shows at the default scale.
            let widest = paint.label_width("000", size);
            if widest > hole * 1.5 {
                size *= hole * 1.5 / widest;
            }
            paint.label(
                &number,
                cx,
                cy + size * 0.3,
                size,
                theme.text,
                Align::Center,
            );
            if !self.style.unit.is_empty() {
                paint.label(
                    &self.style.unit,
                    cx,
                    cy + size * 0.3 + self.style.text_size * 1.2,
                    self.style.text_size * 0.9,
                    theme.text_muted,
                    Align::Center,
                );
            }
        }
        // The label sits in the opening at the bottom of the dial.
        if !self.label.is_empty() {
            paint.label(
                &fit_label(paint, &self.label, self.style.text_size, diameter * 0.9),
                cx,
                cy + diameter * 0.5 - 2.0,
                self.style.text_size,
                theme.text_muted,
                Align::Center,
            );
        }
    }
}

const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
/// A value should arrive a little slower than a focus ring does, and a level
/// that overshoots its target would be a lie: both are bounded here.
fn ease(value: &mut Bounce, dt: f32, style: &ComponentStyle) {
    value.update(
        dt,
        (style.omega() * 0.7).min(60.0),
        style.damping().max(0.85),
    );
}

fn fract(value: f32) -> f32 {
    value - value.floor()
}

fn lighten(c: Color, amount: f32) -> Color {
    mix(c, Color::new(1.0, 1.0, 1.0, c.a), amount)
}

fn darken(c: Color, amount: f32) -> Color {
    mix(c, Color::new(0.0, 0.0, 0.0, c.a), amount)
}

/// Themes whose wells have a thick frame: the fill sits inside it.
fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

/// Square languages get square dots and flat arc ends.
fn rounded(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}

fn bar_radius(theme: &Theme, source: RadiusSource, custom: f32, height: f32) -> f32 {
    // A bevelled well is always square; a round fill would not sit in it.
    if theme.style == SurfaceStyle::Bevel {
        return 0.0;
    }
    match source {
        RadiusSource::Pill => {
            return height * 0.5;
        }
        RadiusSource::Square => {
            return 0.0;
        }
        RadiusSource::Custom => {
            return custom.min(height * 0.5);
        }
        RadiusSource::Theme => {}
    }
    theme.radius.min(height * 0.5)
}

fn draw_track(paint: &Painter<'_>, track: TrackStyle, r: Rect, radius: f32) {
    if track == TrackStyle::Well {
        paint.well(r, radius, paint.theme().surface_high);
    } else if track == TrackStyle::Flat {
        paint.fill(r, radius, paint.theme().text_muted.with_alpha(0.2));
    }
}

fn fill_inset(theme: &Theme, track: TrackStyle) -> f32 {
    if track == TrackStyle::Well && framed(theme) {
        theme.border
    } else {
        0.0
    }
}

/// The filled part of a bar, in the theme's material.
fn draw_fill(canvas: &Canvas<'_>, paint: &Painter<'_>, r: Rect, radius: f32, color: Color) {
    if r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let theme = paint.theme();
    // A short fill keeps round ends by shrinking its radius with its width.
    let corner = radius.min(r.w.min(r.h) * 0.5);
    if theme.style == SurfaceStyle::Gloss {
        canvas
            .list
            .gradient_rect(r, corner, lighten(color, 0.25), darken(color, 0.15));
        canvas.list.gradient_rect(
            Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h * 0.45),
            corner,
            theme.light.with_alpha(color.a),
            theme.light.with_alpha(0.1 * color.a),
        );
        return;
    }
    if theme.style == SurfaceStyle::Glow {
        canvas.list.glow(r, corner, 12.0, color.with_alpha(0.5));
    }
    paint.fill(r, corner, color);
}

/// A dot in the theme's shape.
fn draw_dot(canvas: &Canvas<'_>, theme: &Theme, cx: f32, cy: f32, radius: f32, color: Color) {
    if rounded(theme) {
        canvas.list.circle(cx, cy, radius, color);
    } else {
        canvas.list.rounded_rect(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            0.0,
            color,
        );
    }
}

/// The track of a ring. A theme with borders outlines its wells: for an arc
/// that is a slightly larger arc in the outline colour underneath.
fn draw_ring_track(
    canvas: &Canvas<'_>,
    theme: &Theme,
    track: TrackStyle,
    cx: f32,
    cy: f32,
    outer: f32,
    thickness: f32,
    start: f32,
    sweep: f32,
    round: bool,
) {
    if track == TrackStyle::None {
        return;
    }
    let full = sweep >= TAU - 0.01;
    let stroke = |radius: f32, width: f32, color: Color| {
        if full {
            canvas.list.ring(cx, cy, radius, width, color);
        } else {
            canvas
                .list
                .arc(cx, cy, radius, width, start, sweep, color, round);
        }
    };
    if track == TrackStyle::Flat {
        stroke(outer, thickness, theme.text_muted.with_alpha(0.2));
        return;
    }
    let line = theme.border.min(3.0);
    if line > 0.0 && theme.outline.a > 0.0 {
        stroke(outer + line, thickness + 2.0 * line, theme.outline);
    }
    stroke(outer, thickness, theme.surface_high);
}

fn snap_or_set(spring: &mut Bounce, mut value: f32, snap: bool) -> f32 {
    value = clamp01(value);
    if snap {
        spring.snap(value);
    } else {
        spring.target = value;
    }
    value
}
