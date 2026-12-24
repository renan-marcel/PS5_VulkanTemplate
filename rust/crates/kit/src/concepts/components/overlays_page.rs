// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: Dialog, Sheet, ToastStack and Tooltip.
//!
//! A board of triggers, one column per component. Cross fires the focused
//! trigger: a dialog of each kind, a sheet from each edge (one holds a
//! ui::ListView through the content slot), a toast of each kind. A tooltip
//! follows the focus and says what the trigger does; the last column sets the
//! side it prefers. While a dialog or a sheet is open it takes every input.
//! Square changes the knobs of all four components together.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{clamp01, cubic_out, stagger};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, default_theme,
    fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::dialog::{
    Dialog, DialogAlign, DialogButton, DialogButtons, DialogContent, DialogStyle,
};
use crate::ui::components::list::{ListItem, ListStyle, ListView};
use crate::ui::components::overlay::{StatusKind, wrap_body};
use crate::ui::components::sheet::{Sheet, SheetEdge, SheetStyle};
use crate::ui::components::toast::{ToastAnchor, ToastStack, ToastStyle};
use crate::ui::components::tooltip::{Tooltip, TooltipPlacement, TooltipStyle};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::Pulse;
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const COLUMNS: i32 = 4;
const ROWS: i32 = 4;
const COLUMN_WIDTH: f32 = 280.0;
const COLUMN_STEP: f32 = 308.0;
const CAPTION_Y: f32 = 268.0;
const BOARD_TOP: f32 = 344.0;
const BUTTON_HEIGHT: f32 = 60.0;
/// Rows stand far enough apart for a tooltip to fit between them.
const ROW_STEP: f32 = 122.0;
const STATUS_Y: f32 = 930.0;
/// Toasts get a lane of their own beside the board, so a notification never
/// lands on the trigger that sent it.
const LANE: Rect = Rect::new(1344.0, 344.0, 480.0, 608.0);
/// The tooltip is kept inside the board: on the last column "right" must flip.
const TIP_BOUNDS: Rect = Rect::new(72.0, 252.0, 1252.0, 716.0);
/// The gallery draws its hint row over the page: keep content above it.
const HINT_TOP: f32 = 968.0;
const DIALOGS: i32 = 0;
const SHEETS: i32 = 1;
const TOASTS: i32 = 2;
const TOOLTIPS: i32 = 3;
#[derive(Clone, Copy, Default)]
struct Trigger {
    /// nothing: the column has no such row
    label: &'static str,
    tip: &'static str,
}

static CAPTIONS: [&str; 4] = ["Dialog", "Sheet", "ToastStack", "Tooltip"];
static TRIGGERS: [[Trigger; 4]; 4] = [
    [
        Trigger {
            label: "Information",
            tip: "One answer under an info icon",
        },
        Trigger {
            label: "Confirm",
            tip: "Two answers: the focus opens on the main one",
        },
        Trigger {
            label: "Destructive",
            tip: "The focus opens on the safe answer",
        },
        Trigger {
            label: "Three choices",
            tip: "Left and right move, the ends refuse softly",
        },
    ],
    [
        Trigger {
            label: "Left edge",
            tip: "The page draws the content through the slot",
        },
        Trigger {
            label: "Right edge",
            tip: "A ui::ListView lives in the content slot",
        },
        Trigger {
            label: "Bottom edge",
            tip: "A shelf of covers; back closes it",
        },
        Trigger { label: "", tip: "" },
    ],
    [
        Trigger {
            label: "Info",
            tip: "Toasts never take the focus",
        },
        Trigger {
            label: "Success",
            tip: "Each toast chimes once, when it appears",
        },
        Trigger {
            label: "Warning",
            tip: "More than the limit wait in a queue",
        },
        Trigger {
            label: "Danger",
            tip: "The bar shows the time left",
        },
    ],
    [
        Trigger {
            label: "Above",
            tip: "Prefers the room above its anchor",
        },
        Trigger {
            label: "Below",
            tip: "Prefers the room below its anchor",
        },
        Trigger {
            label: "Left",
            tip: "Sits to the left of its anchor",
        },
        Trigger {
            label: "Right",
            tip: "No room on the right of the board: it flips",
        },
    ],
];
static PLACEMENTS: [TooltipPlacement; 4] = [
    TooltipPlacement::Above,
    TooltipPlacement::Below,
    TooltipPlacement::Left,
    TooltipPlacement::Right,
];
static TOAST_KINDS: [StatusKind; 4] = [
    StatusKind::Info,
    StatusKind::Success,
    StatusKind::Warning,
    StatusKind::Danger,
];
static TOAST_TITLES: [&str; 4] = [
    "Download ready",
    "Progress saved",
    "Controller battery low",
    "Connection lost",
];
static TOAST_BODIES: [&str; 4] = [
    "Lantern Pass, 2.4 GB",
    "Slot 2, chapter 8",
    "About 20 minutes left",
    "Trying again in 10 seconds",
];
static EDGES: [SheetEdge; 3] = [SheetEdge::Left, SheetEdge::Right, SheetEdge::Bottom];
static SHEET_TITLES: [&str; 3] = ["Details", "Up next", "Recently played"];
const SHEET_COUNT: i32 = 3;
const LIST_SHEET: i32 = 1;
static VARIANTS: [&str; 3] = [
    "Frosted, centred",
    "Compact toasts, top-centre",
    "Solid, stacked buttons, bottom",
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
        label: "Open",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static MODAL_HINTS: [Hint; 3] = [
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
const WEST: u32 = action_bit(Action::West);
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.6,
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
        wait: 0.5,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: 0,
        nav: Direction::Right,
        capture: "overlays",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: BACK,
        nav: Direction::None,
        capture: "overlays-sheet",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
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
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: WEST,
        nav: Direction::None,
        capture: "overlays-toasts",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: WEST,
        nav: Direction::None,
        capture: "overlays-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: BACK,
        nav: Direction::None,
        capture: "overlays-bottom",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: WEST,
        ..TourStep::DEFAULT
    },
];
fn rows_in(column: i32) -> i32 {
    let mut rows: i32 = 0;
    while rows < ROWS && !TRIGGERS[column as usize][rows as usize].label.is_empty() {
        rows += 1;
    }
    rows
}

fn trigger_rect(column: i32, row: i32) -> Rect {
    Rect::new(
        PAGE_AREA.x + column as f32 * COLUMN_STEP,
        BOARD_TOP + row as f32 * ROW_STEP,
        COLUMN_WIDTH,
        BUTTON_HEIGHT,
    )
}

struct OverlaysPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    /// the board's own cues and highlight
    style: ComponentStyle,
    dialog: Dialog,
    sheets: [Sheet; SHEET_COUNT as usize],
    list: ListView,
    toasts: ToastStack,
    tooltip: Tooltip,
    highlight: Highlight,
    press: Pulse,
    placement: TooltipPlacement,
    column: i32,
    row: i32,
    variant: i32,
    clock: f32,
    age: f32,
    status: String,
}

impl OverlaysPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            style: ComponentStyle::default(),
            dialog: Dialog::default(),
            sheets: Default::default(),
            list: ListView::default(),
            toasts: ToastStack::default(),
            tooltip: Tooltip::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
            placement: TooltipPlacement::Above,
            column: 0,
            row: 0,
            variant: 0,
            clock: 0.0,
            age: 0.0,
            status: String::new(),
        };
        for i in 0..SHEET_COUNT {
            this.sheets[i as usize].set_title(SHEET_TITLES[i as usize].to_string());
        }
        let mut queue: Vec<ListItem> = Vec::new();
        {
            let mut i: usize = 0;
            while i < 9 && i < this.context.catalog.size() {
                let title = this.context.catalog.at(i);
                let item = ListItem {
                    title: title.title.to_string(),
                    subtitle: format!("{} · {}", title.genre, title.studio),
                    ..ListItem::default()
                };
                queue.push(item);
                i += 1;
            }
        }
        this.list.set_items(queue);
        let shared = context.clone();
        this.list.leading = Some(Rc::new(
            move |canvas: &Canvas<'_>, box_: Rect, _: &ListItem, index: i32, focus: f32| {
                let size = 48.0 + 6.0 * focus;
                Self::draw_cover(
                    &shared,
                    canvas,
                    index as usize,
                    Rect::new(box_.cx() - size * 0.5, box_.cy() - size * 0.5, size, size),
                    10.0,
                );
            },
        ));

        this.restyle(default_theme(), false);
        this.highlight.snap(trigger_rect(this.column, this.row));
        this
    }

    fn modal(&self) -> bool {
        if self.dialog.is_open() {
            return true;
        }
        for sheet in &self.sheets {
            if sheet.is_open() {
                return true;
            }
        }
        false
    }

    fn open_sheet(&self) -> Option<usize> {
        self.sheets.iter().position(|sheet| sheet.is_open())
    }

    /// Every variant starts from the components' defaults, so what it does not
    /// name is the default. State (what is open, the focus) is left alone.
    fn apply_variant(&mut self) {
        self.style.theme = self.theme;
        self.style.reduced_motion = self.reduced;
        let mut dialog = DialogStyle::default();
        let mut sheet = SheetStyle::default();
        let mut toast = ToastStyle::default();
        let mut tip = TooltipStyle::default();
        let mut rows = ListStyle::default();
        let mut toast_bounds = LANE;
        let mut side: f32 = 560.0;
        let mut bottom: f32 = 400.0;
        tip.delay = 0.35;
        toast.margin = 0.0;
        toast.width = LANE.w;
        toast.duration = 5.0;
        toast.anchor = ToastAnchor::TopRight;
        self.placement = TooltipPlacement::Above;
        if self.variant == 2 {
            dialog.frosted = false;
            dialog.buttons = DialogButtons::Stacked;
            dialog.align = DialogAlign::Bottom;
            dialog.centered = false;
            dialog.width = 680.0;
            dialog.bottom_margin = 1080.0 - HINT_TOP + 24.0;
            sheet.frosted = false;
            sheet.margin = 28.0;
            sheet.handle = false;
            side = 520.0;
            toast.anchor = ToastAnchor::BottomRight;
            toast.progress = false;
            tip.inverted = false;
            self.placement = TooltipPlacement::Below;
        } else if self.variant == 1 {
            dialog.width = 600.0;
            dialog.padding = 32.0;
            dialog.icon_size = 48.0;
            dialog.title_size = 30.0;
            dialog.body_size = 22.0;
            dialog.button_height = 56.0;
            dialog.scrim = 0.35;
            sheet.padding = 28.0;
            sheet.title_size = 28.0;
            sheet.scrim = 0.35;
            side = 460.0;
            bottom = 340.0;
            toast_bounds = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
            toast.anchor = ToastAnchor::TopCenter;
            toast.margin = 36.0;
            toast.width = 320.0;
            toast.padding = 14.0;
            toast.gap = 8.0;
            toast.icon_size = 28.0;
            toast.title_size = 21.0;
            toast.body_lines = 0;
            toast.frosted = true;
            tip.text_size = 18.0;
            tip.padding_x = 14.0;
            tip.padding_y = 8.0;
            tip.pointer = 0.0;
            self.placement = TooltipPlacement::Below;
        }
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        // The gallery draws its hints over the page: sheets stop above them.
        sheet.footer = VIRTUAL_HEIGHT - HINT_TOP;
        tip.max_width = 520.0;
        // The gallery captures the blurred screen only for glass themes; in
        // the others its glass texture holds nothing worth showing.
        let blurred = self.theme.style == SurfaceStyle::Glass;
        dialog.frosted = dialog.frosted && blurred;
        sheet.frosted = sheet.frosted && blurred;
        toast.frosted = toast.frosted && blurred;
        themed(&mut dialog.base);
        themed(&mut sheet.base);
        themed(&mut toast.base);
        themed(&mut tip.base);
        themed(&mut rows.base);
        self.dialog.style = dialog;
        for i in 0..SHEET_COUNT {
            let target = &mut self.sheets[i as usize];
            target.style = sheet;
            target.style.edge = EDGES[i as usize];
            target.style.size = if EDGES[i as usize] == SheetEdge::Bottom {
                bottom
            } else {
                side
            };
        }
        self.toasts.style = toast;
        self.toasts.set_bounds(toast_bounds);
        self.tooltip.style = tip;
        self.tooltip.set_bounds(TIP_BOUNDS);
        rows.leading_width = 54.0;
        rows.row_height = 78.0;
        rows.title_size = 25.0;
        rows.subtitle_size = 19.0;
        rows.padding = 16.0;
        self.list.style = rows;
        self.list.set_items(self.list.items().to_vec());
        let mut area = self.sheets[LIST_SHEET as usize].content_rect();
        area.h = area.h.min(HINT_TOP - area.y);
        self.list.set_bounds(area);
    }

    fn say(&mut self, who: &str, what: &str, detail: &str) {
        self.status = format!("{}  ·  {}", who, what);
        if !detail.is_empty() {
            self.status.push_str(&format!("  ·  {}", detail));
        }
    }

    fn update_board(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let x = trigger_rect(self.column, self.row).cx();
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
        if input.nav != Direction::None {
            let mut column = self.column;
            let mut row = self.row;
            if input.nav == Direction::Left {
                column -= 1;
            } else if input.nav == Direction::Right {
                column += 1;
            } else if input.nav == Direction::Up {
                row -= 1;
            } else {
                row += 1;
            }
            if !(0..COLUMNS).contains(&column) || row < 0 || row >= rows_in(self.column) {
                refuse(feedback, &self.style, input, self.highlight.refusal(), x);
                return;
            }
            self.column = column;
            // A shorter column takes the focus on its last row.
            self.row = row.min(rows_in(self.column) - 1);
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.move_,
                trigger_rect(self.column, self.row).cx(),
                1.0,
                1.0,
            );
            return;
        }
        if input.is_pressed(Action::Confirm) {
            self.press.trigger(1.0);
            self.fire(feedback);
        }
    }

    fn fire(&mut self, feedback: &mut Feedback) {
        match self.column {
            DIALOGS => {
                self.dialog
                    .open_content(self.dialog_content(self.row), feedback);
                self.say(
                    "Dialog",
                    "open()",
                    TRIGGERS[self.column as usize][self.row as usize].label,
                );
            }
            SHEETS => {
                if self.row == LIST_SHEET {
                    self.list.set_focus(0, true);
                    self.list.enter();
                }
                self.sheets[self.row as usize].open(feedback);
                self.say(
                    "Sheet",
                    "open()",
                    TRIGGERS[self.column as usize][self.row as usize].label,
                );
            }
            TOASTS => {
                self.toasts.push(
                    TOAST_KINDS[self.row as usize],
                    TOAST_TITLES[self.row as usize].to_string(),
                    TOAST_BODIES[self.row as usize].to_string(),
                    0.0,
                );
                let text = format!(
                    "{} shown, {} waiting",
                    self.toasts.visible_count(),
                    self.toasts.queued_count()
                );
                self.say("ToastStack", "push()", &text);
            }
            _ => {
                self.placement = PLACEMENTS[self.row as usize];
                play_cue(
                    feedback,
                    &self.style,
                    self.style.sounds.change,
                    trigger_rect(self.column, self.row).cx(),
                    1.0,
                    1.0,
                );
                self.say(
                    "Tooltip",
                    "style.placement",
                    TRIGGERS[self.column as usize][self.row as usize].label,
                );
            }
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.dialog.handle(input, feedback);
        if event == Event::Activated {
            let choice = self.dialog.choice();
            let button = self.dialog.content().buttons[choice as usize].clone();
            let text = format!("choice() = {}, \"{}\"", choice, &button.label);
            self.say("Dialog", "Event::activated", &text);
            if button.destructive {
                self.toasts.push(
                    StatusKind::Success,
                    "Save deleted".to_string(),
                    "Slot 2 is free again".to_string(),
                    0.0,
                );
            }
        } else if event == Event::Cancelled {
            self.say("Dialog", "Event::cancelled", "");
        } else if event == Event::Refused {
            self.say("Dialog", "Event::refused", "");
        }
    }

    fn update_sheet(&mut self, sheet: usize, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.sheets[sheet].handle(input, feedback);
        if event == Event::Cancelled {
            self.say("Sheet", "Event::cancelled", "");
            return;
        }
        // The sheet only wants back: the rest belongs to what is inside it.
        if event != Event::None || sheet != LIST_SHEET as usize {
            return;
        }
        if self.list.handle(input, feedback) == Event::Activated {
            let name = self.list.items()[self.list.focus() as usize].title.clone();
            self.toasts.push(
                StatusKind::Success,
                "Added to the queue".to_string(),
                name.clone(),
                0.0,
            );
            self.say("Sheet", "the list inside returned Event::activated", &name);
            self.sheets[sheet].close(feedback);
        }
    }

    fn dialog_content(&self, row: i32) -> DialogContent {
        let mut content = DialogContent::default();
        match row {
            0 => {
                content.icon = StatusKind::Info;
                content.title = "Update installed".to_string();
                content.body = "Version 2.4 adds a photo mode and a chapter select. The notes are in the Extras menu.".to_string();
                content.buttons = vec![DialogButton {
                    label: "Continue".to_string(),
                    kind: ButtonKind::Primary,
                    destructive: false,
                }];
            }
            1 => {
                content.icon = StatusKind::Question;
                content.title = "Start a new journey?".to_string();
                content.body =
                    "Your current chapter keeps its own slot. You can return to it from Continue."
                        .to_string();
                content.buttons = vec![
                    DialogButton {
                        label: "Not now".to_string(),
                        kind: ButtonKind::Secondary,
                        destructive: false,
                    },
                    DialogButton {
                        label: "Start".to_string(),
                        kind: ButtonKind::Primary,
                        destructive: false,
                    },
                ];
                content.default_button = 1;
            }
            2 => {
                content.icon = StatusKind::Danger;
                content.title = "Delete this save?".to_string();
                content.body = "Slot 2, Lantern Pass, 63 hours. This cannot be undone.".to_string();
                content.buttons = vec![
                    DialogButton {
                        label: "Cancel".to_string(),
                        kind: ButtonKind::Secondary,
                        destructive: false,
                    },
                    DialogButton {
                        label: "Delete".to_string(),
                        kind: ButtonKind::Primary,
                        destructive: true,
                    },
                ];
                content.default_button = 1;
            }
            _ => {
                content.icon = StatusKind::Warning;
                content.title = "Leave without saving?".to_string();
                content.body =
                    "The controller layout was changed. Save it before going back to the menu?"
                        .to_string();
                content.buttons = vec![
                    DialogButton {
                        label: "Stay".to_string(),
                        kind: ButtonKind::Secondary,
                        destructive: false,
                    },
                    DialogButton {
                        label: "Discard".to_string(),
                        kind: ButtonKind::Secondary,
                        destructive: false,
                    },
                    DialogButton {
                        label: "Save".to_string(),
                        kind: ButtonKind::Primary,
                        destructive: false,
                    },
                ];
                content.default_button = 2;
            }
        }
        content
    }

    fn draw_cover(context: &Context, canvas: &Canvas<'_>, index: usize, art: Rect, radius: f32) {
        if index >= context.catalog.size() {
            return;
        }
        let title = context.catalog.at(index);
        if title.cover != 0 {
            canvas.list.image(
                title.cover,
                art,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                radius,
            );
        } else {
            canvas
                .list
                .gradient_rect(art, radius, title.mid, title.dark);
        }
    }

    /// The left sheet: plain drawing by the page, inside the slot's rectangle.
    fn draw_details(&self, canvas: &Canvas<'_>, area: Rect) {
        if self.context.catalog.size() == 0 {
            return;
        }
        let title = self.context.catalog.at(0);
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let art = (area.w * 0.4).min(168.0);
        Self::draw_cover(
            &self.context,
            canvas,
            0,
            Rect::new(area.x, area.y + 8.0, art, art),
            14.0,
        );
        let x = area.x + art + 24.0;
        let room = (area.x + area.w - x).max(40.0);
        paint.label(
            &fit_label(&paint, title.title, 28.0, room),
            x,
            area.y + 50.0,
            28.0,
            self.theme.text,
            Align::Left,
        );
        paint.body(
            &fit_body(&paint, title.studio, 21.0, room),
            x,
            area.y + 84.0,
            21.0,
            self.theme.text_muted,
            Align::Left,
        );
        paint.body(
            &fit_body(&paint, title.genre, 21.0, room),
            x,
            area.y + 114.0,
            21.0,
            self.theme.text_muted,
            Align::Left,
        );
        let mut value: [String; 3] = Default::default();
        value[0] = format!("{}", title.year);
        value[1] = format!("{} h", title.hours);
        value[2] = format!("{}", title.players);
        let names = ["Released", "Played", "Players"];
        let mut y = area.y + art + 60.0;
        for i in 0_i32..3 {
            paint.body(
                names[i as usize],
                area.x,
                y,
                22.0,
                self.theme.text_muted,
                Align::Left,
            );
            paint.label(
                &value[i as usize],
                area.x + area.w,
                y,
                22.0,
                self.theme.text,
                Align::Right,
            );
            canvas.list.rounded_rect(
                Rect::new(area.x, y + 14.0, area.w, 1.5),
                0.0,
                self.theme.text_muted.with_alpha(0.2),
            );
            y += 46.0;
        }
        y += 12.0;
        for line in &wrap_body(&paint, title.blurb, 22.0, area.w, 7) {
            if y > area.y + area.h {
                break;
            }
            paint.body(line, area.x, y, 22.0, self.theme.text, Align::Left);
            y += 32.0;
        }
    }

    /// The bottom sheet: a shelf of covers.
    fn draw_shelf(&self, canvas: &Canvas<'_>, area: Rect) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let gap: f32 = 30.0;
        let label: f32 = 34.0;
        // Stay inside the safe area and above the gallery's hint row.
        let left = area.x.max(PAGE_AREA.x);
        let right = (area.x + area.w).min(PAGE_AREA.x + PAGE_AREA.w);
        let bottom = (area.y + area.h).min(HINT_TOP);
        let size = (bottom - area.y - label - 8.0).clamp(60.0, 220.0);
        let mut x = left;
        {
            let mut i: usize = 0;
            while i < self.context.catalog.size() && x + size <= right + 0.5 {
                Self::draw_cover(
                    &self.context,
                    canvas,
                    i,
                    Rect::new(x, area.y + 4.0, size, size),
                    14.0,
                );
                paint.label(
                    &fit_label(&paint, self.context.catalog.at(i).genre, 20.0, size),
                    x,
                    area.y + size + label,
                    20.0,
                    self.theme.text_muted,
                    Align::Left,
                );
                x += size + gap;
                i += 1;
            }
        }
    }
}

impl Page for OverlaysPage {
    fn title(&self) -> &'static str {
        "Overlays"
    }

    fn summary(&self) -> &'static str {
        "ui::Dialog, ui::Sheet, ui::ToastStack, ui::Tooltip"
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
        self.dialog.dismiss();
        for sheet in &mut self.sheets {
            sheet.dismiss();
        }
        self.toasts.clear(true);
        self.tooltip.hide();
        self.status.clear();
        self.list.enter();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.age += dt;
        let sheet = self.open_sheet();
        if self.dialog.is_open() {
            self.update_dialog(input, feedback);
        } else if let Some(sheet) = sheet {
            self.update_sheet(sheet, input, feedback);
        } else {
            self.update_board(input, feedback);
        }
        // The label follows the focus, and steps aside for anything modal.
        let trigger = TRIGGERS[self.column as usize][self.row as usize];
        if self.modal() {
            self.tooltip.hide();
        } else {
            self.tooltip.style.placement = if self.column == TOOLTIPS {
                PLACEMENTS[self.row as usize]
            } else {
                self.placement
            };
            self.tooltip
                .show(trigger_rect(self.column, self.row), trigger.tip.to_string());
        }
        self.highlight.target(trigger_rect(self.column, self.row));
        self.highlight.update(dt, &self.style);
        self.press.update(dt, 8.0);
        self.dialog.update(dt);
        for each in &mut self.sheets {
            each.update(dt);
        }
        self.list.update(dt);
        self.toasts.update(dt, feedback);
        self.tooltip.update(dt);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        for column in 0..COLUMNS {
            let arrive = if self.reduced {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, column, 0.05, 0.34)
            };
            let x = trigger_rect(column, 0).x;
            list.push_opacity(arrive);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.reduced {
                    0.0
                } else {
                    20.0 * (1.0 - arrive)
                },
            );
            let active = column == self.column;
            paint.label(
                CAPTIONS[column as usize],
                x,
                CAPTION_Y,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
            for row in 0..rows_in(column) {
                let mut look = Look::default();
                if active && row == self.row {
                    look.press = clamp01(self.press.value);
                }
                paint.button(
                    trigger_rect(column, row),
                    TRIGGERS[column as usize][row as usize].label,
                    ButtonKind::Secondary,
                    look,
                );
            }
            list.pop_transform();
            list.pop_opacity();
        }
        paint.label(
            "Toasts land here",
            LANE.x,
            CAPTION_Y,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        // One ring for the whole board; the buttons draw none of their own.
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        self.highlight
            .draw(canvas, &self.style, ring, cubic_out(self.age / 0.3));
        if !self.status.is_empty() {
            paint.body(
                &self.status,
                PAGE_AREA.x,
                STATUS_Y,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        self.tooltip.draw(canvas);
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        for (i, sheet) in (0..).zip(&self.sheets) {
            sheet.draw_with(
                canvas,
                Some(&|canvas: &Canvas<'_>, area: Rect, _: f32| match i {
                    0 => self.draw_details(canvas, area),
                    LIST_SHEET => self.list.draw(canvas),
                    _ => self.draw_shelf(canvas, area),
                }),
            );
        }
        self.dialog.draw(canvas);
        // Toasts are above everything: they report on what just closed.
        self.toasts.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.modal() {
            return &MODAL_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_overlays_page(context: &Context) -> Box<dyn Page> {
    Box::new(OverlaysPage::new(context))
}
