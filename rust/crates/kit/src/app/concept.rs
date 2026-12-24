// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The contract between the shell and one UI design.

use crate::audio::cues::SoundSet;
use crate::core::input::{Direction, InputFrame};
use crate::core::settings::Settings;
use crate::demo::catalog::Catalog;
use crate::gfx::backdrop_spec::BackdropSpec;
use crate::gfx::draw_list::{Color, DrawList};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};

/// Live numbers about the app itself, for designs that show real data.
#[derive(Clone, Copy)]
pub struct Telemetry {
    /// ring buffer, newest at head - 1
    pub frame_ms: [f32; Telemetry::HISTORY],
    pub head: usize,
    pub fps: f32,
    pub average_ms: f32,
    pub draw_calls: usize,
    pub instances: usize,
    /// sounds playing now
    pub voices: i32,
    /// seconds since the app opened
    pub uptime: f64,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            frame_ms: [0.0; Self::HISTORY],
            head: 0,
            fps: 0.0,
            average_ms: 0.0,
            draw_calls: 0,
            instances: 0,
            voices: 0,
            uptime: 0.0,
        }
    }
}

impl Telemetry {
    pub const HISTORY: usize = 240;

    pub fn push(&mut self, ms: f32) {
        self.frame_ms[self.head] = ms;
        self.head = (self.head + 1) % Self::HISTORY;
    }

    /// age 0 is the newest frame.
    pub fn sample(&self, age: usize) -> f32 {
        self.frame_ms[(self.head + Self::HISTORY - 1 - age % Self::HISTORY) % Self::HISTORY]
    }
}

/// Long-lived services a design receives when it is created. Copies share them.
#[derive(Clone, Default)]
pub struct Context {
    pub fonts: Rc<Fonts>,
    pub catalog: Rc<Catalog>,
    pub telemetry: Rc<RefCell<Telemetry>>,
    /// Live settings. A design that edits them sets settings_changed; the app
    /// applies the change (volumes, button swap, ...) and saves it.
    pub settings: Rc<Cell<Settings>>,
    pub settings_changed: Rc<Cell<bool>>,
}

impl Context {
    /// Edits the live settings.
    pub fn change(&self, edit: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings.get();
        edit(&mut settings);
        self.settings.set(settings);
    }
}

/// One frame of a design, back to front:
///   backdrop  -> scene -> [glass capture] -> overlay -> post
#[derive(Default)]
pub struct Frame {
    /// procedural shader behind everything
    pub backdrop: BackdropSpec,
    /// the screen itself
    pub scene: DrawList,
    /// dialogs and drawers, above the glass capture
    pub overlay: DrawList,
    /// optional overlay shader (scanlines, vignette)
    pub post: BackdropSpec,
    /// Set glass to have the backdrop and scene blurred into glass_texture
    /// before the overlay is drawn; overlay.glass(glass_texture, ...) then
    /// paints frosted panels.
    pub glass: bool,
    pub glass_texture: u32,
}

impl Frame {
    pub fn reset(&mut self) {
        self.backdrop = BackdropSpec::default();
        self.post = BackdropSpec::default();
        self.scene.clear();
        self.overlay.clear();
        self.glass = false;
    }
}

/// One scripted input for the automated tour (host snapshots and the console
/// validation run): wait, optionally save a picture, then send the input.
#[derive(Clone, Copy)]
pub struct TourStep {
    /// seconds before the step acts
    pub wait: f32,
    /// action bits pressed for one frame
    pub press: u32,
    pub nav: Direction,
    /// picture name suffix, taken after the wait
    pub capture: &'static str,
    /// left stick held during the wait
    pub stick_x: f32,
    pub stick_y: f32,
    /// action bits held during the wait
    pub hold: u32,
    /// analog triggers held during the wait
    pub trigger_l: f32,
    pub trigger_r: f32,
}

impl Default for TourStep {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TourStep {
    pub const DEFAULT: Self = Self {
        wait: 0.5,
        press: 0,
        nav: Direction::None,
        capture: "",
        stick_x: 0.0,
        stick_y: 0.0,
        hold: 0,
        trigger_l: 0.0,
        trigger_r: 0.0,
    };
}

#[derive(Clone, Copy)]
pub struct ConceptInfo {
    /// short, lowercase: file names and logs
    pub id: &'static str,
    /// shown in the switcher
    pub name: &'static str,
    /// one line: what the design is for
    pub tagline: &'static str,
    /// repository path of its implementation
    pub source: &'static str,
    pub sounds: SoundSet,
    /// light bar and shell chrome
    pub accent: Color,
    /// listed in the info panel
    pub techniques: &'static [&'static str],
}

impl Default for ConceptInfo {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl ConceptInfo {
    pub const DEFAULT: Self = Self {
        id: "",
        name: "",
        tagline: "",
        source: "",
        sounds: SoundSet::Glass,
        accent: Color::DEFAULT,
        techniques: &[],
    };
}

/// A complete, self-contained UI design. The shell owns the L1/R1 switch and
/// the touchpad info panel; every other input reaches the active design.
pub trait Concept {
    fn info(&self) -> &ConceptInfo;

    /// The design became the active one: restart its entrance animation.
    fn enter(&mut self) {}

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback);

    /// Must not change state: the shell may draw a design more than once per
    /// frame (transitions, the glass copy).
    fn draw(&self, frame: &mut Frame);

    /// Inputs that show the design off; empty means "just look at it".
    fn tour(&self) -> &[TourStep] {
        &[]
    }
}
