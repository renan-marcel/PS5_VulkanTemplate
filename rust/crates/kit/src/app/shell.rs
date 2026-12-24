// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The shell: switches between designs and draws shared chrome.

use crate::app::concept::{Concept, Context, Frame};
use crate::audio::cues::{Cue, sound_set_name};
use crate::concepts::registry::DESIGNS;
use crate::core::input::{Action, InputFrame, action_bit};
use crate::core::tween::{Spring, Timer, clamp01, quint_out, smoothstep};
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::gfx::layer::Layer;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

const TRANSITION_SECONDS: f32 = 0.5;
const BANNER_SECONDS: f32 = 3.2;
/// How far a design slides while it is switched in or out.
const SLIDE: f32 = 90.0;
/// Width of the info panel.
const PANEL: f32 = 660.0;
const SHELL_ACTIONS: u32 =
    action_bit(Action::PagePrev) | action_bit(Action::PageNext) | action_bit(Action::Touch);
const WHITE: Color = Color::rgb(0xffffff, 1.0);

/// Owns every design and shows one at a time.
///
///   L1 / R1    previous / next design (cross-fade and slide)
///   touchpad   info panel: what the design demonstrates and where its code is
///
/// Everything else goes to the active design.
pub struct Shell {
    context: Context,
    designs: Vec<Box<dyn Concept>>,
    current: usize,
    previous: usize,
    direction: f32,
    transition: Timer,
    /// The active design's, and the one of the design that leaves.
    frames: [Frame; 2],
    chrome: DrawList,
    glass_texture: u32,
    version: &'static str,
    /// Sounds and rumble requested during the last update.
    feedback: Feedback,
    /// seconds the switcher banner stays up
    banner: f32,
    banner_show: Spring,
    info_open: bool,
    info_show: Spring,
    welcomed: bool,
}

/// How a design is shown while the shell switches.
#[derive(Clone, Copy)]
struct Pose {
    opacity: f32,
    dx: f32,
    scale: f32,
}

impl Pose {
    const REST: Self = Self {
        opacity: 1.0,
        dx: 0.0,
        scale: 1.0,
    };
}

fn record(frame: &mut Frame, glass_texture: u32, design: &dyn Concept, pose: Pose) {
    frame.reset();
    frame.glass_texture = glass_texture;
    if pose.opacity < 1.0 || pose.dx != 0.0 || pose.scale != 1.0 {
        for list in [&frame.scene, &frame.overlay] {
            list.push_opacity(pose.opacity);
            list.push_transform(
                pose.scale,
                VIRTUAL_WIDTH * 0.5,
                VIRTUAL_HEIGHT * 0.5,
                pose.dx,
                0.0,
            );
        }
    }
    design.draw(frame);
}

impl Shell {
    /// Creates every design. The designs show the glass copy under the name
    /// `glass_texture`, and the info panel shows the version.
    pub fn new(context: &Context, glass_texture: u32, version: &'static str) -> Self {
        let mut designs: Vec<_> = DESIGNS.iter().map(|make| make(context)).collect();
        let current = context.settings.get().concept_index as usize % designs.len();
        designs[current].enter();
        Self {
            context: context.clone(),
            designs,
            current,
            previous: current,
            direction: 1.0,
            transition: Timer::default(),
            frames: Default::default(),
            chrome: DrawList::default(),
            glass_texture,
            version,
            feedback: Feedback::default(),
            banner: BANNER_SECONDS,
            banner_show: Spring::default(),
            info_open: false,
            info_show: Spring::default(),
            welcomed: false,
        }
    }

    pub fn feedback(&self) -> &Feedback {
        &self.feedback
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn designs(&self) -> &[Box<dyn Concept>] {
        &self.designs
    }

    /// Without `animate` it switches at once (and still restarts the entrance).
    pub fn show(&mut self, index: usize, animate: bool) {
        let index = index % self.designs.len();
        if index == self.current {
            return;
        }
        self.previous = self.current;
        self.current = index;
        self.designs[index].enter();
        self.banner = BANNER_SECONDS;
        if animate {
            let calm = self.context.settings.get().reduced_motion;
            self.transition
                .start(if calm { 0.2 } else { TRANSITION_SECONDS });
        } else {
            self.transition.running = false;
        }
        self.context
            .change(|settings| settings.concept_index = index as i32);
    }

    /// Drops the switcher banner at once (the tour keeps it out of pictures).
    pub fn hide_banner(&mut self) {
        self.banner = 0.0;
        self.banner_show.snap(0.0);
    }

    pub fn update(&mut self, input: &InputFrame, dt: f32) {
        self.feedback.clear();
        if !self.welcomed {
            self.welcomed = true;
            self.feedback.play(Cue::Welcome, 1.0, 0.0, 1.0);
        }

        let next = input.is_pressed(Action::PageNext);
        if next || input.is_pressed(Action::PagePrev) {
            self.direction = if next { 1.0 } else { -1.0 };
            let step = if next { 1 } else { self.designs.len() - 1 };
            self.show(self.current + step, true);
            self.feedback.play(Cue::Tab, 1.0, 0.3 * self.direction, 1.0);
        }
        if input.is_pressed(Action::Touch) {
            self.info_open = !self.info_open;
            let cue = if self.info_open {
                Cue::ModalOpen
            } else {
                Cue::ModalClose
            };
            self.feedback.play(cue, 1.0, 0.0, 1.0);
        } else if self.info_open && input.is_pressed(Action::Back) {
            self.info_open = false;
            self.feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
        }

        // The active design sees everything the shell does not use; nothing at
        // all while the info panel covers it.
        let forwarded = if self.info_open {
            InputFrame {
                connected: input.connected,
                ..InputFrame::default()
            }
        } else {
            InputFrame {
                pressed: input.pressed & !SHELL_ACTIONS,
                released: input.released & !SHELL_ACTIONS,
                held: input.held & !SHELL_ACTIONS,
                ..*input
            }
        };
        self.designs[self.current].update(&forwarded, dt, &mut self.feedback);

        self.transition.update(dt);
        self.banner = (self.banner - dt).max(0.0);
        self.banner_show.target = if self.banner > 0.0 && !self.info_open {
            1.0
        } else {
            0.0
        };
        self.banner_show.update(dt, 10.0);
        self.info_show.target = if self.info_open { 1.0 } else { 0.0 };
        let calm = self.context.settings.get().reduced_motion;
        self.info_show.update(dt, if calm { 40.0 } else { 14.0 });
    }

    /// Records this frame. [`Shell::layers`] has the result.
    pub fn compose(&mut self) {
        let calm = self.context.settings.get().reduced_motion;
        let glass = self.glass_texture;
        let [now, old] = &mut self.frames;
        let mut pose = Pose::REST;
        if self.transition.running {
            // The old design fades and slides away while the new one arrives
            // from the other side; their backdrops cross-fade underneath.
            let t = self.transition.progress();
            let slide = if calm { 0.0 } else { SLIDE * self.direction };
            let shrink = if calm { 0.0 } else { 0.03 };
            let moved = quint_out(t);
            let leaving = Pose {
                opacity: 1.0 - smoothstep(t * 1.7),
                dx: -slide * moved,
                scale: 1.0 - shrink * moved,
            };
            record(old, glass, &*self.designs[self.previous], leaving);
            pose = Pose {
                opacity: smoothstep((t - 0.2) / 0.8),
                dx: slide * (1.0 - moved),
                scale: 1.0 - shrink + shrink * moved,
            };
        }
        record(now, glass, &*self.designs[self.current], pose);
        self.chrome.clear();
        self.draw_chrome();
    }

    /// The frame of the last [`Shell::compose`], back to front.
    pub fn layers(&self) -> Vec<Layer<'_>> {
        let [now, old] = &self.frames;
        let t = self.transition.progress();
        let switching = self.transition.running;
        let mut layers = Vec::new();
        if switching {
            layers.extend([
                Layer::Backdrop(&old.backdrop, 1.0),
                Layer::Backdrop(&now.backdrop, smoothstep(t)),
                Layer::List(&old.scene),
                Layer::List(&old.overlay),
            ]);
        } else {
            layers.push(Layer::Backdrop(&now.backdrop, 1.0));
        }
        layers.push(Layer::List(&now.scene));
        if now.glass {
            layers.push(Layer::Glass);
        }
        layers.push(Layer::List(&now.overlay));
        if switching {
            layers.push(Layer::Backdrop(&old.post, 1.0 - t));
        }
        layers.push(Layer::Backdrop(&now.post, if switching { t } else { 1.0 }));
        if self.info_show.value > 0.01 {
            // the info panel frosts whatever the design drew
            layers.push(Layer::Glass);
        }
        layers.push(Layer::List(&self.chrome));
        layers
    }

    fn draw_chrome(&self) {
        if self.banner_show.value > 0.01 {
            self.draw_banner(self.banner_show.value);
        }
        if self.info_show.value > 0.01 {
            self.draw_info(self.info_show.value);
        }
        let telemetry = self.context.telemetry.borrow();
        if self.context.settings.get().show_fps && telemetry.fps > 0.0 {
            let mono = &self.context.fonts.mono;
            let words = format!(
                "{:3.0} FPS  {:4.1} ms  {} draws  {} shapes",
                telemetry.fps, telemetry.average_ms, telemetry.draw_calls, telemetry.instances
            );
            let plate = Rect::new(20.0, 1036.0, mono.measure(&words, 18.0, 0.0) + 28.0, 30.0);
            self.chrome
                .rounded_rect(plate, 8.0, Color::rgb(0x000000, 0.55));
            let ink = WHITE.with_alpha(0.9);
            text(
                &self.chrome,
                mono,
                &words,
                34.0,
                1058.0,
                18.0,
                ink,
                Align::Left,
                0.0,
            );
        }
    }

    /// "L1  03 / 12  Name  R1", then the tagline.
    fn draw_banner(&self, show: f32) {
        let list = &self.chrome;
        let fonts = &*self.context.fonts;
        let info = self.designs[self.current].info();
        let glyphs = GlyphStyle::dark();
        let count = format!("{:02} / {:02}", self.current + 1, self.designs.len());
        let count_w = fonts.mono.measure(&count, 22.0, 0.0);
        let name_w = fonts.semibold.measure(info.name, 28.0, 0.0);
        let l1 = button_width(Button::L1, 36.0);
        let width = 28.0 + l1 + 22.0 + count_w + 20.0 + name_w + 22.0 + l1 + 28.0;
        let x = 960.0 - width * 0.5;
        let y = 34.0 - 30.0 * (1.0 - show);
        list.push_opacity(show);
        list.shadow(
            Rect::new(x, y + 10.0, width, 64.0),
            32.0,
            30.0,
            Color::rgb(0x000000, 0.45),
        );
        let plate = Rect::new(x, y, width, 64.0);
        list.bordered_rect(
            plate,
            32.0,
            Color::rgb(0x0b0d16, 0.88),
            1.5,
            info.accent.with_alpha(0.55),
        );
        let mut cursor = x + 28.0;
        draw_button(list, fonts, &glyphs, Button::L1, cursor, y + 32.0, 36.0);
        cursor += l1 + 22.0;
        let ink = WHITE.with_alpha(0.6);
        text(
            list,
            &fonts.mono,
            &count,
            cursor,
            y + 40.0,
            22.0,
            ink,
            Align::Left,
            0.0,
        );
        cursor += count_w + 20.0;
        text(
            list,
            &fonts.semibold,
            info.name,
            cursor,
            y + 42.0,
            28.0,
            WHITE,
            Align::Left,
            0.0,
        );
        cursor += name_w + 22.0;
        draw_button(list, fonts, &glyphs, Button::R1, cursor, y + 32.0, 36.0);
        let tag_w = fonts.regular.measure(info.tagline, 20.0, 0.0) + 40.0;
        let plate = Rect::new(960.0 - tag_w * 0.5, y + 74.0, tag_w, 36.0);
        list.rounded_rect(plate, 18.0, Color::rgb(0x0b0d16, 0.7));
        let ink = WHITE.with_alpha(0.82);
        text(
            list,
            &fonts.regular,
            info.tagline,
            960.0,
            y + 99.0,
            20.0,
            ink,
            Align::Center,
            0.0,
        );
        list.pop_opacity();
    }

    /// A frosted drawer on the right.
    fn draw_info(&self, show: f32) {
        let list = &self.chrome;
        let fonts = &*self.context.fonts;
        let info = self.designs[self.current].info();
        let x = VIRTUAL_WIDTH - PANEL * clamp01(show) + 40.0 * (1.0 - show);
        let screen = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
        list.rounded_rect(screen, 0.0, Color::rgb(0x000000, 0.35 * show));
        list.push_opacity(clamp01(show));
        let panel = Rect::new(x, 0.0, PANEL + 40.0, VIRTUAL_HEIGHT);
        list.glass(self.glass_texture, panel, 0.0, WHITE);
        list.rounded_rect(panel, 0.0, Color::rgb(0x0a0c14, 0.72));
        list.line(x, 0.0, x, VIRTUAL_HEIGHT, 2.0, info.accent.with_alpha(0.7));

        let left = x + 56.0;
        let write = |font, words: &str, x, y, size, ink| {
            text(list, font, words, x, y, size, ink, Align::Left, 0.0);
        };
        let heading = |words: &str, y, ink| {
            text(
                list,
                &fonts.semibold,
                words,
                left,
                y,
                18.0,
                ink,
                Align::Left,
                3.0,
            );
        };
        let quiet = WHITE.with_alpha(0.55);
        let ink = WHITE.with_alpha(0.9);
        let mut y = 110.0;
        let place = format!(
            "DESIGN {:02} OF {:02}",
            self.current + 1,
            self.designs.len()
        );
        heading(&place, y, info.accent);
        y += 62.0;
        write(&fonts.display, info.name, left, y, 46.0, WHITE);
        y += 20.0;
        for line in fonts.regular.font.wrap(info.tagline, 24.0, PANEL - 112.0) {
            y += 34.0;
            write(&fonts.regular, &line, left, y, 24.0, WHITE.with_alpha(0.75));
        }
        y += 70.0;
        heading("WHAT IT SHOWS", y, quiet);
        y += 14.0;
        for technique in info.techniques {
            let lines = fonts.regular.font.wrap(technique, 22.0, PANEL - 150.0);
            for (i, line) in lines.iter().enumerate() {
                y += if i == 0 { 40.0 } else { 30.0 };
                if i == 0 {
                    list.circle(left + 6.0, y - 8.0, 4.0, info.accent);
                }
                write(&fonts.regular, line, left + 28.0, y, 22.0, ink);
            }
        }
        y += 70.0;
        heading("SOURCE", y, quiet);
        y += 40.0;
        write(&fonts.mono, info.source, left, y, 21.0, ink);
        y += 34.0;
        let sounds = format!("sound set: {}", sound_set_name(info.sounds));
        write(&fonts.mono, &sounds, left, y, 21.0, WHITE.with_alpha(0.6));

        let hints = [
            Hint {
                button: Button::L1,
                label: "Switch design",
                second: Button::R1,
            },
            Hint {
                button: Button::Touchpad,
                label: "Close",
                ..Hint::DEFAULT
            },
        ];
        let layout = HintLayout {
            size: 34.0,
            text_size: 22.0,
            ..HintLayout::DEFAULT
        };
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            2,
            left,
            false,
            layout,
        );
        if !self.version.is_empty() {
            let words = format!("ps5-homebrew-ui {}", self.version);
            write(
                &fonts.regular,
                &words,
                left,
                952.0,
                18.0,
                WHITE.with_alpha(0.4),
            );
        }
        list.pop_opacity();
    }
}
