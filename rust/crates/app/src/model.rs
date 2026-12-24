// SPDX-License-Identifier: GPL-3.0-or-later
//! glTF scenes on the CPU: positions, normals, texture coordinates, and the
//! base color picture of each material.
use crate::{Error, Platform, Result};
use alloc::{format, string::String, vec, vec::Vec};
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use serde::{Deserialize, de::IgnoredAny};
use zune_png::PngDecoder;
use zune_png::zune_core::{colorspace::ColorSpace, options::DecoderOptions};

mod rig;
pub use rig::{Bones, Pose, Rig, moved};

/// Position, normal, texture coordinates, color and tangent. The color
/// includes the one of the material.
pub type Vertex = [f32; 14];

/// Indices with the same material and place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub first: u32,
    pub count: u32,
    /// Position in [`Model::pictures`].
    pub picture: Option<usize>,
    /// From the vertices to the scene.
    pub place: Mat4,
}

/// Pixels in R8G8B8A8 order.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    /// One white pixel, for parts without a picture.
    pub fn white() -> Self {
        Self {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        }
    }
}

/// A whole scene.
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub parts: Vec<Part>,
    pub pictures: Vec<Picture>,
    /// The joints of each vertex, if the scene has a skin.
    pub bones: Vec<Bones>,
    pub rig: Option<Rig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Gltf {
    #[serde(default)]
    scene: usize,
    scenes: Vec<Scene>,
    nodes: Vec<Node>,
    meshes: Vec<Mesh>,
    accessors: Vec<Accessor>,
    buffer_views: Vec<View>,
    buffers: Vec<Source>,
    #[serde(default)]
    materials: Vec<Material>,
    #[serde(default)]
    textures: Vec<Texture>,
    #[serde(default)]
    images: Vec<Source>,
    #[serde(default)]
    skins: Vec<rig::Skin>,
    #[serde(default)]
    animations: Vec<rig::Animation>,
}

#[derive(Deserialize)]
struct Scene {
    #[serde(default)]
    nodes: Vec<usize>,
}

#[derive(Deserialize)]
struct Node {
    mesh: Option<usize>,
    skin: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    matrix: Option<[f32; 16]>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
}

impl Node {
    fn matrix(&self) -> Mat4 {
        match self.matrix {
            Some(matrix) => Mat4::from_cols_array(&matrix),
            None => Mat4::from_scale_rotation_translation(
                self.scale.map_or(Vec3::ONE, Vec3::from),
                self.rotation.map_or(Quat::IDENTITY, Quat::from_array),
                self.translation.map_or(Vec3::ZERO, Vec3::from),
            ),
        }
    }
}

#[derive(Deserialize)]
struct Mesh {
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
struct Primitive {
    attributes: Attributes,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
}

#[derive(Deserialize)]
struct Attributes {
    #[serde(rename = "POSITION")]
    position: usize,
    #[serde(rename = "NORMAL")]
    normal: Option<usize>,
    #[serde(rename = "TEXCOORD_0")]
    texture: Option<usize>,
    #[serde(rename = "COLOR_0")]
    color: Option<usize>,
    #[serde(rename = "TANGENT")]
    tangent: Option<usize>,
    #[serde(rename = "JOINTS_0")]
    joints: Option<usize>,
    #[serde(rename = "WEIGHTS_0")]
    weights: Option<usize>,
    #[serde(rename = "JOINTS_1")]
    more_joints: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: usize,
    #[serde(default)]
    byte_offset: usize,
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    kind: String,
    sparse: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}

#[derive(Deserialize)]
struct Source {
    uri: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Material {
    pbr_metallic_roughness: Option<Surface>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Surface {
    base_color_texture: Option<Reference>,
    base_color_factor: Option<[f32; 4]>,
}

#[derive(Deserialize)]
struct Reference {
    index: usize,
}

#[derive(Deserialize)]
struct Texture {
    source: Option<usize>,
}

const FLOAT: u32 = 5126;
const TRIANGLES: u32 = 4;
/// Deeper trees are broken files with a node inside itself.
const DEEPEST: usize = 64;

fn at<T>(list: &[T], index: usize) -> Result<&T> {
    list.get(index).ok_or(Error::Data("glTF index"))
}

struct Reader<'a> {
    gltf: &'a Gltf,
    buffers: Vec<Vec<u8>>,
    model: Model,
    /// Position in [`Model::pictures`] of each image already read.
    known: Vec<Option<usize>>,
    folder: &'a str,
    platform: &'a dyn Platform,
    /// The skin of the meshes read so far.
    skin: Option<usize>,
}

impl Reader<'_> {
    fn file(&self, source: &Source) -> Result<Vec<u8>> {
        let uri = source.uri.as_deref();
        let uri = uri.ok_or(Error::Data("glTF without a file name"))?;
        if let Some(data) = uri.strip_prefix("data:") {
            let (kind, text) = data.split_once(',').unwrap_or_default();
            let bytes = kind.ends_with(";base64").then(|| base64(text)).flatten();
            return bytes.ok_or(Error::Data("glTF data"));
        }
        let path = format!("{}/{uri}", self.folder);
        self.platform.read(&path).ok_or(Error::File(path))
    }

    /// Call `each` with the bytes of every element.
    fn elements(
        &self,
        accessor: &Accessor,
        size: usize,
        mut each: impl FnMut(&[u8]),
    ) -> Result<()> {
        let short = Error::Data("glTF buffer is too short");
        if accessor.sparse.is_some() {
            return Err(Error::Data("sparse glTF accessor"));
        }
        let view = at(&self.gltf.buffer_views, accessor.buffer_view)?;
        let buffer = at(&self.buffers, view.buffer)?;
        let end = view.byte_offset.checked_add(view.byte_length);
        let Some(bytes) = end.and_then(|end| buffer.get(view.byte_offset..end)) else {
            return Err(short);
        };
        let stride = view.byte_stride.unwrap_or(size);
        if view.byte_stride.is_some() && (stride < size || !stride.is_multiple_of(4)) {
            return Err(Error::Data("glTF buffer stride"));
        }
        for i in 0..accessor.count {
            let start = i
                .checked_mul(stride)
                .and_then(|n| n.checked_add(accessor.byte_offset));
            let range = start.and_then(|start| Some(start..start.checked_add(size)?));
            let Some(element) = range.and_then(|range| bytes.get(range)) else {
                return Err(short);
            };
            each(element);
        }
        Ok(())
    }

    fn floats<const N: usize>(&self, index: usize) -> Result<Vec<[f32; N]>> {
        let accessor = at(&self.gltf.accessors, index)?;
        let kind = match N {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            16 => "MAT4",
            _ => "VEC4",
        };
        if accessor.component_type != FLOAT || accessor.kind != kind {
            return Err(Error::Data("glTF attribute format"));
        }
        let mut out = Vec::new();
        self.elements(accessor, N * 4, |bytes| {
            let mut words = bytes.chunks_exact(4);
            out.push(core::array::from_fn(|_| {
                let word = words.next().unwrap_or_default();
                f32::from_le_bytes(word.try_into().unwrap_or_default())
            }));
        })?;
        Ok(out)
    }

    fn indices(&self, index: usize) -> Result<Vec<u32>> {
        let accessor = at(&self.gltf.accessors, index)?;
        let size = match accessor.component_type {
            5121 => 1,
            5123 => 2,
            5125 => 4,
            _ => return Err(Error::Data("glTF index format")),
        };
        if accessor.kind != "SCALAR" {
            return Err(Error::Data("glTF index format"));
        }
        let mut out = Vec::new();
        self.elements(accessor, size, |bytes| {
            let mut word = [0; 4];
            word[..size].copy_from_slice(bytes);
            out.push(u32::from_le_bytes(word));
        })?;
        Ok(out)
    }

    /// Colors with three or four parts. The fourth is not used.
    fn colors(&self, index: usize) -> Result<Vec<[f32; 3]>> {
        if at(&self.gltf.accessors, index)?.kind == "VEC3" {
            return self.floats(index);
        }
        let colors = self.floats::<4>(index)?;
        Ok(colors.into_iter().map(|[r, g, b, _]| [r, g, b]).collect())
    }

    /// Read the base color picture of a material, once.
    fn picture(&mut self, material: usize) -> Result<Option<usize>> {
        let gltf = self.gltf;
        let surface = at(&gltf.materials, material)?
            .pbr_metallic_roughness
            .as_ref();
        let Some(texture) = surface.and_then(|s| s.base_color_texture.as_ref()) else {
            return Ok(None);
        };
        let source = at(&gltf.textures, texture.index)?.source;
        let source = source.ok_or(Error::Data("glTF texture"))?;
        if let Some(known) = *at(&self.known, source)? {
            return Ok(Some(known));
        }
        let picture = decode(&self.file(at(&gltf.images, source)?)?)?;
        let index = self.model.pictures.len();
        self.model.pictures.push(picture);
        self.known[source] = Some(index);
        Ok(Some(index))
    }

    fn primitive(&mut self, primitive: &Primitive, place: Mat4, skin: Option<usize>) -> Result<()> {
        if primitive.mode.is_some_and(|mode| mode != TRIANGLES) {
            return Err(Error::Data("glTF primitive"));
        }
        let positions = self.floats::<3>(primitive.attributes.position)?;
        let normals = match primitive.attributes.normal {
            Some(index) => self.floats::<3>(index)?,
            None => vec![[0.0; 3]; positions.len()],
        };
        let textures = match primitive.attributes.texture {
            Some(index) => self.floats::<2>(index)?,
            None => vec![[0.0; 2]; positions.len()],
        };
        let count = positions.len();
        let mut colors = match primitive.attributes.color {
            Some(index) => self.colors(index)?,
            None => vec![[1.0; 3]; count],
        };
        let tangents = match primitive.attributes.tangent {
            Some(index) => self.floats::<4>(index)?,
            None => vec![[0.0; 4]; count],
        };
        let lengths = [normals.len(), textures.len(), colors.len(), tangents.len()];
        if lengths != [count; 4] {
            return Err(Error::Data("glTF attribute count"));
        }
        let indices = match primitive.indices {
            Some(index) => self.indices(index)?,
            None => (0..count as u32).collect(),
        };
        if indices.iter().any(|&i| i as usize >= count) {
            return Err(Error::Data("glTF index"));
        }
        let mut picture = None;
        if let Some(index) = primitive.material {
            picture = self.picture(index)?;
            let material = at(&self.gltf.materials, index)?;
            let surface = material.pbr_metallic_roughness.as_ref();
            if let Some(factor) = surface.and_then(|s| s.base_color_factor) {
                for color in &mut colors {
                    for (part, factor) in color.iter_mut().zip(factor) {
                        *part *= factor;
                    }
                }
            }
        }
        if let Some(skin) = skin {
            let bones = self.bones(&primitive.attributes, skin, count)?;
            self.model.bones.extend(bones);
        }
        let model = &mut self.model;
        let base = model.vertices.len() as u32;
        model.parts.push(Part {
            first: model.indices.len() as u32,
            count: indices.len() as u32,
            picture,
            place,
        });
        model.indices.extend(indices.iter().map(|i| base + i));
        for (i, [x, y, z]) in positions.into_iter().enumerate() {
            let ([nx, ny, nz], [u, v]) = (normals[i], textures[i]);
            let ([r, g, b], [tx, ty, tz, _]) = (colors[i], tangents[i]);
            let vertex = [x, y, z, nx, ny, nz, u, v, r, g, b, tx, ty, tz];
            model.vertices.push(vertex);
        }
        Ok(())
    }

    fn node(&mut self, index: usize, parent: Mat4, depth: usize) -> Result<()> {
        if depth > DEEPEST {
            return Err(Error::Data("glTF nodes"));
        }
        let gltf = self.gltf;
        let node = at(&gltf.nodes, index)?;
        let place = parent * node.matrix();
        for &child in &node.children {
            self.node(child, place, depth + 1)?;
        }
        if let Some(mesh) = node.mesh {
            // The joints place such a mesh, and its own node does not count.
            let place = node.skin.map_or(place, |_| Mat4::IDENTITY);
            if let Some(skin) = node.skin
                && self.skin.replace(skin).is_some_and(|other| other != skin)
            {
                return Err(Error::Data("glTF scene with two skins"));
            }
            for primitive in &at(&gltf.meshes, mesh)?.primitives {
                self.primitive(primitive, place, node.skin)?;
            }
        }
        Ok(())
    }
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for group in text.chunks(4) {
        let mut word = 0;
        for &letter in group {
            let value = match letter {
                b'A'..=b'Z' => letter - b'A',
                b'a'..=b'z' => letter - b'a' + 26,
                b'0'..=b'9' => letter - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            word = word << 6 | u32::from(value);
        }
        word <<= 6 * (4 - group.len());
        // One letter alone is less than a byte.
        let count = group.len().checked_sub(1).filter(|&n| n > 0)?;
        out.extend_from_slice(&word.to_be_bytes()[1..=count]);
    }
    Some(out)
}

fn decode(file: &[u8]) -> Result<Picture> {
    let options = DecoderOptions::default().png_set_strip_to_8bit(true);
    let mut decoder = PngDecoder::new_with_options(file, options);
    let broken = |_| Error::Data("PNG file");
    let pixels = decoder.decode_raw().map_err(broken)?;
    let (Some((width, height)), Some(colors)) =
        (decoder.get_dimensions(), decoder.get_colorspace())
    else {
        return Err(Error::Data("PNG file"));
    };
    let pixels = match colors {
        ColorSpace::RGBA => pixels,
        ColorSpace::RGB => pixels
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return Err(Error::Data("PNG colors")),
    };
    if pixels.is_empty() || pixels.len() != width * height * 4 {
        return Err(Error::Data("PNG size"));
    }
    Ok(Picture {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}

impl Model {
    /// Read a `.gltf` file and the files that it names.
    pub fn read(platform: &dyn Platform, path: &str) -> Result<Self> {
        let text = platform
            .read(path)
            .ok_or_else(|| Error::File(path.into()))?;
        let gltf: Gltf = serde_json::from_slice(&text).map_err(|_| Error::Data("glTF file"))?;
        let mut reader = Reader {
            gltf: &gltf,
            buffers: Vec::new(),
            model: Self {
                vertices: Vec::new(),
                indices: Vec::new(),
                parts: Vec::new(),
                pictures: Vec::new(),
                bones: Vec::new(),
                rig: None,
            },
            skin: None,
            known: vec![None; gltf.images.len()],
            folder: path.rsplit_once('/').map_or(".", |(folder, _)| folder),
            platform,
        };
        for buffer in &gltf.buffers {
            let bytes = reader.file(buffer)?;
            reader.buffers.push(bytes);
        }
        for &root in &at(&gltf.scenes, gltf.scene)?.nodes {
            reader.node(root, Mat4::IDENTITY, 0)?;
        }
        if reader.model.indices.is_empty() {
            return Err(Error::Data("empty glTF scene"));
        }
        if let Some(skin) = reader.skin {
            if reader.model.bones.len() != reader.model.vertices.len() {
                return Err(Error::Data("glTF mesh without a skin"));
            }
            reader.model.rig = Some(reader.rig(skin)?);
        }
        Ok(reader.model)
    }

    /// Move every vertex to its place in the scene.
    pub fn bake(&mut self) {
        for part in &mut self.parts {
            let place = core::mem::replace(&mut part.place, Mat4::IDENTITY);
            let turn = Mat3::from_mat4(place);
            // Each part has its own vertices, in one piece.
            let range = part.first as usize..(part.first + part.count) as usize;
            let used = &self.indices[range];
            let (Some(&low), Some(&high)) = (used.iter().min(), used.iter().max()) else {
                continue;
            };
            for v in &mut self.vertices[low as usize..=high as usize] {
                let position = place.transform_point3(Vec3::new(v[0], v[1], v[2]));
                let normal = (turn * Vec3::new(v[3], v[4], v[5])).normalize_or_zero();
                v[..3].copy_from_slice(&position.to_array());
                v[3..6].copy_from_slice(&normal.to_array());
            }
        }
    }

    /// Center the scene at the origin and scale it to `height`.
    pub fn fit(&mut self, height: f32) -> Result<()> {
        let mut low = Vec3::INFINITY;
        let mut high = Vec3::NEG_INFINITY;
        for v in &self.vertices {
            let position = Vec3::new(v[0], v[1], v[2]);
            (low, high) = (low.min(position), high.max(position));
        }
        let scale = height / (high.y - low.y);
        if !scale.is_finite() {
            return Err(Error::Data("flat glTF scene"));
        }
        let center = (low + high) / 2.0;
        for v in &mut self.vertices {
            for axis in 0..3 {
                v[axis] = (v[axis] - center[axis]) * scale;
            }
        }
        Ok(())
    }

    /// glTF's Y axis points up, and the samples' points down.
    pub fn flip(&mut self) {
        for v in &mut self.vertices {
            v[1] = -v[1];
            v[4] = -v[4];
        }
    }
}

/// Numbers in the order that the shaders read them.
pub fn floats(matrices: &[Mat4], vectors: &[Vec4]) -> Vec<f32> {
    let matrices = matrices.iter().flat_map(Mat4::to_cols_array);
    let vectors = vectors.iter().flat_map(|v| v.to_array());
    matrices.chain(vectors).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::Desk;

    pub const SMALL: &str = include_str!("../fixtures/small.gltf");

    fn read(text: &str) -> Result<Model> {
        Model::read(&Desk::with(text), "models/small.gltf")
    }

    #[test]
    fn nodes_and_materials_are_followed() {
        let mut model = read(SMALL).unwrap();
        assert_eq!(model.vertices[1][..3], [2.0, 0.0, 0.0]);
        model.bake();
        let normal = [0.0, 0.0, 1.0];
        let corner = |x: f32, y: f32| [x, y, 0.0];
        for (i, position) in [corner(2.0, 0.0), corner(6.0, 0.0), corner(2.0, 8.0)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(model.vertices[i][..3], position);
            assert_eq!(model.vertices[i][3..6], normal);
            assert_eq!(model.vertices[i][8..11], [0.5, 1.0, 0.25]);
            // The second primitive has positions only.
            assert_eq!(model.vertices[i + 3][3..8], [0.0; 5]);
            assert_eq!(model.vertices[i + 3][8..11], [1.0; 3]);
        }
        assert_eq!(model.vertices[2][6..8], [0.0, 1.0]);
        assert_eq!(model.indices, [0, 1, 2, 3, 4, 5]);
        let part = |first, picture| Part {
            first,
            count: 3,
            picture,
            place: Mat4::IDENTITY,
        };
        assert_eq!(model.parts, [part(0, Some(0)), part(3, None)]);
        let picture = &model.pictures[0];
        assert_eq!((picture.width, picture.height), (4, 2));
        assert_eq!(picture.pixels[..8], [0, 0, 30, 255, 0, 60, 30, 255]);
    }

    #[test]
    fn scenes_are_centered_and_flipped() {
        let mut model = read(SMALL).unwrap();
        model.bake();
        model.fit(2.0).unwrap();
        assert_eq!(model.vertices[0][..3], [-0.5, -1.0, 0.0]);
        assert_eq!(model.vertices[2][..3], [-0.5, 1.0, 0.0]);
        model.flip();
        assert_eq!(model.vertices[2][1], -1.0);
        for v in &mut model.vertices {
            v[1] = 0.0;
        }
        assert!(model.fit(2.0).is_err());
    }

    #[test]
    fn embedded_files_are_decoded() {
        let decoded = |text| base64(text).map(|b| String::from_utf8(b).unwrap());
        for (text, bytes) in [
            ("", ""),
            ("TWE=", "Ma"),
            ("TQ==", "M"),
            ("TWFuTWFu", "ManMan"),
        ] {
            assert_eq!(decoded(text).as_deref(), Some(bytes));
        }
        assert_eq!(
            [decoded("TWFuT"), decoded("T-=="), decoded("\u{e9}")],
            [const { None }; 3]
        );
    }

    /// A broken file must be refused and never stop the program.
    #[test]
    fn broken_files_are_refused() {
        for (from, to) in [
            ("\"count\": 3", "\"count\": 4"),
            ("\"count\": 3", "\"count\": 18446744073709551615"),
            ("\"byteOffset\": 96", "\"byteOffset\": 18446744073709551615"),
            // Half of a float is not an index.
            ("\"byteOffset\": 96", "\"byteOffset\": 42"),
            ("\"children\": [1]", "\"children\": [0]"),
            ("\"children\": [1]", "\"children\": [9]"),
            ("\"mesh\": 0", "\"mesh\": 7"),
            ("\"material\": 0", "\"material\": 5"),
            ("\"source\": 0", "\"source\": 5"),
            ("5123", "5122"),
            ("\"VEC2\"", "\"VEC4\""),
            ("\"indices\": 3}", "\"indices\": 3, \"mode\": 1}"),
            ("small.png", "small.gltf"),
            ("small.bin", "data:,"),
            ("small.bin", "data:a/b;base64,AAAA"),
            ("small.bin", "data:a/b;base64,A*=="),
            ("\"nodes\": [0]", "\"nodes\": []"),
            ("\"asset\"", "asset"),
        ] {
            assert!(SMALL.contains(from));
            assert!(read(&SMALL.replacen(from, to, 1)).is_err(), "{from} {to}");
        }
    }
}
