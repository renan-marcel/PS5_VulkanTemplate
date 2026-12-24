// SPDX-License-Identifier: GPL-3.0-or-later
// NotificationBell. Copyright (C) 2026 BlackBearReloaded SPDX-License-Identifier: GPL-3.0-or-later
//! Component Library page: NotificationStack, NotificationCenter,
//!
//! A home screen that is not listening (covers, a shelf of recent titles) and,
//! above it, the things that interrupt it. A row of triggers sends
//! notifications: one that stays and asks a question, one that passes, one
//! that turns into a download and then into "Restart". The stack is drawn
//! over the page; the bell counts what was missed and opens the history in a
//! sheet. Triangle is the way in: it gives the stack the focus, or, in the
//! shortcut variant, fires the newest notification's main action directly.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, clamp01, cubic_out, stagger};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect, VIRTUAL_HEIGHT};
use crate::gfx::font::Align;
use crate::ui::components::badge::Avatar;
use crate::ui::components::button::{ButtonRole, draw_button_face};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, default_theme,
    fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::notification::{
    CloseReason, Notification, NotificationLook, NotificationStack, NotificationStyle,
};
use crate::ui::components::notification_bell::{NotificationBell, NotificationBellStyle};
use crate::ui::components::notification_center::{NotificationCenter, NotificationCenterStyle};
use crate::ui::components::overlay::{StatusKind, draw_status_icon};
use crate::ui::components::sheet::{Sheet, SheetEdge, SheetStyle};
use crate::ui::components::toast::ToastAnchor;
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::Pulse;
use crate::ui::theme::Theme;
use crate::ui::widgets::{Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use core::cell::Cell;
use core::cell::RefCell;

const CAPTION_Y: f32 = 258.0;
const TRIGGER_Y: f32 = 272.0;
const TRIGGER_HEIGHT: f32 = 58.0;
const TRIGGER_GAP: f32 = 14.0;
const BELL_SIZE: f32 = 64.0;
const BELL: Rect = Rect::new(
    PAGE_AREA.x + PAGE_AREA.w - BELL_SIZE,
    TRIGGER_Y - 3.0,
    BELL_SIZE,
    BELL_SIZE,
);
/// The gallery draws its hint row over the page: keep content above it.
const HINT_TOP: f32 = 968.0;
/// Where notifications live: under the triggers, over the home screen.
const STACK_BOUNDS: Rect = Rect::new(PAGE_AREA.x, 350.0, PAGE_AREA.w, 610.0);
const COVERS_CAPTION_Y: f32 = 378.0;
const COVERS_TOP: f32 = 394.0;
const COVER_SIZE: f32 = 228.0;
const SHELF_CAPTION_Y: f32 = 730.0;
const SHELF_TOP: f32 = 746.0;
const SHELF_HEIGHT: f32 = 150.0;
const DOWNLOAD_SECONDS: f32 = 4.2;
/// megabytes, invented
const DOWNLOAD_SIZE: i32 = 120;
const UPDATE_AVAILABLE: i32 = 0;
const FRIEND_ONLINE: i32 = 1;
const LOW_BATTERY: i32 = 2;
const SAVE_FAILED: i32 = 3;
const BURST: i32 = 4;
const TRIGGER_COUNT: i32 = 6;
/// the bell is the row's last stop
const BELL_FOCUS: i32 = TRIGGER_COUNT;
#[derive(Clone, Copy, Default)]
struct TriggerInfo {
    label: &'static str,
    /// the small symbol before the label
    kind: StatusKind,
}

static TRIGGERS: [TriggerInfo; 6] = [
    TriggerInfo {
        label: "Update available",
        kind: StatusKind::Info,
    },
    TriggerInfo {
        label: "Friend online",
        kind: StatusKind::Success,
    },
    TriggerInfo {
        label: "Low battery",
        kind: StatusKind::Warning,
    },
    TriggerInfo {
        label: "Save failed",
        kind: StatusKind::Danger,
    },
    TriggerInfo {
        label: "Burst of five",
        kind: StatusKind::None,
    },
    TriggerInfo {
        label: "Clear all",
        kind: StatusKind::None,
    },
];
const TAG_UPDATE: i32 = 1;
const TAG_DOWNLOAD: i32 = 2;
const TAG_INSTALLED: i32 = 3;
const TAG_SAVE: i32 = 4;
const TAG_REQUEST: i32 = 5;
static VARIANTS: [&str; 3] = [
    "Cards, top right, focus",
    "Compact, bottom centre, shortcut",
    "Accent, bottom right, two at a time",
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
const SHORTCUT_VARIANT: i32 = 1;
static HINTS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Send",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Focus notifications",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static SHORTCUT_HINTS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Send",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Newest action",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static STACK_HINTS: [Hint; 3] = [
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
        label: "Back to the page",
        ..Hint::DEFAULT
    },
];
static CENTER_HINTS: [Hint; 3] = [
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
const NORTH: u32 = action_bit(Action::North);
const WEST: u32 = action_bit(Action::West);
static TOUR: [TourStep; 23] = [
    TourStep {
        wait: 0.6,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: NORTH,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: CONFIRM,
        nav: Direction::None,
        capture: "notifications",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.7,
        press: 0,
        nav: Direction::Right,
        capture: "notifications-progress",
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
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.7,
        press: 0,
        nav: Direction::Right,
        capture: "notifications-queue",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: 0,
        nav: Direction::Down,
        capture: "notifications-center",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: WEST,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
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
        wait: 0.3,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.1,
        press: WEST,
        nav: Direction::None,
        capture: "notifications-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.1,
        press: WEST,
        nav: Direction::None,
        capture: "notifications-accent",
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
];
fn trigger_rect(index: i32) -> Rect {
    let room = BELL.x - 28.0 - PAGE_AREA.x;
    let count = TRIGGER_COUNT as f32;
    let width = (room - TRIGGER_GAP * (count - 1.0)) / count;
    Rect::new(
        PAGE_AREA.x + index as f32 * (width + TRIGGER_GAP),
        TRIGGER_Y,
        width,
        TRIGGER_HEIGHT,
    )
}

fn reason_name(reason: CloseReason) -> &'static str {
    match reason {
        CloseReason::TimedOut => "timed_out",
        CloseReason::Closed => "closed",
        CloseReason::Action => "action",
        _ => "dismissed",
    }
}

struct NotificationsPage {
    context: Context,
    theme: Theme,
    /// The current theme again, for the pictures inside notifications.
    picture_theme: Rc<Cell<Theme>>,
    reduced: bool,
    /// the board's own cues and highlight
    style: ComponentStyle,
    stack: NotificationStack,
    center: NotificationCenter,
    bell: NotificationBell,
    sheet: Sheet,
    highlight: Highlight,
    ring: Spring,
    press: Pulse,
    focus: i32,
    variant: i32,
    download_id: i32,
    download: f32,
    age: f32,
    /// shared with the stack's on_close
    status: Rc<RefCell<String>>,
}

impl NotificationsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            picture_theme: Rc::new(Cell::new(*default_theme())),
            reduced: false,
            style: ComponentStyle::default(),
            stack: NotificationStack::default(),
            center: NotificationCenter::default(),
            bell: NotificationBell::default(),
            sheet: Sheet::default(),
            highlight: Highlight::default(),
            ring: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
            focus: 0,
            variant: 0,
            download_id: 0,
            download: 0.0,
            age: 0.0,
            status: Rc::default(),
        };
        this.sheet.set_title("Notifications".to_string());
        this.center.attach(&mut this.stack);
        let status = this.status.clone();
        this.stack.on_close = Some(Rc::new(move |id: i32, reason: CloseReason| {
            *status.borrow_mut() = format!(
                "NotificationStack  ·  on_close  ·  id {}, CloseReason::{}",
                id,
                reason_name(reason)
            );
        }));
        this.restyle(default_theme(), false);
        this.highlight.snap(trigger_rect(this.focus));
        this
    }

    /// Every variant starts from the components' defaults, so what it does not
    /// name is the default. What is on screen and the focus are left alone.
    fn apply_variant(&mut self) {
        self.style.theme = self.theme;
        self.style.reduced_motion = self.reduced;
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        let mut stack = NotificationStyle {
            margin: 0.0,
            ..NotificationStyle::default()
        };
        if self.variant == SHORTCUT_VARIANT {
            stack.look = NotificationLook::Compact;
            stack.anchor = ToastAnchor::BottomCenter;
            stack.width = 720.0;
            stack.shortcut = Action::North;
            stack.gap = 10.0;
        } else if self.variant == 2 {
            stack.look = NotificationLook::Accent;
            stack.anchor = ToastAnchor::BottomRight;
            stack.width = 620.0;
            stack.max_visible = 2;
            stack.time_bar = false;
            stack.stretch_actions = false;
            stack.body_lines = 2;
        }
        themed(&mut stack.base);
        self.stack.style = stack.clone();
        self.stack.set_bounds(STACK_BOUNDS);
        // The focus path belongs to the other two variants.
        if self.variant == SHORTCUT_VARIANT {
            self.stack.set_active(false);
        }
        let mut center = NotificationCenterStyle::default();
        themed(&mut center.base);
        self.center.style = center.clone();
        let mut bell = NotificationBellStyle::default();
        themed(&mut bell.base);
        self.bell.style = bell;
        self.bell.set_bounds(BELL);
        let mut sheet = SheetStyle {
            edge: SheetEdge::Right,
            size: 620.0,
            ..SheetStyle::default()
        };
        // The gallery draws its hints over the page: the sheet stops above them.
        sheet.footer = VIRTUAL_HEIGHT - HINT_TOP;
        themed(&mut sheet.base);
        self.sheet.style = sheet;
        self.center.set_bounds(self.sheet.content_rect());
    }

    fn say(&mut self, who: &str, what: &str, detail: &str) {
        let mut status = format!("{}  ·  {}", who, what);
        if !detail.is_empty() {
            status.push_str(&format!("  ·  {}", detail));
        }
        *self.status.borrow_mut() = status;
    }

    fn update_board(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let on_bell = self.focus == BELL_FOCUS;
        let x = if on_bell {
            BELL.cx()
        } else {
            trigger_rect(self.focus).cx()
        };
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
        if input.is_pressed(Action::North) {
            // With a shortcut set the stack answers Triangle by itself.
            if self.variant == SHORTCUT_VARIANT {
                if self.stack.newest() == 0 {
                    refuse(feedback, &self.style, input, self.highlight.refusal(), x);
                }
                return;
            }
            if !self.stack.focusable() {
                refuse(feedback, &self.style, input, self.highlight.refusal(), x);
                return;
            }
            self.stack.set_active(true);
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.move_,
                STACK_BOUNDS.x + STACK_BOUNDS.w,
                1.0,
                1.0,
            );
            self.say(
                "NotificationStack",
                "set_active(true)",
                "the timers stand still",
            );
            return;
        }
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.focus + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..=BELL_FOCUS).contains(&next) {
                refuse(feedback, &self.style, input, self.highlight.refusal(), x);
                return;
            }
            self.focus = next;
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.move_,
                if self.focus == BELL_FOCUS {
                    BELL.cx()
                } else {
                    trigger_rect(self.focus).cx()
                },
                1.0,
                1.0,
            );
            return;
        }
        if on_bell {
            if self.bell.handle(input, feedback) == Event::Activated {
                self.center.enter();
                self.sheet.open(feedback);
                self.say(
                    "NotificationBell",
                    "Event::activated",
                    "the centre opens in a ui::Sheet",
                );
            }
            return;
        }
        if input.is_pressed(Action::Confirm) {
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.activate,
                x,
                1.0,
                1.0,
            );
            self.fire(self.focus);
        }
    }

    fn update_stack(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.stack.handle(input, feedback);
        if event == Event::Cancelled {
            self.say(
                "NotificationStack",
                "Event::cancelled",
                "the page has the focus again",
            );
        } else {
            self.answer(event, feedback);
        }
    }

    fn update_center(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if self.sheet.handle(input, feedback) == Event::Cancelled {
            // Seen: next time they are listed under "Earlier".
            self.center.mark_all_read();
            self.say("NotificationCenter", "mark_all_read()", "");
            return;
        }
        // The sheet only wants back: the rest belongs to the list inside.
        let event = self.center.handle(input, feedback);
        let record = self.center.event_record();
        if event == Event::Activated && record.is_some() {
            let text = format!("\"{}\" again", record.unwrap().notification.actions[0]);
            self.say("NotificationCenter", "Event::activated", &text);
        } else if event == Event::Changed {
            self.say(
                "NotificationCenter",
                "Event::changed",
                "the history is empty",
            );
        }
    }

    /// What the page does about an event of the stack, from either path.
    fn answer(&mut self, event: Event, _: &mut Feedback) {
        let id = self.stack.event_id();
        if event == Event::Changed {
            let text = format!("id {} closed by the player", id);
            self.say("NotificationStack", "Event::changed", &text);
            return;
        }
        if event != Event::Activated {
            return;
        }
        let action = self.stack.event_action();
        let Some(note) = self.stack.find(id).cloned() else {
            return;
        };
        let text = format!(
            "id {}, action {} \"{}\"",
            id, action, &note.actions[action as usize]
        );
        self.say("NotificationStack", "Event::activated", &text);
        if note.tag == TAG_UPDATE && action == 0 {
            // The same notification becomes the download: updating it here
            // keeps it on screen although its action was chosen.
            let download = Notification {
                kind: StatusKind::Info,
                source: "System update".to_string(),
                time: "now".to_string(),
                title: "Downloading version 2.4".to_string(),
                body: Self::megabytes(0.0),
                progress: 0.0,
                seconds: -1.0,
                closable: false,
                tag: TAG_DOWNLOAD,
                ..Notification::default()
            };
            self.stack.update_notification(id, download.clone(), true);
            self.download_id = id;
            self.download = 0.0;
        } else if note.tag == TAG_SAVE && action == 0 {
            let synced = Notification {
                kind: StatusKind::Success,
                source: "Cloud saves".to_string(),
                time: "now".to_string(),
                title: "Save synced".to_string(),
                body: "Slot 2 is up to date.".to_string(),
                seconds: 4.0,
                ..Notification::default()
            };
            self.stack.update_notification(id, synced.clone(), true);
        }
    }

    fn megabytes(progress: f32) -> String {
        let text = format!(
            "{} of {} MB",
            (progress * DOWNLOAD_SIZE as f32) as i32,
            DOWNLOAD_SIZE
        );
        text
    }

    /// Progress is the application's to report: the page plays the download.
    fn advance_download(&mut self, dt: f32) {
        if self.download_id == 0 {
            return;
        }
        self.download = (self.download + dt / DOWNLOAD_SECONDS).min(1.0);
        if !self.stack.set_progress(self.download_id, self.download) {
            self.download_id = 0; // it was cleared away
            return;
        }
        self.stack
            .set_body(self.download_id, Self::megabytes(self.download), false);
        if self.download < 1.0 {
            return;
        }
        let installed = Notification {
            kind: StatusKind::Success,
            source: "System update".to_string(),
            time: "now".to_string(),
            title: "Update installed".to_string(),
            body: "Restart to finish. Your place in the game is kept.".to_string(),
            actions: vec!["Restart".to_string()],
            seconds: -1.0,
            tag: TAG_INSTALLED,
            ..Notification::default()
        };
        self.stack
            .update_notification(self.download_id, installed.clone(), true);
        self.download_id = 0;
    }

    fn fire(&mut self, trigger: i32) {
        let mut note = Notification::default();
        match trigger {
            UPDATE_AVAILABLE => {
                note.kind = StatusKind::Info;
                note.source = "System update".to_string();
                note.time = "now".to_string();
                note.title = "Version 2.4 is ready".to_string();
                note.body = "Photo mode, a chapter select and faster loading.".to_string();
                note.actions = vec!["Update now".to_string(), "Later".to_string()];
                note.seconds = -1.0;
                note.tag = TAG_UPDATE;
            }
            FRIEND_ONLINE => {
                note.kind = StatusKind::Success;
                note.source = "Friends".to_string();
                note.time = "now".to_string();
                note.title = "Mara Voss is online".to_string();
                note.body = "Playing Lantern Pass".to_string();
                note.seconds = 5.0;
                let theme = self.picture_theme.clone();
                note.icon = Some(Rc::new(move |canvas: &Canvas<'_>, box_: Rect| {
                    let mut avatar = Avatar::default();
                    avatar.style.base.theme = theme.get();
                    avatar.set_name("Mara Voss");
                    avatar.set_bounds(box_);
                    avatar.draw(canvas);
                }));
            }
            LOW_BATTERY => {
                note.kind = StatusKind::Warning;
                note.source = "Controller".to_string();
                note.time = "now".to_string();
                note.title = "Controller battery low".to_string();
                note.body = "About 20 minutes left.".to_string();
                note.actions = vec!["Dismiss".to_string()];
                note.seconds = 8.0;
            }
            SAVE_FAILED => {
                note.kind = StatusKind::Danger;
                note.source = "Cloud saves".to_string();
                note.time = "now".to_string();
                note.title = "Save failed".to_string();
                note.body =
                    "The server did not answer. Slot 2 is safe on this console.".to_string();
                note.actions = vec!["Retry".to_string(), "Details".to_string()];
                note.seconds = -1.0;
                note.tag = TAG_SAVE;
            }
            BURST => {
                #[derive(Clone, Copy, Default)]
                struct Short {
                    kind: StatusKind,
                    source: &'static str,
                    title: &'static str,
                    body: &'static str,
                    action: &'static str,
                }

                const BURST: [Short; 5] = [
                    Short {
                        kind: StatusKind::Success,
                        source: "Trophies",
                        title: "Trophy earned",
                        body: "First light, bronze",
                        action: "",
                    },
                    Short {
                        kind: StatusKind::Info,
                        source: "Downloads",
                        title: "Download complete",
                        body: "Harbor Lights, 2.4 GB",
                        action: "",
                    },
                    Short {
                        kind: StatusKind::Question,
                        source: "Friends",
                        title: "Friend request",
                        body: "Ilya Brandt",
                        action: "Accept",
                    },
                    Short {
                        kind: StatusKind::Warning,
                        source: "Storage",
                        title: "Storage almost full",
                        body: "2.1 GB left",
                        action: "",
                    },
                    Short {
                        kind: StatusKind::Success,
                        source: "Captures",
                        title: "Capture saved",
                        body: "A clip of 30 seconds",
                        action: "",
                    },
                ];
                for each in &BURST {
                    let mut one = Notification {
                        kind: each.kind,
                        source: each.source.to_string(),
                        time: "now".to_string(),
                        title: each.title.to_string(),
                        body: each.body.to_string(),
                        ..Notification::default()
                    };
                    if !each.action.is_empty() {
                        one.actions = vec![each.action.to_string()];
                        one.tag = TAG_REQUEST;
                    }
                    self.stack.push(one.clone());
                }
                self.say(
                    "NotificationStack",
                    "push()",
                    "five at once: what does not fit waits its turn",
                );
                return;
            }
            _ => {
                self.stack.clear(false);
                self.say(
                    "NotificationStack",
                    "clear()",
                    "everything goes to the history",
                );
                return;
            }
        }
        let id = self.stack.push(note.clone());
        let text = format!("id {}, \"{}\"", id, &note.title);
        self.say("NotificationStack", "push()", &text);
    }

    fn draw_cover(&self, canvas: &Canvas<'_>, index: usize, art: Rect, radius: f32) {
        if self.context.catalog.size() == 0 {
            return;
        }
        let item = self.context.catalog.at(index);
        if item.cover != 0 {
            canvas.list.image(
                item.cover,
                art,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                radius,
            );
        } else {
            canvas.list.gradient_rect(art, radius, item.mid, item.dark);
        }
    }
}

impl Page for NotificationsPage {
    fn title(&self) -> &'static str {
        "Notifications"
    }

    fn summary(&self) -> &'static str {
        "ui::NotificationStack, ui::NotificationCenter, ui::NotificationBell"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize]
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.picture_theme.set(*theme);
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.sheet.dismiss();
        self.stack.set_active(false);
        self.stack.clear(true);
        self.download_id = 0;
        self.status.borrow_mut().clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        if self.sheet.is_open() {
            self.update_center(input, feedback);
        } else {
            if self.stack.active() {
                self.update_stack(input, feedback);
            } else {
                self.update_board(input, feedback);
            }
            // The shortcut works whoever has the focus.
            let event = self.stack.handle_shortcut(input, feedback);
            self.answer(event, feedback);
        }
        self.advance_download(dt);
        let on_board = !self.sheet.is_open() && !self.stack.active();
        self.bell.set_active(on_board && self.focus == BELL_FOCUS);
        self.center.collect();
        self.bell.set_count(self.center.unread());
        self.center.set_active(self.sheet.is_open());
        self.highlight
            .target(trigger_rect(self.focus.min(TRIGGER_COUNT - 1)));
        self.highlight.update(dt, &self.style);
        self.ring.target = if on_board && self.focus != BELL_FOCUS {
            1.0
        } else {
            0.0
        };
        self.ring.update(dt, 18.0);
        self.press.update(dt, 8.0);
        self.stack.update(dt, feedback);
        self.center.collect();
        self.center.update(dt);
        self.bell.update(dt);
        self.sheet.update(dt);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        let arrive = |part: i32| {
            let shown = if self.reduced {
                cubic_out(self.age / 0.2)
            } else {
                stagger(self.age, part, 0.05, 0.34)
            };
            list.push_opacity(shown);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.reduced {
                    0.0
                } else {
                    20.0 * (1.0 - shown)
                },
            );
        };
        let done = || {
            list.pop_transform();
            list.pop_opacity();
        };
        // ---- the triggers and the bell ----
        arrive(0);
        paint.label(
            "Send a notification",
            PAGE_AREA.x,
            CAPTION_Y,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        if !self.status.borrow().is_empty() {
            paint.body(
                &fit_body(&paint, &self.status.borrow(), 20.0, 1180.0),
                BELL.x - 28.0,
                CAPTION_Y,
                20.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
        for i in 0..TRIGGER_COUNT {
            let r = trigger_rect(i);
            let mut look = Look::default();
            if i == self.focus {
                look.press = clamp01(self.press.value);
            }
            let face = draw_button_face(
                canvas,
                &self.theme,
                r,
                ButtonRole::Secondary,
                look,
                -1.0,
                true,
            );
            let mark = if TRIGGERS[i as usize].kind != StatusKind::None {
                22.0
            } else {
                0.0
            };
            let gap = if mark > 0.0 { 10.0 } else { 0.0 };
            let label = fit_label(
                &paint,
                TRIGGERS[i as usize].label,
                20.0,
                r.w - 28.0 - mark - gap,
            );
            let width = paint.label_width(&label, 20.0) + mark + gap;
            let left = face.content.cx() - width * 0.5;
            if mark > 0.0 {
                draw_status_icon(
                    canvas,
                    &self.theme,
                    TRIGGERS[i as usize].kind,
                    left + mark * 0.5,
                    face.content.cy(),
                    mark,
                );
            }
            paint.label(
                &label,
                left + mark + gap,
                face.content.cy() + 7.0,
                20.0,
                face.ink,
                Align::Left,
            );
        }
        // One ring for the row; the buttons draw none of their own.
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        self.highlight
            .draw(canvas, &self.style, ring, clamp01(self.ring.value));
        self.bell.draw(canvas);
        done();
        // ---- the home screen underneath ----
        arrive(1);
        paint.label(
            "Continue playing",
            PAGE_AREA.x,
            COVERS_CAPTION_Y,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        let cover_gap = (PAGE_AREA.w - 7.0 * COVER_SIZE) / 6.0;
        {
            let mut i: usize = 0;
            while i < 7 && i < self.context.catalog.size() {
                let item = self.context.catalog.at(i);
                let x = PAGE_AREA.x + i as f32 * (COVER_SIZE + cover_gap);
                self.draw_cover(
                    canvas,
                    i,
                    Rect::new(x, COVERS_TOP, COVER_SIZE, COVER_SIZE),
                    self.theme.radius_card.min(16.0),
                );
                paint.label(
                    &fit_label(&paint, item.title, 21.0, COVER_SIZE),
                    x,
                    COVERS_TOP + COVER_SIZE + 30.0,
                    21.0,
                    paint.page_text(),
                    Align::Left,
                );
                paint.body(
                    &fit_body(&paint, item.genre, 18.0, COVER_SIZE),
                    x,
                    COVERS_TOP + COVER_SIZE + 56.0,
                    18.0,
                    paint.page_text_muted(),
                    Align::Left,
                );
                i += 1;
            }
        }
        done();
        arrive(2);
        paint.label(
            "Recently added",
            PAGE_AREA.x,
            SHELF_CAPTION_Y,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        let tile_gap: f32 = 20.0;
        let tile_w = (PAGE_AREA.w - 3.0 * tile_gap) / 4.0;
        {
            let mut i: usize = 0;
            while i < 4 && self.context.catalog.size() > 0 {
                let item = self.context.catalog.at(i + 7);
                let tile = Rect::new(
                    PAGE_AREA.x + i as f32 * (tile_w + tile_gap),
                    SHELF_TOP,
                    tile_w,
                    SHELF_HEIGHT,
                );
                paint.panel(tile);
                let art = SHELF_HEIGHT - 36.0;
                self.draw_cover(
                    canvas,
                    i + 7,
                    Rect::new(tile.x + 18.0, tile.y + 18.0, art, art),
                    self.theme.radius.min(10.0),
                );
                let x = tile.x + art + 36.0;
                let room = (tile.x + tile.w - 18.0 - x).max(40.0);
                paint.label(
                    &fit_label(&paint, item.title, 22.0, room),
                    x,
                    tile.y + 48.0,
                    22.0,
                    self.theme.text,
                    Align::Left,
                );
                paint.body(
                    &fit_body(&paint, item.studio, 18.0, room),
                    x,
                    tile.y + 76.0,
                    18.0,
                    self.theme.text_muted,
                    Align::Left,
                );
                paint.progress(
                    Rect::new(x, tile.y + SHELF_HEIGHT - 44.0, room, 12.0),
                    item.progress,
                );
                i += 1;
            }
        }
        done();
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        // The stack floats over the page; the history covers both.
        self.stack.draw(canvas);
        self.sheet.draw_with(
            canvas,
            Some(&|canvas: &Canvas<'_>, _: Rect, _: f32| self.center.draw(canvas)),
        );
    }

    fn hints(&self) -> &[Hint] {
        if self.sheet.is_open() {
            return &CENTER_HINTS;
        }
        if self.stack.active() {
            return &STACK_HINTS;
        }
        if self.variant == SHORTCUT_VARIANT {
            return &SHORTCUT_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_notifications_page(context: &Context) -> Box<dyn Page> {
    Box::new(NotificationsPage::new(context))
}
