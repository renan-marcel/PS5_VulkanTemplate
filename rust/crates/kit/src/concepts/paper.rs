// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Paper Library": a game shelf made of paper cards.
//!
//! A warm, tactile library in the spirit of a boxed board-game shelf: cream
//! paper cards on a night-blue table, each holding a cover like a photo print.
//! What makes it feel finished:
//!
//!   - every card owns a pair of springs keyed by its title, not by its place,
//!     so sorting (Square) and filtering (L2/R2) make the cards visibly travel
//!     to their new places, a few milliseconds apart, instead of redrawing;
//!   - a card in the air looks like it: the focused card grows, its shadow
//!     drops away and softens, and a second sheet turns out from under it;
//!     cards in flight lift and lean by their speed;
//!   - one gold ring glides between cards and follows a card while it travels;
//!     the grid scrolls with a spring and dissolves at the edges it scrolls past;
//!   - the details dialog is itself a sheet of paper laid over a blurred
//!     screen, with an ink highlight that glides between its actions;
//!   - small things pop: the favourite sticker and the "finished" stamp
//!     overshoot, and finishing a title throws confetti;
//!   - an empty filter is a friendly note, never a blank screen;
//!   - the paper sound set answers every move, panned to where it happened,
//!     and the edges of the grid refuse softly.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in, quint_out, smoothstep, stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::confetti::Confetti;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, Scroller, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const NIGHT_TOP: Color = Color::rgb(0x0c1330, 1.0);
const NIGHT_BOTTOM: Color = Color::rgb(0x1d1240, 1.0);
const PAPER: Color = Color::rgb(0xf4f1ea, 1.0);
const PAPER_SHADE: Color = Color::rgb(0xe6e1d6, 1.0);
/// the white border of a photo print
const PRINT: Color = Color::rgb(0xfcfbf7, 1.0);
const INK: Color = Color::rgb(0x1b1d2b, 1.0);
const INK_MUTED: Color = Color::rgb(0x6b6f82, 1.0);
const ON_DARK: Color = Color::rgb(0xf5f3ff, 1.0);
const GOLD: Color = Color::rgb(0xffd166, 1.0);
const STAR: Color = Color::rgb(0xffb400, 1.0);
const BLACK: Color = Color::rgb(0x000000, 1.0);
const WHITE: Color = Color::rgb(0xffffff, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const MARGIN: f32 = 96.0;
const RIGHT: f32 = VIRTUAL_WIDTH - MARGIN;
/// The grid: six cards across the safe area, two rows on screen.
const COLUMNS: i32 = 6;
const CARD_W: f32 = 268.0;
const CARD_H: f32 = 344.0;
const CARD_GAP: f32 = 24.0;
const ROW_PITCH: f32 = CARD_H + CARD_GAP;
const CARD_RADIUS: f32 = 14.0;
/// paper margin around the cover
const COVER_INSET: f32 = 12.0;
/// how much the focused card grows
const LIFT: f32 = 0.08;
/// radians the sheet under a lifted card turns
const TILT: f32 = 0.042;
/// from the lifted card to the focus ring's outer edge
const RING_GAP: f32 = 12.0;
/// the clipped grid area
const GRID_TOP: f32 = 210.0;
const GRID_BOTTOM: f32 = 990.0;
const GRID_VIEW: f32 = GRID_BOTTOM - GRID_TOP;
/// room above the first row for a lifted card and its ring
const ROW_INSET: f32 = 30.0;
/// clearance scrolling keeps around the focused row
const REVEAL: f32 = 38.0;
/// height of the dissolve at a scrolled edge
const FEATHER: f32 = 14.0;
/// solid part of the top edge, over the row scrolled past it
const EDGE_COVER: f32 = 8.0;
/// Header.
const TITLE_BASELINE: f32 = 126.0;
const CHIP_Y: f32 = 150.0;
const CHIP_H: f32 = 46.0;
const CHIP_GAP: f32 = 10.0;
/// L2 / R2 glyph height beside the chips
const SHOULDER: f32 = 34.0;
/// Re-flow timing: cards start their journey a little after one another.
const TRAVEL_STEP: f32 = 0.014;
const APPEAR_STEP: f32 = 0.028;
/// lets the leaving cards fade first
const APPEAR_WAIT: f32 = 0.09;
/// The details dialog.
const DIALOG_W: f32 = 1360.0;
const DIALOG_H: f32 = 664.0;
const DIALOG_X: f32 = (VIRTUAL_WIDTH - DIALOG_W) * 0.5;
const DIALOG_Y: f32 = 190.0;
const DIALOG_PAD: f32 = 56.0;
/// the print, border included
const DIALOG_COVER: f32 = 404.0;
const ACTION_H: f32 = 64.0;
const ACTION_GAP: f32 = 16.0;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Filter {
    #[default]
    All,
    Favorites,
    InProgress,
    Finished,
    Count,
}

impl Filter {
    /// Every value, in order.
    const ALL: [Self; 5] = [
        Self::All,
        Self::Favorites,
        Self::InProgress,
        Self::Finished,
        Self::Count,
    ];
}

const FILTERS: i32 = Filter::Count as i32;
#[derive(Clone, Copy, Default)]
struct Chip {
    label: &'static str,
    width: f32,
}

static CHIPS: [Chip; 4] = [
    Chip {
        label: "All",
        width: 112.0,
    },
    Chip {
        label: "Favorites",
        width: 176.0,
    },
    Chip {
        label: "In progress",
        width: 196.0,
    },
    Chip {
        label: "Finished",
        width: 164.0,
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    #[default]
    Title,
    Hours,
    Rating,
    Count,
}

impl Sort {
    /// Every value, in order.
    const ALL: [Self; 4] = [Self::Title, Self::Hours, Self::Rating, Self::Count];
}

const SORTS: i32 = Sort::Count as i32;
static SORT_NAMES: [&str; 3] = ["A – Z", "Most played", "Top rated"];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum DialogAction {
    #[default]
    Play,
    Favorite,
    Finish,
    Close,
    Count,
}

impl DialogAction {
    /// Every value, in order.
    const ALL: [Self; 5] = [
        Self::Play,
        Self::Favorite,
        Self::Finish,
        Self::Close,
        Self::Count,
    ];
}

const ACTIONS: i32 = DialogAction::Count as i32;
static TECHNIQUES: [&str; 7] = [
    "Cards keyed by item with their own position springs: sorting and filtering make them travel",
    "Paper physics: lifted cards grow, drop a softer shadow and turn a sheet out from under them",
    "A gold focus ring (ui::SpringRect) that glides between cards and follows them in flight",
    "Spring scrolling in a clipped grid whose scrolled edges dissolve into the backdrop",
    "A paper dialog over a glass-blurred screen, with a gliding ink highlight and confetti",
    "Overshooting favourite sticker and finished stamp; a friendly note for an empty filter",
    "The paper sound set, panned and pitched by position, with soft refusals at the edges",
];
static TOUR: [TourStep; 18] = [
    TourStep {
        wait: 0.6,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::JumpPrev),
        nav: Direction::None,
        capture: "empty",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::None,
        capture: "travel",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "sorted",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "details",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.85,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "finished",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::None,
        ..TourStep::DEFAULT
    },
];
/// One card's animation state. It belongs to the item, so it survives every
/// re-ordering: only its targets change.
#[derive(Clone, Copy, Default)]
struct Card {
    /// top-left corner in grid (content) coordinates
    x: Spring,
    y: Spring,
    /// 0 gone, 1 on the table
    shown: Spring,
    /// 0 resting, 1 focused
    lift: Spring,
    /// favourite sticker, overshoots
    star: Bounce,
    /// finished stamp, overshoots
    done: Bounce,
    target_x: f32,
    target_y: f32,
    /// seconds until the targets above take effect
    delay: f32,
    /// part of the current filter
    wanted: bool,
    /// its place in the visible order
    slot: i32,
}

fn slot_rect(slot: i32) -> Rect {
    let column = slot % COLUMNS;
    let row = slot / COLUMNS;
    Rect::new(
        MARGIN + column as f32 * (CARD_W + CARD_GAP),
        ROW_INSET + row as f32 * ROW_PITCH,
        CARD_W,
        CARD_H,
    )
}

/// A rectangle scaled about its own centre.
fn scaled(r: Rect, scale: f32) -> Rect {
    Rect::new(
        r.cx() - r.w * scale * 0.5,
        r.cy() - r.h * scale * 0.5,
        r.w * scale,
        r.h * scale,
    )
}

fn chip_rect(index: i32) -> Rect {
    let mut x = MARGIN + button_width(Button::L2, SHOULDER) + 18.0;
    for i in 0..index {
        x += CHIPS[i as usize].width + CHIP_GAP;
    }
    Rect::new(x, CHIP_Y, CHIPS[index as usize].width, CHIP_H)
}

fn action_rect(index: f32) -> Rect {
    let width = (DIALOG_W - 2.0 * DIALOG_PAD - 3.0 * ACTION_GAP) / 4.0;
    Rect::new(
        DIALOG_X + DIALOG_PAD + index * (width + ACTION_GAP),
        DIALOG_Y + DIALOG_H - DIALOG_PAD - ACTION_H,
        width,
        ACTION_H,
    )
}

/// A tick drawn from two strokes: sharper at small sizes than a font glyph.
fn check_mark(list: &DrawList, cx: f32, cy: f32, size: f32, color: Color) {
    let t = size * 0.2;
    list.line(
        cx - size * 0.42,
        cy + size * 0.02,
        cx - size * 0.1,
        cy + size * 0.34,
        t,
        color,
    );
    list.line(
        cx - size * 0.1,
        cy + size * 0.34,
        cx + size * 0.46,
        cy - size * 0.32,
        t,
        color,
    );
}

struct Paper {
    context: Context,
    /// by catalogue index
    cards: Vec<Card>,
    /// fitted to the card width
    titles: Vec<String>,
    favorite: Vec<bool>,
    finished: Vec<bool>,
    /// catalogue indices on the table, in order
    visible: Vec<i32>,
    /// slot in visible_
    focus: i32,
    filter: Filter,
    /// the last filter found empty
    empty_filter: Filter,
    sort: Sort,
    previous_sort: Sort,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// backdrop time; stops under "Reduce motion"
    drift: f32,
    scroll: Scroller,
    ring: SpringRect,
    ring_alpha: Spring,
    nudge: Pulse,
    nudge_x: f32,
    nudge_y: f32,
    chip: SpringRect,
    empty: Spring,
    sort_label: Timer,
    /// what the header count says now ...
    counted_filter: Filter,
    counted: i32,
    /// ... and what it said before
    previous_counted_filter: Filter,
    previous_counted: i32,
    count_swap: Timer,
    dialog_open: bool,
    dialog_item: i32,
    dialog: Spring,
    action: i32,
    previous_action: i32,
    action_position: Spring,
    action_nudge: Pulse,
    describe: Timer,
    confetti: Confetti,
    bursts: u32,
}

impl Paper {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            cards: Vec::new(),
            titles: Vec::new(),
            favorite: Vec::new(),
            finished: Vec::new(),
            visible: Vec::new(),
            focus: 0,
            filter: Filter::All,
            empty_filter: Filter::Favorites,
            sort: Sort::Title,
            previous_sort: Sort::Title,
            age: 0.0,
            clock: 0.0,
            drift: 0.0,
            scroll: Scroller::default(),
            ring: SpringRect::default(),
            ring_alpha: Spring::default(),
            nudge: Pulse::default(),
            nudge_x: 0.0,
            nudge_y: 0.0,
            chip: SpringRect::default(),
            empty: Spring::default(),
            sort_label: Timer::default(),
            counted_filter: Filter::All,
            counted: 0,
            previous_counted_filter: Filter::All,
            previous_counted: 0,
            count_swap: Timer::default(),
            dialog_open: false,
            dialog_item: 0,
            dialog: Spring::default(),
            action: 0,
            previous_action: 0,
            action_position: Spring::default(),
            action_nudge: Pulse::default(),
            describe: Timer::default(),
            confetti: Confetti::default(),
            bursts: 0,
        };
        let items = context.catalog.items();
        let count = items.len();
        this.cards.resize_with(count, Default::default);
        this.favorite = vec![false; count];
        this.finished = vec![false; count];
        this.titles.reserve(count);
        for (i, item) in items.iter().enumerate() {
            this.finished[i] = item.progress >= 1.0;
            this.cards[i]
                .done
                .snap(if this.finished[i] { 1.0 } else { 0.0 });
            // Fitted once: a title can never run over the edge of its card.
            let font = &context.fonts.semibold.font;
            let room = CARD_W - 2.0 * COVER_INSET - 4.0;
            this.titles.push(if !font.is_empty() {
                font.fit(item.title, 24.0, room, 0.0)
            } else {
                item.title.to_string()
            });
        }
        this.rebuild(true);
        this.ring.snap(this.ring_target());
        this.chip.snap(chip_rect(0));
        this.ring_alpha.snap(1.0);
        this
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(index as usize)
    }

    /// The catalogue index under the ring, or -1 when the filter is empty.
    fn focused_item(&self) -> i32 {
        if self.visible.is_empty() {
            -1
        } else {
            self.visible[self.focus as usize]
        }
    }

    fn progress(&self, index: i32) -> f32 {
        if self.finished[index as usize] {
            1.0
        } else {
            self.item(index).progress
        }
    }

    fn matches(&self, index: i32, filter: Filter) -> bool {
        let i = index as usize;
        match filter {
            Filter::Favorites => {
                return self.favorite[i];
            }
            Filter::InProgress => {
                return !self.finished[i] && self.item(index).progress > 0.0;
            }
            Filter::Finished => {
                return self.finished[i];
            }
            Filter::All | Filter::Count => {}
        }
        true
    }

    fn count_of(&self, filter: Filter) -> i32 {
        let mut count: i32 = 0;
        for i in 0..self.cards.len() as i32 {
            count += if self.matches(i, filter) { 1 } else { 0 };
        }
        count
    }

    /// The sort order; titles break every tie so an order is always the same.
    fn before(&self, a: i32, b: i32) -> bool {
        let left = self.item(a);
        let right = self.item(b);
        if self.sort == Sort::Hours && left.hours != right.hours {
            return left.hours > right.hours;
        }
        if self.sort == Sort::Rating && left.rating != right.rating {
            return left.rating > right.rating;
        }
        (left.title.cmp(right.title) as i32) < 0
    }

    fn content_height(&self) -> f32 {
        let rows = (self.visible.len() as i32 + COLUMNS - 1) / COLUMNS;
        ROW_INSET + rows as f32 * ROW_PITCH - CARD_GAP + REVEAL
    }

    /// Where the ring wants to be: around the focused card, grown.
    fn ring_target(&self) -> Rect {
        let focused = self.focused_item();
        if focused < 0 {
            return self.ring.value();
        }
        let card = &self.cards[focused as usize];
        scaled(
            Rect::new(card.x.value, card.y.value, CARD_W, CARD_H),
            1.0 + LIFT,
        )
    }

    /// Recomputes which cards are on the table and where each belongs, after a
    /// filter, sort or membership change. Nothing moves here: every card gets
    /// a new target and a delay, and update() lets the springs do the travel.
    fn rebuild(&mut self, snap: bool) {
        let reduced = self.context.settings.get().reduced_motion;
        let keep = self.focused_item();
        self.visible.clear();
        {
            let mut i: i32 = 0;
            while i < self.cards.len() as i32 {
                self.cards[i as usize].wanted = false;
                if self.matches(i, self.filter) {
                    self.visible.push(i);
                }
                i += 1;
            }
        }
        let mut order = core::mem::take(&mut self.visible);
        crate::order_values(&mut order, |a: i32, b: i32| -> bool { self.before(a, b) });
        self.visible = order;
        // The focus stays on the same title when it is still here; otherwise
        // it stays at the same place in the grid.
        let found = self.visible.iter().position(|x| *x == keep);
        if let Some(found) = found {
            self.focus = found as i32;
        } else {
            self.focus = self
                .focus
                .max(0)
                .min((self.visible.len() as i32 - 1).max(0));
        }
        if self.visible.is_empty() {
            self.empty_filter = self.filter;
        }
        for slot in 0..self.visible.len() as i32 {
            let card = &mut self.cards[self.visible[slot as usize] as usize];
            let place = slot_rect(slot);
            card.wanted = true;
            card.slot = slot;
            card.target_x = place.x;
            card.target_y = place.y;
            if snap {
                card.x.snap(place.x);
                card.y.snap(place.y);
                card.shown.snap(1.0);
                card.delay = 0.0;
            } else if reduced {
                // No travel: the card is simply in its new place, faded in.
                if card.x.value != place.x || card.y.value != place.y {
                    card.shown.value = 0.0;
                }
                card.x.snap(place.x);
                card.y.snap(place.y);
                card.delay = 0.0;
            } else if card.shown.value < 0.02 {
                // A card that was off the table appears where it belongs.
                card.x.snap(place.x);
                card.y.snap(place.y);
                card.delay = APPEAR_WAIT + APPEAR_STEP * slot.min(17) as f32;
            } else {
                card.delay = TRAVEL_STEP * slot as f32;
            }
        }
        for card in &mut self.cards {
            if !card.wanted {
                card.delay = 0.0;
            } // leaving cards go at once
        }
        // The count in the header cross-fades when what it says changes.
        let shown = self.visible.len() as i32;
        if snap {
            self.counted_filter = self.filter;
            self.counted = shown;
        } else if self.filter != self.counted_filter || shown != self.counted {
            self.previous_counted_filter = self.counted_filter;
            self.previous_counted = self.counted;
            self.counted_filter = self.filter;
            self.counted = shown;
            self.count_swap.start(if reduced { 0.12 } else { 0.32 });
        }
    }

    /// "24 titles" for the whole library, "3 of 24 titles" for a filtered shelf.
    fn count_text(&self, filter: Filter, shown: i32) -> String {
        let total = self.cards.len() as i32;
        if filter == Filter::All {
            format!("{} titles", total)
        } else {
            format!("{} of {} titles", shown, total)
        }
    }

    fn refuse(&mut self, feedback: &mut Feedback, dx: f32, dy: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_x = dx;
        self.nudge_y = dy;
    }

    fn update_grid(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let count = self.visible.len() as i32;
        // L2 / R2: the filter chips, wrapping around like a rotary selector.
        let turn = (if input.is_pressed(Action::JumpNext) {
            1
        } else {
            0
        }) - (if input.is_pressed(Action::JumpPrev) {
            1
        } else {
            0
        });
        if turn != 0 {
            let next = (self.filter as i32 + turn + FILTERS) % FILTERS;
            self.filter = Filter::ALL[next as usize];
            // The chips sound like steps going up to the right.
            feedback.play(
                Cue::Tab,
                0.94 + 0.04 * next as f32,
                pan_for_x(chip_rect(next).cx()),
                1.0,
            );
            self.rebuild(false);
            return;
        }
        if input.is_pressed(Action::West) {
            self.previous_sort = self.sort;
            self.sort = Sort::ALL[((self.sort as i32 + 1) % SORTS) as usize];
            self.sort_label
                .start(if self.context.settings.get().reduced_motion {
                    0.12
                } else {
                    0.36
                });
            feedback.play(Cue::Flip, 0.96 + 0.05 * self.sort as i32 as f32, 0.0, 1.0);
            self.rebuild(false);
            return;
        }
        if input.nav != Direction::None {
            if count == 0 {
                if !input.nav_repeat {
                    self.refuse(feedback, 0.0, 0.0);
                }
            } else {
                self.navigate(input, feedback, count);
            }
        }
        if input.is_pressed(Action::Confirm) {
            if count == 0 {
                feedback.play(Cue::Invalid, 1.0, 0.0, 0.7);
                self.nudge.trigger(1.0);
            } else {
                self.dialog_open = true;
                self.dialog_item = self.focused_item();
                self.previous_action = 0;
                self.action = 0;
                self.action_position.snap(0.0);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            }
        }
        if input.is_pressed(Action::North) {
            if count == 0 {
                feedback.play(Cue::Invalid, 1.0, 0.0, 0.7);
                self.nudge.trigger(1.0);
            } else {
                let focused = self.focused_item();
                self.toggle_favorite(
                    focused,
                    feedback,
                    pan_for_x(self.cards[focused as usize].x.value + CARD_W * 0.5),
                );
                // On the Favorites shelf an unstarred card leaves at once and
                // its neighbours close the gap.
                if !self.matches(focused, self.filter) {
                    self.rebuild(false);
                }
            }
        }
    }

    fn navigate(&mut self, input: &InputFrame, feedback: &mut Feedback, count: i32) {
        let column = self.focus % COLUMNS;
        let row = self.focus / COLUMNS;
        let last_row = (count - 1) / COLUMNS;
        let mut next = self.focus;
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 0.0;
        match input.nav {
            Direction::Left => {
                dx = -1.0;
                if column > 0 {
                    next = self.focus - 1;
                }
            }
            Direction::Right => {
                dx = 1.0;
                if column < COLUMNS - 1 && self.focus + 1 < count {
                    next = self.focus + 1;
                }
            }
            Direction::Up => {
                dy = -1.0;
                if row > 0 {
                    next = self.focus - COLUMNS;
                }
            }
            Direction::Down => {
                dy = 1.0;
                if row < last_row {
                    next = (self.focus + COLUMNS).min(count - 1);
                }
            }
            Direction::None => {}
        }
        if next != self.focus {
            self.focus = next;
            // Lower rows sound a little lower; the tick sits where the card is.
            feedback.play(
                Cue::Focus,
                1.05 - 0.035 * (next / COLUMNS) as f32,
                pan_for_x(slot_rect(next).cx()),
                1.0,
            );
        } else if !input.nav_repeat {
            self.refuse(feedback, dx, dy);
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let index = self.dialog_item as usize;
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.action + (if input.nav == Direction::Right { 1 } else { -1 });
            if (0..ACTIONS).contains(&next) {
                self.previous_action = self.action;
                self.action = next;
                self.describe
                    .start(if self.context.settings.get().reduced_motion {
                        0.1
                    } else {
                        0.28
                    });
                feedback.play(
                    Cue::Focus,
                    1.0,
                    pan_for_x(action_rect(next as f32).cx()),
                    1.0,
                );
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.6);
                feedback.rumble(0.25, 0.05);
                self.action_nudge.trigger(1.0);
            }
        }
        if input.is_pressed(Action::Confirm) {
            match DialogAction::ALL[self.action as usize] {
                DialogAction::Play => {
                    feedback.play(Cue::Launch, 1.0, 0.0, 1.0);
                    feedback.rumble(0.7, 0.18);
                    self.close_dialog();
                }
                DialogAction::Favorite => {
                    self.toggle_favorite(
                        self.dialog_item,
                        feedback,
                        pan_for_x(action_rect(1.0).cx()),
                    );
                }
                DialogAction::Finish => {
                    if !self.finished[index] {
                        self.finished[index] = true;
                        self.confetti.burst(
                            self.item(self.dialog_item).accent,
                            ({
                                self.bursts += 1;
                                self.bursts
                            })
                            .wrapping_mul(7919),
                            self.context.settings.get().reduced_motion,
                        );
                        feedback.play(Cue::Complete, 1.0, 0.0, 1.0);
                        feedback.rumble(0.5, 0.14);
                    } else {
                        // Already done: the action is dimmed and says so; pressing
                        // it anyway gets a soft "no".
                        feedback.play(Cue::Invalid, 1.0, 0.0, 0.7);
                        feedback.rumble(0.25, 0.05);
                        self.action_nudge.trigger(1.0);
                    }
                }
                DialogAction::Close | DialogAction::Count => {
                    feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
                    self.close_dialog();
                }
            }
        } else if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.close_dialog();
        }
    }

    /// Back at the table. If the title no longer belongs to the shelf shown
    /// (finished while "In progress" is up), it leaves now, in view.
    fn close_dialog(&mut self) {
        self.dialog_open = false;
        if !self.matches(self.dialog_item, self.filter) {
            self.rebuild(false);
        }
    }

    fn toggle_favorite(&mut self, index: i32, feedback: &mut Feedback, pan: f32) {
        let i = index as usize;
        self.favorite[i] = !self.favorite[i];
        feedback.play(
            if self.favorite[i] {
                Cue::FavoriteOn
            } else {
                Cue::FavoriteOff
            },
            1.0,
            pan,
            1.0,
        );
    }

    fn draw_header(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        // Title and count.
        let mut in_ = stagger(self.age, 0, 0.07, 0.5);
        let mut rise = if reduced { 0.0 } else { 14.0 * (1.0 - in_) };
        list.push_opacity(in_);
        let title_w = text(
            list,
            &fonts.display,
            "Library",
            MARGIN - 3.0,
            TITLE_BASELINE - rise,
            60.0,
            ON_DARK,
            Align::Left,
            0.0,
        );
        let count_x = MARGIN + title_w + 24.0;
        let swap = if self.count_swap.running {
            self.count_swap.progress()
        } else {
            1.0
        };
        if swap < 1.0 {
            let words = self.count_text(self.previous_counted_filter, self.previous_counted);
            text(
                list,
                &fonts.regular,
                &words,
                count_x,
                TITLE_BASELINE - rise,
                26.0,
                ON_DARK.with_alpha(0.62 * (1.0 - smoothstep(swap * 2.2))),
                Align::Left,
                0.0,
            );
        }
        let words = self.count_text(self.counted_filter, self.counted);
        text(
            list,
            &fonts.regular,
            &words,
            count_x,
            TITLE_BASELINE - rise,
            26.0,
            ON_DARK.with_alpha(0.62 * smoothstep((swap - 0.3) / 0.7)),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        // Filter chips between the two shoulder glyphs. The paper tab is one
        // object that slides under the labels; the label over it turns to ink.
        in_ = stagger(self.age, 1, 0.07, 0.5);
        rise = if reduced { 0.0 } else { 14.0 * (1.0 - in_) };
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, -rise);
        let glyphs = GlyphStyle::dark();
        let chip_cy = CHIP_Y + CHIP_H * 0.5;
        draw_button(list, fonts, &glyphs, Button::L2, MARGIN, chip_cy, SHOULDER);
        let last = chip_rect(FILTERS - 1);
        draw_button(
            list,
            fonts,
            &glyphs,
            Button::R2,
            last.x + last.w + 18.0,
            chip_cy,
            SHOULDER,
        );
        let tab = self.chip.value();
        list.shadow(
            Rect::new(tab.x, tab.y + 5.0, tab.w, tab.h),
            CHIP_H * 0.5,
            12.0,
            BLACK.with_alpha(0.4),
        );
        list.gradient_rect(tab, CHIP_H * 0.5, PAPER, mix(PAPER, PAPER_SHADE, 0.7));
        for i in 0..FILTERS {
            let chip = chip_rect(i);
            // How much of this chip the tab covers decides its ink.
            let away = (tab.cx() - chip.cx()).abs() / (chip.w * 0.6);
            let cover = clamp01(1.0 - away);
            if cover < 0.99 {
                list.bordered_rect(
                    chip,
                    CHIP_H * 0.5,
                    ON_DARK.with_alpha(0.05 * (1.0 - cover)),
                    1.5,
                    ON_DARK.with_alpha(0.2 * (1.0 - cover)),
                );
            }
            let words = format!("{}", self.count_of(Filter::ALL[i as usize]));
            let label_w = fonts.semibold.measure(CHIPS[i as usize].label, 22.0, 0.0);
            let count_w = fonts.mono.measure(&words, 18.0, 0.0);
            let x = chip.cx() - (label_w + 10.0 + count_w) * 0.5;
            text(
                list,
                &fonts.semibold,
                CHIPS[i as usize].label,
                x,
                chip_cy + 8.0,
                22.0,
                mix(ON_DARK.with_alpha(0.78), INK, cover),
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.mono,
                &words,
                x + label_w + 10.0,
                chip_cy + 7.0,
                18.0,
                mix(ON_DARK.with_alpha(0.45), INK_MUTED, cover),
                Align::Left,
                0.0,
            );
        }
        // The sort order, top right. On a change the old name leaves upward
        // and the new one arrives from below, like a card being turned.
        text(
            list,
            &fonts.semibold,
            "SORTED BY",
            RIGHT,
            CHIP_Y - 12.0,
            16.0,
            ON_DARK.with_alpha(0.5),
            Align::Right,
            3.0,
        );
        let turn = if self.sort_label.running {
            self.sort_label.progress()
        } else {
            1.0
        };
        let slide = if reduced { 0.0 } else { 16.0 };
        if turn < 1.0 {
            let leave = clamp01(turn * 2.2);
            text(
                list,
                &fonts.semibold,
                SORT_NAMES[self.previous_sort as i32 as usize],
                RIGHT,
                chip_cy + 9.0 - slide * cubic_in(leave),
                24.0,
                GOLD.with_alpha(1.0 - smoothstep(leave)),
                Align::Right,
                0.0,
            );
        }
        let arrive = clamp01((turn - 0.3) / 0.7);
        text(
            list,
            &fonts.semibold,
            SORT_NAMES[self.sort as i32 as usize],
            RIGHT,
            chip_cy + 9.0 + slide * (1.0 - quint_out(arrive)),
            24.0,
            GOLD.with_alpha(smoothstep(arrive)),
            Align::Right,
            0.0,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    /// One paper card at its animated place.
    fn draw_card(&self, list: &DrawList, index: i32, focused: bool) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let card = &self.cards[index as usize];
        let it = self.item(index);
        // Entrance: cards are dealt onto the table in reading order, counted
        // from the first row on screen.
        let first = COLUMNS * (self.scroll.position.target / ROW_PITCH) as i32;
        let order = (card.slot - first).clamp(0, 17);
        let in_ = stagger(self.age, 3 + order, 0.035, 0.45);
        let alpha = clamp01(card.shown.value) * in_;
        if alpha <= 0.01 {
            return;
        }
        let lift = card.lift.value;
        // A card in flight leaves the table too: speed stands in for height.
        let speed = card.x.velocity.hypot(card.y.velocity);
        let flight = if reduced {
            0.0
        } else {
            clamp01(speed / 1600.0)
        };
        let air = lift.max(flight);
        let mut r = Rect::new(
            card.x.value,
            card.y.value + GRID_TOP - self.scroll.offset(),
            CARD_W,
            CARD_H,
        );
        if r.y > GRID_BOTTOM + 60.0 || r.y + r.h < GRID_TOP - 60.0 {
            return;
        }
        if !reduced {
            r.y += 34.0 * (1.0 - in_);
        }
        if focused {
            r.x += shake(self.nudge.value, self.clock, 12.0, 8.0) * self.nudge_x;
            r.y += shake(self.nudge.value, self.clock, 12.0, 8.0) * self.nudge_y;
        }
        let scale = (0.9 + 0.1 * clamp01(card.shown.value)) * (1.0 + LIFT * lift + 0.03 * flight);
        list.push_opacity(alpha);
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        // Shadow: tight and dark on the table, wide and soft in the air.
        list.shadow(
            Rect::new(r.x, r.y + 5.0 + 17.0 * air, r.w, r.h),
            CARD_RADIUS,
            14.0 + 28.0 * air,
            BLACK.with_alpha(0.42 + 0.2 * air),
        );
        // The tilt: images and text cannot turn, so the card stays square and
        // a second sheet turns out from under it. In flight the sheet leans
        // against the direction of travel.
        let side = if index % 2 == 0 { 1.0 } else { -1.0 };
        let lean = (card.x.velocity * 0.00006).clamp(-0.07, 0.07);
        let tilt = if reduced {
            0.0
        } else {
            TILT * lift * side - lean
        };
        if tilt.abs() > 0.002 {
            list.rotated_rect(r, CARD_RADIUS, tilt, PAPER_SHADE);
        }
        list.gradient_rect(r, CARD_RADIUS, PAPER, mix(PAPER, PAPER_SHADE, 0.6));
        // The cover, set into the paper like a photo print.
        let art = Rect::new(
            r.x + COVER_INSET,
            r.y + COVER_INSET,
            r.w - 2.0 * COVER_INSET,
            r.w - 2.0 * COVER_INSET,
        );
        list.image(it.cover, art, CANVAS_UV, WHITE, 6.0);
        list.bordered_rect(art, 6.0, CLEAR, 1.0, INK.with_alpha(0.16));
        let text_x = r.x + COVER_INSET + 2.0;
        let text_right = r.x + r.w - COVER_INSET - 2.0;
        let base = art.y + art.h;
        text(
            list,
            &fonts.semibold,
            &self.titles[index as usize],
            text_x,
            base + 32.0,
            24.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            it.genre,
            text_x,
            base + 58.0,
            20.0,
            INK_MUTED,
            Align::Left,
            0.0,
        );
        // Right of the genre: the state in a word, or the finished tick.
        let amount = self.progress(index);
        let done = card.done.value.max(0.0);
        if done > 0.02 {
            list.circle(text_right - 11.0, base + 51.0, 11.0 * done, it.mid);
            check_mark(list, text_right - 11.0, base + 51.0, 13.0 * done, PAPER);
        } else {
            let words = if amount > 0.0 {
                format!("{}%", (amount * 100.0 + 0.5) as i32)
            } else {
                String::from("New")
            };
            text(
                list,
                &fonts.regular,
                &words,
                text_right,
                base + 58.0,
                20.0,
                INK_MUTED,
                Align::Right,
                0.0,
            );
        }
        let bar = Rect::new(text_x, base + 70.0, text_right - text_x, 6.0);
        list.rounded_rect(bar, 3.0, INK.with_alpha(0.12));
        if amount > 0.0 {
            list.rounded_rect(
                Rect::new(bar.x, bar.y, (bar.w * amount).max(6.0), bar.h),
                3.0,
                it.mid,
            );
        }
        // The favourite sticker sits over the corner and pops with overshoot.
        let star = card.star.value.max(0.0);
        if star > 0.02 {
            let cx = r.x + r.w - 20.0;
            let cy = r.y + 20.0;
            list.shadow(
                Rect::new(
                    cx - 21.0 * star,
                    cy - 21.0 * star + 4.0,
                    42.0 * star,
                    42.0 * star,
                ),
                21.0 * star,
                9.0,
                BLACK.with_alpha(0.5),
            );
            list.circle(cx, cy, 22.0 * star, PAPER);
            list.star(cx, cy + 1.0, 14.0 * star, STAR, 0.0);
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_grid(&self, list: &DrawList) {
        let focused = self.focused_item();
        list.push_clip(Rect::new(0.0, GRID_TOP, VIRTUAL_WIDTH, GRID_VIEW));
        // Leaving cards lie lowest, then the shelf in order, then the focus.
        for i in 0..self.cards.len() as i32 {
            if !self.cards[i as usize].wanted {
                self.draw_card(list, i, false);
            }
        }
        for &index in &self.visible {
            if index != focused {
                self.draw_card(list, index, false);
            }
        }
        // The gold ring: its own spring, so it glides from card to card. Its
        // light is drawn under the focused card and its line over it.
        let ring_alpha = self.ring_alpha.value * stagger(self.age, 6, 0.07, 0.4);
        let mut ring = self.ring.value();
        // In transit the ring is only a line; its light comes on as it lands,
        // so no patch of glow sweeps over the cards it passes.
        let home = self.ring_target();
        let away = (ring.x - home.x).abs() + (ring.y - home.y).abs();
        let landed = clamp01(1.0 - away / 90.0);
        ring.y += GRID_TOP - self.scroll.offset();
        ring.x += shake(self.nudge.value, self.clock, 12.0, 8.0) * self.nudge_x;
        ring.y += shake(self.nudge.value, self.clock, 12.0, 8.0) * self.nudge_y;
        let radius = CARD_RADIUS * (1.0 + LIFT);
        if ring_alpha > 0.01 {
            let breath = if self.context.settings.get().reduced_motion {
                0.5
            } else {
                breathe(self.clock, 2.4)
            };
            list.glow(
                ring.inset(-RING_GAP),
                radius + RING_GAP,
                26.0,
                GOLD.with_alpha((0.3 + 0.2 * breath) * ring_alpha * landed),
            );
        }
        if focused >= 0 {
            self.draw_card(list, focused, true);
        }
        // The line stands off the card, leaving room for the turned sheet.
        if ring_alpha > 0.01 {
            list.bordered_rect(
                ring.inset(-RING_GAP),
                radius + RING_GAP,
                CLEAR,
                4.0,
                GOLD.with_alpha(ring_alpha),
            );
        }
        list.pop_clip();
    }

    /// The dissolve at an edge the grid has scrolled past. The band is the
    /// backdrop's own colour at that height, opaque on the clip line and clear
    /// on both sides of it, so cards fade out instead of being cut.
    fn draw_edges(&self, list: &DrawList) {
        let offset = self.scroll.offset();
        let above = clamp01(offset / 40.0);
        let below = clamp01((self.content_height() - GRID_VIEW - offset) / 40.0);
        let width = VIRTUAL_WIDTH;
        if above > 0.01 {
            let night = mix(NIGHT_TOP, NIGHT_BOTTOM, GRID_TOP / VIRTUAL_HEIGHT).with_alpha(above);
            list.gradient_rect(
                Rect::new(0.0, GRID_TOP - FEATHER, width, FEATHER),
                0.0,
                night.with_alpha(0.0),
                night,
            );
            list.rounded_rect(Rect::new(0.0, GRID_TOP, width, EDGE_COVER), 0.0, night);
            list.gradient_rect(
                Rect::new(0.0, GRID_TOP + EDGE_COVER, width, FEATHER),
                0.0,
                night,
                night.with_alpha(0.0),
            );
        }
        if below > 0.01 {
            let night =
                mix(NIGHT_TOP, NIGHT_BOTTOM, GRID_BOTTOM / VIRTUAL_HEIGHT).with_alpha(below);
            list.gradient_rect(
                Rect::new(0.0, GRID_BOTTOM - FEATHER, width, FEATHER),
                0.0,
                night.with_alpha(0.0),
                night,
            );
            list.gradient_rect(
                Rect::new(0.0, GRID_BOTTOM, width, FEATHER),
                0.0,
                night,
                night.with_alpha(0.0),
            );
        }
    }

    /// A filter with nothing in it shows a note left on the table.
    fn draw_empty(&self, list: &DrawList) {
        let t = self.empty.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let bob = if reduced {
            0.0
        } else {
            (self.clock * 0.9).sin() * 4.0
        };
        let shake_ = shake(self.nudge.value, self.clock, 10.0, 8.0);
        let note = Rect::new((960 - 330) as f32 + shake_, 400.0 + bob, 660.0, 330.0);
        list.push_opacity(clamp01(t * 1.3));
        list.push_transform(
            if reduced { 1.0 } else { 0.92 + 0.08 * t },
            note.cx(),
            note.cy(),
            0.0,
            0.0,
        );
        list.shadow(
            Rect::new(note.x, note.y + 20.0, note.w, note.h),
            22.0,
            44.0,
            BLACK.with_alpha(0.5),
        );
        if !reduced {
            list.rotated_rect(note, 22.0, -0.045, PAPER_SHADE);
        }
        list.gradient_rect(note, 22.0, PAPER, mix(PAPER, PAPER_SHADE, 0.6));
        let mut headline = "Nothing here yet";
        let mut before = "Titles you add will wait here.";
        let mut after = "";
        let mut glyph = false;
        let icon_y = note.y + 92.0;
        match self.empty_filter {
            Filter::Favorites => {
                headline = "No favorites yet";
                before = "Press";
                after = "on a title to keep it here.";
                glyph = true;
                list.circle(note.cx(), icon_y, 44.0, PAPER_SHADE);
                list.star(note.cx(), icon_y + 1.0, 26.0, STAR, 3.5);
            }
            Filter::InProgress => {
                headline = "Nothing on the go";
                before = "Titles you have started will wait here.";
                list.circle(note.cx(), icon_y, 44.0, PAPER_SHADE);
                list.arc(note.cx(), icon_y, 24.0, 6.0, 0.0, 4.4, INK_MUTED, true);
            }
            Filter::Finished => {
                headline = "Nothing finished yet";
                before = "Mark a title as finished and it moves here.";
                list.circle(note.cx(), icon_y, 44.0, PAPER_SHADE);
                check_mark(list, note.cx(), icon_y, 34.0, INK_MUTED);
            }
            Filter::All | Filter::Count => {}
        }
        text(
            list,
            &fonts.display,
            headline,
            note.cx(),
            note.y + 204.0,
            40.0,
            INK,
            Align::Center,
            0.0,
        );
        let line = note.y + 262.0;
        if glyph {
            // A sentence with the button in it, centred as one line.
            let gap: f32 = 12.0;
            let before_w = fonts.regular.measure(before, 26.0, 0.0);
            let after_w = fonts.regular.measure(after, 26.0, 0.0);
            let glyph_w = button_width(Button::Triangle, 36.0);
            let mut x = note.cx() - (before_w + after_w + glyph_w + 2.0 * gap) * 0.5;
            text(
                list,
                &fonts.regular,
                before,
                x,
                line,
                26.0,
                INK_MUTED,
                Align::Left,
                0.0,
            );
            x += before_w + gap;
            draw_button(
                list,
                fonts,
                &GlyphStyle::light(),
                Button::Triangle,
                x,
                line - 9.0,
                36.0,
            );
            x += glyph_w + gap;
            text(
                list,
                &fonts.regular,
                after,
                x,
                line,
                26.0,
                INK_MUTED,
                Align::Left,
                0.0,
            );
        } else {
            text(
                list,
                &fonts.regular,
                before,
                note.cx(),
                line,
                26.0,
                INK_MUTED,
                Align::Center,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// What the focused action will do, in one line under the stats.
    fn describe(&self, action: i32) -> String {
        let it = self.item(self.dialog_item);
        let index = self.dialog_item as usize;
        match DialogAction::ALL[action as usize] {
            DialogAction::Play => {
                if self.finished[index] {
                    String::from("Start again from the beginning.")
                } else if it.progress > 0.0 {
                    format!(
                        "Pick up where you left off, at {}%.",
                        (it.progress * 100.0 + 0.5) as i32
                    )
                } else {
                    String::from("Start a new game.")
                }
            }
            DialogAction::Favorite => (if self.favorite[index] {
                "Take it off the Favorites shelf."
            } else {
                "Keep it on the Favorites shelf."
            })
            .to_string(),
            DialogAction::Finish => (if self.finished[index] {
                "Already on the Finished shelf. Well played."
            } else {
                "Move it to the Finished shelf."
            })
            .to_string(),
            DialogAction::Close | DialogAction::Count => String::from("Back to the library."),
        }
    }

    fn draw_dialog(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let reduced = self.context.settings.get().reduced_motion;
        let it = self.item(self.dialog_item);
        let index = self.dialog_item as usize;
        let card = &self.cards[index];
        let t = self.dialog.value;
        let mut words;
        // Everything behind is out of focus: the glass copy covers the screen.
        list.push_opacity(clamp01(t * 1.2));
        list.glass(
            glass,
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            WHITE,
        );
        list.rounded_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            Color::rgb(0x0a0e26, 0.34),
        );
        list.pop_opacity();
        // The sheet is laid on top: it settles downward and grows to size.
        let sheet = Rect::new(DIALOG_X, DIALOG_Y, DIALOG_W, DIALOG_H);
        list.push_opacity(clamp01(t * 1.5));
        if !reduced {
            list.push_transform(0.94 + 0.06 * t, 960.0, 540.0, 0.0, -36.0 * (1.0 - t));
        } else {
            list.push_transform(1.0, 0.0, 0.0, 0.0, 0.0);
        }
        list.shadow(
            Rect::new(sheet.x, sheet.y + 28.0, sheet.w, sheet.h),
            28.0,
            70.0,
            BLACK.with_alpha(0.6),
        );
        if !reduced {
            list.rotated_rect(sheet, 28.0, 0.012, PAPER_SHADE);
        }
        list.gradient_rect(sheet, 28.0, PAPER, mix(PAPER, PAPER_SHADE, 0.5));
        list.bordered_rect(sheet, 28.0, CLEAR, 1.5, WHITE.with_alpha(0.7));
        // The cover as a print lying on the sheet, slightly askew underneath.
        let print = Rect::new(
            sheet.x + DIALOG_PAD,
            sheet.y + DIALOG_PAD,
            DIALOG_COVER,
            DIALOG_COVER,
        );
        let art = print.inset(12.0);
        list.shadow(
            Rect::new(print.x, print.y + 12.0, print.w, print.h),
            8.0,
            26.0,
            BLACK.with_alpha(0.38),
        );
        if !reduced {
            list.rotated_rect(print, 8.0, -0.04, mix(PAPER_SHADE, INK_MUTED, 0.18));
        }
        list.rounded_rect(print, 8.0, PRINT);
        list.image(it.cover, art, CANVAS_UV, WHITE, 4.0);
        list.bordered_rect(art, 4.0, CLEAR, 1.0, INK.with_alpha(0.16));
        // The finished stamp pops onto the top corner of the print, where the
        // covers keep clear of text.
        let done = card.done.value.max(0.0);
        if done > 0.02 {
            let stamp = Rect::new(print.x + print.w - 168.0, print.y - 20.0, 186.0, 46.0);
            list.push_transform(done, stamp.cx(), stamp.cy(), 0.0, 0.0);
            list.shadow(
                Rect::new(stamp.x, stamp.y + 6.0, stamp.w, stamp.h),
                23.0,
                14.0,
                BLACK.with_alpha(0.4),
            );
            list.rounded_rect(stamp, 23.0, GOLD);
            check_mark(list, stamp.x + 30.0, stamp.cy(), 20.0, INK);
            text(
                list,
                &fonts.semibold,
                "FINISHED",
                stamp.x + 54.0,
                stamp.cy() + 6.0,
                17.0,
                INK,
                Align::Left,
                3.0,
            );
            list.pop_transform();
        }
        // Text column.
        let x = sheet.x + DIALOG_PAD + DIALOG_COVER + 44.0;
        let width = sheet.x + sheet.w - DIALOG_PAD - x;
        text(
            list,
            &fonts.semibold,
            &upper(it.genre),
            x,
            sheet.y + 90.0,
            18.0,
            it.mid,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(it.title, 58.0, width, 0.0),
            x - 3.0,
            sheet.y + 154.0,
            58.0,
            INK,
            Align::Left,
            0.0,
        );
        words = format!("{}  ·  {}", it.studio, it.year);
        text(
            list,
            &fonts.regular,
            &words,
            x,
            sheet.y + 196.0,
            24.0,
            INK_MUTED,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            sheet.y + 250.0,
            26.0,
            width,
            38.0,
            INK.with_alpha(0.88),
            2,
            Align::Left,
        );
        // Four stat tiles, arriving one after another.
        let labels = ["RATING", "PLAYED", "PLAYERS", "PROGRESS"];
        let tile_w = (width - 3.0 * 16.0) / 4.0;
        let amount = self.progress(self.dialog_item);
        for i in 0_i32..4 {
            let appear = stagger(t, i, 0.1, 0.6);
            let let_go = if reduced { 0.0 } else { 18.0 * (1.0 - appear) };
            let tile = Rect::new(
                x + i as f32 * (tile_w + 16.0),
                sheet.y + 346.0 + let_go,
                tile_w,
                114.0,
            );
            list.push_opacity(appear);
            list.rounded_rect(tile, 14.0, PAPER_SHADE);
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                tile.x + 20.0,
                tile.y + 34.0,
                15.0,
                INK_MUTED,
                Align::Left,
                3.0,
            );
            match i {
                0 => {
                    words = format!("{:.1}", it.rating);
                    for s in 0_i32..5 {
                        let fill = clamp01(it.rating - s as f32);
                        let sx = tile.x + 94.0 + s as f32 * 17.0;
                        list.star(
                            sx,
                            tile.y + 68.0,
                            7.5,
                            mix(
                                INK.with_alpha(0.16),
                                STAR,
                                if fill > 0.5 { 1.0 } else { 0.0 },
                            ),
                            0.0,
                        );
                    }
                }
                1 => {
                    words = format!("{} h", it.hours);
                }
                2 => {
                    words = if it.players > 1 {
                        format!("1–{}", it.players)
                    } else {
                        String::from("1")
                    };
                }
                _ => {
                    words = format!("{}%", (amount * 100.0 + 0.5) as i32);
                    let bar = Rect::new(tile.x + 20.0, tile.y + 94.0, tile.w - 40.0, 6.0);
                    list.rounded_rect(bar, 3.0, INK.with_alpha(0.12));
                    let filled = (bar.w * amount * appear).max(6.0);
                    if amount > 0.0 {
                        list.rounded_rect(Rect::new(bar.x, bar.y, filled, bar.h), 3.0, it.mid);
                    }
                }
            }
            text(
                list,
                &fonts.semibold,
                &words,
                tile.x + 20.0,
                tile.y + 80.0,
                36.0,
                INK,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        // The focused action in words; it cross-fades when the focus moves.
        let line_x = sheet.x + DIALOG_PAD + 4.0;
        let line_y = sheet.y + 514.0;
        let swap = if self.describe.running {
            self.describe.progress()
        } else {
            1.0
        };
        if swap < 1.0 {
            words = self.describe(self.previous_action);
            text(
                list,
                &fonts.regular,
                &words,
                line_x,
                line_y,
                24.0,
                INK_MUTED.with_alpha(1.0 - smoothstep(swap * 2.2)),
                Align::Left,
                0.0,
            );
        }
        words = self.describe(self.action);
        text(
            list,
            &fonts.regular,
            &words,
            line_x,
            line_y,
            24.0,
            INK_MUTED.with_alpha(smoothstep((swap - 0.3) / 0.7)),
            Align::Left,
            0.0,
        );
        // Actions: one ink highlight glides under the labels.
        let starred = self.favorite[index];
        let finished = self.finished[index];
        let names = [
            if finished {
                "Play again"
            } else if it.progress > 0.0 {
                "Resume"
            } else {
                "Play"
            },
            if starred { "Unfavorite" } else { "Favorite" },
            if finished {
                "Finished"
            } else {
                "Mark as finished"
            },
            "Close",
        ];
        for i in 0..ACTIONS {
            list.rounded_rect(action_rect(i as f32), ACTION_H * 0.5, PAPER_SHADE);
        }
        let mut highlight = action_rect(self.action_position.value);
        highlight.x += shake(self.action_nudge.value, self.clock, 10.0, 9.0);
        list.shadow(
            Rect::new(highlight.x, highlight.y + 8.0, highlight.w, highlight.h),
            ACTION_H * 0.5,
            16.0,
            BLACK.with_alpha(0.35),
        );
        list.rounded_rect(highlight, ACTION_H * 0.5, INK);
        for i in 0..ACTIONS {
            let r = action_rect(i as f32);
            let cover = clamp01(1.0 - (highlight.cx() - r.cx()).abs() / (r.w * 0.6));
            // Disabled is visible: a finished title dims "Finished".
            let disabled = i == DialogAction::Finish as i32 && finished;
            let ink = mix(INK, PAPER, cover).with_alpha(if disabled { 0.5 } else { 1.0 });
            let label_w = fonts.semibold.measure(names[i as usize], 25.0, 0.0);
            let icon = i == DialogAction::Favorite as i32 || disabled;
            let mut lx = r.cx() - (label_w + (if icon { 34.0 } else { 0.0 })) * 0.5;
            if i == DialogAction::Favorite as i32 {
                let pop = card.star.value.max(0.0);
                list.star(
                    lx + 11.0,
                    r.cy(),
                    12.0 + 3.0 * pop,
                    if starred { STAR } else { ink },
                    if starred { 0.0 } else { 2.5 },
                );
                lx += 34.0;
            } else if disabled {
                check_mark(list, lx + 11.0, r.cy(), 18.0, ink);
                lx += 34.0;
            }
            text(
                list,
                &fonts.semibold,
                names[i as usize],
                lx,
                r.cy() + 9.0,
                25.0,
                ink,
                Align::Left,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        if self.dialog_open {
            let hints = [
                Hint {
                    button: Button::Dpad,
                    label: "Actions",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Choose",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Circle,
                    label: "Back",
                    ..Hint::default()
                },
            ];
            list.push_opacity(self.dialog.value);
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                3,
                RIGHT,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        } else {
            // The row is honest: with nothing on the shelf, only the buttons
            // that still do something are offered.
            let in_ = stagger(self.age, 9, 0.07, 0.5) * (1.0 - self.dialog.value);
            let hints = [
                Hint {
                    button: Button::L2,
                    label: "Filter",
                    second: Button::R2,
                },
                Hint {
                    button: Button::Square,
                    label: "Sort",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: "Favorite",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Cross,
                    label: "Details",
                    ..Hint::default()
                },
            ];
            list.push_opacity(in_ * (1.0 - self.empty.value));
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                4,
                RIGHT,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
            list.push_opacity(in_ * self.empty.value);
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                1,
                RIGHT,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        }
    }
}

impl Concept for Paper {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "paper",
            name: "Paper Library",
            tagline: "A game shelf of paper cards that travel when sorted, filtered or picked up",
            source: "src/concepts/paper.rs",
            sounds: SoundSet::Paper,
            accent: GOLD,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        if self.dialog_open {
            self.close_dialog();
        }
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let reduced = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        if !reduced {
            self.drift += dt;
        } // the backdrop stands still under "Reduce motion"
        if self.dialog_open {
            self.update_dialog(input, feedback);
        } else {
            self.update_grid(input, feedback);
        }
        // ---- animation state ----
        let focused = self.focused_item();
        for i in 0..self.cards.len() as i32 {
            let card = &mut self.cards[i as usize];
            let index = i as usize;
            // A card holds its old place until its turn in the stagger comes.
            card.delay -= dt;
            if card.delay <= 0.0 {
                card.delay = 0.0;
                card.x.target = card.target_x;
                card.y.target = card.target_y;
                card.shown.target = if card.wanted { 1.0 } else { 0.0 };
            }
            card.x.update(dt, if reduced { 60.0 } else { 9.5 });
            card.y.update(dt, if reduced { 60.0 } else { 9.5 });
            card.shown.update(dt, 16.0);
            card.lift.target = if i == focused { 1.0 } else { 0.0 };
            card.lift.update(dt, if reduced { 40.0 } else { 18.0 });
            card.star.target = if self.favorite[index] { 1.0 } else { 0.0 };
            card.star.update(dt, 20.0, if reduced { 1.0 } else { 0.42 });
            card.done.target = if self.finished[index] { 1.0 } else { 0.0 };
            card.done.update(dt, 17.0, if reduced { 1.0 } else { 0.4 });
        }
        if focused >= 0 {
            // A little more clearance above than below: the top edge hides
            // what scrolled past it, the bottom edge lets the next row peek.
            let row = slot_rect(self.focus);
            self.scroll.reveal(
                row.y - EDGE_COVER,
                row.y + row.h,
                GRID_VIEW,
                REVEAL,
                self.content_height(),
            );
        } else {
            self.scroll.position.target = 0.0;
        }
        self.scroll.update(dt, if reduced { 40.0 } else { 12.0 });
        // The ring chases the card itself, not its slot, so it stays with a
        // card that is still on its way after a sort.
        if focused >= 0 {
            self.ring.target(self.ring_target());
        }
        self.ring.update(dt, if reduced { 60.0 } else { 20.0 });
        self.ring_alpha.target = if focused >= 0 { 1.0 } else { 0.0 };
        self.ring_alpha.update(dt, 14.0);
        self.nudge.update(dt, 9.0);
        self.chip.target(chip_rect(self.filter as i32));
        self.chip.update(dt, if reduced { 60.0 } else { 18.0 });
        self.empty.target = if self.visible.is_empty() { 1.0 } else { 0.0 };
        self.empty.update(dt, 11.0);
        self.sort_label.update(dt);
        self.count_swap.update(dt);
        self.dialog.target = if self.dialog_open { 1.0 } else { 0.0 };
        self.dialog.update(dt, if reduced { 40.0 } else { 13.0 });
        self.action_position.target = self.action as f32;
        self.action_position
            .update(dt, if reduced { 60.0 } else { 21.0 });
        self.action_nudge.update(dt, 9.0);
        self.describe.update(dt);
        self.confetti.update(dt);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Bokeh;
        frame.backdrop.colors[0] = NIGHT_TOP;
        frame.backdrop.colors[1] = NIGHT_BOTTOM;
        frame.backdrop.colors[2] = Color::rgb(0xffc978, 1.0); // lamp light
        frame.backdrop.colors[3] = Color::rgb(0x7d6bff, 1.0);
        frame.backdrop.time = self.drift;
        let list = &frame.scene;
        // The dialog pushes the table back: the scene shrinks a little toward
        // its centre and dims while the sheet is up.
        let back = self.dialog.value;
        let push = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            0.035 * back
        };
        list.push_transform(1.0 - push, 960.0, 540.0, 0.0, 0.0);
        self.draw_grid(list);
        self.draw_edges(list);
        self.draw_empty(list);
        self.draw_header(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x070a1c, 0.5 * back),
            );
            frame.glass = true;
            self.draw_dialog(&frame.overlay, frame.glass_texture);
        }
        // Confetti outlives the dialog: it keeps falling over the library.
        if self.confetti.active() {
            self.confetti.draw(&frame.overlay);
        }
        self.draw_hints(if back > 0.5 {
            &frame.overlay
        } else {
            &frame.scene
        });
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_paper(context: &Context) -> Box<dyn Concept> {
    Box::new(Paper::new(context))
}
