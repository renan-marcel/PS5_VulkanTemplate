// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of samples, one page for each group.
use super::{Act, Desk, Page, Place, start};
use crate::{Context, samples, samples::Group, title::Title};
use alloc::{format, rc::Rc, string::String, vec::Vec};
use kit::{
    audio::cues::Cue,
    core::{
        input::{Action, Direction, InputFrame},
        tween::Spring,
    },
    gfx::{draw_list::Rect, font::Align},
    ui::{
        components::{
            component::Event,
            list::{ListItem, ListView},
        },
        feedback::Feedback,
        glyphs::Button,
        widgets::Look,
    },
};
use ps5_vulkan::vk;

/// What the screens know about the samples.
pub struct Catalog {
    shelves: Rc<Vec<Shelf>>,
    /// Place of the sample with the designs.
    pub designs: Option<usize>,
    /// Place of the last sample that ran.
    last: Option<usize>,
    /// The title's subtitle.
    pub about: String,
    device: String,
}

/// The samples of a page.
struct Shelf {
    group: Group,
    /// Their places in the whole list.
    places: Vec<usize>,
    entries: Vec<&'static samples::Entry>,
}

impl Catalog {
    pub fn new(context: &Context<'_>) -> Self {
        let entries = context.choices;
        let pages = samples::pages(entries).into_iter();
        let shelves = pages.map(|(group, places)| Shelf {
            group,
            entries: places.iter().map(|&at| entries[at]).collect(),
            places,
        });
        let gpu = context.device.properties();
        let name = gpu
            .device_name_as_c_str()
            .map(|name| name.to_string_lossy());
        let name = name.map_or_else(|_| "GPU".into(), String::from);
        let version = gpu.api_version;
        let [major, minor, patch] = [
            vk::api_version_major(version),
            vk::api_version_minor(version),
            vk::api_version_patch(version),
        ];
        let vk::Extent2D { width, height } = context.extent;
        Self {
            shelves: Rc::new(shelves.collect()),
            designs: entries.iter().position(|entry| entry.name == "uikit"),
            last: context.last.get(),
            about: format!(
                "Vulkan {major}.{minor} on RADV, at {width} x {height}: samples of the API, \
                 interface designs and thirty themes"
            ),
            device: format!("{name}, Vulkan {major}.{minor}.{patch}, {width}x{height}"),
        }
    }
}

/// Split at the commas that are outside of parentheses.
fn phrases(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    text.split(move |c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ',' && depth == 0
    })
    .map(str::trim)
}

pub struct List {
    shelves: Rc<Vec<Shelf>>,
    device: String,
    shelf: usize,
    /// Where the mark of the pages is.
    mark: Spring,
    view: ListView,
}

impl List {
    pub fn new(group: Group, catalog: &Catalog, title: &Title) -> Self {
        let last = catalog.last;
        let own = |shelf: &Shelf| shelf.group == group;
        let shelves = &catalog.shelves;
        let shelf = shelves.iter().position(own).unwrap_or(0);
        // L1 and R1 may have gone on to a sample of another page.
        let has = |shelf: &Shelf| last.is_some_and(|last| shelf.places.contains(&last));
        let shelf = match shelves.get(shelf).is_some_and(has) {
            true => shelf,
            false => shelves.iter().position(has).unwrap_or(shelf),
        };
        let mut list = Self {
            shelves: shelves.clone(),
            device: catalog.device.clone(),
            shelf,
            mark: Spring::default(),
            view: ListView::default(),
        };
        list.mark.snap(shelf as f32);
        let style = &mut list.view.style;
        style.base.theme = *title.theme();
        style.panel = true;
        style.wrap = true;
        style.row_height = 84.0;
        style.title_size = 26.0;
        style.subtitle_size = 19.0;
        list.view.set_bounds(Rect::new(120.0, 290.0, 1060.0, 700.0));
        list.fill(last);
        list
    }

    fn page(&self) -> Option<&Shelf> {
        self.shelves.get(self.shelf)
    }

    /// Show the page's samples, with the focus on one of them.
    fn fill(&mut self, focus: Option<usize>) {
        let shelves = self.shelves.clone();
        let Some(shelf) = shelves.get(self.shelf) else {
            return;
        };
        let rows = shelf.entries.iter().map(|entry| ListItem {
            title: entry.title.into(),
            subtitle: entry.about.into(),
            ..ListItem::default()
        });
        self.view.set_items(rows.collect());
        let at = focus.and_then(|at| shelf.places.iter().position(|&own| own == at));
        self.view.set_focus(at.unwrap_or(0) as i32, true);
        self.view.enter();
    }
}

impl Page for List {
    fn step(
        &mut self,
        input: &InputFrame,
        seconds: f32,
        feedback: &mut Feedback,
        title: &mut Title,
    ) -> Act {
        let count = self.shelves.len();
        let next = input.is_pressed(Action::PageNext) || input.nav == Direction::Right;
        let previous = input.is_pressed(Action::PagePrev) || input.nav == Direction::Left;
        let mut act = Act::Stay;
        if next != previous && count > 1 {
            let step = if next { 1 } else { count - 1 };
            self.shelf = (self.shelf + step) % count;
            self.fill(None);
            feedback.play(Cue::Tab, 1.0, 0.0, 1.0);
        } else {
            let at = self.view.focus() as usize;
            act = match (self.view.handle(input, feedback), self.page()) {
                (Event::Activated, Some(shelf)) => Act::Open(shelf.places[at]),
                (Event::Cancelled, _) => Act::Go(Place::Start(start::SAMPLES)),
                _ => Act::Stay,
            };
        }
        self.mark.target = self.shelf as f32;
        self.mark.update(seconds, title.theme().omega);
        self.view.update(seconds);
        act
    }

    fn place(&self) -> Option<Place> {
        self.page().map(|shelf| Place::Samples(shelf.group))
    }

    fn draw(&self, desk: &Desk<'_>, _: &Title) {
        let (theme, paint) = (desk.theme, desk.painter());
        let (ink, soft) = (paint.page_text(), paint.page_text_muted());
        paint.heading_color("Samples", 120.0, 150.0, 64.0, ink, Align::Left);
        paint.body(&self.device, 122.0, 196.0, 22.0, soft, Align::Left);
        let names: Vec<_> = self.shelves.iter().map(|s| s.group.title()).collect();
        let tabs = Rect::new(120.0, 224.0, 1060.0, 50.0);
        paint.tabs(tabs, &names, self.mark.value, Look::DEFAULT);
        self.view.draw(&desk.canvas());

        let info = Rect::new(1240.0, 224.0, 560.0, 766.0);
        paint.panel(info);
        let at = self.view.focus() as usize;
        let Some((shelf, entry)) = self.page().and_then(|s| Some((s, s.entries.get(at)?))) else {
            return;
        };
        let (x, room) = (info.x + 36.0, info.w - 72.0);
        let count = format!("{} / {}", at + 1, shelf.entries.len());
        paint.label(&count, 1800.0, 150.0, 24.0, soft, Align::Right);
        // A long name gets smaller letters.
        let size = 40.0_f32.min(40.0 * room / paint.heading_width(entry.title, 40.0).max(1.0));
        paint.heading(entry.title, x, info.y + 78.0, size, Align::Left);
        let font = &desk.fonts.regular.font;
        let mut y = info.y + 126.0;
        for line in font.wrap(entry.about, 24.0, room) {
            paint.body(&line, x, y, 24.0, theme.text_muted, Align::Left);
            y += 32.0;
        }
        y += 24.0;
        paint.label("Controls", x, y, 22.0, theme.accent, Align::Left);
        y += 36.0;
        let mut words: Vec<String> = Vec::new();
        for phrase in phrases(entry.controls) {
            let mut phrase = String::from(phrase);
            if let Some(first) = phrase.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            words.push(phrase);
        }
        if !entry.whole_pad {
            words.push("Up and down choose a setting in the window, the touchpad hides it".into());
            words.push("R3 shows the measurements, L1 and R1 change the sample".into());
        }
        let hints = info.y + info.h - 48.0;
        // As large as the room allows.
        let lines = |size: f32| -> Vec<(String, bool)> {
            let wrapped = words.iter().map(|text| font.wrap(text, size, room));
            wrapped
                .flat_map(|lines| {
                    let last = lines.len().saturating_sub(1);
                    let ends = move |(at, line)| (line, at == last);
                    lines.into_iter().enumerate().map(ends)
                })
                .collect()
        };
        let high = |lines: &[(String, bool)], size: f32| {
            let gaps = lines.iter().filter(|line| line.1).count() as f32;
            lines.len() as f32 * size * 1.3 + gaps * 5.0
        };
        let sizes = [22.0, 20.0, 18.0, 16.0, 14.0];
        let fits = |&size: &f32| y + high(&lines(size), size) < hints - 20.0;
        let size = sizes.into_iter().find(fits).unwrap_or(14.0);
        for (line, ends) in lines(size) {
            paint.body(&line, x, y, size, theme.text, Align::Left);
            y += size * 1.3 + if ends { 5.0 } else { 0.0 };
        }
        let back = match entry.whole_pad {
            true => "Hold: back here",
            false => "Back here, from the sample",
        };
        let below = [(Button::Cross, "Start"), (Button::Options, back)];
        desk.hints(&below, x, false, [hints, 30.0], theme.text_muted);
        let hints = [
            (Button::Dpad, "Move"),
            (Button::Cross, "Start"),
            (Button::Circle, "Back"),
            (Button::L1, "Page before"),
            (Button::R1, "Next page"),
        ];
        desk.hints(&hints, 120.0, false, [1040.0, 36.0], soft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commas_in_parentheses_stay() {
        let found: Vec<_> = phrases("one, two (a, b), three").collect();
        assert_eq!(found, ["one", "two (a, b)", "three"]);
    }
}
