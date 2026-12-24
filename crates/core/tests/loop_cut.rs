use std::collections::HashSet;

use ochre_core::{Command, Editor, Part};
use serde_json::{Value, json};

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
    editor_with("add_box", json!({"size": [2, 2, 2]}))
}

fn tube() -> Editor {
    editor_with(
        "add_cylinder",
        json!({"radius": 1, "height": 2, "segments": 8}),
    )
}

fn part(editor: &Editor) -> &Part {
    &editor.project().parts[0]
}

fn cut(edge: Value, cuts: usize) -> Command {
    command(json!({"type": "loop_cut", "name": "shape", "edge": edge, "cuts": cuts}))
}

fn refused(editor: &mut Editor, edge: Value, cuts: usize, expected: &str) {
    let before = editor.project().clone();
    let error = editor.apply(&cut(edge, cuts)).unwrap_err().to_string();
    assert!(error.contains(expected), "{error}");
    assert_eq!(editor.project(), &before);
}

/// An edge of the part with the given end heights, upright or level.
fn edge(part: &Part, level: bool, height: f32) -> [usize; 2] {
    for face in &part.faces {
        let v = &face.vertices;
        for i in 0..v.len() {
            let ends = [v[i], v[(i + 1) % v.len()]];
            let [a, b] = ends.map(|v| part.vertices[v]);
            if level && a[1] == height && b[1] == height {
                return ends;
            }
            if !level && a[1] != b[1] {
                return ends;
            }
        }
    }
    panic!("no such edge");
}

fn directed(part: &Part) -> HashSet<(usize, usize)> {
    let mut found = HashSet::new();
    for face in &part.faces {
        let v = &face.vertices;
        for i in 0..v.len() {
            assert!(found.insert((v[i], v[(i + 1) % v.len()])));
        }
    }
    found
}

fn is_closed(part: &Part) -> bool {
    let edges = directed(part);
    edges.iter().all(|&(a, b)| edges.contains(&(b, a)))
}

/// Of the triangles as the renderers draw them; none may be empty.
fn volume(editor: &Editor) -> f32 {
    let mut volume = 0.0;
    for surface in editor.project().surfaces() {
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|i| surface.points[i]);
            let across: [f32; 3] = std::array::from_fn(|i| {
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                (b[j] - a[j]) * (c[k] - a[k]) - (b[k] - a[k]) * (c[j] - a[j])
            });
            assert!(
                across.iter().map(|c| c * c).sum::<f32>() > 1e-8,
                "face {}",
                surface.face
            );
            volume += (0..3).map(|i| a[i] * across[i]).sum::<f32>() / 6.0;
        }
    }
    volume
}

/// Applies the cut and checks what every cut of a closed part must keep.
fn apply(editor: &mut Editor, edge: Value, cuts: usize) {
    let before = part(editor).clone();
    let size = volume(editor);
    editor.apply(&cut(edge, cuts)).unwrap();
    let after = part(editor);
    assert!(is_closed(after));
    assert!((volume(editor) - size).abs() < 1e-4);
    assert_eq!(after.vertices[..before.vertices.len()], before.vertices[..]);
    let ids: HashSet<_> = after.faces.iter().map(|f| f.id).collect();
    assert_eq!(ids.len(), after.faces.len());
    assert!(before.faces.iter().all(|f| ids.contains(&f.id)));
}

fn sides(part: &Part) -> Vec<usize> {
    let mut sides: Vec<_> = part.faces.iter().map(|f| f.vertices.len()).collect();
    sides.sort_unstable();
    sides
}

#[test]
fn a_box_gets_a_ring_of_faces() {
    let mut editor = cube();
    let upright = edge(part(&editor), false, 0.0);
    apply(&mut editor, json!(upright), 1);
    assert_eq!(part(&editor).faces.len(), 10);
    assert_eq!(part(&editor).vertices.len(), 12);
    assert_eq!(sides(part(&editor)), vec![4; 10]);
    assert!(part(&editor).vertices[8..].iter().all(|v| v[1] == 0.0));
}

#[test]
fn several_cuts_are_evenly_spaced() {
    let mut editor = cube();
    let upright = edge(part(&editor), false, 0.0);
    apply(&mut editor, json!(upright), 3);
    assert_eq!(part(&editor).faces.len(), 18);
    assert_eq!(part(&editor).vertices.len(), 20);
    let mut heights: Vec<f32> = part(&editor).vertices[8..].iter().map(|v| v[1]).collect();
    heights.sort_by(f32::total_cmp);
    heights.dedup();
    assert_eq!(heights, [-0.5, 0.0, 0.5]);
}

#[test]
fn a_cylinder_is_ringed_between_its_caps() {
    let mut editor = tube();
    let upright = edge(part(&editor), false, 0.0);
    apply(&mut editor, json!(upright), 2);
    let mut expected = vec![4; 24];
    expected.extend([8, 8]);
    assert_eq!(sides(part(&editor)), expected);
}

#[test]
fn a_cylinder_cut_from_its_rim_ends_in_the_caps() {
    let mut editor = tube();
    let rim = edge(part(&editor), true, 1.0);
    apply(&mut editor, json!(rim), 2);
    let mut expected = vec![4; 10];
    expected.extend([10, 10]);
    assert_eq!(sides(part(&editor)), expected);
}

#[test]
fn a_ring_ends_at_the_triangles_of_a_sphere() {
    let mut editor = editor_with(
        "add_sphere",
        json!({"radius": 1, "segments": 8, "rings": 4}),
    );
    let level = edge(part(&editor), true, 0.0);
    apply(&mut editor, json!(level), 1);
    // The two bands of quads are each split once, and both pole triangles gain a vertex.
    let mut expected = vec![3; 14];
    expected.extend([4; 2 + 14 + 4]);
    assert_eq!(sides(part(&editor)), expected);
}

#[test]
fn an_open_border_ends_the_ring() {
    let mut editor = editor_with("add_plane", json!({"size": [2, 2]}));
    editor.apply(&cut(json!([0, 1]), 2)).unwrap();
    assert_eq!(part(&editor).faces.len(), 3);
    assert_eq!(part(&editor).vertices.len(), 8);
    directed(part(&editor));
    assert!(
        editor
            .project()
            .surfaces()
            .iter()
            .all(|s| s.normal[1] > 0.99)
    );
}

#[test]
fn an_axis_and_position_pick_the_edge() {
    let mut editor = editor_with("add_box", json!({"size": [4, 2, 2]}));
    apply(&mut editor, json!({"axis": "x", "position": 1.5}), 1);
    assert_eq!(part(&editor).faces.len(), 10);
    assert!(part(&editor).vertices[8..].iter().all(|v| v[0] == 0.0));

    // Now only the edges of one half pass the position.
    apply(&mut editor, json!({"axis": "x", "position": 1.5}), 1);
    assert_eq!(part(&editor).faces.len(), 14);
    assert!(part(&editor).vertices[12..].iter().all(|v| v[0] == 1.0));
}

#[test]
fn one_cut_is_the_default_and_undo_takes_it_back() {
    let mut editor = cube();
    let before = editor.project().clone();
    let plain = json!({"type": "loop_cut", "name": "shape", "edge": {"axis": "y", "position": 0}});
    editor.apply(&command(plain)).unwrap();
    assert_eq!(part(&editor).faces.len(), 10);
    editor.undo();
    assert_eq!(editor.project(), &before);
}

#[test]
fn what_cannot_be_cut_changes_nothing() {
    let mut editor = cube();
    refused(&mut editor, json!([0, 7]), 1, "no edge between");
    refused(&mut editor, json!([0, 99]), 1, "no edge between");
    refused(&mut editor, json!([0, 1]), 0, "at least 1");
    refused(&mut editor, json!([0, 1]), usize::MAX, "fewer cuts");
    refused(
        &mut editor,
        json!({"axis": "y", "position": 5}),
        1,
        "passes 5",
    );

    let mut cone = editor_with("add_cone", json!({"radius": 1, "height": 2, "segments": 6}));
    let slope = edge(part(&cone), false, 0.0);
    refused(&mut cone, json!(slope), 1, "nothing to cut");

    let mut dart = editor_with(
        "add_part",
        json!({"vertices": [[0, 0, 0], [2, 0, 0], [0.5, 0, -0.5], [0, 0, -2]], "faces": [[0, 1, 2, 3]]}),
    );
    refused(&mut dart, json!([0, 1]), 1, "concave");
}
