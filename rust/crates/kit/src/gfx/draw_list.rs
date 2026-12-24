// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! 2D draw list: instanced shapes, glyphs and images.

use crate::gfx::font::{Align, Font, GlyphQuad};
use crate::gfx::triangulate::triangulate;
use alloc::vec::Vec;
use core::cell::{Ref, RefCell};
use core::f32::consts::TAU;

/// The virtual canvas every screen is laid out in; the viewport scales it to
/// the surface (1080p, 1440p or 4K) so layouts never deal with real pixels.
pub const VIRTUAL_WIDTH: f32 = 1920.0;
pub const VIRTUAL_HEIGHT: f32 = 1080.0;

/// Straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// Opaque black.
    pub const DEFAULT: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// From 0xRRGGBB.
    pub const fn rgb(hex: u32, alpha: f32) -> Self {
        Self::new(
            ((hex >> 16) & 0xff) as f32 / 255.0,
            ((hex >> 8) & 0xff) as f32 / 255.0,
            (hex & 0xff) as f32 / 255.0,
            alpha,
        )
    }

    /// The same colour with its alpha multiplied.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self::new(self.r, self.g, self.b, self.a * alpha)
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Linear blend of two colours (alpha included).
pub const fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const DEFAULT: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The square around a circle.
    const fn around(cx: f32, cy: f32, radius: f32) -> Self {
        Self::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0)
    }

    pub const fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }

    pub const fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }

    /// Shrinks the rectangle on every side (grows it when amount is negative).
    pub const fn inset(self, amount: f32) -> Self {
        Self::new(
            self.x + amount,
            self.y + amount,
            self.w - 2.0 * amount,
            self.h - 2.0 * amount,
        )
    }
}

/// Font atlases stay bound for the whole draw, so text never breaks a run of
/// shapes: a font's texture is this base plus a slot number (1..=FONT_SLOTS).
pub const FONT_HANDLE_BASE: u32 = 0xf000_0000;
pub const FONT_SLOTS: u32 = 6;

pub const fn is_font_handle(texture: u32) -> bool {
    texture & 0xffff_fff0 == FONT_HANDLE_BASE
}

/// Shape modes understood by the batch shader (keep in sync with kit/batch.frag).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// fill (gradient) plus optional border; can rotate
    RoundedRect = 0,
    /// SDF text from the run's texture
    Glyph = 1,
    /// soft rounded-rect falloff (also used for glows)
    Shadow = 2,
    /// texture over the rect, tinted, optional rounded corners
    Image = 3,
    /// line segment with round caps
    Capsule = 4,
    /// isosceles triangle pointing up inside the rect
    Triangle = 5,
    /// five-pointed star inscribed in the rect
    Star = 6,
    /// ring sector: gauges, spinners, radial menus
    Arc = 7,
    /// rectangle with cut (45 degree) corners, optional border
    Chamfer = 8,
}

/// One instanced quad; field order matches the vertex attributes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Instance {
    /// x, y, w, h in virtual pixels
    pub rect: [f32; 4],
    /// rgba (straight alpha)
    pub color_top: [f32; 4],
    pub color_bottom: [f32; 4],
    pub border_color: [f32; 4],
    /// radius|range|start angle, border|thickness, softness|font slot, shape
    pub params: [f32; 4],
    /// uv rect, segment endpoints, rotation or sweep (per shape)
    pub extra: [f32; 4],
}

/// One vertex of a filled polygon mesh.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
}

/// Consecutive instances (or mesh vertices) sharing a texture and clip rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub first: u32,
    pub count: u32,
    /// the renderer's name for a texture, 0 for none
    pub texture: u32,
    /// first and count tell mesh vertices instead of instances
    pub mesh: bool,
    /// virtual pixels
    pub clip: Option<Rect>,
}

#[derive(Clone, Copy)]
struct Transform {
    scale: f32,
    dx: f32,
    dy: f32,
}

const IDENTITY: Transform = Transform {
    scale: 1.0,
    dx: 0.0,
    dy: 0.0,
};

/// What a list has recorded.
pub struct Recording {
    pub instances: Vec<Instance>,
    pub runs: Vec<Run>,
    pub mesh: Vec<MeshVertex>,
    clips: Vec<Rect>,
    transforms: Vec<Transform>,
    opacities: Vec<f32>,
    transform: Transform,
    opacity: f32,
    glyphs: Vec<GlyphQuad>,
    indices: Vec<u32>,
}

impl Recording {
    /// Adds an instance to the current run, or to a new one.
    fn append(
        &mut self,
        texture: u32,
        r: Rect,
        shape: Shape,
        top: Color,
        bottom: Color,
    ) -> &mut Instance {
        let clip = self.clips.last().copied();
        let first = self.instances.len() as u32;
        match self.runs.last_mut() {
            Some(run)
                if !run.mesh
                    && run.clip == clip
                    && (run.texture == texture || texture == 0 || run.texture == 0) =>
            {
                // Untextured instances can share a textured run.
                if texture != 0 {
                    run.texture = texture;
                }
                run.count += 1;
            }
            _ => self.runs.push(Run {
                first,
                count: 1,
                texture,
                mesh: false,
                clip,
            }),
        }
        let r = self.apply(r);
        self.instances.push(Instance {
            rect: [r.x, r.y, r.w, r.h],
            color_top: self.color(top),
            color_bottom: self.color(bottom),
            params: [0.0, 0.0, 0.0, shape as u32 as f32],
            ..Instance::default()
        });
        let last = self.instances.len() - 1;
        &mut self.instances[last]
    }

    fn apply(&self, r: Rect) -> Rect {
        let scale = self.transform.scale;
        Rect::new(
            self.apply_x(r.x),
            self.apply_y(r.y),
            r.w * scale,
            r.h * scale,
        )
    }

    fn apply_x(&self, x: f32) -> f32 {
        x * self.transform.scale + self.transform.dx
    }

    fn apply_y(&self, y: f32) -> f32 {
        y * self.transform.scale + self.transform.dy
    }

    fn color(&self, c: Color) -> [f32; 4] {
        [c.r, c.g, c.b, c.a * self.opacity]
    }

    fn image(&mut self, texture: u32, r: Rect, uv: Rect, top: Color, bottom: Color, radius: f32) {
        let radius = radius * self.transform.scale;
        let i = self.append(texture, r, Shape::Image, top, bottom);
        i.params[0] = radius;
        i.extra = [uv.x, uv.y, uv.x + uv.w, uv.y + uv.h];
    }
}

/// Records a frame of 2D drawing in the virtual coordinate space. Transforms
/// (for transitions) apply on the CPU; clip rectangles and texture changes
/// start new runs. Many painters share one list, so it takes shapes through a
/// shared reference.
///
/// Angles are in radians, measured clockwise from 12 o'clock.
pub struct DrawList(RefCell<Recording>);

impl Default for DrawList {
    fn default() -> Self {
        Self(RefCell::new(Recording {
            instances: Vec::new(),
            runs: Vec::new(),
            mesh: Vec::new(),
            clips: Vec::new(),
            transforms: Vec::new(),
            opacities: Vec::new(),
            transform: IDENTITY,
            opacity: 1.0,
            glyphs: Vec::new(),
            indices: Vec::new(),
        }))
    }
}

impl DrawList {
    pub fn clear(&self) {
        let list = &mut *self.0.borrow_mut();
        list.instances.clear();
        list.mesh.clear();
        list.runs.clear();
        list.clips.clear();
        list.transforms.clear();
        list.opacities.clear();
        list.transform = IDENTITY;
        list.opacity = 1.0;
    }

    /// What was recorded so far.
    pub fn recording(&self) -> Ref<'_, Recording> {
        self.0.borrow()
    }

    pub fn instances(&self) -> Ref<'_, [Instance]> {
        Ref::map(self.0.borrow(), |list| &list.instances[..])
    }

    pub fn rounded_rect(&self, r: Rect, radius: f32, fill: Color) {
        self.gradient_rect(r, radius, fill, fill);
    }

    /// Vertical gradient (top to bottom).
    pub fn gradient_rect(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        self.plate(
            r,
            radius,
            0.0,
            Shape::RoundedRect,
            top,
            bottom,
            None,
            [0.0; 2],
        );
    }

    /// Horizontal gradient (left to right).
    pub fn gradient_rect_h(&self, r: Rect, radius: f32, left: Color, right: Color) {
        // The shader blends along x instead of y.
        self.plate(
            r,
            radius,
            0.0,
            Shape::RoundedRect,
            left,
            right,
            None,
            [0.0, 1.0],
        );
    }

    pub fn bordered_rect(
        &self,
        r: Rect,
        radius: f32,
        fill: Color,
        border: f32,
        border_color: Color,
    ) {
        self.plate(
            r,
            radius,
            border,
            Shape::RoundedRect,
            fill,
            fill,
            Some(border_color),
            [0.0; 2],
        );
    }

    /// Rectangle whose corners are cut at 45 degrees by `cut` pixels (sci-fi
    /// panels, tags). border > 0 adds an inner border like bordered_rect.
    pub fn chamfer_rect(&self, r: Rect, cut: f32, fill: Color, border: f32, border_color: Color) {
        self.plate(
            r,
            cut,
            border,
            Shape::Chamfer,
            fill,
            fill,
            Some(border_color),
            [0.0; 2],
        );
    }

    /// Rounded rectangle turned about its centre.
    pub fn rotated_rect(&self, r: Rect, radius: f32, angle: f32, fill: Color) {
        self.plate(
            r,
            radius,
            0.0,
            Shape::RoundedRect,
            fill,
            fill,
            None,
            [angle, 0.0],
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn plate(
        &self,
        r: Rect,
        radius: f32,
        border: f32,
        shape: Shape,
        top: Color,
        bottom: Color,
        border_color: Option<Color>,
        extra: [f32; 2],
    ) {
        let list = &mut *self.0.borrow_mut();
        let scale = list.transform.scale;
        let border_color = border_color.map_or([0.0; 4], |color| list.color(color));
        let i = list.append(0, r, shape, top, bottom);
        i.border_color = border_color;
        i.params[0] = radius * scale;
        i.params[1] = border * scale;
        i.extra[..2].copy_from_slice(&extra);
    }

    pub fn shadow(&self, r: Rect, radius: f32, softness: f32, color: Color) {
        let list = &mut *self.0.borrow_mut();
        let scale = list.transform.scale;
        let i = list.append(0, r, Shape::Shadow, color, color);
        i.params[0] = radius * scale;
        i.params[2] = (softness * scale).max(0.5);
    }

    /// Coloured light spilling `spread` pixels out of a rounded rectangle.
    pub fn glow(&self, r: Rect, radius: f32, spread: f32, color: Color) {
        self.shadow(r, radius, spread, color);
    }

    pub fn circle(&self, cx: f32, cy: f32, radius: f32, fill: Color) {
        self.rounded_rect(Rect::around(cx, cy, radius), radius, fill);
    }

    pub fn ring(&self, cx: f32, cy: f32, radius: f32, thickness: f32, color: Color) {
        let inside = Color { a: 0.0, ..color };
        self.bordered_rect(
            Rect::around(cx, cy, radius),
            radius,
            inside,
            thickness,
            color,
        );
    }

    /// Ring sector centred on (cx, cy): radius is the outer edge. With
    /// round_caps the ends are half discs, otherwise they are cut straight.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        start: f32,
        sweep: f32,
        color: Color,
        round_caps: bool,
    ) {
        if sweep <= 0.0 || thickness <= 0.0 {
            return;
        }
        let list = &mut *self.0.borrow_mut();
        let scale = list.transform.scale;
        let i = list.append(0, Rect::around(cx, cy, radius), Shape::Arc, color, color);
        i.params[0] = start;
        i.params[1] = thickness * scale;
        i.extra = [sweep.min(TAU), if round_caps { 0.0 } else { 1.0 }, 0.0, 0.0];
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
        let list = &mut *self.0.borrow_mut();
        let half = thickness * 0.5;
        let bounds = Rect::new(
            x1.min(x2) - half,
            y1.min(y2) - half,
            (x2 - x1).abs() + thickness,
            (y2 - y1).abs() + thickness,
        );
        let ends = [
            list.apply_x(x1),
            list.apply_y(y1),
            list.apply_x(x2),
            list.apply_y(y2),
        ];
        let scale = list.transform.scale;
        let i = list.append(0, bounds, Shape::Capsule, color, color);
        i.params[1] = thickness * scale;
        i.extra = ends;
    }

    /// Triangle filling r, pointing up; angle turns it about its centre
    /// (1.5708 points right). outline > 0 draws only a stroke of that width.
    pub fn triangle(&self, r: Rect, fill: Color, outline: f32, angle: f32) {
        let list = &mut *self.0.borrow_mut();
        let scale = list.transform.scale;
        let i = list.append(0, r, Shape::Triangle, fill, fill);
        i.params[1] = outline * scale;
        i.extra[0] = angle;
    }

    /// Five-pointed star centred at (cx, cy); outline > 0 draws only a stroke.
    pub fn star(&self, cx: f32, cy: f32, radius: f32, fill: Color, outline: f32) {
        let list = &mut *self.0.borrow_mut();
        let scale = list.transform.scale;
        let i = list.append(0, Rect::around(cx, cy, radius), Shape::Star, fill, fill);
        i.params[1] = outline * scale;
    }

    /// uv is the texture rectangle (0..1); see FULL_UV and CANVAS_UV.
    pub fn image(&self, texture: u32, r: Rect, uv: Rect, tint: Color, radius: f32) {
        self.0
            .borrow_mut()
            .image(texture, r, uv, tint, tint, radius);
    }

    /// The same with a tint that blends from top to bottom: reflections and
    /// images that fade out need no cover-up rectangle.
    pub fn image_gradient(
        &self,
        texture: u32,
        r: Rect,
        uv: Rect,
        top: Color,
        bottom: Color,
        radius: f32,
    ) {
        self.0
            .borrow_mut()
            .image(texture, r, uv, top, bottom, radius);
    }

    /// The blurred copy of what is behind r, for frosted panels. texture is the
    /// frame's glass texture.
    pub fn glass(&self, texture: u32, r: Rect, radius: f32, tint: Color) {
        let list = &mut *self.0.borrow_mut();
        // The glass texture holds the whole virtual canvas, bottom row first.
        let t = list.apply(r);
        let uv = Rect::new(
            t.x / VIRTUAL_WIDTH,
            1.0 - t.y / VIRTUAL_HEIGHT,
            t.w / VIRTUAL_WIDTH,
            -t.h / VIRTUAL_HEIGHT,
        );
        list.image(texture, r, uv, tint, tint, radius);
    }

    /// Filled simple polygon (convex or concave) from interleaved x, y pairs, of
    /// which `count` are used. Edges are not anti-aliased by the shader: keep
    /// polygons small or thin.
    pub fn polygon(&self, xy: &[f32], count: i32, fill: Color) {
        let list = &mut *self.0.borrow_mut();
        let mut indices = core::mem::take(&mut list.indices);
        indices.clear();
        triangulate(xy, count, &mut indices);
        if !indices.is_empty() {
            let clip = list.clips.last().copied();
            let first = list.mesh.len() as u32;
            let count = indices.len() as u32;
            match list.runs.last_mut() {
                Some(run) if run.mesh && run.clip == clip => run.count += count,
                _ => list.runs.push(Run {
                    first,
                    count,
                    texture: 0,
                    mesh: true,
                    clip,
                }),
            }
            let color = list.color(fill);
            for index in &indices {
                let at = 2 * *index as usize;
                let position = [list.apply_x(xy[at]), list.apply_y(xy[at + 1])];
                list.mesh.push(MeshVertex { position, color });
            }
        }
        list.indices = indices;
    }

    /// font_texture is the texture holding font's atlas. tracking adds pixels
    /// between glyphs (small caps labels use 2-4). Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        font: &Font,
        font_texture: u32,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
        tracking: f32,
    ) -> f32 {
        let list = &mut *self.0.borrow_mut();
        let mut glyphs = core::mem::take(&mut list.glyphs);
        glyphs.clear();
        let width = font.layout(text, x, baseline, size, align, &mut glyphs, tracking);
        let range = font.sdf_range(size) * list.transform.scale;
        // A font handle names a slot the shader samples by itself: such glyphs
        // join the current run. Any other texture is bound per run, as images are.
        let (texture, slot) = if is_font_handle(font_texture) {
            (0, (font_texture & 0xf) as f32)
        } else {
            (font_texture, 0.0)
        };
        for glyph in &glyphs {
            let r = Rect::new(glyph.x0, glyph.y0, glyph.x1 - glyph.x0, glyph.y1 - glyph.y0);
            let i = list.append(texture, r, Shape::Glyph, color, color);
            i.params[0] = range;
            i.params[2] = slot;
            i.extra = [glyph.u0, glyph.v0, glyph.u1, glyph.v1];
        }
        list.glyphs = glyphs;
        width
    }

    pub fn push_clip(&self, r: Rect) {
        let list = &mut *self.0.borrow_mut();
        let r = list.apply(r);
        let r = list.clips.last().map_or(r, |outer| intersect(*outer, r));
        list.clips.push(r);
    }

    pub fn pop_clip(&self) {
        self.0.borrow_mut().clips.pop();
    }

    /// Scales about (origin_x, origin_y), then translates; composes with the
    /// current transform. Used for card zooms, slides and fades.
    pub fn push_transform(&self, scale: f32, origin_x: f32, origin_y: f32, dx: f32, dy: f32) {
        let list = &mut *self.0.borrow_mut();
        let outer = list.transform;
        list.transforms.push(outer);
        // New local mapping: p -> origin + (p - origin) * scale + d, then the parent.
        let local_dx = origin_x - origin_x * scale + dx;
        let local_dy = origin_y - origin_y * scale + dy;
        list.transform = Transform {
            scale: outer.scale * scale,
            dx: outer.dx + outer.scale * local_dx,
            dy: outer.dy + outer.scale * local_dy,
        };
    }

    pub fn pop_transform(&self) {
        let list = &mut *self.0.borrow_mut();
        if let Some(outer) = list.transforms.pop() {
            list.transform = outer;
        }
    }

    pub fn push_opacity(&self, opacity: f32) {
        let list = &mut *self.0.borrow_mut();
        list.opacities.push(list.opacity);
        list.opacity *= opacity.clamp(0.0, 1.0);
    }

    pub fn pop_opacity(&self) {
        let list = &mut *self.0.borrow_mut();
        if let Some(outer) = list.opacities.pop() {
            list.opacity = outer;
        }
    }

    pub fn empty(&self) -> bool {
        let list = self.0.borrow();
        list.instances.is_empty() && list.mesh.is_empty()
    }
}

/// The whole texture, for images uploaded top row first.
pub const FULL_UV: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);
/// The whole texture, for canvases (rendered bottom row first).
pub const CANVAS_UV: Rect = Rect::new(0.0, 1.0, 1.0, -1.0);

/// Letterboxes a virtual canvas into a surface: surface = virtual * scale + offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

pub fn fit_viewport(
    surface_width: u32,
    surface_height: u32,
    virtual_width: f32,
    virtual_height: f32,
) -> Viewport {
    let (width, height) = (surface_width as f32, surface_height as f32);
    let scale = (width / virtual_width).min(height / virtual_height);
    Viewport {
        scale,
        offset_x: (width - virtual_width * scale) * 0.5,
        offset_y: (height - virtual_height * scale) * 0.5,
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}
