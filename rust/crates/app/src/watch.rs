// SPDX-License-Identifier: GPL-3.0-or-later
//! Notices when the program stops, and says where it was.
//!
//! The frame loop notes each step in a [`Journal`]: a few atomic writes, never a
//! lock. A [`Judge`] on another thread reads it. It only claims what the journal
//! proves. A fence that does not come says that the GPU did not finish a frame,
//! but not which command it is at.
use crate::Platform;
use alloc::{boxed::Box, collections::VecDeque, format, string::String, sync::Arc, vec::Vec};
use core::{
    cell::{Cell, UnsafeCell},
    fmt,
    sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

use ps5_vulkan::{Pipeline, PipelineLayout, Stage};

/// What the program begins to do, or has done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Step {
    /// A sample loads its files and makes its pipelines.
    Load,
    /// The CPU waits for the fence of a slot.
    Fence,
    /// That fence came: the GPU finished the frame.
    Finished,
    /// The sample's own work.
    Work,
    /// The CPU waits for an image of the display.
    Acquire,
    Record,
    /// The commands are recorded.
    Recorded,
    Submit,
    /// The queue took them.
    Submitted,
    Present,
    /// The display took the picture. When it is seen is not known.
    Presented,
    /// The memory in use changed. The value has the bytes.
    Memory,
    /// Pipelines were made. The value says how many so far.
    Pipelines,
}

impl Step {
    const ALL: [Self; 13] = [
        Self::Load,
        Self::Fence,
        Self::Finished,
        Self::Work,
        Self::Acquire,
        Self::Record,
        Self::Recorded,
        Self::Submit,
        Self::Submitted,
        Self::Present,
        Self::Presented,
        Self::Memory,
        Self::Pipelines,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Self::Load => "load a sample",
            Self::Fence => "wait for the fence",
            Self::Finished => "GPU finished",
            Self::Work => "work",
            Self::Acquire => "wait for an image",
            Self::Record => "record",
            Self::Recorded => "recorded",
            Self::Submit => "submit",
            Self::Submitted => "submitted",
            Self::Present => "present",
            Self::Presented => "presented",
            Self::Memory => "memory",
            Self::Pipelines => "pipelines",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// Nanoseconds.
    pub time: u64,
    /// The first frame is 1.
    pub frame: u32,
    pub slot: u8,
    pub step: Step,
    pub value: u64,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "frame {} slot {}: {}",
            self.frame,
            self.slot,
            self.step.text()
        )?;
        match self.step {
            Step::Memory => write!(f, " {} MB", self.value >> 20),
            Step::Pipelines => write!(f, " {}", self.value),
            _ => Ok(()),
        }
    }
}

/// Events that are kept.
const ROOM: usize = 128;

#[derive(Default)]
struct Place {
    /// The number of the event plus one, written last. Zero while it changes.
    number: AtomicU32,
    time: AtomicU64,
    /// Frame, slot and step.
    what: AtomicU64,
    value: AtomicU64,
}

/// The last events. One thread writes, and any may read.
pub struct Journal {
    cells: [Place; ROOM],
    /// Events so far.
    count: AtomicU32,
    /// The last frames that were recorded, submitted and proven to be finished.
    recorded: AtomicU32,
    submitted: AtomicU32,
    finished: AtomicU32,
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            cells: [const {
                Place {
                    number: AtomicU32::new(0),
                    time: AtomicU64::new(0),
                    what: AtomicU64::new(0),
                    value: AtomicU64::new(0),
                }
            }; ROOM],
            count: AtomicU32::new(0),
            recorded: AtomicU32::new(0),
            submitted: AtomicU32::new(0),
            finished: AtomicU32::new(0),
        }
    }
}

/// The last frame of each kind. They are different facts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frames {
    pub recorded: u32,
    pub submitted: u32,
    pub finished: u32,
}

impl Journal {
    /// Only the thread of the frame loop may call it.
    pub fn note(&self, time: u64, frame: u32, slot: usize, step: Step, value: u64) {
        let count = self.count.load(Ordering::Relaxed);
        let cell = &self.cells[count as usize % ROOM];
        cell.number.store(0, Ordering::Relaxed);
        core::sync::atomic::fence(Ordering::Release);
        cell.time.store(time, Ordering::Relaxed);
        let what = u64::from(frame) << 32 | (slot as u64 & 0xff) << 8 | step as u64;
        cell.what.store(what, Ordering::Relaxed);
        cell.value.store(value, Ordering::Relaxed);
        cell.number.store(count.wrapping_add(1), Ordering::Release);
        let last = match step {
            Step::Recorded => Some(&self.recorded),
            Step::Submitted => Some(&self.submitted),
            Step::Finished => Some(&self.finished),
            _ => None,
        };
        if let Some(last) = last {
            last.store(frame, Ordering::Relaxed);
        }
        if step == Step::Load {
            // Each sample counts its own frames.
            for last in [&self.recorded, &self.submitted, &self.finished] {
                last.store(0, Ordering::Relaxed);
            }
        }
        self.count.store(count.wrapping_add(1), Ordering::Release);
    }

    pub fn count(&self) -> u32 {
        self.count.load(Ordering::Acquire)
    }

    pub fn frames(&self) -> Frames {
        Frames {
            recorded: self.recorded.load(Ordering::Relaxed),
            submitted: self.submitted.load(Ordering::Relaxed),
            finished: self.finished.load(Ordering::Relaxed),
        }
    }

    /// The last events, the oldest first. Those that change now are left out.
    pub fn last(&self, most: usize) -> Vec<Event> {
        let count = self.count();
        let most = most.min(ROOM).min(count as usize) as u32;
        let read = |number: u32| {
            let cell = &self.cells[number as usize % ROOM];
            let mark = number.wrapping_add(1);
            if cell.number.load(Ordering::Acquire) != mark {
                return None;
            }
            let time = cell.time.load(Ordering::Relaxed);
            let what = cell.what.load(Ordering::Relaxed);
            let value = cell.value.load(Ordering::Relaxed);
            core::sync::atomic::fence(Ordering::Acquire);
            // Somebody may have written it meanwhile.
            if cell.number.load(Ordering::Relaxed) != mark {
                return None;
            }
            Some(Event {
                time,
                frame: (what >> 32) as u32,
                slot: (what >> 8) as u8,
                step: *Step::ALL.get(what as usize & 0xff)?,
                value,
            })
        };
        (0..most)
            .rev()
            .filter_map(|back| read(count.wrapping_sub(back + 1)))
            .collect()
    }
}

/// What the journal says about a stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incident {
    /// The last step that began, or ended.
    pub at: Event,
    pub frames: Frames,
    /// Since that step, in nanoseconds.
    pub silence: u64,
    /// The events before it, the oldest first.
    pub before: Vec<Event>,
}

impl Incident {
    /// Where the program is. Nothing more than the journal proves.
    pub fn place(&self) -> &'static str {
        match self.at.step {
            Step::Load => "the CPU loads a sample",
            Step::Fence => "the CPU waits for the GPU, whose stage is not known",
            Step::Acquire => "the display has no free image",
            Step::Present => "the display did not take the picture yet",
            Step::Submit => "the queue did not take the commands yet",
            Step::Record => "the CPU records commands",
            Step::Work | Step::Finished => "the CPU works for the next frame",
            Step::Recorded => "the CPU has recorded, but not submitted",
            Step::Submitted | Step::Presented => "the CPU is between two frames",
            Step::Memory | Step::Pipelines => "the CPU has just made something",
        }
    }

    pub fn text(&self) -> String {
        let Frames {
            recorded,
            submitted,
            finished,
        } = self.frames;
        format!(
            "no progress for {:.1} s at frame {}: {}. Recorded {recorded}, submitted {submitted}, finished {finished}",
            self.silence as f64 / 1e9,
            self.at.frame,
            self.place()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Said once for each stop.
    Stopped(Incident),
    /// It goes on after this many nanoseconds.
    Recovered(u64),
}

/// Finds stops. It needs only the journal and the time.
pub struct Judge {
    /// Nanoseconds without an event.
    pub limit: u64,
    /// The events and the time when the stop began, once it was said.
    said: Option<(u32, u64)>,
}

/// Loading takes long without being stuck.
const PATIENCE: u64 = 15;

impl Judge {
    pub fn new(limit: u64) -> Self {
        Self { limit, said: None }
    }

    pub fn look(&mut self, journal: &Journal, now: u64) -> Option<Verdict> {
        let count = journal.count();
        let last = *journal.last(1).last()?;
        if let Some((then, began)) = self.said {
            if then == count {
                return None;
            }
            self.said = None;
            // The first event after the stop, if it is still there.
            let after = count.wrapping_sub(then) as usize;
            let next = journal.last(after).first().map_or(last.time, |e| e.time);
            return Some(Verdict::Recovered(next.saturating_sub(began)));
        }
        let limit = match last.step {
            Step::Load => self.limit.saturating_mul(PATIENCE),
            _ => self.limit,
        };
        let silence = now.saturating_sub(last.time);
        if silence < limit || journal.count() != count {
            return None;
        }
        self.said = Some((count, last.time));
        let mut before = journal.last(9);
        before.pop();
        Some(Verdict::Stopped(Incident {
            at: last,
            frames: journal.frames(),
            silence,
            before,
        }))
    }
}

impl Verdict {
    /// Write it to the log, with what came before.
    pub fn tell(&self, platform: &dyn Platform) {
        match self {
            Self::Stopped(incident) => {
                // The other thread has already said it, but not to every log.
                platform.log(format_args!("report of a stop: {}", incident.text()));
                for event in incident.before.iter().chain([&incident.at]) {
                    let before = incident.at.time.saturating_sub(event.time) as f64 / 1e6;
                    platform.log(format_args!("{before:.2} ms before: {event}"));
                }
            }
            Self::Recovered(time) => {
                let seconds = *time as f64 / 1e9;
                platform.log(format_args!("it went on after {seconds:.2} s"));
            }
        }
    }
}

/// Pipelines that the program made so far.
static PIPELINES: AtomicU32 = AtomicU32::new(0);

pub fn one_more() {
    PIPELINES.fetch_add(1, Ordering::Relaxed);
}

/// Make a compute pipeline, and count it.
///
/// # Safety
/// As for [`Pipeline::compute`].
pub unsafe fn compute(layout: &PipelineLayout, stage: &Stage<'_>) -> ps5_vulkan::Result<Pipeline> {
    let pipeline = unsafe { Pipeline::compute(layout, stage) }?;
    one_more();
    Ok(pipeline)
}

/// One verdict on its way from the judge to the frame loop.
#[derive(Default)]
struct Letter {
    full: AtomicBool,
    verdict: UnsafeCell<Option<Verdict>>,
}

// `full` says whose turn it is: the judge writes while it is false, and the frame
// loop takes while it is true.
unsafe impl Sync for Letter {}

impl Letter {
    /// Only the judge calls it. Returns the verdict if the last one is still there.
    fn send(&self, verdict: Verdict) -> Result<(), Verdict> {
        if self.full.load(Ordering::Acquire) {
            return Err(verdict);
        }
        unsafe { *self.verdict.get() = Some(verdict) };
        self.full.store(true, Ordering::Release);
        Ok(())
    }

    /// Only the frame loop calls it.
    fn take(&self) -> Option<Verdict> {
        if !self.full.load(Ordering::Acquire) {
            return None;
        }
        let verdict = unsafe { (*self.verdict.get()).take() };
        self.full.store(false, Ordering::Release);
        verdict
    }
}

struct Shared {
    journal: Journal,
    limit: AtomicU64,
    letter: Letter,
}

/// The journal of the frame loop, and the thread that reads it.
pub struct Watch {
    shared: Arc<Shared>,
    clock: Option<fn() -> u64>,
    /// Dropping it ends the thread.
    thread: Option<Box<dyn crate::crew::Handle>>,
    /// The frame and the slot of the next steps.
    now: Cell<(u32, usize)>,
    /// Bytes and pipelines that were noted.
    made: Cell<(u64, u32)>,
}

impl Watch {
    /// Keep a journal. With a limit in nanoseconds, also look for stops, if the
    /// platform has a clock and a thread for it.
    pub fn new(platform: &dyn Platform, limit: Option<u64>) -> Self {
        let shared = Arc::new(Shared {
            journal: Journal::default(),
            limit: AtomicU64::new(limit.unwrap_or_default()),
            letter: Letter::default(),
        });
        let clock = platform.clock();
        let start = |clock: fn() -> u64| {
            let own = shared.clone();
            let mut judge = Judge::new(0);
            let mut waiting = VecDeque::new();
            platform.patrol(Box::new(move |say| {
                judge.limit = own.limit.load(Ordering::Relaxed);
                if let Some(verdict) = judge.look(&own.journal, clock()) {
                    // At once, because the frame loop may never come back.
                    if let Verdict::Stopped(incident) = &verdict {
                        say(&incident.text());
                    }
                    waiting.push_back(verdict);
                }
                while let Some(verdict) = waiting.pop_front() {
                    if let Err(verdict) = own.letter.send(verdict) {
                        waiting.push_front(verdict);
                        break;
                    }
                }
            }))
        };
        let thread = limit.and(clock).and_then(start);
        Self {
            shared,
            clock,
            thread,
            now: Cell::default(),
            made: Cell::default(),
        }
    }

    /// Whether somebody looks for stops.
    pub fn awake(&self) -> bool {
        self.thread.is_some()
    }

    pub fn journal(&self) -> &Journal {
        &self.shared.journal
    }

    pub fn limit(&self, nanoseconds: u64) {
        self.shared.limit.store(nanoseconds, Ordering::Relaxed);
    }

    /// The next steps belong to this frame. The first one is 1.
    pub fn at(&self, frame: u32, slot: usize) {
        self.now.set((frame, slot));
    }

    /// Only the frame loop calls it.
    pub fn step(&self, step: Step) {
        self.write(step, 0);
    }

    fn write(&self, step: Step, value: u64) {
        let time = self.clock.map_or(0, |clock| clock());
        let (frame, slot) = self.now.get();
        self.shared.journal.note(time, frame, slot, step, value);
    }

    /// Note new memory and pipelines, if there are any.
    pub fn made(&self, bytes: u64) {
        let pipelines = PIPELINES.load(Ordering::Relaxed);
        let old = self.made.replace((bytes, pipelines));
        if old.0 != bytes {
            self.write(Step::Memory, bytes);
        }
        if old.1 != pipelines {
            self.write(Step::Pipelines, pipelines.into());
        }
    }

    /// The next verdict that the frame loop has not seen.
    pub fn news(&self) -> Option<Verdict> {
        self.shared.letter.take()
    }

    /// Write the end of the journal to the log, after a wait that took too long.
    pub fn tell(&self, platform: &dyn Platform) {
        let Frames {
            recorded,
            submitted,
            finished,
        } = self.journal().frames();
        platform.log(format_args!(
            "last frames: recorded {recorded}, submitted {submitted}, finished {finished}"
        ));
        for event in self.journal().last(12) {
            let time = event.time as f64 / 1e9;
            platform.log(format_args!("{time:.4} s, {event}"));
        }
    }
}

/// A made-up run, to show what the judge says without stopping anything.
pub struct Story {
    pub title: &'static str,
    /// Steps of one more frame, with the milliseconds that each one lasts.
    pub steps: &'static [(Step, u64)],
}

const CALM: [(Step, u64); 8] = [
    (Step::Fence, 4),
    (Step::Finished, 0),
    (Step::Work, 1),
    (Step::Acquire, 1),
    (Step::Record, 3),
    (Step::Recorded, 0),
    (Step::Submitted, 1),
    (Step::Presented, 6),
];

pub const STORIES: [Story; 6] = [
    Story {
        title: "Normal progress",
        steps: &[(Step::Fence, 4), (Step::Finished, 1), (Step::Work, 900)],
    },
    Story {
        title: "The CPU is late",
        steps: &[(Step::Fence, 4), (Step::Finished, 0), (Step::Work, 2600)],
    },
    Story {
        title: "The GPU is late",
        steps: &[(Step::Fence, 3100), (Step::Finished, 0)],
    },
    Story {
        title: "The display waits",
        steps: &[
            (Step::Fence, 4),
            (Step::Finished, 1),
            (Step::Acquire, 1),
            (Step::Record, 2),
            (Step::Recorded, 0),
            (Step::Submitted, 0),
            (Step::Present, 2300),
            (Step::Presented, 0),
        ],
    },
    Story {
        title: "Two stops, one after the other",
        steps: &[
            (Step::Work, 2200),
            (Step::Record, 2),
            (Step::Recorded, 0),
            (Step::Submitted, 0),
            (Step::Fence, 2800),
            (Step::Finished, 0),
        ],
    },
    Story {
        title: "The GPU never finishes",
        steps: &[(Step::Fence, 60_000)],
    },
];

impl Story {
    /// Play three calm frames and then the story, with a clock of its own, and
    /// ask the judge every 100 milliseconds.
    pub fn play(&self, limit: u64) -> Vec<Verdict> {
        const MS: u64 = 1_000_000;
        let journal = Journal::default();
        let mut judge = Judge::new(limit);
        let mut said = Vec::new();
        let (mut now, mut asked) = (0, 0);
        let calm = (1..=3).flat_map(|frame| CALM.iter().map(move |step| (frame, *step)));
        // Fences are of the frame that had the slot before.
        let own = self.steps.iter().map(|step| (4, *step));
        for (frame, (step, length)) in calm.chain(own) {
            let of = match step {
                Step::Fence | Step::Finished => (frame - 2_i32).max(0) as u32,
                _ => frame as u32,
            };
            journal.note(now, of, frame as usize % 2, step, 0);
            now += length * MS;
            while asked + 100 * MS <= now {
                asked += 100 * MS;
                said.extend(judge.look(&journal, asked));
            }
        }
        let ends = self.steps.last().is_some_and(|step| step.1 < 60_000);
        if ends {
            journal.note(now, 5, 1, Step::Work, 0);
            said.extend(judge.look(&journal, now + 1));
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    const LIMIT: u64 = 2_000_000_000;

    fn stops(said: &[Verdict]) -> Vec<(Step, u32)> {
        let stop = |verdict: &Verdict| match verdict {
            Verdict::Stopped(i) => Some((i.at.step, i.frames.finished)),
            Verdict::Recovered(_) => None,
        };
        said.iter().filter_map(stop).collect()
    }

    fn again(said: &[Verdict]) -> Vec<u64> {
        let end = |verdict: &Verdict| match verdict {
            Verdict::Recovered(time) => Some(time / 1_000_000),
            Verdict::Stopped(_) => None,
        };
        said.iter().filter_map(end).collect()
    }

    #[test]
    fn each_story_has_its_verdicts() {
        let [calm, cpu, gpu, display, two, never] = STORIES.map(|story| story.play(LIMIT));
        assert_eq!(calm, []);
        assert_eq!(
            (stops(&cpu), again(&cpu)),
            (vec![(Step::Work, 2)], vec![2600])
        );
        // The fence did not come, so frame 2 is not proven.
        assert_eq!(
            (stops(&gpu), again(&gpu)),
            (vec![(Step::Fence, 1)], vec![3100])
        );
        assert_eq!(stops(&display), [(Step::Present, 2)]);
        assert_eq!(again(&display), [2300]);
        assert_eq!(stops(&two), [(Step::Work, 1), (Step::Fence, 1)]);
        assert_eq!(again(&two), [2200, 2800]);
        // Said once, although the judge looks 600 times.
        assert_eq!(
            (stops(&never), again(&never)),
            (vec![(Step::Fence, 1)], vec![])
        );
    }

    #[test]
    fn a_stop_has_what_came_before() {
        let Verdict::Stopped(stop) = &STORIES[2].play(LIMIT)[0] else {
            panic!("no stop");
        };
        let steps: Vec<_> = stop.before.iter().map(|event| event.step).collect();
        assert_eq!(steps, CALM.map(|step| step.0));
        assert_eq!((stop.frames.recorded, stop.frames.submitted), (3, 3));
        assert!(stop.text().contains("whose stage is not known"));
        assert!(stop.silence >= LIMIT && stop.silence < LIMIT + 200_000_000);
    }

    #[test]
    fn the_journal_keeps_the_last_events() {
        let journal = Journal::default();
        assert_eq!(journal.last(5), []);
        for at in 0..1000_u32 {
            journal.note(at.into(), at, 1, Step::ALL[at as usize % 13], at.into());
        }
        let all = journal.last(ROOM + 50);
        assert_eq!(all.len(), ROOM);
        for (event, at) in all.iter().zip(1000 - ROOM as u32..) {
            let step = Step::ALL[at as usize % 13];
            assert_eq!((event.frame, event.step, event.slot), (at, step, 1));
            assert_eq!((event.time, event.value), (at.into(), at.into()));
        }
    }

    #[test]
    fn a_reader_never_sees_half_an_event() {
        let journal = Journal::default();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for at in 0..200_000_u32 {
                    journal.note(at.into(), at, at as usize, Step::Work, at.into());
                }
            });
            while journal.count() < 200_000 {
                for event in journal.last(20) {
                    assert_eq!(u64::from(event.frame), event.time);
                    assert_eq!((event.value, event.slot), (event.time, event.frame as u8));
                }
            }
        });
    }

    #[test]
    fn a_letter_waits_until_it_is_taken() {
        let letter = Letter::default();
        assert_eq!(letter.take(), None);
        assert_eq!(letter.send(Verdict::Recovered(1)), Ok(()));
        assert_eq!(
            letter.send(Verdict::Recovered(2)),
            Err(Verdict::Recovered(2))
        );
        assert_eq!(letter.take(), Some(Verdict::Recovered(1)));
        assert_eq!(letter.take(), None);
    }

    #[test]
    fn loading_may_take_longer() {
        let journal = Journal::default();
        journal.note(0, 0, 0, Step::Load, 0);
        let mut judge = Judge::new(LIMIT);
        assert_eq!(judge.look(&journal, LIMIT * 14), None);
        assert!(matches!(
            judge.look(&journal, LIMIT * 15),
            Some(Verdict::Stopped(_))
        ));
    }
}
