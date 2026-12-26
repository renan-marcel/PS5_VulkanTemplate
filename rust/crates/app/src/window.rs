// SPDX-License-Identifier: GPL-3.0-or-later
//! The window over a sample: what runs, how fast, and the sample's settings.
//!
//! Up and down choose a row, left and right change it, Cross uses it, and Circle
//! gives the buttons back to the sample. The touchpad hides the window. Until a row
//! is chosen, every other button is the sample's.
use crate::{
    Context, Result, Sample,
    input::{Input, button},
    title::Title,
    ui::{Layer, Paint, face},
};
use alloc::{format, rc::Rc, string::String, vec::Vec};
use kit::{
    gfx::{
        draw_list::{DrawList, Rect, mix},
        font::Align,
    },
    ui::{
        fonts::{FontRef, text},
        theme::Theme,
    },
};
use ps5_vulkan::{Recording, vk};

/// Seconds until a held direction repeats, and between repetitions.
const REPEAT: [f32; 2] = [0.4, 0.09];
/// How long the frames are counted for the numbers.
const COUNTED: f32 = 0.5;

const TITLE: &str = "Vulkan Rust Samples";
/// Distance to the edges of a screen of 1920 by 1080.
const EDGE: f32 = 20.0;
const PAD: f32 = 14.0;
const BAR: f32 = 32.0;
const ROW: f32 = 29.0;
const SIZE: f32 = 18.0;
const LEAST: f32 = 300.0;
/// Between a label and its value.
const GAP: f32 = 28.0;
const BOX: f32 = 18.0;
const HINT: &str = "Up, down: choose   Touchpad: hide";

/// Where the window is, so that it covers nothing important.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    /// For pages of text, which start at the top left.
    BottomRight,
    /// Nowhere until the user asks for it. Then it is at the bottom right.
    Hidden,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Switch(bool),
    /// What is chosen, and the longest choice.
    Choice(String, String),
    Action,
    /// Only for reading.
    Fact(String),
}

struct Line {
    label: String,
    value: Value,
}

/// The settings of a sample. It describes them again in every frame, and gets the
/// new values at once.
#[derive(Default)]
pub struct Rows {
    lines: Vec<Line>,
    /// The chosen one, among those that can be changed.
    chosen: Option<usize>,
    /// How many of those there were so far.
    count: usize,
    /// What the user does with the chosen one.
    step: i32,
    used: bool,
}

impl Rows {
    /// Add a row that can be changed, and tell what the user does with it.
    fn row(&mut self) -> (i32, bool) {
        let here = self.chosen == Some(self.count);
        self.count += 1;
        if here {
            (self.step, self.used)
        } else {
            (0, false)
        }
    }

    fn line(&mut self, label: &str, value: Value) {
        let label = label.into();
        self.lines.push(Line { label, value });
    }

    /// Something that is on or off. Returns whether it changed.
    pub fn switch(&mut self, label: &str, on: &mut bool) -> bool {
        let (step, used) = self.row();
        let changed = step != 0 || used;
        *on ^= changed;
        self.line(label, Value::Switch(*on));
        changed
    }

    /// One of some names, by its place. Returns whether it changed.
    pub fn choice(&mut self, label: &str, at: &mut usize, names: &[impl AsRef<str>]) -> bool {
        let (step, used) = self.row();
        let step = if used { 1 } else { step };
        let count = names.len().max(1);
        let next = (*at as i32 + step).rem_euclid(count as i32) as usize;
        let changed = next != *at;
        *at = next;
        let name = |name: &dyn AsRef<str>| String::from(name.as_ref());
        let longest = names.iter().max_by_key(|name| name.as_ref().len());
        let shown = names.get(next).map(|n| name(n)).unwrap_or_default();
        let longest = longest.map(|n| name(n)).unwrap_or_default();
        self.line(label, Value::Choice(shown, longest));
        changed
    }

    /// One of some values with names. Returns whether it changed.
    pub fn pick<T: Copy + PartialEq>(
        &mut self,
        label: &str,
        value: &mut T,
        names: &[(T, &str)],
    ) -> bool {
        let known = names.iter().position(|(own, _)| own == value);
        let mut at = known.unwrap_or(0);
        let words: Vec<_> = names.iter().map(|(_, name)| *name).collect();
        let changed = self.choice(label, &mut at, &words);
        if changed && let Some(&(new, _)) = names.get(at) {
            *value = new;
        }
        changed
    }

    /// A number between two others. Returns whether it changed.
    pub fn number(
        &mut self,
        label: &str,
        value: &mut f32,
        [low, high]: [f32; 2],
        step: f32,
    ) -> bool {
        let (steps, _) = self.row();
        let old = *value;
        if steps != 0 {
            *value = (old + steps as f32 * step).clamp(low, high);
        }
        let digits = [1.0, 0.1]
            .iter()
            .filter(|&&size| step < size * 0.99)
            .count();
        let write = |value: f32| format!("{value:.digits$}");
        self.line(label, Value::Choice(write(*value), write(high)));
        *value != old
    }

    /// Something to do. Returns whether the user wants it now.
    pub fn action(&mut self, label: &str) -> bool {
        let (_, used) = self.row();
        self.line(label, Value::Action);
        used
    }

    /// Something to know.
    pub fn fact(&mut self, label: &str, value: &str) {
        self.line(label, Value::Fact(value.into()));
    }
}

/// How often a held button counts.
#[derive(Default)]
struct Held {
    button: u32,
    wait: f32,
}

impl Held {
    /// The one of these buttons that counts in this frame, or zero.
    fn step(&mut self, input: &Input, buttons: u32, seconds: f32) -> u32 {
        let pressed = input.pressed & buttons;
        if pressed != 0 {
            // Only one at a time.
            self.button = 1 << pressed.trailing_zeros();
            self.wait = REPEAT[0];
            return self.button;
        }
        if input.held & self.button & buttons == 0 {
            self.button = 0;
            return 0;
        }
        self.wait -= seconds;
        if self.wait > 0.0 {
            return 0;
        }
        self.wait += REPEAT[1];
        self.button
    }
}

/// The window, and the number of frames in a second. One serves all samples.
pub struct Window {
    paint: Paint,
    words: FontRef,
    numbers: FontRef,
    list: DrawList,
    rows: Rows,
    held: Held,
    /// Whether this sample may have a window.
    allowed: bool,
    shown: bool,
    corner: Corner,
    /// The sample, the GPU, and the screen.
    about: [String; 3],
    /// Seconds and frames since the last count, and its result.
    count: (f32, u32),
    rate: Option<f32>,
}

impl Window {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let faces = [
            face(context, "inter-semibold")?,
            face(context, "dejavu-sans-mono")?,
        ];
        let fonts = faces.each_ref().map(Rc::as_ref);
        // Its pass has no depth buffer.
        let paint = Paint::new(context, vk::Format::UNDEFINED, &fonts, [1; 2], &[])?;
        let [words, numbers] = [0, 1].map(|slot| FontRef {
            font: faces[slot].clone(),
            texture: Paint::font(slot),
        });
        let gpu = context.device.properties();
        let name = gpu
            .device_name_as_c_str()
            .map(|name| name.to_string_lossy());
        let version = gpu.api_version;
        let (major, minor) = (
            vk::api_version_major(version),
            vk::api_version_minor(version),
        );
        let vk::Extent2D { width, height } = context.extent;
        Ok(Self {
            paint,
            words,
            numbers,
            list: DrawList::default(),
            rows: Rows::default(),
            held: Held::default(),
            allowed: false,
            shown: false,
            corner: Corner::TopLeft,
            about: [
                String::new(),
                name.map_or_else(|_| "GPU".into(), Into::into),
                format!("Vulkan {major}.{minor}, {width} x {height}"),
            ],
            count: (0.0, 0),
            rate: None,
        })
    }

    /// Start with another sample. Without a corner it has only the rate.
    pub fn open(&mut self, name: &str, corner: Option<Corner>, title: &Title) {
        (self.rows, self.held) = Default::default();
        self.allowed = corner.is_some();
        self.corner = corner.unwrap_or(Corner::Hidden);
        self.shown = self.allowed && title.window && self.corner != Corner::Hidden;
        self.about[0] = name.into();
        (self.count, self.rate) = ((0.0, 0), None);
    }

    /// Take the user's buttons for the window, let the sample change its settings,
    /// and return what is left for the sample.
    pub fn step(
        &mut self,
        input: &Input,
        seconds: f32,
        sample: &mut dyn Sample,
        title: &mut Title,
    ) -> Input {
        let (time, frames) = (self.count.0 + seconds, self.count.1 + 1);
        self.count = (time, frames);
        if time >= COUNTED {
            (self.count, self.rate) = ((0.0, 0), Some(frames as f32 / time));
        }
        if self.allowed && input.pressed(button::TOUCHPAD) {
            self.shown = !self.shown;
            self.rows.chosen = None;
        }
        let mut left = *input;
        self.rows.lines.clear();
        if !self.shown {
            return left;
        }
        let ways = button::UP | button::DOWN;
        let sides = button::LEFT | button::RIGHT;
        let mut taken = ways;
        if self.rows.chosen.is_some() {
            taken |= sides | button::CROSS | button::CIRCLE;
        }
        let way = self.held.step(input, taken & (ways | sides), seconds);
        let rows = &mut self.rows;
        let last = rows.count.max(1) - 1;
        if input.pressed & taken & button::CIRCLE != 0 {
            rows.chosen = None;
        } else if way == button::DOWN {
            let next = rows.chosen.map_or(0, |at| at + 1);
            rows.chosen = Some(if next > last { 0 } else { next });
        } else if way == button::UP {
            let next = rows
                .chosen
                .map_or(last, |at| at.checked_sub(1).unwrap_or(last));
            rows.chosen = Some(next);
        }
        rows.step = i32::from(way == button::RIGHT) - i32::from(way == button::LEFT);
        rows.used = input.pressed & taken & button::CROSS != 0;
        rows.count = 0;
        sample.settings(rows);
        rows.switch("Show FPS", &mut title.rate);
        // A setting may take others away.
        rows.chosen = rows.chosen.map(|at| at.min(rows.count - 1));
        left.pressed &= !taken;
        left.held &= !taken;
        left
    }

    /// Whether there is anything to draw.
    pub fn visible(&self, title: &Title) -> bool {
        self.shown || title.rate
    }

    /// The widths of a value and of everything around it.
    fn width(&self, value: &Value) -> f32 {
        let words = |text: &str| self.words.measure(text, SIZE, 0.0);
        match value {
            Value::Switch(_) => BOX,
            Value::Choice(now, longest) => words(now).max(words(longest)) + 48.0,
            Value::Action => 0.0,
            Value::Fact(text) => words(text),
        }
    }

    fn write(&self, theme: &Theme) {
        let (list, font) = (&self.list, &self.words);
        let word = |label: &str, x, y, color| {
            text(list, font, label, x, y, SIZE, color, Align::Left, 0.0);
        };
        let rate = match self.rate {
            Some(rate) => format!("{:.2} ms/frame ({rate:.0} fps)", 1000.0 / rate),
            None => "measuring".into(),
        };
        let measure = |text: &str| font.measure(text, SIZE, 0.0);
        let mut wide = LEAST.max(font.measure(HINT, SIZE - 4.0, 0.0));
        for line in self.about.iter().chain([&rate]) {
            wide = wide.max(measure(line));
        }
        for line in &self.rows.lines {
            wide = wide.max(measure(&line.label) + GAP + self.width(&line.value));
        }
        let wide = wide + 2.0 * PAD;
        let count = (self.about.len() + 1 + self.rows.lines.len()) as f32;
        let high = BAR + PAD * 2.0 + ROW * (count + 1.0) + 6.0;
        let (x, y) = match self.corner {
            Corner::TopLeft => (EDGE, EDGE),
            _ => (1920.0 - EDGE - wide, 1080.0 - EDGE - high),
        };
        let whole = Rect::new(x, y, wide, high);
        let round = theme.radius_card.min(10.0);
        let line = theme.border.max(1.0);
        let ground = theme.surface.with_alpha(0.94);
        list.bordered_rect(whole, round, ground, line, theme.outline);
        let bar = Rect::new(x, y, wide, BAR).inset(line);
        let color = mix(theme.surface_high, theme.primary, 0.2);
        list.rounded_rect(bar, (round - line).max(0.0), color);
        let (left, right) = (x + PAD, x + wide - PAD);
        word(TITLE, left, y + 22.0, theme.text);
        let mut y = y + BAR + PAD + SIZE;
        for (at, line) in self.about.iter().chain([&rate]).enumerate() {
            let color = if at == 0 {
                theme.text
            } else {
                theme.text_muted
            };
            word(line, left, y, color);
            y += ROW;
        }
        y += 6.0;
        let mut place = 0;
        for line in &self.rows.lines {
            let fact = matches!(line.value, Value::Fact(_));
            let chosen = !fact && self.rows.chosen == Some(place);
            place += usize::from(!fact);
            if chosen {
                let row = Rect::new(x + 6.0, y - 21.0, wide - 12.0, ROW - 1.0);
                let color = mix(theme.surface_high, theme.accent, 0.35);
                list.rounded_rect(row, theme.radius.min(6.0), color);
            }
            if line.value == Value::Action {
                let wide = measure(&line.label) + 20.0;
                let body = Rect::new(left, y - 19.0, wide, ROW - 5.0);
                let color = mix(theme.surface_high, theme.primary, 0.35);
                list.rounded_rect(body, theme.radius.min(4.0), color);
                word(&line.label, left + 10.0, y, theme.text);
            } else {
                word(&line.label, left, y, theme.text);
            }
            self.write_value(&line.value, chosen, right, y, theme);
            y += ROW;
        }
        let (size, color) = (SIZE - 4.0, theme.text_muted);
        text(
            list,
            font,
            HINT,
            left,
            y + 2.0,
            size,
            color,
            Align::Left,
            0.0,
        );
    }

    /// A value whose right end is at `right`.
    fn write_value(&self, value: &Value, chosen: bool, right: f32, y: f32, theme: &Theme) {
        let (list, font) = (&self.list, &self.words);
        let middle = y - SIZE * 0.36;
        let round = theme.radius.min(4.0);
        match value {
            Value::Switch(on) => {
                let mark = Rect::new(right - BOX, middle - BOX * 0.5, BOX, BOX);
                let body = if *on {
                    theme.accent
                } else {
                    theme.surface_high
                };
                list.bordered_rect(mark, round, body, 1.5, theme.text_muted);
                if *on {
                    let ink = theme.surface;
                    let (x, y) = (mark.x, mark.y);
                    list.line(x + 4.0, y + 9.5, x + 7.5, y + 13.0, 2.5, ink);
                    list.line(x + 7.5, y + 13.0, x + 14.0, y + 5.0, 2.5, ink);
                }
            }
            Value::Choice(now, _) => {
                let wide = self.width(value);
                let frame = Rect::new(right - wide, y - 19.0, wide, ROW - 5.0);
                list.rounded_rect(frame, round, theme.surface_high);
                let (x, ink) = (frame.cx(), theme.text);
                text(list, font, now, x, y, SIZE, ink, Align::Center, 0.0);
                let ink = if chosen {
                    theme.accent
                } else {
                    theme.text_muted
                };
                for (x, way) in [(frame.x + 12.0, 1.0), (right - 12.0, -1.0)] {
                    let tip = x - way * 3.0;
                    list.line(tip + way * 5.0, middle - 5.0, tip, middle, 2.0, ink);
                    list.line(tip, middle, tip + way * 5.0, middle + 5.0, 2.0, ink);
                }
            }
            Value::Action => {}
            Value::Fact(words) => {
                let ink = theme.text_muted;
                text(list, font, words, right, y, SIZE, ink, Align::Right, 0.0);
            }
        }
    }

    /// Record what the next [`Window::draw`] shows.
    ///
    /// # Safety
    /// As for [`Sample::prepare`].
    pub unsafe fn prepare(
        &mut self,
        frame: &mut Recording,
        slot: usize,
        title: &Title,
    ) -> Result<()> {
        let theme = title.theme();
        self.list.clear();
        if self.shown {
            self.write(theme);
        }
        if title.rate {
            let rate = match self.rate {
                Some(rate) => format!("{rate:.0} FPS"),
                None => "-- FPS".into(),
            };
            let wide = self.numbers.measure("000 FPS", 20.0, 0.0) + 20.0;
            // Above the measurements, which can be shown too.
            let plate = Rect::new(1920.0 - 8.0 - wide, 6.0, wide, 29.0);
            let ground = theme.surface.with_alpha(0.85);
            self.list.rounded_rect(plate, theme.radius.min(8.0), ground);
            let (font, right) = (&self.numbers, plate.x + wide - 10.0);
            let (list, ink) = (&self.list, theme.text);
            text(list, font, &rate, right, 28.0, 20.0, ink, Align::Right, 0.0);
        }
        unsafe { self.paint.prepare(frame, slot, &[Layer::List(&self.list)]) }
    }

    /// Draw it.
    ///
    /// # Safety
    /// Inside a pass over the screen without a depth buffer, after
    /// [`Window::prepare`] with the same slot.
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize) {
        unsafe { self.paint.draw(frame, slot) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(chosen: usize, step: i32, used: bool) -> Rows {
        Rows {
            chosen: Some(chosen),
            step,
            used,
            ..Rows::default()
        }
    }

    #[test]
    fn only_the_chosen_row_changes() {
        let mut values = [false; 3];
        let mut found = rows(1, 0, true);
        for value in &mut values {
            found.switch("a", value);
            found.fact("b", "c");
        }
        assert_eq!(values, [false, true, false]);
        assert_eq!((found.count, found.lines.len()), (3, 6));
    }

    #[test]
    fn choices_go_around() {
        let names = ["one", "two", "three"];
        for (from, step, used, to) in [
            (0, 1, false, 1),
            (2, 1, false, 0),
            (0, -1, false, 2),
            (1, 0, true, 2),
            (1, 0, false, 1),
        ] {
            let mut at = from;
            let changed = rows(0, step, used).choice("a", &mut at, &names);
            assert_eq!((at, changed), (to, from != to));
        }
        // A value that has no name stays until the user changes it.
        let mut value = 9;
        assert!(!rows(0, 0, false).pick("a", &mut value, &[(1, "one"), (2, "two")]));
        assert_eq!(value, 9);
        assert!(rows(0, 1, false).pick("a", &mut value, &[(1, "one"), (2, "two")]));
        assert_eq!(value, 2);
    }

    #[test]
    fn numbers_stay_between_their_limits() {
        let mut value = 0.95;
        assert!(rows(0, 1, false).number("a", &mut value, [0.0, 1.0], 0.1));
        assert_eq!(value, 1.0);
        let mut last = rows(0, 1, false);
        assert!(!last.number("a", &mut value, [0.0, 1.0], 0.1));
        let written = |step: f32| {
            let mut found = rows(9, 0, false);
            found.number("a", &mut 1.0, [0.0, 2.0], step);
            match &found.lines[0].value {
                Value::Choice(now, _) => now.clone(),
                _ => String::new(),
            }
        };
        assert_eq!(
            [1.0, 0.5, 0.1, 0.01].map(written),
            ["1", "1.0", "1.0", "1.00"]
        );
    }

    #[test]
    fn held_buttons_repeat() {
        let mut held = Held::default();
        let press = Input {
            pressed: button::DOWN,
            held: button::DOWN,
            ..Input::default()
        };
        let hold = Input {
            pressed: 0,
            ..press
        };
        let mut times = u32::from(held.step(&press, button::DOWN, 0.01) != 0);
        for _ in 0..60 {
            times += u32::from(held.step(&hold, button::DOWN, 0.01) != 0);
        }
        // At once, after the wait, and twice more.
        assert_eq!(times, 4);
        assert_eq!(held.step(&Input::default(), button::DOWN, 1.0), 0);
    }
}
