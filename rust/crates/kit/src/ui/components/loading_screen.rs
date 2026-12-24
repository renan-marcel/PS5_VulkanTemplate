// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: LoadingScreen, the full-screen loader with stages and tips.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, Timer, clamp01, cubic_in, cubic_out, lerp, smoothstep, stagger};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::{Align, Font};
use crate::math::Math;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, fit_body, play_cue, refuse};
use crate::ui::components::overlay::{wrap_body, wrap_heading};
use crate::ui::components::progress::{
    LabelPlacement, ProgressBar, ProgressMode, Spinner, SpinnerKind,
};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, GlyphStyle, button_width, draw_button};
use crate::ui::motion::{Pulse, breathe, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LoadingLayout {
    /// title at the top left, tips and a full-width bar along the bottom
    #[default]
    Corner,
    /// one centred column: title, bar, tip
    Center,
}

impl LoadingLayout {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Corner, Self::Center];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LoadingIndicator {
    /// a bar, and a spinner beside the stage's name
    #[default]
    Both,
    /// the bar alone
    Bar,
    /// the spinner alone: for loads that cannot be measured
    Spinner,
    None,
}

impl LoadingIndicator {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Both, Self::Bar, Self::Spinner, Self::None];
}

/// A named part of a load. Its weight is its share of the bar.
#[derive(Clone)]
pub struct LoadingStage {
    pub name: String,
    pub weight: f32,
}

impl Default for LoadingStage {
    fn default() -> Self {
        Self {
            name: String::new(),
            weight: 1.0,
        }
    }
}

#[derive(Clone)]
pub struct LoadingScreenStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub layout: LoadingLayout,
    pub indicator: LoadingIndicator,
    pub spinner: SpinnerKind,
    /// from the left and right edges
    pub margin: f32,
    /// from the lower edge to the bar (corner) or the prompt (center)
    pub bottom: f32,
    /// framed themes add their border
    pub bar_height: f32,
    /// center: the bar's width; corner fills the screen's width
    pub bar_width: f32,
    pub spinner_size: f32,
    /// the tip wraps to this
    pub tip_width: f32,
    /// ... and to this many lines
    pub tip_lines: i32,
    pub title_size: f32,
    pub subtitle_size: f32,
    /// the stage's name and the percentage
    pub stage_size: f32,
    pub tip_size: f32,
    pub prompt_size: f32,
    /// the controller glyph of the prompt
    pub glyph_size: f32,
    /// what covers the screen; alpha 0: the theme's page
    pub tint: Color,
    /// how much of the tint lies over the artwork
    pub veil: f32,
    /// without artwork: soft pools of the theme's colours, where
    pub ambience: bool,
    /// the theme's material is soft enough to carry them
    /// "64%"
    pub percent: bool,
    /// a band of light crossing the bar's fill
    pub sheen: bool,
    /// one dot per tip
    pub tip_dots: bool,
    pub tip_label: String,
    /// replaces the stage's name when the load is done
    pub ready_text: String,
    /// beside the glyph
    pub prompt: String,
    /// Button::circle when confirm is swapped
    pub prompt_button: Button,
    /// a tip stays this long; 0 never rotates
    pub tip_seconds: f32,
    /// left and right step through the tips
    pub tips_by_hand: bool,
    /// seconds
    pub fade_in: f32,
    pub fade_out: f32,
    /// confirm, once ready, hides the screen
    pub close_on_continue: bool,
}

impl Default for LoadingScreenStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            layout: LoadingLayout::Corner,
            indicator: LoadingIndicator::Both,
            spinner: SpinnerKind::Arc,
            margin: 96.0,
            bottom: 96.0,
            bar_height: 10.0,
            bar_width: 720.0,
            spinner_size: 30.0,
            tip_width: 820.0,
            tip_lines: 3,
            title_size: 64.0,
            subtitle_size: 26.0,
            stage_size: 22.0,
            tip_size: 26.0,
            prompt_size: 26.0,
            glyph_size: 40.0,
            tint: Color::new(0.0, 0.0, 0.0, 0.0),
            veil: 0.55,
            ambience: true,
            percent: true,
            sheen: true,
            tip_dots: true,
            tip_label: "Tip".to_string(),
            ready_text: "Ready".to_string(),
            prompt: "Continue".to_string(),
            prompt_button: Button::Cross,
            tip_seconds: 5.0,
            tips_by_hand: true,
            fade_in: 0.35,
            fade_out: 0.3,
            close_on_continue: true,
        }
    }
}

#[derive(Clone)]
pub struct LoadingScreenTipCache {
    /// which fonts, by address
    pub fonts: *const Font,
    pub theme: &'static str,
    pub index: i32,
    pub width: f32,
    pub size: f32,
    pub lines_max: i32,
    pub lines: Vec<String>,
}

impl LoadingScreenTipCache {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        fonts: core::ptr::null(),
        theme: "",
        index: -1,
        width: 0.0,
        size: 0.0,
        lines_max: 0,
        lines: Vec::new(),
    };
}

impl Default for LoadingScreenTipCache {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The screen between two screens: what is loading, how far it is, something
/// to read meanwhile, and a prompt when it is done. It is honest: the bar shows
/// the progress it is given, and only set_ready(true) brings the prompt.
///
///   ui::LoadingScreen loader;
///   loader.style.theme = theme;
///   loader.title = "Lantern Pass";
///   loader.set_stages({{"Reading save", 1}, {"Compiling shaders", 3}, {"Building world", 2}});
///   loader.set_tips({"Hold Square to sprint.", "Lanterns mark safe paths."});
///   loader.show(feedback);
///   ...
///   loader.set_progress(job.progress());      // 0..1; negative: unknown
///   if (job.done()) loader.set_ready(true);
///   if (loader.is_open() && loader.handle(input, feedback) == ui::Event::activated)
///       start_game();
///   loader.update(dt);
///   loader.draw(canvas);     // last: it covers the screen (a page's draw_modal)
#[derive(Clone)]
pub struct LoadingScreen {
    pub style: LoadingScreenStyle,
    pub title: String,
    pub subtitle: String,
    /// draws the artwork behind everything; without it the tint covers the screen
    pub art: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    bounds: Rect,
    stages: Vec<LoadingStage>,
    tips: Vec<String>,
    open: bool,
    ready: bool,
    /// the ready chime has played
    announced: bool,
    /// 0..1, linear; eased where it is drawn
    fade: f32,
    /// seconds since show()
    age: f32,
    progress: f32,
    shown_stage: i32,
    previous_stage: i32,
    stage_swap: Timer,
    tip: i32,
    previous_tip: i32,
    tip_direction: f32,
    tip_clock: f32,
    tip_fade: Timer,
    ready_amount: Spring,
    refusal: Pulse,
    bar: ProgressBar,
    spinner: Spinner,
    /// the tip on screen and the one leaving
    cache: [RefCell<LoadingScreenTipCache>; 2],
}

impl Default for LoadingScreen {
    fn default() -> Self {
        Self {
            style: LoadingScreenStyle::default(),
            title: String::new(),
            subtitle: String::new(),
            art: None,
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            stages: Vec::new(),
            tips: Vec::new(),
            open: false,
            ready: false,
            announced: false,
            fade: 0.0,
            age: 0.0,
            progress: 0.0,
            shown_stage: -1,
            previous_stage: -1,
            stage_swap: Timer::default(),
            tip: 0,
            previous_tip: 0,
            tip_direction: 1.0,
            tip_clock: 0.0,
            tip_fade: Timer::default(),
            ready_amount: Spring::default(),
            refusal: Pulse::default(),
            bar: ProgressBar::default(),
            spinner: Spinner::default(),
            cache: Default::default(),
        }
    }
}

impl LoadingScreen {
    /// The area it covers: the whole canvas by default.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_stages(&mut self, stages: Vec<LoadingStage>) {
        self.stages = stages;
        self.shown_stage = if self.ready {
            READY_STAGE
        } else {
            self.stage()
        };
        self.previous_stage = self.shown_stage;
    }

    pub fn set_tips(&mut self, tips: Vec<String>) {
        self.tips = tips;
        self.previous_tip = 0;
        self.tip = 0;
        self.tip_clock = 0.0;
        self.tip_fade = Timer::default();
        self.cache[0].replace(LoadingScreenTipCache::default());
        self.cache[1].replace(LoadingScreenTipCache::default());
    }

    /// 0..1 of the whole load. A negative value means "unknown": the bar
    /// travels instead of filling and the percentage is hidden.
    pub fn set_progress(&mut self, value: f32) {
        self.progress = if value < 0.0 { -1.0 } else { clamp01(value) };
        self.bar.set_value(self.progress.max(0.0), false);
    }

    /// The same from a stage and how far that stage is (0..1).
    pub fn set_stage(&mut self, mut index: i32, share: f32) {
        if self.stages.is_empty() {
            return;
        }
        index = index.max(0).min(self.stages.len() as i32 - 1);
        let mut total: f32 = 0.0;
        let mut before: f32 = 0.0;
        for i in 0..self.stages.len() {
            let weight = self.stages[i].weight.max(0.0);
            if (i as i32) < index {
                before += weight;
            }
            total += weight;
        }
        let own = self.stages[index as usize].weight.max(0.0);
        self.set_progress(if total > 0.0 {
            (before + own * clamp01(share)) / total
        } else {
            0.0
        });
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// The stage the progress is in, by the stages' weights; -1 without stages.
    pub fn stage(&self) -> i32 {
        if self.stages.is_empty() {
            return -1;
        }
        let mut total: f32 = 0.0;
        for entry in &self.stages {
            total += entry.weight.max(0.0);
        }
        let at = self.progress.max(0.0) * total;
        let mut sum: f32 = 0.0;
        for i in 0..self.stages.len() {
            sum += self.stages[i].weight.max(0.0);
            if at < sum {
                return i as i32;
            }
        }
        self.stages.len() as i32 - 1
    }

    /// The load is done: the bar fills, the spinner stops, the prompt appears.
    /// Its chime plays at the next handle(), which has the Feedback.
    pub fn set_ready(&mut self, ready: bool) {
        if ready == self.ready {
            return;
        }
        self.ready = ready;
        self.announced = false;
        if ready {
            self.progress = 1.0;
            self.bar.set_value(1.0, false);
        }
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// show() restarts the entrance and clears ready and progress.
    pub fn show(&mut self, feedback: &mut Feedback) {
        self.open = true;
        self.ready = false;
        self.announced = false;
        self.age = 0.0;
        self.progress = 0.0;
        self.bar.set_value(0.0, true);
        self.spinner.set_spinning(true, true);
        self.ready_amount.snap(0.0);
        self.refusal.value = 0.0;
        self.tip_clock = 0.0;
        let value = self.stage();
        self.previous_stage = value;
        self.shown_stage = value;
        self.stage_swap = Timer::default();
        self.sync_parts();
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            -1.0,
            1.0,
            1.0,
        );
    }

    pub fn hide(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// True while it is still fading out.
    pub fn visible(&self) -> bool {
        self.open || self.fade > 0.001
    }

    pub fn opacity(&self) -> f32 {
        smoothstep(self.fade)
    }

    pub fn tip(&self) -> i32 {
        self.tip
    }

    /// Without sound; restarts the tip's timer.
    pub fn step_tip(&mut self, direction: i32) {
        let count = self.tips.len() as i32;
        if count < 2 {
            return;
        }
        self.previous_tip = self.tip;
        self.tip = (self.tip + (if direction < 0 { -1 } else { 1 }) + count) % count;
        self.tip_direction = if direction < 0 { -1.0 } else { 1.0 };
        self.tip_fade.start(if self.style.base.reduced_motion {
            0.2
        } else {
            0.45
        });
        self.tip_clock = 0.0;
    }

    /// While open it takes every input: confirm continues once ready (and
    /// refuses before), left and right step the tips, back is reported.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open {
            return Event::None;
        }
        let x = self.bounds.cx();
        if self.ready && !self.announced {
            // set_ready() has no Feedback to play it with; this is the next
            // place that does.
            self.announced = true;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.notify,
                x,
                1.0,
                1.0,
            );
        }
        if input.nav == Direction::Left || input.nav == Direction::Right {
            if !self.style.tips_by_hand || self.tips.len() < 2 {
                return Event::None;
            }
            self.step_tip(if input.nav == Direction::Right { 1 } else { -1 });
            // The tips are a ring, so there is no end to refuse at; the pitch
            // says which one this is.
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.page,
                x,
                0.94 + 0.03 * self.tip as f32,
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if !self.ready {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 {
                feedback.rumble(0.35 * self.style.base.sounds.rumble, 0.06);
            }
            if self.style.close_on_continue {
                self.hide();
            }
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
        let rate = if self.open {
            1.0 / self.style.fade_in.max(0.01)
        } else {
            -1.0 / self.style.fade_out.max(0.01)
        };
        self.fade = clamp01(self.fade + rate * dt);
        if !self.visible() {
            return;
        }
        self.sync_parts();
        self.age += dt;
        self.bar.update(dt);
        self.spinner.set_spinning(!self.ready, false);
        self.spinner.update(dt);
        let now = if self.ready {
            READY_STAGE
        } else {
            self.stage()
        };
        if now != self.shown_stage {
            self.previous_stage = self.shown_stage;
            self.shown_stage = now;
            self.stage_swap.start(if self.style.base.reduced_motion {
                0.16
            } else {
                0.32
            });
        }
        self.stage_swap.update(dt);
        self.tip_fade.update(dt);
        if self.open && self.tips.len() > 1 && self.style.tip_seconds > 0.0 {
            self.tip_clock += dt;
            if self.tip_clock >= self.style.tip_seconds {
                self.step_tip(1);
            }
        }
        self.ready_amount.target = if self.ready { 1.0 } else { 0.0 };
        self.ready_amount
            .update(dt, self.style.base.omega().max(12.0));
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.art.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(&self, canvas: &Canvas<'_>, art: Option<&dyn Fn(&Canvas<'_>, Rect, f32)>) {
        let alpha = self.opacity();
        if alpha <= 0.001 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let b = self.bounds;
        let l = layout_of(&self.style, b);
        // Everything is text on the tint, so the tint decides the ink.
        let custom = self.style.tint.a > 0.0;
        let tint = opaque(if custom { self.style.tint } else { theme.page });
        let ink = if custom {
            Painter::on(tint)
        } else {
            paint.page_text()
        };
        let mut quiet = if custom {
            ink.with_alpha(0.7)
        } else {
            paint.page_text_muted()
        };
        // Over artwork the quiet colour was not chosen for what is behind it.
        if art.is_some() {
            quiet = mix(quiet, ink, 0.45);
        }
        let dark = if custom { ink.r > 0.5 } else { theme.dark };
        let still = self.style.base.reduced_motion;
        list.push_opacity(alpha);
        if let Some(art) = art {
            art(canvas, b, self.bar.shown());
            // A veil of the tint, heavier where the words are: all of a centred
            // column, or the left side and the bottom of the corner layout.
            let centred = self.style.layout == LoadingLayout::Center;
            let veil = clamp01(if centred {
                self.style.veil.max(0.74)
            } else {
                self.style.veil
            });
            list.rounded_rect(b, 0.0, tint.with_alpha(veil));
            if !centred {
                list.gradient_rect_h(
                    Rect::new(b.x, b.y, b.w * 0.62, b.h),
                    0.0,
                    tint.with_alpha(0.62),
                    tint.with_alpha(0.0),
                );
            }
            list.gradient_rect(
                Rect::new(b.x, b.y + b.h * 0.4, b.w, b.h * 0.6),
                0.0,
                tint.with_alpha(0.0),
                tint.with_alpha(0.9),
            );
        } else {
            list.rounded_rect(b, 0.0, tint);
            if self.style.ambience && carries_light(theme) {
                let drift = if still { 0.0 } else { canvas.time * 0.11 };
                let r = b.h * 0.3;
                let ax = b.x + b.w * 0.78 + drift.sin() * 60.0;
                let ay = b.y + b.h * 0.24 + (drift * 1.3).cos() * 40.0;
                list.shadow(
                    Rect::new(ax - r, ay - r, 2.0 * r, 2.0 * r),
                    r,
                    r * 1.1,
                    opaque(theme.primary).with_alpha(0.2),
                );
                let bx = b.x + b.w * 0.2 + (drift * 0.8).cos() * 50.0;
                let by = b.y + b.h * 0.86 + (drift * 1.1).sin() * 30.0;
                list.shadow(
                    Rect::new(bx - r, by - r, 2.0 * r, 2.0 * r),
                    r,
                    r * 1.1,
                    opaque(theme.accent).with_alpha(0.14),
                );
            }
        }
        // A part of the screen arriving: it fades in and settles from below.
        let begin = |order: i32| {
            let in_ = self.entrance(order);
            list.push_opacity(in_);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if still { 0.0 } else { 22.0 * (1.0 - in_) },
            );
        };
        let end = || {
            list.pop_transform();
            list.pop_opacity();
        };
        // ---- title ----
        begin(0);
        if !self.title.is_empty() {
            let lines = wrap_heading(
                canvas,
                theme,
                &self.title,
                self.style.title_size,
                l.text_width,
                1,
            );
            if !lines.is_empty() {
                paint.heading_color(
                    &lines[0],
                    l.title_x,
                    l.title_baseline,
                    self.style.title_size,
                    ink,
                    l.align,
                );
            }
        }
        end();
        begin(1);
        if !self.subtitle.is_empty() {
            paint.body(
                &fit_body(
                    &paint,
                    &self.subtitle,
                    self.style.subtitle_size,
                    l.text_width,
                ),
                l.title_x,
                l.title_baseline + self.style.subtitle_size * 1.9,
                self.style.subtitle_size,
                quiet,
                l.align,
            );
        }
        end();
        // ---- the tip: a label, dots, and two texts while one replaces the other ----
        if !self.tips.is_empty() {
            begin(2);
            let count = self.tips.len() as i32;
            let label_size: f32 = 20.0;
            let mut label_x = l.tip_x;

            let dots_w = if count > 1 && self.style.tip_dots {
                (count - 1) as f32 * 14.0 + 18.0
            } else {
                0.0
            };
            let label_w = paint.label_width(&self.style.tip_label, label_size);
            if l.align == Align::Center {
                let total = label_w + (if dots_w > 0.0 { 18.0 + dots_w } else { 0.0 });
                label_x = l.tip_x - total * 0.5;
            }
            paint.label(
                &self.style.tip_label,
                label_x,
                l.tip_label,
                label_size,
                quiet,
                Align::Left,
            );
            let dots_x = label_x + label_w + 18.0;
            let f = if self.tip_fade.running {
                self.tip_fade.progress()
            } else {
                1.0
            };
            if dots_w > 0.0 {
                let mut x = dots_x;
                let cy = l.tip_label - label_size * 0.33;
                for i in 0..count {
                    // The current dot is a dash; it stretches as the tip arrives.
                    let mut grow = if i == self.tip {
                        f
                    } else if i == self.previous_tip {
                        1.0 - f
                    } else {
                        0.0
                    };
                    if i == self.tip && i == self.previous_tip {
                        grow = 1.0;
                    }
                    let w = 6.0 + 12.0 * grow;
                    list.rounded_rect(
                        Rect::new(x, cy - 3.0, w, 6.0),
                        if round_theme(theme) { 3.0 } else { 0.0 },
                        ink.with_alpha(0.3 + 0.6 * grow),
                    );
                    x += w + 8.0;
                }
            }
            if self.tip_fade.running {
                let slide = if still {
                    0.0
                } else {
                    28.0 * self.tip_direction
                };
                self.draw_tip(
                    canvas,
                    &paint,
                    self.previous_tip,
                    1,
                    l.tip_x,
                    l.tip_first,
                    1.0 - smoothstep(f * 2.0),
                    -slide * cubic_in(f),
                    l.align,
                    ink,
                );
                self.draw_tip(
                    canvas,
                    &paint,
                    self.tip,
                    0,
                    l.tip_x,
                    l.tip_first,
                    smoothstep(f * 2.0 - 1.0),
                    slide * (1.0 - cubic_out(f)),
                    l.align,
                    ink,
                );
            } else {
                self.draw_tip(
                    canvas,
                    &paint,
                    self.tip,
                    0,
                    l.tip_x,
                    l.tip_first,
                    1.0,
                    0.0,
                    l.align,
                    ink,
                );
            }
            end();
        }
        // ---- the stage, the bar, the percentage and the prompt ----
        begin(3);
        list.push_transform(
            1.0,
            0.0,
            0.0,
            shake(self.refusal.value, canvas.time, 8.0, 9.0),
            0.0,
        );
        let ready = clamp01(self.ready_amount.value);
        if l.spinner.w > 0.0 {
            self.spinner.draw(canvas);
        }
        // With the spinner gone the name moves back to where the spinner stood.
        let stage_x = if l.spinner.w > 0.0 {
            lerp(l.stage_x, l.spinner.x, ready)
        } else {
            l.stage_x
        };
        self.draw_stage(
            canvas,
            &paint,
            stage_x,
            l.row_baseline,
            Align::Left,
            ink,
            quiet,
        );
        if l.bar.h > 0.0 {
            self.bar.draw(canvas);
        }
        let prompt_takes_percent = l.prompt_align == Align::Right;
        if self.style.percent && self.progress >= 0.0 && l.bar.h > 0.0 {
            let text = format!("{}%", (self.bar.shown() * 100.0).round() as i64 as i32);
            let shown = if prompt_takes_percent {
                1.0 - ready
            } else {
                1.0
            };
            if shown > 0.01 {
                paint.label(
                    &text,
                    l.percent_x,
                    l.row_baseline,
                    self.style.stage_size,
                    quiet.with_alpha(shown),
                    Align::Right,
                );
            }
        }
        list.pop_transform();
        if ready > 0.01 {
            // The prompt breathes: it is the one thing on the screen that waits.
            let idle = if still {
                1.0
            } else {
                0.72 + 0.28 * breathe(canvas.time, 2.4)
            };
            list.push_opacity(ready * idle);
            list.push_transform(
                if still { 1.0 } else { 0.92 + 0.08 * ready },
                l.prompt_x,
                l.prompt_cy,
                0.0,
                0.0,
            );
            self.draw_prompt(
                canvas,
                &paint,
                l.prompt_x,
                l.prompt_cy,
                l.prompt_align,
                ink,
                dark,
            );
            list.pop_transform();
            list.pop_opacity();
        }
        end();
        list.pop_opacity();
    }

    fn tip_lines(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        index: i32,
        slot: i32,
    ) -> Vec<String> {
        let mut cache = self.cache[slot as usize].borrow_mut();
        let fonts = Rc::as_ptr(&canvas.fonts.regular.font);
        let width = layout_of(&self.style, self.bounds).tip_width;
        let lines = self.style.tip_lines.max(1);
        if cache.fonts != fonts
            || cache.theme != self.style.base.theme.id
            || cache.index != index
            || cache.width != width
            || cache.size != self.style.tip_size
            || cache.lines_max != lines
        {
            cache.fonts = fonts;
            cache.theme = self.style.base.theme.id;
            cache.index = index;
            cache.width = width;
            cache.size = self.style.tip_size;
            cache.lines_max = lines;
            cache.lines = wrap_body(
                paint,
                &self.tips[index as usize],
                self.style.tip_size,
                width,
                lines,
            );
        }
        cache.lines.clone()
    }

    fn sync_parts(&mut self) {
        let l = layout_of(&self.style, self.bounds);
        self.bar.style.base.theme = self.style.base.theme;
        self.bar.style.base.reduced_motion = self.style.base.reduced_motion;
        self.bar.style.mode = if self.progress < 0.0 && !self.ready {
            ProgressMode::Indeterminate
        } else {
            ProgressMode::Determinate
        };
        self.bar.style.height = l.bar.h;
        self.bar.style.placement = LabelPlacement::None;
        self.bar.style.percent = false;
        self.bar.style.sheen = self.style.sheen && !self.ready;
        self.bar.set_bounds(l.bar);
        self.spinner.style.base.theme = self.style.base.theme;
        self.spinner.style.base.reduced_motion = self.style.base.reduced_motion;
        self.spinner.style.kind = self.style.spinner;
        self.spinner.set_bounds(l.spinner);
    }

    fn entrance(&self, order: i32) -> f32 {
        if self.style.base.reduced_motion {
            return cubic_out(self.age / 0.2);
        }
        stagger(self.age, order, 0.08, 0.5)
    }

    fn draw_tip(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        index: i32,
        slot: i32,
        x: f32,
        first: f32,
        alpha: f32,
        dx: f32,
        align: Align,
        ink: Color,
    ) {
        if alpha <= 0.001 || index < 0 || index >= self.tips.len() as i32 {
            return;
        }
        let lines = self.tip_lines(canvas, paint, index, slot);
        for i in 0..lines.len() {
            paint.body(
                &lines[i],
                x + dx,
                first + i as f32 * self.style.tip_size * TIP_LINE,
                self.style.tip_size,
                ink.with_alpha(alpha),
                align,
            );
        }
    }

    fn draw_stage(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        x: f32,
        baseline: f32,
        align: Align,
        ink: Color,
        quiet: Color,
    ) {
        let _ = canvas;
        let name = |index: i32| -> &str {
            if index == READY_STAGE {
                return &self.style.ready_text;
            }
            if index < 0 || index >= self.stages.len() as i32 {
                return "";
            }
            &self.stages[index as usize].name
        };
        let size = self.style.stage_size;
        if self.stage_swap.running {
            // The finished stage leaves upward as the next one rises into place.
            let f = self.stage_swap.progress();
            let travel = if self.style.base.reduced_motion {
                0.0
            } else {
                12.0
            };
            paint.label(
                name(self.previous_stage),
                x,
                baseline - travel * cubic_in(f),
                size,
                quiet.with_alpha(1.0 - smoothstep(f * 2.0)),
                align,
            );
            paint.label(
                name(self.shown_stage),
                x,
                baseline + travel * (1.0 - cubic_out(f)),
                size,
                ink.with_alpha(smoothstep(f * 2.0 - 1.0)),
                align,
            );
            return;
        }
        paint.label(name(self.shown_stage), x, baseline, size, ink, align);
    }

    fn draw_prompt(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        x: f32,
        cy: f32,
        align: Align,
        ink: Color,
        dark: bool,
    ) -> f32 {
        let mut glyphs = if dark {
            GlyphStyle::dark()
        } else {
            GlyphStyle::light()
        };
        glyphs.label = ink;
        let glyph = button_width(self.style.prompt_button, self.style.glyph_size);
        let size = self.style.prompt_size;
        let total = glyph + 14.0 + paint.label_width(&self.style.prompt, size);
        let left = if align == Align::Right {
            x - total
        } else if align == Align::Center {
            x - total * 0.5
        } else {
            x
        };
        draw_button(
            canvas.list,
            canvas.fonts,
            &glyphs,
            self.style.prompt_button,
            left,
            cy,
            self.style.glyph_size,
        );
        paint.label(
            &self.style.prompt,
            left + glyph + 14.0,
            cy + size * 0.35,
            size,
            ink,
            Align::Left,
        );
        total
    }
}

/// the "stage" shown once the load is done
const READY_STAGE: i32 = -2;
const TIP_LINE: f32 = 1.45;
fn round_theme(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}

fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

/// Blurred light suits materials that are soft themselves; on paper, pixels
/// or hard ink it would be a foreign body.
fn carries_light(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Soft
        || theme.style == SurfaceStyle::Glass
        || theme.style == SurfaceStyle::Gloss
        || theme.style == SurfaceStyle::Glow
}

fn opaque(c: Color) -> Color {
    Color::new(c.r, c.g, c.b, 1.0)
}

/// Where everything goes. It depends on the style and the bounds only, so
/// update() can place the bar and the spinner that draw() then draws.
#[derive(Clone, Copy)]
struct Layout {
    /// h == 0: no bar
    bar: Rect,
    /// w == 0: no spinner
    spinner: Rect,
    left: f32,
    right: f32,
    title_x: f32,
    title_baseline: f32,
    text_width: f32,
    align: Align,
    stage_x: f32,
    row_baseline: f32,
    percent_x: f32,
    tip_x: f32,
    tip_width: f32,
    /// baseline of the "Tip" label
    tip_label: f32,
    /// baseline of the tip's first line
    tip_first: f32,
    prompt_x: f32,
    prompt_cy: f32,
    prompt_align: Align,
}

impl Layout {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        bar: Rect::DEFAULT,
        spinner: Rect::DEFAULT,
        left: 0.0,
        right: 0.0,
        title_x: 0.0,
        title_baseline: 0.0,
        text_width: 0.0,
        align: Align::Left,
        stage_x: 0.0,
        row_baseline: 0.0,
        percent_x: 0.0,
        tip_x: 0.0,
        tip_width: 0.0,
        tip_label: 0.0,
        tip_first: 0.0,
        prompt_x: 0.0,
        prompt_cy: 0.0,
        prompt_align: Align::Right,
    };
}

impl Default for Layout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

fn layout_of(style: &LoadingScreenStyle, b: Rect) -> Layout {
    let mut l = Layout::default();
    let theme = &style.base.theme;
    let has_bar =
        style.indicator == LoadingIndicator::Both || style.indicator == LoadingIndicator::Bar;
    let has_spinner =
        style.indicator == LoadingIndicator::Both || style.indicator == LoadingIndicator::Spinner;
    let thick = if framed(theme) {
        style.bar_height + 2.0 * theme.border
    } else {
        style.bar_height
    };
    let s = style.spinner_size;
    l.left = b.x + style.margin;
    l.right = b.x + b.w - style.margin;
    let room = (l.right - l.left).max(80.0);
    if style.layout == LoadingLayout::Center {
        let cx = b.cx();
        let width = style.bar_width.min(room);
        l.align = Align::Center;
        l.title_x = cx;
        l.title_baseline = b.y + b.h * 0.36;
        l.text_width = room;
        let bar_y = b.y + b.h * 0.5;
        if has_bar {
            l.bar = Rect::new(cx - width * 0.5, bar_y, width, thick);
        }
        l.row_baseline = bar_y + (if has_bar { thick } else { 0.0 }) + 18.0 + style.stage_size;
        l.stage_x = cx - width * 0.5;
        l.percent_x = cx + width * 0.5;
        l.tip_x = cx;
        l.tip_width = style.tip_width.min(room);
        l.tip_label = b.y + b.h * 0.67;
        l.tip_first = l.tip_label + style.tip_size * 1.7;
        l.prompt_x = cx;
        l.prompt_cy = b.y + b.h - style.bottom;
        l.prompt_align = Align::Center;
    } else {
        l.title_x = l.left;
        l.title_baseline = b.y + b.h * 0.27;
        l.text_width = room;
        let bar_y = b.y + b.h - style.bottom - thick;
        if has_bar {
            l.bar = Rect::new(l.left, bar_y, room, thick);
        }
        l.row_baseline = (if has_bar {
            bar_y
        } else {
            b.y + b.h - style.bottom
        }) - 20.0;
        l.stage_x = l.left;
        l.percent_x = l.right;
        l.tip_x = l.left;
        l.tip_width = style.tip_width.min(room);
        l.tip_first = l.row_baseline
            - style.stage_size
            - 50.0
            - (style.tip_lines.max(1) - 1) as f32 * style.tip_size * TIP_LINE;
        l.tip_label = l.tip_first - style.tip_size * 1.7;
        l.prompt_x = l.right;
        l.prompt_cy = l.row_baseline - style.stage_size * 0.35;
        l.prompt_align = Align::Right;
    }
    if has_spinner {
        l.spinner = Rect::new(
            l.stage_x,
            l.row_baseline - style.stage_size * 0.35 - s * 0.5,
            s,
            s,
        );
        l.stage_x += s + 14.0;
    }
    l
}
