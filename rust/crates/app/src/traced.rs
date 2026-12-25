// SPDX-License-Identifier: GPL-3.0-or-later
//! What rays add to the pictures of a [`Station`]: its triangles in a form for
//! them, and one pass for each thing that they answer.
use crate::{
    Context, Result, SLOTS,
    denoise::{Denoiser, Kernel, Path},
    draw,
    gpu::{self, shader},
    hybrid::{self, Painter, READ, Sheet, Values, layouts, seen_bindings},
    metrics::Pass,
    motion::shifted,
    rays::{self, Material, Object, World},
    station::{Moment, Station, halves, pieces},
};
use alloc::vec::Vec;
use glam::{Mat4, Vec2, Vec3};
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, DynamicStructure,
    Image, Place, Rebuild, Recording, Role, Slot, vk,
};

/// Frames that a filter mixes.
const FRAMES: u32 = 24;

/// The station for rays. Rocks are not in it.
pub struct Solid {
    world: World,
    /// Those of the pieces after the doors.
    joints: Vec<usize>,
    layouts: [DescriptorLayout; 2],
    rooms: Vec<(Buffer, DescriptorSet)>,
    /// Copies of the pieces, and what shaders know of them, for each slot.
    lists: Vec<[Buffer; 2]>,
    /// All frames share it. Each build waits for the rays before it.
    scene: DynamicStructure,
}

impl Solid {
    /// Whether this GPU can use it.
    pub fn possible(context: &Context<'_>) -> bool {
        context.extras.rays && context.extras.tracing
    }

    pub fn new(context: &Context<'_>) -> Result<Self> {
        type Use = vk::BufferUsageFlags;
        let device = context.device;
        let (models, joints) = pieces(context)?;
        // The second kind says that a piece is the robot's.
        let materials = [0, 1].map(|kind| Material {
            color: Vec3::ONE,
            kind,
            numbers: [0.0; 4],
        });
        let most = models.len();
        let lists = (0..SLOTS).map(|_| -> Result<_> {
            let host = |size, usage| Buffer::new(device, size, usage, Place::Host);
            let read =
                Use::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR | Use::SHADER_DEVICE_ADDRESS;
            Ok([
                host(most * 64, read)?,
                host(most * 16, Use::STORAGE_BUFFER)?,
            ])
        });
        let layouts = layouts(context)?;
        let nowhere = vk::DeviceOrHostAddressConstKHR { device_address: 0 };
        let fast = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE;
        Ok(Self {
            lists: lists.collect::<Result<_>>()?,
            rooms: draw::uniform_sets(context, hybrid::UNIFORM, &layouts[0], &[])?,
            scene: DynamicStructure::new(device, fast, rays::instances(nowhere), most as u32)?,
            world: World::new(context, &models, &materials)?,
            joints,
            layouts,
        })
    }

    pub fn bytes(&self) -> u64 {
        let meshes = (0..self.world.meshes()).map(|mesh| self.world.size(mesh) as u64);
        meshes.sum::<u64>() + self.scene.structure().size() as u64
    }

    pub fn pass(&self) -> Pass {
        Pass {
            name: "scene for rays",
            extent: vk::Extent2D::default(),
        }
    }

    fn objects(&self, moment: &Moment) -> Vec<Object> {
        let still = [Mat4::IDENTITY].into_iter().chain(halves(moment.doors));
        let still = still.map(|place| (place, 0));
        let robot = self.joints.iter().map(|&joint| (moment.joints[joint], 1));
        let object = |(mesh, (place, material)): (usize, _)| Object {
            mesh,
            place,
            material,
            id: mesh as u32,
            mask: 0xFF,
            record: 0,
        };
        still.chain(robot).enumerate().map(object).collect()
    }

    /// Put every piece where it is at this moment, in one measured pass. `shift`
    /// is how [`Station::run`] moved the picture, as a part of its size.
    ///
    /// # Safety
    /// No pass may be open, and the GPU must have finished the last frame of this
    /// slot.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        slot: usize,
        moment: &Moment,
        (aspect, shift): (f32, Vec2),
    ) -> Result<()> {
        let values = Values {
            camera: moment.camera,
            light: Vec3::Y,
            size: 0.0,
            flags: [0; 4],
            numbers: [0.0; 4],
        };
        let mut room = values.floats(aspect);
        // Rays start where the picture really is, or they would hit the surface
        // that they leave.
        let projection = shifted(moment.camera.projection(aspect), shift);
        room[..16].copy_from_slice(&projection.to_cols_array());
        let (things, copies) = self.world.list(&self.objects(moment))?;
        let words: Vec<_> = copies.iter().map(|c| c.words()).collect::<Result<_>>()?;
        let used: Vec<&AccelerationStructure> = copies.iter().map(|copy| copy.shape).collect();
        let [list, known] = &self.lists[slot];
        let data = vk::DeviceOrHostAddressConstKHR {
            device_address: list.address()?,
        };
        // The list lives as long as this, and nothing else writes it now.
        unsafe {
            self.rooms[slot].0.write(0, gpu::bytes(&room))?;
            list.write(0, gpu::bytes(&words))?;
            known.write(0, gpu::bytes(&things))?;
            frame.keep(list);
            let form = rays::instances(data);
            let count = copies.len() as u32;
            (self.scene).record(frame, Rebuild::Whole, form, count, &used)?;
            frame.mark();
        }
        Ok(())
    }
}

/// One thing that rays answer.
struct Answer {
    /// Of the rays, and of the filters.
    names: [&'static str; 3],
    sheet: Sheet,
    /// For each of the images that take turns.
    sets: [DescriptorSet; 2],
    painter: Painter,
    /// How the shader works.
    how: u32,
    filter: Option<Denoiser>,
    /// How far the filter goes over neighbors.
    holes: u32,
}

impl Answer {
    fn image(&self) -> &Image {
        match &self.filter {
            Some(filter) => filter.both(),
            None => &self.sheet.image,
        }
    }

    fn passes(&self) -> impl Iterator<Item = Pass> + '_ {
        let count = if self.filter.is_some() { 3 } else { 1 };
        (self.names.iter().take(count)).map(|name| self.sheet.pass(name))
    }

    /// # Safety
    /// As for [`Answers::run`].
    unsafe fn run(&mut self, frame: &mut Recording, now: &Now<'_>) {
        let [room, seen, station] = now.sets;
        let words = [self.how, now.turn];
        // The sets match, and the image changes hands in this order.
        unsafe {
            self.sheet.change(frame, READ, Role::COMPUTE_STORAGE);
            let sets = [room, seen, &self.sets[now.film], station];
            (self.painter).run(frame, &sets, &words, self.sheet.extent);
            self.sheet.change(frame, Role::COMPUTE_STORAGE, READ);
            frame.mark();
            if let Some(filter) = &mut self.filter {
                filter.over_time(frame, [room, seen], now.map, FRAMES);
                filter.over_space(frame, [room, seen], Path::Frames, Kernel::Holes(self.holes));
            }
        }
    }
}

/// A frame that asks rays.
struct Now<'a> {
    /// Without that of the answer itself.
    sets: [&'a DescriptorSet; 3],
    film: usize,
    turn: u32,
    /// From the world to this picture.
    map: Mat4,
}

/// How reflections are found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirrors {
    /// In the picture itself, and by rays where it has no answer.
    Mixed,
    /// By rays alone. Rough surfaces need a filter.
    Rough,
}

/// How the edges of the sun's shadows look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sun {
    /// One ray for each pixel says all.
    Hard,
    /// As wide as the sun makes them. They need a filter.
    Soft(u32),
}

/// What to ask rays, each with the size of the picture divided by a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub sun: Option<Sun>,
    pub open: Option<u32>,
    pub mirrors: Option<(Mirrors, u32)>,
    pub bounces: Option<u32>,
}

/// What a picture has that rays start from.
pub struct Starts<'a> {
    pub depths: [&'a Image; 2],
    pub normals: &'a Image,
    /// Colors, and how much they shine.
    pub surfaces: &'a Image,
    /// Reflections that the picture itself has, for [`Mirrors::Mixed`].
    pub known: [&'a Image; 2],
}

/// The answers for one size of the picture.
pub struct Answers {
    /// `[slot][film]`.
    seen: Vec<[DescriptorSet; 2]>,
    sun: Option<Answer>,
    open: Option<Answer>,
    mirrors: Option<Answer>,
    bounces: Option<Answer>,
}

impl Answers {
    pub fn new(
        context: &Context<'_>,
        solid: &Solid,
        station: &Station,
        extent: vk::Extent2D,
        starts: &Starts<'_>,
        wish: &Wish,
    ) -> Result<Self> {
        let device = context.device;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let read = |image| Binding::Texture(image, &exact);
        let scene = solid.scene.structure();
        let seen = solid.lists.iter().map(|[_, things]| -> Result<_> {
            let set = |film: usize| {
                let images = [read(starts.depths[film]), read(starts.normals)];
                let bindings = seen_bindings(solid.world.bindings_in(scene, things), images);
                DescriptorSet::new(&solid.layouts[1], &bindings)
            };
            Ok([set(0)?, set(1)?])
        });
        let compute = vk::ShaderStageFlags::COMPUTE;
        let image = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots = [
            Slot::new(0, vk::DescriptorType::STORAGE_IMAGE, compute),
            Slot::new(1, image, compute),
            Slot::new(2, image, compute),
        ];
        let slots = DescriptorLayout::new(device, &slots)?;
        let [room, view] = &solid.layouts;
        let answer = |names, by: u32, code: &[u32], how, filter: Option<bool>| -> Result<_> {
            let extent = vk::Extent2D {
                width: (extent.width / by).max(1),
                height: (extent.height / by).max(1),
            };
            let sheet = Sheet::new(context, extent)?;
            let set = |film: usize| {
                let bindings = [
                    Binding::StorageImage(&sheet.image),
                    read(starts.known[film]),
                    read(starts.surfaces),
                ];
                DescriptorSet::new(&slots, &bindings)
            };
            let filter = filter.map(|mirrored| {
                let (surfaces, signal) = (starts.surfaces, &sheet.image);
                Denoiser::new(context, [room, view], surfaces, signal, extent, mirrored)
            });
            let layouts = [room, view, &slots, &station.slots];
            Ok(Answer {
                names,
                sets: [set(0)?, set(1)?],
                // The shaders read these sets and two words.
                painter: unsafe { Painter::new(context, &layouts, 2, code) }?,
                how,
                filter: filter.transpose()?,
                holes: 3,
                sheet,
            })
        };
        let sun = wish.sun.map(|sun| {
            let names = ["sun's rays", "sun, over time", "sun, over space"];
            let code = shader!("rust/station/sun.comp.spv");
            match sun {
                Sun::Hard => answer(names, 1, code, 0, None),
                // Shadows of thin things would vanish with more.
                Sun::Soft(by) => Ok(Answer {
                    holes: 2,
                    ..answer(names, by, code, 1, Some(false))?
                }),
            }
        });
        let open = wish.open.map(|by| {
            let names = ["near rays", "near, over time", "near, over space"];
            let code = shader!("rust/station/open.comp.spv");
            answer(names, by, code, 2, Some(false))
        });
        let mirrors = wish.mirrors.map(|(way, by)| {
            let names = [
                "mirrored rays",
                "mirrored, over time",
                "mirrored, over space",
            ];
            let code = shader!("rust/station/mirror.comp.spv");
            match way {
                Mirrors::Mixed => answer(names, by, code, 1, None),
                Mirrors::Rough => answer(names, by, code, 2, Some(true)),
            }
        });
        let bounces = wish.bounces.map(|by| {
            let names = ["bounced rays", "bounced, over time", "bounced, over space"];
            let code = shader!("rust/station/bounce.comp.spv");
            answer(names, by, code, 1, Some(false))
        });
        Ok(Self {
            seen: seen.collect::<Result<_>>()?,
            sun: sun.transpose()?,
            open: open.transpose()?,
            mirrors: mirrors.transpose()?,
            bounces: bounces.transpose()?,
        })
    }

    fn all(&self) -> [&Option<Answer>; 4] {
        [&self.sun, &self.open, &self.bounces, &self.mirrors]
    }

    /// The image of each answer, in the order of [`Ask`].
    pub fn image(&self, ask: Ask) -> Option<&Image> {
        self.all()[ask as usize].as_ref().map(Answer::image)
    }

    pub fn passes(&self, ask: Ask) -> impl Iterator<Item = Pass> + '_ {
        self.all()[ask as usize].iter().flat_map(Answer::passes)
    }

    /// The next frame shows something else.
    pub fn cut(&mut self) {
        let all = [
            &mut self.sun,
            &mut self.open,
            &mut self.bounces,
            &mut self.mirrors,
        ];
        let filters = all.into_iter().flatten();
        (filters.filter_map(|answer| answer.filter.as_mut())).for_each(Denoiser::cut);
    }

    /// Ask one thing, in the passes of [`Self::passes`]. `film` is the image that
    /// this frame filled, `turn` chooses the rays, and `map` goes from the world to
    /// the picture.
    ///
    /// # Safety
    /// No pass may be open, [`Solid::run`] ran in this frame, and compute shaders
    /// can read the images given to [`Self::new`].
    pub unsafe fn run(
        &mut self,
        frame: &mut Recording,
        solid: &Solid,
        station: &DescriptorSet,
        slot: usize,
        ask: Ask,
        (film, turn, map): (usize, u32, Mat4),
    ) {
        let now = Now {
            sets: [&solid.rooms[slot].1, &self.seen[slot][film], station],
            film,
            turn,
            map,
        };
        let answer = match ask {
            Ask::Sun => &mut self.sun,
            Ask::Open => &mut self.open,
            Ask::Bounces => &mut self.bounces,
            Ask::Mirrors => &mut self.mirrors,
        };
        if let Some(answer) = answer {
            // The caller promises the same.
            unsafe { answer.run(frame, &now) };
        }
    }

    /// Bytes of its images.
    pub fn bytes(&self) -> u64 {
        let one = |answer: &Answer| {
            let extent = answer.sheet.extent;
            // Five images of the filter are like it, two have four numbers of 32
            // bits, and one has a single one.
            let filter = if answer.filter.is_some() {
                5 * 8 + 2 * 16 + 4
            } else {
                0
            };
            let each = 8 + filter;
            u64::from(extent.width) * u64::from(extent.height) * each
        };
        self.all().into_iter().flatten().map(one).sum()
    }
}

/// One of the things that rays answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Sun,
    Open,
    Bounces,
    Mirrors,
}
