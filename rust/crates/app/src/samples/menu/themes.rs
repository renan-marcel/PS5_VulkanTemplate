// SPDX-License-Identifier: GPL-3.0-or-later
//! The title's look, from the kit's themes. The screen wears the one with the focus.
use super::{Act, Desk, Page, Place, start};
use crate::title::Title;
use alloc::{format, string::String};
use kit::{
    audio::cues::Cue,
    core::input::InputFrame,
    gfx::{draw_list::Rect, font::Align},
    ui::{
        components::{
            component::Event,
            list::{ListItem, ListView},
        },
        feedback::Feedback,
        glyphs::Button,
        theme::{Theme, themes},
        widgets::{ButtonKind, Look},
    },
};

pub struct Themes {
    view: ListView,
    /// Seconds left of the note about the new theme.
    note: f32,
}

impl Themes {
    pub fn new(title: &Title) -> Self {
        let mut view = ListView::default();
        let style = &mut view.style;
        style.base.theme = *title.theme();
        style.panel = true;
        style.row_height = 76.0;
        style.title_size = 26.0;
        style.subtitle_size = 18.0;
        let rows = themes().iter().map(|theme| ListItem {
            title: theme.name.into(),
            subtitle: theme.family.into(),
            ..ListItem::default()
        });
        view.set_items(rows.collect());
        view.set_bounds(Rect::new(120.0, 230.0, 620.0, 760.0));
        view.set_focus(title.theme as i32, true);
        view.enter();
        let mut page = Self { view, note: 0.0 };
        page.mark(title);
        page
    }

    fn at(&self) -> usize {
        self.view.focus() as usize
    }

    /// Say which one is in use.
    fn mark(&mut self, title: &Title) {
        for at in 0..themes().len() {
            let used = at == title.theme;
            self.view.item(at as i32).badge = if used { "IN USE" } else { "" }.into();
        }
    }
}

impl Page for Themes {
    fn step(
        &mut self,
        input: &InputFrame,
        seconds: f32,
        feedback: &mut Feedback,
        title: &mut Title,
    ) -> Act {
        self.note = (self.note - seconds).max(0.0);
        match self.view.handle(input, feedback) {
            Event::Activated => {
                title.theme = self.at();
                self.mark(title);
                self.note = 2.5;
                feedback.play(Cue::Saved, 1.0, 0.0, 1.0);
            }
            Event::Cancelled => return Act::Go(Place::Start(start::THEMES)),
            _ => {}
        }
        self.view.style.base.theme = themes()[self.at()];
        self.view.update(seconds);
        Act::Stay
    }

    fn theme(&self, _: &Title) -> &'static Theme {
        &themes()[self.at()]
    }

    fn draw(&self, desk: &Desk<'_>, _: &Title) {
        let (theme, paint) = (desk.theme, desk.painter());
        let (ink, soft) = (paint.page_text(), paint.page_text_muted());
        paint.heading_color("Themes", 120.0, 150.0, 64.0, ink, Align::Left);
        let about = "The title's look: the start, the list of samples and their windows";
        paint.body(about, 122.0, 196.0, 22.0, soft, Align::Left);
        let count: String = format!("{:02} / {:02}", self.at() + 1, themes().len());
        paint.label(&count, 1800.0, 150.0, 24.0, soft, Align::Right);
        self.view.draw(&desk.canvas());

        // The kit's widgets in this theme.
        let panel = Rect::new(820.0, 230.0, 980.0, 640.0);
        paint.panel(panel);
        let (x, y, right) = (panel.x + 48.0, panel.y, panel.x + panel.w - 48.0);
        let still = Look::DEFAULT;
        paint.heading(theme.name, x, y + 84.0, 48.0, Align::Left);
        let muted = theme.text_muted;
        paint.body(theme.summary, x, y + 128.0, 22.0, muted, Align::Left);
        let tabs = Rect::new(x, y + 170.0, 520.0, 56.0);
        paint.tabs(tabs, &["Scene", "Lights", "Camera"], 0.0, still);
        let ink = theme.text;
        paint.label("Shadows", x, y + 290.0, 24.0, ink, Align::Left);
        let place = Rect::new(right - 92.0, y + 262.0, 92.0, 44.0);
        paint.toggle(place, 1.0, still);
        paint.label("Exposure", x, y + 370.0, 24.0, ink, Align::Left);
        let place = Rect::new(x + 220.0, y + 346.0, right - x - 220.0, 44.0);
        paint.slider(place, 0.62, still);
        paint.checkbox(Rect::new(x, y + 420.0, 40.0, 40.0), 1.0, still);
        paint.body("Bloom", x + 60.0, y + 450.0, 24.0, ink, Align::Left);
        paint.radio(Rect::new(x + 260.0, y + 420.0, 40.0, 40.0), 1.0, still);
        paint.body("MSAA 4x", x + 320.0, y + 450.0, 24.0, ink, Align::Left);
        let place = Rect::new(x + 520.0, y + 418.0, 150.0, 44.0);
        paint.chip(place, "Ray query", 1.0, still);
        let foot = y + panel.h - 112.0;
        let look = Look {
            focus: 1.0,
            ..still
        };
        let place = Rect::new(x, foot, 260.0, 64.0);
        paint.button(place, "Apply", ButtonKind::Primary, look);
        let place = Rect::new(x + 290.0, foot, 220.0, 64.0);
        paint.button(place, "Reset", ButtonKind::Secondary, still);
        if self.note > 0.0 {
            let note = "Now the title's theme";
            paint.label(note, right, foot + 42.0, 24.0, theme.success, Align::Right);
        }
        let hints = [
            (Button::Dpad, "Move"),
            (Button::Cross, "Use this theme"),
            (Button::Circle, "Back"),
        ];
        desk.hints(&hints, 120.0, false, [1040.0, 36.0], soft);
    }
}
