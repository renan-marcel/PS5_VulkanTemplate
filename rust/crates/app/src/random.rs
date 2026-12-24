// SPDX-License-Identifier: GPL-3.0-or-later
//! The random numbers of the original demo, for the same scenes.

const LENGTH: u32 = 2_147_483_647;

/// `std::default_random_engine` with seed 0 and the distributions of libc++,
/// the C++ library of the console.
pub struct Random(u32);

impl Random {
    pub fn new() -> Self {
        Self(1)
    }

    /// Other numbers for each seed. Zero gives those of [`Random::new`].
    pub fn seeded(seed: u16) -> Self {
        Self(u32::from(seed) + 1)
    }

    /// From 0 to `LENGTH - 2`.
    fn next(&mut self) -> u32 {
        self.0 = (u64::from(self.0) * 48271 % u64::from(LENGTH)) as u32;
        self.0 - 1
    }

    /// From 0 to 1, without 1.
    pub fn unit(&mut self) -> f32 {
        self.next() as f32 / LENGTH as f32
    }

    /// From 0 to `last`, with it.
    pub fn up_to(&mut self, last: u32) -> u32 {
        let bits = u32::BITS - last.leading_zeros();
        let fair = (LENGTH - 1) >> bits << bits;
        loop {
            let next = self.next();
            let value = next & ((1 << bits) - 1);
            if next < fair && value <= last {
                return value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_standard_engine() {
        // The C++ standard gives the 10000th value of this engine.
        let mut random = Random::new();
        for _ in 0..9999 {
            random.next();
        }
        assert_eq!(random.next() + 1, 399_268_537);
    }

    #[test]
    fn stays_in_range() {
        let mut random = Random::new();
        let mut seen = [false; 6];
        for _ in 0..1000 {
            assert!((0.0..1.0).contains(&random.unit()));
            seen[random.up_to(5) as usize] = true;
        }
        assert_eq!(seen, [true; 6]);
        assert_eq!(random.up_to(0), 0);
    }
}
