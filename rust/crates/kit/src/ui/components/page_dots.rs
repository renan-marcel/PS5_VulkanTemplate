// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: PageDots, where the player is in paged content.

use crate::core::input::{Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum PageDotsKind {
    /// one dot per page; the active one is larger and coloured
    #[default]
    Dots,
    /// short dashes; the active one is a longer pill
    Dashes,
    /// "3 / 8", the current number rolling
    Numbers,
}

impl PageDotsKind {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Dots, Self::Dashes, Self::Numbers];
}

#[derive(Clone, Copy)]
pub struct PageDotsStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: PageDotsKind,
    /// a dot's diameter
    pub dot_size: f32,
    /// dots that are not active are this share of it
    pub idle_scale: f32,
    /// a resting dash
    pub dash_width: f32,
    /// the active dash, and the active dot while it shows progress
    pub active_width: f32,
    /// of every dash
    pub dash_thickness: f32,
    /// between marks
    pub gap: f32,
    /// with more pages the marks at the ends shrink away
    pub max_visible: i32,
    /// where the marks sit in the bounds
    pub align: Align,
    /// numbers
    pub text_size: f32,
    /// drawn straight on the page: use the page's text colours
    pub on_page: bool,
    /// the theme's ring around the marks while focused
    pub focus_ring: bool,
    /// the active mark fills as the page's time runs
    pub show_progress: bool,
    /// seconds a page stays before the next one; 0 for never
    pub auto_advance: f32,
    /// past the last page comes the first
    pub wrap: bool,
    pub pitch_by_position: bool,
}

impl Default for PageDotsStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: PageDotsKind::Dots,
            dot_size: 14.0,
            idle_scale: 0.62,
            dash_width: 20.0,
            active_width: 44.0,
            dash_thickness: 6.0,
            gap: 12.0,
            max_visible: 9,
            align: Align::Center,
            text_size: 24.0,
            on_page: true,
            focus_ring: true,
            show_progress: true,
            auto_advance: 0.0,
            wrap: true,
            pitch_by_position: true,
        }
    }
}

/// The position in a set of pages, animated between positions. Give it the
/// number of pages and the current one; slide the content with value(). It can
/// turn the pages itself: on left and right through handle(), and after
/// style.auto_advance seconds, with the time left shown inside the active mark.
///
///   ui::PageDots dots;
///   dots.style.theme = theme;
///   dots.style.kind = ui::PageDotsKind::dashes;
///   dots.style.auto_advance = 6.0f;
///   dots.set_count(5);
///   dots.set_bounds({400, 880, 900, 30});
///   ...
///   if (dots.handle(input, feedback) == ui::Event::changed) show(dots.page());
///   dots.update(dt);
///   if (dots.take_advanced()) show(dots.page());   // it turned the page itself
///   strip_x = -dots.value() * page_width;
///   dots.draw(canvas);
#[derive(Clone, Copy)]
pub struct PageDots {
    pub style: PageDotsStyle,
    bounds: Rect,
    count: i32,
    page: i32,
    focused: bool,
    paused: bool,
    advanced: bool,
    progress: f32,
    value: Bounce,
    focus_amount: Spring,
    refusal: Pulse,
}

impl Default for PageDots {
    fn default() -> Self {
        Self {
            style: PageDotsStyle::default(),
            bounds: Rect::new(0.0, 0.0, 400.0, 30.0),
            count: 0,
            page: 0,
            focused: false,
            paused: false,
            advanced: false,
            progress: 0.0,
            value: Bounce::default(),
            focus_amount: Spring::default(),
            refusal: Pulse::default(),
        }
    }
}

impl PageDots {
    pub fn set_count(&mut self, count: i32) {
        self.count = count.max(0);
        self.page = self.page.max(0).min((self.count - 1).max(0));
        self.value.snap(self.page as f32);
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    pub fn page(&self) -> i32 {
        self.page
    }

    /// Goes to a page without sound and restarts its time. snap skips the glide.
    pub fn set_page(&mut self, page: i32, snap: bool) {
        if self.count <= 0 {
            return;
        }
        let next = page.max(0).min(self.count - 1);
        if next != self.page {
            self.progress = 0.0;
        }
        self.page = next;
        self.value.target = self.page as f32;
        if snap {
            self.value.snap(self.value.target);
        }
    }

    /// The page as an animated number: 1.4 is between pages 1 and 2.
    pub fn value(&self) -> f32 {
        self.value.value
    }

    /// How much of the page's time has run, 0..1.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// For screens that keep the time themselves (a video, a download):
    /// leave style.auto_advance at 0 and set the fill here.
    pub fn set_progress(&mut self, progress: f32) {
        self.progress = clamp01(progress);
    }

    /// Stops the auto-advance clock, for instance while the player is choosing.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// True once after update() turned the page by itself.
    pub fn take_advanced(&mut self) -> bool {
        let advanced = self.advanced;
        self.advanced = false;
        advanced
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Left and right turn the page.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if input.nav != Direction::Left && input.nav != Direction::Right {
            return Event::None;
        }
        let x = self.bounds.cx();
        let mut next = self.page + (if input.nav == Direction::Right { 1 } else { -1 });
        if (next < 0 || next >= self.count)
            && self.style.wrap
            && !input.nav_repeat
            && self.count > 1
        {
            next = (next + self.count) % self.count;
        }
        if next < 0 || next >= self.count || next == self.page {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.set_page(next, false);
        let along = if self.count > 1 {
            self.page as f32 / (self.count - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.page,
            x,
            if self.style.pitch_by_position {
                lerp(0.96, 1.06, along)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    pub fn update(&mut self, dt: f32) {
        if self.style.auto_advance > 0.0 && !self.paused && self.count > 1 {
            self.progress += dt / self.style.auto_advance;
            if self.progress >= 1.0 {
                if self.page + 1 < self.count || self.style.wrap {
                    self.set_page((self.page + 1) % self.count, false);
                    self.progress = 0.0;
                    self.advanced = true;
                } else {
                    self.progress = 1.0; // the last page stays, full
                }
            }
        }
        self.value.target = self.page as f32;
        self.value.update(
            dt,
            self.style.base.omega().max(14.0),
            self.style.base.damping().max(0.72),
        );
        self.focus_amount.target = if self.focused { 1.0 } else { 0.0 };
        self.focus_amount.update(dt, 18.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.count <= 0 {
            return;
        }
        let theme = &self.style.base.theme;
        let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
        let strong = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let muted = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        // Stroke-drawn languages keep their primary for strokes; their marks are
        // read by the text colour, like everything else filled there.
        let active = if theme.style == SurfaceStyle::Sketch {
            strong
        } else {
            theme.primary
        };
        if self.style.kind == PageDotsKind::Numbers {
            self.draw_numbers(canvas, &paint, strong, muted, active);
        } else {
            self.draw_marks(canvas, &paint, muted.with_alpha(0.45), active);
        }
    }

    fn draw_marks(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, idle: Color, active: Color) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let dashes = self.style.kind == PageDotsKind::Dashes;
        let timed =
            self.style.show_progress && (self.style.auto_advance > 0.0 || self.progress > 0.0);
        let value = self.value.value;
        // With more pages than fit, a window of marks follows the active one and
        // the marks at its ends shrink: "there is more this way".
        let visible = self.style.max_visible.max(3);
        let windowed = self.count > visible;
        let half = (visible - 1) as f32 * 0.5;
        let last = (self.count - 1) as f32;
        let centre = if windowed {
            value.max(half).min(last - half)
        } else {
            last * 0.5
        };
        #[derive(Clone, Copy, Default)]
        struct Mark {
            w: f32,
            h: f32,
            scale: f32,
            weight: f32,
        }

        let mut marks = vec![Mark::default(); self.count as usize];
        let mut total: f32 = 0.0;
        let mut tallest: f32 = 0.0;
        for i in 0..self.count {
            let before = if i > 0 {
                marks[(i - 1) as usize].scale
            } else {
                0.0
            };
            let mark = &mut marks[i as usize];
            let position = i as f32;
            let distance = (position - centre).abs();
            mark.scale = 1.0;
            if windowed {
                mark.scale = clamp01(half + 1.0 - distance);
                let more = if position < centre {
                    centre - half > 0.01
                } else {
                    centre + half < last - 0.01
                };
                if more {
                    mark.scale *= lerp(1.0, 0.55, clamp01(distance - (half - 1.0)));
                }
            }
            mark.weight = clamp01(1.0 - (value - position).abs());
            if dashes {
                mark.w = lerp(self.style.dash_width, self.style.active_width, mark.weight);
                mark.h = self.style.dash_thickness;
            } else {
                let rest = self.style.dot_size * self.style.idle_scale;
                mark.w = lerp(
                    rest,
                    if timed {
                        self.style.active_width
                    } else {
                        self.style.dot_size
                    },
                    mark.weight,
                );
                mark.h = lerp(rest, self.style.dot_size, mark.weight);
            }
            mark.w *= mark.scale;
            mark.h *= mark.scale;
            total += mark.w;
            if i > 0 {
                total += self.style.gap * mark.scale.min(before);
            }
            tallest = tallest.max(mark.h);
        }
        let start = aligned(self.bounds, total, self.style.align)
            + shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let cy = self.bounds.cy();
        // The ring goes under the marks: a ring may light what it surrounds.
        if self.style.focus_ring {
            let height = tallest.max(if dashes {
                self.style.dash_thickness
            } else {
                self.style.dot_size
            });
            let ring = Rect::new(
                start - 14.0,
                cy - height * 0.5 - 10.0,
                total + 28.0,
                height + 20.0,
            );
            paint.focus_ring(ring, paint.control_radius(ring), self.focus_amount.value);
        }
        let mut x = start;
        for i in 0..self.count {
            let mark = marks[i as usize];
            if i > 0 {
                x += self.style.gap * mark.scale.min(marks[(i - 1) as usize].scale);
            }
            if mark.scale > 0.01 {
                let r = Rect::new(x, cy - mark.h * 0.5, mark.w, mark.h);
                // Square design languages keep square marks.
                let radius = if theme.radius < 2.0 {
                    0.0
                } else {
                    theme.radius.max(100.0).min(mark.h * 0.5)
                };
                let filling = timed && i == self.page;
                let body = if filling {
                    mix(idle, active.with_alpha(0.38), mark.weight)
                } else {
                    mix(idle, active, mark.weight)
                };
                paint.fill(r, radius, body);
                if filling && self.progress > 0.0 {
                    // The same mark again, cut where the time has reached: the
                    // fill keeps the mark's corners whatever the theme's are.
                    list.push_clip(Rect::new(
                        r.x - 1.0,
                        r.y - 2.0,
                        (r.w + 2.0) * self.progress,
                        r.h + 4.0,
                    ));
                    paint.fill(r, radius, active.with_alpha(mark.weight));
                    list.pop_clip();
                }
            }
            x += mark.w;
        }
    }

    fn draw_numbers(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        strong: Color,
        muted: Color,
        active: Color,
    ) {
        let list = canvas.list;
        let size = self.style.text_size;

        let of_text = format!(" / {}", self.count);
        let widest = format!("{}", self.count);
        // The widest number reserves the room, so the text does not shift as the
        // current one changes.
        let number_w = paint.label_width(&widest, size);
        let of_w = paint.label_width(&of_text, size);
        let total = number_w + of_w;
        let start = aligned(self.bounds, total, self.style.align)
            + shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let cy = self.bounds.cy();
        let baseline = cy + size * 0.35;
        let split = start + number_w;
        if self.style.focus_ring {
            let ring = Rect::new(start - 14.0, cy - size * 0.85, total + 28.0, size * 1.7);
            paint.focus_ring(ring, paint.control_radius(ring), self.focus_amount.value);
        }
        // The current number rolls: the old one leaves upward as the new one
        // arrives from below. With reduced motion they only cross-fade.
        let value = self.value.value.max(0.0).min((self.count - 1) as f32);
        let low = (value.floor() as i32).max(0).min(self.count - 1);
        let t = value - low as f32;
        let line = if self.style.base.reduced_motion {
            0.0
        } else {
            size * 1.15
        };
        let mut number;
        list.push_clip(Rect::new(
            start - 6.0,
            cy - size * 0.72,
            number_w + 12.0,
            size * 1.44,
        ));
        number = format!("{}", low + 1);
        paint.label(
            &number,
            split,
            baseline - t * line,
            size,
            strong.with_alpha(1.0 - t),
            Align::Right,
        );
        if t > 0.01 && low + 1 < self.count {
            number = format!("{}", low + 2);
            paint.label(
                &number,
                split,
                baseline + (1.0 - t) * line,
                size,
                strong.with_alpha(t),
                Align::Right,
            );
        }
        list.pop_clip();
        paint.label(&of_text, split, baseline, size, muted, Align::Left);
        let timed =
            self.style.show_progress && (self.style.auto_advance > 0.0 || self.progress > 0.0);
        if timed {
            let track = Rect::new(start, cy + size * 0.78, total, 3.0);
            list.rounded_rect(track, 0.0, muted.with_alpha(0.35));
            list.rounded_rect(
                Rect::new(track.x, track.y, track.w * self.progress, track.h),
                0.0,
                active,
            );
        }
    }
}

/// Where a run of the given width starts inside the bounds.
fn aligned(bounds: Rect, width: f32, align: Align) -> f32 {
    if align == Align::Left {
        return bounds.x;
    }
    if align == Align::Right {
        return bounds.x + bounds.w - width;
    }
    bounds.cx() - width * 0.5
}
