// SPDX-License-Identifier: GPL-3.0-or-later
//! Compiled pipelines that stay in storage between runs.
//!
//! There are two files, and a new one replaces the older. If the power goes away
//! in the middle, the other is still whole. Drivers trust what follows their
//! header, so nothing reaches them before its size and checksum are right.
use crate::Platform;
use alloc::vec::Vec;

const FILES: [&str; 2] = ["cache/pipelines-a.cache", "cache/pipelines-b.cache"];
const MARK: &[u8; 8] = b"PS5VKPC\n";
const VERSION: u32 = 1;
/// Mark, version, turn, build, length and checksum.
const HEADER: usize = 8 + 4 + 4 + 8 + 8 + 8;

/// Why a file cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Missing,
    /// Shorter or longer than it says.
    Size,
    /// Not a file of this kind and version.
    Kind,
    /// Written by a program with other shaders.
    Build,
    /// The bytes changed.
    Sum,
    /// From another GPU or driver.
    Driver,
}

impl Fault {
    pub fn text(self) -> &'static str {
        match self {
            Self::Missing => "no file",
            Self::Size => "a file with a wrong size",
            Self::Kind => "a file of another kind",
            Self::Build => "a file of another build",
            Self::Sum => "a damaged file",
            Self::Driver => "a file of another driver",
        }
    }
}

/// FNV-1a. It finds damage, not somebody who wants to deceive.
pub fn sum(start: u64, bytes: &[u8]) -> u64 {
    let step = |sum: u64, byte: &u8| (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    bytes.iter().fold(start, step)
}

pub const SUM: u64 = 0xcbf2_9ce4_8422_2325;

pub fn pack(build: u64, turn: u32, data: &[u8]) -> Vec<u8> {
    let mut file = MARK.to_vec();
    file.extend(VERSION.to_le_bytes());
    file.extend(turn.to_le_bytes());
    file.extend(build.to_le_bytes());
    file.extend((data.len() as u64).to_le_bytes());
    let check = sum(sum(SUM, &file), data);
    file.extend(check.to_le_bytes());
    file.extend(data);
    file
}

/// The turn of a file, and its data.
pub fn unpack(build: u64, file: &[u8]) -> Result<(u32, &[u8]), Fault> {
    let Some((header, data)) = file.split_at_checked(HEADER) else {
        return Err(Fault::Size);
    };
    let word = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| header[at + i]));
    let long = |at: usize| u64::from(word(at)) | u64::from(word(at + 4)) << 32;
    if !header.starts_with(MARK) || word(8) != VERSION {
        return Err(Fault::Kind);
    }
    if long(24) != data.len() as u64 {
        return Err(Fault::Size);
    }
    if long(32) != sum(sum(SUM, &header[..32]), data) {
        return Err(Fault::Sum);
    }
    if long(16) != build {
        return Err(Fault::Build);
    }
    Ok((word(12), data))
}

/// What the storage has.
pub struct Shelf {
    /// The newest data that can be used.
    pub data: Option<Vec<u8>>,
    /// What is wrong with each file.
    pub faults: [Option<Fault>; 2],
    /// Where the next one goes, and its turn.
    next: (usize, u32),
}

impl Shelf {
    /// `fits` tells whether the driver can use some data.
    pub fn open(platform: &dyn Platform, build: u64, fits: &dyn Fn(&[u8]) -> bool) -> Self {
        let mut faults = [None; 2];
        let mut best: Option<(usize, u32, Vec<u8>)> = None;
        for (at, path) in FILES.into_iter().enumerate() {
            let Some(file) = platform.stored(path) else {
                faults[at] = Some(Fault::Missing);
                continue;
            };
            match unpack(build, &file) {
                Err(fault) => faults[at] = Some(fault),
                Ok((_, data)) if !fits(data) => faults[at] = Some(Fault::Driver),
                Ok((turn, data)) => {
                    // The turn may go around.
                    let newer = |old: u32| turn.wrapping_sub(old) as i32 > 0;
                    if best.as_ref().is_none_or(|best| newer(best.1)) {
                        best = Some((at, turn, data.to_vec()));
                    }
                }
            }
        }
        let next = match &best {
            Some((at, turn, _)) => (1 - at, turn.wrapping_add(1)),
            None => (0, 1),
        };
        Self {
            data: best.map(|best| best.2),
            faults,
            next,
        }
    }

    /// Replace the older file. Returns whether it was written.
    pub fn save(&self, platform: &dyn Platform, build: u64, data: &[u8]) -> bool {
        let (at, turn) = self.next;
        platform.write(FILES[at], &pack(build, turn, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::PadSample;
    use core::{cell::RefCell, fmt};
    use std::collections::HashMap;

    #[derive(Default)]
    struct Disk {
        files: RefCell<HashMap<String, Vec<u8>>>,
        /// Bytes that a write leaves when the power goes away.
        cut: Option<usize>,
    }

    use std::string::String;

    impl Platform for Disk {
        fn log(&self, _: fmt::Arguments<'_>) {}
        fn now(&self) -> u64 {
            0
        }
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.files.borrow().get(path).cloned()
        }
        fn write(&self, path: &str, bytes: &[u8]) -> bool {
            let length = self.cut.unwrap_or(bytes.len());
            let part = bytes[..length].to_vec();
            self.files.borrow_mut().insert(path.into(), part);
            self.cut.is_none()
        }
        fn pad(&self, _: &mut [PadSample]) -> usize {
            0
        }
    }

    fn open(disk: &Disk) -> Shelf {
        Shelf::open(disk, 9, &|data| data != b"other")
    }

    #[test]
    fn every_damage_is_found() {
        let file = pack(9, 3, b"code of pipelines");
        assert_eq!(unpack(9, &file), Ok((3, &b"code of pipelines"[..])));
        assert_eq!(unpack(8, &file), Err(Fault::Build));
        for length in 0..file.len() {
            assert_eq!(unpack(9, &file[..length]), Err(Fault::Size), "{length}");
        }
        for at in 0..file.len() * 8 {
            let mut broken = file.clone();
            broken[at / 8] ^= 1 << (at % 8);
            assert!(unpack(9, &broken).is_err(), "bit {at}");
        }
    }

    #[test]
    fn an_interrupted_write_keeps_the_last_one() {
        let mut disk = Disk::default();
        assert_eq!(open(&disk).faults, [Some(Fault::Missing); 2]);
        for text in [&b"one"[..], b"two", b"three"] {
            assert!(open(&disk).save(&disk, 9, text));
            assert_eq!(open(&disk).data.as_deref(), Some(text));
        }
        for cut in [0, 20, HEADER, HEADER + 2] {
            disk.cut = Some(cut);
            assert!(!open(&disk).save(&disk, 9, b"lost"));
            let shelf = open(&disk);
            assert_eq!(shelf.data.as_deref(), Some(&b"three"[..]));
            assert!(shelf.faults.contains(&Some(Fault::Size)));
        }
        disk.cut = None;
        assert!(open(&disk).save(&disk, 9, b"four"));
        assert_eq!(open(&disk).data.as_deref(), Some(&b"four"[..]));
    }

    #[test]
    fn data_of_another_driver_is_left() {
        let disk = Disk::default();
        assert!(open(&disk).save(&disk, 9, b"other"));
        let shelf = open(&disk);
        assert!(shelf.data.is_none() && shelf.faults[0] == Some(Fault::Driver));
        // The turns go around.
        for (file, turn) in FILES.into_iter().zip([u32::MAX, 0]) {
            disk.write(file, &pack(9, turn, file.as_bytes()));
        }
        assert_eq!(open(&disk).data.as_deref(), Some(FILES[1].as_bytes()));
    }
}
