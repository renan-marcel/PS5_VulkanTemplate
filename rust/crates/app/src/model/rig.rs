// SPDX-License-Identifier: GPL-3.0-or-later
//! Joints that move the vertices of a model, and the clips that move them.
use super::{Accessor, Attributes, Error, Reader, Result, Vertex, at};
use alloc::{string::String, vec, vec::Vec};
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use serde::Deserialize;

/// Up to four joints of a vertex, and how much each one moves it. The sum of
/// the weights is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bones {
    pub joints: [u32; 4],
    pub weights: [f32; 4],
}

impl Bones {
    /// The same for a shader: two joints in each of the first two words, then
    /// the weights.
    pub fn words(&self) -> [u32; 6] {
        let ([a, b, c, d], [x, y, z, w]) = (self.joints, self.weights.map(f32::to_bits));
        [a | b << 16, c | d << 16, x, y, z, w]
    }
}

/// Where a joint is, seen from its parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub scale: Vec3,
    pub turn: Quat,
    pub place: Vec3,
}

impl Pose {
    fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.turn, self.place)
    }

    /// From this pose to another one.
    pub fn mix(&self, to: &Self, part: f32) -> Self {
        Self {
            scale: self.scale.lerp(to.scale, part),
            // This takes the shorter way.
            turn: self.turn.slerp(to.turn, part),
            place: self.place.lerp(to.place, part),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Path {
    Scale,
    Turn,
    Place,
}

/// One value of one node over time.
struct Track {
    node: usize,
    path: Path,
    /// Stay at each value until the next one.
    jumps: bool,
    times: Vec<f32>,
    values: Vec<Vec4>,
}

impl Track {
    /// Before the first time and after the last one, the value stays.
    fn apply(&self, time: f32, pose: &mut Pose) {
        let next = self.times.partition_point(|&t| t <= time);
        let from = next.saturating_sub(1);
        let to = next.min(self.times.len() - 1);
        let length = self.times[to] - self.times[from];
        let part = match length > 0.0 && !self.jumps {
            true => ((time - self.times[from]) / length).clamp(0.0, 1.0),
            false => 0.0,
        };
        let (a, b) = (self.values[from], self.values[to]);
        match self.path {
            Path::Scale => pose.scale = a.lerp(b, part).truncate(),
            Path::Place => pose.place = a.lerp(b, part).truncate(),
            Path::Turn => pose.turn = Quat::from_vec4(a).slerp(Quat::from_vec4(b), part),
        }
    }
}

/// A movement.
pub struct Clip {
    pub name: String,
    /// In seconds.
    pub length: f32,
    tracks: Vec<Track>,
}

/// The nodes of a scene with a skin, and their clips.
pub struct Rig {
    rest: Vec<Pose>,
    parents: Vec<Option<usize>>,
    /// Every node after its parent.
    order: Vec<usize>,
    /// The node of each joint, and the way back from where the joint rests.
    joints: Vec<(usize, Mat4)>,
    pub clips: Vec<Clip>,
}

impl Rig {
    /// Number of joints.
    pub fn len(&self) -> usize {
        self.joints.len()
    }

    /// Every node where the file has it.
    pub fn rest(&self) -> Vec<Pose> {
        self.rest.clone()
    }

    /// Every node at a time of a clip. Those without a track stay at rest.
    pub fn pose(&self, clip: usize, time: f32) -> Vec<Pose> {
        let mut poses = self.rest();
        for track in self.clips.get(clip).map_or(&[][..], |clip| &clip.tracks) {
            track.apply(time, &mut poses[track.node]);
        }
        poses
    }

    /// From each node to the scene.
    fn places(&self, poses: &[Pose]) -> Vec<Mat4> {
        let mut out = vec![Mat4::IDENTITY; poses.len()];
        for &node in &self.order {
            let own = poses[node].matrix();
            out[node] = self.parents[node].map_or(own, |parent| out[parent] * own);
        }
        out
    }

    /// The matrix of each joint for vertices at rest.
    pub fn palette(&self, poses: &[Pose]) -> Vec<Mat4> {
        let places = self.places(poses);
        let joints = self.joints.iter();
        joints.map(|&(node, back)| places[node] * back).collect()
    }

    /// Both ends of each bone: a joint, and its nearest parent that is one.
    pub fn bones(&self, poses: &[Pose]) -> Vec<(Vec3, Vec3)> {
        let places = self.places(poses);
        let is_joint = |node: usize| self.joints.iter().any(|&(joint, _)| joint == node);
        let above = |node: usize| {
            let mut up = self.parents[node];
            while let Some(node) = up.filter(|&node| !is_joint(node)) {
                up = self.parents[node];
            }
            up
        };
        let bone = |&(node, _): &(usize, Mat4)| {
            let end = |node: usize| places[node].w_axis.truncate();
            above(node).map(|parent| (end(parent), end(node)))
        };
        self.joints.iter().filter_map(bone).collect()
    }
}

/// Position and normal of a vertex, moved as the shaders do.
pub fn moved(vertex: &Vertex, bones: &Bones, palette: &[Mat4]) -> (Vec3, Vec3) {
    let mut sum = Mat4::ZERO;
    for (&joint, &weight) in bones.joints.iter().zip(&bones.weights) {
        sum += palette[joint as usize] * weight;
    }
    let [x, y, z, nx, ny, nz, ..] = *vertex;
    let normal = Mat3::from_mat4(sum) * Vec3::new(nx, ny, nz);
    let place = sum.transform_point3(Vec3::new(x, y, z));
    (place, normal.normalize_or_zero())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Skin {
    inverse_bind_matrices: Option<usize>,
    joints: Vec<usize>,
}

#[derive(Deserialize)]
pub(super) struct Animation {
    #[serde(default)]
    name: String,
    channels: Vec<Channel>,
    samplers: Vec<Sampler>,
}

#[derive(Deserialize)]
struct Channel {
    sampler: usize,
    target: Target,
}

#[derive(Deserialize)]
struct Target {
    node: Option<usize>,
    path: String,
}

#[derive(Deserialize)]
struct Sampler {
    input: usize,
    output: usize,
    interpolation: Option<String>,
}

const BYTE: u32 = 5121;
const SHORT: u32 = 5123;

impl Reader<'_> {
    /// Unsigned numbers of one or two bytes.
    fn small(&self, accessor: &Accessor, bytes: usize) -> Result<Vec<[u32; 4]>> {
        let mut out = Vec::new();
        self.elements(accessor, bytes * 4, |element| {
            out.push(core::array::from_fn(|i| match bytes {
                1 => element[i].into(),
                _ => u16::from_le_bytes([element[i * 2], element[i * 2 + 1]]).into(),
            }));
        })?;
        Ok(out)
    }

    /// The joints of `count` vertices of a mesh with this skin.
    pub(super) fn bones(
        &self,
        attributes: &Attributes,
        skin: usize,
        count: usize,
    ) -> Result<Vec<Bones>> {
        if attributes.more_joints.is_some() {
            return Err(Error::Data("glTF vertices with over four joints"));
        }
        let (Some(joints), Some(weights)) = (attributes.joints, attributes.weights) else {
            return Err(Error::Data("glTF skin without joints"));
        };
        let most = at(&self.gltf.skins, skin)?.joints.len() as u32;
        let accessor = at(&self.gltf.accessors, joints)?;
        let joints = match (accessor.kind.as_str(), accessor.component_type) {
            ("VEC4", BYTE) => self.small(accessor, 1)?,
            ("VEC4", SHORT) => self.small(accessor, 2)?,
            _ => return Err(Error::Data("glTF joint format")),
        };
        let accessor = at(&self.gltf.accessors, weights)?;
        let part = |most: f32| move |all: [u32; 4]| all.map(|n| n as f32 / most);
        let weights: Vec<[f32; 4]> = match (accessor.kind.as_str(), accessor.component_type) {
            ("VEC4", BYTE) => {
                let all = self.small(accessor, 1)?.into_iter();
                all.map(part(255.0)).collect()
            }
            ("VEC4", SHORT) => {
                let all = self.small(accessor, 2)?.into_iter();
                all.map(part(65535.0)).collect()
            }
            _ => self.floats(weights)?,
        };
        if [joints.len(), weights.len()] != [count; 2] {
            return Err(Error::Data("glTF attribute count"));
        }
        let vertex = |(mut joints, weights): ([u32; 4], [f32; 4])| {
            let sum: f32 = weights.iter().sum();
            let good = weights.iter().all(|&w| w >= 0.0) && sum > 0.0 && sum.is_finite();
            if !good {
                return Err(Error::Data("glTF weights"));
            }
            for (joint, &weight) in joints.iter_mut().zip(&weights) {
                // Shaders read the matrices of joints without weight too.
                if weight == 0.0 {
                    *joint = 0;
                }
                if *joint >= most {
                    return Err(Error::Data("glTF joint"));
                }
            }
            Ok(Bones {
                joints,
                weights: weights.map(|w| w / sum),
            })
        };
        joints.into_iter().zip(weights).map(vertex).collect()
    }

    /// The nodes, joints and clips of a skin.
    pub(super) fn rig(&self, skin: usize) -> Result<Rig> {
        let gltf = self.gltf;
        let mut parents = vec![None; gltf.nodes.len()];
        for (parent, node) in gltf.nodes.iter().enumerate() {
            for &child in &node.children {
                let own = parents.get_mut(child).ok_or(Error::Data("glTF index"))?;
                if own.replace(parent).is_some() {
                    return Err(Error::Data("glTF node with two parents"));
                }
            }
        }
        // Nodes without a parent, then their children, and so on.
        let is_root = |&node: &usize| parents[node].is_none();
        let mut order: Vec<_> = (0..parents.len()).filter(is_root).collect();
        let mut next = 0;
        while let Some(&node) = order.get(next) {
            order.extend(&gltf.nodes[node].children);
            next += 1;
        }
        if order.len() != parents.len() {
            return Err(Error::Data("glTF nodes"));
        }

        let skin = at(&gltf.skins, skin)?;
        let backs = match skin.inverse_bind_matrices {
            Some(index) => self.floats::<16>(index)?,
            None => vec![Mat4::IDENTITY.to_cols_array(); skin.joints.len()],
        };
        if skin.joints.is_empty() || backs.len() < skin.joints.len() {
            return Err(Error::Data("glTF skin"));
        }
        let joint = |(&node, back): (&usize, &[f32; 16])| {
            at(&gltf.nodes, node)?;
            match back.iter().all(|v| v.is_finite()) {
                true => Ok((node, Mat4::from_cols_array(back))),
                false => Err(Error::Data("glTF skin")),
            }
        };
        let joints = skin.joints.iter().zip(&backs).map(joint);
        let pose = |node: &super::Node| {
            let (scale, turn, place) = node.matrix().to_scale_rotation_translation();
            match node.matrix {
                Some(_) => Pose { scale, turn, place },
                // Exactly what the file says.
                None => Pose {
                    scale: node.scale.map_or(Vec3::ONE, Vec3::from),
                    turn: node.rotation.map_or(Quat::IDENTITY, Quat::from_array),
                    place: node.translation.map_or(Vec3::ZERO, Vec3::from),
                },
            }
        };
        Ok(Rig {
            rest: gltf.nodes.iter().map(pose).collect(),
            joints: joints.collect::<Result<_>>()?,
            clips: (gltf.animations.iter().map(|clip| self.clip(clip))).collect::<Result<_>>()?,
            parents,
            order,
        })
    }

    fn clip(&self, animation: &Animation) -> Result<Clip> {
        let mut clip = Clip {
            name: animation.name.clone(),
            length: 0.0,
            tracks: Vec::new(),
        };
        for channel in &animation.channels {
            // An extension may say what moves instead of a node.
            let Some(node) = channel.target.node else {
                continue;
            };
            at(&self.gltf.nodes, node)?;
            let sampler = at(&animation.samplers, channel.sampler)?;
            let jumps = match sampler.interpolation.as_deref() {
                None | Some("LINEAR") => false,
                Some("STEP") => true,
                _ => return Err(Error::Data("glTF animation curve")),
            };
            let path = match channel.target.path.as_str() {
                "scale" => Path::Scale,
                "rotation" => Path::Turn,
                "translation" => Path::Place,
                _ => return Err(Error::Data("glTF animation target")),
            };
            let times: Vec<_> = self.floats::<1>(sampler.input)?;
            let times = times.into_iter().flatten().collect::<Vec<_>>();
            let grow = times.windows(2).all(|pair| pair[0] < pair[1]);
            let (Some(&first), Some(&last)) = (times.first(), times.last()) else {
                return Err(Error::Data("glTF animation times"));
            };
            if !grow || first < 0.0 || !last.is_finite() || !first.is_finite() {
                return Err(Error::Data("glTF animation times"));
            }
            let mut values: Vec<_> = match path {
                Path::Turn => {
                    let all = self.floats::<4>(sampler.output)?.into_iter();
                    all.map(|v| Vec4::from(v).normalize_or_zero()).collect()
                }
                _ => {
                    let all = self.floats::<3>(sampler.output)?.into_iter();
                    all.map(|v| Vec3::from(v).extend(0.0)).collect()
                }
            };
            let empty = path == Path::Turn && values.contains(&Vec4::ZERO);
            if values.len() != times.len() || empty || !values.iter().all(|v| v.is_finite()) {
                return Err(Error::Data("glTF animation values"));
            }
            values.shrink_to_fit();
            clip.length = clip.length.max(last);
            clip.tracks.push(Track {
                node,
                path,
                jumps,
                times,
                values,
            });
        }
        Ok(clip)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Model;
    use super::*;
    use crate::tests::Desk;

    /// Two bones one above the other, under a node that doubles, turns and moves
    /// them. The skinned mesh has a place too, which must not count.
    const ARM: &str = include_str!("../../fixtures/arm.gltf");

    fn read(text: &str) -> Result<Model> {
        Model::read(&Desk::with(text), "models/arm.gltf")
    }

    /// Where the vertices are, before the node above the bones.
    fn seen(model: &Model, poses: &[Pose]) -> Vec<[f32; 3]> {
        let rig = model.rig.as_ref().unwrap();
        let palette = rig.palette(poses);
        let vertices = model.vertices.iter().zip(&model.bones);
        vertices
            .map(|(vertex, bones)| {
                let place = moved(vertex, bones, &palette).0 - Vec3::new(1.0, 2.0, 3.0);
                [place.y / 2.0, -place.x / 2.0, place.z / 2.0]
            })
            .collect()
    }

    fn near(found: &[[f32; 3]], expected: &[[f32; 3]]) {
        assert_eq!(found.len(), expected.len());
        for (a, b) in found.iter().zip(expected) {
            let away = Vec3::from(*a).distance(Vec3::from(*b));
            assert!(away < 1e-5, "{found:?} instead of {expected:?}");
        }
    }

    #[test]
    fn two_bones_move_their_vertices() {
        let model = read(ARM).unwrap();
        let rig = model.rig.as_ref().unwrap();
        let rest = [[0.0; 3], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
        near(&seen(&model, &rig.rest()), &rest);
        near(&seen(&model, &rig.pose(0, 0.0)), &rest);
        // Both bones turn by a right angle, and the second one adds to the first.
        let bent = [[0.0; 3], [-1.0, 0.0, 0.0], [-1.0, -1.0, 0.0]];
        near(&seen(&model, &rig.pose(0, 1.0)), &bent);
        // Clips stop at their ends.
        near(&seen(&model, &rig.pose(0, 9.0)), &bent);
        near(&seen(&model, &rig.pose(0, -1.0)), &rest);
        // Half of the time is half of the angle.
        let h = core::f32::consts::FRAC_1_SQRT_2;
        let half = [[0.0; 3], [-h, h, 0.0], [-h - 1.0, h, 0.0]];
        near(&seen(&model, &rig.pose(0, 0.5)), &half);
        let bones = rig.bones(&rig.rest());
        let ends = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(-1.0, 2.0, 3.0));
        assert_eq!(bones.len(), 1);
        assert!(bones[0].0.distance(ends.0) + bones[0].1.distance(ends.1) < 1e-5);
    }

    #[test]
    fn values_change_as_the_file_says() {
        let model = read(ARM).unwrap();
        let rig = model.rig.as_ref().unwrap();
        assert_eq!(rig.clips[1].name, "reach");
        let [_, lower, upper, _] = rig.pose(1, 0.75)[..] else {
            panic!("four nodes");
        };
        // In a line, and in jumps.
        assert_eq!(upper.place, Vec3::new(0.0, 2.5, 0.0));
        assert_eq!(upper.scale, Vec3::ONE);
        assert_eq!(rig.pose(1, 1.0)[2].scale, Vec3::new(1.0, 1.0, 3.0));
        // The file has the long way around to the same angle.
        let expected = Quat::from_rotation_z(67.5_f32.to_radians());
        assert!(lower.turn.angle_between(expected) < 1e-3);
        let between = rig.rest()[1].mix(&rig.pose(1, 1.0)[1], 0.5);
        let expected = Quat::from_rotation_z(45_f32.to_radians());
        assert!(between.turn.angle_between(expected) < 1e-3);
    }

    #[test]
    fn weights_are_made_whole() {
        let model = read(ARM).unwrap();
        let bones = |joints, weights| Bones { joints, weights };
        let expected = [
            bones([0; 4], [1.0, 0.0, 0.0, 0.0]),
            bones([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0]),
            // It was three, and a joint that does not exist had no weight.
            bones([1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]),
        ];
        assert_eq!(model.bones, expected);
        assert_eq!(expected[1].words()[..2], [1 << 16, 0]);
        // Models without a skin do not have them.
        let plain = Model::read(&Desk::with(super::super::tests::SMALL), "a.gltf").unwrap();
        assert!(plain.rig.is_none() && plain.bones.is_empty());
    }

    /// A broken or unknown skeleton must be refused and say why.
    #[test]
    fn broken_skeletons_are_refused() {
        let floats = "\"componentType\": 5126, \"count\": 3, \"type\": \"VEC4\"";
        for (from, to, why) in [
            ("\"LINEAR\"", "\"CUBICSPLINE\"", "glTF animation curve"),
            ("\"scale\"}", "\"weights\"}", "glTF animation target"),
            (
                "\"byteOffset\": 4, \"componentType\"",
                "\"byteOffset\": 344, \"componentType\"",
                "glTF buffer is too short",
            ),
            (
                floats,
                "\"componentType\": 5122, \"count\": 3, \"type\": \"VEC4\"",
                "glTF attribute format",
            ),
            ("\"input\": 4", "\"input\": 9", "glTF animation times"),
            ("\"output\": 6", "\"output\": 5", "glTF attribute format"),
            ("\"output\": 5", "\"output\": 0", "glTF attribute format"),
            ("\"joints\": [1, 2]", "\"joints\": [1]", "glTF joint"),
            ("\"joints\": [1, 2]", "\"joints\": []", "glTF joint"),
            ("\"joints\": [1, 2]", "\"joints\": [1, 9]", "glTF index"),
            ("\"joints\": [1, 2]", "\"joints\": [1, 2, 3]", "glTF skin"),
            ("\"skin\": 0", "\"skin\": 3", "glTF index"),
            ("\"JOINTS_0\"", "\"JOINTS_9\"", "glTF skin without joints"),
            (
                "\"JOINTS_0\"",
                "\"JOINTS_1\": 1, \"JOINTS_0\"",
                "glTF vertices with over four joints",
            ),
            ("\"JOINTS_0\": 1", "\"JOINTS_0\": 0", "glTF joint format"),
            (
                "\"byteStride\": 24",
                "\"byteStride\": 3",
                "glTF buffer stride",
            ),
            (
                "\"byteStride\": 24",
                "\"byteStride\": 26",
                "glTF buffer stride",
            ),
            ("\"node\": 2", "\"node\": 8", "glTF index"),
            (
                "\"children\": [1]",
                "\"children\": [1, 2]",
                "glTF node with two parents",
            ),
            ("\"children\": [2]", "\"children\": [2, 1]", "glTF nodes"),
            (
                "\"name\": \"upper\"",
                "\"name\": \"upper\", \"children\": [2]",
                "glTF nodes",
            ),
            (
                "5121, \"count\": 3",
                "5121, \"sparse\": {}, \"count\": 3",
                "sparse glTF accessor",
            ),
        ] {
            assert!(ARM.contains(from), "{from}");
            match read(&ARM.replacen(from, to, 1)) {
                Err(Error::Data(found)) => assert_eq!(found, why, "{from} {to}"),
                _ => panic!("{from} {to}"),
            }
        }
    }

    /// Weights and joints that no replaced word can give.
    #[test]
    fn broken_numbers_are_refused() {
        let start = ARM.find("base64,").unwrap() + 7;
        let end = start + ARM[start..].find('"').unwrap();
        let bytes = super::super::base64(&ARM[start..end]).unwrap();
        let with = |at: usize, value: &[u8]| {
            let mut bytes = bytes.clone();
            bytes[at..at + value.len()].copy_from_slice(value);
            let mut text = String::from(&ARM[..start]);
            const LETTERS: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            for group in bytes.chunks(3) {
                let mut word = [0; 4];
                word[1..=group.len()].copy_from_slice(group);
                let word = u32::from_be_bytes(word);
                let letters = [18, 12, 6, 0].map(|n| LETTERS[(word >> n) as usize & 63]);
                for (i, letter) in letters.into_iter().enumerate() {
                    text.push(if i <= group.len() { letter } else { b'=' }.into());
                }
            }
            text.push_str(&ARM[end..]);
            read(&text)
        };
        assert!(with(48, &[0]).is_ok());
        for (at, value, why) in [
            (48, vec![7], "glTF joint"),
            (52, (-1_f32).to_le_bytes().into(), "glTF weights"),
            (52, 0_f32.to_le_bytes().into(), "glTF weights"),
            (52, f32::NAN.to_le_bytes().into(), "glTF weights"),
            (52, f32::INFINITY.to_le_bytes().into(), "glTF weights"),
            (144, f32::NAN.to_le_bytes().into(), "glTF skin"),
            (272, 2_f32.to_le_bytes().into(), "glTF animation times"),
            (
                276,
                f32::INFINITY.to_le_bytes().into(),
                "glTF animation times",
            ),
            (280, vec![0; 16], "glTF animation values"),
            (312, f32::NAN.to_le_bytes().into(), "glTF animation values"),
        ] {
            match with(at, &value) {
                Err(Error::Data(found)) => assert_eq!(found, why, "{at}"),
                _ => panic!("{at}: {why}"),
            }
        }
    }
}
