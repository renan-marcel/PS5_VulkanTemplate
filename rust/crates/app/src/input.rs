// SPDX-License-Identifier: GPL-3.0-or-later
//! The controller.

/// Button bits.
pub mod button {
    /// Pressing the right stick. Shows the measurements.
    pub const R3: u32 = 0x4;
    /// Goes back to the menu, and leaves the program from there.
    pub const OPTIONS: u32 = 0x8;
    /// Up on the directional buttons.
    pub const UP: u32 = 0x10;
    /// Down on the directional buttons.
    pub const DOWN: u32 = 0x40;
    /// Right on the directional buttons.
    pub const RIGHT: u32 = 0x20;
    /// Left on the directional buttons.
    pub const LEFT: u32 = 0x80;
    /// L1. Shows the previous sample.
    pub const L1: u32 = 0x400;
    /// R1. Shows the next sample.
    pub const R1: u32 = 0x800;
    /// Cross.
    pub const CROSS: u32 = 0x4000;
    /// Circle.
    pub const CIRCLE: u32 = 0x2000;
    /// Square.
    pub const SQUARE: u32 = 0x8000;
    /// Triangle.
    pub const TRIANGLE: u32 = 0x1000;
    /// Pressing the touchpad. Shows and hides the window with the settings.
    pub const TOUCHPAD: u32 = 0x10_0000;
    /// The system took the controller, and the other bits mean nothing.
    pub const INTERCEPTED: u32 = 0x8000_0000;
}

/// One sample as the console writes it.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct PadSample {
    /// Held buttons.
    pub buttons: u32,
    /// Left x and y, then right x and y. The middle is 128.
    pub sticks: [u8; 4],
    /// L2 and R2.
    pub triggers: [u8; 2],
    /// Not used here.
    pub reserved: [u8; 66],
    /// Zero without a controller.
    pub connected: i32,
    /// Microseconds.
    pub time: u64,
    /// Not used here.
    pub rest: [u8; 32],
}

const _: () = assert!(size_of::<PadSample>() == 120);
const _: () = assert!(core::mem::offset_of!(PadSample, connected) == 0x4c);
const _: () = assert!(core::mem::offset_of!(PadSample, time) == 0x50);

impl Default for PadSample {
    fn default() -> Self {
        Self {
            buttons: 0,
            sticks: [128; 4],
            triggers: [0; 2],
            reserved: [0; 66],
            connected: 0,
            time: 0,
            rest: [0; 32],
        }
    }
}

/// State of the controller in the current frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// Held buttons.
    pub held: u32,
    /// Buttons pressed since the previous frame, even if already released.
    pub pressed: u32,
    /// Left stick, from -1 to 1. Down and right are positive.
    pub left: [f32; 2],
    /// Right stick, from -1 to 1. Down and right are positive.
    pub right: [f32; 2],
    /// Both sticks as the console gives them, without their middle.
    pub sticks: [i8; 4],
    /// How far L2 and R2 are pressed.
    pub triggers: [u8; 2],
    /// Whether there is a controller.
    pub connected: bool,
}

impl Input {
    /// Take the samples since the previous frame, oldest first. Without new
    /// ones the state stays, and only the presses end.
    pub fn update(&mut self, samples: &[PadSample]) {
        self.pressed = 0;
        for sample in samples {
            if sample.connected == 0 {
                *self = Self {
                    pressed: self.pressed,
                    ..Self::default()
                };
                continue;
            }
            if sample.buttons & button::INTERCEPTED != 0 {
                continue;
            }
            self.pressed |= sample.buttons & !self.held;
            self.held = sample.buttons;
            self.sticks = sample.sticks.map(|v| (i16::from(v) - 128) as i8);
            (self.triggers, self.connected) = (sample.triggers, true);
            let [lx, ly, rx, ry] = sample.sticks.map(stick);
            (self.left, self.right) = ([lx, ly], [rx, ry]);
        }
    }

    /// Whether the button was pressed since the previous frame.
    pub fn pressed(&self, button: u32) -> bool {
        self.pressed & button != 0
    }
}

/// Sticks at rest are never exactly in the middle.
fn stick(value: u8) -> f32 {
    const DEAD: f32 = 0.12;
    let v = (f32::from(value) - 128.0) / 127.0;
    let size = if v < 0.0 { -v } else { v };
    if size < DEAD {
        return 0.0;
    }
    let scaled = ((size - DEAD) / (1.0 - DEAD)).min(1.0);
    if v < 0.0 { -scaled } else { scaled }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(buttons: u32) -> PadSample {
        PadSample {
            buttons,
            connected: 1,
            ..PadSample::default()
        }
    }

    #[test]
    fn sticks_have_a_dead_zone() {
        assert_eq!([128, 120, 140].map(stick), [0.0; 3]);
        assert_eq!([0, 255].map(stick), [-1.0, 1.0]);
        assert!(stick(150) > 0.0 && stick(150) < 0.1);
    }

    #[test]
    fn short_presses_are_not_lost() {
        let mut input = Input::default();
        input.update(&[sample(button::CROSS), sample(0)]);
        assert!(input.pressed(button::CROSS));
        assert_eq!(input.held, 0);
        input.update(&[]);
        assert!(!input.pressed(button::CROSS));
    }

    #[test]
    fn held_buttons_are_pressed_once() {
        let mut input = Input::default();
        input.update(&[sample(button::CROSS)]);
        input.update(&[sample(button::CROSS)]);
        assert_eq!((input.held, input.pressed), (button::CROSS, 0));
    }

    #[test]
    fn the_system_and_a_lost_controller_press_nothing() {
        let mut input = Input::default();
        input.update(&[sample(button::OPTIONS | button::INTERCEPTED)]);
        assert_eq!(input, Input::default());
        let moved = PadSample {
            sticks: [0, 128, 255, 129],
            triggers: [7, 0],
            ..sample(0)
        };
        input.update(&[moved]);
        assert_eq!((input.sticks, input.triggers), ([-128, 0, 127, 1], [7, 0]));
        assert!(input.connected);
        input.update(&[sample(button::CROSS)]);
        input.update(&[PadSample::default()]);
        assert_eq!(input, Input::default());
    }
}
