// SPDX-License-Identifier: GPL-3.0-or-later
//! Many small places in a few large allocations.
//!
//! [`Space`] only knows numbers. [`Arena`] gives them memory, and takes more of
//! it from the driver while it is allowed to.
use alloc::vec::Vec;
use ps5_vulkan::{Block, Device, Error, Needs, Place, Result, vk};

/// The free parts of some bytes: the start and the length of each, in order.
pub struct Space {
    free: Vec<(u64, u64)>,
}

impl Space {
    pub fn new(size: u64) -> Self {
        Self {
            free: Vec::from([(0, size)]),
        }
    }

    /// Take the smallest part that fits, so that large ones last.
    pub fn take(&mut self, size: u64, alignment: u64) -> Option<u64> {
        let fits = |&(start, length): &(u64, u64)| {
            let skipped = start.next_multiple_of(alignment) - start;
            skipped + size <= length
        };
        let found = (0..self.free.len()).filter(|&at| fits(&self.free[at]));
        let at = found.min_by_key(|&at| self.free[at].1)?;
        let (start, length) = self.free.remove(at);
        let first = start.next_multiple_of(alignment);
        // What is left on both sides stays free.
        let (end, stop) = (first + size, start + length);
        for side in [(end, stop - end), (start, first - start)] {
            if side.1 > 0 {
                self.free.insert(at, side);
            }
        }
        Some(first)
    }

    /// Give back a part that [`Space::take`] gave.
    pub fn give(&mut self, start: u64, size: u64) {
        let at = self.free.partition_point(|part| part.0 < start);
        self.free.insert(at, (start, size));
        // Join it with the next part, then with the one before.
        self.join(at);
        if at > 0 {
            self.join(at - 1);
        }
    }

    /// Make one of a part and the next one if they touch.
    fn join(&mut self, at: usize) {
        let Some(&(next, more)) = self.free.get(at + 1) else {
            return;
        };
        let part = &mut self.free[at];
        if part.0 + part.1 == next {
            part.1 += more;
            self.free.remove(at + 1);
        }
    }

    pub fn largest(&self) -> u64 {
        self.free.iter().map(|part| part.1).max().unwrap_or(0)
    }
}

/// A place in an [`Arena`], to be given back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub block: usize,
    pub start: u64,
    pub size: u64,
}

/// Memory of the GPU in blocks of one size.
pub struct Arena {
    blocks: Vec<(Block, Space)>,
    size: u64,
    /// Buffers and images may not share a piece of this size.
    grain: u64,
}

/// Why an [`Arena`] has no place.
pub const FULL: Error = Error::Unsupported("more memory than allowed");

impl Arena {
    pub fn new(device: &Device, size: u64) -> Self {
        Self {
            blocks: Vec::new(),
            size,
            grain: device.properties().limits.buffer_image_granularity.max(1),
        }
    }

    /// Find a place for the needs of a new object. `None` if it should have an
    /// allocation of its own, and [`FULL`] if it needs a new block that is larger
    /// than `room`.
    pub fn find(
        &mut self,
        device: &Device,
        needs: &Needs,
        room: u64,
    ) -> Result<Option<(Block, Ticket)>> {
        // A block for one large object would waste what is left of it.
        if needs.alone || needs.size > self.size / 2 {
            return Ok(None);
        }
        let alignment = needs.alignment.max(self.grain);
        let size = needs.size.next_multiple_of(self.grain);
        let take = |at: usize, block: &Block, space: &mut Space| {
            let start = space.take(size, alignment)?;
            let ticket = Ticket {
                block: at,
                start,
                size,
            };
            Some((block.clone(), ticket))
        };
        for (at, (block, space)) in self.blocks.iter_mut().enumerate() {
            if block.suits(needs)
                && let Some(found) = take(at, block, space)
            {
                return Ok(Some(found));
            }
        }
        if self.size > room {
            return Err(FULL);
        }
        let block = Block::new(device, self.size, needs.types, Place::Device)?;
        let mut space = Space::new(self.size);
        let found = take(self.blocks.len(), &block, &mut space);
        self.blocks.push((block, space));
        Ok(found)
    }

    /// The object is gone and the GPU is done with it.
    pub fn give(&mut self, ticket: Ticket) {
        self.blocks[ticket.block].1.give(ticket.start, ticket.size);
    }

    pub fn reserved(&self) -> u64 {
        self.blocks.len() as u64 * self.size
    }

    /// The largest object that fits without another block.
    pub fn largest(&self) -> u64 {
        let all = self.blocks.iter().map(|(_, space)| space.largest());
        all.max().unwrap_or(0)
    }
}

/// The size of the largest heap close to the GPU.
pub fn heap(device: &Device) -> u64 {
    let kinds = device.memory_kinds();
    let heaps = kinds.memory_heaps_as_slice().iter();
    let near = heaps.filter(|heap| heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL));
    near.map(|heap| heap.size).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    #[test]
    fn parts_join_again() {
        let mut space = Space::new(1000);
        let places = [100, 200, 300].map(|size| space.take(size, 1).unwrap());
        assert_eq!(places, [0, 100, 300]);
        assert_eq!(space.take(500, 1), None);
        space.give(100, 200);
        assert_eq!(space.free[..], [(100, 200), (600, 400)]);
        // The smallest part that fits.
        assert_eq!(space.take(150, 1), Some(100));
        space.give(100, 150);
        space.give(300, 300);
        assert_eq!(space.free[..], [(100, 900)]);
        space.give(0, 100);
        assert_eq!(space.free[..], [(0, 1000)]);
        assert_eq!(space.largest(), 1000);
    }

    #[test]
    fn alignment_keeps_what_it_skips() {
        let mut space = Space::new(1024);
        assert_eq!(space.take(10, 1), Some(0));
        assert_eq!(space.take(100, 256), Some(256));
        assert_eq!(space.free[..], [(10, 246), (356, 668)]);
        assert_eq!(space.take(246, 2), Some(10));
        assert_eq!(space.take(600, 512), None);
        assert_eq!(space.take(512, 512), Some(512));
    }

    #[test]
    fn places_never_overlap() {
        const SIZE: u64 = 1 << 20;
        let mut random = Random::seeded(5);
        let mut space = Space::new(SIZE);
        let mut live: Vec<(u64, u64)> = Vec::new();
        for _ in 0..4000 {
            let size = u64::from(random.up_to(20_000)) + 1;
            let alignment = 1 << random.up_to(12);
            if random.unit() < 0.55 {
                if let Some(start) = space.take(size, alignment) {
                    assert!(start.is_multiple_of(alignment) && start + size <= SIZE);
                    let apart = |&(s, l): &(u64, u64)| s + l <= start || start + size <= s;
                    assert!(live.iter().all(apart));
                    live.push((start, size));
                }
            } else if !live.is_empty() {
                let at = random.up_to(live.len() as u32 - 1) as usize;
                let (start, size) = live.swap_remove(at);
                space.give(start, size);
            }
            let used: u64 = live.iter().map(|part| part.1).sum();
            let free: u64 = space.free.iter().map(|part| part.1).sum();
            assert_eq!(used + free, SIZE);
            // Neighbors are always joined.
            let apart = |p: &[(u64, u64)]| p[0].0 + p[0].1 < p[1].0;
            assert!(space.free.windows(2).all(apart));
        }
        for (start, size) in live {
            space.give(start, size);
        }
        assert_eq!(space.free[..], [(0, SIZE)]);
    }
}
