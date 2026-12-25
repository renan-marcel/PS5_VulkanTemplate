// SPDX-License-Identifier: GPL-3.0-or-later
//! KTX 1 files, as pixels or in blocks: pictures, arrays and cubes with all their
//! levels.
use crate::{Error, Result};
use alloc::vec::Vec;
use ps5_vulkan::vk;

const MAGIC: [u8; 12] = *b"\xabKTX 11\xbb\r\n\x1a\n";
const HEADER: usize = 64;
const LITTLE: u32 = 0x0403_0201;
const R8: u32 = 0x8229;
const RG8: u32 = 0x822B;
const RGBA8: u32 = 0x8058;
const RGBA16F: u32 = 0x881A;
const BC1: u32 = 0x83F1;
const BC3: u32 = 0x83F3;
const BC4: u32 = 0x8DBB;
const BC5: u32 = 0x8DBD;
const BC6H: u32 = 0x8E8F;
const BC7: u32 = 0x8E8C;

/// A parsed file.
pub struct Ktx<'a> {
    pub width: u32,
    pub height: u32,
    pub format: vk::Format,
    /// Bytes per pixel, or per block.
    pub pixel: u32,
    /// Width and height of a block, in pixels. One without compression.
    pub block: u32,
    /// One, or six for a cube.
    pub faces: u32,
    /// Pictures of an array. Zero for a file that is not one.
    pub layers: u32,
    /// The faces or layers of each level, one after the other. The largest is first.
    pub levels: Vec<&'a [u8]>,
}

/// Rows are padded to four bytes.
fn row_bytes(width: u32, pixel: u32, block: u32) -> u32 {
    (width.div_ceil(block) * pixel).next_multiple_of(4)
}

impl<'a> Ktx<'a> {
    /// Pixels from one row of a level to the next.
    pub fn row(&self, level: u32) -> u32 {
        row_bytes(self.size(level).0, self.pixel, self.block) / self.pixel * self.block
    }

    /// Width and height of a level.
    pub fn size(&self, level: u32) -> (u32, u32) {
        let [width, height] = [self.width, self.height].map(|side| (side >> level).max(1));
        (width, height)
    }

    pub fn parse(file: &'a [u8]) -> Result<Self> {
        let broken = Error::Data("KTX file");
        let word = |at: usize| -> Option<u32> {
            let bytes = file.get(at..at.checked_add(4)?)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?))
        };
        if !file.starts_with(&MAGIC) || file.len() < HEADER || word(12) != Some(LITTLE) {
            return Err(broken);
        }
        let field = |i: usize| word(12 + i * 4).unwrap_or_default();
        let (format, width, height, depth) = (field(4), field(6), field(7), field(8));
        let (layers, faces, count) = (field(9), field(10), field(11));
        let (format, pixel, block) = match format {
            R8 => (vk::Format::R8_UNORM, 1, 1),
            RG8 => (vk::Format::R8G8_UNORM, 2, 1),
            RGBA8 => (vk::Format::R8G8B8A8_UNORM, 4, 1),
            RGBA16F => (vk::Format::R16G16B16A16_SFLOAT, 8, 1),
            BC1 => (vk::Format::BC1_RGBA_UNORM_BLOCK, 8, 4),
            BC3 => (vk::Format::BC3_UNORM_BLOCK, 16, 4),
            BC4 => (vk::Format::BC4_UNORM_BLOCK, 8, 4),
            BC5 => (vk::Format::BC5_UNORM_BLOCK, 16, 4),
            BC6H => (vk::Format::BC6H_UFLOAT_BLOCK, 16, 4),
            BC7 => (vk::Format::BC7_UNORM_BLOCK, 16, 4),
            _ => return Err(Error::Data("KTX format")),
        };
        // An array of cubes would exceed the limit on layers.
        if depth > 1 || !matches!((faces, layers), (1, 0..=256) | (6, 0)) {
            return Err(Error::Data("KTX format"));
        }
        let largest = width.max(height);
        if width.min(height) == 0 || largest > 16384 || count == 0 {
            return Err(broken);
        }
        if count > u32::BITS - largest.leading_zeros() {
            return Err(broken);
        }
        let mut at = HEADER.saturating_add(field(12) as usize);
        let mut levels = Vec::new();
        for level in 0..count {
            let row = row_bytes((width >> level).max(1), pixel, block);
            let one = u64::from(row) * u64::from((height >> level).max(1).div_ceil(block));
            let array = one * u64::from(layers.max(1));
            // The file gives the size of one face, or of the whole array.
            if word(at).map(u64::from) != Some(array) {
                return Err(broken);
            }
            let start = at + 4;
            at = start + array as usize * faces as usize;
            levels.push(file.get(start..at).ok_or(Error::Data("KTX file"))?);
        }
        Ok(Self {
            width,
            height,
            format,
            pixel,
            block,
            faces,
            layers,
            levels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &[u8] = include_bytes!("../fixtures/small.ktx");
    const CUBE: &[u8] = include_bytes!("../fixtures/small-cube.ktx");
    const ARRAY: &[u8] = include_bytes!("../fixtures/small-array.ktx");
    const DEEP: &[u8] = include_bytes!("../fixtures/small-hdr.ktx");
    const GREY: &[u8] = include_bytes!("../fixtures/small-grey.ktx");

    #[test]
    fn blocks_cover_every_pixel() {
        let picture = include_bytes!("../../../textures/color.bc1.ktx");
        let file = Ktx::parse(picture).unwrap();
        assert_eq!((file.size(0), file.block), ((253, 187), 4));
        assert_eq!(file.levels[0].len(), 64 * 47 * 8);
        assert_eq!((file.row(0), file.row(6)), (256, 4));
        // The last levels are smaller than a block, but have a whole one.
        for level in 6..8 {
            assert!(file.size(level) <= (3, 2));
            assert_eq!(file.levels[level as usize].len(), 8);
        }
        assert!(Ktx::parse(&picture[..picture.len() - 1]).is_err());
    }

    #[test]
    fn levels_and_faces_are_found() {
        let file = Ktx::parse(SMALL).unwrap();
        assert_eq!((file.width, file.height, file.faces), (4, 2, 1));
        let sizes: Vec<_> = file.levels.iter().map(|l| (l.len(), l[0])).collect();
        assert_eq!(sizes, [(32, 9), (8, 59), (4, 109)]);
        let cube = Ktx::parse(CUBE).unwrap();
        assert_eq!((cube.faces, cube.levels[0].len()), (6, 96));
        let array = Ktx::parse(ARRAY).unwrap();
        assert_eq!((array.layers, array.levels[1].len()), (3, 12));
        assert!(array.format == vk::Format::R8G8B8A8_UNORM);
        let deep = Ktx::parse(DEEP).unwrap();
        assert!(deep.format == vk::Format::R16G16B16A16_SFLOAT);
        assert_eq!((deep.faces, deep.levels[0].len()), (6, 192));
        let grey = Ktx::parse(GREY).unwrap();
        assert!(grey.format == vk::Format::R8_UNORM);
        assert_eq!((grey.row(0), grey.row(1)), (4, 4));
        assert_eq!(grey.levels, [&[1, 2, 3, 0, 4, 5, 6, 0][..], &[7, 0, 0, 0]]);
    }

    #[test]
    fn broken_files_are_refused() {
        for end in 0..SMALL.len() {
            assert!(Ktx::parse(&SMALL[..end]).is_err(), "{end}");
        }
        for at in [0, 12, 28, 36, 40, 44, 48, 52, 56, 60, 68] {
            for value in [0, 5, 77, u32::MAX] {
                let mut file = SMALL.to_vec();
                file[at..at + 4].copy_from_slice(&value.to_le_bytes());
                // Depth, layers and notes may be absent.
                if !(value == 0 && matches!(at, 44 | 48)) {
                    assert!(Ktx::parse(&file).is_err(), "{at} {value}");
                }
            }
        }
    }
}
