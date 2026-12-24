// SPDX-License-Identifier: GPL-3.0-or-later
//! A decoder of OGG Vorbis songs, written from the format's specification.
//!
//! It plays one stream of one or two channels from its start to its end. A
//! damaged file is refused or sounds wrong, but never stops the program.
use crate::math::Math;
use alloc::{vec, vec::Vec};
use core::f32::consts::{FRAC_PI_2, PI};

type Refused = &'static str;

/// The most numbers that the vectors of a file may have.
const MOST_NUMBERS: usize = 1 << 22;
/// Codes up to this long are found in a table.
const SHORT: u32 = 10;

/// The packets of the first stream of an OGG file.
struct Packets {
    file: Vec<u8>,
    /// Where the next page starts.
    page: usize,
    /// Where the next segment starts, and the lengths of those left in the page.
    data: usize,
    segments: core::ops::Range<usize>,
    stream: Option<[u8; 4]>,
}

/// A page: its stream, its length in samples so far, and its segment lengths.
struct Page {
    stream: [u8; 4],
    position: u64,
    segments: core::ops::Range<usize>,
    end: usize,
}

fn page(file: &[u8], at: usize) -> Option<Page> {
    let head = file.get(at..at.checked_add(27)?)?;
    if &head[..5] != b"OggS\0" {
        return None;
    }
    let segments = at + 27..at + 27 + usize::from(head[26]);
    let lengths = file.get(segments.clone())?;
    let size: usize = lengths.iter().map(|&n| usize::from(n)).sum();
    Some(Page {
        stream: head[14..18].try_into().ok()?,
        position: u64::from_le_bytes(head[6..14].try_into().ok()?),
        end: segments.end + size,
        segments,
    })
}

impl Packets {
    fn new(file: Vec<u8>) -> Self {
        Self {
            file,
            page: 0,
            data: 0,
            segments: 0..0,
            stream: None,
        }
    }

    /// The length of the stream in samples, from its last page.
    fn length(&self) -> u64 {
        let (mut at, mut length) = (0, 0);
        while let Some(page) = page(&self.file, at) {
            at = page.end;
            // This number means that no packet ends in the page.
            if self.stream == Some(page.stream) && page.position != u64::MAX {
                length = page.position;
            }
        }
        length
    }

    /// Puts the next packet in `packet`. Returns whether there was one.
    fn next(&mut self, packet: &mut Vec<u8>) -> bool {
        packet.clear();
        loop {
            let Some(segment) = self.segments.next() else {
                let Some(page) = page(&self.file, self.page) else {
                    return false;
                };
                self.page = page.end;
                if *self.stream.get_or_insert(page.stream) == page.stream {
                    self.data = page.segments.end;
                    self.segments = page.segments;
                }
                continue;
            };
            let size = usize::from(self.file[segment]);
            let Some(bytes) = self.file.get(self.data..self.data + size) else {
                return false;
            };
            packet.extend_from_slice(bytes);
            self.data += size;
            // A full segment means that the packet goes on.
            if size < 255 {
                return true;
            }
        }
    }
}

/// Reads a packet from the lowest bit of each byte.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// At least 32 bits from here on, zeros after the end.
    fn peek(&self) -> u32 {
        let rest = self.bytes.get(self.at / 8..).unwrap_or_default();
        let mut bytes = [0; 8];
        match rest.first_chunk() {
            Some(whole) => bytes = *whole,
            None => bytes[..rest.len()].copy_from_slice(rest),
        }
        (u64::from_le_bytes(bytes) >> (self.at % 8)) as u32
    }

    /// Whether more was read than there is.
    fn ended(&self) -> bool {
        self.at > self.bytes.len() * 8
    }

    /// The next number, of up to 32 bits.
    fn read(&mut self, bits: u32) -> u32 {
        let value = u64::from(self.peek()) & ((1 << bits) - 1);
        self.at += bits as usize;
        value as u32
    }

    fn size(&mut self, bits: u32) -> usize {
        self.read(bits) as usize
    }

    fn flag(&mut self) -> bool {
        self.read(1) == 1
    }
}

/// The bits that a number needs.
fn width(number: usize) -> u32 {
    usize::BITS - number.leading_zeros()
}

/// A number in the format's own notation.
fn unpack(bits: u32) -> f32 {
    let size = f64::from(bits & 0x1f_ffff);
    let power = (bits >> 21 & 0x3ff) as i32 - 788;
    let value = libm::ldexp(size, power) as f32;
    if bits >> 31 == 1 { -value } else { value }
}

/// Entries that codes of different lengths stand for, and their vectors.
struct Book {
    dimensions: usize,
    /// By the next bits: the entry, and the length of its code or 0.
    short: Vec<(u32, u8)>,
    /// The codes from their first bit down, in order, with entry and length.
    codes: Vec<(u32, u32, u8)>,
    /// The vectors of the entries, if it has them.
    vectors: Vec<f32>,
}

impl Book {
    fn read(bits: &mut Bits<'_>, room: &mut usize) -> Result<Self, Refused> {
        if bits.read(24) != 0x56_4342 {
            return Err("a codebook does not start with its mark");
        }
        let dimensions = bits.size(16);
        let entries = bits.size(24);
        if dimensions == 0 || entries == 0 {
            return Err("an empty codebook");
        }
        let mut lengths = Vec::new();
        if bits.flag() {
            let mut length = bits.read(5) + 1;
            while lengths.len() < entries {
                let left = entries - lengths.len();
                let count = bits.size(width(left));
                if count > left || length > 32 {
                    return Err("a codebook with wrong lengths");
                }
                lengths.resize(lengths.len() + count, length as u8);
                length += 1;
            }
        } else {
            let sparse = bits.flag();
            for _ in 0..entries {
                let used = !sparse || bits.flag();
                lengths.push(if used { bits.read(5) as u8 + 1 } else { 0 });
                if bits.ended() {
                    return Err("the setup ends early");
                }
            }
        }
        let codes = Self::codes(&lengths)?;
        let mut short = vec![(0, 0); 1 << SHORT];
        for &(code, entry, length) in &codes {
            if u32::from(length) <= SHORT {
                let first = code.reverse_bits() as usize;
                for place in short[first..].iter_mut().step_by(1 << length) {
                    *place = (entry, length);
                }
            }
        }
        let vectors = Self::vectors(bits, dimensions, entries, room)?;
        Ok(Self {
            dimensions,
            short,
            codes,
            vectors,
        })
    }

    /// Gives each entry the first free code of its length.
    fn codes(lengths: &[u8]) -> Result<Vec<(u32, u32, u8)>, Refused> {
        // The free code of each length, with its first bit on top.
        let mut free = [None; 33];
        free[0] = Some(0_u32);
        let mut codes = Vec::new();
        for (entry, &length) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            let size = usize::from(length);
            let Some(from) = (0..=size).rev().find(|&l| free[l].is_some()) else {
                return Err("a codebook with too many codes");
            };
            let code = free[from].take().unwrap_or_default();
            for longer in from + 1..=size {
                free[longer] = Some(code | 1 << (32 - longer));
            }
            codes.push((code, entry as u32, length));
        }
        codes.sort_unstable();
        Ok(codes)
    }

    fn vectors(
        bits: &mut Bits<'_>,
        dimensions: usize,
        entries: usize,
        room: &mut usize,
    ) -> Result<Vec<f32>, Refused> {
        let kind = bits.read(4);
        if kind == 0 {
            return Ok(Vec::new());
        }
        let numbers = dimensions.saturating_mul(entries);
        if kind > 2 || numbers > *room {
            return Err("a codebook with vectors of an unknown kind or too many");
        }
        *room -= numbers;
        let least = unpack(bits.read(32));
        let step = unpack(bits.read(32));
        let value_bits = bits.read(4) + 1;
        let adds_up = bits.flag();
        // The first kind has a grid with this many values on each side.
        let side = match kind {
            1 => (1..=entries)
                .take_while(|side| {
                    let points = (0..dimensions).try_fold(1_usize, |n, _| {
                        n.checked_mul(*side).filter(|n| *n <= entries)
                    });
                    points.is_some() && (*side == 1 || dimensions < 64)
                })
                .last()
                .unwrap_or(1),
            _ => numbers,
        };
        let values: Vec<_> = (0..side)
            .map(|_| bits.read(value_bits) as f32 * step + least)
            .collect();
        let mut vectors = Vec::with_capacity(numbers);
        for entry in 0..entries {
            let (mut last, mut rest) = (0.0, entry);
            for place in 0..dimensions {
                let value = match kind {
                    1 => values[rest % side],
                    _ => values[entry * dimensions + place],
                };
                rest /= side;
                vectors.push(value + last);
                if adds_up {
                    last += value;
                }
            }
        }
        Ok(vectors)
    }

    /// The entry of the next code, or nothing at the end of the packet.
    fn decode(&self, bits: &mut Bits<'_>) -> Option<usize> {
        let next = bits.peek();
        let (mut entry, mut length) = self.short[next as usize & ((1 << SHORT) - 1)];
        if length == 0 {
            let next = next.reverse_bits();
            let after = self.codes.partition_point(|(code, ..)| *code <= next);
            let code;
            (code, entry, length) = *self.codes.get(after.checked_sub(1)?)?;
            if u64::from(next ^ code) >> (32 - length) != 0 {
                return None;
            }
        }
        bits.at += usize::from(length);
        (!bits.ended()).then_some(entry as usize)
    }

    fn vector(&self, bits: &mut Bits<'_>) -> Option<&[f32]> {
        let start = self.decode(bits)? * self.dimensions;
        self.vectors.get(start..start + self.dimensions)
    }
}

/// A group of points of a floor.
struct Class {
    size: usize,
    /// Bits that choose the book of a point, and the book that has them.
    choice_bits: u32,
    chooser: usize,
    books: Vec<Option<usize>>,
}

/// The rough shape of a spectrum: lines between points.
struct Floor {
    /// The class of each group of points.
    groups: Vec<usize>,
    classes: Vec<Class>,
    /// A step of a height, in steps of the table of volumes.
    multiplier: i32,
    /// Where the points are, as the file has them.
    places: Vec<i32>,
    /// The points from left to right.
    order: Vec<usize>,
    /// The nearest earlier points at the left and right of each, from the third.
    neighbors: Vec<[usize; 2]>,
}

/// The height at `x` of the line between two points.
fn height(x: i32, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2]) -> i32 {
    let rise = (y1 - y0).abs() * (x - x0) / (x1 - x0);
    if y1 < y0 { y0 - rise } else { y0 + rise }
}

impl Floor {
    fn read(bits: &mut Bits<'_>, books: usize) -> Result<Self, Refused> {
        if bits.read(16) != 1 {
            return Err("a floor of a kind that nothing writes");
        }
        let count = bits.size(5);
        let groups: Vec<_> = (0..count).map(|_| bits.size(4)).collect();
        let mut classes = Vec::new();
        for _ in 0..groups.iter().max().map_or(0, |last| last + 1) {
            let size = bits.size(3) + 1;
            let choice_bits = bits.read(2);
            let chooser = if choice_bits > 0 { bits.size(8) } else { 0 };
            let choices = (0..1 << choice_bits).map(|_| bits.size(8).checked_sub(1));
            let class = Class {
                size,
                choice_bits,
                chooser,
                books: choices.collect(),
            };
            if class.books.iter().flatten().any(|&b| b >= books) || chooser >= books {
                return Err("a floor without its codebook");
            }
            classes.push(class);
        }
        let multiplier = bits.read(2) as i32 + 1;
        let range = bits.read(4);
        let mut places = vec![0, 1 << range];
        for &group in &groups {
            places.extend((0..classes[group].size).map(|_| bits.read(range) as i32));
        }
        let mut order: Vec<_> = (0..places.len()).collect();
        order.sort_unstable_by_key(|&i| places[i]);
        if order.windows(2).any(|two| places[two[0]] == places[two[1]]) {
            return Err("a floor with two points in one place");
        }
        let neighbors = (2..places.len())
            .map(|i| {
                let before = (0..i).filter(|&j| places[j] < places[i]);
                let after = (0..i).filter(|&j| places[j] > places[i]);
                [
                    before.max_by_key(|&j| places[j]).unwrap_or(0),
                    after.min_by_key(|&j| places[j]).unwrap_or(1),
                ]
            })
            .collect();
        Ok(Self {
            groups,
            classes,
            multiplier,
            places,
            order,
            neighbors,
        })
    }

    /// Reads the heights of the points that a block uses. Without them the
    /// channel is silent.
    fn decode(&self, bits: &mut Bits<'_>, books: &[Book]) -> Option<Vec<Option<i32>>> {
        if !bits.flag() {
            return None;
        }
        let range = [256, 128, 86, 64][self.multiplier as usize - 1];
        let height_bits = width(range as usize - 1);
        let mut coded = vec![bits.read(height_bits) as i32, bits.read(height_bits) as i32];
        for &group in &self.groups {
            let class = &self.classes[group];
            let mut choices = match class.choice_bits {
                0 => 0,
                _ => books[class.chooser].decode(bits)?,
            };
            for _ in 0..class.size {
                let book = class.books[choices & (class.books.len() - 1)];
                choices >>= class.choice_bits;
                coded.push(match book {
                    Some(book) => books[book].decode(bits)? as i32,
                    None => 0,
                });
            }
        }
        if bits.ended() {
            return None;
        }
        // Each point is coded as its distance from the line of its neighbors.
        let mut heights = vec![coded[0], coded[1]];
        let mut used = vec![true; 2];
        for (i, &[low, high]) in (2..).zip(&self.neighbors) {
            let point = |j: usize| [self.places[j], heights[j]];
            let expected = height(self.places[i], point(low), point(high));
            let far = coded[i];
            let (above, below) = (range - expected, expected);
            let value = if far == 0 {
                expected
            } else if far >= 2 * above.min(below) {
                if above > below {
                    far - below + expected
                } else {
                    expected - far + above - 1
                }
            } else if far % 2 == 1 {
                expected - (far + 1) / 2
            } else {
                expected + far / 2
            };
            used.push(far != 0);
            if far != 0 {
                used[low] = true;
                used[high] = true;
            }
            heights.push(value.clamp(0, range - 1));
        }
        let kept = heights.into_iter().zip(used);
        Some(kept.map(|(height, used)| used.then_some(height)).collect())
    }

    /// Multiplies a spectrum by the lines between the points.
    fn apply(&self, heights: &[Option<i32>], volumes: &[f32; 256], spectrum: &mut [f32]) {
        let volume = |y: i32| volumes[y.clamp(0, 255) as usize];
        let end = spectrum.len() as i32;
        let mut points = self.order.iter().filter_map(|&i| {
            let height = heights[i]? * self.multiplier;
            Some([self.places[i], height])
        });
        let Some(mut from) = points.next() else {
            return;
        };
        for to in points {
            // The specification draws the line with whole numbers.
            let (run, rise) = (to[0] - from[0], to[1] - from[1]);
            let (step, rest) = (rise / run, (rise % run).abs());
            let (mut y, mut error) = (from[1], 0);
            for x in from[0]..to[0].min(end) {
                spectrum[x as usize] *= volume(y);
                y += step;
                error += rest;
                if error >= run {
                    error -= run;
                    y += rise.signum();
                }
            }
            from = to;
        }
        for value in spectrum.iter_mut().skip(from[0] as usize) {
            *value *= volume(from[1]);
        }
    }
}

/// The fine detail of a spectrum, over its floor.
struct Residue {
    kind: u32,
    begin: usize,
    end: usize,
    part: usize,
    /// The book that has the classes of the parts.
    chooser: usize,
    /// The book of each pass, by class.
    classes: Vec<[Option<usize>; 8]>,
}

impl Residue {
    fn read(bits: &mut Bits<'_>, books: &[Book]) -> Result<Self, Refused> {
        let kind = bits.read(16);
        let (begin, end) = (bits.size(24), bits.size(24));
        let part = bits.size(24) + 1;
        let count = bits.size(6) + 1;
        let chooser = bits.size(8);
        let passes: Vec<_> = (0..count)
            .map(|_| {
                let low = bits.read(3);
                low | if bits.flag() { bits.read(5) << 3 } else { 0 }
            })
            .collect();
        let mut classes = Vec::new();
        for used in passes {
            let mut class = [None; 8];
            for (pass, book) in class.iter_mut().enumerate() {
                if used >> pass & 1 == 1 {
                    *book = Some(bits.size(8));
                }
            }
            classes.push(class);
        }
        let mut used = classes.iter().flatten().flatten();
        let has_vectors = |book: &usize| books.get(*book).is_some_and(|b| !b.vectors.is_empty());
        if kind > 2 || chooser >= books.len() || !used.all(has_vectors) {
            return Err("a residue of an unknown kind or without its codebook");
        }
        Ok(Self {
            kind,
            begin,
            end,
            part,
            chooser,
            classes,
        })
    }

    /// Adds the detail to the spectra. What the packet lacks stays zero.
    fn decode(&self, bits: &mut Bits<'_>, books: &[Book], spectra: &mut [&mut [f32]]) {
        let size = spectra.first().map_or(0, |spectrum| spectrum.len());
        let (begin, end) = (self.begin.min(size), self.end.min(size));
        let parts = end.saturating_sub(begin) / self.part;
        let chooser = &books[self.chooser];
        let mut classes = vec![vec![0; parts + chooser.dimensions]; spectra.len()];
        for pass in 0..8 {
            for first in (0..parts).step_by(chooser.dimensions) {
                let group = first..first + chooser.dimensions;
                if pass == 0 {
                    for classes in &mut classes {
                        let Some(mut all) = chooser.decode(bits) else {
                            return;
                        };
                        for class in classes[group.clone()].iter_mut().rev() {
                            *class = all % self.classes.len();
                            all /= self.classes.len();
                        }
                    }
                }
                for part in group.start..group.end.min(parts) {
                    let start = begin + part * self.part;
                    for (spectrum, classes) in spectra.iter_mut().zip(&classes) {
                        let Some(book) = self.classes[classes[part]][pass] else {
                            continue;
                        };
                        let values = &mut spectrum[start..start + self.part];
                        if self.add(bits, &books[book], values).is_none() {
                            return;
                        }
                    }
                }
            }
        }
    }

    fn add(&self, bits: &mut Bits<'_>, book: &Book, values: &mut [f32]) -> Option<()> {
        let size = book.dimensions;
        if self.kind == 0 {
            // The numbers of a vector are apart.
            let step = values.len() / size;
            for i in 0..step {
                let vector = book.vector(bits)?;
                for (value, add) in values[i..].iter_mut().step_by(step).zip(vector) {
                    *value += add;
                }
            }
        } else {
            for values in values.chunks_mut(size) {
                for (value, add) in values.iter_mut().zip(book.vector(bits)?) {
                    *value += add;
                }
            }
        }
        Some(())
    }
}

/// What the channels of a block use.
struct Mapping {
    /// Pairs of channels coded as a size and a difference.
    couples: Vec<[usize; 2]>,
    /// The part of the block that each channel is in.
    parts: Vec<usize>,
    /// The floor and the residue of each part.
    tools: Vec<[usize; 2]>,
}

impl Mapping {
    fn read(
        bits: &mut Bits<'_>,
        channels: usize,
        floors: usize,
        residues: usize,
    ) -> Result<Self, Refused> {
        if bits.read(16) != 0 {
            return Err("a mapping of an unknown kind");
        }
        let count = if bits.flag() { bits.size(4) + 1 } else { 1 };
        let mut couples = Vec::new();
        if bits.flag() {
            let size = width(channels - 1);
            for _ in 0..bits.size(8) + 1 {
                couples.push([bits.size(size), bits.size(size)]);
            }
        }
        let wrong = |c: &[usize; 2]| c[0] == c[1] || c[0].max(c[1]) >= channels;
        if bits.read(2) != 0 || couples.iter().any(wrong) {
            return Err("a mapping with wrong channels");
        }
        let mut parts = vec![0; channels];
        if count > 1 {
            parts.fill_with(|| bits.size(4));
        }
        let mut tools = Vec::new();
        for _ in 0..count {
            bits.read(8);
            tools.push([bits.size(8), bits.size(8)]);
        }
        let missing = |t: &[usize; 2]| t[0] >= floors || t[1] >= residues;
        if parts.iter().any(|&part| part >= count) || tools.iter().any(missing) {
            return Err("a mapping without its parts");
        }
        Ok(Self {
            couples,
            parts,
            tools,
        })
    }
}

type Complex = [f32; 2];

fn times(a: Complex, b: Complex) -> Complex {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

/// A turn by this part of half a circle, clockwise.
fn turn(part: f32) -> Complex {
    let angle = f64::from(part) * core::f64::consts::PI;
    [angle.cos() as f32, -angle.sin() as f32]
}

/// Turns the spectra of blocks of one size into samples.
struct Transform {
    /// The rising half of the window.
    window: Vec<f32>,
    before: Vec<Complex>,
    after: Vec<Complex>,
    /// The turns of the Fourier transform.
    turns: Vec<Complex>,
    work: Vec<Complex>,
}

impl Transform {
    /// For blocks of this many samples, a power of two from 64.
    fn new(size: usize) -> Self {
        let (half, quarter) = (size / 2, size / 4);
        let part = |i: usize, add: f32| turn((i as f32 + add) / half as f32);
        let rise = |i: usize| {
            let slope = ((i as f32 + 0.5) / size as f32 * PI).sin();
            (FRAC_PI_2 * slope * slope).sin()
        };
        Self {
            window: (0..half).map(rise).collect(),
            before: (0..quarter).map(|i| part(i, 0.25)).collect(),
            after: (0..quarter).map(|i| part(i, 0.0)).collect(),
            turns: (0..quarter / 2).map(|i| part(i * 4, 0.0)).collect(),
            work: vec![[0.0; 2]; quarter],
        }
    }

    /// The Fourier transform of `work`.
    fn fourier(&mut self) {
        let size = self.work.len();
        let bits = size.trailing_zeros();
        for i in 0..size {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                self.work.swap(i, j);
            }
        }
        let mut half = 1;
        while half < size {
            for block in self.work.chunks_exact_mut(half * 2) {
                let (low, high) = block.split_at_mut(half);
                let turns = self.turns.iter().step_by(size / 2 / half);
                for ((a, b), turn) in low.iter_mut().zip(high).zip(turns) {
                    let (from, add) = (*a, times(*b, *turn));
                    *a = [from[0] + add[0], from[1] + add[1]];
                    *b = [from[0] - add[0], from[1] - add[1]];
                }
            }
            half *= 2;
        }
    }

    /// The inverse of the modified cosine transform: from half as many numbers
    /// as `out` has samples.
    fn run(&mut self, spectrum: &[f32], out: &mut [f32]) {
        let (half, quarter) = (spectrum.len(), spectrum.len() / 2);
        for (n, work) in self.work.iter_mut().enumerate() {
            let pair = [spectrum[2 * n], spectrum[half - 1 - 2 * n]];
            *work = times(pair, self.before[n]);
        }
        self.fourier();
        // The samples repeat these, mirrored and with other signs.
        let mut set = |i: usize, value: f32| {
            if i < quarter {
                out[half + quarter + i] = -value;
            } else {
                out[i - quarter] = value;
            }
            out[half + quarter - 1 - i] = -value;
        };
        for (k, (work, after)) in self.work.iter().zip(&self.after).enumerate() {
            let [even, odd] = times(*work, *after);
            set(2 * k, even);
            set(half - 1 - 2 * k, -odd);
        }
    }
}

/// How a block is coded.
struct Mode {
    long: bool,
    mapping: usize,
}

/// A song that plays from its start to its end.
pub struct Decoder {
    packets: Packets,
    packet: Vec<u8>,
    rate: u32,
    channels: usize,
    books: Vec<Book>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
    /// The volumes that a floor's heights stand for.
    volumes: [f32; 256],
    /// For short and long blocks.
    transforms: [Transform; 2],
    /// The second half of the last block, by channel.
    last: [Vec<f32>; 2],
    /// Decoded frames, and how many of them were read.
    ready: Vec<[f32; 2]>,
    taken: usize,
    /// Frames until the end of the song.
    left: u64,
}

/// The rest of a header packet of this kind.
fn header(packet: &[u8], kind: u8) -> Result<Bits<'_>, Refused> {
    let rest = packet.strip_prefix(&[kind]);
    match rest.and_then(|rest| rest.strip_prefix(b"vorbis")) {
        Some(rest) => Ok(Bits::new(rest)),
        None => Err("not an OGG Vorbis file"),
    }
}

impl Decoder {
    /// Reads the headers of a file, or says why it cannot be played.
    pub fn open(file: Vec<u8>) -> Result<Self, &'static str> {
        let mut packets = Packets::new(file);
        let mut packet = Vec::new();
        packets.next(&mut packet);
        let mut bits = header(&packet, 1)?;
        let version = bits.read(32);
        let channels = bits.size(8);
        let rate = bits.read(32);
        // What the encoder says about its bit rates.
        bits.at += 96;
        let [short, long] = [bits.read(4), bits.read(4)];
        if version != 0 || !bits.flag() || bits.ended() {
            return Err("a damaged first header");
        }
        if !(1..=2).contains(&channels) {
            return Err("must be mono or stereo");
        }
        if short < 6 || long > 13 || short > long {
            return Err("blocks of a wrong size");
        }
        packets.next(&mut packet);
        header(&packet, 3)?;
        packets.next(&mut packet);
        let mut bits = header(&packet, 5)?;
        let bits = &mut bits;

        let mut room = MOST_NUMBERS;
        let count = bits.size(8) + 1;
        let books = (0..count).map(|_| Book::read(bits, &mut room));
        let books = books.collect::<Result<Vec<_>, _>>()?;
        for _ in 0..bits.size(6) + 1 {
            if bits.read(16) != 0 {
                return Err("a damaged setup");
            }
        }
        let count = bits.size(6) + 1;
        let floors = (0..count).map(|_| Floor::read(bits, books.len()));
        let floors = floors.collect::<Result<Vec<_>, _>>()?;
        let count = bits.size(6) + 1;
        let residues = (0..count).map(|_| Residue::read(bits, &books));
        let residues = residues.collect::<Result<Vec<_>, _>>()?;
        let count = bits.size(6) + 1;
        let mappings =
            (0..count).map(|_| Mapping::read(bits, channels, floors.len(), residues.len()));
        let mappings = mappings.collect::<Result<Vec<_>, _>>()?;
        let mut modes = Vec::new();
        for _ in 0..bits.size(6) + 1 {
            let long = bits.flag();
            let kinds = bits.read(32);
            let mapping = bits.size(8);
            if kinds != 0 || mapping >= mappings.len() {
                return Err("a damaged mode");
            }
            modes.push(Mode { long, mapping });
        }
        if !bits.flag() || bits.ended() {
            return Err("the setup ends early");
        }
        Ok(Self {
            left: packets.length(),
            packets,
            packet,
            rate,
            channels,
            books,
            floors,
            residues,
            mappings,
            modes,
            // Steps of 140/256 dB.
            volumes: core::array::from_fn(|i| {
                10.0_f64.powf((i as f64 - 255.0) * 140.0 / 256.0 / 20.0) as f32
            }),
            transforms: [short, long].map(|bits| Transform::new(1 << bits)),
            last: Default::default(),
            ready: Vec::new(),
            taken: 0,
        })
    }

    /// Frames per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Fills in the next frames and returns how many. Fewer than asked for means
    /// that the song ended.
    pub fn read(&mut self, out: &mut [[f32; 2]]) -> usize {
        let mut count = 0;
        while count < out.len() {
            if self.taken == self.ready.len() {
                if self.left == 0 || !self.packets.next(&mut self.packet) {
                    break;
                }
                self.taken = 0;
                self.ready.clear();
                self.block();
                let most = usize::try_from(self.left).unwrap_or(usize::MAX);
                self.ready.truncate(most);
                self.left -= self.ready.len() as u64;
                continue;
            }
            let ready = &self.ready[self.taken..];
            let some = ready.len().min(out.len() - count);
            out[count..count + some].copy_from_slice(&ready[..some]);
            self.taken += some;
            count += some;
        }
        count
    }

    /// Decodes the packet. One that is not sound is left out.
    fn block(&mut self) -> Option<()> {
        let bits = &mut Bits::new(&self.packet);
        if bits.flag() {
            return None;
        }
        let mode = self.modes.get(bits.size(width(self.modes.len() - 1)))?;
        // Whether the blocks around a long one are long.
        let around = if mode.long {
            [bits.flag(), bits.flag()]
        } else {
            [false; 2]
        };
        if bits.ended() {
            return None;
        }
        let half = self.transforms[usize::from(mode.long)].window.len();
        let mapping = &self.mappings[mode.mapping];

        let floors: Vec<_> = mapping
            .parts
            .iter()
            .map(|&part| self.floors[mapping.tools[part][0]].decode(bits, &self.books))
            .collect();
        // Both channels of a pair are needed if one is.
        let mut heard: Vec<_> = floors.iter().map(Option::is_some).collect();
        for &[a, b] in &mapping.couples {
            let any = heard[a] || heard[b];
            (heard[a], heard[b]) = (any, any);
        }
        let mut spectra = vec![vec![0.0_f32; half]; self.channels];
        for (part, &[_, residue]) in mapping.tools.iter().enumerate() {
            let residue = &self.residues[residue];
            let members: Vec<_> = (0..self.channels)
                .filter(|&channel| mapping.parts[channel] == part)
                .collect();
            if residue.kind == 2 && members.iter().any(|&channel| heard[channel]) {
                // The channels take turns in one spectrum.
                let mut all = vec![0.0; half * members.len()];
                residue.decode(bits, &self.books, &mut [&mut all]);
                for (place, &channel) in members.iter().enumerate() {
                    let own = all[place..].iter().step_by(members.len());
                    for (to, from) in spectra[channel].iter_mut().zip(own) {
                        *to = *from;
                    }
                }
            } else if residue.kind < 2 {
                let mut own: Vec<_> = spectra
                    .iter_mut()
                    .enumerate()
                    .filter(|(channel, _)| heard[*channel] && members.contains(channel))
                    .map(|(_, spectrum)| spectrum.as_mut_slice())
                    .collect();
                residue.decode(bits, &self.books, &mut own);
            }
        }
        for &[size, difference] in mapping.couples.iter().rev() {
            for i in 0..half {
                let (m, a) = (spectra[size][i], spectra[difference][i]);
                let other = if (m > 0.0) == (a > 0.0) { m - a } else { m + a };
                let (first, second) = if a > 0.0 { (m, other) } else { (other, m) };
                spectra[size][i] = first;
                spectra[difference][i] = second;
            }
        }

        // The slopes at the two ends are as long as the shorter neighbor's.
        let slopes = around.map(|long| self.transforms[usize::from(long)].window.clone());
        let transform = &mut self.transforms[usize::from(mode.long)];
        let started = !self.last[0].is_empty();
        let count = (self.last[0].len() + half) / 2;
        if started {
            self.ready.resize(count, [0.0; 2]);
        }
        let mut samples = vec![0.0; half * 2];
        for (channel, spectrum) in spectra.iter_mut().enumerate() {
            match &floors[channel] {
                Some(heights) => {
                    let floor = &self.floors[mapping.tools[mapping.parts[channel]][0]];
                    floor.apply(heights, &self.volumes, spectrum);
                }
                None => spectrum.fill(0.0),
            }
            transform.run(spectrum, &mut samples);
            let (left, right) = samples.split_at_mut(half);
            let flat = (half - slopes[0].len()) / 2;
            left[..flat].fill(0.0);
            for (sample, gain) in left[flat..].iter_mut().zip(&slopes[0]) {
                *sample *= gain;
            }
            let flat = (half - slopes[1].len()) / 2;
            right[half - flat..].fill(0.0);
            for (sample, gain) in right[flat..].iter_mut().zip(slopes[1].iter().rev()) {
                *sample *= gain;
            }
            // The middles of the two blocks are the ends of what is ready now.
            let last = &mut self.last[channel];
            for (i, frame) in self.ready.iter_mut().enumerate() {
                let old = last.get(i).copied().unwrap_or(0.0);
                let new = (i + half).checked_sub(count).map_or(0.0, |i| left[i]);
                frame[channel] = old + new;
            }
            last.clear();
            last.extend_from_slice(right);
        }
        if self.channels == 1 {
            for frame in &mut self.ready {
                frame[1] = frame[0];
            }
        }
        Some(())
    }
}
