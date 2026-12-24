use std::collections::{HashMap, HashSet};

use ochre_core::{Command, Editor, Part, Project, Surface};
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

fn cube() -> Editor {
    editor_with("add_box", json!({"size": [1, 1, 1]}))
}

fn apply(editor: &mut Editor, mut value: Value) {
    value["name"] = "shape".into();
    editor.apply(&command(value)).unwrap();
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

fn smooth(editor: &mut Editor) {
    apply(editor, json!({"type": "set_part_smooth", "smooth": true}));
}

fn close(a: Vector, b: Vector) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
}

fn corners<'a>(surfaces: &'a [Surface]) -> impl Iterator<Item = (Vector, Vector, Vector)> + 'a {
    surfaces.iter().flat_map(|s| {
        s.points
            .iter()
            .zip(&s.normals)
            .map(|(&point, &normal)| (point, normal, s.normal))
    })
}

/// Every corner is shaded by the normal of its face.
fn assert_flat(project: &Project) {
    for (point, normal, face) in corners(&project.surfaces()) {
        assert!(close(normal, face), "at {point:?}: {normal:?} not {face:?}");
    }
}

#[test]
fn a_box_at_the_default_angle_stays_flat() {
    let mut editor = cube();
    assert_flat(editor.project());
    smooth(&mut editor);
    assert_eq!(editor.project().parts[0].smooth, Some(60.0));
    assert_flat(editor.project());
}

#[test]
fn a_wider_angle_rounds_off_the_corners() {
    let mut editor = cube();
    apply(
        &mut editor,
        json!({"type": "set_part_smooth", "smooth": true, "sharp_angle": 90}),
    );
    // Each corner of a cube points straight away from its middle.
    let away = 1.0 / 3f32.sqrt();
    for (point, normal, _) in corners(&editor.project().surfaces()) {
        assert!(
            close(normal, point.map(|c| c.signum() * away)),
            "{normal:?}"
        );
    }
}

#[test]
fn a_cylinder_keeps_its_rim_and_rounds_its_side() {
    let mut editor = editor_with(
        "add_cylinder",
        json!({"radius": 1, "height": 2, "segments": 12}),
    );
    smooth(&mut editor);
    for (point, normal, face) in corners(&editor.project().surfaces()) {
        let expected = if face[1].abs() > 0.5 {
            face
        } else {
            [point[0], 0.0, point[2]]
        };
        assert!(
            close(normal, expected),
            "at {point:?}: {normal:?} not {expected:?}"
        );
    }
}

#[test]
fn normals_stay_outward_on_a_part_scaled_inside_out() {
    let mut editor = cube();
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "scale": [-1, 1, 1]}),
    );
    apply(
        &mut editor,
        json!({"type": "set_part_smooth", "smooth": true, "sharp_angle": 90}),
    );
    for (point, normal, _) in corners(&editor.project().surfaces()) {
        assert!((0..3).all(|a| point[a] * normal[a] > 0.0), "{normal:?}");
    }
}

#[test]
fn turning_smooth_off_and_on_again_is_one_step_each() {
    let mut editor = cube();
    apply(
        &mut editor,
        json!({"type": "set_part_smooth", "smooth": true, "sharp_angle": 30}),
    );
    apply(
        &mut editor,
        json!({"type": "set_part_smooth", "smooth": false}),
    );
    assert_eq!(editor.project().parts[0].smooth, None);
    editor.undo();
    assert_eq!(editor.project().parts[0].smooth, Some(30.0));
    refused(
        &mut editor,
        json!({"type": "set_part_smooth", "smooth": true, "sharp_angle": 181}),
        "0 to 180",
    );
}

#[test]
fn a_project_saved_without_the_setting_loads_as_flat() {
    let editor = cube();
    let saved = serde_json::to_value(editor.project()).unwrap();
    assert!(saved["parts"][0].get("smooth").is_none(), "{saved}");
    let loaded: Project = serde_json::from_value(saved).unwrap();
    assert_eq!(&loaded, editor.project());
}

fn subdivide(editor: &mut Editor, flat: bool) {
    apply(editor, json!({"type": "subdivide_part", "flat": flat}));
}

/// Checks that every edge is walked once each way, and returns the enclosed volume.
fn closed_volume(part: &Part) -> f32 {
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
fn a_box_is_rounded_off_and_stays_closed() {
    let mut editor = cube();
    subdivide(&mut editor, false);
    let part = &editor.project().parts[0];
    assert_eq!((part.faces.len(), part.vertices.len()), (24, 26));
    // Catmull-Clark takes the corners of a unit cube to 5/18, the edges to 3/8 and
    // leaves the face centres.
    let count = |wanted: [f32; 3]| {
        part.vertices
            .iter()
            .filter(|v| {
                let mut size = v.map(f32::abs);
                size.sort_by(f32::total_cmp);
                close(size, wanted)
            })
            .count()
    };
    assert_eq!(count([5.0 / 18.0; 3]), 8);
    assert_eq!(count([0.0, 0.375, 0.375]), 12);
    assert_eq!(count([0.0, 0.0, 0.5]), 6);
    let volume = closed_volume(part);
    assert!(volume > 0.2 && volume < 0.6, "{volume}");
}

#[test]
fn a_subdivided_box_is_shaded_as_one_surface() {
    let mut editor = cube();
    subdivide(&mut editor, false);
    smooth(&mut editor);
    let surfaces = editor.project().surfaces();
    for (point, normal, _) in corners(&surfaces) {
        assert!(
            corners(&surfaces)
                .filter(|other| close(other.0, point))
                .all(|other| close(other.1, normal))
        );
        assert!((0..3).all(|a| point[a] * normal[a] >= -1e-4), "{normal:?}");
    }
}

#[test]
fn the_first_new_face_keeps_the_old_id() {
    let mut editor = cube();
    subdivide(&mut editor, false);
    let part = &editor.project().parts[0];
    let ids: Vec<u32> = part.faces.iter().map(|f| f.id).collect();
    assert_eq!(ids[..6], [0, 1, 2, 3, 4, 5]);
    assert_eq!(HashSet::<_>::from_iter(ids).len(), 24);
    assert_eq!(part.next_face_id, 24);
}

#[test]
fn flat_splitting_keeps_the_shape() {
    let mut editor = cube();
    subdivide(&mut editor, true);
    let part = &editor.project().parts[0];
    assert_eq!((part.faces.len(), part.vertices.len()), (24, 26));
    assert!((closed_volume(part) - 1.0).abs() < 1e-5);
    assert!(
        part.vertices
            .iter()
            .all(|v| v.iter().any(|c| c.abs() == 0.5))
    );
}

#[test]
fn the_corners_of_an_open_plane_stay_put() {
    let mut editor = editor_with("add_plane", json!({"size": [2, 2]}));
    subdivide(&mut editor, false);
    let part = &editor.project().parts[0];
    assert_eq!((part.faces.len(), part.vertices.len()), (4, 9));
    for corner in [[-1., 0., -1.], [-1., 0., 1.], [1., 0., 1.], [1., 0., -1.]] {
        assert!(part.vertices.contains(&corner), "{:?}", part.vertices);
    }
}

#[test]
fn too_many_faces_are_refused() {
    let mut editor = cube();
    for _ in 0..5 {
        subdivide(&mut editor, true);
    }
    assert_eq!(editor.project().parts[0].faces.len(), 6144);
    refused(
        &mut editor,
        json!({"type": "subdivide_part"}),
        "24576 faces, and 10000 is the most",
    );
}

#[test]
fn a_concave_face_is_not_split_flat() {
    let mut editor = editor_with(
        "add_part",
        json!({
            "vertices": [[0, 0, 0], [0, 0, 2], [1, 0, 1], [2, 0, 2], [2, 0, 0]],
            "faces": [[0, 1, 2, 3, 4]],
        }),
    );
    refused(
        &mut editor,
        json!({"type": "subdivide_part", "flat": true}),
        "concave",
    );
}

#[test]
fn an_edge_of_three_faces_is_refused() {
    let mut editor = editor_with(
        "add_part",
        json!({
            "vertices": [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1]],
            "faces": [[0, 1, 2], [1, 0, 3], [0, 1, 4]],
        }),
    );
    refused(
        &mut editor,
        json!({"type": "subdivide_part"}),
        "more than two faces",
    );
}
