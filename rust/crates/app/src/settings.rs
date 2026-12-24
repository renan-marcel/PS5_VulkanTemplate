// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Error, Result};
use alloc::string::String;

/// What to run. The default is the first sample until the user leaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Name of the sample.
    pub sample: Option<String>,
    /// Draw this many frames with a fixed time step, and end.
    pub frames: Option<u32>,
    /// Save the last frame of a counted run.
    pub screenshot: bool,
}

impl Settings {
    /// Read a `test-run.txt`: one `sample NAME`, `frames N` or `screenshot`
    /// per line. Lines that start with `#` are comments.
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
                _ => return Err(Error::Data("line of the test run")),
            }
        }
        if settings.screenshot && settings.frames.is_none() {
            return Err(Error::Data("screenshot without frames"));
        }
        Ok(settings)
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
            })
        );
        assert_eq!(Settings::parse(b""), Ok(Settings::default()));
        for wrong in [
            &b"frames 0"[..],
            b"frames x",
            b"frames",
            b"sample",
            b"screenshot",
            b"other",
            b"\xff",
        ] {
            assert!(Settings::parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
