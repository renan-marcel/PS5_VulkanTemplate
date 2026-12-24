// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the components that move the player between places.
//!
//! A small "console shell" built from the five navigation components: a rail
//! at the left (SideNav), the path to where the player is (Breadcrumb), tabs
//! whose content slides with TabBar::active_value(), a shelf of pages with its
//! position under it (PageDots), and a context menu on whatever has the focus
//! (Menu, Triangle). The page only moves the focus between the three regions
//! and turns what the components report into the path and the status line.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, cubic_out, lerp};
use crate::demo::catalog::Item;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::breadcrumb::{Breadcrumb, CrumbSeparator};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, default_theme,
    fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::menu::{Menu, MenuItem, MenuSide};
use crate::ui::components::page_dots::{PageDots, PageDotsKind};
use crate::ui::components::sidenav::{NavEntry, SideNav};
use crate::ui::components::tabs::{TabBar, TabItem, TabKind, TabWidth};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::{Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::PI;

const RAIL_TOP: f32 = 246.0;
const RAIL_HEIGHT: f32 = 694.0;
/// between the rail and the content
const CONTENT_GAP: f32 = 34.0;
const RIGHT: f32 = PAGE_AREA.x + PAGE_AREA.w;
const CRUMB_Y: f32 = 246.0;
const CRUMB_HEIGHT: f32 = 40.0;
const CRUMB_WIDTH: f32 = 520.0;
const TABS_Y: f32 = 302.0;
const TABS_HEIGHT: f32 = 56.0;
const PANEL_Y: f32 = 378.0;
const PANEL_HEIGHT: f32 = 232.0;
const CAPTION_BASELINE: f32 = 650.0;
const STRIP_Y: f32 = 666.0;
const STRIP_HEIGHT: f32 = 190.0;
const DOTS_Y: f32 = 876.0;
const DOTS_HEIGHT: f32 = 36.0;
const CARD_GAP: f32 = 20.0;
/// room around a clip for rings and shadows
const BLEED: f32 = 16.0;
const PER_PAGE: i32 = 3;
const PAGES: i32 = 5;
const CARDS: i32 = PER_PAGE * PAGES;
const TABS: i32 = 5;
const ROOT: &str = "Hearth";
const ICON_HOME: i32 = 0;
const ICON_GRID: i32 = 1;
const ICON_BAG: i32 = 2;
const ICON_PEOPLE: i32 = 3;
const ICON_BUBBLE: i32 = 4;
const ICON_DOWNLOAD: i32 = 5;
const ICON_GEAR: i32 = 6;
const ICON_RAIL: i32 = 7;
const ICON_PLAY: i32 = 8;
const ICON_STAR: i32 = 9;
const ICON_MOVE: i32 = 10;
const ICON_CROSS: i32 = 11;
const ICON_LENS: i32 = 12;
fn draw_icon(list: &DrawList, icon: i32, box_: Rect, ink: Color) {
    let s = box_.w.min(box_.h);
    let x = box_.cx() - s * 0.5;
    let y = box_.cy() - s * 0.5;
    let cx = box_.cx();
    let cy = box_.cy();
    let t = (s * 0.09).max(2.0);
    match icon {
        it if it == ICON_HOME => {
            list.triangle(
                Rect::new(x + s * 0.04, y + s * 0.06, s * 0.92, s * 0.44),
                ink,
                0.0,
                0.0,
            );
            list.rounded_rect(
                Rect::new(x + s * 0.2, y + s * 0.5, s * 0.6, s * 0.42),
                s * 0.06,
                ink,
            );
        }
        it if it == ICON_GRID => {
            for i in 0_i32..4 {
                list.rounded_rect(
                    Rect::new(
                        x + s * (if i % 2 == 0 { 0.08 } else { 0.56 }),
                        y + s * (if i < 2 { 0.08 } else { 0.56 }),
                        s * 0.36,
                        s * 0.36,
                    ),
                    s * 0.08,
                    ink,
                );
            }
        }
        it if it == ICON_BAG => {
            list.arc(cx, y + s * 0.4, s * 0.24, t, -PI * 0.5, PI, ink, true);
            list.rounded_rect(
                Rect::new(x + s * 0.1, y + s * 0.38, s * 0.8, s * 0.56),
                s * 0.1,
                ink,
            );
        }
        it if it == ICON_PEOPLE => {
            list.circle(cx, y + s * 0.28, s * 0.2, ink);
            list.rounded_rect(
                Rect::new(x + s * 0.12, y + s * 0.56, s * 0.76, s * 0.38),
                s * 0.19,
                ink,
            );
        }
        it if it == ICON_BUBBLE => {
            list.rounded_rect(
                Rect::new(x + s * 0.04, y + s * 0.1, s * 0.92, s * 0.6),
                s * 0.16,
                ink,
            );
            list.triangle(
                Rect::new(x + s * 0.18, y + s * 0.62, s * 0.3, s * 0.28),
                ink,
                0.0,
                PI,
            );
        }
        it if it == ICON_DOWNLOAD => {
            list.line(cx, y + s * 0.08, cx, y + s * 0.6, t, ink);
            list.line(cx - s * 0.22, y + s * 0.4, cx, y + s * 0.62, t, ink);
            list.line(cx + s * 0.22, y + s * 0.4, cx, y + s * 0.62, t, ink);
            list.line(x + s * 0.12, y + s * 0.9, x + s * 0.88, y + s * 0.9, t, ink);
        }
        it if it == ICON_GEAR => {
            list.ring(cx, cy, s * 0.3, t, ink);
            for i in 0_i32..6 {
                let angle = i as f32 * PI / 3.0;
                list.line(
                    cx + angle.sin() * s * 0.32,
                    cy - angle.cos() * s * 0.32,
                    cx + angle.sin() * s * 0.46,
                    cy - angle.cos() * s * 0.46,
                    t,
                    ink,
                );
            }
        }
        it if it == ICON_RAIL => {
            list.bordered_rect(
                Rect::new(x + s * 0.04, y + s * 0.14, s * 0.92, s * 0.72),
                s * 0.12,
                Color::new(ink.r, ink.g, ink.b, 0.0),
                t,
                ink,
            );
            list.rounded_rect(
                Rect::new(x + s * 0.2, y + s * 0.3, s * 0.14, s * 0.4),
                s * 0.04,
                ink,
            );
        }
        it if it == ICON_PLAY => {
            list.triangle(
                Rect::new(x + s * 0.16, y + s * 0.16, s * 0.68, s * 0.68),
                ink,
                0.0,
                PI * 0.5,
            );
        }
        it if it == ICON_STAR => {
            list.star(cx, cy, s * 0.48, ink, 0.0);
        }
        it if it == ICON_MOVE => {
            list.line(x + s * 0.1, cy, x + s * 0.86, cy, t, ink);
            list.line(x + s * 0.6, cy - s * 0.26, x + s * 0.88, cy, t, ink);
            list.line(x + s * 0.6, cy + s * 0.26, x + s * 0.88, cy, t, ink);
        }
        it if it == ICON_CROSS => {
            list.line(x + s * 0.2, y + s * 0.2, x + s * 0.8, y + s * 0.8, t, ink);
            list.line(x + s * 0.8, y + s * 0.2, x + s * 0.2, y + s * 0.8, t, ink);
        }
        _ => {
            list.ring(cx, cy, s * 0.42, t, ink);
            list.circle(cx, cy, s * 0.16, ink);
        }
    }
}

const ACTION_OPEN: i32 = 0;
const ACTION_PIN: i32 = 1;
const ACTION_RAIL: i32 = 2;
const ACTION_MOVE: i32 = 3;
const ACTION_REMOVE: i32 = 4;
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    tabs: TabKind,
    tab_width: TabWidth,
    tab_glyphs: bool,
    expanded: bool,
    rail: HighlightKind,
    dots: PageDotsKind,
    auto_advance: f32,
    separator: CrumbSeparator,
    chips: bool,
    max_segments: i32,
    menu: HighlightKind,
    scrim: f32,
}

static VARIANTS: [Variant; 4] = [
    Variant {
        name: "Pill · open rail · dots",
        tabs: TabKind::Pill,
        tab_width: TabWidth::Fit,
        tab_glyphs: false,
        expanded: true,
        rail: HighlightKind::Tint,
        dots: PageDotsKind::Dots,
        auto_advance: 0.0,
        separator: CrumbSeparator::Chevron,
        chips: false,
        max_segments: 0,
        menu: HighlightKind::Tint,
        scrim: 0.0,
    },
    Variant {
        name: "Underline · icon rail · timed dashes",
        tabs: TabKind::Underline,
        tab_width: TabWidth::Fit,
        tab_glyphs: false,
        expanded: false,
        rail: HighlightKind::Bar,
        dots: PageDotsKind::Dashes,
        auto_advance: 6.0,
        separator: CrumbSeparator::Slash,
        chips: false,
        max_segments: 0,
        menu: HighlightKind::Bar,
        scrim: 0.0,
    },
    Variant {
        name: "Segmented · open rail · numbers",
        tabs: TabKind::Segmented,
        tab_width: TabWidth::Fill,
        tab_glyphs: false,
        expanded: true,
        rail: HighlightKind::Fill,
        dots: PageDotsKind::Numbers,
        auto_advance: 0.0,
        separator: CrumbSeparator::Dot,
        chips: false,
        max_segments: 3,
        menu: HighlightKind::Fill,
        scrim: 0.4,
    },
    Variant {
        name: "Boxed · icon rail · timed dots",
        tabs: TabKind::Boxed,
        tab_width: TabWidth::Equal,
        tab_glyphs: true,
        expanded: false,
        rail: HighlightKind::Ring,
        dots: PageDotsKind::Dots,
        auto_advance: 6.0,
        separator: CrumbSeparator::Chevron,
        chips: true,
        max_segments: 0,
        menu: HighlightKind::Glow,
        scrim: 0.0,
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
        label: "Open",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Menu",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static MENU_HINTS: [Hint; 3] = [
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
        button: Button::Circle,
        label: "Close",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const BACK: u32 = action_bit(Action::Back);
const MENU: u32 = action_bit(Action::North);
const NEXT: u32 = action_bit(Action::West);
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.6,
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
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        capture: "navigation",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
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
        wait: 0.35,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: MENU,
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
        wait: 0.6,
        press: 0,
        nav: Direction::Down,
        capture: "navigation-menu",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: NEXT,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: NEXT,
        nav: Direction::None,
        capture: "navigation-underline",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: NEXT,
        nav: Direction::None,
        capture: "navigation-segmented",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: MENU,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: BACK,
        nav: Direction::None,
        capture: "navigation-boxed",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: NEXT,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Region {
    #[default]
    Rail,
    Tabs,
    Shelf,
}

struct NavigationPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    rail: SideNav,
    tabs: TabBar,
    crumbs: Breadcrumb,
    dots: PageDots,
    menu: Menu,
    card_ring: Highlight,
    card_style: ComponentStyle,
    region: Region,
    /// the focused card on the shelf
    card: i32,
    /// the card whose title is the last segment of the path
    opened: i32,
    variant: i32,
    clock: f32,
    /// since the rail's current place changed
    swap_age: f32,
    ring_width: f32,
    shelf_focus: Spring,
    edge: Pulse,
    status: String,
}

impl NavigationPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            rail: SideNav::default(),
            tabs: TabBar::default(),
            crumbs: Breadcrumb::default(),
            dots: PageDots::default(),
            menu: Menu::default(),
            card_ring: Highlight::default(),
            card_style: ComponentStyle::default(),
            region: Region::Rail,
            card: 0,
            opened: -1,
            variant: 0,
            clock: 0.0,
            swap_age: 10.0,
            ring_width: 0.0,
            shelf_focus: Spring::default(),
            edge: Pulse::default(),
            status: String::new(),
        };
        let entry = |label: &str, icon: i32| -> NavEntry {
            NavEntry {
                label: label.to_string(),
                tag: icon,
                ..NavEntry::default()
            }
        };
        let mut entries = vec![
            entry("Home", ICON_HOME),
            entry("Library", ICON_GRID),
            entry("Store", ICON_BAG),
            entry("Friends", ICON_PEOPLE),
        ];
        entries.last_mut().unwrap().section = "Social".to_string();
        entries.push(entry("Messages", ICON_BUBBLE));
        entries.last_mut().unwrap().badge = "3".to_string();
        entries.push(entry("Downloads", ICON_DOWNLOAD));
        entries.last_mut().unwrap().separator = true;
        entries.push(entry("Settings", ICON_GEAR));
        entries.push(entry("Collapse", ICON_RAIL));
        entries.last_mut().unwrap().action = true; // it folds the rail; it is not a place
        this.rail.set_entries(entries);
        this.rail.style.footer = true;
        this.rail.style.expanded_width = 290.0;
        this.rail.icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, item: &NavEntry, _: i32, _: f32, ink: Color| {
                draw_icon(canvas.list, item.tag, box_, ink);
            },
        ));
        this.rail
            .set_bounds(Rect::new(PAGE_AREA.x, RAIL_TOP, 0.0, RAIL_HEIGHT));
        this.tabs.set_tabs(vec![
            TabItem {
                label: "Overview".to_string(),
                badge: 0,
                disabled: false,
                tag: ICON_GRID,
            },
            TabItem {
                label: "Saves".to_string(),
                badge: 3,
                disabled: false,
                tag: ICON_DOWNLOAD,
            },
            TabItem {
                label: "Trophies".to_string(),
                badge: 0,
                disabled: false,
                tag: ICON_STAR,
            },
            TabItem {
                label: "Add-ons".to_string(),
                badge: 12,
                disabled: false,
                tag: ICON_BAG,
            },
            TabItem {
                label: "Captures".to_string(),
                badge: 0,
                disabled: false,
                tag: ICON_LENS,
            },
        ]);
        this.tabs.glyph = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, item: &TabItem, _: i32, _: f32, ink: Color| {
                draw_icon(
                    canvas.list,
                    item.tag,
                    Rect::new(box_.x, box_.cy() - box_.w * 0.5, box_.w, box_.w),
                    ink,
                );
            },
        ));
        this.tabs.set_focused(false);
        this.dots.set_count(PAGES);
        let item = |label: &str, shortcut: &str, action: i32| -> MenuItem {
            MenuItem {
                label: label.to_string(),
                shortcut: shortcut.to_string(),
                tag: action,
                ..MenuItem::default()
            }
        };
        let mut items: Vec<MenuItem> = Vec::new();
        items.push(item("Open", "", ACTION_OPEN));
        items.push(item("Pin to home", "", ACTION_PIN));
        items.last_mut().unwrap().checkable = true;
        items.push(item("Compact rail", "", ACTION_RAIL));
        items.last_mut().unwrap().checkable = true;
        items.push(MenuItem::default());
        items.last_mut().unwrap().separator = true;
        items.push(item("Move to...", "Soon", ACTION_MOVE));
        items.last_mut().unwrap().disabled = true;
        items.push(item("Remove", "Hold", ACTION_REMOVE));
        items.last_mut().unwrap().danger = true;
        this.menu.set_items(items);
        this.menu.style.glyph_width = 24.0;
        this.menu.style.row_height = 54.0;
        this.menu.glyph = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, entry: &MenuItem, _: i32, _: f32, ink: Color| {
                const ICONS: [i32; 5] = [ICON_PLAY, ICON_STAR, ICON_RAIL, ICON_MOVE, ICON_CROSS];
                draw_icon(
                    canvas.list,
                    ICONS[entry.tag as usize],
                    Rect::new(box_.x, box_.cy() - box_.w * 0.5, box_.w, box_.w),
                    ink,
                );
            },
        ));
        this.sync_path(false);
        this.restyle(default_theme(), false);
        this
    }

    fn content_left(&self) -> f32 {
        let rail = self.rail.rect();
        rail.x + rail.w + CONTENT_GAP
    }

    fn content_width(&self) -> f32 {
        RIGHT - self.content_left()
    }

    /// A card's place on the shelf, before scrolling: pages side by side.
    fn card_slot(card: i32, width: f32) -> Rect {
        let card_w = (width - CARD_GAP * (PER_PAGE - 1) as f32) / PER_PAGE as f32;
        Rect::new(card as f32 * (card_w + CARD_GAP), 0.0, card_w, STRIP_HEIGHT)
    }

    fn card_radius(&self, slot: Rect) -> f32 {
        self.theme.radius_card.min(slot.w.min(slot.h) * 0.5)
    }

    fn layout(&mut self) {
        let left = self.content_left();
        let width = self.content_width();
        self.crumbs
            .set_bounds(Rect::new(left, CRUMB_Y, CRUMB_WIDTH, CRUMB_HEIGHT));
        self.tabs
            .set_bounds(Rect::new(left, TABS_Y, width, TABS_HEIGHT));
        self.dots
            .set_bounds(Rect::new(left, DOTS_Y, width, DOTS_HEIGHT));
    }

    fn apply_variant(&mut self, resize_rail: bool) {
        let now = &VARIANTS[self.variant as usize];
        self.tabs.style.kind = now.tabs;
        self.tabs.style.width = now.tab_width;
        self.tabs.style.glyph_width = if now.tab_glyphs { 24.0 } else { 0.0 };
        self.rail.style.highlight.kind = now.rail;
        self.dots.style.kind = now.dots;
        self.dots.style.auto_advance = now.auto_advance;
        if now.auto_advance <= 0.0 {
            self.dots.set_progress(0.0);
        } // no clock: nothing left to show in the mark
        self.crumbs.style.separator = now.separator;
        self.crumbs.style.chips = now.chips;
        self.crumbs.style.max_segments = now.max_segments;
        self.crumbs.style.text_size = if now.chips { 21.0 } else { 24.0 };
        self.menu.style.highlight.kind = now.menu;
        self.menu.style.scrim = now.scrim;
        // A theme change keeps the rail as the player left it; a variant
        // change is asked to show the other width.
        if resize_rail {
            self.set_rail_expanded(now.expanded);
        }
    }

    fn set_rail_expanded(&mut self, expanded: bool) {
        self.rail.set_expanded(expanded);
        let last = self.rail.entries().len() as i32 - 1;
        self.rail.entry(last).label = (if expanded { "Collapse" } else { "Expand" }).to_string();
    }

    fn sync_path(&mut self, animate: bool) {
        let mut path = vec![ROOT.to_string()];
        path.push(
            self.rail.entries()[self.rail.current() as usize]
                .label
                .clone(),
        );
        path.push(self.tabs.tabs()[self.tabs.active() as usize].label.clone());
        if self.opened >= 0 {
            path.push(
                self.context
                    .catalog
                    .at(self.opened as usize)
                    .title
                    .to_string(),
            );
        }
        self.crumbs.set_path(&path, animate);
    }

    fn go(&mut self, region: Region, feedback: &mut Feedback, x: f32) {
        self.region = region;
        play_cue(
            feedback,
            &self.rail.style.base,
            self.rail.style.base.sounds.move_,
            x,
            1.0,
            1.0,
        );
    }

    fn say(&mut self, event: &str, what: &str) {
        self.status = format!("{}  ·  {}", event, what);
    }

    fn card_on_screen(&self, card: i32) -> Rect {
        let width = self.content_width();
        let mut slot = Self::card_slot(card, width);
        slot.x += self.content_left() - self.dots.page() as f32 * (width + CARD_GAP);
        slot.y += STRIP_Y;
        slot
    }

    fn update_rail(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Right {
            self.go(Region::Tabs, feedback, self.content_left());
            return;
        }
        if input.nav == Direction::Left {
            let at = self.rail.rect().cx();
            refuse(feedback, &self.rail.style.base, input, &mut self.edge, at);
            return;
        }
        let event = self.rail.handle(input, feedback);
        let entry = self.rail.entries()[self.rail.focus() as usize].clone();
        if event == Event::Activated && entry.action {
            self.set_rail_expanded(!self.rail.expanded());
            self.say(
                "SideNav: Event::activated",
                if self.rail.expanded() {
                    "expanded"
                } else {
                    "collapsed"
                },
            );
        } else if event == Event::Activated {
            self.opened = -1;
            self.swap_age = 0.0;
            self.sync_path(true);
            self.say("SideNav: Event::activated", &entry.label);
        } else if event == Event::Moved {
            self.say("SideNav: Event::moved", &entry.label);
        } else if event == Event::Refused {
            self.say("SideNav: Event::refused", &entry.label);
        } else if event == Event::Cancelled {
            self.status = "SideNav: Event::cancelled".to_string();
        }
    }

    fn update_tabs(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left && self.tabs.active() == 0 && !input.nav_repeat
            || input.is_pressed(Action::Back)
        {
            self.go(Region::Rail, feedback, self.rail.rect().cx());
            return;
        }
        if input.nav == Direction::Down || input.is_pressed(Action::Confirm) {
            self.go(Region::Shelf, feedback, self.content_left());
            return;
        }
        if input.nav == Direction::Up {
            let at = self.tabs.bounds().cx();
            refuse(feedback, &self.tabs.style.base, input, &mut self.edge, at);
            return;
        }
        let event = self.tabs.handle(input, feedback);
        let label = &self.tabs.tabs()[self.tabs.active() as usize].label.clone();
        if event == Event::Changed {
            self.opened = -1;
            self.sync_path(true);
            self.say("TabBar: Event::changed", label);
        } else if event == Event::Refused {
            self.say("TabBar: Event::refused", label);
        }
    }

    fn update_shelf(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let x = self.card_on_screen(self.card).cx();
        let title = self.context.catalog.at(self.card as usize).title;
        if input.nav == Direction::Up {
            self.go(Region::Tabs, feedback, self.tabs.bounds().cx());
        } else if input.nav == Direction::Left && self.card == 0 && !input.nav_repeat {
            self.go(Region::Rail, feedback, self.rail.rect().cx());
        } else if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.card + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..CARDS).contains(&next) {
                refuse(feedback, &self.dots.style.base, input, &mut self.edge, x);
                self.say("Shelf: refused", title);
                return;
            }
            self.card = next;
            // The dots only show the page: the shelf tells them which.
            self.dots.set_page(self.card / PER_PAGE, false);
            play_cue(
                feedback,
                &self.dots.style.base,
                self.dots.style.base.sounds.move_,
                self.card_on_screen(self.card).cx(),
                lerp(0.96, 1.06, self.card as f32 / (CARDS - 1) as f32),
                1.0,
            );
            let text = format!("page {} of {}", self.dots.page() + 1, PAGES);
            self.say("PageDots: set_page", &text);
        } else if input.nav == Direction::Down {
            refuse(feedback, &self.dots.style.base, input, &mut self.edge, x);
        } else if input.is_pressed(Action::Confirm) {
            self.open_card(feedback);
        } else if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.dots.style.base,
                self.dots.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            if self.opened >= 0 {
                self.opened = -1;
                self.sync_path(true);
                self.status = "Breadcrumb: pop".to_string();
            } else {
                self.region = Region::Tabs;
            }
        }
    }

    fn open_card(&mut self, feedback: &mut Feedback) {
        self.opened = self.card;
        self.sync_path(true);
        play_cue(
            feedback,
            &self.dots.style.base,
            self.dots.style.base.sounds.activate,
            self.card_on_screen(self.card).cx(),
            1.0,
            1.0,
        );
        self.say(
            "Breadcrumb: push",
            self.context.catalog.at(self.card as usize).title,
        );
    }

    fn open_menu(&mut self, feedback: &mut Feedback) {
        self.menu.item(ACTION_RAIL).checked = !self.rail.expanded();
        if self.region == Region::Rail {
            self.menu.style.side = MenuSide::Right;
            self.menu
                .open(self.rail.row_rect(self.rail.focus()), feedback);
        } else if self.region == Region::Tabs {
            self.menu.style.side = MenuSide::Below;
            self.menu.open(
                self.tabs.tab_rect(&self.context.fonts, self.tabs.active()),
                feedback,
            );
        } else {
            // Asked to open below, where there is no room: it flips.
            self.menu.style.side = MenuSide::Automatic;
            self.menu.open(self.card_on_screen(self.card), feedback);
        }
        self.status = "Menu: open".to_string();
    }

    fn update_menu(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.menu.handle(input, feedback);
        let item = self.menu.items()[self.menu.focus() as usize].clone();
        if event == Event::Activated {
            self.say("Menu: Event::activated", &item.label);
            if item.tag == ACTION_OPEN && self.region == Region::Shelf {
                self.opened = self.card;
                self.sync_path(true);
            }
        } else if event == Event::Changed {
            self.say(
                "Menu: Event::changed",
                &format!(
                    "{}{}",
                    item.label,
                    if item.checked { " on" } else { " off" }
                ),
            );
            if item.tag == ACTION_RAIL {
                self.set_rail_expanded(!item.checked);
            }
        } else if event == Event::Refused {
            self.say("Menu: Event::refused", &item.label);
        } else if event == Event::Cancelled {
            self.status = "Menu: Event::cancelled".to_string();
        }
    }

    fn draw_cover(list: &DrawList, item: &Item, art: Rect, radius: f32) {
        if item.cover != 0 {
            list.image(
                item.cover,
                art,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                radius,
            );
        } else {
            list.gradient_rect(art, radius, item.mid, item.dark);
        }
    }

    /// What a tab shows about the title the rail's current place stands for.
    fn draw_content(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, tab: i32, area: Rect) {
        let list = canvas.list;
        let item = self.context.catalog.at(self.rail.current() as usize);
        paint.panel(area);
        let pad: f32 = 20.0;
        let art_size = area.h - 2.0 * pad;
        Self::draw_cover(
            list,
            item,
            Rect::new(area.x + pad, area.y + pad, art_size, art_size),
            self.theme.radius.min(14.0),
        );
        let x = area.x + pad + art_size + 28.0;
        let room = area.x + area.w - pad - x;
        let ink = self.theme.text;
        let quiet = self.theme.text_muted;
        paint.heading_color(item.title, x, area.y + 58.0, 34.0, ink, Align::Left);
        match tab {
            0 => {
                let line = format!("{} · {} · {}", item.genre, item.studio, item.year);
                paint.body(
                    &fit_body(paint, &line, 22.0, room),
                    x,
                    area.y + 94.0,
                    22.0,
                    quiet,
                    Align::Left,
                );
                paint.body(
                    &fit_body(paint, item.blurb, 23.0, room),
                    x,
                    area.y + 136.0,
                    23.0,
                    ink,
                    Align::Left,
                );
                paint.progress(
                    Rect::new(x, area.y + 166.0, room.min(520.0), 16.0),
                    item.progress,
                );
                let line = format!(
                    "{} % of the story · {} h played",
                    (item.progress * 100.0 + 0.5) as i32,
                    item.hours
                );
                paint.body(&line, x, area.y + 210.0, 20.0, quiet, Align::Left);
            }
            1 => {
                paint.body(
                    "Three saves on this console",
                    x,
                    area.y + 94.0,
                    22.0,
                    quiet,
                    Align::Left,
                );
                const SLOTS: [&str; 3] = ["Autosave", "Slot 1", "Slot 2"];
                const WHEN: [&str; 3] = ["12 min ago", "Yesterday", "Last week"];
                let slot_w = ((room - 2.0 * 14.0) / 3.0).min(250.0);
                for i in 0_i32..3 {
                    let slot =
                        Rect::new(x + i as f32 * (slot_w + 14.0), area.y + 116.0, slot_w, 92.0);
                    paint.well(slot, paint.control_radius(slot), self.theme.surface_high);
                    paint.label(
                        &fit_label(paint, SLOTS[i as usize], 22.0, slot_w - 32.0),
                        slot.x + 16.0,
                        slot.y + 38.0,
                        22.0,
                        ink,
                        Align::Left,
                    );
                    paint.body(
                        &fit_body(paint, WHEN[i as usize], 19.0, slot_w - 32.0),
                        slot.x + 16.0,
                        slot.y + 70.0,
                        19.0,
                        quiet,
                        Align::Left,
                    );
                }
            }
            2 => {
                let earned = (item.progress * 40.0) as i32;
                let line = format!("{} of 40 trophies earned", earned);
                paint.body(&line, x, area.y + 94.0, 22.0, quiet, Align::Left);
                const GRADES: [&str; 4] = ["Platinum", "Gold", "Silver", "Bronze"];
                let counts = [
                    if earned >= 40 { 1 } else { 0 },
                    earned / 10,
                    earned / 4,
                    earned / 2,
                ];
                let tile_w = ((room - 3.0 * 14.0) / 4.0).min(190.0);
                for i in 0_i32..4 {
                    let tile =
                        Rect::new(x + i as f32 * (tile_w + 14.0), area.y + 116.0, tile_w, 92.0);
                    paint.well(tile, paint.control_radius(tile), self.theme.surface_high);
                    let line = format!("{}", counts[i as usize]);
                    paint.heading_color(
                        &line,
                        tile.x + 16.0,
                        tile.y + 44.0,
                        32.0,
                        ink,
                        Align::Left,
                    );
                    paint.body(
                        &fit_body(paint, GRADES[i as usize], 19.0, tile_w - 28.0),
                        tile.x + 16.0,
                        tile.y + 74.0,
                        19.0,
                        quiet,
                        Align::Left,
                    );
                }
            }
            3 => {
                paint.body(
                    "Twelve add-ons, two installed",
                    x,
                    area.y + 94.0,
                    22.0,
                    quiet,
                    Align::Left,
                );
                const PACKS: [&str; 3] = ["Soundtrack", "Night routes", "Photo mode"];
                for i in 0_i32..3 {
                    let y = area.y + 122.0 + i as f32 * 32.0;
                    paint.body(PACKS[i as usize], x, y + 8.0, 22.0, ink, Align::Left);
                    paint.body(
                        if i < 2 { "Installed" } else { "Get" },
                        x + room.min(520.0),
                        y + 8.0,
                        20.0,
                        if i < 2 { quiet } else { self.theme.text },
                        Align::Right,
                    );
                    list.rounded_rect(
                        Rect::new(x, y + 18.0, room.min(520.0), 1.5),
                        0.0,
                        quiet.with_alpha(0.22),
                    );
                }
            }
            _ => {
                paint.body(
                    "Four captures this week",
                    x,
                    area.y + 94.0,
                    22.0,
                    quiet,
                    Align::Left,
                );
                let shot_w = ((room - 3.0 * 12.0) / 4.0).min(180.0);
                for i in 0_i32..4 {
                    let other = self
                        .context
                        .catalog
                        .at((self.rail.current() + 3 + i) as usize);
                    let shot =
                        Rect::new(x + i as f32 * (shot_w + 12.0), area.y + 116.0, shot_w, 92.0);
                    list.gradient_rect(shot, self.theme.radius.min(10.0), other.mid, other.dark);
                    list.circle(
                        shot.x + shot.w * 0.7,
                        shot.y + shot.h * 0.36,
                        shot.h * 0.16,
                        other.accent.with_alpha(0.85),
                    );
                }
            }
        }
    }

    fn draw_card(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, card: i32, slot: Rect) {
        let list = canvas.list;
        let item = self.context.catalog.at(card as usize);
        let body = slot;
        let pad: f32 = 16.0;
        let art_size = body.h - 2.0 * pad;
        Self::draw_cover(
            list,
            item,
            Rect::new(body.x + pad, body.y + pad, art_size, art_size),
            self.theme.radius.min(12.0),
        );
        let x = body.x + pad + art_size + 20.0;
        let room = body.x + body.w - pad - x;
        paint.label(
            &fit_label(paint, item.title, 24.0, room),
            x,
            body.y + 52.0,
            24.0,
            self.theme.text,
            Align::Left,
        );
        paint.body(
            &fit_body(paint, item.genre, 20.0, room),
            x,
            body.y + 84.0,
            20.0,
            self.theme.text_muted,
            Align::Left,
        );
        let line = format!("{} h · {:.1}", item.hours, item.rating);
        paint.body(
            &fit_body(paint, &line, 20.0, room),
            x,
            body.y + 114.0,
            20.0,
            self.theme.text_muted,
            Align::Left,
        );
        if card == self.opened {
            let chip_w = (paint.label_width("Open", 19.0) + 32.0).min(room);
            paint.chip(
                Rect::new(x, body.y + body.h - pad - 34.0, chip_w, 34.0),
                "Open",
                1.0,
                Look::default(),
            );
        }
    }
}

impl Page for NavigationPage {
    fn title(&self) -> &'static str {
        "Navigation"
    }

    fn summary(&self) -> &'static str {
        "SideNav, Breadcrumb, TabBar, PageDots and Menu as one small shell"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        for style in [
            &mut self.rail.style.base,
            &mut self.tabs.style.base,
            &mut self.crumbs.style.base,
            &mut self.dots.style.base,
            &mut self.menu.style.base,
        ] {
            style.theme = *theme;
            style.reduced_motion = reduced_motion;
        }
        // Each of these draws straight on the page, not on a panel.
        self.tabs.style.on_page = true;
        self.crumbs.style.on_page = true;
        self.dots.style.on_page = true;
        self.card_style.theme = *theme;
        self.card_style.reduced_motion = reduced_motion;
        self.apply_variant(false);
    }

    fn enter(&mut self) {
        self.rail.enter();
        self.menu.dismiss();
        self.status.clear();
        self.swap_age = 0.0;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.swap_age += dt;
        if self.menu.is_open() {
            self.update_menu(input, feedback);
        } else if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant(true);
            play_cue(
                feedback,
                &self.rail.style.base,
                self.rail.style.base.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else if input.is_pressed(Action::North) {
            self.open_menu(feedback);
        } else if self.region == Region::Rail {
            self.update_rail(input, feedback);
        } else if self.region == Region::Tabs {
            self.update_tabs(input, feedback);
        } else {
            self.update_shelf(input, feedback);
        }
        self.rail.set_focused(self.region == Region::Rail);
        self.tabs.set_focused(self.region == Region::Tabs);
        // The shelf turns its own pages only while nobody is choosing on it.
        self.dots
            .set_paused(self.region == Region::Shelf || self.menu.visible());
        self.rail.update(dt);
        self.layout();
        self.tabs.update(dt);
        self.crumbs.update(dt);
        self.dots.update(dt);
        if self.dots.take_advanced() {
            self.card = self.dots.page() * PER_PAGE;
        }
        self.menu.update(dt);
        // The ring around the focused card lives in the shelf's own space
        // (cards side by side, unscrolled), so turning a page does not make
        // it lag. While the rail changes width the cards resize under it.
        let target = Self::card_slot(self.card, self.content_width());
        self.card_ring.target(target);
        if (self.content_width() - self.ring_width).abs() > 0.01 {
            self.card_ring.snap(target);
        }
        self.ring_width = self.content_width();
        self.card_ring.update(dt, &self.card_style);
        self.shelf_focus.target = if self.region == Region::Shelf {
            1.0
        } else {
            0.0
        };
        self.shelf_focus.update(dt, 18.0);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        let left = self.content_left();
        let width = self.content_width();
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        self.rail.draw(canvas);
        self.crumbs.draw(canvas);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 21.0, width - CRUMB_WIDTH - 40.0),
                RIGHT,
                CRUMB_Y + CRUMB_HEIGHT * 0.5 + 7.0,
                21.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
        self.tabs.draw(canvas);
        // ---- the tab's content: one panel per tab, slid by the bar ----
        let pitch = width + 64.0;
        list.push_clip(Rect::new(
            left - BLEED,
            PANEL_Y - BLEED,
            width + 2.0 * BLEED,
            PANEL_HEIGHT + 2.0 * BLEED + 6.0,
        ));
        for tab in 0..TABS {
            let away = tab as f32 - self.tabs.active_value();
            if away.abs() >= 1.0 {
                continue;
            }
            let arrive = cubic_out(self.swap_age / 0.28);
            list.push_opacity((1.0 - away.abs()) * arrive);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                if self.reduced { 0.0 } else { away * pitch },
                if self.reduced {
                    0.0
                } else {
                    12.0 * (1.0 - arrive)
                },
            );
            self.draw_content(
                canvas,
                &paint,
                tab,
                Rect::new(left, PANEL_Y, width, PANEL_HEIGHT),
            );
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        // ---- the shelf: pages of cards, slid by the dots ----
        paint.label(
            "PageDots · a shelf of five pages",
            left + (if self.region == Region::Shelf {
                nudge
            } else {
                0.0
            }),
            CAPTION_BASELINE,
            20.0,
            if self.region == Region::Shelf {
                paint.page_text()
            } else {
                paint.page_text_muted()
            },
            Align::Left,
        );
        let turn = if self.reduced {
            self.dots.page() as f32
        } else {
            self.dots.value()
        };
        let scroll = turn * (width + CARD_GAP);
        list.push_clip(Rect::new(
            left - BLEED,
            STRIP_Y - BLEED,
            width + 2.0 * BLEED,
            STRIP_HEIGHT + 2.0 * BLEED + 4.0,
        ));
        // Surfaces, then the ring, then what is on the cards: a theme's ring
        // may light what it surrounds, and the text must stay on top of it.
        for pass in 0_i32..2 {
            for card in 0..CARDS {
                let mut slot = Self::card_slot(card, width);
                slot.x += left - scroll;
                slot.y += STRIP_Y;
                if slot.x + slot.w < left - BLEED || slot.x > left + width + BLEED {
                    continue;
                }
                if pass == 0 {
                    paint.surface(
                        slot,
                        self.card_radius(slot),
                        self.theme.surface,
                        self.theme.outline,
                        1.0,
                        -1.0,
                    );
                } else {
                    self.draw_card(canvas, &paint, card, slot);
                }
            }
            if pass == 1 {
                break;
            }
            list.push_transform(
                1.0,
                0.0,
                0.0,
                left - scroll
                    + (if self.region == Region::Shelf {
                        nudge
                    } else {
                        0.0
                    }),
                STRIP_Y,
            );
            let ring = HighlightStyle {
                kind: HighlightKind::Ring,
                radius: self.card_radius(Self::card_slot(0, width)),
                ..HighlightStyle::default()
            };
            self.card_ring
                .draw(canvas, &self.card_style, ring, self.shelf_focus.value);
            list.pop_transform();
        }
        list.pop_clip();
        self.dots.draw(canvas);
        self.menu.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.menu.is_open() {
            return &MENU_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_navigation_page(context: &Context) -> Box<dyn Page> {
    Box::new(NavigationPage::new(context))
}
