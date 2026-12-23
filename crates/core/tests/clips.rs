use ochre_core::{Command, Easing, Editor, Project};
use serde_json::{Value, json};

fn apply(editor: &mut Editor, values: Value) {
    let commands: Vec<Command> = serde_json::from_value(values).unwrap();
    editor.apply_batch(&commands).unwrap();
}

/// The message of a command that must fail and change nothing.
fn refused(editor: &mut Editor, value: Value) -> String {
    let before = editor.project().clone();
    let command: Command = serde_json::from_value(value).unwrap();
    let message = editor.apply(&command).unwrap_err().to_string();
    assert_eq!(*editor.project(), before);
    message
}

/// A humanoid two metres tall with a looping clip of one second.
fn humanoid() -> Editor {
    let mut editor = Editor::default();
    apply(
        &mut editor,
        json!([
            {"type": "add_skeleton", "preset": "humanoid", "height": 2.0},
            {"type": "add_clip", "name": "walk", "length": 1.0, "loop": true},
        ]),
    );
    editor
}

/// A keyframe that turns bones about X.
fn key(time: f32, easing: &str, bones: &[(&str, f32)]) -> Value {
    let pose: serde_json::Map<_, _> = bones
        .iter()
        .map(|&(bone, x)| (bone.to_owned(), json!({"rotation": [x, 0.0, 0.0]})))
        .collect();
    json!({"type": "set_keyframe", "clip": "walk", "time": time, "easing": easing, "pose": pose})
}

fn times(project: &Project) -> Vec<f32> {
    project.clips[0].keyframes.iter().map(|k| k.time).collect()
}

#[test]
fn clips_are_added_changed_renamed_and_deleted() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([
            {"type": "add_clip", "name": "wave", "length": 2.0},
            {"type": "set_clip", "name": "walk", "length": 1.5},
            {"type": "rename_clip", "name": "walk", "new_name": "run"},
        ]),
    );
    let clips = &editor.project().clips;
    assert_eq!((clips[0].name.as_str(), clips[0].length), ("run", 1.5));
    assert!(clips[0].looping && !clips[1].looping);
    apply(
        &mut editor,
        json!([
            {"type": "set_clip", "name": "run", "loop": false},
            {"type": "delete_clip", "name": "wave"},
        ]),
    );
    let clips = &editor.project().clips;
    assert_eq!(clips.len(), 1);
    assert!(!clips[0].looping && clips[0].length == 1.5);

    let taken = json!({"type": "add_clip", "name": "run", "length": 1.0});
    assert!(refused(&mut editor, taken).contains("already a clip"));
    let empty = json!({"type": "add_clip", "name": "idle", "length": 0.0});
    assert!(refused(&mut editor, empty).contains("more than 0"));
    let missing = json!({"type": "delete_clip", "name": "walk"});
    assert!(refused(&mut editor, missing).contains("use one of: run"));
}

#[test]
fn keyframes_stay_in_order_of_time() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([
            key(0.5, "linear", &[("Head", 10.0)]),
            key(0.0, "linear", &[("Head", 0.0)]),
            key(1.0, "step", &[("Head", 0.0)]),
            key(0.5, "ease_in_out", &[("Neck", 5.0)]),
        ]),
    );
    let project = editor.project();
    assert_eq!(times(project), [0.0, 0.5, 1.0]);
    let replaced = &project.clips[0].keyframes[1];
    assert_eq!(replaced.easing, Easing::EaseInOut);
    assert_eq!(replaced.pose.keys().collect::<Vec<_>>(), ["Neck"]);

    apply(
        &mut editor,
        json!([
            {"type": "move_keyframe", "clip": "walk", "time": 0.0, "new_time": 0.75},
            {"type": "delete_keyframe", "clip": "walk", "time": 1.0},
        ]),
    );
    assert_eq!(times(editor.project()), [0.5, 0.75]);
    assert!(editor.undo());
    assert_eq!(times(editor.project()), [0.0, 0.5, 1.0]);
    let project = editor.project();
    assert_eq!(&Project::from_json(&project.to_json()).unwrap(), project);
}

#[test]
fn keyframe_commands_refuse_what_cannot_be() {
    let mut editor = humanoid();
    let none = json!({"type": "delete_keyframe", "clip": "walk", "time": 0.5});
    assert!(refused(&mut editor, none.clone()).contains("set_keyframe"));
    apply(
        &mut editor,
        json!([key(0.0, "linear", &[]), key(0.75, "linear", &[])]),
    );
    assert!(refused(&mut editor, none).contains("at 0, 0.75 s"));
    let onto = json!({"type": "move_keyframe", "clip": "walk", "time": 0.0, "new_time": 0.75});
    assert!(refused(&mut editor, onto).contains("already has a keyframe"));
    for late in [
        key(1.5, "linear", &[]),
        key(-0.5, "linear", &[]),
        json!({"type": "set_clip", "name": "walk", "length": 0.5}),
    ] {
        assert!(refused(&mut editor, late).contains("outside"));
    }
    let tail = key(0.5, "linear", &[("Tail", 1.0)]);
    assert!(refused(&mut editor, tail).contains("Hips"));
}
