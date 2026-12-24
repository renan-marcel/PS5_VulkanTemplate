// SPDX-License-Identifier: GPL-3.0-or-later
//! Every sample, by name.
use crate::{Context, Error, Result, Sample};
use alloc::boxed::Box;

mod foundation;
mod starter;

/// A sample that can be created.
pub struct Entry {
    /// Name used in files and test runs.
    pub name: &'static str,
    /// What the buttons do.
    pub controls: &'static str,
    /// Creates it.
    pub create: fn(&Context<'_>) -> Result<Box<dyn Sample>>,
}

/// The first one runs by default.
pub const ALL: &[Entry] = &[starter::ENTRY, foundation::ENTRY];

/// Find a sample.
pub fn find(name: Option<&str>) -> Result<&'static Entry> {
    match name {
        None => Ok(&ALL[0]),
        Some(name) => ALL
            .iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| Error::Sample(name.into())),
    }
}
