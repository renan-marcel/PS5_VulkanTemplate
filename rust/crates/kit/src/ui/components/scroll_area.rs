// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ScrollArea, scrolling for content of any kind.
//!
//! ListView and GridView scroll their own rows. ScrollArea scrolls whatever a
//! screen draws: the screen says how large the content is, draws it between
//! begin() and end() in the content's own coordinates (0, 0 is its top-left
//! corner), and asks the area to keep the focused thing in view.
//!
//!   ui::ScrollArea scroll;
//!   scroll.set_bounds(view);                          // where it is on screen
//!   scroll.set_content_size(view.w, 2400.0f);         // how large the content is
//!   ...
//!   scroll.handle(input, feedback);                   // the right stick scrolls
//!   scroll.reveal(card_rect);                         // when the focus moves
//!   scroll.update(dt);
//!   ...
//!   scroll.begin(canvas);                             // clip + transform
//!   for (const gfx::Rect &card : cards)               // content coordinates
//!   {
//!       canvas.list.push_opacity(scroll.visibility(card));
//!       draw_card(card);
//!       canvas.list.pop_opacity();
//!   }
//!   scroll.end(canvas);
//!   scroll.draw(canvas);                              // the thumbs
//!
//! to_screen() turns a content rectangle into where it is on screen now, which
//! is what a ui::FocusGroup wants for the items inside the area.

use crate::core::input::InputFrame;
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScrollAxes {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

impl ScrollAxes {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Vertical, Self::Horizontal, Self::Both];
}

#[derive(Clone, Copy)]
pub struct ScrollStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub axes: ScrollAxes,
    /// room reveal() keeps between its target and the view's edge
    pub margin: f32,
    /// pixels a second at full deflection of the right stick
    pub stick_speed: f32,
    /// the right stick scrolls
    pub stick: bool,
    /// content fades over this share of its own size where the view
    pub edge_fade: f32,
    /// cuts it (see visibility()); 0 turns it off
    /// the clip is this much larger than the bounds (rings, shadows)
    pub clip_bleed: f32,
    /// a position marker, only on an axis that overflows
    pub thumb: bool,
    pub thumb_width: f32,
    /// between the bounds and the thumb (it lies outside them)
    pub thumb_gap: f32,
    /// its smallest length
    pub thumb_min: f32,
    /// its opacity at rest; it brightens while the area moves
    pub thumb_idle: f32,
    /// it lies on a themed surface, not on the page
    pub on_panel: bool,
}

impl Default for ScrollStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            axes: ScrollAxes::Vertical,
            margin: 28.0,
            stick_speed: 1500.0,
            stick: true,
            edge_fade: 0.8,
            clip_bleed: 10.0,
            thumb: true,
            thumb_width: 5.0,
            thumb_gap: 9.0,
            thumb_min: 36.0,
            thumb_idle: 0.5,
            on_panel: false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct ScrollArea {
    pub style: ScrollStyle,
    bounds: Rect,
    content_w: f32,
    content_h: f32,
    x: Spring,
    y: Spring,
    /// brightens the thumb while the area moves
    activity: Pulse,
    /// the thumb's answer to a push against an end
    bump: Pulse,
    /// the stick is being held against an end
    against: bool,
    dt: f32,
}

impl Default for ScrollArea {
    fn default() -> Self {
        Self {
            style: ScrollStyle::default(),
            bounds: Rect::new(0.0, 0.0, 600.0, 400.0),
            content_w: 0.0,
            content_h: 0.0,
            x: Spring::default(),
            y: Spring::default(),
            activity: Pulse::default(),
            bump: Pulse::default(),
            against: false,
            dt: 1.0 / 60.0,
        }
    }
}

impl ScrollArea {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.clamp_targets();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The size of what is drawn between begin() and end(). An axis that does
    /// not scroll (see style.axes) never moves, whatever its size.
    pub fn set_content_size(&mut self, width: f32, height: f32) {
        self.content_w = width.max(0.0);
        self.content_h = height.max(0.0);
        self.clamp_targets();
    }

    pub fn content_width(&self) -> f32 {
        self.content_w
    }

    pub fn content_height(&self) -> f32 {
        self.content_h
    }

    /// Brings a rectangle of the content into view, with style.margin to
    /// spare, moving the least distance needed. snap skips the glide.
    pub fn reveal(&mut self, content_rect: Rect, snap: bool) {
        if self.scrolls_x() {
            self.x.target = revealed(
                self.x.target,
                content_rect.x,
                content_rect.w,
                self.bounds.w,
                self.style.margin,
            );
        }
        if self.scrolls_y() {
            self.y.target = revealed(
                self.y.target,
                content_rect.y,
                content_rect.h,
                self.bounds.h,
                self.style.margin,
            );
        }
        self.clamp_targets();
        if snap {
            self.x.snap(self.x.target);
            self.y.snap(self.y.target);
        }
    }

    pub fn scroll_to(&mut self, x: f32, y: f32, snap: bool) {
        self.x.target = x;
        self.y.target = y;
        self.clamp_targets();
        if snap {
            self.x.snap(self.x.target);
            self.y.snap(self.y.target);
        }
    }

    pub fn scroll_by(&mut self, dx: f32, dy: f32) {
        self.x.target += dx;
        self.y.target += dy;
        self.clamp_targets();
    }

    pub fn offset_x(&self) -> f32 {
        self.x.value
    }

    pub fn offset_y(&self) -> f32 {
        self.y.value
    }

    /// How far each axis can scroll (0 when the content fits).
    pub fn max_x(&self) -> f32 {
        if self.scrolls_x() {
            (self.content_w - self.bounds.w).max(0.0)
        } else {
            0.0
        }
    }

    pub fn max_y(&self) -> f32 {
        if self.scrolls_y() {
            (self.content_h - self.bounds.h).max(0.0)
        } else {
            0.0
        }
    }

    /// 0..1 along each axis, for a position read-out.
    pub fn progress_x(&self) -> f32 {
        let limit = self.max_x();
        if limit > 0.0 {
            clamp01(self.x.value / limit)
        } else {
            0.0
        }
    }

    pub fn progress_y(&self) -> f32 {
        let limit = self.max_y();
        if limit > 0.0 {
            clamp01(self.y.value / limit)
        } else {
            0.0
        }
    }

    pub fn to_screen(&self, content_rect: Rect) -> Rect {
        Rect::new(
            content_rect.x + self.bounds.x - self.x.value,
            content_rect.y + self.bounds.y - self.y.value,
            content_rect.w,
            content_rect.h,
        )
    }

    pub fn to_content(&self, screen_rect: Rect) -> Rect {
        Rect::new(
            screen_rect.x - self.bounds.x + self.x.value,
            screen_rect.y - self.bounds.y + self.y.value,
            screen_rect.w,
            screen_rect.h,
        )
    }

    /// The part of the content that is in view, in content coordinates.
    pub fn visible(&self) -> Rect {
        Rect::new(self.x.value, self.y.value, self.bounds.w, self.bounds.h)
    }

    /// 0..1: how visible a content rectangle is. 1 inside the view; it falls
    /// to 0 as the rectangle leaves through an edge that has more content
    /// behind it. Multiply your content's opacity by it for soft edges.
    pub fn visibility(&self, content_rect: Rect) -> f32 {
        if self.style.edge_fade <= 0.0 {
            return 1.0;
        }
        let on_screen = self.to_screen(content_rect);
        let mut amount: f32 = 1.0;
        if self.max_x() > 0.5 {
            amount = amount.min(shown(
                on_screen.x,
                on_screen.w,
                self.bounds.x,
                self.bounds.x + self.bounds.w,
                on_screen.w * self.style.edge_fade,
                self.x.value > 0.5,
                self.x.value < self.max_x() - 0.5,
            ));
        }
        if self.max_y() > 0.5 {
            amount = amount.min(shown(
                on_screen.y,
                on_screen.h,
                self.bounds.y,
                self.bounds.y + self.bounds.h,
                on_screen.h * self.style.edge_fade,
                self.y.value > 0.5,
                self.y.value < self.max_y() - 0.5,
            ));
        }
        amount
    }

    /// The right stick scrolls: changed while it moves the content, refused
    /// (once, softly) when it is pushed against an end. Everything else is
    /// none: the area has no focus of its own.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.style.stick {
            return Event::None;
        }
        // Squared, sign kept: a small tilt creeps, a full one runs.
        let sx = if self.scrolls_x() {
            input.stick2_x * input.stick2_x.abs()
        } else {
            0.0
        };
        let sy = if self.scrolls_y() {
            input.stick2_y * input.stick2_y.abs()
        } else {
            0.0
        };
        if sx == 0.0 && sy == 0.0 {
            self.against = false;
            return Event::None;
        }
        if self.max_x() <= 0.5 && self.max_y() <= 0.5 {
            return Event::None;
        } // everything is in view: the stick means nothing here
        let before_x = self.x.target;
        let before_y = self.y.target;
        self.scroll_by(
            sx * self.style.stick_speed * self.dt,
            sy * self.style.stick_speed * self.dt,
        );
        if self.x.target != before_x || self.y.target != before_y {
            self.against = false;
            self.activity.trigger(1.0);
            return Event::Changed;
        }
        // Held against an end: it answers once, then stays quiet.
        if self.against {
            return Event::None;
        }
        self.against = true;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.refuse,
            self.bounds.cx(),
            1.0,
            0.45,
        );
        if !self.style.base.reduced_motion {
            self.bump.trigger(1.0);
        }
        Event::Refused
    }

    pub fn update(&mut self, dt: f32) {
        self.dt = dt;
        self.clamp_targets();
        let omega = self.style.base.omega().max(14.0);
        self.x.update(dt, omega);
        self.y.update(dt, omega);
        if self.x.velocity.abs() > 4.0 || self.y.velocity.abs() > 4.0 {
            self.activity.trigger(1.0);
        }
        self.activity.update(dt, 2.5);
        self.bump.update(dt, 8.0);
    }

    /// Clips to the bounds and moves the origin to the content's top-left
    /// corner; end() undoes both. Draw the content between them.
    pub fn begin(&self, canvas: &Canvas<'_>) {
        canvas
            .list
            .push_clip(self.bounds.inset(-self.style.clip_bleed));
        canvas.list.push_transform(
            1.0,
            0.0,
            0.0,
            self.bounds.x - self.x.value,
            self.bounds.y - self.y.value,
        );
    }

    pub fn end(&self, canvas: &Canvas<'_>) {
        canvas.list.pop_transform();
        canvas.list.pop_clip();
    }

    /// The thumbs. Call it after end().
    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.style.thumb {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let base = if self.style.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        // The thumb brightens while the content moves and flashes in the focus
        // colour when the stick is pushed against an end.
        let lit = lerp(self.style.thumb_idle, 1.0, clamp01(self.activity.value));
        let focus = Color::new(theme.focus.r, theme.focus.g, theme.focus.b, 1.0);
        let thumb = mix(base.with_alpha(lit), focus, clamp01(self.bump.value));
        let w = self.style.thumb_width;
        let radius = if theme.corner == Corner::Round && theme.radius >= 4.0 {
            w * 0.5
        } else {
            0.0
        };
        if self.max_y() > 0.5 {
            let track = Rect::new(
                self.bounds.x + self.bounds.w + self.style.thumb_gap,
                self.bounds.y + 8.0,
                w,
                (self.bounds.h - 16.0).max(0.0),
            );
            let size = (track.h * self.bounds.h / self.content_h)
                .max(self.style.thumb_min.min(track.h))
                .min(track.h);
            list.rounded_rect(track, radius, base.with_alpha(0.16));
            list.rounded_rect(
                Rect::new(
                    track.x,
                    track.y + (track.h - size) * self.progress_y(),
                    w,
                    size,
                ),
                radius,
                thumb,
            );
        }
        if self.max_x() > 0.5 {
            let track = Rect::new(
                self.bounds.x + 8.0,
                self.bounds.y + self.bounds.h + self.style.thumb_gap,
                (self.bounds.w - 16.0).max(0.0),
                w,
            );
            let size = (track.w * self.bounds.w / self.content_w)
                .max(self.style.thumb_min.min(track.w))
                .min(track.w);
            list.rounded_rect(track, radius, base.with_alpha(0.16));
            list.rounded_rect(
                Rect::new(
                    track.x + (track.w - size) * self.progress_x(),
                    track.y,
                    size,
                    w,
                ),
                radius,
                thumb,
            );
        }
    }

    fn scrolls_x(&self) -> bool {
        self.style.axes != ScrollAxes::Vertical
    }

    fn scrolls_y(&self) -> bool {
        self.style.axes != ScrollAxes::Horizontal
    }

    fn clamp_targets(&mut self) {
        self.x.target = self.x.target.max(0.0).min(self.max_x());
        self.y.target = self.y.target.max(0.0).min(self.max_y());
    }
}

/// Moves `wanted` the least distance that brings [start, start + size) into a
/// view of `view`, with `margin` to spare. Something larger than the view
/// shows its start.
fn revealed(mut wanted: f32, start: f32, size: f32, view: f32, mut margin: f32) -> f32 {
    margin = margin.min(((view - size) * 0.5).max(0.0));
    if start + size + margin > wanted + view {
        wanted = start + size + margin - view;
    }
    if start - margin < wanted {
        wanted = start - margin;
    }
    wanted
}

/// How much of [start, start + size) on screen is inside [low, high), as an
/// opacity: it fades over `fade` pixels, and only toward an edge that hides
/// more content (`before`: there is content before `low`, `after`: after `high`).
fn shown(start: f32, size: f32, low: f32, high: f32, fade: f32, before: bool, after: bool) -> f32 {
    if size <= 0.0 || fade <= 0.0 {
        return 1.0;
    }
    let mut amount: f32 = 1.0;
    if before {
        amount = amount.min(clamp01((start + size - low) / fade));
    }
    if after {
        amount = amount.min(clamp01((high - start) / fade));
    }
    amount
}
