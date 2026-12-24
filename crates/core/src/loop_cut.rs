//! Splitting a ring of four-sided faces.

use std::collections::{HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::mesh_ops::{edges, is_convex, points, push_piece, sub, unit};
use crate::subdivide::MAX_FACES;
use crate::{Error, Part, skin};

/// The edge a loop cut starts from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "edge must be two vertex indices such as [0, 1], or a place such as {\"axis\": \"y\", \"position\": 0.2}"
)]
pub enum CutEdge {
    /// The two ends, as indices into the part's vertices.
    Vertices([usize; 2]),
    /// The edge that runs along `axis` and passes `position` on it, in the part's own axes.
    Across { axis: Axis, position: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A face of the ring, seen from the edge the ring enters it by.
struct Step {
    face: usize,
    /// The ends of the entry edge and of the exit edge; both first ends are on one side.
    entry: (usize, usize),
    exit: (usize, usize),
    /// Whether the face goes round from the first end of `entry` to its second.
    forward: bool,
}

pub(crate) fn loop_cut(part: &mut Part, edge: &CutEdge, cuts: usize) -> Result<(), Error> {
    if cuts == 0 {
        return Err(Error::new("cuts must be at least 1"));
    }
    let start = match *edge {
        CutEdge::Vertices([a, b]) => (a, b),
        CutEdge::Across { axis, position } => find_edge(part, axis as usize, position)?,
    };
    let ring = ring(part, start)?;

    let added = ring.len().saturating_mul(cuts);
    if added.saturating_add(part.faces.len()) > MAX_FACES {
        return Err(Error::new(format!(
            "{cuts} cuts would give part '{}' more than {MAX_FACES} faces; use fewer cuts",
            part.name
        )));
    }

    // The new vertices of each cut edge, from its lower end to its higher.
    let mut split: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for step in &ring {
        for (a, b) in [step.entry, step.exit] {
            split.entry(key(a, b)).or_insert_with(|| {
                let (low, high) = key(a, b);
                let (from, to) = (part.vertices[low], part.vertices[high]);
                (1..=cuts)
                    .map(|i| {
                        let t = i as f32 / (cuts + 1) as f32;
                        let mixed = skin::mix(part, &[(low, 1.0 - t), (high, t)]);
                        part.weights.extend(mixed);
                        part.vertices
                            .push(std::array::from_fn(|a| from[a] + (to[a] - from[a]) * t));
                        part.vertices.len() - 1
                    })
                    .collect()
            });
        }
    }
    let line = |(a, b): (usize, usize)| {
        let mut line = split[&key(a, b)].clone();
        if a > b {
            line.reverse();
        }
        line.insert(0, a);
        line.push(b);
        line
    };

    // Where the ring ends, the face beyond takes the new vertices into its border,
    // or there would be a gap.
    let cut: HashSet<usize> = ring.iter().map(|step| step.face).collect();
    for (f, face) in part.faces.iter_mut().enumerate() {
        if cut.contains(&f) {
            continue;
        }
        let mut border = Vec::new();
        for (a, b) in edges(face) {
            border.push(a);
            if split.contains_key(&key(a, b)) {
                border.extend(&line((a, b))[1..=cuts]);
            }
        }
        face.vertices = border;
    }

    for step in &ring {
        let (near, far) = (line(step.entry), line(step.exit));
        for i in 0..=cuts {
            let mut quad = vec![near[i], near[i + 1], far[i + 1], far[i]];
            if !step.forward {
                quad.reverse();
            }
            if i == 0 {
                part.faces[step.face].vertices = quad;
            } else {
                push_piece(part, step.face, quad);
            }
        }
    }
    Ok(())
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Of the edges of four-sided faces that pass `position`, the one most along the axis.
fn find_edge(part: &Part, axis: usize, position: f32) -> Result<(usize, usize), Error> {
    let mut best = None;
    let mut most = 0.0;
    for face in part.faces.iter().filter(|f| f.vertices.len() == 4) {
        for (a, b) in edges(face) {
            let (from, to) = (part.vertices[a], part.vertices[b]);
            let passes = from[axis].min(to[axis]) < position && position < from[axis].max(to[axis]);
            let along = unit(sub(to, from))[axis].abs();
            if passes && along > most + 1e-4 {
                (best, most) = (Some((a, b)), along);
            }
        }
    }
    best.ok_or_else(|| {
        Error::new(format!(
            "no edge of a four-sided face of part '{}' passes {position} on that axis; \
             the position is in the part's own axes and must be between the ends of an edge",
            part.name
        ))
    })
}

/// The four-sided faces reached from the edge by crossing to the opposite side, both ways.
fn ring(part: &Part, start: (usize, usize)) -> Result<Vec<Step>, Error> {
    let mut beside: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
    for (f, face) in part.faces.iter().enumerate() {
        for (a, b) in edges(face) {
            beside.entry(key(a, b)).or_default().push((f, a < b));
        }
    }
    let Some(sides) = beside.get(&key(start.0, start.1)) else {
        return Err(Error::new(format!(
            "part '{}' has no edge between vertices {} and {}; inspect the part to see its faces",
            part.name, start.0, start.1
        )));
    };

    let mut ring: Vec<Step> = Vec::new();
    let mut visited = HashSet::new();
    for &(first, _) in sides {
        let (mut face, mut entry) = (first, start);
        // A ring that closes on itself has already come in through the other side.
        if ring.iter().any(|s| s.face == face) {
            continue;
        }
        while part.faces[face].vertices.len() == 4 {
            if !visited.insert(face) {
                return Err(Error::new(
                    "the loop crosses itself; start from another edge",
                ));
            }
            let corners = &part.faces[face].vertices;
            if !is_convex(&points(part, corners)) {
                return Err(Error::new(format!(
                    "face {} is concave and cannot be cut",
                    part.faces[face].id
                )));
            }
            let i = edges(&part.faces[face])
                .position(|(a, b)| key(a, b) == key(entry.0, entry.1))
                .expect("the face is beside this edge");
            let at = |offset: usize| corners[(i + offset) % 4];
            let forward = at(0) == entry.0;
            let exit = if forward {
                (at(3), at(2))
            } else {
                (at(2), at(3))
            };
            ring.push(Step {
                face,
                entry,
                exit,
                forward,
            });

            let across = &beside[&key(exit.0, exit.1)];
            if across.len() > 2 || matches!(across[..], [a, b] if a.1 == b.1) {
                return Err(Error::new(format!(
                    "part '{}' cannot be cut there: an edge has more than two faces, \
                     or two faces that turn opposite ways",
                    part.name
                )));
            }
            match across.iter().find(|&&(other, _)| other != face) {
                Some(&(other, _)) if exit != start && exit != (start.1, start.0) => {
                    (face, entry) = (other, exit);
                }
                _ => break,
            }
        }
    }
    if sides.len() > 2 {
        return Err(Error::new(
            "that edge has more than two faces and cannot be cut",
        ));
    }
    if ring.is_empty() {
        return Err(Error::new(
            "there is no four-sided face beside that edge, so there is nothing to cut",
        ));
    }
    Ok(ring)
}
