// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Component Library": every reusable component, in every theme.
//!
//! The kit's components (src/ui/components) are whole pieces of interface:
//! a list, a grid, a dialog, a form. Each owns its focus, motion and sound and
//! is configured through a style struct. This design is their catalogue:
//!
//!   - L2 / R2 turn the pages, one per group of components;
//!   - Square cycles a page's variants: the same component with other knobs;
//!   - Options restyles everything in the next of the thirty themes.
//!
//! The file itself is only the frame around the pages (header, theme and page
//! transitions, hints). The pages live in src/concepts/components/, and each
//! one is the usage example of its components. What makes it feel finished:
//! pages cross-slide in the direction of travel, a theme change hides behind a
//! veil of the page colour so two looks never mix, and the page marker glides.

pub mod actions_page;
pub mod collections_page;
pub mod data_page;
pub mod entry_page;
pub mod forms_page;
pub mod game_page;
pub mod indicators_page;
pub mod layout_page;
pub mod lists_page;
pub mod media_page;
pub mod navigation_page;
pub mod notifications_page;
pub mod overlays_page;
pub mod page;
pub mod pickers_page;
pub mod structure_page;
use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::concepts::components::actions_page::make_actions_page;
use crate::concepts::components::collections_page::make_collections_page;
use crate::concepts::components::data_page::make_data_page;
use crate::concepts::components::entry_page::make_entry_page;
use crate::concepts::components::forms_page::make_forms_page;
use crate::concepts::components::game_page::make_game_page;
use crate::concepts::components::indicators_page::make_indicators_page;
use crate::concepts::components::layout_page::make_layout_page;
use crate::concepts::components::lists_page::make_lists_page;
use crate::concepts::components::media_page::make_media_page;
use crate::concepts::components::navigation_page::make_navigation_page;
use crate::concepts::components::notifications_page::make_notifications_page;
use crate::concepts::components::overlays_page::make_overlays_page;
use crate::concepts::components::page::Page;
use crate::concepts::components::pickers_page::make_pickers_page;
use crate::concepts::components::structure_page::make_structure_page;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, Timer, cubic_in, cubic_out, smoothstep};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::Canvas;
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_hints, measure_hints};
use crate::ui::theme::{Corner, SurfaceStyle, Theme, themes};
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

static PAGES: [fn(&Context) -> Box<dyn Page>; 15] = [
    make_lists_page,
    make_collections_page,
    make_navigation_page,
    make_structure_page,
    make_overlays_page,
    make_notifications_page,
    make_actions_page,
    make_forms_page,
    make_pickers_page,
    make_entry_page,
    make_indicators_page,
    make_data_page,
    make_media_page,
    make_game_page,
    make_layout_page,
];
const MARGIN: f32 = 96.0;
const RIGHT: f32 = VIRTUAL_WIDTH - MARGIN;
const PAGE_SWITCH: f32 = 0.3;
const THEME_SWITCH: f32 = 0.42;
const PAGE_TRAVEL: f32 = 46.0;
static TECHNIQUES: [&str; 5] = [
    "Components own their focus, motion and sound: a screen places them and reads events",
    "One style struct per component: a ui::Theme plus the component's own knobs",
    "Slots (std::function) replace parts of a component's drawing with your own",
    "Every component drawn in all thirty themes, restyled live without losing state",
    "Page changes slide in the direction of travel; theme changes hide behind a veil",
];
struct Components {
    context: Context,
    pages: Vec<Box<dyn Page>>,
    tour: Vec<TourStep>,
    page: i32,
    previous_page: i32,
    direction: i32,
    theme: i32,
    next_theme: i32,
    reduced: bool,
    age: f32,
    clock: f32,
    page_switch: Timer,
    theme_switch: Timer,
    marker: Spring,
}

impl Components {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            pages: Vec::new(),
            tour: Vec::new(),
            page: 0,
            previous_page: 0,
            direction: 1,
            theme: 0,
            next_theme: 0,
            reduced: false,
            age: 0.0,
            clock: 0.0,
            page_switch: Timer::default(),
            theme_switch: Timer::default(),
            marker: Spring::default(),
        };
        for factory in &PAGES {
            this.pages.push(factory(context));
        }
        this.restyle();
        this.marker.snap(0.0);
        this.build_tour();
        this
    }

    fn page(&mut self) -> &mut dyn Page {
        &mut *self.pages[self.page as usize]
    }

    fn restyle(&mut self) {
        self.reduced = self.context.settings.get().reduced_motion;
        let theme = &themes()[self.theme as usize];
        for entry in &mut self.pages {
            entry.restyle(theme, self.reduced);
        }
    }

    fn draw_page(&self, canvas: &Canvas<'_>, index: i32, opacity: f32, dx: f32) {
        if opacity <= 0.001 {
            return;
        }
        canvas.list.push_opacity(opacity);
        canvas.list.push_transform(1.0, 0.0, 0.0, dx, 0.0);
        self.pages[index as usize].draw(canvas);
        canvas.list.pop_transform();
        canvas.list.pop_opacity();
    }

    fn draw_header(&self, paint: &Painter<'_>, theme: &Theme) {
        let now = &self.pages[self.page as usize];
        let ink = paint.page_text();
        let quiet = paint.page_text_muted();
        paint.label("COMPONENT LIBRARY", MARGIN, 104.0, 19.0, quiet, Align::Left);
        paint.heading_color(now.title(), MARGIN - 2.0, 172.0, 58.0, ink, Align::Left);
        paint.body(now.summary(), MARGIN, 214.0, 23.0, quiet, Align::Left);
        // Where we are among the pages: the neighbours' names either side of
        // the current one, and a row of ticks whose marker glides.
        let count = self.pages.len() as i32;
        let next = self.pages[((self.page + 1) % count) as usize].title();
        let previous = self.pages[((self.page + count - 1) % count) as usize].title();
        let mut x = RIGHT;
        x -= paint.label(next, x, 108.0, 21.0, quiet, Align::Right) + 30.0;
        let current = paint.label(now.title(), x, 108.0, 21.0, ink, Align::Right);
        paint.fill(
            Rect::new(x - current, 120.0, current, 4.0),
            if theme.corner == Corner::Round {
                2.0
            } else {
                0.0
            },
            if theme.focus.a > 0.6 {
                theme.focus
            } else {
                theme.primary
            },
        );
        x -= current + 30.0;
        x -= paint.label(previous, x, 108.0, 21.0, quiet, Align::Right) + 36.0;
        const TICK: f32 = 14.0;
        let ticks = x - TICK * count as f32;
        for i in 0..count {
            paint.fill(
                Rect::new(ticks + TICK * i as f32, 97.0, 8.0, 4.0),
                0.0,
                quiet.with_alpha(0.45),
            );
        }
        paint.fill(
            Rect::new(ticks + TICK * self.marker.value - 1.0, 95.0, 10.0, 8.0),
            0.0,
            ink,
        );
        let text = format!("{:02} / {:02}", self.theme + 1, themes().len() as i32);
        let number = paint.label(&text, RIGHT, 172.0, 22.0, quiet, Align::Right);
        paint.label(
            theme.name,
            RIGHT - number - 18.0,
            172.0,
            30.0,
            ink,
            Align::Right,
        );
        paint.body(now.variant(), RIGHT, 214.0, 23.0, quiet, Align::Right);
    }

    fn draw_hints(&self, list: &DrawList, paint: &Painter<'_>, theme: &Theme, plate: bool) {
        let mut hints = [Hint::DEFAULT; 10];
        let mut count: i32 = 0;
        for &hint in self.pages[self.page as usize].hints() {
            if count < 8 {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = hint;
            }
        }
        hints[({
            let before = count;
            count += 1;
            before
        }) as usize] = Hint {
            button: Button::L2,
            label: "Page",
            second: Button::R2,
        };
        hints[({
            let before = count;
            count += 1;
            before
        }) as usize] = Hint {
            button: Button::Options,
            label: "Theme",
            ..Hint::default()
        };
        let mut glyphs = if theme.dark {
            GlyphStyle::dark()
        } else {
            GlyphStyle::light()
        };
        glyphs.label = paint.page_text();
        if plate {
            let width = measure_hints(&self.context.fonts, &hints, count, HintLayout::default());
            list.rounded_rect(
                Rect::new(RIGHT - width - 26.0, 978.0, width + 52.0, 64.0),
                if theme.corner == Corner::Round {
                    32.0
                } else {
                    0.0
                },
                theme.page.with_alpha(0.9),
            );
        }
        draw_hints(
            list,
            &self.context.fonts,
            &glyphs,
            &hints,
            count,
            RIGHT,
            true,
            HintLayout::default(),
        );
    }

    /// Every page's own tour, then a walk through the themes on the first page.
    fn build_tour(&mut self) {
        let next_page = action_bit(Action::JumpNext);
        let next_theme = action_bit(Action::Menu);
        for entry in &self.pages {
            for step in entry.tour() {
                self.tour.push(*step);
            }
            self.tour.push(TourStep {
                wait: 0.6,
                press: next_page,
                ..TourStep::default()
            });
        }
        // The theme walk runs on the Forms page: switches, sliders, steppers,
        // fields and panels show the most of a theme at once.
        let mut walk_page: i32 = 0;
        for i in 0..self.pages.len() {
            if self.pages[i].title() == "Forms" {
                walk_page = i as i32;
            }
        }
        for _ in 0..walk_page {
            self.tour.push(TourStep {
                wait: 0.35,
                press: next_page,
                ..TourStep::default()
            });
        }
        let themes_ = themes();
        for i in 0..themes_.len() {
            // Three very different themes get every page photographed: the
            // proof that each component holds up outside the default look.
            let every_page = i == 1 || i == 10 || i == 27;
            if every_page {
                let count = self.pages.len() as i32;
                for p in 0..count {
                    let page = self.pages[((walk_page + p) % count) as usize].title();
                    self.tour.push(TourStep {
                        wait: 0.8,
                        press: next_page,
                        nav: Direction::None,
                        capture: page,
                        ..TourStep::default()
                    });
                }
            }
            // A step's picture is taken before its press: it shows theme i.
            let pictured = i == 2 || i == 5 || i == 7 || i == 13 || i == 18;
            self.tour.push(TourStep {
                wait: if pictured { 0.75 } else { 0.5 },
                press: next_theme,
                nav: Direction::None,
                capture: if pictured { themes_[i].id } else { "" },
                ..TourStep::default()
            });
        }
        for _ in walk_page..self.pages.len() as i32 {
            self.tour.push(TourStep {
                wait: 0.35,
                press: next_page,
                ..TourStep::default()
            });
        }
    }
}

impl Concept for Components {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "components",
            name: "Component Library",
            tagline: "Reusable lists, grids, dialogs, forms and indicators, restyled by thirty themes",
            source: "src/concepts/components.rs",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0x8be9c1, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.page().enter();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        if self.reduced != self.context.settings.get().reduced_motion {
            self.restyle();
        }
        let count = self.pages.len() as i32;
        if input.is_pressed(Action::JumpNext) || input.is_pressed(Action::JumpPrev) {
            self.direction = if input.is_pressed(Action::JumpNext) {
                1
            } else {
                -1
            };
            self.previous_page = self.page;
            self.page = (self.page + self.direction + count) % count;
            self.page_switch
                .start(if self.reduced { 0.16 } else { PAGE_SWITCH });
            self.page().enter();
            feedback.play(Cue::Tab, 1.0, 0.3 * self.direction as f32, 1.0);
        } else if input.is_pressed(Action::Menu) && !self.theme_switch.running {
            self.next_theme = (self.theme + 1) % themes().len() as i32;
            self.theme_switch
                .start(if self.reduced { 0.16 } else { THEME_SWITCH });
            feedback.play(Cue::Tab, 1.12, 0.0, 1.0);
        } else {
            self.page().update(input, dt, feedback);
        }
        self.page_switch.update(dt);
        self.theme_switch.update(dt);
        // The new theme is applied at the midpoint, when the veil is opaque.
        if self.next_theme != self.theme && self.theme_switch.progress() >= 0.5 {
            self.theme = self.next_theme;
            self.restyle();
        }
        self.marker.target = self.page as f32;
        self.marker.update(dt, 18.0);
    }

    fn draw(&self, frame: &mut Frame) {
        let theme = &themes()[self.theme as usize];
        frame.backdrop = theme.backdrop;
        frame.backdrop.time = self.clock;
        if theme.style == SurfaceStyle::Glass {
            // Glass needs something behind it worth blurring: slow pools of
            // light, soft enough not to compete with text drawn on the page.
            for i in 0_i32..4 {
                let phase = self.clock * 0.12 + i as f32 * 1.7;
                let cx = 480.0 + i as f32 * 380.0 + phase.sin() * 120.0;
                let cy = 560.0 + (phase * 1.3).cos() * 220.0;
                frame.scene.shadow(
                    Rect::new(cx - 150.0, cy - 150.0, 300.0, 300.0),
                    150.0,
                    170.0,
                    mix(theme.primary, theme.accent, (i % 2) as f32).with_alpha(0.34),
                );
            }
            frame.glass = true;
        }
        let t = if self.theme_switch.running {
            self.theme_switch.progress()
        } else {
            1.0
        };
        let shown = (2.0 * t - 1.0).abs();
        frame.scene.rounded_rect(
            Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            0.0,
            theme.page.with_alpha(1.0 - shown),
        );
        let list = &frame.overlay;
        // The blurred copy exists only in frames that asked for it.
        let glass = if frame.glass { frame.glass_texture } else { 0 };
        let canvas = Canvas {
            list,
            fonts: &self.context.fonts,
            glass,
            time: self.clock,
        };
        let paint = Painter::new(list, &self.context.fonts, theme, glass);
        list.push_opacity(smoothstep(shown) * cubic_out(self.age / 0.3));
        self.draw_header(&paint, theme);
        if self.page_switch.running {
            let p = self.page_switch.progress();
            let travel = if self.reduced {
                0.0
            } else {
                PAGE_TRAVEL * self.direction as f32
            };
            self.draw_page(
                &canvas,
                self.previous_page,
                1.0 - smoothstep(p * 2.0),
                -travel * cubic_in(p),
            );
            self.draw_page(
                &canvas,
                self.page,
                smoothstep(p * 2.0 - 1.0),
                travel * (1.0 - cubic_out(p)),
            );
        } else {
            self.draw_page(&canvas, self.page, 1.0, 0.0);
        }
        // Dialogs, sheets and toasts cover the header and the page; the hint
        // row stays readable above their scrim, since it describes them.
        // The frame's blur holds the backdrop only (the page is drawn after
        // it), so a frosted panel up here would show the page sharp through
        // it. Given no glass texture, the overlays draw solid instead.
        let above = Canvas {
            list,
            fonts: &self.context.fonts,
            glass: 0,
            time: self.clock,
        };
        let before = list.instances().len();
        if !self.page_switch.running {
            self.pages[self.page as usize].draw_modal(&above);
        }
        // Something modal may have put a scrim under the hints: give them a
        // plate of the page colour so they read in light and dark themes.
        let modal = list.instances().len() != before;
        self.draw_hints(list, &paint, theme, modal);
        list.pop_opacity();
    }

    fn tour(&self) -> &[TourStep] {
        &self.tour
    }
}

pub fn make_components(context: &Context) -> Box<dyn Concept> {
    Box::new(Components::new(context))
}
