// SPDX-License-Identifier: GPL-3.0-or-later
//! The first screen: samples, designs or themes, and the settings.
use super::{Act, Desk, Page, Place, list::Catalog};
use crate::{title::Title, ui::Drawing};
use alloc::{string::String, vec::Vec};
use core::array;
use kit::{
    audio::cues::Cue,
    core::{
        input::{Action, Direction, InputFrame},
        tween::{Spring, smoothstep},
    },
    gfx::{
        backdrop_spec::{BackdropMode, BackdropSpec},
        draw_list::{CANVAS_UV, Color, DrawList, Rect},
        font::Align,
    },
    ui::{
        components::{
            card::{CardItem, CardLook, CardState, card_height, draw_card},
            component::ComponentStyle,
        },
        feedback::Feedback,
        glyphs::Button,
        theme::themes,
        widgets::{ButtonKind, Look},
    },
};

pub const SAMPLES: usize = 0;
const DESIGNS: usize = 1;
pub const THEMES: usize = 2;
pub const SETTINGS: usize = 3;
const QUIT: usize = 4;
const CARDS: usize = 3;

/// Size of the cards' pictures.
pub const ART: [u32; 2] = [800, 500];

/// The cards' pictures: a backdrop and a few shapes each.
pub fn art() -> [Drawing; CARDS] {
    let rgb = |hex| Color::rgb(hex, 1.0);
    // Samples: a warm floor under its sun.
    let floor = BackdropSpec {
        mode: BackdropMode::Grid,
        colors: [0x0e_0707, 0x3a_1610, 0xff_7a45, 0xff_c857].map(rgb),
        time: 3.0,
        ..BackdropSpec::DEFAULT
    };

    // Designs: a fan of cards on light paper.
    let paper = [0xf4_efe4, 0xe3_dccb, 0xff_ffff, 0].map(rgb);
    let sheet = BackdropSpec {
        mode: BackdropMode::Paper,
        colors: paper,
        ..BackdropSpec::DEFAULT
    };
    let fan = DrawList::default();
    for (at, hex) in [0xff_b3c7, 0xff_d166, 0x7c_f0c8, 0x8f_b8ff, 0xff_ffff]
        .into_iter()
        .enumerate()
    {
        let place = at as f32;
        let card = Rect::new(210.0 + 40.0 * place, 120.0, 220.0, 260.0);
        fan.shadow(card, 26.0, 30.0, Color::rgb(0, 0.35));
        let (round, seen) = match at {
            4 => (26.0, 1.0),
            _ => (8.0 + 4.0 * place, 0.9),
        };
        let angle = -0.42 + 0.21 * place;
        fan.rotated_rect(card, round, angle, Color::rgb(hex, seen));
    }
    let ink = Color::rgb(0x2b_2b33, 1.0);
    fan.rounded_rect(Rect::new(420.0, 170.0, 120.0, 18.0), 9.0, ink);
    let faint = ink.with_alpha(0.45);
    fan.rounded_rect(Rect::new(420.0, 204.0, 150.0, 12.0), 6.0, faint);
    let pink = Color::rgb(0xff_5d8f, 1.0);
    fan.arc(470.0, 300.0, 42.0, 10.0, 0.0, 4.4, pink, true);

    // Themes: a piece of each one.
    let dusk = BackdropSpec {
        mode: BackdropMode::Gradient,
        colors: [0x1a_1b22, 0x0b_0b0e, 0, 0].map(rgb),
        ..BackdropSpec::DEFAULT
    };
    let pieces = DrawList::default();
    for (at, theme) in themes().iter().enumerate() {
        let (x, y) = (
            70.0 + 112.0 * (at % 6) as f32,
            40.0 + 86.0 * (at / 6) as f32,
        );
        let piece = Rect::new(x, y, 100.0, 74.0);
        pieces.rounded_rect(piece.inset(-3.0), 15.0, theme.page);
        let edge = match theme.outline.a > 0.0 {
            true => theme.outline,
            false => theme.surface_high,
        };
        pieces.bordered_rect(piece, 12.0, theme.surface, 2.0, edge);
        let mark = Rect::new(x + 14.0, y + 42.0, 52.0, 16.0);
        pieces.rounded_rect(mark, 8.0, theme.primary);
        let line = Rect::new(x + 14.0, y + 18.0, 70.0, 8.0);
        pieces.rounded_rect(line, 4.0, theme.text.with_alpha(0.8));
    }
    [(floor, DrawList::default()), (sheet, fan), (dusk, pieces)]
        .map(|(backdrop, list)| Drawing { backdrop, list })
}

pub struct Start {
    at: usize,
    /// Where up goes back to from the buttons.
    card: usize,
    shown: [Spring; QUIT + 1],
    time: f32,
    /// Place of the sample with the designs.
    designs: Option<usize>,
    about: String,
}

impl Start {
    pub fn new(at: usize, catalog: &Catalog) -> Self {
        let shown = array::from_fn(|own| {
            let mut spring = Spring::default();
            spring.snap(if own == at { 1.0 } else { 0.0 });
            spring
        });
        Self {
            at,
            card: if at < CARDS { at } else { SAMPLES },
            shown,
            time: 0.0,
            designs: catalog.designs,
            about: catalog.about.clone(),
        }
    }

    /// The choice in this direction.
    fn next(&self, way: Direction) -> Option<usize> {
        match (way, self.at) {
            (Direction::Left, DESIGNS | THEMES | QUIT) => Some(self.at - 1),
            (Direction::Right, SAMPLES | DESIGNS | SETTINGS) => Some(self.at + 1),
            (Direction::Down, 0..CARDS) => Some(SETTINGS),
            (Direction::Up, SETTINGS | QUIT) => Some(self.card),
            _ => None,
        }
    }
}

impl Page for Start {
    fn step(
        &mut self,
        input: &InputFrame,
        seconds: f32,
        feedback: &mut Feedback,
        title: &mut Title,
    ) -> Act {
        self.time += seconds;
        if input.nav != Direction::None {
            if let Some(next) = self.next(input.nav) {
                self.at = next;
                let side = match next < CARDS {
                    true => 0.35 * (next as f32 - 1.0),
                    false => 0.0,
                };
                feedback.play(Cue::Focus, 1.0, side, 1.0);
                if next < CARDS {
                    self.card = next;
                }
            } else if !input.nav_repeat {
                feedback.play(Cue::Error, 1.0, 0.0, 0.5);
            }
        }
        for (own, spring) in self.shown.iter_mut().enumerate() {
            spring.target = if own == self.at { 1.0 } else { 0.0 };
            spring.update(seconds, title.theme().omega);
        }
        if !input.is_pressed(Action::Confirm) {
            return Act::Stay;
        }
        feedback.play(Cue::Select, 1.0, 0.0, 1.0);
        match (self.at, self.designs) {
            (SAMPLES, _) => Act::Go(Place::Samples(super::Group::Graphics)),
            (DESIGNS, Some(at)) => Act::Open(at),
            (THEMES, _) => Act::Go(Place::Themes),
            (SETTINGS, _) => Act::Go(Place::Settings),
            (QUIT, _) => Act::Quit,
            _ => Act::Stay,
        }
    }

    fn place(&self) -> Option<Place> {
        Some(Place::Start(self.at))
    }

    fn draw(&self, desk: &Desk<'_>, title: &Title) {
        let (list, theme, paint) = (desk.list, desk.theme, desk.painter());
        // The words come first, and then one card after the other.
        let arrive =
            |delay: f32, length: f32| smoothstep(((self.time - delay) / length).clamp(0.0, 1.0));
        let shown = arrive(0.0, 0.5);
        list.push_opacity(shown);
        list.push_transform(1.0, 0.0, 0.0, 0.0, (1.0 - shown) * 24.0);
        let soft = paint.page_text_muted();
        let home = "PLAYSTATION 5 HOMEBREW";
        paint.label(home, 160.0, 150.0, 22.0, soft, Align::Left);
        let ink = paint.page_text();
        let name = "Vulkan Rust Samples";
        paint.heading_color(name, 156.0, 252.0, 96.0, ink, Align::Left);
        paint.body(&self.about, 160.0, 308.0, 26.0, soft, Align::Left);
        list.pop_transform();
        list.pop_opacity();

        let look = CardLook {
            art_aspect: 1.6,
            title_size: 40.0,
            subtitle_size: 22.0,
            text_gap: 18.0,
            glow: true,
            ..CardLook::DEFAULT
        };
        let style = ComponentStyle {
            theme: *title.theme(),
            ..ComponentStyle::default()
        };
        let words = [
            ("Samples", "Vulkan techniques, tests and ray tracing"),
            ("Designs", "Twenty-one complete interface designs"),
            ("Themes", "The title's look, from thirty"),
        ];
        let accents = [
            Color::rgb(0xff_8a50, 1.0),
            Color::rgb(0xff_d166, 1.0),
            theme.accent,
        ];
        let wide = 500.0;
        let high = card_height(&look, wide);
        for (at, ((name, about), accent)) in words.into_iter().zip(accents).enumerate() {
            let item = CardItem {
                title: name.into(),
                subtitle: about.into(),
                texture: at as u32 + 1,
                uv: CANVAS_UV,
                image_aspect: 1.6,
                accent,
                ..CardItem::default()
            };
            let state = CardState {
                focus: self.shown[at].value,
                ..CardState::DEFAULT
            };
            let place = at as f32;
            let card = Rect::new(160.0 + (wide + 50.0) * place, 400.0, wide, high);
            let shown = arrive(0.25 + 0.12 * place, 0.55);
            list.push_opacity(shown);
            list.push_transform(1.0, 0.0, 0.0, 0.0, (1.0 - shown) * 120.0);
            draw_card(&desk.canvas(), &style, &look, card, &item, state, &None);
            list.pop_transform();
            list.pop_opacity();
        }

        list.push_opacity(arrive(0.75, 0.4));
        for (x, at, label) in [(745.0, SETTINGS, "Settings"), (975.0, QUIT, "Quit")] {
            let look = Look {
                focus: self.shown[at].value,
                ..Look::DEFAULT
            };
            let place = Rect::new(x, 940.0, 200.0, 60.0);
            paint.button(place, label, ButtonKind::Secondary, look);
        }
        let hints = Vec::from([
            (Button::Dpad, "Move"),
            (Button::Cross, "Choose"),
            (Button::Options, "Leave"),
        ]);
        desk.hints(&hints, 960.0, true, [1040.0, 36.0], soft);
        list.pop_opacity();
    }
}
