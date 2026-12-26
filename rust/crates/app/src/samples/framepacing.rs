// SPDX-License-Identifier: GPL-3.0-or-later
//! The same animation at 30, 40 and 60 frames per second.
//!
//! The animation moves in steps of 1/120 s, and every rate is a whole number of
//! them. Frames start at points in time that are computed from the first one.
use super::{Entry, Group};
use crate::{
    Context, Platform, Result, Sample,
    input::{Input, button},
    lab::{Ask, Buttons, LEFT, Page, RIGHT},
    metrics::Timing,
    pace::{BUCKETS, Pace, Rhythm, cadence, made_up},
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use kit::gfx::draw_list::{Color, Rect};
use ps5_vulkan::Recording;

pub const ENTRY: Entry = Entry {
    name: "framepacing",
    group: Group::Tests,
    title: "Frame pacing",
    about: "30, 40 and 60 frames per second, and how even they are",
    needs: |_| true,
    whole_pad: false,
    frames: 40,
    controls: "Cross measures the three rates or cancels, Square changes the delays, Triangle shows \
               the times, the directional buttons choose the rate",
    create: |context| Ok(Box::new(Lab::new(context)?)),
};

const RATES: [u32; 3] = [30, 40, 60];
/// Steps of the animation in a second.
const STEPS: u32 = 120;
/// Seconds of each rate, after some frames that do not count.
const LENGTH: u32 = 2;
const SKIP: u32 = 10;
const MS: u64 = 1_000_000;

struct Load {
    title: &'static str,
    /// How long the CPU is busy before this frame.
    delay: fn(u64) -> u64,
}

const LOADS: [Load; 3] = [
    Load {
        title: "No delay",
        delay: |_| 0,
    },
    Load {
        title: "40 ms late, once in 30 frames",
        delay: |frame| if frame % 30 == 29 { 40 * MS } else { 0 },
    },
    Load {
        title: "20 ms of work in each frame",
        delay: |_| 20 * MS,
    },
];

#[derive(Default)]
struct Row {
    rhythm: Rhythm,
    /// From one accepted picture to the next.
    shown: Rhythm,
    submit: Vec<u64>,
}

struct Run {
    /// Which rate, and how many of its frames began.
    rate: usize,
    frames: u32,
}

struct Lab {
    page: Page,
    buttons: Buttons,
    asked: Option<Ask>,
    /// The rate now.
    rate: usize,
    pace: Option<Pace>,
    /// Frames since the rate began.
    count: u64,
    /// The animation, in steps.
    steps: u64,
    run: Option<Run>,
    rows: [Row; 3],
    made: Vec<(String, u32, Rhythm)>,
    /// Of the screen, in millihertz.
    refresh: Option<u32>,
    screen: String,
    reference: bool,
}

impl Lab {
    fn new(context: &Context<'_>) -> Result<Self> {
        let refresh = context.screen.map(|mode| mode.refresh);
        let screen = match context.screen {
            Some(mode) => {
                let mut all: Vec<_> = (context.modes.iter())
                    .filter(|other| other.extent == mode.extent)
                    .map(|other| other.refresh)
                    .collect();
                all.sort_unstable();
                all.dedup();
                let all: Vec<_> = (all.iter())
                    .map(|&rate| format!("{:.2}", f64::from(rate) / 1000.0))
                    .collect();
                format!(
                    "The screen refreshes {:.2} times per second. At this size it offers {}.",
                    f64::from(mode.refresh) / 1000.0,
                    all.join(", ")
                )
            }
            None => "There is no screen. The patterns are for 60 Hz.".into(),
        };
        let mut made = Vec::new();
        for (title, long) in [("Even", 0), ("One 70 ms delay", 70 * MS)] {
            for fps in RATES {
                let work = move |frame| {
                    if frame == 50 {
                        long.max(5 * MS)
                    } else {
                        5 * MS
                    }
                };
                made.push((title.into(), fps, made_up(fps, 121, work)));
            }
        }
        Ok(Self {
            page: Page::new(context)?,
            buttons: Buttons::new(0, LOADS.len(), !context.reference),
            asked: (!context.live && !context.reference).then_some(Ask::Start),
            rate: 2,
            pace: None,
            count: 0,
            steps: 0,
            run: None,
            rows: Default::default(),
            made,
            refresh,
            screen,
            reference: context.reference,
        })
    }

    fn choose(&mut self, rate: usize) {
        (self.rate, self.pace, self.count) = (rate, None, 0);
    }

    /// Wait for the next point in time, and begin a frame there.
    fn begin(&mut self, platform: &dyn Platform) {
        let fps = RATES[self.rate];
        let pace = (self.pace).get_or_insert_with(|| Pace::new(platform.now(), fps));
        pace.wait(platform);
        let now = platform.now();
        let tick = pace.begin(now);
        self.steps += (tick.skipped + 1) * u64::from(STEPS / fps);
        if let Some(run) = &mut self.run {
            run.frames += 1;
            if run.frames > SKIP {
                self.rows[run.rate].rhythm.add(now, tick);
            }
        }
        let busy = (LOADS[self.buttons.load].delay)(self.count);
        self.count += 1;
        while busy > 0 && platform.now() < now + busy {
            core::hint::spin_loop();
        }
    }

    /// Go on to the next rate, or end.
    fn advance(&mut self, platform: &dyn Platform) {
        let Some(run) = &self.run else { return };
        if run.frames <= SKIP + LENGTH * RATES[run.rate] {
            return;
        }
        let rate = run.rate;
        if let Some(beat) = self.rows[rate].rhythm.beat(RATES[rate]) {
            let rhythm = &self.rows[rate].rhythm;
            let ms = |time: u64| time as f64 / 1e6;
            platform.log(format_args!(
                "pacing, {} fps, {}: {:.2} fps, p50 {:.2} ms, p99 {:.2}, longest {:.2}, jitter {:.3}, late {}, lost {}",
                RATES[rate],
                LOADS[self.buttons.load].title,
                beat.rate,
                ms(beat.times.p50),
                ms(beat.times.p99),
                ms(beat.times.most),
                ms(beat.jitter),
                rhythm.late,
                rhythm.skipped,
            ));
        }
        self.run = (rate + 1 < RATES.len()).then_some(Run {
            rate: rate + 1,
            frames: 0,
        });
        if self.run.is_some() {
            self.choose(rate + 1);
        }
    }

    fn table(&self, y: f32, title: &str, last: [&str; 2]) {
        let page = &self.page;
        let muted = page.theme().text_muted;
        page.word(title, LEFT, y, 22.0, page.theme().text);
        let names = [
            "Real rate",
            "p50, ms",
            "p95",
            "p99",
            "Longest",
            "Jitter",
            "Late",
            "Lost",
        ];
        for (at, name) in names.into_iter().chain(last).enumerate() {
            // The numbers end where their titles do.
            page.number(name, Self::column(at), y, 16.0, muted);
        }
    }

    fn column(at: usize) -> f32 {
        // The last two have longer titles.
        640.0 + 100.0 * at as f32 + 60.0 * at.saturating_sub(7) as f32
    }

    fn line(&self, y: f32, title: &str, fps: u32, rhythm: &Rhythm, last: [Option<u64>; 2]) {
        let page = &self.page;
        let theme = page.theme();
        page.word(title, LEFT, y, 20.0, theme.text);
        let Some(beat) = rhythm.beat(fps) else { return };
        let ms = |time: u64| format!("{:.2}", time as f64 / 1e6);
        let times = beat.times;
        let cells = [
            format!("{:.2}", beat.rate),
            ms(times.p50),
            ms(times.p95),
            ms(times.p99),
            ms(times.most),
            ms(beat.jitter),
            format!("{}", rhythm.late),
            format!("{}", rhythm.skipped),
        ];
        let last = last
            .into_iter()
            .map(|time| time.map(ms).unwrap_or_default());
        for (at, cell) in cells.into_iter().chain(last).enumerate() {
            page.number(&cell, Self::column(at), y, 18.0, theme.text);
        }
    }

    fn write(&self) {
        const COLORS: [Color; 3] = [
            Color::rgb(0x5b9cf5, 1.0),
            Color::rgb(0xe89a4a, 1.0),
            Color::rgb(0x6ccf8a, 1.0),
        ];
        let page = &self.page;
        let theme = page.theme();
        let muted = theme.text_muted;
        let state = match (&self.run, self.reference) {
            (_, true) => "Without waiting, for a picture that is always the same".into(),
            (Some(run), _) => format!("Measuring {} frames per second", RATES[run.rate]),
            (None, _) => format!("{} frames per second", RATES[self.rate]),
        };
        let load = LOADS[self.buttons.load].title;
        page.open(ENTRY.title, &format!("{state}. {load}. {}", self.screen));

        // The animation.
        let list = &page.list;
        let lane = Rect::new(LEFT, 200.0, RIGHT - LEFT, 70.0);
        list.rounded_rect(lane, 6.0, theme.surface);
        let cycle = u64::from(STEPS) * 3;
        let place = (self.steps % cycle) as f32 / cycle as f32;
        for part in 0..3 {
            let place = (place + part as f32 / 3.0) % 1.0;
            let x = LEFT + place * (RIGHT - LEFT - 24.0);
            list.rounded_rect(Rect::new(x, 206.0, 24.0, 58.0), 4.0, theme.text);
        }

        self.table(330.0, "This program", ["Submit, p99", "Accepted"]);
        for (at, row) in self.rows.iter().enumerate() {
            let y = 366.0 + 30.0 * at as f32;
            let fps = RATES[at];
            let title = format!("{fps} frames per second");
            if !self.buttons.times {
                page.word(&title, LEFT, y, 20.0, theme.text);
                continue;
            }
            let p99 = |values: &[u64]| {
                crate::metrics::Summary::of(values.iter().copied()).map(|times| times.p99)
            };
            let last = [p99(&row.submit), p99(&row.shown.gaps)];
            self.line(y, &title, fps, &row.rhythm, last);
        }
        self.table(500.0, "Made-up frames", ["", ""]);
        for (at, (title, fps, rhythm)) in self.made.iter().enumerate() {
            let y = 536.0 + 28.0 * at as f32;
            self.line(y, &format!("{title}, {fps}"), *fps, rhythm, [None; 2]);
        }

        // How often frames of each length came.
        let real = self.buttons.times && self.rows.iter().any(|row| !row.rhythm.gaps.is_empty());
        let title = match real {
            true => "Times between frames, 0 to 64 ms",
            false => "Times between frames, 0 to 64 ms, of the made-up frames with a delay",
        };
        page.word(title, LEFT, 740.0, 20.0, theme.text);
        for (at, color) in COLORS.into_iter().enumerate() {
            let rhythm = match real {
                true => &self.rows[at].rhythm,
                false => &self.made[3 + at].2,
            };
            let x = LEFT + 580.0 * at as f32;
            let most = rhythm.gaps.len().max(1) as f32;
            for (bucket, count) in rhythm.histogram().into_iter().enumerate() {
                let (wide, high) = (500.0 / BUCKETS as f32, 90.0);
                // One frame must be seen beside a hundred.
                let part = libm::sqrtf(count as f32 / most) * high;
                let x = x + wide * bucket as f32;
                list.rounded_rect(Rect::new(x, 850.0, wide - 2.0, 2.0), 0.0, theme.surface);
                if count > 0 {
                    let bar = Rect::new(x, 850.0 - part, wide - 2.0, part);
                    list.rounded_rect(bar, 0.0, color);
                }
            }
            page.word(&format!("{}", RATES[at]), x, 876.0, 18.0, muted);
        }

        // Each frame as long as it stays on the screen.
        let refresh = self.refresh.unwrap_or(60_000);
        page.word(
            "How many refreshes each frame stays",
            LEFT,
            920.0,
            20.0,
            theme.text,
        );
        for (at, color) in COLORS.into_iter().enumerate() {
            let y = 940.0 + 32.0 * at as f32;
            let pattern = cadence(RATES[at], refresh, 60);
            let even = pattern[..12].iter().all(|n| *n == pattern[0]);
            let word = if even { "even" } else { "uneven" };
            page.word(
                &format!("{}, {word}", RATES[at]),
                LEFT,
                y + 18.0,
                18.0,
                muted,
            );
            let mut start = 0;
            for (frame, stays) in pattern.into_iter().enumerate() {
                if start + stays > 48 {
                    break;
                }
                let one = 30.0;
                let x = LEFT + 160.0 + one * start as f32;
                let wide = one * stays as f32 - 3.0;
                let color = if frame % 2 == 0 { color } else { muted };
                list.rounded_rect(Rect::new(x, y, wide, 22.0), 3.0, color);
                start += stays;
            }
        }
        let note = "Accepted: the queue took the picture. When people see it is not known.";
        page.word(note, LEFT, 1052.0, 17.0, muted);
    }
}

impl Sample for Lab {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LOADS.each_ref().map(|load| String::from(load.title));
        let ask = self.buttons.settings(rows, self.run.is_some(), &loads);
        self.asked = ask.or(self.asked.take());
        let mut rate = self.rate;
        let names = RATES.map(|rate| format!("{rate}"));
        if self.run.is_none() && rows.choice("Frames in a second", &mut rate, &names) {
            self.choose(rate);
        }
    }

    fn corner(&self) -> Corner {
        Corner::Hidden
    }

    fn step(&mut self, input: &Input, _: f32) {
        if self.reference {
            self.steps += u64::from(STEPS / 60);
        }
        if let Some(ask) = self.buttons.step(input, self.run.is_some()) {
            self.asked = Some(ask);
        }
        if self.run.is_none() {
            if input.pressed(button::RIGHT) {
                self.choose((self.rate + 1) % RATES.len());
            } else if input.pressed(button::LEFT) {
                self.choose((self.rate + RATES.len() - 1) % RATES.len());
            }
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.027, 0.035, 0.063, 1.0]
    }

    /// Rates mean nothing without all frames.
    fn needs(&self) -> u32 {
        if self.reference { 1 } else { u32::MAX }
    }

    fn measured(&mut self, _: usize, timing: &Timing) {
        // It comes two frames later, which is still the same rate for most.
        if let Some(run) = self.run.as_ref().filter(|run| run.frames > SKIP) {
            let row = &mut self.rows[run.rate];
            row.submit.push(timing.submit);
            let tick = crate::pace::Tick {
                number: 0,
                late: 0,
                skipped: 0,
            };
            row.shown.add(timing.end, tick);
        }
    }

    fn work(&mut self, context: &Context<'_>) -> Result<()> {
        let platform = context.platform;
        match self.asked.take() {
            Some(Ask::Start) => {
                self.rows = Default::default();
                self.run = Some(Run { rate: 0, frames: 0 });
                self.choose(0);
            }
            Some(Ask::Cancel) => self.run = None,
            Some(Ask::Load) => {
                self.rows = Default::default();
                self.choose(self.rate);
            }
            None => {}
        }
        if !self.reference {
            self.advance(platform);
            self.begin(platform);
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
        const NAMES: [[&str; 3]; 3] = [
            ["rate_30_mhz", "p99_30_ns", "lost_30"],
            ["rate_40_mhz", "p99_40_ns", "lost_40"],
            ["rate_60_mhz", "p99_60_ns", "lost_60"],
        ];
        let mut out = Vec::new();
        for ((names, row), fps) in NAMES.into_iter().zip(&self.rows).zip(RATES) {
            if let Some(beat) = row.rhythm.beat(fps) {
                let values = [
                    (beat.rate * 1000.0) as u64,
                    beat.times.p99,
                    row.rhythm.skipped,
                ];
                out.extend(names.into_iter().zip(values));
            }
        }
        out
    }
}
