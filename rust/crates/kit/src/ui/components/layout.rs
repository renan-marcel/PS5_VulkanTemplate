// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: layout helpers that compute rectangles.
//!
//! The kit is immediate mode: a screen computes rectangles and draws into
//! them. These helpers do the arithmetic, and nothing else: they draw nothing,
//! keep nothing and know no theme. Give them a rectangle and a description of
//! the children; they answer with one rectangle per child, in order.
//!
//!   ui::Column column{16.0f};                       // gap 16
//!   const ui::LayoutChild rows[] = {ui::LayoutChild::fixed(56.0f),   // a toolbar
//!                                   ui::LayoutChild::flexible(),     // the content
//!                                   ui::LayoutChild::fixed(40.0f)};  // a footer
//!   const std::vector<gfx::Rect> r = column.layout(page, rows);
//!
//!   ui::GridLayout grid;                            // cards, three across
//!   grid.columns = 3;
//!   const std::vector<gfx::Rect> cells = grid.layout(area, 12);
//!
//! Because a layout is a pure function of its inputs it can run every frame,
//! and feeding its result to a ui::SpringLayout animates every change of it.

use crate::core::tween::Bounce;
use crate::gfx::draw_list::Rect;
use crate::ui::components::component::ComponentStyle;
use alloc::vec;
use alloc::vec::Vec;

/// Where something sits in the room it is given, along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayoutAlign {
    /// left or top
    #[default]
    Start,
    /// in the middle
    Center,
    /// right or bottom
    End,
    /// takes all the room (along a stack: the room goes between the children)
    Stretch,
}

impl LayoutAlign {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Start, Self::Center, Self::End, Self::Stretch];
}

/// Space on the four sides of a rectangle.
#[derive(Clone, Copy, Default)]
pub struct Edges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Edges {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    pub const fn all(amount: f32) -> Edges {
        Edges {
            left: amount,
            top: amount,
            right: amount,
            bottom: amount,
        }
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Edges {
        Edges {
            left: horizontal,
            top: vertical,
            right: horizontal,
            bottom: vertical,
        }
    }

    pub const fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    pub const fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    #[default]
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];
}

/// A size, for children that know their own (ui::Wrap).
#[derive(Clone, Copy, Default)]
pub struct LayoutSize {
    pub w: f32,
    pub h: f32,
}

impl LayoutSize {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { w: 0.0, h: 0.0 };
}

pub const fn positive(value: f32) -> f32 {
    if value > 0.0 { value } else { 0.0 }
}

pub const fn smaller(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// The offset of something `size` long in `room`, by alignment.
pub fn place(room: f32, size: f32, align: LayoutAlign) -> f32 {
    if align == LayoutAlign::Center {
        return (room - size) * 0.5;
    }
    if align == LayoutAlign::End {
        return room - size;
    }
    0.0
}

/// The rectangle left inside `r` after taking `edges` off its sides. It never
/// turns inside out: a rectangle too small for its padding has no size.
pub const fn inset(r: Rect, edges: Edges) -> Rect {
    Rect::new(
        r.x + edges.left,
        r.y + edges.top,
        positive(r.w - edges.horizontal()),
        positive(r.h - edges.vertical()),
    )
}

pub const fn inset_horizontal(r: Rect, horizontal: f32, vertical: f32) -> Rect {
    inset(r, Edges::symmetric(horizontal, vertical))
}

pub const fn translate(r: Rect, dx: f32, dy: f32) -> Rect {
    Rect::new(r.x + dx, r.y + dy, r.w, r.h)
}

/// What split() answers: the strip that was cut off and what remains.
#[derive(Clone, Copy, Default)]
pub struct SplitRects {
    pub strip: Rect,
    pub rest: Rect,
}

impl SplitRects {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        strip: Rect::DEFAULT,
        rest: Rect::DEFAULT,
    };
}

/// Cuts a strip `amount` thick off one side of `r`, leaving `gap` between the
/// strip and the rest: a header off the top, a side bar off the left, a button
/// row off the bottom. An amount larger than the rectangle takes all of it.
pub fn split(r: Rect, side: Side, amount: f32, gap: f32) -> SplitRects {
    let across = side == Side::Left || side == Side::Right;
    let room = if across { r.w } else { r.h };
    let cut = smaller(positive(amount), room);
    let rest = positive(room - cut - gap);
    match side {
        Side::Left => {
            return SplitRects {
                strip: Rect::new(r.x, r.y, cut, r.h),
                rest: Rect::new(r.x + r.w - rest, r.y, rest, r.h),
            };
        }
        Side::Right => {
            return SplitRects {
                strip: Rect::new(r.x + r.w - cut, r.y, cut, r.h),
                rest: Rect::new(r.x, r.y, rest, r.h),
            };
        }
        Side::Top => {
            return SplitRects {
                strip: Rect::new(r.x, r.y, r.w, cut),
                rest: Rect::new(r.x, r.y + r.h - rest, r.w, rest),
            };
        }
        Side::Bottom => {}
    }
    SplitRects {
        strip: Rect::new(r.x, r.y + r.h - cut, r.w, cut),
        rest: Rect::new(r.x, r.y, r.w, rest),
    }
}

/// A rectangle of the given size placed inside `outer` by two alignments
/// (stretch takes the whole of that axis).
pub fn align_in(
    outer: Rect,
    w: f32,
    h: f32,
    horizontal: LayoutAlign,
    vertical: LayoutAlign,
) -> Rect {
    let width = if horizontal == LayoutAlign::Stretch {
        outer.w
    } else {
        w
    };
    let height = if vertical == LayoutAlign::Stretch {
        outer.h
    } else {
        h
    };
    Rect::new(
        outer.x + place(outer.w, width, horizontal),
        outer.y + place(outer.h, height, vertical),
        width,
        height,
    )
}

pub fn center_in(outer: Rect, w: f32, h: f32) -> Rect {
    align_in(outer, w, h, LayoutAlign::Center, LayoutAlign::Center)
}

/// The largest rectangle of this aspect (width / height) that fits inside
/// `outer`, centred: a picture shown whole, with bars.
pub fn aspect_fit(outer: Rect, aspect: f32) -> Rect {
    if aspect <= 0.0 || outer.w <= 0.0 || outer.h <= 0.0 {
        return outer;
    }
    let wide = outer.w > outer.h * aspect; // outer is wider than the shape
    if wide {
        center_in(outer, outer.h * aspect, outer.h)
    } else {
        center_in(outer, outer.w, outer.w / aspect)
    }
}

/// The smallest rectangle of this aspect that covers `outer`, centred: a
/// picture that fills its frame and is cropped by a clip.
pub fn aspect_fill(outer: Rect, aspect: f32) -> Rect {
    if aspect <= 0.0 || outer.w <= 0.0 || outer.h <= 0.0 {
        return outer;
    }
    let wide = outer.w > outer.h * aspect;
    if wide {
        center_in(outer, outer.w, outer.w / aspect)
    } else {
        center_in(outer, outer.h * aspect, outer.h)
    }
}

/// The smallest rectangle around all of them (a content size for a
/// ui::ScrollArea, for instance). Empty input gives an empty rectangle.
pub fn bounds_of(rects: &[Rect]) -> Rect {
    if rects.is_empty() {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    }
    let mut left = rects[0].x;
    let mut top = rects[0].y;
    let mut right = rects[0].x + rects[0].w;
    let mut bottom = rects[0].y + rects[0].h;
    for &r in rects {
        left = left.min(r.x);
        top = top.min(r.y);
        right = right.max(r.x + r.w);
        bottom = bottom.max(r.y + r.h);
    }
    Rect::new(left, top, right - left, bottom - top)
}

/// One child of a Row or a Column.
#[derive(Clone, Copy)]
pub struct LayoutChild {
    /// along the stack; negative: flexible, it shares what is left
    pub size: f32,
    /// a flexible child's share of what is left
    pub flex: f32,
    /// limits of a flexible child (a fixed one is clamped too)
    pub min: f32,
    /// ...
    pub max: f32,
    /// across the stack; negative: the stack's `cross` decides
    pub cross: f32,
}

impl LayoutChild {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        size: -1.0,
        flex: 1.0,
        min: 0.0,
        max: 1000000000.0,
        cross: -1.0,
    };
}

impl Default for LayoutChild {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl LayoutChild {
    pub const fn fixed(size: f32, cross: f32) -> LayoutChild {
        LayoutChild {
            size,
            flex: 0.0,
            min: 0.0,
            max: 1000000000.0,
            cross,
        }
    }

    pub const fn flexible(weight: f32, min: f32, max: f32) -> LayoutChild {
        LayoutChild {
            size: -1.0,
            flex: weight,
            min,
            max,
            cross: -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayoutAxis {
    #[default]
    Horizontal,
    Vertical,
}

impl LayoutAxis {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Horizontal, Self::Vertical];
}

/// Children one after another along an axis. Fixed children take their size;
/// flexible ones share what is left by weight, within their limits. What no
/// child takes is placed by `main`: before (end), around (center), after
/// (start) or between the children (stretch).
#[derive(Clone, Copy)]
pub struct Stack {
    pub axis: LayoutAxis,
    /// between children
    pub gap: f32,
    /// inside the bounds
    pub padding: Edges,
    /// spare room along the axis
    pub main: LayoutAlign,
    /// children across the axis
    pub cross: LayoutAlign,
}

impl Stack {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        axis: LayoutAxis::Horizontal,
        gap: 0.0,
        padding: Edges::DEFAULT,
        main: LayoutAlign::Start,
        cross: LayoutAlign::Stretch,
    };
}

impl Default for Stack {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Stack {
    /// One rectangle per child, written into `out` (as many as fit in it).
    pub fn layout_out(&self, bounds: Rect, children: &[LayoutChild], out: &mut [Rect]) {
        let count = children.len().min(out.len());
        if count == 0 {
            return;
        }
        let across = self.axis == LayoutAxis::Horizontal;
        let in_ = inset(bounds, self.padding);
        let room = if across { in_.w } else { in_.h };
        let cross_room = if across { in_.h } else { in_.w };
        let available = (room - self.gap * (count - 1) as f32).max(0.0);
        // The sizes along the axis are worked out in out[i].w; out[i].h < 0 marks
        // a flexible child whose size is still open. Nothing is allocated.
        let mut taken: f32 = 0.0;
        for i in 0..count {
            let child = children[i];
            let low = child.min.max(0.0);
            let high = child.max.max(low);
            if child.size >= 0.0 || child.flex <= 0.0 {
                out[i].w = child.size.max(0.0).max(low).min(high);
                out[i].h = 0.0;
                taken += out[i].w;
            } else {
                out[i].w = 0.0;
                out[i].h = -1.0;
            }
        }
        // Share what is left by weight. A child that hits a limit is fixed at it
        // and the rest is shared again: at most one round per child.
        for _ in 0..count {
            let mut weight: f32 = 0.0;
            for i in 0..count {
                if out[i].h < 0.0 {
                    weight += children[i].flex;
                }
            }
            if weight <= 0.0 {
                break;
            }
            let left = (available - taken).max(0.0);
            let mut clamped = false;
            for i in 0..count {
                if out[i].h >= 0.0 {
                    continue;
                }
                let child = children[i];
                let low = child.min.max(0.0);
                let high = child.max.max(low);
                let share = left * child.flex / weight;
                if share < low || share > high {
                    out[i].w = share.max(low).min(high);
                    out[i].h = 0.0;
                    taken += out[i].w;
                    clamped = true;
                    break;
                }
            }
            if clamped {
                continue;
            }
            for i in 0..count {
                if out[i].h < 0.0 {
                    out[i].w = left * children[i].flex / weight;
                    out[i].h = 0.0;
                    taken += out[i].w;
                }
            }
            break;
        }
        let spare = (available - taken).max(0.0);
        let mut cursor = if across { in_.x } else { in_.y };
        let mut between = self.gap;
        if self.main == LayoutAlign::Center {
            cursor += spare * 0.5;
        } else if self.main == LayoutAlign::End {
            cursor += spare;
        } else if self.main == LayoutAlign::Stretch && count > 1 {
            between += spare / (count - 1) as f32;
        }
        for i in 0..count {
            let child = children[i];
            let length = out[i].w;
            // A child with a size across the axis cannot be stretched: it sits at
            // the start instead.
            let sized = child.cross >= 0.0;
            let breadth = if sized {
                child.cross.min(cross_room)
            } else {
                cross_room
            };
            let shift = if sized {
                place(
                    cross_room,
                    breadth,
                    if self.cross == LayoutAlign::Stretch {
                        LayoutAlign::Start
                    } else {
                        self.cross
                    },
                )
            } else {
                0.0
            };
            out[i] = if across {
                Rect::new(cursor, in_.y + shift, length, breadth)
            } else {
                Rect::new(in_.x + shift, cursor, breadth, length)
            };
            cursor += length + between;
        }
    }

    pub fn layout(&self, bounds: Rect, children: &[LayoutChild]) -> Vec<Rect> {
        let mut out = vec![Rect::default(); children.len()];
        self.layout_out(bounds, children, &mut out);
        out
    }

    /// `count` equal flexible children.
    pub fn layout_count(&self, bounds: Rect, count: i32) -> Vec<Rect> {
        let children = vec![LayoutChild::default(); count.max(0) as usize];
        self.layout(bounds, &children)
    }

    /// The length the fixed sizes, the minimums, the gaps and the padding need
    /// along the axis: what to give the stack so that nothing is squeezed.
    pub fn content_size(&self, children: &[LayoutChild]) -> f32 {
        let across = self.axis == LayoutAxis::Horizontal;
        let mut total = if across {
            self.padding.horizontal()
        } else {
            self.padding.vertical()
        };
        if !children.is_empty() {
            total += self.gap * (children.len() - 1) as f32;
        }
        for &child in children {
            total += (if child.size >= 0.0 { child.size } else { 0.0 }).max(child.min.max(0.0));
        }
        total
    }
}

#[derive(Clone, Copy)]
pub struct Row {
    /// What it shares with others.
    pub base: Stack,
}

impl Default for Row {
    fn default() -> Self {
        Self::new(0.0, Edges::default())
    }
}

impl Row {
    pub fn new(spacing: f32, inside: Edges) -> Self {
        Self {
            base: Stack {
                axis: LayoutAxis::Horizontal,
                gap: spacing,
                padding: inside,
                main: LayoutAlign::Start,
                cross: LayoutAlign::Stretch,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct Column {
    /// What it shares with others.
    pub base: Stack,
}

impl Default for Column {
    fn default() -> Self {
        Self::new(0.0, Edges::default())
    }
}

impl Column {
    pub fn new(spacing: f32, inside: Edges) -> Self {
        Self {
            base: Stack {
                axis: LayoutAxis::Vertical,
                gap: spacing,
                padding: inside,
                main: LayoutAlign::Start,
                cross: LayoutAlign::Stretch,
            },
        }
    }
}

/// How many cells a child of a grid covers.
#[derive(Clone, Copy)]
pub struct GridSpan {
    pub columns: i32,
    pub rows: i32,
}

impl GridSpan {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        columns: 1,
        rows: 1,
    };
}

impl Default for GridSpan {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Equal columns; children fill the cells row by row, each into the first
/// free place its span fits (so a wide child never leaves a hole a later,
/// smaller one could fill).
#[derive(Clone, Copy)]
pub struct GridLayout {
    pub columns: i32,
    pub gap_x: f32,
    pub gap_y: f32,
    pub padding: Edges,
    /// above 0: every row is this tall
    pub row_height: f32,
    /// else a cell's width / height; 0: rows share the bounds' height
    pub cell_aspect: f32,
}

impl GridLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        columns: 3,
        gap_x: 16.0,
        gap_y: 16.0,
        padding: Edges::DEFAULT,
        row_height: 0.0,
        cell_aspect: 1.0,
    };
}

impl Default for GridLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl GridLayout {
    pub fn layout_out(&self, bounds: Rect, children: &[GridSpan], out: &mut [Rect]) {
        let count = children.len().min(out.len());
        if count == 0 {
            return;
        }
        let across = self.columns.max(1);
        let in_ = inset(bounds, self.padding);
        // Place every child in cells first: out[i] holds column, row, span, span.
        let mut taken: Vec<u8> = Vec::new(); // rows of `across` cells, grown as children land
        let mut rows: i32 = 0;
        let is_free = |taken: &[u8], column: i32, row: i32, w: i32, h: i32| -> bool {
            for y in row..row + h {
                for x in column..column + w {
                    let at = (y * across + x) as usize;
                    if at < taken.len() && taken[at] != 0 {
                        return false;
                    }
                }
            }
            true
        };
        for i in 0..count {
            let w = children[i].columns.max(1).min(across);
            let h = children[i].rows.max(1);
            let mut placed = false;
            {
                let mut row: i32 = 0;
                while !placed {
                    {
                        let mut column: i32 = 0;
                        while column + w <= across && !placed {
                            'next1: {
                                if !is_free(&taken, column, row, w, h) {
                                    break 'next1;
                                }
                                let need = ((row + h) * across) as usize;
                                if taken.len() < need {
                                    taken.resize(need, 0);
                                }
                                for y in row..row + h {
                                    for x in column..column + w {
                                        taken[(y * across + x) as usize] = 1;
                                    }
                                }
                                out[i] = Rect::new(column as f32, row as f32, w as f32, h as f32);
                                rows = rows.max(row + h);
                                placed = true;
                            }
                            column += 1;
                        }
                    }
                    row += 1;
                }
            }
        }
        let cell_w = self.cell_width(bounds.w);
        let mut cell_h = self.row_height;
        if cell_h <= 0.0 {
            if self.cell_aspect > 0.0 {
                cell_h = cell_w / self.cell_aspect;
            } else {
                cell_h = (in_.h - self.gap_y * (rows - 1) as f32).max(0.0) / rows.max(1) as f32;
            }
        }
        for i in 0..count {
            let cell = out[i];
            out[i] = Rect::new(
                in_.x + cell.x * (cell_w + self.gap_x),
                in_.y + cell.y * (cell_h + self.gap_y),
                cell.w * cell_w + (cell.w - 1.0) * self.gap_x,
                cell.h * cell_h + (cell.h - 1.0) * self.gap_y,
            );
        }
    }

    pub fn layout(&self, bounds: Rect, children: &[GridSpan]) -> Vec<Rect> {
        let mut out = vec![Rect::default(); children.len()];
        self.layout_out(bounds, children, &mut out);
        out
    }

    /// `count` children of one cell each.
    pub fn layout_count(&self, bounds: Rect, count: i32) -> Vec<Rect> {
        let children = vec![GridSpan::default(); count.max(0) as usize];
        self.layout(bounds, &children)
    }

    /// The width of one column in bounds this wide.
    pub fn cell_width(&self, width: f32) -> f32 {
        let across = self.columns.max(1);
        let room = width - self.padding.horizontal() - self.gap_x * (across - 1) as f32;
        room.max(0.0) / across as f32
    }
}

/// A flow layout: children keep their own sizes and fill a line; the one that
/// does not fit starts the next line. Tags, chips, buttons of different widths.
#[derive(Clone, Copy)]
pub struct Wrap {
    pub gap_x: f32,
    pub gap_y: f32,
    pub padding: Edges,
    /// The spare room of a line: after (start), around (center), before (end)
    /// the children, or shared out among them so every line is full (stretch).
    pub line: LayoutAlign,
    /// A child shorter than its line: top, middle, bottom or as tall as the line.
    pub cross: LayoutAlign,
}

impl Wrap {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        gap_x: 12.0,
        gap_y: 12.0,
        padding: Edges::DEFAULT,
        line: LayoutAlign::Start,
        cross: LayoutAlign::Start,
    };
}

impl Default for Wrap {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Wrap {
    pub fn layout_out(&self, bounds: Rect, children: &[LayoutSize], out: &mut [Rect]) {
        let count = children.len().min(out.len());
        let in_ = inset(bounds, self.padding);
        let mut y = in_.y;
        let mut first: usize = 0;
        while first < count {
            // Take children while they fit; a line always holds at least one.
            let mut width: f32 = 0.0;
            let mut height: f32 = 0.0;
            let mut last = first;
            while last < count {
                let w = children[last].w.max(0.0).min(in_.w);
                let next = width + (if last > first { self.gap_x } else { 0.0 }) + w;
                if last > first && next > in_.w + 0.01 {
                    break;
                }
                width = next;
                height = height.max(children[last].h);
                last += 1;
            }
            let items = last - first;
            let spare = (in_.w - width).max(0.0);
            let grow = if self.line == LayoutAlign::Stretch {
                spare / items as f32
            } else {
                0.0
            };
            let mut x = in_.x + place(in_.w, width, self.line);
            for i in first..last {
                let w = children[i].w.max(0.0).min(in_.w) + grow;
                let h = if self.cross == LayoutAlign::Stretch {
                    height
                } else {
                    children[i].h
                };
                out[i] = Rect::new(x, y + place(height, h, self.cross), w, h);
                x += w + self.gap_x;
            }
            y += height + self.gap_y;
            first = last;
        }
    }

    pub fn layout(&self, bounds: Rect, children: &[LayoutSize]) -> Vec<Rect> {
        let mut out = vec![Rect::default(); children.len()];
        self.layout_out(bounds, children, &mut out);
        out
    }
}

#[derive(Clone, Copy, Default)]
pub struct SpringLayoutItem {
    pub x: Bounce,
    pub y: Bounce,
    pub w: Bounce,
    pub h: Bounce,
    /// seconds until it starts toward its target
    pub delay: f32,
}

impl SpringLayoutItem {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        x: Bounce::DEFAULT,
        y: Bounce::DEFAULT,
        w: Bounce::DEFAULT,
        h: Bounce::DEFAULT,
        delay: 0.0,
    };
}

/// Rectangles that ease toward new places when a layout changes: give it the
/// result of a layout every frame and draw rect(i) instead. Children are keyed
/// by index, so "child 3" glides from where it was to where it now belongs.
///
///   springs_.target(grid.layout(area, spans));   // update(): as often as you like
///   springs_.update(dt, style);
///   draw_card(springs_.rect(i));                 // draw()
///
/// The first target() snaps; a child that appears later starts in its place.
#[derive(Clone, Default)]
pub struct SpringLayout {
    /// Seconds between one child starting to move and the next (a re-flow that
    /// ripples through the children instead of moving as one block).
    pub stagger: f32,
    items: Vec<SpringLayoutItem>,
    targets: Vec<Rect>,
    current: Vec<Rect>,
}

impl SpringLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        stagger: 0.0,
        items: Vec::new(),
        targets: Vec::new(),
        current: Vec::new(),
    };

    pub fn snap(&mut self, rects: &[Rect]) {
        self.items.resize_with(rects.len(), Default::default);
        self.targets = rects.to_vec();
        self.current = rects.to_vec();
        for i in 0..rects.len() {
            let item = &mut self.items[i];
            item.x.snap(rects[i].x);
            item.y.snap(rects[i].y);
            item.w.snap(rects[i].w);
            item.h.snap(rects[i].h);
            item.delay = 0.0;
        }
    }

    pub fn target(&mut self, rects: &[Rect]) {
        if self.items.is_empty() {
            self.snap(rects);
            return;
        }
        let before = self.items.len();
        self.items.resize_with(rects.len(), Default::default);
        self.current.resize_with(rects.len(), Default::default);
        self.targets.resize_with(rects.len(), Default::default);
        for i in 0..rects.len() {
            let r = rects[i];
            let item = &mut self.items[i];
            if i >= before {
                // A new child has no "before": it starts where it belongs.
                item.x.snap(r.x);
                item.y.snap(r.y);
                item.w.snap(r.w);
                item.h.snap(r.h);
                self.current[i] = r;
                self.targets[i] = r;
                continue;
            }
            let old = self.targets[i];
            let changed = old.x != r.x || old.y != r.y || old.w != r.w || old.h != r.h;
            self.targets[i] = r;
            if !changed {
                continue;
            }
            // Only a child at rest waits its turn: one already under way (a
            // layout that follows something animated) must not stutter.
            let resting = item.delay <= 0.0
                && item.x.velocity == 0.0
                && item.y.velocity == 0.0
                && item.x.value == item.x.target
                && item.y.value == item.y.target;
            if self.stagger > 0.0 && resting {
                item.delay = self.stagger * i as f32;
            }
            if item.delay <= 0.0 {
                Self::aim(item, r);
            }
        }
    }

    /// Moves at the theme's pace and bounce; reduced motion snaps.
    pub fn update(&mut self, dt: f32, style: &ComponentStyle) {
        if style.reduced_motion {
            // No travel: every child is simply where it belongs.
            for i in 0..self.items.len() {
                let item = &mut self.items[i];
                item.x.snap(self.targets[i].x);
                item.y.snap(self.targets[i].y);
                item.w.snap(self.targets[i].w);
                item.h.snap(self.targets[i].h);
                item.delay = 0.0;
                self.current[i] = self.targets[i];
            }
            return;
        }
        self.update_omega(dt, style.omega(), style.damping());
    }

    pub fn update_omega(&mut self, dt: f32, omega: f32, damping: f32) {
        for i in 0..self.items.len() {
            let item = &mut self.items[i];
            if item.delay > 0.0 {
                item.delay -= dt;
                if item.delay <= 0.0 {
                    item.delay = 0.0;
                    Self::aim(item, self.targets[i]);
                }
            }
            // A position may overshoot. A size that did would make the text in it
            // jump, so sizes are critically damped at least, and never negative.
            ease(&mut item.x, dt, omega, damping);
            ease(&mut item.y, dt, omega, damping);
            ease(&mut item.w, dt, omega, damping.max(1.0));
            ease(&mut item.h, dt, omega, damping.max(1.0));
            self.current[i] = Rect::new(
                item.x.value,
                item.y.value,
                item.w.value.max(0.0),
                item.h.value.max(0.0),
            );
        }
    }

    pub fn count(&self) -> i32 {
        self.current.len() as i32
    }

    /// Where child `index` is now.
    pub fn rect(&self, index: i32) -> Rect {
        self.current[index as usize]
    }

    pub fn rects(&self) -> &[Rect] {
        &self.current
    }

    /// Where it is going.
    pub fn target_rect(&self, index: i32) -> Rect {
        self.targets[index as usize]
    }

    pub fn settled(&self) -> bool {
        for item in &self.items {
            if item.delay > 0.0
                || item.x.value != item.x.target
                || item.y.value != item.y.target
                || item.w.value != item.w.target
                || item.h.value != item.h.target
            {
                return false;
            }
        }
        true
    }

    fn aim(item: &mut SpringLayoutItem, r: Rect) {
        item.x.target = r.x;
        item.y.target = r.y;
        item.w.target = r.w;
        item.h.target = r.h;
    }
}

/// tween::Bounce comes to rest by an absolute threshold that suits values near
/// 1; a coordinate of several hundred pixels keeps a flicker of velocity in
/// its last bits and would never report "settled". A hundredth of a pixel and
/// half a pixel a second are rest for a rectangle.
fn ease(spring: &mut Bounce, dt: f32, omega: f32, damping: f32) {
    spring.update(dt, omega, damping);
    if (spring.value - spring.target).abs() < 0.01 && spring.velocity.abs() < 0.5 {
        spring.snap(spring.target);
    }
}
