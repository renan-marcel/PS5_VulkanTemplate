// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: NotificationCenter, the history of what the stack showed.
//!
//! A notification that timed out while the player looked elsewhere must not be
//! lost. The centre records every notification that left a NotificationStack,
//! newest first, with how it ended, and lists them under "New" (not seen yet)
//! and "Earlier". It draws inside any rectangle: put it in a ui::Sheet through
//! the sheet's content slot, in a panel, or on a page of its own.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::button::{ButtonRole, draw_button_face};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::list::{ListItem, ListView};
use crate::ui::components::notification::{CloseReason, Notification, NotificationStack};
use crate::ui::components::notification_bell::draw_bell;
use crate::ui::components::overlay::{StatusKind, draw_status_icon};
use crate::ui::components::stat::EmptyState;
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Corner;
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Clone)]
pub struct NotificationRecord {
    /// the id it had in the stack; 0 when recorded by hand
    pub id: i32,
    pub notification: Notification,
    pub reason: CloseReason,
    /// the action that ended it (CloseReason::action), or -1
    pub action: i32,
    /// listed under "New" until mark_all_read()
    pub unread: bool,
    /// seconds since it was recorded
    pub age: f32,
}

impl Default for NotificationRecord {
    fn default() -> Self {
        Self {
            id: 0,
            notification: Notification::default(),
            reason: CloseReason::TimedOut,
            action: -1,
            unread: true,
            age: 0.0,
        }
    }
}

#[derive(Clone)]
pub struct NotificationCenterStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    /// the "New" and "Earlier" titles
    pub header_height: f32,
    /// between rows
    pub gap: f32,
    /// inside a row, left and right
    pub padding: f32,
    pub icon_size: f32,
    /// the "Clear all" button
    pub button_height: f32,
    pub button_padding: f32,
    pub title_size: f32,
    pub body_size: f32,
    /// the time, the action hint and the summary
    pub meta_size: f32,
    pub header_size: f32,
    pub button_text: f32,
    /// of the focused row
    pub highlight: HighlightStyle,
    /// it sits on a sheet or a panel; false: straight on the page
    pub on_panel: bool,
    /// a dot in the primary colour before a row not seen yet
    pub unread_dot: bool,
    /// a row that still has an action shows its label
    pub action_hints: bool,
    pub new_label: String,
    pub earlier_label: String,
    pub clear_label: String,
    /// the summary: the count, then this
    pub unread_suffix: String,
    /// the summary when nothing is unread
    pub read_label: String,
    pub empty_title: String,
    pub empty_body: String,
    /// a "Clear all" button above the list
    pub clear_button: bool,
    /// "now", "5 min", "2 h" from the record's age; false: its own text
    pub relative_time: bool,
    /// only what timed out or was dismissed counts as unread
    pub missed_only: bool,
    /// the oldest are dropped
    pub max_records: i32,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
}

impl Default for NotificationCenterStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 84.0,
            header_height: 46.0,
            gap: 6.0,
            padding: 16.0,
            icon_size: 36.0,
            button_height: 44.0,
            button_padding: 18.0,
            title_size: 23.0,
            body_size: 19.0,
            meta_size: 17.0,
            header_size: 17.0,
            button_text: 19.0,
            highlight: HighlightStyle::default(),
            on_panel: true,
            unread_dot: true,
            action_hints: true,
            new_label: "New".to_string(),
            earlier_label: "Earlier".to_string(),
            clear_label: "Clear all".to_string(),
            unread_suffix: " unread".to_string(),
            read_label: "All read".to_string(),
            empty_title: "No notifications".to_string(),
            empty_body: "What you miss while you play will wait for you here.".to_string(),
            clear_button: true,
            relative_time: true,
            missed_only: true,
            max_records: 50,
            entrance_step: 0.03,
        }
    }
}

/// The history of a NotificationStack.
///
///   ui::NotificationCenter center;
///   center.style.theme = theme;
///   center.attach(stack);                   // records what leaves the stack
///   sheet.content = [&](ui::Canvas &canvas, const gfx::Rect &, float) { center.draw(canvas); };
///   center.set_bounds(sheet.content_rect());
///   ...
///   if (sheet.is_open() && sheet.handle(input, feedback) == ui::Event::none)
///       if (center.handle(input, feedback) == ui::Event::activated)
///           run(*center.event_record());    // its main action, chosen again
///   center.update(dt);
#[derive(Clone)]
pub struct NotificationCenter {
    pub style: NotificationCenterStyle,
    pub on_action: Option<Rc<dyn Fn(&NotificationRecord, i32)>>,
    /// what left the stack since the last collect()
    left: Rc<RefCell<Vec<NotificationRecord>>>,
    records: Vec<NotificationRecord>,
    /// one per record: what the focus follows
    serials: Vec<u32>,
    next_serial: u32,
    bounds: Rect,
    list: ListView,
    empty: EmptyState,
    active: bool,
    /// the focus is on the "Clear all" button
    on_clear: bool,
    dirty: bool,
    event: i32,
    clear_focus: Spring,
    clear_press: Pulse,
    refusal: Pulse,
}

impl Default for NotificationCenter {
    fn default() -> Self {
        let mut this = Self {
            style: NotificationCenterStyle::default(),
            on_action: None,
            left: Rc::default(),
            records: Vec::new(),
            serials: Vec::new(),
            next_serial: 1,
            bounds: Rect::new(0.0, 0.0, 520.0, 720.0),
            list: ListView::default(),
            empty: EmptyState::default(),
            active: true,
            on_clear: false,
            dirty: true,
            event: -1,
            clear_focus: Spring::default(),
            clear_press: Pulse::default(),
            refusal: Pulse::default(),
        };

        this.sync();
        this
    }
}

impl NotificationCenter {
    /// Records everything that leaves the stack from now on. It takes the
    /// stack's on_leave slot. The records arrive with the next collect().
    pub fn attach(&mut self, stack: &mut NotificationStack) {
        let left = self.left.clone();
        stack.on_leave = Some(Rc::new(
            move |id: i32, notification: &Notification, reason: CloseReason, action: i32| {
                left.borrow_mut().push(NotificationRecord {
                    id,
                    notification: notification.clone(),
                    reason,
                    action,
                    ..NotificationRecord::default()
                });
            },
        ));
    }

    /// Takes in what left the stack: call it after the stack changed.
    pub fn collect(&mut self) {
        let left = core::mem::take(&mut *self.left.borrow_mut());
        for entry in left {
            self.record(entry.notification, entry.reason, entry.id, entry.action);
        }
    }

    pub fn detach(&mut self, stack: &mut NotificationStack) {
        stack.on_leave = None;
    }

    /// Records one by hand.
    pub fn record(
        &mut self,
        notification: Notification,
        reason: CloseReason,
        id: i32,
        action: i32,
    ) {
        let mut entry = NotificationRecord {
            id,
            notification,
            reason,
            action,
            ..NotificationRecord::default()
        };
        // What the player closed or answered has been seen.
        entry.unread = !self.style.missed_only
            || reason == CloseReason::TimedOut
            || reason == CloseReason::Dismissed;
        self.records.insert(0, entry);
        self.serials.insert(0, self.next_serial);
        self.next_serial += 1;
        let limit = self.style.max_records.max(1) as usize;
        if self.records.len() > limit {
            self.records.truncate(limit);
            self.serials.truncate(limit);
        }
        self.event = -1;
        self.dirty = true;
    }

    pub fn records(&self) -> &[NotificationRecord] {
        &self.records // newest first
    }

    pub fn count(&self) -> i32 {
        self.records.len() as i32
    }

    pub fn unread(&self) -> i32 {
        let mut total: i32 = 0;
        for entry in &self.records {
            total += if entry.unread { 1 } else { 0 };
        }
        total
    }

    /// Everything moves to "Earlier": call it when the player has seen the list.
    pub fn mark_all_read(&mut self) {
        for entry in &mut self.records {
            self.dirty = self.dirty || entry.unread;
            entry.unread = false;
        }
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.records.clear();
        self.serials.clear();
        self.on_clear = false;
        self.event = -1;
        self.dirty = true;
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.sync();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether it has the screen's focus (an inactive list keeps a faint highlight).
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The centre was opened: the focus goes to the newest record and the
    /// rows arrive one after the other.
    pub fn enter(&mut self) {
        self.on_clear = false;
        self.event = -1;
        self.sync();
        if !self.list.items().is_empty() {
            self.list.set_focus(self.first_row(), true);
        }
        self.list.enter();
        self.empty.enter();
    }

    /// The focused record's index in records(), or -1 (the clear button, or
    /// an empty history).
    pub fn focus(&self) -> i32 {
        let items = self.list.items();
        if self.records.is_empty() || self.on_clear || items.is_empty() {
            return -1;
        }
        items[self.list.focus() as usize].tag
    }

    /// Event::moved and Event::refused from the list, Event::activated when a
    /// record's main action was chosen again (event_record()), Event::changed
    /// when "Clear all" emptied the history, Event::cancelled on back.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.event = -1;
        self.sync();
        let x = self.bounds.cx();
        if self.records.is_empty() {
            if !input.is_pressed(Action::Back) {
                return Event::None;
            }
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
        if self.on_clear {
            let button_x = self.bounds.x + self.bounds.w * 0.8;
            if input.nav == Direction::Down {
                self.on_clear = false;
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
            if input.nav != Direction::None {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    &mut self.refusal,
                    button_x,
                );
            }
            if input.is_pressed(Action::Confirm) {
                self.clear_press.trigger(1.0);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    button_x,
                    1.0,
                    1.0,
                );
                if self.style.base.sounds.rumble > 0.0 {
                    feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
                }
                self.clear();
                return Event::Changed;
            }
            if input.is_pressed(Action::Back) {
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
            return Event::None;
        }
        // Above the first row is the button, not the edge.
        if self.style.clear_button
            && input.nav == Direction::Up
            && self.list.focus() == self.first_row()
        {
            self.on_clear = true;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.bounds.x + self.bounds.w * 0.8,
                1.05,
                1.0,
            );
            return Event::Moved;
        }
        let event = self.list.handle(input, feedback);
        if event == Event::Activated {
            self.event = self.focus();
            let entry = self.event_record();
            if entry.is_none() {
                return Event::None;
            }
            if self.on_action.is_some() {
                (self.on_action.as_ref().unwrap())(entry.unwrap(), 0);
            }
        }
        event
    }

    /// The record the last Event::activated was about; `None` otherwise.
    /// Valid until the history changes.
    pub fn event_record(&self) -> Option<&NotificationRecord> {
        if self.event < 0 || self.event >= self.count() {
            return None;
        }
        Some(&self.records[self.event as usize])
    }

    pub fn update(&mut self, dt: f32) {
        for entry in &mut self.records {
            entry.age += dt;
        }
        self.sync();
        self.list.update(dt);
        self.empty.update(dt);
        self.clear_focus.target = if self.active && self.on_clear {
            1.0
        } else {
            0.0
        };
        self.clear_focus
            .update(dt, self.style.base.omega().max(18.0));
        self.clear_press.update(dt, 9.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        if self.records.is_empty() {
            // The slot is set on a copy: it must not outlive this call's theme.
            let mut nothing = self.empty.clone();
            let quiet = nothing.style.base.theme.text_muted;
            let round = theme.corner == Corner::Round && theme.radius >= 2.0;
            let theme = *theme;
            nothing.icon = Some(Rc::new(move |target: &Canvas<'_>, area: Rect| {
                let paint = Painter::new(target.list, target.fonts, &theme, 0);
                paint.fill(
                    area,
                    if round { area.w * 0.5 } else { 0.0 },
                    quiet.with_alpha(0.12),
                );
                draw_bell(target, area.inset(area.w * 0.24), quiet, 0.0, 0.0);
            }));
            nothing.draw(canvas);
            return;
        }
        if self.style.clear_button {
            let inside = Canvas {
                list,
                fonts: canvas.fonts,
                glass: 0,
                time: canvas.time,
            };
            let paint = Painter::new(list, canvas.fonts, theme, 0);
            let bar = self.strip();
            let muted = if self.style.on_panel {
                theme.text_muted
            } else {
                paint.page_text_muted()
            };
            let width = (paint.label_width(&self.style.clear_label, self.style.button_text)
                + 2.0 * self.style.button_padding)
                .min(bar.w * 0.6);
            let mut button = Rect::new(bar.x + bar.w - width, bar.y, width, bar.h);
            button.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
            let fresh = self.unread();
            let mut summary = self.style.read_label.clone();
            if fresh > 0 {
                let number = format!("{}", fresh);
                summary = format!("{}{}", number, self.style.unread_suffix);
            }
            paint.body(
                &fit_body(
                    &paint,
                    &summary,
                    self.style.meta_size + 2.0,
                    (button.x - bar.x - 16.0).max(40.0),
                ),
                bar.x + 2.0,
                bar.cy() + (self.style.meta_size + 2.0) * 0.35,
                self.style.meta_size + 2.0,
                muted,
                Align::Left,
            );
            let press = clamp01(self.clear_press.value);
            let look = Look {
                focus: clamp01(self.clear_focus.value),
                press,
                ..Look::default()
            };
            let scale = if self.style.base.reduced_motion {
                1.0
            } else {
                1.0 - 0.04 * press
            };
            list.push_transform(scale, button.cx(), button.cy(), 0.0, 0.0);
            let face = draw_button_face(
                &inside,
                theme,
                button,
                ButtonRole::Secondary,
                look,
                -1.0,
                !self.style.on_panel,
            );
            paint.label(
                &fit_label(
                    &paint,
                    &self.style.clear_label,
                    self.style.button_text,
                    button.w - 16.0,
                ),
                face.content.cx(),
                face.content.cy() + self.style.button_text * 0.35,
                self.style.button_text,
                face.ink,
                Align::Center,
            );
            list.pop_transform();
        }
        let content = |canvas: &Canvas<'_>, row: Rect, item: &ListItem, _: i32, focus: f32| {
            if item.tag >= 0 && item.tag < self.count() {
                self.draw_row(canvas, row, &self.records[item.tag as usize], focus);
            }
        };
        self.list.draw_with(canvas, Some(&content), None, None);
    }

    fn sync(&mut self) {
        let mut theme = self.style.base.theme;
        if self.style.on_panel {
            // The list writes its section titles in the page's text colours; on
            // a sheet those are the panel's.
            theme.page_text = theme.text;
            theme.page_text_muted = theme.text_muted;
        }

        self.list.style.base.theme = theme;
        self.list.style.base.sounds = self.style.base.sounds;
        self.list.style.base.reduced_motion = self.style.base.reduced_motion;
        self.list.style.highlight = self.style.highlight;
        self.list.style.padding = self.style.padding;
        self.list.style.header_size = self.style.header_size;
        self.list.style.entrance_step = self.style.entrance_step;
        if self.list.style.row_height != self.style.row_height
            || self.list.style.header_height != self.style.header_height
            || self.list.style.gap != self.style.gap
        {
            self.list.style.row_height = self.style.row_height;
            self.list.style.header_height = self.style.header_height;
            self.list.style.gap = self.style.gap;
            self.dirty = true;
        }
        // set_bounds() snaps the highlight and the scroll: only when it moved.
        let area = self.list_rect();
        let now = self.list.bounds();
        if now.x != area.x || now.y != area.y || now.w != area.w || now.h != area.h {
            self.list.set_bounds(area);
        }
        if self.dirty {
            self.rebuild();
        }
        self.list.set_active(self.active && !self.on_clear);

        self.empty.style.base.theme = self.style.base.theme;
        if !self.style.on_panel {
            // The empty state writes in the panel's colours; on the page those
            // are the page's.

            self.empty.style.base.theme.text = if self.style.base.theme.page_text.a > 0.0 {
                self.style.base.theme.page_text
            } else {
                self.style.base.theme.text
            };
            self.empty.style.base.theme.text_muted =
                if self.style.base.theme.page_text_muted.a > 0.0 {
                    self.style.base.theme.page_text_muted
                } else {
                    self.style.base.theme.text_muted
                };
        }
        self.empty.style.base.sounds = self.style.base.sounds;
        self.empty.style.base.reduced_motion = self.style.base.reduced_motion;
        self.empty.style.max_text_width =
            (self.bounds.w - 2.0 * self.empty.style.padding).max(80.0);
        self.empty.title = self.style.empty_title.clone();
        self.empty.body = self.style.empty_body.clone();
        self.empty.action.clear();
        self.empty.set_bounds(self.bounds);
    }

    fn rebuild(&mut self) {
        self.dirty = false;
        let mut kept: u32 = 0;
        let before = self.focus();
        if before >= 0 && before < self.serials.len() as i32 {
            kept = self.serials[before as usize];
        }
        let mut items: Vec<ListItem> = Vec::new();
        let mut target: i32 = -1;
        for group in 0_i32..2 {
            let unread = group == 0;
            let mut titled = false;
            for i in 0..self.records.len() {
                let entry = &self.records[i];
                if entry.unread != unread {
                    continue;
                }
                if !titled {
                    let header = ListItem {
                        title: (if unread {
                            &self.style.new_label
                        } else {
                            &self.style.earlier_label
                        })
                        .clone(),
                        header: true,
                        tag: -1,
                        ..ListItem::default()
                    };
                    items.push(header);
                    titled = true;
                }
                let mut item = ListItem {
                    title: entry.notification.title.clone(),
                    tag: i as i32,
                    ..ListItem::default()
                };
                // Nothing to choose again: confirm is refused softly.
                item.disabled = entry.notification.actions.is_empty();
                if kept != 0 && self.serials[i] == kept {
                    target = items.len() as i32;
                }
                items.push(item);
            }
        }
        self.list.set_items(items);
        if target >= 0 {
            self.list.set_focus(target, true);
        } else if !self.list.items().is_empty()
            && self.list.items()[self.list.focus() as usize].header
        {
            self.list.set_focus(self.first_row(), true);
        }
    }

    fn strip(&self) -> Rect {
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w,
            if self.style.clear_button {
                self.style.button_height
            } else {
                0.0
            },
        )
    }

    fn list_rect(&self) -> Rect {
        let top = if self.style.clear_button {
            self.style.button_height + STRIP_GAP
        } else {
            0.0
        };
        Rect::new(
            self.bounds.x,
            self.bounds.y + top,
            self.bounds.w,
            (self.bounds.h - top).max(0.0),
        )
    }

    fn first_row(&self) -> i32 {
        let items = self.list.items();
        for i in 0..items.len() {
            if !items[i].header {
                return i as i32;
            }
        }
        0
    }

    fn time_text(&self, entry: &NotificationRecord) -> String {
        if !self.style.relative_time {
            return entry.notification.time.clone();
        }
        let text;
        let seconds = entry.age as i32;
        if seconds < 60 {
            return "now".to_string();
        }
        if seconds < 3600 {
            text = format!("{} min", seconds / 60);
        } else if seconds < 86400 {
            text = format!("{} h", seconds / 3600);
        } else {
            text = format!("{} d", seconds / 86400);
        }
        text
    }

    fn draw_row(&self, canvas: &Canvas<'_>, row: Rect, entry: &NotificationRecord, focus: f32) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let inside = Canvas {
            list,
            fonts: canvas.fonts,
            glass: 0,
            time: canvas.time,
        };
        let paint = Painter::new(list, canvas.fonts, theme, 0);
        let note = &entry.notification;
        let resting = if self.style.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let muted = if self.style.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let ink =
            Highlight::text_color_resting(&self.style.base, self.style.highlight, focus, resting);
        let quiet = mix(muted, ink, focus * 0.5);
        let mut left = row.x + self.style.padding;
        let right = row.x + row.w - self.style.padding;
        if self.style.unread_dot && entry.unread {
            list.circle(
                row.x + self.style.padding * 0.45,
                row.cy(),
                4.0,
                Color::new(theme.primary.r, theme.primary.g, theme.primary.b, 1.0),
            );
        }
        let has_icon = note.icon.is_some() || note.kind != StatusKind::None;
        if has_icon && self.style.icon_size > 0.0 {
            let box_ = Rect::new(
                left,
                row.cy() - self.style.icon_size * 0.5,
                self.style.icon_size,
                self.style.icon_size,
            );
            if note.icon.is_some() {
                (note.icon.as_ref().unwrap())(&inside, box_);
            } else {
                draw_status_icon(&inside, theme, note.kind, box_.cx(), box_.cy(), box_.w);
            }
            left += self.style.icon_size + ICON_GAP;
        }
        let second = if note.body.is_empty() {
            &note.source
        } else {
            &note.body
        };
        // Two lines: the far column keeps them even when the row has one.
        let block = self.style.title_size + self.style.body_size * 1.3;
        let upper = row.cy() - block * 0.5 + self.style.title_size * 0.84;
        let under = upper + self.style.body_size * 1.36;
        let first = if second.is_empty() {
            row.cy() + self.style.title_size * 0.35
        } else {
            upper
        };
        // The far column: when, and what can still be done about it.
        let when = self.time_text(entry);
        let mut title_right = right;
        if !when.is_empty() {
            title_right -= paint.body(
                &when,
                right,
                upper,
                self.style.meta_size,
                quiet,
                Align::Right,
            ) + 14.0;
        }
        let mut body_right = right;
        if self.style.action_hints && !note.actions.is_empty() {
            let size = self.style.meta_size;
            let room = ((right - left) * 0.45).max(40.0);
            let label = fit_label(&paint, &note.actions[0], size, room - 22.0);
            let w = paint.label_width(&label, size) + 22.0;
            let h = size * 1.7;
            let pill = Rect::new(right - w, under - size * 0.36 - h * 0.5, w, h);
            let radius = if theme.pill_chips {
                h * 0.5
            } else {
                theme.radius.min(h * 0.5)
            };
            let solid = Color::new(theme.primary.r, theme.primary.g, theme.primary.b, 1.0);
            // An outline at rest; under the focus it fills: "confirm does this".
            paint.fill(pill, radius, solid.with_alpha(focus));
            paint.stroke(
                pill,
                radius,
                theme.border.clamp(1.5, 3.0),
                mix(quiet, solid, focus),
            );
            paint.label(
                &label,
                pill.cx(),
                pill.cy() + size * 0.35,
                size,
                mix(quiet, Painter::on(solid), focus),
                Align::Center,
            );
            body_right = pill.x - 14.0;
            if second.is_empty() {
                title_right = title_right.min(body_right);
            }
        }
        paint.label(
            &fit_label(
                &paint,
                &note.title,
                self.style.title_size,
                (title_right - left).max(40.0),
            ),
            left,
            first,
            self.style.title_size,
            ink,
            Align::Left,
        );
        if !second.is_empty() {
            paint.body(
                &fit_body(
                    &paint,
                    second,
                    self.style.body_size,
                    (body_right - left).max(40.0),
                ),
                left,
                under,
                self.style.body_size,
                quiet,
                Align::Left,
            );
        }
    }
}

/// between the summary line and the list
const STRIP_GAP: f32 = 10.0;
/// between a row's icon and its text
const ICON_GAP: f32 = 14.0;
