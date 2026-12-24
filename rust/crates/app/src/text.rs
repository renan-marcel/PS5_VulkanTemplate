// SPDX-License-Identifier: GPL-3.0-or-later
//! Lines of text as triangles over a picture of letters.
use crate::{Error, Result};
use alloc::vec::Vec;

/// Place, texture coordinates and color of a corner.
pub type Corner = [f32; 8];
/// Red, green and blue.
pub type Color = [f32; 3];

const FIRST: usize = b' ' as usize;
/// The letters up to `~`, and a filled square.
const LETTERS: usize = 96;
const FILLED: usize = LETTERS - 1;
/// Numbers before the letters, and numbers of each.
const HEAD: usize = 4;
const EACH: usize = 4;

/// Where the letters are in their picture. See `tools/font.py`.
pub struct Font {
    size: [f32; 2],
    line: f32,
    space: f32,
    letters: Vec<[f32; EACH]>,
}

impl Font {
    pub fn parse(file: &[u8]) -> Result<Self> {
        let wrong = Error::Data("font");
        if file.len() != (HEAD + LETTERS * EACH) * 2 {
            return Err(wrong);
        }
        let numbers: Vec<_> = (file.chunks_exact(2))
            .map(|b| f32::from(u16::from_le_bytes([b[0], b[1]])))
            .collect();
        let (head, letters) = numbers.split_at(HEAD);
        if head[..3].contains(&0.0) {
            return Err(wrong);
        }
        Ok(Self {
            size: [head[0], head[1]],
            line: head[2],
            space: head[3],
            letters: (letters.chunks_exact(EACH))
                .map(|l| [l[0], l[1], l[2], l[3]])
                .collect(),
        })
    }

    fn letter(&self, letter: char) -> [f32; EACH] {
        let place = (letter as usize).checked_sub(FIRST);
        let place = place.filter(|&place| place < FILLED);
        self.letters[place.unwrap_or(b'?' as usize - FIRST)]
    }

    /// Width of a line that is `size` high.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        let widths = text.chars().map(|letter| self.letter(letter)[3]);
        widths.sum::<f32>() * size / self.line
    }

    /// Break a text into lines that are at most `room` wide, if its words are.
    pub fn wrap<'a>(&self, text: &'a str, size: f32, room: f32) -> Vec<&'a str> {
        let mut lines = Vec::new();
        let (mut start, mut end) = (0, 0);
        for (space, _) in text.match_indices(' ').chain([(text.len(), "")]) {
            if self.width(&text[start..space], size) > room && end > start {
                lines.push(&text[start..end]);
                start = end + 1;
            }
            end = space;
        }
        lines.push(&text[start..]);
        lines
    }
}

/// Triangles for the texts of a page. Places grow to the right and down.
pub struct Page<'a> {
    pub font: &'a Font,
    pub corners: Vec<Corner>,
}

impl Page<'_> {
    fn quad(&mut self, from: [f32; 2], to: [f32; 2], look: [[f32; 2]; 2], color: Color) {
        let [r, g, b] = color;
        let corner = |right: bool, low: bool| {
            let x = if right { to[0] } else { from[0] };
            let y = if low { to[1] } else { from[1] };
            let (u, v) = (look[usize::from(right)][0], look[usize::from(low)][1]);
            [x, y, u, v, r, g, b, 1.0]
        };
        let [a, b] = [corner(true, false), corner(false, true)];
        (self.corners).extend([corner(false, false), a, b, b, a, corner(true, true)]);
    }

    /// Fill an area.
    pub fn fill(&mut self, [x, y]: [f32; 2], [width, height]: [f32; 2], color: Color) {
        let [u, v, side, _] = self.font.letters[FILLED];
        let middle = [
            (u + side / 2.0) / self.font.size[0],
            (v + side / 2.0) / self.font.size[1],
        ];
        self.quad([x, y], [x + width, y + height], [middle; 2], color);
    }

    /// Write one line that is `size` high.
    pub fn write(&mut self, [x, y]: [f32; 2], size: f32, color: Color, text: &str) {
        let Font {
            line,
            space,
            size: [across, down],
            ..
        } = *self.font;
        let scale = size / line;
        let mut x = x;
        for letter in text.chars() {
            let [u, v, width, advance] = self.font.letter(letter);
            if letter != ' ' {
                let height = line + 2.0 * space;
                let from = [x - space * scale, y - space * scale];
                let to = [from[0] + width * scale, from[1] + height * scale];
                let look = [
                    [u / across, v / down],
                    [(u + width) / across, (v + height) / down],
                ];
                self.quad(from, to, look, color);
            }
            x += advance * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &[u8] = include_bytes!("../fixtures/font.bin");

    #[test]
    fn long_lines_are_broken_between_words() {
        let font = Font::parse(FILE).unwrap();
        let text = "one two three a_word_that_is_too_long four";
        let room = font.width("one two three", 30.0);
        let lines = font.wrap(text, 30.0, room);
        assert_eq!(lines, ["one two three", "a_word_that_is_too_long", "four"]);
        assert_eq!(font.wrap("", 30.0, room), [""]);
    }

    #[test]
    fn letters_stay_inside_of_their_picture() {
        let font = Font::parse(FILE).unwrap();
        let mut page = Page {
            font: &font,
            corners: Vec::new(),
        };
        let all: alloc::string::String = (' '..='~').chain(['\u{e9}']).collect();
        page.write([10.0, 20.0], 40.0, [1.0; 3], &all);
        page.fill([0.0; 2], [5.0; 2], [1.0; 3]);
        // Spaces are not drawn, and unknown letters are.
        assert_eq!(page.corners.len(), (94 + 1 + 1) * 6);
        for corner in &page.corners {
            assert!(corner[2..4].iter().all(|c| (0.0..=1.0).contains(c)));
        }
        assert!(font.width("il", 40.0) < font.width("WM", 40.0));
        assert!(Font::parse(&FILE[1..]).is_err());
        assert!(Font::parse(&[0; (4 + 96 * 4) * 2]).is_err());
    }
}
