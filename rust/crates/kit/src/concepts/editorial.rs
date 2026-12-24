// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Editorial": a magazine's weekly selection.
//!
//! A light, typographic screen: eight numbered features on warm paper, set on
//! a strict baseline grid, with a reading view behind each one. It shows that
//! a console UI does not have to be dark glass. What makes it feel finished:
//!
//!   - the focus has no box: the focused row turns full ink while the others
//!     rest at a third, an accent bar springs out of the margin, the row steps
//!     aside for it and a thin underline wipes in under the title;
//!   - the right-hand column (cover, caption, rating, pull quote and a huge
//!     faint numeral) cross-fades with a small slide in the direction of travel;
//!   - Cross opens the article: the list slides away under a colour plate that
//!     wipes in from the edge, the cover travels to its place on the plate and
//!     the reading page arrives from the right (one shared element, no cut);
//!   - the article is real typesetting: a drop cap, text poured into pairs of
//!     columns once at start-up, scrolling a pair at a time so the text always
//!     rests on the grid, an end mark, and a hairline that doubles as a scroll
//!     bar;
//!   - L2 and R2 turn the page with a cross-slide while the plate's colour
//!     eases to the next cover; Triangle drops a bookmark ribbon with overshoot;
//!   - motion is slow and confident (springs near omega 10, 420 ms wipes) and
//!     there is exactly one shadow on the whole screen: a soft one under the
//!     cover.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in, cubic_in_out, cubic_out, lerp, quint_out, smoothstep,
    stagger,
};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{paragraph, text, upper};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints};
use crate::ui::motion::{Pulse, Scroller, SpringColor, breathe, pan_for_x};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::f32::consts::PI;

const PAPER_TOP: Color = Color::rgb(0xf3efe6, 1.0);
const PAPER_BOTTOM: Color = Color::rgb(0xe9e3d6, 1.0);
/// added to the paper, so it stays subtle
const PAPER_LIGHT: Color = Color::rgb(0x161410, 1.0);
const INK: Color = Color::rgb(0x15161a, 1.0);
/// vermilion
const ACCENT: Color = Color::rgb(0xe5432d, 1.0);
/// type on the colour plate
const PLATE_INK: Color = Color::rgb(0xfbf7ee, 1.0);
const WHITE: Color = Color::rgb(0xffffff, 1.0);
/// rows that are not focused
const REST_ALPHA: f32 = 0.35;
/// captions, bylines
const QUIET_ALPHA: f32 = 0.6;
/// hairlines
const RULE_ALPHA: f32 = 0.16;
const MARGIN: f32 = 96.0;
const RIGHT: f32 = VIRTUAL_WIDTH - MARGIN;
/// the masthead's thick rule
const HEAVY_RULE: f32 = 60.0;
/// issue line, running head
const HEAD_BASELINE: f32 = 100.0;
/// hairline under it; everything hangs from here
const HEAD_RULE: f32 = 124.0;
/// small tracked capitals
const CAPS_SIZE: f32 = 16.0;
const CAPS_TRACKING: f32 = 3.5;
const FEATURES: i32 = 8;
const VISIBLE_ROWS: i32 = 6;
const COLUMN_RIGHT: f32 = 1056.0;
const ROW_PITCH: f32 = 136.0;
const LIST_HEIGHT: f32 = ROW_PITCH * VISIBLE_ROWS as f32;
/// top of the numeral and the title's capitals
const ROW_CAP_TOP: f32 = 34.0;
/// title baseline, from the row's hairline
const ROW_TITLE: f32 = 66.0;
const ROW_UNDERLINE: f32 = 82.0;
/// numeral and small caps share this baseline
const ROW_BASE: f32 = 104.0;
const NUMERAL_SIZE: f32 = 100.0;
const TITLE_SIZE: f32 = 48.0;
const TITLE_X: f32 = MARGIN + 168.0;
/// the focused row steps aside for the bar
const FOCUS_SHIFT: f32 = 20.0;
const BAR_WIDTH: f32 = 6.0;
/// small caps on the hint row's centre line
const FOOTNOTE: f32 = 1016.0;
const RIBBON_WIDTH: f32 = 22.0;
const RIBBON_HEIGHT: f32 = 48.0;
const RIBBON_NOTCH: f32 = 10.0;
const SPREAD_X: f32 = 1152.0;
const COVER_LIST: Rect = Rect::new(SPREAD_X, 156.0, 480.0, 480.0);
/// the faint numeral behind the cover
const GHOST_SIZE: f32 = 360.0;
/// Height of a display numeral per unit of size: between the flat-topped
/// figures (0.70) and the round ones, which overshoot (0.72).
const FIGURE_HEIGHT: f32 = 0.711;
const QUOTE_SIZE: f32 = 40.0;
const QUOTE_LINE: f32 = 52.0;
const PLATE_WIDTH: f32 = 656.0;
const PLATE_NUMERAL_SIZE: f32 = 170.0;
const SAFE_BOTTOM: f32 = 1020.0;
const COVER_ARTICLE: Rect = Rect::new(MARGIN, 156.0, 464.0, 464.0);
const PAGE_X: f32 = 736.0;
const PAGE_WIDTH: f32 = RIGHT - PAGE_X;
const COLUMN_GAP: f32 = 64.0;
const COLUMN_WIDTH: f32 = (PAGE_WIDTH - COLUMN_GAP) * 0.5;
const HEADLINE: f32 = 224.0;
const HEADLINE_SIZE: f32 = 88.0;
const STANDFIRST: f32 = 286.0;
const STANDFIRST_SIZE: f32 = 32.0;
const STANDFIRST_LINE: f32 = 44.0;
const BYLINE: f32 = 388.0;
const BODY_RULE: f32 = 412.0;
const BODY_TOP: f32 = 428.0;
const BODY_SIZE: f32 = 25.0;
const BODY_LINE: f32 = 38.0;
/// first baseline below kBodyTop
const BODY_FIRST: f32 = 30.0;
/// lines per column
const BODY_LINES: i32 = 11;
const BODY_HEIGHT: f32 = BODY_LINE * BODY_LINES as f32 + 8.0;
/// One press scrolls a pair of columns (a leaf). Leaves are stacked two blank
/// lines apart, so text in motion shows where one ends and the next begins.
const LEAF_PITCH: f32 = BODY_LINE * (BODY_LINES + 2) as f32;
/// lines the drop cap spans
const DROP_LINES: i32 = 3;
const DROP_SIZE: f32 = 134.0;
const DROP_GAP: f32 = 14.0;
const FOOT_RULE: f32 = 880.0;
const FOOT_BASELINE: f32 = 930.0;
const FOCUS_OMEGA: f32 = 11.0;
const VIEW_OMEGA: f32 = 10.0;
/// "Reduce motion": springs become quick fades
const CALM_OMEGA: f32 = 40.0;
const WIPE_SECONDS: f32 = 0.42;
const CHANGE_SECONDS: f32 = 0.45;
const TURN_SECONDS: f32 = 0.55;
/// vertical travel of the right column
const SPREAD_SLIDE: f32 = 30.0;
/// horizontal travel of a page turn
const TURN_SLIDE: f32 = 150.0;
/// how far the list leaves
const LIST_TRAVEL: f32 = 420.0;
/// how far the reading page arrives from
const PAGE_TRAVEL: f32 = 360.0;
/// The weekly selection: catalogue indices, chosen for a varied run of colours.
static SELECTION: [i32; 8] = [1, 7, 16, 4, 21, 14, 8, 2];
static TECHNIQUES: [&str; 6] = [
    "A focus without a box: ink weight, a spring-grown accent bar and an eased underline wipe",
    "Strict baseline grid on a light paper backdrop, with one accent and hairline rules",
    "Shared-element transition: the cover travels from the list into the article's colour plate",
    "Typeset article: drop cap, text poured into column pairs once, grid-locked spring scroll",
    "Page turns that cross-slide the text while the plate colour eases (ui::SpringColor)",
    "Bookmark ribbon dropped with an underdamped spring (tween::Bounce) and the mark cue",
];
static TOUR: [TourStep; 13] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.35,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "bookmark",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: 0,
        nav: Direction::Down,
        capture: "article",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::JumpNext),
        nav: Direction::None,
        capture: "continued",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::None,
        capture: "page-turn",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: 0,
        nav: Direction::None,
        capture: "list-end",
        ..TourStep::DEFAULT
    },
];
/// The lines poured into columns, in reading order: two columns make a
/// leaf, and the leaves are stacked below each other for scrolling.
#[derive(Clone, Copy, Default)]
struct FeatureColumn {
    begin: i32,
    end: i32,
}

/// One entry of the selection, with every string the screen sets prepared
/// once: wrapping text allocates, so it is done at start-up, not per frame.
#[derive(Clone)]
struct Feature {
    /// catalogue index
    item: i32,
    numeral: String,
    drop_cap: String,
    /// fitted to the list's column
    title: String,
    /// fitted to the article's page
    headline: String,
    /// GENRE · STUDIO
    meta: String,
    /// GENRE · STUDIO · YEAR
    caption: String,
    /// FEATURE 01 · GENRE
    kicker: String,
    /// 41 HOURS PLAYED · 1 PLAYER
    facts: String,
    /// wrapped lines; an empty one separates paragraphs
    body: Vec<String>,
    /// lines indented beside the drop cap
    lead_lines: i32,
    columns: Vec<FeatureColumn>,
    leaves: i32,
}

impl Default for Feature {
    fn default() -> Self {
        Self {
            item: 0,
            numeral: String::from("01"),
            drop_cap: String::from("A"),
            title: String::new(),
            headline: String::new(),
            meta: String::new(),
            caption: String::new(),
            kicker: String::new(),
            facts: String::new(),
            body: Vec::new(),
            lead_lines: 0,
            columns: Vec::new(),
            leaves: 1,
        }
    }
}

/// The alpha and the travel (-1..1 of a distance) of one half of a cross-fade.
#[derive(Clone, Copy)]
struct Blend {
    alpha: f32,
    slide: f32,
}

impl Blend {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        alpha: 1.0,
        slide: 0.0,
    };
}

impl Default for Blend {
    fn default() -> Self {
        Self::DEFAULT
    }
}

fn count_words(line: &str) -> i32 {
    let mut words: i32 = 0;
    let mut inside = false;
    for c in line.bytes() {
        if c != b' ' && !inside {
            words += 1;
        }
        inside = c != b' ';
    }
    words
}

fn skip_words(text: &str, words: i32) -> &str {
    let mut at: usize = 0;
    for _ in 0..words {
        while at < text.len() && text.as_bytes()[at] == b' ' {
            at += 1;
        }
        while at < text.len() && text.as_bytes()[at] != b' ' {
            at += 1;
        }
    }
    while at < text.len() && text.as_bytes()[at] == b' ' {
        at += 1;
    }
    &text[at..]
}

fn lower(value: &str) -> String {
    value.to_ascii_lowercase()
}

fn mix_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

struct Editorial {
    context: Context,
    features: [Feature; FEATURES as usize],
    bookmarked: [bool; FEATURES as usize],
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running time for idle motion
    clock: f32,
    /// the focused row, and the article being read
    focus: i32,
    /// the feature that is fading out
    previous: i32,
    /// +1 toward later features: where content travels
    direction: f32,
    /// the last change was a page turn (sideways)
    turn: bool,
    /// the cross-fade between previous_ and focus_
    change: Timer,
    /// 0..1 focus light of each row
    lit: [Spring; FEATURES as usize],
    /// 0..1 underline progress
    wipe: [f32; FEATURES as usize],
    /// 0..1 bookmark drop
    ribbon: [Bounce; FEATURES as usize],
    /// the list
    scroll: Scroller,
    reading: bool,
    /// 0 the list, 1 the article
    view: Spring,
    /// pixels, always a whole number of lines at rest
    body_scroll: Spring,
    /// where the departing article was scrolled to
    leaving_scroll: f32,
    plate: [SpringColor; 2],
    nudge: Pulse,
    nudge_x: f32,
    nudge_y: f32,
}

impl Editorial {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            features: Default::default(),
            bookmarked: [false; 8],
            age: 0.0,
            clock: 0.0,
            focus: 0,
            previous: 0,
            direction: 1.0,
            turn: false,
            change: Timer::default(),
            lit: [Spring::DEFAULT; FEATURES as usize],
            wipe: [0.0; 8],
            ribbon: [Bounce::DEFAULT; FEATURES as usize],
            scroll: Scroller::default(),
            reading: false,
            view: Spring::default(),
            body_scroll: Spring::default(),
            leaving_scroll: 0.0,
            plate: [SpringColor::DEFAULT; 2],
            nudge: Pulse::default(),
            nudge_x: 0.0,
            nudge_y: 0.0,
        };
        for i in 0..FEATURES {
            this.build_feature(i);
        }
        this.wipe.fill(0.0);
        this.wipe[0] = 1.0;
        this.lit[0].snap(1.0);
        this.apply_plate(true);
        this
    }

    fn feature(&self, index: i32) -> &Feature {
        &self.features[index as usize]
    }

    fn item(&self, index: i32) -> &Item {
        self.context.catalog.at(self.feature(index).item as usize)
    }

    fn build_feature(&mut self, index: i32) {
        self.features[index as usize].item = SELECTION[index as usize];
        let it = self
            .context
            .catalog
            .at(self.features[index as usize].item as usize);
        self.features[index as usize].numeral = format!("{:02}", index + 1);
        let display = &self.context.fonts.display.font;
        self.features[index as usize].title =
            display.fit(it.title, TITLE_SIZE, COLUMN_RIGHT - TITLE_X - 80.0, 0.0);
        self.features[index as usize].headline =
            display.fit(it.title, HEADLINE_SIZE, PAGE_WIDTH - 80.0, 0.0);
        let genre = upper(it.genre);
        let studio = upper(it.studio);
        self.features[index as usize].meta = format!("{}  ·  {}", genre, studio);
        self.features[index as usize].caption =
            format!("{}  ·  {}", self.features[index as usize].meta, it.year);
        self.features[index as usize].kicker = format!(
            "{}{}  ·  {}",
            "FEATURE ", self.features[index as usize].numeral, genre
        );
        let text = if it.hours > 0 {
            format!(
                "{} HOURS PLAYED  ·  {}",
                it.hours,
                if it.players > 1 {
                    "MULTIPLAYER"
                } else {
                    "SOLO"
                }
            )
        } else {
            String::from("NOT STARTED")
        };
        self.features[index as usize].facts = text.clone();
        // The article. The first paragraph loses its first letter to the drop
        // cap and its first lines are wrapped narrower to make room for it;
        // the rest of the paragraph continues at the full measure.
        let font = &self.context.fonts.regular.font;
        let text = format!(
            "{} is the kind of game that explains itself slowly. The first hour asks very little: a short walk, a few simple tools and one clear goal on the horizon. By the second evening the same places feel different, because the game has quietly taught a new way of looking at them. Nothing is announced. The rules arrive as small surprises, and each one stays useful until the credits. It is a patient opening, and it earns the patience it asks for.",
            it.title
        );
        self.features[index as usize].drop_cap = text[..1].to_string();
        let lead = &text[1..];
        let indent = self.context.fonts.display.measure(
            &self.features[index as usize].drop_cap,
            DROP_SIZE,
            0.0,
        ) + DROP_GAP;
        let mut words: i32 = 0;
        for line in &font.wrap(lead, BODY_SIZE, COLUMN_WIDTH - indent) {
            if self.features[index as usize].lead_lines == DROP_LINES {
                break;
            }
            words += count_words(line);
            self.features[index as usize].body.push(line.clone());
            self.features[index as usize].lead_lines += 1;
        }
        let mut feature = core::mem::take(&mut self.features[index as usize]);
        self.append_paragraph(&mut feature, skip_words(lead, words), false);
        self.features[index as usize] = feature;
        let text = format!(
            "The team at {} has built everything around a steady rhythm. Sessions run about forty minutes and tend to end on a question rather than a cliffhanger. The sound is sparse and warm, the screen is rarely busy, and the controls would fit on a single page of a manual. Even the menus are quiet: one list, one sound, and nothing that blinks for attention. It is confident work that trusts the player to notice things without being told twice.",
            it.studio
        );
        let mut feature = core::mem::take(&mut self.features[index as usize]);
        self.append_paragraph(&mut feature, &text, true);
        self.features[index as usize] = feature;
        let text = format!(
            "Not every idea lands. A late chapter repeats one trick too often, and the map could say more about where you have already been. The ending arrives a little early, which is better than the alternative. These are small complaints about a generous game, and none of them survive the walk back to the title screen. If {} is a genre you usually skip, this is a good place to start. If it is one you love, {} will feel like a letter from a friend who knows you well.",
            &lower(it.genre),
            it.title
        );
        let mut feature = core::mem::take(&mut self.features[index as usize]);
        self.append_paragraph(&mut feature, &text, true);
        self.features[index as usize] = feature;
        // Pour the lines into columns. The text reads down the left column,
        // then down the right one, then continues on the next leaf: the
        // reader never has to scroll back up. A column never opens on a
        // blank line, and the last leaf is balanced.
        let count = self.features[index as usize].body.len() as i32;
        let mut at: i32 = 0;
        while at < count {
            if self.features[index as usize].body[at as usize].is_empty() {
                at += 1;
                continue;
            }
            let remaining = count - at;
            let mut take = BODY_LINES;
            if self.features[index as usize]
                .columns
                .len()
                .is_multiple_of(2)
                && remaining <= 2 * BODY_LINES
            {
                take = ((remaining + 1) / 2).max(
                    if self.features[index as usize].columns.is_empty() {
                        self.features[index as usize].lead_lines
                    } else {
                        1
                    },
                );
            }
            take = take.min(remaining).min(BODY_LINES);
            // Widows and orphans: a paragraph's last line does not start a
            // column alone, and its first line does not end one alone. The
            // column is left a line short instead.
            let blank = |line: i32| -> bool {
                line >= count || self.features[index as usize].body[line as usize].is_empty()
            };
            if take > 2 && !blank(at + take) && blank(at + take + 1) {
                take -= 1;
            }
            if take > 2 && !blank(at + take) && blank(at + take - 2) {
                take -= 2;
            }
            self.features[index as usize].columns.push(FeatureColumn {
                begin: at,
                end: at + take,
            });
            at += take;
        }
        self.features[index as usize].leaves =
            ((self.features[index as usize].columns.len() as i32 + 1) / 2).max(1);
    }

    fn append_paragraph(&self, f: &mut Feature, text: &str, spaced: bool) {
        if text.is_empty() {
            return;
        }
        if spaced {
            f.body.push(String::new());
        }
        for line in &mut self
            .context
            .fonts
            .regular
            .font
            .wrap(text, BODY_SIZE, COLUMN_WIDTH)
        {
            f.body.push(core::mem::take(line));
        }
    }

    fn max_scroll(&self, index: i32) -> f32 {
        (self.feature(index).leaves - 1) as f32 * LEAF_PITCH
    }

    /// The plate takes the colours of the cover that sits on it.
    fn apply_plate(&mut self, snap: bool) {
        let it = self.item(self.focus);
        let targets = [mix(it.mid, it.dark, 0.12), mix(it.dark, it.mid, 0.22)];
        for i in 0_i32..2 {
            if snap {
                self.plate[i as usize].snap(targets[i as usize]);
            } else {
                self.plate[i as usize].target(targets[i as usize]);
            }
        }
    }

    /// Moves to another feature. `turn` is a page turn inside the article
    /// (content crosses sideways); otherwise the list moved (it crosses
    /// vertically). Both use one timer, so the two views can never disagree
    /// about which feature is leaving.
    fn go_to(&mut self, next: i32, turn: bool) {
        self.previous = self.focus;
        self.direction = if next > self.focus { 1.0 } else { -1.0 };
        self.focus = next;
        self.turn = turn;
        self.wipe[next as usize] = 0.0;
        let calm = self.context.settings.get().reduced_motion;
        self.change.start(if calm {
            0.12
        } else if turn {
            TURN_SECONDS
        } else {
            CHANGE_SECONDS
        });
        self.leaving_scroll = self.body_scroll.value;
        self.body_scroll.snap(0.0);
        self.apply_plate(false);
    }

    fn refuse(&mut self, feedback: &mut Feedback, x: f32, y: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_x = x;
        self.nudge_y = y;
    }

    fn update_list(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let step = if input.nav == Direction::Down { 1 } else { -1 };
            let next = self.focus + step;
            if (0..FEATURES).contains(&next) {
                self.go_to(next, false);
                // Rows further down the page sound a little lower.
                feedback.play(
                    Cue::Focus,
                    1.08 - 0.02 * next as f32,
                    pan_for_x(TITLE_X),
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(feedback, 0.0, step as f32);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.reading = true;
            self.body_scroll.snap(0.0);
            feedback.play(Cue::Select, 1.0, 0.0, 1.0);
        }
    }

    fn update_article(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up || input.nav == Direction::Down {
            // The text moves one leaf (a whole number of lines), so it always
            // comes to rest on the baseline grid with both columns full.
            let step = if input.nav == Direction::Down {
                1.0
            } else {
                -1.0
            };
            let limit = self.max_scroll(self.focus);
            let wanted = (self.body_scroll.target + step * LEAF_PITCH)
                .max(0.0)
                .min(limit);
            if (wanted - self.body_scroll.target).abs() > 0.5 {
                self.body_scroll.target = wanted;
                // Further down the article sounds a little lower.
                feedback.play(
                    Cue::Slide,
                    1.05 - 0.1 * wanted / limit,
                    pan_for_x(PAGE_X + PAGE_WIDTH * 0.5),
                    1.0,
                );
            } else if !input.nav_repeat {
                self.refuse(feedback, 0.0, step);
            }
        }
        let earlier = input.is_pressed(Action::JumpPrev);
        if earlier || input.is_pressed(Action::JumpNext) {
            let step = if earlier { -1 } else { 1 };
            let next = self.focus + step;
            if (0..FEATURES).contains(&next) {
                self.go_to(next, true);
                // The page is heard leaving toward the side it turns to.
                feedback.play(Cue::Flip, 1.0, 0.4 * step as f32, 1.0);
            } else {
                self.refuse(feedback, step as f32, 0.0);
            }
        }
        if input.is_pressed(Action::Back) {
            self.reading = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn toggle_bookmark(&mut self, feedback: &mut Feedback) {
        let at = self.focus as usize;
        self.bookmarked[at] = !self.bookmarked[at];
        let pan = pan_for_x(if self.reading { RIGHT } else { COLUMN_RIGHT });
        feedback.play(
            if self.bookmarked[at] {
                Cue::Mark
            } else {
                Cue::Erase
            },
            1.0,
            pan,
            1.0,
        );
    }

    /// Distances collapse to zero under "Reduce motion": only the fades remain.
    fn travel(&self, distance: f32) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.0
        } else {
            distance
        }
    }

    /// The old content leaves quickly; the new one arrives a beat later.
    fn leaving(&self) -> Blend {
        if !self.change.running {
            return Blend {
                alpha: 0.0,
                slide: 0.0,
            };
        }
        let t = clamp01(self.change.progress() * 3.0);
        Blend {
            alpha: 1.0 - smoothstep(t),
            slide: -self.direction * cubic_in(t),
        }
    }

    fn arriving(&self) -> Blend {
        if !self.change.running {
            return Blend {
                alpha: 1.0,
                slide: 0.0,
            };
        }
        // The fade finishes before the slide does, so the last part of the
        // travel is seen at full strength: the content visibly settles.
        let t = clamp01((self.change.progress() - 0.25) / 0.75);
        Blend {
            alpha: smoothstep(t * 1.6),
            slide: self.direction * (1.0 - cubic_out(t)),
        }
    }

    /// A refusal pushes the content a few pixels the way the player pressed
    /// and lets it come back: out and home again as the pulse decays.
    fn bump(&self, amplitude: f32) -> f32 {
        (self.nudge.value * PI).sin() * self.travel(amplitude)
    }

    fn view(&self) -> f32 {
        clamp01(self.view.value)
    }

    fn caps(
        &self,
        list: &DrawList,
        value: &str,
        x: f32,
        baseline: f32,
        color: Color,
        align: Align,
        size: f32,
    ) {
        text(
            list,
            &self.context.fonts.semibold,
            value,
            x,
            baseline,
            size,
            color,
            align,
            CAPS_TRACKING,
        );
    }

    fn rule(list: &DrawList, x: f32, y: f32, width: f32, color: Color, thickness: f32) {
        if width > 0.0 {
            list.rounded_rect(Rect::new(x, y, width, thickness), 0.0, color);
        }
    }

    /// Five stars with a fractional fill: the faint row is drawn whole and
    /// the accent row is clipped to the rating.
    fn stars(list: &DrawList, x: f32, cy: f32, rating: f32, on: Color, off: Color) {
        const RADIUS: f32 = 9.0;
        const STEP: f32 = 24.0;
        for i in 0_i32..5 {
            list.star(x + RADIUS + i as f32 * STEP, cy, RADIUS, off, 0.0);
        }
        let whole = rating.floor();
        let filled = whole * STEP + (rating - whole) * RADIUS * 2.0;
        list.push_clip(Rect::new(x, cy - RADIUS - 2.0, filled, RADIUS * 2.0 + 4.0));
        for i in 0_i32..5 {
            list.star(x + RADIUS + i as f32 * STEP, cy, RADIUS, on, 0.0);
        }
        list.pop_clip();
    }

    /// A bookmark hanging from a rule. `drop` is the spring's value: it grows
    /// past 1 and settles, which is the whole animation.
    fn ribbon(list: &DrawList, x: f32, y: f32, let_go: f32, color: Color) {
        let height = RIBBON_HEIGHT * let_go.max(0.0);
        if height < 1.0 {
            return;
        }
        let notch = RIBBON_NOTCH.min(height * 0.5);
        let xy = [
            x,
            y,
            x + RIBBON_WIDTH,
            y,
            x + RIBBON_WIDTH,
            y + height,
            x + RIBBON_WIDTH * 0.5,
            y + height - notch,
            x,
            y + height,
        ];
        list.polygon(&xy, 5, color);
        // Polygon edges are not anti-aliased; the two slanted ones are
        // stroked with a thin line (which is) to hide the steps.
        list.line(xy[4] - 1.0, xy[5] - 1.0, xy[6], xy[7], 1.5, color);
        list.line(xy[8] + 1.0, xy[9] - 1.0, xy[6], xy[7], 1.5, color);
    }

    fn draw_list_screen(&self, list: &DrawList) {
        let t = self.view();
        if t >= 0.996 {
            return;
        }
        // Leaving for the article: the whole spread slides left and fades.
        list.push_opacity(1.0 - smoothstep(t * 1.9));
        list.push_transform(1.0, 0.0, 0.0, -self.travel(LIST_TRAVEL) * t, 0.0);
        self.draw_masthead(list);
        self.draw_rows(list);
        let in_ = stagger(self.age, 6, 0.06, 0.7);
        list.push_opacity(in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, self.travel(24.0) * (1.0 - in_));
        self.draw_spread(list, self.previous, self.leaving());
        self.draw_spread(list, self.focus, self.arriving());
        list.pop_transform();
        list.pop_opacity();
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_masthead(&self, list: &DrawList) {
        // The heavy rule draws itself across the page, then the type appears.
        let drawn = quint_out(clamp01(self.age / 0.8));
        Self::rule(list, MARGIN, HEAVY_RULE, (RIGHT - MARGIN) * drawn, INK, 4.0);
        let in_ = stagger(self.age, 1, 0.06, 0.6);
        list.push_opacity(in_);
        self.caps(
            list,
            "ISSUE 14  ·  THE WEEKLY SELECTION",
            MARGIN,
            HEAD_BASELINE,
            INK,
            Align::Left,
            17.0,
        );
        // The folio counts with the focus; the two numbers cross-fade.
        let out = self.leaving();
        if out.alpha > 0.01 {
            let text = format!("{} / {:02}", self.feature(self.previous).numeral, FEATURES);
            self.caps(
                list,
                &text,
                RIGHT,
                HEAD_BASELINE,
                INK.with_alpha(QUIET_ALPHA * out.alpha),
                Align::Right,
                17.0,
            );
        }
        let text = format!("{} / {:02}", self.feature(self.focus).numeral, FEATURES);
        self.caps(
            list,
            &text,
            RIGHT,
            HEAD_BASELINE,
            INK.with_alpha(QUIET_ALPHA * self.arriving().alpha),
            Align::Right,
            17.0,
        );
        list.pop_opacity();
    }

    fn draw_rows(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let offset = self.scroll.offset();
        let bottom = HEAD_RULE + LIST_HEIGHT;
        let idle = if self.context.settings.get().reduced_motion {
            0.0
        } else {
            0.18 * breathe(self.clock, 3.2)
        };
        list.push_clip(Rect::new(
            0.0,
            HEAD_RULE,
            COLUMN_RIGHT + 24.0,
            LIST_HEIGHT + 1.0,
        ));
        for i in 0..FEATURES {
            let at = i as usize;
            let top = HEAD_RULE + i as f32 * ROW_PITCH - offset;
            if top + ROW_PITCH <= HEAD_RULE || top >= bottom {
                continue;
            }
            // Rows crossing the edge of the list fade instead of being cut.
            let inside = (top + ROW_PITCH - HEAD_RULE).min(bottom - top) / ROW_PITCH;
            let in_ = stagger(self.age, 2 + i, 0.06, 0.6);
            let lit = clamp01(self.lit[at].value);
            let ink = lerp(REST_ALPHA, 1.0, lit);
            let y = top
                + self.travel(18.0) * (1.0 - in_)
                + (if i == self.focus {
                    self.nudge_y * self.bump(10.0)
                } else {
                    0.0
                });
            let shift = FOCUS_SHIFT * lit;
            let f = self.feature(i);
            list.push_opacity(in_ * smoothstep(inside));
            Self::rule(
                list,
                MARGIN,
                top,
                COLUMN_RIGHT - MARGIN,
                INK.with_alpha(RULE_ALPHA),
                1.0,
            );
            // The accent bar grows out of the margin; the row steps aside.
            // It is the one thing on the page that is alive: it breathes.
            if lit > 0.01 {
                list.rounded_rect(
                    Rect::new(
                        MARGIN,
                        y + ROW_CAP_TOP,
                        BAR_WIDTH * lit,
                        ROW_BASE - ROW_CAP_TOP,
                    ),
                    0.0,
                    ACCENT.with_alpha(1.0 - idle),
                );
            }
            text(
                list,
                &fonts.display,
                &f.numeral,
                MARGIN - 4.0 + shift,
                y + ROW_BASE,
                NUMERAL_SIZE,
                INK.with_alpha(ink),
                Align::Left,
                0.0,
            );
            let width = text(
                list,
                &fonts.display,
                &f.title,
                TITLE_X + shift,
                y + ROW_TITLE,
                TITLE_SIZE,
                INK.with_alpha(ink),
                Align::Left,
                0.0,
            );
            // The underline wipes in from the left on the focused row and
            // fades with the row's light when the focus moves on.
            let wipe = cubic_in_out(self.wipe[at]);
            Self::rule(
                list,
                TITLE_X + shift,
                y + ROW_UNDERLINE,
                width * wipe,
                ACCENT.with_alpha(lit),
                2.0,
            );
            self.caps(
                list,
                &f.meta,
                TITLE_X + shift,
                y + ROW_BASE,
                INK.with_alpha(lerp(REST_ALPHA, QUIET_ALPHA, lit)),
                Align::Left,
                CAPS_SIZE,
            );
            Self::ribbon(
                list,
                COLUMN_RIGHT - RIBBON_WIDTH - 12.0,
                top,
                self.ribbon[at].value,
                ACCENT.with_alpha(lerp(0.6, 1.0, lit)),
            );
            list.pop_opacity();
        }
        list.pop_clip();
        // The closing rule, and where the list continues: two notes on the
        // hint row's line that fade with the scroll position.
        let in_ = stagger(self.age, 8, 0.06, 0.6);
        let limit = ROW_PITCH * (FEATURES - VISIBLE_ROWS) as f32;
        list.push_opacity(in_);
        Self::rule(
            list,
            MARGIN,
            bottom,
            COLUMN_RIGHT - MARGIN,
            INK.with_alpha(RULE_ALPHA),
            1.0,
        );
        self.caps(
            list,
            "CONTINUES  ↓",
            MARGIN,
            FOOTNOTE,
            INK.with_alpha(QUIET_ALPHA * clamp01((limit - offset) / ROW_PITCH)),
            Align::Left,
            CAPS_SIZE,
        );
        self.caps(
            list,
            "↑  EARLIER",
            COLUMN_RIGHT,
            FOOTNOTE,
            INK.with_alpha(QUIET_ALPHA * clamp01(offset / ROW_PITCH)),
            Align::Right,
            CAPS_SIZE,
        );
        list.pop_opacity();
    }

    /// The right column's type for one feature, at a cross-fade position.
    fn draw_spread(&self, list: &DrawList, index: i32, blend: Blend) {
        if blend.alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let f = self.feature(index);
        let it = self.item(index);
        let dy = if self.turn {
            0.0
        } else {
            blend.slide * self.travel(SPREAD_SLIDE)
        };
        let below = COVER_LIST.y + COVER_LIST.h;
        list.push_opacity(blend.alpha);
        // The faint numeral: a graphic element half hidden by the cover, its
        // top on the cover's top edge. It travels further than the text.
        text(
            list,
            &fonts.display,
            &f.numeral,
            RIGHT + 14.0,
            COVER_LIST.y + GHOST_SIZE * FIGURE_HEIGHT + dy * 2.5,
            GHOST_SIZE,
            INK.with_alpha(0.07),
            Align::Right,
            0.0,
        );
        self.caps(
            list,
            &f.caption,
            SPREAD_X,
            below + 40.0 + dy,
            INK.with_alpha(QUIET_ALPHA),
            Align::Left,
            CAPS_SIZE,
        );
        Self::stars(
            list,
            SPREAD_X,
            below + 70.0 + dy,
            it.rating,
            ACCENT,
            INK.with_alpha(0.16),
        );
        let words = format!("{:.1}", it.rating);
        let x = SPREAD_X + 132.0;
        let w = text(
            list,
            &fonts.semibold,
            &words,
            x,
            below + 77.0 + dy,
            20.0,
            INK,
            Align::Left,
            0.0,
        );
        self.caps(
            list,
            &f.facts,
            x + w + 20.0,
            below + 76.0 + dy,
            INK.with_alpha(QUIET_ALPHA),
            Align::Left,
            CAPS_SIZE,
        );
        // The pull quote lands last and from a little further away.
        Self::rule(list, SPREAD_X, below + 112.0 + dy * 1.5, 56.0, ACCENT, 4.0);
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            SPREAD_X,
            below + 172.0 + dy * 1.5,
            QUOTE_SIZE,
            RIGHT - SPREAD_X,
            QUOTE_LINE,
            INK,
            3,
            Align::Left,
        );
        list.pop_opacity();
    }

    /// One cover, drawn once, on top of both views: its rectangle is blended
    /// between its place in the list and its place on the plate, so opening
    /// an article moves the picture instead of replacing it.
    fn draw_cover(&self, list: &DrawList) {
        let in_ = stagger(self.age, 4, 0.06, 0.7);
        let mut rect = mix_rect(COVER_LIST, COVER_ARTICLE, self.view());
        rect.y += self.travel(24.0) * (1.0 - in_);
        list.push_opacity(in_);
        // The only shadow on the screen: wide, soft and faint.
        list.shadow(
            Rect::new(rect.x + 8.0, rect.y + 26.0, rect.w - 16.0, rect.h - 8.0),
            8.0,
            48.0,
            Color::rgb(0x2a2014, 0.26),
        );
        // The old cover stays opaque underneath while the new one fades in
        // over it: paper never shows through in the middle of the change.
        // The new one also slides, but inside the frame: the picture changes,
        // the frame does not move.
        if self.change.running {
            let t = self.change.progress();
            let slide = self.direction
                * (1.0 - quint_out(t))
                * self.travel(if self.turn { 72.0 } else { 40.0 });
            list.image(self.item(self.previous).cover, rect, CANVAS_UV, WHITE, 4.0);
            list.push_clip(rect);
            list.image(
                self.item(self.focus).cover,
                Rect::new(
                    rect.x + (if self.turn { slide } else { 0.0 }),
                    rect.y + (if self.turn { 0.0 } else { slide }),
                    rect.w,
                    rect.h,
                ),
                CANVAS_UV,
                WHITE.with_alpha(smoothstep(t * 1.5)),
                4.0,
            );
            list.pop_clip();
        } else {
            list.image(self.item(self.focus).cover, rect, CANVAS_UV, WHITE, 4.0);
        }
        list.bordered_rect(
            rect,
            4.0,
            Color::rgb(0x000000, 0.0),
            1.0,
            INK.with_alpha(0.12),
        );
        list.pop_opacity();
    }

    fn draw_article_screen(&self, list: &DrawList) {
        let t = self.view();
        if t <= 0.004 {
            return;
        }
        // The plate wipes in from the screen edge, over the departing list.
        let width = PLATE_WIDTH * t;
        list.gradient_rect(
            Rect::new(0.0, 0.0, width, VIRTUAL_HEIGHT),
            0.0,
            self.plate[0].value(1.0),
            self.plate[1].value(1.0),
        );
        list.push_clip(Rect::new(0.0, 0.0, width, VIRTUAL_HEIGHT));
        self.draw_plate_type(list, self.previous, self.leaving().alpha * t);
        self.draw_plate_type(list, self.focus, self.arriving().alpha * t);
        list.pop_clip();
        // The reading page arrives from the right, a beat behind the plate.
        list.push_opacity(smoothstep((t - 0.4) / 0.6));
        list.push_transform(1.0, 0.0, 0.0, self.travel(PAGE_TRAVEL) * (1.0 - t), 0.0);
        Self::rule(
            list,
            PAGE_X,
            HEAD_RULE,
            PAGE_WIDTH,
            INK.with_alpha(RULE_ALPHA),
            1.0,
        );
        Self::rule(
            list,
            PAGE_X,
            BODY_RULE,
            PAGE_WIDTH,
            INK.with_alpha(RULE_ALPHA),
            1.0,
        );
        Self::rule(
            list,
            PAGE_X,
            FOOT_RULE,
            PAGE_WIDTH,
            INK.with_alpha(RULE_ALPHA),
            1.0,
        );
        if self.change.running {
            self.draw_page(list, self.previous, self.leaving(), self.leaving_scroll);
        }
        self.draw_page(list, self.focus, self.arriving(), self.body_scroll.value);
        list.pop_transform();
        list.pop_opacity();
    }

    /// What is printed on the colour plate under the cover.
    fn draw_plate_type(&self, list: &DrawList, index: i32, alpha: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let f = self.feature(index);
        let it = self.item(index);
        let left = COVER_ARTICLE.x;
        let right = COVER_ARTICLE.x + COVER_ARTICLE.w;
        let below = COVER_ARTICLE.y + COVER_ARTICLE.h;
        list.push_opacity(alpha);
        self.caps(
            list,
            &f.caption,
            left,
            below + 44.0,
            PLATE_INK.with_alpha(0.8),
            Align::Left,
            15.0,
        );
        // A three-line fact table, ruled like a contents page.
        let labels = ["RATING", "PLAYED", "PLAYERS"];
        for i in 0_i32..3 {
            let y = below + 76.0 + i as f32 * 52.0;
            Self::rule(list, left, y, right - left, PLATE_INK.with_alpha(0.22), 1.0);
            self.caps(
                list,
                labels[i as usize],
                left,
                y + 34.0,
                PLATE_INK.with_alpha(0.65),
                Align::Left,
                15.0,
            );
            let words = if i == 0 {
                format!("{:.1} / 5", it.rating)
            } else if i == 1 {
                format!("{} hours", it.hours)
            } else if it.players > 1 {
                format!("1–{}", it.players)
            } else {
                String::from("1")
            };
            text(
                list,
                &fonts.semibold,
                &words,
                right,
                y + 35.0,
                24.0,
                PLATE_INK,
                Align::Right,
                0.0,
            );
        }
        Self::rule(
            list,
            left,
            below + 76.0 + 156.0,
            right - left,
            PLATE_INK.with_alpha(0.22),
            1.0,
        );
        // The feature's number stands on the bottom of the safe area.
        text(
            list,
            &fonts.display,
            &f.numeral,
            left - 8.0,
            SAFE_BOTTOM,
            PLATE_NUMERAL_SIZE,
            PLATE_INK.with_alpha(0.2),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// One article's type at a cross-slide position.
    fn draw_page(&self, list: &DrawList, index: i32, blend: Blend, scroll: f32) {
        if blend.alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let f = self.feature(index);
        let it = self.item(index);
        let current = index == self.focus;
        let x = PAGE_X
            + (if self.turn {
                blend.slide * self.travel(TURN_SLIDE)
            } else {
                0.0
            })
            + (if current {
                self.nudge_x * self.bump(14.0)
            } else {
                0.0
            });
        list.push_opacity(blend.alpha);
        // Running head: kicker on the left, folio on the right.
        self.caps(list, &f.kicker, x, HEAD_BASELINE, ACCENT, Align::Left, 17.0);
        let words = format!("{} / {:02}", &f.numeral, FEATURES);
        self.caps(
            list,
            &words,
            x + PAGE_WIDTH,
            HEAD_BASELINE,
            INK.with_alpha(QUIET_ALPHA),
            Align::Right,
            17.0,
        );
        Self::ribbon(
            list,
            x + PAGE_WIDTH - RIBBON_WIDTH,
            HEAD_RULE,
            self.ribbon[index as usize].value,
            ACCENT,
        );
        text(
            list,
            &fonts.display,
            &f.headline,
            x - 5.0,
            HEADLINE,
            HEADLINE_SIZE,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            it.blurb,
            x,
            STANDFIRST,
            STANDFIRST_SIZE,
            700.0,
            STANDFIRST_LINE,
            INK.with_alpha(0.8),
            2,
            Align::Left,
        );
        let words = format!("WORDS  THE WEEKLY DESK  ·  {}", it.year);
        self.caps(
            list,
            &words,
            x,
            BYLINE,
            INK.with_alpha(QUIET_ALPHA),
            Align::Left,
            15.0,
        );
        self.draw_body(
            list,
            f,
            x,
            if current {
                scroll + self.nudge_y * self.bump(10.0)
            } else {
                scroll
            },
        );
        // The foot rule is also the scroll bar: an accent run that shows
        // which part of the columns is on the page.
        let limit = self.max_scroll(index);
        if limit > 0.0 {
            let shown = 1.0 / f.leaves as f32;
            let at = clamp01(scroll / limit) * (1.0 - shown);
            Self::rule(
                list,
                x + PAGE_WIDTH * at,
                FOOT_RULE - 1.0,
                PAGE_WIDTH * shown,
                ACCENT,
                3.0,
            );
        }
        if index + 1 < FEATURES {
            self.caps(
                list,
                "NEXT FEATURE",
                x,
                FOOT_BASELINE,
                ACCENT,
                Align::Left,
                CAPS_SIZE,
            );
            text(
                list,
                &fonts.display,
                self.item(index + 1).title,
                x + 196.0,
                FOOT_BASELINE + 2.0,
                30.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                &fonts.display,
                &self.feature(index + 1).numeral,
                x + PAGE_WIDTH,
                FOOT_BASELINE + 2.0,
                30.0,
                INK.with_alpha(REST_ALPHA),
                Align::Right,
                0.0,
            );
        } else {
            self.caps(
                list,
                "END OF ISSUE 14",
                x,
                FOOT_BASELINE,
                ACCENT,
                Align::Left,
                CAPS_SIZE,
            );
            text(
                list,
                &fonts.display,
                "Back to the selection",
                x + 228.0,
                FOOT_BASELINE + 2.0,
                30.0,
                INK,
                Align::Left,
                0.0,
            );
        }
        list.pop_opacity();
    }

    /// Two columns of body text behind one clip rectangle. Lines near the
    /// edges fade, so a scroll never shows a line cut in half.
    fn draw_body(&self, list: &DrawList, f: &Feature, x: f32, scroll: f32) {
        let fonts = &self.context.fonts;
        let first = BODY_TOP + BODY_FIRST;
        let last = first + BODY_LINE * (BODY_LINES - 1) as f32;
        let fade = |baseline: f32| -> f32 {
            clamp01((baseline - BODY_TOP) / BODY_FIRST)
                * clamp01((last + BODY_LINE - baseline) / BODY_LINE)
        };
        let indent = fonts.display.measure(&f.drop_cap, DROP_SIZE, 0.0) + DROP_GAP;
        list.push_clip(Rect::new(
            x - 12.0,
            BODY_TOP,
            PAGE_WIDTH + 24.0,
            BODY_HEIGHT,
        ));
        let columns = f.columns.len() as i32;
        for c in 0..columns {
            let column = f.columns[c as usize];
            let cx = x + (c % 2) as f32 * (COLUMN_WIDTH + COLUMN_GAP);
            let top = first + (c / 2) as f32 * LEAF_PITCH - scroll;
            for i in column.begin..column.end {
                let line = &f.body[i as usize];
                let baseline = top + (i - column.begin) as f32 * BODY_LINE;
                let alpha = fade(baseline);
                if line.is_empty() || alpha <= 0.01 {
                    continue;
                }
                let lx = cx + (if i < f.lead_lines { indent } else { 0.0 });
                let width = text(
                    list,
                    &fonts.regular,
                    line,
                    lx,
                    baseline,
                    BODY_SIZE,
                    INK.with_alpha(0.88 * alpha),
                    Align::Left,
                    0.0,
                );
                // The end mark: a small accent square after the last word.
                if c + 1 == columns && i + 1 == column.end {
                    list.rounded_rect(
                        Rect::new(lx + width + 12.0, baseline - 13.0, 12.0, 12.0),
                        0.0,
                        ACCENT.with_alpha(alpha),
                    );
                }
            }
        }
        // The drop cap stands on the third baseline and reaches the top of
        // the first line's capitals.
        let cap = first + BODY_LINE * (DROP_LINES - 1) as f32 - scroll;
        text(
            list,
            &fonts.display,
            &f.drop_cap,
            x - 6.0,
            cap,
            DROP_SIZE,
            ACCENT.with_alpha(fade(first - scroll)),
            Align::Left,
            0.0,
        );
        list.pop_clip();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::light();
        let swapped = self.context.settings.get().swap_confirm;
        let confirm = if swapped {
            Button::Circle
        } else {
            Button::Cross
        };
        let back = if swapped {
            Button::Cross
        } else {
            Button::Circle
        };
        let marked = self.bookmarked[self.focus as usize];
        let bookmark = if marked {
            "Remove bookmark"
        } else {
            "Bookmark"
        };
        // The two rows cross-fade as the view changes.
        let t = self.view();
        let browsing = stagger(self.age, 10, 0.06, 0.6) * (1.0 - smoothstep(t * 2.0));
        if browsing > 0.01 {
            list.push_opacity(browsing);
            let hints = [
                Hint {
                    button: confirm,
                    label: "Read",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: bookmark,
                    ..Hint::default()
                },
            ];
            draw_hints(
                list,
                fonts,
                &style,
                &hints,
                2,
                RIGHT,
                true,
                HintLayout::default(),
            );
            list.pop_opacity();
        }
        let reading = smoothstep(t * 2.0 - 1.0);
        if reading > 0.01 {
            list.push_opacity(reading);
            let hints = [
                Hint {
                    button: Button::L2,
                    label: "Turn page",
                    second: Button::R2,
                },
                Hint {
                    button: Button::Dpad,
                    label: "Scroll",
                    ..Hint::default()
                },
                Hint {
                    button: Button::Triangle,
                    label: bookmark,
                    ..Hint::default()
                },
                Hint {
                    button: back,
                    label: "Back",
                    ..Hint::default()
                },
            ];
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
        }
    }
}

impl Concept for Editorial {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "editorial",
            name: "Editorial",
            tagline: "A magazine's weekly selection: big type on paper, and an article behind every row",
            source: "src/concepts/editorial.rs",
            sounds: SoundSet::Paper,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        // Coming back shows the list assembling again, on the same feature.
        self.age = 0.0;
        self.reading = false;
        self.view.snap(0.0);
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        if self.reading {
            self.update_article(input, feedback);
        } else {
            self.update_list(input, feedback);
        }
        if input.is_pressed(Action::North) {
            self.toggle_bookmark(feedback);
        }
        // ---- animation state ----
        let calm = self.context.settings.get().reduced_motion;
        for i in 0..FEATURES {
            let at = i as usize;
            self.lit[at].target = if i == self.focus { 1.0 } else { 0.0 };
            self.lit[at].update(dt, if calm { CALM_OMEGA } else { FOCUS_OMEGA });
            self.ribbon[at].target = if self.bookmarked[at] { 1.0 } else { 0.0 };
            // Underdamped on the way down so the ribbon overshoots and settles.
            self.ribbon[at].update(
                dt,
                if calm { 30.0 } else { 15.0 },
                if calm { 1.0 } else { 0.45 },
            );
        }

        self.wipe[self.focus as usize] = if calm {
            1.0
        } else {
            (self.wipe[self.focus as usize] + dt / WIPE_SECONDS).min(1.0)
        };
        let start = self.focus as f32 * ROW_PITCH;
        self.scroll.reveal(
            start,
            start + ROW_PITCH,
            LIST_HEIGHT,
            0.0,
            ROW_PITCH * FEATURES as f32,
        );
        self.scroll
            .update(dt, if calm { CALM_OMEGA } else { VIEW_OMEGA });
        self.change.update(dt);
        self.view.target = if self.reading { 1.0 } else { 0.0 };
        self.view
            .update(dt, if calm { CALM_OMEGA } else { VIEW_OMEGA });
        self.body_scroll
            .update(dt, if calm { CALM_OMEGA } else { 12.0 });
        self.nudge.update(dt, 7.0);
        for colour in &mut self.plate {
            colour.update(dt, 6.0);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Paper;
        frame.backdrop.colors[0] = PAPER_TOP;
        frame.backdrop.colors[1] = PAPER_BOTTOM;
        frame.backdrop.colors[2] = PAPER_LIGHT;
        frame.backdrop.time = 0.0; // paper does not move
        let list = &frame.scene;
        self.draw_list_screen(list);
        self.draw_article_screen(list);
        self.draw_cover(list);
        self.draw_hints(list);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_editorial(context: &Context) -> Box<dyn Concept> {
    Box::new(Editorial::new(context))
}
