// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Select, a field that opens a list of options.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightStyle, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::components::list::{ListItem, ListView};
use crate::ui::components::overlay::draw_overlay_panel;
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct SelectOption {
    pub label: String,
    /// a second line in the list
    pub description: String,
    /// a leading dot, when alpha > 0
    pub swatch: Color,
    /// focusable in the list, refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl Default for SelectOption {
    fn default() -> Self {
        Self::new(String::new(), String::new())
    }
}

impl SelectOption {
    pub fn new(text: String, second_line: String) -> Self {
        Self {
            label: text,
            description: second_line,
            swatch: Color::new(0.0, 0.0, 0.0, 0.0),
            disabled: false,
            tag: 0,
        }
    }
}

/// Where the field's label goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SelectLabel {
    /// a line over the field
    #[default]
    Above,
    /// at the field's left, the value at its right
    Inside,
    None,
}

impl SelectLabel {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Above, Self::Inside, Self::None];
}

#[derive(Clone, Copy)]
pub struct SelectStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub label: SelectLabel,
    pub field_height: f32,
    /// inside the field, left and right
    pub padding: f32,
    /// the label (SelectLabel::above)
    pub label_size: f32,
    /// between that label and the field
    pub label_gap: f32,
    /// the value, and an inside label
    pub value_size: f32,
    /// half the chevron's width
    pub chevron_size: f32,
    /// its stroke
    pub chevron_width: f32,
    /// the theme's ring around the field when focused
    pub focus_ring: bool,
    /// the label above sits on the page, not on a panel
    pub on_page: bool,
    /// left / right change the value without opening the list
    pub step_closed: bool,
    /// rows shown at once; more scroll
    pub max_rows: i32,
    /// a row without a description
    pub row_height: f32,
    /// rows when any option has a description
    pub described_height: f32,
    /// between rows
    pub row_gap: f32,
    /// inside a row, left and right
    pub row_padding: f32,
    /// the option's text
    pub option_size: f32,
    /// its second line
    pub description_size: f32,
    /// room reserved for the `leading` slot
    pub leading_width: f32,
    /// between the panel and the rows
    pub popover_padding: f32,
    /// between the field and the panel
    pub popover_gap: f32,
    /// 0: as wide as the field
    pub popover_width: f32,
    /// the list's gliding highlight
    pub highlight: HighlightStyle,
    /// a check mark on the current option
    pub check: bool,
    /// glass themes blur what is behind the panel
    pub frosted: bool,
    /// glass themes: page colour under the panel, this opaque
    pub backing: f32,
    /// scales the shadow the panel floats on; 0 for none
    pub elevation: f32,
    /// darkens everything behind the list by this much (0..1)
    pub scrim: f32,
    /// past the last option comes the first
    pub wrap: bool,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
}

impl Default for SelectStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            label: SelectLabel::Above,
            field_height: 60.0,
            padding: 20.0,
            label_size: 20.0,
            label_gap: 10.0,
            value_size: 24.0,
            chevron_size: 8.0,
            chevron_width: 3.0,
            focus_ring: true,
            on_page: false,
            step_closed: false,
            max_rows: 6,
            row_height: 54.0,
            described_height: 70.0,
            row_gap: 2.0,
            row_padding: 16.0,
            option_size: 24.0,
            description_size: 19.0,
            leading_width: 0.0,
            popover_padding: 10.0,
            popover_gap: 8.0,
            popover_width: 0.0,
            highlight: HighlightStyle::default(),
            check: true,
            frosted: true,
            backing: 0.8,
            elevation: 1.0,
            scrim: 0.0,
            wrap: false,
            entrance_step: 0.012,
        }
    }
}

#[derive(Clone, Copy)]
pub struct SelectPlacement {
    pub panel: Rect,
    pub above: bool,
    pub rows: i32,
}

impl SelectPlacement {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        panel: Rect::DEFAULT,
        above: false,
        rows: 1,
    };
}

impl Default for SelectPlacement {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The dropdown for long lists: a field that shows the current value and, on
/// confirm, opens a scrolling list anchored to it. The list flips above the
/// field when there is no room below, starts on the current option and marks
/// it with a check. Confirm picks, back closes without a change.
///
///   ui::Select region;
///   region.style.theme = theme;
///   region.set_label("Region");
///   region.set_options({{"Northern Isles"}, {"Amber Coast", "Warm, crowded servers"}});
///   region.set_index(0);
///   region.set_bounds({96, 300, 480, region.preferred_height()});
///   ...
///   region.set_active(focused);
///   if (focused || region.is_open())
///       if (region.handle(input, feedback) == ui::Event::changed) apply(region.index());
///   region.update(dt);
///   region.draw(canvas);            // the field, with the rest of the screen
///   region.draw_popover(overlay);   // the list, last (a modal layer)
///
/// While is_open() the list is modal: forward every input to handle().
#[derive(Clone)]
pub struct Select {
    pub style: SelectStyle,
    /// draws at the start of every row of the list
    pub leading: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &SelectOption, i32, f32)>>,
    options: Vec<SelectOption>,
    label: String,
    placeholder: String,
    bounds: Rect,
    limits: Rect,
    index: i32,
    /// an option has a second line
    described: bool,
    active: bool,
    open: bool,
    /// the row size and gap the list was last laid out with
    laid_row: f32,
    laid_gap: f32,
    list: ListView,
    focus: Spring,
    /// 0 closed .. 1 open
    amount: Bounce,
    refusal: Pulse,
}

impl Default for Select {
    fn default() -> Self {
        Self {
            style: SelectStyle::default(),
            leading: None,
            options: Vec::new(),
            label: String::new(),
            placeholder: "Choose".to_string(),
            bounds: Rect::new(0.0, 0.0, 420.0, 90.0),
            limits: Rect::new(48.0, 48.0, VIRTUAL_WIDTH - 96.0, VIRTUAL_HEIGHT - 96.0),
            index: -1,
            described: false,
            active: false,
            open: false,
            laid_row: 0.0,
            laid_gap: 0.0,
            list: ListView::default(),
            focus: Spring::default(),
            amount: Bounce::default(),
            refusal: Pulse::default(),
        }
    }
}

impl Select {
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    /// Shown while nothing is selected (index -1).
    pub fn set_placeholder(&mut self, placeholder: String) {
        self.placeholder = placeholder;
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>) {
        self.options = options;
        self.described = self
            .options
            .iter()
            .any(|option: &SelectOption| -> bool { !option.description.is_empty() });
        let count = self.options.len() as i32;
        self.index = self.index.max(-1).min(count - 1);
        let mut items = Vec::with_capacity(self.options.len());
        for option in &self.options {
            let item = ListItem {
                title: option.label.clone(),
                subtitle: option.description.clone(),
                swatch: option.swatch,
                disabled: option.disabled,
                tag: option.tag,
                ..ListItem::default()
            };
            items.push(item);
        }
        self.sync();
        self.list.set_items(items);
        self.laid_row = self.row_size();
        self.laid_gap = self.style.row_gap;
    }

    pub fn options(&self) -> &[SelectOption] {
        &self.options
    }

    /// Silent; -1 selects nothing.
    pub fn set_index(&mut self, index: i32) {
        self.index = index.max(-1).min(self.options.len() as i32 - 1);
    }

    pub fn index(&self) -> i32 {
        self.index
    }

    /// The selected option's label; empty when nothing is selected.
    pub fn value(&self) -> &str {
        if self.index < 0 {
            ""
        } else {
            &self.options[self.index as usize].label
        }
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The part of the screen the list may cover (it flips and shortens to fit).
    pub fn set_limits(&mut self, limits: Rect) {
        self.limits = limits;
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Label line and field together.
    pub fn preferred_height(&self) -> f32 {
        let above = self.style.label == SelectLabel::Above && !self.label.is_empty();
        self.style.field_height
            + (if above {
                self.style.label_size + self.style.label_gap
            } else {
                0.0
            })
    }

    pub fn field_rect(&self) -> Rect {
        let above = self.style.label == SelectLabel::Above && !self.label.is_empty();
        let top = if above {
            self.style.label_size + self.style.label_gap
        } else {
            0.0
        };
        Rect::new(
            self.bounds.x,
            self.bounds.y + top,
            self.bounds.w,
            self.style.field_height,
        )
    }

    /// Where the list is (or would be), and whether it opens above the field.
    pub fn popover_rect(&self) -> Rect {
        self.place().panel
    }

    pub fn opens_above(&self) -> bool {
        self.place().above
    }

    /// Opens the list with the open cue, focused on the current option.
    pub fn open(&mut self, feedback: &mut Feedback) {
        if self.options.is_empty() {
            return;
        }
        self.open = true;
        self.sync();
        self.list.set_focus(self.index.max(0), true);
        self.list.set_active(true);
        self.list.enter();
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.field_rect().cx(),
            1.0,
            1.0,
        );
    }

    /// Closes it with the close cue and no change.
    pub fn close(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.open = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.field_rect().cx(),
            1.0,
            1.0,
        );
    }

    /// Closes it without a sound (the screen is leaving).
    pub fn dismiss(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Still drawn: the list fades out after it closed.
    pub fn visible(&self) -> bool {
        self.open || self.amount.value > 0.01
    }

    /// The option under the list's highlight.
    pub fn focus(&self) -> i32 {
        self.list.focus()
    }

    /// Closed: confirm opens (activated). Open: up / down move, confirm picks
    /// (changed, or cancelled when it is the current option), back closes
    /// (cancelled).
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.field_rect().cx();
        if !self.open {
            if input.is_pressed(Action::Confirm) {
                if self.options.is_empty() {
                    return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
                }
                self.open(feedback);
                return Event::Activated;
            }
            if self.style.step_closed
                && (input.nav == Direction::Left || input.nav == Direction::Right)
            {
                return self.step(
                    if input.nav == Direction::Right { 1 } else { -1 },
                    input,
                    feedback,
                );
            }
            return Event::None;
        }
        let event = self.list.handle(input, feedback);
        if event == Event::Activated {
            let picked = self.list.focus();
            if picked == self.index {
                self.close(feedback);
                return Event::Cancelled;
            }
            self.index = picked;
            self.open = false;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
            }
            return Event::Changed;
        }
        if event == Event::Cancelled {
            self.close(feedback);
            return Event::Cancelled;
        }
        event
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.focus.target = if self.active || self.open { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        // Opening springs a little past its size; closing is quicker and plain.
        self.amount.target = if self.open { 1.0 } else { 0.0 };
        let omega = self.style.base.omega().max(14.0);
        if self.open {
            self.amount.update(
                dt,
                omega,
                if self.style.base.reduced_motion {
                    1.0
                } else {
                    self.style.base.damping().clamp(0.7, 0.9)
                },
            );
        } else {
            self.amount.update(dt, omega * 1.5, 1.0);
        }
        self.refusal.update(dt, 9.0);
        self.list.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let focus = self.focus.value;
        let above = self.style.label == SelectLabel::Above && !self.label.is_empty();
        if above {
            paint.label(
                &fit_label(&paint, &self.label, self.style.label_size, self.bounds.w),
                self.bounds.x,
                self.bounds.y + self.style.label_size * 0.82,
                self.style.label_size,
                if self.style.on_page {
                    paint.page_text_muted()
                } else {
                    theme.text_muted
                },
                Align::Left,
            );
        }
        let shift = if self.style.base.reduced_motion {
            0.0
        } else {
            shake(self.refusal.value, canvas.time, 8.0, 9.0)
        };
        let mut box_ = self.field_rect();
        box_.x += shift;
        let radius = paint.control_radius(box_);
        let ring_first = focus_frame_goes_under(theme);
        if self.style.focus_ring && ring_first {
            focus_frame(canvas, theme, box_, radius, focus, true);
        }
        paint.well(box_, radius, theme.surface_high);
        // ---- the chevron: it turns over as the list opens ----
        let open = clamp01(self.amount.value);
        let s = self.style.chevron_size;
        let cx = box_.x + box_.w - self.style.padding - s;
        let tip = s * 0.55 * (1.0 - 2.0 * open);
        let quiet = mix(theme.text_muted, theme.text, focus.max(open));
        list.line(
            cx - s,
            box_.cy() - tip,
            cx,
            box_.cy() + tip,
            self.style.chevron_width,
            quiet,
        );
        list.line(
            cx,
            box_.cy() + tip,
            cx + s,
            box_.cy() - tip,
            self.style.chevron_width,
            quiet,
        );
        // ---- label and value ----
        let mut left = box_.x + self.style.padding;
        let right = cx - s - 14.0;
        let baseline = box_.cy() + self.style.value_size * 0.35;
        let inside = self.style.label == SelectLabel::Inside && !self.label.is_empty();
        let chosen = self.index >= 0;
        let text = if chosen {
            self.value()
        } else {
            &self.placeholder
        };
        let ink = if chosen { theme.text } else { theme.text_muted };
        if inside {
            // The label keeps at most half the field; the value gets the rest.
            let room = (right - left).max(40.0);
            let name = fit_label(&paint, &self.label, self.style.value_size, room * 0.5);
            let used = paint.label(
                &name,
                left,
                baseline,
                self.style.value_size,
                theme.text_muted,
                Align::Left,
            );
            let value_room = (room - used - 24.0).max(30.0);
            let mut end = right;
            end -= paint.label(
                &fit_label(&paint, text, self.style.value_size, value_room),
                end,
                baseline,
                self.style.value_size,
                ink,
                Align::Right,
            );
            if chosen && self.options[self.index as usize].swatch.a > 0.0 {
                list.circle(
                    end - 20.0,
                    box_.cy(),
                    8.0,
                    self.options[self.index as usize].swatch,
                );
            }
        } else {
            if chosen && self.options[self.index as usize].swatch.a > 0.0 {
                list.circle(
                    left + 8.0,
                    box_.cy(),
                    8.0,
                    self.options[self.index as usize].swatch,
                );
                left += 30.0;
            }
            paint.label(
                &fit_label(
                    &paint,
                    text,
                    self.style.value_size,
                    (right - left).max(40.0),
                ),
                left,
                baseline,
                self.style.value_size,
                ink,
                Align::Left,
            );
        }
        if self.style.focus_ring && !ring_first {
            focus_frame(canvas, theme, box_, radius, focus, true);
        }
    }

    pub fn draw_popover(&self, canvas: &Canvas<'_>) {
        if !self.visible() || self.options.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let at = self.place();
        let panel = at.panel;
        let amount = self.amount.value;
        if self.style.scrim > 0.0 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                Color::new(0.0, 0.0, 0.0, clamp01(self.style.scrim) * clamp01(amount)),
            );
        }
        // It grows out of the edge of the field it hangs from.
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            lerp(0.92, 1.0, amount)
        };
        list.push_opacity(clamp01(amount * 1.8));
        list.push_transform(
            scale,
            panel.cx(),
            if at.above { panel.y + panel.h } else { panel.y },
            0.0,
            0.0,
        );
        let radius = theme.radius_card.min(panel.w.min(panel.h) * 0.5);
        if self.style.elevation > 0.0 && !own_depth(theme.style) {
            list.shadow(
                Rect::new(
                    panel.x,
                    panel.y + 12.0 * self.style.elevation,
                    panel.w,
                    panel.h,
                ),
                radius,
                34.0 * self.style.elevation,
                Color::new(0.0, 0.0, 0.0, if theme.dark { 0.45 } else { 0.22 }),
            );
        }
        let frost = self.style.frosted && theme.style == SurfaceStyle::Glass && canvas.glass != 0;
        if frost && self.style.backing > 0.0 {
            list.rounded_rect(
                panel,
                radius,
                theme.page.with_alpha(clamp01(self.style.backing)),
            );
        }
        draw_overlay_panel(canvas, theme, panel, frost, 0.55, -1.0);
        let leading = |canvas: &Canvas<'_>, box_: Rect, _: &ListItem, index: i32, focus: f32| {
            if let Some(leading) = &self.leading {
                leading(canvas, box_, &self.options[index as usize], index, focus);
            }
        };
        let trailing = |canvas: &Canvas<'_>, row: Rect, _: &ListItem, index: i32, focus: f32| {
            if index != self.index {
                return;
            }
            let size: f32 = 22.0;
            draw_check(
                canvas.list,
                Rect::new(
                    row.x + row.w - self.style.row_padding - size,
                    row.cy() - size * 0.5,
                    size,
                    size,
                ),
                1.0,
                Highlight::text_color(&self.style.base, self.style.highlight, focus),
            );
        };
        let has_leading = self.style.leading_width > 0.0 && self.leading.is_some();
        self.list.draw_with(
            canvas,
            None,
            if has_leading { Some(&leading) } else { None },
            if self.style.check {
                Some(&trailing)
            } else {
                None
            },
        );
        list.pop_transform();
        list.pop_opacity();
    }

    fn place(&self) -> SelectPlacement {
        let mut out = SelectPlacement::default();
        let field = self.field_rect();
        let row = self.row_size();
        let height_for = |rows: i32| -> f32 {
            rows as f32 * row
                + (rows - 1) as f32 * self.style.row_gap
                + 2.0 * self.style.popover_padding
        };
        let count = self.options.len() as i32;
        let mut rows = count.min(self.style.max_rows.max(1)).max(1);
        let below = self.limits.y + self.limits.h - (field.y + field.h) - self.style.popover_gap;
        let above = field.y - self.limits.y - self.style.popover_gap;
        out.above = height_for(rows) > below && above > below;
        let room = if out.above { above } else { below };
        while rows > 2 && height_for(rows) > room {
            rows -= 1;
        }
        out.rows = rows;
        let w = if self.style.popover_width > 0.0 {
            self.style.popover_width
        } else {
            field.w
        };
        let h = height_for(rows);
        let x = field
            .x
            .max(self.limits.x)
            .min(self.limits.x.max(self.limits.x + self.limits.w - w));
        out.panel = Rect::new(
            x,
            if out.above {
                field.y - self.style.popover_gap - h
            } else {
                field.y + field.h + self.style.popover_gap
            },
            w,
            h,
        );
        out
    }

    fn row_size(&self) -> f32 {
        if self.described {
            self.style.described_height
        } else {
            self.style.row_height
        }
    }

    fn sync(&mut self) {
        self.list.style.base.theme = self.style.base.theme;
        // The rows sit on the popover's panel: a list without a panel of its own
        // would take the page's text colours, which differ in some themes.
        self.list.style.base.theme.page_text = self.style.base.theme.text;
        self.list.style.base.theme.page_text_muted = self.style.base.theme.text_muted;
        self.list.style.base.sounds = self.style.base.sounds;
        // Picking and closing are this component's to announce.
        self.list.style.base.sounds.activate = Cue::Count;
        self.list.style.base.sounds.cancel = Cue::Count;
        self.list.style.base.reduced_motion = self.style.base.reduced_motion;
        self.list.style.row_height = self.row_size();
        self.list.style.gap = self.style.row_gap;
        self.list.style.padding = self.style.row_padding;
        self.list.style.title_size = self.style.option_size;
        self.list.style.subtitle_size = self.style.description_size;
        self.list.style.leading_width = self.style.leading_width;
        self.list.style.highlight = self.style.highlight;
        self.list.style.wrap = self.style.wrap;
        self.list.style.entrance_step = self.style.entrance_step;
        self.list.style.focus_shift = 0.0;
        self.list.style.panel = false;
        self.list.style.cards = false;

        // Row sizes are baked into the list when its items are set.
        if !self.list.items().is_empty()
            && (self.laid_row != self.list.style.row_height || self.laid_gap != self.list.style.gap)
        {
            let focus = self.list.focus();
            self.list.set_items(self.list.items().to_vec());
            self.list.set_focus(focus, true);
            self.laid_row = self.list.style.row_height;
            self.laid_gap = self.list.style.gap;
        }
        let at = self.place();
        let overflow = self.options.len() as i32 > at.rows;
        let mut inner = at.panel.inset(self.style.popover_padding);
        // The list draws its scroll thumb just past its right edge.
        if overflow {
            inner.w -= 10.0;
        }
        let now = self.list.bounds();
        // set_bounds snaps the list's highlight and scroll: only when it moved.
        if now.x != inner.x || now.y != inner.y || now.w != inner.w || now.h != inner.h {
            self.list.set_bounds(inner);
        }
    }

    fn step(&mut self, direction: i32, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.field_rect().cx();
        let count = self.options.len() as i32;
        let mut next = self.index + direction;
        while next >= 0 && next < count && self.options[next as usize].disabled {
            next += direction;
        }
        if next < 0 || next >= count {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.index = next;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            if direction > 0 { 1.05 } else { 0.95 },
            1.0,
        );
        Event::Changed
    }
}

/// Design languages whose surfaces carry their own depth cue: a soft drop
/// shadow under them would belong to another language (the Menu does the same).
fn own_depth(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Hard
        || style == SurfaceStyle::Bevel
        || style == SurfaceStyle::Pixel
        || style == SurfaceStyle::Neumorphic
        || style == SurfaceStyle::Sketch
}

/// The check mark of Painter::checkbox, on its own: the short stroke, then the
/// long one, as `value` goes from 0 to 1.
fn draw_check(list: &DrawList, r: Rect, value: f32, ink: Color) {
    if value <= 0.01 {
        return;
    }
    let s = r.w;
    let x0 = r.x + s * 0.14;
    let y0 = r.y + s * 0.52;
    let x1 = r.x + s * 0.4;
    let y1 = r.y + s * 0.78;
    let x2 = r.x + s * 0.88;
    let y2 = r.y + s * 0.22;
    let first = clamp01(value * 2.5);
    let second = clamp01((value - 0.4) / 0.6);
    let width = (s * 0.14).max(3.0);
    list.line(
        x0,
        y0,
        x0 + (x1 - x0) * first,
        y0 + (y1 - y0) * first,
        width,
        ink,
    );
    if second > 0.0 {
        list.line(
            x1,
            y1,
            x1 + (x2 - x1) * second,
            y1 + (y2 - y1) * second,
            width,
            ink,
        );
    }
}
