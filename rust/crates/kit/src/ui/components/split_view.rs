// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: SplitView, two or three panes with dividers between them.
//!
//! Master and detail: a list on one side, what it selects on the other. The
//! split view owns the geometry and the emphasis, not the content: it tells
//! the screen where each pane is (pane_rect), dims the panes that do not have
//! the focus, draws the dividers and the optional panels, and animates the
//! ratio when it changes. What is in a pane is the screen's.
//!
//!   ui::SplitView split;
//!   split.style.ratio = 0.36f;                       // the first pane's share
//!   split.set_bounds(area);
//!   list.set_bounds(split.pane_rect(0));             // place your components
//!   grid.set_bounds(split.pane_rect(1));
//!   ...
//!   // An edge exit of the focused pane crosses the split:
//!   if (grid.handle(input, feedback) == ui::Event::none && grid.exit() != Direction::none)
//!       split.handle_exit(grid.exit(), input, feedback);   // moved, or a soft refusal
//!   split.update(dt);
//!   ...
//!   split.draw(canvas);                              // panels and dividers
//!   split.begin_pane(canvas, 0);  list.draw(canvas);  split.end_pane(canvas, 0);
//!   split.begin_pane(canvas, 1);  grid.draw(canvas);  split.end_pane(canvas, 1);
//!
//! With a ui::FocusGroup spanning both panes the group does the crossing; the
//! screen then only says which pane the focus is in: split.set_focus(pane).

use crate::core::input::{Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::components::surface::{DividerLine, DividerStyle, Panel, PanelKind, draw_divider};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::Painter;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SplitAxis {
    /// panes side by side
    #[default]
    Horizontal,
    /// panes stacked
    Vertical,
}

impl SplitAxis {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];
}

/// Ratios with a name, for set_preset().
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SplitPreset {
    /// the first pane is gone; the second has everything
    #[default]
    Collapsed,
    /// a narrow first pane
    Compact,
    /// style.regular
    Regular,
    /// half and half
    Balanced,
    /// the first pane has the larger part
    Wide,
}

impl SplitPreset {
    /// Every value, in order.
    pub const ALL: [Self; 5] = [
        Self::Collapsed,
        Self::Compact,
        Self::Regular,
        Self::Balanced,
        Self::Wide,
    ];
}

/// How the panes without the focus are dimmed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SplitDim {
    /// A veil where what is behind the pane is one plain colour, a fade over a
    /// backdrop that is not (and in glass themes).
    #[default]
    Automatic,
    /// The pane's content is drawn at a lower opacity. Right over anything, but
    /// shapes are faded one by one: a surface drawn over its own shadow lets
    /// the shadow show through and turns grey.
    Fade,
    /// A wash of the colour behind the pane is drawn over it. Exact where that
    /// colour is plain (it is what a group fade would give), wrong over a
    /// backdrop with something in it.
    Veil,
}

impl SplitDim {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Fade, Self::Veil];
}

#[derive(Clone, Copy)]
pub struct SplitStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub axis: SplitAxis,
    /// the first pane's share of the room, 0..1; changes glide
    pub ratio: f32,
    /// a third pane's share; 0 for two panes
    pub third: f32,
    /// between two panes; the divider runs down its middle
    pub gap: f32,
    /// no pane gets smaller than this, unless it is collapsed
    pub min_pane: f32,
    /// what SplitPreset::regular means
    pub regular: f32,
    /// ... SplitPreset::compact
    pub compact: f32,
    /// ... SplitPreset::wide
    pub wide: f32,
    /// a themed panel behind every pane
    pub panels: bool,
    pub panel_kind: PanelKind,
    /// between such a panel and pane_rect()
    pub panel_padding: f32,
    /// a line in the gap (not drawn between panels)
    pub divider: bool,
    pub line: DividerLine,
    /// the line stops this far short of the panes' ends
    pub divider_inset: f32,
    /// 0..1: how far the panes without the focus fade
    pub dim: f32,
    pub dim_mode: SplitDim,
    /// begin_pane() clips to the pane while the ratio is moving
    pub clip: bool,
    /// the whole view lies on a themed surface
    pub on_panel: bool,
}

impl Default for SplitStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            axis: SplitAxis::Horizontal,
            ratio: 0.36,
            third: 0.0,
            gap: 32.0,
            min_pane: 0.0,
            regular: 0.36,
            compact: 0.24,
            wide: 0.6,
            panels: false,
            panel_kind: PanelKind::Plain,
            panel_padding: 20.0,
            divider: true,
            line: DividerLine::Solid,
            divider_inset: 0.0,
            dim: 0.4,
            dim_mode: SplitDim::Automatic,
            clip: true,
            on_panel: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct SplitViewShares {
    pub size: [f32; 3],
    pub gap: [f32; 2],
}

impl SplitViewShares {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        size: [0.0; 3],
        gap: [0.0; 2],
    };
}

#[derive(Clone, Copy)]
pub struct SplitView {
    pub style: SplitStyle,
    bounds: Rect,
    focus: i32,
    started: bool,
    ratio: Bounce,
    third: Spring,
    emphasis: [Spring; 3],
    refusal: Pulse,
    clock: f32,
}

impl Default for SplitView {
    fn default() -> Self {
        Self {
            style: SplitStyle::default(),
            bounds: Rect::new(0.0, 0.0, 1200.0, 600.0),
            focus: 0,
            started: false,
            ratio: Bounce {
                value: 0.36,
                velocity: 0.0,
                target: 0.36,
            },
            third: Spring::default(),
            emphasis: [
                Spring {
                    value: 1.0,
                    velocity: 0.0,
                    target: 1.0,
                },
                Spring::default(),
                Spring::default(),
            ],
            refusal: Pulse::default(),
            clock: 0.0,
        }
    }
}

impl SplitView {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The same as writing style.ratio; snap skips the glide.
    pub fn set_ratio(&mut self, ratio: f32, snap: bool) {
        self.style.ratio = clamp01(ratio);
        if snap {
            self.ratio.snap(self.style.ratio);
        }
    }

    pub fn set_preset(&mut self, preset: SplitPreset, snap: bool) {
        match preset {
            SplitPreset::Collapsed => {
                self.set_ratio(0.0, snap);
            }
            SplitPreset::Compact => {
                self.set_ratio(self.style.compact, snap);
            }
            SplitPreset::Regular => {
                self.set_ratio(self.style.regular, snap);
            }
            SplitPreset::Balanced => {
                self.set_ratio(0.5, snap);
            }
            SplitPreset::Wide => {
                self.set_ratio(self.style.wide, snap);
            }
        }
    }

    /// The first pane's share right now, while it glides.
    pub fn ratio(&self) -> f32 {
        if self.started {
            clamp01(self.ratio.value)
        } else {
            clamp01(self.style.ratio)
        }
    }

    pub fn moving(&self) -> bool {
        self.started
            && (self.ratio.value != self.ratio.target
                || self.ratio.velocity != 0.0
                || self.third.value != self.third.target)
    }

    /// The first pane has (nearly) no room: do not send the focus there.
    pub fn collapsed(&self) -> bool {
        let now = self.shares(
            self.ratio(),
            if self.started {
                self.third.value
            } else {
                self.style.third
            },
        );
        now.size[0] < FOLD * 0.5
    }

    pub fn pane_count(&self) -> i32 {
        if self.style.third > 0.0 { 3 } else { 2 }
    }

    /// Where a pane's content goes, now (inside its panel's padding).
    pub fn pane_rect(&self, index: i32) -> Rect {
        self.inner(self.pane_frame(index))
    }

    /// The pane itself: what its panel covers.
    pub fn pane_frame(&self, index: i32) -> Rect {
        self.frame_for(
            self.shares(
                self.ratio(),
                if self.started {
                    self.third.value
                } else {
                    self.style.third
                },
            ),
            index,
        )
    }

    /// Where the pane will be when the ratio has settled: lay out against this
    /// to let a ui::SpringLayout do all the moving.
    pub fn target_pane_rect(&self, index: i32) -> Rect {
        self.inner(self.frame_for(self.shares(self.style.ratio, self.style.third), index))
    }

    /// The gap after pane `index` (0, or 1 with three panes).
    pub fn divider_rect(&self, mut index: i32) -> Rect {
        index = index.clamp(0, 1);
        let now = self.shares(
            self.ratio(),
            if self.started {
                self.third.value
            } else {
                self.style.third
            },
        );
        let mut at: f32 = 0.0;
        for i in 0..=index {
            at += now.size[i as usize] + (if i < index { now.gap[i as usize] } else { 0.0 });
        }
        if self.style.axis == SplitAxis::Horizontal {
            return Rect::new(
                self.bounds.x + at,
                self.bounds.y,
                now.gap[index as usize],
                self.bounds.h,
            );
        }
        Rect::new(
            self.bounds.x,
            self.bounds.y + at,
            self.bounds.w,
            now.gap[index as usize],
        )
    }

    /// The pane the screen's focus is in; the others dim. -1 says the focus is
    /// somewhere outside the view (a toolbar above it): no pane dims then.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, pane: i32, snap: bool) {
        self.focus = pane.max(-1).min(self.pane_count() - 1);
        if snap {
            for i in 0_i32..3 {
                self.emphasis[i as usize].snap(if self.focus < 0 || i == self.focus {
                    1.0
                } else {
                    0.0
                });
            }
        }
    }

    /// 0..1: how present a pane is (the focused one is 1, a collapsing one
    /// fades), whichever way it is dimmed.
    pub fn pane_opacity(&self, index: i32) -> f32 {
        lerp(1.0 - clamp01(self.style.dim), 1.0, self.emphasis(index)) * self.presence(index)
    }

    /// The pane a direction leads to from the focused one, or -1: the edge of
    /// the view, a direction along the divider, or a collapsed pane.
    pub fn pane_toward(&self, direction: Direction) -> i32 {
        let step: i32 = if self.style.axis == SplitAxis::Horizontal {
            if direction == Direction::Right {
                1
            } else if direction == Direction::Left {
                -1
            } else {
                0
            }
        } else if direction == Direction::Down {
            1
        } else if direction == Direction::Up {
            -1
        } else {
            0
        };
        let target = self.focus + step;
        if step == 0 || self.focus < 0 || target < 0 || target >= self.pane_count() {
            return -1;
        }
        if target == 0 && self.collapsed() {
            return -1;
        }
        target
    }

    /// Moves the focus across the split if `direction` leads to a pane: true
    /// and a move cue, else false and nothing.
    pub fn cross(&mut self, direction: Direction, feedback: &mut Feedback) -> bool {
        let target = self.pane_toward(direction);
        if target < 0 {
            return false;
        }
        self.set_focus(target, false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.move_,
            self.pane_frame(target).cx(),
            1.0,
            1.0,
        );
        true
    }

    /// The same for an edge exit forwarded by the focused pane's component:
    /// moved when it crossed, a soft refusal when there is nothing that way.
    pub fn handle_exit(
        &mut self,
        direction: Direction,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        if direction == Direction::None {
            return Event::None;
        }
        if self.cross(direction, feedback) {
            return Event::Moved;
        }
        let at = self.pane_frame(self.focus.max(0)).cx();
        refuse(feedback, &self.style.base, input, &mut self.refusal, at)
    }

    pub fn update(&mut self, dt: f32) {
        self.clock += dt;
        self.focus = self.focus.max(-1).min(self.pane_count() - 1);
        if !self.started {
            self.ratio.snap(self.style.ratio);
            self.third.snap(self.style.third);
            for i in 0_i32..3 {
                self.emphasis[i as usize].snap(if self.focus < 0 || i == self.focus {
                    1.0
                } else {
                    0.0
                });
            }
            self.started = true;
        }
        // A pane is a large thing: it moves a little slower than a highlight.
        let omega = if self.style.base.reduced_motion {
            60.0
        } else {
            (self.style.base.omega() * 0.8).clamp(9.0, 26.0)
        };
        self.ratio.target = clamp01(self.style.ratio);
        self.ratio
            .update(dt, omega, self.style.base.damping().max(0.7));
        self.third.target = self.style.third.clamp(0.0, 0.8);
        self.third.update(dt, omega);
        for i in 0_i32..3 {
            self.emphasis[i as usize].target = if self.focus < 0 || i == self.focus {
                1.0
            } else {
                0.0
            };
            self.emphasis[i as usize].update(dt, 16.0);
        }
        self.refusal.update(dt, 9.0);
    }

    /// The panels and the dividers. Draw it before the panes' content.
    pub fn draw(&self, canvas: &Canvas<'_>) {
        let now = self.shares(
            self.ratio(),
            if self.started {
                self.third.value
            } else {
                self.style.third
            },
        );
        let across = self.style.axis == SplitAxis::Horizontal;
        let panes = if self.started && self.third.value > 0.002 {
            3
        } else {
            self.pane_count()
        };
        if self.style.panels {
            let mut panel = Panel::default();
            panel.style.base.theme = self.style.base.theme;
            panel.style.base.reduced_motion = self.style.base.reduced_motion;
            panel.style.kind = if self.style.panel_kind == PanelKind::Titled {
                PanelKind::Plain
            } else {
                self.style.panel_kind
            };
            for i in 0..panes {
                let frame = self.frame_for(now, i);
                let size = if across { frame.w } else { frame.h };
                let present = if i == 1 { 1.0 } else { clamp01(size / FOLD) };
                if present <= 0.01 || size < 8.0 {
                    continue;
                }
                canvas.list.push_opacity(present);
                panel.draw_bounds(canvas, frame);
                canvas.list.pop_opacity();
            }
            return; // panels are parted by the gap itself
        }
        if !self.style.divider {
            return;
        }
        let mut line = DividerStyle::default();
        line.base.theme = self.style.base.theme;
        line.vertical = across;
        line.line = self.style.line;
        line.inset = self.style.divider_inset;
        line.on_panel = self.style.on_panel;
        {
            let mut i: i32 = 0;
            while i + 1 < panes {
                'next1: {
                    let present = clamp01(now.gap[i as usize] / self.style.gap.max(1.0));
                    if present <= 0.01 {
                        break 'next1;
                    }
                    canvas.list.push_opacity(present);
                    draw_divider(canvas, &line, self.divider_rect(i), "");
                    canvas.list.pop_opacity();
                }
                i += 1;
            }
        }
    }

    /// Wrap a pane's content: begin_pane() dims it if it is faded (and clips
    /// it while the ratio moves), end_pane() lays the veil over it if it is
    /// veiled.
    pub fn begin_pane(&self, canvas: &Canvas<'_>, index: i32) {
        if self.style.clip && self.moving() {
            canvas
                .list
                .push_clip(self.pane_frame(index).inset(-CLIP_BLEED));
        }
        canvas.list.push_opacity(if self.veils() {
            self.presence(index)
        } else {
            self.pane_opacity(index)
        });
        // The focused pane answers a refused crossing with a nudge.
        let nudge = if index == self.focus {
            shake(self.refusal.value, self.clock, 10.0, 9.0)
        } else {
            0.0
        };
        let across = self.style.axis == SplitAxis::Horizontal;
        canvas.list.push_transform(
            1.0,
            0.0,
            0.0,
            if across { nudge } else { 0.0 },
            if across { 0.0 } else { nudge },
        );
    }

    pub fn end_pane(&self, canvas: &Canvas<'_>, index: i32) {
        canvas.list.pop_transform();
        canvas.list.pop_opacity();
        let wash = clamp01(self.style.dim) * (1.0 - self.emphasis(index)) * self.presence(index);
        if self.veils() && wash > 0.004 {
            let theme = &self.style.base.theme;
            let page = Color::new(theme.page.r, theme.page.g, theme.page.b, 1.0);
            let frame = self.pane_frame(index);
            if self.style.panels {
                // Inside the pane's panel, in the panel's colour; its edge stays.
                let edge = theme.border.max(1.0);
                let in_ = frame.inset(edge);
                let radius = (theme.radius_card.min(frame.w.min(frame.h) * 0.5) - edge).max(0.0);
                let fill = if self.style.panel_kind == PanelKind::Well {
                    opaque(theme.surface_high, opaque(theme.surface, page))
                } else {
                    opaque(theme.surface, page)
                };
                let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
                paint.fill(in_, radius, fill.with_alpha(wash));
            } else {
                // On the page: past the pane's edges, where rings and shadows of
                // its content reach, but short of the divider.
                let across = self.style.axis == SplitAxis::Horizontal;
                let along = (self.style.gap * 0.5 - 4.0).max(0.0);
                let beside: f32 = 14.0;
                let over = Rect::new(
                    frame.x - (if across { along } else { beside }),
                    frame.y - (if across { beside } else { along }),
                    frame.w + 2.0 * (if across { along } else { beside }),
                    frame.h + 2.0 * (if across { beside } else { along }),
                );
                let fill = if self.style.on_panel {
                    opaque(theme.surface, page)
                } else {
                    page
                };
                canvas.list.rounded_rect(over, 0.0, fill.with_alpha(wash));
            }
        }
        if self.style.clip && self.moving() {
            canvas.list.pop_clip();
        }
    }

    fn shares(&self, ratio: f32, third: f32) -> SplitViewShares {
        let room = if self.style.axis == SplitAxis::Horizontal {
            self.bounds.w
        } else {
            self.bounds.h
        };
        let t = third.clamp(0.0, 0.8);
        let r = ratio.max(0.0).min(1.0 - t);
        let mut out = SplitViewShares::default();
        // A pane that is closing takes its gap with it.
        let fold_first = clamp01(r * room / FOLD);
        let fold_third = clamp01(t * room / FOLD);
        out.gap[0] = self.style.gap * fold_first;
        out.gap[1] = self.style.gap * fold_third;
        let usable = (room - out.gap[0] - out.gap[1]).max(0.0);
        out.size[0] = r * usable;
        out.size[2] = t * usable;
        if fold_first >= 1.0 {
            out.size[0] = out.size[0].max(self.style.min_pane.min(usable));
        }
        out.size[1] = usable - out.size[0] - out.size[2];
        if out.size[1] < self.style.min_pane {
            // The middle pane keeps its minimum at the first pane's cost.
            out.size[1] = self.style.min_pane.min((usable - out.size[2]).max(0.0));
            out.size[0] = (usable - out.size[2] - out.size[1]).max(0.0);
        }
        out
    }

    fn frame_for(&self, shares: SplitViewShares, mut index: i32) -> Rect {
        index = index.clamp(0, 2);
        let mut at: f32 = 0.0;
        for i in 0..index {
            at += shares.size[i as usize] + shares.gap[i as usize];
        }
        let size = shares.size[index as usize];
        if self.style.axis == SplitAxis::Horizontal {
            return Rect::new(self.bounds.x + at, self.bounds.y, size, self.bounds.h);
        }
        Rect::new(self.bounds.x, self.bounds.y + at, self.bounds.w, size)
    }

    fn veils(&self) -> bool {
        if self.style.dim_mode != SplitDim::Automatic {
            return self.style.dim_mode == SplitDim::Veil;
        }
        self.style.base.theme.style != SurfaceStyle::Glass && plain_page(&self.style.base.theme)
    }

    fn presence(&self, index: i32) -> f32 {
        if index == 1 {
            return 1.0;
        }
        let frame = self.pane_frame(index);
        clamp01(
            (if self.style.axis == SplitAxis::Horizontal {
                frame.w
            } else {
                frame.h
            }) / FOLD,
        )
    }

    fn emphasis(&self, mut index: i32) -> f32 {
        index = index.clamp(0, 2);
        if self.started {
            return clamp01(self.emphasis[index as usize].value);
        }
        if self.focus < 0 || index == self.focus {
            1.0
        } else {
            0.0
        }
    }

    fn inner(&self, frame: Rect) -> Rect {
        if !self.style.panels {
            return frame;
        }
        let pad = self.style.panel_padding;
        Rect::new(
            frame.x + pad,
            frame.y + pad,
            (frame.w - 2.0 * pad).max(0.0),
            (frame.h - 2.0 * pad).max(0.0),
        )
    }
}

/// True when the theme's page is one flat colour: the only thing a veil of
/// that colour can be laid over without showing.
fn plain_page(theme: &Theme) -> bool {
    let spec = &theme.backdrop;
    let same = |a: Color, b: Color| -> bool { a.r == b.r && a.g == b.g && a.b == b.b };
    spec.mode == BackdropMode::Gradient
        && spec.params[2] <= 0.0
        && same(spec.colors[0], spec.colors[1])
        && same(spec.colors[0], theme.page)
}

fn opaque(over: Color, base: Color) -> Color {
    let mixed = mix(base, over, clamp01(over.a));
    Color::new(mixed.r, mixed.g, mixed.b, 1.0)
}

/// A pane narrower than this is on its way out: its gap closes and it fades,
/// so a collapsed pane leaves no empty strip behind.
const FOLD: f32 = 90.0;
/// Room past a pane's edge inside its clip, for focus rings and shadows.
const CLIP_BLEED: f32 = 14.0;
