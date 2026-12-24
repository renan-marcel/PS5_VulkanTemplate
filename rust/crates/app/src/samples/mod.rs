// SPDX-License-Identifier: GPL-3.0-or-later
//! Every sample, by name.
use crate::{Context, Error, Extras, Result, Sample};
use alloc::{boxed::Box, vec::Vec};

mod bloom;
mod computeparticles;
mod deferred;
mod descriptorindexing;
mod dynamicrendering;
mod foundation;
mod gltfloading;
mod imgui;
mod indirectdraw;
mod instancing;
pub mod menu;
mod meshshader;
mod multisampling;
mod pbrtexture;
mod rayquery;
mod shadowmapping;
mod starter;
mod texturemipmapgen;
mod uioverlay;
mod uiscreen;

/// A sample that can be created.
pub struct Entry {
    /// Name used in files and test runs.
    pub name: &'static str,
    /// Name for people.
    pub title: &'static str,
    /// What it shows.
    pub about: &'static str,
    /// Whether a GPU can run it.
    pub needs: fn(&Extras) -> bool,
    /// Whether every button is the sample's. Then it says itself when the user
    /// left ([`Sample::left`]).
    pub whole_pad: bool,
    /// A counted run of this length ends at the same moment as the picture of
    /// the original demo in `ps5/reference`.
    pub frames: u32,
    /// What the buttons do.
    pub controls: &'static str,
    /// Creates it.
    pub create: fn(&Context<'_>) -> Result<Box<dyn Sample>>,
}

/// In the order of the menu.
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
    descriptorindexing::ENTRY,
    meshshader::ENTRY,
    rayquery::ENTRY,
    foundation::ENTRY,
    uiscreen::ENTRY,
    uioverlay::ENTRY,
    imgui::ENTRY,
];

/// The samples that this GPU can run.
pub fn usable(extras: &Extras) -> Vec<&'static Entry> {
    ALL.iter().filter(|entry| (entry.needs)(extras)).collect()
}

/// Find the position of a sample in a list.
pub fn find(list: &[&Entry], name: &str) -> Result<usize> {
    list.iter()
        .position(|entry| entry.name == name)
        .ok_or_else(|| Error::Sample(name.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_samples_run_without_extras() {
        let plain = usable(&Extras::default());
        assert_eq!(plain.len(), ALL.len() - 3);
        assert!(find(&plain, "starter").is_ok());
        for name in ["descriptorindexing", "meshshader", "rayquery", "other"] {
            let missing = Error::Sample(name.into());
            assert_eq!(find(&plain, name), Err(missing));
        }
    }
}
