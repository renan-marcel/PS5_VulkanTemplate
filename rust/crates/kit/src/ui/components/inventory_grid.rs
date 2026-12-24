// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: InventoryGrid, slots of items you lift and set down.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, stagger};
use crate::gfx::draw_list::{Color, FULL_UV, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, play_cue, refuse,
};
use crate::ui::components::progress::solid_surface;
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct InventoryItem {
    /// unique and not 0: every animation is keyed by it
    pub id: i32,
    pub name: String,
    pub count: i32,
    /// above 1 the count is shown and like kinds may merge
    pub max_stack: i32,
    /// what it is; the default merge rule stacks equal, non-zero kinds
    pub kind: i32,
    /// for set_filter()
    pub category: i32,
    /// the frame; alpha 0: the theme's muted ink
    pub rarity: Color,
    /// the placeholder icon; alpha 0: from the rarity
    pub tint: Color,
    /// the icon; 0 draws the placeholder
    pub texture: u32,
    pub uv: Rect,
    /// yours
    pub tag: i32,
}

impl Default for InventoryItem {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            count: 1,
            max_stack: 1,
            kind: 0,
            category: 0,
            rarity: Color::new(0.0, 0.0, 0.0, 0.0),
            tint: Color::new(0.0, 0.0, 0.0, 0.0),
            texture: 0,
            uv: FULL_UV,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum InventoryAction {
    #[default]
    None,
    /// lifted out of `from`
    Picked,
    /// set down in an empty slot `to`
    Placed,
    /// set down in `to`; the item that was there (`other`) went to `from`
    Swapped,
    /// `amount` units went into `other`; the hand may still hold the rest
    Merged,
    /// back was pressed: the item went back to `from`
    Returned,
}

impl InventoryAction {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Picked,
        Self::Placed,
        Self::Swapped,
        Self::Merged,
        Self::Returned,
    ];
}

/// What the last `changed` event did.
#[derive(Clone, Copy)]
pub struct InventoryMove {
    pub action: InventoryAction,
    /// the id of the item that was in the hand
    pub item: i32,
    /// the slot it was lifted from
    pub from: i32,
    /// the slot the action happened on
    pub to: i32,
    /// the id of the item it met there, or 0
    pub other: i32,
    /// units merged
    pub amount: i32,
}

impl InventoryMove {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        action: InventoryAction::None,
        item: 0,
        from: -1,
        to: -1,
        other: 0,
        amount: 0,
    };
}

impl Default for InventoryMove {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct InventoryStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub columns: i32,
    pub rows: i32,
    /// 0: the largest square slots that fit the bounds
    pub slot_size: f32,
    pub gap: f32,
    /// between a slot's well and the item in it
    pub tile_inset: f32,
    /// between the item's frame and its icon
    pub icon_inset: f32,
    pub count_size: f32,
    /// items wear a frame in their rarity colour
    pub rarity_frame: bool,
    /// the placeholder icon shows the name's first letter
    pub letters: bool,
    /// opacity of items the filter leaves out
    pub filtered_dim: f32,
    /// the lifted item's size
    pub carry_scale: f32,
    /// how far it floats above the focused slot
    pub carry_lift: f32,
    /// radians it leans at full speed; 0 keeps it upright
    pub tilt: f32,
    /// past an edge comes the opposite one
    pub wrap: bool,
    /// edges that hand the focus back (never while carrying)
    pub exits: EdgeExits,
    /// seconds between slots arriving; 0 for none
    pub entrance_step: f32,
    pub pickup: Cue,
    pub let_go: Cue,
    pub swap: Cue,
    /// pitched up as the stack fills
    pub merge: Cue,
}

impl Default for InventoryStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            columns: 6,
            rows: 4,
            slot_size: 0.0,
            gap: 12.0,
            tile_inset: 5.0,
            icon_inset: 12.0,
            count_size: 19.0,
            rarity_frame: true,
            letters: true,
            filtered_dim: 0.26,
            carry_scale: 1.16,
            carry_lift: 22.0,
            tilt: 0.16,
            wrap: false,
            exits: EdgeExits::default(),
            entrance_step: 0.012,
            pickup: Cue::Pickup,
            let_go: Cue::Drop,
            swap: Cue::Rotate,
            merge: Cue::Merge,
        }
    }
}

#[derive(Clone)]
pub struct InventoryGridEntry {
    pub item: InventoryItem,
    /// -1: in the hand
    pub slot: i32,
    /// >= 0: merged away, seconds since
    pub fade: f32,
    /// ... the slot it dissolves into
    pub into: i32,
    /// its centre, relative to the bounds' corner
    pub x: Spring,
    pub y: Spring,
    /// 0 resting .. 1 carried
    pub lift: Spring,
    /// its stack just grew
    pub bump: Pulse,
}

impl Default for InventoryGridEntry {
    fn default() -> Self {
        Self {
            item: InventoryItem::default(),
            slot: -1,
            fade: -1.0,
            into: -1,
            x: Spring::default(),
            y: Spring::default(),
            lift: Spring::default(),
            bump: Pulse::default(),
        }
    }
}

/// A bag: fixed slots, items that live in them, and one gesture to rearrange
/// them. Confirm lifts the focused item; it floats above the focus, leaning
/// into its movement; confirm sets it down, swaps it with what is there or
/// merges two stacks; back puts it where it came from. Every item springs to
/// wherever it now lives, so nothing teleports.
///
///   ui::InventoryGrid bag;
///   bag.style.theme = theme;
///   bag.style.columns = 6;
///   bag.put(0, {1, "Tonic", 3, 9, kTonic});
///   bag.put(7, {2, "Tonic", 4, 9, kTonic});
///   bag.set_bounds({96, 300, 660, 440});
///   ...
///   if (bag.handle(input, feedback) == ui::Event::changed)
///       save(bag.last_move());
///   bag.update(dt);
///   bag.draw(canvas);
#[derive(Clone)]
pub struct InventoryGrid {
    pub style: InventoryStyle,
    /// draws an item's icon instead of its texture or placeholder
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &InventoryItem, f32)>>,
    /// unset: default_merge()
    pub merge: Option<Rc<dyn Fn(&InventoryItem, &InventoryItem) -> i32>>,
    entries: Vec<InventoryGridEntry>,
    bounds: Rect,
    focus: i32,
    held: i32,
    origin: i32,
    filter: i32,
    active: bool,
    age: f32,
    move_: InventoryMove,
    exit: Direction,
    /// relative to the bounds' corner
    highlight: Highlight,
    carrying: Spring,
}

impl Default for InventoryGrid {
    fn default() -> Self {
        Self {
            style: InventoryStyle::default(),
            icon: None,
            merge: None,
            entries: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 660.0, 440.0),
            focus: 0,
            held: 0,
            origin: -1,
            filter: -1,
            active: true,
            age: 10.0,
            move_: InventoryMove::default(),
            exit: Direction::None,
            highlight: Highlight::default(),
            carrying: Spring::default(),
        }
    }
}

impl InventoryGrid {
    /// Equal non-zero kinds stack, up to the target's max_stack.
    pub fn default_merge(held: &InventoryItem, target: &InventoryItem) -> i32 {
        if held.kind == 0 || held.kind != target.kind || target.max_stack <= 1 {
            return 0;
        }
        (target.max_stack - target.count).max(0).min(held.count)
    }

    /// Empties the bag (and the hand).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.held = 0;
        self.origin = -1;
        self.move_ = InventoryMove::default();
    }

    /// Puts an item into an empty slot without animation. False when the slot
    /// is taken or out of range, or the id is 0 or already in the bag.
    pub fn put(&mut self, slot: i32, item: InventoryItem) -> bool {
        if slot < 0
            || slot >= self.slot_count()
            || item.id == 0
            || self.entry_at_mut(slot).is_some()
            || self.entry_of(item.id).is_some()
        {
            return false;
        }
        let mut entry = InventoryGridEntry {
            item,
            slot,
            ..InventoryGridEntry::default()
        };
        let at = self.local_rect(slot);
        entry.x.snap(at.cx());
        entry.y.snap(at.cy());
        self.entries.push(entry);
        true
    }

    pub fn remove(&mut self, id: i32) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.item.id != id);
        if self.held == id {
            self.held = 0;
            self.origin = -1;
        }
        self.entries.len() != before
    }

    /// The item resting in a slot (not the carried one); `None` when empty.
    pub fn at(&self, slot: i32) -> Option<&InventoryItem> {
        let entry = if slot >= 0 {
            self.entry_at_2(slot)
        } else {
            None
        };
        entry.map(|entry| &entry.item)
    }

    pub fn find(&self, id: i32) -> Option<&InventoryItem> {
        for entry in &self.entries {
            if entry.item.id == id && entry.fade < 0.0 {
                return Some(&entry.item);
            }
        }
        None
    }

    /// The slot an item rests in; -1 while it is carried or unknown.
    pub fn slot_of(&self, id: i32) -> i32 {
        for entry in &self.entries {
            if entry.item.id == id && entry.fade < 0.0 {
                return entry.slot;
            }
        }
        -1
    }

    pub fn item_count(&self) -> i32 {
        let mut count: i32 = 0;
        for entry in &self.entries {
            count += if entry.fade < 0.0 { 1 } else { 0 };
        }
        count
    }

    pub fn slot_count(&self) -> i32 {
        self.style.columns.max(1) * self.style.rows.max(1)
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        // Positions are relative to the corner, but the cell size may have
        // changed: settle everything where it now belongs.
        for at1 in 0..self.entries.len() {
            if self.entries[at1].slot < 0 {
                continue;
            }
            let at = self.local_rect(self.entries[at1].slot);
            self.entries[at1].x.snap(at.cx());
            self.entries[at1].y.snap(at.cy());
        }
        self.focus = self.focus.max(0).min(self.slot_count() - 1);
        self.highlight.snap(self.local_rect(self.focus));
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, slot: i32, snap: bool) {
        self.focus = slot.max(0).min(self.slot_count() - 1);
        self.highlight.target(self.local_rect(self.focus));
        if snap {
            self.highlight.snap(self.local_rect(self.focus));
        }
    }

    /// The id of the carried item, or 0.
    pub fn holding(&self) -> i32 {
        self.held
    }

    pub fn last_move(&self) -> InventoryMove {
        self.move_
    }

    /// Items of other categories fade and cannot be lifted; -1 shows all.
    pub fn set_filter(&mut self, category: i32) {
        self.filter = category;
    }

    pub fn filter(&self) -> i32 {
        self.filter
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// moved: the focus went to another slot. changed: an item was lifted,
    /// set down, swapped, merged or returned (see last_move()). cancelled:
    /// back with an empty hand. refused: an edge, an empty or filtered slot.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.focus = self.focus.max(0).min(self.slot_count() - 1);
        let x = self.slot_rect(self.focus).cx();
        let across = self.style.columns.max(1);
        let down = self.style.rows.max(1);
        if input.nav != Direction::None {
            let mut column = self.focus % across;
            let mut row = self.focus / across;
            column += if input.nav == Direction::Right {
                1
            } else if input.nav == Direction::Left {
                -1
            } else {
                0
            };
            row += if input.nav == Direction::Down {
                1
            } else if input.nav == Direction::Up {
                -1
            } else {
                0
            };
            if column < 0 || column >= across || row < 0 || row >= down {
                // The hand never leaves the bag with something in it.
                if self.held == 0 && self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                if !self.style.wrap || input.nav_repeat {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                column = (column + across) % across;
                row = (row + down) % down;
            }
            self.focus = row * across + column;
            self.highlight.target(self.local_rect(self.focus));
            // Carrying sounds a little lower: the hand is full.
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.slot_rect(self.focus).cx(),
                if self.held != 0 { 0.9 } else { 1.0 },
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            let resting = |entry: &InventoryGridEntry| entry.slot == self.focus && entry.fade < 0.0;
            let here = self.entries.iter().position(resting);
            if self.held == 0 {
                let Some(here) = here.filter(|&here| self.shown(&self.entries[here].item)) else {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                };
                self.held = self.entries[here].item.id;
                self.origin = self.focus;
                self.entries[here].slot = -1;
                self.move_ = InventoryMove {
                    action: InventoryAction::Picked,
                    item: self.held,
                    from: self.origin,
                    to: self.focus,
                    other: 0,
                    amount: 0,
                };
                play_cue(feedback, &self.style.base, self.style.pickup, x, 1.0, 1.0);
                return Event::Changed;
            }
            let carried =
                |entry: &InventoryGridEntry| entry.item.id == self.held && entry.fade < 0.0;
            let Some(held) = self.entries.iter().position(carried) else {
                self.held = 0;
                return Event::None;
            };
            self.move_ = InventoryMove {
                action: InventoryAction::Placed,
                item: self.held,
                from: self.origin,
                to: self.focus,
                other: 0,
                amount: 0,
            };
            let Some(here) = here else {
                self.entries[held].slot = self.focus;
                self.held = 0;
                play_cue(feedback, &self.style.base, self.style.let_go, x, 1.0, 1.0);
                return Event::Changed;
            };
            let (a, b) = (&self.entries[held].item, &self.entries[here].item);
            let wanted = if let Some(merge) = &self.merge {
                merge(a, b)
            } else {
                Self::default_merge(a, b)
            };
            let amount = wanted.max(0).min(a.count);
            self.move_.other = b.id;
            if amount > 0 {
                self.entries[here].item.count += amount;
                self.entries[held].item.count -= amount;
                self.entries[here].bump.trigger(1.0);
                self.move_.action = InventoryAction::Merged;
                self.move_.amount = amount;
                let stack = &self.entries[here].item;
                let full = if stack.max_stack > 0 {
                    stack.count as f32 / stack.max_stack as f32
                } else {
                    1.0
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.merge,
                    x,
                    0.9 + 0.3 * clamp01(full),
                    1.0,
                );
                if self.entries[held].item.count <= 0 {
                    // Nothing left in the hand: the tile dissolves into the stack.
                    self.entries[held].fade = 0.0;
                    self.entries[held].into = self.focus;
                    self.held = 0;
                }
                return Event::Changed;
            }
            // They do not stack: trade places. The origin is free, since the
            // carried item left it.
            self.entries[here].slot = self.origin;
            self.entries[held].slot = self.focus;
            self.held = 0;
            self.move_.action = InventoryAction::Swapped;
            play_cue(feedback, &self.style.base, self.style.swap, x, 1.0, 1.0);
            return Event::Changed;
        }
        if input.is_pressed(Action::Back) {
            if self.held != 0 {
                let origin = self.origin;
                if let Some(held) = self.entry_of(self.held) {
                    held.slot = origin;
                }
                self.move_ = InventoryMove {
                    action: InventoryAction::Returned,
                    item: self.held,
                    from: self.origin,
                    to: self.origin,
                    other: 0,
                    amount: 0,
                };
                self.held = 0;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.cancel,
                    x,
                    1.0,
                    1.0,
                );
                return Event::Changed;
            }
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
        self.focus = self.focus.max(0).min(self.slot_count() - 1);
        self.highlight.target(self.local_rect(self.focus));
        self.highlight.update(dt, &self.style.base);
        self.carrying.target = if self.held != 0 { 1.0 } else { 0.0 };
        self.carrying.update(dt, 12.0);
        let omega = self.style.base.omega().max(16.0);
        let under = self.local_rect(self.focus);
        for at1 in 0..self.entries.len() {
            let carried = self.entries[at1].slot < 0 && self.entries[at1].fade < 0.0;
            let mut home = under;
            if self.entries[at1].fade >= 0.0 {
                self.entries[at1].fade += dt;
                home = self.local_rect(self.entries[at1].into.max(0));
            } else if !carried {
                home = self.local_rect(self.entries[at1].slot.min(self.slot_count() - 1));
            }
            self.entries[at1].x.target = home.cx();
            self.entries[at1].y.target = home.cy();
            // The carried item trails the focus a little, which is what makes it
            // lean; resting items go straight home.
            self.entries[at1]
                .x
                .update(dt, if carried { 15.0 } else { omega });
            self.entries[at1]
                .y
                .update(dt, if carried { 15.0 } else { omega });
            self.entries[at1].lift.target = if carried { 1.0 } else { 0.0 };
            self.entries[at1].lift.update(dt, 18.0);
            self.entries[at1].bump.update(dt, 9.0);
        }
        self.entries.retain(|entry| entry.fade < FADE_TIME);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let calm = self.style.base.reduced_motion;
        let count = self.slot_count();
        let across = self.style.columns.max(1);
        let size = self.cell();
        let radius = theme.radius.min(size * 0.22);
        let carrying = clamp01(self.carrying.value);
        let entrance = |slot: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || calm {
                return cubic_out(self.age / 0.2);
            }
            // A diagonal wave from the top-left corner.
            stagger(
                self.age,
                slot % across + slot / across,
                self.style.entrance_step * 3.0,
                0.3,
            )
        };
        for slot in 0..count {
            let r = self.slot_rect(slot);
            let in_ = entrance(slot);
            if in_ <= 0.0 {
                continue;
            }
            list.push_opacity(in_);
            paint.well(r, radius, theme.surface_high);
            // Where the carried item came from: the place back would return it to.
            if slot == self.origin && carrying > 0.01 {
                paint.stroke(
                    r.inset(4.0),
                    (radius - 4.0).max(0.0),
                    2.0,
                    theme.text_muted.with_alpha(0.7 * carrying),
                );
            }
            list.pop_opacity();
        }
        for entry in &self.entries {
            if entry.slot < 0 && entry.fade < 0.0 {
                continue;
            } // the carried one is drawn last
            let in_ = entrance(entry.slot.max(0));
            if in_ <= 0.0 {
                continue;
            }
            list.push_opacity(in_);
            self.draw_item(canvas, entry);
            list.pop_opacity();
        }
        list.push_transform(1.0, 0.0, 0.0, self.bounds.x, self.bounds.y);
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            radius,
            ..HighlightStyle::default()
        };
        self.highlight.draw(
            canvas,
            &self.style.base,
            ring,
            (if self.active { 1.0 } else { 0.35 }) * entrance(self.focus),
        );
        list.pop_transform();
        for entry in &self.entries {
            if entry.slot < 0 && entry.fade < 0.0 {
                self.draw_item(canvas, entry);
            }
        }
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// style.exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn slot_rect(&self, slot: i32) -> Rect {
        let mut r = self.local_rect(slot);
        r.x += self.bounds.x;
        r.y += self.bounds.y;
        r
    }

    fn cell(&self) -> f32 {
        if self.style.slot_size > 0.0 {
            return self.style.slot_size;
        }
        let across = self.style.columns.max(1) as f32;
        let down = self.style.rows.max(1) as f32;
        let by_width = (self.bounds.w - self.style.gap * (across - 1.0)) / across;
        let by_height = (self.bounds.h - self.style.gap * (down - 1.0)) / down;
        by_width.min(by_height).max(8.0)
    }

    fn local_rect(&self, slot: i32) -> Rect {
        let across = self.style.columns.max(1);
        let down = self.style.rows.max(1);
        let size = self.cell();
        let width = across as f32 * (size + self.style.gap) - self.style.gap;
        let height = down as f32 * (size + self.style.gap) - self.style.gap;
        let x = (self.bounds.w - width) * 0.5;
        let y = (self.bounds.h - height) * 0.5;
        Rect::new(
            x + (slot % across) as f32 * (size + self.style.gap),
            y + (slot / across) as f32 * (size + self.style.gap),
            size,
            size,
        )
    }

    fn entry_at_mut(&mut self, slot: i32) -> Option<&mut InventoryGridEntry> {
        for entry in &mut self.entries {
            if entry.slot == slot && entry.fade < 0.0 {
                return Some(&mut *entry);
            }
        }
        None
    }

    fn entry_at_2(&self, slot: i32) -> Option<&InventoryGridEntry> {
        self.entries
            .iter()
            .find(|&entry| entry.slot == slot && entry.fade < 0.0)
            .map(|v| v as _)
    }

    fn entry_of(&mut self, id: i32) -> Option<&mut InventoryGridEntry> {
        for entry in &mut self.entries {
            if entry.item.id == id && entry.fade < 0.0 {
                return Some(&mut *entry);
            }
        }
        None
    }

    fn shown(&self, item: &InventoryItem) -> bool {
        self.filter < 0 || item.category == self.filter
    }

    fn draw_item(&self, canvas: &Canvas<'_>, entry: &InventoryGridEntry) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        let item = &entry.item;
        let calm = self.style.base.reduced_motion;
        let lift = clamp01(entry.lift.value);
        let size = self.cell() - 2.0 * self.style.tile_inset;
        let cx = self.bounds.x + entry.x.value;
        let cy = self.bounds.y + entry.y.value - self.style.carry_lift * lift;
        let tile = Rect::new(cx - size * 0.5, cy - size * 0.5, size, size);
        let gone = if entry.fade >= 0.0 {
            clamp01(entry.fade / FADE_TIME)
        } else {
            0.0
        };
        let scale = (if calm {
            1.0
        } else {
            1.0 + (self.style.carry_scale - 1.0) * lift
        }) * (1.0 + 0.1 * entry.bump.value)
            * (1.0 - 0.4 * gone);
        // It leans into its movement: the faster it travels, the further.
        let lean = if calm {
            0.0
        } else {
            (entry.x.velocity * 0.0012).clamp(-1.0, 1.0) * self.style.tilt * lift
        };
        list.push_opacity(
            (if self.shown(item) {
                1.0
            } else {
                self.style.filtered_dim
            }) * (1.0 - gone),
        );
        if lift > 0.01 {
            // The shadow stays on the slot while the item floats above it.
            let let_go = self.style.carry_lift * lift;
            list.shadow(
                Rect::new(
                    tile.x + 4.0,
                    tile.y + let_go + 6.0,
                    tile.w - 8.0,
                    tile.h - 6.0,
                ),
                size * 0.2,
                18.0 + 10.0 * lift,
                (if theme.shadow.a > 0.05 {
                    theme.shadow
                } else {
                    BLACK
                })
                .with_alpha(0.42 * lift),
            );
        }
        list.push_transform(scale, cx, cy, 0.0, 0.0);
        let radius = theme.radius.min(size * 0.2);
        // An item without a rarity wears a quiet frame: halfway between the
        // surface and the muted ink, so it reads in light and dark themes.
        let muted = Color::new(
            theme.text_muted.r,
            theme.text_muted.g,
            theme.text_muted.b,
            1.0,
        );
        let plain = mix(solid_surface(theme), muted, 0.5);
        let rarity = if item.rarity.a > 0.0 {
            item.rarity
        } else {
            plain
        };
        let body = mix(solid_surface(theme), rarity, 0.14);
        let frame = if self.style.rarity_frame {
            theme.border.max(3.0)
        } else {
            0.0
        };
        if lean.abs() > 0.002 {
            // Only round-cornered boxes can turn; a carried item is in motion
            // anyway, and settles back into the theme's own corner.
            if frame > 0.0 {
                list.rotated_rect(tile, radius, lean, rarity);
            }
            list.rotated_rect(tile.inset(frame), (radius - frame).max(0.0), lean, body);
        } else {
            if frame > 0.0 {
                paint.fill(tile, radius, rarity);
            }
            paint.fill(tile.inset(frame), (radius - frame).max(0.0), body);
        }
        let art = tile.inset(self.style.icon_inset.max(frame + 2.0));
        if self.icon.is_some() {
            (self.icon.as_ref().unwrap())(canvas, art, item, lift);
        } else if item.texture != 0 {
            list.image(
                item.texture,
                art,
                item.uv,
                Color::rgb(0xffffff, 1.0),
                radius.min(6.0),
            );
        } else {
            // The placeholder: a plate in the item's tint, with its initial.
            let tint = if item.tint.a > 0.0 {
                item.tint
            } else {
                mix(rarity, body, 0.35)
            };
            let corner = theme.radius.min(art.w * 0.3);
            paint.fill(art, corner, tint);
            if self.style.letters && !item.name.is_empty() {
                let text = art.h * 0.5;
                paint.label(
                    &item.name[..1],
                    art.cx(),
                    art.cy() + text * 0.36,
                    text,
                    Painter::on(tint),
                    Align::Center,
                );
            }
        }
        if item.max_stack > 1 || item.count > 1 {
            let text = format!("{}", item.count);
            let width = paint.label_width(&text, self.style.count_size) + 12.0;
            let height = self.style.count_size + 6.0;
            let plate = Rect::new(
                tile.x + tile.w - width - frame,
                tile.y + tile.h - height - frame,
                width,
                height,
            );
            let full = item.count >= item.max_stack && item.max_stack > 1;
            let back = if full { rarity } else { solid_surface(theme) };
            list.rounded_rect(
                plate,
                if theme.corner == Corner::Round {
                    radius.min(6.0)
                } else {
                    0.0
                },
                back,
            );
            paint.label(
                &text,
                plate.cx(),
                plate.cy() + self.style.count_size * 0.36,
                self.style.count_size,
                if full {
                    Painter::on(rarity)
                } else {
                    theme.text
                },
                Align::Center,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }
}

const BLACK: Color = Color::rgb(0x000000, 1.0);
/// a stack that merged away dissolves over this
const FADE_TIME: f32 = 0.22;
