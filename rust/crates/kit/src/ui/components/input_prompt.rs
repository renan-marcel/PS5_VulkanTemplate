// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: InputPrompt, the "enter a name" overlay.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::components::keyboard::{Keyboard, KeyboardShift};
use crate::ui::components::overlay::{draw_overlay_panel, wrap_heading};
use crate::ui::components::text_field::TextField;
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::string::String;
use alloc::string::ToString;

#[derive(Clone)]
pub struct InputPromptStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub width: f32,
    /// between the panel's edge and its content
    pub padding: f32,
    /// between the title, the field, the keys and the buttons
    pub gap: f32,
    pub key_height: f32,
    pub key_gap: f32,
    /// Painter::button sets its label at 24
    pub button_height: f32,
    pub button_width: f32,
    pub button_gap: f32,
    pub title_size: f32,
    /// a Cancel / Done row under the keys
    pub buttons: bool,
    pub done_label: String,
    pub cancel_label: String,
    /// the blurred screen behind (needs canvas.glass), else solid
    pub frosted: bool,
    /// how much surface colour covers the frost
    pub frost: f32,
    /// opacity of the veil over the screen
    pub scrim: f32,
    pub scrim_color: Color,
    /// the panel grows from this
    pub enter_scale: f32,
    /// ... and rises this far
    pub enter_rise: f32,
    /// leaving is this much quicker than arriving
    pub exit_speed: f32,
    /// characters; 0 for no limit
    pub max_length: i32,
    /// the field shows masks
    pub password: bool,
    /// Done accepts an empty text
    pub allow_empty: bool,
    /// spaces at the end are removed on Done
    pub trim: bool,
    /// shift is armed while the text is empty
    pub auto_capital: bool,
    pub empty_error: String,
}

impl Default for InputPromptStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            width: 900.0,
            padding: 36.0,
            gap: 20.0,
            key_height: 58.0,
            key_gap: 8.0,
            button_height: 56.0,
            button_width: 190.0,
            button_gap: 16.0,
            title_size: 34.0,
            buttons: true,
            done_label: "Done".to_string(),
            cancel_label: "Cancel".to_string(),
            frosted: true,
            frost: 0.6,
            scrim: 0.55,
            scrim_color: Color::new(0.0, 0.0, 0.0, 1.0),
            enter_scale: 0.94,
            enter_rise: 26.0,
            exit_speed: 1.8,
            max_length: 0,
            password: false,
            allow_empty: false,
            trim: true,
            auto_capital: true,
            empty_error: "Type something first".to_string(),
        }
    }
}

/// The overlay most screens want when they need a line of text: a title, a
/// TextField, a Keyboard and Done / Cancel on a modal panel. It composes the
/// other components; `field` and `keyboard` are public so everything about
/// them stays adjustable (label, placeholder, helper, layouts, bindings, the
/// highlight). Each frame the prompt gives both its theme, sounds and the
/// knobs it owns (max_length, password, key size, auto_capital).
///
///   ui::InputPrompt prompt;
///   prompt.style.theme = theme;
///   prompt.style.max_length = 16;
///   prompt.set_title("Name this save");
///   prompt.field.set_placeholder("Untitled");
///   prompt.keyboard.style.bindings = ui::KeyboardBindings::standard();
///   prompt.open(feedback, save.name);
///   ...
///   if (prompt.is_open())
///   {
///       const ui::Event event = prompt.handle(input, feedback);
///       if (event == ui::Event::activated) save.name = prompt.text();
///   }
///   prompt.update(dt);
///   prompt.draw(overlay); // last, so it is on top
#[derive(Clone)]
pub struct InputPrompt {
    pub style: InputPromptStyle,
    pub field: TextField,
    pub keyboard: Keyboard,
    title: String,
    bounds: Rect,
    open: bool,
    on_buttons: bool,
    /// 0 Cancel, 1 Done
    button: i32,
    pressed: i32,
    fade: Spring,
    pop: Bounce,
    buttons_focus: Spring,
    /// the ring on the Cancel / Done row
    highlight: Highlight,
    press: Pulse,
}

impl Default for InputPrompt {
    fn default() -> Self {
        Self {
            style: InputPromptStyle::default(),
            field: TextField::default(),
            keyboard: Keyboard::default(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            open: false,
            on_buttons: false,
            button: 1,
            pressed: -1,
            fade: Spring::default(),
            pop: Bounce::default(),
            buttons_focus: Spring::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
        }
    }
}

impl InputPrompt {
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    /// The area the scrim covers and the panel is centred in: the whole
    /// canvas unless you say otherwise.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens on the keys with `initial` in the field and plays sounds.open.
    pub fn open(&mut self, feedback: &mut Feedback, initial: &str) {
        self.sync();
        if !self.visible() {
            self.fade.snap(0.0);
            self.pop.snap(0.0);
        }
        self.open = true;
        self.on_buttons = false;
        self.button = DONE;
        self.pressed = -1;
        self.press.value = 0.0;
        self.field.set_text(initial);
        self.field.set_error("".to_string());
        self.keyboard.set_layout(0);
        self.keyboard.set_shift(KeyboardShift::Off);
        self.keyboard.set_length(self.field.length());
        self.place();
        // The middle of the board is the shortest way to anywhere.
        let rows = if self.keyboard.layouts().is_empty() {
            0
        } else {
            self.keyboard.layouts()[self.keyboard.layout() as usize]
                .rows
                .len() as i32
        };
        self.keyboard.set_focus(rows / 2, 4, true);
        self.keyboard.enter();
        self.highlight.snap(self.button_rect(self.button));
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes and plays sounds.close. Does nothing when already closed.
    pub fn close(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.open = false;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes without a sound or an exit animation (a screen change).
    pub fn dismiss(&mut self) {
        self.open = false;
        self.fade.snap(0.0);
        self.pop.snap(0.0);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Still on screen: open, or animating out.
    pub fn visible(&self) -> bool {
        self.open || self.fade.value > 0.004
    }

    /// The text as it stands; after Event::activated, the answer.
    pub fn text(&self) -> &str {
        self.field.text()
    }

    /// True while the focus is on the Cancel / Done row.
    pub fn on_buttons(&self) -> bool {
        self.on_buttons
    }

    /// activated: Done with a text the prompt accepts (it closes). cancelled:
    /// back or Cancel (it closes). changed: the text changed. refused: Done on
    /// an empty text, a full field, an edge.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open {
            return Event::None;
        }
        if input.is_pressed(Action::Back) {
            return self.cancel(feedback);
        }
        if !self.on_buttons {
            self.keyboard.set_length(self.field.length());
            let event = self.keyboard.handle(input, feedback);
            let mut edited = false;
            for _ in 0..self.keyboard.erased() {
                edited = self.field.backspace() || edited;
            }
            if !self.keyboard.typed().is_empty() {
                edited = self.field.insert_utf8(self.keyboard.typed()) || edited;
            }
            if edited {
                // Typing answers the complaint about an empty text.
                self.field.set_error("".to_string());
                self.keyboard.set_length(self.field.length());
                return Event::Changed;
            }
            if event == Event::Activated {
                return self.submit(feedback);
            }
            if event == Event::None && self.keyboard.exit() == Direction::Down && self.style.buttons
            {
                self.on_buttons = true;
                self.button = DONE;
                self.highlight.snap(self.button_rect(self.button));
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    self.button_rect(self.button).cx(),
                    0.94,
                    1.0,
                );
                return Event::Moved;
            }
            return event;
        }
        let x = self.button_rect(self.button).cx();
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = self.button + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(CANCEL..=DONE).contains(&next) {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.button = next;
            self.highlight.target(self.button_rect(self.button));
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.button_rect(self.button).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.nav == Direction::Up {
            self.on_buttons = false;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                1.04,
                1.0,
            );
            return Event::Moved;
        }
        if input.nav == Direction::Down {
            return refuse(
                feedback,
                &self.style.base,
                input,
                self.highlight.refusal(),
                x,
            );
        }
        if input.is_pressed(Action::Confirm) {
            return if self.button == DONE {
                self.submit(feedback)
            } else {
                self.cancel(feedback)
            };
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.place();
        let omega = self.style.base.omega();
        if self.open {
            self.fade.target = 1.0;
            self.fade.update(dt, omega * 1.2);
            self.pop.target = 1.0;
            self.pop.update(dt, omega, self.style.base.damping());
        } else {
            // Leaving is quicker and never bounces: the player has moved on.
            let out = omega * self.style.exit_speed.max(0.1);
            self.fade.target = 0.0;
            self.fade.update(dt, out);
            self.pop.target = 0.0;
            self.pop.update(dt, out, 1.0);
        }
        self.field.set_active(self.open);
        self.keyboard.set_active(self.open && !self.on_buttons);
        self.field.update(dt);
        self.keyboard.update(dt);
        self.buttons_focus.target = if self.open && self.on_buttons {
            1.0
        } else {
            0.0
        };
        self.buttons_focus.update(dt, 18.0);
        self.highlight.target(self.button_rect(self.button));
        self.highlight.update(dt, &self.style.base);
        self.press.update(dt, 7.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.visible() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let fade = clamp01(self.fade.value);
        list.rounded_rect(
            self.bounds,
            0.0,
            self.style.scrim_color.with_alpha(self.style.scrim * fade),
        );
        let panel = self.panel_rect();
        let still = self.style.base.reduced_motion;
        let pop = self.pop.value;
        list.push_opacity(clamp01(fade * 1.5));
        list.push_transform(
            if still {
                1.0
            } else {
                lerp(self.style.enter_scale, 1.0, pop)
            },
            panel.cx(),
            panel.cy(),
            0.0,
            if still {
                0.0
            } else {
                self.style.enter_rise * (1.0 - pop)
            },
        );
        draw_overlay_panel(
            canvas,
            theme,
            panel,
            self.style.frosted,
            self.style.frost,
            -1.0,
        );
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let inner = panel.w - 2.0 * self.style.padding;
        if !self.title.is_empty() {
            let title = wrap_heading(canvas, theme, &self.title, self.style.title_size, inner, 1);
            if !title.is_empty() {
                paint.heading_color(
                    &title[0],
                    panel.x + self.style.padding,
                    panel.y + self.style.padding + self.style.title_size * 0.88,
                    self.style.title_size,
                    theme.text,
                    Align::Left,
                );
            }
        }
        self.field.draw(canvas);
        self.keyboard.draw(canvas);
        if self.style.buttons {
            for i in CANCEL..=DONE {
                let r = self.button_rect(i);
                let look = Look {
                    press: if i == self.pressed {
                        clamp01(self.press.value)
                    } else {
                        0.0
                    },
                    ..Look::default()
                };
                let label = if i == DONE {
                    &self.style.done_label
                } else {
                    &self.style.cancel_label
                };
                paint.button(
                    r,
                    &fit_label(&paint, label, 24.0, r.w - 28.0),
                    if i == DONE {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    },
                    look,
                );
            }
            // One ring that glides between the two answers.
            let ring = HighlightStyle {
                kind: HighlightKind::Ring,
                ..HighlightStyle::default()
            };
            self.highlight.draw(
                canvas,
                &self.style.base,
                ring,
                clamp01(self.buttons_focus.value),
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// Where the panel rests.
    pub fn panel_rect(&self) -> Rect {
        let width = self
            .style
            .width
            .min(self.bounds.w - 2.0 * SIDE_MARGIN)
            .max(200.0);
        let mut height = 2.0 * self.style.padding
            + self.field.preferred_height()
            + self.style.gap
            + self.keyboard.preferred_height();
        if !self.title.is_empty() {
            height += self.style.title_size * TITLE_LINE + self.style.gap * 0.6;
        }
        if self.style.buttons {
            height += self.style.gap + self.style.button_height;
        }
        Rect::new(
            self.bounds.cx() - width * 0.5,
            self.bounds.cy() - height * 0.5,
            width,
            height,
        )
    }

    fn sync(&mut self) {
        self.field.style.base.theme = self.style.base.theme;
        // The focus is on the keys: the field shows a caret, not a second ring.
        // (TextField has no knob for that; a clear focus colour does it.)
        self.field.style.base.theme.focus.a = 0.0;
        self.field.style.base.sounds = self.style.base.sounds;
        self.field.style.base.reduced_motion = self.style.base.reduced_motion;
        self.field.style.max_length = self.style.max_length;
        self.field.style.password = self.style.password;
        self.field.style.on_page = false;
        self.keyboard.style.base.theme = self.style.base.theme;
        self.keyboard.style.base.sounds = self.style.base.sounds;
        // Done and back are the prompt's to answer: it validates first, then
        // plays one sound instead of two.
        self.keyboard.style.base.sounds.activate = Cue::Count;
        self.keyboard.style.base.sounds.cancel = Cue::Count;
        self.keyboard.style.base.reduced_motion = self.style.base.reduced_motion;
        self.keyboard.style.panel = false;
        self.keyboard.style.key_height = self.style.key_height;
        self.keyboard.style.gap = self.style.key_gap;
        self.keyboard.style.max_length = self.style.max_length;
        self.keyboard.style.auto_capital = self.style.auto_capital;
        self.keyboard.style.exits = EdgeExits::default();
        self.keyboard.style.exits.down = self.style.buttons;
    }

    fn place(&mut self) {
        let panel = self.panel_rect();
        let inner = panel.w - 2.0 * self.style.padding;
        let mut y = panel.y + self.style.padding;
        if !self.title.is_empty() {
            y += self.style.title_size * TITLE_LINE + self.style.gap * 0.6;
        }
        let field_height = self.field.preferred_height();
        self.field.set_bounds(Rect::new(
            panel.x + self.style.padding,
            y,
            inner,
            field_height,
        ));
        y += field_height + self.style.gap;
        self.keyboard.set_bounds(Rect::new(
            panel.x + self.style.padding,
            y,
            inner,
            self.keyboard.preferred_height(),
        ));
    }

    fn button_rect(&self, index: i32) -> Rect {
        let panel = self.panel_rect();
        let inner = panel.w - 2.0 * self.style.padding;
        let width = self
            .style
            .button_width
            .min((inner - self.style.button_gap) * 0.5);
        let total = 2.0 * width + self.style.button_gap;
        // The row ends on the right, where the eye finishes reading.
        Rect::new(
            panel.x + panel.w - self.style.padding - total
                + index as f32 * (width + self.style.button_gap),
            panel.y + panel.h - self.style.padding - self.style.button_height,
            width,
            self.style.button_height,
        )
    }

    fn submit(&mut self, feedback: &mut Feedback) -> Event {
        if self.style.trim {
            while !self.field.text().is_empty()
                && self.field.text().as_bytes()[self.field.text().len() - 1] == b' '
            {
                self.field.backspace();
            }
        }
        if self.field.text().is_empty() && !self.style.allow_empty {
            // The field shakes and says why; the prompt stays open.
            self.field.set_error(self.style.empty_error.clone());
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                self.bounds.cx(),
            );
        }
        self.pressed = DONE;
        self.press.trigger(1.0);
        // The answer's own cue is the goodbye: no closing sound on top of it.
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
        }
        self.open = false;
        Event::Activated
    }

    fn cancel(&mut self, feedback: &mut Feedback) -> Event {
        self.pressed = CANCEL;
        self.press.trigger(1.0);
        self.close(feedback);
        Event::Cancelled
    }
}

const SIDE_MARGIN: f32 = 48.0;
/// line height of the title, in title sizes
const TITLE_LINE: f32 = 1.25;
const CANCEL: i32 = 0;
const DONE: i32 = 1;
