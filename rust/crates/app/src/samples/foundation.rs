// SPDX-License-Identifier: GPL-3.0-or-later
//! Display and controller only: a square that follows the left stick.
use super::{Entry, Group};
use crate::{Result, Sample, input::Input, input::button, window::Rows};
use alloc::boxed::Box;
use ps5_vulkan::{Recording, vk};

pub const ENTRY: Entry = Entry {
    name: "foundation",
    group: Group::Graphics,
    title: "Foundation",
    about: "The screen and the controller, without any shader",
    needs: |_| true,
    whole_pad: false,
    frames: 60,
    controls: "left stick moves the square, Cross changes its color",
    create: |context| {
        Ok(Box::new(Foundation {
            extent: context.extent,
            position: [0.5; 2],
            color: 0,
        }))
    },
};

const COLORS: [[f32; 4]; 4] = [
    [0.95, 0.60, 0.20, 1.0],
    [0.20, 0.70, 0.95, 1.0],
    [0.45, 0.85, 0.35, 1.0],
    [0.90, 0.35, 0.60, 1.0],
];
const BACKGROUND: [f32; 4] = [0.05, 0.07, 0.12, 1.0];

struct Foundation {
    extent: vk::Extent2D,
    /// From 0 to 1 over the free space.
    position: [f32; 2],
    color: usize,
}

impl Foundation {
    fn square(&self) -> vk::Rect2D {
        let vk::Extent2D { width, height } = self.extent;
        let side = height / 5;
        let place = |free: u32, at: f32| (free as f32 * at) as i32;
        vk::Rect2D {
            offset: vk::Offset2D {
                x: place(width - side, self.position[0]),
                y: place(height - side, self.position[1]),
            },
            extent: vk::Extent2D {
                width: side,
                height: side,
            },
        }
    }
}

impl Sample for Foundation {
    fn settings(&mut self, rows: &mut Rows) {
        let names = ["orange", "blue", "green", "pink"];
        rows.choice("Color", &mut self.color, &names);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        for (at, stick) in self.position.iter_mut().zip(input.left) {
            *at = (*at + stick * seconds * 0.8).clamp(0.0, 1.0);
        }
        if input.pressed(button::CROSS) {
            self.color = (self.color + 1) % COLORS.len();
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, _: usize) -> Result<()> {
        let areas = [self.extent.into(), self.square()];
        for (rect, color) in areas.into_iter().zip([BACKGROUND, COLORS[self.color]]) {
            let rect = vk::ClearRect {
                rect,
                base_array_layer: 0,
                layer_count: 1,
            };
            // Inside the pass that the caller opened, and inside the screen.
            unsafe { frame.clear(color, &[rect]) };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_stays_on_the_screen() {
        let mut sample = Foundation {
            extent: vk::Extent2D {
                width: 1920,
                height: 1080,
            },
            position: [0.5; 2],
            color: 0,
        };
        for stick in [[1.0, 1.0], [-1.0, -1.0]] {
            let input = Input {
                left: stick,
                pressed: button::CROSS,
                ..Input::default()
            };
            for _ in 0..200 {
                sample.step(&input, 1.0 / 60.0);
                let r = sample.square();
                assert!(r.offset.x >= 0 && r.offset.y >= 0);
                assert!(r.offset.x as u32 + r.extent.width <= 1920);
                assert!(r.offset.y as u32 + r.extent.height <= 1080);
            }
        }
        assert_eq!((sample.position, sample.color), ([0.0; 2], 0));
    }
}
