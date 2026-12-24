// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Form, a scrolling column of rows that edit values.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, inverse_lerp, lerp, stagger};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::choice::{ChoicePicker, ChoiceStyle};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::components::stepper::{Stepper, StepperButtons, StepperStyle};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::upper;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormRowKind {
    /// a section title: never focused
    #[default]
    Header,
    /// a switch
    Toggle,
    /// one value from a list, "<  Value  >"
    Choice,
    /// a number on a track
    Slider,
    /// a whole number, "-  12  +"
    Stepper,
    /// a button-like row that returns Event::activated
    Action,
    /// read-only: a label and a text
    Value,
}

impl FormRowKind {
    /// Every value, in order.
    pub const ALL: [Self; 7] = [
        Self::Header,
        Self::Toggle,
        Self::Choice,
        Self::Slider,
        Self::Stepper,
        Self::Action,
        Self::Value,
    ];
}

/// One row. The add_* builders of Form fill it in and return it, so the
/// optional parts are set on the result:
///   form.add_slider(kMusic, "Music", 70, 0, 100, 5).unit = " %";
///   form.add_action(kErase, "Erase saved data").danger = true;
#[derive(Clone)]
pub struct FormRow {
    pub kind: FormRowKind,
    /// yours; what changed_id() and the getters use
    pub id: i32,
    pub label: String,
    /// shown while the row is focused, and by help_text()
    pub description: String,
    /// focusable and dimmed; every input is refused
    pub disabled: bool,
    pub on: bool,
    pub value: f32,
    pub minimum: f32,
    pub maximum: f32,
    /// 0: continuous, moved by style.slider_steps per press
    pub step: f32,
    /// digits after the point in the number shown
    pub decimals: i32,
    /// appended to the number (" %", " ms")
    pub unit: String,
    /// replaces number and unit
    pub format: Option<Rc<dyn Fn(f32) -> String>>,
    pub choice: ChoicePicker,
    pub stepper: Stepper,
    /// drawn in the theme's danger colour
    pub danger: bool,
    /// "this opens something"
    pub chevron: bool,
    pub text: String,
    /// Animation, owned by the form.
    /// the switch's thumb
    pub on_amount: Bounce,
    /// the slider's thumb, 0..1
    pub shown: Spring,
    /// how far the description line is unfolded
    pub open: Spring,
    pub press: Pulse,
}

impl Default for FormRow {
    fn default() -> Self {
        Self {
            kind: FormRowKind::Header,
            id: 0,
            label: String::new(),
            description: String::new(),
            disabled: false,
            on: false,
            value: 0.0,
            minimum: 0.0,
            maximum: 1.0,
            step: 0.0,
            decimals: 0,
            unit: String::new(),
            format: None,
            choice: ChoicePicker::default(),
            stepper: Stepper::default(),
            danger: false,
            chevron: false,
            text: String::new(),
            on_amount: Bounce::default(),
            shown: Spring::default(),
            open: Spring::default(),
            press: Pulse::default(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct FormStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    pub header_height: f32,
    /// between rows
    pub gap: f32,
    /// inside a row, left and right
    pub padding: f32,
    /// between the panel and the rows (panel = true)
    pub panel_padding: f32,
    /// the label column's share of a row ...
    pub label_ratio: f32,
    /// ... or its width in pixels, when above 0
    pub label_width: f32,
    /// choices and sliders
    pub control_width: f32,
    pub stepper_width: f32,
    pub toggle_width: f32,
    pub toggle_height: f32,
    pub slider_height: f32,
    /// room kept for a slider's number, so the track never moves
    pub number_width: f32,
    pub label_size: f32,
    pub value_size: f32,
    pub header_size: f32,
    pub description_size: f32,
    pub highlight: HighlightStyle,
    /// a themed panel behind the whole form
    pub panel: bool,
    /// no panel: the rows use the page's text colours
    pub on_page: bool,
    /// hairlines between rows
    pub dividers: bool,
    /// a hairline after a section title
    pub header_rule: bool,
    /// tighter rows and smaller type, for dense screens
    pub compact: bool,
    /// controls end at the row's right edge; false: they
    pub values_right: bool,
    /// start where the label column ends
    /// "On" / "Off" beside a switch
    pub toggle_text: bool,
    /// the focused row unfolds to show its description
    pub description_inline: bool,
    /// shown only when the form overflows
    pub scroll_thumb: bool,
    pub stepper_buttons: StepperButtons,
    pub on_text: &'static str,
    pub off_text: &'static str,
    /// past the last row comes the first
    pub wrap: bool,
    /// a choice goes round at its ends
    pub wrap_choices: bool,
    /// read-only rows take the focus and are dimmed; false:
    pub focus_values: bool,
    /// the focus skips them
    /// the focused row's label moves this far right
    pub focus_shift: f32,
    /// a row cut by the top or bottom edge fades: gone when half
    pub edge_fade: f32,
    /// of it is cut, solid when this share shows; 0: no fade
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
    /// presses from one end to the other of a continuous slider
    pub slider_steps: i32,
    /// held repeats before sliders and steppers speed up
    pub fast_after: i32,
    /// ... to this many steps at once
    pub fast_factor: i32,
    pub pitch_by_position: bool,
}

impl Default for FormStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 72.0,
            header_height: 58.0,
            gap: 6.0,
            padding: 26.0,
            panel_padding: 14.0,
            label_ratio: 0.44,
            label_width: 0.0,
            control_width: 320.0,
            stepper_width: 196.0,
            toggle_width: 76.0,
            toggle_height: 40.0,
            slider_height: 34.0,
            number_width: 86.0,
            label_size: 26.0,
            value_size: 24.0,
            header_size: 18.0,
            description_size: 21.0,
            highlight: HighlightStyle::default(),
            panel: false,
            on_page: true,
            dividers: false,
            header_rule: true,
            compact: false,
            values_right: true,
            toggle_text: true,
            description_inline: true,
            scroll_thumb: true,
            stepper_buttons: StepperButtons::Surface,
            on_text: "On",
            off_text: "Off",
            wrap: false,
            wrap_choices: true,
            focus_values: false,
            focus_shift: 6.0,
            edge_fade: 0.9,
            entrance_step: 0.03,
            slider_steps: 50,
            fast_after: 6,
            fast_factor: 4,
            pitch_by_position: true,
        }
    }
}

/// A settings form: typed rows in sections, one highlight that glides between
/// them, spring scrolling with faded edges. Up and down move; left, right and
/// confirm edit the focused row.
///
///   enum { kHdr, kResolution, kMusic, kReset };
///   ui::Form form;
///   form.style.theme = theme;
///   form.add_header("Display");
///   form.add_toggle(kHdr, "HDR", true).description = "For televisions that support it";
///   form.add_choice(kResolution, "Resolution", {"1080p", "1440p", "2160p"}, 2);
///   form.add_header("Sound");
///   form.add_slider(kMusic, "Music", 70, 0, 100, 5).unit = " %";
///   form.add_action(kReset, "Restore defaults");
///   form.set_bounds({96, 240, 900, 640});
///   ...
///   switch (form.handle(input, feedback))
///   {
///   case ui::Event::changed:   apply(form.changed_id()); break;
///   case ui::Event::activated: run(form.changed_id());   break;
///   default: break;
///   }
///   form.update(dt);
///   form.draw(canvas);
#[derive(Clone)]
pub struct Form {
    pub style: FormStyle,
    /// draws the control of action and value rows instead of text and chevron
    pub trailing: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &FormRow, f32)>>,
    /// a deque: add_* must not move the rows already returned
    rows: Vec<FormRow>,
    /// where each row is now, description folds included
    tops: Vec<f32>,
    bounds: Rect,
    focus: i32,
    changed_id: i32,
    held: i32,
    active: bool,
    /// rows were added: the next update snaps instead of gliding
    settle: bool,
    age: f32,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            style: FormStyle::default(),
            trailing: None,
            rows: Vec::new(),
            tops: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 800.0, 600.0),
            focus: -1,
            changed_id: 0,
            held: 0,
            active: true,
            settle: false,
            age: 10.0,
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        }
    }
}

impl Form {
    /// Each returns the new row for further tweaks (description, disabled,
    /// unit, danger...). The reference stays valid until clear().
    pub fn add_header(&mut self, label: String) -> &mut FormRow {
        self.add(FormRowKind::Header, 0, label)
    }

    pub fn add_toggle(&mut self, id: i32, label: String, on: bool) -> &mut FormRow {
        let row = self.add(FormRowKind::Toggle, id, label);
        row.on = on;
        row.on_amount.snap(if on { 1.0 } else { 0.0 });
        row
    }

    pub fn add_choice(
        &mut self,
        id: i32,
        label: String,
        options: Vec<String>,
        index: i32,
    ) -> &mut FormRow {
        let row = self.add(FormRowKind::Choice, id, label);
        row.choice.set_options(options);
        row.choice.set_index(index);
        row
    }

    pub fn add_slider(
        &mut self,
        id: i32,
        label: String,
        value: f32,
        minimum: f32,
        maximum: f32,
        step: f32,
    ) -> &mut FormRow {
        let row = self.add(FormRowKind::Slider, id, label);
        row.minimum = minimum.min(maximum);
        row.maximum = minimum.max(maximum);
        row.step = step.max(0.0);
        row.value = value.max(row.minimum).min(row.maximum);
        row.shown.snap(fraction(row));
        row
    }

    pub fn add_stepper(
        &mut self,
        id: i32,
        label: String,
        value: i32,
        minimum: i32,
        maximum: i32,
        step: i32,
    ) -> &mut FormRow {
        let row = self.add(FormRowKind::Stepper, id, label);
        row.stepper.set_range(minimum, maximum, step);
        row.stepper.set_value(value);
        row
    }

    pub fn add_action(&mut self, id: i32, label: String) -> &mut FormRow {
        self.add(FormRowKind::Action, id, label)
    }

    pub fn add_value(&mut self, id: i32, label: String, text: String) -> &mut FormRow {
        let row = self.add(FormRowKind::Value, id, label);
        row.text = text;
        row
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.tops.clear();
        self.focus = -1;
        self.held = 0;
        self.scroll.position.snap(0.0);
    }

    pub fn row_count(&self) -> i32 {
        self.rows.len() as i32
    }

    pub fn row_at(&self, index: i32) -> &FormRow {
        &self.rows[index as usize]
    }

    /// The row with this id, or null.
    pub fn row_mut(&mut self, id: i32) -> Option<&mut FormRow> {
        for row in &mut self.rows {
            if row.kind != FormRowKind::Header && row.id == id {
                return Some(&mut *row);
            }
        }
        None
    }

    pub fn row_2(&self, id: i32) -> Option<&FormRow> {
        self.rows
            .iter()
            .find(|&row| row.kind != FormRowKind::Header && row.id == id)
            .map(|v| v as _)
    }

    pub fn toggle_value(&self, id: i32) -> bool {
        let found = self.row_2(id);
        found.is_some() && found.unwrap().on
    }

    pub fn choice_index(&self, id: i32) -> i32 {
        let found = self.row_2(id);
        if let Some(found) = found {
            found.choice.index()
        } else {
            0
        }
    }

    pub fn choice_text(&self, id: i32) -> &str {
        let found = self.row_2(id);
        if let Some(found) = found {
            found.choice.value()
        } else {
            ""
        }
    }

    pub fn slider_value(&self, id: i32) -> f32 {
        let found = self.row_2(id);
        if let Some(found) = found {
            found.value
        } else {
            0.0
        }
    }

    pub fn stepper_value(&self, id: i32) -> i32 {
        let found = self.row_2(id);
        if let Some(found) = found {
            found.stepper.value()
        } else {
            0
        }
    }

    pub fn value_text(&self, id: i32) -> &str {
        let found = self.row_2(id);
        if let Some(found) = found {
            &found.text
        } else {
            ""
        }
    }

    pub fn set_toggle(&mut self, id: i32, on: bool) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.on = on;
            }
        }
    }

    pub fn set_choice(&mut self, id: i32, index: i32) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.choice.set_index(index);
            }
        }
    }

    pub fn set_slider(&mut self, id: i32, value: f32) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.value = value.max(found.minimum).min(found.maximum);
            }
        }
    }

    pub fn set_stepper(&mut self, id: i32, value: i32) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.stepper.set_value(value);
            }
        }
    }

    pub fn set_value_text(&mut self, id: i32, text: String) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.text = text;
            }
        }
    }

    pub fn set_disabled(&mut self, id: i32, disabled: bool) {
        {
            let found = self.row_mut(id);
            if let Some(found) = found {
                found.disabled = disabled;
            }
        }
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        // The same place again (a screen that lays out every frame) must not
        // cut a glide short.
        if bounds.x == self.bounds.x
            && bounds.y == self.bounds.y
            && bounds.w == self.bounds.w
            && bounds.h == self.bounds.h
        {
            return;
        }
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// changed: a value changed; activated: an action row was confirmed
    /// (changed_id() names the row for both); moved, refused, cancelled as
    /// everywhere. Left and right on a row that has no use for them return
    /// Event::none, so a screen can give them a meaning of its own.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if self.focus < 0 {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let direction = if input.nav == Direction::Down { 1 } else { -1 };
            let mut to = self.next(self.focus, direction);
            if to < 0 && self.style.wrap && !input.nav_repeat {
                to = self.next(
                    if direction > 0 {
                        -1
                    } else {
                        self.rows.len() as i32
                    },
                    direction,
                );
            }
            if to < 0 || to == self.focus {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.focus = to;
            self.held = 0;
            self.retarget(false);
            let along = if self.rows.len() > 1 {
                self.focus as f32 / (self.rows.len() - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                if self.style.pitch_by_position {
                    lerp(1.05, 0.95, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        let at = self.focus as usize;
        if input.nav == Direction::Left || input.nav == Direction::Right {
            if !self.uses_horizontal() {
                return Event::None;
            }
            if self.rows[at].disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            let mut row = core::mem::take(&mut self.rows[at]);
            let event = self.edit(
                &mut row,
                if input.nav == Direction::Right { 1 } else { -1 },
                input,
                feedback,
            );
            self.rows[at] = row;
            return event;
        }
        if input.is_pressed(Action::Confirm) {
            let choice_style = self.choice_style();
            let row = &mut self.rows[at];
            if row.disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            match row.kind {
                FormRowKind::Toggle => {
                    let mut row = core::mem::take(row);
                    let on = !row.on;
                    let event = self.flip(&mut row, on, feedback, x);
                    self.rows[at] = row;
                    return event;
                }
                FormRowKind::Choice => {
                    // Confirm always finds a next option: it goes round at the end.
                    let event = row.choice.pick(
                        1,
                        true,
                        input,
                        feedback,
                        &choice_style,
                        x,
                        self.highlight.refusal(),
                    );
                    if event == Event::Changed {
                        self.changed_id = row.id;
                    }
                    return event;
                }
                FormRowKind::Action => {
                    row.press.trigger(1.0);
                    self.changed_id = row.id;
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
                    return Event::Activated;
                }
                FormRowKind::Value => {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                _ => {
                    return Event::None;
                }
            }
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
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        // Every frame, so a style change (compact, a new row height) re-flows the
        // form by itself, with the highlight and the scroll gliding to their new
        // places.
        self.retarget(self.settle);
        self.settle = false;
        let omega = self.style.base.omega().max(18.0);
        for row in &mut self.rows {
            row.on_amount.target = if row.on { 1.0 } else { 0.0 };
            row.on_amount.update(
                dt,
                self.style.base.omega().max(14.0),
                self.style.base.damping().max(0.62),
            );
            row.shown.target = fraction(row);
            row.shown.update(dt, 26.0);
            row.open.update(dt, omega);
            row.press.update(dt, 10.0);
            if row.kind == FormRowKind::Choice {
                row.choice.update_look(dt, &self.style.base);
            } else if row.kind == FormRowKind::Stepper {
                row.stepper.update_look(dt, &self.style.base);
            }
        }
        self.layout();
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let count = self.rows.len() as i32;
        if count == 0 || self.tops.len() != self.rows.len() {
            return;
        }
        let in_ = self.inner();
        let scroll = self.scroll.offset();
        let content = self.target_height();
        let overflow = content > in_.h + 0.5;
        // The clip is a little larger than the rows so a ring or a glow around
        // the first and last row is not cut, but only at an end the form is
        // scrolled to: anywhere else the margin would show a slice of the row
        // that is leaving.
        let fades = self.style.edge_fade > 0.0;
        let mut bleed: f32 = 10.0;
        if self.style.highlight.kind == HighlightKind::Glow {
            bleed = 30.0;
        } else if self.style.highlight.kind == HighlightKind::Ring {
            bleed = bleed
                .max(theme.focus_gap + theme.focus_width + 2.0)
                .max(theme.border + theme.shadow_offset + 6.0);
        }
        let limit = (content - in_.h).max(0.0);
        let above = (bleed - scroll).max(0.0).min(bleed);
        let below = (bleed - (limit - scroll)).max(0.0).min(bleed);
        list.push_clip(Rect::new(
            in_.x - bleed,
            in_.y - above,
            in_.w + 2.0 * bleed,
            in_.h + above + below,
        ));
        // How visible a row is: 1 inside the view, fading as it is cut.
        let visibility = |row: Rect| -> f32 {
            if !overflow || !fades {
                return 1.0;
            }
            // A row's text sits on its centre line: a row that shows less than
            // half of itself would only show cut letters, so it is gone by then.
            let shown = (row.y + row.h - in_.y).min(in_.y + in_.h - row.y) / row.h.max(1.0);
            let t = clamp01((shown - 0.5) / (self.style.edge_fade - 0.5).max(0.01));
            t * t
        };
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.32)
        };
        if self.style.dividers {
            {
                let mut i: i32 = 0;
                while i + 1 < count {
                    'next1: {
                        let row = self.row_rect(i);
                        let alpha = visibility(row) * entrance(i);
                        if alpha <= 0.0
                            || self.rows[i as usize].kind == FormRowKind::Header
                            || self.rows[(i + 1) as usize].kind == FormRowKind::Header
                        {
                            break 'next1;
                        }
                        list.rounded_rect(
                            Rect::new(
                                row.x + self.style.padding,
                                row.y + row.h + self.style.gap * self.scale() * 0.5 - 0.75,
                                row.w - 2.0 * self.style.padding,
                                1.5,
                            ),
                            0.0,
                            (if self.style.panel || !self.style.on_page {
                                theme.text_muted
                            } else {
                                paint.page_text_muted()
                            })
                            .with_alpha(0.22 * alpha),
                        );
                    }
                    i += 1;
                }
            }
        }
        let active = self.active_amount.value;
        if self.focus >= 0 {
            let focused = &self.rows[self.focus as usize];
            let mut look = self.style.highlight;
            look.grow -= 2.0 * focused.press.value; // a press pushes it in for a moment
            // Over a destructive action the highlight itself turns to the danger
            // colour, blended by how much of that row it covers while it glides.
            let mut danger: f32 = 0.0;
            for i in 0..count {
                let row = &self.rows[i as usize];
                if row.kind == FormRowKind::Action && row.danger {
                    danger += self.highlight.coverage(Rect::new(
                        0.0,
                        self.tops[i as usize],
                        in_.w,
                        self.base_size(i) + self.fold_size(i) * row.open.value,
                    ));
                }
            }
            if danger > 0.01 && look.kind != HighlightKind::Fill {
                let own = if look.color.a > 0.0 {
                    look.color
                } else {
                    theme.focus
                };
                look.color = mix(
                    own,
                    theme.danger.with_alpha(own.a.max(0.8)),
                    clamp01(danger),
                );
            }
            // The highlight is kept in content space; bring it to the screen here.
            list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
            self.highlight.draw(
                canvas,
                &self.style.base,
                look,
                (0.35 + 0.65 * active) * entrance(self.focus),
            );
            list.pop_transform();
        }
        let mut choice_look = self.choice_style();
        let mut stepper_look = self.stepper_style();
        for i in 0..count {
            let row = &self.rows[i as usize];
            let rect = self.row_rect(i);
            let arrived = entrance(i);
            let alpha = visibility(rect) * arrived;
            if alpha <= 0.0 || rect.y > in_.y + in_.h || rect.y + rect.h < in_.y {
                continue;
            }
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.style.base.reduced_motion {
                    0.0
                } else {
                    18.0 * (1.0 - arrived)
                },
            );
            let focus =
                self.highlight
                    .coverage(Rect::new(0.0, self.tops[i as usize], in_.w, rect.h))
                    * active;
            self.draw_row(
                canvas,
                &paint,
                row,
                rect,
                focus,
                &mut choice_look,
                &mut stepper_look,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let track = in_.h - 16.0;
            let size = (track * in_.h / content).max(36.0);
            let at = scroll / (content - in_.h).max(1.0);
            let x = in_.x + in_.w + 8.0;
            let ink = if self.style.panel || !self.style.on_page {
                theme.text_muted
            } else {
                paint.page_text_muted()
            };
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0, 4.0, track),
                2.0,
                ink.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                ink.with_alpha(0.7),
            );
        }
    }

    /// The focused row's index and id (-1 when the form has no focusable row).
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn focus_id(&self) -> i32 {
        if self.focus >= 0 {
            self.rows[self.focus as usize].id
        } else {
            -1
        }
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, mut index: i32, snap: bool) {
        let count = self.rows.len() as i32;
        if count == 0 {
            return;
        }
        index = index.max(0).min(count - 1);
        if !self.focusable(index) {
            let after = self.next(index, 1);
            index = if after >= 0 {
                after
            } else {
                self.next(index, -1)
            };
        }
        if index < 0 {
            return;
        }
        self.focus = index;
        self.held = 0;
        self.retarget(snap);
    }

    pub fn focus_row(&mut self, id: i32, snap: bool) {
        let count = self.rows.len() as i32;
        for i in 0..count {
            let candidate = &self.rows[i as usize];
            if candidate.kind != FormRowKind::Header && candidate.id == id {
                self.set_focus(i, snap);
                return;
            }
        }
    }

    /// The id of the row the last changed or activated event was about.
    pub fn changed_id(&self) -> i32 {
        self.changed_id
    }

    /// True when the focused row answers left and right itself (a switch, a
    /// choice, a slider, a stepper).
    pub fn uses_horizontal(&self) -> bool {
        if self.focus < 0 {
            return false;
        }
        let kind = self.rows[self.focus as usize].kind;
        kind == FormRowKind::Toggle
            || kind == FormRowKind::Choice
            || kind == FormRowKind::Slider
            || kind == FormRowKind::Stepper
    }

    /// The focused row's description, for a help area of the screen's own.
    pub fn help_text(&self) -> &str {
        if self.focus >= 0 {
            &self.rows[self.focus as usize].description
        } else {
            ""
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// Where a row is on screen right now (scroll applied).
    pub fn row_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        let at = index as usize;
        Rect::new(
            in_.x,
            in_.y + self.tops[at] - self.scroll.offset(),
            in_.w,
            self.base_size(index) + self.fold_size(index) * self.rows[at].open.value,
        )
    }

    /// What a slider row shows for its value ("70 %").
    pub fn slider_text(&self, row: &FormRow) -> String {
        if row.format.is_some() {
            return (row.format.as_ref().unwrap())(row.value);
        }
        let number = format!(
            "{:.digits$}",
            row.value,
            digits = row.decimals.clamp(0, 6) as usize
        );
        format!("{}{}", number, row.unit)
    }

    fn add(&mut self, kind: FormRowKind, id: i32, label: String) -> &mut FormRow {
        self.rows.push(FormRow {
            kind,
            id,
            label,
            ..FormRow::default()
        });
        let index = self.rows.len() as i32 - 1;
        if self.focus < 0 && self.focusable(index) {
            self.focus = index;
        }
        // The caller still sets the row's optional parts (a description changes
        // the layout), so the next update() settles everything without a glide.
        self.settle = true;
        self.retarget(true);
        &mut self.rows[index as usize]
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        }
    }

    fn focusable(&self, index: i32) -> bool {
        let kind = self.rows[index as usize].kind;
        kind != FormRowKind::Header && (kind != FormRowKind::Value || self.style.focus_values)
    }

    fn next(&self, from: i32, direction: i32) -> i32 {
        let count = self.rows.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if self.focusable(i) {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn scale(&self) -> f32 {
        if self.style.compact { 0.8 } else { 1.0 }
    }

    fn type_(&self, size: f32) -> f32 {
        if self.style.compact {
            (size * 0.9).max(size.min(20.0))
        } else {
            size
        }
    }

    fn base_size(&self, index: i32) -> f32 {
        let header = self.rows[index as usize].kind == FormRowKind::Header;
        (if header {
            self.style.header_height
        } else {
            self.style.row_height
        }) * self.scale()
    }

    fn fold_size(&self, index: i32) -> f32 {
        let row = &self.rows[index as usize];
        if !self.style.description_inline
            || row.description.is_empty()
            || row.kind == FormRowKind::Header
        {
            return 0.0;
        }
        self.type_(self.style.description_size) * 1.5
    }

    fn target_top(&self, index: i32) -> f32 {
        let mut y: f32 = 0.0;
        for i in 0..index {
            y += self.base_size(i) + self.style.gap * self.scale();
        }
        if self.focus >= 0 && self.focus < index {
            y += self.fold_size(self.focus);
        }
        y
    }

    fn target_height(&self) -> f32 {
        let count = self.rows.len() as i32;
        if count == 0 {
            return 0.0;
        }
        self.target_top(count - 1)
            + self.base_size(count - 1)
            + (if self.focus == count - 1 {
                self.fold_size(self.focus)
            } else {
                0.0
            })
    }

    fn layout(&mut self) {
        let count = self.rows.len() as i32;
        self.tops.resize_with(self.rows.len(), Default::default);
        let mut y: f32 = 0.0;
        for i in 0..count {
            self.tops[i as usize] = y;
            y += self.base_size(i)
                + self.fold_size(i) * self.rows[i as usize].open.value
                + self.style.gap * self.scale();
        }
    }

    fn retarget(&mut self, snap: bool) {
        let count = self.rows.len() as i32;
        for i in 0..count {
            let row = &mut self.rows[i as usize];
            row.open.target = if i == self.focus { 1.0 } else { 0.0 };
            if snap {
                row.open.snap(row.open.target);
            }
        }
        if self.focus >= 0 && self.focus < count {
            let in_ = self.inner();
            let top = self.target_top(self.focus);
            let size = self.base_size(self.focus) + self.fold_size(self.focus);
            // Reveal the section header above the first row of a section too.
            let under_header =
                self.focus > 0 && self.rows[(self.focus - 1) as usize].kind == FormRowKind::Header;
            self.scroll.reveal(
                if under_header {
                    self.target_top(self.focus - 1)
                } else {
                    top
                },
                top + size,
                in_.h,
                self.style.row_height * self.scale() * 0.5,
                self.target_height(),
            );
            // The highlight lives in content space: scrolling must not make it lag.
            let target = Rect::new(0.0, top, in_.w, size);
            self.highlight.target(target);
            if snap {
                self.scroll.position.snap(self.scroll.position.target);
                self.highlight.snap(target);
            }
        }
        self.layout();
    }

    fn edit(
        &mut self,
        row: &mut FormRow,
        direction: i32,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        // Cues come from where the controls are: the right part of the form.
        let in_ = self.inner();
        let x = in_.x + in_.w * (if self.style.values_right { 0.8 } else { 0.6 });
        let mut event = Event::None;
        match row.kind {
            FormRowKind::Toggle => {
                if row.on == (direction > 0) {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                return self.flip(row, direction > 0, feedback, x);
            }
            FormRowKind::Choice => {
                event = row.choice.pick(
                    direction,
                    self.style.wrap_choices,
                    input,
                    feedback,
                    &self.choice_style(),
                    x,
                    self.highlight.refusal(),
                );
            }
            FormRowKind::Stepper => {
                event = row.stepper.step_input(
                    input,
                    feedback,
                    &self.stepper_style(),
                    x,
                    self.highlight.refusal(),
                );
            }
            FormRowKind::Slider => {
                let span = row.maximum - row.minimum;
                let unit = if row.step > 0.0 {
                    row.step
                } else {
                    span / self.style.slider_steps.max(1) as f32
                };
                self.held = if input.nav_repeat { self.held + 1 } else { 0 };
                let strides = if self.style.fast_after > 0 && self.held >= self.style.fast_after {
                    self.style.fast_factor.max(1)
                } else {
                    1
                };
                // Count in whole steps from the minimum: adding a float step over and
                // over would drift off the grid.
                let at = if unit > 0.0 {
                    ((row.value - row.minimum) / unit).round()
                } else {
                    0.0
                };
                let wanted = row.minimum + (at + (direction * strides) as f32) * unit;
                let value = wanted.max(row.minimum).min(row.maximum);
                if (value - row.value).abs() <= unit * 0.001 {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                row.value = value;
                row.press.trigger(1.0);
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.step,
                    x,
                    lerp(0.9, 1.2, fraction(row)),
                    1.0,
                );
                event = Event::Changed;
            }
            _ => {}
        }
        if event == Event::Changed {
            self.changed_id = row.id;
        }
        event
    }

    fn flip(&mut self, row: &mut FormRow, on: bool, feedback: &mut Feedback, x: f32) -> Event {
        row.on = on;
        self.changed_id = row.id;
        // Up for on, down for off: the ear knows the state without looking.
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            if on { 1.06 } else { 0.94 },
            1.0,
        );
        Event::Changed
    }

    fn choice_style(&self) -> ChoiceStyle {
        ChoiceStyle {
            base: self.style.base,
            value_size: self.type_(self.style.value_size),
            boxed: false,
            focus_ring: false,
            wrap: self.style.wrap_choices,
            arrow_inset: 10.0,
            idle_arrows: 0.3,
            ..ChoiceStyle::default()
        }
    }

    fn stepper_style(&self) -> StepperStyle {
        StepperStyle {
            base: self.style.base,
            value_size: self.type_(self.style.value_size),
            buttons: self.style.stepper_buttons,
            button_size: 44.0 * (if self.style.compact { 0.86 } else { 1.0 }),
            focus_ring: false,
            fast_after: self.style.fast_after,
            fast_factor: self.style.fast_factor,
            ..StepperStyle::default()
        }
    }

    fn control_rect(&self, line: Rect, mut width: f32) -> Rect {
        let left = line.x + self.style.padding;
        let right = line.x + line.w - self.style.padding;
        width = width.min((right - left).max(0.0));
        if self.style.values_right {
            return Rect::new(right - width, line.y, width, line.h);
        }
        let column = if self.style.label_width > 0.0 {
            self.style.label_width
        } else {
            (right - left) * self.style.label_ratio
        };
        Rect::new((left + column).min(right - width), line.y, width, line.h)
    }

    fn draw_row(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        row: &FormRow,
        rect: Rect,
        focus: f32,
        choice_look: &mut ChoiceStyle,
        stepper_look: &mut StepperStyle,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let zoom = if self.style.compact { 0.86 } else { 1.0 }; // controls shrink less than rows
        let on_surface = self.style.panel || !self.style.on_page;
        let text = if on_surface {
            theme.text
        } else {
            paint.page_text()
        };
        let muted = if on_surface {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        if row.kind == FormRowKind::Header {
            let size = self.style.header_size;
            let baseline = rect.y + rect.h - 16.0 * self.scale();
            let left = rect.x + self.style.padding;
            let width = paint.label(&upper(&row.label), left, baseline, size, muted, Align::Left);
            if self.style.header_rule {
                list.rounded_rect(
                    Rect::new(
                        left + width + 16.0,
                        baseline - size * 0.36,
                        (rect.w - 2.0 * self.style.padding - width - 16.0).max(0.0),
                        1.5,
                    ),
                    0.0,
                    muted.with_alpha(0.25),
                );
            }
            return;
        }
        // The colour of text under the highlight: a filled plate turns it, and a
        // glow plate is a surface whatever is behind the form.
        let mut ink = text;
        if self.style.highlight.kind == HighlightKind::Fill {
            ink = mix(
                text,
                Highlight::text_color(&self.style.base, self.style.highlight, 1.0),
                focus,
            );
        } else if self.style.highlight.kind == HighlightKind::Glow {
            ink = mix(text, theme.text, focus);
        }
        let quiet = mix(muted, ink, focus * 0.6);
        let base = self.style.row_height * self.scale();
        let line = Rect::new(rect.x, rect.y, rect.w, base);
        let cy = line.cy();
        let label_size = self.type_(self.style.label_size);
        let value_size = self.type_(self.style.value_size);
        let shift = if self.style.base.reduced_motion {
            0.0
        } else {
            self.style.focus_shift * focus
        };
        let left = rect.x + self.style.padding + shift;
        let right = rect.x + rect.w - self.style.padding;
        // Where the label must stop. Each kind moves it to its control's left edge.
        let mut label_end = right;
        // Disabled rows are dimmed, and so are read-only ones where they can be
        // focused: the highlight must not promise an edit.
        let read_only = row.kind == FormRowKind::Value && self.style.focus_values;
        list.push_opacity(if row.disabled {
            0.42
        } else if read_only {
            0.62
        } else {
            1.0
        });
        let mut label_ink = ink;
        'done1: {
            match row.kind {
                FormRowKind::Toggle => {
                    let at = self.control_rect(line, self.style.toggle_width * zoom);
                    let height = self.style.toggle_height * zoom;
                    let body = Rect::new(at.x, cy - height * 0.5, at.w, height);
                    let look = Look {
                        disabled: row.disabled,
                        ..Look::default()
                    };
                    paint.toggle(body, row.on_amount.value, look);
                    label_end = body.x;
                    if self.style.toggle_text {
                        let state = if row.on {
                            self.style.on_text
                        } else {
                            self.style.off_text
                        };
                        let baseline = cy + value_size * 0.35;
                        let color = if row.on { ink } else { quiet };
                        if self.style.values_right {
                            let room = paint
                                .label_width(self.style.on_text, value_size)
                                .max(paint.label_width(self.style.off_text, value_size));
                            paint.label(
                                state,
                                body.x - 16.0,
                                baseline,
                                value_size,
                                color,
                                Align::Right,
                            );
                            label_end = body.x - 16.0 - room;
                        } else {
                            paint.label(
                                state,
                                body.x + body.w + 16.0,
                                baseline,
                                value_size,
                                color,
                                Align::Left,
                            );
                        }
                    }
                }
                FormRowKind::Choice => {
                    let at = self.control_rect(line, self.style.control_width * zoom);
                    choice_look.ink = ink;
                    row.choice.draw_look(canvas, choice_look, at, focus);
                    label_end = at.x;
                }
                FormRowKind::Slider => {
                    let at = self.control_rect(line, self.style.control_width * zoom);
                    let height = self.style.slider_height * zoom;
                    let number = (self.style.number_width * zoom).min(at.w * 0.4);
                    let look = Look {
                        press: row.press.value,
                        disabled: row.disabled,
                        ..Look::default()
                    };
                    paint.slider(
                        Rect::new(at.x, cy - height * 0.5, at.w - number, height),
                        row.shown.value,
                        look,
                    );
                    paint.label(
                        &fit_label(paint, &self.slider_text(row), value_size, number - 8.0),
                        at.x + at.w,
                        cy + value_size * 0.35,
                        value_size,
                        ink,
                        Align::Right,
                    );
                    label_end = at.x;
                }
                FormRowKind::Stepper => {
                    let at = self.control_rect(line, self.style.stepper_width * zoom);
                    let height = stepper_look.button_size.min(base - 8.0);
                    stepper_look.ink = ink;
                    row.stepper.draw_look(
                        canvas,
                        stepper_look,
                        Rect::new(at.x, cy - height * 0.5, at.w, height),
                        focus,
                    );
                    label_end = at.x;
                }
                FormRowKind::Action | FormRowKind::Value => {
                    if row.kind == FormRowKind::Action && row.danger {
                        label_ink = if self.style.highlight.kind == HighlightKind::Fill {
                            mix(theme.danger, ink, focus)
                        } else {
                            theme.danger
                        };
                    }
                    if self.trailing.is_some() {
                        let at = self.control_rect(line, self.style.control_width * zoom);
                        (self.trailing.as_ref().unwrap())(canvas, at, row, focus);
                        label_end = at.x;
                        break 'done1;
                    }
                    let mut end = right;
                    if row.kind == FormRowKind::Action && row.chevron {
                        let x = end - 7.0
                            + (if self.style.base.reduced_motion {
                                0.0
                            } else {
                                4.0 * focus
                            });
                        let color = if row.danger { label_ink } else { quiet };
                        list.line(x - 5.0, cy - 9.0, x + 4.0, cy, 2.5, color);
                        list.line(x + 4.0, cy, x - 5.0, cy + 9.0, 2.5, color);
                        end -= 30.0;
                    }
                    if !row.text.is_empty() {
                        let baseline = cy + value_size * 0.35;
                        let column = self.control_rect(line, 0.0).x;
                        if self.style.values_right {
                            // A value may take up to its column; the label gets the rest.
                            let room = end - left - (right - left) * self.style.label_ratio;
                            let width = paint.label(
                                &fit_label(paint, &row.text, value_size, room.max(80.0)),
                                end,
                                baseline,
                                value_size,
                                quiet,
                                Align::Right,
                            );
                            label_end = end - width;
                        } else {
                            paint.label(
                                &fit_label(paint, &row.text, value_size, (end - column).max(80.0)),
                                column,
                                baseline,
                                value_size,
                                quiet,
                                Align::Left,
                            );
                            label_end = column;
                        }
                    } else {
                        label_end = end;
                    }
                }
                FormRowKind::Header => {}
            }
        }
        if !self.style.values_right {
            label_end = label_end.min(self.control_rect(line, 0.0).x);
        }
        paint.label(
            &fit_label(
                paint,
                &row.label,
                label_size,
                (label_end - 18.0 - left).max(40.0),
            ),
            left,
            cy + label_size * 0.35,
            label_size,
            label_ink,
            Align::Left,
        );
        list.pop_opacity();
        // The description is not dimmed with a disabled row: it is what explains it.
        let unfolded = row.open.value;
        if self.style.description_inline && !row.description.is_empty() && unfolded > 0.01 {
            let size = self.type_(self.style.description_size);
            list.push_opacity(clamp01(unfolded));
            paint.body(
                &fit_body(
                    paint,
                    &row.description,
                    size,
                    rect.w - 2.0 * self.style.padding,
                ),
                left,
                rect.y + base - 9.0 * self.scale() + size * 0.8,
                size,
                quiet,
                Align::Left,
            );
            list.pop_opacity();
        }
    }
}

/// Where a slider's value sits between its limits, 0..1.
fn fraction(row: &FormRow) -> f32 {
    inverse_lerp(row.minimum, row.maximum, row.value)
}
