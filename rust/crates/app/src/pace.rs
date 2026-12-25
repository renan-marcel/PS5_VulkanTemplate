// SPDX-License-Identifier: GPL-3.0-or-later
//! Frames at a chosen rate, and how even they are.
use crate::{Platform, metrics::Summary};
use alloc::vec::Vec;

const SECOND: u64 = 1_000_000_000;

/// Starts frames at fixed points in time. Each point is computed from the first
/// one, so no error grows: a third of a second has 10 frames of 33.33 ms.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    start: u64,
    fps: u32,
    /// The number of the next frame.
    next: u64,
}

/// How a frame began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// The number of its point in time.
    pub number: u64,
    /// Nanoseconds after that point.
    pub late: u64,
    /// Points that got no frame, since the last one.
    pub skipped: u64,
}

impl Pace {
    /// The first frame is at `start`.
    pub fn new(start: u64, fps: u32) -> Self {
        Self {
            start,
            fps,
            next: 0,
        }
    }

    fn point(&self, number: u64) -> u64 {
        let after = u128::from(number) * u128::from(SECOND) / u128::from(self.fps);
        self.start + after as u64
    }

    /// When the next frame may begin.
    pub fn due(&self) -> u64 {
        self.point(self.next)
    }

    /// The next frame begins now, which is not before [`Pace::due`]. After a long
    /// delay it takes the last point that passed, instead of hurrying after the
    /// ones that are lost.
    pub fn begin(&mut self, now: u64) -> Tick {
        let after = now.saturating_sub(self.start);
        let last = (u128::from(after) * u128::from(self.fps) / u128::from(SECOND)) as u64;
        // A point is rounded down, so its own number may seem to be one less.
        let last = last + u64::from(self.point(last + 1) <= now);
        let number = last.max(self.next);
        let tick = Tick {
            number,
            late: now.saturating_sub(self.point(number)),
            skipped: number - self.next,
        };
        self.next = number + 1;
        tick
    }

    /// Sleep until the next frame may begin. The system may wake a thread too
    /// late, so the last part is spent awake.
    pub fn wait(&self, platform: &dyn Platform) {
        const AWAKE: u64 = 1_500_000;
        loop {
            let left = self.due().saturating_sub(platform.now());
            match left {
                0 => return,
                AWAKE.. => platform.sleep(left - AWAKE),
                _ => core::hint::spin_loop(),
            }
        }
    }
}

/// Buckets of a histogram, 2 ms each. The last one has all that is longer.
pub const BUCKETS: usize = 32;
/// Later than this is late.
const LATE: u64 = 1_000_000;

/// The starts of frames.
#[derive(Clone, Debug, Default)]
pub struct Rhythm {
    last: Option<u64>,
    pub gaps: Vec<u64>,
    pub late: u32,
    pub skipped: u64,
}

/// What a [`Rhythm`] says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// Frames per second.
    pub rate: f64,
    pub times: Summary,
    /// The middle distance from the wanted time, in nanoseconds.
    pub jitter: u64,
}

impl Rhythm {
    pub fn add(&mut self, now: u64, tick: Tick) {
        if let Some(last) = self.last.replace(now) {
            self.gaps.push(now.saturating_sub(last));
            self.late += u32::from(tick.late > LATE || tick.skipped > 0);
            self.skipped += tick.skipped;
        }
    }

    pub fn beat(&self, fps: u32) -> Option<Beat> {
        let times = Summary::of(self.gaps.iter().copied())?;
        let count = self.gaps.len() as u64;
        let wanted = SECOND / u64::from(fps);
        let off: u64 = self.gaps.iter().map(|gap| gap.abs_diff(wanted)).sum();
        Some(Beat {
            rate: count as f64 * 1e9 / self.gaps.iter().sum::<u64>().max(1) as f64,
            times,
            jitter: off / count,
        })
    }

    pub fn histogram(&self) -> [u32; BUCKETS] {
        let mut out = [0; BUCKETS];
        for gap in &self.gaps {
            out[(*gap as usize / 2_000_000).min(BUCKETS - 1)] += 1;
        }
        out
    }
}

/// How many refreshes of the screen each frame stays, if it is ready in time.
/// `refresh` is in millihertz.
pub fn cadence(fps: u32, refresh: u32, frames: u64) -> Vec<u32> {
    let point = |frame: u64| (frame * u64::from(refresh)).div_ceil(u64::from(fps) * 1000);
    (0..frames)
        .map(|frame| (point(frame + 1) - point(frame)) as u32)
        .collect()
}

/// Frames with a clock of their own. `work` says how long each one takes.
pub fn made_up(fps: u32, frames: u64, work: impl Fn(u64) -> u64) -> Rhythm {
    let mut pace = Pace::new(0, fps);
    let mut rhythm = Rhythm::default();
    let mut now = 0;
    for frame in 0..frames {
        now = pace.due().max(now);
        rhythm.add(now, pace.begin(now));
        now += work(frame);
    }
    rhythm
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn no_error_grows() {
        for fps in [30, 40, 60] {
            let mut pace = Pace::new(12_345, fps);
            for number in 0..u64::from(fps) * 3600 {
                let now = pace.due();
                let expected = Tick {
                    number,
                    late: 0,
                    skipped: 0,
                };
                assert_eq!(pace.begin(now), expected);
            }
            // One hour later, to the nanosecond.
            assert_eq!(pace.due(), 12_345 + 3600 * SECOND);
        }
    }

    #[test]
    fn even_frames_have_no_jitter() {
        for (fps, gap) in [(30, 33_333_333), (40, 25_000_000), (60, 16_666_667)] {
            let rhythm = made_up(fps, 200, |_| 5 * MS);
            let beat = rhythm.beat(fps).unwrap();
            assert_eq!(beat.times.p50, gap);
            assert!(beat.times.most <= gap + 1 && beat.jitter <= 1, "{beat:?}");
            assert!((beat.rate - f64::from(fps)).abs() < 1e-3, "{beat:?}");
            assert_eq!((rhythm.late, rhythm.skipped), (0, 0));
        }
    }

    #[test]
    fn one_delay_stays_one_delay() {
        for (fps, skipped) in [(30, 1), (40, 1), (60, 3)] {
            let long = |frame| if frame == 50 { 70 * MS } else { 5 * MS };
            let rhythm = made_up(fps, 200, long);
            assert_eq!((rhythm.late, rhythm.skipped), (1, skipped), "{fps}");
            assert_eq!(rhythm.gaps[50], 70 * MS);
            // The next one is short, and brings the frames back to their points.
            let period = SECOND / u64::from(fps);
            let both = (skipped + 2) * period;
            assert!(rhythm.gaps[51].abs_diff(both - 70 * MS) < 5, "{fps}");
            assert!(rhythm.gaps[52].abs_diff(period) < 2);
        }
    }

    #[test]
    fn too_much_work_loses_points() {
        // 20 ms of work are too much for 60 frames per second, and fine for 40.
        let rhythm = made_up(60, 100, |_| 20 * MS);
        assert!(rhythm.skipped >= 15 && rhythm.beat(60).unwrap().rate < 50.1);
        assert_eq!(made_up(40, 100, |_| 20 * MS).late, 0);
    }

    #[test]
    fn forty_frames_are_uneven_at_sixty_hertz() {
        assert_eq!(cadence(60, 60_000, 6), [1; 6]);
        assert_eq!(cadence(30, 60_000, 6), [2; 6]);
        assert_eq!(cadence(40, 60_000, 6), [2, 1, 2, 1, 2, 1]);
        assert_eq!(cadence(40, 120_000, 6), [3; 6]);
        let sum: u32 = cadence(60, 59_940, 1000).iter().sum();
        assert_eq!(sum, 999);
    }

    #[test]
    fn each_time_is_in_its_bucket() {
        let rhythm = Rhythm {
            gaps: [0, 1_999_999, 2 * MS, 25 * MS, 500 * MS].into(),
            ..Rhythm::default()
        };
        let found = rhythm.histogram();
        assert_eq!((found[0], found[1], found[12], found[31]), (2, 1, 1, 1));
        assert_eq!(found.iter().sum::<u32>(), 5);
    }
}
