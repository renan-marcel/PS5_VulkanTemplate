// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: buttons, hold-to-confirm, banners and a tour.
//!
//! A board of everything a player presses: PushButton in every kind, size and
//! state; IconButton with tooltips, toggles and a badge; ButtonGroup as a
//! joined toolbar, a "one of" selector and a set of filters; SplitButton with
//! its menu; HoldButton in its three variants; a QuickActionBar on Triangle;
//! a Banner that pushes the board down; and a CoachMark tour over the board's
//! own controls, started by its first button.
//!
//! The page moves the focus between components (up and down change rows, left
//! and right walk a row); inside a group, a split button or the banner the
//! component moves it and hands it back through its edge exits.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{clamp01, cubic_out, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::banner::{Banner, BannerLook, BannerStyle};
use crate::ui::components::button::{
    ButtonRole, ButtonSize, IconButton, IconButtonShape, IconButtonStyle, PushButton,
    PushButtonStyle,
};
use crate::ui::components::button_group::{
    ButtonGroup, ButtonGroupStyle, GroupItem, GroupMode, SplitButton, SplitButtonStyle,
};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::coach_mark::{CoachMark, CoachMarkStyle, CoachStep};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, default_theme, fit_body, play_cue, refuse,
};
use crate::ui::components::hold_button::{HoldButton, HoldButtonStyle, HoldVariant};
use crate::ui::components::menu::MenuItem;
use crate::ui::components::overlay::StatusKind;
use crate::ui::components::progress::SpinnerKind;
use crate::ui::components::quick_action::{QuickActionBar, QuickActionBarStyle, QuickActionItem};
use crate::ui::components::tooltip::TooltipPlacement;
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const BANNER: i32 = 0;
/// eight push buttons
const PUSH: i32 = 1;
/// five icon buttons
const ICON: i32 = 9;
const SPLIT: i32 = 14;
const TOOLBAR: i32 = 15;
const VIEW: i32 = 16;
const FILTERS: i32 = 17;
const BANNER_TOGGLE: i32 = 18;
const BANNER_KIND: i32 = 19;
/// three hold buttons
const HOLD: i32 = 20;
const STOP_COUNT: i32 = 23;
const PUSH_COUNT: i32 = 8;
const ICON_COUNT: i32 = 5;
const HOLD_COUNT: i32 = 3;
const TOUR_BUTTON: i32 = 0;
const SAVE_BUTTON: i32 = 6;
const BELL_ICON: i32 = 2;
const ROWS: i32 = 5;
fn row_of(stop: i32) -> i32 {
    if stop == BANNER {
        return 0;
    }
    if stop < ICON {
        return 1;
    }
    if stop <= TOOLBAR {
        return 2;
    }
    if stop < HOLD {
        return 3;
    }
    4
}

/// where the banner lies
const TOP: f32 = 244.0;
/// between the banner and the board
const BANNER_GAP: f32 = 18.0;
const ROW_STEP: f32 = 130.0;
/// caption baseline, from a row's top
const CAPTION: f32 = 16.0;
/// controls, from a row's top
const CONTROLS: f32 = 34.0;
/// the tallest control
const BAND: f32 = 80.0;
const STATUS_Y: f32 = 930.0;
static PUSH_WIDTHS: [f32; 8] = [260.0, 200.0, 150.0, 190.0, 150.0, 250.0, 210.0, 206.0];
const PUSH_GAP: f32 = 16.0;
const ICON_PITCH: f32 = 88.0;
const SPLIT_X: f32 = 560.0;
const SPLIT_W: f32 = 360.0;
const TOOLBAR_X: f32 = 984.0;
const TOOLBAR_W: f32 = 840.0;
const VIEW_W: f32 = 480.0;
const FILTERS_X: f32 = 610.0;
const FILTERS_W: f32 = 564.0;
const TOGGLE_X: f32 = 1238.0;
const TOGGLE_W: f32 = 270.0;
const KIND_X: f32 = 1532.0;
const KIND_W: f32 = 292.0;
const HOLD_W: f32 = 400.0;
const HOLD_PITCH: f32 = 432.0;
#[derive(Clone, Copy, Default)]
struct Caption {
    x: f32,
    row: i32,
    text: &'static str,
    /// the stops it names
    first: i32,
    last: i32,
}

static CAPTIONS: [Caption; 8] = [
    Caption {
        x: 96.0,
        row: 1,
        text: "PushButton: kinds, sizes, loading, disabled",
        first: PUSH,
        last: PUSH + PUSH_COUNT - 1,
    },
    Caption {
        x: 96.0,
        row: 2,
        text: "IconButton",
        first: ICON,
        last: ICON + ICON_COUNT - 1,
    },
    Caption {
        x: SPLIT_X,
        row: 2,
        text: "SplitButton",
        first: SPLIT,
        last: SPLIT,
    },
    Caption {
        x: TOOLBAR_X,
        row: 2,
        text: "ButtonGroup: actions",
        first: TOOLBAR,
        last: TOOLBAR,
    },
    Caption {
        x: 96.0,
        row: 3,
        text: "ButtonGroup: exclusive",
        first: VIEW,
        last: VIEW,
    },
    Caption {
        x: FILTERS_X,
        row: 3,
        text: "ButtonGroup: multiple",
        first: FILTERS,
        last: FILTERS,
    },
    Caption {
        x: TOGGLE_X,
        row: 3,
        text: "Banner",
        first: BANNER_TOGGLE,
        last: BANNER_KIND,
    },
    Caption {
        x: 96.0,
        row: 4,
        text: "HoldButton: fill, ring, underline",
        first: HOLD,
        last: HOLD + HOLD_COUNT - 1,
    },
];
#[derive(Clone, Copy, Default)]
struct Notice {
    kind: StatusKind,
    name: &'static str,
    title: &'static str,
    body: &'static str,
    first: &'static str,
    /// nothing: one action
    second: &'static str,
}

static NOTICES: [Notice; 4] = [
    Notice {
        kind: StatusKind::Info,
        name: "info",
        title: "Update ready",
        body: "Version 2.4 adds a photo mode. It installs when you close the game.",
        first: "Install",
        second: "Notes",
    },
    Notice {
        kind: StatusKind::Success,
        name: "success",
        title: "Sync complete",
        body: "Your saves are up to date on this console and in the cloud.",
        first: "View",
        second: "",
    },
    Notice {
        kind: StatusKind::Warning,
        name: "warning",
        title: "Storage almost full",
        body: "2.1 GB left. New captures stop saving when it runs out.",
        first: "Manage",
        second: "Later",
    },
    Notice {
        kind: StatusKind::Danger,
        name: "danger",
        title: "Connection lost",
        body: "Online features are paused. Trying again in 10 seconds.",
        first: "Retry",
        second: "",
    },
];
const NOTICE_COUNT: i32 = NOTICES.len() as i32;
static ICON_TIPS: [&str; 5] = [
    "Favourite",
    "Mute",
    "Clear alerts",
    "Sound settings",
    "Not available offline",
];
static VARIANTS: [&str; 4] = [
    "Default",
    "Compact, joined, outlined banner",
    "Large, ring hold, filled banner",
    "Ghost toolbar, accent banner",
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
        label: "Press",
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
/// The tour's hints say what the bubble says: skip, back, next, done.
static TOUR_FIRST: [Hint; 2] = [
    Hint {
        button: Button::Cross,
        label: "Next",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Skip",
        ..Hint::DEFAULT
    },
];
static TOUR_HINTS: [Hint; 2] = [
    Hint {
        button: Button::Cross,
        label: "Next",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Back",
        ..Hint::DEFAULT
    },
];
static TOUR_LAST: [Hint; 2] = [
    Hint {
        button: Button::Cross,
        label: "Done",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Back",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const BACK: u32 = action_bit(Action::Back);
const WEST: u32 = action_bit(Action::West);
const NORTH: u32 = action_bit(Action::North);
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.6,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: BACK,
        nav: Direction::None,
        capture: "actions-tour",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: NORTH,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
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
        press: CONFIRM,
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
        wait: 0.7,
        press: 0,
        nav: Direction::None,
        capture: "actions",
        stick_x: 0.0,
        stick_y: 0.0,
        hold: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::None,
        capture: "",
        stick_x: 0.0,
        stick_y: 0.0,
        hold: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: WEST,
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
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: WEST,
        nav: Direction::None,
        capture: "actions-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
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
        wait: 0.9,
        press: BACK,
        nav: Direction::None,
        capture: "actions-menu",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: WEST,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: WEST,
        nav: Direction::None,
        capture: "actions-accent",
        ..TourStep::DEFAULT
    },
];
fn icon_spot(list: &DrawList, box_: Rect, ink: Color) {
    list.ring(
        box_.cx(),
        box_.cy(),
        box_.w * 0.46,
        (box_.w * 0.11).max(2.5),
        ink,
    );
    list.circle(box_.cx(), box_.cy(), box_.w * 0.15, ink);
}

fn icon_star(list: &DrawList, box_: Rect, ink: Color, on: f32) {
    list.star(
        box_.cx(),
        box_.cy() + box_.h * 0.03,
        box_.w * 0.56,
        ink.with_alpha(1.0 - on),
        (box_.w * 0.09).max(2.5),
    );
    if on > 0.01 {
        list.star(
            box_.cx(),
            box_.cy() + box_.h * 0.03,
            box_.w * 0.56,
            ink.with_alpha(on),
            0.0,
        );
    }
}

fn icon_speaker(list: &DrawList, box_: Rect, ink: Color, on: f32) {
    let w = box_.w;
    let cy = box_.cy();
    list.rounded_rect(
        Rect::new(box_.x, cy - w * 0.17, w * 0.24, w * 0.34),
        2.0,
        ink,
    );
    let cone = [
        box_.x + w * 0.2,
        cy - w * 0.17,
        box_.x + w * 0.5,
        cy - w * 0.42,
        box_.x + w * 0.5,
        cy + w * 0.42,
        box_.x + w * 0.2,
        cy + w * 0.17,
    ];
    list.polygon(&cone, 4, ink);
    let pen = (w * 0.09).max(2.5);
    // Sound while it is off, a cross once it is muted.
    let waves = 1.0 - on;
    if waves > 0.01 {
        list.arc(
            box_.x + w * 0.5,
            cy,
            w * 0.26,
            pen,
            0.75,
            1.64,
            ink.with_alpha(waves),
            true,
        );
        list.arc(
            box_.x + w * 0.5,
            cy,
            w * 0.48,
            pen,
            0.75,
            1.64,
            ink.with_alpha(waves),
            true,
        );
    }
    if on > 0.01 {
        let x = box_.x + w * 0.82;
        let reach = w * 0.15;
        list.line(
            x - reach,
            cy - reach,
            x + reach,
            cy + reach,
            pen,
            ink.with_alpha(on),
        );
        list.line(
            x + reach,
            cy - reach,
            x - reach,
            cy + reach,
            pen,
            ink.with_alpha(on),
        );
    }
}

fn icon_bell(list: &DrawList, box_: Rect, ink: Color) {
    let w = box_.w;
    list.rounded_rect(
        Rect::new(box_.cx() - w * 0.3, box_.y + w * 0.06, w * 0.6, w * 0.66),
        w * 0.3,
        ink,
    );
    list.rounded_rect(
        Rect::new(box_.cx() - w * 0.3, box_.y + w * 0.4, w * 0.6, w * 0.32),
        0.0,
        ink,
    );
    list.rounded_rect(
        Rect::new(box_.cx() - w * 0.44, box_.y + w * 0.68, w * 0.88, w * 0.12),
        w * 0.06,
        ink,
    );
    list.circle(box_.cx(), box_.y + w * 0.92, w * 0.1, ink);
}

fn icon_sliders(list: &DrawList, box_: Rect, ink: Color) {
    const KNOBS: [f32; 3] = [0.3, 0.72, 0.46];
    let pen = (box_.w * 0.08).max(2.5);
    for i in 0_i32..3 {
        let y = box_.y + box_.h * (0.18 + 0.32 * i as f32);
        list.line(
            box_.x + pen,
            y,
            box_.x + box_.w - pen,
            y,
            pen,
            ink.with_alpha(0.55),
        );
        list.circle(box_.x + box_.w * KNOBS[i as usize], y, box_.w * 0.13, ink);
    }
}

fn icon_dots(list: &DrawList, box_: Rect, ink: Color) {
    for i in -1_i32..=1 {
        list.circle(
            box_.cx() + i as f32 * box_.w * 0.36,
            box_.cy(),
            box_.w * 0.12,
            ink,
        );
    }
}

/// Grid, list and shelf: what the view selector switches between.
fn icon_view(list: &DrawList, box_: Rect, index: i32, ink: Color) {
    let w = box_.w;
    if index == 0 {
        let cell = w * 0.42;
        for i in 0_i32..4 {
            list.rounded_rect(
                Rect::new(
                    box_.x + (i % 2) as f32 * (w - cell),
                    box_.y + (i / 2) as f32 * (w - cell),
                    cell,
                    cell,
                ),
                2.0,
                ink,
            );
        }
    } else if index == 1 {
        for i in 0_i32..3 {
            list.rounded_rect(
                Rect::new(box_.x, box_.y + w * (0.08 + 0.34 * i as f32), w, w * 0.16),
                2.0,
                ink,
            );
        }
    } else {
        for i in 0_i32..3 {
            list.rounded_rect(
                Rect::new(box_.x + w * (0.02 + 0.36 * i as f32), box_.y, w * 0.24, w),
                2.0,
                ink,
            );
        }
    }
}

fn distance_to(r: Rect, x: f32) -> f32 {
    if x < r.x {
        return r.x - x;
    }
    if x > r.x + r.w {
        return x - (r.x + r.w);
    }
    0.0
}

struct ActionsPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    /// the board's own cues
    style: ComponentStyle,
    push: [PushButton; PUSH_COUNT as usize],
    icons: [IconButton; ICON_COUNT as usize],
    split: SplitButton,
    toolbar: ButtonGroup,
    view: ButtonGroup,
    filters: ButtonGroup,
    banner_toggle: PushButton,
    banner_kind: PushButton,
    holds: [HoldButton; HOLD_COUNT as usize],
    quick: QuickActionBar,
    banner: Banner,
    coach: CoachMark,
    edge: Pulse,
    stop: i32,
    variant: i32,
    notice: i32,
    alerts: i32,
    saving: f32,
    board_top: f32,
    clock: f32,
    age: f32,
    status: String,
}

impl ActionsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            style: ComponentStyle::default(),
            push: Default::default(),
            icons: Default::default(),
            split: SplitButton::default(),
            toolbar: ButtonGroup::default(),
            view: ButtonGroup::default(),
            filters: ButtonGroup::default(),
            banner_toggle: PushButton::default(),
            banner_kind: PushButton::default(),
            holds: Default::default(),
            quick: QuickActionBar::default(),
            banner: Banner::default(),
            coach: CoachMark::default(),
            edge: Pulse::default(),
            stop: PUSH,
            variant: 0,
            notice: 2,
            alerts: 3,
            saving: 0.0,
            board_top: TOP,
            clock: 0.0,
            age: 0.0,
            status: String::new(),
        };
        let labels = [
            "Start tour",
            "Details",
            "Skip",
            "Delete",
            "Small",
            "Launch",
            "Save",
            "Locked",
        ];
        for i in 0..PUSH_COUNT {
            this.push[i as usize].label = labels[i as usize].to_string();
        }
        this.push[TOUR_BUTTON as usize].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32| {
                icon_spot(canvas.list, box_, ink);
            },
        ));
        this.push[5].glyph = Button::Cross;
        this.push[7].set_disabled(true);
        this.icons[0].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32, on: f32| {
                icon_star(canvas.list, box_, ink, on);
            },
        ));
        this.icons[1].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32, on: f32| {
                icon_speaker(canvas.list, box_, ink, on);
            },
        ));
        this.icons[2].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32, _: f32| {
                icon_bell(canvas.list, box_, ink);
            },
        ));
        this.icons[3].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32, _: f32| {
                icon_sliders(canvas.list, box_, ink);
            },
        ));
        this.icons[4].icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, ink: Color, _: f32, _: f32| {
                icon_dots(canvas.list, box_, ink);
            },
        ));
        for i in 0..ICON_COUNT {
            this.icons[i as usize].tip = ICON_TIPS[i as usize].to_string();
            this.icons[i as usize].set_tip_bounds(PAGE_AREA);
        }
        this.icons[4].set_disabled(true);
        this.icons[BELL_ICON as usize].set_badge(this.alerts);
        this.split.label = "Save".to_string();
        let mut alternatives: Vec<MenuItem> = (0..3).map(|_| Default::default()).collect();
        alternatives[0].label = "Save as copy".to_string();
        alternatives[1].label = "Save and quit".to_string();
        alternatives[2].label = "Export".to_string();
        this.split.set_alternatives(alternatives);
        this.split.set_menu_bounds(PAGE_AREA);
        let mut tools = vec![
            GroupItem {
                label: "Cut".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Copy".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Paste".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Undo".to_string(),
                ..GroupItem::default()
            },
        ];
        tools[2].disabled = true; // nothing copied yet
        this.toolbar.set_items(tools);
        this.view.set_items(vec![
            GroupItem {
                label: "Grid".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "List".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Shelf".to_string(),
                ..GroupItem::default()
            },
        ]);
        this.view.icon = Some(Rc::new(
            |canvas: &Canvas<'_>, box_: Rect, _: &GroupItem, index: i32, ink: Color, _: f32| {
                icon_view(canvas.list, box_.inset(3.0), index, ink);
            },
        ));
        this.filters.set_items(vec![
            GroupItem {
                label: "Owned".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Online".to_string(),
                ..GroupItem::default()
            },
            GroupItem {
                label: "Starred".to_string(),
                ..GroupItem::default()
            },
        ]);
        let holds = ["Delete save", "Reset progress", "Sign out"];
        let hints = ["Hold to delete", "Hold to reset", "Hold to sign out"];
        for i in 0..HOLD_COUNT {
            this.holds[i as usize].label = holds[i as usize].to_string();
            this.holds[i as usize].hint = hints[i as usize].to_string();
        }
        this.quick.set_actions(&[QuickActionItem {
            label: "Add alert".to_string(),
            glyph: Button::Triangle,
            action: Action::North,
        }]);
        this.quick.set_bounds(PAGE_AREA);
        this.banner_kind.label = "Kind".to_string();
        this.coach
            .set_bounds(Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT));
        this.restyle(default_theme(), false);
        this.view.set_selected(0, true);
        this.filters.set_selected(1, true);
        this.apply_notice();
        this.banner.set_shown(true, true);
        this.layout();
        this
    }

    fn row_top(&self, row: i32) -> f32 {
        self.board_top + (row - 1) as f32 * ROW_STEP
    }

    fn band(&self, row: i32, x: f32, w: f32) -> Rect {
        Rect::new(x, self.row_top(row) + CONTROLS, w, BAND)
    }

    fn layout(&mut self) {
        self.banner
            .set_bounds(Rect::new(PAGE_AREA.x, TOP, PAGE_AREA.w, 0.0));
        // The banner pushes the board down as it slides in. Measured once a
        // frame here: draw() only reads the result.
        let pushed = self.banner.pushed(&self.context.fonts);
        self.board_top = TOP + pushed + BANNER_GAP * clamp01(pushed / 60.0);
        let mut x = PAGE_AREA.x;
        for i in 0..PUSH_COUNT {
            self.push[i as usize].set_bounds(self.band(1, x, PUSH_WIDTHS[i as usize]));
            x += PUSH_WIDTHS[i as usize] + PUSH_GAP;
        }
        let icons = self.band(2, PAGE_AREA.x, ICON_PITCH);
        for i in 0..ICON_COUNT {
            // As wide as the button itself, so the row starts on the margin.
            let button = &mut self.icons[i as usize];
            button.set_bounds(Rect::new(
                icons.x + i as f32 * ICON_PITCH,
                icons.y,
                button.style.size,
                BAND,
            ));
        }
        self.split.set_bounds(self.band(2, SPLIT_X, SPLIT_W));
        self.toolbar.set_bounds(self.band(2, TOOLBAR_X, TOOLBAR_W));
        self.view.set_bounds(self.band(3, PAGE_AREA.x, VIEW_W));
        self.filters.set_bounds(self.band(3, FILTERS_X, FILTERS_W));
        self.banner_toggle
            .set_bounds(self.band(3, TOGGLE_X, TOGGLE_W));
        self.banner_kind.set_bounds(self.band(3, KIND_X, KIND_W));
        for i in 0..HOLD_COUNT {
            self.holds[i as usize].set_bounds(self.band(
                4,
                PAGE_AREA.x + i as f32 * HOLD_PITCH,
                HOLD_W,
            ));
        }
    }

    /// Where a stop is on screen, for moving between rows and for the tour.
    fn stop_rect(&self, stop: i32) -> Rect {
        if stop == BANNER {
            return self.banner.rect(&self.context.fonts);
        }
        if stop < ICON {
            return self.push[(stop - PUSH) as usize].rect(&self.context.fonts);
        }
        if stop < SPLIT {
            return self.icons[(stop - ICON) as usize].rect();
        }
        match stop {
            SPLIT => self.split.rect(),
            TOOLBAR => self.toolbar.rect(),
            VIEW => self.view.rect(),
            FILTERS => self.filters.rect(),
            BANNER_TOGGLE => self.banner_toggle.rect(&self.context.fonts),
            BANNER_KIND => self.banner_kind.rect(&self.context.fonts),
            _ => self.holds[(stop - HOLD) as usize].rect(),
        }
    }

    fn group(&self, stop: i32) -> Option<&ButtonGroup> {
        match stop {
            TOOLBAR => Some(&self.toolbar),
            VIEW => Some(&self.view),
            FILTERS => Some(&self.filters),
            _ => None,
        }
    }

    fn group_at(&mut self, stop: i32) -> Option<&mut ButtonGroup> {
        match stop {
            TOOLBAR => Some(&mut self.toolbar),
            VIEW => Some(&mut self.view),
            FILTERS => Some(&mut self.filters),
            _ => None,
        }
    }

    /// The x of the thing that has the focus inside the current stop.
    fn focus_x(&self) -> f32 {
        if let Some(group) = self.group(self.stop) {
            return group.item_rect(group.focus()).cx();
        }
        if self.stop == SPLIT {
            return self.split.part_rect(self.split.part()).cx();
        }
        if self.stop == BANNER {
            return self
                .banner
                .control_rect(&self.context.fonts, self.banner.focus())
                .cx();
        }
        self.stop_rect(self.stop).cx()
    }

    fn usable(&self, stop: i32) -> bool {
        stop != BANNER || self.banner.is_shown() && self.banner.controls() > 0
    }

    /// The stop a direction leads to, or -1 at an edge of the board.
    fn neighbour(&self, direction: Direction) -> i32 {
        if direction == Direction::Left || direction == Direction::Right {
            let next = self.stop + (if direction == Direction::Right { 1 } else { -1 });
            if !(0..STOP_COUNT).contains(&next) || row_of(next) != row_of(self.stop) {
                return -1;
            }
            return next;
        }
        let x = self.focus_x();
        let step = if direction == Direction::Down { 1 } else { -1 };
        {
            let mut row = row_of(self.stop) + step;
            while (0..ROWS).contains(&row) {
                let mut best: i32 = -1;
                let mut nearest: f32 = 1000000000.0;
                for stop in 0..STOP_COUNT {
                    if row_of(stop) != row || !self.usable(stop) {
                        continue;
                    }
                    let distance = distance_to(self.stop_rect(stop), x);
                    if distance < nearest {
                        nearest = distance;
                        best = stop;
                    }
                }
                if best >= 0 {
                    return best;
                }
                row += step;
            }
        }
        -1
    }

    fn move_(&mut self, direction: Direction, input: &InputFrame, feedback: &mut Feedback) {
        let x = self.focus_x();
        let next = self.neighbour(direction);
        if next < 0 {
            refuse(feedback, &self.style, input, &mut self.edge, x);
            return;
        }
        // A component entered from the side takes the focus on that side;
        // from above or below, on whatever is nearest.
        let sideways = direction == Direction::Left || direction == Direction::Right;
        let from_left = direction == Direction::Right;
        {
            if let Some(group) = self.group_at(next) {
                let mut index = if from_left { 0 } else { group.count() - 1 };
                if !sideways {
                    let mut nearest: f32 = 1000000000.0;
                    for i in 0..group.count() {
                        let distance = distance_to(group.item_rect(i), x);
                        if distance < nearest {
                            nearest = distance;
                            index = i;
                        }
                    }
                }
                group.set_focus(index, true);
            } else if next == SPLIT {
                if sideways {
                    self.split.set_part(if from_left { 0 } else { 1 });
                } else {
                    self.split
                        .set_part(if x >= self.split.part_rect(1).x { 1 } else { 0 });
                }
            } else if next == BANNER {
                self.banner.set_focus(if sideways && !from_left {
                    self.banner.controls() - 1
                } else {
                    0
                });
            }
        }
        self.stop = next;
        play_cue(
            feedback,
            &self.style,
            self.style.sounds.move_,
            self.focus_x(),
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

    fn update_board(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        // The quick action belongs to Triangle, wherever the focus is.
        if self.quick.handle(input, feedback) == Event::Activated {
            self.alerts += 1;
            self.icons[BELL_ICON as usize].set_badge(self.alerts);
            self.quick.at_mut(0).set_badge(self.alerts);
            self.say("QuickActionBar", "Event::activated", "fired() = 0");
            return;
        }
        if input.is_pressed(Action::West) {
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
            return;
        }
        {
            let group = self.group_at(self.stop);
            if let Some(group) = group {
                let event = group.handle(input, feedback);
                let exit = group.exit();
                if exit != Direction::None {
                    self.move_(exit, input, feedback);
                } else {
                    self.report_group(event);
                }
                return;
            }
        }
        if self.stop == SPLIT {
            let event = self.split.handle(input, feedback);
            if self.split.exit() != Direction::None {
                self.move_(self.split.exit(), input, feedback);
            } else {
                self.report_split(event);
            }
            return;
        }
        if self.stop == BANNER {
            let event = self.banner.handle(input, feedback);
            if self.banner.exit() != Direction::None {
                self.move_(self.banner.exit(), input, feedback);
            } else {
                self.report_banner(event, feedback);
            }
            return;
        }
        if input.nav != Direction::None {
            self.move_(input.nav, input, feedback);
            return;
        }
        if self.stop >= HOLD {
            let hold = &mut self.holds[(self.stop - HOLD) as usize];
            let event = hold.handle(input, feedback);
            if event == Event::Activated {
                let label = hold.label.clone();
                self.say("HoldButton", "Event::activated", &label);
            } else if event == Event::Refused {
                self.say("HoldButton", "Event::refused", "a tap shows the hint");
            }
            return;
        }
        if self.stop >= ICON && self.stop < SPLIT {
            let index = self.stop - ICON;

            let event = self.icons[index as usize].handle(input, feedback);
            if event == Event::Changed {
                self.say(
                    "IconButton",
                    "Event::changed",
                    if self.icons[index as usize].on() {
                        "on() = true"
                    } else {
                        "on() = false"
                    },
                );
            } else if event == Event::Refused {
                self.say("IconButton", "Event::refused", ICON_TIPS[index as usize]);
            } else if event == Event::Activated {
                if index == BELL_ICON {
                    self.alerts = 0;
                    self.icons[index as usize].set_badge(0);
                    self.quick.at_mut(0).set_badge(0);
                }
                self.say("IconButton", "Event::activated", ICON_TIPS[index as usize]);
            }
            return;
        }
        let button = self.button();
        let event = button.handle(input, feedback);
        if event == Event::Refused {
            let why = if button.loading() {
                "loading"
            } else {
                "disabled"
            };
            self.say("PushButton", "Event::refused", why);
        } else if event == Event::Activated {
            self.pushed(feedback);
        }
    }

    /// The push button that has the focus.
    fn button(&mut self) -> &mut PushButton {
        match self.stop {
            BANNER_TOGGLE => &mut self.banner_toggle,
            BANNER_KIND => &mut self.banner_kind,
            stop => &mut self.push[(stop - PUSH) as usize],
        }
    }

    fn pushed(&mut self, feedback: &mut Feedback) {
        let label = self.button().label.clone();
        self.say("PushButton", "Event::activated", &label);
        if self.stop == PUSH + TOUR_BUTTON {
            self.start_tour(feedback);
        } else if self.stop == PUSH + SAVE_BUTTON {
            let button = self.button();
            button.set_loading(true);
            button.label = "Saving".to_string();
            self.saving = 2.2;
        } else if self.stop == BANNER_TOGGLE {
            if self.banner.is_shown() {
                self.banner.hide(feedback);
            } else {
                self.banner.show(feedback);
            }
        } else if self.stop == BANNER_KIND {
            self.notice = (self.notice + 1) % NOTICE_COUNT;
            self.apply_notice();
            self.banner.show(feedback);
        }
    }

    fn report_group(&mut self, event: Event) {
        if event == Event::None || event == Event::Moved {
            return;
        }
        let Some(group) = self.group(self.stop) else {
            return;
        };
        let (focus, selected, on) = (
            group.focus(),
            group.selected(),
            group.is_selected(group.focus()),
        );
        let label = &group.items()[focus as usize].label.clone();
        if event == Event::Refused {
            self.say("ButtonGroup", "Event::refused", label);
            return;
        }
        if self.stop == TOOLBAR {
            // Copying or cutting gives Paste something to do.
            if focus < 2 {
                self.toolbar.item(2).disabled = false;
            }
            self.say("ButtonGroup", "Event::activated", label);
            return;
        }
        let text = if self.stop == VIEW {
            format!("selected() = {}", selected)
        } else {
            format!("{} is {}", label, if on { "on" } else { "off" })
        };
        self.say("ButtonGroup", "Event::changed", &text);
    }

    fn report_split(&mut self, event: Event) {
        if event == Event::Activated {
            let text = if self.split.choice() < 0 {
                format!("choice() = -1, \"{}\"", &self.split.label)
            } else {
                format!(
                    "choice() = {}, \"{}\"",
                    self.split.choice(),
                    &self.split.menu_2().items()[self.split.choice() as usize].label
                )
            };
            self.say("SplitButton", "Event::activated", &text);
        } else if event == Event::Cancelled {
            self.say("SplitButton", "Event::cancelled", "the menu closed");
        } else if event == Event::Refused {
            self.say("SplitButton", "Event::refused", "");
        }
    }

    fn report_banner(&mut self, event: Event, feedback: &mut Feedback) {
        if event == Event::Activated {
            let choice = self.banner.choice();
            let text = format!("\"{}\"", self.banner.actions()[choice as usize]);
            self.say("Banner", "Event::activated", &text);
            // The second action is the "not now" of every notice.
            if choice == 1 {
                self.banner.hide(feedback);
            }
        } else if event == Event::Cancelled {
            self.say("Banner", "Event::cancelled", "dismissed");
        } else if event == Event::Refused {
            self.say("Banner", "Event::refused", "");
        }
    }

    fn start_tour(&mut self, feedback: &mut Feedback) {
        // A hard shadow is part of a button: the spotlight takes it in.
        let shadow = if self.theme.style == SurfaceStyle::Hard {
            self.theme.shadow_offset
        } else {
            0.0
        };
        let span = |first: i32, last: i32| -> Rect {
            let mut all = self.stop_rect(first);
            for stop in first + 1..=last {
                let r = self.stop_rect(stop);
                let bottom = (all.y + all.h).max(r.y + r.h);
                all.y = all.y.min(r.y);
                all.h = bottom - all.y;
                all.w = r.x + r.w - all.x;
            }
            all.w += shadow;
            all.h += shadow;
            all
        };
        let steps = vec![
CoachStep {
            target: span(PUSH, PUSH + PUSH_COUNT - 1),
            title: "Buttons".to_string(),
            text:
                "Four kinds and three sizes. A loading button refuses input until its work is done."
                    .to_string(),
            placement: TooltipPlacement::Below,
        },
CoachStep {
            target: span(ICON, ICON + ICON_COUNT - 1),
            title: "Icon buttons".to_string(),
            text: "Their names live in tooltips. Two are toggles and the bell carries a count."
                .to_string(),
            placement: TooltipPlacement::Below,
        },
CoachStep {
            target: span(SPLIT, TOOLBAR),
            title: "Groups".to_string(),
            text: "A toolbar is one stop for the focus. The chevron opens a menu of alternatives."
                .to_string(),
            placement: TooltipPlacement::Below,
        },
CoachStep {
            target: span(HOLD, HOLD + HOLD_COUNT - 1),
            title: "Hold to confirm".to_string(),
            text: "Keep the button down until it is full. A tap only shows a hint.".to_string(),
            placement: TooltipPlacement::Above,
        },
CoachStep {
            target: self.quick.rect(&self.context.fonts, 0),
            title: "Quick action".to_string(),
            text: "Triangle fires it from anywhere on the page.".to_string(),
            placement: TooltipPlacement::Left,
        }];
        self.coach.start(steps, feedback);
    }

    fn update_coach(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.coach.handle(input, feedback);
        let text = format!(
            "step() = {} of {}",
            self.coach.step() + 1,
            self.coach.count()
        );
        if event == Event::Changed {
            self.say("CoachMark", "Event::changed", &text);
        } else if event == Event::Activated {
            self.say("CoachMark", "Event::activated", "the tour was finished");
        } else if event == Event::Cancelled {
            self.say("CoachMark", "Event::cancelled", "the tour was skipped");
        }
    }

    fn apply_notice(&mut self) {
        let notice = &NOTICES[self.notice as usize];
        self.banner.style.kind = notice.kind;
        self.banner.title = notice.title.to_string();
        self.banner.body = notice.body.to_string();
        let mut actions = vec![notice.first.to_string()];
        if !notice.second.is_empty() {
            actions.push(notice.second.to_string());
        }
        self.banner.set_actions(actions);
        self.banner_kind.label = format!("{}{}", "Kind: ", notice.name);
    }

    fn themed(&self, style: &mut ComponentStyle) {
        style.theme = self.theme;
        style.reduced_motion = self.reduced;
    }

    /// Every variant starts from the components' defaults, so what it does not
    /// name is the default. State (focus, selections, what is open) is kept.
    fn apply_variant(&mut self) {
        self.style.theme = self.theme;
        self.style.reduced_motion = self.reduced;
        let size = if self.variant == 1 {
            ButtonSize::Small
        } else if self.variant == 2 {
            ButtonSize::Large
        } else {
            ButtonSize::Medium
        };
        let all = EdgeExits {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        // ---- push buttons: the kinds and sizes stay, they are the point ----
        let roles = [
            ButtonRole::Primary,
            ButtonRole::Secondary,
            ButtonRole::Ghost,
            ButtonRole::Danger,
            ButtonRole::Secondary,
            ButtonRole::Primary,
            ButtonRole::Secondary,
            ButtonRole::Secondary,
        ];
        for i in 0..PUSH_COUNT {
            let mut style = PushButtonStyle::default();
            self.themed(&mut style.base);
            style.role = roles[i as usize];
            style.glyph_tinted = self.variant != 2;
            style.spinner = if self.variant == 1 {
                SpinnerKind::Dots
            } else {
                SpinnerKind::Arc
            };
            if i == 4 {
                style.size = ButtonSize::Small;
            } else if i == 5 {
                style.size = ButtonSize::Large;
            }
            self.push[i as usize].style = style;
        }
        let mut plain = PushButtonStyle::default();
        self.themed(&mut plain.base);
        plain.role = ButtonRole::Secondary;
        // Their labels are long: they follow the variant down, not up.
        plain.size = if self.variant == 1 {
            ButtonSize::Small
        } else {
            ButtonSize::Medium
        };
        self.banner_toggle.style = plain;
        self.banner_kind.style = plain;
        // ---- icon buttons ----
        for i in 0..ICON_COUNT {
            let mut style = IconButtonStyle::default();
            self.themed(&mut style.base);
            style.size = if self.variant == 1 {
                56.0
            } else if self.variant == 2 {
                72.0
            } else {
                64.0
            };
            style.shape = if self.variant == 1 {
                IconButtonShape::Round
            } else {
                IconButtonShape::Square
            };
            style.toggle = i < 2;
            style.role = if self.variant == 3 {
                ButtonRole::Ghost
            } else {
                ButtonRole::Secondary
            };
            style.tip_inverted = self.variant != 2;
            style.tip_placement = if self.variant == 2 {
                TooltipPlacement::Below
            } else {
                TooltipPlacement::Above
            };
            self.icons[i as usize].style = style;
        }
        // ---- split button ----
        {
            let mut style = SplitButtonStyle::default();
            self.themed(&mut style.base);
            style.size = size;
            style.exits = all;
            style.role = if self.variant == 3 {
                ButtonRole::Secondary
            } else {
                ButtonRole::Primary
            };
            style.swap_on_choose = self.variant == 3;
            self.split.style = style;
        }
        // ---- groups ----
        {
            let mut style = ButtonGroupStyle::default();
            self.themed(&mut style.base);
            style.size = size;
            style.exits = all;
            style.joined = self.variant != 2;
            style.padding = 14.0; // the labels are centred: all the room is theirs
            style.role = if self.variant == 3 {
                ButtonRole::Ghost
            } else {
                ButtonRole::Secondary
            };
            self.toolbar.style = style;
            style.role = ButtonRole::Secondary;
            style.mode = GroupMode::Exclusive;
            style.joined = self.variant < 2;
            // Large and apart, the labels need the room the icons took.
            style.icon_width = if self.variant == 1 {
                22.0
            } else if self.variant == 2 {
                0.0
            } else {
                26.0
            };
            self.view.style = style;
            style.mode = GroupMode::Multiple;
            style.joined = self.variant == 1 || self.variant == 3;
            style.icon_width = 0.0;
            style.selected_role = if self.variant == 3 {
                ButtonRole::Danger
            } else {
                ButtonRole::Primary
            };
            self.filters.style = style;
        }
        // ---- hold buttons ----
        let kinds = [HoldVariant::Fill, HoldVariant::Ring, HoldVariant::Underline];
        let hold_roles = [
            ButtonRole::Danger,
            ButtonRole::Secondary,
            ButtonRole::Primary,
        ];
        for i in 0..HOLD_COUNT {
            let mut style = HoldButtonStyle::default();
            self.themed(&mut style.base);
            style.size = size;
            style.role = hold_roles[i as usize];
            style.variant = kinds[i as usize];
            if self.variant == 2 {
                style.variant = HoldVariant::Ring;
            } else if self.variant == 3 {
                style.variant = HoldVariant::Underline;
            }
            style.hold_seconds = if self.variant == 1 { 0.9 } else { 1.2 };
            style.glyph_tinted = self.variant != 2;
            self.holds[i as usize].style = style;
        }
        // ---- quick action ----
        {
            let mut style = QuickActionBarStyle::default();
            self.themed(&mut style.base.base);
            style.base.collapse_after = if self.variant == 1 { 2.5 } else { 0.0 };
            style.base.height = if self.variant == 1 {
                48.0
            } else if self.variant == 2 {
                64.0
            } else {
                56.0
            };
            style.base.glyph_size = if self.variant == 1 {
                28.0
            } else if self.variant == 2 {
                36.0
            } else {
                32.0
            };
            style.base.role = if self.variant == 2 {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            };
            style.base.glyph_tinted = self.variant != 2;
            self.quick.style = style;
            if self.variant == 1 {
                self.quick.at_mut(0).expand();
            }
        }
        // ---- banner ----
        {
            let mut style = BannerStyle::default();
            self.themed(&mut style.base);
            style.kind = NOTICES[self.notice as usize].kind;
            style.exits = all;
            const LOOKS: [BannerLook; 4] = [
                BannerLook::Tinted,
                BannerLook::Outlined,
                BannerLook::Filled,
                BannerLook::Accent,
            ];
            style.look = LOOKS[self.variant as usize];
            if self.variant == 1 {
                style.padding = 16.0;
                style.icon_size = 32.0;
                style.min_height = 68.0;
                style.title_size = 22.0;
                style.body_size = 19.0;
                style.button_height = 40.0;
                style.button_text = 18.0;
                style.close_size = 38.0;
            }
            self.banner.style = style;
        }
        // ---- coach mark ----
        {
            let mut style = CoachMarkStyle::default();
            self.themed(&mut style.base);
            // Tight enough to leave the captions over the rows in the dark.
            style.spot_padding = 8.0;
            if self.variant == 1 {
                style.width = 400.0;
                style.padding = 20.0;
                style.title_size = 24.0;
                style.text_size = 20.0;
                style.spot_padding = 6.0;
            } else if self.variant == 2 {
                style.scrim = 0.78;
                style.ring_width = 5.0;
                style.counter = false;
            }
            self.coach.style = style.clone();
        }
        self.layout();
    }
}

impl Page for ActionsPage {
    fn title(&self) -> &'static str {
        "Actions"
    }

    fn summary(&self) -> &'static str {
        "Buttons, groups, hold to confirm, quick actions, a banner, a tour"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize]
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.coach.dismiss();
        self.split.dismiss();
        for hold in &mut self.holds {
            hold.reset();
        }
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.age += dt;
        if self.coach.is_open() {
            self.update_coach(input, feedback);
        } else if self.split.menu_open() {
            let event = self.split.handle(input, feedback);
            self.report_split(event);
        } else {
            self.update_board(input, feedback);
        }
        if self.saving > 0.0 {
            self.saving -= dt;
            if self.saving <= 0.0 {
                self.push[SAVE_BUTTON as usize].set_loading(false);
                self.push[SAVE_BUTTON as usize].label = "Save".to_string();
                self.say("PushButton", "set_loading(false)", "saved");
            }
        }
        self.banner_toggle.label = (if self.banner.is_shown() {
            "Hide banner"
        } else {
            "Show banner"
        })
        .to_string();
        // The banner left with the focus in it: the button that brings it back.
        if self.stop == BANNER && !self.banner.is_shown() {
            self.stop = BANNER_TOGGLE;
        }
        let modal = self.coach.is_open() || self.split.menu_open();
        for i in 0..PUSH_COUNT {
            self.push[i as usize].set_active(!modal && self.stop == PUSH + i);
        }
        for i in 0..ICON_COUNT {
            self.icons[i as usize].set_active(!modal && self.stop == ICON + i);
        }
        for i in 0..HOLD_COUNT {
            self.holds[i as usize].set_active(!modal && self.stop == HOLD + i);
        }
        self.split
            .set_active(self.stop == SPLIT && !self.coach.is_open());
        self.toolbar.set_active(!modal && self.stop == TOOLBAR);
        self.view.set_active(!modal && self.stop == VIEW);
        self.filters.set_active(!modal && self.stop == FILTERS);
        self.banner_toggle
            .set_active(!modal && self.stop == BANNER_TOGGLE);
        self.banner_kind
            .set_active(!modal && self.stop == BANNER_KIND);
        self.banner.set_active(!modal && self.stop == BANNER);
        self.banner.update(dt);
        self.layout();
        for button in &mut self.push {
            button.update(dt);
        }
        for button in &mut self.icons {
            button.update(dt);
        }
        for hold in &mut self.holds {
            hold.update(dt);
        }
        self.split.update(dt);
        self.toolbar.update(dt);
        self.view.update(dt);
        self.filters.update(dt);
        self.banner_toggle.update(dt);
        self.banner_kind.update(dt);
        self.quick.update(dt);
        self.coach.update(dt);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        self.banner.draw(canvas);
        for row in 1..ROWS {
            let arrive = if self.reduced {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, row - 1, 0.05, 0.34)
            };
            list.push_opacity(arrive);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.reduced {
                    0.0
                } else {
                    18.0 * (1.0 - arrive)
                },
            );
            for &caption in &CAPTIONS {
                if caption.row != row {
                    continue;
                }
                let active = self.stop >= caption.first && self.stop <= caption.last;
                paint.label(
                    caption.text,
                    caption.x + (if active { nudge } else { 0.0 }),
                    self.row_top(row) + CAPTION,
                    20.0,
                    if active {
                        paint.page_text()
                    } else {
                        paint.page_text_muted()
                    },
                    Align::Left,
                );
            }
            match row {
                1 => {
                    for button in &self.push {
                        button.draw(canvas);
                    }
                }
                2 => {
                    for button in &self.icons {
                        button.draw(canvas);
                    }
                    self.split.draw(canvas);
                    self.toolbar.draw(canvas);
                }
                3 => {
                    self.view.draw(canvas);
                    self.filters.draw(canvas);
                    self.banner_toggle.draw(canvas);
                    self.banner_kind.draw(canvas);
                }
                _ => {
                    for hold in &self.holds {
                        hold.draw(canvas);
                    }
                }
            }
            list.pop_transform();
            list.pop_opacity();
        }
        let pill = self.quick.rect(canvas.fonts, 0);
        paint.label(
            "QuickActionBar",
            PAGE_AREA.x + PAGE_AREA.w,
            pill.y - 22.0,
            20.0,
            paint.page_text_muted(),
            Align::Right,
        );
        self.quick.draw(canvas);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 22.0, 1200.0),
                PAGE_AREA.x,
                STATUS_Y,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        // Last: the things that float over the board.
        for button in &self.icons {
            button.draw_tooltip(canvas);
        }
        self.split.draw_menu(canvas);
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        self.coach.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.coach.is_open() {
            if self.coach.step() == 0 {
                return &TOUR_FIRST;
            }
            return if self.coach.step() + 1 >= self.coach.count() {
                &TOUR_LAST
            } else {
                &TOUR_HINTS
            };
        }
        if self.split.menu_open() {
            return &MENU_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_actions_page(context: &Context) -> Box<dyn Page> {
    Box::new(ActionsPage::new(context))
}
