// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Controller input model: raw pad samples to logical actions.

use crate::math::Math;
use core::cell::Cell;

pub const L3: u32 = 0x00000002;
pub const R3: u32 = 0x00000004;
pub const OPTIONS: u32 = 0x00000008;
pub const UP: u32 = 0x00000010;
pub const RIGHT: u32 = 0x00000020;
pub const DOWN: u32 = 0x00000040;
pub const LEFT: u32 = 0x00000080;
pub const L2: u32 = 0x00000100;
pub const R2: u32 = 0x00000200;
pub const L1: u32 = 0x00000400;
pub const R1: u32 = 0x00000800;
pub const TRIANGLE: u32 = 0x00001000;
pub const CIRCLE: u32 = 0x00002000;
pub const CROSS: u32 = 0x00004000;
pub const SQUARE: u32 = 0x00008000;
pub const TOUCHPAD: u32 = 0x00100000;
pub const INTERCEPTED: u32 = 0x80000000;
#[derive(Clone, Copy)]
pub struct PadSample {
    pub buttons: u32,
    pub left_x: u8,
    pub left_y: u8,
    pub right_x: u8,
    pub right_y: u8,
    pub l2: u8,
    pub r2: u8,
    pub connected: bool,
    pub timestamp_us: u64,
}

impl PadSample {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        buttons: 0,
        left_x: 128,
        left_y: 128,
        right_x: 128,
        right_y: 128,
        l2: 0,
        r2: 0,
        connected: false,
        timestamp_us: 0,
    };
}

impl Default for PadSample {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Logical actions the UI and games consume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    #[default]
    Up,
    Down,
    Left,
    Right,
    /// Cross (Circle when swapped)
    Confirm,
    /// Circle (Cross when swapped)
    Back,
    /// Triangle
    North,
    /// Square
    West,
    /// L1
    PagePrev,
    /// R1
    PageNext,
    /// L2
    JumpPrev,
    /// R2
    JumpNext,
    /// Options
    Menu,
    /// touchpad click
    Touch,
    L3,
    R3,
    Count,
}

impl Action {
    /// Every value, in order.
    pub const ALL: [Self; 17] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Confirm,
        Self::Back,
        Self::North,
        Self::West,
        Self::PagePrev,
        Self::PageNext,
        Self::JumpPrev,
        Self::JumpNext,
        Self::Menu,
        Self::Touch,
        Self::L3,
        Self::R3,
        Self::Count,
    ];
}

pub const fn action_bit(action: Action) -> u32 {
    1 << action as u32
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    #[default]
    None,
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Every value, in order.
    pub const ALL: [Self; 5] = [Self::None, Self::Up, Self::Down, Self::Left, Self::Right];
}

#[derive(Clone, Copy)]
pub struct InputFrame {
    /// went down during the frame (taps are kept)
    pub pressed: u32,
    /// went up during the frame
    pub released: u32,
    /// down at the end of the frame
    pub held: u32,
    /// Navigation from the D-pad or left stick: fires on press, then repeats.
    pub nav: Direction,
    pub nav_repeat: bool,
    /// The step came from the left stick, not the D-pad. Screens that also use
    /// the stick as an analog control ignore those steps.
    pub nav_from_stick: bool,
    /// Left stick after a radial deadzone, -1..1 (right and down positive).
    pub stick_x: f32,
    pub stick_y: f32,
    /// Right stick, same deadzone and range.
    pub stick2_x: f32,
    pub stick2_y: f32,
    /// Analog triggers, 0..1.
    pub trigger_l: f32,
    pub trigger_r: f32,
    pub connected: bool,
    /// disconnected or the system took the input
    pub focus_lost: bool,
}

impl InputFrame {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        pressed: 0,
        released: 0,
        held: 0,
        nav: Direction::None,
        nav_repeat: false,
        nav_from_stick: false,
        stick_x: 0.0,
        stick_y: 0.0,
        stick2_x: 0.0,
        stick2_y: 0.0,
        trigger_l: 0.0,
        trigger_r: 0.0,
        connected: false,
        focus_lost: false,
    };
}

impl Default for InputFrame {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl InputFrame {
    pub fn is_pressed(&self, action: Action) -> bool {
        self.pressed & action_bit(action) != 0
    }

    pub fn is_held(&self, action: Action) -> bool {
        self.held & action_bit(action) != 0
    }
}

#[derive(Clone, Copy)]
pub struct InputSettings {
    /// Circle confirms, Cross goes back
    pub swap_confirm: bool,
    pub repeat_delay_us: u32,
    pub repeat_interval_us: u32,
    /// radial, fraction of full deflection
    pub stick_deadzone: f32,
}

impl InputSettings {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        swap_confirm: false,
        repeat_delay_us: 350000,
        repeat_interval_us: 110000,
        stick_deadzone: 0.16,
    };
}

impl Default for InputSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Folds every pad sample read this frame into one InputFrame. Edges are
/// accumulated across samples so a press and release between two frames still
/// registers.
#[derive(Clone, Copy)]
pub struct InputTracker {
    settings: InputSettings,
    held: u32,
    connected: bool,
    have_state: bool,
    /// last sample was ours (connected, not intercepted)
    usable: bool,
    last: PadSample,
    nav_held: Direction,
    nav_next_us: u64,
}

impl InputTracker {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        settings: InputSettings::DEFAULT,
        held: 0,
        connected: false,
        have_state: false,
        usable: false,
        last: PadSample::DEFAULT,
        nav_held: Direction::None,
        nav_next_us: 0,
    };
}

impl Default for InputTracker {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl InputTracker {
    pub fn update(&mut self, samples: &[PadSample], now_us: u64) -> InputFrame {
        let mut frame = InputFrame::default();
        let mut lost = false;
        for &sample in samples {
            let usable = sample.connected && sample.buttons & INTERCEPTED == 0;
            if !usable {
                // Disconnected or the system overlay owns input: all released.
                // Reported once on the transition, not every frame it lasts.
                if self.usable || self.held != 0 {
                    lost = true;
                }
                frame.released |= self.held;
                self.held = 0;
                self.connected = sample.connected;
                self.usable = false;
                continue;
            }
            self.usable = true;
            let actions = Self::map_buttons(sample, self.settings.swap_confirm);
            frame.pressed |= actions & !self.held;
            frame.released |= self.held & !actions;
            self.held = actions;
            self.connected = true;
            self.last = sample;
            self.have_state = true;
        }
        frame.held = self.held;
        frame.connected = self.connected;
        frame.focus_lost = lost;
        // Analog sticks for pointer and dial modes (radial deadzone, rescaled to 0..1).
        if self.connected && self.have_state && self.usable {
            let stick = |raw_x: u8, raw_y: u8, out_x: &mut f32, out_y: &mut f32| {
                let x = axis(raw_x);
                let y = axis(raw_y);
                let length = (x * x + y * y).sqrt();
                if length <= self.settings.stick_deadzone {
                    return;
                }
                let scaled = 1.0_f32.min(
                    (length - self.settings.stick_deadzone) / (1.0 - self.settings.stick_deadzone),
                );
                *out_x = x / length * scaled;
                *out_y = y / length * scaled;
            };
            stick(
                self.last.left_x,
                self.last.left_y,
                &mut frame.stick_x,
                &mut frame.stick_y,
            );
            stick(
                self.last.right_x,
                self.last.right_y,
                &mut frame.stick2_x,
                &mut frame.stick2_y,
            );
            frame.trigger_l = self.last.l2 as f32 / 255.0;
            frame.trigger_r = self.last.r2 as f32 / 255.0;
        }
        // Navigation: a new direction fires at once; holding it repeats. A tap
        // shorter than a frame still fires through the accumulated press edge.
        let mut current = direction_from_actions(self.held);
        let mut from_stick = false;
        if current == Direction::None && self.connected && self.have_state {
            current = Self::stick_direction(self.last);
            from_stick = current != Direction::None;
        }
        let tapped = direction_from_actions(frame.pressed);
        if tapped != Direction::None && tapped != current {
            frame.nav = tapped;
        } else if current != self.nav_held && current != Direction::None {
            frame.nav = current;
            self.nav_next_us = now_us + self.settings.repeat_delay_us as u64;
        } else if current != Direction::None && now_us >= self.nav_next_us {
            frame.nav = current;
            frame.nav_repeat = true;
            self.nav_next_us = now_us + self.settings.repeat_interval_us as u64;
        }
        self.nav_held = current;
        frame.nav_from_stick = from_stick && frame.nav == current && tapped == Direction::None;
        frame
    }

    pub fn set_settings(&mut self, settings: InputSettings) {
        self.settings = settings;
    }

    pub fn settings(&self) -> InputSettings {
        self.settings
    }

    /// Maps raw button bits (and analog triggers) to logical action bits.
    pub fn map_buttons(sample: PadSample, swap_confirm: bool) -> u32 {
        let b = sample.buttons;
        let actions: Cell<u32> = Cell::new(0);
        let map = |bit: u32, action: Action| {
            if b & bit != 0 {
                actions.set(actions.get() | action_bit(action));
            }
        };
        map(UP, Action::Up);
        map(DOWN, Action::Down);
        map(LEFT, Action::Left);
        map(RIGHT, Action::Right);
        map(
            CROSS,
            if swap_confirm {
                Action::Back
            } else {
                Action::Confirm
            },
        );
        map(
            CIRCLE,
            if swap_confirm {
                Action::Confirm
            } else {
                Action::Back
            },
        );
        map(TRIANGLE, Action::North);
        map(SQUARE, Action::West);
        map(L1, Action::PagePrev);
        map(R1, Action::PageNext);
        map(L2, Action::JumpPrev);
        map(R2, Action::JumpNext);
        map(OPTIONS, Action::Menu);
        map(TOUCHPAD, Action::Touch);
        map(L3, Action::L3);
        map(R3, Action::R3);
        if sample.l2 >= TRIGGER_THRESHOLD {
            actions.set(actions.get() | action_bit(Action::JumpPrev));
        }
        if sample.r2 >= TRIGGER_THRESHOLD {
            actions.set(actions.get() | action_bit(Action::JumpNext));
        }
        actions.get()
    }

    /// Dominant-axis direction of the left stick beyond a digital threshold.
    pub fn stick_direction(sample: PadSample) -> Direction {
        let dx = sample.left_x as i32 - 128;
        let dy = sample.left_y as i32 - 128;
        let x_out = (sample.left_x as i32) < STICK_LOW || sample.left_x as i32 > STICK_HIGH;
        let y_out = (sample.left_y as i32) < STICK_LOW || sample.left_y as i32 > STICK_HIGH;
        if !x_out && !y_out {
            return Direction::None;
        }
        if dx.abs() >= dy.abs() {
            return if dx < 0 {
                Direction::Left
            } else {
                Direction::Right
            };
        }
        if dy < 0 {
            Direction::Up
        } else {
            Direction::Down
        }
    }
}

/// Analog triggers count as pressed past the midpoint (digital L2/R2 bits are
/// not verified on hardware yet).
const TRIGGER_THRESHOLD: u8 = 128;
/// ProsperoLight's digital stick threshold: an axis must leave 64..192.
const STICK_LOW: i32 = 64;
const STICK_HIGH: i32 = 192;
fn direction_from_actions(actions: u32) -> Direction {
    if actions & action_bit(Action::Up) != 0 {
        return Direction::Up;
    }
    if actions & action_bit(Action::Down) != 0 {
        return Direction::Down;
    }
    if actions & action_bit(Action::Left) != 0 {
        return Direction::Left;
    }
    if actions & action_bit(Action::Right) != 0 {
        return Direction::Right;
    }
    Direction::None
}

fn axis(value: u8) -> f32 {
    (value as f32 - 127.5) / 127.5
}
