// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Player settings and their save format.

#[derive(Clone, Copy, Default)]
pub struct SettingsResolution {
    pub width: i32,
    pub height: i32,
    pub label: &'static str,
}

impl SettingsResolution {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        width: 0,
        height: 0,
        label: "",
    };
}

/// Everything the settings screen edits. The values are live: the app applies
/// them the frame they change (see Shell::take_settings_changed) and stores
/// them when the screen is left.
#[derive(Clone, Copy)]
pub struct Settings {
    /// 0..10
    pub music_volume: i32,
    /// 0..10
    pub sfx_volume: i32,
    /// 0..10
    pub ui_volume: i32,
    pub reduced_motion: bool,
    /// Circle confirms, Cross goes back
    pub swap_confirm: bool,
    pub show_fps: bool,
    /// controller rumble on errors and big moments
    pub haptics: bool,
    /// the controller's light follows the design's accent
    pub light_bar: bool,
    /// Display resolution, an index into kResolutions; applies at the next start.
    pub resolution: i32,
    /// How large on-screen controller hints are: 0 small, 1 medium, 2 large.
    pub hint_size: i32,
    /// The design shown when the app opens (index into the concept list).
    pub concept_index: i32,
}

impl Settings {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        music_volume: 4,
        sfx_volume: 8,
        ui_volume: 7,
        reduced_motion: false,
        swap_confirm: false,
        show_fps: false,
        haptics: true,
        light_bar: true,
        resolution: 2,
        hint_size: 1,
        concept_index: 0,
    };
}

impl Default for Settings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Settings {
    pub const RESOLUTION_COUNT: i32 = 3;

    pub const RESOLUTIONS: [SettingsResolution; 3] = [
        SettingsResolution {
            width: 1920,
            height: 1080,
            label: "1080p",
        },
        SettingsResolution {
            width: 2560,
            height: 1440,
            label: "1440p",
        },
        SettingsResolution {
            width: 3840,
            height: 2160,
            label: "4K",
        },
    ];

    pub fn gain(volume: i32) -> f32 {
        // Perceptual curve: 0..10 steps map to roughly -40..0 dB.
        let t = volume as f32 / 10.0;
        t * t
    }
}

const VERSION: u8 = 1;
/// The version, eleven settings.
const SAVED_SIZE: usize = 12;

/// The settings as the bytes of a save file.
pub fn encode_settings(settings: &Settings) -> [u8; SAVED_SIZE] {
    [
        VERSION,
        settings.music_volume as u8,
        settings.sfx_volume as u8,
        settings.ui_volume as u8,
        settings.reduced_motion.into(),
        settings.swap_confirm.into(),
        settings.show_fps.into(),
        settings.haptics.into(),
        settings.light_bar.into(),
        settings.resolution as u8,
        settings.hint_size as u8,
        settings.concept_index as u8,
    ]
}

/// Reads a save file. Out-of-range values are clamped; malformed data and
/// unknown versions give nothing.
pub fn decode_settings(data: &[u8]) -> Option<Settings> {
    let &[
        VERSION,
        music,
        sfx,
        ui,
        reduced,
        swap,
        fps,
        haptics,
        light,
        resolution,
        hints,
        concept,
    ] = data
    else {
        return None;
    };
    Some(Settings {
        music_volume: i32::from(music.min(10)),
        sfx_volume: i32::from(sfx.min(10)),
        ui_volume: i32::from(ui.min(10)),
        reduced_motion: reduced != 0,
        swap_confirm: swap != 0,
        show_fps: fps != 0,
        haptics: haptics != 0,
        light_bar: light != 0,
        resolution: i32::from(resolution).min(Settings::RESOLUTION_COUNT - 1),
        hint_size: i32::from(hints.min(2)),
        concept_index: i32::from(concept),
    })
}
