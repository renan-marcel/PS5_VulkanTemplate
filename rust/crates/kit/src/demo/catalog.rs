// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Invented sample content shared by every design.

use crate::gfx::backdrop_spec::{BackdropMode, BackdropSpec};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::fonts::{Fonts, text};
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, PI};

/// One made-up title. Nothing here refers to a real product: the names,
/// studios and numbers exist only to give the designs something to show.
#[derive(Clone, Copy, Default)]
pub struct Item {
    pub title: &'static str,
    pub studio: &'static str,
    pub genre: &'static str,
    pub blurb: &'static str,
    pub year: i32,
    /// 0..5
    pub rating: f32,
    /// 0..1 of the story
    pub progress: f32,
    /// time played
    pub hours: i32,
    /// local players supported
    pub players: i32,
    /// palette: the deepest tone of the cover
    pub dark: Color,
    /// its body colour
    pub mid: Color,
    /// the colour a design may pick up as highlight
    pub accent: Color,
    /// Square cover art, rendered at start-up. Draw it with
    /// list.image(item.cover, rect, gfx::kCanvasUv, tint, radius).
    pub cover: u32,
}

impl Item {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        title: "",
        studio: "",
        genre: "",
        blurb: "",
        year: 0,
        rating: 0.0,
        progress: 0.0,
        hours: 0,
        players: 0,
        dark: Color::DEFAULT,
        mid: Color::DEFAULT,
        accent: Color::DEFAULT,
        cover: 0,
    };
}

#[derive(Clone)]
pub struct Catalog {
    items: Vec<Item>,
}

impl Default for Catalog {
    fn default() -> Self {
        let mut this = Self { items: Vec::new() };
        for seed in &SEEDS {
            this.items.push(Item {
                title: seed.title,
                studio: seed.studio,
                genre: seed.genre,
                blurb: seed.blurb,
                year: seed.year,
                rating: seed.rating,
                progress: seed.progress,
                hours: seed.hours,
                players: seed.players,
                dark: Color::rgb(seed.dark, 1.0),
                mid: Color::rgb(seed.mid, 1.0),
                accent: Color::rgb(seed.accent, 1.0),
                cover: 0,
            });
        }
        this
    }
}

impl Catalog {
    /// Covers are square.
    pub const COVER_SIZE: u32 = 512;

    /// The title at a position; past the last one they start over.
    pub fn at(&self, index: usize) -> &Item {
        &self.items[index % self.items.len()]
    }

    /// What the cover of a title shows, for a canvas of COVER_SIZE both ways: a
    /// procedural backdrop, a few shapes and the title set in the display font.
    /// Draw it into a texture and hand that to set_cover.
    pub fn draw_cover(&self, index: usize, fonts: &Fonts, list: &DrawList) -> BackdropSpec {
        let item = &self.items[index];
        let size = Self::COVER_SIZE as f32;
        // Each cover shows a different moment.
        let spec = BackdropSpec {
            mode: MODES[index % MODES.len()],
            colors: [
                item.dark,
                item.mid,
                mix(item.mid, item.accent, 0.6),
                item.accent,
            ],
            params: [0.4, 0.3, 0.5, 0.0],
            time: 11.0 + index as f32 * 7.3,
        };
        draw_motif(list, index, item);
        // A dark foot keeps the title readable on any artwork.
        list.gradient_rect(
            Rect::new(0.0, 250.0, size, 262.0),
            0.0,
            item.dark.with_alpha(0.0),
            item.dark.with_alpha(0.92),
        );
        text(
            list,
            &fonts.semibold,
            item.studio,
            36.0,
            54.0,
            17.0,
            WHITE.with_alpha(0.7),
            Align::Left,
            2.5,
        );
        let lines = fonts.display.font.wrap(item.title, 54.0, size - 72.0);
        let mut baseline = size - 44.0 - (lines.len() - 1) as f32 * 58.0;
        for line in &lines {
            text(
                list,
                &fonts.display,
                line,
                36.0,
                baseline,
                54.0,
                WHITE,
                Align::Left,
                0.0,
            );
            baseline += 58.0;
        }
        spec
    }

    /// Tells which texture holds the cover of a title.
    pub fn set_cover(&mut self, index: usize, texture: u32) {
        self.items[index].cover = texture;
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn size(&self) -> usize {
        self.items.len()
    }
}

#[derive(Clone, Copy, Default)]
struct Seed {
    title: &'static str,
    studio: &'static str,
    genre: &'static str,
    blurb: &'static str,
    year: i32,
    rating: f32,
    progress: f32,
    hours: i32,
    players: i32,
    dark: u32,
    mid: u32,
    accent: u32,
}

static SEEDS: [Seed; 24] = [
    Seed {
        title: "Lumen Drift",
        studio: "Northlight Works",
        genre: "Racing",
        blurb: "Thread a light-cycle through a city that rebuilds itself every lap.",
        year: 2025,
        rating: 4.6,
        progress: 0.62,
        hours: 18,
        players: 2,
        dark: 0x120a2e,
        mid: 0x4b2a9c,
        accent: 0xff5fa2,
    },
    Seed {
        title: "Tidewater",
        studio: "Tin Sparrow",
        genre: "Adventure",
        blurb: "Chart a drowned coastline one tide at a time, and decide what stays under.",
        year: 2024,
        rating: 4.8,
        progress: 0.35,
        hours: 41,
        players: 1,
        dark: 0x06222e,
        mid: 0x12708a,
        accent: 0x7ff0d8,
    },
    Seed {
        title: "Glass Orchard",
        studio: "Halcyon Forge",
        genre: "Puzzle",
        blurb: "Grow impossible trees by bending light through a greenhouse of prisms.",
        year: 2026,
        rating: 4.3,
        progress: 0.9,
        hours: 12,
        players: 1,
        dark: 0x1c2414,
        mid: 0x5f8f3a,
        accent: 0xe9f28b,
    },
    Seed {
        title: "Neon Harbor",
        studio: "Studio Marrow",
        genre: "Action",
        blurb: "A dock worker, a stolen ferry and one very long night shift.",
        year: 2023,
        rating: 4.1,
        progress: 0.15,
        hours: 6,
        players: 2,
        dark: 0x10162f,
        mid: 0x26428f,
        accent: 0x38e8ff,
    },
    Seed {
        title: "Paper Kites",
        studio: "Open Kettle",
        genre: "Platformer",
        blurb: "Fold, glide and unfold across a world made of letters nobody sent.",
        year: 2025,
        rating: 4.7,
        progress: 1.0,
        hours: 23,
        players: 4,
        dark: 0x2d1a14,
        mid: 0xc4603a,
        accent: 0xffd28a,
    },
    Seed {
        title: "Hollow Signal",
        studio: "Ninefold",
        genre: "Mystery",
        blurb: "A lighthouse keeps answering a radio that was switched off years ago.",
        year: 2024,
        rating: 4.4,
        progress: 0.48,
        hours: 9,
        players: 1,
        dark: 0x0d1418,
        mid: 0x35505c,
        accent: 0xf2b84b,
    },
    Seed {
        title: "Starlane Courier",
        studio: "Northlight Works",
        genre: "Simulation",
        blurb: "Deliver small parcels across large distances. Mind the solar weather.",
        year: 2026,
        rating: 4.2,
        progress: 0.07,
        hours: 3,
        players: 1,
        dark: 0x070b1f,
        mid: 0x2b2f7a,
        accent: 0x9db4ff,
    },
    Seed {
        title: "Ember and Ash",
        studio: "Halcyon Forge",
        genre: "Role-playing",
        blurb: "Two rival smiths share one forge, one city and one prophecy.",
        year: 2022,
        rating: 4.9,
        progress: 0.77,
        hours: 96,
        players: 1,
        dark: 0x230b08,
        mid: 0xa3341c,
        accent: 0xffb347,
    },
    Seed {
        title: "Quiet Machines",
        studio: "Ninefold",
        genre: "Strategy",
        blurb: "Program a valley of patient robots to farm, mend and remember.",
        year: 2025,
        rating: 4.5,
        progress: 0.52,
        hours: 37,
        players: 1,
        dark: 0x141a1c,
        mid: 0x4d6b6f,
        accent: 0xb6f0c4,
    },
    Seed {
        title: "Saltwind",
        studio: "Tin Sparrow",
        genre: "Sailing",
        blurb: "No map, no engine: read the water and the birds.",
        year: 2023,
        rating: 4.0,
        progress: 0.28,
        hours: 14,
        players: 2,
        dark: 0x0a1d33,
        mid: 0x2a6fb0,
        accent: 0xf4f1e6,
    },
    Seed {
        title: "Polar Bloom",
        studio: "Studio Marrow",
        genre: "Survival",
        blurb: "Keep one flower alive through a winter that lasts the whole game.",
        year: 2026,
        rating: 4.6,
        progress: 0.0,
        hours: 0,
        players: 1,
        dark: 0x0f1b2b,
        mid: 0x5d89b8,
        accent: 0xff8fb3,
    },
    Seed {
        title: "Midnight Relay",
        studio: "Open Kettle",
        genre: "Rhythm",
        blurb: "Pass the beat between four runners without ever dropping it.",
        year: 2024,
        rating: 4.3,
        progress: 0.66,
        hours: 21,
        players: 4,
        dark: 0x1a0b2b,
        mid: 0x7a2bbf,
        accent: 0x4dffcf,
    },
    Seed {
        title: "Cinder Peak",
        studio: "Halcyon Forge",
        genre: "Climbing",
        blurb: "A mountain that is also a volcano that is also, somehow, a clock.",
        year: 2025,
        rating: 4.4,
        progress: 0.41,
        hours: 16,
        players: 1,
        dark: 0x1e1210,
        mid: 0x7a4334,
        accent: 0xff7043,
    },
    Seed {
        title: "Velvet Circuit",
        studio: "Northlight Works",
        genre: "Racing",
        blurb: "Midnight time trials on roads that hum when you get the line right.",
        year: 2022,
        rating: 3.9,
        progress: 0.83,
        hours: 29,
        players: 2,
        dark: 0x180818,
        mid: 0x8c1f5b,
        accent: 0xffc857,
    },
    Seed {
        title: "Moth and Lantern",
        studio: "Tin Sparrow",
        genre: "Adventure",
        blurb: "You are the moth. The lantern has opinions.",
        year: 2026,
        rating: 4.7,
        progress: 0.22,
        hours: 5,
        players: 2,
        dark: 0x16130b,
        mid: 0x6b5a1e,
        accent: 0xffe9a3,
    },
    Seed {
        title: "Orbit Garden",
        studio: "Ninefold",
        genre: "Builder",
        blurb: "Terrace a tiny moon, then set it spinning just fast enough for rain.",
        year: 2024,
        rating: 4.5,
        progress: 0.58,
        hours: 44,
        players: 1,
        dark: 0x08141a,
        mid: 0x1f6b5c,
        accent: 0xc8ff7a,
    },
    Seed {
        title: "Low Tide Radio",
        studio: "Open Kettle",
        genre: "Narrative",
        blurb: "A late-night call-in show for a town that only exists at low tide.",
        year: 2023,
        rating: 4.8,
        progress: 1.0,
        hours: 8,
        players: 1,
        dark: 0x101727,
        mid: 0x3a4f8a,
        accent: 0xff9f6e,
    },
    Seed {
        title: "Brasswork",
        studio: "Halcyon Forge",
        genre: "Puzzle",
        blurb: "Every door is a mechanism and every mechanism is a little bit alive.",
        year: 2025,
        rating: 4.2,
        progress: 0.31,
        hours: 11,
        players: 1,
        dark: 0x1c150a,
        mid: 0x9a742a,
        accent: 0xfde7a8,
    },
    Seed {
        title: "Farlight",
        studio: "Studio Marrow",
        genre: "Role-playing",
        blurb: "Carry the last lit candle across a continent that forgot fire.",
        year: 2026,
        rating: 4.6,
        progress: 0.12,
        hours: 7,
        players: 1,
        dark: 0x0e0f24,
        mid: 0x42358f,
        accent: 0xffd166,
    },
    Seed {
        title: "Kiln",
        studio: "Tin Sparrow",
        genre: "Crafting",
        blurb: "Throw, glaze and fire pottery for customers with very specific dreams.",
        year: 2024,
        rating: 4.1,
        progress: 0.7,
        hours: 33,
        players: 1,
        dark: 0x241511,
        mid: 0xb5553c,
        accent: 0xf7e3d0,
    },
    Seed {
        title: "Thousand Steps",
        studio: "Ninefold",
        genre: "Roguelike",
        blurb: "One staircase, rebuilt every climb. Bring comfortable shoes.",
        year: 2023,
        rating: 4.4,
        progress: 0.45,
        hours: 52,
        players: 1,
        dark: 0x12121a,
        mid: 0x55557a,
        accent: 0xe35d6a,
    },
    Seed {
        title: "Blue Hour",
        studio: "Northlight Works",
        genre: "Photography",
        blurb: "You have twenty minutes of perfect light. Spend them well.",
        year: 2025,
        rating: 4.7,
        progress: 0.93,
        hours: 15,
        players: 1,
        dark: 0x0b1430,
        mid: 0x2f55b5,
        accent: 0xffb3c7,
    },
    Seed {
        title: "Signal Fires",
        studio: "Studio Marrow",
        genre: "Tactics",
        blurb: "Hold the ridge line by lighting the right beacon at the right moment.",
        year: 2022,
        rating: 4.0,
        progress: 0.37,
        hours: 26,
        players: 2,
        dark: 0x1a100a,
        mid: 0x8a4a1f,
        accent: 0xffe08a,
    },
    Seed {
        title: "Understory",
        studio: "Open Kettle",
        genre: "Exploration",
        blurb: "Shrink to the size of a seed and learn the forest floor by name.",
        year: 2026,
        rating: 4.5,
        progress: 0.05,
        hours: 2,
        players: 1,
        dark: 0x0b1a10,
        mid: 0x2f7a45,
        accent: 0xd6ff9a,
    },
];

const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);

static MODES: [BackdropMode; 8] = [
    BackdropMode::Aurora,
    BackdropMode::Waves,
    BackdropMode::Bokeh,
    BackdropMode::Grid,
    BackdropMode::Vista,
    BackdropMode::Stars,
    BackdropMode::Dots,
    BackdropMode::Aurora,
];

/// A few shapes over the backdrop give each cover its own emblem.
fn draw_motif(list: &DrawList, index: usize, item: &Item) {
    let accent = item.accent;
    match index % 6 {
        // ringed planet
        0 => {
            list.glow(
                Rect::new(156.0, 96.0, 200.0, 200.0),
                100.0,
                60.0,
                accent.with_alpha(0.35),
            );
            list.circle(256.0, 196.0, 92.0, accent);
            list.arc(
                256.0,
                196.0,
                150.0,
                6.0,
                1.9,
                2.5,
                WHITE.with_alpha(0.75),
                true,
            );
            list.arc(
                256.0,
                196.0,
                176.0,
                3.0,
                2.1,
                2.1,
                WHITE.with_alpha(0.4),
                true,
            );
        }
        // stacked tilted cards
        1 => {
            let card = Rect::new(146.0, 76.0, 220.0, 220.0);
            list.rotated_rect(card, 36.0, 0.36, accent.with_alpha(0.25));
            list.rotated_rect(card, 36.0, 0.18, accent.with_alpha(0.5));
            list.rotated_rect(card, 36.0, 0.0, accent);
            list.circle(256.0, 186.0, 44.0, item.dark.with_alpha(0.85));
        }
        // rays
        2 => {
            for i in 0..7 {
                let x = 80.0 + i as f32 * 58.0;
                let color = if i % 2 == 0 { accent } else { WHITE };
                list.line(
                    x,
                    300.0 - (i % 3) as f32 * 40.0,
                    x + 90.0,
                    70.0,
                    10.0 + (i % 2) as f32 * 8.0,
                    color.with_alpha(0.75),
                );
            }
        }
        // sun on a horizon
        3 => {
            list.glow(
                Rect::new(146.0, 76.0, 220.0, 220.0),
                110.0,
                70.0,
                accent.with_alpha(0.4),
            );
            list.arc(256.0, 250.0, 120.0, 120.0, -FRAC_PI_2, PI, accent, false);
            list.line(60.0, 252.0, 452.0, 252.0, 6.0, WHITE.with_alpha(0.9));
            list.line(110.0, 280.0, 402.0, 280.0, 4.0, WHITE.with_alpha(0.5));
            list.line(160.0, 304.0, 352.0, 304.0, 3.0, WHITE.with_alpha(0.3));
        }
        // dot lattice
        4 => {
            for row in 0..5 {
                for column in 0..7 {
                    let radius = 6.0 + ((row * 3 + column * 5) % 7) as f32 * 2.6;
                    let color = if (row + column) % 3 == 0 {
                        WHITE
                    } else {
                        accent
                    };
                    list.circle(
                        88.0 + column as f32 * 56.0,
                        84.0 + row as f32 * 52.0,
                        radius,
                        color.with_alpha(0.85),
                    );
                }
            }
        }
        // sonar arcs
        _ => {
            for i in 0..5 {
                let i = i as f32;
                list.arc(
                    256.0,
                    300.0,
                    70.0 + i * 44.0,
                    10.0,
                    -1.0,
                    2.0,
                    accent.with_alpha(1.0 - i * 0.17),
                    true,
                );
            }
            list.circle(256.0, 300.0, 18.0, WHITE);
        }
    }
}
