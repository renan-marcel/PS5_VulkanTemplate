// SPDX-License-Identifier: GPL-3.0-or-later
//! What the samples with full-screen interfaces share.
mod effects;
mod paint;

use crate::{Context, Error, Platform, Result, input::Input};
use alloc::{format, rc::Rc, vec::Vec};
use core::{array, cell::Cell, f32::consts::TAU};
use kit::{
    app::concept,
    audio::cues::SoundSet,
    core::{
        input::{InputFrame, InputTracker, PadSample},
        settings::Settings,
    },
    demo::catalog::Catalog,
    gfx::{
        draw_list::{Color, DrawList, Rect},
        font::{Align, Font},
    },
    ui::{
        feedback::Feedback,
        fonts::{FontRef, Fonts, text},
        glyphs::{Button, GlyphStyle, button_width, draw_button},
        theme::{Theme, themes},
    },
};

use effects::Effects;
pub use kit::gfx::layer::Layer;
pub use paint::{Drawing, GLASS, Paint};

/// In the order of [`Fonts`].
const FACES: [&str; 6] = [
    "inter-regular",
    "inter-semibold",
    "montserrat-medium",
    "dejavu-sans-mono",
    "press-start-2p",
    "patrick-hand",
];
/// The kit's motion is made for steps up to this.
const LONGEST_STEP: f32 = 0.05;

/// Read one of the kit's fonts.
pub fn face(context: &Context<'_>, name: &str) -> Result<Rc<Font>> {
    let path = format!("assets/hui/fonts/{name}.huifont");
    let Some(file) = context.platform.read(&path) else {
        return Err(Error::File(path));
    };
    Ok(Rc::new(Font::load(&file).map_err(Error::Data)?))
}

fn faces(context: &Context<'_>) -> Result<[Rc<Font>; 6]> {
    let mut fonts = Vec::new();
    for face in FACES {
        fonts.push(self::face(context, face)?);
    }
    Ok(array::from_fn(|i| fonts[i].clone()))
}

/// The theme of what the samples add to a design.
pub fn theme() -> &'static Theme {
    let own = themes().iter().find(|theme| theme.id == "tiles");
    own.unwrap_or(&themes()[0])
}

/// The kit with its fonts, pictures, settings and controller.
pub struct Kit {
    pub paint: Paint,
    /// What a design receives.
    pub context: concept::Context,
    effects: Effects,
    tracker: InputTracker,
    /// Buttons that were held in the last step.
    held: Option<u32>,
    /// Seconds since the start, and in the last step.
    time: f64,
    passed: f32,
    /// Seconds and frames since the rate was measured.
    rate: (f32, u16),
    /// Show the same numbers every time.
    fixed: bool,
    /// Steps since the start.
    steps: u32,
}

impl Kit {
    /// Everything, for the designs.
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let (faces, fonts) = Self::fonts(context)?;
        let mut catalog = Catalog::default();
        let covers: Vec<_> = (0..catalog.size())
            .map(|index| {
                let list = DrawList::default();
                let backdrop = catalog.draw_cover(index, &fonts, &list);
                Drawing { backdrop, list }
            })
            .collect();
        for index in 0..covers.len() {
            // The name 0 is no picture.
            catalog.set_cover(index, index as u32 + 1);
        }
        let size = [Catalog::COVER_SIZE; 2];
        let paint = Self::paint(context, &faces, size, &covers)?;
        Ok(Self::with(context, paint, fonts, catalog, true))
    }

    /// Only the fonts, the sounds of the buttons, and pictures of its own.
    pub fn plain(context: &Context<'_>, size: [u32; 2], pictures: &[Drawing]) -> Result<Self> {
        let (faces, fonts) = Self::fonts(context)?;
        let paint = Self::paint(context, &faces, size, pictures)?;
        Ok(Self::with(context, paint, fonts, Catalog::default(), false))
    }

    fn fonts(context: &Context<'_>) -> Result<([Rc<Font>; 6], Fonts)> {
        let faces = faces(context)?;
        let [regular, semibold, display, mono, pixel, hand] = array::from_fn(|i| FontRef {
            font: faces[i].clone(),
            texture: Paint::font(i),
        });
        let fonts = Fonts {
            regular,
            semibold,
            display,
            mono,
            pixel,
            hand,
        };
        Ok((faces, fonts))
    }

    fn paint(
        context: &Context<'_>,
        faces: &[Rc<Font>; 6],
        size: [u32; 2],
        pictures: &[Drawing],
    ) -> Result<Paint> {
        let faces = faces.each_ref().map(Rc::as_ref);
        Paint::new(context, context.depth, &faces, size, pictures)
    }

    fn with(
        context: &Context<'_>,
        paint: Paint,
        fonts: Fonts,
        catalog: Catalog,
        music: bool,
    ) -> Self {
        Self {
            paint,
            context: concept::Context {
                fonts: Rc::new(fonts),
                catalog: Rc::new(catalog),
                settings: Rc::new(Cell::new(Settings::default())),
                ..Default::default()
            },
            effects: Effects::new(context, music),
            tracker: InputTracker::default(),
            held: None,
            time: 0.0,
            passed: 0.0,
            rate: (0.0, 0),
            fixed: context.reference,
            steps: 0,
        }
    }

    /// Move the time and the controller, and return them for the kit.
    pub fn step(&mut self, input: &Input, seconds: f32) -> (InputFrame, f32) {
        self.time += f64::from(seconds);
        self.passed = seconds;
        self.measure(seconds);
        let mut settings = self.tracker.settings();
        settings.swap_confirm = self.context.settings.get().swap_confirm;
        self.tracker.set_settings(settings);
        let now = (self.time * 1e6) as u64;
        let [left_x, left_y, right_x, right_y] = input.sticks.map(|v| (i16::from(v) + 128) as u8);
        let sample = |buttons| PadSample {
            buttons,
            left_x,
            left_y,
            right_x,
            right_y,
            l2: input.triggers[0],
            r2: input.triggers[1],
            connected: input.connected,
            timestamp_us: now,
        };
        // Buttons that were held before the first step are not pressed in it.
        let before = match self.held {
            Some(held) => held,
            None => {
                let held = input.held & !input.pressed;
                self.tracker.update(&[sample(held)], now);
                held
            }
        };
        self.held = Some(input.held);
        // A button can go down and up again between two frames.
        let down = sample(before | input.pressed);
        let frame = self.tracker.update(&[down, sample(input.held)], now);
        (frame, seconds.min(LONGEST_STEP))
    }

    /// Use the saved settings, and save their changes. Test runs always start
    /// with the same ones.
    pub fn open_settings(&mut self, context: &Context<'_>) {
        if context.live {
            let settings = self.effects.open_settings(context.platform);
            self.context.settings.set(settings);
        }
    }

    /// Play the sounds of the last step in a set, and do the rest that it asked
    /// for. The controller's light gets the accent.
    pub fn act(
        &mut self,
        platform: &dyn Platform,
        feedback: &Feedback,
        design: (SoundSet, Option<Color>),
        leaving: bool,
    ) {
        let settings = self.context.settings.get();
        let time = (self.passed, leaving);
        self.effects
            .step(platform, &settings, feedback, design, time);
    }

    /// Note how long the frames take, for designs that show it.
    fn measure(&mut self, seconds: f32) {
        let mut numbers = self.context.telemetry.borrow_mut();
        let [draws, shapes] = self.paint.counts;
        (numbers.draw_calls, numbers.instances) = (draws, shapes);
        numbers.uptime = self.time;
        if self.fixed {
            // Those of the original's test runs.
            let step = self.steps;
            self.steps += 1;
            let jitter = (step * 7919 % 97) as f32 / 97.0;
            let slow = if step.is_multiple_of(211) { 5.5 } else { 0.0 };
            numbers.push(16.3 + jitter * 0.8 + slow);
            (numbers.fps, numbers.average_ms) = (59.9, 16.7);
            numbers.voices = (step / 40 % 4) as i32;
            return;
        }
        numbers.voices = self.effects.voices() as i32;
        numbers.push(seconds * 1000.0);
        let (time, frames) = (self.rate.0 + seconds, self.rate.1 + 1);
        self.rate = (time, frames);
        if time >= 0.5 {
            numbers.fps = f32::from(frames) / time;
            numbers.average_ms = time * 1000.0 / f32::from(frames);
            self.rate = (0.0, 0);
        }
    }
}

/// Leaving a sample whose design uses every button: hold Options.
#[derive(Default)]
pub struct Leave {
    held: f32,
    pub done: bool,
}

impl Leave {
    const SECONDS: f32 = 1.0;
    /// A short press is the design's, and shows nothing.
    const DELAY: f32 = 0.15;

    pub fn step(&mut self, input: &Input, seconds: f32) {
        self.held = match input.held & crate::input::button::OPTIONS {
            0 => 0.0,
            _ => self.held + seconds,
        };
        self.done |= self.held >= Self::SECONDS;
    }

    pub fn draw(&self, list: &DrawList, fonts: &Fonts, theme: &Theme) {
        const LABEL: &str = "Back to the menu";
        const SIZE: f32 = 34.0;
        if self.held < Self::DELAY {
            return;
        }
        let shown = ((self.held - Self::DELAY) / 0.12).min(1.0);
        let button = button_width(Button::Options, SIZE);
        let words = fonts.semibold.measure(LABEL, 26.0, 0.0);
        let width = 120.0 + button + words;
        let plate = Rect::new(
            960.0 - width * 0.5,
            44.0 - (1.0 - shown) * 20.0,
            width,
            76.0,
        );
        let shadow = match theme.shadow.a > 0.0 {
            true => theme.shadow.with_alpha(0.5),
            false => Color::rgb(0, 0.4),
        };
        list.push_opacity(shown);
        list.shadow(plate, 38.0, 26.0, shadow);
        list.rounded_rect(plate, 38.0, theme.surface.with_alpha(0.96));
        let (x, y) = (plate.x + 46.0, plate.cy());
        let part = (self.held / Self::SECONDS).min(1.0);
        list.ring(x, y, 24.0, 6.0, theme.surface_high);
        list.arc(x, y, 24.0, 6.0, 0.0, TAU * part, theme.accent, false);
        let glyphs = match theme.dark {
            true => GlyphStyle::dark(),
            false => GlyphStyle::light(),
        };
        draw_button(
            list,
            fonts,
            &glyphs,
            Button::Options,
            plate.x + 88.0,
            y,
            SIZE,
        );
        let x = plate.x + 100.0 + button;
        text(
            list,
            &fonts.semibold,
            LABEL,
            x,
            y + 9.0,
            26.0,
            theme.text,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }
}
