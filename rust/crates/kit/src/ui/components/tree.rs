// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: TreeView, a hierarchy that opens and closes branch by branch.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, smoothstep, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::FRAC_PI_2;

#[derive(Clone, Default)]
pub struct TreeNode {
    pub label: String,
    /// quiet text at the end of the row ("48", "2.4 GB")
    pub value: String,
    /// a small pill before the value ("NEW")
    pub badge: String,
    /// a branch that starts open
    pub expanded: bool,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
    pub children: Vec<TreeNode>,
}

#[derive(Clone, Copy)]
pub struct TreeStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    /// between rows
    pub gap: f32,
    /// inside a row, left and right
    pub padding: f32,
    /// per level of depth
    pub indent: f32,
    /// room for the expand chevron (kept on leaves, so labels align)
    pub chevron_width: f32,
    /// room reserved for the `icon` slot
    pub icon_width: f32,
    /// between the panel and the rows (panel = true)
    pub panel_padding: f32,
    pub label_size: f32,
    pub value_size: f32,
    pub badge_size: f32,
    pub highlight: HighlightStyle,
    /// a vertical line per level of depth
    pub guides: bool,
    /// a themed panel behind the tree
    pub panel: bool,
    /// shown only when the rows overflow
    pub scroll_thumb: bool,
    /// confirm on a branch opens or closes it instead of activating
    pub confirm_toggles: bool,
    /// past the last row comes the first
    pub wrap: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    /// rows fade over this share of a row at the clip edges
    pub edge_fade: f32,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
    /// deeper rows sound lower
    pub pitch_by_depth: bool,
}

impl Default for TreeStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 56.0,
            gap: 4.0,
            padding: 16.0,
            indent: 30.0,
            chevron_width: 26.0,
            icon_width: 0.0,
            panel_padding: 12.0,
            label_size: 24.0,
            value_size: 20.0,
            badge_size: 17.0,
            highlight: HighlightStyle::default(),
            guides: true,
            panel: false,
            scroll_thumb: true,
            confirm_toggles: true,
            wrap: false,
            exits: EdgeExits::default(),
            edge_fade: 0.8,
            entrance_step: 0.03,
            pitch_by_depth: true,
        }
    }
}

#[derive(Clone)]
pub struct TreeViewRow {
    pub node: TreeNode,
    pub parent: i32,
    pub depth: i32,
    /// one past its last descendant
    pub end: i32,
    /// direct children
    pub children: i32,
    /// 0 hidden .. 1 a full row
    pub shown: Spring,
    /// the chevron: 0 closed .. 1 open
    pub turn: Spring,
}

impl Default for TreeViewRow {
    fn default() -> Self {
        Self {
            node: TreeNode::default(),
            parent: -1,
            depth: 0,
            end: 0,
            children: 0,
            shown: Spring::default(),
            turn: Spring::default(),
        }
    }
}

/// A hierarchical list. Right opens a branch (or steps into its first child),
/// left closes it (or steps out to its parent), up and down walk the rows that
/// are showing, confirm activates. Rows appear and disappear with a height
/// animation and one highlight glides between them.
///
/// Nodes are numbered in reading order with every branch open (depth first):
/// that index is what focus() returns and what node() takes.
///
///   ui::TreeView tree;
///   tree.style.theme = theme;
///   ui::TreeNode saves{"Saves"};
///   saves.children = {{"Slot 1", "63 h"}, {"Slot 2", "4 h"}};
///   tree.set_nodes({{"Library"}, saves, {"Settings"}});
///   tree.set_bounds({96, 240, 520, 600});
///   ...
///   if (tree.handle(input, feedback) == ui::Event::activated) open(tree.node(tree.focus()).tag);
///   tree.update(dt);
///   tree.draw(canvas);
#[derive(Clone)]
pub struct TreeView {
    pub style: TreeStyle,
    /// draws before the label, in style.icon_width pixels
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TreeNode, i32, f32, Color)>>,
    rows: Vec<TreeViewRow>,
    bounds: Rect,
    focus: i32,
    active: bool,
    exit: Direction,
    age: f32,
    /// See Accordion: the highlight sits on the focused row plus an offset
    /// that springs to zero, so it glides yet never lags behind a moving row.
    glide: Bounce,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    press: Pulse,
}

impl Default for TreeView {
    fn default() -> Self {
        Self {
            style: TreeStyle::default(),
            icon: None,
            rows: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 520.0, 400.0),
            focus: 0,
            active: true,
            exit: Direction::None,
            age: 10.0,
            glide: Bounce::default(),
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl TreeView {
    pub fn set_nodes(&mut self, mut roots: Vec<TreeNode>) {
        self.rows.clear();
        self.flatten(&mut roots, -1, 0);
        self.focus = self.focus.max(0).min((self.count() - 1).max(0));
        while self.count() > 0 && !self.is_showing(self.focus) {
            self.focus = self.parent(self.focus);
        }
        self.snap_rows();
        self.retarget(true);
        self.place_highlight();
    }

    pub fn count(&self) -> i32 {
        self.rows.len() as i32
    }

    /// A node by its index. Its `children` are empty here: the tree keeps the
    /// structure itself (see parent(), depth(), child_count()).
    pub fn node(&self, index: i32) -> &TreeNode {
        &self.rows[index as usize].node
    }

    pub fn node_mut(&mut self, index: i32) -> &mut TreeNode {
        &mut self.rows[index as usize].node
    }

    pub fn parent(&self, index: i32) -> i32 {
        self.rows[index as usize].parent
    }

    pub fn depth(&self, index: i32) -> i32 {
        self.rows[index as usize].depth
    }

    pub fn child_count(&self, index: i32) -> i32 {
        self.rows[index as usize].children
    }

    pub fn is_expanded(&self, index: i32) -> bool {
        let row = &self.rows[index as usize];
        row.children > 0 && row.node.expanded
    }

    /// Whether every branch above it is open.
    pub fn is_showing(&self, index: i32) -> bool {
        {
            let mut up = self.parent(index);
            while up >= 0 {
                if !self.is_expanded(up) {
                    return false;
                }
                up = self.parent(up);
            }
        }
        true
    }

    /// Opens or closes a branch without sound; snap skips the animation.
    pub fn set_expanded(&mut self, index: i32, expanded: bool, snap: bool) {
        if index < 0 || index >= self.count() || self.child_count(index) == 0 {
            return;
        }

        self.rows[index as usize].node.expanded = expanded;
        // The focus cannot stay on a row that is going away.
        if !expanded && self.focus > index && self.focus < self.rows[index as usize].end {
            self.focus = index;
        }
        if snap {
            self.snap_rows();
        }
        self.retarget(snap);
        self.place_highlight();
    }

    pub fn expand_all(&mut self, snap: bool) {
        for row in &mut self.rows {
            row.node.expanded = row.children > 0;
        }
        if snap {
            self.snap_rows();
        }
        self.retarget(snap);
        self.place_highlight();
    }

    pub fn collapse_all(&mut self, snap: bool) {
        for row in &mut self.rows {
            row.node.expanded = false;
        }
        while self.count() > 0 && self.parent(self.focus) >= 0 {
            self.focus = self.parent(self.focus);
        }
        if snap {
            self.snap_rows();
        }
        self.retarget(snap);
        self.place_highlight();
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
        self.place_highlight();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound, opening the branches above the node.
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.rows.is_empty() {
            return;
        }
        let next = index.max(0).min(self.count() - 1);
        {
            let mut up = self.parent(next);
            while up >= 0 {
                self.rows[up as usize].node.expanded = true;
                up = self.parent(up);
            }
        }
        if snap {
            self.snap_rows();
        } else {
            self.glide.value += self.top(self.focus, false) - self.top(next, false);
        }
        self.focus = next;
        self.retarget(snap);
        self.place_highlight();
    }

    /// An inactive tree keeps a faint highlight.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// The edge the last handle() left through, or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// A move past the edge: out, where the style allows it, or refused.
    fn leave(&mut self, input: &InputFrame, feedback: &mut Feedback, x: f32) -> Event {
        if self.style.exits.allows(input.nav) {
            self.exit = input.nav;
            return Event::None;
        }
        let pulse = self.highlight.refusal();
        refuse(feedback, &self.style.base, input, pulse, x)
    }

    /// Opens or closes the focused branch.
    fn toggle(&mut self, feedback: &mut Feedback, x: f32) -> Event {
        let expanded = !self.rows[self.focus as usize].node.expanded;
        self.rows[self.focus as usize].node.expanded = expanded;
        self.press.trigger(1.0);
        self.retarget(false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            if expanded { 1.04 } else { 0.96 },
            1.0,
        );
        Event::Changed
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.rows.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();

        let branch = self.rows[self.focus as usize].children > 0;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let direction = if input.nav == Direction::Down { 1 } else { -1 };
            let mut next = self.step(self.focus, direction);
            if next < 0 {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                if self.style.wrap && !input.nav_repeat {
                    next = self.step(if direction > 0 { -1 } else { self.count() }, direction);
                }
            }
            if next < 0 || next == self.focus {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.move_to(next, feedback);
            return Event::Moved;
        }
        if input.nav == Direction::Right {
            if !branch {
                return self.leave(input, feedback, x);
            }
            if !self.rows[self.focus as usize].node.expanded {
                return self.toggle(feedback, x);
            }
            self.move_to(self.focus + 1, feedback); // the first child is the next row
            return Event::Moved;
        }
        if input.nav == Direction::Left {
            if branch && self.rows[self.focus as usize].node.expanded {
                return self.toggle(feedback, x);
            }
            if self.rows[self.focus as usize].parent < 0 {
                return self.leave(input, feedback, x);
            }
            let parent = self.rows[self.focus as usize].parent;
            self.move_to(parent, feedback);
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if self.rows[self.focus as usize].node.disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            if branch && self.style.confirm_toggles {
                return self.toggle(feedback, x);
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
        let omega = self.style.base.omega().max(14.0);
        let mut hidden_until: i32 = 0;
        for i in 0..self.count() {
            let expanded = self.is_expanded(i);
            let row = &mut self.rows[i as usize];
            row.shown.target = if i >= hidden_until { 1.0 } else { 0.0 };
            row.shown.update(dt, omega);
            row.turn.target = if expanded { 1.0 } else { 0.0 };
            row.turn.update(dt, omega.max(18.0));
            if !expanded {
                hidden_until = hidden_until.max(row.end);
            }
        }
        self.glide.target = 0.0;
        self.glide.update(
            dt,
            self.style.base.omega().max(18.0),
            self.style.base.damping().max(0.78),
        );
        self.highlight.update(dt, &self.style.base);
        self.place_highlight();
        // A branch that closed may have left the scroll past the new end.
        let limit = (self.total(true) - self.inner().h).max(0.0);
        self.scroll.position.target = self.scroll.position.target.min(limit);
        self.scroll.update(dt, omega);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.icon.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(
        &self,
        canvas: &Canvas<'_>,
        icon: Option<&dyn Fn(&Canvas<'_>, Rect, &TreeNode, i32, f32, Color)>,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.rows.is_empty() {
            return;
        }
        let in_ = self.inner();
        let scroll = self.scroll.offset();
        let height = self.total(false);
        let overflow = height.max(self.total(true)) > in_.h + 0.5;
        let bleed = if self.style.highlight.kind == HighlightKind::Glow {
            30.0_f32
        } else {
            10.0
        };
        let above = if overflow { bleed.min(9.0) } else { bleed };
        let clip = Rect::new(
            in_.x - bleed,
            in_.y - above,
            in_.w + 2.0 * bleed,
            in_.h + 2.0 * above,
        );
        list.push_clip(clip);
        let strong = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let muted = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let pitch = self.style.row_height + self.style.gap;
        // The highlight is kept in content space; bring it to the screen here.
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
        {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value; // a press pushes it in for a moment
            self.highlight.draw(
                canvas,
                &self.style.base,
                look,
                (0.35 + 0.65 * self.active_amount.value) * cubic_out(self.age / 0.3),
            );
        }
        list.pop_transform();
        let mut y = in_.y - scroll;
        let mut order: i32 = 0; // position among the rows on screen: staggers the entrance
        for i in 0..self.count() {
            let row = &self.rows[i as usize];
            let shown = row.shown.value;
            if shown <= 0.01 {
                continue;
            }
            let r = Rect::new(in_.x, y, in_.w, self.style.row_height);
            y += pitch * shown;
            let place = {
                let before = order;
                order += 1;
                before
            };
            if r.y > in_.y + in_.h || r.y + r.h < in_.y {
                continue;
            }
            let arrive = if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, place, self.style.entrance_step, 0.32)
            };
            let mut alpha = smoothstep((shown - 0.25) / 0.75) * arrive;
            if overflow && self.style.edge_fade > 0.0 {
                let visible = (r.y + r.h - in_.y).min(in_.y + in_.h - r.y);
                alpha *= clamp01(visible / (r.h * self.style.edge_fade));
            }
            if alpha <= 0.0 {
                continue;
            }
            // A row on its way in or out shows only the part it has room for.
            let partial = shown < 0.995;
            if partial {
                list.push_clip(Rect::new(
                    clip.x,
                    r.y - self.style.gap,
                    clip.w,
                    pitch * shown,
                ));
            }
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.style.base.reduced_motion {
                    0.0
                } else {
                    14.0 * (1.0 - arrive)
                },
            );
            let base = in_.x + self.style.padding;
            if self.style.guides && row.depth > 0 {
                // One line per level, joined from row to row through the gap.
                let width = theme.border.clamp(1.5, 2.5);
                for level in 0..row.depth {
                    let gx =
                        base + level as f32 * self.style.indent + self.style.chevron_width * 0.5;
                    list.rounded_rect(
                        Rect::new(gx - width * 0.5, r.y - self.style.gap, width, pitch),
                        0.0,
                        muted.with_alpha(0.3),
                    );
                }
            }
            // The row's place in content space, where the highlight lives.
            let under = self
                .highlight
                .coverage(Rect::new(0.0, r.y - in_.y + scroll, in_.w, r.h));
            let focus = under * self.active_amount.value;
            let mut ink = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                strong,
            );
            // On a plate in the primary colour the quiet text follows the ink
            // all the way, also while the tree is inactive and the plate is
            // faint: the muted colour would not read on either.
            let mut quiet = if self.style.highlight.kind == HighlightKind::Fill {
                mix(muted, ink.with_alpha(0.8), under)
            } else {
                mix(muted, ink, focus * 0.6)
            };
            if row.node.disabled {
                ink = ink.with_alpha(0.42);
                quiet = quiet.with_alpha(0.42);
            }
            let mut left = base + row.depth as f32 * self.style.indent;
            let mut right = in_.x + in_.w - self.style.padding;
            if row.children > 0 {
                draw_chevron(
                    list,
                    left + self.style.chevron_width * 0.5,
                    r.cy(),
                    7.0,
                    row.turn.value * FRAC_PI_2,
                    2.5,
                    quiet,
                );
            }
            left += self.style.chevron_width;
            if self.style.icon_width > 0.0 {
                if let Some(icon) = icon {
                    icon(
                        canvas,
                        Rect::new(left, r.y, self.style.icon_width, r.h),
                        &row.node,
                        i,
                        focus,
                        ink,
                    );
                }
                left += self.style.icon_width + 12.0;
            } else {
                left += 6.0;
            }
            if !row.node.value.is_empty() {
                right -= paint.label(
                    &row.node.value,
                    right,
                    r.cy() + self.style.value_size * 0.34,
                    self.style.value_size,
                    quiet,
                    Align::Right,
                );
                right -= 14.0;
            }
            if !row.node.badge.is_empty() {
                let width = paint.label_width(&row.node.badge, self.style.badge_size) + 22.0;
                let pill = Rect::new(right - width, r.cy() - 14.0, width, 28.0);
                paint.fill(
                    pill,
                    if theme.pill_chips {
                        14.0
                    } else {
                        theme.radius.min(14.0)
                    },
                    theme.accent,
                );
                paint.label(
                    &row.node.badge,
                    pill.cx(),
                    pill.cy() + self.style.badge_size * 0.34,
                    self.style.badge_size,
                    Painter::on(theme.accent),
                    Align::Center,
                );
                right -= width + 14.0;
            }
            paint.label(
                &fit_label(
                    &paint,
                    &row.node.label,
                    self.style.label_size,
                    (right - left).max(40.0),
                ),
                left,
                r.cy() + self.style.label_size * 0.34,
                self.style.label_size,
                ink,
                Align::Left,
            );
            list.pop_transform();
            list.pop_opacity();
            if partial {
                list.pop_clip();
            }
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let span = height.max(in_.h + 1.0);
            let track = in_.h - 16.0;
            let size = (track * in_.h / span).max(36.0);
            let at = scroll / (span - in_.h).max(1.0);
            let x = in_.x + in_.w + 8.0;
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0, 4.0, track),
                2.0,
                muted.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                muted.with_alpha(0.7),
            );
        }
    }

    /// Where a row is on screen right now (scroll and animation applied).
    pub fn row_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y + self.top(index, false) - self.scroll.offset(),
            in_.w,
            self.style.row_height,
        )
    }

    fn flatten(&mut self, nodes: &mut Vec<TreeNode>, parent: i32, depth: i32) {
        for node in nodes {
            let index = self.rows.len();
            let mut children = core::mem::take(&mut node.children);
            node.children.clear();
            let row = TreeViewRow {
                node: core::mem::take(node),
                parent,
                depth,
                children: children.len() as i32,
                ..TreeViewRow::default()
            };
            self.rows.push(row);
            self.flatten(&mut children, index as i32, depth + 1);
            self.rows[index].end = self.rows.len() as i32;
        }
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        }
    }

    fn step(&self, from: i32, direction: i32) -> i32 {
        {
            let mut i = from + direction;
            while i >= 0 && i < self.count() {
                if self.is_showing(i) {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn top(&self, index: i32, settled: bool) -> f32 {
        let pitch = self.style.row_height + self.style.gap;
        let mut y: f32 = 0.0;
        if !settled {
            for i in 0..index {
                y += pitch * self.rows[i as usize].shown.value;
            }
            return y;
        }
        let mut i: i32 = 0;
        while i < index {
            y += pitch;
            // A closed branch hides everything up to its end.
            i = if self.is_expanded(i) {
                i + 1
            } else {
                self.rows[i as usize].end
            };
        }
        y
    }

    fn total(&self, settled: bool) -> f32 {
        if self.rows.is_empty() {
            0.0
        } else {
            (self.top(self.count(), settled) - self.style.gap).max(0.0)
        }
    }

    fn move_to(&mut self, index: i32, feedback: &mut Feedback) {
        self.glide.value += self.top(self.focus, false) - self.top(index, false);
        self.focus = index;
        self.retarget(false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.move_,
            self.bounds.cx(),
            if self.style.pitch_by_depth {
                (1.06 - 0.04 * self.depth(index) as f32).max(0.86)
            } else {
                1.0
            },
            1.0,
        );
    }

    fn retarget(&mut self, snap: bool) {
        if self.rows.is_empty() {
            return;
        }
        let in_ = self.inner();
        let start = self.top(self.focus, true);
        let mut span = self.style.row_height;
        if self.is_expanded(self.focus) {
            // An open branch brings its children into view, as far as they fit.
            let children = self.top(self.rows[self.focus as usize].end, true)
                - start
                - self.style.row_height
                - self.style.gap;
            span += children
                .max(0.0)
                .min((in_.h - 2.0 * self.style.row_height).max(0.0));
        }
        self.scroll.reveal(
            start,
            start + span,
            in_.h,
            self.style.row_height * 0.5,
            self.total(true),
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
            self.glide.snap(0.0);
        }
    }

    fn snap_rows(&mut self) {
        let mut hidden_until: i32 = 0;
        for i in 0..self.count() {
            let expanded = self.is_expanded(i);
            let row = &mut self.rows[i as usize];
            row.shown.snap(if i >= hidden_until { 1.0 } else { 0.0 });
            row.turn.snap(if expanded { 1.0 } else { 0.0 });
            if !expanded {
                hidden_until = hidden_until.max(row.end);
            }
        }
    }

    fn place_highlight(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        self.highlight.snap(Rect::new(
            0.0,
            self.top(self.focus, false) + self.glide.value,
            self.inner().w,
            self.style.row_height,
        ));
    }
}

/// A chevron pointing right at angle 0, turned clockwise about its centre.
fn draw_chevron(
    list: &DrawList,
    cx: f32,
    cy: f32,
    half: f32,
    angle: f32,
    width: f32,
    color: Color,
) {
    let c = angle.cos();
    let s = angle.sin();
    let px = |x: f32, y: f32| -> f32 { cx + x * c - y * s };
    let py = |x: f32, y: f32| -> f32 { cy + x * s + y * c };
    let reach = half * 0.55;
    list.line(
        px(-reach, -half),
        py(-reach, -half),
        px(reach, 0.0),
        py(reach, 0.0),
        width,
        color,
    );
    list.line(
        px(reach, 0.0),
        py(reach, 0.0),
        px(-reach, half),
        py(-reach, half),
        width,
        color,
    );
}
