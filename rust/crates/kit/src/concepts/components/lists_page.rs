// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: ListView in three configurations.
//!
//! One component, three sets of knobs: a menu with sections, values and badges;
//! cards with a leading slot drawn by the page; a compact wrapped list inside
//! a panel. Square swaps the highlight of all three. The page itself only
//! moves the focus between the lists and reports what they return.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, Event, HighlightKind, default_theme, play_cue, refuse,
};
use crate::ui::components::list::{ListItem, ListView};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

const LISTS: i32 = 3;
static BOUNDS: [Rect; 3] = [
    Rect::new(96.0, 290.0, 548.0, 590.0),
    Rect::new(690.0, 290.0, 548.0, 590.0),
    Rect::new(1284.0, 290.0, 528.0, 590.0),
];
static CAPTIONS: [&str; 3] = [
    "Sections, values, badges, a disabled row",
    "Cards and a leading slot",
    "Compact, in a panel, wraps around",
];
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    kind: HighlightKind,
}

static VARIANTS: [Variant; 6] = [
    Variant {
        name: "Highlight: tint",
        kind: HighlightKind::Tint,
    },
    Variant {
        name: "Highlight: fill",
        kind: HighlightKind::Fill,
    },
    Variant {
        name: "Highlight: bar",
        kind: HighlightKind::Bar,
    },
    Variant {
        name: "Highlight: theme ring",
        kind: HighlightKind::Ring,
    },
    Variant {
        name: "Highlight: underline",
        kind: HighlightKind::Underline,
    },
    Variant {
        name: "Highlight: glow",
        kind: HighlightKind::Glow,
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Highlight",
        ..Hint::DEFAULT
    },
];
static TOUR: [TourStep; 19] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "lists",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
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
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        capture: "lists-fill",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "lists-bar",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "lists-glow",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
];
struct ListsPage {
    context: Context,
    theme: Theme,
    lists: [ListView; LISTS as usize],
    column: i32,
    variant: i32,
    clock: f32,
    edge: Pulse,
    status: String,
}

impl ListsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            lists: Default::default(),
            column: 0,
            variant: 0,
            clock: 0.0,
            edge: Pulse::default(),
            status: String::new(),
        };
        let mut menu: Vec<ListItem> = Vec::new();
        let header = |title: &str| ListItem {
            title: title.to_string(),
            header: true,
            ..ListItem::default()
        };
        let row = |title: &str, subtitle: &str, value: &str, chevron: bool| ListItem {
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            value: value.to_string(),
            chevron,
            ..ListItem::default()
        };
        menu.push(header("Play"));
        menu.push(row("Continue", "Chapter 8, Lantern Pass", "63 h", false));
        menu.push(row(
            "New journey",
            "Start again from the first spark",
            "",
            false,
        ));
        menu.push(ListItem {
            badge: "NEW".to_string(),
            ..row("Challenges", "Three new this week", "", false)
        });
        menu.push(header("System"));
        menu.push(row("Display", "", "2160p", true));
        menu.push(row("Sound", "", "Surround", true));
        menu.push(row("Controller", "", "", true));
        menu.push(ListItem {
            disabled: true,
            ..row("Network play", "Sign in to use it", "", false)
        });
        menu.push(header("Extras"));
        menu.push(row("Gallery", "", "42 / 60", true));
        menu.push(row("Soundtrack", "", "", true));
        menu.push(row("Credits", "", "", true));
        this.lists[0].set_items(menu);
        let mut people: Vec<ListItem> = Vec::new();
        {
            let mut i: usize = 0;
            while i < 7 && i < this.context.catalog.size() {
                let title = this.context.catalog.at(i);
                let item = ListItem {
                    title: title.title.to_string(),
                    subtitle: format!("{} · {}", title.genre, title.studio),
                    ..ListItem::default()
                };
                people.push(item);
                i += 1;
            }
        }
        this.lists[1].set_items(people);
        let catalog = context.catalog.clone();
        this.lists[1].leading = Some(Rc::new(
            move |canvas: &Canvas<'_>, box_: Rect, _: &ListItem, index: i32, focus: f32| {
                // The page draws the cover; the list only reserves the room.
                let size_ = 52.0 + 6.0 * focus;
                let art = Rect::new(
                    box_.cx() - size_ * 0.5,
                    box_.cy() - size_ * 0.5,
                    size_,
                    size_,
                );
                let title = catalog.at(index as usize);
                if title.cover != 0 {
                    canvas
                        .list
                        .image(title.cover, art, CANVAS_UV, Color::rgb(0xffffff, 1.0), 12.0);
                } else {
                    canvas.list.gradient_rect(art, 12.0, title.mid, title.dark);
                }
            },
        ));
        let names = [
            "Ember", "Coral", "Amber", "Moss", "Teal", "Sky", "Iris", "Plum", "Slate", "Bone",
        ];
        let inks = [
            0xe5484d, 0xff7a59, 0xf5a524, 0x30a46c, 0x12a594, 0x3e9eff, 0x6e56cf, 0xab4aba,
            0x8b8d98, 0xe8e2d0,
        ];
        let mut colours: Vec<ListItem> = Vec::new();
        for i in 0..names.len() {
            let mut item = ListItem {
                title: names[i].to_string(),
                ..ListItem::default()
            };
            let hex = format!("#{:06x}", inks[i]);
            item.value = hex.clone();
            item.swatch = Color::rgb(inks[i], 1.0);
            colours.push(item);
        }
        this.lists[2].set_items(colours);
        for i in 0..LISTS {
            this.lists[i as usize].set_bounds(BOUNDS[i as usize]);
        }
        this.restyle(default_theme(), false);
        this
    }
}

impl Page for ListsPage {
    fn title(&self) -> &'static str {
        "Lists"
    }

    fn summary(&self) -> &'static str {
        "ui::ListView: one gliding highlight, spring scrolling, soft refusals, three slots"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        for list in &mut self.lists {
            list.style.base.theme = *theme;
            list.style.base.reduced_motion = reduced_motion;
            list.style.highlight.kind = VARIANTS[self.variant as usize].kind;
        }
        // The same component, three sets of knobs.

        self.lists[1].style.cards = true;
        self.lists[1].style.row_height = 84.0;
        self.lists[1].style.gap = 12.0;
        self.lists[1].style.leading_width = 60.0;
        self.lists[1].style.title_size = 26.0;

        self.lists[2].style.panel = true;
        self.lists[2].style.dividers = true;
        self.lists[2].style.wrap = true;
        self.lists[2].style.row_height = 58.0;
        self.lists[2].style.gap = 2.0;
        self.lists[2].style.title_size = 24.0;
        self.lists[2].style.value_size = 21.0;
        self.lists[2].style.focus_shift = 0.0;
        // Sizes changed: have the lists lay their rows out again.
        for i in 0..LISTS {
            let list = &mut self.lists[i as usize];
            list.set_items(list.items().to_vec());
            list.set_active(i == self.column);
        }
    }

    fn enter(&mut self) {
        for list in &mut self.lists {
            list.enter();
        }
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        let active = self.column as usize;
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            for list in &mut self.lists {
                list.style.highlight.kind = VARIANTS[self.variant as usize].kind;
            }
            let style = &self.lists[active].style.base;
            play_cue(feedback, style, style.sounds.change, -1.0, 1.0, 1.0);
        } else if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.column + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..LISTS).contains(&next) {
                let at = BOUNDS[self.column as usize].cx();
                refuse(
                    feedback,
                    &self.lists[active].style.base,
                    input,
                    &mut self.edge,
                    at,
                );
            } else {
                self.column = next;
                for i in 0..LISTS {
                    self.lists[i as usize].set_active(i == self.column);
                }
                let style = &self.lists[active].style.base;
                play_cue(
                    feedback,
                    style,
                    style.sounds.move_,
                    BOUNDS[self.column as usize].cx(),
                    1.0,
                    1.0,
                );
            }
        } else {
            let active = &mut self.lists[active];
            let event = active.handle(input, feedback);
            let name = &active.items()[active.focus() as usize].title;
            if event == Event::Activated {
                self.status = format!("Event::activated  ·  {}", name);
            } else if event == Event::Refused {
                self.status = format!("Event::refused  ·  {}", name);
            } else if event == Event::Cancelled {
                self.status = "Event::cancelled".to_string();
            } else if event == Event::Moved {
                self.status = format!("Event::moved  ·  {}", name);
            }
        }
        for list in &mut self.lists {
            list.update(dt);
        }
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        for i in 0..LISTS {
            let active = i == self.column;
            paint.label(
                CAPTIONS[i as usize],
                BOUNDS[i as usize].x + (if active { nudge } else { 0.0 }),
                268.0,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
            self.lists[i as usize].draw(canvas);
        }
        if !self.status.is_empty() {
            paint.body(
                &self.status,
                PAGE_AREA.x,
                930.0,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
    }

    fn hints(&self) -> &[Hint] {
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_lists_page(context: &Context) -> Box<dyn Page> {
    Box::new(ListsPage::new(context))
}
