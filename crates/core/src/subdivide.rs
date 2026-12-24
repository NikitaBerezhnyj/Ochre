//! Splitting every face of a part into quads, rounding it off by Catmull-Clark's rules.

use std::collections::HashMap;

use crate::mesh_ops::{add, drop_unused_vertices, edges, is_convex, mean, points, push_piece};
use crate::{Error, Part, skin};

type Vector = [f32; 3];

/// More is no longer a low-poly part, and each further step would have four times as many.
pub(crate) const MAX_FACES: usize = 10_000;

struct Edge {
    ends: (usize, usize),
    /// The faces on either side, with whether each walks it from the lower end.
    faces: Vec<(usize, bool)>,
}

pub(crate) fn subdivide(part: &mut Part, flat: bool) -> Result<(), Error> {
    let count: usize = part.faces.iter().map(|f| f.vertices.len()).sum();
    if count > MAX_FACES {
        return Err(Error::new(format!(
            "subdividing part '{}' would give it {count} faces, and {MAX_FACES} is the most; \
             start from a shape with fewer segments, or subdivide fewer times",
            part.name
        )));
    }
    drop_unused_vertices(part);

    let mut list: Vec<Edge> = Vec::new();
    let mut found = HashMap::new();
    // For each face, the edge that leaves each of its corners.
    let mut sides: Vec<Vec<usize>> = Vec::new();
    for (f, face) in part.faces.iter().enumerate() {
        let of_face = edges(face).map(|(a, b)| {
            let ends = (a.min(b), a.max(b));
            let index = *found.entry(ends).or_insert_with(|| {
                list.push(Edge {
                    ends,
                    faces: Vec::new(),
                });
                list.len() - 1
            });
            list[index].faces.push((f, a < b));
            index
        });
        sides.push(of_face.collect());
    }
    if list
        .iter()
        .any(|e| e.faces.len() > 2 || matches!(e.faces[..], [a, b] if a.1 == b.1))
    {
        return Err(Error::new(format!(
            "part '{}' cannot be subdivided: some edge has more than two faces, \
             or two faces that turn opposite ways",
            part.name
        )));
    }

    let centres: Vec<Vector> = part
        .faces
        .iter()
        .map(|f| mean(&points(part, &f.vertices)))
        .collect();
    let middles: Vec<Vector> = list
        .iter()
        .map(|e| mean(&points(part, &[e.ends.0, e.ends.1])))
        .collect();

    let mut vertices = if flat {
        part.vertices.clone()
    } else {
        rounded_corners(part, &list, &middles, &centres)
    };
    let first_edge = vertices.len();
    vertices.extend(
        list.iter()
            .zip(&middles)
            .map(|(edge, &middle)| match edge.faces[..] {
                [(a, _), (b, _)] if !flat => {
                    let ends = [edge.ends.0, edge.ends.1].map(|v| part.vertices[v]);
                    mean(&[ends[0], ends[1], centres[a], centres[b]])
                }
                _ => middle,
            }),
    );
    let first_centre = vertices.len();
    vertices.extend(&centres);

    // Splitting about the middle of a concave face could lay the new faces over each other.
    if flat
        && let Some(face) = part
            .faces
            .iter()
            .find(|f| !is_convex(&points(part, &f.vertices)))
    {
        return Err(Error::new(format!(
            "face {} is concave and cannot be split",
            face.id
        )));
    }

    // Old vertices keep their weights; the new ones share those of their neighbours.
    let edge_weights = list
        .iter()
        .filter_map(|e| skin::average(part, &[e.ends.0, e.ends.1]));
    let face_weights = part
        .faces
        .iter()
        .filter_map(|f| skin::average(part, &f.vertices));
    let added: Vec<_> = edge_weights.chain(face_weights).collect();
    part.weights.extend(added);
    part.vertices = vertices;
    for (f, side) in sides.iter().enumerate() {
        let corners = std::mem::take(&mut part.faces[f].vertices);
        let n = corners.len();
        for i in 0..n {
            let quad = vec![
                corners[i],
                first_edge + side[i],
                first_centre + f,
                first_edge + side[(i + n - 1) % n],
            ];
            if i == 0 {
                part.faces[f].vertices = quad;
            } else {
                push_piece(part, f, quad);
            }
        }
    }
    Ok(())
}

/// Where the old vertices go when the part is rounded off.
fn rounded_corners(
    part: &Part,
    list: &[Edge],
    middles: &[Vector],
    centres: &[Vector],
) -> Vec<Vector> {
    let count = part.vertices.len();
    let mut faces = vec![Vec::new(); count];
    for (face, &centre) in part.faces.iter().zip(centres) {
        for &v in &face.vertices {
            faces[v].push(centre);
        }
    }
    let mut around = vec![Vec::new(); count];
    // The other ends of the open edges at each vertex.
    let mut border = vec![Vec::new(); count];
    for (edge, &middle) in list.iter().zip(middles) {
        for (v, other) in [edge.ends, (edge.ends.1, edge.ends.0)] {
            around[v].push(middle);
            if edge.faces.len() == 1 {
                border[v].push(part.vertices[other]);
            }
        }
    }
    (0..count)
        .map(|v| {
            let old = part.vertices[v];
            match border[v][..] {
                [] => {
                    let n = around[v].len() as f32;
                    let (f, r) = (mean(&faces[v]), mean(&around[v]));
                    std::array::from_fn(|a| (f[a] + 2.0 * r[a] + (n - 3.0) * old[a]) / n)
                }
                // Along a hole or a rim only the rim counts, so that it stays a curve.
                [a, b] if faces[v].len() > 1 => {
                    add(add(a, b), old.map(|c| c * 6.0)).map(|c| c / 8.0)
                }
                _ => old,
            }
        })
        .collect()
}
