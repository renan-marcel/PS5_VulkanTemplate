// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Aurora Shelf": a console home screen.
//!
//! The classic living-room launcher: a hero panel for the focused title above
//! horizontal shelves of covers. What makes it feel finished:
//!
//!   - the backdrop takes the colours of the focused cover, eased, so the whole
//!     screen breathes with the selection instead of sitting on a fixed theme;
//!   - the hero text and artwork cross-fade with a small slide when the focus
//!     changes, staggered so the title lands first;
//!   - shelves scroll with springs, the focused card grows, and the focus ring
//!     is a separate spring that glides between cards;
//!   - Cross opens a frosted sheet over the screen with the details and
//!     actions; the screen behind it dims, blurs and scales back slightly;
//!   - every move has a sound placed in stereo where it happened, and the ends
//!     of a shelf answer with a soft refusal and a nudge instead of silence.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, Timer, clamp01, cubic_in, quint_out, smoothstep, stagger};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_button, draw_hints};
use crate::ui::motion::{Pulse, Scroller, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::TAU;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
const MARGIN: f32 = 96.0;
/// card size at rest
const CARD: f32 = 196.0;
const CARD_GAP: f32 = 26.0;
/// focused card scale
const CARD_GROW: f32 = 1.2;
/// top of the focused shelf's cards
const SHELF_Y: f32 = 730.0;
/// distance between shelves
const SHELF_PITCH: f32 = 304.0;
const ACTIONS: i32 = 3;
static TECHNIQUES: [&str; 5] = [
    "Backdrop colours eased toward the focused cover's palette (ui::SpringColor)",
    "Hero text and artwork cross-fade with a staggered slide on every focus change",
    "Spring-driven shelf scrolling, card growth and a gliding focus ring",
    "Frosted details sheet: Frame::glass blurs the screen behind the overlay",
    "Stereo-panned focus sounds, pitched row changes, refusal nudge at the ends",
];
static TOUR: [TourStep; 10] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Down,
        capture: "shelf",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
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
        capture: "library",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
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
        wait: 0.6,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Default)]
struct Shelf {
    title: &'static str,
    /// catalogue indices
    items: Vec<i32>,
    column: i32,
    scroll: Scroller,
}

struct Aurora {
    context: Context,
    shelves: Vec<Shelf>,
    favorite: Vec<bool>,
    row: i32,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// the title the hero shows
    shown: i32,
    /// ... and the one it is fading out
    previous: i32,
    hero: Timer,
    palette: [SpringColor; 4],
    row_position: Spring,
    ring: SpringRect,
    nudge: Pulse,
    nudge_direction: f32,
    star: Pulse,
    sheet_open: bool,
    sheet: Spring,
    action: i32,
    action_position: Spring,
}

impl Aurora {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            shelves: Vec::new(),
            favorite: Vec::new(),
            row: 0,
            age: 0.0,
            clock: 0.0,
            shown: 0,
            previous: 0,
            hero: Timer::default(),
            palette: [SpringColor::DEFAULT; 4],
            row_position: Spring::default(),
            ring: SpringRect::default(),
            nudge: Pulse::default(),
            nudge_direction: 0.0,
            star: Pulse::default(),
            sheet_open: false,
            sheet: Spring::default(),
            action: 0,
            action_position: Spring::default(),
        };
        let items = context.catalog.items();
        this.shelves.resize_with(3, Default::default);
        this.shelves[0].title = "Continue playing";
        this.shelves[1].title = "Your library";
        this.shelves[2].title = "New this year";
        for i in 0..items.len() as i32 {
            let item = &items[i as usize];
            if item.progress > 0.0 && item.progress < 1.0 && this.shelves[0].items.len() < 9 {
                this.shelves[0].items.push(i);
            }
            this.shelves[1].items.push(i);
            if item.year == 2026 {
                this.shelves[2].items.push(i);
            }
        }
        this.favorite = vec![false; items.len()];
        let value = this.focused_item();
        this.previous = value;
        this.shown = value;
        this.apply_palette(true);
        this.ring.snap(this.card_rect(0, 0, true));
        this
    }

    fn focused_item(&self) -> i32 {
        let shelf = &self.shelves[self.row as usize];
        shelf.items[shelf.column as usize]
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(index as usize)
    }

    /// The backdrop's four colours come from the focused cover.
    fn apply_palette(&mut self, snap: bool) {
        let focused = self.item(self.focused_item());
        let targets = [
            mix(focused.dark, Color::rgb(0x05060c, 1.0), 0.35),
            mix(focused.dark, focused.mid, 0.35),
            focused.mid,
            mix(focused.mid, focused.accent, 0.55),
        ];
        for i in 0_i32..4 {
            if snap {
                self.palette[i as usize].snap(targets[i as usize]);
            } else {
                self.palette[i as usize].target(targets[i as usize]);
            }
        }
    }

    /// Where a card sits. `focused` gives the grown rectangle the ring uses.
    fn card_rect(&self, row: i32, column: i32, focused: bool) -> Rect {
        let shelf = &self.shelves[row as usize];
        let x = MARGIN + column as f32 * (CARD + CARD_GAP) - shelf.scroll.offset();
        let y = SHELF_Y + (row as f32 - self.row_position.value) * SHELF_PITCH;
        if !focused {
            return Rect::new(x, y, CARD, CARD);
        }
        let grown = CARD * CARD_GROW;
        Rect::new(x, y - (grown - CARD), grown, grown)
    }

    fn update_shelves(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let row = self.row as usize;
        let count = self.shelves[row].items.len() as i32;
        let rows = self.shelves.len() as i32;
        let mut refused = false;
        match input.nav {
            Direction::Left | Direction::Right => {
                let next =
                    self.shelves[row].column + (if input.nav == Direction::Right { 1 } else { -1 });
                if next >= 0 && next < count {
                    self.shelves[row].column = next;
                    feedback.play(
                        Cue::Focus,
                        1.0,
                        pan_for_x(self.card_rect(self.row, next, false).cx()),
                        1.0,
                    );
                } else {
                    refused = !input.nav_repeat;
                    self.nudge_direction = if input.nav == Direction::Right {
                        1.0
                    } else {
                        -1.0
                    };
                }
            }
            Direction::Up | Direction::Down => {
                let next = self.row + (if input.nav == Direction::Down { 1 } else { -1 });
                if next >= 0 && next < rows {
                    self.row = next;
                    // Rows sound like steps of a scale: lower shelves, lower pitch.
                    feedback.play(Cue::Tab, 1.12 - 0.08 * self.row as f32, 0.0, 1.0);
                } else {
                    refused = !input.nav_repeat;
                    self.nudge_direction = 0.0;
                }
            }
            Direction::None => {}
        }
        if refused {
            feedback.play(Cue::Error, 1.0, 0.0, 0.6);
            feedback.rumble(0.25, 0.05);
            self.nudge.trigger(1.0);
        }
        if input.is_pressed(Action::Confirm) {
            self.sheet_open = true;
            self.action = 0;
            self.action_position.snap(0.0);
            feedback.play(Cue::Open, 1.0, 0.0, 1.0);
        }
        if input.is_pressed(Action::North) {
            self.toggle_favorite(feedback);
        }
    }

    fn update_sheet(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = (self.action + (if input.nav == Direction::Down { 1 } else { -1 }))
                .max(0)
                .min(ACTIONS - 1);
            if next != self.action {
                self.action = next;
                feedback.play(Cue::Focus, 1.0, 0.35, 1.0);
            }
        }
        if input.is_pressed(Action::Confirm) {
            if self.action == 0 {
                feedback.play(Cue::Launch, 1.0, 0.0, 1.0);
                feedback.rumble(0.7, 0.18);
                self.sheet_open = false;
            } else if self.action == 1 {
                self.toggle_favorite(feedback);
            } else {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
                self.sheet_open = false;
            }
        }
        if input.is_pressed(Action::Back) {
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
            self.sheet_open = false;
        }
    }

    fn toggle_favorite(&mut self, feedback: &mut Feedback) {
        let index = self.focused_item() as usize;
        self.favorite[index] = !self.favorite[index];
        feedback.play(
            if self.favorite[index] {
                Cue::FavoriteOn
            } else {
                Cue::FavoriteOff
            },
            1.0,
            0.0,
            1.0,
        );
        if self.favorite[index] {
            self.star.trigger(1.0);
        }
    }

    fn draw_top_bar(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.05, 0.5);
        list.push_opacity(in_);
        let tabs = ["Home", "Library", "Store", "Captures"];
        let mut x = MARGIN;
        for i in 0_i32..4 {
            let active = i == 0;
            let w = text(
                list,
                if active {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                tabs[i as usize],
                x,
                92.0 - 10.0 * (1.0 - in_),
                26.0,
                WHITE.with_alpha(if active { 1.0 } else { 0.55 }),
                Align::Left,
                0.0,
            );
            if active {
                list.rounded_rect(Rect::new(x, 104.0, w, 4.0), 2.0, self.palette[3].value(1.0));
            }
            x += w + 44.0;
        }
        text(
            list,
            &fonts.regular,
            "21:47",
            (1824 - 64) as f32,
            92.0,
            26.0,
            WHITE.with_alpha(0.8),
            Align::Right,
            0.0,
        );
        list.circle(1800.0, 82.0, 22.0, self.palette[3].value(1.0));
        text(
            list,
            &fonts.semibold,
            "B",
            1800.0,
            91.0,
            22.0,
            Color::rgb(0x0b0d16, 1.0),
            Align::Center,
            0.0,
        );
        list.pop_opacity();
    }

    /// One title's hero block, drawn at an opacity and a horizontal offset so
    /// two of them can cross-fade.
    fn draw_hero_item(&self, list: &DrawList, index: i32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let it = self.item(index);
        let mut words: String;
        list.push_opacity(alpha);
        // Artwork, floating gently, with a glow in its own accent colour.
        let bob = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            (self.clock * 0.8).sin() * 6.0
        };
        let art = Rect::new(1316.0 + slide * 1.6, 132.0 + bob, 440.0, 440.0);
        list.glow(art.inset(30.0), 60.0, 90.0, it.accent.with_alpha(0.3));
        list.shadow(
            Rect::new(art.x, art.y + 26.0, art.w, art.h),
            36.0,
            46.0,
            Color::rgb(0x000000, 0.55),
        );
        list.image(it.cover, art, CANVAS_UV, WHITE, 36.0);
        list.bordered_rect(
            art,
            36.0,
            Color::rgb(0x000000, 0.0),
            2.0,
            WHITE.with_alpha(0.16),
        );
        let x = MARGIN + slide;
        text(
            list,
            &fonts.semibold,
            &upper(self.shelves[self.row as usize].title),
            x,
            212.0,
            20.0,
            it.accent,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            it.title,
            x - 4.0,
            304.0,
            88.0,
            WHITE,
            Align::Left,
            0.0,
        );
        words = format!("{}  ·  {}  ·  {}", it.genre, it.year, it.studio);
        let cursor = x + text(
            list,
            &fonts.regular,
            &words,
            x,
            358.0,
            26.0,
            WHITE.with_alpha(0.78),
            Align::Left,
            0.0,
        );
        list.star(cursor + 42.0, 349.0, 12.0, Color::rgb(0xffd166, 1.0), 0.0);
        words = format!("{:.1}", it.rating);
        text(
            list,
            &fonts.semibold,
            &words,
            cursor + 62.0,
            358.0,
            26.0,
            WHITE,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            414.0,
            28.0,
            820.0,
            40.0,
            WHITE.with_alpha(0.86),
            2,
            Align::Left,
        );
        // Progress, then the two actions.
        let bar = Rect::new(x, 496.0, 420.0, 8.0);
        list.rounded_rect(bar, 4.0, WHITE.with_alpha(0.18));
        if it.progress > 0.0 {
            list.rounded_rect(
                Rect::new(bar.x, bar.y, (bar.w * it.progress).max(8.0), bar.h),
                4.0,
                it.accent,
            );
        }
        if it.hours > 0 {
            words = format!(
                "{}%  ·  {} h played",
                (it.progress * 100.0 + 0.5) as i32,
                it.hours
            );
        } else {
            words = String::from("Not started");
        }
        text(
            list,
            &fonts.regular,
            &words,
            bar.x + bar.w + 24.0,
            508.0,
            22.0,
            WHITE.with_alpha(0.7),
            Align::Left,
            0.0,
        );
        let play = Rect::new(x, 540.0, 220.0, 64.0);
        list.glow(play, 32.0, 18.0, it.accent.with_alpha(0.35));
        list.rounded_rect(play, 32.0, WHITE);
        draw_button(
            list,
            fonts,
            &GlyphStyle::light(),
            Button::Cross,
            play.x + 22.0,
            play.cy(),
            34.0,
        );
        text(
            list,
            &fonts.semibold,
            if it.progress > 0.0 { "Resume" } else { "Play" },
            play.x + 72.0,
            play.cy() + 10.0,
            28.0,
            Color::rgb(0x0b0d16, 1.0),
            Align::Left,
            0.0,
        );
        let more = Rect::new(x + 240.0, 540.0, 64.0, 64.0);
        list.bordered_rect(
            more,
            32.0,
            WHITE.with_alpha(0.1),
            2.0,
            WHITE.with_alpha(0.3),
        );
        let starred = self.favorite[index as usize];
        list.star(
            more.cx(),
            more.cy(),
            16.0 + 10.0 * self.star.value,
            if starred {
                Color::rgb(0xffd166, 1.0)
            } else {
                WHITE.with_alpha(0.85)
            },
            if starred { 0.0 } else { 2.5 },
        );
        list.pop_opacity();
    }

    fn draw_hero(&self, list: &DrawList) {
        let in_ = stagger(self.age, 1, 0.08, 0.6);
        list.push_opacity(in_);
        if self.hero.running {
            // The old title leaves quickly; the new one arrives a beat later.
            let t = self.hero.progress();
            self.draw_hero_item(
                list,
                self.previous,
                1.0 - smoothstep(t * 2.2),
                -36.0 * cubic_in(clamp01(t * 2.2)),
            );
            let arrive = clamp01((t - 0.25) / 0.75);
            self.draw_hero_item(
                list,
                self.shown,
                smoothstep(arrive),
                44.0 * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_hero_item(list, self.shown, 1.0, 30.0 * (1.0 - in_));
        }
        list.pop_opacity();
    }

    fn draw_shelves(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let nudge = shake(self.nudge.value, self.clock, 16.0, 8.0) * self.nudge_direction;
        for r in 0..self.shelves.len() as i32 {
            let shelf = &self.shelves[r as usize];
            // Shelves above the focused one are gone; the one below peeks in.
            let distance = r as f32 - self.row_position.value;
            let visible = clamp01(1.0 + distance * 2.5)
                * (if distance > 0.0 {
                    1.0 - 0.45 * clamp01(distance)
                } else {
                    1.0
                });
            if visible <= 0.01 {
                continue;
            }
            let in_ = stagger(self.age, 3 + r, 0.09, 0.6);
            list.push_opacity(visible * in_);
            let y = SHELF_Y + distance * SHELF_PITCH + 40.0 * (1.0 - in_);
            text(
                list,
                &fonts.semibold,
                shelf.title,
                MARGIN,
                y - 62.0,
                24.0,
                WHITE.with_alpha(if r == self.row { 0.95 } else { 0.6 }),
                Align::Left,
                0.0,
            );
            for c in 0..shelf.items.len() as i32 {
                let mut rect = self.card_rect(r, c, false);
                rect.y = y;
                if rect.x > VIRTUAL_WIDTH || rect.x + rect.w < -80.0 {
                    continue;
                }
                let focused = r == self.row && c == shelf.column;
                if focused {
                    continue;
                } // drawn last, on top
                let it = self.item(shelf.items[c as usize]);
                // Cards to the right of a grown card make room for it.
                if r == self.row && c > shelf.column {
                    rect.x += CARD * (CARD_GROW - 1.0);
                }
                list.image(it.cover, rect, CANVAS_UV, WHITE.with_alpha(0.82), 22.0);
            }
            list.pop_opacity();
        }
        // The focused card: grown, lifted, ringed.
        let shelf = &self.shelves[self.row as usize];
        let it = self.item(shelf.items[shelf.column as usize]);
        let mut ring = self.ring.value();
        ring.x += nudge;
        let in_ = stagger(self.age, 3 + self.row, 0.09, 0.6);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(ring.x, ring.y + 18.0, ring.w, ring.h),
            26.0,
            34.0,
            Color::rgb(0x000000, 0.6),
        );
        list.glow(
            ring,
            26.0,
            26.0,
            it.accent.with_alpha(0.4 + 0.15 * breathe(self.clock, 2.4)),
        );
        list.image(it.cover, ring, CANVAS_UV, WHITE, 26.0);
        list.bordered_rect(
            ring.inset(-5.0),
            30.0,
            Color::rgb(0x000000, 0.0),
            4.0,
            WHITE,
        );
        if self.favorite[self.focused_item() as usize] {
            list.star(
                ring.x + ring.w - 26.0,
                ring.y + 26.0,
                13.0,
                Color::rgb(0xffd166, 1.0),
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_sheet(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let it = self.item(self.focused_item());
        let t = self.sheet.value;
        let mut words: String;
        const HEIGHT: f32 = 500.0;
        let sheet = Rect::new(
            120.0,
            VIRTUAL_HEIGHT - HEIGHT * t - 40.0 * t + 60.0 * (1.0 - t),
            1680.0,
            HEIGHT,
        );
        list.push_opacity(clamp01(t * 1.4));
        list.shadow(
            Rect::new(sheet.x, sheet.y + 20.0, sheet.w, sheet.h),
            44.0,
            60.0,
            Color::rgb(0x000000, 0.5),
        );
        // Frosted panel: the blurred screen, a tint, then a hairline of light.
        list.glass(glass, sheet, 44.0, WHITE);
        list.rounded_rect(
            sheet,
            44.0,
            mix(it.dark, Color::rgb(0x0b0d16, 1.0), 0.5).with_alpha(0.62),
        );
        list.bordered_rect(
            sheet,
            44.0,
            Color::rgb(0x000000, 0.0),
            1.5,
            WHITE.with_alpha(0.22),
        );
        let art = Rect::new(sheet.x + 56.0, sheet.y + 56.0, 300.0, 300.0);
        list.image(it.cover, art, CANVAS_UV, WHITE, 28.0);
        let x = art.x + art.w + 56.0;
        text(
            list,
            &fonts.semibold,
            &upper(it.genre),
            x,
            sheet.y + 92.0,
            20.0,
            it.accent,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            it.title,
            x - 2.0,
            sheet.y + 156.0,
            60.0,
            WHITE,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            sheet.y + 208.0,
            25.0,
            700.0,
            36.0,
            WHITE.with_alpha(0.82),
            2,
            Align::Left,
        );
        // Three stat tiles; the first is a gauge drawn with arcs.
        let tiles_y = sheet.y + 300.0;
        let labels = ["RATING", "PLAYED", "PLAYERS"];
        for i in 0_i32..3 {
            let appear = stagger(t, i, 0.12, 0.6);
            let tile = Rect::new(
                x + i as f32 * 236.0,
                tiles_y + 24.0 * (1.0 - appear),
                216.0,
                120.0,
            );
            list.push_opacity(appear);
            list.rounded_rect(tile, 22.0, WHITE.with_alpha(0.08));
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                tile.x + 22.0,
                tile.y + 36.0,
                15.0,
                WHITE.with_alpha(0.55),
                Align::Left,
                3.0,
            );
            if i == 0 {
                words = format!("{:.1}", it.rating);
                list.arc(
                    tile.x + 166.0,
                    tile.y + 62.0,
                    32.0,
                    7.0,
                    0.0,
                    TAU,
                    WHITE.with_alpha(0.14),
                    true,
                );
                list.arc(
                    tile.x + 166.0,
                    tile.y + 62.0,
                    32.0,
                    7.0,
                    0.0,
                    TAU * it.rating / 5.0 * appear,
                    it.accent,
                    true,
                );
            } else if i == 1 {
                words = format!("{} h", it.hours);
            } else {
                words = format!("1–{}", it.players);
                if it.players == 1 {
                    words = String::from("1");
                }
            }
            text(
                list,
                &fonts.semibold,
                &words,
                tile.x + 22.0,
                tile.y + 92.0,
                40.0,
                WHITE,
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        // Actions: one highlight that springs between the rows.
        let starred = self.favorite[self.focused_item() as usize];
        let actions = [
            if it.progress > 0.0 { "Resume" } else { "Play" },
            if starred {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            "Close",
        ];
        let ax = sheet.x + sheet.w - 56.0 - 420.0;
        let ay = sheet.y + 76.0;
        list.rounded_rect(
            Rect::new(ax, ay + self.action_position.value * 84.0, 420.0, 72.0),
            36.0,
            WHITE,
        );
        for i in 0..ACTIONS {
            let focused = i == self.action;
            let y = ay + i as f32 * 84.0;
            if !focused {
                list.bordered_rect(
                    Rect::new(ax, y, 420.0, 72.0),
                    36.0,
                    WHITE.with_alpha(0.06),
                    1.5,
                    WHITE.with_alpha(0.18),
                );
            }
            text(
                list,
                &fonts.semibold,
                actions[i as usize],
                ax + 36.0,
                y + 46.0,
                26.0,
                if focused {
                    Color::rgb(0x0b0d16, 1.0)
                } else {
                    WHITE.with_alpha(0.9)
                },
                Align::Left,
                0.0,
            );
        }
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        if self.sheet_open {
            let hints = [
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
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                2,
                1824.0,
                true,
                HintLayout::default(),
            );
        } else {
            list.push_opacity(stagger(self.age, 8, 0.08, 0.5) * (1.0 - self.sheet.value));
            let hints = [
                Hint {
                    button: Button::Cross,
                    label: "Details",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: "Favorite",
                    ..Hint::default()
                },
            ];
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                2,
                1824.0,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        }
    }
}

impl Concept for Aurora {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "aurora",
            name: "Aurora Shelf",
            tagline: "A console home screen: hero panel, cover shelves, frosted details",
            source: "src/concepts/aurora.cpp",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0x7ff0d8, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.sheet_open = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        if self.sheet_open {
            self.update_sheet(input, feedback);
        } else {
            self.update_shelves(input, feedback);
        }
        // ---- animation state ----
        if self.focused_item() != self.shown {
            self.previous = self.shown;
            self.shown = self.focused_item();
            self.hero
                .start(if self.context.settings.get().reduced_motion {
                    0.12
                } else {
                    0.42
                });
            self.apply_palette(false);
        }
        self.hero.update(dt);
        for colour in &mut self.palette {
            colour.update(dt, 4.0);
        }
        self.row_position.target = self.row as f32;
        self.row_position.update(dt, 11.0);
        for r in 0..self.shelves.len() as i32 {
            let shelf = &mut self.shelves[r as usize];
            let start = shelf.column as f32 * (CARD + CARD_GAP);
            shelf.scroll.reveal(
                start,
                start + CARD * CARD_GROW,
                VIRTUAL_WIDTH - MARGIN,
                MARGIN * 2.2,
                0.0,
            );
            shelf.scroll.update(dt, 12.0);
        }
        self.ring
            .target(self.card_rect(self.row, self.shelves[self.row as usize].column, true));
        self.ring.update(dt, 20.0);
        self.nudge.update(dt, 9.0);
        self.sheet.target = if self.sheet_open { 1.0 } else { 0.0 };
        self.sheet.update(
            dt,
            if self.context.settings.get().reduced_motion {
                40.0
            } else {
                13.0
            },
        );
        self.action_position.target = self.action as f32;
        self.action_position.update(dt, 22.0);
        self.star.update(dt, 5.0);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Aurora;
        frame.backdrop.colors[0] = self.palette[0].value(1.0);
        frame.backdrop.colors[1] = self.palette[1].value(1.0);
        frame.backdrop.colors[2] = self.palette[2].value(1.0);
        frame.backdrop.colors[3] = self.palette[3].value(1.0);
        frame.backdrop.time = self.clock;
        let list = &frame.scene;
        // The sheet pushes the screen back a little: the scene shrinks toward
        // its centre and dims while the overlay is up.
        let back = self.sheet.value;
        list.push_transform(1.0 - 0.035 * back, 960.0, 540.0, 0.0, 0.0);
        self.draw_top_bar(list);
        self.draw_hero(list);
        self.draw_shelves(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::rgb(0x05070f, 0.45 * back),
            );
        }
        if back > 0.01 {
            frame.glass = true;
            self.draw_sheet(&frame.overlay, frame.glass_texture);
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

pub fn make_aurora(context: &Context) -> Box<dyn Concept> {
    Box::new(Aurora::new(context))
}
