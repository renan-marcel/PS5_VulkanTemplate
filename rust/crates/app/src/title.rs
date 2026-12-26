// SPDX-License-Identifier: GPL-3.0-or-later
//! What the user chose for the whole title: its look, and what is over the samples.
use crate::{Platform, ui};
use alloc::format;
use kit::ui::theme::{Theme, themes};

const FILE: &str = "title-settings.txt";

/// Choices that stay after the title ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Title {
    /// Place of the theme in the kit's list.
    pub theme: usize,
    /// Show how many frames there are in a second, everywhere.
    pub rate: bool,
    /// Samples start with their window open.
    pub window: bool,
}

impl Default for Title {
    fn default() -> Self {
        let own = ui::theme().id;
        let theme = themes().iter().position(|theme| theme.id == own);
        Self {
            theme: theme.unwrap_or(0),
            rate: false,
            window: true,
        }
    }
}

impl Title {
    pub fn theme(&self) -> &'static Theme {
        &themes()[self.theme.min(themes().len() - 1)]
    }

    /// Lines that mean nothing change nothing.
    fn parse(text: &str) -> Self {
        let mut title = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.trim().split_once(' ')) {
            let on = match value {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            match (name, on) {
                ("theme", _) => {
                    let found = themes().iter().position(|theme| theme.id == value);
                    title.theme = found.unwrap_or(title.theme);
                }
                ("fps", Some(on)) => title.rate = on,
                ("window", Some(on)) => title.window = on,
                _ => {}
            }
        }
        title
    }

    /// For a test run that shows everything, in this theme.
    pub fn shown(theme: &str) -> Self {
        Self::parse(&format!("theme {theme}\nfps on"))
    }

    pub fn load(platform: &dyn Platform) -> Self {
        let file = platform.read(FILE).unwrap_or_default();
        Self::parse(core::str::from_utf8(&file).unwrap_or_default())
    }

    pub fn save(&self, platform: &dyn Platform) {
        let word = |on| if on { "on" } else { "off" };
        let (theme, rate, window) = (self.theme().id, word(self.rate), word(self.window));
        let text = format!("theme {theme}\nfps {rate}\nwindow {window}\n");
        if !platform.write(FILE, text.as_bytes()) {
            platform.log(format_args!("cannot write {FILE}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use core::{cell::RefCell, fmt};

    #[derive(Default)]
    struct Disk(RefCell<String>);

    impl Platform for Disk {
        fn log(&self, _: fmt::Arguments<'_>) {}

        fn now(&self) -> u64 {
            0
        }

        fn read(&self, path: &str) -> Option<alloc::vec::Vec<u8>> {
            (path == FILE).then(|| self.0.borrow().as_bytes().into())
        }

        fn write(&self, path: &str, bytes: &[u8]) -> bool {
            *self.0.borrow_mut() = String::from_utf8_lossy(bytes).into();
            path == FILE
        }

        fn pad(&self, _: &mut [crate::input::PadSample]) -> usize {
            0
        }
    }

    #[test]
    fn choices_come_back() {
        let disk = Disk::default();
        assert_eq!(Title::load(&disk), Title::default());
        let title = Title {
            theme: 7,
            rate: true,
            window: false,
        };
        title.save(&disk);
        assert_eq!(Title::load(&disk), title);
        assert_eq!(title.theme().id, themes()[7].id);
    }

    #[test]
    fn damaged_files_are_the_default() {
        let known = Title::default();
        assert_eq!(known.theme().id, ui::theme().id);
        for text in ["", "theme", "theme none\nfps yes\n\0 on", "music/a.ogg"] {
            assert_eq!(Title::parse(text), known);
        }
        assert!(Title::parse("junk\nfps on").rate);
    }
}
