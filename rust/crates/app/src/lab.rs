// SPDX-License-Identifier: GPL-3.0-or-later
//! What the laboratories share: the same buttons, and a page of text and bars.
use crate::{
    Context, Result,
    draw::{self, Look},
    gpu::{self, shader},
    input::{Input, button},
    ui::{Layer, Paint, face, theme},
    window::Rows,
};
use alloc::{rc::Rc, string::String};
use kit::{
    gfx::{
        draw_list::{Color, DrawList},
        font::Align,
    },
    ui::{
        fonts::{FontRef, text},
        theme::Theme,
    },
};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

/// What the user wants from a laboratory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Start,
    Cancel,
    /// Another load, while nothing runs.
    Load,
}

/// Cross starts and cancels, Square chooses the next load, and Triangle shows
/// or hides the times.
pub struct Buttons {
    pub load: usize,
    loads: usize,
    /// Whether the page has times, which differ in every run.
    pub times: bool,
}

impl Buttons {
    pub fn new(load: usize, loads: usize, times: bool) -> Self {
        Self { load, loads, times }
    }

    pub fn step(&mut self, input: &Input, running: bool) -> Option<Ask> {
        if input.pressed(button::TRIANGLE) {
            self.times = !self.times;
        }
        if input.pressed(button::CROSS) {
            return Some(if running { Ask::Cancel } else { Ask::Start });
        }
        if input.pressed(button::SQUARE) && !running {
            self.load = (self.load + 1) % self.loads;
            return Some(Ask::Load);
        }
        None
    }

    /// The same in the window, with names for the loads.
    pub fn settings(&mut self, rows: &mut Rows, running: bool, loads: &[String]) -> Option<Ask> {
        rows.switch("Show times", &mut self.times);
        if running {
            return rows.action("Cancel").then_some(Ask::Cancel);
        }
        let start = rows.action("Start").then_some(Ask::Start);
        let load = rows.choice("Load", &mut self.load, loads);
        start.or(load.then_some(Ask::Load))
    }
}

/// A page over the whole screen, 1920 units wide and 1080 high.
pub struct Page {
    paint: Paint,
    words: FontRef,
    numbers: FontRef,
    pub list: DrawList,
}

pub const LEFT: f32 = 110.0;
pub const RIGHT: f32 = 1810.0;

impl Page {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let faces = [
            face(context, "inter-semibold")?,
            face(context, "dejavu-sans-mono")?,
        ];
        let fonts = faces.each_ref().map(Rc::as_ref);
        let paint = Paint::new(context, context.depth, &fonts, [1; 2], &[])?;
        let [words, numbers] = [0, 1].map(|slot| FontRef {
            font: faces[slot].clone(),
            texture: Paint::font(slot),
        });
        Ok(Self {
            paint,
            words,
            numbers,
            list: DrawList::default(),
        })
    }

    pub fn theme(&self) -> &'static Theme {
        theme()
    }

    /// Start again with a title and what happens now.
    pub fn open(&self, title: &str, state: &str) {
        self.list.clear();
        let theme = theme();
        self.word(title, LEFT, 120.0, 44.0, theme.text);
        self.word(state, LEFT, 164.0, 24.0, theme.text_muted);
    }

    pub fn word(&self, value: &str, x: f32, y: f32, size: f32, color: Color) {
        let list = &self.list;
        text(
            list,
            &self.words,
            value,
            x,
            y,
            size,
            color,
            Align::Left,
            0.0,
        );
    }

    /// A number that ends at `right`.
    pub fn number(&self, value: &str, right: f32, y: f32, size: f32, color: Color) {
        let list = &self.list;
        let font = &self.numbers;
        text(list, font, value, right, y, size, color, Align::Right, 0.0);
    }

    /// # Safety
    /// As for [`crate::Sample::prepare`].
    pub unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.paint.prepare(frame, slot, &[Layer::List(&self.list)]) }
    }

    /// # Safety
    /// As for [`crate::Sample::draw`], after [`Page::prepare`].
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize) {
        unsafe { self.paint.draw(frame, slot) };
    }
}

/// Shows a picture on a part of the page.
pub struct Preview {
    extent: vk::Extent2D,
    layout: PipelineLayout,
    pipeline: Pipeline,
    set: DescriptorSet,
}

impl Preview {
    /// The picture must be ready for fragment shaders when it is drawn.
    pub fn new(context: &Context<'_>, picture: &Image) -> Result<Self> {
        let device = context.device;
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slot = Slot::new(0, kind, vk::ShaderStageFlags::FRAGMENT);
        let slots = DescriptorLayout::new(device, &[slot])?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let set = DescriptorSet::new(&slots, &[Binding::Texture(picture, &sampler)])?;
        let area = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .size(16);
        let layout = PipelineLayout::new(device, &[&slots], &[area])?;
        let look = Look {
            shaders: &[
                Stage::new(
                    vk::ShaderStageFlags::VERTEX,
                    shader!("rust/multithreadrecording/show.vert.spv"),
                ),
                Stage::new(
                    vk::ShaderStageFlags::FRAGMENT,
                    shader!("rust/multithreadrecording/show.frag.spv"),
                ),
            ],
            hidden: false,
            hides: false,
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read this set and the area.
        let pipeline = unsafe { look.build(&layout) }?;
        Ok(Self {
            extent: context.extent,
            layout,
            pipeline,
            set,
        })
    }

    /// Draw it at `left`, `top`, with this width and height, in units of the page.
    ///
    /// # Safety
    /// As for [`crate::Sample::draw`].
    pub unsafe fn draw(&self, frame: &mut Recording, [left, top, wide, high]: [f32; 4]) {
        let area = [
            left / 960.0 - 1.0,
            top / 540.0 - 1.0,
            (left + wide) / 960.0 - 1.0,
            (top + high) / 540.0 - 1.0,
        ];
        let stage = vk::ShaderStageFlags::VERTEX;
        unsafe {
            draw::view_all(frame, self.extent);
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &self.set);
            draw::push(frame, &self.layout, stage, &area.map(f32::to_bits));
            let (api, commands) = frame.raw();
            api.cmd_draw(commands, 6, 1, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_waits_for_the_end() {
        let press = |pressed| Input {
            pressed,
            ..Input::default()
        };
        let mut buttons = Buttons::new(2, 3, false);
        assert_eq!(buttons.step(&press(button::SQUARE), true), None);
        assert_eq!(buttons.step(&press(button::SQUARE), false), Some(Ask::Load));
        assert_eq!(buttons.load, 0);
        assert_eq!(buttons.step(&press(button::CROSS), false), Some(Ask::Start));
        assert_eq!(buttons.step(&press(button::CROSS), true), Some(Ask::Cancel));
        assert_eq!(buttons.step(&press(button::TRIANGLE), true), None);
        assert!(buttons.times);
    }
}
