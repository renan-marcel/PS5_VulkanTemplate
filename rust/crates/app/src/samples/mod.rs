// SPDX-License-Identifier: GPL-3.0-or-later
//! Every sample, by name.
use crate::{Context, Error, Extras, Result, Sample};
use alloc::{boxed::Box, format, string::String, vec::Vec};

mod bloom;
pub mod computecloth;
pub mod computecullandlod;
mod computeparticles;
mod deferred;
pub mod descriptorbenchmark;
mod descriptorindexing;
mod dynamicrendering;
mod foundation;
pub mod framepacing;
pub mod freezediagnostic;
pub mod geometrybenchmark;
mod gltfloading;
pub mod gltfskinning;
pub mod hizocclusion;
mod imgui;
mod indirectdraw;
mod instancing;
pub mod memorystress;
pub mod menu;
mod meshshader;
mod multisampling;
pub mod multithreadrecording;
mod orbitalstation;
mod parallaxmapping;
mod pathtracing;
mod pbrtexture;
pub mod pipelinecache;
mod planarreflections;
mod rayquery;
mod raytracingao;
mod raytracingbasic;
mod raytracingdenoiser;
mod raytracingdynamic;
pub mod raytracinggi;
mod raytracingmaterials;
pub mod raytracingprocedural;
mod raytracingreflections;
mod raytracingrefractions;
mod raytracingshadows;
mod raytracingsoftshadows;
mod reprojection;
mod shadowmapping;
mod shadowmappingcascade;
mod ssao;
mod ssr;
mod starter;
mod temporalupscale;
pub mod terraintessellation;
pub mod texturecompression;
mod texturemipmapgen;
mod uikit;
mod uioverlay;
mod uiscreen;
mod volumetriclighting;
mod water;

/// A page of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Techniques and interfaces.
    Graphics,
    /// What measures or stresses the console and its driver.
    Tests,
    /// Everything that traces rays.
    Rays,
}

impl Group {
    /// In the order of the menu.
    pub const ALL: [Self; 3] = [Self::Graphics, Self::Tests, Self::Rays];

    /// Name for people.
    pub fn title(self) -> &'static str {
        match self {
            Self::Graphics => "Graphics",
            Self::Tests => "Hardware & Driver Tests",
            Self::Rays => "Ray Tracing Laboratory",
        }
    }
}

/// Samples that a second page of the menu also shows, by name.
const SHORTCUTS: &[(Group, &str)] = &[
    (Group::Tests, "foundation"),
    (Group::Rays, "rayquery"),
    (Group::Rays, "orbitalstation"),
];

/// A sample that can be created.
pub struct Entry {
    /// Name used in files, reports and test runs. It never changes.
    pub name: &'static str,
    /// Its page of the menu.
    pub group: Group,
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
    computecullandlod::ENTRY,
    multisampling::ENTRY,
    texturemipmapgen::ENTRY,
    pbrtexture::ENTRY,
    parallaxmapping::ENTRY,
    planarreflections::ENTRY,
    water::ENTRY,
    terraintessellation::ENTRY,
    ssr::ENTRY,
    hizocclusion::ENTRY,
    volumetriclighting::ENTRY,
    reprojection::ENTRY,
    temporalupscale::ENTRY,
    orbitalstation::ENTRY,
    gltfskinning::ENTRY,
    ssao::ENTRY,
    shadowmappingcascade::ENTRY,
    dynamicrendering::ENTRY,
    computeparticles::ENTRY,
    computecloth::ENTRY,
    descriptorindexing::ENTRY,
    meshshader::ENTRY,
    rayquery::ENTRY,
    raytracingbasic::ENTRY,
    raytracingmaterials::ENTRY,
    raytracingshadows::ENTRY,
    raytracingsoftshadows::ENTRY,
    raytracingreflections::ENTRY,
    raytracingrefractions::ENTRY,
    raytracingao::ENTRY,
    raytracingdynamic::ENTRY,
    raytracingprocedural::ENTRY,
    raytracingdenoiser::ENTRY,
    raytracinggi::ENTRY,
    pathtracing::ENTRY,
    foundation::ENTRY,
    memorystress::ENTRY,
    texturecompression::ENTRY,
    pipelinecache::ENTRY,
    multithreadrecording::ENTRY,
    freezediagnostic::ENTRY,
    framepacing::ENTRY,
    descriptorbenchmark::ENTRY,
    geometrybenchmark::ENTRY,
    uiscreen::ENTRY,
    uioverlay::ENTRY,
    imgui::ENTRY,
    uikit::ENTRY,
];

/// The samples that this GPU can run.
pub fn usable(extras: &Extras) -> Vec<&'static Entry> {
    ALL.iter().filter(|entry| (entry.needs)(extras)).collect()
}

/// The places of a list of samples on each page of the menu, shortcuts last.
/// Pages without samples are left out.
pub fn pages(list: &[&'static Entry]) -> Vec<(Group, Vec<usize>)> {
    let pages = Group::ALL.map(|group| {
        let own = (0..list.len()).filter(|&at| list[at].group == group);
        let others = (0..list.len()).filter(|&at| SHORTCUTS.contains(&(group, list[at].name)));
        let own: Vec<_> = own.collect();
        // A page with nothing but shortcuts helps nobody.
        match own.is_empty() {
            true => (group, own),
            false => (group, own.into_iter().chain(others).collect()),
        }
    });
    pages.into_iter().filter(|(_, at)| !at.is_empty()).collect()
}

/// A place in a list of samples, and what the sample shows there. Most samples
/// have only one thing to show, with an empty name.
pub type Choice = (usize, &'static str);

/// What a sample can start with, by name.
fn variants(entry: &Entry) -> &'static [&'static str] {
    match entry.name {
        "uikit" => uikit::VARIANTS,
        "geometrybenchmark" => geometrybenchmark::VARIANTS,
        "raytracingbasic" => raytracingbasic::VARIANTS,
        "raytracingmaterials" => raytracingmaterials::VARIANTS,
        "raytracingshadows" => raytracingshadows::VARIANTS,
        "raytracingsoftshadows" => raytracingsoftshadows::VARIANTS,
        "raytracingreflections" => raytracingreflections::VARIANTS,
        "raytracingrefractions" => raytracingrefractions::VARIANTS,
        "raytracingao" => raytracingao::VARIANTS,
        "raytracingdynamic" => raytracingdynamic::VARIANTS,
        "raytracingprocedural" => raytracingprocedural::VARIANTS,
        "raytracingdenoiser" => raytracingdenoiser::VARIANTS,
        "raytracinggi" => raytracinggi::VARIANTS,
        "pathtracing" => pathtracing::VARIANTS,
        "descriptorbenchmark" => descriptorbenchmark::VARIANTS,
        "memorystress" => memorystress::VARIANTS,
        "texturecompression" => texturecompression::VARIANTS,
        "multithreadrecording" => multithreadrecording::VARIANTS,
        "hizocclusion" => hizocclusion::VARIANTS,
        "volumetriclighting" => volumetriclighting::VARIANTS,
        "reprojection" => reprojection::VARIANTS,
        "orbitalstation" => orbitalstation::VARIANTS,
        "temporalupscale" => temporalupscale::VARIANTS,
        "ssr" => ssr::VARIANTS,
        "terraintessellation" => terraintessellation::VARIANTS,
        "water" => water::VARIANTS,
        "computecloth" => computecloth::VARIANTS,
        "computecullandlod" => computecullandlod::VARIANTS,
        "gltfskinning" => gltfskinning::VARIANTS,
        "ssao" => ssao::VARIANTS,
        "shadowmappingcascade" => shadowmappingcascade::VARIANTS,
        "planarreflections" => planarreflections::VARIANTS,
        "parallaxmapping" => parallaxmapping::VARIANTS,
        _ => &[],
    }
}

/// The screen of the menu that this name means, which is empty for the first.
pub fn menu_screen(name: &str) -> Option<&'static str> {
    if name == menu::ENTRY.name {
        return Some("");
    }
    let (_, screen) = name
        .split_once('.')
        .filter(|(menu, _)| *menu == menu::ENTRY.name)?;
    menu::VARIANTS.iter().copied().find(|own| *own == screen)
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
    fn shortcuts_are_the_same_samples() {
        for (i, entry) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|other| other.name != entry.name));
        }
        for &(group, name) in SHORTCUTS {
            let entry = ALL.iter().find(|entry| entry.name == name).unwrap();
            assert_ne!(entry.group, group);
        }
        let all: Vec<_> = ALL.iter().collect();
        let shown: usize = pages(&all).iter().map(|(_, at)| at.len()).sum();
        assert_eq!(shown, ALL.len() + SHORTCUTS.len());
        // Tests and reports go through each sample once.
        let names = choices(&all).filter(|(_, variant)| variant.is_empty());
        assert_eq!(names.count(), ALL.len());
    }

    #[test]
    fn pages_without_rays_stay() {
        let plain = usable(&Extras::default());
        let found = pages(&plain);
        let groups: Vec<_> = found.iter().map(|&(group, _)| group).collect();
        assert_eq!(groups, [Group::Graphics, Group::Tests]);
        for (_, places) in &found {
            assert!(places.iter().all(|&at| plain[at].name != "rayquery"));
        }
        assert_eq!(pages(&[]), []);
    }

    #[test]
    fn other_samples_run_without_extras() {
        let plain = usable(&Extras::default());
        assert_eq!(plain.len(), ALL.len() - 15);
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
