use std::collections::HashMap;

use ochre_core::{Command, Editor, Part};
use serde_json::{Value, json};

type Vector = [f32; 3];

fn editor() -> Editor {
    let mut editor = Editor::default();
    let skin = json!({"type": "add_material", "name": "skin", "color": [1, 1, 1]});
    editor
        .apply(&serde_json::from_value(skin).unwrap())
        .unwrap();
    editor
}

fn command(kind: &str, mut fields: Value) -> Command {
    fields["type"] = kind.into();
    fields["name"] = "shape".into();
    fields["material"] = "skin".into();
    serde_json::from_value(fields).unwrap()
}

fn add(kind: &str, fields: Value) -> Part {
    let mut editor = editor();
    editor.apply(&command(kind, fields)).unwrap();
    editor.project().parts[0].clone()
}

fn assert_counts(part: &Part, vertices: usize, faces: usize) {
    assert_eq!((part.vertices.len(), part.faces.len()), (vertices, faces));
    for i in 0..part.vertices.len() {
        assert!(part.faces.iter().any(|f| f.vertices.contains(&i)), "{i}");
    }
    for face in &part.faces {
        assert!(length(normal(part, &face.vertices)) > 1e-6, "{face:?}");
    }
}

fn assert_bounds(part: &Part, min: Vector, max: Vector) {
    for axis in 0..3 {
        let values = part.vertices.iter().map(|v| v[axis]);
        let low = values.clone().fold(f32::MAX, f32::min);
        let high = values.fold(f32::MIN, f32::max);
        assert!((low - min[axis]).abs() < 1e-5, "axis {axis}: {low}");
        assert!((high - max[axis]).abs() < 1e-5, "axis {axis}: {high}");
    }
}

/// Every edge is walked once each way, so there are no holes and the faces agree
/// on which side is out; the positive volume says that side really is outside.
fn assert_closed_and_outward(part: &Part) {
    let mut edges = HashMap::new();
    for face in &part.faces {
        let v = &face.vertices;
        for i in 0..v.len() {
            *edges.entry((v[i], v[(i + 1) % v.len()])).or_insert(0) += 1;
        }
    }
    for (&(a, b), &count) in &edges {
        assert_eq!((count, edges.get(&(b, a))), (1, Some(&1)), "edge {a}-{b}");
    }
    let volume: f32 = part
        .faces
        .iter()
        .map(|f| dot(part.vertices[f.vertices[0]], normal(part, &f.vertices)))
        .sum();
    assert!(volume > 0.0, "{volume}");
}

/// Only for convex shapes around the origin.
fn assert_normals_point_away(part: &Part) {
    for face in &part.faces {
        let sum = face.vertices.iter().fold([0.0; 3], |sum, &i| {
            std::array::from_fn(|a| sum[a] + part.vertices[i][a])
        });
        assert!(dot(sum, normal(part, &face.vertices)) > 0.0, "{face:?}");
    }
}

/// Newell's method: points out of the counter-clockwise side, twice the area long.
fn normal(part: &Part, face: &[usize]) -> Vector {
    let mut n = [0.0; 3];
    for i in 0..face.len() {
        let a = part.vertices[face[i]];
        let b = part.vertices[face[(i + 1) % face.len()]];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: Vector) -> f32 {
    dot(a, a).sqrt()
}

fn assert_solid(part: &Part, vertices: usize, faces: usize, half: Vector) {
    assert_counts(part, vertices, faces);
    assert_bounds(part, half.map(|v| -v), half);
    assert_closed_and_outward(part);
    assert_normals_point_away(part);
}

#[test]
fn a_box_has_six_faces_and_its_size() {
    let part = add("add_box", json!({"size": [1, 2, 3]}));
    assert_solid(&part, 8, 6, [0.5, 1.0, 1.5]);
}

#[test]
fn a_plane_is_one_face_looking_up() {
    let part = add("add_plane", json!({"size": [2, 4]}));
    assert_counts(&part, 4, 1);
    assert_bounds(&part, [-1.0, 0.0, -2.0], [1.0, 0.0, 2.0]);
    let up = normal(&part, &part.faces[0].vertices);
    assert_eq!((up[0], up[2]), (0.0, 0.0));
    assert!(up[1] > 0.0);
}

#[test]
fn a_cylinder_has_sides_and_two_caps() {
    let part = add(
        "add_cylinder",
        json!({"radius": 0.5, "height": 2, "segments": 8}),
    );
    assert_solid(&part, 16, 10, [0.5, 1.0, 0.5]);
}

#[test]
fn a_cone_ends_in_one_point() {
    let part = add(
        "add_cone",
        json!({"radius": 0.5, "height": 2, "segments": 8}),
    );
    assert_solid(&part, 9, 9, [0.5, 1.0, 0.5]);
    assert!(part.vertices.contains(&[0.0, 1.0, 0.0]));
}

#[test]
fn a_sphere_has_two_poles() {
    let part = add(
        "add_sphere",
        json!({"radius": 2, "segments": 8, "rings": 4}),
    );
    assert_solid(&part, 3 * 8 + 2, 4 * 8, [2.0; 3]);
}

#[test]
fn a_capsule_height_includes_its_ends() {
    let part = add(
        "add_capsule",
        json!({"radius": 0.5, "height": 3, "segments": 8, "rings": 2}),
    );
    assert_solid(&part, 4 * 8 + 2, 5 * 8, [0.5, 1.5, 0.5]);
}

#[test]
fn a_revolved_profile_is_closed_in_either_direction() {
    // A vase with a narrow waist, open ends in the profile, caps in the mesh.
    let vase = [[1.0, 0.0], [0.25, 1.0], [0.5, 2.0]];
    let mut reversed = vase;
    reversed.reverse();
    for profile in [vase, reversed] {
        let part = add("add_revolved", json!({"profile": profile, "segments": 4}));
        assert_counts(&part, 12, 10);
        assert_bounds(&part, [-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]);
        assert_closed_and_outward(&part);
    }

    // A bowl: the line goes out, up and back down to the axis inside.
    let bowl = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.8, 1.0], [0.0, 0.2]];
    let part = add("add_revolved", json!({"profile": bowl, "segments": 6}));
    assert_counts(&part, 3 * 6 + 2, 4 * 6);
    assert_closed_and_outward(&part);
}

#[test]
fn position_places_the_part_and_can_be_left_out() {
    let part = add("add_box", json!({"size": [1, 1, 1], "position": [1, 2, 3]}));
    assert_eq!(part.transform.position, [1.0, 2.0, 3.0]);
    assert_bounds(&part, [-0.5; 3], [0.5; 3]);
    assert_eq!(part.next_face_id, 6);
    assert!(part.faces.iter().map(|f| f.id).eq(0..6));

    let part = add("add_box", json!({"size": [1, 1, 1]}));
    assert_eq!(part.transform.position, [0.0; 3]);
}

#[test]
fn impossible_shapes_are_refused_and_say_why() {
    let round = |radius: f32, height: f32, segments: usize| json!({"radius": radius, "height": height, "segments": segments});
    let revolved = |profile: Value| json!({"profile": profile, "segments": 8});
    let cases = [
        ("add_box", json!({"size": [1, 0, 1]}), "size"),
        ("add_plane", json!({"size": [-1, 1]}), "size"),
        ("add_cylinder", round(0.0, 1.0, 8), "radius"),
        ("add_cylinder", round(1.0, 1.0, 2), "segments"),
        ("add_cone", round(1.0, -1.0, 8), "height"),
        ("add_cone", round(1.0, 1.0, 100_000), "segments"),
        (
            "add_sphere",
            json!({"radius": 1, "segments": 8, "rings": 1}),
            "rings",
        ),
        (
            "add_capsule",
            json!({"radius": 1, "height": 2, "segments": 8, "rings": 2}),
            "twice the radius",
        ),
        ("add_revolved", revolved(json!([[1, 0]])), "profile points"),
        ("add_revolved", revolved(json!([[-1, 0], [1, 1]])), "radius"),
        (
            "add_revolved",
            revolved(json!([[1, 0], [0, 1], [1, 2]])),
            "first and last",
        ),
        (
            "add_revolved",
            revolved(json!([[1, 0], [1, 0], [1, 1]])),
            "differ",
        ),
        (
            "add_revolved",
            revolved(json!([[1, 0], [2, 0]])),
            "no volume",
        ),
    ];
    let mut editor = editor();
    let before = editor.project().clone();
    for (kind, fields, expected) in cases {
        let error = editor
            .apply(&command(kind, fields))
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{kind} {expected}: {error}");
    }
    assert_eq!(editor.project(), &before);
}

#[test]
fn revolved_face_ids_go_band_by_band_from_the_bottom_starting_at_the_front() {
    let fields = json!({"profile": [[1, 2], [2, 1], [1, 0]], "segments": 4});
    let part = add("add_revolved", fields);
    for (id, face) in part.faces.iter().take(8).enumerate() {
        let (_, [x, y, z]) = part.face_geometry(face);
        assert_eq!(face.id, id as u32);
        assert_eq!(y > 1.0, id >= 4, "face {id} is at height {y}");
        assert_eq!(
            (x > 0.0, z > 0.0),
            [(true, true), (true, false), (false, false), (false, true)][id % 4]
        );
    }
    assert_eq!(part.faces.len(), 10);
}
