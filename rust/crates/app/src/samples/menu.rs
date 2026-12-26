// SPDX-License-Identifier: GPL-3.0-or-later
//! The title's own screens: the start, the list of samples, the themes and the
//! settings, in the theme that the user chose.
mod choices;
mod list;
mod start;
mod themes;

use super::{Entry, Group};
use crate::{
    Context, Platform, Result, Sample,
    input::{Input, button},
    title::Title,
    ui::{GLASS, Kit, Layer},
};
use alloc::{boxed::Box, rc::Rc};
use core::cell::Cell;
use kit::{
    core::input::InputFrame,
    gfx::{
        backdrop_spec::BackdropSpec,
        draw_list::{Color, DrawList},
    },
    ui::{
        components::component::Canvas,
        feedback::Feedback,
        fonts::Fonts,
        glyphs::{Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, measure_hints},
        theme::Theme,
        widgets::Painter,
    },
};
use ps5_vulkan::Recording;

pub const ENTRY: Entry = Entry {
    name: "menu",
    group: Group::Graphics,
    title: "Menu",
    about: "The start, the list of samples, the themes and the settings",
    needs: |_| true,
    whole_pad: true,
    // The start has arrived.
    frames: 90,
    controls: "the directions choose, Cross opens, Circle goes back, L1 and R1 change the \
               page of the list, Options goes back and leaves from the start",
    create,
};

/// The other screens, for pictures: the pages of the list, the themes and the
/// settings.
pub const VARIANTS: &[&str] = &["samples", "tests", "rays", "themes", "settings"];

/// A screen of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// With the choice that has the focus.
    Start(usize),
    Samples(Group),
    Themes,
    Settings,
}

impl Default for Place {
    fn default() -> Self {
        Self::Start(start::SAMPLES)
    }
}

/// What the user did on a screen.
enum Act {
    Stay,
    Go(Place),
    /// Open the sample at this place of the whole list.
    Open(usize),
    Quit,
}

/// What a screen draws with.
struct Desk<'a> {
    list: &'a DrawList,
    fonts: &'a Fonts,
    theme: &'static Theme,
    /// Seconds since the screen opened.
    time: f32,
}

impl<'a> Desk<'a> {
    fn painter(&self) -> Painter<'a> {
        Painter::new(self.list, self.fonts, self.theme, GLASS)
    }

    fn canvas(&self) -> Canvas<'a> {
        Canvas {
            list: self.list,
            fonts: self.fonts,
            glass: GLASS,
            time: self.time,
        }
    }

    /// Say what the buttons do, from `x` or around it.
    fn hints(
        &self,
        hints: &[(Button, &'static str)],
        x: f32,
        middle: bool,
        [cy, size]: [f32; 2],
        ink: Color,
    ) {
        let row = hints.iter().map(|&(button, label)| Hint {
            button,
            label,
            ..Hint::DEFAULT
        });
        let row: alloc::vec::Vec<_> = row.collect();
        let layout = HintLayout {
            size,
            text_size: size * 0.65,
            cy,
            item_gap: 36.0,
            font: None,
        };
        let wide = measure_hints(self.fonts, &row, row.len() as i32, layout);
        let mut x = if middle { x - wide * 0.5 } else { x };
        let style = match self.theme.dark {
            true => GlyphStyle::dark(),
            false => GlyphStyle::light(),
        };
        let paint = self.painter();
        for hint in row {
            draw_button(self.list, self.fonts, &style, hint.button, x, cy, size);
            x += button_width(hint.button, size) + 12.0;
            let (label, size) = (hint.label, layout.text_size);
            let align = kit::gfx::font::Align::Left;
            paint.body(label, x, cy + size * 0.36, size, ink, align);
            x += self.fonts.regular.measure(label, size, 0.0) + layout.item_gap;
        }
    }
}

/// One of the screens.
trait Page {
    fn step(
        &mut self,
        input: &InputFrame,
        seconds: f32,
        feedback: &mut Feedback,
        title: &mut Title,
    ) -> Act;

    /// The theme that it wears.
    fn theme(&self, title: &Title) -> &'static Theme {
        title.theme()
    }

    /// Where the menu opens again after a sample, if the screen knows it better.
    fn place(&self) -> Option<Place> {
        None
    }

    fn draw(&self, desk: &Desk<'_>, title: &Title);
}

struct Menu {
    kit: Kit,
    page: Box<dyn Page>,
    title: Rc<Cell<Title>>,
    place: Rc<Cell<Place>>,
    catalog: list::Catalog,
    feedback: Feedback,
    scene: DrawList,
    backdrop: BackdropSpec,
    time: f32,
    opened: Option<usize>,
    /// The title's settings changed, and are not in the file yet.
    changed: bool,
    left: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let mut kit = Kit::plain(context, start::ART, &start::art())?;
    kit.open_settings(context);
    let place = match context.variant.get() {
        "samples" => Place::Samples(Group::Graphics),
        "tests" => Place::Samples(Group::Tests),
        "rays" => Place::Samples(Group::Rays),
        "themes" => Place::Themes,
        "settings" => Place::Settings,
        _ => context.place.get(),
    };
    context.place.set(place);
    let catalog = list::Catalog::new(context);
    let title = context.title.clone();
    let page = open(place, &catalog, &title.get());
    Ok(Box::new(Menu {
        kit,
        page,
        title,
        place: context.place.clone(),
        catalog,
        feedback: Feedback::default(),
        scene: DrawList::default(),
        backdrop: BackdropSpec::DEFAULT,
        time: 0.0,
        opened: None,
        changed: false,
        left: false,
    }))
}

fn open(place: Place, catalog: &list::Catalog, title: &Title) -> Box<dyn Page> {
    match place {
        Place::Start(card) => Box::new(start::Start::new(card, catalog)),
        Place::Samples(group) => Box::new(list::List::new(group, catalog, title)),
        Place::Themes => Box::new(themes::Themes::new(title)),
        Place::Settings => Box::new(choices::Choices::new(title)),
    }
}

impl Menu {
    fn go(&mut self, place: Place) {
        self.place.set(place);
        self.page = open(place, &self.catalog, &self.title.get());
        self.time = 0.0;
    }
}

/// Where Options and Circle go back to.
fn before(place: Place) -> Option<Place> {
    match place {
        Place::Start(_) => None,
        Place::Samples(_) => Some(Place::Start(start::SAMPLES)),
        Place::Themes => Some(Place::Start(start::THEMES)),
        Place::Settings => Some(Place::Start(start::SETTINGS)),
    }
}

impl Sample for Menu {
    fn step(&mut self, input: &Input, seconds: f32) {
        let options = input.pressed(button::OPTIONS);
        let (input, seconds) = self.kit.step(input, seconds);
        self.feedback.clear();
        self.time += seconds;
        let mut title = self.title.get();
        let act = self
            .page
            .step(&input, seconds, &mut self.feedback, &mut title);
        if let Some(place) = self.page.place() {
            self.place.set(place);
        }
        self.changed |= title != self.title.get();
        self.title.set(title);
        match (act, options) {
            (Act::Open(at), _) => self.opened = Some(at),
            (Act::Quit, _) => self.left = true,
            (Act::Go(place), _) => self.go(place),
            (Act::Stay, true) => match before(self.place.get()) {
                Some(place) => self.go(place),
                None => self.left = true,
            },
            (Act::Stay, false) => {}
        }
    }

    fn act(&mut self, platform: &dyn Platform) {
        let title = self.title.get();
        if core::mem::take(&mut self.changed) {
            title.save(platform);
        }
        let design = (self.page.theme(&title).sounds, None);
        let leaving = self.left || self.opened.is_some();
        self.kit.act(platform, &self.feedback, design, leaving);
    }

    fn opened(&self) -> Option<usize> {
        self.opened
    }

    fn left(&self) -> bool {
        self.left
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let title = self.title.get();
        let theme = self.page.theme(&title);
        self.scene.clear();
        let desk = Desk {
            list: &self.scene,
            fonts: &self.kit.context.fonts,
            theme,
            time: self.time,
        };
        self.page.draw(&desk, &title);
        self.backdrop = BackdropSpec {
            time: self.time,
            ..theme.backdrop
        };
        let layers = [
            Layer::Backdrop(&self.backdrop, 1.0),
            Layer::Glass,
            Layer::List(&self.scene),
        ];
        unsafe { self.kit.paint.prepare(frame, slot, &layers) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.kit.paint.draw(frame, slot) };
        Ok(())
    }
}
