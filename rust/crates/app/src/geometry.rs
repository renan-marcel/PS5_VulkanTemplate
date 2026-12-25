// SPDX-License-Identifier: GPL-3.0-or-later
//! What the camera sees, as images for later passes: colors, normals and depth.
use crate::{
    Context, Result,
    draw::{self, Field, Look, Mesh, Target},
    gpu::{self, shader},
    metrics::Pass,
    model::{Model, Picture},
};
use alloc::{vec, vec::Vec};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording, Sampler,
    Slot, Stage, vk,
};

/// The last number is how much a surface shines, from 0 to 1.
const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const NORMALS: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;

/// A model with a color and a normal map for each part.
pub struct Thing {
    mesh: Mesh,
    /// The last one is for parts without a picture.
    skins: Vec<DescriptorSet>,
    pub shine: usize,
}

impl Thing {
    /// Draw every part with its skin as set 1.
    ///
    /// # Safety
    /// The bound pipeline must have the fields of [`FIELDS`], and this layout.
    pub unsafe fn draw(&self, frame: &mut Recording, layout: &PipelineLayout) {
        unsafe {
            self.mesh.bind(frame);
            for part in &self.mesh.parts {
                let skin = part.picture.unwrap_or(self.skins.len() - 1);
                draw::bind(frame, layout, 1, &self.skins[skin]);
                let (api, commands) = frame.raw();
                api.cmd_draw_indexed(commands, part.count, 1, part.first, 0, 0);
            }
        }
    }
}

pub const FIELDS: &[Field] = &[Field::Position, Field::Normal, Field::Texture, Field::Color];

pub struct Geometry {
    images: Target,
    /// Set 1 of every pipeline that draws a [`Thing`].
    pub skins: DescriptorLayout,
    layout: PipelineLayout,
    /// One for each amount of shine.
    pipelines: Vec<Pipeline>,
    smooth: Sampler,
    flat: Image,
}

impl Geometry {
    /// As large as the screen.
    pub fn new(context: &Context<'_>, scene: &DescriptorLayout, shines: &[u32]) -> Result<Self> {
        Self::sized(context, context.extent, scene, shines)
    }

    /// Set 0 of `scene` starts with the projection and
    /// the view. `shines` are in percent.
    pub fn sized(
        context: &Context<'_>,
        extent: vk::Extent2D,
        scene: &DescriptorLayout,
        shines: &[u32],
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots = [0, 1].map(|binding| Slot::new(binding, kind, fragment));
        let skins = DescriptorLayout::new(device, &slots)?;
        let layout = PipelineLayout::new(device, &[scene, &skins], &[])?;
        let pipelines = shines.iter().map(|&shine| {
            let look = Look {
                shaders: &[
                    Stage::new(vertex, shader!("rust/ssao/fill.vert.spv")),
                    Stage {
                        constants: &[shine],
                        ..Stage::new(fragment, shader!("rust/ssao/fill.frag.spv"))
                    },
                ],
                fields: FIELDS,
                colors: &[COLOR, NORMALS],
                depth: DEPTH,
                ..Look::DEFAULT
            };
            // The shaders read these fields and these sets.
            unsafe { look.build(&layout) }
        });
        let flat = Picture {
            pixels: [128, 128, 255, 255].into(),
            ..Picture::white()
        };
        let repeat = vk::SamplerAddressMode::REPEAT;
        Ok(Self {
            images: Target::with_depth(device, extent, &[COLOR, NORMALS], DEPTH)?,
            pipelines: pipelines.collect::<Result<_>>()?,
            smooth: gpu::sampler(context, vk::Filter::LINEAR, repeat, 16.0)?,
            flat: gpu::texture(context, &flat, false)?,
            skins,
            layout,
        })
    }

    /// `maps` are the color and the normals of the whole model. Without them it
    /// has its own pictures. `shine` is a place in the list of [`Self::new`].
    pub fn thing(
        &self,
        context: &Context<'_>,
        model: &Model,
        maps: Option<(&Image, &Image)>,
        shine: usize,
    ) -> Result<Thing> {
        let skin = |color: &Image, bumps: &Image| {
            let bindings = [
                Binding::Texture(color, &self.smooth),
                Binding::Texture(bumps, &self.smooth),
            ];
            DescriptorSet::new(&self.skins, &bindings)
        };
        let mut mesh = Mesh::new(context, model)?;
        let skins = match maps {
            Some((color, bumps)) => {
                mesh.parts.iter_mut().for_each(|part| part.picture = None);
                vec![skin(color, bumps)?]
            }
            None => {
                let white = Picture::white();
                let all = model.pictures.iter().chain([&white]).map(|picture| {
                    let color = gpu::texture(context, picture, true)?;
                    Ok(skin(&color, &self.flat)?)
                });
                all.collect::<Result<_>>()?
            }
        };
        Ok(Thing { mesh, skins, shine })
    }

    pub fn colors(&self) -> &Image {
        &self.images.colors[0]
    }

    /// The camera's directions, folded as in `lens.glsl`: of the triangle, and
    /// with its small bumps.
    pub fn normals(&self) -> &Image {
        &self.images.colors[1]
    }

    pub fn depth(&self) -> &Image {
        self.images.depth.as_ref().expect("made with a depth")
    }

    pub fn pass(&self) -> Pass {
        self.images.pass("geometry")
    }

    /// Fill the images in one measured pass.
    ///
    /// # Safety
    /// No pass may be open, and `scene` must fit the layout given to
    /// [`Self::new`].
    pub unsafe fn run(&self, frame: &mut Recording, scene: &DescriptorSet, things: &[Thing]) {
        unsafe {
            self.images.begin(frame);
            for thing in things {
                frame.bind_pipeline(&self.pipelines[thing.shine], &[]);
                draw::bind(frame, &self.layout, 0, scene);
                thing.draw(frame, &self.layout);
            }
            self.images.end(frame);
            frame.mark();
        }
    }
}
