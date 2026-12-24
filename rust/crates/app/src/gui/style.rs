// SPDX-License-Identifier: GPL-3.0-or-later
//! Colors and measures of the windows, with the values of Dear ImGui 1.65.
use glam::Vec2;
use kit::{
    gfx::draw_list::{Color, mix},
    ui::theme::Theme,
};

/// What a color is for.
#[derive(Clone, Copy)]
pub enum Tint {
    Text,
    Window,
    Popup,
    Border,
    Shadow,
    Frame,
    FrameFocused,
    FrameHeld,
    Title,
    TitleActive,
    TitleCollapsed,
    MenuBar,
    Track,
    Thumb,
    Check,
    Grab,
    GrabHeld,
    Button,
    ButtonFocused,
    Header,
    HeaderFocused,
    Separator,
    Grip,
    Line,
    Bar,
    Focus,
}

/// By [`Tint`]: red in the lowest byte, then green, blue and alpha.
pub type Palette = [u32; 26];

#[rustfmt::skip]
pub const CLASSIC: Palette = [
    0xffe6_e6e6, 0xb300_0000, 0xeb24_1c1c, 0x8080_8080, 0x0000_0000, 0x636e_6e6e,
    0x66b0_7878, 0xb0a3_696b, 0xd48a_4545, 0xdea1_5252, 0x33cc_6666, 0xcc8c_6666,
    0x994d_4033, 0x4dcc_6666, 0x80e6_e6e6, 0x4dff_ffff, 0x99cc_6369, 0x9e9c_6659,
    0xc9b5_7a66, 0x73e6_6666, 0xcce6_7373, 0xff80_8080, 0x29ff_ffff, 0xffff_ffff,
    0xff00_b3e6, 0xcce6_7373,
];
#[rustfmt::skip]
pub const DARK: Palette = [
    0xffff_ffff, 0xf00f_0f0f, 0xf014_1414, 0x8080_6e6e, 0x0000_0000, 0x8a7a_4a29,
    0x66fa_9642, 0xabfa_9642, 0xff0a_0a0a, 0xff7a_4a29, 0x8200_0000, 0xff24_2424,
    0x8705_0505, 0xff4f_4f4f, 0xfffa_9642, 0xffe0_853d, 0xfffa_9642, 0x66fa_9642,
    0xfffa_9642, 0x4ffa_9642, 0xccfa_9642, 0x8080_6e6e, 0x40fa_9642, 0xff9c_9c9c,
    0xff00_b3e6, 0xfffa_9642,
];
#[rustfmt::skip]
pub const LIGHT: Palette = [
    0xff00_0000, 0xfff0_f0f0, 0xfaff_ffff, 0x4d00_0000, 0x0000_0000, 0xffff_ffff,
    0x66fa_9642, 0xabfa_9642, 0xfff5_f5f5, 0xffd1_d1d1, 0x82ff_ffff, 0xffdb_dbdb,
    0x87fa_fafa, 0xccb0_b0b0, 0xfffa_9642, 0xc7fa_9642, 0x99cc_8a75, 0x66fa_9642,
    0xfffa_9642, 0x4ffa_9642, 0xccfa_9642, 0xff63_6363, 0x8fcc_cccc, 0xff63_6363,
    0xff00_b3e6, 0xccfa_9642,
];

/// Give the windows the red of the original sample.
pub const fn reddened(mut palette: Palette) -> Palette {
    palette[Tint::Title as usize] = 0x9900_00ff;
    palette[Tint::TitleActive as usize] = 0xcc00_00ff;
    palette[Tint::MenuBar as usize] = 0x6600_00ff;
    palette[Tint::Header as usize] = 0x6600_00ff;
    palette[Tint::Check as usize] = 0xff00_ff00;
    palette
}

/// The colors of the interface kit's theme, as the original demo gives them to
/// all of its windows.
pub fn themed(theme: &Theme) -> Palette {
    let color = |c: Color, alpha: f32| {
        let parts = [c.r, c.g, c.b, c.a * alpha];
        u32::from_le_bytes(parts.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
    };
    let blend = |a: Color, b: Color, part: f32| color(mix(a, b, part), 1.0);
    let (high, accent, primary) = (theme.surface_high, theme.accent, theme.primary);
    let border = if theme.border > 0.0 { 1.0 } else { 0.5 };
    let focus = if theme.focus.a > 0.0 {
        theme.focus
    } else {
        accent
    };
    let mut palette = DARK;
    for (tint, value) in [
        (Tint::Text, color(theme.text, 1.0)),
        (Tint::Window, color(theme.surface, 0.94)),
        (Tint::Popup, color(theme.surface, 0.98)),
        (Tint::Border, color(theme.outline, border)),
        (Tint::Shadow, 0),
        (Tint::Frame, color(high, 1.0)),
        (Tint::FrameFocused, blend(high, accent, 0.15)),
        (Tint::FrameHeld, blend(high, accent, 0.3)),
        (Tint::Title, color(high, 1.0)),
        (Tint::TitleActive, blend(high, primary, 0.2)),
        (Tint::TitleCollapsed, color(high, 0.7)),
        (Tint::MenuBar, color(high, 1.0)),
        (Tint::Track, color(theme.surface, 0.5)),
        (Tint::Thumb, color(theme.outline, 1.0)),
        (Tint::Check, color(accent, 1.0)),
        (Tint::Grab, color(accent, 1.0)),
        (Tint::GrabHeld, color(primary, 1.0)),
        (Tint::Button, color(theme.secondary, 1.0)),
        (Tint::ButtonFocused, blend(theme.secondary, primary, 0.35)),
        (Tint::Header, color(accent, 0.3)),
        (Tint::HeaderFocused, color(accent, 0.45)),
        (Tint::Separator, color(theme.outline, 1.0)),
        (Tint::Grip, color(theme.outline, 0.4)),
        (Tint::Line, color(accent, 1.0)),
        (Tint::Bar, color(accent, 1.0)),
        (Tint::Focus, color(focus, 1.0)),
    ] {
        palette[tint as usize] = value;
    }
    palette
}

/// Distances are in pixels of the screen.
#[derive(Clone)]
pub struct Style {
    pub palette: Palette,
    /// Height of a line of text.
    pub font: f32,
    /// Between a window and what it holds.
    pub window_padding: Vec2,
    pub window_rounding: f32,
    pub window_border: f32,
    /// Between a widget and its text.
    pub frame_padding: Vec2,
    pub frame_rounding: f32,
    pub frame_border: f32,
    /// Between widgets.
    pub spacing: Vec2,
    /// Between a widget and its label.
    pub label_gap: f32,
    pub indent: f32,
    pub scrollbar: f32,
    pub scrollbar_rounding: f32,
    pub grab: f32,
    pub grab_rounding: f32,
}

impl Style {
    /// The measures of the original are whole numbers after the scale.
    pub fn new(scale: f32) -> Self {
        let size = |v: f32| libm::floorf(v * scale);
        Self {
            palette: DARK,
            font: super::letters::HEIGHT * scale,
            window_padding: Vec2::splat(size(8.0)),
            window_rounding: size(7.0),
            window_border: 1.0,
            frame_padding: Vec2::new(size(4.0), size(3.0)),
            frame_rounding: 0.0,
            frame_border: 0.0,
            spacing: Vec2::new(size(8.0), size(4.0)),
            label_gap: size(4.0),
            indent: size(21.0),
            scrollbar: size(16.0),
            scrollbar_rounding: size(9.0),
            grab: size(10.0),
            grab_rounding: 0.0,
        }
    }

    pub fn color(&self, tint: Tint) -> u32 {
        self.palette[tint as usize]
    }

    /// Height of a widget with one line of text.
    pub fn frame_height(&self) -> f32 {
        self.font + self.frame_padding.y * 2.0
    }
}
