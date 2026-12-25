// SPDX-License-Identifier: GPL-3.0-or-later
//! The interface kit's gallery: every design, one at a time.
//!
//! A variant names a design. It plays the design's tour, the scripted input
//! that the pictures of the original were made with.
use super::{Entry, Group};
use crate::{
    Context, Error, Platform, Result, Sample,
    input::Input,
    ui::{self, GLASS, Kit, Layer, Leave},
};
use alloc::boxed::Box;
use kit::{
    app::{shell::Shell, tour::Tour},
    core::input::Action,
    gfx::draw_list::DrawList,
};
use ps5_vulkan::Recording;

pub const ENTRY: Entry = Entry {
    name: "uikit",
    group: Group::Graphics,
    title: "UI designs",
    about: "Twenty-one complete interfaces, from a console's home screen to an inventory",
    needs: |_| true,
    whole_pad: true,
    frames: 300,
    controls: "L1 and R1 change the design, the touchpad explains it, \
               holding Options for a second comes back to this menu",
    create,
};

/// The names of the designs, in their order.
pub const VARIANTS: &[&str] = &[
    "aurora",
    "paper",
    "neon",
    "editorial",
    "carousel",
    "radial",
    "hud",
    "dashboard",
    "player",
    "keyboard",
    "constellation",
    "terminal",
    "store",
    "trophies",
    "files",
    "inventory",
    "boot",
    "settings",
    "themes",
    "components",
    "toolbox",
];

struct Gallery {
    kit: Kit,
    shell: Shell,
    tour: Option<Tour>,
    /// How much longer the first step is.
    first: f32,
    leave: Leave,
    plate: DrawList,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let mut kit = Kit::new(context)?;
    if context.variant.get().is_empty() {
        kit.open_settings(context);
    }
    let shell = Shell::new(&kit.context, GLASS, "PS5 Vulkan Template");
    let tour = match context.variant.get() {
        "" => None,
        name => Some(Tour::new(&shell, name).ok_or_else(|| Error::Sample(name.into()))?),
    };
    Ok(Box::new(Gallery {
        kit,
        shell,
        tour,
        // The first step of the original's test runs is as long as three.
        first: if context.reference { 3.0 } else { 1.0 },
        leave: Leave::default(),
        plate: DrawList::default(),
    }))
}

impl Sample for Gallery {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.leave.step(input, seconds);
        let seconds = seconds * core::mem::replace(&mut self.first, 1.0);
        let (mut input, seconds) = self.kit.step(input, seconds);
        if let Some(tour) = &mut self.tour {
            input = tour.step(&mut self.shell, seconds);
        }
        self.shell.update(&input, seconds);
        // A design answers the Circle that it uses with a sound. The tours
        // press it for the designs.
        let unused = input.is_pressed(Action::Back) && self.shell.feedback().cues.is_empty();
        self.leave.done |= unused && self.tour.is_none();
    }

    fn act(&mut self, platform: &dyn Platform) {
        let info = self.shell.designs()[self.shell.current()].info();
        let design = (info.sounds, Some(info.accent));
        let feedback = self.shell.feedback();
        self.kit.act(platform, feedback, design, self.leave.done);
    }

    fn left(&self) -> bool {
        self.leave.done
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        self.shell.compose();
        self.plate.clear();
        let fonts = &self.kit.context.fonts;
        self.leave.draw(&self.plate, fonts, ui::theme());
        let mut layers = self.shell.layers();
        layers.push(Layer::List(&self.plate));
        unsafe { self.kit.paint.prepare(frame, slot, &layers) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.kit.paint.draw(frame, slot) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit::{app::concept, concepts::registry::DESIGNS};

    #[test]
    fn every_design_has_a_variant() {
        let context = concept::Context::default();
        let names = DESIGNS.iter().map(|make| make(&context).info().id);
        assert!(names.eq(VARIANTS.iter().copied()));
    }
}
