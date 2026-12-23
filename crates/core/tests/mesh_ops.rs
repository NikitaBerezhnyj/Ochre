use std::collections::{HashMap, HashSet};

use ochre_core::{Bone, Command, Editor, Part};
use serde_json::{Value, json};

type Vector = [f32; 3];

fn command(value: Value) -> Command {
    serde_json::from_value(value).unwrap()
}

fn editor_with(kind: &str, mut shape: Value) -> Editor {
    let mut editor = Editor::default();
    shape["type"] = kind.into();
    shape["name"] = "shape".into();
    shape["material"] = "skin".into();
    let skin = json!({"type": "add_material", "name": "skin", "color": [1, 1, 1]});
    editor
        .apply_batch(&[command(skin), command(shape)])
        .unwrap();
    editor
}

/// A box of side 2 around the origin. Its face ids are +x 0, -x 1, +y 2, -y 3, +z 4, -z 5.
fn cube() -> Editor {
    editor_with("add_box", json!({"size": [2, 2, 2]}))
}

fn apply(editor: &mut Editor, mut value: Value) -> Part {
    value["name"] = "shape".into();
    editor.apply(&command(value)).unwrap();
    editor.project().parts[0].clone()
}

fn refused(editor: &mut Editor, mut value: Value, expected: &str) {
    value["name"] = "shape".into();
    let before = editor.project().clone();
    let error = editor
        .apply(&command(value.clone()))
        .unwrap_err()
        .to_string();
    assert!(error.contains(expected), "{value}: {error}");
    assert_eq!(editor.project(), &before);
}

fn points(part: &Part, id: u32) -> Vec<Vector> {
    let face = part.faces.iter().find(|f| f.id == id).unwrap();
    face.vertices.iter().map(|&v| part.vertices[v]).collect()
}

/// The same corners in the same cyclic order.
fn assert_face(part: &Part, id: u32, expected: &[Vector]) {
    let actual = points(part, id);
    let n = expected.len();
    let close = |a: Vector, b: Vector| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
    assert!(
        actual.len() == n
            && (0..n).any(|s| (0..n).all(|i| close(actual[(i + s) % n], expected[i]))),
        "face {id}: {actual:?} is not {expected:?}"
    );
}

fn assert_untouched(before: &Part, after: &Part, ids: &[u32]) {
    for &id in ids {
        assert_eq!(points(before, id), points(after, id), "face {id}");
    }
}

fn assert_all_vertices_used(part: &Part) {
    let used: HashSet<usize> = part.faces.iter().flat_map(|f| f.vertices.clone()).collect();
    assert_eq!(used.len(), part.vertices.len());
}

fn assert_closed(part: &Part, volume: f32) {
    let actual = closed_volume(part);
    assert!(
        (actual - volume).abs() < 1e-4,
        "volume {actual}, not {volume}"
    );
}

/// Checks that every edge is walked once each way, so the volume means something.
fn closed_volume(part: &Part) -> f32 {
    assert_all_vertices_used(part);
    let mut edges = HashMap::new();
    let mut six_volumes = 0.0;
    for face in &part.faces {
        let v = &face.vertices;
        for i in 0..v.len() {
            *edges.entry((v[i], v[(i + 1) % v.len()])).or_insert(0) += 1;
        }
        let a = part.vertices[v[0]];
        for pair in v[1..].windows(2) {
            let (b, c) = (part.vertices[pair[0]], part.vertices[pair[1]]);
            six_volumes += a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
    }
    for (&(a, b), &count) in &edges {
        assert_eq!((count, edges.get(&(b, a))), (1, Some(&1)), "edge {a}-{b}");
    }
    six_volumes / 6.0
}

#[test]
fn moving_a_face_stretches_its_neighbours() {
    let mut editor = cube();
    let before = editor.project().parts[0].clone();
    let part = apply(
        &mut editor,
        json!({"type": "transform_faces", "faces": "+y", "translation": [0, 1, 0]}),
    );
    assert_face(
        &part,
        2,
        &[[-1., 2., -1.], [-1., 2., 1.], [1., 2., 1.], [1., 2., -1.]],
    );
    assert_untouched(&before, &part, &[3]);
    assert_closed(&part, 12.0);
}

#[test]
fn faces_turn_and_scale_around_their_middle() {
    let mut editor = cube();
    let part = apply(
        &mut editor,
        json!({"type": "transform_faces", "faces": [2], "scale": [0.5, 1, 0.5]}),
    );
    assert_face(
        &part,
        2,
        &[
            [-0.5, 1., -0.5],
            [-0.5, 1., 0.5],
            [0.5, 1., 0.5],
            [0.5, 1., -0.5],
        ],
    );
    // A frustum: height 2, ends of side 2 and 1.
    assert_closed(&part, 14.0 / 3.0);

    let mut editor = cube();
    let part = apply(
        &mut editor,
        json!({"type": "transform_faces", "faces": [2], "rotation": [0, 90, 0]}),
    );
    assert_face(
        &part,
        2,
        &[[-1., 1., 1.], [1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]],
    );
}

#[test]
fn vertices_turn_about_x_then_y_then_z() {
    let mut editor = cube();
    // Vertex 7 is (1, 1, 1) and vertex 0 is (-1, -1, -1), so the middle is the origin.
    let part = apply(
        &mut editor,
        json!({"type": "transform_vertices", "vertices": [0, 7, 7], "rotation": [90, 90, 0], "scale": [2, 2, 2]}),
    );
    // Doubled to (2, 2, 2), X takes it to (2, -2, 2), then Y to (2, -2, -2).
    let moved = part.vertices[7];
    assert!(
        (0..3).all(|a| (moved[a] - [2., -2., -2.][a]).abs() < 1e-5),
        "{moved:?}"
    );
    assert_eq!(part.vertices[1], [1.0, -1.0, -1.0]);
}

#[test]
fn a_direction_picks_every_face_nearest_to_it() {
    let prism = json!({"radius": 1, "height": 2, "segments": 4});
    let mut editor = editor_with("add_cylinder", prism);
    let before = editor.project().parts[0].clone();
    // The sides sit at 45 degrees, so two of them are as near to +x as to +z or -z.
    let part = apply(&mut editor, json!({"type": "delete_faces", "faces": "+x"}));
    assert_eq!(before.faces.len() - part.faces.len(), 2);
}

#[test]
fn deleting_faces_leaves_the_rest_and_drops_loose_vertices() {
    let mut editor = cube();
    let before = editor.project().parts[0].clone();
    let part = apply(
        &mut editor,
        json!({"type": "delete_faces", "faces": [2, 2]}),
    );
    assert_eq!(part.faces.len(), 5);
    assert_untouched(&before, &part, &[0, 1, 3, 4, 5]);
    assert_eq!(part.next_face_id, 6);
    let part = apply(
        &mut editor,
        json!({"type": "delete_faces", "faces": [0, 1, 4]}),
    );
    assert_untouched(&before, &part, &[3, 5]);
    assert_eq!(part.vertices.len(), 6);
    assert_all_vertices_used(&part);
}

#[test]
fn impossible_edits_are_refused() {
    let mut editor = cube();
    let cases = [
        (json!({"type": "delete_faces", "faces": [9]}), "no face 9"),
        (json!({"type": "delete_faces", "faces": []}), "no faces"),
        (
            json!({"type": "delete_faces", "faces": [0, 1, 2, 3, 4, 5]}),
            "delete_part",
        ),
        (
            json!({"type": "transform_vertices", "vertices": [8]}),
            "no vertex 8",
        ),
        (
            json!({"type": "transform_vertices", "vertices": []}),
            "no vertices",
        ),
        (
            json!({"type": "transform_faces", "faces": "+y", "scale": [-1, 1, 1]}),
            "negative",
        ),
        (
            json!({"type": "transform_faces", "faces": "+y", "scale": [0, 0, 0]}),
            "flatten",
        ),
    ];
    for (value, expected) in cases {
        refused(&mut editor, value, expected);
    }
    let typo = json!({"type": "delete_faces", "name": "shape", "faces": "up"});
    let error = serde_json::from_value::<Command>(typo).unwrap_err();
    assert!(error.to_string().contains("\"+y\""), "{error}");
}

#[test]
fn extruding_a_face_adds_walls_and_keeps_its_id() {
    let mut editor = cube();
    let before = editor.project().parts[0].clone();
    let part = apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": "+y", "distance": 1}),
    );
    assert_eq!((part.vertices.len(), part.faces.len()), (12, 10));
    assert_face(
        &part,
        2,
        &[[-1., 2., -1.], [-1., 2., 1.], [1., 2., 1.], [1., 2., -1.]],
    );
    assert_untouched(&before, &part, &[0, 1, 3, 4, 5]);
    assert_eq!(part.next_face_id, 10);
    assert_closed(&part, 12.0);

    let mut editor = cube();
    let part = apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": [2], "distance": -0.5}),
    );
    assert_closed(&part, 6.0);
}

#[test]
fn neighbouring_faces_extrude_together_and_separate_ones_apart() {
    let mut editor = cube();
    // +x and +y share an edge: they move together, diagonally, with no wall between.
    let part = apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": [0, 2], "distance": std::f32::consts::SQRT_2}),
    );
    assert_eq!((part.vertices.len(), part.faces.len()), (14, 12));
    assert_face(
        &part,
        2,
        &[[0., 2., -1.], [0., 2., 1.], [2., 2., 1.], [2., 2., -1.]],
    );
    // The L-shaped cross-section grew from 4 to 8, over a depth of 2.
    assert_closed(&part, 16.0);

    let mut editor = cube();
    let part = apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": [0, 1], "distance": 1}),
    );
    assert_eq!((part.vertices.len(), part.faces.len()), (16, 14));
    assert_closed(&part, 16.0);
}

#[test]
fn extruding_a_plane_leaves_it_open_underneath() {
    let mut editor = editor_with("add_plane", json!({"size": [2, 2]}));
    let part = apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": "+y", "distance": 1}),
    );
    assert_eq!((part.vertices.len(), part.faces.len()), (8, 5));
    assert_all_vertices_used(&part);
}

#[test]
fn impossible_extrusions_are_refused() {
    let mut editor = cube();
    let cases = [
        (json!([2]), 0.0, "other than 0"),
        (json!([0, 1, 2, 3, 4, 5]), 1.0, "closed surface"),
        (json!([0, 1, 4, 5]), 1.0, "opposite directions"),
        (json!([0, 1, 2]), 1.0, "along the pull direction"),
    ];
    for (faces, distance, expected) in cases {
        let value = json!({"type": "extrude_faces", "faces": faces, "distance": distance});
        refused(&mut editor, value, expected);
    }
}

#[test]
fn inset_makes_a_smaller_face_and_a_ring_around_it() {
    let mut editor = cube();
    let before = editor.project().parts[0].clone();
    let part = apply(
        &mut editor,
        json!({"type": "inset_faces", "faces": "+y", "amount": 0.25}),
    );
    assert_eq!((part.vertices.len(), part.faces.len()), (12, 10));
    assert_face(
        &part,
        2,
        &[
            [-0.75, 1., -0.75],
            [-0.75, 1., 0.75],
            [0.75, 1., 0.75],
            [0.75, 1., -0.75],
        ],
    );
    assert_face(
        &part,
        6,
        &[
            [-1., 1., -1.],
            [-1., 1., 1.],
            [-0.75, 1., 0.75],
            [-0.75, 1., -0.75],
        ],
    );
    assert_untouched(&before, &part, &[0, 1, 3, 4, 5]);
    assert_closed(&part, 8.0);
}

#[test]
fn inset_keeps_the_same_distance_from_slanted_sides() {
    let triangle = json!({
        "vertices": [[0, 0, 0], [4, 0, 0], [0, 3, 0]], "faces": [[0, 1, 2]]
    });
    let mut editor = editor_with("add_part", triangle);
    let part = apply(
        &mut editor,
        json!({"type": "inset_faces", "faces": "+z", "amount": 0.5}),
    );
    // A 3-4-5 triangle has an inner circle of radius 1, so this halves it.
    assert_face(&part, 0, &[[0.5, 0.5, 0.], [2.5, 0.5, 0.], [0.5, 2.0, 0.]]);
}

#[test]
fn impossible_insets_are_refused() {
    let mut editor = cube();
    for (amount, expected) in [(0.0, "more than 0"), (1.0, "too much"), (5.0, "too much")] {
        let value = json!({"type": "inset_faces", "faces": [2], "amount": amount});
        refused(&mut editor, value, expected);
    }
    let arrow = json!({
        "vertices": [[0, 0, 0], [2, 1, 0], [0, 2, 0], [1, 1, 0]], "faces": [[0, 1, 2, 3]]
    });
    let mut editor = editor_with("add_part", arrow);
    let value = json!({"type": "inset_faces", "faces": [0], "amount": 0.1});
    refused(&mut editor, value, "convex");
}

/// Where the model puts a vertex: scaled, turned about X, Y and Z, then moved.
fn placed(part: &Part, v: Vector) -> Vector {
    let t = part.transform;
    let mut p: Vector = std::array::from_fn(|a| v[a] * t.scale[a]);
    for (axis, degrees) in t.rotation.into_iter().enumerate() {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        (p[a], p[b]) = (p[a] * cos - p[b] * sin, p[a] * sin + p[b] * cos);
    }
    std::array::from_fn(|a| p[a] + t.position[a])
}

#[test]
fn a_mirrored_part_is_the_reflection_of_the_original() {
    let mut editor = cube();
    apply(
        &mut editor,
        json!({"type": "extrude_faces", "faces": "+x", "distance": 1}),
    );
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "position": [2, 1, 3], "rotation": [20, 30, 40], "scale": [1, 2, 3]}),
    );
    apply(
        &mut editor,
        json!({"type": "mirror_part", "new_name": "other"}),
    );
    let [original, copy] = &editor.project().parts[..] else {
        panic!("expected two parts");
    };
    assert_eq!(copy.name, "other");
    for (face, mirrored) in original.faces.iter().zip(&copy.faces) {
        assert_eq!(face.id, mirrored.id);
        // Reversed, so that the reflected face still winds counter-clockwise.
        let expected = points(original, face.id).into_iter().rev();
        for (a, b) in expected.zip(points(copy, face.id)) {
            let (a, b) = (placed(original, a), placed(copy, b));
            assert!(
                (a[0] + b[0]).abs() < 1e-4
                    && (a[1] - b[1]).abs() < 1e-4
                    && (a[2] - b[2]).abs() < 1e-4,
                "{a:?} {b:?}"
            );
        }
    }
    assert_closed(copy, 12.0);
}

#[test]
fn a_mirrored_part_moves_to_the_bone_on_the_other_side() {
    let mut project = cube().project().clone();
    project.skeleton = ["Hand_L", "Hand_R", "Foot_L"]
        .map(|name| Bone {
            name: name.into(),
            parent: None,
            head: [0.0; 3],
        })
        .into();
    for (bone, expected) in [("Hand_L", "Hand_R"), ("Foot_L", "Foot_L")] {
        project.parts[0].bone = Some(bone.into());
        let mut editor = Editor::new(project.clone()).unwrap();
        apply(
            &mut editor,
            json!({"type": "mirror_part", "new_name": "other"}),
        );
        assert_eq!(editor.project().parts[1].bone.as_deref(), Some(expected));
    }
    let value = json!({"type": "mirror_part", "new_name": "shape"});
    refused(&mut cube(), value, "already");
}

#[test]
fn beveling_a_box_cuts_its_edges_and_corners() {
    let mut editor = cube();
    let part = apply(&mut editor, json!({"type": "bevel_part", "amount": 0.25}));
    assert_eq!((part.vertices.len(), part.faces.len()), (24, 26));
    assert_face(
        &part,
        2,
        &[
            [-0.75, 1., -0.75],
            [-0.75, 1., 0.75],
            [0.75, 1., 0.75],
            [0.75, 1., -0.75],
        ],
    );
    assert!(part.faces.iter().map(|f| f.id).eq(0..26));
    // Core, six slabs, twelve edge prisms and eight corner tips.
    assert_closed(&part, 22.0 / 3.0);
}

#[test]
fn round_shapes_can_be_beveled_too() {
    let round = json!({"radius": 1, "height": 2, "segments": 8});
    let sphere = json!({"radius": 1, "segments": 8, "rings": 4});
    for (kind, shape, counts) in [
        ("add_cylinder", round.clone(), (48, 50)),
        ("add_cone", round, (32, 34)),
        ("add_sphere", sphere, (112, 114)),
    ] {
        let mut editor = editor_with(kind, shape);
        let whole = closed_volume(&editor.project().parts[0]);
        let part = apply(&mut editor, json!({"type": "bevel_part", "amount": 0.05}));
        assert_eq!((part.vertices.len(), part.faces.len()), counts, "{kind}");
        let cut = closed_volume(&part);
        assert!(cut < whole && cut > whole * 0.8, "{kind}: {cut} of {whole}");
    }
}

#[test]
fn only_closed_convex_parts_can_be_beveled() {
    let bevel = |amount: f32| json!({"type": "bevel_part", "amount": amount});
    refused(&mut cube(), bevel(0.0), "more than 0");
    refused(&mut cube(), bevel(1.0), "too much");

    let mut plane = editor_with("add_plane", json!({"size": [1, 1]}));
    refused(&mut plane, bevel(0.1), "open edge");

    let mut dented = cube();
    apply(
        &mut dented,
        json!({"type": "extrude_faces", "faces": [2], "distance": -0.5}),
    );
    refused(&mut dented, bevel(0.1), "not convex");

    let mut bent = cube();
    apply(
        &mut bent,
        json!({"type": "transform_vertices", "vertices": [7], "translation": [0.5, 0.5, 0.5]}),
    );
    refused(&mut bent, bevel(0.1), "not flat");
}

#[test]
fn faces_in_one_plane_do_not_stop_a_bevel() {
    let bevel = json!({"type": "bevel_part", "amount": 0.05});

    let mut extruded = cube();
    apply(
        &mut extruded,
        json!({"type": "extrude_faces", "faces": "+y", "distance": 1}),
    );
    let mut tall = editor_with("add_box", json!({"size": [2, 3, 2]}));
    let whole = closed_volume(&apply(&mut tall, bevel.clone()));
    assert_closed(&apply(&mut extruded, bevel.clone()), whole);

    // The inset's diagonal seams run into the corners and tilt their cuts a little.
    let mut ringed = cube();
    apply(
        &mut ringed,
        json!({"type": "inset_faces", "faces": [2], "amount": 0.25}),
    );
    let whole = closed_volume(&apply(&mut cube(), bevel.clone()));
    let cut = closed_volume(&apply(&mut ringed, bevel));
    assert!((cut - whole).abs() < 1e-3, "{cut}, not about {whole}");
}
