// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of samples.
use super::{Entry, Group};
use crate::{
    Context, Error, Result, Sample,
    draw::{self, Blend, Look, Records},
    gpu::{self, shader},
    input::{Input, button},
    samples,
    text::{Color, Corner, Font, Page},
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::ops::Range;
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "menu",
    group: Group::Graphics,
    title: "Menu",
    about: "The list of samples",
    needs: |_| true,
    whole_pad: false,
    frames: 1,
    controls: "up and down choose, left and right change the page, Cross opens a sample, \
               Options leaves",
    create,
};

/// Places on the page, which is as large as this.
const PAGE: [f32; 2] = [1920.0, 1080.0];
const LEFT: f32 = 110.0;
const RIGHT: f32 = 930.0;
const ROOM: f32 = 860.0;
const TABS: f32 = 164.0;
const TOP: f32 = 226.0;
const ROW: f32 = 40.0;
/// Rows that are shown at once.
const ROWS: usize = 19;

const WHITE: Color = [0.93, 0.95, 1.0];
const SOFT: Color = [0.60, 0.67, 0.80];
const ACCENT: Color = [0.30, 0.68, 1.0];
const CHOSEN: Color = [0.07, 0.20, 0.45];

/// Seconds until a held direction repeats, and between repetitions.
const WAIT: f32 = 0.4;
const REPEAT: f32 = 0.11;

/// The chosen row.
struct Cursor {
    at: usize,
    count: usize,
    /// Where the mark is drawn. It follows the choice.
    shown: f32,
    /// Seconds until the next repetition, while a direction is held.
    wait: Option<f32>,
}

impl Cursor {
    fn step(&mut self, input: &Input, seconds: f32) {
        let on = |buttons| (input.held | input.pressed) & buttons != 0;
        let (up, down) = (
            on(button::UP) || input.left[1] < -0.6,
            on(button::DOWN) || input.left[1] > 0.6,
        );
        if up == down {
            self.wait = None;
        } else {
            let wait = self.wait.map(|wait| wait - seconds);
            // A new press counts even if the last one is still held.
            let again = input.pressed(button::UP | button::DOWN);
            if again || wait.is_none_or(|wait| wait <= 0.0) {
                let step = if down { 1 } else { self.count - 1 };
                self.at = (self.at + step) % self.count;
                self.wait = Some(if wait.is_none() || again {
                    WAIT
                } else {
                    REPEAT
                });
            } else {
                self.wait = wait;
            }
        }
        self.shown += (self.at as f32 - self.shown) * (seconds * 18.0).min(1.0);
    }
}

/// The first shown row, which moves only as far as the choice needs.
fn first_row(first: usize, chosen: usize) -> usize {
    first.clamp((chosen + 1).saturating_sub(ROWS), chosen)
}

/// One page of samples, as ranges of corners.
struct Tab {
    group: Group,
    /// The samples' places in the whole list.
    places: Vec<usize>,
    /// The names of all pages, with this one marked.
    names: Range<u32>,
    /// Where each row starts, and the end of the last one.
    rows: Vec<u32>,
    /// What is beside each row.
    words: Vec<Range<u32>>,
    /// The first shown row.
    first: usize,
    cursor: Cursor,
}

struct Menu {
    corners: Buffer,
    /// The mark and what is always there.
    mark: Range<u32>,
    title: Range<u32>,
    tabs: Vec<Tab>,
    tab: usize,
    set: DescriptorSet,
    layout: PipelineLayout,
    pipeline: Pipeline,
    opened: bool,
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

fn describe(page: &mut Page<'_>, entry: &Entry) {
    let font = page.font;
    let mut y = TOP;
    let mut write = |size: f32, color, text: &str, after: f32| {
        for line in font.wrap(text, size, ROOM) {
            page.write([RIGHT, y], size, color, line);
            y += size * 1.15;
        }
        y += after;
    };
    write(60.0, WHITE, entry.title, 14.0);
    write(38.0, SOFT, entry.about, 44.0);
    write(34.0, ACCENT, "Controls", 8.0);
    for phrase in phrases(entry.controls) {
        let mut phrase = String::from(phrase);
        if let Some(first) = phrase.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        write(34.0, WHITE, &phrase, 4.0);
    }
    if entry.whole_pad {
        return;
    }
    write(34.0, SOFT, "L1 and R1 change the sample", 4.0);
    write(34.0, SOFT, "Options comes back to this menu", 0.0);
}

/// Write a page: the names of all pages, its rows, and the words of each.
fn write_tab(
    page: &mut Page<'_>,
    context: &Context<'_>,
    pages: &[(Group, Vec<usize>)],
    group: Group,
    places: &[usize],
) -> Tab {
    let end = |page: &Page<'_>| page.corners.len() as u32;
    let start = end(page);
    let mut x = LEFT;
    for &(other, _) in pages {
        let color = if other == group { ACCENT } else { SOFT };
        page.write([x, TABS], 32.0, color, other.title());
        x += page.font.width(other.title(), 32.0) + 44.0;
    }
    let names = start..end(page);
    let mut rows = Vec::with_capacity(places.len() + 1);
    let mut y = TOP + 5.0;
    for &at in places {
        rows.push(end(page));
        page.write([LEFT, y], ROW - 10.0, WHITE, context.choices[at].title);
        y += ROW;
    }
    rows.push(end(page));
    let words = (1..).zip(places).map(|(row, &at)| {
        let start = end(page);
        describe(page, context.choices[at]);
        let bottom = TOP + ROWS as f32 * ROW + 10.0;
        let count = format!("{row} of {}", places.len());
        page.write([LEFT, bottom], 28.0, SOFT, &count);
        start..end(page)
    });
    let words = words.collect();
    let last = context.last.get();
    let at = places.iter().position(|&at| at == last).unwrap_or(0);
    Tab {
        group,
        places: places.into(),
        names,
        rows,
        words,
        first: first_row(0, at),
        cursor: Cursor {
            at,
            count: places.len(),
            shown: at as f32,
            wait: None,
        },
    }
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/menu/font.bin";
    let font = context.platform.read(path);
    let font = Font::parse(&font.ok_or_else(|| Error::File(path.into()))?)?;
    let letters = gpu::reduced(context, "assets/menu/font.ktx")?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = DescriptorLayout::new(device, &[Slot::new(0, picture, fragment)])?;
    let set = DescriptorSet::new(&slots, &[Binding::Texture(&letters, &sampler)])?;
    let push = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(16);
    let layout = PipelineLayout::new(device, &[&slots], &[push])?;

    let mut page = Page {
        font: &font,
        corners: Vec::new(),
    };
    page.fill([LEFT - 24.0, TOP], [720.0, ROW], CHOSEN);
    page.fill([LEFT - 24.0, TOP], [6.0, ROW], ACCENT);
    let mark = 0..page.corners.len() as u32;
    page.write([LEFT, 70.0], 76.0, WHITE, "Vulkan Rust Samples");
    page.write(
        [RIGHT, 98.0],
        32.0,
        SOFT,
        "Left and right change the page, Cross opens, Options leaves",
    );
    let title = mark.end..page.corners.len() as u32;
    let pages = samples::pages(context.choices);
    let last = context.last.get();
    // The page of the last choice, or the sample's own if L1 and R1 went on.
    let shows = |group| {
        let page = pages.iter().position(|&(own, _)| own == group)?;
        pages[page].1.contains(&last).then_some(page)
    };
    let own = context.choices.get(last).map(|entry| entry.group);
    let tab = shows(context.group.get()).or_else(|| own.and_then(shows));
    let tabs = (pages.iter())
        .map(|(group, places)| write_tab(&mut page, context, &pages, *group, places))
        .collect();

    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("base/uioverlay.vert.spv")),
            Stage::new(fragment, shader!("base/uioverlay.frag.spv")),
        ],
        records: Some(Records {
            bytes: size_of::<Corner>() as u32,
            per_copy: false,
            fields: &[
                (vk::Format::R32G32_SFLOAT, 0),
                (vk::Format::R32G32_SFLOAT, 8),
                (vk::Format::R32G32B32A32_SFLOAT, 16),
            ],
        }),
        hidden: false,
        hides: false,
        // The page is dark, so light can only be added.
        blend: Blend::Add,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
    Ok(Box::new(Menu {
        corners: gpu::buffer(context, gpu::bytes(&page.corners), usage)?,
        mark,
        title,
        tabs,
        tab: tab.unwrap_or(0),
        set,
        // The shaders read these records, this set and these constants.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        opened: false,
    }))
}

impl Sample for Menu {
    fn step(&mut self, input: &Input, seconds: f32) {
        let next = input.pressed(button::RIGHT | button::R1);
        let previous = input.pressed(button::LEFT | button::L1);
        if next != previous {
            let step = if next { 1 } else { self.tabs.len() - 1 };
            self.tab = (self.tab + step) % self.tabs.len();
        }
        let tab = &mut self.tabs[self.tab];
        tab.cursor.step(input, seconds);
        tab.first = first_row(tab.first, tab.cursor.at);
        self.opened = input.pressed(button::CROSS);
    }

    fn opened(&self) -> Option<(Group, usize)> {
        let tab = &self.tabs[self.tab];
        self.opened.then(|| (tab.group, tab.places[tab.cursor.at]))
    }

    fn background(&self) -> [f32; 4] {
        [0.020, 0.028, 0.060, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, _: usize) -> Result<()> {
        let tab = &self.tabs[self.tab];
        let up = -(tab.first as f32) * ROW;
        let end = tab.places.len().min(tab.first + ROWS);
        // The mark stays on the list while the list jumps under it.
        let mark = (tab.cursor.shown * ROW + up).clamp(0.0, (ROWS - 1) as f32 * ROW);
        let parts = [
            (self.mark.clone(), mark),
            (self.title.clone(), 0.0),
            (tab.names.clone(), 0.0),
            (tab.rows[tab.first]..tab.rows[end], up),
            (tab.words[tab.cursor.at].clone(), 0.0),
        ];
        // Everything matches the layout, and the ranges are inside the buffer.
        unsafe {
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &self.set);
            draw::records(frame, 0, &self.corners);
            let (api, commands) = frame.raw();
            for (range, down) in parts {
                let scale = PAGE.map(|side| 2.0 / side);
                let place = [scale[0], scale[1], -1.0, down * scale[1] - 1.0];
                let (stage, raw) = (vk::ShaderStageFlags::VERTEX, self.layout.raw());
                api.cmd_push_constants(commands, raw, stage, 0, gpu::bytes(&place));
                api.cmd_draw(commands, range.len() as u32, 1, range.start, 0);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor() -> Cursor {
        Cursor {
            at: 0,
            count: 3,
            shown: 0.0,
            wait: None,
        }
    }

    #[test]
    fn presses_and_holds_move_the_choice() {
        let mut cursor = cursor();
        let press = |button| Input {
            pressed: button,
            ..Input::default()
        };
        for (button, at) in [
            (button::DOWN, 1),
            (button::DOWN, 2),
            (button::DOWN, 0),
            (button::UP, 2),
            (button::UP | button::DOWN, 2),
            (0, 2),
        ] {
            cursor.step(&press(button), 0.016);
            assert_eq!(cursor.at, at);
        }
        let hold = Input {
            left: [0.0, -1.0],
            ..Input::default()
        };
        // At once, then after the wait, then more often.
        let mut moves = 0;
        for _ in 0..60 {
            let before = cursor.at;
            cursor.step(&hold, 0.01);
            moves += u32::from(cursor.at != before);
        }
        assert_eq!(moves, 3);
        for _ in 0..60 {
            cursor.step(&Input::default(), 0.016);
        }
        assert!((cursor.shown - cursor.at as f32).abs() < 0.01);
    }

    #[test]
    fn the_list_follows_the_choice() {
        let mut first = 0;
        for (chosen, expected) in [
            (0, 0),
            (18, 0),
            (19, 1),
            (30, 12),
            (12, 12),
            (11, 11),
            (0, 0),
        ] {
            first = first_row(first, chosen);
            assert_eq!(first, expected);
        }
    }

    #[test]
    fn commas_in_parentheses_stay() {
        let found: Vec<_> = phrases("one, two (a, b), three").collect();
        assert_eq!(found, ["one", "two (a, b)", "three"]);
    }

    /// The page has a fixed size.
    #[test]
    fn words_fit_on_the_page() {
        let font = Font::parse(include_bytes!("../../fixtures/font.bin")).unwrap();
        assert!(ROWS as f32 * ROW + TOP + 10.0 + 28.0 <= PAGE[1] * 0.95);
        let tabs = Group::ALL.map(|group| font.width(group.title(), 32.0) + 44.0);
        assert!(LEFT + tabs.iter().sum::<f32>() < PAGE[0] * 0.95);
        for entry in super::super::ALL {
            assert!(font.width(entry.title, ROW - 10.0) < 680.0);
            let mut page = Page {
                font: &font,
                corners: Vec::new(),
            };
            describe(&mut page, entry);
            for corner in page.corners {
                let ([x, y], name) = ([corner[0], corner[1]], entry.name);
                assert!(x < PAGE[0] * 0.95 && y < PAGE[1] * 0.95, "{name}");
            }
        }
    }
}
