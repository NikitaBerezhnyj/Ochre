use ochre_core::{Command, Editor, Project, Surface};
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
