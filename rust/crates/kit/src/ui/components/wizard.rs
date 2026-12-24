// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Wizard, the step indicator of a multi-step flow.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone, Default)]
pub struct WizardStep {
    pub label: String,
    /// a quiet second line ("Optional", "2 of 3 chosen")
    pub caption: String,
    /// something in this step needs attention
    pub error: bool,
    /// yours
    pub tag: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum WizardKind {
    /// markers in a row, labels under them
    #[default]
    Horizontal,
    /// markers in a column, labels beside them
    Vertical,
    /// dots and "Step 2 of 5"
    Compact,
}

impl WizardKind {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Horizontal, Self::Vertical, Self::Compact];
}

#[derive(Clone)]
pub struct WizardStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: WizardKind,
    /// a step's marker
    pub marker_size: f32,
    /// the current step's marker is this much larger
    pub current_scale: f32,
    /// thickness of the line that joins the markers
    pub track: f32,
    /// between a marker and its label
    pub label_gap: f32,
    /// vertical: distance between steps (less when they do not fit)
    pub step_height: f32,
    /// compact: a dot
    pub dot_size: f32,
    /// compact: between dots
    pub dot_gap: f32,
    /// compact: the current step's dot is a pill this long
    pub active_width: f32,
    pub label_size: f32,
    pub caption_size: f32,
    pub number_size: f32,
    /// numbers in the markers; false leaves them empty until done
    pub numbers: bool,
    /// labels have no panel under them: use the page's text colours
    pub on_page: bool,
    /// compact: "Step 2 of 5"
    pub step_word: String,
    pub of_word: String,
    /// compact: shown when every step is done
    pub done_text: String,
    /// draw a Back / Next row and let handle() drive the steps
    pub buttons: bool,
    pub button_width: f32,
    pub button_height: f32,
    pub button_gap: f32,
    pub back_label: String,
    pub next_label: String,
    /// the next button on the last step
    pub finish_label: String,
    /// with buttons: edges that hand the focus back to the screen
    pub exits: EdgeExits,
    pub pitch_by_position: bool,
}

impl Default for WizardStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: WizardKind::Horizontal,
            marker_size: 44.0,
            current_scale: 1.16,
            track: 6.0,
            label_gap: 14.0,
            step_height: 84.0,
            dot_size: 12.0,
            dot_gap: 10.0,
            active_width: 36.0,
            label_size: 22.0,
            caption_size: 18.0,
            number_size: 20.0,
            numbers: true,
            on_page: true,
            step_word: "Step".to_string(),
            of_word: "of".to_string(),
            done_text: "All done".to_string(),
            buttons: false,
            button_width: 170.0,
            button_height: 56.0,
            button_gap: 16.0,
            back_label: "Back".to_string(),
            next_label: "Next".to_string(),
            finish_label: "Finish".to_string(),
            exits: EdgeExits::default(),
            pitch_by_position: true,
        }
    }
}

/// Where the player is in a flow of several steps: numbered markers joined by
/// a track that fills as steps complete. A step is upcoming, current, done (a
/// check mark draws itself) or in error. Drive it yourself with next() and
/// back(), or set style.buttons and forward input: it then draws a Back / Next
/// row and reports Event::changed for every step taken.
///
///   ui::Wizard wizard;
///   wizard.style.theme = theme;
///   wizard.style.buttons = true;
///   wizard.set_steps({{"Profile"}, {"Display"}, {"Sound"}, {"Finish"}});
///   wizard.set_bounds({400, 300, 900, 200});
///   ...
///   const ui::Event event = wizard.handle(input, feedback);
///   if (event == ui::Event::changed) show(wizard.step());
///   if (event == ui::Event::activated) finish();          // next on the last step
///   wizard.update(dt);
///   wizard.draw(canvas);
#[derive(Clone)]
pub struct Wizard {
    pub style: WizardStyle,
    steps: Vec<WizardStep>,
    bounds: Rect,
    step: i32,
    button: i32,
    focused: bool,
    exit: Direction,
    /// the current step as an animated number
    position: Bounce,
    /// the marker that just became current pops
    bump: Pulse,
    focus_amount: Spring,
    /// the ring that glides between the two buttons
    highlight: Highlight,
    press: Pulse,
    pressed: i32,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            style: WizardStyle::default(),
            steps: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 800.0, 200.0),
            step: 0,
            button: 1,
            focused: false,
            exit: Direction::None,
            position: Bounce::default(),
            bump: Pulse::default(),
            focus_amount: Spring::default(),
            highlight: Highlight::default(),
            press: Pulse::default(),
            pressed: 1,
        }
    }
}

impl Wizard {
    pub fn set_steps(&mut self, steps: Vec<WizardStep>) {
        self.steps = steps;
        self.step = self.step.max(0).min(self.count());
        self.retarget(true);
    }

    pub fn steps(&self) -> &[WizardStep] {
        &self.steps
    }

    pub fn step_at(&mut self, index: i32) -> &mut WizardStep {
        &mut self.steps[index as usize]
    }

    pub fn count(&self) -> i32 {
        self.steps.len() as i32
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.highlight.snap(self.button_rect(self.button));
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The current step, 0-based; equal to count() once every step is done.
    pub fn step(&self) -> i32 {
        self.step
    }

    pub fn finished(&self) -> bool {
        self.step >= self.count()
    }

    /// Goes to a step without sound. snap skips the animation.
    pub fn set_step(&mut self, step: i32, snap: bool) {
        self.step = step.max(0).min(self.count());
        self.retarget(snap);
    }

    /// One step forward with a cue: Event::changed, or Event::activated when
    /// that completed the last step, or Event::refused when all were done.
    pub fn next(&mut self, feedback: &mut Feedback) -> Event {
        let n = self.count();
        let x = if self.style.kind == WizardKind::Horizontal && n > 0 {
            self.centre_x(self.step.min(n - 1))
        } else {
            self.bounds.cx()
        };
        if n == 0 || self.finished() {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                x,
            );
        }
        self.step += 1;
        self.retarget(false);
        if self.finished() {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.05);
            }
            return Event::Activated;
        }
        // The flow climbs: every step forward sounds a little higher.
        let along = if n > 1 {
            self.step as f32 / (n - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.page,
            x,
            if self.style.pitch_by_position {
                lerp(0.96, 1.12, along)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    /// One step back: Event::changed, or Event::refused on the first step.
    pub fn back(&mut self, feedback: &mut Feedback) -> Event {
        let n = self.count();
        let x = if self.style.kind == WizardKind::Horizontal && n > 0 {
            self.centre_x(self.step.min(n - 1))
        } else {
            self.bounds.cx()
        };
        if n == 0 || self.step == 0 {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                x,
            );
        }
        self.step -= 1;
        self.retarget(false);
        let along = if n > 1 {
            self.step as f32 / (n - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.page,
            x,
            if self.style.pitch_by_position {
                lerp(0.92, 1.08, along)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    pub fn set_error(&mut self, index: i32, error: bool) {
        if index >= 0 && index < self.count() {
            self.steps[index as usize].error = error;
        }
    }

    /// Whether the button row has the screen's focus (it shows the ring).
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// The focused button: 0 is Back, 1 is Next.
    pub fn button(&self) -> i32 {
        self.button
    }

    pub fn set_button(&mut self, button: i32) {
        self.button = button.clamp(0, 1);
        self.highlight.snap(self.button_rect(self.button));
    }

    /// The edge the last handle() left through, or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if !self.style.buttons || self.steps.is_empty() {
            return Event::None;
        }
        let x = self.button_rect(self.button).cx();
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let wanted = self.button + (if input.nav == Direction::Right { 1 } else { -1 });
            if !(0..=1).contains(&wanted) {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.button = wanted;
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
        if input.nav == Direction::Up || input.nav == Direction::Down {
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        if input.is_pressed(Action::Confirm) {
            self.press.trigger(1.0);
            self.pressed = self.button;
            return if self.button == 1 {
                self.next(feedback)
            } else {
                self.back(feedback)
            };
        }
        if input.is_pressed(Action::Back) {
            // Back goes exactly one step up; on the first step it leaves the flow.
            if self.step > 0 {
                return self.back(feedback);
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
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        // A marker may pop, but a track that swings past its end reads as a
        // glitch: the theme's bounce is kept mild here.
        self.position.update(
            dt,
            self.style.base.omega().max(12.0),
            self.style.base.damping().max(0.85),
        );
        self.bump.update(dt, 7.0);
        self.focus_amount.target = if self.focused { 1.0 } else { 0.0 };
        self.focus_amount.update(dt, 20.0);
        self.highlight.target(self.button_rect(self.button));
        self.highlight.update(dt, &self.style.base);
        self.press.update(dt, 8.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.steps.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
        if self.style.kind == WizardKind::Compact {
            self.draw_compact(canvas);
        } else {
            let n = self.count();
            self.draw_track(
                canvas,
                if n > 1 {
                    self.position.value / (n - 1) as f32
                } else {
                    0.0
                },
            );
            for i in 0..n {
                self.draw_marker(canvas, i);
            }
        }
        if !self.style.buttons {
            return;
        }
        let last = self.count() - 1;
        for i in 0_i32..2 {
            let r = self.button_rect(i);
            let mut look = Look {
                press: if i == self.pressed {
                    clamp01(self.press.value)
                } else {
                    0.0
                },
                ..Look::default()
            };
            // A button with nowhere to go is dimmed: disabled is visible.
            look.disabled = if i == 0 {
                self.step == 0
            } else {
                self.finished()
            };
            let text = if i == 0 {
                &self.style.back_label
            } else if self.step >= last {
                &self.style.finish_label
            } else {
                &self.style.next_label
            };
            paint.button(
                r,
                &fit_label(&paint, text, 24.0, r.w - 28.0),
                if i == 0 {
                    ButtonKind::Secondary
                } else {
                    ButtonKind::Primary
                },
                look,
            );
        }
        // One ring that glides between the two buttons.
        let ring = HighlightStyle {
            kind: HighlightKind::Ring,
            ..HighlightStyle::default()
        };
        self.highlight
            .draw(canvas, &self.style.base, ring, self.focus_amount.value);
    }

    /// Where a step's marker is on screen (resting size).
    pub fn marker_rect(&self, index: i32) -> Rect {
        let half = self.style.marker_size * 0.5;
        Rect::new(
            self.centre_x(index) - half,
            self.centre_y(index) - half,
            self.style.marker_size,
            self.style.marker_size,
        )
    }

    /// Where a button of the row is.
    pub fn button_rect(&self, button: i32) -> Rect {
        let width = 2.0 * self.style.button_width + self.style.button_gap;
        let x = self.bounds.x + self.bounds.w - width
            + button as f32 * (self.style.button_width + self.style.button_gap);
        // Beside the dots when compact, under the markers otherwise.
        let y = if self.style.kind == WizardKind::Compact {
            self.bounds.cy() - self.style.button_height * 0.5
        } else {
            self.bounds.y + self.bounds.h - self.style.button_height
        };
        Rect::new(x, y, self.style.button_width, self.style.button_height)
    }

    fn indicator(&self) -> Rect {
        if !self.style.buttons {
            return self.bounds;
        }
        if self.style.kind == WizardKind::Compact {
            let taken = 2.0 * self.style.button_width + self.style.button_gap + 24.0;
            return Rect::new(
                self.bounds.x,
                self.bounds.y,
                (self.bounds.w - taken).max(40.0),
                self.bounds.h,
            );
        }
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w,
            (self.bounds.h - self.style.button_height - BUTTONS_GAP).max(40.0),
        )
    }

    fn pitch(&self) -> f32 {
        let n = self.count();
        if n < 2 {
            return self.style.step_height;
        }
        let room =
            self.indicator().h - self.style.marker_size * self.style.current_scale - 2.0 * MARGIN;
        self.style.step_height.min(room / (n - 1) as f32)
    }

    fn centre_x(&self, index: i32) -> f32 {
        let in_ = self.indicator();
        if self.style.kind == WizardKind::Vertical {
            return in_.x + self.style.marker_size * self.style.current_scale * 0.5 + MARGIN;
        }
        let slot = in_.w / self.count().max(1) as f32;
        in_.x + slot * (index as f32 + 0.5)
    }

    fn centre_y(&self, index: i32) -> f32 {
        let in_ = self.indicator();
        let first = in_.y + self.style.marker_size * self.style.current_scale * 0.5 + MARGIN;
        if self.style.kind == WizardKind::Vertical {
            return first + self.pitch() * index as f32;
        }
        first
    }

    fn retarget(&mut self, snap: bool) {
        self.position.target = self.step as f32;
        if snap {
            self.position.snap(self.position.target);
        } else if !self.style.base.reduced_motion {
            self.bump.trigger(1.0);
        }
    }

    fn draw_track(&self, canvas: &Canvas<'_>, mut value: f32) {
        let n = self.count();
        if n < 2 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let upright = self.style.kind == WizardKind::Vertical;
        let x0 = self.centre_x(0);
        let y0 = self.centre_y(0);
        let x1 = self.centre_x(n - 1);
        let y1 = self.centre_y(n - 1);
        value = clamp01(value);
        if theme.style == SurfaceStyle::Sketch {
            // A pen line for the track and a marker stroke for what is done.
            list.line(x0, y0, x1, y1, theme.border.max(1.5), theme.outline);
            if value > 0.005 {
                list.line(
                    x0,
                    y0,
                    x0 + (x1 - x0) * value,
                    y0 + (y1 - y0) * value,
                    self.style.track + 3.0,
                    theme.accent.with_alpha(0.85),
                );
            }
            return;
        }
        // Framed languages need room for their border around the fill.
        let inset = if chunky(theme) { theme.border } else { 0.0 };
        let across = self.style.track + 2.0 * inset;
        let well = if upright {
            Rect::new(x0 - across * 0.5, y0, across, y1 - y0)
        } else {
            Rect::new(x0, y0 - across * 0.5, x1 - x0, across)
        };
        let radius = theme.radius.min(across * 0.5);
        paint.well(well, radius, theme.surface_high);
        let filled = if upright {
            Rect::new(well.x + inset, well.y, well.w - 2.0 * inset, well.h * value)
        } else {
            Rect::new(well.x, well.y + inset, well.w * value, well.h - 2.0 * inset)
        };
        if filled.w < 1.0 || filled.h < 1.0 {
            return;
        }
        if theme.style == SurfaceStyle::Glow {
            list.glow(filled, radius, 10.0, theme.accent.with_alpha(0.5));
        }
        list.rounded_rect(filled, if inset > 0.0 { 0.0 } else { radius }, theme.accent);
    }

    fn draw_marker(&self, canvas: &Canvas<'_>, index: i32) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let step = &self.steps[index as usize];
        let at = self.position.value - index as f32;
        let done = clamp01(at); // the position has passed it
        let current = clamp01(1.0 - at.abs()); // the position is on it
        let active = if step.error { 1.0 } else { done.max(current) };
        let tone = if step.error {
            theme.danger
        } else {
            theme.accent
        };
        let pop = if index == self.step && !self.style.base.reduced_motion {
            0.12 * self.bump.value
        } else {
            0.0
        };
        let size =
            self.style.marker_size * (1.0 + (self.style.current_scale - 1.0) * current + pop);
        let cx = self.centre_x(index);
        let cy = self.centre_y(index);
        let r = Rect::new(cx - size * 0.5, cy - size * 0.5, size, size);
        let square = square_language(theme);
        let radius = if square {
            theme.radius.min(size * 0.3)
        } else {
            size * 0.5
        };
        // A soft light marks the current step where the language has soft light.
        let lights = theme.corner == Corner::Round
            && !chunky(theme)
            && theme.style != SurfaceStyle::Sketch
            && theme.style != SurfaceStyle::Neumorphic;
        if lights && current > 0.02 {
            paint.halo(r, radius, 10.0, tone.with_alpha(0.3 * current));
        }
        let mut ink = theme.text_muted;
        if active < 0.99 {
            list.push_opacity(1.0 - active);
            paint.well(r, radius, theme.surface_high);
            list.pop_opacity();
        }
        if active > 0.01 {
            list.push_opacity(active);
            let on = plate(&paint, r, radius, tone);
            list.pop_opacity();
            ink = mix(theme.text_muted, on, active);
        }
        let pen = (size * 0.09).max(3.0);
        if step.error {
            list.line(cx, cy - size * 0.2, cx, cy + size * 0.05, pen, ink);
            list.circle(cx, cy + size * 0.22, pen * 0.62, ink);
        } else {
            // The number gives way to a check mark that draws itself: the short
            // stroke first, then the long one.
            let number = 1.0 - clamp01(done * 3.0);
            if number > 0.01 {
                if self.style.numbers {
                    let text = format!("{}", index + 1);
                    paint.label(
                        &text,
                        cx,
                        cy + self.style.number_size * 0.35,
                        self.style.number_size,
                        ink.with_alpha(number),
                        Align::Center,
                    );
                } else if current > 0.01 {
                    list.circle(cx, cy, size * 0.14, ink.with_alpha(number * current));
                }
            }
            if done > 0.25 {
                let t = (done - 0.25) / 0.75;
                let xa = r.x + size * 0.27;
                let ya = r.y + size * 0.52;
                let xb = r.x + size * 0.44;
                let yb = r.y + size * 0.68;
                let xc = r.x + size * 0.74;
                let yc = r.y + size * 0.34;
                let first = clamp01(t * 2.5);
                let second = clamp01((t - 0.4) / 0.6);
                list.line(
                    xa,
                    ya,
                    xa + (xb - xa) * first,
                    ya + (yb - ya) * first,
                    pen,
                    ink,
                );
                if second > 0.0 {
                    list.line(
                        xb,
                        yb,
                        xb + (xc - xb) * second,
                        yb + (yc - yb) * second,
                        pen,
                        ink,
                    );
                }
            }
        }
        // ---- the words ----
        let strong = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let title = mix(quiet, strong, clamp01(current + 0.45 * done));
        let note = if step.error {
            mix(theme.danger, strong, 0.15)
        } else {
            quiet
        };
        let in_ = self.indicator();
        let reach = self.style.marker_size * self.style.current_scale * 0.5;
        if self.style.kind == WizardKind::Vertical {
            let x = cx + reach + self.style.label_gap;
            let room = (in_.x + in_.w - x).max(40.0);
            if step.caption.is_empty() {
                paint.label(
                    &fit_label(&paint, &step.label, self.style.label_size, room),
                    x,
                    cy + self.style.label_size * 0.35,
                    self.style.label_size,
                    title,
                    Align::Left,
                );
            } else {
                paint.label(
                    &fit_label(&paint, &step.label, self.style.label_size, room),
                    x,
                    cy - 3.0,
                    self.style.label_size,
                    title,
                    Align::Left,
                );
                paint.body(
                    &fit_body(&paint, &step.caption, self.style.caption_size, room),
                    x,
                    cy + self.style.caption_size + 3.0,
                    self.style.caption_size,
                    note,
                    Align::Left,
                );
            }
            return;
        }
        let room = (in_.w / self.count() as f32 - 12.0).max(40.0);
        let baseline = cy + reach + self.style.label_gap + self.style.label_size * 0.8;
        paint.label(
            &fit_label(&paint, &step.label, self.style.label_size, room),
            cx,
            baseline,
            self.style.label_size,
            title,
            Align::Center,
        );
        if !step.caption.is_empty() {
            paint.body(
                &fit_body(&paint, &step.caption, self.style.caption_size, room),
                cx,
                baseline + self.style.caption_size * 1.4,
                self.style.caption_size,
                note,
                Align::Center,
            );
        }
    }

    fn draw_compact(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let n = self.count();
        let in_ = self.indicator();
        let strong = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        // "Step 2 of 5", then the step's own name, over a row of dots.
        let block = self.style.label_size + 16.0 + self.style.dot_size;
        let baseline = in_.cy() - block * 0.5 + self.style.label_size * 0.84;
        let counter = if self.finished() {
            self.style.done_text.to_string()
        } else {
            format!(
                "{} {} {} {}",
                &self.style.step_word,
                self.step + 1,
                &self.style.of_word,
                n
            )
        };
        let used = paint.label(
            &fit_label(&paint, &counter, self.style.label_size, in_.w),
            in_.x,
            baseline,
            self.style.label_size,
            if self.finished() { strong } else { quiet },
            Align::Left,
        );
        if !self.finished() && in_.w - used > 80.0 {
            let step = &self.steps[self.step as usize];
            paint.label(
                &fit_label(
                    &paint,
                    &step.label,
                    self.style.label_size,
                    in_.w - used - 18.0,
                ),
                in_.x + used + 18.0,
                baseline,
                self.style.label_size,
                strong,
                Align::Left,
            );
        }
        let mut x = in_.x;
        let cy = in_.cy() + block * 0.5 - self.style.dot_size * 0.5;
        for i in 0..n {
            let at = self.position.value - i as f32;
            let done = clamp01(at);
            let current = clamp01(1.0 - at.abs());
            let error = self.steps[i as usize].error;
            let width = lerp(self.style.dot_size, self.style.active_width, current);
            let tone = if error { theme.danger } else { theme.accent };
            let color = mix(
                quiet.with_alpha(0.4),
                tone,
                if error { 1.0 } else { done.max(current) },
            );
            paint.fill(
                Rect::new(
                    x,
                    cy - self.style.dot_size * 0.5,
                    width,
                    self.style.dot_size,
                ),
                theme.radius.min(self.style.dot_size * 0.5),
                color,
            );
            x += width + self.style.dot_gap;
        }
    }
}

/// between the indicator and the button row
const BUTTONS_GAP: f32 = 20.0;
/// room around the markers for a pop and a halo
const MARGIN: f32 = 6.0;
/// Languages whose controls are square: a round marker would not belong.
fn square_language(theme: &Theme) -> bool {
    theme.corner != Corner::Round
        || theme.radius < 2.0
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
}

fn chunky(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

/// A filled plate in a status colour, built the way the theme builds its main
/// button. Returns the colour that reads on it.
fn plate(paint: &Painter<'_>, r: Rect, radius: f32, tone: Color) -> Color {
    let theme = paint.theme();
    if theme.style == SurfaceStyle::Glow {
        // On lit consoles the edge carries the colour, not the fill.
        paint.surface(r, radius, theme.surface, tone, 1.0, theme.border.max(2.0));
        return tone;
    }
    let framed = chunky(theme);
    let pen = theme.style == SurfaceStyle::Sketch;
    let line = if theme.button_border < 0.0 {
        theme.border
    } else {
        theme.button_border
    };
    paint.surface(
        r,
        radius,
        tone,
        if framed {
            theme.outline
        } else if pen {
            Painter::on(tone)
        } else {
            tone
        },
        1.0,
        if framed || pen { theme.border } else { line },
    );
    Painter::on(tone)
}
