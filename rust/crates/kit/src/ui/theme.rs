// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design tokens: one struct that restyles every widget.

use crate::audio::cues::SoundSet;
use crate::gfx::backdrop_spec::{BackdropMode, BackdropSpec};
use crate::gfx::draw_list::Color;

/// How a surface (a button, a card, a field) is built. This one choice is
/// most of what separates one design language from another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SurfaceStyle {
    /// a fill, and a hairline when the theme has a border
    #[default]
    Flat,
    /// a fill floating on a soft drop shadow
    Soft,
    /// thick outline and a solid offset shadow it presses into
    Hard,
    /// the page's own colour, raised by a light and a dark shadow
    Neumorphic,
    /// light top-left and dark bottom-right edges; swapped when pressed
    Bevel,
    /// vertical gradient with a glassy highlight and a dark edge
    Gloss,
    /// the blurred screen behind, tinted, with a hairline of light
    Glass,
    /// a stroke only
    Outline,
    /// dark fill, bright stroke, coloured light around it
    Glow,
    /// notched outline with a darker band inside the bottom-right edge
    Pixel,
    /// slightly crooked, as if drawn by hand with a pen
    Sketch,
}

impl SurfaceStyle {
    /// Every value, in order.
    pub const ALL: [Self; 11] = [
        Self::Flat,
        Self::Soft,
        Self::Hard,
        Self::Neumorphic,
        Self::Bevel,
        Self::Gloss,
        Self::Glass,
        Self::Outline,
        Self::Glow,
        Self::Pixel,
        Self::Sketch,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Corner {
    /// radius 0 is square
    #[default]
    Round,
    /// cut at 45 degrees
    Chamfer,
    /// one square notch per corner, like low-resolution pixel art
    Pixel,
}

impl Corner {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Round, Self::Chamfer, Self::Pixel];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FontRole {
    #[default]
    Regular,
    Semibold,
    Display,
    Mono,
    /// Press Start 2P on the pixel grid (ui/pixel_font.rs draws a 5x7 face without it)
    Pixel,
    /// Patrick Hand: handwriting
    Hand,
}

impl FontRole {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::Regular,
        Self::Semibold,
        Self::Display,
        Self::Mono,
        Self::Pixel,
        Self::Hand,
    ];
}

/// Everything a widget needs to know to draw itself. A theme is data: adding
/// one is filling in this struct (see src/ui/theme.rs and docs/THEMES.md).
#[derive(Clone, Copy)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    /// the design language, and what it is modelled on
    pub family: &'static str,
    /// its recipe in one line
    pub summary: &'static str,
    /// the caller sets .time
    pub backdrop: BackdropSpec,
    /// the colour behind the widgets
    pub page: Color,
    /// Text drawn straight on the page (headings, hints). Alpha 0 means
    /// "the same as text"; set them when panels and page differ in tone.
    pub page_text: Color,
    pub page_text_muted: Color,
    /// cards, panels
    pub surface: Color,
    /// tracks, chips, wells, fields
    pub surface_high: Color,
    /// primary text
    pub text: Color,
    /// secondary text
    pub text_muted: Color,
    /// the main action
    pub primary: Color,
    /// text on the main action
    pub on_primary: Color,
    /// an ordinary button's body
    pub secondary: Color,
    /// ... and its text
    pub on_secondary: Color,
    /// switches that are on, slider fills, selections
    pub accent: Color,
    /// strokes
    pub outline: Color,
    /// the focus indicator (may be translucent)
    pub focus: Color,
    /// drop, offset and dark-edge colour
    pub shadow: Color,
    /// highlight edge (bevel, neumorphic, gloss, glass)
    pub light: Color,
    /// Status colours, for components that report an outcome (toasts, badges,
    /// destructive buttons). The defaults read on light and dark pages.
    pub danger: Color,
    pub success: Color,
    pub warning: Color,
    pub style: SurfaceStyle,
    pub corner: Corner,
    /// controls; 100 or more means "pill"
    pub radius: f32,
    /// panels and dialogs
    pub radius_card: f32,
    /// stroke width; 0 for none
    pub border: f32,
    /// buttons' stroke; negative means "same as border"
    pub button_border: f32,
    /// chips and badges are pills whatever the radius
    pub pill_chips: bool,
    /// switches are pills with a round thumb
    pub pill_switches: bool,
    pub shadow_offset: f32,
    pub shadow_blur: f32,
    /// the ring's stroke
    pub focus_width: f32,
    /// its distance from the control
    pub focus_gap: f32,
    /// text fields are a line, not a box
    pub underline_fields: bool,
    pub heading: FontRole,
    pub label: FontRole,
    /// labels in capitals
    pub caps: bool,
    /// extra space between label glyphs
    pub tracking: f32,
    /// how fast things move (rad/s); 60 or more snaps
    pub omega: f32,
    /// 1 settles without overshoot, 0.5 bounces
    pub damping: f32,
    pub sounds: SoundSet,
    /// which controller glyph style suits the page
    pub dark: bool,
}

impl Theme {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        id: "",
        name: "",
        family: "",
        summary: "",
        backdrop: BackdropSpec::DEFAULT,
        page: Color::DEFAULT,
        page_text: Color::new(0.0, 0.0, 0.0, 0.0),
        page_text_muted: Color::new(0.0, 0.0, 0.0, 0.0),
        surface: Color::DEFAULT,
        surface_high: Color::DEFAULT,
        text: Color::DEFAULT,
        text_muted: Color::DEFAULT,
        primary: Color::DEFAULT,
        on_primary: Color::DEFAULT,
        secondary: Color::DEFAULT,
        on_secondary: Color::DEFAULT,
        accent: Color::DEFAULT,
        outline: Color::DEFAULT,
        focus: Color::DEFAULT,
        shadow: Color::DEFAULT,
        light: Color::DEFAULT,
        danger: Color::rgb(0xe5484d, 1.0),
        success: Color::rgb(0x30a46c, 1.0),
        warning: Color::rgb(0xf5a524, 1.0),
        style: SurfaceStyle::Soft,
        corner: Corner::Round,
        radius: 12.0,
        radius_card: 20.0,
        border: 0.0,
        button_border: -1.0,
        pill_chips: false,
        pill_switches: true,
        shadow_offset: 6.0,
        shadow_blur: 16.0,
        focus_width: 3.0,
        focus_gap: 4.0,
        underline_fields: false,
        heading: FontRole::Display,
        label: FontRole::Semibold,
        caps: false,
        tracking: 0.0,
        omega: 16.0,
        damping: 1.0,
        sounds: SoundSet::Glass,
        dark: true,
    };
}

impl Default for Theme {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The built-in themes, in gallery order.
pub fn themes() -> &'static [Theme] {
    static THEMES: [Theme; 30] = [
        acrylic(),
        brutal(),
        clay(),
        tiles(),
        gloss(),
        classic(),
        blueprint(),
        hazard(),
        candy(),
        contrast(),
        pixel(),
        mantine(),
        daisy(),
        pico(),
        ant(),
        chakra(),
        nuxt(),
        shoelace(),
        propeller(),
        semantic(),
        bootstrap(),
        preline(),
        flowbite(),
        bulma(),
        uikit(),
        materialize(),
        foundation(),
        papercss(),
        milligram(),
        primer(),
    ];
    &THEMES
}

const fn rgb(hex: u32, alpha: f32) -> Color {
    Color::rgb(hex, alpha)
}

const fn backdrop(
    mode: BackdropMode,
    c0: u32,
    c1: u32,
    c2: u32,
    c3: u32,
    p0: f32,
    p1: f32,
    p2: f32,
) -> BackdropSpec {
    let mut spec = BackdropSpec::DEFAULT;
    spec.mode = mode;
    spec.colors[0] = rgb(c0, 1.0);
    spec.colors[1] = rgb(c1, 1.0);
    spec.colors[2] = rgb(c2, 1.0);
    spec.colors[3] = rgb(c3, 1.0);
    spec.params[0] = p0;
    spec.params[1] = p1;
    spec.params[2] = p2;
    spec
}

/// A plain page in one colour.
const fn plain(colour: u32) -> BackdropSpec {
    backdrop(BackdropMode::Gradient, colour, colour, 0, 0, 0.0, 0.0, 0.0)
}

/// The starting point of the light, flat, bordered web looks.
const fn web_light(
    id: &'static str,
    name: &'static str,
    family: &'static str,
    summary: &'static str,
) -> Theme {
    let mut t = Theme::DEFAULT;
    t.id = id;
    t.name = name;
    t.family = family;
    t.summary = summary;
    t.backdrop = plain(0xffffff);
    t.page = rgb(0xffffff, 1.0);
    t.surface = rgb(0xffffff, 1.0);
    t.surface_high = rgb(0xf1f3f5, 1.0);
    t.text = rgb(0x212529, 1.0);
    t.text_muted = rgb(0x6c757d, 1.0);
    t.primary = rgb(0x0d6efd, 1.0);
    t.on_primary = rgb(0xffffff, 1.0);
    t.secondary = rgb(0xffffff, 1.0);
    t.on_secondary = rgb(0x212529, 1.0);
    t.accent = t.primary;
    t.outline = rgb(0xdee2e6, 1.0);
    t.focus = t.primary;
    t.shadow = rgb(0x000000, 0.0);
    t.light = rgb(0xffffff, 1.0);
    t.style = SurfaceStyle::Flat;
    t.radius = 10.0;
    t.radius_card = 13.0;
    t.border = 1.5;
    t.shadow_offset = 0.0;
    t.shadow_blur = 0.0;
    t.heading = FontRole::Semibold;
    t.label = FontRole::Semibold;
    t.omega = 18.0;
    t.dark = false;
    t
}

const fn web_dark(
    id: &'static str,
    name: &'static str,
    family: &'static str,
    summary: &'static str,
) -> Theme {
    let mut t = web_light(id, name, family, summary);
    t.backdrop = plain(0x111827);
    t.page = rgb(0x111827, 1.0);
    t.surface = rgb(0x1f2937, 1.0);
    t.surface_high = rgb(0x374151, 1.0);
    t.text = rgb(0xffffff, 1.0);
    t.text_muted = rgb(0x9ca3af, 1.0);
    t.secondary = rgb(0x1f2937, 1.0);
    t.on_secondary = rgb(0xffffff, 1.0);
    t.outline = rgb(0x374151, 1.0);
    t.dark = true;
    t
}

const fn acrylic() -> Theme {
    let mut t = web_dark(
        "acrylic",
        "Acrylic",
        "Frosted glass",
        "Blurred translucent panels, hairline light edges, small radii",
    );
    t.backdrop = backdrop(
        BackdropMode::Aurora,
        0x0b1026,
        0x1b1f4a,
        0x3a5bd9,
        0xc04bd6,
        0.0,
        0.0,
        0.0,
    );
    t.page = rgb(0x14182e, 1.0);
    t.surface = rgb(0x1c2140, 0.5);
    t.surface_high = rgb(0xffffff, 0.14);
    t.text_muted = rgb(0xffffff, 0.7);
    t.primary = rgb(0x76d6ff, 1.0);
    t.on_primary = rgb(0x04263a, 1.0);
    t.secondary = rgb(0xffffff, 0.1);
    t.accent = rgb(0x76d6ff, 1.0);
    t.outline = rgb(0xffffff, 0.26);
    t.focus = rgb(0xffffff, 1.0);
    t.shadow = rgb(0x000000, 0.4);
    t.light = rgb(0xffffff, 0.3);
    t.style = SurfaceStyle::Glass;
    t.radius = 8.0;
    t.radius_card = 14.0;
    t.shadow_offset = 10.0;
    t.shadow_blur = 28.0;
    t.heading = FontRole::Display;
    t
}

const fn brutal() -> Theme {
    let mut t = web_light(
        "brutal",
        "Brutal",
        "Neo-brutalism",
        "Square corners, thick black outlines, hard offset shadows, loud flats",
    );
    t.backdrop = plain(0xfff3c9);
    t.page = rgb(0xfff3c9, 1.0);
    t.surface_high = rgb(0xa6e3ff, 1.0);
    t.text = rgb(0x000000, 1.0);
    t.text_muted = rgb(0x000000, 0.72);
    t.primary = rgb(0xff5c8a, 1.0);
    t.on_primary = rgb(0x000000, 1.0);
    t.on_secondary = rgb(0x000000, 1.0);
    t.accent = rgb(0x36d67e, 1.0);
    t.outline = rgb(0x000000, 1.0);
    t.focus = rgb(0x2f5bff, 1.0);
    t.shadow = rgb(0x000000, 1.0);
    t.style = SurfaceStyle::Hard;
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.border = 4.0;
    t.shadow_offset = 8.0;
    t.heading = FontRole::Display;
    t.caps = true;
    t.tracking = 1.0;
    t.omega = 26.0;
    t.damping = 0.5;
    t.sounds = SoundSet::Paper;
    t.pill_switches = false;
    t
}

const fn clay() -> Theme {
    let mut t = web_light(
        "clay",
        "Clay",
        "Neumorphism",
        "Everything is the page colour, raised and pressed by two shadows",
    );
    t.backdrop = plain(0xe6ebf2);
    t.page = rgb(0xe6ebf2, 1.0);
    t.surface = rgb(0xe6ebf2, 1.0);
    t.surface_high = rgb(0xd9e0ea, 1.0);
    t.text = rgb(0x38445a, 1.0);
    t.text_muted = rgb(0x7a879b, 1.0);
    t.primary = rgb(0x4f86ee, 1.0);
    t.secondary = rgb(0xe6ebf2, 1.0);
    t.on_secondary = rgb(0x38445a, 1.0);
    t.accent = rgb(0x4f86ee, 1.0);
    t.outline = rgb(0xc3cddb, 0.0);
    t.focus = rgb(0x4f86ee, 1.0);
    t.shadow = rgb(0x9fb0c8, 0.85);
    t.light = rgb(0xffffff, 0.95);
    t.style = SurfaceStyle::Neumorphic;
    t.radius = 20.0;
    t.radius_card = 34.0;
    t.border = 0.0;
    t.shadow_offset = 8.0;
    t.shadow_blur = 14.0;
    t.heading = FontRole::Display;
    t.omega = 11.0;
    t.sounds = SoundSet::Paper;
    t
}

const fn tiles() -> Theme {
    let mut t = web_dark(
        "tiles",
        "Tiles",
        "Flat",
        "No depth at all: square colour blocks, big type, capitals",
    );
    t.backdrop = plain(0x0e0f13);
    t.page = rgb(0x0e0f13, 1.0);
    t.surface = rgb(0x22242c, 1.0);
    t.surface_high = rgb(0x363944, 1.0);
    t.text_muted = rgb(0xffffff, 0.62);
    t.primary = rgb(0x1e88ff, 1.0);
    t.secondary = rgb(0x363944, 1.0);
    t.accent = rgb(0x00c2a8, 1.0);
    t.outline = rgb(0xffffff, 0.0);
    t.focus = rgb(0xffffff, 1.0);
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.border = 0.0;
    t.focus_width = 4.0;
    t.heading = FontRole::Display;
    t.caps = true;
    t.tracking = 2.0;
    t.omega = 24.0;
    t.pill_switches = false;
    t
}

const fn gloss() -> Theme {
    let mut t = web_light(
        "gloss",
        "Gloss",
        "Skeuomorphic",
        "Gradients, glassy highlights and dark edges: buttons that look pressable",
    );
    t.backdrop = backdrop(
        BackdropMode::Gradient,
        0xdfe6ee,
        0xb9c5d3,
        0xffffff,
        0,
        0.5,
        0.0,
        0.6,
    );
    t.page = rgb(0xcdd6e0, 1.0);
    t.surface = rgb(0xeef2f6, 1.0);
    t.surface_high = rgb(0xb4c0ce, 1.0);
    t.text = rgb(0x1b2430, 1.0);
    t.text_muted = rgb(0x566579, 1.0);
    t.primary = rgb(0x2f8cf0, 1.0);
    t.secondary = rgb(0xe3e9f0, 1.0);
    t.on_secondary = rgb(0x1b2430, 1.0);
    t.accent = rgb(0x35b44a, 1.0);
    t.outline = rgb(0x66768c, 1.0);
    t.focus = rgb(0x2f8cf0, 1.0);
    t.shadow = rgb(0x1b2430, 0.4);
    t.light = rgb(0xffffff, 0.55);
    t.style = SurfaceStyle::Gloss;
    t.radius = 12.0;
    t.radius_card = 16.0;
    t.shadow_offset = 3.0;
    t.shadow_blur = 7.0;
    t.heading = FontRole::Display;
    t.sounds = SoundSet::Paper;
    t
}

const fn classic() -> Theme {
    let mut t = web_light(
        "classic",
        "Classic",
        "Bevelled desktop",
        "Grey panels with a light and a dark edge; nothing eases, everything clicks",
    );
    t.backdrop = plain(0x0a7a7a);
    t.page = rgb(0x0a7a7a, 1.0);
    t.surface = rgb(0xc3c3c3, 1.0);
    t.surface_high = rgb(0xffffff, 1.0);
    t.text = rgb(0x000000, 1.0);
    t.text_muted = rgb(0x3c3c3c, 1.0);
    t.primary = rgb(0x0a0a84, 1.0);
    t.secondary = rgb(0xc3c3c3, 1.0);
    t.on_secondary = rgb(0x000000, 1.0);
    t.accent = rgb(0x0a0a84, 1.0);
    t.outline = rgb(0x000000, 1.0);
    t.focus = rgb(0x000000, 1.0);
    t.shadow = rgb(0x6f6f6f, 1.0);
    t.style = SurfaceStyle::Bevel;
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.border = 3.0;
    t.label = FontRole::Regular;
    t.omega = 80.0;
    t.sounds = SoundSet::Paper;
    t.pill_switches = false;
    t.page_text = rgb(0xffffff, 1.0);
    t.page_text_muted = rgb(0xffffff, 0.8);
    t.dark = true;
    t
}

const fn blueprint() -> Theme {
    let mut t = web_dark(
        "blueprint",
        "Blueprint",
        "Wireframe",
        "Strokes only, one colour, monospaced capitals on a drafting grid",
    );
    t.backdrop = backdrop(
        BackdropMode::Dots,
        0x0a2747,
        0x0c3157,
        0x2f6fa6,
        0,
        0.0,
        0.0,
        0.0,
    );
    t.page = rgb(0x0b2b4d, 1.0);
    t.surface = rgb(0x8fd3ff, 0.06);
    t.surface_high = rgb(0x8fd3ff, 0.16);
    t.text = rgb(0xdff1ff, 1.0);
    t.text_muted = rgb(0x8fd3ff, 0.8);
    t.primary = rgb(0x8fd3ff, 1.0);
    t.on_primary = rgb(0x06203a, 1.0);
    t.secondary = rgb(0x8fd3ff, 0.06);
    t.on_secondary = rgb(0xdff1ff, 1.0);
    t.accent = rgb(0xffe27a, 1.0);
    t.outline = rgb(0x8fd3ff, 0.85);
    t.focus = rgb(0xffe27a, 1.0);
    t.style = SurfaceStyle::Outline;
    t.radius = 3.0;
    t.radius_card = 3.0;
    t.border = 2.0;
    t.heading = FontRole::Mono;
    t.label = FontRole::Mono;
    t.caps = true;
    t.tracking = 1.0;
    t.omega = 22.0;
    t.sounds = SoundSet::Paper;
    t.pill_switches = false;
    t
}

const fn hazard() -> Theme {
    let mut t = web_dark(
        "hazard",
        "Hazard",
        "Sci-fi console",
        "Cut corners, lit strokes and glow on near-black",
    );
    t.backdrop = backdrop(
        BackdropMode::Dots,
        0x07090d,
        0x0d1118,
        0xffd400,
        0,
        0.0,
        0.0,
        0.0,
    );
    t.page = rgb(0x0a0c11, 1.0);
    t.surface = rgb(0x121722, 1.0);
    t.surface_high = rgb(0x1e2634, 1.0);
    t.text = rgb(0xe9f2ff, 1.0);
    t.text_muted = rgb(0x8ea0b8, 1.0);
    t.primary = rgb(0xffd400, 1.0);
    t.on_primary = rgb(0x0a0c11, 1.0);
    t.secondary = rgb(0x121722, 1.0);
    t.on_secondary = rgb(0xe9f2ff, 1.0);
    t.accent = rgb(0x00e5ff, 1.0);
    t.outline = rgb(0x3d4a60, 1.0);
    t.focus = rgb(0x00e5ff, 1.0);
    t.shadow = rgb(0x000000, 0.6);
    t.style = SurfaceStyle::Glow;
    t.corner = Corner::Chamfer;
    t.radius = 12.0;
    t.radius_card = 22.0;
    t.border = 2.0;
    t.heading = FontRole::Display;
    t.caps = true;
    t.tracking = 3.0;
    t.omega = 26.0;
    t.pill_switches = false;
    t
}

const fn candy() -> Theme {
    let mut t = web_light(
        "candy",
        "Candy",
        "Playful pastel",
        "Fully round, pastel, coloured shadows, everything bounces",
    );
    t.backdrop = backdrop(
        BackdropMode::Bokeh,
        0xffe3f0,
        0xe6f0ff,
        0xffb3d1,
        0x9fdcff,
        0.0,
        0.0,
        0.0,
    );
    t.page = rgb(0xfde8f3, 1.0);
    t.surface_high = rgb(0xffd3e6, 1.0);
    t.text = rgb(0x5a3a5f, 1.0);
    t.text_muted = rgb(0x9a7a9d, 1.0);
    t.primary = rgb(0xff6fae, 1.0);
    t.on_secondary = rgb(0x5a3a5f, 1.0);
    t.accent = rgb(0x57c8ff, 1.0);
    t.outline = rgb(0xffb3d1, 0.0);
    t.focus = rgb(0x9a6bff, 1.0);
    t.shadow = rgb(0xff7fb6, 0.42);
    t.style = SurfaceStyle::Soft;
    t.radius = 100.0;
    t.radius_card = 44.0;
    t.border = 0.0;
    t.shadow_offset = 9.0;
    t.shadow_blur = 18.0;
    t.heading = FontRole::Display;
    t.omega = 15.0;
    t.damping = 0.42;
    t
}

const fn contrast() -> Theme {
    let mut t = web_dark(
        "contrast",
        "Contrast",
        "High contrast",
        "Black, white and one signal colour; thick strokes; nothing subtle",
    );
    t.backdrop = plain(0x000000);
    t.page = rgb(0x000000, 1.0);
    t.surface = rgb(0x000000, 1.0);
    t.surface_high = rgb(0x000000, 1.0);
    t.text_muted = rgb(0xffffff, 1.0);
    t.primary = rgb(0xffe600, 1.0);
    t.on_primary = rgb(0x000000, 1.0);
    t.secondary = rgb(0x000000, 1.0);
    t.accent = rgb(0x00f0ff, 1.0);
    t.outline = rgb(0xffffff, 1.0);
    t.focus = rgb(0xffe600, 1.0);
    t.style = SurfaceStyle::Outline;
    t.radius = 6.0;
    t.radius_card = 6.0;
    t.border = 4.0;
    t.focus_width = 5.0;
    t.omega = 30.0;
    t.pill_switches = false;
    t
}

const fn pixel() -> Theme {
    let mut t = web_light(
        "pixel",
        "Pixel",
        "8-bit pixel art · after NES.css",
        "Notched black outlines, a darker band inside each button, a bitmap font",
    );
    t.surface_high = rgb(0xffffff, 1.0);
    t.text_muted = rgb(0x212529, 0.75);
    t.primary = rgb(0x209cee, 1.0);
    t.accent = rgb(0x92cc41, 1.0);
    t.outline = rgb(0x212529, 1.0);
    t.focus = rgb(0xf7d51d, 1.0);
    t.shadow = rgb(0xadafbc, 1.0);
    t.style = SurfaceStyle::Pixel;
    t.corner = Corner::Pixel;
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.border = 5.0;
    t.focus_width = 5.0;
    t.focus_gap = 3.0;
    t.heading = FontRole::Pixel;
    t.label = FontRole::Pixel;
    t.caps = true;
    t.omega = 90.0;
    t.sounds = SoundSet::Paper;
    t.pill_switches = false;
    t
}

const fn mantine() -> Theme {
    let mut t = web_light(
        "soft",
        "Soft",
        "Modern soft · after Mantine",
        "Blue on white, 8 px corners, tinted \"light\" buttons, no shadows",
    );
    t.surface_high = rgb(0xf1f3f5, 1.0);
    t.text = rgb(0x000000, 1.0);
    t.text_muted = rgb(0x868e96, 1.0);
    t.primary = rgb(0x228be6, 1.0);
    t.secondary = rgb(0xe7f5ff, 1.0);
    t.on_secondary = rgb(0x1c7ed6, 1.0);
    t.accent = rgb(0x228be6, 1.0);
    t.outline = rgb(0xdee2e6, 1.0);
    t.focus = rgb(0x228be6, 1.0);
    t.radius = 13.0;
    t.radius_card = 13.0;
    t.button_border = 0.0;
    t.focus_gap = 3.0;
    t.pill_chips = true;
    t
}

const fn daisy() -> Theme {
    let mut t = web_light(
        "daisy",
        "Daisy",
        "Clean and customisable · after daisyUI",
        "Indigo, pink and teal on white; small radii; a hint of depth under buttons",
    );
    t.surface_high = rgb(0xf4f4f5, 1.0);
    t.text = rgb(0x18181b, 1.0);
    t.text_muted = rgb(0x71717a, 1.0);
    t.primary = rgb(0x422ad5, 1.0);
    t.on_primary = rgb(0xe0e7ff, 1.0);
    t.secondary = rgb(0xf43098, 1.0);
    t.on_secondary = rgb(0xfdf2f8, 1.0);
    t.accent = rgb(0x00d3bb, 1.0);
    t.outline = rgb(0xe4e4e7, 1.0);
    t.focus = rgb(0x18181b, 1.0);
    t.shadow = rgb(0x18181b, 0.22);
    t.style = SurfaceStyle::Soft;
    t.radius = 7.0;
    t.radius_card = 13.0;
    t.button_border = 0.0;
    t.shadow_offset = 3.0;
    t.shadow_blur = 4.0;
    t.focus_width = 3.0;
    t.focus_gap = 3.0;
    t.pill_chips = true;
    t
}

const fn pico() -> Theme {
    let mut t = web_light(
        "pico",
        "Pico",
        "Minimal and classless · after Pico.css",
        "Large calm type, azure actions, soft layered card shadows",
    );
    t.surface_high = rgb(0xfbfcfc, 1.0);
    t.text = rgb(0x373c44, 1.0);
    t.text_muted = rgb(0x646b79, 1.0);
    t.primary = rgb(0x0172ad, 1.0);
    t.secondary = rgb(0x525f7a, 1.0);
    t.on_secondary = rgb(0xffffff, 1.0);
    t.accent = rgb(0x0172ad, 1.0);
    t.outline = rgb(0xcfd5e2, 1.0);
    t.focus = rgb(0x029ae8, 0.42);
    t.shadow = rgb(0x8191b5, 0.3);
    t.radius = 8.0;
    t.radius_card = 8.0;
    t.button_border = 0.0;
    t.shadow_offset = 6.0;
    t.shadow_blur = 22.0;
    t.focus_width = 5.0;
    t.focus_gap = 0.0;
    t.label = FontRole::Regular;
    t.omega = 14.0;
    t
}

const fn ant() -> Theme {
    let mut t = web_light(
        "ant",
        "Enterprise",
        "Structured enterprise · after Ant Design",
        "Dense, orderly, hairline borders, 6 px corners, one confident blue",
    );
    t.backdrop = plain(0xf5f5f5);
    t.page = rgb(0xf5f5f5, 1.0);
    t.surface_high = rgb(0xf0f0f0, 1.0);
    t.text = rgb(0x1f1f1f, 1.0);
    t.text_muted = rgb(0x8c8c8c, 1.0);
    t.primary = rgb(0x1677ff, 1.0);
    t.on_secondary = rgb(0x1f1f1f, 1.0);
    t.accent = rgb(0x1677ff, 1.0);
    t.outline = rgb(0xd9d9d9, 1.0);
    t.focus = rgb(0x91caff, 1.0);
    t.radius = 10.0;
    t.radius_card = 13.0;
    t.focus_width = 4.0;
    t.focus_gap = 1.0;
    t.label = FontRole::Regular;
    t.omega = 20.0;
    t
}

const fn chakra() -> Theme {
    let mut t = web_light(
        "chakra",
        "Chakra",
        "Modern and accessible · after Chakra UI",
        "Teal on white, grey ghost buttons, soft cards, a blue focus halo",
    );
    t.surface_high = rgb(0xedf2f7, 1.0);
    t.text = rgb(0x1a202c, 1.0);
    t.text_muted = rgb(0x718096, 1.0);
    t.primary = rgb(0x319795, 1.0);
    t.secondary = rgb(0xedf2f7, 1.0);
    t.on_secondary = rgb(0x1a202c, 1.0);
    t.accent = rgb(0x319795, 1.0);
    t.outline = rgb(0xe2e8f0, 1.0);
    t.focus = rgb(0x4299e1, 0.6);
    t.shadow = rgb(0x000000, 0.12);
    t.radius = 10.0;
    t.radius_card = 13.0;
    t.button_border = 0.0;
    t.shadow_offset = 5.0;
    t.shadow_blur = 12.0;
    t.focus_width = 5.0;
    t.focus_gap = 0.0;
    t
}

const fn nuxt() -> Theme {
    let mut t = web_dark(
        "fresh",
        "Fresh",
        "Modern flat · after Nuxt UI",
        "Slate night, one vivid green, hairline rings, pill badges",
    );
    t.backdrop = backdrop(
        BackdropMode::Gradient,
        0x020618,
        0x0b1224,
        0x00dc82,
        0,
        0.5,
        -0.1,
        0.16,
    );
    t.page = rgb(0x070d1f, 1.0);
    t.surface = rgb(0x0f172b, 1.0);
    t.surface_high = rgb(0x1d293d, 1.0);
    t.text = rgb(0xe2e8f0, 1.0);
    t.text_muted = rgb(0x90a1b9, 1.0);
    t.primary = rgb(0x00dc82, 1.0);
    t.on_primary = rgb(0x0f172b, 1.0);
    t.secondary = rgb(0x0f172b, 1.0);
    t.on_secondary = rgb(0xe2e8f0, 1.0);
    t.accent = rgb(0x00dc82, 1.0);
    t.outline = rgb(0x314158, 1.0);
    t.focus = rgb(0x00dc82, 1.0);
    t.radius = 10.0;
    t.radius_card = 13.0;
    t.focus_gap = 3.0;
    t.pill_chips = true;
    t
}

const fn shoelace() -> Theme {
    let mut t = web_light(
        "neutral",
        "Neutral",
        "Neutral modern · after Shoelace",
        "Zinc greys, sky blue, 4 px corners, a wide translucent focus ring",
    );
    t.surface_high = rgb(0xe4e4e7, 1.0);
    t.text = rgb(0x3f3f46, 1.0);
    t.text_muted = rgb(0x71717a, 1.0);
    t.primary = rgb(0x0284c7, 1.0);
    t.on_secondary = rgb(0x3f3f46, 1.0);
    t.accent = rgb(0x0284c7, 1.0);
    t.outline = rgb(0xd4d4d8, 1.0);
    t.focus = rgb(0x0ea5e9, 0.42);
    t.shadow = rgb(0x71717a, 0.14);
    t.radius = 7.0;
    t.radius_card = 7.0;
    t.shadow_offset = 3.0;
    t.shadow_blur = 7.0;
    t.focus_width = 5.0;
    t.focus_gap = 1.0;
    t
}

const fn propeller() -> Theme {
    let mut t = web_light(
        "paper",
        "Material",
        "Material Design · after Propeller",
        "Raised sheets with real shadows, capitals, underlined fields, a pink accent",
    );
    t.backdrop = plain(0xeeeeee);
    t.page = rgb(0xeeeeee, 1.0);
    t.surface_high = rgb(0xdcdcdc, 1.0);
    t.text = rgb(0x212121, 1.0);
    t.text_muted = rgb(0x757575, 1.0);
    t.primary = rgb(0x4285f4, 1.0);
    t.on_secondary = rgb(0x212121, 1.0);
    t.accent = rgb(0xff4081, 1.0);
    t.outline = rgb(0x000000, 0.0);
    t.focus = rgb(0x4285f4, 0.5);
    t.shadow = rgb(0x000000, 0.3);
    t.style = SurfaceStyle::Soft;
    t.radius = 3.0;
    t.radius_card = 4.0;
    t.border = 0.0;
    t.shadow_offset = 4.0;
    t.shadow_blur = 9.0;
    t.focus_width = 5.0;
    t.focus_gap = 0.0;
    t.underline_fields = true;
    t.caps = true;
    t.tracking = 1.0;
    t
}

const fn semantic() -> Theme {
    let mut t = web_light(
        "humane",
        "Humane",
        "Clean and readable · after Semantic UI",
        "Soft grey buttons with bold labels, white segments, 4 px corners",
    );
    t.backdrop = plain(0xf7f8f9);
    t.page = rgb(0xf7f8f9, 1.0);
    t.surface_high = rgb(0xe9eaeb, 1.0);
    t.text = rgb(0x212121, 1.0);
    t.text_muted = rgb(0x6b6b6b, 1.0);
    t.primary = rgb(0x2185d0, 1.0);
    t.secondary = rgb(0xe0e1e2, 1.0);
    t.on_secondary = rgb(0x5a5a5a, 1.0);
    t.accent = rgb(0x2185d0, 1.0);
    t.outline = rgb(0xdededf, 1.0);
    t.focus = rgb(0x85b7d9, 1.0);
    t.shadow = rgb(0x222426, 0.16);
    t.radius = 7.0;
    t.radius_card = 7.0;
    t.button_border = 0.0;
    t.shadow_offset = 2.0;
    t.shadow_blur = 4.0;
    t.focus_gap = 1.0;
    t
}

const fn bootstrap() -> Theme {
    let mut t = web_light(
        "standard",
        "Standard",
        "General purpose · after Bootstrap 5",
        "The familiar default: medium corners, blue and grey buttons, a wide focus halo",
    );
    t.surface_high = rgb(0xe9ecef, 1.0);
    t.primary = rgb(0x0d6efd, 1.0);
    t.secondary = rgb(0x6c757d, 1.0);
    t.on_secondary = rgb(0xffffff, 1.0);
    t.accent = rgb(0x0d6efd, 1.0);
    t.outline = rgb(0xdee2e6, 1.0);
    t.focus = rgb(0x0d6efd, 0.28);
    t.radius = 10.0;
    t.radius_card = 10.0;
    t.button_border = 0.0;
    t.focus_width = 6.0;
    t.focus_gap = 0.0;
    t.label = FontRole::Regular;
    t
}

const fn preline() -> Theme {
    let mut t = web_dark(
        "pill",
        "Pill",
        "High-contrast dashboard · after Preline UI",
        "Near-black, white and blue; every control is a smooth pill",
    );
    t.backdrop = plain(0x0a0a0a);
    t.page = rgb(0x0a0a0a, 1.0);
    t.surface = rgb(0x171717, 1.0);
    t.surface_high = rgb(0x262626, 1.0);
    t.text_muted = rgb(0xa3a3a3, 1.0);
    t.primary = rgb(0x3b82f6, 1.0);
    t.secondary = rgb(0xffffff, 1.0);
    t.on_secondary = rgb(0x171717, 1.0);
    t.accent = rgb(0x3b82f6, 1.0);
    t.outline = rgb(0x404040, 1.0);
    t.focus = rgb(0x3b82f6, 0.6);
    t.radius = 100.0;
    t.radius_card = 19.0;
    t.button_border = 0.0;
    t.focus_width = 4.0;
    t.focus_gap = 3.0;
    t.pill_chips = true;
    t
}

const fn flowbite() -> Theme {
    let mut t = web_dark(
        "admin",
        "Admin",
        "Dark admin · after Flowbite",
        "Blue-grey night panels, rounded 8 px controls, a four pixel focus ring",
    );
    t.primary = rgb(0x2563eb, 1.0);
    t.secondary = rgb(0x1f2937, 1.0);
    t.on_secondary = rgb(0xd1d5db, 1.0);
    t.accent = rgb(0x2563eb, 1.0);
    t.outline = rgb(0x4b5563, 1.0);
    t.focus = rgb(0x1e40af, 1.0);
    t.shadow = rgb(0x000000, 0.3);
    t.radius = 13.0;
    t.radius_card = 13.0;
    t.shadow_offset = 2.0;
    t.shadow_blur = 5.0;
    t.focus_width = 6.0;
    t.focus_gap = 0.0;
    t
}

const fn bulma() -> Theme {
    let mut t = web_light(
        "friendly",
        "Friendly",
        "Friendly and soft · after Bulma",
        "Turquoise, generous round boxes floating on a long soft shadow",
    );
    t.surface_high = rgb(0xf5f5f5, 1.0);
    t.text = rgb(0x363636, 1.0);
    t.text_muted = rgb(0x7a7a7a, 1.0);
    t.primary = rgb(0x00d1b2, 1.0);
    t.on_secondary = rgb(0x363636, 1.0);
    t.accent = rgb(0x485fc7, 1.0);
    t.outline = rgb(0xdbdbdb, 1.0);
    t.focus = rgb(0x485fc7, 0.3);
    t.shadow = rgb(0x0a0a0a, 0.12);
    t.radius = 10.0;
    t.radius_card = 19.0;
    t.shadow_offset = 12.0;
    t.shadow_blur = 22.0;
    t.focus_width = 5.0;
    t.focus_gap = 0.0;
    t.label = FontRole::Regular;
    t.pill_chips = true;
    t
}

const fn uikit() -> Theme {
    let mut t = web_light(
        "crisp",
        "Crisp",
        "Minimal and square · after UIkit",
        "Square edges, small capitals, grey text, one bright blue",
    );
    t.surface_high = rgb(0xf8f8f8, 1.0);
    t.text = rgb(0x333333, 1.0);
    t.text_muted = rgb(0x999999, 1.0);
    t.primary = rgb(0x1e87f0, 1.0);
    t.on_secondary = rgb(0x333333, 1.0);
    t.accent = rgb(0x1e87f0, 1.0);
    t.outline = rgb(0xe5e5e5, 1.0);
    t.focus = rgb(0x1e87f0, 1.0);
    t.shadow = rgb(0x000000, 0.1);
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.shadow_offset = 8.0;
    t.shadow_blur = 20.0;
    t.focus_width = 2.5;
    t.focus_gap = 3.0;
    t.heading = FontRole::Display;
    t.label = FontRole::Regular;
    t.caps = true;
    t.tracking = 1.0;
    t.pill_switches = false;
    t
}

const fn materialize() -> Theme {
    let mut t = web_light(
        "layers",
        "Layers",
        "Material Design · after Materialize",
        "Teal and coral, flat layers stacked by elevation, capitals, underlined fields",
    );
    t.backdrop = plain(0xfafafa);
    t.page = rgb(0xfafafa, 1.0);
    t.surface_high = rgb(0xe0e0e0, 1.0);
    t.text = rgb(0x212121, 1.0);
    t.text_muted = rgb(0x9e9e9e, 1.0);
    t.primary = rgb(0x26a69a, 1.0);
    t.secondary = rgb(0xee6e73, 1.0);
    t.on_secondary = rgb(0xffffff, 1.0);
    t.accent = rgb(0x26a69a, 1.0);
    t.outline = rgb(0x000000, 0.0);
    t.focus = rgb(0x26a69a, 0.45);
    t.shadow = rgb(0x000000, 0.34);
    t.style = SurfaceStyle::Soft;
    t.radius = 3.0;
    t.radius_card = 3.0;
    t.border = 0.0;
    t.shadow_offset = 3.0;
    t.shadow_blur = 6.0;
    t.focus_width = 5.0;
    t.focus_gap = 0.0;
    t.underline_fields = true;
    t.label = FontRole::Regular;
    t.caps = true;
    t.tracking = 1.0;
    t
}

const fn foundation() -> Theme {
    let mut t = web_light(
        "utility",
        "Utility",
        "Utilitarian · after Foundation",
        "Sharp square blocks, plain borders, no decoration at all",
    );
    t.backdrop = plain(0xfefefe);
    t.page = rgb(0xfefefe, 1.0);
    t.surface_high = rgb(0xe6e6e6, 1.0);
    t.text = rgb(0x0a0a0a, 1.0);
    t.text_muted = rgb(0x8a8a8a, 1.0);
    t.primary = rgb(0x1779ba, 1.0);
    t.on_primary = rgb(0xfefefe, 1.0);
    t.secondary = rgb(0x767676, 1.0);
    t.on_secondary = rgb(0xfefefe, 1.0);
    t.accent = rgb(0x3adb76, 1.0);
    t.outline = rgb(0xcacaca, 1.0);
    t.focus = rgb(0x0a0a0a, 1.0);
    t.radius = 0.0;
    t.radius_card = 0.0;
    t.button_border = 0.0;
    t.focus_width = 2.5;
    t.focus_gap = 3.0;
    t.label = FontRole::Regular;
    t.omega = 26.0;
    t.pill_switches = false;
    t
}

const fn papercss() -> Theme {
    let mut t = web_light(
        "sketch",
        "Sketch",
        "Hand-drawn paper · after PaperCSS",
        "Crooked pen lines, tinted fills and soft shadows: a UI on a notepad",
    );
    t.backdrop = backdrop(
        BackdropMode::Paper,
        0xfffdf7,
        0xf6f1e4,
        0xffffff,
        0,
        0.0,
        0.0,
        0.0,
    );
    t.page = rgb(0xfbf8ef, 1.0);
    t.surface = rgb(0xffffff, 1.0);
    t.surface_high = rgb(0xfffdf7, 1.0);
    t.text = rgb(0x41403e, 1.0);
    t.text_muted = rgb(0x8a8782, 1.0);
    t.primary = rgb(0xdeefff, 1.0);
    t.on_primary = rgb(0x0071de, 1.0);
    t.on_secondary = rgb(0x41403e, 1.0);
    t.accent = rgb(0x86a361, 1.0);
    t.outline = rgb(0x41403e, 1.0);
    t.focus = rgb(0x0071de, 1.0);
    t.shadow = rgb(0x000000, 0.2);
    t.style = SurfaceStyle::Sketch;
    t.radius = 4.0;
    t.radius_card = 4.0;
    t.border = 3.0;
    t.shadow_offset = 12.0;
    t.shadow_blur = 16.0;
    t.heading = FontRole::Hand;
    t.label = FontRole::Hand;
    t.omega = 14.0;
    t.damping = 0.55;
    t.sounds = SoundSet::Paper;
    t.pill_switches = false;
    t
}

const fn milligram() -> Theme {
    let mut t = web_light(
        "light",
        "Featherweight",
        "Ultra-light · after Milligram",
        "Almost nothing: thin grey rules and small purple capitals with wide tracking",
    );
    t.surface_high = rgb(0xf4f5f6, 1.0);
    t.text = rgb(0x606c76, 1.0);
    t.text_muted = rgb(0x9aa5ae, 1.0);
    t.primary = rgb(0x9b4dca, 1.0);
    t.secondary = rgb(0xffffff, 0.0);
    t.on_secondary = rgb(0x9b4dca, 1.0);
    t.accent = rgb(0x9b4dca, 1.0);
    t.outline = rgb(0xd1d1d1, 1.0);
    t.focus = rgb(0x9b4dca, 1.0);
    t.radius = 7.0;
    t.radius_card = 7.0;
    t.focus_width = 2.5;
    t.focus_gap = 3.0;
    t.heading = FontRole::Regular;
    t.caps = true;
    t.tracking = 3.0;
    t
}

const fn primer() -> Theme {
    let mut t = web_dark(
        "code",
        "Code",
        "Developer tools · after Primer",
        "Ink-blue night, hairline borders, a green call to action, blue focus",
    );
    t.backdrop = plain(0x0d1117);
    t.page = rgb(0x0d1117, 1.0);
    t.surface = rgb(0x161b22, 1.0);
    t.surface_high = rgb(0x21262d, 1.0);
    t.text = rgb(0xe6edf3, 1.0);
    t.text_muted = rgb(0x8b949e, 1.0);
    t.primary = rgb(0x238636, 1.0);
    t.secondary = rgb(0x21262d, 1.0);
    t.on_secondary = rgb(0xc9d1d9, 1.0);
    t.accent = rgb(0x1f6feb, 1.0);
    t.outline = rgb(0x30363d, 1.0);
    t.focus = rgb(0x1f6feb, 1.0);
    t.radius = 10.0;
    t.radius_card = 10.0;
    t.focus_gap = 0.0;
    t.omega = 22.0;
    t
}
