// SPDX-License-Identifier: GPL-3.0-or-later
//! The measurements in a corner of the screen.
use super::{Meter, PASSES, megabytes, milliseconds};
use crate::{
    Context, Result,
    ui::{Layer, Paint, face, theme},
};
use alloc::{format, rc::Rc};
use kit::{
    gfx::{
        draw_list::{Color, DrawList, Rect},
        font::Align,
    },
    ui::fonts::{FontRef, text},
};
use ps5_vulkan::{Recording, vk};

const WIDTH: f32 = 560.0;
const ROW: f32 = 28.0;
const SIZE: f32 = 19.0;
const PAD: f32 = 20.0;
const GRAPH: f32 = 90.0;
/// Frames between two changes of the numbers, so people can read them.
const CALM: u32 = 15;
/// A frame at 60 Hz, in milliseconds.
const GOAL: f64 = 1000.0 / 60.0;

pub struct Hud {
    paint: Paint,
    words: FontRef,
    numbers: FontRef,
    list: DrawList,
    frames: u32,
    extent: vk::Extent2D,
}

impl Hud {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let faces = [
            face(context, "inter-semibold")?,
            face(context, "dejavu-sans-mono")?,
        ];
        let fonts = faces.each_ref().map(Rc::as_ref);
        // Its own pass has no depth buffer.
        let paint = Paint::new(context, vk::Format::UNDEFINED, &fonts, [1; 2], &[])?;
        let [words, numbers] = [0, 1].map(|slot| FontRef {
            font: faces[slot].clone(),
            texture: Paint::font(slot),
        });
        Ok(Self {
            paint,
            words,
            numbers,
            list: DrawList::default(),
            frames: 0,
            extent: context.extent,
        })
    }

    /// Write the numbers again when it is time.
    fn step(&mut self, context: &Context<'_>, meter: &Meter) {
        let due = self.frames.is_multiple_of(CALM);
        self.frames += 1;
        if !due {
            return;
        }
        let theme = theme();
        let list = &self.list;
        list.clear();
        let rows = meter.summaries(0);
        // Many passes come closer together, so that all stay on the screen.
        let lines = (rows.len() + 4) as f32;
        let row = ROW.min((1000.0 - PAD * 2.0 - GRAPH) / lines);
        let height = PAD * 2.0 + row * lines + GRAPH;
        let plate = Rect::new(1920.0 - WIDTH - 40.0, 40.0, WIDTH, height);
        list.rounded_rect(plate, 16.0, Color::rgb(0x05_08_10, 0.82));
        let (left, right) = (plate.x + PAD, plate.x + WIDTH - PAD);
        let mut y = plate.y + PAD + SIZE;
        let columns = [right - 240.0, right - 160.0, right - 80.0, right];
        let word = |label: &str, y, color| {
            let font = &self.words;
            text(list, font, label, left, y, SIZE, color, Align::Left, 0.0);
        };
        let number = |value: &str, x, y, color| {
            let font = &self.numbers;
            text(list, font, value, x, y, SIZE, color, Align::Right, 0.0);
        };
        word("Milliseconds", y, theme.text_muted);
        for (x, name) in columns.into_iter().zip(["p50", "p95", "p99", "most"]) {
            number(name, x, y, theme.text_muted);
        }
        for (at, (name, summary)) in rows.iter().enumerate() {
            y += row;
            let color = if at < 5 { theme.text } else { theme.text_muted };
            word(name, y, color);
            let Some(summary) = summary else {
                number("unavailable", right, y, theme.text_muted);
                continue;
            };
            let values = [summary.p50, summary.p95, summary.p99, summary.most];
            for (x, value) in columns.into_iter().zip(values.map(milliseconds)) {
                let slow = at < 5 && value > GOAL + 0.5;
                let color = if slow { theme.warning } else { color };
                number(&format!("{value:.2}"), x, y, color);
            }
        }
        // The last frames against the time of one at 60 Hz.
        y += row * 0.6;
        let graph = Rect::new(left, y, WIDTH - 2.0 * PAD, GRAPH);
        list.rounded_rect(graph, 6.0, Color::rgb(0xff_ff_ff, 0.06));
        let frames = meter.series.iter().count().max(1);
        let step = graph.w / frames as f32;
        let tall = |time: u64| (milliseconds(time) / (2.0 * GOAL)).min(1.0) as f32 * GRAPH;
        for (at, timing) in meter.series.iter().enumerate() {
            let x = graph.x + at as f32 * step;
            for (time, color) in [
                (timing.gpu.unwrap_or(0), theme.accent.with_alpha(0.85)),
                (timing.cpu, theme.text.with_alpha(0.85)),
            ] {
                let up = tall(time);
                let mark = Rect::new(x, graph.y + GRAPH - up, step.max(1.0), 2.0);
                list.rounded_rect(mark, 0.0, color);
            }
        }
        let goal = Rect::new(graph.x, graph.y + GRAPH * 0.5, graph.w, 1.0);
        list.rounded_rect(goal, 0.0, theme.warning.with_alpha(0.6));
        y += GRAPH + row;
        let vk::Extent2D { width, height } = self.extent;
        word("Screen", y, theme.text_muted);
        number(&format!("{width}x{height}"), right, y, theme.text_muted);
        let mut x = left + 90.0;
        for pass in meter.passes.iter().take(PASSES) {
            let vk::Extent2D { width, height } = pass.extent;
            let label = format!("{} {width}x{height}  ", pass.name);
            let wide = self.words.measure(&label, SIZE - 4.0, 0.0);
            // Only the ones that differ, while there is room.
            if width > 0 && pass.extent != self.extent && x + wide < right - 110.0 {
                let (font, dim) = (&self.words, theme.text_muted);
                text(list, font, &label, x, y, SIZE - 4.0, dim, Align::Left, 0.0);
                x += wide;
            }
        }
        y += row;
        let memory = context.device.memory();
        word("Memory", y, theme.text_muted);
        let used = format!(
            "{} MB, {} at most, {} allocations",
            megabytes(memory.bytes),
            megabytes(memory.peak),
            memory.allocations
        );
        number(&used, right, y, theme.text_muted);
    }

    /// Record the numbers for the next [`Hud::draw`].
    ///
    /// # Safety
    /// As for [`crate::Sample::prepare`].
    pub unsafe fn prepare(
        &mut self,
        frame: &mut Recording,
        slot: usize,
        context: &Context<'_>,
        meter: &Meter,
    ) -> Result<()> {
        self.step(context, meter);
        unsafe { self.paint.prepare(frame, slot, &[Layer::List(&self.list)]) }
    }

    /// Draw them.
    ///
    /// # Safety
    /// Inside a pass over the screen without a depth buffer, after
    /// [`Hud::prepare`] with the same slot.
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize) {
        unsafe { self.paint.draw(frame, slot) };
    }
}
