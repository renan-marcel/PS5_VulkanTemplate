// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: NodeMap, free-direction focus over nodes placed anywhere.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, back_out, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::components::progress::solid_surface;
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, breathe};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum NodeState {
    /// out of reach: dim, with a lock
    #[default]
    Locked,
    /// can be taken now: it calls for attention
    Available,
    /// taken: filled, with a tick
    Done,
}

impl NodeState {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Locked, Self::Available, Self::Done];
}

#[derive(Clone)]
pub struct MapNode {
    /// its centre, in the map's own pixels (any origin)
    pub x: f32,
    pub y: f32,
    pub label: String,
    pub state: NodeState,
    /// 0: style.node_size
    pub size: f32,
    /// its accent; alpha 0: the theme's
    pub color: Color,
    /// yours
    pub tag: i32,
}

impl Default for MapNode {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            label: String::new(),
            state: NodeState::Locked,
            size: 0.0,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            tag: 0,
        }
    }
}

/// A line between two nodes. It lights up from `from` towards `to`, so write
/// links in the direction the path is walked (parent first).
#[derive(Clone, Copy, Default)]
pub struct MapLink {
    pub from: i32,
    pub to: i32,
}

impl MapLink {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { from: 0, to: 0 };
}

#[derive(Clone, Copy)]
pub struct NodeMapStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub node_size: f32,
    pub link_width: f32,
    /// scales the whole map about its corner
    pub zoom: f32,
    /// the camera keeps the focus this far inside the bounds
    pub margin: f32,
    /// room kept around the outermost nodes
    pub padding: f32,
    pub labels: bool,
    pub label_size: f32,
    /// between a node and its label
    pub label_gap: f32,
    /// labels are cut to this
    pub label_width: f32,
    /// the map sits on a panel: labels take the panel's ink
    pub on_surface: bool,
    /// dots travel along links that lead to an available node
    pub flow: bool,
    /// tan of the half angle searched (1 = 45 degrees)
    pub cone: f32,
    /// ... for nodes linked to the focus (about 65 degrees)
    pub linked_cone: f32,
    /// how much being off the axis counts against a node
    pub side_cost: f32,
    /// linked nodes score at this share: lines win ties
    pub linked_discount: f32,
    /// confirm on a locked node reports `activated` too
    pub activate_locked: bool,
    /// directions with no node hand the focus back
    pub exits: EdgeExits,
    /// seconds between nodes arriving; 0 for none
    pub entrance_step: f32,
}

impl Default for NodeMapStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            node_size: 64.0,
            link_width: 5.0,
            zoom: 1.0,
            margin: 120.0,
            padding: 36.0,
            labels: true,
            label_size: 19.0,
            label_gap: 16.0,
            label_width: 170.0,
            on_surface: false,
            flow: true,
            cone: 1.0,
            linked_cone: 2.2,
            side_cost: 2.0,
            linked_discount: 0.45,
            activate_locked: false,
            exits: EdgeExits::default(),
            entrance_step: 0.03,
        }
    }
}

/// A skill tree, a world map, a mission board: nodes anywhere, joined by
/// lines. A direction moves the focus to the best node that way (the one most
/// nearly straight ahead, preferring the drawn lines), a ring glides to it and
/// the camera pans to keep it in view when the map is larger than its bounds.
///
///   ui::NodeMap tree;
///   tree.style.theme = theme;
///   tree.set_nodes({{0, 0, "Root", ui::NodeState::done}, {160, -80, "Dash"}}, {{0, 1}});
///   tree.set_bounds({96, 300, 1100, 560});
///   ...
///   if (tree.handle(input, feedback) == ui::Event::activated && can_afford(tree.focus()))
///       tree.set_state(tree.focus(), ui::NodeState::done);
///   tree.update(dt);
///   tree.draw(canvas);
#[derive(Clone)]
pub struct NodeMap {
    pub style: NodeMapStyle,
    /// draws a node instead of the default (the ring and label stay)
    pub node_slot: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &MapNode, i32, f32)>>,
    nodes: Vec<MapNode>,
    links: Vec<MapLink>,
    /// per link, 0..1 along it
    lit: Vec<Spring>,
    /// per node
    pops: Vec<Pulse>,
    bounds: Rect,
    focus: i32,
    active: bool,
    age: f32,
    exit: Direction,
    /// in map pixels
    highlight: Highlight,
    /// the map point shown at the bounds' corner
    cam_x: Spring,
    cam_y: Spring,
    press: Pulse,
}

impl Default for NodeMap {
    fn default() -> Self {
        Self {
            style: NodeMapStyle::default(),
            node_slot: None,
            nodes: Vec::new(),
            links: Vec::new(),
            lit: Vec::new(),
            pops: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 900.0, 520.0),
            focus: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            highlight: Highlight::default(),
            cam_x: Spring::default(),
            cam_y: Spring::default(),
            press: Pulse::default(),
        }
    }
}

impl NodeMap {
    pub fn set_nodes(&mut self, nodes: Vec<MapNode>, links: Vec<MapLink>) {
        self.nodes = nodes;
        self.links.clear();
        let count = self.nodes.len() as i32;
        for &link in &links {
            if link.from >= 0
                && link.from < count
                && link.to >= 0
                && link.to < count
                && link.from != link.to
            {
                self.links.push(link);
            }
        }
        self.lit = vec![Spring::default(); self.links.len()];
        self.pops = vec![Pulse::default(); self.nodes.len()];
        for i in 0..self.links.len() {
            let both = self.nodes[self.links[i].from as usize].state == NodeState::Done
                && self.nodes[self.links[i].to as usize].state == NodeState::Done;
            self.lit[i].snap(if both { 1.0 } else { 0.0 });
        }
        self.focus = self.focus.max(0).min((count - 1).max(0));
        self.retarget(true);
    }

    pub fn nodes(&self) -> &[MapNode] {
        &self.nodes
    }

    pub fn links(&self) -> &[MapLink] {
        &self.links
    }

    pub fn node(&mut self, index: i32) -> &mut MapNode {
        &mut self.nodes[index as usize]
    }

    /// Changes a node's state; a node that becomes done pops and its links light.
    pub fn set_state(&mut self, index: i32, state: NodeState) {
        if index < 0 || index >= self.nodes.len() as i32 {
            return;
        }

        if self.nodes[index as usize].state == state {
            return;
        }
        self.nodes[index as usize].state = state;
        if state == NodeState::Done && !self.style.base.reduced_motion {
            self.pops[index as usize].trigger(1.0);
        }
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound; snap skips the glide and the pan.
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.nodes.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.nodes.len() as i32 - 1);
        self.retarget(snap);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// The node a direction leads to from `from`, or -1 when nothing lies
    /// that way.
    pub fn neighbour(&self, from: i32, direction: Direction) -> i32 {
        let count = self.nodes.len() as i32;
        if direction == Direction::None || from < 0 || from >= count {
            return -1;
        }
        let dx = if direction == Direction::Right {
            1.0
        } else if direction == Direction::Left {
            -1.0
        } else {
            0.0
        };
        let dy = if direction == Direction::Down {
            1.0
        } else if direction == Direction::Up {
            -1.0
        } else {
            0.0
        };
        let origin = &self.nodes[from as usize];
        let mut best: i32 = -1;
        let mut best_score: f32 = 0.0;
        for i in 0..count {
            if i == from {
                continue;
            }
            let other = &self.nodes[i as usize];
            let vx = other.x - origin.x;
            let vy = other.y - origin.y;
            let along = vx * dx + vy * dy;
            let side = (vx * dy - vy * dx).abs();
            if along <= 0.0 {
                continue;
            }
            let joined = self.linked(from, i);
            if side
                > along
                    * (if joined {
                        self.style.linked_cone
                    } else {
                        self.style.cone
                    })
            {
                continue;
            }
            let score = (along + self.style.side_cost * side)
                * (if joined {
                    self.style.linked_discount
                } else {
                    1.0
                });
            if best < 0 || score < best_score {
                best = i;
                best_score = score;
            }
        }
        best
    }

    pub fn linked(&self, a: i32, b: i32) -> bool {
        for &link in &self.links {
            if link.from == a && link.to == b || link.from == b && link.to == a {
                return true;
            }
        }
        false
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.nodes.is_empty() {
            return Event::None;
        }
        let x = self.node_rect(self.focus).cx();
        if input.nav != Direction::None {
            let next = self.neighbour(self.focus, input.nav);
            if next < 0 {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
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
            self.retarget(false);
            let to = &self.nodes[self.focus as usize];
            // Where the node will be once the camera settles: pan the tick there.
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.bounds.x + (to.x - self.cam_x.target) * self.style.zoom,
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            let at = &self.nodes[self.focus as usize];
            if at.state == NodeState::Locked && !self.style.activate_locked {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
            }
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        // The camera is slower than the ring: the eye follows the ring, and the
        // map catches up under it.
        let pan = if self.style.base.reduced_motion {
            60.0
        } else {
            (self.style.base.omega() * 0.55).max(7.0)
        };
        self.cam_x.update(dt, pan);
        self.cam_y.update(dt, pan);
        self.press.update(dt, 10.0);
        for pop in &mut self.pops {
            pop.update(dt, 5.0);
        }
        for i in 0..self.links.len() {
            let both = self.nodes[self.links[i].from as usize].state == NodeState::Done
                && self.nodes[self.links[i].to as usize].state == NodeState::Done;
            self.lit[i].target = if both { 1.0 } else { 0.0 };
            self.lit[i].update(
                dt,
                if self.style.base.reduced_motion {
                    60.0
                } else {
                    7.0
                },
            );
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.nodes.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        let z = self.style.zoom.max(0.05);
        let ink = if self.style.on_surface {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.on_surface {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let count = self.nodes.len() as i32;
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || calm {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.34)
        };
        list.push_clip(self.bounds);
        // From here on everything is in the map's own pixels.
        list.push_transform(
            z,
            0.0,
            0.0,
            self.bounds.x - self.cam_x.value * z,
            self.bounds.y - self.cam_y.value * z,
        );
        for i in 0..self.links.len() {
            let a = &self.nodes[self.links[i].from as usize];
            let b = &self.nodes[self.links[i].to as usize];
            let length = (b.x - a.x).hypot(b.y - a.y);
            let start = self.size_of(a) * 0.5;
            let end = length - self.size_of(b) * 0.5;
            if end <= start + 1.0 {
                continue;
            }
            // The line runs between the nodes' edges: a translucent node must
            // not show it passing underneath.
            let ux = (b.x - a.x) / length;
            let uy = (b.y - a.y) / length;
            let point = |t: f32, x: &mut f32, y: &mut f32| {
                let d = lerp(start, end, t);
                *x = a.x + ux * d;
                *y = a.y + uy * d;
            };
            let mut x0: f32 = 0.0;
            let mut y0: f32 = 0.0;
            let mut x1: f32 = 0.0;
            let mut y1: f32 = 0.0;
            point(0.0, &mut x0, &mut y0);
            point(1.0, &mut x1, &mut y1);
            let in_ = entrance(self.links[i].from).min(entrance(self.links[i].to));
            let accent = if b.color.a > 0.0 {
                b.color
            } else {
                opaque(theme.accent)
            };
            list.push_opacity(in_);
            list.line(
                x0,
                y0,
                x1,
                y1,
                self.style.link_width,
                quiet.with_alpha(0.36),
            );
            let lit = clamp01(self.lit[i].value);
            if lit > 0.01 {
                point(lit, &mut x1, &mut y1);
                list.line(x0, y0, x1, y1, self.style.link_width, accent);
            }
            let leads = a.state == NodeState::Done && b.state == NodeState::Available
                || b.state == NodeState::Done && a.state == NodeState::Available;
            if self.style.flow && leads {
                // Dots walk from the finished node to the one it opened.
                let forward = a.state == NodeState::Done;
                let dots = (((end - start) / 34.0) as i32).max(2);
                let phase = if calm {
                    0.5
                } else {
                    canvas.time * 0.7 - (canvas.time * 0.7).floor()
                };
                for k in 0..dots {
                    let t = (k as f32 + phase) / dots as f32;
                    let mut x: f32 = 0.0;
                    let mut y: f32 = 0.0;
                    point(if forward { t } else { 1.0 - t }, &mut x, &mut y);
                    list.circle(
                        x,
                        y,
                        self.style.link_width * 0.85,
                        accent.with_alpha((t * PI).sin()),
                    );
                }
            }
            list.pop_opacity();
        }
        let active = if self.active { 1.0 } else { 0.4 };
        for i in 0..count {
            let in_ = entrance(i);
            if in_ <= 0.0 {
                continue;
            }
            let box_ = self.box_of(i);
            let focus = self.highlight.coverage(box_) * active;
            let pop = self.pops[i as usize].value;
            let press = if i == self.focus {
                self.press.value
            } else {
                0.0
            };
            let scale = if calm {
                1.0
            } else {
                lerp(0.6, 1.0, back_out(in_)) * (1.0 + 0.07 * focus + 0.2 * pop - 0.05 * press)
            };
            list.push_opacity(in_);
            list.push_transform(scale, box_.cx(), box_.cy(), 0.0, 0.0);
            self.draw_node(canvas, i, focus);
            list.pop_transform();
            list.pop_opacity();
        }
        let mut ring = HighlightStyle {
            kind: HighlightKind::Ring,
            radius: self.node_radius(self.box_of(self.focus)),
            ..HighlightStyle::default()
        };
        // A bevel theme's indicator is a dotted box drawn inside what it marks;
        // on a filled node it would vanish, so it is pushed out around the node.
        ring.grow = if theme.style == SurfaceStyle::Bevel {
            11.0
        } else {
            self.style.node_size * 0.035
        };
        self.highlight.draw(
            canvas,
            &self.style.base,
            ring,
            active * entrance(self.focus),
        );
        if self.style.labels {
            // A hard theme's node stands on a solid shadow: the label clears it.
            let below = if theme.style == SurfaceStyle::Hard {
                theme.shadow_offset
            } else {
                0.0
            };
            for i in 0..count {
                let node = &self.nodes[i as usize];
                if node.label.is_empty() {
                    continue;
                }
                let box_ = self.box_of(i);
                let focus = self.highlight.coverage(box_) * active;
                let rest = if node.state == NodeState::Locked {
                    quiet
                } else {
                    mix(quiet, ink, 0.7)
                };
                list.push_opacity(entrance(i));
                paint.label(
                    &fit_label(
                        &paint,
                        &node.label,
                        self.style.label_size,
                        self.style.label_width,
                    ),
                    box_.cx(),
                    box_.y + box_.h + self.style.label_gap + below + self.style.label_size * 0.8,
                    self.style.label_size,
                    mix(rest, ink, focus),
                    Align::Center,
                );
                list.pop_opacity();
            }
        }
        list.pop_transform();
        list.pop_clip();
    }

    /// The direction that had no node in the last handle() (see style.exits),
    /// or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Where a node is on screen right now (camera and zoom applied).
    pub fn node_rect(&self, index: i32) -> Rect {
        let box_ = self.box_of(index);
        let z = self.style.zoom;
        Rect::new(
            self.bounds.x + (box_.x - self.cam_x.value) * z,
            self.bounds.y + (box_.y - self.cam_y.value) * z,
            box_.w * z,
            box_.h * z,
        )
    }

    fn size_of(&self, node: &MapNode) -> f32 {
        if node.size > 0.0 {
            node.size
        } else {
            self.style.node_size
        }
    }

    fn box_of(&self, index: i32) -> Rect {
        let node = &self.nodes[index as usize];
        let size = self.size_of(node);
        Rect::new(node.x - size * 0.5, node.y - size * 0.5, size, size)
    }

    fn node_radius(&self, box_: Rect) -> f32 {
        let theme = &self.style.base.theme;
        // Bevels, pixel boxes and pen strokes cannot be round.
        if theme.style == SurfaceStyle::Bevel
            || theme.style == SurfaceStyle::Sketch
            || theme.corner == Corner::Pixel
        {
            return 0.0;
        }
        if theme.corner == Corner::Chamfer {
            return box_.w * 0.3;
        }
        if theme.radius < 2.0 {
            0.0
        } else {
            box_.w * 0.5
        }
    }

    fn retarget(&mut self, snap: bool) {
        if self.nodes.is_empty() {
            return;
        }
        let mut lo_x = self.nodes[0].x;
        let mut hi_x = self.nodes[0].x;
        let mut lo_y = self.nodes[0].y;
        let mut hi_y = self.nodes[0].y;
        for at1 in 0..self.nodes.len() {
            let half = self.size_of(&self.nodes[at1]) * 0.5;
            lo_x = lo_x.min(self.nodes[at1].x - half);
            hi_x = hi_x.max(self.nodes[at1].x + half);
            lo_y = lo_y.min(self.nodes[at1].y - half);
            hi_y = hi_y.max(self.nodes[at1].y + half);
        }
        lo_x -= self.style.padding;
        hi_x += self.style.padding;
        lo_y -= self.style.padding;
        hi_y += self.style.padding
            + (if self.style.labels {
                self.style.label_gap + self.style.label_size * 1.4
            } else {
                0.0
            });
        let z = self.style.zoom.max(0.05);

        self.cam_x.target = aim(
            self.nodes[self.focus as usize].x,
            lo_x,
            hi_x,
            self.bounds.w / z,
            self.style.margin / z,
            self.cam_x.target,
        );
        self.cam_y.target = aim(
            self.nodes[self.focus as usize].y,
            lo_y,
            hi_y,
            self.bounds.h / z,
            self.style.margin / z,
            self.cam_y.target,
        );
        self.highlight.target(self.box_of(self.focus));
        if snap {
            self.cam_x.snap(self.cam_x.target);
            self.cam_y.snap(self.cam_y.target);
            self.highlight.snap(self.box_of(self.focus));
        }
    }

    fn draw_node(&self, canvas: &Canvas<'_>, index: i32, focus: f32) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let node = &self.nodes[index as usize];
        let box_ = self.box_of(index);
        if self.node_slot.is_some() {
            (self.node_slot.as_ref().unwrap())(canvas, box_, node, index, focus);
            return;
        }
        let radius = self.node_radius(box_);
        let s = box_.w;
        let cx = box_.cx();
        let cy = box_.cy();
        let accent = if node.color.a > 0.0 {
            node.color
        } else {
            opaque(theme.accent)
        };
        if node.state == NodeState::Done {
            paint.surface(box_, radius, accent, theme.outline, 1.0, -1.0);
            let ink = Painter::on(accent);
            let pen = (s * 0.085).max(4.0);
            list.line(
                cx - s * 0.2,
                cy + s * 0.02,
                cx - s * 0.05,
                cy + s * 0.17,
                pen,
                ink,
            );
            list.line(
                cx - s * 0.05,
                cy + s * 0.17,
                cx + s * 0.22,
                cy - s * 0.14,
                pen,
                ink,
            );
        } else if node.state == NodeState::Available {
            // It asks to be taken: a slow light around it and a core in its colour.
            let beat = if self.style.base.reduced_motion {
                0.5
            } else {
                breathe(canvas.time, 2.0)
            };
            if lit_theme(theme) {
                paint.halo(box_, radius, 12.0, accent.with_alpha(0.2 + 0.3 * beat));
            }
            paint.surface(box_, radius, solid_surface(theme), accent, 1.0, -1.0);
            paint.stroke(box_, radius, theme.border.max(3.0), accent);
            let core = s * (0.13 + 0.02 * beat);
            if radius > 0.0 && theme.corner == Corner::Round {
                list.circle(cx, cy, core, accent);
            } else {
                list.rounded_rect(
                    Rect::new(cx - core, cy - core, 2.0 * core, 2.0 * core),
                    0.0,
                    accent,
                );
            }
        } else {
            paint.well(box_, radius, theme.surface_high);
            let ink = mix(theme.text_muted, theme.text, 0.5 * focus);
            let w = s * 0.32;
            let h = s * 0.24;
            list.arc(
                cx,
                cy - s * 0.03,
                s * 0.12,
                (s * 0.05).max(3.0),
                -FRAC_PI_2,
                PI,
                ink,
                false,
            );
            list.rounded_rect(
                Rect::new(cx - w * 0.5, cy - s * 0.03, w, h),
                if theme.corner == Corner::Round {
                    theme.radius.min(4.0)
                } else {
                    0.0
                },
                ink,
            );
        }
    }
}

/// Where the camera should be on one axis. A map smaller than the view is
/// centred; a larger one moves the least distance that keeps the focus
/// `margin` inside the view, and never shows past its own ends.
fn aim(focus: f32, lo: f32, hi: f32, view: f32, mut margin: f32, current: f32) -> f32 {
    if hi - lo <= view {
        return (lo + hi) * 0.5 - view * 0.5;
    }
    margin = margin.min(view * 0.45);
    let mut wanted = current;
    if focus - margin < wanted {
        wanted = focus - margin;
    }
    if focus + margin > wanted + view {
        wanted = focus + margin - view;
    }
    wanted.max(lo).min(hi - view)
}

fn opaque(color: Color) -> Color {
    Color::new(color.r, color.g, color.b, 1.0)
}

/// Themes built from hard edges have no soft light to spend on a glow.
fn lit_theme(theme: &Theme) -> bool {
    theme.style != SurfaceStyle::Hard
        && theme.style != SurfaceStyle::Pixel
        && theme.style != SurfaceStyle::Bevel
        && theme.style != SurfaceStyle::Sketch
        && theme.style != SurfaceStyle::Neumorphic
}
