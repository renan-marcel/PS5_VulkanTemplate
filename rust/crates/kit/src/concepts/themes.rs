// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Theme Lab": one screen, thirty design languages.
//!
//! The same working screen (buttons, tabs, chips, switches, check boxes, radio
//! buttons, a slider, a text field, a progress bar, a card, a list and a
//! dialog) drawn by ui::Painter in every built-in ui::Theme. L2 and R2 restyle
//! it live. Nothing in this file knows how any theme looks: it lays out
//! rectangles, keeps the widgets' values and eases them; the theme's tokens do
//! the rest. That separation is the point of the design, and what makes it
//! feel finished is that the *motion and the sound* change with the theme too:
//!
//!   - every animated value uses the theme's own speed and damping, so Candy
//!     bounces, Classic and Pixel snap, Clay glides;
//!   - cues play in the theme's sound set;
//!   - switching theme cross-fades the widgets through the page colour, so
//!     two unrelated looks never sit half-drawn on top of each other.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, CueEvent, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Bounce, Spring, Timer, clamp01, cubic_out, smoothstep};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints};
use crate::ui::motion::{Pulse, pan_for_x, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme, themes};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

const PRIMARY: i32 = 0;
const SECONDARY: i32 = 1;
const GHOST: i32 = 2;
const TABS: i32 = 3;
const CHIP0: i32 = 4;
const CHIP1: i32 = 5;
const TOGGLE0: i32 = 6;
const TOGGLE1: i32 = 7;
const CHECK0: i32 = 8;
const CHECK1: i32 = 9;
const RADIO0: i32 = 10;
const RADIO1: i32 = 11;
const RADIO2: i32 = 12;
const SLIDER: i32 = 13;
const FIELD: i32 = 14;
const ROW0: i32 = 15;
const ROW1: i32 = 16;
const ROW2: i32 = 17;
const DIALOG: i32 = 18;
const ITEM_COUNT: i32 = 19;
/// The focus rectangle of every item. Layout is data: the navigation below
/// and the drawing both read it from here.
static RECTS: [Rect; 19] = [
    Rect::new(136.0, 332.0, 236.0, 64.0),
    Rect::new(396.0, 332.0, 214.0, 64.0),
    Rect::new(634.0, 332.0, 150.0, 64.0),
    Rect::new(136.0, 432.0, 540.0, 58.0),
    Rect::new(716.0, 439.0, 128.0, 44.0),
    Rect::new(858.0, 439.0, 128.0, 44.0),
    Rect::new(508.0, 524.0, 88.0, 46.0),
    Rect::new(1048.0, 524.0, 88.0, 46.0),
    Rect::new(136.0, 604.0, 40.0, 40.0),
    Rect::new(366.0, 604.0, 40.0, 40.0),
    Rect::new(656.0, 604.0, 40.0, 40.0),
    Rect::new(800.0, 604.0, 40.0, 40.0),
    Rect::new(966.0, 604.0, 40.0, 40.0),
    Rect::new(300.0, 680.0, 720.0, 44.0),
    Rect::new(136.0, 762.0, 470.0, 64.0),
    Rect::new(1256.0, 668.0, 528.0, 56.0),
    Rect::new(1256.0, 728.0, 528.0, 56.0),
    Rect::new(1256.0, 788.0, 528.0, 56.0),
    Rect::new(1256.0, 866.0, 528.0, 62.0),
];
/// The left panel is navigated as rows; the right panel is one column.
#[derive(Clone, Copy, Default)]
struct Row {
    first: i32,
    count: i32,
    /// left edge used to keep a column while moving up and down
    x: [f32; 5],
}

static ROWS: [Row; 6] = [
    Row {
        first: PRIMARY,
        count: 3,
        x: [136.0, 396.0, 634.0, 0.0, 0.0],
    },
    Row {
        first: TABS,
        count: 3,
        x: [136.0, 716.0, 858.0, 0.0, 0.0],
    },
    Row {
        first: TOGGLE0,
        count: 2,
        x: [136.0, 636.0, 0.0, 0.0, 0.0],
    },
    Row {
        first: CHECK0,
        count: 5,
        x: [136.0, 366.0, 656.0, 800.0, 966.0],
    },
    Row {
        first: SLIDER,
        count: 1,
        x: [136.0, 0.0, 0.0, 0.0, 0.0],
    },
    Row {
        first: FIELD,
        count: 1,
        x: [136.0, 0.0, 0.0, 0.0, 0.0],
    },
];
const ROW_COUNT: i32 = ROWS.len() as i32;
const COLUMN_FIRST: i32 = ROW0;
const COLUMN_COUNT: i32 = 4;
static TAB_LABELS: [&str; 3] = ["Overview", "Stats", "Friends"];
const DEMO_NAME: &str = "PLAYER ONE";
const SLIDER_STEPS: i32 = 10;
static TECHNIQUES: [&str; 6] = [
    "ui::Theme: thirty design languages as plain data (colour, shape, depth, type, motion, sound)",
    "ui::Painter: one widget set drawn in any theme; surfaces built eleven different ways",
    "Looks modelled on well-known web frameworks, measured from their own component pages",
    "Motion and sound belong to the theme: speed, bounce and sound set change with it",
    "Row and column focus navigation that keeps your column across rows of different widgets",
    "A bitmap face drawn from rectangles and hand-drawn strokes, for looks a font cannot give",
];
fn row_of(item: i32) -> i32 {
    for r in 0..ROW_COUNT {
        if item >= ROWS[r as usize].first && item < ROWS[r as usize].first + ROWS[r as usize].count
        {
            return r;
        }
    }
    -1 // the right column
}

struct Themes {
    context: Context,
    tour: Vec<TourStep>,
    age: f32,
    clock: f32,
    theme: i32,
    previous_theme: i32,
    switch: Timer,
    focus: i32,
    focus_amount: [Spring; ITEM_COUNT as usize],
    /// on/off and selection amounts
    value: [Bounce; ITEM_COUNT as usize],
    press: [Pulse; ITEM_COUNT as usize],
    tab: i32,
    tab_value: Bounce,
    slider: i32,
    slider_value: Bounce,
    typed: i32,
    progress: f32,
    refuse: Pulse,
    dialog: bool,
    dialog_focus: i32,
    dialog_show: Spring,
    dialog_focus_value: Spring,
}

impl Themes {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            tour: Vec::new(),
            age: 0.0,
            clock: 0.0,
            theme: 0,
            previous_theme: 0,
            switch: Timer::default(),
            focus: 0,
            focus_amount: [Spring::DEFAULT; ITEM_COUNT as usize],
            value: [Bounce::DEFAULT; ITEM_COUNT as usize],
            press: [Pulse::DEFAULT; ITEM_COUNT as usize],
            tab: 0,
            tab_value: Bounce::default(),
            slider: 6,
            slider_value: Bounce::default(),
            typed: 6,
            progress: 0.0,
            refuse: Pulse::default(),
            dialog: false,
            dialog_focus: 0,
            dialog_show: Spring::default(),
            dialog_focus_value: Spring::default(),
        };
        // A screen that looks used: some things on, a value part-way.
        this.value[TOGGLE0 as usize].snap(1.0);
        this.value[CHECK0 as usize].snap(1.0);
        this.value[CHIP0 as usize].snap(1.0);
        this.value[RADIO1 as usize].snap(1.0);
        this.value[ROW1 as usize].snap(1.0);
        this.slider = 6;
        this.slider_value.snap(0.6);
        this.focus_amount[0].snap(1.0);
        this.build_tour();
        this
    }

    /// The tour visits every theme: switch, use a few widgets, take its
    /// picture. In reel mode the frames between two pictures become that
    /// theme's clip.
    fn build_tour(&mut self) {
        let themes_ = themes();
        let use_ = action_bit(Action::Confirm);
        let next = action_bit(Action::JumpNext);
        for theme in themes_ {
            self.tour.push(TourStep {
                wait: 0.55,
                press: use_,
                ..TourStep::default()
            }); // press the primary button
            self.tour.push(TourStep {
                wait: 0.3,
                press: 0,
                nav: Direction::Down,
                ..TourStep::default()
            }); // tabs
            self.tour.push(TourStep {
                wait: 0.2,
                press: use_,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.3,
                press: 0,
                nav: Direction::Down,
                ..TourStep::default()
            }); // a switch, off and on
            self.tour.push(TourStep {
                wait: 0.2,
                press: use_,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.4,
                press: use_,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.3,
                press: 0,
                nav: Direction::Down,
                ..TourStep::default()
            }); // a check box, off and on
            self.tour.push(TourStep {
                wait: 0.2,
                press: use_,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.4,
                press: use_,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.3,
                press: 0,
                nav: Direction::Down,
                ..TourStep::default()
            }); // the slider
            self.tour.push(TourStep {
                wait: 0.2,
                press: 0,
                nav: Direction::Right,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.2,
                press: 0,
                nav: Direction::Right,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.25,
                press: 0,
                nav: Direction::Left,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.25,
                press: 0,
                nav: Direction::Left,
                ..TourStep::default()
            });
            // The picture, then on to the next theme (and back to the top).
            self.tour.push(TourStep {
                wait: 0.6,
                press: 0,
                nav: Direction::Up,
                capture: theme.id,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.08,
                press: 0,
                nav: Direction::Up,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.08,
                press: 0,
                nav: Direction::Up,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.08,
                press: 0,
                nav: Direction::Up,
                ..TourStep::default()
            });
            self.tour.push(TourStep {
                wait: 0.1,
                press: next,
                ..TourStep::default()
            });
        }
        // One more picture: the dialog, in the first theme again.
        self.tour.push(TourStep {
            wait: 0.6,
            press: 0,
            nav: Direction::Right,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Right,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Right,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Down,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Down,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Down,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.2,
            press: use_,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.8,
            press: action_bit(Action::Back),
            nav: Direction::None,
            capture: "dialog",
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.3,
            press: 0,
            nav: Direction::Left,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Up,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Up,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Up,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Up,
            ..TourStep::default()
        });
        self.tour.push(TourStep {
            wait: 0.1,
            press: 0,
            nav: Direction::Up,
            ..TourStep::default()
        });
    }

    fn play(&self, feedback: &mut Feedback, cue: Cue, pitch: f32, x: f32) {
        let event = CueEvent {
            cue,
            pitch,
            pan: if x > 0.0 { pan_for_x(x) } else { 0.0 },
            set: themes()[self.theme as usize].sounds,
            gain: 1.0,
        };
        feedback.cues.push(event);
    }

    fn refuse(&mut self, feedback: &mut Feedback, input: &InputFrame) {
        if input.nav_repeat {
            return;
        }
        self.play(feedback, Cue::Error, 1.0, 0.0);
        if let Some(event) = feedback.cues.last_mut() {
            event.gain = 0.6;
        }
        feedback.rumble(0.25, 0.05);
        self.refuse.trigger(1.0);
    }

    fn move_to(&mut self, item: i32, feedback: &mut Feedback) {
        self.focus = item;
        self.play(feedback, Cue::Focus, 1.0, RECTS[item as usize].cx());
    }

    fn update_focus(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::None {
            return;
        }
        let row = row_of(self.focus);
        // The slider takes left and right for itself.
        if self.focus == SLIDER && (input.nav == Direction::Left || input.nav == Direction::Right) {
            let next = self.slider + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..=SLIDER_STEPS).contains(&next) {
                self.refuse(feedback, input);
                return;
            }
            self.slider = next;
            // The pitch climbs with the value.
            self.play(
                feedback,
                Cue::Slider,
                0.85 + 0.04 * self.slider as f32,
                RECTS[SLIDER as usize].x
                    + RECTS[SLIDER as usize].w * self.slider as f32 / SLIDER_STEPS as f32,
            );
            return;
        }
        if row >= 0 {
            let here = ROWS[row as usize];
            let index = self.focus - here.first;
            if input.nav == Direction::Left {
                if index > 0 {
                    self.move_to(self.focus - 1, feedback);
                } else {
                    self.refuse(feedback, input);
                }
            } else if input.nav == Direction::Right {
                if index + 1 < here.count {
                    self.move_to(self.focus + 1, feedback);
                } else {
                    self.move_to(
                        Self::nearest_in_column(RECTS[self.focus as usize].cy()),
                        feedback,
                    );
                }
            } else {
                let target = row + (if input.nav == Direction::Down { 1 } else { -1 });
                if !(0..ROW_COUNT).contains(&target) {
                    self.refuse(feedback, input);
                    return;
                }
                // Keep the column: the item whose left edge is nearest ours.
                let there = ROWS[target as usize];
                let x = here.x[index as usize];
                let mut best: i32 = 0;
                for i in 1..there.count {
                    if (there.x[i as usize] - x).abs() < (there.x[best as usize] - x).abs() {
                        best = i;
                    }
                }
                self.move_to(there.first + best, feedback);
            }
            return;
        }
        // The right column.
        let index = self.focus - COLUMN_FIRST;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = index + (if input.nav == Direction::Down { 1 } else { -1 });
            if (0..COLUMN_COUNT).contains(&next) {
                self.move_to(COLUMN_FIRST + next, feedback);
            } else {
                self.refuse(feedback, input);
            }
        } else if input.nav == Direction::Left {
            // Back into the row at the same height, at its right end.
            let mut best: i32 = 0;
            for r in 1..ROW_COUNT {
                if (RECTS[ROWS[r as usize].first as usize].cy() - RECTS[self.focus as usize].cy())
                    .abs()
                    < (RECTS[ROWS[best as usize].first as usize].cy()
                        - RECTS[self.focus as usize].cy())
                    .abs()
                {
                    best = r;
                }
            }
            self.move_to(
                ROWS[best as usize].first + ROWS[best as usize].count - 1,
                feedback,
            );
        } else {
            self.refuse(feedback, input);
        }
    }

    fn nearest_in_column(y: f32) -> i32 {
        let mut best = COLUMN_FIRST;
        for i in COLUMN_FIRST..COLUMN_FIRST + COLUMN_COUNT {
            if (RECTS[i as usize].cy() - y).abs() < (RECTS[best as usize].cy() - y).abs() {
                best = i;
            }
        }
        best
    }

    fn activate(&mut self, feedback: &mut Feedback) {
        let x = RECTS[self.focus as usize].cx();
        self.press[self.focus as usize].trigger(1.0);
        match self.focus {
            it if it == PRIMARY || it == SECONDARY => {
                self.play(feedback, Cue::Select, 1.0, x);
            }
            it if it == GHOST => {
                self.play(feedback, Cue::Back, 1.0, x);
            }
            it if it == TABS => {
                self.tab = (self.tab + 1) % 3;
                self.play(feedback, Cue::Tab, 1.0 + 0.06 * self.tab as f32, x);
            }
            it if it == CHIP0
                || it == CHIP1
                || it == TOGGLE0
                || it == TOGGLE1
                || it == CHECK0
                || it == CHECK1 =>
            {
                let on = self.value[self.focus as usize].target < 0.5;
                self.value[self.focus as usize].target = if on { 1.0 } else { 0.0 };
                // On is the higher note of the pair.
                self.play(feedback, Cue::Toggle, if on { 1.08 } else { 0.94 }, x);
            }
            it if it == RADIO0 || it == RADIO1 || it == RADIO2 => {
                for i in RADIO0..=RADIO2 {
                    self.value[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
                }
                self.play(feedback, Cue::Select, 1.0, x);
            }
            it if it == SLIDER => {
                self.play(feedback, Cue::Tick, 1.0, x);
            }
            it if it == FIELD => {
                self.typed = if self.typed >= DEMO_NAME.len() as i32 {
                    0
                } else {
                    self.typed + 1
                };
                self.play(
                    feedback,
                    if self.typed == 0 {
                        Cue::Erase
                    } else {
                        Cue::Type
                    },
                    1.0,
                    x,
                );
            }
            it if it == ROW0 || it == ROW1 || it == ROW2 => {
                for i in ROW0..=ROW2 {
                    self.value[i as usize].target = if i == self.focus { 1.0 } else { 0.0 };
                }
                self.play(feedback, Cue::Select, 1.0, x);
            }
            it if it == DIALOG => {
                self.dialog = true;
                self.dialog_focus = 0;
                self.dialog_focus_value.snap(0.0);
                self.play(feedback, Cue::ModalOpen, 1.0, 0.0);
            }
            _ => {}
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = if input.nav == Direction::Right { 1 } else { 0 };
            if next != self.dialog_focus {
                self.dialog_focus = next;
                self.play(
                    feedback,
                    Cue::Focus,
                    1.0,
                    if next == 0 { 780.0 } else { 1140.0 },
                );
            } else {
                self.refuse(feedback, input);
            }
        }
        if input.is_pressed(Action::Confirm) || input.is_pressed(Action::Back) {
            self.dialog = false;
            self.play(
                feedback,
                if input.is_pressed(Action::Back) || self.dialog_focus == 0 {
                    Cue::ModalClose
                } else {
                    Cue::Select
                },
                1.0,
                0.0,
            );
        }
    }

    fn look(&self, item: i32) -> Look {
        Look {
            focus: self.focus_amount[item as usize].value,
            press: self.press[item as usize].value,
            disabled: false,
        }
    }

    fn draw_theme(&self, list: &DrawList, theme: &Theme, glass: u32, alpha: f32, slide: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let paint = Painter::new(list, fonts, theme, glass);
        let themes_ = themes();
        let index = themes_
            .iter()
            .position(|other| other.id == theme.id)
            .unwrap_or(0) as i32;
        let in_ = cubic_out(self.age / 0.45);
        list.push_opacity(alpha * in_);
        list.push_transform(1.0, 0.0, 0.0, 0.0, slide + 24.0 * (1.0 - in_));
        // ---- header: which language this is ----
        paint.label(
            theme.family,
            96.0,
            120.0,
            21.0,
            paint.page_text_muted(),
            Align::Left,
        );
        paint.heading_color(
            theme.name,
            94.0,
            190.0,
            66.0,
            paint.page_text(),
            Align::Left,
        );
        paint.body(
            theme.summary,
            96.0,
            232.0,
            24.0,
            paint.page_text_muted(),
            Align::Left,
        );
        let text = format!("{:02} / {:02}", index + 1, themes_.len() as i32);
        paint.label(&text, 1824.0, 124.0, 24.0, paint.page_text(), Align::Right);
        // A tick per theme; the current one is long and in the primary colour
        // (or its text colour, where the primary is too pale to see on the page).
        let luminance = |c: Color| -> f32 { 0.299 * c.r + 0.587 * c.g + 0.114 * c.b };
        let marker = if (luminance(theme.primary) - luminance(theme.page)).abs() < 0.2 {
            theme.on_primary
        } else {
            theme.primary
        };
        for i in 0..themes_.len() as i32 {
            let current = i == index;
            list.rounded_rect(
                Rect::new(
                    1824.0 - (themes_.len() - 1 - i as usize) as f32 * 14.0 - 6.0,
                    if current { 150.0 } else { 158.0 },
                    6.0,
                    if current { 22.0 } else { 8.0 },
                ),
                if theme.radius > 2.0 { 3.0 } else { 0.0 },
                if current {
                    marker
                } else {
                    paint.page_text_muted().with_alpha(0.5)
                },
            );
        }
        // ---- left panel: the controls ----
        let nudge = shake(self.refuse.value, self.clock, 10.0, 10.0);
        paint.panel(Rect::new(96.0, 280.0, 1080.0, 678.0));
        paint.button(
            RECTS[PRIMARY as usize],
            "Continue",
            ButtonKind::Primary,
            self.look(PRIMARY),
        );
        paint.button(
            RECTS[SECONDARY as usize],
            "Details",
            ButtonKind::Secondary,
            self.look(SECONDARY),
        );
        paint.button(
            RECTS[GHOST as usize],
            "Skip",
            ButtonKind::Ghost,
            self.look(GHOST),
        );
        let off = Look {
            disabled: true,
            ..Look::default()
        };
        paint.button(
            Rect::new(808.0, 332.0, 214.0, 64.0),
            "Locked",
            ButtonKind::Secondary,
            off,
        );
        paint.tabs(
            RECTS[TABS as usize],
            &TAB_LABELS,
            self.tab_value.value,
            self.look(TABS),
        );
        paint.chip(
            RECTS[CHIP0 as usize],
            "New",
            self.value[CHIP0 as usize].value,
            self.look(CHIP0),
        );
        paint.chip(
            RECTS[CHIP1 as usize],
            "Co-op",
            self.value[CHIP1 as usize].value,
            self.look(CHIP1),
        );
        paint.body("Notifications", 136.0, 556.0, 25.0, theme.text, Align::Left);
        paint.toggle(
            RECTS[TOGGLE0 as usize],
            self.value[TOGGLE0 as usize].value,
            self.look(TOGGLE0),
        );
        paint.body("Auto-save", 636.0, 556.0, 25.0, theme.text, Align::Left);
        paint.toggle(
            RECTS[TOGGLE1 as usize],
            self.value[TOGGLE1 as usize].value,
            self.look(TOGGLE1),
        );
        paint.checkbox(
            RECTS[CHECK0 as usize],
            self.value[CHECK0 as usize].value,
            self.look(CHECK0),
        );
        paint.body("Subtitles", 192.0, 633.0, 25.0, theme.text, Align::Left);
        paint.checkbox(
            RECTS[CHECK1 as usize],
            self.value[CHECK1 as usize].value,
            self.look(CHECK1),
        );
        paint.body("Hints", 422.0, 633.0, 25.0, theme.text, Align::Left);
        let levels = ["Easy", "Normal", "Hard"];
        for i in 0_i32..3 {
            paint.radio(
                RECTS[(RADIO0 + i) as usize],
                self.value[(RADIO0 + i) as usize].value,
                self.look(RADIO0 + i),
            );
            paint.body(
                levels[i as usize],
                RECTS[(RADIO0 + i) as usize].x + 54.0,
                633.0,
                25.0,
                theme.text,
                Align::Left,
            );
        }
        paint.body("Volume", 136.0, 711.0, 25.0, theme.text, Align::Left);
        let mut slider = RECTS[SLIDER as usize];
        slider.x += if self.focus == SLIDER { nudge } else { 0.0 };
        paint.slider(slider, self.slider_value.value, self.look(SLIDER));
        let text = format!("{}", self.slider);
        paint.label(&text, 1136.0, 712.0, 26.0, theme.text, Align::Right);
        let typed = &DEMO_NAME[..self.typed as usize];
        let caret = self.focus == FIELD && self.clock % 1.0 < 0.55;
        paint.field(
            RECTS[FIELD as usize],
            if typed.is_empty() { "Name" } else { typed },
            caret,
            self.look(FIELD),
        );
        let text = format!("Downloading  {}%", (clamp01(self.progress) * 100.0) as i32);
        paint.body(&text, 656.0, 786.0, 22.0, theme.text_muted, Align::Left);
        paint.progress(Rect::new(656.0, 800.0, 480.0, 24.0), self.progress);
        // Running text: how the theme reads, not only how its controls look.
        list.rounded_rect(
            Rect::new(136.0, 858.0, 1000.0, 1.5),
            0.0,
            theme.text_muted.with_alpha(0.25),
        );
        paint.body(
            "Body text carries a theme as much as its buttons do: size, weight and colour",
            136.0,
            896.0,
            22.0,
            theme.text_muted,
            Align::Left,
        );
        paint.body(
            "decide how a screen reads from across the room.",
            136.0,
            926.0,
            22.0,
            theme.text_muted,
            Align::Left,
        );
        // ---- right panel: a card, a list, the dialog button ----
        paint.panel(Rect::new(1216.0, 280.0, 608.0, 678.0));
        let item = self.context.catalog.at(index as usize);
        let art = Rect::new(1256.0, 320.0, 528.0, 190.0);
        // The cover's middle band, with the theme's corners where it can.
        list.image(
            item.cover,
            art,
            Rect::new(0.0, 0.7, 1.0, -0.36),
            Color::rgb(0xffffff, 1.0),
            if theme.corner == Corner::Round {
                theme.radius.min(14.0)
            } else {
                0.0
            },
        );
        if theme.border > 0.0 && theme.outline.a > 0.5 {
            paint.stroke(art, theme.radius.min(14.0), theme.border, theme.outline);
        }
        paint.heading(item.title, 1256.0, 566.0, 36.0, Align::Left);
        let text = format!("{}  ·  {}", item.genre, item.year);
        paint.body(&text, 1256.0, 604.0, 22.0, theme.text_muted, Align::Left);
        let names = ["Difficulty", "Players", "Language"];
        let values = ["Normal", "2", "English"];
        for i in 0_i32..3 {
            paint.row(
                RECTS[(ROW0 + i) as usize],
                names[i as usize],
                values[i as usize],
                self.value[(ROW0 + i) as usize].value,
                self.look(ROW0 + i),
            );
        }
        paint.button(
            RECTS[DIALOG as usize],
            "Open dialog",
            ButtonKind::Primary,
            self.look(DIALOG),
        );
        // ---- hints, in glyphs that suit the page ----
        let glyphs = if theme.dark {
            GlyphStyle::dark()
        } else {
            GlyphStyle::light()
        };
        let hints = [
            Hint {
                button: Button::L2,
                label: "Theme",
                second: Button::R2,
            },
            Hint {
                button: Button::Dpad,
                label: "Move",
                ..Hint::default()
            },
            Hint {
                button: Button::Cross,
                label: "Use",
                ..Hint::default()
            },
        ];
        let layout = HintLayout {
            cy: 1012.0,
            ..HintLayout::default()
        };
        draw_hints(list, fonts, &glyphs, &hints, 3, 96.0, false, layout);
        // ---- the dialog ----
        let show = self.dialog_show.value;
        if show > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                (if theme.dark {
                    Color::rgb(0x000000, 1.0)
                } else {
                    theme.text
                })
                .with_alpha(0.5 * show),
            );
            list.push_opacity(clamp01(show));
            list.push_transform(0.94 + 0.06 * clamp01(show), 960.0, 540.0, 0.0, 0.0);
            paint.panel(Rect::new(560.0, 350.0, 800.0, 380.0));
            paint.heading("Leave without saving?", 610.0, 430.0, 40.0, Align::Left);
            paint.body(
                "Your progress in this session will be lost.",
                610.0,
                480.0,
                25.0,
                theme.text_muted,
                Align::Left,
            );
            let cancel = Look {
                focus: 1.0 - clamp01(self.dialog_focus_value.value),
                ..Look::default()
            };
            let leave = Look {
                focus: clamp01(self.dialog_focus_value.value),
                ..Look::default()
            };
            paint.button(
                Rect::new(610.0, 620.0, 340.0, 64.0),
                "Cancel",
                ButtonKind::Secondary,
                cancel,
            );
            paint.button(
                Rect::new(970.0, 620.0, 340.0, 64.0),
                "Leave",
                ButtonKind::Primary,
                leave,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_transform();
        list.pop_opacity();
    }
}

impl Concept for Themes {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "themes",
            name: "Theme Lab",
            tagline: "One screen in thirty design languages: L2 and R2 restyle every widget",
            source: "src/concepts/themes.rs",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0x76d6ff, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.dialog = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        let theme = &themes()[self.theme as usize];
        let count = themes().len() as i32;
        if input.is_pressed(Action::JumpNext) || input.is_pressed(Action::JumpPrev) {
            self.previous_theme = self.theme;
            self.theme = (self.theme
                + (if input.is_pressed(Action::JumpNext) {
                    1
                } else {
                    count - 1
                }))
                % count;
            self.switch
                .start(if self.context.settings.get().reduced_motion {
                    0.16
                } else {
                    0.42
                });
            // The new theme announces itself in its own voice.
            self.play(feedback, Cue::Tab, 1.0, 0.0);
        } else if self.dialog {
            self.update_dialog(input, feedback);
        } else {
            self.update_focus(input, feedback);
            if input.is_pressed(Action::Confirm) {
                self.activate(feedback);
            }
        }
        // ---- animation: everything moves at the theme's pace ----
        let omega = if self.context.settings.get().reduced_motion {
            60.0
        } else {
            theme.omega
        };
        let damping = if self.context.settings.get().reduced_motion {
            1.0
        } else {
            theme.damping
        };
        self.switch.update(dt);
        for i in 0..ITEM_COUNT {
            self.focus_amount[i as usize].target = if !self.dialog && i == self.focus {
                1.0
            } else {
                0.0
            };
            self.focus_amount[i as usize].update(dt, omega.max(20.0));
            self.value[i as usize].update(dt, omega, damping);
            self.press[i as usize].update(dt, 9.0);
        }
        self.tab_value.target = self.tab as f32;
        self.tab_value.update(dt, omega, damping);
        self.slider_value.target = self.slider as f32 / SLIDER_STEPS as f32;
        self.slider_value.update(dt, omega, damping);
        self.dialog_show.target = if self.dialog { 1.0 } else { 0.0 };
        self.dialog_show.update(dt, omega.min(26.0));
        self.dialog_focus_value.target = self.dialog_focus as f32;
        self.dialog_focus_value.update(dt, omega.max(20.0));
        self.refuse.update(dt, 9.0);
        // A download that never ends keeps the progress bar honest.
        self.progress = self.clock * 0.07 % 1.15;
    }

    fn draw(&self, frame: &mut Frame) {
        let themes_ = themes();
        let now = &themes_[self.theme as usize];
        let old = &themes_[self.previous_theme as usize];
        let t = if self.switch.running {
            self.switch.progress()
        } else {
            1.0
        };
        // The backdrop changes at the midpoint, hidden behind a veil of the
        // page colour that is opaque exactly then.
        let behind = &(if t < 0.5 { *old } else { *now });
        frame.backdrop = behind.backdrop;
        frame.backdrop.time = self.clock;
        let veil = 1.0 - (2.0 * t - 1.0).abs();
        if behind.style == SurfaceStyle::Glass {
            // Glass needs something behind it worth blurring.
            for i in 0_i32..4 {
                let phase = self.clock * 0.12 + i as f32 * 1.7;
                frame.scene.circle(
                    480.0 + i as f32 * 380.0 + phase.sin() * 120.0,
                    560.0 + (phase * 1.3).cos() * 220.0,
                    170.0,
                    mix(behind.primary, behind.accent, (i % 2) as f32).with_alpha(0.55),
                );
            }
            frame.glass = true;
        }
        if veil > 0.001 {
            frame.scene.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                mix(old.page, now.page, t).with_alpha(veil),
            );
        }
        let list = &frame.overlay;
        if self.switch.running {
            self.draw_theme(
                list,
                old,
                frame.glass_texture,
                1.0 - smoothstep(t * 2.0),
                0.0,
            );
            self.draw_theme(
                list,
                now,
                frame.glass_texture,
                smoothstep(t * 2.0 - 1.0),
                if self.context.settings.get().reduced_motion {
                    0.0
                } else {
                    18.0 * (1.0 - t)
                },
            );
        } else {
            self.draw_theme(list, now, frame.glass_texture, 1.0, 0.0);
        }
    }

    fn tour(&self) -> &[TourStep] {
        &self.tour
    }
}

pub fn make_themes(context: &Context) -> Box<dyn Concept> {
    Box::new(Themes::new(context))
}
