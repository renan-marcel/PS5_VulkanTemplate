// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: CheckGroup and RadioGroup, a labelled set of choices.
//!
//! A set of check boxes (any number on) or radio buttons (one on) as one
//! component: one title, one focus that glides between the items, values that
//! ease, and edges that refuse or hand the focus back to the screen. Both
//! share their layout, navigation and drawing (ChoiceGroup); they differ in
//! what confirm does.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, lerp};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::{Look, Painter};
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct ChoiceItem {
    pub label: String,
    /// a second, quieter line
    pub description: String,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl ChoiceItem {
    pub fn new(text: String, second_line: String, is_disabled: bool) -> Self {
        Self {
            label: text,
            description: second_line,
            disabled: is_disabled,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChoiceLayout {
    /// one item per row
    #[default]
    Vertical,
    /// all items in one row, in equal cells
    Horizontal,
    /// style.columns equal cells per row
    Grid,
}

impl ChoiceLayout {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Vertical, Self::Horizontal, Self::Grid];
}

#[derive(Clone)]
pub struct ChoiceGroupStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub layout: ChoiceLayout,
    /// ChoiceLayout::grid
    pub columns: i32,
    /// an item without a description
    pub row_height: f32,
    /// items when any of them has a description
    pub described_height: f32,
    /// between rows
    pub gap: f32,
    /// between cells of a row
    pub column_gap: f32,
    /// inside an item, left and right
    pub padding: f32,
    /// the check box or radio button
    pub box_size: f32,
    /// between it and the label
    pub box_gap: f32,
    pub title_size: f32,
    /// between the title and the first row
    pub title_gap: f32,
    pub label_size: f32,
    pub description_size: f32,
    /// the gliding focus
    pub highlight: HighlightStyle,
    /// how much of it stays when the group lost the focus
    pub idle_highlight: f32,
    /// drawn straight on the page, not on a panel
    pub on_page: bool,
    /// past the last item comes the first (along the layout)
    pub wrap: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    /// the change cue is higher for on than for off
    pub pitch_by_state: bool,
    /// CheckGroup: a first row that checks or clears everything, with a third
    /// state (a dash) while only some items are on.
    pub select_all: bool,
    pub select_all_label: String,
    /// RadioGroup: moving the focus selects, as desktop radio buttons do.
    pub select_on_move: bool,
    /// RadioGroup: confirm on the selected item clears the selection.
    pub allow_none: bool,
}

impl Default for ChoiceGroupStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            layout: ChoiceLayout::Vertical,
            columns: 2,
            row_height: 48.0,
            described_height: 70.0,
            gap: 4.0,
            column_gap: 10.0,
            padding: 12.0,
            box_size: 28.0,
            box_gap: 14.0,
            title_size: 20.0,
            title_gap: 10.0,
            label_size: 24.0,
            description_size: 19.0,
            highlight: HighlightStyle::default(),
            idle_highlight: 0.0,
            on_page: false,
            wrap: false,
            exits: EdgeExits::default(),
            pitch_by_state: true,
            select_all: false,
            select_all_label: "Select all".to_string(),
            select_on_move: false,
            allow_none: false,
        }
    }
}

/// What CheckGroup and RadioGroup share. Use one of those two.
#[derive(Clone)]
pub struct ChoiceGroup {
    pub style: ChoiceGroupStyle,
    items: Vec<ChoiceItem>,
    /// the values
    on: Vec<u8>,
    /// ... as drawn, 0..1
    shown: Vec<Spring>,
    title: String,
    bounds: Rect,
    focus: i32,
    changed: i32,
    /// the column the focus came to the header from
    return_column: i32,
    radio: bool,
    active: bool,
    /// the highlight has been snapped to the focus once
    placed: bool,
    exit: Direction,
    highlight: Highlight,
    active_amount: Spring,
    /// "select all": every item is on
    all: Spring,
    /// ... or only some are
    some: Spring,
    press: Pulse,
}

impl ChoiceGroup {
    pub fn new(radio: bool) -> Self {
        Self {
            style: ChoiceGroupStyle::default(),
            items: Vec::new(),
            on: Vec::new(),
            shown: Vec::new(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 420.0, 200.0),
            focus: 0,
            changed: 0,
            return_column: 0,
            radio,
            active: false,
            placed: false,
            exit: Direction::None,
            highlight: Highlight::default(),
            active_amount: Spring::default(),
            all: Spring::default(),
            some: Spring::default(),
            press: Pulse::default(),
        }
    }

    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub fn set_items(&mut self, items: Vec<ChoiceItem>) {
        self.items = items;
        self.on = vec![0; self.items.len()];
        self.shown = vec![Spring::default(); self.items.len()];
        let count = self.items.len() as i32;
        self.focus = self
            .focus
            .max(if self.has_header() { -1 } else { 0 })
            .min((count - 1).max(0));
        self.placed = false;
    }

    pub fn items(&self) -> &[ChoiceItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut ChoiceItem {
        &mut self.items[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The height the title and the rows need at the bounds' width.
    pub fn preferred_height(&self) -> f32 {
        let mut height = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        if self.has_header() {
            height += self.style.row_height + self.style.gap;
        }
        let count = self.items.len() as i32;
        if count == 0 {
            return height;
        }
        let rows = (count + self.columns() - 1) / self.columns();
        height + rows as f32 * self.cell_height() + (rows - 1) as f32 * self.style.gap
    }

    /// Where an item is on screen. -1 is the "select all" row.
    pub fn item_rect(&self, index: i32) -> Rect {
        let local = self.local_rect(index);
        Rect::new(
            self.bounds.x + local.x,
            self.bounds.y + local.y,
            local.w,
            local.h,
        )
    }

    /// The focused item; -1 is the "select all" row.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        let count = self.items.len() as i32;
        self.focus = index
            .max(if self.has_header() { -1 } else { 0 })
            .min((count - 1).max(0));
        if snap {
            self.placed = false;
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The edge the last handle() left through (style.exits), or none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// The item the last `changed` event was about; -1 for "select all".
    pub fn changed_index(&self) -> i32 {
        self.changed
    }

    pub fn update(&mut self, dt: f32) {
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        if self.items.is_empty() {
            return;
        }
        // The highlight lives in the group's own space, so moving the group (or
        // restyling it) never makes it lag behind.
        let target = self.local_rect(self.focus);
        self.highlight.target(target);
        if !self.placed {
            self.highlight.snap(target);
        }
        self.highlight.update(dt, &self.style.base);
        let omega = self.style.base.omega().max(14.0) * 1.3;
        let mut enabled: i32 = 0;
        let mut enabled_on: i32 = 0;
        for i in 0..self.items.len() {
            self.shown[i].target = if self.on[i] != 0 { 1.0 } else { 0.0 };
            if !self.placed {
                let to = self.shown[i].target;
                self.shown[i].snap(to);
            }
            self.shown[i].update(dt, omega);
            if !self.items[i].disabled {
                enabled += 1;
                enabled_on += if self.on[i] != 0 { 1 } else { 0 };
            }
        }
        self.all.target = if enabled > 0 && enabled_on == enabled {
            1.0
        } else {
            0.0
        };
        self.some.target = if enabled_on > 0 && enabled_on < enabled {
            1.0
        } else {
            0.0
        };
        if !self.placed {
            self.all.snap(self.all.target);
            self.some.snap(self.some.target);
        }
        self.all.update(dt, omega);
        self.some.update(dt, omega);
        self.placed = true;
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let resting = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        if !self.title.is_empty() {
            paint.label(
                &fit_label(&paint, &self.title, self.style.title_size, self.bounds.w),
                self.bounds.x,
                self.bounds.y + self.style.title_size * 0.82,
                self.style.title_size,
                quiet,
                Align::Left,
            );
        }
        if self.items.is_empty() {
            return;
        }
        let active = self.active_amount.value;
        {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value; // a press pushes it in for a moment
            list.push_transform(1.0, 0.0, 0.0, self.bounds.x, self.bounds.y);
            self.highlight.draw(
                canvas,
                &self.style.base,
                look,
                lerp(self.style.idle_highlight, 1.0, active),
            );
            list.pop_transform();
        }
        let row =
            |index: i32, label: &str, description: &str, value: f32, dash: f32, disabled: bool| {
                let local = self.local_rect(index);
                let cell = Rect::new(
                    self.bounds.x + local.x,
                    self.bounds.y + local.y,
                    local.w,
                    local.h,
                );
                let focus = self.highlight.coverage(local) * active;
                if disabled {
                    list.push_opacity(0.42);
                }
                let size = self.style.box_size;
                let box_ = Rect::new(
                    cell.x + self.style.padding,
                    cell.cy() - size * 0.5,
                    size,
                    size,
                );
                let pressed = index == self.focus
                    && self.press.value > 0.01
                    && !self.style.base.reduced_motion;
                if pressed {
                    list.push_transform(
                        1.0 - 0.12 * self.press.value,
                        box_.cx(),
                        box_.cy(),
                        0.0,
                        0.0,
                    );
                }
                if self.radio {
                    paint.radio(box_, value, Look::default());
                } else {
                    paint.checkbox(box_, value, Look::default());
                }
                if dash > 0.01 {
                    // "Some, not all": a dash that grows from the middle of the box.
                    let half = size * 0.24 * dash;
                    list.line(
                        box_.cx() - half,
                        box_.cy(),
                        box_.cx() + half,
                        box_.cy(),
                        (size * 0.11).max(3.0),
                        (if stroke_only(theme.style) {
                            theme.accent
                        } else {
                            theme.text
                        })
                        .with_alpha(dash),
                    );
                }
                if pressed {
                    list.pop_transform();
                }
                let ink = Highlight::text_color_resting(
                    &self.style.base,
                    self.style.highlight,
                    focus,
                    resting,
                );
                let left = box_.x + size + self.style.box_gap;
                let room = (cell.x + cell.w - self.style.padding - left).max(30.0);
                if description.is_empty() {
                    paint.label(
                        &fit_label(&paint, label, self.style.label_size, room),
                        left,
                        cell.cy() + self.style.label_size * 0.35,
                        self.style.label_size,
                        ink,
                        Align::Left,
                    );
                } else {
                    let block = self.style.label_size + self.style.description_size * 1.25;
                    let first = cell.cy() - block * 0.5 + self.style.label_size * 0.84;
                    paint.label(
                        &fit_label(&paint, label, self.style.label_size, room),
                        left,
                        first,
                        self.style.label_size,
                        ink,
                        Align::Left,
                    );
                    paint.body(
                        &fit_body(&paint, description, self.style.description_size, room),
                        left,
                        first + self.style.description_size * 1.3,
                        self.style.description_size,
                        mix(quiet, ink, focus * 0.6),
                        Align::Left,
                    );
                }
                if disabled {
                    list.pop_opacity();
                }
            };
        if self.has_header() {
            row(
                -1,
                &self.style.select_all_label,
                "",
                self.all.value,
                self.some.value * (1.0 - self.all.value),
                false,
            );
        }
        for i in 0..self.items.len() {
            row(
                i as i32,
                &self.items[i].label,
                &self.items[i].description,
                self.shown[i].value,
                0.0,
                self.items[i].disabled,
            );
        }
    }

    fn has_header(&self) -> bool {
        !self.radio && self.style.select_all && !self.items.is_empty()
    }

    fn columns(&self) -> i32 {
        let count = self.items.len() as i32;
        if count == 0 || self.style.layout == ChoiceLayout::Vertical {
            return 1;
        }
        if self.style.layout == ChoiceLayout::Horizontal {
            return count;
        }
        self.style.columns.max(1).min(count)
    }

    fn cell_height(&self) -> f32 {
        let described = self
            .items
            .iter()
            .any(|item: &ChoiceItem| -> bool { !item.description.is_empty() });
        if described {
            self.style.described_height
        } else {
            self.style.row_height
        }
    }

    fn local_rect(&self, index: i32) -> Rect {
        let mut top = if self.title.is_empty() {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        };
        if index < 0 {
            return Rect::new(0.0, top, self.bounds.w, self.style.row_height);
        }
        if self.has_header() {
            top += self.style.row_height + self.style.gap;
        }
        let cols = self.columns();
        let cell = (self.bounds.w - (cols - 1) as f32 * self.style.column_gap) / cols as f32;
        let height = self.cell_height();
        Rect::new(
            (index % cols) as f32 * (cell + self.style.column_gap),
            top + (index / cols) as f32 * (height + self.style.gap),
            cell,
            height,
        )
    }

    /// Handles a direction. Returns false when the input is not a direction.
    fn navigate(
        &mut self,
        input: &InputFrame,
        feedback: &mut Feedback,
        quiet_move: bool,
        event: &mut Event,
    ) -> bool {
        self.exit = Direction::None;
        if input.nav == Direction::None {
            return false;
        }
        let d = input.nav;
        let count = self.items.len() as i32;
        if count == 0 {
            if self.style.exits.allows(d) {
                self.exit = d;
            }
            *event = Event::None;
            return true;
        }
        let cols = self.columns();
        let last_row = (count - 1) / cols;
        let mut next = EDGE;
        if self.focus < 0 {
            if d == Direction::Down {
                next = self.return_column.min(count - 1);
            }
        } else {
            let col = self.focus % cols;
            let row = self.focus / cols;
            if d == Direction::Left && col > 0 {
                next = self.focus - 1;
            } else if d == Direction::Right && col < cols - 1 && self.focus + 1 < count {
                next = self.focus + 1;
            } else if d == Direction::Up && row > 0 {
                next = self.focus - cols;
            } else if d == Direction::Up && self.has_header() {
                next = -1;
            } else if d == Direction::Down && self.focus + cols < count {
                next = self.focus + cols;
            } else if d == Direction::Down && row < last_row {
                next = count - 1;
            } // a short last row: its last item is the nearest
        }
        if next == EDGE && self.style.wrap && !input.nav_repeat {
            if self.style.layout == ChoiceLayout::Horizontal {
                if d == Direction::Right {
                    next = 0;
                } else if d == Direction::Left {
                    next = count - 1;
                }
            } else {
                let col = if self.focus < 0 {
                    self.return_column.min(cols - 1)
                } else {
                    self.focus % cols
                };
                if d == Direction::Down {
                    next = if self.has_header() { -1 } else { col };
                } else if d == Direction::Up {
                    next = last_row * cols + col;
                    while next >= count {
                        next -= cols;
                    }
                }
            }
            if next == self.focus {
                next = EDGE;
            }
        }
        if next == EDGE {
            if self.style.exits.allows(d) {
                self.exit = d;
                *event = Event::None;
            } else {
                let at = self.item_x(self.focus);
                *event = refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    at,
                );
            }
            return true;
        }
        if next < 0 && self.focus >= 0 {
            self.return_column = self.focus % cols;
        }
        self.focus = next;
        if !quiet_move {
            let along = if count > 1 {
                self.focus.max(0) as f32 / (count - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.item_x(self.focus),
                lerp(1.05, 0.95, along),
                1.0,
            );
        }
        *event = Event::Moved;
        true
    }

    fn press_back(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !input.is_pressed(Action::Back) {
            return Event::None;
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.cancel,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        Event::Cancelled
    }

    fn item_x(&self, index: i32) -> f32 {
        if self.items.is_empty() {
            self.bounds.cx()
        } else {
            self.item_rect(index).cx()
        }
    }
}

/// Check boxes: any number of items on.
///
///   ui::CheckGroup notify;
///   notify.style.theme = theme;
///   notify.style.select_all = true;
///   notify.set_title("Notify me about");
///   notify.set_items({{"Friends online"}, {"Invitations"}, {"Updates", "About once a month"}});
///   notify.set_checked(0, true);
///   notify.set_bounds({96, 300, 480, notify.preferred_height()});
///   ...
///   notify.set_active(focused);
///   if (focused && notify.handle(input, feedback) == ui::Event::changed)
///       store(notify.changed_index(), notify.checked(notify.changed_index()));
#[derive(Clone)]
pub struct CheckGroup {
    /// What it shares with others.
    pub base: ChoiceGroup,
}

impl Default for CheckGroup {
    fn default() -> Self {
        Self {
            base: ChoiceGroup::new(false),
        }
    }
}

impl CheckGroup {
    /// Silent; the box eases to the new value.
    pub fn set_checked(&mut self, index: i32, checked: bool) {
        if index < 0 || index >= self.base.items.len() as i32 {
            return;
        }
        self.base.on[index as usize] = (if checked { 1 } else { 0 }) as u8;
    }

    pub fn checked(&self, index: i32) -> bool {
        self.base.on[index as usize] != 0
    }

    pub fn checked_count(&self) -> i32 {
        self.base.on.iter().filter(|&&v| v != 0).count() as i32
    }

    /// Every item that is not disabled, silently.
    pub fn set_all(&mut self, checked: bool) {
        for i in 0..self.base.items.len() {
            if !self.base.items[i].disabled {
                self.base.on[i] = (if checked { 1 } else { 0 }) as u8;
            }
        }
    }

    /// Directions move (moved / refused, or none with exit() set); confirm
    /// flips the focused item (changed); back is cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let mut event = Event::None;
        if self.base.navigate(input, feedback, false, &mut event) {
            return event;
        }
        if input.is_pressed(Action::Confirm) && !self.base.items.is_empty() {
            let x = self.base.item_x(self.base.focus);
            let now_on;
            if self.base.focus < 0 {
                // Everything on becomes everything off; anything less becomes all.
                let mut enabled: i32 = 0;
                let mut enabled_on: i32 = 0;
                for i in 0..self.base.items.len() {
                    if self.base.items[i].disabled {
                        continue;
                    }
                    enabled += 1;
                    enabled_on += if self.base.on[i] != 0 { 1 } else { 0 };
                }
                if enabled == 0 {
                    return refuse(
                        feedback,
                        &self.base.style.base,
                        input,
                        self.base.highlight.refusal(),
                        x,
                    );
                }
                now_on = enabled_on < enabled;
                self.set_all(now_on);
            } else {
                if self.base.items[self.base.focus as usize].disabled {
                    return refuse(
                        feedback,
                        &self.base.style.base,
                        input,
                        self.base.highlight.refusal(),
                        x,
                    );
                }
                let value = &mut self.base.on[self.base.focus as usize];
                *value = (if *value != 0 { 0 } else { 1 }) as u8;
                now_on = *value != 0;
            }
            self.base.changed = self.base.focus;
            self.base.press.trigger(1.0);
            play_cue(
                feedback,
                &self.base.style.base,
                self.base.style.base.sounds.change,
                x,
                if self.base.style.pitch_by_state {
                    if now_on { 1.06 } else { 0.94 }
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Changed;
        }
        self.base.press_back(input, feedback)
    }
}

/// Radio buttons: one item on.
///
///   ui::RadioGroup mode;
///   mode.style.layout = ui::ChoiceLayout::horizontal;
///   mode.set_items({{"Solo"}, {"Co-op"}, {"Versus"}});
///   mode.set_selected(1);
#[derive(Clone)]
pub struct RadioGroup {
    /// What it shares with others.
    pub base: ChoiceGroup,
}

impl Default for RadioGroup {
    fn default() -> Self {
        Self {
            base: ChoiceGroup::new(true),
        }
    }
}

impl RadioGroup {
    /// Silent; -1 selects nothing.
    pub fn set_selected(&mut self, index: i32) {
        self.base.on.fill(0);
        if index >= 0 && index < self.base.on.len() as i32 {
            self.base.on[index as usize] = 1;
        }
    }

    pub fn selected(&self) -> i32 {
        for i in 0..self.base.on.len() {
            if self.base.on[i] != 0 {
                return i as i32;
            }
        }
        -1
    }

    /// Directions move; confirm selects the focused item (changed, or none
    /// when it already is); back is cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let mut event = Event::None;
        if self
            .base
            .navigate(input, feedback, self.base.style.select_on_move, &mut event)
        {
            if event != Event::Moved || !self.base.style.select_on_move {
                return event;
            }
            // The move was silent: either the selection follows it and speaks,
            // or (a disabled item, the selected one) the move cue plays after all.
            if !self.base.items[self.base.focus as usize].disabled
                && self.selected() != self.base.focus
            {
                return self.select(self.base.focus, input, feedback);
            }
            play_cue(
                feedback,
                &self.base.style.base,
                self.base.style.base.sounds.move_,
                self.base.item_x(self.base.focus),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) && !self.base.items.is_empty() {
            if self.selected() != self.base.focus {
                return self.select(self.base.focus, input, feedback);
            }
            if self.base.style.allow_none {
                return self.select(-1, input, feedback);
            }
            if !self.base.style.base.reduced_motion {
                self.base.press.trigger(0.6);
            }
            return Event::None;
        }
        self.base.press_back(input, feedback)
    }

    fn select(&mut self, index: i32, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.base.item_x(self.base.focus);
        if self.base.items[self.base.focus as usize].disabled {
            return refuse(
                feedback,
                &self.base.style.base,
                input,
                self.base.highlight.refusal(),
                x,
            );
        }
        self.set_selected(index);
        self.base.changed = self.base.focus;
        self.base.press.trigger(1.0);
        play_cue(
            feedback,
            &self.base.style.base,
            self.base.style.base.sounds.change,
            x,
            if self.base.style.pitch_by_state {
                if index >= 0 { 1.06 } else { 0.94 }
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }
}

/// "there is nothing in that direction"
const EDGE: i32 = -2;
fn stroke_only(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Outline || style == SurfaceStyle::Glow
}
