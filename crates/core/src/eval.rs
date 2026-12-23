//! The project as the renderers and exporters see it: faces placed in the model.

use crate::mesh_ops::{normal, rotate, unit};
use crate::{Face, Part, Project, Transform};

/// One face of a part in model space.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface<'a> {
    pub part: &'a str,
    pub face: u32,
    /// sRGB, from the part's material.
    pub color: [f32; 3],
    /// Unit length, out of the front side.
    pub normal: [f32; 3],
    /// Corners, counter-clockwise seen from the front.
    pub points: Vec<[f32; 3]>,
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
    /// Every face of every part. The project must be valid.
    pub fn surfaces(&self) -> Vec<Surface<'_>> {
        let mut surfaces = Vec::new();
        for part in &self.parts {
            let color = self
                .materials
                .iter()
                .find(|m| m.name == part.material)
                .expect("a valid project has every material it names")
                .color;
            let vertices: Vec<_> = part
                .vertices
                .iter()
                .map(|&v| place(&part.transform, v))
                .collect();
            let mirrored = part.transform.scale.iter().product::<f32>() < 0.0;
            for face in &part.faces {
                let mut points: Vec<_> = face.vertices.iter().map(|&v| vertices[v]).collect();
                if mirrored {
                    points.reverse();
                }
                let normal = unit(normal(&points));
                surfaces.push(Surface {
                    part: &part.name,
                    face: face.id,
                    color,
                    normal,
                    triangles: triangulate(&points, normal),
                    points,
                });
            }
        }
        surfaces
    }
}

fn place(t: &Transform, v: [f32; 3]) -> [f32; 3] {
    let turned = rotate(std::array::from_fn(|a| v[a] * t.scale[a]), t.rotation);
    std::array::from_fn(|a| turned[a] + t.position[a])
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
