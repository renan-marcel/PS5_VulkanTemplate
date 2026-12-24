// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: FocusGroup, spatial navigation for anything a screen draws.
//!
//! A screen made of its own drawing (panels, tiles, buttons from ui::Painter)
//! still needs one focus that the D-pad moves "the way it looks". FocusGroup
//! is that: the screen registers every focusable thing as a rectangle with an
//! id, and the group decides where up, down, left and right lead, owns the
//! highlight that glides between the items, plays the cues and refuses softly
//! at the edges. The screen writes no navigation code.
//!
//!   ui::FocusGroup focus;
//!   focus.style.theme = theme;
//!   focus.add({kPlay, play_rect});                  // id, rectangle
//!   focus.add({kOptions, options_rect});
//!   focus.set_focus(kPlay);
//!   ...
//!   focus.set_rect(kPlay, play_rect);               // every frame, if it moves
//!   if (focus.handle(input, feedback) == ui::Event::activated) run(focus.focus());
//!   focus.update(dt);
//!   ...
//!   draw_my_things();  focus.draw(canvas);          // the highlight, on top
//!
//! How a direction picks its item. Take a move to the right (the other three
//! are the same, turned). An item is a candidate when it lies further right:
//! its left edge is right of the focused item's left edge and its right edge
//! is right of the focused item's right edge. Each candidate gets a cost, and
//! the lowest wins (ties go to the item added first):
//!
//!   along   = max(0, candidate.left - focused.right)        the gap to cross
//!   shared  = length the two share when projected on the vertical axis
//!   overlap = clamp(shared / min(candidate.h, focused.h), 0, 1)
//!   side    = max(0, -shared)                               how far it is off to the side
//!
//!   cost = along
//!        + style.misalign * (1 - overlap)                    aligned items first
//!        + style.side_weight * side                          then the nearest sideways
//!        + (overlap > 0 ? 0 : style.beam_bias)               in the beam beats out of it
//!
//! So an item straight ahead wins over a nearer one that is off to the side,
//! unless that one is `beam_bias` pixels nearer; among items straight ahead
//! the nearest wins; among items off to the side the least far off wins.
//! set_neighbour() overrides the answer for one item and one direction.
//!
//! Scopes. Every item carries a scope tag (0 unless you say otherwise): a
//! region of the screen, a pane, a dialog. The group remembers the last item
//! focused in each scope, and a move that lands in another scope goes to that
//! item, so re-entering a region returns where you were. push_scope() keeps
//! the focus inside one scope (a modal layer) until pop_scope() restores the
//! focus that was there before. A layer's items are items like any others:
//! add them when the layer opens and remove them when it closes (or keep them
//! disabled in between), or the D-pad will find them under the screen.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Rect, VIRTUAL_HEIGHT};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::vec::Vec;

/// What a neighbour override can say besides an item's id.
/// the geometry decides (the default)
pub const NEIGHBOUR_AUTO: i32 = -1;
/// nothing lies that way: the edge of the group
pub const NEIGHBOUR_NONE: i32 = -2;
/// One focusable thing.
#[derive(Clone, Copy)]
pub struct FocusItem {
    /// yours; 0 or above, unique in the group
    pub id: i32,
    /// where it is on screen
    pub rect: Rect,
    /// the region it belongs to
    pub scope: i32,
    /// false: the focus passes over it
    pub enabled: bool,
    /// the highlight's corner on this item; negative: the style's
    pub radius: f32,
    /// The item is a picture, not a themed surface. A theme whose focus ring
    /// is drawn inside its controls (the bevelled desktop's dotted rectangle)
    /// would lose it on artwork: the ring keeps clear of a picture instead.
    pub picture: bool,
    /// The highlight is cut to this while it sits on the item (an item inside
    /// a ui::ScrollArea gives the area's bounds). No width: not clipped.
    pub clip: Rect,
    /// Explicit neighbours: an item's id, kNeighbourAuto or kNeighbourNone.
    pub up: i32,
    pub down: i32,
    pub left: i32,
    pub right: i32,
}

impl FocusItem {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        id: 0,
        rect: Rect::DEFAULT,
        scope: 0,
        enabled: true,
        radius: -1.0,
        picture: false,
        clip: Rect::new(0.0, 0.0, 0.0, 0.0),
        up: NEIGHBOUR_AUTO,
        down: NEIGHBOUR_AUTO,
        left: NEIGHBOUR_AUTO,
        right: NEIGHBOUR_AUTO,
    };
}

impl Default for FocusItem {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct FocusGroupStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// kind, colour, radius, thickness, grow, breathe
    pub highlight: HighlightStyle,
    /// pixels the highlight squeezes in on confirm
    pub press: f32,
    /// the highlight's opacity while set_active(false)
    pub inactive: f32,
    /// room past an item's clip, so a ring is not cut
    pub clip_bleed: f32,
    /// past the last item in a direction comes the first
    pub wrap: bool,
    /// entering another scope returns to its last item
    pub remember: bool,
    /// edges that hand the focus on instead of refusing
    pub exits: EdgeExits,
    /// the move cue falls in pitch down the screen
    pub pitch_by_height: bool,
    /// cost of an item that only partly lines up
    pub misalign: f32,
    /// cost of each pixel an item is off to the side
    pub side_weight: f32,
    /// head start of items straight ahead; huge: always first
    pub beam_bias: f32,
}

impl Default for FocusGroupStyle {
    fn default() -> Self {
        let mut this = Self {
            base: ComponentStyle::default(),
            highlight: HighlightStyle::default(),
            press: 3.0,
            inactive: 0.0,
            clip_bleed: 12.0,
            wrap: false,
            remember: true,
            exits: EdgeExits::default(),
            pitch_by_height: true,
            misalign: 60.0,
            side_weight: 2.0,
            beam_bias: 480.0,
        };
        this.highlight.kind = HighlightKind::Ring;
        this
    }
}

#[derive(Clone, Copy, Default)]
pub struct FocusGroupMemory {
    pub scope: i32,
    pub id: i32,
}

impl FocusGroupMemory {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { scope: 0, id: 0 };
}

#[derive(Clone, Copy, Default)]
pub struct FocusGroupLayer {
    pub scope: i32,
    /// the focus when the scope was pushed
    pub previous: i32,
}

impl FocusGroupLayer {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        scope: 0,
        previous: 0,
    };
}

#[derive(Clone)]
pub struct FocusGroup {
    pub style: FocusGroupStyle,
    items: Vec<FocusItem>,
    memory: Vec<FocusGroupMemory>,
    layers: Vec<FocusGroupLayer>,
    focus: i32,
    active: bool,
    exit: Direction,
    /// The highlight lives in a space that travels with the focused item, so
    /// an item that scrolls or animates carries its highlight along instead of
    /// being chased by it. origin_ is that space's offset on screen.
    highlight: Highlight,
    placed: bool,
    tracked: i32,
    tracked_rect: Rect,
    origin_x: f32,
    origin_y: f32,
    active_amount: Spring,
    press: Pulse,
}

impl Default for FocusGroup {
    fn default() -> Self {
        Self {
            style: FocusGroupStyle::default(),
            items: Vec::new(),
            memory: Vec::new(),
            layers: Vec::new(),
            focus: -1,
            active: true,
            exit: Direction::None,
            highlight: Highlight::default(),
            placed: false,
            tracked: -1,
            tracked_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            origin_x: 0.0,
            origin_y: 0.0,
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl FocusGroup {
    /// Adds an item, or replaces the one with the same id. The first enabled
    /// item added takes the focus.
    pub fn add(&mut self, item: &FocusItem) {
        let at = self.find(item.id);
        if at >= 0 {
            self.items[at as usize] = *item;
        } else {
            self.items.push(*item);
        }
        if self.focus < 0 && self.navigable(item) {
            self.focus_on(item.id, true);
        }
    }

    pub fn remove(&mut self, id: i32) {
        let at = self.find(id);
        if at >= 0 {
            self.items.remove(at as usize);
        }
    }

    /// Forgets every item but not the focus: a screen that rebuilds its items
    /// (clear, then add) keeps its place as long as the focused id comes back.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Call these as often as you like: items may move, scroll and animate.
    pub fn set_rect(&mut self, id: i32, rect: Rect) {
        let at = self.find(id);
        if at >= 0 {
            self.items[at as usize].rect = rect;
        }
    }

    pub fn set_clip(&mut self, id: i32, clip: Rect) {
        let at = self.find(id);
        if at >= 0 {
            self.items[at as usize].clip = clip;
        }
    }

    pub fn set_enabled(&mut self, id: i32, enabled: bool) {
        let at = self.find(id);
        if at >= 0 {
            self.items[at as usize].enabled = enabled;
        }
    }

    pub fn set_radius(&mut self, id: i32, radius: f32) {
        let at = self.find(id);
        if at >= 0 {
            self.items[at as usize].radius = radius;
        }
    }

    /// Overrides where `direction` leads from `id`: another item's id,
    /// kNeighbourNone for "nowhere", kNeighbourAuto to give it back to geometry.
    pub fn set_neighbour(&mut self, id: i32, direction: Direction, target: i32) {
        let at = self.find(id);
        if at < 0 {
            return;
        }
        {
            let slot = override_of(&mut self.items[at as usize], direction);
            if let Some(slot) = slot {
                *slot = target;
            }
        }
    }

    pub fn item(&self, id: i32) -> Option<&FocusItem> {
        let at = self.find(id);
        self.items.get(at as usize)
    }

    pub fn count(&self) -> i32 {
        self.items.len() as i32
    }

    /// The focused item's id, or -1 when the group has none.
    pub fn focus(&self) -> i32 {
        if self.find(self.focus) >= 0 {
            self.focus
        } else {
            -1
        }
    }

    /// The focused item's scope (0 when there is none).
    pub fn focus_scope(&self) -> i32 {
        let focused = self.item(self.focus);
        if let Some(focused) = focused {
            focused.scope
        } else {
            0
        }
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, id: i32, snap: bool) {
        if self.find(id) < 0 {
            return;
        }
        self.focus_on(id, snap);
    }

    /// The item a move in this direction would reach, or -1: what handle()
    /// does, without doing it.
    pub fn neighbour(&self, direction: Direction) -> i32 {
        self.resolve(direction, self.style.wrap)
    }

    /// The group has the screen's focus. While it has not, the highlight fades
    /// to style.inactive; simply do not call handle() then.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// 0..1: how much of this item the highlight covers right now. An item's
    /// own focus amount (for its text colour, a lift, a glow) without a spring
    /// per item.
    pub fn focus_amount(&self, id: i32) -> f32 {
        let target = self.item(id);
        if target.is_none() {
            return 0.0;
        }
        let active = clamp01(self.active_amount.value);
        if !self.placed {
            return if id == self.focus { active } else { 0.0 };
        }
        let r = target.unwrap().rect;
        self.highlight.coverage(Rect::new(
            r.x - self.origin_x,
            r.y - self.origin_y,
            r.w,
            r.h,
        )) * active
    }

    /// Where the highlight is now, shake included.
    pub fn highlight_rect(&self, time: f32) -> Rect {
        if !self.placed {
            let focused = self.item(self.focus);
            return if let Some(focused) = focused {
                focused.rect
            } else {
                Rect::new(0.0, 0.0, 0.0, 0.0)
            };
        }
        let r = self.highlight.rect(time);
        Rect::new(r.x + self.origin_x, r.y + self.origin_y, r.w, r.h)
    }

    /// Keeps the focus among the items of `scope` and moves it there: to
    /// `focus_id`, or the item remembered for that scope, or its first one.
    pub fn push_scope(&mut self, scope: i32, focus_id: i32, snap: bool) {
        self.layers.push(FocusGroupLayer {
            scope,
            previous: self.focus,
        });
        let wanted = self.item(focus_id);
        let mut target = if let Some(wanted) = wanted
            && self.navigable(wanted)
        {
            focus_id
        } else {
            -1
        };
        if target < 0 {
            let last = self.item(self.remembered(scope));
            target = if let Some(last) = last
                && self.navigable(last)
            {
                last.id
            } else {
                self.first_navigable(scope, false)
            };
        }
        if target >= 0 {
            self.focus_on(target, snap);
        }
    }

    /// Lifts the restriction and returns the focus to where it was.
    pub fn pop_scope(&mut self, snap: bool) {
        if self.layers.is_empty() {
            return;
        }
        let previous = self.layers[self.layers.len() - 1].previous;
        self.layers.pop();
        let before = self.item(previous);
        if let Some(before) = before
            && self.navigable(before)
        {
            self.focus_on(previous, snap);
        } else {
            {
                let first = self.first_navigable(0, true);
                if first >= 0 {
                    self.focus_on(first, snap);
                }
            }
        }
    }

    pub fn scope_depth(&self) -> i32 {
        self.layers.len() as i32
    }

    /// Forgets the item remembered for a scope (its content changed).
    pub fn forget(&mut self, scope: i32) {
        self.memory.retain(|entry| entry.scope != scope);
    }

    /// moved: the focus went to another item. refused: there is none that way.
    /// activated / cancelled: confirm and back, passed through for the screen.
    /// none with exit() set: the move left through an edge in style.exits.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let focused = self.item(self.focus);
        if focused.is_none() || !self.navigable(focused.unwrap()) {
            // Nothing to move from (an empty modal layer, say). Back still means
            // back, so such a layer can be left.
            if input.is_pressed(Action::Back) {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.cancel,
                    -1.0,
                    1.0,
                    1.0,
                );
                return Event::Cancelled;
            }
            return Event::None;
        }
        let x = focused.unwrap().rect.cx();
        if input.nav != Direction::None {
            // A held direction stops at the end instead of running round and round.
            let target = self.resolve(input.nav, self.style.wrap && !input.nav_repeat);
            if target < 0 {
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
            self.focus_on(target, false);
            let to = self.item(target).unwrap().rect;
            let pitch = if self.style.pitch_by_height {
                lerp(1.05, 0.95, clamp01(to.cy() / VIRTUAL_HEIGHT))
            } else {
                1.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                to.cx(),
                pitch,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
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

    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        // The focused item went away or was disabled: the nearest one that can
        // take the focus does, so the screen is never left without one.
        let mut focused = self.item(self.focus);
        if !self.items.is_empty() && (focused.is_none() || !self.navigable(focused.unwrap())) {
            let mut nearest: i32 = -1;
            let mut least: f32 = 0.0;
            for at1 in 0..self.items.len() {
                if !self.navigable(&self.items[at1]) {
                    continue;
                }
                let dx = self.items[at1].rect.cx() - self.tracked_rect.cx();
                let dy = self.items[at1].rect.cy() - self.tracked_rect.cy();
                let distance = dx * dx + dy * dy;
                if nearest < 0 || distance < least {
                    nearest = self.items[at1].id;
                    least = distance;
                }
            }
            if nearest >= 0 {
                self.focus_on(nearest, self.tracked < 0);
            }
            focused = self.item(self.focus);
            if focused.is_some() && !self.navigable(focused.unwrap()) {
                focused = None;
            }
        }
        let rect = focused.map(|focused| focused.rect);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        if let Some(r) = rect {
            if !self.placed {
                self.origin_x = 0.0;
                self.origin_y = 0.0;
                self.highlight.snap(r);
                self.placed = true;
            } else if self.tracked == self.focus {
                // The same item as last frame, somewhere else: it scrolled or
                // animated, and the highlight's whole space moves with it.
                self.origin_x += r.x - self.tracked_rect.x;
                self.origin_y += r.y - self.tracked_rect.y;
            }
            self.tracked = self.focus;
            self.tracked_rect = r;
            self.highlight.target(Rect::new(
                r.x - self.origin_x,
                r.y - self.origin_y,
                r.w,
                r.h,
            ));
        }
        self.highlight.update(dt, &self.style.base);
    }

    /// Draws the highlight. Kinds that fill (fill, tint, bar, glow) go under
    /// the items' text, so call it between their surfaces and their words;
    /// a ring can be drawn last.
    pub fn draw(&self, canvas: &Canvas<'_>) {
        let focused = self.item(self.focus);
        if focused.is_none() {
            return;
        }
        let amount = lerp(self.style.inactive, 1.0, clamp01(self.active_amount.value));
        if amount <= 0.001 {
            return;
        }
        let mut look = self.style.highlight;
        if focused.unwrap().radius >= 0.0 {
            look.radius = focused.unwrap().radius;
        }
        look.grow -= self.style.press * self.press.value; // a press pushes it in for a moment
        // The clip of the item applies once the highlight has reached it: on its
        // way in from another region it must not be cut by a clip it is not in.
        let clipped = focused.unwrap().clip.w > 0.0
            && intersects(self.highlight_rect(canvas.time), focused.unwrap().clip);
        if clipped {
            canvas
                .list
                .push_clip(focused.unwrap().clip.inset(-self.style.clip_bleed));
        }
        if look.kind == HighlightKind::Ring
            && self.style.base.theme.style == SurfaceStyle::Bevel
            && focused.unwrap().picture
        {
            // The dotted rectangle belongs inside a control; on a picture it is
            // lost. Old desktops put the selection colour around the chosen icon
            // and the dotted rectangle around that.
            let r = self.highlight_rect(canvas.time).inset(-look.grow);
            let paint = Painter::new(
                canvas.list,
                canvas.fonts,
                &self.style.base.theme,
                canvas.glass,
            );
            let block = self.style.base.theme.primary.with_alpha(amount);
            canvas
                .list
                .bordered_rect(r.inset(-6.0), 0.0, block.with_alpha(0.0), 6.0, block);
            paint.focus_ring(r.inset(-17.0), 0.0, amount);
        } else if self.placed {
            canvas
                .list
                .push_transform(1.0, 0.0, 0.0, self.origin_x, self.origin_y);
            self.highlight.draw(canvas, &self.style.base, look, amount);
            canvas.list.pop_transform();
        } else {
            // Drawn before the first update(): there is no glide to show yet.
            let mut still = Highlight::default();
            still.snap(focused.unwrap().rect);
            still.draw(canvas, &self.style.base, look, amount);
        }
        if clipped {
            canvas.list.pop_clip();
        }
    }

    /// The cost of moving from one rectangle to another in a direction, as the
    /// formula above gives it; negative when `to` is not a candidate.
    pub fn cost(from: Rect, to: Rect, direction: Direction, style: &FocusGroupStyle) -> f32 {
        // Every direction is turned into "ahead": near and far are the edges
        // along the way, low and high the extent across it.
        let from_near: f32;
        let from_far: f32;
        let to_near: f32;
        let to_far: f32;
        let from_low: f32;
        let from_high: f32;
        let to_low: f32;
        let to_high: f32;
        let across = direction == Direction::Left || direction == Direction::Right;
        if direction == Direction::None {
            return -1.0;
        }
        if across {
            from_low = from.y;
            from_high = from.y + from.h;
            to_low = to.y;
            to_high = to.y + to.h;
        } else {
            from_low = from.x;
            from_high = from.x + from.w;
            to_low = to.x;
            to_high = to.x + to.w;
        }
        match direction {
            Direction::Right => {
                from_near = from.x;
                from_far = from.x + from.w;
                to_near = to.x;
                to_far = to.x + to.w;
            }
            Direction::Left => {
                from_near = -(from.x + from.w);
                from_far = -from.x;
                to_near = -(to.x + to.w);
                to_far = -to.x;
            }
            Direction::Down => {
                from_near = from.y;
                from_far = from.y + from.h;
                to_near = to.y;
                to_far = to.y + to.h;
            }
            _ => {
                from_near = -(from.y + from.h);
                from_far = -from.y;
                to_near = -(to.y + to.h);
                to_far = -to.y;
            }
        }
        // Further that way with both edges, or it is not "that way" at all (an
        // item wider than this one in the row below is not "to the right").
        const SLACK: f32 = 0.5;
        if to_near <= from_near + SLACK || to_far <= from_far + SLACK {
            return -1.0;
        }
        let along = (to_near - from_far).max(0.0);
        let shared = from_high.min(to_high) - from_low.max(to_low);
        let smaller = (from_high - from_low).min(to_high - to_low);
        let overlap = if smaller > 0.0 {
            clamp01(shared / smaller)
        } else if shared >= 0.0 {
            1.0
        } else {
            0.0
        };
        let side = (-shared).max(0.0);
        along
            + style.misalign * (1.0 - overlap)
            + style.side_weight * side
            + (if overlap > 0.0 { 0.0 } else { style.beam_bias })
    }

    fn find(&self, id: i32) -> i32 {
        for i in 0..self.items.len() {
            if self.items[i].id == id {
                return i as i32;
            }
        }
        -1
    }

    fn navigable(&self, item: &FocusItem) -> bool {
        item.enabled
            && (self.layers.is_empty() || item.scope == self.layers[self.layers.len() - 1].scope)
    }

    fn first_navigable(&self, scope: i32, any_scope: bool) -> i32 {
        for item in &self.items {
            if self.navigable(item) && (any_scope || item.scope == scope) {
                return item.id;
            }
        }
        -1
    }

    fn best_from(&self, from: Rect, direction: Direction, skip: i32) -> i32 {
        let mut best: i32 = -1;
        let mut lowest: f32 = 0.0;
        for candidate in &self.items {
            if candidate.id == skip || !self.navigable(candidate) {
                continue;
            }
            let value = Self::cost(from, candidate.rect, direction, &self.style);
            if value < 0.0 {
                continue;
            }
            if best < 0 || value < lowest {
                best = candidate.id;
                lowest = value;
            }
        }
        best
    }

    fn resolve(&self, direction: Direction, wrap: bool) -> i32 {
        let focused = self.item(self.focus);
        if focused.is_none() || direction == Direction::None {
            return -1;
        }
        let fixed = override_of_2(focused.unwrap(), direction);
        if fixed == NEIGHBOUR_NONE {
            return -1;
        }
        if fixed >= 0 {
            let target = self.item(fixed);
            if let Some(target) = target
                && self.navigable(target)
            {
                return fixed;
            }
        }
        let mut best = self.best_from(focused.unwrap().rect, direction, focused.unwrap().id);
        if best < 0 && wrap {
            // Wrapping is the same search from a place just before every item:
            // the far end of the same row or column is then the nearest ahead.
            let mut left = focused.unwrap().rect.x;
            let mut top = focused.unwrap().rect.y;
            let mut right = focused.unwrap().rect.x + focused.unwrap().rect.w;
            let mut bottom = focused.unwrap().rect.y + focused.unwrap().rect.h;
            for other in &self.items {
                if !self.navigable(other) {
                    continue;
                }
                left = left.min(other.rect.x);
                top = top.min(other.rect.y);
                right = right.max(other.rect.x + other.rect.w);
                bottom = bottom.max(other.rect.y + other.rect.h);
            }
            let mut from = focused.unwrap().rect;
            if direction == Direction::Right {
                from.x = left - from.w - 1.0;
            } else if direction == Direction::Left {
                from.x = right + 1.0;
            } else if direction == Direction::Down {
                from.y = top - from.h - 1.0;
            } else {
                from.y = bottom + 1.0;
            }
            best = self.best_from(from, direction, focused.unwrap().id);
        }
        if best >= 0 && self.style.remember {
            let target = self.item(best);
            if let Some(target) = target
                && target.scope != focused.unwrap().scope
            {
                let last = self.item(self.remembered(target.scope));
                if let Some(last) = last
                    && self.navigable(last)
                {
                    best = last.id;
                }
            }
        }
        best
    }

    fn remembered(&self, scope: i32) -> i32 {
        for &entry in &self.memory {
            if entry.scope == scope {
                return entry.id;
            }
        }
        -1
    }

    fn remember(&mut self, item: &FocusItem) {
        for entry in &mut self.memory {
            if entry.scope == item.scope {
                entry.id = item.id;
                return;
            }
        }
        self.memory.push(FocusGroupMemory {
            scope: item.scope,
            id: item.id,
        });
    }

    fn focus_on(&mut self, id: i32, snap: bool) {
        self.focus = id;
        {
            let focused = self.item(id).cloned();
            if let Some(focused) = focused {
                self.remember(&focused);
            }
        }
        if snap {
            self.placed = false;
        }
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn override_of(item: &mut FocusItem, direction: Direction) -> Option<&mut i32> {
    match direction {
        Direction::Up => {
            return Some(&mut item.up);
        }
        Direction::Down => {
            return Some(&mut item.down);
        }
        Direction::Left => {
            return Some(&mut item.left);
        }
        Direction::Right => {
            return Some(&mut item.right);
        }
        Direction::None => {}
    }
    None
}

fn override_of_2(item: &FocusItem, direction: Direction) -> i32 {
    match direction {
        Direction::Up => {
            return item.up;
        }
        Direction::Down => {
            return item.down;
        }
        Direction::Left => {
            return item.left;
        }
        Direction::Right => {
            return item.right;
        }
        Direction::None => {}
    }
    NEIGHBOUR_AUTO
}
