// SPDX-License-Identifier: GPL-3.0-or-later
//! One complete design of the interface kit: the home screen of a console.
use super::{Entry, Group};
use crate::{
    Context, Platform, Result, Sample,
    input::Input,
    ui::{self, GLASS, Kit, Layer, Leave},
};
use alloc::boxed::Box;
use kit::{
    app::concept::{Concept, Frame},
    audio::cues::Cue,
    concepts::aurora::make_aurora,
    core::input::Action,
    gfx::draw_list::DrawList,
    ui::feedback::Feedback,
};
use ps5_vulkan::Recording;

pub const ENTRY: Entry = Entry {
    name: "uiscreen",
    group: Group::Graphics,
    title: "UI screen",
    about: "One design of the interface kit, a console home screen",
    needs: |_| true,
    whole_pad: true,
    // The first step of the original is as long as three.
    frames: 302,
    controls: "the directions choose a title, Cross shows its details, Triangle marks it, \
               holding Options for a second comes back to this menu",
    create,
};

struct Screen {
    kit: Kit,
    design: Box<dyn Concept>,
    frame: Frame,
    feedback: Feedback,
    /// Whether the first step was made.
    welcomed: bool,
    leave: Leave,
    plate: DrawList,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let kit = Kit::new(context)?;
    let mut design = make_aurora(&kit.context);
    design.enter();
    Ok(Box::new(Screen {
        kit,
        design,
        frame: Frame::default(),
        feedback: Feedback::default(),
        welcomed: false,
        leave: Leave::default(),
        plate: DrawList::default(),
    }))
}

impl Sample for Screen {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.leave.step(input, seconds);
        let (input, seconds) = self.kit.step(input, seconds);
        self.feedback.clear();
        self.design.update(&input, seconds, &mut self.feedback);
        // A design answers the Circle that it uses with a sound.
        let unused = input.is_pressed(Action::Back) && self.feedback.cues.is_empty();
        self.leave.done |= unused;
        if !core::mem::replace(&mut self.welcomed, true) {
            self.feedback.play(Cue::Welcome, 1.0, 0.0, 1.0);
        }
    }

    fn act(&mut self, platform: &dyn Platform) {
        let info = self.design.info();
        let design = (info.sounds, Some(info.accent));
        let leaving = self.leave.done;
        self.kit.act(platform, &self.feedback, design, leaving);
    }

    fn left(&self) -> bool {
        self.leave.done
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let shown = &mut self.frame;
        shown.reset();
        shown.glass_texture = GLASS;
        self.design.draw(shown);
        self.plate.clear();
        let fonts = &self.kit.context.fonts;
        self.leave.draw(&self.plate, fonts, ui::theme());
        let below = [
            Layer::Backdrop(&shown.backdrop, 1.0),
            Layer::List(&shown.scene),
        ];
        let above = [
            Layer::List(&shown.overlay),
            Layer::Backdrop(&shown.post, 1.0),
            Layer::List(&self.plate),
        ];
        let glass = shown.glass.then_some(Layer::Glass);
        let layers: alloc::vec::Vec<_> = below.into_iter().chain(glass).chain(above).collect();
        unsafe { self.kit.paint.prepare(frame, slot, &layers) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.kit.paint.draw(frame, slot) };
        Ok(())
    }
}
