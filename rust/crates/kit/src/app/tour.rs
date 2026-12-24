// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Automated tour: drives a design with scripted input.

use crate::app::concept::TourStep;
use crate::app::shell::Shell;
use crate::core::input::InputFrame;

/// Time for a design's entrance animation to finish before its first picture.
const INTRO_SECONDS: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Start,
    Intro,
    Script,
}

/// Plays one design without a person, with the inputs that its
/// [`tour`](crate::app::concept::Concept::tour) describes.
pub struct Tour {
    /// design being toured
    index: usize,
    /// next step of its script
    step: usize,
    /// seconds into the current wait
    clock: f32,
    stage: Stage,
    /// The original saves the pictures that steps name, each in a frame without
    /// input. This step's frame is over.
    pictured: bool,
}

impl Tour {
    /// Finds the design with this name.
    pub fn new(shell: &Shell, id: &str) -> Option<Self> {
        let index = shell
            .designs()
            .iter()
            .position(|design| design.info().id == id)?;
        Some(Self {
            index,
            step: 0,
            clock: 0.0,
            stage: Stage::Start,
            pictured: false,
        })
    }

    /// Advances the script by dt and returns the input for this frame.
    pub fn step(&mut self, shell: &mut Shell, dt: f32) -> InputFrame {
        let mut input = InputFrame {
            connected: true,
            ..InputFrame::default()
        };
        if self.stage == Stage::Start {
            // show() does nothing for the design already on screen, so leave first.
            if shell.current() == self.index {
                shell.show(self.index + 1, false);
            }
            shell.show(self.index, false);
            shell.hide_banner();
            self.stage = Stage::Intro;
            return input;
        }
        self.clock += dt;
        if self.stage == Stage::Intro {
            if self.clock >= INTRO_SECONDS {
                self.stage = Stage::Script;
                self.clock = 0.0;
            }
            return input;
        }
        let script: &[TourStep] = shell.designs()[self.index].tour();
        let Some(&now) = script.get(self.step) else {
            return input;
        };
        input.stick_x = now.stick_x;
        input.stick_y = now.stick_y;
        input.held = now.hold;
        input.trigger_l = now.trigger_l;
        input.trigger_r = now.trigger_r;
        if self.clock < now.wait {
            return input;
        }
        if !now.capture.is_empty() && !self.pictured {
            self.pictured = true;
            return input;
        }
        self.pictured = false;
        input.pressed = now.press;
        input.held = now.press | now.hold;
        input.nav = now.nav;
        self.step += 1;
        self.clock = 0.0;
        input
    }
}
