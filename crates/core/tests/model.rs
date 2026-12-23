use std::collections::BTreeMap;

use ochre_core::{Bone, BonePose, Clip, Command, Easing, Editor, Keyframe, Project, Transform};
use serde_json::{Value, json};

fn command(value: Value) -> Command {
    serde_json::from_value(value).unwrap()
}

fn add_skin() -> Command {
    command(json!({"type": "add_material", "name": "skin", "color": [1.0, 0.5, 0.25]}))
}

fn add_body() -> Command {
    command(json!({
        "type": "add_part", "name": "body", "material": "skin",
        "vertices": [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]],
        "faces": [[0, 1, 2], [0, 2, 3]]
    }))
}

fn editor() -> Editor {
    let mut editor = Editor::default();
    editor.apply_batch(&[add_skin(), add_body()]).unwrap();
    editor
}

fn rigged() -> Project {
    let mut project = editor().project().clone();
    project.skeleton = vec![
        Bone {
            name: "Hips".into(),
            parent: None,
            head: [0.0, 1.0, 0.0],
        },
        Bone {
            name: "Spine".into(),
            parent: Some("Hips".into()),
            head: [0.0, 1.2, 0.0],
        },
    ];
    project.parts[0].bone = Some("Spine".into());
    let pose = BonePose {
        rotation: [-30.0, 0.0, 0.0],
        translation: [0.0; 3],
    };
    project.clips = vec![Clip {
        name: "walk".into(),
        length: 1.0,
        looping: true,
        keyframes: vec![Keyframe {
            time: 0.5,
            easing: Easing::EaseInOut,
            pose: BTreeMap::from([("Spine".into(), pose)]),
        }],
    }];
    project
}

#[test]
fn project_round_trips_through_json_and_a_file() {
    let project = rigged();
    assert_eq!(Project::from_json(&project.to_json()).unwrap(), project);

    let path = std::env::temp_dir().join(format!("ochre-model-{}.ochre", std::process::id()));
    project.save(&path).unwrap();
    let loaded = Project::load(&path);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(loaded.unwrap(), project);

    let error = Project::load(&path).unwrap_err().to_string();
    assert!(error.contains("cannot read"), "{error}");
}

#[test]
fn loading_rejects_broken_projects_and_says_why() {
    type Break = fn(&mut Project);
    let cases: [(Break, &str); 12] = [
        (|p| p.parts[0].material = "gold".into(), "material 'gold'"),
        (|p| p.parts[0].bone = Some("Tail".into()), "bone 'Tail'"),
        (
            |p| p.skeleton[1].parent = Some("Neck".into()),
            "parent bone 'Neck'",
        ),
        (
            |p| p.skeleton[0].parent = Some("Spine".into()),
            "form a loop",
        ),
        (
            |p| {
                let pose = p.clips[0].keyframes[0].pose["Spine"];
                p.clips[0].keyframes[0].pose.insert("Wing".into(), pose);
            },
            "bone 'Wing'",
        ),
        (|p| p.parts[0].faces[0].vertices[0] = 9, "does not exist"),
        (|p| p.parts[0].faces[0].vertices[0] = 1, "vertex twice"),
        (|p| p.parts[0].faces[1].id = 0, "used twice"),
        (|p| p.parts[0].next_face_id = 1, "next_face_id"),
        (|p| p.materials.push(p.materials[0].clone()), "already"),
        (|p| p.materials[0].roughness = 2.0, "from 0 to 1"),
        (|p| p.version = 2, "version 2"),
    ];
    for (break_it, expected) in cases {
        let mut project = rigged();
        break_it(&mut project);
        let error = Project::from_json(&project.to_json())
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{expected}: {error}");
        assert!(Editor::new(project).is_err());
    }
}

#[test]
fn every_command_can_be_undone_and_redone() {
    let commands = [
        json!({"type": "set_material", "name": "skin", "metallic": 1.0}),
        json!({"type": "rename_material", "name": "skin", "new_name": "hide"}),
        json!({"type": "duplicate_material", "name": "hide", "new_name": "cloth"}),
        json!({"type": "rename_part", "name": "body", "new_name": "torso"}),
        json!({"type": "duplicate_part", "name": "torso", "new_name": "head"}),
        json!({"type": "set_part_transform", "name": "head", "position": [0, 2, 0]}),
        json!({"type": "set_part_material", "name": "head", "material": "cloth"}),
        json!({"type": "delete_part", "name": "torso"}),
        json!({"type": "set_part_material", "name": "head", "material": "hide"}),
        json!({"type": "delete_material", "name": "cloth"}),
    ];
    let mut editor = editor();
    let mut states = vec![editor.project().clone()];
    for value in commands {
        editor.apply(&command(value.clone())).unwrap();
        assert_ne!(editor.project(), states.last().unwrap(), "{value}");
        states.push(editor.project().clone());
    }

    let end = editor.project();
    assert_eq!(end.materials.len(), 1);
    assert_eq!(end.materials[0].name, "hide");
    assert_eq!(end.materials[0].metallic, 1.0);
    assert_eq!(end.materials[0].roughness, 0.8);
    let head = &end.parts[0];
    assert_eq!(
        (head.name.as_str(), head.material.as_str()),
        ("head", "hide")
    );
    assert_eq!(
        head.transform,
        Transform {
            position: [0.0, 2.0, 0.0],
            ..Transform::default()
        }
    );
    assert_eq!(head.faces.iter().map(|f| f.id).collect::<Vec<_>>(), [0, 1]);

    for state in states.iter().rev().skip(1) {
        assert!(editor.undo());
        assert_eq!(editor.project(), state);
    }
    for state in &states[1..] {
        assert!(editor.redo());
        assert_eq!(editor.project(), state);
    }
    assert!(!editor.redo());
}

#[test]
fn a_batch_is_one_step_and_a_new_change_drops_redo() {
    let mut editor = editor();
    assert!(editor.can_undo() && !editor.can_redo());
    assert!(editor.undo());
    assert!(!editor.can_undo() && editor.can_redo());
    assert_eq!(editor.project(), &Project::default());
    assert!(!editor.undo());

    editor.apply_batch(&[]).unwrap();
    assert!(editor.redo(), "an empty batch is not a change");

    assert!(editor.undo());
    editor.apply(&add_skin()).unwrap();
    assert!(!editor.redo());
}

#[test]
fn a_failing_batch_changes_nothing() {
    let mut editor = editor();
    editor
        .apply(&command(json!({"type": "delete_part", "name": "body"})))
        .unwrap();
    let deleted = editor.project().clone();
    assert!(editor.undo());
    let before = editor.project().clone();

    let error = editor
        .apply_batch(&[
            command(json!({"type": "rename_part", "name": "body", "new_name": "torso"})),
            command(json!({"type": "set_part_material", "name": "torso", "material": "gold"})),
        ])
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("command 2 of 2:"), "{error}");
    assert!(error.contains("material 'gold'"), "{error}");
    assert_eq!(editor.project(), &before);

    assert!(editor.redo());
    assert_eq!(editor.project(), &deleted);
    assert!(editor.undo() && editor.undo());
    assert!(!editor.undo());
}

#[test]
fn bad_commands_are_refused() {
    let mut editor = editor();
    let before = editor.project().clone();
    let cases = [
        (
            json!({"type": "delete_material", "name": "skin"}),
            "used by body",
        ),
        (
            json!({"type": "delete_part", "name": "tail"}),
            "no part named 'tail'",
        ),
        (
            json!({"type": "duplicate_part", "name": "body", "new_name": "body"}),
            "already",
        ),
        (
            json!({"type": "rename_part", "name": "body", "new_name": " "}),
            "empty",
        ),
        (
            json!({"type": "set_part_transform", "name": "body", "scale": [1e300, 1, 1]}),
            "finite",
        ),
    ];
    for (value, expected) in cases {
        let error = editor.apply(&command(value)).unwrap_err().to_string();
        assert!(error.contains(expected), "{expected}: {error}");
    }
    assert_eq!(editor.project(), &before);

    let typo = json!({"type": "set_part_transform", "name": "body", "positon": [0, 1, 0]});
    assert!(serde_json::from_value::<Command>(typo).is_err());
}
