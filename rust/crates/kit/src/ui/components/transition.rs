// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Transition, how a region arrives, leaves or changes its content.
//!
//! "Nothing teleports" is easy for one value and tedious for a region of a
//! screen. A Transition is the few numbers of an entrance or an exit (an
//! opacity, an offset, a scale), eased at the theme's pace, and a pair of calls
//! that apply them to everything drawn in between:
//!
//!   ui::Transition appear;
//!   appear.start(ui::TransitionKind::slide, Direction::up);   // rises into place
//!   ...
//!   appear.update(dt);
//!   ...
//!   appear.begin(canvas, region);
//!   draw_the_region();
//!   appear.end(canvas);
//!
//! A push changes one content for another, both moving the same way (the
//! shared axis: forward is left, back is right; down a list is up):
//!
//!   swap.start(ui::TransitionKind::push, Direction::left);    // when B replaces A
//!   ...
//!   if (swap.running())
//!   {
//!       swap.begin(canvas, region, ui::TransitionPhase::outgoing);
//!       draw(a);                                              // A slides out and fades
//!       swap.end(canvas);
//!   }
//!   swap.begin(canvas, region);
//!   draw(b);                                                  // B slides in behind it
//!   swap.end(canvas);
//!
//! With reduced motion every kind is a plain fade.

use crate::core::input::Direction;
use crate::core::tween::{back_out, clamp01, cubic_in, cubic_out, lerp, smoothstep};
use crate::gfx::draw_list::Rect;
use crate::ui::components::component::{Canvas, ComponentStyle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransitionKind {
    /// opacity only
    #[default]
    Fade,
    /// fades while it travels style.distance in a direction
    Slide,
    /// fades while it grows from style.scale to full size
    Scale,
    /// one content replaces another along a shared axis
    Push,
}

impl TransitionKind {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Fade, Self::Slide, Self::Scale, Self::Push];
}

/// Which of the two contents of a push is being drawn. Entrances and exits
/// have one content: the incoming one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransitionPhase {
    #[default]
    Incoming,
    Outgoing,
}

impl TransitionPhase {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Incoming, Self::Outgoing];
}

#[derive(Clone, Copy)]
pub struct TransitionStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// seconds; 0: from the theme's speed (about 0.3 at omega 16)
    pub duration: f32,
    /// how far a slide or a push travels
    pub distance: f32,
    /// the size a scaled region starts from (and leaves to)
    pub scale: f32,
    /// an exit is this much quicker than an entrance
    pub exit_speed: f32,
    /// begin() clips to the region, so moving content cannot spill
    pub clip: bool,
    /// room past the region inside that clip
    pub clip_bleed: f32,
}

impl Default for TransitionStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            duration: 0.0,
            distance: 40.0,
            scale: 0.92,
            exit_speed: 1.4,
            clip: false,
            clip_bleed: 12.0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Transition {
    pub style: TransitionStyle,
    kind: TransitionKind,
    direction: Direction,
    running: bool,
    leaving: bool,
    hidden: bool,
    elapsed: f32,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            style: TransitionStyle::default(),
            kind: TransitionKind::Fade,
            direction: Direction::None,
            running: false,
            leaving: false,
            hidden: false,
            elapsed: 0.0,
        }
    }
}

impl Transition {
    /// An entrance, or a push from the old content to the new. `direction` is
    /// the way things travel: a slide `up` rises into place from below; a push
    /// `left` sends the old content off to the left and brings the new one in
    /// from the right. It restarts if one is running.
    pub fn start(&mut self, kind: TransitionKind, direction: Direction) {
        self.kind = kind;
        self.direction = direction;
        self.running = true;
        self.leaving = false;
        self.hidden = false;
        self.elapsed = 0.0;
    }

    /// An exit: the region leaves the same way, and visible() is false after.
    pub fn leave(&mut self, kind: TransitionKind, direction: Direction) {
        if self.hidden && !self.running {
            return;
        } // already gone
        // A push has two contents; an exit has one. Leaving "by push" is a slide.
        self.kind = if kind == TransitionKind::Push {
            TransitionKind::Slide
        } else {
            kind
        };
        self.direction = direction;
        self.running = true;
        self.leaving = true;
        self.elapsed = 0.0;
    }

    /// Jumps to the end of whatever is running.
    pub fn finish(&mut self) {
        if !self.running {
            return;
        }
        self.running = false;
        self.hidden = self.leaving;
        self.leaving = false;
    }

    /// Shows or hides the region at once.
    pub fn show(&mut self) {
        self.running = false;
        self.leaving = false;
        self.hidden = false;
    }

    pub fn hide(&mut self) {
        self.running = false;
        self.leaving = false;
        self.hidden = true;
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn leaving(&self) -> bool {
        self.leaving
    }

    /// False once an exit has finished (and until the next start()): skip the
    /// region's drawing and its input.
    pub fn visible(&self) -> bool {
        self.running || !self.hidden
    }

    /// 0..1 through the transition, linear in time.
    pub fn progress(&self) -> f32 {
        if self.running {
            clamp01(self.elapsed / self.seconds())
        } else {
            1.0
        }
    }

    pub fn update(&mut self, dt: f32) {
        if !self.running {
            return;
        }
        self.elapsed += dt;
        if self.elapsed >= self.seconds() {
            self.finish();
        }
    }

    /// The numbers, for drawing that cannot go through begin()/end().
    pub fn opacity(&self, phase: TransitionPhase) -> f32 {
        let incoming = phase == TransitionPhase::Incoming;
        if !self.running {
            return if incoming && !self.hidden { 1.0 } else { 0.0 };
        }
        let t = self.progress();
        if self.kind == TransitionKind::Push {
            // The old content is gone by half-way and the new one starts there,
            // so the two are never read at once.
            return if incoming {
                smoothstep(t * 2.0 - 1.0)
            } else {
                1.0 - smoothstep(t * 2.0)
            };
        }
        if !incoming {
            return 0.0;
        }
        if self.leaving {
            1.0 - smoothstep(t)
        } else {
            cubic_out(t)
        }
    }

    pub fn scale(&self, phase: TransitionPhase) -> f32 {
        if !self.running
            || self.style.base.reduced_motion
            || self.kind != TransitionKind::Scale
            || phase == TransitionPhase::Outgoing
        {
            return 1.0;
        }
        let t = self.progress();
        if self.leaving {
            return lerp(1.0, self.style.scale, cubic_in(t));
        }
        let arrived = if self.style.base.damping() < 0.8 {
            back_out(t)
        } else {
            cubic_out(t)
        };
        lerp(self.style.scale, 1.0, arrived)
    }

    pub fn offset_x(&self, phase: TransitionPhase) -> f32 {
        if self.direction == Direction::Right {
            return self.travel(phase);
        }
        if self.direction == Direction::Left {
            return -self.travel(phase);
        }
        0.0
    }

    pub fn offset_y(&self, phase: TransitionPhase) -> f32 {
        if self.direction == Direction::Down {
            return self.travel(phase);
        }
        if self.direction == Direction::Up {
            return -self.travel(phase);
        }
        0.0
    }

    /// Pushes the opacity and the transform (and the clip, style.clip) for a
    /// region; end() pops them. A scale is about the region's centre.
    pub fn begin(&self, canvas: &Canvas<'_>, region: Rect, phase: TransitionPhase) {
        if self.style.clip {
            canvas.list.push_clip(region.inset(-self.style.clip_bleed));
        }
        canvas.list.push_opacity(self.opacity(phase));
        canvas.list.push_transform(
            self.scale(phase),
            region.cx(),
            region.cy(),
            self.offset_x(phase),
            self.offset_y(phase),
        );
    }

    pub fn end(&self, canvas: &Canvas<'_>) {
        canvas.list.pop_transform();
        canvas.list.pop_opacity();
        if self.style.clip {
            canvas.list.pop_clip();
        }
    }

    fn seconds(&self) -> f32 {
        // A critically damped spring is within one percent of its target after
        // about 4.8 / omega seconds: the same pace as everything else in a theme.
        let mut time = if self.style.duration > 0.0 {
            self.style.duration
        } else {
            4.8 / self.style.base.omega().max(1.0)
        };
        if self.style.base.reduced_motion {
            time = time.min(0.16);
        }
        time = time.clamp(0.1, 0.8);
        if self.leaving {
            time / self.style.exit_speed.max(0.1)
        } else {
            time
        }
    }

    fn travel(&self, phase: TransitionPhase) -> f32 {
        if !self.running || self.style.base.reduced_motion || self.direction == Direction::None {
            return 0.0;
        }
        if self.kind != TransitionKind::Slide && self.kind != TransitionKind::Push {
            return 0.0;
        }
        let t = self.progress();
        if phase == TransitionPhase::Outgoing || self.leaving {
            return self.style.distance * cubic_in(t);
        }
        // A theme that bounces lets an arrival overshoot its place a little.
        let arrived = if self.style.base.damping() < 0.8 {
            back_out(t)
        } else {
            cubic_out(t)
        };
        -self.style.distance * (1.0 - arrived)
    }
}
