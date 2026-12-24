// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Carousel, a horizontal shelf of cards in three modes.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, smoothstep, stagger};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::{
    CardItem, CardLook, CardState, EdgeExits, card_frame, card_height, card_lift, card_placed,
    card_scale, draw_card, draw_card_halo, draw_card_ring,
};
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, SpringColor, shake};
use crate::ui::theme::Corner;
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CarouselMode {
    /// the focused item stays near the left edge and the row scrolls under it
    #[default]
    Leading,
    /// the focused item sits in the middle, larger than its neighbours
    Centered,
    /// the row moves a page at a time; dots show where you are
    Paged,
}

impl CarouselMode {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Leading, Self::Centered, Self::Paged];
}

#[derive(Clone, Copy)]
pub struct CarouselStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// how an item looks; card.focus_scale is how much the focused one grows
    pub card: CardLook,
    pub mode: CarouselMode,
    pub item_width: f32,
    /// 0: what a card of that width needs
    pub item_height: f32,
    pub gap: f32,
    /// paged: items on a page. The item width is then worked out so a page
    /// fills the shelf. 0: as many items of item_width as fit.
    pub per_page: i32,
    /// How much of what comes before stays in view. leading: the focused item
    /// rests this far from the left edge once the row has scrolled. paged: the
    /// neighbouring pages show this much at both ends.
    pub peek: f32,
    /// leading: the row stops when its last item reaches the right edge
    pub stop_at_end: bool,
    /// 0..1: opacity lost per item of distance from the focus
    pub neighbour_fade: f32,
    /// items fade over this share of their width at the edges
    pub edge_fade: f32,
    /// the shelf's title, when it has one
    pub title_size: f32,
    /// between the title and the row
    pub title_gap: f32,
    /// "07 / 24" at the right end of the title line
    pub counter: bool,
    /// paged: one dot per page under the row
    pub dots: bool,
    pub dot_size: f32,
    /// between the row and the dots
    pub dots_gap: f32,
    /// seconds between items arriving, outward from the focus
    pub entrance_step: f32,
    /// Past the last item comes the first. A centered shelf with enough items
    /// to fill its width becomes a ring that turns on for ever; otherwise the
    /// row runs back to its other end.
    pub wrap: bool,
    /// left / right: hand the focus back instead of refusing
    pub exits: EdgeExits,
}

impl Default for CarouselStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            card: CardLook::default(),
            mode: CarouselMode::Leading,
            item_width: 280.0,
            item_height: 0.0,
            gap: 22.0,
            per_page: 0,
            peek: 56.0,
            stop_at_end: true,
            neighbour_fade: 0.0,
            edge_fade: 0.9,
            title_size: 26.0,
            title_gap: 16.0,
            counter: true,
            dots: true,
            dot_size: 8.0,
            dots_gap: 18.0,
            entrance_step: 0.04,
            wrap: false,
            exits: EdgeExits::default(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct CarouselLayout {
    pub item_w: f32,
    pub item_h: f32,
    /// item plus gap
    pub pitch: f32,
    /// how far the focused item's growth moves its neighbours
    pub push: f32,
    pub row_y: f32,
    /// all items, at rest
    pub span: f32,
    pub per_page: i32,
    pub pages: i32,
}

impl CarouselLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        item_w: 0.0,
        item_h: 0.0,
        pitch: 0.0,
        push: 0.0,
        row_y: 0.0,
        span: 0.0,
        per_page: 1,
        pages: 1,
    };
}

impl Default for CarouselLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A horizontal shelf of cards. The focus is a position that glides along the
/// row; the row scrolls so the focus stays where the mode wants it.
///
///   ui::Carousel shelf;
///   shelf.style.theme = theme;
///   shelf.style.mode = ui::CarouselMode::centered;
///   shelf.title = "Continue playing";
///   shelf.set_items(items);                          // std::vector<ui::CardItem>
///   shelf.set_bounds({96, 280, 1728, shelf.preferred_height()});
///   ...
///   if (shelf.handle(input, feedback) == ui::Event::activated) open(shelf.focus());
///   shelf.update(dt);
///   shelf.draw(canvas);
#[derive(Clone)]
pub struct Carousel {
    pub style: CarouselStyle,
    /// drawn above the row; empty for none
    pub title: String,
    /// replaces the card: draw an item yourself (the focus ring stays)
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &CardItem, i32, f32)>>,
    /// replaces only the artwork of the default card
    pub art: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32, &CardItem, f32)>>,
    items: Vec<CardItem>,
    bounds: Rect,
    focus: i32,
    /// The focus as a place on the row. It is focus_ except on a ring, where
    /// it keeps counting past the ends: slot 25 of 24 items shows item 1.
    slot: i32,
    active: bool,
    age: f32,
    exit: Direction,
    /// the focus, in items: 2.4 is between the third and fourth
    position: Bounce,
    scroll: Spring,
    page: Spring,
    glow: SpringColor,
    active_amount: Spring,
    press: Pulse,
    refusal: Pulse,
}

impl Default for Carousel {
    fn default() -> Self {
        Self {
            style: CarouselStyle::default(),
            title: String::new(),
            content: None,
            art: None,
            items: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 1200.0, 320.0),
            focus: 0,
            slot: 0,
            active: true,
            age: 10.0,
            exit: Direction::None,
            position: Bounce::default(),
            scroll: Spring::default(),
            page: Spring::default(),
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

impl Carousel {
    pub fn set_items(&mut self, items: Vec<CardItem>) {
        self.items = items;
        self.focus = self.focus.max(0).min((self.items.len() as i32 - 1).max(0));
        self.retarget(true);
    }

    pub fn items(&self) -> &[CardItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut CardItem {
        &mut self.items[index as usize]
    }

    /// Call again after changing sizes or the mode in `style` to settle
    /// without a glide.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The height the shelf needs: title, the grown focused item, dots.
    pub fn preferred_height(&self) -> f32 {
        let at = self.layout();
        let dots = if self.style.mode == CarouselMode::Paged && self.style.dots {
            self.style.dots_gap + self.style.dot_size
        } else {
            0.0
        };
        at.row_y - self.bounds.y
            + at.item_h * (1.0 + 0.5 * (self.style.card.focus_scale - 1.0))
            + dots
            + 4.0
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.items.len() as i32 - 1);
        self.slot = self.nearest_slot(self.focus);
        self.retarget(snap);
    }

    /// An inactive shelf keeps a faint ring; do not call handle() meanwhile.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// Up and down are never the shelf's: they return Event::none untouched.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.items.is_empty() {
            return Event::None;
        }
        let count = self.items.len() as i32;
        let at = self.layout();
        // Where the focused item will rest: sounds come from there.
        let resting_x = |shelf: &Self| -> f32 {
            let x = shelf.bounds.x + shelf.slot as f32 * at.pitch + at.push
                - shelf.scroll_target(at)
                + at.item_w * 0.5;
            x.max(shelf.bounds.x).min(shelf.bounds.x + shelf.bounds.w)
        };
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let direction = if input.nav == Direction::Right { 1 } else { -1 };
            let ring = self.endless(at);
            let mut next = self.focus + direction;
            // A ring simply keeps turning; a row runs back to its other end, and
            // that is a decision, not something a held direction does.
            if (next < 0 || next >= count)
                && self.style.wrap
                && count > 1
                && (ring || !input.nav_repeat)
            {
                next = if next < 0 { count - 1 } else { 0 };
            }
            if next < 0 || next >= count {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                let x = resting_x(self);
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            let page_before = self.focus / at.per_page;
            self.focus = next;
            self.slot = if ring {
                self.slot + direction
            } else {
                self.focus
            };
            self.retarget(false);
            // Turning a page is a bigger step than moving inside one.
            let turned =
                self.style.mode == CarouselMode::Paged && self.focus / at.per_page != page_before;
            play_cue(
                feedback,
                &self.style.base,
                if turned {
                    self.style.base.sounds.page
                } else {
                    self.style.base.sounds.move_
                },
                resting_x(self),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if self.items[self.focus as usize].disabled {
                let x = resting_x(self);
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                resting_x(self),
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
                resting_x(self),
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        // Every frame, so a change of style (mode, sizes, theme) simply takes
        // effect: the row glides to where it now belongs.
        self.retarget(false);
        // The focus must feel immediate whatever the theme's pace, and a hard
        // bounce on it reads as a glitch: both are clamped (as in ui::Highlight).
        self.position.update(
            dt,
            self.style.base.omega().max(18.0),
            self.style.base.damping().max(0.78),
        );
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.page.update(dt, self.style.base.omega().max(18.0));
        self.glow.update(dt, 8.0);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        self.refusal.update(dt, 9.0);
        // A ring that has been turned comes back to small numbers while it
        // rests, where nobody can see the jump.
        if self.slot != self.focus
            && self.position.value == self.position.target
            && self.scroll.settled()
        {
            let back = (self.slot - self.focus) as f32 * self.layout().pitch;
            self.slot = self.focus;
            self.position.snap(self.slot as f32);
            self.scroll.snap(self.scroll.target - back);
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let at = self.layout();
        let count = self.items.len() as i32;
        let ink = if self.style.card.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.card.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let active = self.active_amount.value;
        if !self.title.is_empty() {
            list.push_opacity(cubic_out(self.age / 0.3));
            let baseline = self.bounds.y + self.style.title_size * 0.82;
            paint.label(
                &self.title,
                self.bounds.x,
                baseline,
                self.style.title_size,
                ink,
                Align::Left,
            );
            if self.style.counter && count > 0 {
                let text = format!("{:02} / {:02}", self.focus + 1, count);
                paint.body(
                    &text,
                    self.bounds.x + self.bounds.w,
                    baseline,
                    20.0,
                    quiet,
                    Align::Right,
                );
            }
            list.pop_opacity();
        }
        if self.items.is_empty() {
            return;
        }
        let left = self.bounds.x;
        let right = self.bounds.x + self.bounds.w;
        // Sideways the clip leaves room for the ring of an item that rests on
        // the edge; items cut by it are already fading (see `edge`).
        const BLEED: f32 = 16.0;
        list.push_clip(Rect::new(
            left - BLEED,
            self.bounds.y - 60.0,
            self.bounds.w + 2.0 * BLEED,
            self.bounds.h + 120.0,
        ));
        // The share of an item that is inside the shelf, 0..1.
        let inside = |r: Rect| -> f32 { clamp01(((r.x + r.w).min(right) - r.x.max(left)) / r.w) };
        let edge = |r: Rect| -> f32 {
            let share = inside(r);
            if share <= 0.0 || self.style.edge_fade <= 0.0 {
                return if share > 0.0 { 1.0 } else { 0.0 };
            }
            // Eased, so the sliver of a peeking item is still there to see.
            cubic_out(share / self.style.edge_fade)
        };
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(
                self.age,
                (index - self.slot).abs(),
                self.style.entrance_step,
                0.34,
            )
        };
        let nudge = shake(self.refusal.value, canvas.time, 9.0, 9.0);
        let centered = self.style.mode == CarouselMode::Centered;
        let ring = self.endless(at);
        // `slot` is a place on the row; on a ring it wraps onto the items.
        let draw_item = |slot: i32, nearby: f32| {
            let index = if ring { wrapped(slot, count) } else { slot };
            let item = &self.items[index as usize];
            let r = Rect::new(
                left + self.content_x(at, slot as f32) - self.scroll.value,
                at.row_y,
                at.item_w,
                at.item_h,
            );
            let distance = (slot as f32 - self.position.value).abs();
            let arrived = entrance(slot);
            let alpha = edge(r) * arrived * (1.0 - self.style.neighbour_fade * distance).max(0.12);
            if alpha <= 0.0 {
                return;
            }
            let held = nearby > 0.5;
            let mut state = CardState {
                focus: nearby * active,
                ..CardState::default()
            };
            // The wheel keeps its shape when the focus is elsewhere; a shelf lets go.
            state.emphasis = if centered { nearby } else { nearby * active };
            state.press = if held { self.press.value } else { 0.0 };
            state.marks = false; // one ring glides for the whole shelf
            // A picture cut by the edge reads as "there is more"; a cut word
            // reads as a mistake. The words wait until the item is nearly whole.
            state.text = smoothstep((inside(r) - 0.6) / 0.35);
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                (if self.style.base.reduced_motion {
                    0.0
                } else {
                    28.0 * (1.0 - arrived)
                }) + (if held { nudge } else { 0.0 }),
                0.0,
            );
            if self.content.is_some() {
                list.push_transform(
                    card_scale(&self.style.base, &self.style.card, state),
                    r.cx(),
                    r.cy(),
                    0.0,
                    -card_lift(&self.style.base, &self.style.card, state),
                );
                (self.content.as_ref().unwrap())(canvas, r, item, index, state.focus);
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
        // Only what can be seen, and the (at most two) items under the focus
        // last, the nearer one on top.
        let reach = BLEED + 2.0 * at.push;
        let low = if ring { -(1 << 20) } else { 0 };
        let high = if ring { 1 << 20 } else { count - 1 };
        let first = (((self.scroll.value - reach) / at.pitch).floor() as i32 - 1)
            .max(low)
            .min(high);
        let last = (((self.scroll.value + self.bounds.w + reach) / at.pitch).ceil() as i32)
            .max(low)
            .min(high);
        let under = (self.position.value.floor() as i32).max(low).min(high);
        let beside = (under + 1).min(high);
        let nearness =
            |slot: i32| -> f32 { clamp01(1.0 - (slot as f32 - self.position.value).abs()) };
        for slot in first..=last {
            if slot != under && slot != beside {
                draw_item(slot, 0.0);
            }
        }
        // The one focus indicator, at the gliding position.
        let spot = Rect::new(
            left + self.content_x(at, self.position.value) - self.scroll.value + nudge,
            at.row_y,
            at.item_w,
            at.item_h,
        );
        let lead = CardState {
            focus: active,
            emphasis: if centered { 1.0 } else { active },
            press: self.press.value,
            ..CardState::default()
        };
        let frame = card_placed(
            spot,
            if self.content.is_some() {
                spot
            } else {
                card_frame(&self.style.card, spot)
            },
            card_scale(&self.style.base, &self.style.card, lead),
            card_lift(&self.style.base, &self.style.card, lead),
        );
        let amount = (0.35 + 0.65 * active) * entrance(self.slot) * edge(spot);
        draw_card_halo(
            canvas,
            &self.style.base,
            &self.style.card,
            frame,
            self.glow.value(1.0),
            amount * active,
        );
        let beside_on_top = nearness(beside) > nearness(under);
        draw_item(
            if beside_on_top { under } else { beside },
            nearness(if beside_on_top { under } else { beside }),
        );
        if beside != under {
            draw_item(
                if beside_on_top { beside } else { under },
                nearness(if beside_on_top { beside } else { under }),
            );
        }
        draw_card_ring(canvas, &self.style.base, &self.style.card, frame, amount);
        list.pop_clip();
        if self.style.mode == CarouselMode::Paged && self.style.dots && at.pages > 1 {
            // The current page's dot is a short bar; it hands its length to the
            // next one as the page turns.
            let dot = self.style.dot_size;
            let bar = dot * 3.0;
            let gap = dot;
            let width = at.pages as f32 * (dot + gap) - gap + (bar - dot);
            if width <= self.bounds.w {
                let grow = (self.style.card.focus_scale - 1.0).max(0.0);
                let y = at.row_y + at.item_h * (1.0 + grow * 0.5) + self.style.dots_gap;
                let round = if theme.corner == Corner::Round && theme.radius >= 2.0 {
                    dot * 0.5
                } else {
                    0.0
                };
                let lit = if theme.focus.a > 0.6 {
                    theme.focus
                } else {
                    theme.primary
                };
                let mut x = self.bounds.cx() - width * 0.5;
                list.push_opacity(cubic_out(self.age / 0.3) * (0.55 + 0.45 * active));
                for i in 0..at.pages {
                    let weight = clamp01(1.0 - (self.page.value - i as f32).abs());
                    let length = dot + (bar - dot) * weight;
                    list.rounded_rect(
                        Rect::new(x, y, length, dot),
                        round,
                        mix(quiet.with_alpha(0.45), lit, weight),
                    );
                    x += length + gap;
                }
                list.pop_opacity();
            }
        }
    }

    /// The end the focus asked to leave through in the last handle() (see
    /// CarouselStyle::exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// paged: the page the focus is on, and how many there are (1 otherwise).
    pub fn page(&self) -> i32 {
        if self.style.mode == CarouselMode::Paged {
            self.focus / self.layout().per_page
        } else {
            0
        }
    }

    pub fn pages(&self) -> i32 {
        self.layout().pages
    }

    /// Where an item is on screen right now (scroll applied, before its focus
    /// scale).
    pub fn item_rect(&self, index: i32) -> Rect {
        let at = self.layout();
        Rect::new(
            self.bounds.x + self.content_x(at, self.nearest_slot(index) as f32) - self.scroll.value,
            at.row_y,
            at.item_w,
            at.item_h,
        )
    }

    fn layout(&self) -> CarouselLayout {
        let mut at = CarouselLayout::default();
        let count = self.items.len() as i32;
        let grow = (self.style.card.focus_scale - 1.0).max(0.0);
        at.item_w = self.style.item_width;
        if self.style.mode == CarouselMode::Paged {
            let room = self.bounds.w - 2.0 * self.style.peek;
            if self.style.per_page > 0 {
                at.per_page = self.style.per_page;
                at.item_w = (room - (at.per_page - 1) as f32 * self.style.gap) / at.per_page as f32;
            } else {
                at.per_page = (((room + self.style.gap) / (at.item_w.max(8.0) + self.style.gap))
                    as i32)
                    .max(1);
            }
            at.pages = ((count + at.per_page - 1) / at.per_page).max(1);
        }
        at.item_w = at.item_w.max(8.0);
        at.item_h = if self.style.item_height > 0.0 {
            self.style.item_height
        } else {
            card_height(&self.style.card, at.item_w)
        };
        at.pitch = at.item_w + self.style.gap;
        // A page is a fixed window: its items grow over each other like the
        // cells of a grid. In the other modes the focused item pushes the row.
        at.push = if self.style.mode == CarouselMode::Paged || self.style.base.reduced_motion {
            0.0
        } else {
            at.item_w * grow * 0.5
        };
        let title_h = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        at.row_y = self.bounds.y + title_h + at.item_h * grow * 0.5 + self.style.card.lift;
        at.span = count as f32 * at.pitch - self.style.gap;
        at
    }

    fn scroll_target(&self, at: CarouselLayout) -> f32 {
        let at_focus = self.slot as f32 * at.pitch;
        match self.style.mode {
            CarouselMode::Centered => at_focus + at.push + at.item_w * 0.5 - self.bounds.w * 0.5,
            CarouselMode::Paged => {
                // Whole pages, except that the first and the last sit flush with the
                // ends of the shelf instead of leaving a hole there.
                let first = self.focus / at.per_page * at.per_page;
                let wanted = first as f32 * at.pitch - self.style.peek;
                wanted.max(0.0).min((at.span - self.bounds.w).max(0.0))
            }
            _ => {
                let mut wanted = (at_focus - self.style.peek).max(0.0);
                if self.style.stop_at_end {
                    wanted = wanted.min((at.span + 2.0 * at.push - self.bounds.w).max(0.0));
                }
                wanted
            }
        }
    }

    fn content_x(&self, at: CarouselLayout, index: f32) -> f32 {
        let grown = if self.style.mode == CarouselMode::Centered {
            1.0
        } else {
            self.active_amount.value
        };
        index * at.pitch + at.push * grown * ((index - self.position.value).clamp(-1.0, 1.0) + 1.0)
    }

    fn endless(&self, at: CarouselLayout) -> bool {
        self.style.mode == CarouselMode::Centered
            && self.style.wrap
            && at.span >= self.bounds.w + 3.0 * at.pitch
    }

    fn nearest_slot(&self, index: i32) -> i32 {
        let count = self.items.len() as i32;
        if count == 0 || !self.endless(self.layout()) {
            return index;
        }
        let mut delta = wrapped(index - self.slot, count);
        if delta > count / 2 {
            delta -= count;
        }
        self.slot + delta
    }

    fn retarget(&mut self, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        self.focus = self.focus.max(0).min(self.items.len() as i32 - 1);
        let at = self.layout();
        let count = self.items.len() as i32;
        if !self.endless(at) || wrapped(self.slot, count) != self.focus {
            self.slot = self.focus;
        }
        self.position.target = self.slot as f32;
        self.scroll.target = self.scroll_target(at);
        self.page.target = (self.focus / at.per_page) as f32;
        let item = &self.items[self.focus as usize];
        let glow = if item.accent.a > 0.0 {
            item.accent
        } else {
            self.style.base.theme.focus
        };
        self.glow.target(glow);
        if snap {
            self.position.snap(self.position.target);
            self.scroll.snap(self.scroll.target);
            self.page.snap(self.page.target);
            self.glow.snap(glow);
        }
    }
}

/// The item a slot of a ring shows.
fn wrapped(slot: i32, count: i32) -> i32 {
    (slot % count + count) % count
}
