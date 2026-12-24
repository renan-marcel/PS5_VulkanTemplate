// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Skeleton, the shape of content that is still loading.

use crate::core::tween::{Timer, clamp01, lerp, smoothstep};
use crate::gfx::draw_list::{Color, Rect};
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle};
use crate::ui::components::progress::draw_sweep;
use crate::ui::motion::breathe;
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkeletonKind {
    /// style.lines lines of text; the last one is shorter
    #[default]
    Line,
    /// one rectangle: an image, a button
    Block,
    /// an avatar
    Circle,
    /// rows of a circle and two lines
    ListRow,
    /// a picture over a title and two lines
    Card,
}

impl SkeletonKind {
    /// Every value, in order.
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Block,
        Self::Circle,
        Self::ListRow,
        Self::Card,
    ];
}

#[derive(Clone, Copy)]
pub struct SkeletonStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: SkeletonKind,
    /// line: how many; card: lines under the picture
    pub lines: i32,
    pub line_height: f32,
    pub line_gap: f32,
    /// the last line's share of the width
    pub last_line: f32,
    /// list_row: how many rows
    pub rows: i32,
    pub row_height: f32,
    pub row_gap: f32,
    /// card: the picture's share of the height
    pub picture: f32,
    /// between the bounds and the bones
    pub padding: f32,
    /// of blocks; negative: the theme's control radius
    pub radius: f32,
    /// bones; alpha 0: a faint text tone
    pub color: Color,
    /// a themed panel behind everything
    pub panel: bool,
    /// a band of light sweeping across
    pub shimmer: bool,
    /// seconds per sweep
    pub shimmer_period: f32,
    /// the band, as a share of the width
    pub shimmer_width: f32,
    /// seconds of cross-fade when the content arrives
    pub fade: f32,
}

impl Default for SkeletonStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: SkeletonKind::Line,
            lines: 3,
            line_height: 16.0,
            line_gap: 14.0,
            last_line: 0.6,
            rows: 3,
            row_height: 64.0,
            row_gap: 14.0,
            picture: 0.5,
            padding: 0.0,
            radius: -1.0,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            panel: false,
            shimmer: true,
            shimmer_period: 1.7,
            shimmer_width: 0.3,
            fade: 0.28,
        }
    }
}

/// The placeholder shapes for the current kind and bounds: a rectangle
/// each, round when `round` is set.
#[derive(Clone, Copy, Default)]
pub struct SkeletonBone {
    pub rect: Rect,
    pub round: bool,
}

impl SkeletonBone {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        rect: Rect::DEFAULT,
        round: false,
    };
}

/// Placeholders that keep the layout still while content loads, then
/// cross-fade to it:
///
///   ui::Skeleton rows;
///   rows.style.kind = ui::SkeletonKind::list_row;
///   rows.content = [&](ui::Canvas &canvas, const gfx::Rect &area, float alpha) { ... };
///   rows.set_bounds(area);
///   ...
///   rows.set_loaded(true);    // when the data is there
#[derive(Clone)]
pub struct Skeleton {
    pub style: SkeletonStyle,
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    bounds: Rect,
    loaded: bool,
    fade: Timer,
    /// content alpha when the current fade started
    from: f32,
    phase: f32,
}

impl Default for Skeleton {
    fn default() -> Self {
        Self {
            style: SkeletonStyle::default(),
            content: None,
            bounds: Rect::new(0.0, 0.0, 400.0, 200.0),
            loaded: false,
            fade: Timer::default(),
            from: 0.0,
            phase: 0.0,
        }
    }
}

impl Skeleton {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_loaded(&mut self, loaded: bool, snap: bool) {
        if snap {
            self.loaded = loaded;
            self.fade.running = false;
            return;
        }
        if loaded == self.loaded {
            return;
        }
        // Start from what is on screen, so a change of mind mid-fade turns back
        // instead of jumping.
        self.from = self.content_alpha();
        self.loaded = loaded;
        self.fade.start(if self.style.base.reduced_motion {
            self.style.fade.min(0.12)
        } else {
            self.style.fade
        });
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// How much of the content is visible, 0..1.
    pub fn content_alpha(&self) -> f32 {
        let target = if self.loaded { 1.0 } else { 0.0 };
        if !self.fade.running {
            return target;
        }
        lerp(self.from, target, smoothstep(self.fade.progress()))
    }

    pub fn bones(&self) -> Vec<SkeletonBone> {
        let mut out: Vec<SkeletonBone> = Vec::new();
        let in_ = self.bounds.inset(self.style.padding);
        let line = self.style.line_height;
        let text_lines = |out: &mut Vec<SkeletonBone>, x: f32, y: f32, width: f32, count: i32| {
            for i in 0..count {
                let last = count > 1 && i == count - 1;
                let top = y + i as f32 * (line + self.style.line_gap);
                if top + line > in_.y + in_.h + 0.5 {
                    break;
                }
                out.push(SkeletonBone {
                    rect: Rect::new(
                        x,
                        top,
                        if last {
                            width * self.style.last_line
                        } else {
                            width
                        },
                        line,
                    ),
                    round: false,
                });
            }
        };
        match self.style.kind {
            SkeletonKind::Line => {
                text_lines(&mut out, in_.x, in_.y, in_.w, self.style.lines.max(1));
            }
            SkeletonKind::Block => {
                out.push(SkeletonBone {
                    rect: in_,
                    round: false,
                });
            }
            SkeletonKind::Circle => {
                let size = in_.w.min(in_.h);
                out.push(SkeletonBone {
                    rect: Rect::new(in_.x, in_.y, size, size),
                    round: true,
                });
            }
            SkeletonKind::ListRow => {
                for i in 0..self.style.rows {
                    let top = in_.y + i as f32 * (self.style.row_height + self.style.row_gap);
                    if top + self.style.row_height > in_.y + in_.h + 0.5 {
                        break;
                    }
                    let size = self.style.row_height;
                    let x = in_.x + size + 16.0;
                    let width = (in_.w - size - 16.0).max(0.0);
                    // Two lines centred on the circle: a title and a shorter detail.
                    let block = 2.0 * line + self.style.line_gap * 0.8;
                    let y = top + (size - block) * 0.5;
                    out.push(SkeletonBone {
                        rect: Rect::new(in_.x, top, size, size),
                        round: true,
                    });
                    out.push(SkeletonBone {
                        rect: Rect::new(x, y, width * 0.72, line),
                        round: false,
                    });
                    out.push(SkeletonBone {
                        rect: Rect::new(
                            x,
                            y + line + self.style.line_gap * 0.8,
                            width * 0.46,
                            line,
                        ),
                        round: false,
                    });
                }
            }
            SkeletonKind::Card => {
                let picture = in_.h * clamp01(self.style.picture);
                out.push(SkeletonBone {
                    rect: Rect::new(in_.x, in_.y, in_.w, picture),
                    round: false,
                });
                let title = line * 1.3;
                let y = in_.y + picture + 18.0;
                if y + title <= in_.y + in_.h + 0.5 {
                    out.push(SkeletonBone {
                        rect: Rect::new(in_.x, y, in_.w * 0.7, title),
                        round: false,
                    });
                }
                text_lines(
                    &mut out,
                    in_.x,
                    y + title + self.style.line_gap,
                    in_.w,
                    self.style.lines.max(0),
                );
            }
        }
        out
    }

    pub fn update(&mut self, dt: f32) {
        self.fade.update(dt);
        self.phase = (self.phase + dt) % 3600.0;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.content.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(&self, canvas: &Canvas<'_>, content: Option<&dyn Fn(&Canvas<'_>, Rect, f32)>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let alpha = self.content_alpha();
        if alpha < 0.999 {
            list.push_opacity(1.0 - alpha);
            let mut bone = if self.style.color.a > 0.0 {
                self.style.color
            } else {
                theme.text_muted.with_alpha(0.24)
            };
            // Standing still, the placeholders breathe instead of shimmering.
            if self.style.shimmer && self.style.base.reduced_motion {
                bone = bone.with_alpha(0.65 + 0.35 * breathe(self.phase, 2.4));
            }
            let sweep = self.style.shimmer && !self.style.base.reduced_motion;
            // One band crosses the whole component, so the bones light up in
            // order and read as one surface. Light themes need a stronger band:
            // there it bleaches a grey bone instead of brightening a dark one.
            let half = (self.bounds.w * self.style.shimmer_width * 0.5).max(8.0);
            let period = self.style.shimmer_period.max(0.1);
            let t = self.phase / period - (self.phase / period).floor();
            let centre = lerp(
                self.bounds.x - half,
                self.bounds.x + self.bounds.w + half,
                smoothstep(t),
            );
            let light = Color::new(1.0, 1.0, 1.0, if theme.dark { 0.16 } else { 0.6 });
            let round_theme = theme.corner == Corner::Round && theme.radius >= 2.0;
            for entry in self.bones() {
                let r = entry.rect;
                if r.w < 1.0 || r.h < 1.0 {
                    continue;
                }
                if entry.round && round_theme {
                    list.circle(r.cx(), r.cy(), r.w * 0.5, bone);
                    // A band has square corners, so a disc brightens as a whole
                    // while the band is over it.
                    let near = clamp01(1.0 - (centre - r.cx()).abs() / half);
                    if sweep && near > 0.0 {
                        list.circle(r.cx(), r.cy(), r.w * 0.5, light.with_alpha(near));
                    }
                    continue;
                }
                let limit = r.w.min(r.h) * 0.5;
                let radius = if self.style.radius >= 0.0 {
                    self.style.radius.min(limit)
                } else {
                    theme.radius.min(limit.min(10.0))
                };
                paint.fill(r, radius, bone);
                if sweep {
                    draw_sweep(
                        list,
                        centre,
                        half,
                        r.x + radius * 0.5,
                        r.x + r.w - radius * 0.5,
                        r.y,
                        r.h,
                        light,
                    );
                }
            }
            list.pop_opacity();
        }
        if let Some(content) = content
            && alpha > 0.001
        {
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.style.base.reduced_motion {
                    0.0
                } else {
                    8.0 * (1.0 - alpha)
                },
            );
            content(canvas, self.bounds.inset(self.style.padding), alpha);
            list.pop_transform();
            list.pop_opacity();
        }
    }
}
