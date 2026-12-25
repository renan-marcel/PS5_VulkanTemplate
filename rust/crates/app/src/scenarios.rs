// SPDX-License-Identifier: GPL-3.0-or-later
//! The scenarios that a benchmark compares, from the list that the report reads.
use crate::{
    Extras,
    bench::Protocol,
    samples::{self, Entry},
};
use alloc::vec::Vec;

/// The name in a test run that stands for all of them.
pub const NAME: &str = "scenarios";

/// One line of the list.
#[derive(Clone, Copy)]
pub struct Scenario {
    pub entry: &'static Entry,
    pub variant: &'static str,
    /// The sample shows something else without rays, and does not fail.
    rays: bool,
    /// Frames to leave out and to measure, when others make no sense.
    frames: Option<(u32, u32)>,
}

impl Scenario {
    /// Whether this GPU can run what the name says.
    pub fn usable(&self, extras: &Extras) -> bool {
        (self.entry.needs)(extras) && (!self.rays || (extras.rays && extras.tracing))
    }

    /// How long it takes, when the run asks for `usual`.
    pub fn protocol(&self, usual: Protocol) -> Protocol {
        self.frames.map_or(usual, |(warmup, frames)| Protocol {
            warmup,
            frames,
            ..usual
        })
    }
}

fn parse(line: &'static str, every: &[&'static Entry]) -> Option<Scenario> {
    let mut parts = line.split('|').skip(1).map(str::trim);
    let (at, variant) = samples::find(every, parts.next()?).ok()?;
    let rays = parts.next() == Some("rays");
    let frames = parts.next().and_then(|text| {
        let (warmup, frames) = text.split_once(' ')?;
        Some((warmup.parse().ok()?, frames.parse().ok()?))
    });
    Some(Scenario {
        entry: every[at],
        variant,
        rays,
        frames,
    })
}

fn lines() -> impl Iterator<Item = &'static str> {
    let lines = include_str!("scenarios.txt").lines().map(str::trim);
    lines.filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// All of them, in the order of the list.
pub fn all() -> Vec<Scenario> {
    let every: Vec<_> = samples::ALL.iter().collect();
    lines().filter_map(|line| parse(line, &every)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_names_another_scenario() {
        let all = all();
        assert_eq!(all.len(), lines().count());
        let names = |s: &Scenario| samples::full_name(s.entry, s.variant);
        for (at, scenario) in all.iter().enumerate() {
            assert!(all[..at].iter().all(|s| names(s) != names(scenario)));
        }
    }

    #[test]
    fn a_gpu_without_rays_leaves_out_what_needs_them() {
        let (none, both) = (
            Extras::default(),
            Extras {
                rays: true,
                tracing: true,
                ..Extras::default()
            },
        );
        for scenario in all() {
            let name = samples::full_name(scenario.entry, scenario.variant);
            let traced = name.starts_with("raytracing")
                || name.starts_with("pathtracing")
                || ["balanced", "quality", "extreme"].contains(&scenario.variant);
            assert_eq!(scenario.usable(&none), !traced, "{name}");
            assert!(scenario.usable(&both), "{name}");
        }
    }

    #[test]
    fn paths_are_measured_until_the_picture_is_done() {
        let usual = Protocol::DEFAULT;
        for scenario in all() {
            let protocol = scenario.protocol(usual);
            assert_eq!(protocol.repeats, usual.repeats);
            match scenario.entry.name {
                "pathtracing" => assert_eq!((protocol.warmup, protocol.frames), (0, 64)),
                _ => assert_eq!(protocol, usual),
            }
        }
    }
}
