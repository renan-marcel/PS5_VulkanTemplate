// SPDX-License-Identifier: GPL-3.0-or-later
//! Triangles for shapes and text, with the soft edges of Dear ImGui.
use super::letters::{ADVANCE, HEIGHT, ROWS};
use alloc::{vec, vec::Vec};
use core::f32::consts::{PI, TAU};
use glam::Vec2;

/// Which corners of a rectangle are round.
pub mod corner {
    pub const TOP_LEFT: u8 = 1;
    pub const TOP_RIGHT: u8 = 2;
    pub const BOTTOM_LEFT: u8 = 4;
    pub const BOTTOM_RIGHT: u8 = 8;
    pub const TOP: u8 = TOP_LEFT | TOP_RIGHT;
    pub const BOTTOM: u8 = BOTTOM_LEFT | BOTTOM_RIGHT;
    pub const LEFT: u8 = TOP_LEFT | BOTTOM_LEFT;
    pub const RIGHT: u8 = TOP_RIGHT | BOTTOM_RIGHT;
    pub const ALL: u8 = TOP | BOTTOM;
}

/// Width of the soft edge.
const SOFT: f32 = 1.0;
/// Letters per row of the picture. A cell has a free pixel at each side.
const COLUMNS: usize = 16;
const CELL: [usize; 2] = [9, 15];
pub const PICTURE: [usize; 2] = [COLUMNS * CELL[0], ROWS.len().div_ceil(COLUMNS) * CELL[1]];

/// A place and a size, by its corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    pub fn sized(min: Vec2, size: Vec2) -> Self {
        Self::new(min, min + size)
    }

    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    pub fn center(&self) -> Vec2 {
        (self.min + self.max) / 2.0
    }

    pub fn grown(&self, by: f32) -> Self {
        Self::new(self.min - by, self.max + by)
    }

    /// The part that both have. It is empty instead of inside out.
    pub fn shared(&self, other: &Self) -> Self {
        let min = self.min.max(other.min);
        Self::new(min, self.max.min(other.max).max(min))
    }

    /// The smallest one around both.
    pub fn joined(&self, other: &Self) -> Self {
        Self::new(self.min.min(other.min), self.max.max(other.max))
    }

    pub fn touches(&self, other: &Self) -> bool {
        self.min.cmplt(other.max).all() && self.max.cmpgt(other.min).all()
    }

    pub fn holds(&self, other: &Self) -> bool {
        self.min.cmple(other.min).all() && self.max.cmpge(other.max).all()
    }
}

/// Place, place in the picture, and color.
pub type Vertex = [u32; 5];

/// Indices that share a clip rectangle.
#[derive(Clone, Copy)]
pub struct Run {
    pub clip: Rect,
    pub count: u32,
}

#[derive(Default)]
pub struct Shapes {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub runs: Vec<Run>,
    clips: Vec<Rect>,
    path: Vec<Vec2>,
}

/// The place of a letter in [`ROWS`].
fn letter(c: char) -> usize {
    let known = (' '..='~').contains(&c);
    (if known { c } else { '?' }) as usize - 32
}

/// The first and the last column and row of a letter that are not empty, and
/// the ones after the last.
fn bounds(rows: &[u8; 13]) -> [usize; 4] {
    let all = rows.iter().fold(0, |all, row| all | row);
    let used = |row: &u8| *row != 0;
    [
        all.leading_zeros() as usize - 1,
        rows.iter().position(used).unwrap_or(0),
        7 - all.trailing_zeros().min(7) as usize,
        rows.iter().rposition(used).map_or(0, |last| last + 1),
    ]
}

/// The first pixel of a letter's cell, inside its free border.
fn cell(letter: usize) -> [usize; 2] {
    [
        letter % COLUMNS * CELL[0] + 1,
        letter / COLUMNS * CELL[1] + 1,
    ]
}

/// The picture with the letters, as red, green, blue and alpha. The space's
/// cell is white, for shapes.
pub fn picture() -> Vec<u8> {
    let [width, height] = PICTURE;
    let mut pixels = vec![[255, 255, 255, 0]; width * height];
    for (index, rows) in ROWS.iter().enumerate() {
        let [left, top] = cell(index);
        for (y, row) in rows.iter().enumerate() {
            for x in 0..7 {
                let set = index == 0 || row & (0x40 >> x) != 0;
                pixels[(top + y) * width + left + x][3] = if set { 255 } else { 0 };
            }
        }
    }
    pixels.into_flattened()
}

/// Width of a line, without the gap after the last letter.
pub fn line_width(text: &str, size: f32) -> f32 {
    let scale = size / HEIGHT;
    let wide = text.chars().count() as f32 * ADVANCE * scale;
    libm::truncf((wide - scale).max(0.0) + 0.95)
}

/// Width of the widest line, and height of all of them.
pub fn text_size(text: &str, size: f32) -> Vec2 {
    let lines = text.split('\n');
    let wide = lines.clone().map(|line| line_width(line, size));
    let wide = wide.fold(0.0, f32::max);
    Vec2::new(wide, lines.count() as f32 * size)
}

/// A step of one pixel to the right of the way from `from` to `to`.
fn beside(from: Vec2, to: Vec2) -> Vec2 {
    let way = to - from;
    let length = way.length_squared();
    let way = if length > 0.0 {
        way / libm::sqrtf(length)
    } else {
        way
    };
    Vec2::new(way.y, -way.x)
}

/// The step at the corner between two sides, so that both keep their width.
fn between(first: Vec2, second: Vec2) -> Vec2 {
    let middle = (first + second) * 0.5;
    let length = middle.length_squared();
    if length > 0.000_001 {
        return middle * (1.0 / length).min(100.0);
    }
    middle
}

impl Shapes {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.runs.clear();
        self.clips.clear();
    }

    pub fn clip(&self) -> Rect {
        self.clips.last().copied().unwrap_or_default()
    }

    /// Draw only inside this rectangle, until [`Shapes::pop_clip`].
    pub fn push_clip(&mut self, clip: Rect) {
        self.clips.push(clip);
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn vertex(&mut self, place: Vec2, picture: Vec2, color: u32) {
        let [x, y] = place.to_array().map(f32::to_bits);
        let [u, v] = picture.to_array().map(f32::to_bits);
        self.vertices.push([x, y, u, v, color]);
    }

    /// Add indices that count from `first`.
    fn index(&mut self, first: usize, indices: &[usize]) {
        let clip = self.clip();
        let count = indices.len() as u32;
        match self.runs.last_mut() {
            Some(run) if run.clip == clip => run.count += count,
            _ => self.runs.push(Run { clip, count }),
        }
        let indices = indices.iter().map(|index| (first + index) as u32);
        self.indices.extend(indices);
    }

    fn quad(&mut self, place: Rect, picture: Rect, color: u32) {
        let first = self.vertices.len();
        let (a, c) = (place.min, place.max);
        let (p, r) = (picture.min, picture.max);
        self.vertex(a, p, color);
        self.vertex(Vec2::new(c.x, a.y), Vec2::new(r.x, p.y), color);
        self.vertex(c, r, color);
        self.vertex(Vec2::new(a.x, c.y), Vec2::new(p.x, r.y), color);
        self.index(first, &[0, 1, 2, 0, 2, 3]);
    }

    /// The middle of the white cell.
    fn white() -> Vec2 {
        let [x, y] = cell(0);
        let [width, height] = PICTURE;
        Vec2::new(
            (x as f32 + 3.5) / width as f32,
            (y as f32 + 6.5) / height as f32,
        )
    }

    fn soft_vertex(&mut self, place: Vec2, color: u32) {
        self.vertex(place, Self::white(), color);
    }

    /// Continue the path to this point.
    pub fn line_to(&mut self, point: Vec2) {
        self.path.push(point);
    }

    /// Continue the path along a circle, from one twelfth of it to another.
    pub fn arc_to(&mut self, center: Vec2, radius: f32, twelfths: [u8; 2]) {
        if radius == 0.0 {
            self.path.push(center);
            return;
        }
        for step in twelfths[0]..=twelfths[1] {
            let angle = f32::from(step % 12) * TAU / 12.0;
            let way = Vec2::new(libm::cosf(angle), libm::sinf(angle));
            self.path.push(center + way * radius);
        }
    }

    /// Continue the path along a circle, between two angles.
    fn curve_to(&mut self, center: Vec2, radius: f32, angles: [f32; 2], steps: u8) {
        for step in 0..=steps {
            let part = f32::from(step) / f32::from(steps);
            let angle = angles[0] + part * (angles[1] - angles[0]);
            let way = Vec2::new(libm::cosf(angle), libm::sinf(angle));
            self.path.push(center + way * radius);
        }
    }

    fn rect_to(&mut self, rect: Rect, rounding: f32, corners: u8) {
        let Rect { min, max } = rect;
        let both = |side: u8| corners & side == side;
        let part = |halved: bool| if halved { 0.5 } else { 1.0 };
        let across = part(both(corner::TOP) || both(corner::BOTTOM));
        let down = part(both(corner::LEFT) || both(corner::RIGHT));
        let size = rect.size().abs();
        let rounding = rounding.min(size.x * across - 1.0).min(size.y * down - 1.0);
        if rounding <= 0.0 || corners == 0 {
            let others = [Vec2::new(max.x, min.y), Vec2::new(min.x, max.y)];
            self.path.extend([min, others[0], max, others[1]]);
            return;
        }
        let r = |corner: u8| if corners & corner == 0 { 0.0 } else { rounding };
        let radius = r(corner::TOP_LEFT);
        self.arc_to(min + radius, radius, [6, 9]);
        let radius = r(corner::TOP_RIGHT);
        self.arc_to(Vec2::new(max.x - radius, min.y + radius), radius, [9, 12]);
        let radius = r(corner::BOTTOM_RIGHT);
        self.arc_to(max - radius, radius, [0, 3]);
        let radius = r(corner::BOTTOM_LEFT);
        self.arc_to(Vec2::new(min.x + radius, max.y - radius), radius, [3, 6]);
    }

    /// Fill the path, which must not turn inwards, and start another one.
    pub fn fill(&mut self, color: u32) {
        let path = core::mem::take(&mut self.path);
        let (count, first) = (path.len(), self.vertices.len());
        if count < 3 || color >> 24 == 0 {
            return;
        }
        for i in 2..count {
            self.index(first, &[0, (i - 1) * 2, i * 2]);
        }
        for i in 0..count {
            let before = (i + count - 1) % count;
            let sides = [
                beside(path[before], path[i]),
                beside(path[i], path[(i + 1) % count]),
            ];
            let step = between(sides[0], sides[1]) * (SOFT * 0.5);
            self.soft_vertex(path[i] - step, color);
            self.soft_vertex(path[i] + step, color & 0xff_ffff);
            let (at, last) = (i * 2, before * 2);
            self.index(first, &[at, last, last + 1, last + 1, at + 1, at]);
        }
    }

    /// Draw a line along the path, and start another one.
    pub fn stroke(&mut self, color: u32, closed: bool, thickness: f32) {
        let path = core::mem::take(&mut self.path);
        let (count, first) = (path.len(), self.vertices.len());
        if count < 2 || color >> 24 == 0 {
            return;
        }
        let sides = if closed { count } else { count - 1 };
        let side = |i: usize| beside(path[i], path[(i + 1) % count]);
        let thick = thickness > 1.0;
        let inner = if thick { (thickness - SOFT) * 0.5 } else { 0.0 };
        let clear = color & 0xff_ffff;
        for (i, &point) in path.iter().enumerate() {
            let step = match i {
                0 if !closed => side(0),
                i if i == sides => side(sides - 1),
                i => between(side((i + count - 1) % count), side(i)),
            };
            let (near, far) = (step * inner, step * (inner + SOFT));
            if thick {
                self.soft_vertex(point + far, clear);
                self.soft_vertex(point + near, color);
                self.soft_vertex(point - near, color);
                self.soft_vertex(point - far, clear);
            } else {
                self.soft_vertex(point, color);
                self.soft_vertex(point + far, clear);
                self.soft_vertex(point - far, clear);
            }
        }
        for i in 0..sides {
            let each = if thick { 4 } else { 3 };
            let (a, b) = (i * each, (i + 1) % count * each);
            if thick {
                self.index(first, &[b + 1, a + 1, a + 2, a + 2, b + 2, b + 1]);
                self.index(first, &[b + 1, a + 1, a, a, b, b + 1]);
                self.index(first, &[b + 2, a + 2, a + 3, a + 3, b + 3, b + 2]);
            } else {
                self.index(first, &[b, a, a + 2, a + 2, b + 2, b]);
                self.index(first, &[b + 1, a + 1, a, a, b, b + 1]);
            }
        }
    }

    pub fn line(&mut self, from: Vec2, to: Vec2, color: u32) {
        self.path.extend([from + 0.5, to + 0.5]);
        self.stroke(color, false, 1.0);
    }

    pub fn rect(&mut self, rect: Rect, color: u32, rounding: f32, thickness: f32) {
        self.rect_to(rect.grown(-0.5), rounding, corner::ALL);
        self.stroke(color, true, thickness);
    }

    pub fn fill_rect(&mut self, rect: Rect, color: u32, rounding: f32, corners: u8) {
        if color >> 24 == 0 {
            return;
        }
        if rounding > 0.0 {
            self.rect_to(rect, rounding, corners);
            self.fill(color);
        } else {
            let white = Rect::new(Self::white(), Self::white());
            self.quad(rect, white, color);
        }
    }

    /// Fill the left part of a round rectangle, without going over its corners.
    pub fn fill_part(&mut self, rect: Rect, part: f32, color: u32, rounding: f32) {
        if part <= 0.0 {
            return;
        }
        let Rect { min, max } = rect;
        let right = min.x + (max.x - min.x) * part;
        if rounding == 0.0 {
            let filled = Rect::new(min, Vec2::new(right, max.y));
            self.fill_rect(filled, color, 0.0, corner::ALL);
            return;
        }
        let most = rect.size().min_element() * 0.5 - 1.0;
        let rounding = rounding.min(most.max(0.0));
        // The angle where a circle at the edge is this far inside.
        let angle = |inside: f32| match 1.0 - inside / rounding {
            v if v <= 0.0 => PI * 0.5,
            v if v >= 1.0 => 0.0,
            v => libm::acosf(v),
        };
        let (top, bottom) = (min.y + rounding, max.y - rounding);
        let left = min.x + rounding;
        let reached = angle(right - min.x);
        if reached == PI * 0.5 {
            self.arc_to(Vec2::new(left, bottom), rounding, [3, 6]);
            self.arc_to(Vec2::new(left, top), rounding, [6, 9]);
        } else {
            let angles = [PI - reached, PI];
            self.curve_to(Vec2::new(left, bottom), rounding, angles, 3);
            let angles = [PI, PI + reached];
            self.curve_to(Vec2::new(left, top), rounding, angles, 3);
        }
        if right > left {
            let x = right.min(max.x - rounding);
            let start = angle(max.x - right);
            if start == PI * 0.5 {
                self.path.extend([Vec2::new(x, min.y), Vec2::new(x, max.y)]);
            } else if start == 0.0 {
                self.arc_to(Vec2::new(x, top), rounding, [9, 12]);
                self.arc_to(Vec2::new(x, bottom), rounding, [0, 3]);
            } else {
                let angles = [-PI * 0.5, -start];
                self.curve_to(Vec2::new(x, top), rounding, angles, 3);
                let angles = [start, PI * 0.5];
                self.curve_to(Vec2::new(x, bottom), rounding, angles, 3);
            }
        }
        self.fill(color);
    }

    fn circle_to(&mut self, center: Vec2, radius: f32, sides: u8) {
        let last = TAU * f32::from(sides - 1) / f32::from(sides);
        self.curve_to(center, radius, [0.0, last], sides);
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, color: u32, sides: u8, thickness: f32) {
        self.circle_to(center, radius - 0.5, sides);
        self.stroke(color, true, thickness);
    }

    pub fn fill_circle(&mut self, center: Vec2, radius: f32, color: u32, sides: u8) {
        self.circle_to(center, radius, sides);
        self.fill(color);
    }

    /// Write lines from this corner on. The text can have a clip rectangle of
    /// its own, which cuts the letters instead of starting a run.
    pub fn text(&mut self, place: Vec2, size: f32, color: u32, text: &str, clip: Option<Rect>) {
        let edge = match &clip {
            Some(clip) => self.clip().shared(clip),
            None => self.clip(),
        };
        let scale = size / HEIGHT;
        // The original moves these letters down.
        let place = place.trunc() + Vec2::Y;
        let [width, height] = PICTURE.map(|side| side as f32);
        for (y, line) in text.split('\n').enumerate() {
            let y = place.y + y as f32 * size;
            if y > edge.max.y || y + size < edge.min.y {
                continue;
            }
            for (x, c) in line.chars().enumerate() {
                let index = letter(c);
                if index == 0 {
                    continue;
                }
                let [left, top, right, bottom] = bounds(&ROWS[index]).map(|v| v as f32);
                let at = Vec2::new(place.x + x as f32 * ADVANCE * scale, y);
                let (min, max) = (Vec2::new(left, top), Vec2::new(right, bottom));
                let mut quad = Rect::new(at + min * scale, at + max * scale);
                if quad.min.x > edge.max.x || quad.max.x < edge.min.x {
                    continue;
                }
                if clip.is_some() {
                    quad = quad.shared(&edge);
                    if quad.min.y >= quad.max.y {
                        continue;
                    }
                }
                let first = Vec2::from(cell(index).map(|v| v as f32));
                let picture =
                    |point: Vec2| (first + (point - at) / scale) / Vec2::new(width, height);
                let picture = Rect::new(picture(quad.min), picture(quad.max));
                self.quad(quad, picture, color);
            }
        }
    }
}
