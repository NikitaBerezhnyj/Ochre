use ochre_core::{Command, Editor, Project};
use serde_json::{Value, json};

fn command(value: Value) -> Command {
    serde_json::from_value(value).unwrap()
}

fn apply(editor: &mut Editor, value: Value) {
    editor.apply(&command(value)).unwrap();
}

/// A red box, turned, painted, smooth and on a bone, so that all of that has to travel.
fn model() -> Editor {
    let mut editor = Editor::default();
    for value in [
        json!({"type": "add_material", "name": "red", "color": [1.0, 0.0, 0.0]}),
        json!({"type": "add_box", "name": "body", "material": "red", "size": [1.0, 2.0, 3.0],
               "position": [1.0, 0.5, -0.5]}),
        json!({"type": "set_part_transform", "name": "body", "rotation": [20.0, 35.0, 50.0],
               "scale": [1.0, 1.5, 0.5]}),
        json!({"type": "add_bone", "name": "root", "head": [0.0, 0.0, 0.0]}),
        json!({"type": "set_part_bone", "name": "body", "bone": "root"}),
    ] {
        apply(&mut editor, value);
    }
    editor
}

fn insert(name: &str, source: &Project, position: [f32; 3], rotation: [f32; 3]) -> Value {
    json!({"type": "insert_project", "name": name, "data": source.to_json(),
           "position": position, "rotation": rotation})
}

#[test]
fn a_part_joins_and_leaves_a_group() {
    let mut editor = model();
    assert!(!editor.project().to_json().contains("group"));
    apply(
        &mut editor,
        json!({"type": "set_part_group", "name": "body", "group": "crab"}),
    );
    assert_eq!(editor.project().parts[0].group.as_deref(), Some("crab"));
    let saved = Project::from_json(&editor.project().to_json()).unwrap();
    assert_eq!(&saved, editor.project());
    apply(
        &mut editor,
        json!({"type": "duplicate_part", "name": "body", "new_name": "body 2"}),
    );
    assert_eq!(editor.project().parts[1].group.as_deref(), Some("crab"));
    apply(
        &mut editor,
        json!({"type": "set_part_group", "name": "body"}),
    );
    assert_eq!(editor.project().parts[0].group, None);
    let blank = command(json!({"type": "set_part_group", "name": "body", "group": " "}));
    assert!(editor.apply(&blank).is_err());
}

#[test]
fn an_inserted_model_arrives_as_a_static_group_and_can_arrive_twice() {
    let source = model();
    let mut scene = Editor::default();
    apply(
        &mut scene,
        insert("a", source.project(), [0.0; 3], [0.0; 3]),
    );
    apply(
        &mut scene,
        insert("b", source.project(), [5.0, 0.0, 0.0], [0.0; 3]),
    );
    let project = scene.project();
    let parts: Vec<_> = project
        .parts
        .iter()
        .map(|p| (p.name.as_str(), p.group.as_deref(), p.bone.as_deref()))
        .collect();
    assert_eq!(
        parts,
        [("a body", Some("a"), None), ("b body", Some("b"), None)]
    );
    assert_eq!(project.materials.len(), 1);
    assert!(project.skeleton.is_empty());
    assert_eq!(project.parts[1].transform.position, [6.0, 0.5, -0.5]);
    assert_eq!(project.parts[1].transform.rotation, [20.0, 35.0, 50.0]);

    let again = command(insert("a", source.project(), [0.0; 3], [0.0; 3]));
    let error = scene.apply(&again).unwrap_err().to_string();
    assert!(error.contains("group named 'a'"), "{error}");
    let empty = command(insert("c", &Project::default(), [0.0; 3], [0.0; 3]));
    assert!(scene.apply(&empty).is_err());
}

#[test]
fn a_material_that_differs_is_brought_under_the_group_name() {
    let source = model();
    let mut scene = Editor::default();
    apply(
        &mut scene,
        json!({"type": "add_material", "name": "red", "color": [0.5, 0.0, 0.0]}),
    );
    apply(
        &mut scene,
        insert("a", source.project(), [0.0; 3], [0.0; 3]),
    );
    assert_eq!(scene.project().parts[0].material, "a red");
    assert_eq!(scene.project().materials.len(), 2);
}

#[test]
fn a_turned_model_keeps_its_shape() {
    let source = model();
    for rotation in [[0.0, 90.0, 0.0], [10.0, -70.0, 130.0], [0.0, 55.0, 0.0]] {
        let mut scene = Editor::default();
        apply(
            &mut scene,
            insert("a", source.project(), [1.0, 2.0, 3.0], rotation),
        );
        let before = source.project().surfaces();
        let after = scene.project().surfaces();
        for (old, new) in before.iter().zip(&after) {
            for (&point, &moved) in old.points.iter().zip(&new.points) {
                let mut expected = point;
                // About X, then Y, then Z.
                for (axis, degrees) in rotation.iter().enumerate() {
                    let (sin, cos) = f32::to_radians(*degrees).sin_cos();
                    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                    (expected[a], expected[b]) = (
                        expected[a] * cos - expected[b] * sin,
                        expected[a] * sin + expected[b] * cos,
                    );
                }
                for (axis, offset) in [1.0, 2.0, 3.0].iter().enumerate() {
                    let error = (moved[axis] - expected[axis] - offset).abs();
                    assert!(error < 1e-4, "{rotation:?}: {moved:?} is not {expected:?}");
                }
            }
        }
    }
}

#[test]
fn a_part_turned_straight_up_survives_insertion() {
    let mut source = model();
    apply(
        &mut source,
        json!({"type": "set_part_transform", "name": "body", "rotation": [30.0, 45.0, 0.0]}),
    );
    let mut scene = Editor::default();
    apply(
        &mut scene,
        insert("a", source.project(), [0.0; 3], [0.0, 45.0, 0.0]),
    );
    let [x, y, z] = scene.project().parts[0].transform.rotation;
    assert!(
        (x - 30.0).abs() < 0.1 && (y - 90.0).abs() < 0.1 && z == 0.0,
        "{x} {y} {z}"
    );
}

#[test]
fn pictures_travel_with_the_paint_that_shows_them() {
    // A single white pixel.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/5+hHgAHggJ/PchI7wAAAABJRU5ErkJggg==";
    let mut source = model();
    for value in [
        json!({"type": "add_picture", "name": "logo", "data": png}),
        json!({"type": "add_picture", "name": "unused", "data": png}),
        json!({"type": "paint_picture", "name": "body", "picture": "logo", "width": 0.5}),
    ] {
        apply(&mut source, value);
    }
    let mut scene = Editor::default();
    apply(
        &mut scene,
        insert("a", source.project(), [0.0; 3], [0.0; 3]),
    );
    let pictures: Vec<_> = scene.project().pictures.iter().map(|p| &p.name).collect();
    assert_eq!(pictures, ["logo"]);
    assert_eq!(
        scene.project().parts[0].paint,
        source.project().parts[0].paint
    );
}
