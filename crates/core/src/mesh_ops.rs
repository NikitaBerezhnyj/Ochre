//! Edits to the mesh of one part, all in the part's own axes and units.

use std::collections::{HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Error, Face, Part, paint, skin};

type Vector = [f32; 3];

/// How far apart two nearly equal alignments can be and still count as a tie.
const TIE: f32 = 1e-4;

/// Face ids, or a direction that picks every face looking that way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "faces must be a list of face ids such as [0, 1], or one direction as a plain string without brackets: \"+x\", \"-x\", \"+y\", \"-y\", \"+z\" or \"-z\""
)]
pub enum Faces {
    Ids(Vec<u32>),
    Direction(Direction),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Direction {
    #[serde(rename = "+x")]
    PlusX,
    #[serde(rename = "-x")]
    MinusX,
    #[serde(rename = "+y")]
    PlusY,
    #[serde(rename = "-y")]
    MinusY,
    #[serde(rename = "+z")]
    PlusZ,
    #[serde(rename = "-z")]
    MinusZ,
}

pub(crate) fn face_ids(part: &Part, faces: &Faces) -> Result<Vec<u32>, Error> {
    let selected = select(part, faces)?;
    Ok(selected.into_iter().map(|i| part.faces[i].id).collect())
}

/// Indices into `part.faces`, in that order.
fn select(part: &Part, faces: &Faces) -> Result<Vec<usize>, Error> {
    let selected: Vec<usize> = match faces {
        Faces::Ids(ids) => {
            if let Some(id) = ids
                .iter()
                .find(|&&id| part.faces.iter().all(|f| f.id != id))
            {
                return Err(Error::new(format!(
                    "part '{}' has no face {id}; inspect the part to see its face ids",
                    part.name
                )));
            }
            let ids: HashSet<_> = ids.iter().collect();
            (0..part.faces.len())
                .filter(|&i| ids.contains(&part.faces[i].id))
                .collect()
        }
        &Faces::Direction(direction) => {
            let (axis, sign) = match direction {
                Direction::PlusX => (0, 1.0),
                Direction::MinusX => (0, -1.0),
                Direction::PlusY => (1, 1.0),
                Direction::MinusY => (1, -1.0),
                Direction::PlusZ => (2, 1.0),
                Direction::MinusZ => (2, -1.0),
            };
            (0..part.faces.len())
                .filter(|&i| {
                    let n = unit(normal(&points(part, &part.faces[i].vertices)));
                    let best = n.iter().fold(0.0, |best: f32, c| best.max(c.abs()));
                    best > 0.0 && n[axis] * sign >= best - TIE
                })
                .collect()
        }
    };
    if selected.is_empty() {
        return Err(Error::new(format!(
            "no faces of part '{}' are selected",
            part.name
        )));
    }
    Ok(selected)
}

pub(crate) fn transform_faces(
    part: &mut Part,
    faces: &Faces,
    translation: Vector,
    rotation: Vector,
    scale: Vector,
) -> Result<(), Error> {
    let vertices: Vec<usize> = select(part, faces)?
        .into_iter()
        .flat_map(|i| part.faces[i].vertices.clone())
        .collect();
    transform_vertices(part, &vertices, translation, rotation, scale)
}

/// Scales, then turns about X, Y and Z around the middle of the vertices, then moves.
pub(crate) fn transform_vertices(
    part: &mut Part,
    vertices: &[usize],
    translation: Vector,
    rotation: Vector,
    scale: Vector,
) -> Result<(), Error> {
    if vertices.is_empty() {
        return Err(Error::new("no vertices are selected"));
    }
    if let Some(v) = vertices.iter().find(|&&v| v >= part.vertices.len()) {
        return Err(Error::new(format!(
            "part '{}' has no vertex {v}",
            part.name
        )));
    }
    if scale.iter().any(|&s| s < 0.0) {
        return Err(Error::new(
            "scale cannot be negative, it would turn faces inside out; use mirror_part to mirror",
        ));
    }
    let mut vertices = vertices.to_vec();
    vertices.sort_unstable();
    vertices.dedup();
    let middle = mean(&points(part, &vertices));
    let had_area: Vec<bool> = part.faces.iter().map(|f| has_area(part, f)).collect();
    for &v in &vertices {
        let p: Vector = std::array::from_fn(|a| (part.vertices[v][a] - middle[a]) * scale[a]);
        let p = rotate(p, rotation);
        part.vertices[v] = std::array::from_fn(|a| p[a] + middle[a] + translation[a]);
    }
    if part
        .faces
        .iter()
        .zip(had_area)
        .any(|(f, had)| had && !has_area(part, f))
    {
        return Err(Error::new("this would flatten a face to nothing"));
    }
    Ok(())
}

pub(crate) fn delete_faces(part: &mut Part, faces: &Faces) -> Result<(), Error> {
    let selected = select(part, faces)?;
    if selected.len() == part.faces.len() {
        return Err(Error::new(format!(
            "this would delete every face of part '{}'; use delete_part instead",
            part.name
        )));
    }
    let ids: HashSet<u32> = selected.iter().map(|&i| part.faces[i].id).collect();
    part.faces.retain(|f| !ids.contains(&f.id));
    drop_unused_vertices(part);
    Ok(())
}

pub(crate) fn extrude_faces(part: &mut Part, faces: &Faces, distance: f32) -> Result<(), Error> {
    if distance == 0.0 || !distance.is_finite() {
        return Err(Error::new("the distance must be a number other than 0"));
    }
    for region in regions(part, select(part, faces)?) {
        extrude_region(part, &region, distance)?;
    }
    drop_unused_vertices(part);
    Ok(())
}

pub(crate) fn inset_faces(part: &mut Part, faces: &Faces, amount: f32) -> Result<(), Error> {
    check_amount(amount)?;
    for i in select(part, faces)? {
        let inner = inset_polygon(&points(part, &part.faces[i].vertices), amount)
            .map_err(|e| Error::new(format!("face {}: {e}", part.faces[i].id)))?;
        let first = part.vertices.len();
        let count = inner.len();
        let copied: Vec<_> = part.faces[i]
            .vertices
            .iter()
            .filter_map(|&v| skin::average(part, &[v]))
            .collect();
        part.vertices.extend(inner);
        part.weights.extend(copied);
        let outer = std::mem::replace(
            &mut part.faces[i].vertices,
            (first..first + count).collect(),
        );
        for j in 0..count {
            let k = (j + 1) % count;
            push_piece(part, i, vec![outer[j], outer[k], first + k, first + j]);
        }
    }
    Ok(())
}

fn check_amount(amount: f32) -> Result<(), Error> {
    if amount > 0.0 && amount.is_finite() {
        Ok(())
    } else {
        Err(Error::new("the amount must be more than 0"))
    }
}

/// Moves every side of a convex polygon `amount` towards its inside.
fn inset_polygon(points: &[Vector], amount: f32) -> Result<Vec<Vector>, Error> {
    let n = points.len();
    let up = unit(normal(points));
    let side = |i: usize| unit(sub(points[(i + 1) % n], points[i]));
    if !is_convex(points) {
        return Err(Error::new("only convex faces can be inset"));
    }
    let mut inner = Vec::with_capacity(n);
    for (i, &corner) in points.iter().enumerate() {
        let (before, after) = (side((i + n - 1) % n), side(i));
        // Both point from a side towards the inside of the face.
        let (a, b) = (cross(up, before), cross(up, after));
        let spread = 1.0 + dot(a, b);
        if spread < 1e-6 {
            return Err(Error::new("the face is too thin to inset"));
        }
        inner.push(add(corner, add(a, b).map(|c| c * amount / spread)));
    }
    let collapses = (0..n).any(|i| dot(sub(inner[(i + 1) % n], inner[i]), side(i)) <= 1e-6);
    if collapses {
        return Err(Error::new(format!(
            "{amount} is too much, the smaller face would vanish"
        )));
    }
    Ok(inner)
}

pub(crate) fn is_convex(points: &[Vector]) -> bool {
    let n = points.len();
    let up = unit(normal(points));
    let side = |i: usize| unit(sub(points[(i + 1) % n], points[i]));
    (0..n).all(|i| dot(cross(side((i + n - 1) % n), side(i)), up) >= -1e-3)
}

/// Reflects a part across the model's X = 0 plane, its place included.
pub(crate) fn mirror(part: &mut Part) {
    for v in &mut part.vertices {
        v[0] = -v[0];
    }
    for face in &mut part.faces {
        face.vertices.reverse();
    }
    let t = &mut part.transform;
    t.position[0] = -t.position[0];
    t.rotation[1] = -t.rotation[1];
    t.rotation[2] = -t.rotation[2];
}

pub(crate) fn bevel(part: &mut Part, amount: f32) -> Result<(), Error> {
    check_amount(amount)?;
    // The face on the left of each directed edge.
    let sides = check_bevellable(part)?;

    let mut vertices = Vec::new();
    let mut weights = Vec::new();
    // For each face, the new index of each of its old vertices.
    let mut corners = Vec::new();
    for face in &part.faces {
        let inner = inset_polygon(&points(part, &face.vertices), amount)
            .map_err(|e| Error::new(format!("face {}: {e}", face.id)))?;
        let new = (vertices.len()..).zip(&face.vertices);
        corners.push(new.map(|(i, &v)| (v, i)).collect::<HashMap<_, _>>());
        vertices.extend(inner);
        weights.extend(
            face.vertices
                .iter()
                .filter_map(|&v| skin::average(part, &[v])),
        );
    }

    let mut added = Vec::new();
    for (f, face) in part.faces.iter().enumerate() {
        for (a, b) in edges(face).filter(|(a, b)| a < b) {
            let g = sides[&(b, a)];
            added.push(vec![
                corners[f][&b],
                corners[f][&a],
                corners[g][&a],
                corners[g][&b],
            ]);
        }
    }
    for v in 0..part.vertices.len() {
        let Some(first) = part.faces.iter().position(|f| f.vertices.contains(&v)) else {
            continue;
        };
        let mut corner = Vec::new();
        let mut f = first;
        loop {
            corner.push(corners[f][&v]);
            // The next face round the vertex is across the side that arrives at it.
            let (from, _) = edges(&part.faces[f])
                .find(|e| e.1 == v)
                .expect("every face here goes through the vertex");
            f = sides[&(v, from)];
            if f == first {
                break;
            }
        }
        added.push(corner);
    }

    for (face, new) in part.faces.iter_mut().zip(&corners) {
        for v in &mut face.vertices {
            *v = new[v];
        }
    }
    part.vertices = vertices;
    part.weights = weights;
    for face in added {
        push_face(part, face);
    }
    Ok(())
}

/// Returns the face of each directed edge if the part is closed and convex.
fn check_bevellable(part: &Part) -> Result<HashMap<(usize, usize), usize>, Error> {
    let refuse = |problem: &str| {
        Err(Error::new(format!(
            "only closed convex parts can be bevelled, and part '{}' {problem}",
            part.name
        )))
    };
    let mut sides = HashMap::new();
    let mut faces_at = vec![0; part.vertices.len()];
    for (f, face) in part.faces.iter().enumerate() {
        for edge in edges(face) {
            faces_at[edge.0] += 1;
            if sides.insert(edge, f).is_some() {
                return refuse("has two faces on the same side of an edge");
            }
        }
    }
    if sides.is_empty() || sides.keys().any(|&(a, b)| !sides.contains_key(&(b, a))) {
        return refuse("has a hole or an open edge");
    }
    if faces_at.iter().any(|&n| n == 1 || n == 2) {
        return refuse("has a vertex that is not a corner");
    }

    let used: Vec<usize> = (0..faces_at.len()).filter(|&v| faces_at[v] > 0).collect();
    let used = points(part, &used);
    let size = (0..3)
        .map(|a| {
            let values = used.iter().map(|p| p[a]);
            values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
        })
        .fold(0.0, f32::max);
    let tolerance = size * 1e-5;
    let planes: Vec<(Vector, Vector)> = part
        .faces
        .iter()
        .map(|f| {
            let own = points(part, &f.vertices);
            (unit(normal(&own)), mean(&own))
        })
        .collect();
    let height = |f: usize, p: Vector| dot(sub(p, planes[f].1), planes[f].0);
    for (f, face) in part.faces.iter().enumerate() {
        let own = points(part, &face.vertices);
        if own.iter().any(|&p| height(f, p).abs() > tolerance) {
            return refuse("has a face that is not flat");
        }
        if used.iter().any(|&p| height(f, p) > tolerance) {
            return refuse("is not convex");
        }
    }
    Ok(sides)
}

/// Splits faces into groups connected by shared edges.
fn regions(part: &Part, mut left: Vec<usize>) -> Vec<Vec<usize>> {
    let mut regions = Vec::new();
    while let Some(first) = left.pop() {
        let mut region = vec![first];
        let mut checked = 0;
        while checked < region.len() {
            let reversed: HashSet<_> = edges(&part.faces[region[checked]])
                .map(|(a, b)| (b, a))
                .collect();
            left.retain(|&i| {
                let touches = edges(&part.faces[i]).any(|e| reversed.contains(&e));
                if touches {
                    region.push(i);
                }
                !touches
            });
            checked += 1;
        }
        regions.push(region);
    }
    regions
}

fn extrude_region(part: &mut Part, region: &[usize], distance: f32) -> Result<(), Error> {
    let inner: HashSet<_> = region.iter().flat_map(|&i| edges(&part.faces[i])).collect();
    let border: Vec<(usize, usize)> = region
        .iter()
        .flat_map(|&i| edges(&part.faces[i]))
        .filter(|&(a, b)| !inner.contains(&(b, a)))
        .collect();
    if border.is_empty() {
        return Err(Error::new(
            "a whole closed surface cannot be extruded, select only some of its faces",
        ));
    }
    if border.iter().map(|e| e.0).collect::<HashSet<_>>().len() != border.len() {
        return Err(Error::new(
            "the selected faces pinch together at a corner, extrude them in separate steps",
        ));
    }

    let (mut sum, mut area) = ([0.0; 3], 0.0);
    for &i in region {
        let n = normal(&points(part, &part.faces[i].vertices));
        sum = add(sum, n);
        area += length(n);
    }
    if length(sum) <= area * 1e-3 {
        return Err(Error::new(
            "the selected faces look in opposite directions, extrude them in separate steps",
        ));
    }
    let offset = unit(sum).map(|c| c * distance);

    let mut moved = HashMap::new();
    for &i in region {
        for corner in 0..part.faces[i].vertices.len() {
            let v = part.faces[i].vertices[corner];
            if let std::collections::hash_map::Entry::Vacant(entry) = moved.entry(v) {
                entry.insert(part.vertices.len());
                let copied = skin::average(part, &[v]);
                part.weights.extend(copied);
                part.vertices.push(add(part.vertices[v], offset));
            }
            part.faces[i].vertices[corner] = moved[&v];
        }
    }
    for (a, b) in border {
        push_face(part, vec![a, b, moved[&b], moved[&a]]);
        if !part.faces.last().is_some_and(|wall| has_area(part, wall)) {
            return Err(Error::new(
                "a side of the selection runs along the pull direction, extrude these faces in separate steps",
            ));
        }
    }
    Ok(())
}

/// The sides of a face, each walked the way the face goes round.
pub(crate) fn edges(face: &Face) -> impl Iterator<Item = (usize, usize)> {
    let v = &face.vertices;
    (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()]))
}

pub(crate) fn push_face(part: &mut Part, vertices: Vec<usize>) {
    let id = part.next_face_id;
    part.faces.push(Face { id, vertices });
    part.next_face_id += 1;
}

/// Adds a face cut from the one at `of`, which hands its paint on.
pub(crate) fn push_piece(part: &mut Part, of: usize, vertices: Vec<usize>) {
    paint::inherit(part, part.faces[of].id, part.next_face_id);
    push_face(part, vertices);
}

pub(crate) fn drop_unused_vertices(part: &mut Part) {
    let used: HashSet<usize> = part
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter().copied())
        .collect();
    let mut new_index = vec![0; part.vertices.len()];
    let mut kept = Vec::new();
    let mut weights = std::mem::take(&mut part.weights);
    for (old, &position) in part.vertices.iter().enumerate() {
        if used.contains(&old) {
            new_index[old] = kept.len();
            kept.push(position);
        }
    }
    part.vertices = kept;
    let mut old = 0..;
    weights.retain(|_| old.next().is_some_and(|v| used.contains(&v)));
    part.weights = weights;
    for v in part.faces.iter_mut().flat_map(|f| &mut f.vertices) {
        *v = new_index[*v];
    }
}

pub(crate) fn points(part: &Part, vertices: &[usize]) -> Vec<Vector> {
    vertices.iter().map(|&v| part.vertices[v]).collect()
}

fn has_area(part: &Part, face: &Face) -> bool {
    let points = points(part, &face.vertices);
    let longest = (0..points.len())
        .map(|i| length(sub(points[(i + 1) % points.len()], points[i])))
        .fold(0.0, f32::max);
    // Relative to its size, so that rounding noise does not count as area.
    length(normal(&points)) > longest * longest * 1e-6
}

/// Turns about X, then Y, then Z, in degrees.
pub(crate) fn rotate(mut p: Vector, degrees: Vector) -> Vector {
    // Each turn is in the plane of the two axes following its own.
    for (axis, degrees) in degrees.into_iter().enumerate() {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        (p[a], p[b]) = (p[a] * cos - p[b] * sin, p[a] * sin + p[b] * cos);
    }
    p
}

/// Newell's method: points out of the counter-clockwise side, twice the area long.
pub(crate) fn normal(points: &[Vector]) -> Vector {
    let mut n = [0.0; 3];
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

pub(crate) fn mean(points: &[Vector]) -> Vector {
    let sum = points.iter().fold([0.0; 3], |sum, &p| add(sum, p));
    sum.map(|c| c / points.len() as f32)
}

pub(crate) fn add(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

pub(crate) fn sub(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(crate) fn dot(a: Vector, b: Vector) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub(crate) fn cross(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}

fn length(a: Vector) -> f32 {
    a.iter().map(|c| c * c).sum::<f32>().sqrt()
}

/// Zero stays zero.
pub(crate) fn unit(a: Vector) -> Vector {
    let length = length(a);
    if length > 0.0 {
        a.map(|c| c / length)
    } else {
        a
    }
}
