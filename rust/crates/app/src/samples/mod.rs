// SPDX-License-Identifier: GPL-3.0-or-later
//! Every sample, by name.
use crate::{Context, Error, Extras, Result, Sample};
use alloc::{boxed::Box, format, string::String, vec::Vec};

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
mod uikit;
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
    uikit::ENTRY,
];

/// The samples that this GPU can run.
pub fn usable(extras: &Extras) -> Vec<&'static Entry> {
    ALL.iter().filter(|entry| (entry.needs)(extras)).collect()
}

/// A place in a list of samples, and what the sample shows there. Most samples
/// have only one thing to show, with an empty name.
pub type Choice = (usize, &'static str);

/// What a sample can start with, by name.
fn variants(entry: &Entry) -> &'static [&'static str] {
    match entry.name {
        "uikit" => uikit::VARIANTS,
        _ => &[],
    }
}

/// Everything that a list of samples can show.
pub fn choices(list: &[&'static Entry]) -> impl Iterator<Item = Choice> {
    list.iter().enumerate().flat_map(|(at, entry)| {
        let own = variants(entry).iter().copied();
        [""].into_iter()
            .chain(own)
            .map(move |variant| (at, variant))
    })
}

/// The name in files and test runs: `sample`, or `sample.variant`.
pub fn full_name(entry: &Entry, variant: &str) -> String {
    match variant {
        "" => entry.name.into(),
        _ => format!("{}.{variant}", entry.name),
    }
}

/// Find a sample in a list by its full name.
pub fn find(list: &[&'static Entry], name: &str) -> Result<Choice> {
    choices(list)
        .find(|&(at, variant)| full_name(list[at], variant) == name)
        .ok_or_else(|| Error::Sample(name.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_samples_run_without_extras() {
        let plain = usable(&Extras::default());
        assert_eq!(plain.len(), ALL.len() - 3);
        assert_eq!(find(&plain, "starter"), Ok((0, "")));
        let last = plain.len() - 1;
        assert_eq!(find(&plain, "uikit.neon"), Ok((last, "neon")));
        for name in [
            "descriptorindexing",
            "meshshader",
            "rayquery",
            "other",
            "uikit.other",
            "starter.",
        ] {
            let missing = Error::Sample(name.into());
            assert_eq!(find(&plain, name), Err(missing));
        }
    }
}
