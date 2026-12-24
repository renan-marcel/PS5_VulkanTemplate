// SPDX-License-Identifier: GPL-3.0-or-later
//! Every sample, by name.
use crate::{Context, Error, Result, Sample};
use alloc::boxed::Box;

mod bloom;
mod computeparticles;
mod deferred;
mod dynamicrendering;
mod foundation;
mod gltfloading;
mod indirectdraw;
mod instancing;
mod multisampling;
mod pbrtexture;
mod shadowmapping;
mod starter;
mod texturemipmapgen;

/// A sample that can be created.
pub struct Entry {
    /// Name used in files and test runs.
    pub name: &'static str,
    /// A counted run of this length ends at the same moment as the picture of
    /// the original demo in `ps5/reference`.
    pub frames: u32,
    /// What the buttons do.
    pub controls: &'static str,
    /// Creates it.
    pub create: fn(&Context<'_>) -> Result<Box<dyn Sample>>,
}

/// The first one runs by default.
pub const ALL: &[Entry] = &[
    starter::ENTRY,
    gltfloading::ENTRY,
    shadowmapping::ENTRY,
    deferred::ENTRY,
    bloom::ENTRY,
    instancing::ENTRY,
    indirectdraw::ENTRY,
    multisampling::ENTRY,
    texturemipmapgen::ENTRY,
    pbrtexture::ENTRY,
    dynamicrendering::ENTRY,
    computeparticles::ENTRY,
    foundation::ENTRY,
];

/// Find the position of a sample in [`ALL`].
pub fn find(name: &str) -> Result<usize> {
    ALL.iter()
        .position(|entry| entry.name == name)
        .ok_or_else(|| Error::Sample(name.into()))
}
