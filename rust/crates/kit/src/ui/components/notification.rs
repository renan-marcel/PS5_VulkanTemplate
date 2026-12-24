// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: NotificationStack, notifications the player can answer.
//!
//! A ToastStack says something and leaves. A notification can be answered: it
//! carries up to two actions and a close control, it may stay until someone
//! deals with it, and it can change in place (a download that fills a bar and
//! then offers "Restart"). There is no pointer on a console, so the stack
//! offers two ways to reach it, and a screen may use both:
//!
//!   - a shortcut button: the newest notification shows the button's glyph in
//!     its main action, and handle_shortcut() fires it from anywhere;
//!   - the focus: set_active(true) puts one ring on the newest notification
//!     and handle() moves it; back hands the focus to the screen again.
//!
//! What leaves the stack is reported through on_close and on_leave; a
//! NotificationCenter (notification_center.rs) keeps those as a history.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_in, lerp};
use crate::gfx::draw_list::{DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::ui::components::action_glyph::{action_glyph_width, button_for, draw_action_glyph};
use crate::ui::components::button::{
    ButtonRole, draw_button_face, draw_button_ring, glyph_style_on,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::overlay::{
    StatusKind, draw_overlay_panel, draw_status_icon, opaque_over, status_color, wrap_body,
};
use crate::ui::components::progress::{LabelPlacement, ProgressBar, Status};
use crate::ui::components::toast::ToastAnchor;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::glyphs::draw_button;
use crate::ui::motion::{Pulse, SpringRect, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotificationLook {
    /// a header row (icon, source, time, close), then title and body, then buttons
    #[default]
    Card,
    /// one row: icon, title, the main action, close
    Compact,
    /// a bar in the status colour on the leading edge and a tinted panel
    Accent,
}

impl NotificationLook {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Card, Self::Compact, Self::Accent];
}

/// How a notification ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CloseReason {
    /// its time ran out
    #[default]
    TimedOut,
    /// the player closed it
    Closed,
    /// the player chose one of its actions
    Action,
    /// the application sent it away (dismiss(), clear())
    Dismissed,
}

impl CloseReason {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::TimedOut, Self::Closed, Self::Action, Self::Dismissed];
}

#[derive(Clone)]
pub struct Notification {
    /// the icon and the colour; none for no icon
    pub kind: StatusKind,
    /// who says it: "System update"
    pub source: String,
    /// when: "now", "2 min"
    pub time: String,
    pub title: String,
    /// wraps to style.body_lines lines
    pub body: String,
    /// up to two labels; the first is the main one
    pub actions: Vec<String>,
    /// it has a close control
    pub closable: bool,
    /// 0: style.duration; negative: stays until closed
    pub seconds: f32,
    /// 0..1 draws a progress bar; negative: none
    pub progress: f32,
    /// replaces the status icon
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect)>>,
    /// yours
    pub tag: i32,
}

impl Default for Notification {
    fn default() -> Self {
        Self {
            kind: StatusKind::Info,
            source: String::new(),
            time: String::new(),
            title: String::new(),
            body: String::new(),
            actions: Vec::new(),
            closable: true,
            seconds: 0.0,
            progress: -1.0,
            icon: None,
            tag: 0,
        }
    }
}

#[derive(Clone)]
pub struct NotificationStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub look: NotificationLook,
    pub anchor: ToastAnchor,
    pub width: f32,
    /// from the edges of the bounds
    pub margin: f32,
    /// between notifications
    pub gap: f32,
    /// inside a notification
    pub padding: f32,
    /// the leading icon (accent, and cards without a header)
    pub icon_size: f32,
    /// the icon in a card's header and in a compact row
    pub header_icon: f32,
    /// the close control's box
    pub close_size: f32,
    /// accent: the bar on the leading edge
    pub bar_width: f32,
    pub button_height: f32,
    /// left and right of a button's label
    pub button_padding: f32,
    /// a button that hugs its label is never narrower
    pub button_min_width: f32,
    pub button_gap: f32,
    /// card and accent: the buttons share the row; false: they hug
    pub stretch_actions: bool,
    /// the shortcut glyphs
    pub glyph_size: f32,
    /// source, time and the percentage
    pub meta_size: f32,
    pub title_size: f32,
    pub body_size: f32,
    pub button_text: f32,
    /// the body wraps to this many lines; 0 hides bodies
    pub body_lines: i32,
    /// the blurred screen behind when canvas.glass is set, else solid
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// accent: how much status colour washes the panel
    pub tint: f32,
    /// card: a hairline under the header
    pub divider: bool,
    /// a thin bar showing the time a timed one has left
    pub time_bar: bool,
    /// its thickness
    pub time_bar_height: f32,
    /// the progress bar of Notification::progress
    pub progress_height: f32,
    /// ... with the value as "64%" beside it (not in compact)
    pub progress_percent: bool,
    /// "+N more" after the stack while some are waiting
    pub more_marker: bool,
    /// the marker reads prefix, count, suffix
    pub more_prefix: String,
    pub more_suffix: String,
    /// more than this wait their turn
    pub max_visible: i32,
    /// ... and so does one the bounds have no room for yet
    pub fit_bounds: bool,
    /// seconds on screen when a notification names none
    pub duration: f32,
    /// the newest sits at the anchored edge; false: at the far end
    pub newest_first: bool,
    /// timers stand still while the stack has the focus
    pub pause_when_active: bool,
    /// choosing an action sends the notification away
    pub close_on_action: bool,
    /// success chimes a little higher, danger lower
    pub pitch_by_kind: bool,
    /// fires the newest main action (count: none)
    pub shortcut: Action,
    /// closes the newest closable one (count: none)
    pub dismiss_shortcut: Action,
    /// the player swapped Cross and Circle (for the glyphs)
    pub swap_confirm: bool,
}

impl Default for NotificationStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            look: NotificationLook::Card,
            anchor: ToastAnchor::TopRight,
            width: 560.0,
            margin: 48.0,
            gap: 14.0,
            padding: 20.0,
            icon_size: 40.0,
            header_icon: 26.0,
            close_size: 36.0,
            bar_width: 6.0,
            button_height: 46.0,
            button_padding: 18.0,
            button_min_width: 96.0,
            button_gap: 10.0,
            stretch_actions: true,
            glyph_size: 26.0,
            meta_size: 17.0,
            title_size: 24.0,
            body_size: 20.0,
            button_text: 20.0,
            body_lines: 3,
            frosted: true,
            frost: 0.6,
            tint: 0.12,
            divider: true,
            time_bar: true,
            time_bar_height: 4.0,
            progress_height: 8.0,
            progress_percent: true,
            more_marker: true,
            more_prefix: "+".to_string(),
            more_suffix: " more".to_string(),
            max_visible: 3,
            fit_bounds: true,
            duration: 6.0,
            newest_first: true,
            pause_when_active: true,
            close_on_action: true,
            pitch_by_kind: true,
            shortcut: Action::Count,
            dismiss_shortcut: Action::Count,
            swap_confirm: false,
        }
    }
}

#[derive(Clone)]
pub struct NotificationStackEntry {
    pub id: i32,
    pub note: Notification,
    /// what it said before update_notification()
    pub old: Notification,
    /// 1 -> 0 while the old content gives way to the new
    pub swap: f32,
    /// negative: stays
    pub seconds: f32,
    pub left: f32,
    pub leaving: bool,
    /// on_close has been told
    pub reported: bool,
    pub reason: CloseReason,
    pub action: i32,
    /// the control the last press was on
    pub pressed: i32,
    /// 0 off screen .. 1 in place
    pub enter: Bounce,
    /// 0 in place .. 1 gone
    pub leave: Spring,
    /// share of its room it takes
    pub slot: Bounce,
    /// the panel's height follows the content
    pub height: Spring,
    pub sized: bool,
    pub changed: Pulse,
    pub press: Pulse,
    pub bar: ProgressBar,
}

impl Default for NotificationStackEntry {
    fn default() -> Self {
        Self {
            id: 0,
            note: Notification::default(),
            old: Notification::default(),
            swap: 0.0,
            seconds: 0.0,
            left: 0.0,
            leaving: false,
            reported: false,
            reason: CloseReason::Dismissed,
            action: -1,
            pressed: -1,
            enter: Bounce::default(),
            leave: Spring::default(),
            slot: Bounce {
                value: 0.0,
                velocity: 0.0,
                target: 1.0,
            },
            height: Spring::default(),
            sized: false,
            changed: Pulse::default(),
            press: Pulse::default(),
            bar: ProgressBar::default(),
        }
    }
}

/// Where everything of one notification is, relative to its top left corner.
#[derive(Clone)]
pub struct NotificationStackLayout {
    pub height: f32,
    /// w 0: none
    pub icon: Rect,
    /// source (card) or source and time (accent)
    pub meta: String,
    /// card: right-aligned in the header
    pub time: String,
    pub meta_x: f32,
    pub meta_baseline: f32,
    pub time_right: f32,
    pub divider_y: f32,
    pub text_x: f32,
    pub title: String,
    pub title_baseline: f32,
    pub body: Vec<String>,
    pub body_top: f32,
    /// h 0: none
    pub progress: Rect,
    pub controls: [Rect; 3],
    /// actions, then the close control
    pub count: i32,
    /// how many of them are actions
    pub actions: i32,
    /// h 0: none
    pub time_bar: Rect,
    /// width of the shortcut glyph in the main action
    pub action_glyph: f32,
    /// ... and of the one beside the close control
    pub dismiss_glyph: f32,
}

impl Default for NotificationStackLayout {
    fn default() -> Self {
        Self {
            height: 0.0,
            icon: Rect::new(0.0, 0.0, 0.0, 0.0),
            meta: String::new(),
            time: String::new(),
            meta_x: 0.0,
            meta_baseline: 0.0,
            time_right: 0.0,
            divider_y: -1.0,
            text_x: 0.0,
            title: String::new(),
            title_baseline: 0.0,
            body: Vec::new(),
            body_top: 0.0,
            progress: Rect::new(0.0, 0.0, 0.0, 0.0),
            controls: [Rect::DEFAULT; 3],
            count: 0,
            actions: 0,
            time_bar: Rect::new(0.0, 0.0, 0.0, 0.0),
            action_glyph: 0.0,
            dismiss_glyph: 0.0,
        }
    }
}

#[derive(Clone, Default)]
pub struct NotificationStackPlaced {
    /// into shown_
    pub index: usize,
    /// at rest, the eased height applied
    pub rect: Rect,
    pub layout: NotificationStackLayout,
}

#[derive(Clone)]
pub struct NotificationStackReport {
    pub id: i32,
    pub note: Notification,
    pub reason: CloseReason,
    pub action: i32,
}

impl Default for NotificationStackReport {
    fn default() -> Self {
        Self {
            id: 0,
            note: Notification::default(),
            reason: CloseReason::Dismissed,
            action: -1,
        }
    }
}

/// A stack of notifications anchored to a corner or an edge.
///
///   ui::NotificationStack stack;
///   stack.style.theme = theme;
///   ui::Notification note;
///   note.source = "System update";
///   note.title = "Version 2.4 is ready";
///   note.actions = {"Update now", "Later"};
///   note.seconds = -1.0f;                         // stays until answered
///   const int id = stack.push(note);
///   ...
///   if (stack.active() && stack.handle(input, feedback) == ui::Event::activated)
///       run(stack.event_id(), stack.event_action());
///   stack.update(dt, feedback);
///   stack.draw(canvas);                           // after everything else
#[derive(Clone)]
pub struct NotificationStack {
    pub style: NotificationStyle,
    /// an action was chosen (called from handle / handle_shortcut)
    pub on_action: Option<Rc<dyn Fn(i32, i32)>>,
    /// one left the stack (called from update)
    pub on_close: Option<Rc<dyn Fn(i32, CloseReason)>>,
    /// the same with its content; NotificationCenter::attach() takes it
    pub on_leave: Option<Rc<dyn Fn(i32, &Notification, CloseReason, i32)>>,
    bounds: Rect,
    /// in order of appearance
    shown: Vec<NotificationStackEntry>,
    queue: Vec<NotificationStackEntry>,
    /// left the queue: told at the next update()
    reports: Vec<NotificationStackReport>,
    next_id: i32,
    active: bool,
    focus_id: i32,
    focus_control: i32,
    event_id: i32,
    event_action: i32,
    /// The ring glides in the focused notification's own space, so it rides
    /// along while the stack closes a gap instead of chasing its control.
    ring: SpringRect,
    ring_set: bool,
    refusal: Pulse,
    active_amount: Spring,
    /// 0..1: the "+N more" marker
    more: Spring,
    /// it bounces when the count changes
    more_pop: Bounce,
    more_count: i32,
    /// The fonts of the last draw: update() needs them to measure text for the
    /// heights and the ring, and only a canvas brings fonts.
    fonts: RefCell<Option<Fonts>>,
}

impl Default for NotificationStack {
    fn default() -> Self {
        Self {
            style: NotificationStyle::default(),
            on_action: None,
            on_close: None,
            on_leave: None,
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            shown: Vec::new(),
            queue: Vec::new(),
            reports: Vec::new(),
            next_id: 1,
            active: false,
            focus_id: 0,
            focus_control: 0,
            event_id: 0,
            event_action: -1,
            ring: SpringRect::default(),
            ring_set: false,
            refusal: Pulse::default(),
            active_amount: Spring::default(),
            more: Spring::default(),
            more_pop: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            more_count: 0,
            fonts: RefCell::new(None),
        }
    }
}

impl NotificationStack {
    /// The screen the stack is anchored in: the whole canvas by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Queues a notification and returns its id (ids start at 1).
    pub fn push(&mut self, mut notification: Notification) -> i32 {
        if notification.actions.len() > MAX_ACTIONS as usize {
            notification
                .actions
                .resize_with(MAX_ACTIONS as usize, Default::default);
        }
        let entry = NotificationStackEntry {
            id: {
                let before = self.next_id;
                self.next_id += 1;
                before
            },
            note: notification,
            ..NotificationStackEntry::default()
        };
        self.queue.push(entry);
        self.queue[self.queue.len() - 1].id
    }

    /// Replaces the content of one in place, with a short flash and a
    /// cross-fade. Called for the notification whose action was just chosen,
    /// it keeps that notification on screen instead of letting it close.
    /// False when the id is not in the stack any more.
    pub fn update_notification(
        &mut self,
        id: i32,
        mut notification: Notification,
        restart_timer: bool,
    ) -> bool {
        if notification.actions.len() > MAX_ACTIONS as usize {
            notification
                .actions
                .resize_with(MAX_ACTIONS as usize, Default::default);
        }
        for waiting in &mut self.queue {
            if waiting.id == id {
                waiting.note = notification;
                return true;
            }
        }
        let seconds = self.resolve(notification.seconds);
        let Some(entry) = self.shown_mut(id) else {
            return false;
        };
        if entry.leaving {
            // The answer to its own action is new content: it stays after all.
            // Anything else that is already on its way out is gone.
            if entry.reason != CloseReason::Action || entry.reported {
                return false;
            }
            entry.leaving = false;
            entry.action = -1;
            entry.leave.snap(0.0);
        }
        let had_bar = entry.note.progress >= 0.0;
        entry.old = core::mem::replace(&mut entry.note, notification);
        entry.swap = 1.0;
        entry.changed.trigger(1.0);
        if restart_timer {
            entry.seconds = seconds;
            entry.left = seconds;
        }
        if entry.note.progress >= 0.0 {
            entry.bar.set_value(clamp01(entry.note.progress), !had_bar);
        }
        true
    }

    /// Change one field. Progress and running text change quietly; pass pulse
    /// to flash the notification as update_notification() does.
    pub fn set_title(&mut self, id: i32, title: String, pulse: bool) -> bool {
        let note = self.editable(id);
        if note.is_none() {
            return false;
        }
        note.unwrap().title = title;
        if pulse {
            self.flash(id);
        }
        true
    }

    pub fn set_body(&mut self, id: i32, body: String, pulse: bool) -> bool {
        let note = self.editable(id);
        if note.is_none() {
            return false;
        }
        note.unwrap().body = body;
        if pulse {
            self.flash(id);
        }
        true
    }

    pub fn set_progress(&mut self, id: i32, progress: f32) -> bool {
        let mut note = self.editable(id);
        if note.is_none() {
            return false;
        }
        let had_bar = note.as_deref_mut().unwrap().progress >= 0.0;
        note.unwrap().progress = progress;
        let entry = self.shown_mut(id);
        if let Some(entry) = entry
            && progress >= 0.0
        {
            entry.bar.set_value(clamp01(progress), !had_bar);
        }
        true
    }

    pub fn set_actions(&mut self, id: i32, mut actions: Vec<String>, pulse: bool) -> bool {
        let note = self.editable(id);
        if note.is_none() {
            return false;
        }
        if actions.len() > MAX_ACTIONS as usize {
            actions.resize_with(MAX_ACTIONS as usize, Default::default);
        }
        note.unwrap().actions = actions;
        if pulse {
            self.flash(id);
        }
        true
    }

    pub fn set_kind(&mut self, id: i32, kind: StatusKind, pulse: bool) -> bool {
        let note = self.editable(id);
        if note.is_none() {
            return false;
        }
        note.unwrap().kind = kind;
        if pulse {
            self.flash(id);
        }
        true
    }

    /// Sends one away (or drops it from the queue): CloseReason::dismissed.
    pub fn dismiss(&mut self, id: i32) {
        let entry = self.shown_mut(id);
        if let Some(entry) = entry {
            Self::start_leave(entry, CloseReason::Dismissed, -1);
            return;
        }
        {
            let mut i: usize = 0;
            while i < self.queue.len() {
                'next1: {
                    if self.queue[i].id != id {
                        break 'next1;
                    }
                    self.reports.push(NotificationStackReport {
                        id,
                        note: core::mem::take(&mut self.queue[i].note),
                        reason: CloseReason::Dismissed,
                        action: -1,
                    });
                    self.queue.remove(i);
                    return;
                }
                i += 1;
            }
        }
    }

    /// Sends every one away and empties the queue; `now` skips the exits.
    pub fn clear(&mut self, now: bool) {
        for waiting in &mut self.queue {
            self.reports.push(NotificationStackReport {
                id: waiting.id,
                note: core::mem::take(&mut waiting.note),
                reason: CloseReason::Dismissed,
                action: -1,
            });
        }
        self.queue.clear();
        for at1 in 0..self.shown.len() {
            Self::start_leave(&mut self.shown[at1], CloseReason::Dismissed, -1);
            if now && !self.shown[at1].reported {
                self.reports.push(NotificationStackReport {
                    id: self.shown[at1].id,
                    note: core::mem::take(&mut self.shown[at1].note),
                    reason: self.shown[at1].reason,
                    action: self.shown[at1].action,
                });
            }
        }
        if now {
            self.shown.clear();
        }
    }

    /// Notifications on screen and not leaving, and notifications waiting.
    pub fn visible_count(&self) -> i32 {
        let mut count: i32 = 0;
        for entry in &self.shown {
            count += if entry.leaving { 0 } else { 1 };
        }
        count
    }

    pub fn queued_count(&self) -> i32 {
        self.queue.len() as i32
    }

    pub fn empty(&self) -> bool {
        self.shown.is_empty() && self.queue.is_empty()
    }

    /// The notification with that id while it is waiting or on screen (also
    /// while it leaves, so the answer to an action can still read its tag).
    pub fn find(&self, id: i32) -> Option<&Notification> {
        let entry = self.shown_2(id);
        if let Some(entry) = entry {
            return Some(&entry.note);
        }
        for waiting in &self.queue {
            if waiting.id == id {
                return Some(&waiting.note);
            }
        }
        None
    }

    /// The newest one on screen, or 0.
    pub fn newest(&self) -> i32 {
        for i in (1..=self.shown.len()).rev() {
            if !self.shown[i - 1].leaving {
                return self.shown[i - 1].id;
            }
        }
        0
    }

    /// Time left of one on screen, 0..1 (1 for a sticky one); -1 when it is not on screen.
    pub fn remaining(&self, id: i32) -> f32 {
        let entry = self.shown_2(id);
        if entry.is_none() || entry.unwrap().leaving {
            return -1.0;
        }
        if entry.unwrap().seconds > 0.0 {
            clamp01(entry.unwrap().left / entry.unwrap().seconds)
        } else {
            1.0
        }
    }

    /// Gives the stack the screen's focus: the ring starts on the newest
    /// notification's main control. While it is active the timers stand still.
    pub fn set_active(&mut self, active: bool) {
        if active == self.active {
            return;
        }
        self.active = active;
        if !active {
            return;
        }
        self.focus_id = 0;
        self.focus_control = 0;
        self.ring_set = false;
        for i in (1..=self.shown.len()).rev() {
            let entry = &self.shown[i - 1];
            if !entry.leaving && self.control_count(&entry.note) > 0 {
                self.focus_id = entry.id;
                break;
            }
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Something on screen has a control the focus could rest on.
    pub fn focusable(&self) -> bool {
        for entry in &self.shown {
            if !entry.leaving && self.control_count(&entry.note) > 0 {
                return true;
            }
        }
        false
    }

    /// The focused notification (0: none) and its control: the actions in
    /// order, then the close control.
    pub fn focus_id(&self) -> i32 {
        self.focus_id
    }

    pub fn focus_control(&self) -> i32 {
        self.focus_control
    }

    pub fn set_focus(&mut self, id: i32, control: i32) -> bool {
        let count = self.controls(id);
        if count <= 0 {
            return false;
        }
        self.move_focus(id, control.max(0).min(count - 1));
        true
    }

    /// How many controls a notification on screen has.
    pub fn controls(&self, id: i32) -> i32 {
        let entry = self.shown_2(id);
        match entry {
            Some(entry) if !entry.leaving => self.control_count(&entry.note),
            _ => 0,
        }
    }

    /// The focus path, while the stack is active. Up and down move between
    /// notifications, left and right between one's controls. Returns
    /// Event::activated for an action (event_id(), event_action()),
    /// Event::changed when the player closed one (event_id()), Event::moved,
    /// Event::refused, and Event::cancelled on back or when nothing is left to
    /// focus: the stack is then inactive again and the screen has the focus.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.event_id = 0;
        self.event_action = -1;
        if !self.active {
            return Event::None;
        }
        self.ensure_focus();
        let Some(entry) = self
            .place_of(self.focus_id)
            .filter(|&at| !self.shown[at].leaving)
        else {
            // Nothing is left to focus: the screen has the focus again.
            self.active = false;
            return Event::Cancelled;
        };
        let x = self.anchor_x();
        let count = self.control_count(&self.shown[entry].note);
        let actions = self.action_count(&self.shown[entry].note);
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.focus_control + (if input.nav == Direction::Right { 1 } else { -1 });
            if next < 0 || next >= count {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.focus_control = next;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let order = self.focus_order();
            let here = order.iter().position(|id| *id == self.focus_id);
            let next = here.map_or(-1, |at| {
                at as isize + (if input.nav == Direction::Down { 1 } else { -1 })
            });
            if next < 0 || next >= order.len() as isize {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            let target = order[next as usize];
            // From a close control the focus goes to the next close control, so
            // several can be closed in a row; otherwise to the main control.
            let other = &self.shown[self.place_of(target).unwrap_or(entry)].note;
            let on_close_control = self.focus_control >= actions;
            let control = if on_close_control && other.closable {
                self.control_count(other) - 1
            } else {
                0
            };
            self.move_focus(target, control);
            let along = if order.len() > 1 {
                next as f32 / (order.len() - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                lerp(1.05, 0.95, along),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if self.focus_control < actions {
                return self.fire(entry, self.focus_control, feedback);
            }
            let entry = &mut self.shown[entry];
            entry.pressed = self.focus_control;
            entry.press.trigger(1.0);
            Self::start_leave(entry, CloseReason::Closed, -1);
            self.event_id = entry.id;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.close,
                x,
                1.0,
                1.0,
            );
            return Event::Changed;
        }
        if input.is_pressed(Action::Back) {
            self.active = false;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    /// The shortcut path: call it every frame, whoever has the focus. Fires
    /// style.shortcut (Event::activated) and style.dismiss_shortcut
    /// (Event::changed) on the newest notification that can take them.
    pub fn handle_shortcut(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.event_id = 0;
        self.event_action = -1;
        if self.style.shortcut != Action::Count
            && input.is_pressed(self.style.shortcut)
            && let Some(entry) = self.place_of(self.glyph_owner())
        {
            return self.fire(entry, 0, feedback);
        }
        if self.style.dismiss_shortcut != Action::Count
            && input.is_pressed(self.style.dismiss_shortcut)
            && let Some(at) = self.place_of(self.dismiss_owner())
        {
            let last = self.control_count(&self.shown[at].note) - 1;
            let entry = &mut self.shown[at];
            entry.pressed = last;
            entry.press.trigger(1.0);
            Self::start_leave(entry, CloseReason::Closed, -1);
            self.event_id = entry.id;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.close,
                self.anchor_x(),
                1.0,
                1.0,
            );
            return Event::Changed;
        }
        Event::None
    }

    /// What the last handle() or handle_shortcut() was about.
    pub fn event_id(&self) -> i32 {
        self.event_id
    }

    pub fn event_action(&self) -> i32 {
        self.event_action
    }

    pub fn update(&mut self, dt: f32, feedback: &mut Feedback) {
        let omega = self.style.base.omega();
        // A notification may overshoot its place a little, never wobble for long.
        let damping = self.style.base.damping().max(0.62);
        let paused = self.active && self.style.pause_when_active;
        for at1 in 0..self.shown.len() {
            self.shown[at1].enter.target = 1.0;
            self.shown[at1].enter.update(dt, omega, damping);
            if !self.shown[at1].leaving && self.shown[at1].seconds > 0.0 && !paused {
                self.shown[at1].left -= dt;
                if self.shown[at1].left <= 0.0 {
                    Self::start_leave(&mut self.shown[at1], CloseReason::TimedOut, -1);
                }
            }
            if self.shown[at1].leaving {
                self.shown[at1].leave.target = 1.0;
                self.shown[at1].leave.update(dt, omega * 1.5);
                // Its room closes once it is mostly gone, so the others do not
                // slide under a notification that is still readable.
                if self.shown[at1].leave.value > 0.6 {
                    self.shown[at1].slot.target = 0.0;
                }
                if !self.shown[at1].reported {
                    self.shown[at1].reported = true;
                    self.reports.push(NotificationStackReport {
                        id: self.shown[at1].id,
                        note: self.shown[at1].note.clone(),
                        reason: self.shown[at1].reason,
                        action: self.shown[at1].action,
                    });
                }
            } else {
                self.shown[at1].slot.target = 1.0;
            }
            self.shown[at1].slot.update(dt, omega, damping);
            self.shown[at1].changed.update(dt, 4.5);
            self.shown[at1].press.update(dt, 9.0);
            self.shown[at1].swap = (self.shown[at1].swap - dt / SWAP_SECONDS).max(0.0);
            let mut bar = core::mem::take(&mut self.shown[at1].bar);
            self.style_bar(&mut bar, &self.shown[at1].note);
            bar.update(dt);
            self.shown[at1].bar = bar;
        }
        self.shown.retain(|entry| {
            !(entry.leaving
                && entry.leave.value > 0.99
                && entry.slot.target == 0.0
                && entry.slot.value.abs() < 0.004
                && entry.slot.velocity.abs() < 0.05)
        });
        let room = self.style.max_visible.max(1);
        while !self.queue.is_empty() && self.visible_count() < room && self.fits(&self.queue[0]) {
            let mut entry = core::mem::take(&mut self.queue[0]);
            self.queue.remove(0);
            entry.seconds = self.resolve(entry.note.seconds);
            entry.left = entry.seconds;
            entry.enter.snap(0.0);
            entry.leave.snap(0.0);
            // It opens its own room, pushing the others along; alone, the room
            // is simply there.
            entry
                .slot
                .snap(if self.shown.is_empty() { 1.0 } else { 0.0 });
            entry.slot.target = 1.0;
            if entry.note.progress >= 0.0 {
                entry.bar.set_value(clamp01(entry.note.progress), true);
            }
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.notify,
                self.anchor_x(),
                if self.style.pitch_by_kind {
                    pitch_for(entry.note.kind)
                } else {
                    1.0
                },
                1.0,
            );
            self.shown.push(entry);
        }
        let fonts = self.fonts.borrow().clone();
        if let Some(fonts) = &fonts {
            for at2 in 0..self.shown.len() {
                let height = self.lay(fonts, &self.shown[at2]).height;
                self.shown[at2].height.target = height;
                if !self.shown[at2].sized {
                    self.shown[at2].height.snap(height);
                }
                self.shown[at2].sized = true;
                self.shown[at2].height.update(dt, omega.max(14.0));
            }
        }
        let waiting = self.queued_count();
        self.more.target = if waiting > 0 && self.style.more_marker {
            1.0
        } else {
            0.0
        };
        self.more.update(dt, omega.max(14.0));
        if waiting > 0 && waiting != self.more_count {
            if self.more_count != 0 && !self.style.base.reduced_motion {
                self.more_pop.value = 1.16;
            }
            self.more_count = waiting;
        }
        self.more_pop.update(dt, 20.0, 0.5);
        self.ensure_focus();
        let focused = if self.active {
            self.place_of(self.focus_id)
        } else {
            None
        };
        self.active_amount.target = if focused.is_some() { 1.0 } else { 0.0 };
        self.active_amount.update(dt, omega.max(18.0));
        if let (Some(focused), Some(fonts)) = (focused, &fonts) {
            let at = self.lay(fonts, &self.shown[focused]);
            if self.focus_control < at.count {
                let target = at.controls[self.focus_control as usize];
                self.ring.target(target);
                if !self.ring_set {
                    self.ring.snap(target);
                }
                self.ring_set = true;
            }
        }
        self.ring.update(dt, omega.max(18.0));
        self.refusal.update(dt, 9.0);
        // Told last: a slot may push, update or clear, and nothing above is
        // still walking the stack.
        if !self.reports.is_empty() {
            let mut reports: Vec<NotificationStackReport> = Vec::new();
            core::mem::swap(&mut reports, &mut self.reports);
            for report in &reports {
                if self.on_leave.is_some() {
                    (self.on_leave.as_ref().unwrap())(
                        report.id,
                        &report.note,
                        report.reason,
                        report.action,
                    );
                }
                if self.on_close.is_some() {
                    (self.on_close.as_ref().unwrap())(report.id, report.reason);
                }
            }
        }
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        *self.fonts.borrow_mut() = Some(canvas.fonts.clone());
        let more = clamp01(self.more.value);
        if self.shown.is_empty() && more <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let mut end: f32 = 0.0;
        let placed = self.place(canvas.fonts, Some(&mut end));
        if more > 0.01 && self.more_count > 0 {
            let flat = Painter::new(list, canvas.fonts, theme, 0);
            let number = format!("{}", self.more_count);
            let text = format!(
                "{}{}{}",
                self.style.more_prefix, number, self.style.more_suffix
            );
            let size = self.style.meta_size + 2.0;
            let w = flat.label_width(&text, size) + 30.0;
            let h = size * 1.9;
            let where_ = side(self.style.anchor);
            let centre = self.anchor_x();
            let mut x = centre - w * 0.5;
            if where_ < 0 {
                x = centre - self.style.width * 0.5;
            } else if where_ > 0 {
                x = centre + self.style.width * 0.5 - w;
            }
            let y = if on_top(self.style.anchor) {
                self.bounds.y + self.style.margin + end
            } else {
                self.bounds.y + self.bounds.h - self.style.margin - end - h
            };
            let pill = Rect::new(x, y, w, h);
            let scale = self.more_pop.value.max(0.0)
                * (if self.style.base.reduced_motion {
                    1.0
                } else {
                    0.85 + 0.15 * more
                });
            list.push_opacity(more);
            list.push_transform(scale, pill.cx(), pill.cy(), 0.0, 0.0);
            let radius = if theme.pill_chips {
                h * 0.5
            } else {
                theme.radius.min(h * 0.5)
            };
            let base = opaque_over(opaque_over(theme.page, theme.surface), theme.surface_high);
            flat.fill(pill, radius, base);
            flat.stroke(pill, radius, theme.border.clamp(1.5, 3.0), theme.outline);
            flat.label(
                &text,
                pill.cx(),
                pill.cy() + size * 0.35,
                size,
                theme.text,
                Align::Center,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        // Oldest first, so a notification sliding in passes over the others.
        for k in 0..placed.len() {
            let at = if self.style.newest_first {
                &placed[placed.len() - 1 - k]
            } else {
                &placed[k]
            };
            self.draw_entry(canvas, &self.shown[at.index], at);
        }
    }

    /// Where a notification rests on screen, and where one of its controls is.
    /// An empty rectangle when the id is not on screen.
    pub fn card_rect(&self, fonts: &Fonts, id: i32) -> Rect {
        for at in &self.place(fonts, None) {
            if self.shown[at.index].id == id {
                return at.rect;
            }
        }
        Rect::new(0.0, 0.0, 0.0, 0.0)
    }

    pub fn control_rect(&self, fonts: &Fonts, id: i32, control: i32) -> Rect {
        for at in &self.place(fonts, None) {
            if self.shown[at.index].id != id {
                continue;
            }
            if control < 0 || control >= at.layout.count {
                return at.rect;
            }
            return moved(at.layout.controls[control as usize], at.rect.x, at.rect.y);
        }
        Rect::new(0.0, 0.0, 0.0, 0.0)
    }

    fn lay_note(
        &self,
        fonts: &Fonts,
        note: &Notification,
        timed: bool,
        action_glyph: bool,
        dismiss_glyph: bool,
    ) -> NotificationStackLayout {
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let mut out = NotificationStackLayout::default();
        let w = self.style.width;
        let p = self.style.padding;
        let close = self.style.close_size;
        let button = self.style.button_height;
        let has_icon = note.icon.is_some() || note.kind != StatusKind::None;
        out.actions = self.action_count(note);
        out.count = out.actions + (if note.closable { 1 } else { 0 });
        if action_glyph && out.actions > 0 {
            out.action_glyph = action_glyph_width(
                self.style.shortcut,
                self.style.glyph_size,
                self.style.swap_confirm,
            );
        }
        if dismiss_glyph && note.closable {
            out.dismiss_glyph = action_glyph_width(
                self.style.dismiss_shortcut,
                self.style.glyph_size,
                self.style.swap_confirm,
            );
        }
        // The cross has no body: part of its box may sit in the padding.
        let tuck = p.min(close) * 0.35;
        let hug = |label: &str, glyph: f32| -> f32 {
            let width = paint.label_width(label, self.style.button_text)
                + 2.0 * self.style.button_padding
                + (if glyph > 0.0 { glyph + GLYPH_GAP } else { 0.0 });
            width.max(self.style.button_min_width)
        };
        // Where the time bar may start: the accent bar keeps its own column.
        let mut bar_left = p;
        let mut y: f32;
        if self.style.look == NotificationLook::Compact {
            let pad = p * 0.6;
            let mut row = self.style.header_icon.max(self.style.title_size * 1.3);
            if out.actions > 0 {
                row = row.max(button);
            }
            if note.closable {
                row = row.max(close);
            }
            let cy = pad + row * 0.5;
            let mut left = p;
            if has_icon && self.style.header_icon > 0.0 {
                out.icon = Rect::new(
                    left,
                    cy - self.style.header_icon * 0.5,
                    self.style.header_icon,
                    self.style.header_icon,
                );
                left += self.style.header_icon + 12.0;
            }
            let mut right = w - p;
            if note.closable {
                out.controls[(out.count - 1) as usize] =
                    Rect::new(w - p + tuck - close, cy - close * 0.5, close, close);
                right = out.controls[(out.count - 1) as usize].x - 4.0;
                if out.dismiss_glyph > 0.0 {
                    right -= out.dismiss_glyph + 6.0;
                }
            }
            if out.actions > 0 {
                let width = hug(&note.actions[0], out.action_glyph).min((right - left) * 0.6);
                out.controls[0] = Rect::new(right - width, cy - button * 0.5, width, button);
                right -= width + 14.0;
            }
            out.text_x = left;
            out.title = fit_label(
                &paint,
                &note.title,
                self.style.title_size,
                (right - left).max(40.0),
            );
            out.title_baseline = cy + self.style.title_size * 0.35;
            y = pad + row;
            if note.progress >= 0.0 {
                y += 8.0;
                out.progress = Rect::new(p, y, w - 2.0 * p, self.style.progress_height);
                y += self.style.progress_height;
            }
            y += pad;
        } else {
            let mut column_x = p;
            let mut column_w = w - 2.0 * p;
            let mut text_w = column_w;
            let header = self.style.look == NotificationLook::Card
                && (!note.source.is_empty() || !note.time.is_empty());
            let mut leading_icon = false;
            if header {
                // The Bootstrap toast: who and when on a line of its own.
                let icon = self.style.header_icon;
                let row = icon.max(self.style.meta_size * 1.5);
                y = p * 0.75;
                let cy = y + row * 0.5;
                let mut left = p;
                if has_icon && icon > 0.0 {
                    out.icon = Rect::new(left, cy - icon * 0.5, icon, icon);
                    left += icon + 10.0;
                }
                let mut right = w - p;
                if note.closable {
                    out.controls[(out.count - 1) as usize] =
                        Rect::new(w - p + tuck - close, cy - close * 0.5, close, close);
                    right = out.controls[(out.count - 1) as usize].x - 4.0;
                    if out.dismiss_glyph > 0.0 {
                        right -= out.dismiss_glyph + 6.0;
                    }
                }
                if !note.time.is_empty() {
                    out.time = note.time.clone();
                    out.time_right = right;
                    right -= paint.body_width(&note.time, self.style.meta_size) + 14.0;
                }
                out.meta = fit_label(
                    &paint,
                    &note.source,
                    self.style.meta_size,
                    (right - left).max(40.0),
                );
                out.meta_x = left;
                out.meta_baseline = cy + self.style.meta_size * 0.35;
                y += row + p * 0.55;
                if self.style.divider {
                    out.divider_y = y;
                    y += p * 0.6;
                }
            } else {
                let mut left = p;
                if self.style.look == NotificationLook::Accent {
                    left = BAR_INSET + self.style.bar_width + (p - BAR_INSET).max(8.0);
                    bar_left = left;
                }
                y = p;
                if has_icon && self.style.icon_size > 0.0 {
                    out.icon = Rect::new(left, y, self.style.icon_size, self.style.icon_size);
                    left += self.style.icon_size + 16.0;
                    leading_icon = true;
                }
                column_x = left;
                column_w = w - p - left;
                text_w = column_w;
                if note.closable {
                    out.controls[(out.count - 1) as usize] =
                        Rect::new(w - p + tuck - close, p * 0.5, close, close);
                    let mut right = out.controls[(out.count - 1) as usize].x - 4.0;
                    if out.dismiss_glyph > 0.0 {
                        right -= out.dismiss_glyph + 6.0;
                    }
                    text_w = right - left;
                }
                let mut meta = note.source.clone();
                if !note.time.is_empty() {
                    meta.push_str(&format!(
                        "{}{}",
                        if meta.is_empty() { "" } else { "  ·  " },
                        note.time
                    ));
                }
                if !meta.is_empty() {
                    out.meta = fit_label(&paint, &meta, self.style.meta_size, text_w.max(40.0));
                    out.meta_x = left;
                    out.meta_baseline = y + self.style.meta_size * 0.85;
                    y += self.style.meta_size * 1.5;
                }
            }
            out.text_x = column_x;
            text_w = text_w.max(40.0);
            if !note.title.is_empty() {
                out.title = fit_label(&paint, &note.title, self.style.title_size, text_w);
                out.title_baseline = y + self.style.title_size * 0.86;
                y += self.style.title_size * TITLE_LINE;
            }
            if !note.body.is_empty() && self.style.body_lines > 0 {
                out.body = wrap_body(
                    &paint,
                    &note.body,
                    self.style.body_size,
                    text_w,
                    self.style.body_lines,
                );
                out.body_top = y + 2.0;
                y += 2.0 + out.body.len() as f32 * self.style.body_size * BODY_LINE;
            }
            if leading_icon {
                y = y.max(p + self.style.icon_size);
            }
            if note.progress >= 0.0 {
                let height = if self.style.progress_percent {
                    self.style.progress_height.max(self.style.meta_size * 1.25)
                } else {
                    self.style.progress_height
                };
                y += 10.0;
                out.progress = Rect::new(column_x, y, column_w, height);
                y += height;
            }
            if out.actions > 0 {
                y += 14.0;
                let n = out.actions as f32;
                // A hard shadow is part of a button: the next one starts after it.
                let gap = self.style.button_gap
                    + (if self.style.base.theme.style == SurfaceStyle::Hard {
                        self.style.base.theme.shadow_offset
                    } else {
                        0.0
                    });
                if self.style.stretch_actions {
                    let share = (column_w - (n - 1.0) * gap) / n;
                    {
                        let mut i: i32 = 0;
                        while i < out.actions {
                            out.controls[i as usize] =
                                Rect::new(column_x + i as f32 * (share + gap), y, share, button);
                            i += 1;
                        }
                    }
                } else {
                    let mut x = column_x;
                    {
                        let mut i: i32 = 0;
                        while i < out.actions {
                            let room = column_x + column_w - x;
                            let width = hug(
                                &note.actions[i as usize],
                                if i == 0 { out.action_glyph } else { 0.0 },
                            )
                            .min(room);
                            out.controls[i as usize] = Rect::new(x, y, width, button);
                            x += width + gap;
                            i += 1;
                        }
                    }
                }
                y += button;
            }
            y += p;
        }
        if timed && self.style.time_bar && self.style.time_bar_height > 0.0 {
            y += self.style.time_bar_height + p * 0.4;
            out.time_bar = Rect::new(
                bar_left,
                y - p * 0.6 - self.style.time_bar_height,
                w - p - bar_left,
                self.style.time_bar_height,
            );
        }
        out.height = y;
        out
    }

    fn lay(&self, fonts: &Fonts, entry: &NotificationStackEntry) -> NotificationStackLayout {
        self.lay_note(
            fonts,
            &entry.note,
            entry.seconds > 0.0,
            self.glyph_owner() == entry.id,
            self.dismiss_owner() == entry.id,
        )
    }

    fn place(&self, fonts: &Fonts, end: Option<&mut f32>) -> Vec<NotificationStackPlaced> {
        let mut out: Vec<NotificationStackPlaced> = Vec::new();
        let top = on_top(self.style.anchor);
        let x = self.anchor_x() - self.style.width * 0.5;
        // The stack is laid out from each notification's share of its room: a
        // new one opens its room with a spring, a leaving one gives it up, and
        // the rest follow.
        let mut cursor: f32 = 0.0;
        let count = self.shown.len();
        out.reserve(count);
        for k in 0..count {
            let index = if self.style.newest_first {
                count - 1 - k
            } else {
                k
            };
            let entry = &self.shown[index];
            let mut at = NotificationStackPlaced {
                index,
                layout: self.lay(fonts, entry),
                ..NotificationStackPlaced::default()
            };
            let h = if entry.sized {
                entry.height.value
            } else {
                at.layout.height
            };
            let y = if top {
                self.bounds.y + self.style.margin + cursor
            } else {
                self.bounds.y + self.bounds.h - self.style.margin - cursor - h
            };
            at.rect = Rect::new(x, y, self.style.width, h);
            cursor += (h + self.style.gap) * entry.slot.value.max(0.0);
            out.push(at);
        }
        if let Some(end) = end {
            *end = cursor;
        }
        out
    }

    fn draw_entry(
        &self,
        canvas: &Canvas<'_>,
        entry: &NotificationStackEntry,
        at: &NotificationStackPlaced,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let r = at.rect;
        let top = on_top(self.style.anchor);
        let where_ = side(self.style.anchor);
        let still = self.style.base.reduced_motion;
        let in_ = entry.enter.value;
        let out = clamp01(entry.leave.value);
        let opacity = clamp01(in_ * 1.6) * (1.0 - out);
        if opacity <= 0.003 {
            return;
        }
        let mut dx: f32 = 0.0;
        let mut dy: f32 = 0.0;
        if !still {
            // Corners slide in from their side; the centre drops in (or rises).
            if where_ != 0 {
                dx = where_ as f32
                    * ((1.0 - in_) * (self.style.width + self.style.margin)
                        + cubic_in(out) * self.style.width * 0.35);
            } else {
                dy = (if top { -1.0 } else { 1.0 })
                    * ((1.0 - in_) * (r.h + self.style.margin) + cubic_in(out) * 36.0);
            }
        }
        let changed = clamp01(entry.changed.value);
        let scale = if still { 1.0 } else { 1.0 + 0.018 * changed };
        list.push_opacity(opacity);
        list.push_transform(scale, r.cx(), r.cy(), dx, dy);
        let flat = Painter::new(list, canvas.fonts, theme, 0);
        let tone = status_color(theme, entry.note.kind);
        let radius = theme.radius_card.min(r.w.min(r.h) * 0.5);
        // "This one changed": light in its status colour, outside the panel only.
        if changed > 0.01 {
            flat.halo(
                r,
                if theme.corner == Corner::Round {
                    radius
                } else {
                    0.0
                },
                18.0,
                tone.with_alpha(0.6 * changed),
            );
        }
        draw_overlay_panel(canvas, theme, r, self.style.frosted, self.style.frost, -1.0);
        if self.style.look == NotificationLook::Accent {
            // The wash stays inside the theme's own outline.
            let edge = if framed(theme) { theme.border } else { 0.0 };
            flat.fill(
                r.inset(edge),
                (radius - edge).max(0.0),
                tone.with_alpha(self.style.tint),
            );
            let round = theme.corner == Corner::Round && theme.radius >= 2.0;
            // A cut corner would slice the bar's ends: it stops short of the cut.
            let inset = if theme.corner == Corner::Chamfer {
                BAR_INSET.max(radius * 0.8)
            } else {
                BAR_INSET
            };
            flat.fill(
                Rect::new(
                    r.x + BAR_INSET,
                    r.y + inset,
                    self.style.bar_width,
                    r.h - 2.0 * inset,
                ),
                if round {
                    self.style.bar_width * 0.5
                } else {
                    0.0
                },
                tone,
            );
        }
        if entry.swap > 0.0 {
            // The old content leaves in the first half, the new arrives in the
            // second, while the panel's height eases between the two.
            let t = 1.0 - entry.swap;
            let before = self.lay_note(canvas.fonts, &entry.old, entry.seconds > 0.0, false, false);
            list.push_opacity(clamp01(1.0 - 2.0 * t));
            self.draw_content(canvas, entry, &entry.old, &before, r.x, r.y, false);
            list.pop_opacity();
            list.push_opacity(clamp01(2.0 * t - 1.0));
            self.draw_content(canvas, entry, &entry.note, &at.layout, r.x, r.y, true);
            list.pop_opacity();
        } else {
            self.draw_content(canvas, entry, &entry.note, &at.layout, r.x, r.y, true);
        }
        let active = clamp01(self.active_amount.value);
        if self.active && self.ring_set && entry.id == self.focus_id && active > 0.01 {
            let inside = Canvas {
                list,
                fonts: canvas.fonts,
                glass: 0,
                time: canvas.time,
            };
            let mut ring = moved(self.ring.value(), r.x, r.y);
            ring.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
            // The ring of the control it rests on: the cross has no body.
            let actions = self.action_count(&entry.note);
            let mut role = ButtonRole::Secondary;
            if self.focus_control >= actions {
                role = ButtonRole::Ghost;
            } else if self.focus_control == 0 {
                role = ButtonRole::Primary;
            }
            draw_button_ring(&inside, theme, ring, role, active, -1.0, false);
        }
        list.pop_transform();
        list.pop_opacity();
    }

    fn draw_content(
        &self,
        canvas: &Canvas<'_>,
        entry: &NotificationStackEntry,
        note: &Notification,
        at: &NotificationStackLayout,
        x: f32,
        y: f32,
        live: bool,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        // Everything inside the panel is drawn without glass: it would show the
        // screen behind the notification instead of the notification.
        let inside = Canvas {
            list,
            fonts: canvas.fonts,
            glass: 0,
            time: canvas.time,
        };
        let flat = Painter::new(list, canvas.fonts, theme, 0);
        let tone = status_color(theme, note.kind);
        let round = theme.corner == Corner::Round && theme.radius >= 2.0;
        if at.icon.w > 0.0 {
            let box_ = moved(at.icon, x, y);
            if note.icon.is_some() {
                (note.icon.as_ref().unwrap())(&inside, box_);
            } else {
                draw_status_icon(&inside, theme, note.kind, box_.cx(), box_.cy(), box_.w);
            }
        }
        if !at.meta.is_empty() {
            flat.label(
                &at.meta,
                x + at.meta_x,
                y + at.meta_baseline,
                self.style.meta_size,
                theme.text_muted,
                Align::Left,
            );
        }
        if !at.time.is_empty() {
            flat.body(
                &at.time,
                x + at.time_right,
                y + at.meta_baseline,
                self.style.meta_size,
                theme.text_muted,
                Align::Right,
            );
        }
        if at.divider_y >= 0.0 {
            list.rounded_rect(
                Rect::new(
                    x + self.style.padding,
                    y + at.divider_y,
                    self.style.width - 2.0 * self.style.padding,
                    1.5,
                ),
                0.0,
                theme.text_muted.with_alpha(0.22),
            );
        }
        if !at.title.is_empty() {
            flat.label(
                &at.title,
                x + at.text_x,
                y + at.title_baseline,
                self.style.title_size,
                theme.text,
                Align::Left,
            );
        }
        for i in 0..at.body.len() {
            let top = y + at.body_top + i as f32 * self.style.body_size * BODY_LINE;
            flat.body(
                &at.body[i],
                x + at.text_x,
                top + self.style.body_size * 0.9,
                self.style.body_size,
                theme.text_muted,
                Align::Left,
            );
        }
        if at.progress.h > 0.0 {
            // The bar's value is eased by the entry; its place is known only here.
            let mut bar = entry.bar.clone();
            self.style_bar(&mut bar, note);
            bar.set_bounds(moved(at.progress, x, y));
            bar.draw(&inside);
        }
        // ---- controls ----
        let focused = live && self.active && self.ring_set && entry.id == self.focus_id;
        let active = clamp01(self.active_amount.value);
        let ring = self.ring.value();
        let focus_of = |index: i32| -> f32 {
            if focused {
                coverage(ring, at.controls[index as usize]) * active
            } else {
                0.0
            }
        };
        for i in 0..at.actions {
            let r = moved(at.controls[i as usize], x, y);
            let press = if live && entry.pressed == i {
                clamp01(entry.press.value)
            } else {
                0.0
            };
            let glyph = if i == 0 { at.action_glyph } else { 0.0 };
            let scale = if self.style.base.reduced_motion {
                1.0
            } else {
                1.0 - 0.04 * press
            };
            list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
            let look = Look {
                press,
                ..Look::default()
            };
            let face = draw_button_face(
                &inside,
                theme,
                r,
                if i == 0 {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                },
                look,
                -1.0,
                false,
            );
            let room = r.w - 16.0 - (if glyph > 0.0 { glyph + GLYPH_GAP } else { 0.0 });
            let label = fit_label(
                &flat,
                &note.actions[i as usize],
                self.style.button_text,
                room.max(20.0),
            );
            let label_w = flat.label_width(&label, self.style.button_text);
            let total = label_w + (if glyph > 0.0 { glyph + GLYPH_GAP } else { 0.0 });
            let left = face.content.cx() - total * 0.5;
            flat.label(
                &label,
                left,
                face.content.cy() + self.style.button_text * 0.35,
                self.style.button_text,
                face.ink,
                Align::Left,
            );
            if glyph > 0.0 {
                draw_button(
                    list,
                    canvas.fonts,
                    &glyph_style_on(&face, true),
                    button_for(self.style.shortcut, self.style.swap_confirm),
                    left + label_w + GLYPH_GAP,
                    face.content.cy(),
                    self.style.glyph_size,
                );
            }
            list.pop_transform();
        }
        if note.closable && at.count > 0 {
            let index = at.count - 1;
            let r = moved(at.controls[index as usize], x, y);
            let focus = focus_of(index);
            let press = if live && entry.pressed == index {
                clamp01(entry.press.value)
            } else {
                0.0
            };
            flat.fill(
                r,
                flat.control_radius(r),
                theme.text.with_alpha(0.1 * focus + 0.12 * press),
            );
            let cross = mix(theme.text_muted, theme.text, focus);
            let reach = r.w * 0.16;
            list.line(
                r.cx() - reach,
                r.cy() - reach,
                r.cx() + reach,
                r.cy() + reach,
                2.5,
                cross,
            );
            list.line(
                r.cx() + reach,
                r.cy() - reach,
                r.cx() - reach,
                r.cy() + reach,
                2.5,
                cross,
            );
            if at.dismiss_glyph > 0.0 {
                draw_action_glyph(
                    &inside,
                    theme,
                    self.style.dismiss_shortcut,
                    r.x - at.dismiss_glyph - 2.0,
                    r.cy(),
                    self.style.glyph_size,
                    self.style.swap_confirm,
                );
            }
        }
        if at.time_bar.h > 0.0 && entry.seconds > 0.0 {
            let track = moved(at.time_bar, x, y);
            let fraction = clamp01(entry.left / entry.seconds);
            let radius = if round { track.h * 0.5 } else { 0.0 };
            // Held still by the focus, the bar dims: "the clock is not running".
            let paused = self.active && self.style.pause_when_active;
            list.rounded_rect(track, radius, theme.text_muted.with_alpha(0.2));
            if fraction > 0.0 {
                list.rounded_rect(
                    Rect::new(track.x, track.y, (track.w * fraction).max(track.h), track.h),
                    radius,
                    tone.with_alpha(if paused { 0.55 } else { 1.0 }),
                );
            }
        }
    }

    fn style_bar(&self, bar: &mut ProgressBar, note: &Notification) {
        let look = &mut bar.style;
        look.base.theme = self.style.base.theme;
        look.base.reduced_motion = self.style.base.reduced_motion;
        look.height = self.style.progress_height;
        look.text_size = self.style.meta_size;
        look.status = status_of(note.kind);
        look.percent = self.style.progress_percent && self.style.look != NotificationLook::Compact;
        look.placement = if look.percent {
            LabelPlacement::Right
        } else {
            LabelPlacement::None
        };
        bar.label.clear();
    }

    fn shown_mut(&mut self, id: i32) -> Option<&mut NotificationStackEntry> {
        for entry in &mut self.shown {
            if entry.id == id {
                return Some(&mut *entry);
            }
        }
        None
    }

    fn shown_2(&self, id: i32) -> Option<&NotificationStackEntry> {
        self.shown
            .iter()
            .find(|&entry| entry.id == id)
            .map(|v| v as _)
    }

    /// Where the notification with that id is on screen.
    fn place_of(&self, id: i32) -> Option<usize> {
        self.shown.iter().position(|entry| entry.id == id)
    }

    fn control_count(&self, note: &Notification) -> i32 {
        self.action_count(note) + (if note.closable { 1 } else { 0 })
    }

    fn fits(&self, next: &NotificationStackEntry) -> bool {
        let fonts = self.fonts.borrow();
        let Some(fonts) = fonts
            .as_ref()
            .filter(|_| self.style.fit_bounds && self.visible_count() != 0)
        else {
            return true;
        };
        let mut total = self
            .lay_note(
                fonts,
                &next.note,
                self.resolve(next.note.seconds) > 0.0,
                false,
                false,
            )
            .height;
        for entry in &self.shown {
            if !entry.leaving {
                total += self.lay(fonts, entry).height + self.style.gap;
            }
        }
        // The marker needs its line too while others keep waiting.
        if self.queue.len() > 1 && self.style.more_marker {
            total += self.style.gap + (self.style.meta_size + 2.0) * 1.9;
        }
        total <= self.bounds.h - 2.0 * self.style.margin
    }

    fn action_count(&self, note: &Notification) -> i32 {
        let limit = if self.style.look == NotificationLook::Compact {
            1
        } else {
            MAX_ACTIONS
        };
        (note.actions.len() as i32).min(limit)
    }

    fn glyph_owner(&self) -> i32 {
        if self.style.shortcut == Action::Count {
            return 0;
        }
        for i in (1..=self.shown.len()).rev() {
            let entry = &self.shown[i - 1];
            if !entry.leaving && self.action_count(&entry.note) > 0 {
                return entry.id;
            }
        }
        0
    }

    fn dismiss_owner(&self) -> i32 {
        if self.style.dismiss_shortcut == Action::Count {
            return 0;
        }
        for i in (1..=self.shown.len()).rev() {
            let entry = &self.shown[i - 1];
            if !entry.leaving && entry.note.closable {
                return entry.id;
            }
        }
        0
    }

    fn anchor_x(&self) -> f32 {
        let where_ = side(self.style.anchor);
        if where_ < 0 {
            return self.bounds.x + self.style.margin + self.style.width * 0.5;
        }
        if where_ > 0 {
            return self.bounds.x + self.bounds.w - self.style.margin - self.style.width * 0.5;
        }
        self.bounds.cx()
    }

    fn resolve(&self, seconds: f32) -> f32 {
        if seconds == 0.0 {
            self.style.duration
        } else {
            seconds
        }
    }

    fn start_leave(entry: &mut NotificationStackEntry, reason: CloseReason, action: i32) {
        if entry.leaving {
            return;
        }
        entry.leaving = true;
        entry.reported = false;
        entry.reason = reason;
        entry.action = action;
    }

    fn fire(&mut self, at: usize, action: i32, feedback: &mut Feedback) -> Event {
        let entry = &mut self.shown[at];
        let id = entry.id;
        self.event_id = id;
        self.event_action = action;
        entry.pressed = action;
        entry.press.trigger(1.0);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            self.anchor_x(),
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
        }
        if self.style.close_on_action {
            Self::start_leave(&mut self.shown[at], CloseReason::Action, action);
        }
        if self.on_action.is_some() {
            (self.on_action.as_ref().unwrap())(id, action);
        }
        Event::Activated
    }

    /// The notification with that id while its content may still change.
    fn editable(&mut self, id: i32) -> Option<&mut Notification> {
        if let Some(at) = self.place_of(id) {
            let entry = &mut self.shown[at];
            return if entry.leaving {
                None
            } else {
                Some(&mut entry.note)
            };
        }
        for waiting in &mut self.queue {
            if waiting.id == id {
                return Some(&mut waiting.note);
            }
        }
        None
    }

    fn flash(&mut self, id: i32) {
        let entry = self.shown_mut(id);
        if let Some(entry) = entry {
            entry.changed.trigger(1.0);
        }
    }

    /// The ids the focus can rest on, top to bottom.
    fn focus_order(&self) -> Vec<i32> {
        let mut order: Vec<i32> = Vec::new();
        for entry in &self.shown {
            if !entry.leaving && self.control_count(&entry.note) > 0 {
                order.push(entry.id);
            }
        }
        // shown_ runs oldest to newest. From the anchored edge the stack runs
        // newest first (or oldest first), and that edge is the top or the bottom.
        let newest_at_top = self.style.newest_first == on_top(self.style.anchor);
        if newest_at_top {
            order.reverse();
        }
        order
    }

    fn move_focus(&mut self, id: i32, control: i32) {
        if id != self.focus_id {
            // The ring lives in its notification's space: carry it over to the
            // new one's so it glides across instead of jumping.
            let mut carried = false;
            let fonts = self.fonts.borrow().clone();
            if let Some(fonts) = fonts.filter(|_| self.ring_set) {
                let from = self.card_rect(&fonts, self.focus_id);
                let to = self.card_rect(&fonts, id);
                if from.w > 0.0 && to.w > 0.0 {
                    self.ring.x.value += from.x - to.x;
                    self.ring.x.target += from.x - to.x;
                    self.ring.y.value += from.y - to.y;
                    self.ring.y.target += from.y - to.y;
                    carried = true;
                }
            }
            if !carried {
                self.ring_set = false;
            }
        }
        self.focus_id = id;
        self.focus_control = control;
    }

    fn ensure_focus(&mut self) {
        if !self.active {
            return;
        }
        let entry = self.place_of(self.focus_id);
        if let Some(at) = entry.filter(|&at| !self.shown[at].leaving) {
            let count = self.control_count(&self.shown[at].note);
            if count > 0 {
                self.focus_control = self.focus_control.max(0).min(count - 1);
                return;
            }
        }
        // The focused one left, or lost its controls: a neighbour takes over,
        // first the one that will slide into its place.
        let takes = |index: isize| -> bool {
            if index < 0 || index >= self.shown.len() as isize {
                return false;
            }

            !self.shown[index as usize].leaving
                && self.control_count(&self.shown[index as usize].note) > 0
        };
        let count = self.shown.len() as isize;
        let mut found: isize = -1;
        if let Some(at) = entry {
            let at = at as isize;
            let away = (if self.style.newest_first { -1 } else { 1 }) as isize; // from the anchored edge
            {
                let mut reach: isize = 1;
                while reach < count && found < 0 {
                    if takes(at + away * reach) {
                        found = at + away * reach;
                    } else if takes(at - away * reach) {
                        found = at - away * reach;
                    }
                    reach += 1;
                }
            }
        } else {
            {
                let mut i = count - 1;
                while i >= 0 && found < 0 {
                    if takes(i) {
                        found = i;
                    }
                    i -= 1;
                }
            }
        }
        if found < 0 {
            self.focus_id = 0;
            self.focus_control = 0;
            return;
        }
        self.move_focus(self.shown[found as usize].id, 0);
    }
}

/// line height of the title, in title sizes
const TITLE_LINE: f32 = 1.22;
/// ... and of the body, in body sizes
const BODY_LINE: f32 = 1.36;
/// the accent bar floats this far inside the panel
const BAR_INSET: f32 = 10.0;
/// between a button's label and its shortcut glyph
const GLYPH_GAP: f32 = 10.0;
/// old content out, new content in
const SWAP_SECONDS: f32 = 0.3;
const MAX_ACTIONS: i32 = 2;
fn on_top(anchor: ToastAnchor) -> bool {
    anchor == ToastAnchor::TopLeft
        || anchor == ToastAnchor::TopCenter
        || anchor == ToastAnchor::TopRight
}

/// -1 left, 0 centre, 1 right.
fn side(anchor: ToastAnchor) -> i32 {
    if anchor == ToastAnchor::TopLeft || anchor == ToastAnchor::BottomLeft {
        return -1;
    }
    if anchor == ToastAnchor::TopRight || anchor == ToastAnchor::BottomRight {
        return 1;
    }
    0
}

fn pitch_for(kind: StatusKind) -> f32 {
    match kind {
        StatusKind::Success => 1.06,
        StatusKind::Warning => 0.96,
        StatusKind::Danger => 0.9,
        _ => 1.0,
    }
}

fn status_of(kind: StatusKind) -> Status {
    match kind {
        StatusKind::Success => Status::Success,
        StatusKind::Warning => Status::Warning,
        StatusKind::Danger => Status::Danger,
        _ => Status::Primary,
    }
}

fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
        || theme.style == SurfaceStyle::Sketch
}

fn moved(r: Rect, x: f32, y: f32) -> Rect {
    Rect::new(r.x + x, r.y + y, r.w, r.h)
}

/// How much of `item` the ring covers, 0..1: a control's own focus amount
/// without a spring per control.
fn coverage(ring: Rect, item: Rect) -> f32 {
    let dx = (ring.x - item.x).abs() / item.w.max(1.0);
    let dy = (ring.y - item.y).abs() / item.h.max(1.0);
    clamp01(1.0 - dx.max(dy))
}
