// SPDX-License-Identifier: GPL-3.0-or-later
//! What the program knows when a frame does not come.
//!
//! Nothing here stops the GPU. The stories have a clock of their own, and the
//! only real stop is a CPU that is busy for a moment longer than the limit.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    input::Input,
    lab::{Ask, Buttons, LEFT, Page},
    watch::{STORIES, Step, Verdict, Watch},
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use ps5_vulkan::Recording;

pub const ENTRY: Entry = Entry {
    name: "freezediagnostic",
    group: Group::Tests,
    title: "Freeze diagnostic",
    about: "A journal of each frame, and what it says when nothing goes on",
    needs: |_| true,
    whole_pad: false,
    frames: 12,
    controls: "Cross keeps the CPU busy a little longer than the limit, Square changes the limit, \
               Triangle shows the times",
    create: |context| Ok(Box::new(Lab::new(context)?)),
};

const SECOND: u64 = 1_000_000_000;
const LIMITS: [u64; 3] = [2 * SECOND, SECOND, 4 * SECOND];

struct Lab {
    page: Page,
    watch: Rc<Watch>,
    clock: Option<fn() -> u64>,
    buttons: Buttons,
    asked: Option<Ask>,
    /// What the judge says about each story, for the limit that is chosen.
    stories: Vec<Vec<Verdict>>,
    /// The last real stop.
    last: Vec<String>,
    stops: u64,
    reference: bool,
}

impl Lab {
    fn new(context: &Context<'_>) -> Result<Self> {
        let mut lab = Self {
            page: Page::new(context)?,
            watch: context.watch.clone(),
            clock: context.platform.clock(),
            buttons: Buttons::new(0, LIMITS.len(), !context.reference),
            asked: context
                .watch
                .awake()
                .then_some(Ask::Start)
                .filter(|_| !context.live),
            stories: Vec::new(),
            last: Vec::new(),
            stops: 0,
            reference: context.reference,
        };
        lab.choose();
        Ok(lab)
    }

    fn limit(&self) -> u64 {
        LIMITS[self.buttons.load]
    }

    fn choose(&mut self) {
        let limit = self.limit();
        self.watch.limit(limit);
        self.stories = STORIES.iter().map(|story| story.play(limit)).collect();
    }

    fn write(&self) {
        let page = &self.page;
        let theme = page.theme();
        let watching = match self.watch.awake() {
            true => "A thread watches the frames.",
            false => "Nobody watches this run.",
        };
        let limit = self.limit() / SECOND;
        page.open(ENTRY.title, &format!("The limit is {limit} s. {watching}"));
        let journal = self.watch.journal();
        let frames = journal.frames();
        let facts = [
            ("Last recorded", frames.recorded),
            ("Last submitted", frames.submitted),
            ("Last proven finished", frames.finished),
        ];
        let muted = theme.text_muted;
        for (at, (title, frame)) in facts.into_iter().enumerate() {
            let y = 240.0 + 36.0 * at as f32;
            page.word(title, LEFT, y, 22.0, theme.text);
            page.number(&format!("{frame}"), 560.0, y, 22.0, theme.text);
        }
        page.word("The last steps", LEFT, 380.0, 24.0, theme.text);
        // What was made differs from driver to driver.
        let shown = |step: Step| !self.reference || !matches!(step, Step::Memory | Step::Pipelines);
        let events: Vec<_> = (journal.last(24).into_iter())
            .filter(|event| shown(event.step))
            .collect();
        let now = events.last().map_or(0, |event| event.time);
        for (at, event) in events.iter().rev().take(14).enumerate() {
            let y = 418.0 + 28.0 * at as f32;
            page.word(&format!("{event}"), LEFT, y, 20.0, muted);
            if self.buttons.times {
                let before = now.saturating_sub(event.time) as f64 / 1e6;
                page.number(&format!("-{before:.2} ms"), 700.0, y, 18.0, muted);
            }
        }
        for (at, line) in self.last.iter().enumerate() {
            let color = if at == 0 { theme.text } else { muted };
            page.word(line, LEFT, 870.0 + 28.0 * at as f32, 20.0, color);
        }
        let left = 800.0;
        let mut y = 240.0;
        page.word(
            "Made-up stops, with a clock of their own",
            left,
            y,
            24.0,
            theme.text,
        );
        y += 44.0;
        for (story, said) in STORIES.iter().zip(&self.stories) {
            page.word(story.title, left, y, 22.0, theme.text);
            y += 28.0;
            if said.is_empty() {
                page.word("nothing to say", left + 24.0, y, 18.0, muted);
                y += 26.0;
            }
            for verdict in said {
                match verdict {
                    Verdict::Stopped(incident) => {
                        // The sentence, and the frames below it.
                        let text = incident.text();
                        let (place, frames) = text.split_once(". ").unwrap_or((&text, ""));
                        page.word(place, left + 24.0, y, 18.0, muted);
                        y += 24.0;
                        page.word(frames, left + 24.0, y, 18.0, muted);
                    }
                    Verdict::Recovered(time) => {
                        let text = format!("it goes on after {:.1} s", *time as f64 / 1e9);
                        page.word(&text, left + 24.0, y, 18.0, muted);
                    }
                }
                y += 26.0;
            }
            y += 12.0;
        }
    }
}

impl Sample for Lab {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LIMITS.map(|limit| format!("limit of {} s", limit / SECOND));
        let ask = self.buttons.settings(rows, false, &loads);
        self.asked = ask.or(self.asked.take());
    }

    fn corner(&self) -> Corner {
        Corner::BottomRight
    }

    fn step(&mut self, input: &Input, _: f32) {
        if let Some(ask) = self.buttons.step(input, false) {
            self.asked = Some(ask);
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.027, 0.035, 0.063, 1.0]
    }

    /// The page shows the frames before it.
    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn news(&mut self, verdict: &Verdict) {
        match verdict {
            Verdict::Stopped(incident) => {
                self.stops += 1;
                self.last.clear();
                self.last
                    .push(format!("Stop {}: {}", self.stops, incident.place()));
                let frames = incident.frames;
                self.last.push(format!(
                    "at frame {}. Recorded {}, submitted {}, finished {}",
                    incident.at.frame, frames.recorded, frames.submitted, frames.finished
                ));
                if let Some(event) = incident.before.last() {
                    self.last.push(format!("the step before it: {event}"));
                }
            }
            Verdict::Recovered(time) => {
                let text = format!("it went on after {:.2} s", *time as f64 / 1e9);
                self.last.push(text);
            }
        }
    }

    fn work(&mut self, _: &Context<'_>) -> Result<()> {
        match (self.asked.take(), self.clock) {
            (Some(Ask::Start), Some(clock)) if self.watch.awake() => {
                let end = clock() + self.limit() + SECOND * 2 / 5;
                while clock() < end {
                    core::hint::spin_loop();
                }
            }
            (Some(Ask::Load), _) => self.choose(),
            _ => {}
        }
        self.write();
        Ok(())
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.page.prepare(frame, slot) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.page.draw(frame, slot) };
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("stops", self.stops)])
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.watch.limit(LIMITS[0]);
    }
}
