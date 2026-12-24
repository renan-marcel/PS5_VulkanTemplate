// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: TextField, a labelled line of text with a caret.

use crate::audio::cues::Cue;
use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Rect, mix};
use crate::gfx::font::{Align, Font};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{FontRole, SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;

#[derive(Clone)]
pub struct TextFieldStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub field_height: f32,
    /// between the label line and the field
    pub label_gap: f32,
    /// between the field and the helper line (clears a wide ring)
    pub helper_gap: f32,
    pub label_size: f32,
    pub helper_size: f32,
    /// "5 / 12" at the end of the label line (max_length > 0)
    pub counter: bool,
    /// label and helper sit on the page, not on a panel
    pub on_page: bool,
    /// show one mask per character instead of the text
    pub password: bool,
    /// the bullet; "*" where the face has no such glyph
    pub mask: String,
    /// characters; 0 for no limit
    pub max_length: i32,
    /// seconds per blink; 0 keeps the caret lit
    pub caret_period: f32,
    /// a character went in
    pub type_: Cue,
    /// a character came out
    pub erase: Cue,
}

impl Default for TextFieldStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            field_height: 60.0,
            label_gap: 12.0,
            helper_gap: 16.0,
            label_size: 20.0,
            helper_size: 20.0,
            counter: true,
            on_page: false,
            password: false,
            mask: "•".to_string(),
            max_length: 0,
            caret_period: 1.0,
            type_: Cue::Type,
            erase: Cue::Erase,
        }
    }
}

/// A text field without a keyboard: it shows a label, the value or a
/// placeholder, a caret that blinks only while it is focused, and a helper or
/// an error line underneath. Confirm returns Event::activated so the screen
/// can open whatever enters text (an on-screen keyboard, the system dialog)
/// and feed the result back through insert(), backspace() and clear().
///
///   ui::TextField name;
///   name.style.theme = theme;
///   name.style.max_length = 12;
///   name.set_label("Profile name");
///   name.set_placeholder("Not set");
///   name.set_helper("Shown to other players");
///   name.set_bounds({1200, 560, 420, name.preferred_height()});
///   ...
///   name.set_active(focused);
///   if (focused && name.handle(input, feedback) == ui::Event::activated)
///       open_keyboard();
///   // from the keyboard:  name.insert('a', feedback);  name.backspace(feedback);
///   name.update(dt);
///   name.draw(canvas);
#[derive(Clone)]
pub struct TextField {
    pub style: TextFieldStyle,
    text: String,
    label: String,
    placeholder: String,
    helper: String,
    error: String,
    bounds: Rect,
    active: bool,
    disabled: bool,
    /// seconds since the caret last had a reason to be lit
    blink: f32,
    focus: Spring,
    /// 0 helper .. 1 error
    error_amount: Spring,
    shake: Pulse,
    press: Pulse,
}

impl Default for TextField {
    fn default() -> Self {
        Self {
            style: TextFieldStyle::default(),
            text: String::new(),
            label: String::new(),
            placeholder: String::new(),
            helper: String::new(),
            error: String::new(),
            bounds: Rect::new(0.0, 0.0, 420.0, 124.0),
            active: false,
            disabled: false,
            blink: 0.0,
            focus: Spring::default(),
            error_amount: Spring::default(),
            shake: Pulse::default(),
            press: Pulse::default(),
        }
    }
}

impl TextField {
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    pub fn set_placeholder(&mut self, placeholder: String) {
        self.placeholder = placeholder;
    }

    pub fn set_helper(&mut self, helper: String) {
        self.helper = helper;
    }

    /// A non-empty error replaces the helper, in the danger colour, and shakes
    /// the field once. An empty one brings the helper back.
    pub fn set_error(&mut self, error: String) {
        let fresh = !error.is_empty() && (error != self.error);
        self.error = error;
        if fresh && !self.style.base.reduced_motion {
            self.shake.trigger(1.0);
        }
    }

    pub fn error(&self) -> &str {
        &self.error
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    /// Replaces the text (cut to max_length). Silent.
    pub fn set_text(&mut self, text: &str) {
        self.text.clear();
        self.insert_utf8(text);
        self.blink = 0.0;
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Characters, not bytes.
    pub fn length(&self) -> i32 {
        characters(&self.text)
    }

    pub fn full(&self) -> bool {
        self.style.max_length > 0 && self.length() >= self.style.max_length
    }

    /// Editing without sound, for code. False when nothing changed (the field
    /// is full, or already empty). insert() takes one printable ASCII character
    /// or a UTF-8 string, which goes in as far as it fits.
    pub fn insert(&mut self, c: u8) -> bool {
        // Control characters have no place in a one-line field; bytes above 127
        // are only meaningful as part of a UTF-8 string.
        if c < 0x20 || c == 0x7f || self.full() {
            return false;
        }
        self.text.push(c as char);
        self.blink = 0.0;
        true
    }

    pub fn insert_utf8(&mut self, utf8: &str) -> bool {
        let mut changed = false;
        let mut at: usize = 0;
        while at < utf8.len() && !self.full() {
            let mut next = at + 1;
            while next < utf8.len() && continuation(utf8.as_bytes()[next]) {
                next += 1;
            }
            if utf8.as_bytes()[at] >= 0x20 && utf8.as_bytes()[at] != 0x7f {
                self.text.push_str(&utf8[at..at + (next - at)]);
                changed = true;
            }
            at = next;
        }
        if changed {
            self.blink = 0.0;
        }
        changed
    }

    pub fn backspace(&mut self) -> bool {
        if self.text.is_empty() {
            return false;
        }
        drop_last(&mut self.text);
        self.blink = 0.0;
        true
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.blink = 0.0;
    }

    /// Editing with the component's voice, for a keyboard: the type and erase
    /// cues, and a soft refusal when the field is full or empty.
    pub fn insert_feedback(&mut self, c: u8, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if !self.insert(c) {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                &mut self.shake,
                x,
            );
        }
        // A little higher with every character: a line being typed sounds like
        // it is going somewhere.
        let along = if self.style.max_length > 0 {
            self.length() as f32 / self.style.max_length as f32
        } else {
            0.5
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.type_,
            x,
            lerp(0.96, 1.08, clamp01(along)),
            1.0,
        );
        Event::Changed
    }

    pub fn backspace_feedback(&mut self, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if !self.backspace() {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                &mut self.shake,
                x,
            );
        }
        play_cue(feedback, &self.style.base, self.style.erase, x, 1.0, 1.0);
        Event::Changed
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The height the label, the field and the helper line need together.
    pub fn preferred_height(&self) -> f32 {
        let mut height = self.style.field_height;
        if !self.label.is_empty() {
            height += self.style.label_size + self.style.label_gap;
        }
        if !self.helper.is_empty() || !self.error.is_empty() {
            height += self.style.helper_gap + self.style.helper_size * 1.2;
        }
        height
    }

    /// Where the field itself is, inside the bounds.
    pub fn field_rect(&self) -> Rect {
        let top = if self.label.is_empty() {
            0.0
        } else {
            self.style.label_size + self.style.label_gap
        };
        Rect::new(
            self.bounds.x,
            self.bounds.y + top,
            self.bounds.w,
            self.style.field_height,
        )
    }

    pub fn set_active(&mut self, active: bool) {
        if active && !self.active {
            self.blink = 0.0;
        }
        self.active = active;
    }

    /// Confirm is activated (refused when disabled); back is cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if input.is_pressed(Action::Confirm) {
            if self.disabled {
                return refuse(feedback, &self.style.base, input, &mut self.shake, x);
            }
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            return Event::Activated;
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
        self.blink += dt;
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, 18.0);
        self.error_amount.target = if self.error.is_empty() { 0.0 } else { 1.0 };
        self.error_amount.update(dt, 16.0);
        self.shake.update(dt, 7.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let focus = self.focus.value;
        let wrong = self.error_amount.value;
        let ink = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        list.push_transform(
            1.0,
            0.0,
            0.0,
            shake(self.shake.value, canvas.time, 9.0, 9.0),
            0.0,
        );
        list.push_opacity(if self.disabled { 0.45 } else { 1.0 });
        if !self.label.is_empty() {
            let baseline = self.bounds.y + self.style.label_size * 0.82;
            let mut room = self.bounds.w;
            if self.style.counter && self.style.max_length > 0 {
                let count = format!("{} / {}", self.length(), self.style.max_length);
                let size = self.style.label_size * 0.9;
                let width = paint.label(
                    &count,
                    self.bounds.x + self.bounds.w,
                    baseline,
                    size,
                    if self.full() {
                        mix(quiet, theme.warning, 0.8)
                    } else {
                        quiet
                    },
                    Align::Right,
                );
                room -= width + 18.0;
            }
            paint.label(
                &fit_label(&paint, &self.label, self.style.label_size, room),
                self.bounds.x,
                baseline,
                self.style.label_size,
                mix(quiet, ink, focus),
                Align::Left,
            );
        }
        let field = self.field_rect();
        let line = theme.underline_fields;
        let room = field.w - (if line { 14.0 } else { 46.0 });
        // The mask falls back to an asterisk in faces that have no bullet.
        let face = body_face(canvas.fonts, theme);
        let has_mask = !face.is_empty() && face.has_glyph(first_codepoint(&self.style.mask));
        let value = self.shown(&paint, room, if has_mask { &self.style.mask } else { "*" });
        let lit = self.style.caret_period <= 0.0
            || self.style.base.reduced_motion
            || self.blink % self.style.caret_period < self.style.caret_period * 0.5;
        let mut look = Look {
            focus,
            press: self.press.value,
            ..Look::default()
        };
        if !line && focus_frame_goes_under(theme) {
            // Painter::field draws its ring last; here it must come first.
            focus_frame(canvas, theme, field, theme.radius.min(12.0), focus, true);
            look.focus = 0.0;
        }
        paint.field(field, &value, self.active && !self.disabled && lit, look);
        if self.text.is_empty() && !self.placeholder.is_empty() {
            // Painter::field puts ink on a white face in the bevel and hard looks.
            let white =
                !line && (theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Hard);
            let faint = if white {
                Painter::on(theme.light).with_alpha(0.5)
            } else if line {
                quiet
            } else {
                theme.text_muted
            };
            // It steps aside for the caret instead of sitting under it.
            let x = field.x + (if line { 2.0 } else { 20.0 }) + 12.0 * focus;
            paint.body(
                &fit_body(&paint, &self.placeholder, TEXT_SIZE, room - 12.0),
                x,
                field.cy() + TEXT_SIZE * 0.35,
                TEXT_SIZE,
                faint,
                Align::Left,
            );
        }
        if wrong > 0.01 {
            let danger = theme.danger.with_alpha(wrong);
            if line {
                list.rounded_rect(
                    Rect::new(field.x, field.y + field.h - 4.0, field.w, 4.0),
                    0.0,
                    danger,
                );
            } else {
                paint.stroke(field, theme.radius.min(12.0), theme.border.max(2.5), danger);
            }
        }
        let baseline = field.y + field.h + self.style.helper_gap + self.style.helper_size * 0.82;
        if !self.error.is_empty() {
            paint.body(
                &fit_body(&paint, &self.error, self.style.helper_size, self.bounds.w),
                self.bounds.x,
                baseline,
                self.style.helper_size,
                theme.danger.with_alpha(wrong),
                Align::Left,
            );
        }
        if !self.helper.is_empty() && wrong < 0.99 {
            paint.body(
                &fit_body(&paint, &self.helper, self.style.helper_size, self.bounds.w),
                self.bounds.x,
                baseline,
                self.style.helper_size,
                quiet.with_alpha(1.0 - wrong),
                Align::Left,
            );
        }
        list.pop_opacity();
        list.pop_transform();
    }

    fn shown(&self, paint: &Painter<'_>, room: f32, mask: &str) -> String {
        let mut display = self.text.clone();
        if self.style.password {
            display.clear();
            {
                let mut i: i32 = 0;
                let count = self.length();
                while i < count {
                    display.push_str(mask);
                    i += 1;
                }
            }
        }
        while !display.is_empty() && paint.body_width(&display, TEXT_SIZE) > room {
            drop_first(&mut display);
        }
        display
    }
}

/// Painter::field sets its text at this size; the field measures with it.
const TEXT_SIZE: f32 = 24.0;
fn continuation(c: u8) -> bool {
    c as i32 & 0xc0 == 0x80
}

fn characters(text: &str) -> i32 {
    let mut count: i32 = 0;
    for c in text.bytes() {
        count += if continuation(c) { 0 } else { 1 };
    }
    count
}

fn drop_last(text: &mut String) {
    while !text.is_empty() && continuation(text.as_bytes()[text.len() - 1]) {
        text.pop();
    }
    if !text.is_empty() {
        text.pop();
    }
}

fn drop_first(text: &mut String) {
    let mut next: usize = 1;
    while next < text.len() && continuation(text.as_bytes()[next]) {
        next += 1;
    }
    text.drain(..next);
}

/// The first code point of a UTF-8 string (0 when it is empty or malformed).
fn first_codepoint(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let byte = |i: usize| -> u32 {
        if i < text.len() {
            text.as_bytes()[i] as u32
        } else {
            0
        }
    };
    let lead = byte(0);
    if lead < 0x80 {
        return lead;
    }
    if lead & 0xe0 == 0xc0 {
        return (lead & 0x1f) << 6 | byte(1) & 0x3f;
    }
    if lead & 0xf0 == 0xe0 {
        return (lead & 0x0f) << 12 | (byte(1) & 0x3f) << 6 | byte(2) & 0x3f;
    }
    if lead & 0xf8 == 0xf0 {
        return (lead & 0x07) << 18
            | (byte(1) & 0x3f) << 12
            | (byte(2) & 0x3f) << 6
            | byte(3) & 0x3f;
    }
    0
}

/// The face Painter::body draws with in this theme, or null for the built-in
/// bitmap letters, which have no symbols at all.
fn body_face(fonts: &Fonts, theme: &Theme) -> Rc<Font> {
    match theme.label {
        FontRole::Pixel => fonts.pixel.font.clone(),
        FontRole::Hand => {
            if !fonts.hand.font.is_empty() {
                fonts.hand.font.clone()
            } else {
                fonts.regular.font.clone()
            }
        }
        FontRole::Mono => fonts.mono.font.clone(),
        _ => fonts.regular.font.clone(),
    }
}
