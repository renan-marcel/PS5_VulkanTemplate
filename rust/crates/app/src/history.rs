// SPDX-License-Identifier: GPL-3.0-or-later
//! Which of two images has the last frame. Frames follow each other in time,
//! whatever slots they use.

/// What a frame must share with the last one to use its images.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// The size of the images.
    pub size: [u32; 2],
    /// Anything else that changes what is in them.
    pub mode: u32,
}

/// The images of one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// The frame fills this one.
    pub write: usize,
    /// The last frame filled this one. The first frame has none, nor has one
    /// after a cut.
    pub read: Option<usize>,
}

/// Gives two images to frames in turns.
#[derive(Clone, Copy, Debug, Default)]
pub struct Order {
    last: Option<(usize, Key)>,
}

impl Order {
    /// The images of the next frame. Call it once for each frame that is drawn.
    pub fn turn(&mut self, key: Key) -> Turn {
        let read = match self.last {
            Some((image, last)) if last == key => Some(image),
            _ => None,
        };
        let write = self.last.map_or(0, |(image, _)| 1 - image);
        self.last = Some((write, key));
        Turn { write, read }
    }

    /// The next frame shows something else, so it must not use the last one.
    pub fn cut(&mut self) {
        // The last frame may still read its image, so the turns go on.
        if let Some((_, key)) = &mut self.last {
            key.size = [0; 2];
        }
    }
}

/// Shifts smaller than a pixel, from -0.5 to 0.5, which fill it evenly over
/// `count` frames.
pub fn jitter(frame: u32, count: u32) -> [f32; 2] {
    // Halton's numbers for 2 and 3.
    let part = |base: u32| {
        let (mut at, mut size, mut sum) = (frame % count + 1, 1.0, 0.0);
        while at > 0 {
            size /= base as f32;
            sum += size * (at % base) as f32;
            at /= base;
        }
        sum - 0.5
    };
    [part(2), part(3)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = Key {
        size: [1920, 1080],
        mode: 1,
    };

    #[test]
    fn first_frames_take_turns() {
        let mut order = Order::default();
        let turns: [Turn; 5] = core::array::from_fn(|_| order.turn(KEY));
        let turn = |write, read| Turn { write, read };
        assert_eq!(
            turns,
            [
                turn(0, None),
                turn(1, Some(0)),
                turn(0, Some(1)),
                turn(1, Some(0)),
                turn(0, Some(1)),
            ]
        );
    }

    #[test]
    fn changes_end_the_history_for_one_frame() {
        let low = Key {
            size: [960, 540],
            ..KEY
        };
        let other = Key { mode: 2, ..KEY };
        for (cut, key) in [(true, KEY), (false, low), (false, other)] {
            let mut order = Order::default();
            order.turn(KEY);
            let last = order.turn(KEY).write;
            if cut {
                order.cut();
            }
            let turn = order.turn(key);
            // Never the image that the last frame may still use.
            assert_eq!((turn.read, turn.write), (None, 1 - last));
            assert_eq!(order.turn(key).read, Some(turn.write));
        }
        // Nothing to end.
        let mut order = Order::default();
        order.cut();
        assert_eq!(order.turn(KEY).read, None);
    }

    #[test]
    fn shifts_stay_in_the_pixel() {
        let all: [[f32; 2]; 8] = core::array::from_fn(|frame| jitter(frame as u32, 8));
        for axis in [0, 1] {
            let sum: f32 = all.iter().map(|shift| shift[axis]).sum();
            assert!(sum.abs() < 0.7, "{sum}");
            assert!(all.iter().all(|shift| shift[axis].abs() < 0.5));
        }
        assert_eq!(jitter(3, 8), jitter(11, 8));
        assert_ne!(jitter(3, 8), jitter(4, 8));
    }
}
