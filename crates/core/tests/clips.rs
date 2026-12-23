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

fn close(found: [f32; 3], expected: [f32; 3]) {
    let off = (0..3).map(|a| (found[a] - expected[a]).abs());
    assert!(
        off.fold(0.0, f32::max) < 1e-4,
        "{found:?} is not {expected:?}"
    );
}

/// How far a bone is turned about X at each of the times.
fn check(editor: &Editor, bone: &str, expected: &[(f32, f32)]) {
    let clip = &editor.project().clips[0];
    for &(time, x) in expected {
        let pose = clip.pose_at(time);
        let found = pose[bone].rotation;
        assert!(
            (found[0] - x).abs() < 1e-4,
            "{bone} at {time} s: {} is not {x}",
            found[0]
        );
    }
}

/// A walk clip with the given keyframes of the head.
fn nods(looping: bool, easing: &str, keys: &[(f32, f32)]) -> Editor {
    let mut editor = humanoid();
    let mut commands = vec![json!({"type": "set_clip", "name": "walk", "loop": looping})];
    commands.extend(
        keys.iter()
            .map(|&(time, x)| key(time, easing, &[("Head", x)])),
    );
    apply(&mut editor, Value::Array(commands));
    editor
}

#[test]
fn easing_shapes_the_way_to_the_next_keyframe() {
    let keys = [(0.0, 0.0), (1.0, 80.0)];
    let linear = nods(false, "linear", &keys);
    check(&linear, "Head", &[(0.0, 0.0), (0.25, 20.0), (1.0, 80.0)]);
    let eased = nods(false, "ease_in_out", &keys);
    check(
        &eased,
        "Head",
        &[(0.25, 12.5), (0.5, 40.0), (0.75, 67.5), (1.0, 80.0)],
    );
    let step = nods(false, "step", &keys);
    check(&step, "Head", &[(0.25, 0.0), (0.999, 0.0), (1.0, 80.0)]);
}

#[test]
fn a_clip_that_does_not_loop_holds_its_ends() {
    let editor = nods(false, "linear", &[(0.25, 10.0), (0.75, 30.0)]);
    check(
        &editor,
        "Head",
        &[
            (-1.0, 10.0),
            (0.0, 10.0),
            (0.5, 20.0),
            (1.0, 30.0),
            (5.0, 30.0),
        ],
    );
}

#[test]
fn a_loop_goes_from_the_last_keyframe_to_the_first() {
    let editor = nods(true, "linear", &[(0.2, 10.0), (0.6, 70.0)]);
    // From 70 at 0.6 s to 10 at 1.2 s.
    let seam = [(0.7, 60.0), (0.9, 40.0), (0.0, 30.0), (0.1, 20.0)];
    check(&editor, "Head", &seam);
    check(
        &editor,
        "Head",
        &[(1.0, 30.0), (1.4, 40.0), (-0.1, 40.0), (2.9, 40.0)],
    );
    check(&editor, "Head", &[(-1e-9, 30.0)]);

    let ends = nods(true, "linear", &[(0.0, 0.0), (1.0, 40.0)]);
    check(
        &ends,
        "Head",
        &[(0.0, 0.0), (0.5, 20.0), (1.0, 0.0), (1.5, 20.0)],
    );
    let end = nods(true, "linear", &[(1.0, 40.0)]);
    check(&end, "Head", &[(0.0, 40.0), (0.5, 40.0)]);
}

#[test]
fn each_bone_moves_between_the_keyframes_that_key_it() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([
            key(0.0, "linear", &[("Head", 0.0), ("Neck", 10.0)]),
            key(0.25, "step", &[("Neck", 20.0)]),
            key(0.5, "linear", &[("Head", 40.0)]),
        ]),
    );
    check(&editor, "Head", &[(0.25, 20.0), (0.75, 20.0)]);
    // Held from 0.25 s, all the way round to the neck's first keyframe.
    check(&editor, "Neck", &[(0.125, 15.0), (0.5, 20.0), (0.99, 20.0)]);
    let pose = editor.project().clips[0].pose_at(0.3);
    assert_eq!(pose.keys().collect::<Vec<_>>(), ["Head", "Neck"]);
    assert!(humanoid().project().clips[0].pose_at(0.3).is_empty());
}

#[test]
fn a_movement_between_keyframes_is_sampled_too() {
    let mut editor = humanoid();
    let pose = |y: f32| json!({"Hips": {"translation": [0.0, y, 0.0]}});
    apply(
        &mut editor,
        json!([
            {"type": "set_keyframe", "clip": "walk", "time": 0.0, "pose": pose(0.0)},
            {"type": "set_keyframe", "clip": "walk", "time": 0.5, "pose": pose(0.2)},
        ]),
    );
    let pose = editor.project().clips[0].pose_at(0.75);
    close(pose["Hips"].translation, [0.0, 0.1, 0.0]);
    close(pose["Hips"].rotation, [0.0; 3]);
}

/// A pose with something in every number, on bones of both sides and the middle.
fn lopsided() -> Value {
    let bone = |r: [f32; 3], t: [f32; 3]| json!({"rotation": r, "translation": t});
    json!({
        "Hips": bone([5.0, 10.0, 15.0], [0.1, 0.2, 0.3]),
        "Chest": bone([0.0, 20.0, -10.0], [0.0; 3]),
        "UpperArm_L": bone([-40.0, 25.0, 70.0], [0.05, 0.0, 0.0]),
        "LowerArm_L": bone([-30.0, 0.0, 0.0], [0.0; 3]),
        "UpperLeg_R": bone([35.0, -15.0, 5.0], [0.0; 3]),
    })
}

fn mirror(time: f32, new_time: Option<f32>) -> Value {
    json!({"type": "mirror_keyframe", "clip": "walk", "time": time, "new_time": new_time})
}

#[test]
fn a_mirrored_keyframe_swaps_left_and_right() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([
            {"type": "set_keyframe", "clip": "walk", "time": 0.0, "easing": "ease_in_out",
             "pose": lopsided()},
            mirror(0.0, Some(0.5)),
        ]),
    );
    let keys = &editor.project().clips[0].keyframes;
    assert_eq!(keys[1].easing, Easing::EaseInOut);
    let pose = &keys[1].pose;
    assert_eq!(
        pose.keys().collect::<Vec<_>>(),
        ["Chest", "Hips", "LowerArm_R", "UpperArm_R", "UpperLeg_L"]
    );
    close(pose["Hips"].rotation, [5.0, -10.0, -15.0]);
    close(pose["Hips"].translation, [-0.1, 0.2, 0.3]);
    close(pose["UpperArm_R"].rotation, [-40.0, -25.0, -70.0]);
    close(pose["UpperArm_R"].translation, [-0.05, 0.0, 0.0]);
    close(pose["UpperLeg_L"].rotation, [35.0, 15.0, -5.0]);

    // Twice is where it started, in place or not.
    let original = keys[0].pose.clone();
    apply(&mut editor, json!([mirror(0.5, None)]));
    assert_eq!(editor.project().clips[0].keyframes[1].pose, original);
    assert_eq!(times(editor.project()), [0.0, 0.5]);

    assert!(refused(&mut editor, mirror(0.25, None)).contains("at 0, 0.5 s"));
    assert!(refused(&mut editor, mirror(0.0, Some(2.0))).contains("outside"));
}

#[test]
fn a_mirrored_pose_puts_every_joint_in_the_mirror_place() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([{"type": "set_keyframe", "clip": "walk", "time": 0.0, "pose": lopsided()}]),
    );
    let project = editor.project();
    let pose = project.clips[0].pose_at(0.0);
    let posed = project.posed_heads(&pose);
    let mirrored = project.posed_heads(&project.mirrored_pose(&pose));
    for (bone, head) in project.skeleton.iter().zip(&mirrored) {
        let other = match bone.name.split_once('_') {
            Some((stem, "L")) => format!("{stem}_R"),
            Some((stem, _)) => format!("{stem}_L"),
            None => bone.name.clone(),
        };
        let index = project.skeleton.iter().position(|b| b.name == other);
        let [x, y, z] = posed[index.unwrap()];
        close(*head, [-x, y, z]);
    }
}

#[test]
fn a_bone_without_a_counterpart_mirrors_onto_itself() {
    let mut editor = humanoid();
    apply(
        &mut editor,
        json!([
            {"type": "delete_bone", "name": "Hand_R"},
            key(0.0, "linear", &[("Hand_L", 10.0)]),
            mirror(0.0, None),
        ]),
    );
    check(&editor, "Hand_L", &[(0.0, 10.0)]);
}
