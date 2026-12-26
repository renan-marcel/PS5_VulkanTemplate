// SPDX-License-Identifier: GPL-3.0-or-later
//! What is over the samples: the frames in a second, and the window.
use super::{Act, Desk, Page, Place, start};
use crate::title::Title;
use kit::{
    audio::cues::Cue,
    core::input::{Direction, InputFrame},
    gfx::{draw_list::Rect, font::Align},
    ui::{
        components::{
            component::Event,
            list::{ListItem, ListView},
        },
        feedback::Feedback,
        glyphs::Button,
    },
};

/// The name, what it is, and the choice that it changes.
type Choice = (&'static str, &'static str, fn(&mut Title) -> &mut bool);

const CHOICES: [Choice; 2] = [
    (
        "Show FPS",
        "The frames in a second, in a corner of every screen and sample",
        |title| &mut title.rate,
    ),
    (
        "Settings window",
        "Samples start with their window open. The touchpad shows and hides it",
        |title| &mut title.window,
    ),
];

pub struct Choices {
    view: ListView,
}

impl Choices {
    pub fn new(title: &Title) -> Self {
        let mut view = ListView::default();
        let style = &mut view.style;
        style.base.theme = *title.theme();
        style.panel = true;
        style.row_height = 96.0;
        let rows = CHOICES.iter().map(|&(name, about, _)| ListItem {
            title: name.into(),
            subtitle: about.into(),
            ..ListItem::default()
        });
        view.set_items(rows.collect());
        view.set_bounds(Rect::new(120.0, 250.0, 1180.0, 230.0));
        view.enter();
        let mut page = Self { view };
        page.write(title);
        page
    }

    fn write(&mut self, title: &Title) {
        let mut title = *title;
        for (at, (_, _, own)) in (0..).zip(CHOICES) {
            let value = if *own(&mut title) { "On" } else { "Off" };
            self.view.item(at).value = value.into();
        }
    }
}

impl Page for Choices {
    fn step(
        &mut self,
        input: &InputFrame,
        seconds: f32,
        feedback: &mut Feedback,
        title: &mut Title,
    ) -> Act {
        let event = self.view.handle(input, feedback);
        let side = matches!(input.nav, Direction::Left | Direction::Right) && !input.nav_repeat;
        if event == Event::Cancelled {
            return Act::Go(Place::Start(start::SETTINGS));
        }
        if event == Event::Activated || side {
            let (_, _, own) = CHOICES[self.view.focus() as usize];
            let value = own(title);
            *value = !*value;
            feedback.play(Cue::Toggle, 1.0, 0.0, 1.0);
            self.write(title);
        }
        self.view.update(seconds);
        Act::Stay
    }

    fn draw(&self, desk: &Desk<'_>, _: &Title) {
        let paint = desk.painter();
        let (ink, soft) = (paint.page_text(), paint.page_text_muted());
        paint.heading_color("Settings", 120.0, 150.0, 64.0, ink, Align::Left);
        let about = "They stay after the title ends. Each sample has its own in its window";
        paint.body(about, 122.0, 196.0, 22.0, soft, Align::Left);
        self.view.draw(&desk.canvas());
        let hints = [
            (Button::Dpad, "Move"),
            (Button::Cross, "Change"),
            (Button::Circle, "Back"),
        ];
        desk.hints(&hints, 120.0, false, [1040.0, 36.0], soft);
    }
}
