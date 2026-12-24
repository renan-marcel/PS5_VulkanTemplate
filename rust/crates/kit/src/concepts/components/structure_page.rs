// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the components that organise and reach content.
//!
//! Three columns. Left, a TreeView of a made-up library. In the middle, a long
//! ListView of the catalogue's titles with a JumpBar beside it: the bar jumps
//! the list to a letter and follows it when the list moves by itself. Right, a
//! Wizard that drives itself through its button row and an Accordion with text
//! bodies and one section drawn by the page through the content slot. Triangle
//! opens a RadialMenu over everything (in the last variant it is a quick wheel:
//! up while Triangle is held, releasing it chooses). The page only moves the
//! focus between the five components, through the edges they hand it back on.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::accordion::{
    Accordion, AccordionChevron, AccordionSection, AccordionStyle,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, default_theme, fit_body, fit_label, play_cue,
};
use crate::ui::components::jump_bar::{JumpBar, JumpBarStyle, JumpBubble};
use crate::ui::components::list::{ListItem, ListStyle, ListView};
use crate::ui::components::radial::{
    RadialItem, RadialLabels, RadialMenu, RadialMode, RadialStyle,
};
use crate::ui::components::tree::{TreeNode, TreeStyle, TreeView};
use crate::ui::components::wizard::{Wizard, WizardKind, WizardStep, WizardStyle};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::theme::Theme;
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;

const CAPTION_Y: f32 = 268.0;
const TOP: f32 = 292.0;
const HEIGHT: f32 = 612.0;
const TREE_X: f32 = 96.0;
const TREE_WIDTH: f32 = 430.0;
const LIST_X: f32 = 566.0;
const LIST_WIDTH: f32 = 470.0;
const RIGHT_X: f32 = 1076.0;
const RIGHT_WIDTH: f32 = 748.0;
/// the vertical jump bar beside the list
const STRIP_WIDTH: f32 = 48.0;
const STRIP_GAP: f32 = 12.0;
const STATUS_Y: f32 = 938.0;
/// beside a component that shows a scroll thumb
const THUMB_ROOM: f32 = 14.0;
const ZONE_TREE: i32 = 0;
const ZONE_LIST: i32 = 1;
const ZONE_JUMP: i32 = 2;
const ZONE_WIZARD: i32 = 3;
const ZONE_ACCORDION: i32 = 4;
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    wedges: i32,
    labels: RadialLabels,
    mode: RadialMode,
    wizard: WizardKind,
    /// the accordion keeps one section open
    single: bool,
    /// the tree draws its indent guides
    guides: bool,
    /// the jump bar stands beside the list, or lies above it
    jump_vertical: bool,
    highlight: HighlightKind,
}

static VARIANTS: [Variant; 3] = [
    Variant {
        name: "Horizontal · single · menu wheel",
        wedges: 8,
        labels: RadialLabels::Outside,
        mode: RadialMode::Menu,
        wizard: WizardKind::Horizontal,
        single: true,
        guides: true,
        jump_vertical: true,
        highlight: HighlightKind::Tint,
    },
    Variant {
        name: "Vertical · multiple · icon wheel",
        wedges: 6,
        labels: RadialLabels::None,
        mode: RadialMode::Menu,
        wizard: WizardKind::Vertical,
        single: false,
        guides: false,
        jump_vertical: false,
        highlight: HighlightKind::Bar,
    },
    Variant {
        name: "Compact · panels · hold for wheel",
        wedges: 4,
        labels: RadialLabels::Inside,
        mode: RadialMode::Quick,
        wizard: WizardKind::Compact,
        single: true,
        guides: true,
        jump_vertical: true,
        highlight: HighlightKind::Fill,
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS: [Hint; 4] = [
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
        button: Button::Triangle,
        label: "Wheel",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static WHEEL_HINTS: [Hint; 3] = [
    Hint {
        button: Button::LeftStick,
        label: "Aim",
        second: Button::Dpad,
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Close",
        ..Hint::DEFAULT
    },
];
static QUICK_HINTS: [Hint; 3] = [
    Hint {
        button: Button::LeftStick,
        label: "Aim",
        second: Button::Dpad,
    },
    Hint {
        button: Button::Triangle,
        label: "Release to choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Cancel",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const BACK: u32 = action_bit(Action::Back);
const WHEEL: u32 = action_bit(Action::North);
const NEXT: u32 = action_bit(Action::West);
/// A step's picture is taken after its wait and before its input, and the
/// stick and the held buttons of a step are held while it waits.
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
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
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.35,
        press: 0,
        nav: Direction::Right,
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
        nav: Direction::Right,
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
        wait: 0.35,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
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
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: WHEEL,
        nav: Direction::None,
        capture: "structure",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::None,
        capture: "",
        stick_x: 0.8,
        stick_y: -0.2,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: CONFIRM,
        nav: Direction::None,
        capture: "structure-radial",
        stick_x: 0.8,
        stick_y: -0.2,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: NEXT,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: WHEEL,
        nav: Direction::None,
        capture: "structure-vertical",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: NEXT,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: WHEEL,
        nav: Direction::None,
        capture: "structure-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: 0,
        nav: Direction::None,
        capture: "structure-quick",
        stick_x: -0.25,
        stick_y: 0.75,
        hold: WHEEL,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: NEXT,
        ..TourStep::DEFAULT
    },
];
const ICON_PLAY: i32 = 0;
const ICON_MAP: i32 = 1;
const ICON_CAMERA: i32 = 2;
const ICON_PEOPLE: i32 = 3;
const ICON_BOOK: i32 = 4;
const ICON_DISK: i32 = 5;
const ICON_GEAR: i32 = 6;
const ICON_DOOR: i32 = 7;
const ICON_LANTERN: i32 = 8;
const ICON_ROPE: i32 = 9;
const ICON_COMPASS: i32 = 10;
const ICON_FLARE: i32 = 11;
const ICON_FOLDER: i32 = 12;
const ICON_PAGE: i32 = 13;
fn draw_icon(list: &DrawList, icon: i32, box_: Rect, ink: Color) {
    let s = box_.w.min(box_.h);
    let x = box_.cx() - s * 0.5;
    let y = box_.cy() - s * 0.5;
    let cx = box_.cx();
    let cy = box_.cy();
    let t = (s * 0.085).max(2.0);
    let clear = Color::new(ink.r, ink.g, ink.b, 0.0);
    match icon {
        it if it == ICON_PLAY => {
            list.triangle(
                Rect::new(x + s * 0.16, y + s * 0.14, s * 0.72, s * 0.72),
                ink,
                0.0,
                PI * 0.5,
            );
        }
        it if it == ICON_MAP => {
            list.bordered_rect(
                Rect::new(x + s * 0.06, y + s * 0.16, s * 0.88, s * 0.68),
                s * 0.08,
                clear,
                t,
                ink,
            );
            list.line(
                x + s * 0.36,
                y + s * 0.24,
                x + s * 0.36,
                y + s * 0.76,
                t * 0.7,
                ink,
            );
            list.line(
                x + s * 0.64,
                y + s * 0.24,
                x + s * 0.64,
                y + s * 0.76,
                t * 0.7,
                ink,
            );
        }
        it if it == ICON_CAMERA => {
            list.rounded_rect(
                Rect::new(x + s * 0.32, y + s * 0.14, s * 0.36, s * 0.16),
                s * 0.05,
                ink,
            );
            list.bordered_rect(
                Rect::new(x + s * 0.06, y + s * 0.26, s * 0.88, s * 0.58),
                s * 0.1,
                clear,
                t,
                ink,
            );
            list.ring(cx, y + s * 0.55, s * 0.17, t, ink);
        }
        it if it == ICON_PEOPLE => {
            list.circle(cx, y + s * 0.3, s * 0.19, ink);
            list.rounded_rect(
                Rect::new(x + s * 0.14, y + s * 0.56, s * 0.72, s * 0.36),
                s * 0.18,
                ink,
            );
        }
        it if it == ICON_BOOK => {
            list.bordered_rect(
                Rect::new(x + s * 0.14, y + s * 0.1, s * 0.72, s * 0.8),
                s * 0.08,
                clear,
                t,
                ink,
            );
            list.line(
                x + s * 0.32,
                y + s * 0.34,
                x + s * 0.68,
                y + s * 0.34,
                t * 0.8,
                ink,
            );
            list.line(
                x + s * 0.32,
                y + s * 0.52,
                x + s * 0.68,
                y + s * 0.52,
                t * 0.8,
                ink,
            );
        }
        it if it == ICON_DISK => {
            list.bordered_rect(
                Rect::new(x + s * 0.1, y + s * 0.1, s * 0.8, s * 0.8),
                s * 0.1,
                clear,
                t,
                ink,
            );
            list.rounded_rect(
                Rect::new(x + s * 0.3, y + s * 0.1, s * 0.4, s * 0.24),
                s * 0.03,
                ink,
            );
            list.rounded_rect(
                Rect::new(x + s * 0.28, y + s * 0.56, s * 0.44, s * 0.2),
                s * 0.04,
                ink,
            );
        }
        it if it == ICON_GEAR => {
            list.ring(cx, cy, s * 0.28, t, ink);
            for i in 0_i32..6 {
                let angle = i as f32 * PI / 3.0;
                list.line(
                    cx + angle.sin() * s * 0.3,
                    cy - angle.cos() * s * 0.3,
                    cx + angle.sin() * s * 0.44,
                    cy - angle.cos() * s * 0.44,
                    t,
                    ink,
                );
            }
        }
        it if it == ICON_DOOR => {
            list.bordered_rect(
                Rect::new(x + s * 0.1, y + s * 0.1, s * 0.5, s * 0.8),
                s * 0.06,
                clear,
                t,
                ink,
            );
            list.line(x + s * 0.44, cy, x + s * 0.92, cy, t, ink);
            list.line(x + s * 0.76, cy - s * 0.16, x + s * 0.92, cy, t, ink);
            list.line(x + s * 0.76, cy + s * 0.16, x + s * 0.92, cy, t, ink);
        }
        it if it == ICON_LANTERN => {
            list.arc(cx, y + s * 0.26, s * 0.2, t, -PI * 0.5, PI, ink, true);
            list.bordered_rect(
                Rect::new(x + s * 0.3, y + s * 0.3, s * 0.4, s * 0.46),
                s * 0.08,
                clear,
                t,
                ink,
            );
            list.circle(cx, y + s * 0.54, s * 0.08, ink);
            list.rounded_rect(
                Rect::new(x + s * 0.24, y + s * 0.8, s * 0.52, s * 0.1),
                s * 0.03,
                ink,
            );
        }
        it if it == ICON_ROPE => {
            for turn in 0_i32..3 {
                list.bordered_rect(
                    Rect::new(
                        x + s * 0.14,
                        y + s * (0.12 + 0.22 * turn as f32),
                        s * 0.72,
                        s * 0.28,
                    ),
                    s * 0.14,
                    clear,
                    t,
                    ink,
                );
            }
        }
        it if it == ICON_COMPASS => {
            list.ring(cx, cy, s * 0.42, t, ink);
            list.line(cx, cy, cx + s * 0.16, cy - s * 0.2, t * 1.4, ink);
            list.line(
                cx,
                cy,
                cx - s * 0.16,
                cy + s * 0.2,
                t * 1.4,
                ink.with_alpha(0.55),
            );
        }
        it if it == ICON_FLARE => {
            list.line(
                x + s * 0.14,
                y + s * 0.86,
                x + s * 0.5,
                y + s * 0.5,
                t * 1.3,
                ink,
            );
            list.star(x + s * 0.66, y + s * 0.34, s * 0.28, ink, 0.0);
        }
        it if it == ICON_FOLDER => {
            list.rounded_rect(
                Rect::new(x + s * 0.06, y + s * 0.18, s * 0.4, s * 0.2),
                s * 0.06,
                ink,
            );
            list.rounded_rect(
                Rect::new(x + s * 0.06, y + s * 0.28, s * 0.88, s * 0.54),
                s * 0.08,
                ink,
            );
        }
        _ => {
            list.bordered_rect(
                Rect::new(x + s * 0.2, y + s * 0.1, s * 0.6, s * 0.8),
                s * 0.08,
                clear,
                t,
                ink,
            );
            list.line(
                x + s * 0.36,
                y + s * 0.4,
                x + s * 0.64,
                y + s * 0.4,
                t * 0.8,
                ink,
            );
            list.line(
                x + s * 0.36,
                y + s * 0.58,
                x + s * 0.64,
                y + s * 0.58,
                t * 0.8,
                ink,
            );
        }
    }
}

fn wedge(label: &str, description: &str, icon: i32, value: &str, disabled: bool) -> RadialItem {
    RadialItem {
        label: label.to_string(),
        description: description.to_string(),
        value: value.to_string(),
        disabled,
        tag: icon,
        ..RadialItem::default()
    }
}

fn node(label: &str, value: &str, children: Vec<TreeNode>) -> TreeNode {
    TreeNode {
        label: label.to_string(),
        value: value.to_string(),
        children,
        ..TreeNode::default()
    }
}

struct StructurePage {
    context: Context,
    theme: Theme,
    reduced: bool,
    /// the page's own cues
    style: ComponentStyle,
    tree: TreeView,
    list: ListView,
    jump: JumpBar,
    wizard: Wizard,
    accordion: Accordion,
    radial: RadialMenu,
    zone: i32,
    variant: i32,
    status: String,
}

impl StructurePage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            style: ComponentStyle::default(),
            tree: TreeView::default(),
            list: ListView::default(),
            jump: JumpBar::default(),
            wizard: Wizard::default(),
            accordion: Accordion::default(),
            radial: RadialMenu::default(),
            zone: ZONE_TREE,
            variant: 0,
            status: String::new(),
        };
        this.build_tree();
        this.build_list();
        this.wizard.set_steps(vec![
            WizardStep {
                label: "Profile".to_string(),
                caption: "Name".to_string(),
                ..WizardStep::default()
            },
            WizardStep {
                label: "Display".to_string(),
                caption: "4K HDR".to_string(),
                ..WizardStep::default()
            },
            WizardStep {
                label: "Sound".to_string(),
                caption: "Optional".to_string(),
                ..WizardStep::default()
            },
            WizardStep {
                label: "Network".to_string(),
                caption: "No signal".to_string(),
                error: true,
                ..WizardStep::default()
            },
            WizardStep {
                label: "Finish".to_string(),
                caption: "".to_string(),
                ..WizardStep::default()
            },
        ]);
        this.wizard.set_step(1, true);
        this.accordion.set_sections(vec![AccordionSection { title: "Saving".to_string(), value: "3 slots".to_string(), body: "The game saves at every lantern you light. Each journey keeps three slots, and the newest autosave is never overwritten by hand.".to_string(), ..AccordionSection::default() }, AccordionSection { title: "Party".to_string(), value: "3 friends".to_string(), body: "".to_string(), height: 132.0, ..AccordionSection::default() }, AccordionSection { title: "Controls".to_string(), value: "".to_string(), body: "Every action can be moved to another button. Holding Options for two seconds brings back the layout the game shipped with.".to_string(), ..AccordionSection::default() }, AccordionSection { title: "Online play".to_string(), value: "Sign in".to_string(), body: "Sign in to see who is playing.".to_string(), height: 0.0, disabled: true, ..AccordionSection::default() }, AccordionSection { title: "Accessibility".to_string(), value: "".to_string(), body: "Reduce motion, larger text and a high-contrast theme are in Options. They apply to every screen at once.".to_string(), ..AccordionSection::default() }]);

        this.accordion.set_open(0, true, true);
        this.radial.icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, item: &RadialItem, _: i32, _: f32, ink: Color| {
                draw_icon(canvas.list, item.tag, box_, ink);
            },
        ));

        this.restyle(default_theme(), false);
        this
    }

    fn build_tree(&mut self) {
        let mut library = node(
            "Library",
            "",
            vec![
                node("Recently played", "12", Vec::new()),
                node(
                    "Favourites",
                    "",
                    vec![
                        node("Tidewater", "63 h", Vec::new()),
                        node("Glass Orchard", "12 h", Vec::new()),
                        node("Paper Kites", "23 h", Vec::new()),
                    ],
                ),
                node(
                    "Collections",
                    "",
                    vec![
                        node("Cosy evenings", "8", Vec::new()),
                        node("Couch co-op", "5", Vec::new()),
                        node("Finished", "14", Vec::new()),
                    ],
                ),
            ],
        );
        library.expanded = true;
        let saves = node(
            "Saves",
            "",
            vec![
                node(
                    "Tidewater",
                    "",
                    vec![
                        node("Slot 1", "63 h", Vec::new()),
                        node("Slot 2", "4 h", Vec::new()),
                    ],
                ),
                node(
                    "Ember and Ash",
                    "",
                    vec![node("Autosave", "96 h", Vec::new())],
                ),
            ],
        );
        let captures = node(
            "Captures",
            "",
            vec![
                node("Screenshots", "48", Vec::new()),
                node("Clips", "7", Vec::new()),
            ],
        );
        let mut add_ons = node("Add-ons", "", Vec::new());
        add_ons.badge = "NEW".to_string();
        let mut network = node("Network play", "Offline", Vec::new());
        network.disabled = true;
        self.tree.set_nodes(vec![
            library.clone(),
            saves.clone(),
            captures.clone(),
            add_ons.clone(),
            network.clone(),
        ]);
    }

    /// The catalogue's titles, three editions of each so the list is long,
    /// sorted; the jump bar's letters come from what the list holds.
    fn build_list(&mut self) {
        const EDITIONS: [&str; 3] = ["", " II", " Remastered"];
        let mut items: Vec<ListItem> = Vec::new();
        for i in 0..self.context.catalog.size() {
            let title = self.context.catalog.at(i);
            for &edition in &EDITIONS {
                let item = ListItem {
                    title: format!("{}{}", title.title, edition),
                    subtitle: title.genre.to_string(),
                    ..ListItem::default()
                };
                items.push(item);
            }
        }
        crate::order(&mut items, |a: &ListItem, b: &ListItem| -> bool {
            a.title < b.title
        });
        self.list.set_items(items);
        let mut letters = JumpBar::alphabet();
        for entry in &mut letters {
            entry.enabled = self.first_row(&entry.label) >= 0;
        }
        self.jump.set_entries(letters);
        self.follow_list(true);
    }

    /// The first row whose title starts with a letter, or -1.
    fn first_row(&self, letter: &str) -> i32 {
        let items = self.list.items();
        for i in 0..items.len() {
            if !letter.is_empty()
                && !items[i].title.is_empty()
                && items[i].title.as_bytes()[0] == letter.as_bytes()[0]
            {
                return i as i32;
            }
        }
        -1
    }

    /// The list moved by itself: the bar shows the letter it is on.
    fn follow_list(&mut self, snap: bool) {
        if self.list.items().is_empty() {
            return;
        }
        let title = &self.list.items()[self.list.focus() as usize].title;
        self.jump.set_current(self.jump.find(&title[..1]), snap);
    }

    /// Every variant starts from the components' defaults, so what it does not
    /// name is the default. State (focus, what is open, the step) is left alone.
    fn apply_variant(&mut self) {
        let now = VARIANTS[self.variant as usize];
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut self.style);
        // ---- the tree ----
        let mut tree = TreeStyle::default();
        themed(&mut tree.base);
        tree.icon_width = 26.0;
        tree.guides = now.guides;
        tree.highlight.kind = now.highlight;
        tree.panel = self.variant != 0;
        tree.exits.right = true;
        self.tree.style = tree;
        self.tree
            .set_bounds(Rect::new(TREE_X, TOP, TREE_WIDTH, HEIGHT));
        // ---- the list and its index ----
        let mut rows = ListStyle::default();
        themed(&mut rows.base);
        rows.row_height = 68.0;
        rows.gap = 4.0;
        rows.title_size = 24.0;
        rows.subtitle_size = 19.0;
        rows.padding = 18.0;
        rows.scroll_thumb = false; // the jump bar is its scroll indicator
        rows.highlight.kind = now.highlight;
        rows.entrance_step = 0.02;
        self.list.style = rows;
        self.list.set_items(self.list.items().to_vec());
        let mut index = JumpBarStyle::default();
        themed(&mut index.base);
        index.vertical = now.jump_vertical;
        index.wrap = self.variant == 2;
        if now.jump_vertical {
            index.thickness = STRIP_WIDTH - 8.0;
            index.text_size = 17.0;
            index.exits.left = true;
            index.exits.right = true;
            let width = LIST_WIDTH - STRIP_WIDTH - STRIP_GAP;
            self.list.set_bounds(Rect::new(LIST_X, TOP, width, HEIGHT));
            self.jump.set_bounds(Rect::new(
                LIST_X + width + STRIP_GAP,
                TOP,
                STRIP_WIDTH,
                HEIGHT,
            ));
        } else {
            index.item_size = 18.0;
            index.text_size = 16.0;
            index.magnify = 1.2;
            index.bubble = JumpBubble::After;
            index.exits.down = true;
            index.exits.left = true;
            index.exits.right = true;
            self.jump
                .set_bounds(Rect::new(LIST_X, TOP, LIST_WIDTH, 44.0));
            self.list
                .set_bounds(Rect::new(LIST_X, TOP + 60.0, LIST_WIDTH, HEIGHT - 60.0));
        }
        index.track = self.variant != 2;
        index.on_page = true;
        self.jump.style = index;
        // ---- the wizard ----
        let mut steps = WizardStyle::default();
        themed(&mut steps.base);
        steps.kind = now.wizard;
        steps.buttons = true;
        steps.exits.left = true;
        // The accordion keeps room at its right for its scroll thumb, so
        // the thumb stays inside the safe area.
        let folds_width = RIGHT_WIDTH - THUMB_ROOM;
        let mut wizard = Rect::new(RIGHT_X, TOP, RIGHT_WIDTH, 196.0);
        let mut accordion = Rect::new(RIGHT_X, TOP + 256.0, folds_width, HEIGHT - 256.0);
        if now.wizard == WizardKind::Vertical {
            steps.button_width = 136.0;
            steps.exits.right = true;
            wizard = Rect::new(RIGHT_X, TOP, 290.0, HEIGHT);
            accordion = Rect::new(RIGHT_X + 330.0, TOP, folds_width - 330.0, HEIGHT);
        } else {
            steps.exits.down = true;
            if now.wizard == WizardKind::Compact {
                steps.button_width = 150.0;
                wizard = Rect::new(RIGHT_X, TOP, RIGHT_WIDTH, 72.0);
                accordion = Rect::new(RIGHT_X, TOP + 132.0, RIGHT_WIDTH, HEIGHT - 132.0);
            }
        }
        self.wizard.style = steps.clone();
        self.wizard.set_bounds(wizard);
        // ---- the accordion ----
        let mut folds = AccordionStyle::default();
        themed(&mut folds.base);
        folds.single = now.single;
        folds.highlight.kind = now.highlight;
        folds.exits.left = true;
        folds.exits.up = now.wizard != WizardKind::Vertical;
        folds.header_height = 62.0;
        folds.gap = 8.0;
        folds.title_size = 24.0;
        folds.body_size = 21.0;
        if self.variant == 1 {
            folds.cards = false;
            folds.dividers = true;
            folds.chevron = AccordionChevron::Leading;
            folds.padding = 16.0;
        } else if self.variant == 2 {
            folds.cards = false;
            folds.panel = true;
            folds.dividers = true;
        }
        self.accordion.style = folds;
        self.accordion.set_bounds(accordion);
        self.accordion.measure(&self.context.fonts);
        // ---- the wheel ----
        let mut wheel = RadialStyle::default();
        themed(&mut wheel.base);
        wheel.mode = now.mode;
        wheel.labels = now.labels;
        let mut items: Vec<RadialItem>;
        if now.mode == RadialMode::Quick {
            // A weapon wheel: few, large wedges that hold their own labels.
            wheel.radius = 290.0;
            wheel.thickness = 150.0;
            wheel.hub_radius = 118.0;
            wheel.gap = 12.0;
            wheel.title_size = 26.0;
            wheel.description_size = 18.0;
            items = vec![
                wedge("Lantern", "Lights the path", ICON_LANTERN, "", false),
                wedge("Rope", "Down any ledge", ICON_ROPE, "3 left", false),
                wedge("Compass", "Points to camp", ICON_COMPASS, "", false),
                wedge("Flare", "Calls friends", ICON_FLARE, "None left", true),
            ];
        } else {
            items = vec![
                wedge("Resume", "Back to Lantern Pass", ICON_PLAY, "", false),
                wedge("Map", "The charted valley", ICON_MAP, "", false),
                wedge("Camera", "Photo mode", ICON_CAMERA, "12 shots", false),
                wedge(
                    "Party",
                    "Invite friends",
                    ICON_PEOPLE,
                    "Sign in to use",
                    true,
                ),
                wedge("Journal", "Notes and sketches", ICON_BOOK, "", false),
                wedge("Saves", "Slot 2, chapter 8", ICON_DISK, "", false),
                wedge("Options", "Sound and display", ICON_GEAR, "", false),
                wedge("Quit", "To the title screen", ICON_DOOR, "", false),
            ];
            items.last_mut().unwrap().accent = self.theme.danger;
            if now.wedges < items.len() as i32 {
                items.truncate(now.wedges as usize);
            }
        }
        let pointed = self.radial.focus();
        self.radial.style = wheel;
        if self.radial.items().len() as i32 != now.wedges {
            self.radial.set_items(items);
        } else {
            // Only the theme changed: keep what is pointed at, refresh colours.
            for i in 0..now.wedges {
                self.radial.item(i).accent = items[i as usize].accent;
            }
            self.radial.set_focus(pointed);
        }
        self.radial
            .set_bounds(Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT));
        self.set_zone(self.zone);
    }

    fn set_zone(&mut self, zone: i32) {
        self.zone = zone;
        self.tree.set_active(self.zone == ZONE_TREE);
        self.list.set_active(self.zone == ZONE_LIST);
        self.jump.set_focused(self.zone == ZONE_JUMP);
        self.wizard.set_focused(self.zone == ZONE_WIZARD);
        self.accordion.set_active(self.zone == ZONE_ACCORDION);
    }

    fn zone_x(&self, zone: i32) -> f32 {
        match zone {
            ZONE_TREE => self.tree.bounds().cx(),
            ZONE_LIST => self.list.bounds().cx(),
            ZONE_JUMP => self.jump.bounds().cx(),
            ZONE_WIZARD => self.wizard.bounds().cx(),
            _ => self.accordion.bounds().cx(),
        }
    }

    fn go(&mut self, zone: i32, feedback: &mut Feedback) {
        self.set_zone(zone);
        play_cue(
            feedback,
            &self.style,
            self.style.sounds.move_,
            self.zone_x(zone),
            1.0,
            1.0,
        );
    }

    fn say(&mut self, who: &str, what: &str, detail: &str) {
        self.status = format!("{}  ·  {}", who, what);
        if !detail.is_empty() {
            self.status.push_str(&format!("  ·  {}", detail));
        }
    }

    fn name(event: Event) -> &'static str {
        match event {
            Event::Moved => "Event::moved",
            Event::Changed => "Event::changed",
            Event::Activated => "Event::activated",
            Event::Cancelled => "Event::cancelled",
            Event::Refused => "Event::refused",
            _ => "",
        }
    }

    fn update_wheel(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        // The quick wheel lives as long as Triangle is down.
        if VARIANTS[self.variant as usize].mode == RadialMode::Quick {
            self.radial.set_held(input.is_held(Action::North));
        }
        let event = self.radial.handle(input, feedback);
        if event != Event::None {
            let label = self.radial.items()[self.radial.focus() as usize]
                .label
                .clone();
            self.say("RadialMenu", Self::name(event), &label);
        }
    }

    fn update_zone(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let now = VARIANTS[self.variant as usize];
        let upright = now.wizard == WizardKind::Vertical;
        match self.zone {
            ZONE_TREE => {
                let event = self.tree.handle(input, feedback);
                if event != Event::None {
                    let label = self.tree.node_mut(self.tree.focus()).label.clone();
                    self.say("TreeView", Self::name(event), &label);
                } else if self.tree.exit() == Direction::Right {
                    self.go(
                        if now.jump_vertical {
                            ZONE_LIST
                        } else {
                            ZONE_JUMP
                        },
                        feedback,
                    );
                }
            }
            ZONE_LIST => {
                if input.nav == Direction::Left {
                    self.go(ZONE_TREE, feedback);
                } else if input.nav == Direction::Right {
                    self.go(
                        if now.jump_vertical {
                            ZONE_JUMP
                        } else {
                            ZONE_WIZARD
                        },
                        feedback,
                    );
                } else if input.nav == Direction::Up && !now.jump_vertical && self.list.focus() == 0
                {
                    self.go(ZONE_JUMP, feedback);
                } else {
                    let event = self.list.handle(input, feedback);
                    if event == Event::Moved {
                        self.follow_list(false);
                    }
                    if event != Event::None {
                        let title = self.list.items()[self.list.focus() as usize].title.clone();
                        self.say("ListView", Self::name(event), &title);
                    }
                }
            }
            ZONE_JUMP => {
                let event = self.jump.handle(input, feedback);
                if event == Event::Changed {
                    // The bar only reports the letter: scrolling there is ours.
                    let row = self.first_row(self.jump.label());
                    if row >= 0 {
                        self.list.set_focus(row, false);
                    }
                }
                if event != Event::None {
                    self.say(
                        "JumpBar",
                        Self::name(event),
                        &format!("label() = \"{}\"", self.jump.label()),
                    );
                } else if self.jump.exit() == Direction::Left {
                    self.go(
                        if now.jump_vertical {
                            ZONE_LIST
                        } else {
                            ZONE_TREE
                        },
                        feedback,
                    );
                } else if self.jump.exit() == Direction::Right {
                    self.go(ZONE_WIZARD, feedback);
                } else if self.jump.exit() == Direction::Down {
                    self.go(ZONE_LIST, feedback);
                }
            }
            ZONE_WIZARD => {
                let event = self.wizard.handle(input, feedback);
                if event == Event::Changed || event == Event::Activated {
                    // Passing the step that reported a problem resolves it.
                    self.wizard.set_error(3, self.wizard.step() <= 3);
                    self.wizard.step_at(3).caption = (if self.wizard.step() <= 3 {
                        "No signal"
                    } else {
                        "Wi-Fi"
                    })
                    .to_string();
                }
                if event != Event::None {
                    let text =
                        format!("step() = {} of {}", self.wizard.step(), self.wizard.count());
                    self.say("Wizard", Self::name(event), &text);
                } else if self.wizard.exit() == Direction::Left {
                    self.go(
                        if now.jump_vertical {
                            ZONE_JUMP
                        } else {
                            ZONE_LIST
                        },
                        feedback,
                    );
                } else if self.wizard.exit() == Direction::Down
                    || self.wizard.exit() == Direction::Right
                {
                    self.go(ZONE_ACCORDION, feedback);
                }
            }
            _ => {
                let event = self.accordion.handle(input, feedback);
                if event != Event::None {
                    let title = self.accordion.sections()[self.accordion.focus() as usize]
                        .title
                        .clone();
                    self.say("Accordion", Self::name(event), &title);
                } else if self.accordion.exit() == Direction::Up {
                    self.go(ZONE_WIZARD, feedback);
                } else if self.accordion.exit() == Direction::Left {
                    self.go(
                        if upright {
                            ZONE_WIZARD
                        } else if now.jump_vertical {
                            ZONE_JUMP
                        } else {
                            ZONE_LIST
                        },
                        feedback,
                    );
                }
            }
        }
    }

    fn draw_party(&self, canvas: &Canvas<'_>, area: Rect) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        const NAMES: [&str; 3] = ["Mara", "Oskar", "Lin"];
        const DOING: [&str; 3] = ["In Tidewater", "In the store", "Away"];
        let gap: f32 = 16.0;
        let width = (area.w - 2.0 * gap) / 3.0;
        // Beside the picture when there is room, under it in a narrow column.
        let stacked = width < 170.0;
        let art = (area.h - (if stacked { 30.0 } else { 0.0 })).min(64.0);
        let on_surface = self.accordion.style.cards || self.accordion.style.panel;
        let strong = if on_surface {
            self.theme.text
        } else {
            paint.page_text()
        };
        let quiet = if on_surface {
            self.theme.text_muted
        } else {
            paint.page_text_muted()
        };
        for i in 0_i32..3 {
            let x = area.x + i as f32 * (width + gap);
            let cover = Rect::new(x, area.y + 4.0, art, art);
            let title = self.context.catalog.at((i + 1) as usize);
            let radius = self.theme.radius.min(art * 0.5);
            if title.cover != 0 {
                canvas.list.image(
                    title.cover,
                    cover,
                    CANVAS_UV,
                    Color::rgb(0xffffff, 1.0),
                    radius,
                );
            } else {
                canvas
                    .list
                    .gradient_rect(cover, radius, title.mid, title.dark);
            }
            if stacked {
                paint.label(
                    &fit_label(&paint, NAMES[i as usize], 20.0, width),
                    x,
                    cover.y + art + 26.0,
                    20.0,
                    strong,
                    Align::Left,
                );
                continue;
            }
            let text = x + art + 14.0;
            let room = (width - art - 14.0).max(40.0);
            paint.label(
                &fit_label(&paint, NAMES[i as usize], 22.0, room),
                text,
                cover.y + 28.0,
                22.0,
                strong,
                Align::Left,
            );
            paint.body(
                &fit_body(&paint, DOING[i as usize], 18.0, room),
                text,
                cover.y + 54.0,
                18.0,
                quiet,
                Align::Left,
            );
        }
    }
}

impl Page for StructurePage {
    fn title(&self) -> &'static str {
        "Structure"
    }

    fn summary(&self) -> &'static str {
        "TreeView, JumpBar, Wizard, Accordion, RadialMenu"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.tree.enter();
        self.list.enter();
        self.accordion.enter();
        self.radial.dismiss();
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        if self.radial.is_open() {
            self.update_wheel(input, feedback);
        } else if input.is_pressed(Action::North) {
            self.radial.open(feedback);
            self.say("RadialMenu", "open()", "");
        } else if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant();
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else {
            self.update_zone(input, feedback);
        }
        self.tree.update(dt);
        self.list.update(dt);
        self.jump.update(dt);
        self.wizard.update(dt);
        self.accordion.update(dt);
        self.radial.update(dt);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let caption = |text: &str, x: f32, y: f32, active: bool| {
            paint.label(
                text,
                x,
                y,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
        };
        caption("TreeView", TREE_X, CAPTION_Y, self.zone == ZONE_TREE);
        caption(
            "ListView driven by a JumpBar",
            LIST_X,
            CAPTION_Y,
            self.zone == ZONE_LIST || self.zone == ZONE_JUMP,
        );
        caption(
            "Wizard",
            self.wizard.bounds().x,
            CAPTION_Y,
            self.zone == ZONE_WIZARD,
        );
        caption(
            "Accordion",
            self.accordion.bounds().x,
            self.accordion.bounds().y - 24.0,
            self.zone == ZONE_ACCORDION,
        );
        self.tree.draw_with(
            canvas,
            Some(&|canvas: &Canvas<'_>,
                   box_: Rect,
                   _: &TreeNode,
                   index: i32,
                   _: f32,
                   ink: Color| {
                let size: f32 = 26.0;
                draw_icon(
                    canvas.list,
                    if self.tree.child_count(index) > 0 {
                        ICON_FOLDER
                    } else {
                        ICON_PAGE
                    },
                    Rect::new(box_.x, box_.cy() - size * 0.5, size, size),
                    ink,
                );
            }),
        );
        self.list.draw(canvas);
        self.jump.draw(canvas); // after the list: its bubble floats over the rows
        self.wizard.draw(canvas);
        self.accordion.draw_with(
            canvas,
            Some(
                &|canvas: &Canvas<'_>, area: Rect, _: &AccordionSection, _: i32, _: f32| {
                    self.draw_party(canvas, area)
                },
            ),
        );
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 22.0, PAGE_AREA.w),
                PAGE_AREA.x,
                STATUS_Y,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        self.radial.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if !self.radial.is_open() {
            return &HINTS;
        }
        if VARIANTS[self.variant as usize].mode == RadialMode::Quick {
            return &QUICK_HINTS;
        }
        &WHEEL_HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_structure_page(context: &Context) -> Box<dyn Page> {
    Box::new(StructurePage::new(context))
}
