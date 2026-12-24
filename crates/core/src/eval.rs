//! The project as the renderers and exporters see it: faces placed in the model.

use std::collections::{BTreeMap, HashMap};

use crate::mesh_ops::{add, dot, normal, rotate, sub, unit};
use crate::{Bone, BonePose, Face, Part, Project, Transform};

/// How bones are turned and moved away from rest, by name. Bones left out are at rest.
pub type Pose = BTreeMap<String, BonePose>;

/// One face of a part in model space.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface<'a> {
    pub part: &'a str,
    pub face: u32,
    /// sRGB, from the part's material.
    pub color: [f32; 3],
    /// Unit length, out of the front side.
    pub normal: [f32; 3],
    /// The unit normal to shade each corner with, in the order of `points`.
    pub normals: Vec<[f32; 3]>,
    /// Corners, counter-clockwise seen from the front.
    pub points: Vec<[f32; 3]>,
    /// The index in the part of the vertex at each corner, in the order of `points`.
    pub vertices: Vec<usize>,
    /// Indices into `points`, covering the face.
    pub triangles: Vec<[usize; 3]>,
}

impl Part {
    /// The unit normal and the middle of one of its faces, in the part's own axes,
    /// which are the ones mesh commands work in.
    pub fn face_geometry(&self, face: &Face) -> ([f32; 3], [f32; 3]) {
        let points: Vec<_> = face.vertices.iter().map(|&v| self.vertices[v]).collect();
        let middle =
            std::array::from_fn(|a| points.iter().map(|p| p[a]).sum::<f32>() / points.len() as f32);
        (unit(normal(&points)), middle)
    }
}

impl Project {
    /// Every face of every part, at rest. The project must be valid.
    pub fn surfaces(&self) -> Vec<Surface<'_>> {
        self.posed_surfaces(&Pose::new())
    }

    /// Where the joint of each bone is in a pose, in the order of the skeleton.
    pub fn posed_heads(&self, pose: &Pose) -> Vec<[f32; 3]> {
        let bones = self.skeleton.iter();
        bones.map(|bone| self.frame(bone, pose).head).collect()
    }

    /// For each bone, in the order of the skeleton, the matrix that carries what is
    /// bound to it from rest into the pose. Column-major, 4 by 4.
    pub fn posed_matrices(&self, pose: &Pose) -> Vec<[f32; 16]> {
        let bones = self.skeleton.iter();
        bones.map(|bone| self.frame(bone, pose).matrix()).collect()
    }

    /// Every face of every part, each moved by the bone it is bound to, or bent by the
    /// bones its vertices are weighted to.
    pub fn posed_surfaces(&self, pose: &Pose) -> Vec<Surface<'_>> {
        let frames: HashMap<&str, Frame> = self
            .skeleton
            .iter()
            .map(|bone| (bone.name.as_str(), self.frame(bone, pose)))
            .collect();
        let mut surfaces = Vec::new();
        for part in &self.parts {
            let color = self
                .materials
                .iter()
                .find(|m| m.name == part.material)
                .expect("a valid project has every material it names")
                .color;
            let frame = part
                .bone
                .as_ref()
                .map_or(Frame::ORIGIN, |bone| frames[bone.as_str()]);
            let resting: Vec<_> = part
                .vertices
                .iter()
                .map(|&v| place(&part.transform, v))
                .collect();
            let vertices: Vec<_> = resting
                .iter()
                .enumerate()
                .map(|(i, &p)| match part.weights.get(i) {
                    None => frame.carry(p),
                    // Linear blend skinning, as the game engines do it.
                    Some(weights) => weights.iter().fold([0.0; 3], |sum, (bone, weight)| {
                        add(sum, frames[bone.as_str()].carry(p).map(|c| c * weight))
                    }),
                })
                .collect();
            let mirrored = part.transform.scale.iter().product::<f32>() < 0.0;
            let faces: Vec<Vec<usize>> = part
                .faces
                .iter()
                .map(|face| {
                    let mut corners = face.vertices.clone();
                    if mirrored {
                        corners.reverse();
                    }
                    corners
                })
                .collect();
            let first = surfaces.len();
            for (face, corners) in part.faces.iter().zip(&faces) {
                let points: Vec<_> = corners.iter().map(|&v| vertices[v]).collect();
                // A bent face is covered the way it is at rest, as an exported one is.
                let rest: Vec<_> = corners.iter().map(|&v| resting[v]).collect();
                let triangles = triangulate(&rest, unit(normal(&rest)));
                let normal = unit(normal(&points));
                surfaces.push(Surface {
                    part: &part.name,
                    face: face.id,
                    color,
                    normal,
                    normals: vec![normal; points.len()],
                    triangles,
                    points,
                    vertices: corners.clone(),
                });
            }
            if let Some(sharp) = part.smooth {
                smooth(&mut surfaces[first..], &faces, sharp);
            }
        }
        surfaces
    }

    fn frame(&self, bone: &Bone, pose: &Pose) -> Frame {
        let parent = bone.parent.as_ref().map_or(Frame::ORIGIN, |name| {
            let parent = self.skeleton.iter().find(|b| &b.name == name);
            let parent = parent.expect("a valid project has every bone it names");
            self.frame(parent, pose)
        });
        let local = pose.get(&bone.name);
        let rotation = local.map_or([0.0; 3], |p| p.rotation);
        let translation = local.map_or([0.0; 3], |p| p.translation);
        Frame {
            rest: bone.head,
            head: parent.carry(std::array::from_fn(|a| bone.head[a] + translation[a])),
            axes: Frame::ORIGIN
                .axes
                .map(|axis| parent.turn(rotate(axis, rotation))),
        }
    }
}

/// What a bone does to the things that hang on it.
#[derive(Clone, Copy)]
struct Frame {
    /// The joint at rest and in the pose.
    rest: [f32; 3],
    head: [f32; 3],
    /// Where the model's X, Y and Z axes point now.
    axes: [[f32; 3]; 3],
}

impl Frame {
    /// Changes nothing; what a root bone hangs on.
    const ORIGIN: Self = Self {
        rest: [0.0; 3],
        head: [0.0; 3],
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    fn matrix(&self) -> [f32; 16] {
        let [x, y, z] = self.axes;
        let [a, b, c] = self.carry([0.0; 3]);
        [
            x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, a, b, c, 1.0,
        ]
    }

    fn turn(&self, v: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|a| (0..3).map(|i| self.axes[i][a] * v[i]).sum())
    }

    /// Takes a point in model space at rest to where it is in the pose.
    fn carry(&self, p: [f32; 3]) -> [f32; 3] {
        let turned = self.turn(std::array::from_fn(|a| p[a] - self.rest[a]));
        std::array::from_fn(|a| self.head[a] + turned[a])
    }
}

pub(crate) fn place(t: &Transform, v: [f32; 3]) -> [f32; 3] {
    let turned = rotate(std::array::from_fn(|a| v[a] * t.scale[a]), t.rotation);
    std::array::from_fn(|a| turned[a] + t.position[a])
}

/// Gives each corner the mean normal of the faces that share its vertex and are reached
/// from its face across edges no sharper than `sharp` degrees, each weighed by its angle
/// there, so that how a surface is cut into faces does not tilt it.
fn smooth(surfaces: &mut [Surface], faces: &[Vec<usize>], sharp: f32) {
    // Some slack, so that faces meeting at exactly the angle all count as soft.
    let least = sharp.to_radians().cos() - 1e-4;
    let mut at: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (face, corners) in faces.iter().enumerate() {
        for (corner, &vertex) in corners.iter().enumerate() {
            at.entry(vertex).or_default().push((face, corner));
        }
    }
    let neighbours = |(face, corner): (usize, usize)| {
        let v = &faces[face];
        [
            v[(corner + v.len() - 1) % v.len()],
            v[(corner + 1) % v.len()],
        ]
    };
    for around in at.values() {
        for &start in around {
            let mut group = vec![start];
            let mut checked = 0;
            while checked < group.len() {
                let here = group[checked];
                for side in neighbours(here) {
                    let across: Vec<_> = around
                        .iter()
                        .filter(|&&other| other != here && neighbours(other).contains(&side))
                        .collect();
                    // An edge of three faces or more is not part of one surface.
                    if let [&other] = across[..]
                        && !group.contains(&other)
                        && dot(surfaces[here.0].normal, surfaces[other.0].normal) >= least
                    {
                        group.push(other);
                    }
                }
                checked += 1;
            }
            let sum = group.iter().fold([0.0; 3], |sum, &(face, corner)| {
                let points = &surfaces[face].points;
                let n = points.len();
                let [a, b] = [(corner + n - 1) % n, (corner + 1) % n]
                    .map(|i| unit(sub(points[i], points[corner])));
                let weight = dot(a, b).clamp(-1.0, 1.0).acos();
                add(sum, surfaces[face].normal.map(|c| c * weight))
            });
            if dot(sum, sum) > 0.0 {
                surfaces[start.0].normals[start.1] = unit(sum);
            }
        }
    }
}

/// Ear clipping, so that concave faces are covered correctly.
fn triangulate(points: &[[f32; 3]], normal: [f32; 3]) -> Vec<[usize; 3]> {
    // Work in the plane of the two axes the face is most square to.
    let axis = (0..3)
        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
        .expect("three axes");
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let side = |from: usize, to: usize, p: usize| {
        let (from, to, p) = (points[from], points[to], points[p]);
        ((to[a] - from[a]) * (p[b] - from[b]) - (to[b] - from[b]) * (p[a] - from[a]))
            * normal[axis].signum()
    };

    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut triangles = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let corner = |i: usize| [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
        // A degenerate polygon may have no ear; clipping anyway keeps this finite.
        let ear = (0..n)
            .find(|&i| {
                let [p, q, r] = corner(i);
                side(p, q, r) > 0.0
                    && !left.iter().any(|&v| {
                        ![p, q, r].contains(&v)
                            && side(p, q, v) >= 0.0
                            && side(q, r, v) >= 0.0
                            && side(r, p, v) >= 0.0
                    })
            })
            .unwrap_or(0);
        triangles.push(corner(ear));
        left.remove(ear);
    }
    if let [p, q, r] = left[..] {
        triangles.push([p, q, r]);
    }
    triangles
}
