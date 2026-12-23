use ochre_core::{Command, Editor, Project};
use serde_json::{Value, json};

fn commands(values: Value) -> Vec<Command> {
    serde_json::from_value(values).unwrap()
}

fn apply(editor: &mut Editor, values: Value) {
    editor.apply_batch(&commands(values)).unwrap();
}

/// The message of a command that must fail and change nothing.
fn refused(editor: &mut Editor, value: Value) -> String {
    let before = editor.project().clone();
    let command: Command = serde_json::from_value(value).unwrap();
    let message = editor.apply(&command).unwrap_err().to_string();
    assert_eq!(*editor.project(), before);
    message
}

fn bone(name: &str, parent: Option<&str>, head: [f32; 3]) -> Value {
    json!({"type": "add_bone", "name": name, "parent": parent, "head": head})
}

/// An arm of three bones hanging from a shoulder two metres up, and a clip that keys them.
fn arm() -> Editor {
    let mut editor = Editor::default();
    apply(
        &mut editor,
        json!([
            bone("shoulder", None, [0.0, 2.0, 0.0]),
            bone("elbow", Some("shoulder"), [0.0, 1.0, 0.0]),
            bone("wrist", Some("elbow"), [0.0, 0.5, 0.0]),
        ]),
    );
    let mut project = editor.project().clone();
    let key = json!({"time": 0.0, "easing": "linear", "pose": {
        "elbow": {"rotation": [-30.0, 0.0, 0.0], "translation": [0.0, 0.0, 0.0]},
    }});
    project.clips = serde_json::from_value(json!([
        {"name": "wave", "length": 1.0, "loop": true, "keyframes": [key]},
    ]))
    .unwrap();
    Editor::new(project).unwrap()
}

fn parents(project: &Project) -> Vec<(&str, Option<&str>)> {
    let bones = project.skeleton.iter();
    bones
        .map(|b| (b.name.as_str(), b.parent.as_deref()))
        .collect()
}

fn keyed(project: &Project) -> Vec<&str> {
    let pose = &project.clips[0].keyframes[0].pose;
    pose.keys().map(String::as_str).collect()
}

#[test]
fn moving_a_joint_leaves_the_others() {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([{"type": "move_bone", "name": "elbow", "head": [1.0, 1.0, 0.0]}]),
    );
    let heads: Vec<_> = editor.project().skeleton.iter().map(|b| b.head).collect();
    assert_eq!(heads, [[0.0, 2.0, 0.0], [1.0, 1.0, 0.0], [0.0, 0.5, 0.0]]);
}

#[test]
fn a_renamed_bone_keeps_its_children_and_keys() {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([{"type": "rename_bone", "name": "elbow", "new_name": "knob"}]),
    );
    let project = editor.project();
    assert_eq!(
        parents(project),
        [
            ("shoulder", None),
            ("knob", Some("shoulder")),
            ("wrist", Some("knob"))
        ]
    );
    assert_eq!(keyed(project), ["knob"]);

    let taken = json!({"type": "rename_bone", "name": "knob", "new_name": "wrist"});
    assert!(refused(&mut editor, taken).contains("already a bone"));
}

#[test]
fn a_deleted_bone_hands_its_children_to_its_parent() {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([{"type": "delete_bone", "name": "elbow"}]),
    );
    let project = editor.project();
    assert_eq!(
        parents(project),
        [("shoulder", None), ("wrist", Some("shoulder"))]
    );
    assert!(keyed(project).is_empty());
}

#[test]
fn bone_commands_say_which_bones_there_are() {
    let mut editor = arm();
    for value in [
        json!({"type": "move_bone", "name": "tail", "head": [0, 0, 0]}),
        json!({"type": "delete_bone", "name": "tail"}),
        bone("finger", Some("tail"), [0.0; 3]),
    ] {
        let message = refused(&mut editor, value);
        assert!(message.contains("shoulder, elbow, wrist"), "{message}");
    }
    let looped = bone("self", Some("self"), [0.0; 3]);
    assert!(refused(&mut editor, looped).contains("self"));
}
