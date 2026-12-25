// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Error, Result, bench::Protocol};
use alloc::string::String;

/// What to run. The default is the menu, until the user leaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Name of the sample, `menu`, or `all` for one after the other.
    pub sample: Option<String>,
    /// Draw this many frames with a fixed time step, and end.
    pub frames: Option<u32>,
    /// Save the last frame of a counted run.
    pub screenshot: bool,
    /// Draw and save the moment of the original demo's pictures.
    pub reference: bool,
    /// Draw only some frames of a counted run. For slow, simulated GPUs.
    pub brief: bool,
    /// Draw 3840x2160 pixels without a display.
    pub large: bool,
    /// Measure the frames of a counted run, and log a summary.
    pub measure: bool,
    /// Also show the measurements over the picture. Never for comparisons.
    pub overlay: bool,
    /// Measure each sample like this, and save the times of every frame.
    pub benchmark: Option<Protocol>,
    /// Say when nothing goes on for this many seconds. Runs with a user do it after
    /// [`Settings::PATIENCE`].
    pub watch: Option<u32>,
    /// Compare what the GPU does with what the CPU expects, before any sample.
    /// Without a sample, end after it.
    pub check: bool,
}

impl Settings {
    /// Seconds without progress that are not normal.
    pub const PATIENCE: u32 = 2;

    /// Read a `test-run.txt`: one `sample NAME`, `frames N`, `screenshot`,
    /// `reference`, `brief`, `large`, `measure`, `overlay`, `check`,
    /// `watch SECONDS` or `benchmark [WARMUP FRAMES REPEATS]` per line. Lines that start with `#` are comments.
    pub fn parse(text: &[u8]) -> Result<Self> {
        let text = core::str::from_utf8(text).map_err(|_| Error::Data("test run is not text"))?;
        let mut settings = Self::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match line.split_once(' ').unwrap_or((line, "")) {
                ("sample", name) if !name.is_empty() => settings.sample = Some(name.trim().into()),
                ("frames", count) => match count.trim().parse() {
                    Ok(count) if count > 0 => settings.frames = Some(count),
                    _ => return Err(Error::Data("frames of the test run")),
                },
                ("screenshot", "") => settings.screenshot = true,
                ("reference", "") => settings.reference = true,
                ("brief", "") => settings.brief = true,
                ("large", "") => settings.large = true,
                ("measure", "") => settings.measure = true,
                ("benchmark", length) => match Protocol::parse(length) {
                    None => return Err(Error::Data("length of the benchmark")),
                    protocol => settings.benchmark = protocol,
                },
                ("overlay", "") => settings.overlay = true,
                ("watch", seconds) => match seconds.trim().parse() {
                    Ok(seconds) if seconds > 0 => settings.watch = Some(seconds),
                    _ => return Err(Error::Data("seconds of the watch")),
                },
                ("check", "") => settings.check = true,
                _ => return Err(Error::Data("line of the test run")),
            }
        }
        if settings.screenshot && settings.frames.is_none() {
            return Err(Error::Data("screenshot without frames"));
        }
        let other = settings.reference || settings.frames.is_some();
        if settings.benchmark.is_some() && (other || settings.brief) {
            return Err(Error::Data("benchmark with another length"));
        }
        if settings.reference && settings.frames.is_some() {
            return Err(Error::Data("reference with frames"));
        }
        if settings.sample.as_deref() == Some("all") && !settings.counted() {
            return Err(Error::Data("all samples without an end"));
        }
        if settings.brief && !settings.counted() {
            return Err(Error::Data("brief without an end"));
        }
        if settings.measure && !settings.counted() {
            return Err(Error::Data("measure without an end"));
        }
        if settings.overlay && !settings.measure {
            return Err(Error::Data("overlay without measure"));
        }
        Ok(settings)
    }

    /// Seconds without progress after which the log says so.
    pub fn patience(&self) -> Option<u32> {
        let user = (!self.counted()).then_some(Self::PATIENCE);
        self.watch.or(user)
    }

    /// Whether the run ends by itself.
    pub fn counted(&self) -> bool {
        self.reference || self.frames.is_some() || self.benchmark.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runs_are_parsed() {
        let full = b"# comment\r\nsample foundation\r\nframes 300\n\nscreenshot\n";
        assert_eq!(
            Settings::parse(full),
            Ok(Settings {
                sample: Some("foundation".into()),
                frames: Some(300),
                screenshot: true,
                ..Settings::default()
            })
        );
        let all = Settings::parse(b"sample all\nreference").unwrap();
        assert!(all.counted() && all.reference);
        let bench = Settings::parse(b"sample all\nbenchmark 1 2 3").unwrap();
        assert!(bench.counted());
        assert_eq!(bench.benchmark.map(Protocol::length), Some(3));
        assert_eq!(Settings::parse(b""), Ok(Settings::default()));
        assert_eq!(Settings::default().patience(), Some(Settings::PATIENCE));
        assert_eq!(all.patience(), None);
        let watched = Settings::parse(b"sample all\nreference\nwatch 5").unwrap();
        assert_eq!(watched.patience(), Some(5));
        for wrong in [
            &b"frames 0"[..],
            b"frames x",
            b"watch",
            b"watch 0",
            b"frames",
            b"sample",
            b"screenshot",
            b"reference\nframes 3",
            b"sample all",
            b"brief",
            b"measure",
            b"benchmark 1",
            b"benchmark\nreference",
            b"benchmark\nbrief",
            b"frames 3\noverlay",
            b"other",
            b"\xff",
        ] {
            assert!(Settings::parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
