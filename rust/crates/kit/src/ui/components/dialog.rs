// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Dialog, a modal question with one to three answers.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::components::overlay::{
    StatusKind, draw_overlay_panel, draw_status_icon, wrap_body, wrap_heading,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct DialogButton {
    pub label: String,
    pub kind: ButtonKind,
    /// Drawn filled in the theme's danger colour, and never where the focus
    /// opens while the dialog has another button.
    pub destructive: bool,
}

impl Default for DialogButton {
    fn default() -> Self {
        Self {
            label: String::new(),
            kind: ButtonKind::Secondary,
            destructive: false,
        }
    }
}

#[derive(Clone)]
pub struct DialogContent {
    pub icon: StatusKind,
    pub title: String,
    /// wrapped; '\n' starts a new line
    pub body: String,
    /// one to three; an empty list gets "OK"
    pub buttons: Vec<DialogButton>,
    /// where the focus opens (see destructive)
    pub default_button: i32,
}

impl Default for DialogContent {
    fn default() -> Self {
        Self {
            icon: StatusKind::None,
            title: String::new(),
            body: String::new(),
            buttons: Vec::new(),
            default_button: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DialogButtons {
    /// side by side
    #[default]
    Row,
    /// one under the other, each as wide as the dialog
    Stacked,
}

impl DialogButtons {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Row, Self::Stacked];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DialogAlign {
    #[default]
    Center,
    /// near the bottom edge, like a sheet
    Bottom,
}

impl DialogAlign {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Center, Self::Bottom];
}

#[derive(Clone, Copy)]
pub struct DialogStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub width: f32,
    /// between the panel's edge and its content
    pub padding: f32,
    /// 0 hides the icon whatever the content says
    pub icon_size: f32,
    /// between icon, title and body
    pub gap: f32,
    /// Painter::button sets its label at 24
    pub button_height: f32,
    pub button_gap: f32,
    /// row: 0 shares the width equally; stacked: 0 is full width
    pub button_width: f32,
    /// DialogAlign::bottom: distance from the bounds' lower edge
    pub bottom_margin: f32,
    pub title_size: f32,
    pub body_size: f32,
    /// line height of the body, in body sizes
    pub body_line: f32,
    pub title_lines: i32,
    pub body_lines: i32,
    pub buttons: DialogButtons,
    pub align: DialogAlign,
    /// icon on top, text centred; false: icon leading, text left
    pub centered: bool,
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
    /// confirm closes the dialog
    pub close_on_activate: bool,
    /// back closes it; false refuses softly
    pub dismissable: bool,
}

impl Default for DialogStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            width: 760.0,
            padding: 44.0,
            icon_size: 64.0,
            gap: 18.0,
            button_height: 64.0,
            button_gap: 16.0,
            button_width: 0.0,
            bottom_margin: 72.0,
            title_size: 36.0,
            body_size: 25.0,
            body_line: 1.45,
            title_lines: 2,
            body_lines: 6,
            buttons: DialogButtons::Row,
            align: DialogAlign::Center,
            centered: true,
            frosted: true,
            frost: 0.55,
            scrim: 0.55,
            scrim_color: Color::new(0.0, 0.0, 0.0, 1.0),
            enter_scale: 0.9,
            enter_rise: 28.0,
            exit_speed: 1.8,
            close_on_activate: true,
            dismissable: true,
        }
    }
}

#[derive(Clone, Default)]
pub struct DialogLayout {
    pub panel: Rect,
    pub title: Vec<String>,
    pub body: Vec<String>,
    pub icon_cx: f32,
    pub icon_cy: f32,
    /// left edge, or the centre when centred
    pub text_x: f32,
    /// relative to the panel
    pub title_top: f32,
    pub body_top: f32,
    pub buttons_top: f32,
}

impl DialogLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        panel: Rect::DEFAULT,
        title: Vec::new(),
        body: Vec::new(),
        icon_cx: 0.0,
        icon_cy: 0.0,
        text_x: 0.0,
        title_top: 0.0,
        body_top: 0.0,
        buttons_top: 0.0,
    };
}

/// A modal: a scrim, a panel that springs in, a question and its answers.
/// While it is open it should receive every input.
///
///   ui::Dialog dialog;
///   dialog.style.theme = theme;
///   dialog.open({ui::StatusKind::danger, "Delete the save?", "This cannot be undone.",
///                {{"Cancel"}, {"Delete", ui::ButtonKind::primary, true}}}, feedback);
///   ...
///   if (dialog.is_open())
///   {
///       const ui::Event event = dialog.handle(input, feedback);
///       if (event == ui::Event::activated && dialog.choice() == 1) erase();
///   }
///   dialog.update(dt);
///   dialog.draw(canvas); // last, so it is on top
#[derive(Clone)]
pub struct Dialog {
    pub style: DialogStyle,
    content: DialogContent,
    bounds: Rect,
    open: bool,
    focus: i32,
    choice: i32,
    fade: Spring,
    pop: Bounce,
    highlight: Highlight,
    press: Pulse,
}

impl Default for Dialog {
    fn default() -> Self {
        Self {
            style: DialogStyle::default(),
            content: DialogContent::default(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            open: false,
            focus: 0,
            choice: -1,
            fade: Spring::default(),
            pop: Bounce::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
        }
    }
}

impl Dialog {
    pub fn set_content(&mut self, content: DialogContent) {
        self.content = content;
        if self.content.buttons.is_empty() {
            self.content.buttons.push(DialogButton {
                label: "OK".to_string(),
                kind: ButtonKind::Primary,
                destructive: false,
            });
        }
        if self.content.buttons.len() > MAX_BUTTONS as usize {
            self.content
                .buttons
                .resize_with(MAX_BUTTONS as usize, Default::default);
        }
        self.focus = self.focus.max(0).min(self.count() - 1);
        self.retarget(true);
    }

    pub fn content(&self) -> &DialogContent {
        &self.content
    }

    /// The area the scrim covers and the panel is placed in: the whole canvas
    /// unless you say otherwise.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens with the focus on the default button and plays sounds.open.
    pub fn open(&mut self, feedback: &mut Feedback) {
        if self.content.buttons.is_empty() {
            let content = core::mem::take(&mut self.content);
            self.set_content(content);
        }
        if !self.visible() {
            self.fade.snap(0.0);
            self.pop.snap(0.0);
        }
        self.open = true;
        self.choice = -1;
        self.press.value = 0.0;
        self.focus = self.first_focus();
        self.retarget(true);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    pub fn open_content(&mut self, content: DialogContent, feedback: &mut Feedback) {
        self.set_content(content);
        self.open(feedback);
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

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32) {
        self.focus = index.max(0).min(self.count() - 1);
        self.retarget(true);
    }

    /// The button confirm was pressed on; -1 until then and after a cancel.
    pub fn choice(&self) -> i32 {
        self.choice
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open {
            return Event::None;
        }
        let row = self.style.buttons == DialogButtons::Row;
        let before = if row { Direction::Left } else { Direction::Up };
        let after = if row {
            Direction::Right
        } else {
            Direction::Down
        };
        let left = self.bounds.cx() - self.panel_width() * 0.5 + self.style.padding;
        let x = left + self.button_rect(self.focus).cx();
        if input.nav == before || input.nav == after {
            let next = self.focus + (if input.nav == after { 1 } else { -1 });
            if next < 0 || next >= self.count() {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.focus = next;
            self.retarget(false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                left + self.button_rect(self.focus).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            self.choice = self.focus;
            self.press.trigger(1.0);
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
            // The answer's own cue is the goodbye: no second sound on top of it.
            if self.style.close_on_activate {
                self.open = false;
            }
            return Event::Activated;
        }
        if input.is_pressed(Action::Back) {
            if !self.style.dismissable {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.choice = -1;
            self.close(feedback);
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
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
        // The knobs may have changed since the last frame: follow them.
        self.retarget(false);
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
        let at = self.layout(canvas);
        let panel = at.panel;
        let still = self.style.base.reduced_motion;
        let pop = self.pop.value;
        let scale = if still {
            1.0
        } else {
            lerp(self.style.enter_scale, 1.0, pop)
        };
        let rise = if still {
            0.0
        } else {
            self.style.enter_rise * (1.0 - pop)
        };
        // A bottom dialog grows out of the edge it sits on.
        let origin_y = if self.style.align == DialogAlign::Center {
            panel.cy()
        } else {
            panel.y + panel.h
        };
        list.push_opacity(clamp01(fade * 1.5));
        list.push_transform(scale, panel.cx(), origin_y, 0.0, rise);
        draw_overlay_panel(
            canvas,
            theme,
            panel,
            self.style.frosted,
            self.style.frost,
            -1.0,
        );
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.has_icon() {
            // The icon lands a touch after the panel, with the spring's own bounce.
            let grow = if still { 1.0 } else { lerp(0.55, 1.0, pop) };
            list.push_transform(grow, panel.x + at.icon_cx, panel.y + at.icon_cy, 0.0, 0.0);
            draw_status_icon(
                canvas,
                theme,
                self.content.icon,
                panel.x + at.icon_cx,
                panel.y + at.icon_cy,
                self.style.icon_size,
            );
            list.pop_transform();
        }
        let align = if self.style.centered {
            Align::Center
        } else {
            Align::Left
        };
        let text_x = panel.x + at.text_x;
        for i in 0..at.title.len() {
            let top = panel.y + at.title_top + i as f32 * self.style.title_size * TITLE_LINE;
            paint.heading_color(
                &at.title[i],
                text_x,
                top + self.style.title_size * 0.88,
                self.style.title_size,
                theme.text,
                align,
            );
        }
        for i in 0..at.body.len() {
            let top =
                panel.y + at.body_top + i as f32 * self.style.body_size * self.style.body_line;
            paint.body(
                &at.body[i],
                text_x,
                top + self.style.body_size * 0.95,
                self.style.body_size,
                theme.text_muted,
                align,
            );
        }
        // A destructive answer is the same button in a theme whose main colour
        // is the danger colour: every surface construction keeps working.
        let mut alarm = *theme;
        alarm.primary = theme.danger;
        alarm.on_primary = Painter::on(theme.danger);
        let alarm_paint = Painter::new(list, canvas.fonts, &alarm, canvas.glass);
        let block_x = panel.x + self.style.padding;
        let block_y = panel.y + at.buttons_top;
        let n = self.content.buttons.len() as i32;
        for i in 0..n {
            let button = &self.content.buttons[i as usize];
            let local = self.button_rect(i);
            let r = Rect::new(block_x + local.x, block_y + local.y, local.w, local.h);
            let look = Look {
                press: if i == self.choice {
                    clamp01(self.press.value)
                } else {
                    0.0
                },
                ..Look::default()
            };
            let label = fit_label(&paint, &button.label, 24.0, r.w - 28.0);
            if button.destructive {
                alarm_paint.button(r, &label, ButtonKind::Primary, look);
            } else {
                paint.button(r, &label, button.kind, look);
            }
        }
        // One ring that glides between the answers, kept in the block's space.
        list.push_transform(1.0, 0.0, 0.0, block_x, block_y);
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        self.highlight.draw(canvas, &self.style.base, ring, 1.0);
        list.pop_transform();
        list.pop_transform();
        list.pop_opacity();
    }

    /// Where the panel rests. Its height follows the text, so it needs fonts.
    pub fn panel_rect(&self, canvas: &Canvas<'_>) -> Rect {
        self.layout(canvas).panel
    }

    fn count(&self) -> i32 {
        (self.content.buttons.len() as i32).max(1)
    }

    fn has_icon(&self) -> bool {
        self.content.icon != StatusKind::None && self.style.icon_size > 0.0
    }

    fn inner_width(&self) -> f32 {
        (self.panel_width() - 2.0 * self.style.padding).max(40.0)
    }

    fn panel_width(&self) -> f32 {
        self.style
            .width
            .min(self.bounds.w - 2.0 * SIDE_MARGIN)
            .max(120.0)
    }

    /// A button's rectangle relative to the top-left of the button block.
    fn button_rect(&self, index: i32) -> Rect {
        let inner = self.inner_width();
        let n = self.count() as f32;
        let at = index as f32;
        if self.style.buttons == DialogButtons::Stacked {
            let width = if self.style.button_width > 0.0 {
                self.style.button_width.min(inner)
            } else {
                inner
            };
            let x = if self.style.centered {
                (inner - width) * 0.5
            } else {
                inner - width
            };
            return Rect::new(
                x,
                at * (self.style.button_height + self.style.button_gap),
                width,
                self.style.button_height,
            );
        }
        let share = (inner - (n - 1.0) * self.style.button_gap) / n;
        let width = if self.style.button_width > 0.0 {
            self.style.button_width.min(share)
        } else {
            share
        };
        let total = n * width + (n - 1.0) * self.style.button_gap;
        // A centred dialog centres its answers; a leading one ends the row on the
        // right, where the eye finishes reading.
        let x = if self.style.centered {
            (inner - total) * 0.5
        } else {
            inner - total
        };
        Rect::new(
            x + at * (width + self.style.button_gap),
            0.0,
            width,
            self.style.button_height,
        )
    }

    fn buttons_height(&self) -> f32 {
        if self.style.buttons == DialogButtons::Row {
            return self.style.button_height;
        }
        let n = self.count() as f32;
        n * self.style.button_height + (n - 1.0) * self.style.button_gap
    }

    fn first_focus(&self) -> i32 {
        let n = self.content.buttons.len() as i32;
        if n == 0 {
            return 0;
        }
        let wanted = self.content.default_button.max(0).min(n - 1);
        if !self.content.buttons[wanted as usize].destructive {
            return wanted;
        }
        for i in 0..n {
            if !self.content.buttons[i as usize].destructive {
                return i;
            }
        }
        wanted
    }

    fn retarget(&mut self, snap: bool) {
        let target = self.button_rect(self.focus);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn layout(&self, canvas: &Canvas<'_>) -> DialogLayout {
        let theme = &self.style.base.theme;
        let paint = Painter::new(canvas.list, canvas.fonts, theme, 0);
        let mut out = DialogLayout::default();
        let width = self.panel_width();
        let inner = self.inner_width();
        let icon = self.has_icon();
        let leading = icon && !self.style.centered;
        let indent = if leading {
            self.style.icon_size + self.style.gap * 1.3
        } else {
            0.0
        };
        let text_width = (inner - indent).max(40.0);
        if !self.content.title.is_empty() {
            out.title = wrap_heading(
                canvas,
                theme,
                &self.content.title,
                self.style.title_size,
                text_width,
                self.style.title_lines,
            );
        }
        if !self.content.body.is_empty() {
            out.body = wrap_body(
                &paint,
                &self.content.body,
                self.style.body_size,
                text_width,
                self.style.body_lines,
            );
        }
        let mut y = self.style.padding;
        if self.style.centered {
            out.text_x = width * 0.5;
            if icon {
                out.icon_cx = width * 0.5;
                out.icon_cy = y + self.style.icon_size * 0.5;
                y += self.style.icon_size + self.style.gap;
            }
        } else {
            out.text_x = self.style.padding + indent;
            out.icon_cx = self.style.padding + self.style.icon_size * 0.5;
            out.icon_cy = self.style.padding + self.style.icon_size * 0.5;
        }
        out.title_top = y;
        y += out.title.len() as f32 * self.style.title_size * TITLE_LINE;
        if !out.title.is_empty() && !out.body.is_empty() {
            y += self.style.gap * 0.55;
        }
        out.body_top = y;
        y += out.body.len() as f32 * self.style.body_size * self.style.body_line;
        if leading {
            y = y.max(self.style.padding + self.style.icon_size);
        }
        y += self.style.padding * 0.8;
        out.buttons_top = y;
        y += self.buttons_height() + self.style.padding;
        let top = if self.style.align == DialogAlign::Center {
            self.bounds.cy() - y * 0.5
        } else {
            self.bounds.y + self.bounds.h - self.style.bottom_margin - y
        };
        out.panel = Rect::new(self.bounds.cx() - width * 0.5, top, width, y);
        out
    }
}

const MAX_BUTTONS: i32 = 3;
/// line height of the title, in title sizes
const TITLE_LINE: f32 = 1.22;
const SIDE_MARGIN: f32 = 48.0;
