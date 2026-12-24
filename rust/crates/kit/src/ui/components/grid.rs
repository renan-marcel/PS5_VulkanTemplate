// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: GridView, a scrolling grid of cards with one gliding focus.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, smoothstep, stagger};
use crate::gfx::draw_list::{Color, Rect};
use crate::math::Math;
use crate::ui::components::card::{
    CardItem, CardLook, CardState, EdgeExits, card_frame, card_height, card_lift, card_placed,
    card_ring_reach, card_scale, draw_card, draw_card_halo, draw_card_ring,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, SpringColor, shake};
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum GridWrap {
    /// every edge refuses (or exits, see GridStyle::exits)
    #[default]
    None,
    /// a row and a column each wrap onto themselves
    Rows,
    /// reading order: the end of a row continues on the next one
    Flow,
}

impl GridWrap {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::None, Self::Rows, Self::Flow];
}

#[derive(Clone, Copy)]
pub struct GridStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// how a cell looks: art shape, text, focus treatment
    pub card: CardLook,
    pub columns: i32,
    /// 0: the columns share the width
    pub cell_width: f32,
    /// 0: what a card of that width needs
    pub cell_height: f32,
    pub gap_x: f32,
    pub gap_y: f32,
    /// Room kept inside the bounds so the focused cell can grow and wear its
    /// ring without being clipped. Negative: worked out from the card and theme.
    pub padding: f32,
    /// shown only when the grid overflows
    pub scroll_thumb: bool,
    /// a row cut by the clip fades over this share of its height
    pub edge_fade: f32,
    /// seconds between cells arriving (a diagonal wave); 0 for none
    pub entrance_step: f32,
    pub wrap: GridWrap,
    /// edges that hand the focus back; an exit beats the wrap
    pub exits: EdgeExits,
    /// confirm toggles the item's check and reports `changed`
    pub select_on_confirm: bool,
    /// lower rows sound lower
    pub pitch_by_row: bool,
}

impl Default for GridStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            card: CardLook::default(),
            columns: 5,
            cell_width: 0.0,
            cell_height: 0.0,
            gap_x: 22.0,
            gap_y: 22.0,
            padding: -1.0,
            scroll_thumb: true,
            edge_fade: 0.8,
            entrance_step: 0.035,
            wrap: GridWrap::None,
            exits: EdgeExits::default(),
            select_on_confirm: false,
            pitch_by_row: true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct GridViewLayout {
    pub columns: i32,
    pub rows: i32,
    pub cell_w: f32,
    pub cell_h: f32,
    pub pad_y: f32,
    /// a row plus the gap under it
    pub pitch: f32,
    /// rows that fit in the view entirely
    pub full_rows: i32,
    /// where the rows scroll
    pub view: Rect,
}

impl GridViewLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        columns: 1,
        rows: 0,
        cell_w: 0.0,
        cell_h: 0.0,
        pad_y: 0.0,
        pitch: 0.0,
        full_rows: 1,
        view: Rect::DEFAULT,
    };
}

impl Default for GridViewLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A grid of cards: one focus that glides between cells, rows that scroll on a
/// spring and fade at the edges, soft refusals on all four sides.
///
///   ui::GridView grid;
///   grid.style.theme = theme;
///   grid.style.columns = 6;
///   grid.style.card.art_aspect = 2.0f / 3.0f;       // posters
///   grid.set_items(items);                           // std::vector<ui::CardItem>
///   grid.set_bounds({96, 300, 1728, 600});
///   ...
///   if (grid.handle(input, feedback) == ui::Event::activated) open(grid.focus());
///   grid.update(dt);
///   grid.draw(canvas);
#[derive(Clone)]
pub struct GridView {
    pub style: GridStyle,
    /// replaces the card: draw a cell yourself (the focus ring stays)
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &CardItem, i32, f32)>>,
    /// replaces only the artwork of the default card
    pub art: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32, &CardItem, f32)>>,
    pub accent: Option<Rc<dyn Fn(i32) -> Color>>,
    items: Vec<CardItem>,
    /// 0 or more: set_count() is in charge
    virtual_count: i32,
    blank: CardItem,
    checks: Vec<f32>,
    bounds: Rect,
    focus: i32,
    /// the column the player chose; short rows do not overwrite it
    column: i32,
    active: bool,
    age: f32,
    exit: Direction,
    refused: Direction,
    /// in content space: scrolling must not make it lag
    highlight: Highlight,
    /// the first row in view: the grid scrolls by whole rows
    top_row: i32,
    scroll: Spring,
    glow: SpringColor,
    active_amount: Spring,
    press: Pulse,
    refusal: Pulse,
}

impl Default for GridView {
    fn default() -> Self {
        Self {
            style: GridStyle::default(),
            content: None,
            art: None,
            accent: None,
            items: Vec::new(),
            virtual_count: -1,
            blank: CardItem::default(),
            checks: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 800.0, 500.0),
            focus: 0,
            column: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            refused: Direction::None,
            highlight: Highlight::default(),
            top_row: 0,
            scroll: Spring::default(),
            glow: SpringColor::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl GridView {
    pub fn set_items(&mut self, items: Vec<CardItem>) {
        self.items = items;
        self.virtual_count = -1;
        self.checks = vec![0.0; self.items.len()];
        for i in 0..self.items.len() {
            self.checks[i] = if self.items[i].selected { 1.0 } else { 0.0 };
        }
        self.focus = self.focus.max(0).min((self.count() - 1).max(0));
        self.retarget(true);
    }

    /// A grid over a data source: `count` cells and nothing kept per cell, so
    /// the count may be in the tens of thousands. Every cell is drawn by the
    /// `content` slot, which receives an empty item. set_items() ends it.
    pub fn set_count(&mut self, mut count: i32) {
        count = count.max(0);
        if self.virtual_count == count {
            return;
        }
        let first = self.virtual_count < 0;
        self.items.clear();
        self.checks.clear();
        self.virtual_count = count;
        self.focus = self.focus.max(0).min((count - 1).max(0));
        self.retarget(first);
    }

    pub fn count(&self) -> i32 {
        if self.virtual_count >= 0 {
            self.virtual_count
        } else {
            self.items.len() as i32
        }
    }

    pub fn items(&self) -> &[CardItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut CardItem {
        &mut self.items[index as usize]
    }

    /// Call again after changing sizes in `style` to settle without a glide.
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

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.count() == 0 {
            return;
        }
        self.focus = index.max(0).min(self.count() - 1);
        self.column = self.focus % self.columns();
        self.retarget(snap);
    }

    /// The same, with the focused row scrolled to the top of the view (as far
    /// as the end of the list allows): a jump to the start of a section.
    pub fn set_focus_at_top(&mut self, index: i32) {
        if self.count() == 0 {
            return;
        }
        self.focus = index.max(0).min(self.count() - 1);
        self.column = self.focus % self.columns();
        self.top_row = self.focus / self.columns(); // retarget keeps it in the range the list allows
        self.retarget(true);
    }

    /// An inactive grid keeps a faint ring; do not call handle() meanwhile.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.count() == 0 {
            return Event::None;
        }
        let at = self.layout();
        if input.nav != Direction::None {
            // An edge that is an exit hands the focus over instead of wrapping,
            // and going round is a decision, not something a held direction does.
            let leaves = self.style.exits.allows(input.nav);
            let next = self.step(&at, input.nav, !leaves && !input.nav_repeat);
            if next < 0 || next == self.focus {
                if leaves {
                    self.exit = input.nav;
                    return Event::None;
                }
                self.refused = input.nav;
                let at = self.cell_rect(self.focus).cx();
                return refuse(feedback, &self.style.base, input, &mut self.refusal, at);
            }
            self.focus = next;
            if input.nav == Direction::Left || input.nav == Direction::Right {
                self.column = self.focus % at.columns;
            }
            self.retarget(false);
            let along = if at.rows > 1 {
                (self.focus / at.columns) as f32 / (at.rows - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                at.view.x + self.content_rect(&at, self.focus).cx(),
                if self.style.pitch_by_row {
                    lerp(1.05, 0.95, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        let x = self.cell_rect(self.focus).cx();
        if input.is_pressed(Action::Confirm) {
            if self.virtual_count < 0 && self.items[self.focus as usize].disabled {
                self.refused = Direction::None;
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.press.trigger(1.0);
            if self.virtual_count < 0 && self.style.select_on_confirm {
                let item = &mut self.items[self.focus as usize];
                item.selected = !item.selected;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if item.selected { 1.06 } else { 0.94 },
                    1.0,
                );
                return Event::Changed;
            }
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
        // Every frame, so a change of style (columns, sizes, theme) simply takes
        // effect: the focus and the scroll glide to where they now belong.
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.glow.update(dt, 8.0);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
        let ease = 1.0
            - (-(if self.style.base.reduced_motion {
                40.0
            } else {
                14.0
            }) * dt)
                .exp();
        {
            let mut i: usize = 0;
            while i < self.items.len() && i < self.checks.len() {
                let target = if self.items[i].selected { 1.0 } else { 0.0 };
                self.checks[i] += (target - self.checks[i]) * ease;
                if (target - self.checks[i]).abs() < 0.002 {
                    self.checks[i] = target;
                }
                i += 1;
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.count() == 0 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let at = self.layout();
        let scroll = self.scroll.value;
        let overflow = at.rows > at.full_rows;
        let active = self.active_amount.value;
        // Sideways the clip is wide enough for shadows and rings; up and down it
        // is the bounds themselves once rows scroll through them.
        const BLEED: f32 = 28.0;
        list.push_clip(Rect::new(
            self.bounds.x - BLEED,
            self.bounds.y - (if overflow { 0.0 } else { BLEED }),
            self.bounds.w + 2.0 * BLEED,
            self.bounds.h + (if overflow { 0.0 } else { 2.0 * BLEED }),
        ));
        let on_screen =
            |c: Rect| -> Rect { Rect::new(at.view.x + c.x, at.view.y + c.y - scroll, c.w, c.h) };
        // How visible a cell is: 1 inside the view, fading as its row is cut.
        let visibility = |r: Rect| -> f32 {
            if !overflow || self.style.edge_fade <= 0.0 {
                return 1.0;
            }
            // A row that has scrolled out above is gone entirely, not left as a
            // sliver in the padding.
            let top = self.bounds.y.max(at.view.y - self.style.gap_y);
            let shown = (r.y + r.h - top).min(self.bounds.y + self.bounds.h - r.y);
            // Eased both ways: a sliver is all but gone, half a row is plain to see.
            smoothstep(shown / (r.h * self.style.edge_fade))
        };
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            // Counted from the first row in view: a list entered far down (a
            // jump of thousands of rows) arrives as quickly as one at its top.
            let row = (index / at.columns - self.top_row).max(0);
            stagger(
                self.age,
                row + index % at.columns,
                self.style.entrance_step,
                0.34,
            )
        };
        // A refusal nudges the focused cell and its ring along the refused axis.
        let nudge = shake(self.refusal.value, canvas.time, 9.0, 9.0);
        let vertical = self.refused == Direction::Up || self.refused == Direction::Down;
        let nudge_x = if vertical { 0.0 } else { nudge };
        let nudge_y = if vertical { nudge } else { 0.0 };
        let draw_cell = |index: i32, focus: f32| {
            let item = self.item_at(index);
            let r = on_screen(self.content_rect(&at, index));
            let arrived = entrance(index);
            let alpha = visibility(r) * arrived;
            if alpha <= 0.0 {
                return;
            }
            let held = focus > 0.5;
            let mut state = CardState {
                focus,
                press: if held { self.press.value } else { 0.0 },
                selected: if self.virtual_count < 0 {
                    self.checks[index as usize]
                } else {
                    0.0
                },
                ..CardState::default()
            };
            state.marks = false; // one ring glides for the whole grid
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                if held { nudge_x } else { 0.0 },
                (if self.style.base.reduced_motion {
                    0.0
                } else {
                    20.0 * (1.0 - arrived)
                }) + (if held { nudge_y } else { 0.0 }),
            );
            if self.content.is_some() {
                list.push_transform(
                    card_scale(&self.style.base, &self.style.card, state),
                    r.cx(),
                    r.cy(),
                    0.0,
                    -card_lift(&self.style.base, &self.style.card, state),
                );
                (self.content.as_ref().unwrap())(canvas, r, item, index, focus);
                list.pop_transform();
            } else {
                draw_card(
                    canvas,
                    &self.style.base,
                    &self.style.card,
                    r,
                    item,
                    state,
                    &self.art,
                );
            }
            list.pop_transform();
            list.pop_opacity();
        };
        // Cells the highlight touches are drawn last, so the one that grows lies
        // over its neighbours. While it glides that is up to four cells.
        const HOT: i32 = 6;
        let mut hot: [i32; 6] = [0; 6];
        let mut hot_focus: [f32; 6] = [0.0; 6];
        let mut hot_count: i32 = 0;
        let first_row = (((scroll - at.pad_y) / at.pitch).floor() as i32)
            .max(0)
            .min((at.rows - 1).max(0));
        let last_row = (((scroll + self.bounds.h) / at.pitch).floor() as i32)
            .max(0)
            .min(at.rows - 1);
        let count = self.count();
        for index in first_row * at.columns..((last_row + 1) * at.columns).min(count) {
            let focus = self.highlight.coverage(self.content_rect(&at, index)) * active;
            if focus > 0.001 && hot_count < HOT {
                // Insertion keeps them in rising order of focus.
                let mut slot = {
                    let before = hot_count;
                    hot_count += 1;
                    before
                };
                while slot > 0 && hot_focus[(slot - 1) as usize] > focus {
                    hot[slot as usize] = hot[(slot - 1) as usize];
                    hot_focus[slot as usize] = hot_focus[(slot - 1) as usize];
                    slot -= 1;
                }
                hot[slot as usize] = index;
                hot_focus[slot as usize] = focus;
            } else {
                draw_cell(index, 0.0);
            }
        }
        // The one focus indicator: where the highlight is, as large as a card
        // under it is drawn.
        let mut under = on_screen(self.highlight.rect(0.0));
        under.x += nudge_x;
        under.y += nudge_y;
        let lead = CardState {
            focus: active,
            press: self.press.value,
            ..CardState::default()
        };
        let frame = card_placed(
            under,
            if self.content.is_some() {
                under
            } else {
                card_frame(&self.style.card, under)
            },
            card_scale(&self.style.base, &self.style.card, lead),
            card_lift(&self.style.base, &self.style.card, lead),
        );
        let amount = (0.35 + 0.65 * active) * entrance(self.focus) * visibility(under);
        draw_card_halo(
            canvas,
            &self.style.base,
            &self.style.card,
            frame,
            self.glow.value(1.0),
            amount * active,
        );
        for i in 0..hot_count {
            draw_cell(hot[i as usize], hot_focus[i as usize]);
        }
        draw_card_ring(canvas, &self.style.base, &self.style.card, frame, amount);
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
            let ink = if self.style.card.on_panel {
                theme.text_muted
            } else {
                paint.page_text_muted()
            };
            let track = self.bounds.h - 16.0;
            let size = (track * at.full_rows as f32 / at.rows as f32).max(36.0);
            let travel = track - size;
            let along = scroll / ((at.rows - at.full_rows) as f32 * at.pitch);
            let x = self.bounds.x + self.bounds.w + 8.0;
            let round = if theme.corner == Corner::Round && theme.radius >= 2.0 {
                2.0
            } else {
                0.0
            };
            list.rounded_rect(
                Rect::new(x, self.bounds.y + 8.0, 4.0, track),
                round,
                ink.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, self.bounds.y + 8.0 + travel * clamp01(along), 4.0, size),
                round,
                ink.with_alpha(0.7),
            );
        }
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// GridStyle::exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn columns(&self) -> i32 {
        self.style.columns.max(1)
    }

    pub fn rows(&self) -> i32 {
        (self.count() + self.columns() - 1) / self.columns()
    }

    /// Where a cell is on screen right now (scroll applied, before its focus
    /// scale).
    pub fn cell_rect(&self, index: i32) -> Rect {
        let at = self.layout();
        let r = self.content_rect(&at, index);
        Rect::new(
            at.view.x + r.x,
            at.view.y + r.y - self.scroll.value,
            r.w,
            r.h,
        )
    }

    fn layout(&self) -> GridViewLayout {
        let mut at = GridViewLayout {
            columns: self.columns(),
            rows: self.rows(),
            ..GridViewLayout::default()
        };
        let across = at.columns as f32;
        let gaps = (across - 1.0) * self.style.gap_x;
        let grow = (self.style.card.focus_scale - 1.0).max(0.0);
        let mut pad_x = self.style.padding;
        if self.style.padding >= 0.0 {
            at.cell_w = if self.style.cell_width > 0.0 {
                self.style.cell_width
            } else {
                (self.bounds.w - 2.0 * self.style.padding - gaps) / across
            };
            at.pad_y = self.style.padding;
        } else {
            // The focused cell grows by `grow` of its own width and wears a ring:
            // both must fit beside the outer columns. With automatic cells the
            // width depends on the padding and the padding on the width; solved.
            let reach = card_ring_reach(&self.style.base.theme) + 3.0;
            at.cell_w = if self.style.cell_width > 0.0 {
                self.style.cell_width
            } else {
                (self.bounds.w - 2.0 * reach - gaps) / (across + grow)
            };
            pad_x = reach + at.cell_w * grow * 0.5;
        }
        at.cell_w = at.cell_w.max(8.0);
        at.cell_h = if self.style.cell_height > 0.0 {
            self.style.cell_height
        } else {
            card_height(&self.style.card, at.cell_w)
        };
        at.cell_h = at.cell_h.max(8.0);
        if self.style.padding < 0.0 {
            at.pad_y = card_ring_reach(&self.style.base.theme)
                + 3.0
                + at.cell_h * grow * 0.5
                + self.style.card.lift;
        }
        at.view = Rect::new(
            self.bounds.x + pad_x,
            self.bounds.y + at.pad_y,
            across * at.cell_w + gaps,
            (self.bounds.h - 2.0 * at.pad_y).max(1.0),
        );
        at.pitch = at.cell_h + self.style.gap_y;
        at.full_rows = (((at.view.h + self.style.gap_y + 0.5) / at.pitch) as i32).max(1);
        at
    }

    fn content_rect(&self, at: &GridViewLayout, index: i32) -> Rect {
        let row = index / at.columns;
        let column = index % at.columns;
        Rect::new(
            column as f32 * (at.cell_w + self.style.gap_x),
            row as f32 * (at.cell_h + self.style.gap_y),
            at.cell_w,
            at.cell_h,
        )
    }

    fn step(&self, at: &GridViewLayout, direction: Direction, mut round: bool) -> i32 {
        let count = self.count();
        let across = at.columns;
        let row = self.focus / across;
        let column = self.focus % across;
        let last_row = at.rows - 1;
        let in_row = across.min(count - row * across);
        let wanted = self.column.min(across - 1);
        round = round && self.style.wrap != GridWrap::None;
        match direction {
            Direction::Left => {
                if column > 0 {
                    return self.focus - 1;
                }
                if self.style.wrap == GridWrap::Flow && self.focus > 0 {
                    return self.focus - 1;
                }
                if !round {
                    return -1;
                }
                if self.style.wrap == GridWrap::Rows {
                    row * across + in_row - 1
                } else {
                    count - 1
                }
            }
            Direction::Right => {
                if column + 1 < in_row {
                    return self.focus + 1;
                }
                if self.style.wrap == GridWrap::Flow && self.focus + 1 < count {
                    return self.focus + 1;
                }
                if !round {
                    return -1;
                }
                if self.style.wrap == GridWrap::Rows {
                    row * across
                } else {
                    0
                }
            }
            Direction::Up => {
                if row > 0 {
                    return (row - 1) * across + wanted;
                }
                if round {
                    (last_row * across + wanted).min(count - 1)
                } else {
                    -1
                }
            }
            Direction::Down => {
                if row < last_row {
                    return ((row + 1) * across + wanted).min(count - 1);
                }
                if round { wanted } else { -1 }
            }
            _ => -1,
        }
    }

    fn retarget(&mut self, snap: bool) {
        if self.count() == 0 {
            return;
        }
        let at = self.layout();
        self.focus = self.focus.max(0).min(self.count() - 1);
        let target = self.content_rect(&at, self.focus);
        // The grid scrolls by whole rows, the least that brings the focused row
        // into view: no row is ever cut at the top, and whatever does not fit at
        // the bottom peeks in, faded, to say there is more.
        let row = self.focus / at.columns;
        self.top_row = self.top_row.max(row - at.full_rows + 1).min(row);
        self.top_row = self.top_row.max(0).min((at.rows - at.full_rows).max(0));
        self.scroll.target = self.top_row as f32 * at.pitch;
        self.highlight.target(target);
        let lit = self.accent_of(self.focus);
        self.glow.target(lit);
        if snap {
            self.scroll.snap(self.scroll.target);
            self.highlight.snap(target);
            self.glow.snap(lit);
        }
    }

    fn item_at(&self, index: i32) -> &CardItem {
        if self.virtual_count >= 0 {
            &self.blank
        } else {
            &self.items[index as usize]
        }
    }

    fn accent_of(&self, index: i32) -> Color {
        let lit = if self.accent.is_some() {
            (self.accent.as_ref().unwrap())(index)
        } else {
            self.item_at(index).accent
        };
        if lit.a > 0.0 {
            lit
        } else {
            self.style.base.theme.focus
        }
    }
}
