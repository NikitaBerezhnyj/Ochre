use ochre_core::{BonePose, Command, Editor, Pose, Project};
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

fn preset(name: &str, height: f32) -> Project {
    let mut editor = Editor::default();
    apply(
        &mut editor,
        json!([{"type": "add_skeleton", "preset": name, "height": height}]),
    );
    editor.project().clone()
}

fn head(project: &Project, name: &str) -> [f32; 3] {
    let found = project.skeleton.iter().find(|b| b.name == name);
    found.unwrap_or_else(|| panic!("no bone {name}")).head
}

fn close(found: [f32; 3], expected: [f32; 3]) {
    let off = (0..3).map(|a| (found[a] - expected[a]).abs());
    assert!(
        off.fold(0.0, f32::max) < 1e-5,
        "{found:?} is not {expected:?}"
    );
}

#[test]
fn a_humanoid_has_the_bones_of_the_specification_at_any_height() {
    let small = preset("humanoid", 1.0);
    let tall = preset("humanoid", 2.0);
    let mut expected: Vec<String> = ["Hips", "Spine", "Chest", "Neck", "Head"]
        .map(str::to_owned)
        .into();
    for limb in [
        "UpperArm", "LowerArm", "Hand", "UpperLeg", "LowerLeg", "Foot",
    ] {
        expected.extend([format!("{limb}_L"), format!("{limb}_R")]);
    }
    expected.sort();
    let mut names: Vec<_> = tall.skeleton.iter().map(|b| b.name.clone()).collect();
    names.sort();
    assert_eq!(names, expected);

    for bone in &small.skeleton {
        close(head(&tall, &bone.name), bone.head.map(|c| c * 2.0));
        assert!(bone.head[1] > 0.0 && bone.head[1] < 1.0, "{}", bone.name);
        if let Some(stem) = bone.name.strip_suffix("_L") {
            let [x, y, z] = bone.head;
            assert!(x > 0.0, "the model's left is +X");
            close(head(&small, &format!("{stem}_R")), [-x, y, z]);
        }
    }
    let parent = |name: &str| {
        let bone = tall.skeleton.iter().find(|b| b.name == name).unwrap();
        bone.parent.clone()
    };
    assert_eq!(parent("Hips"), None);
    assert_eq!(parent("UpperArm_R").as_deref(), Some("Chest"));
    assert_eq!(parent("Foot_R").as_deref(), Some("LowerLeg_R"));
}

#[test]
fn a_quadruped_stands_on_four_legs_facing_front() {
    let small = preset("quadruped", 0.5);
    let tall = preset("quadruped", 1.5);
    assert_eq!(small.skeleton.len(), 18);
    for bone in &small.skeleton {
        close(head(&tall, &bone.name), bone.head.map(|c| c * 3.0));
        if let Some(stem) = bone.name.strip_suffix("_L") {
            let [x, y, z] = bone.head;
            close(head(&small, &format!("{stem}_R")), [-x, y, z]);
        }
    }
    assert!(head(&tall, "Head")[2] > head(&tall, "Hips")[2]);
    assert!(head(&tall, "FrontFoot_L")[2] > 0.0);
    assert!(head(&tall, "BackFoot_L")[2] < 0.0);
}

#[test]
fn a_skeleton_needs_a_height_and_an_empty_project() {
    let mut editor = arm();
    let again = json!({"type": "add_skeleton", "preset": "humanoid", "height": 1.8});
    assert!(refused(&mut editor, again.clone()).contains("already has bones"));
    let flat = json!({"type": "add_skeleton", "preset": "humanoid", "height": 0.0});
    assert!(refused(&mut Editor::default(), flat).contains("height"));
}

/// Adds a small box bound to a bone, centred on `position`.
fn bound_box(name: &str, bone: Option<&str>, position: [f32; 3]) -> [Value; 2] {
    [
        json!({"type": "add_box", "name": name, "material": "skin",
               "size": [0.2, 0.2, 0.2], "position": position}),
        json!({"type": "set_part_bone", "name": name, "bone": bone}),
    ]
}

fn skin() -> Value {
    json!({"type": "add_material", "name": "skin", "color": [1, 1, 1]})
}

#[test]
fn a_part_is_bound_unbound_and_follows_its_bone() {
    let mut editor = arm();
    let [add, bind] = bound_box("hand", Some("wrist"), [0.0, 0.4, 0.0]);
    apply(&mut editor, json!([skin(), add, bind]));
    let bone = |editor: &Editor| editor.project().parts[0].bone.clone();
    assert_eq!(bone(&editor).as_deref(), Some("wrist"));

    let missing = json!({"type": "set_part_bone", "name": "hand", "bone": "tail"});
    assert!(refused(&mut editor, missing).contains("shoulder, elbow, wrist"));

    apply(
        &mut editor,
        json!([{"type": "rename_bone", "name": "wrist", "new_name": "paw"}]),
    );
    assert_eq!(bone(&editor).as_deref(), Some("paw"));
    apply(&mut editor, json!([{"type": "delete_bone", "name": "paw"}]));
    assert_eq!(bone(&editor).as_deref(), Some("elbow"));
    apply(
        &mut editor,
        json!([{"type": "set_part_bone", "name": "hand"}]),
    );
    assert_eq!(bone(&editor), None);
}

fn turned(bones: &[(&str, [f32; 3])]) -> Pose {
    let pose = |rotation| BonePose {
        rotation,
        translation: [0.0; 3],
    };
    bones
        .iter()
        .map(|&(name, rotation)| (name.to_owned(), pose(rotation)))
        .collect()
}

/// The middle of a part in a pose.
fn middle(project: &Project, pose: &Pose, part: &str) -> [f32; 3] {
    let surfaces = project.posed_surfaces(pose);
    let points: Vec<_> = surfaces
        .iter()
        .filter(|s| s.part == part)
        .flat_map(|s| &s.points)
        .collect();
    std::array::from_fn(|a| points.iter().map(|p| p[a]).sum::<f32>() / points.len() as f32)
}

/// The arm with a box on each bone and one bound to nothing.
fn fleshed() -> Project {
    let mut editor = arm();
    let parts = [
        bound_box("upper", Some("shoulder"), [0.0, 1.5, 0.0]),
        bound_box("lower", Some("elbow"), [0.0, 0.75, 0.0]),
        bound_box("hand", Some("wrist"), [0.0, 0.25, 0.0]),
        bound_box("post", None, [0.0, 0.25, 0.0]),
    ];
    let mut all = vec![skin()];
    all.extend(parts.into_iter().flatten());
    apply(&mut editor, Value::Array(all));
    editor.project().clone()
}

#[test]
fn a_limb_turned_back_about_x_swings_forward() {
    let project = fleshed();
    let pose = turned(&[("shoulder", [-90.0, 0.0, 0.0])]);
    close(middle(&project, &pose, "upper"), [0.0, 2.0, 0.5]);
    close(middle(&project, &pose, "lower"), [0.0, 2.0, 1.25]);
    close(middle(&project, &pose, "hand"), [0.0, 2.0, 1.75]);
    close(middle(&project, &pose, "post"), [0.0, 0.25, 0.0]);
    let heads = project.posed_heads(&pose);
    close(heads[0], [0.0, 2.0, 0.0]);
    close(heads[1], [0.0, 2.0, 1.0]);
    close(heads[2], [0.0, 2.0, 1.5]);
}

#[test]
fn a_bone_turns_about_its_own_joint_and_only_moves_what_hangs_below() {
    let project = fleshed();
    let pose = turned(&[("elbow", [0.0, 0.0, 90.0])]);
    close(middle(&project, &pose, "upper"), [0.0, 1.5, 0.0]);
    close(middle(&project, &pose, "lower"), [0.25, 1.0, 0.0]);
    close(middle(&project, &pose, "hand"), [0.75, 1.0, 0.0]);
}

#[test]
fn a_child_turns_about_the_axes_of_its_turned_parent() {
    let project = fleshed();
    // The elbow's X stays the parent's X, which the shoulder has turned onto Y.
    let pose = turned(&[("shoulder", [0.0, 0.0, 90.0]), ("elbow", [-90.0, 0.0, 0.0])]);
    close(middle(&project, &pose, "upper"), [0.5, 2.0, 0.0]);
    close(middle(&project, &pose, "lower"), [1.0, 2.0, 0.25]);
    close(middle(&project, &pose, "hand"), [1.0, 2.0, 0.75]);
}

#[test]
fn a_rotation_goes_about_x_then_y_then_z() {
    let project = fleshed();
    // Hanging down, then forward about X, to the left about Y and straight up about Z.
    let pose = turned(&[("shoulder", [-90.0, 90.0, 90.0])]);
    close(middle(&project, &pose, "upper"), [0.0, 2.5, 0.0]);
}

#[test]
fn a_bone_moves_along_the_axes_of_its_parent() {
    let project = fleshed();
    let mut pose = turned(&[("shoulder", [0.0, 0.0, 90.0])]);
    pose.insert(
        "elbow".into(),
        BonePose {
            rotation: [0.0; 3],
            translation: [0.0, 0.0, 0.3],
        },
    );
    pose.extend(turned(&[("wrist", [0.0; 3])]));
    close(middle(&project, &pose, "hand"), [1.75, 2.0, 0.3]);
    pose.get_mut("elbow").unwrap().translation = [0.2, 0.0, 0.0];
    close(middle(&project, &pose, "hand"), [1.75, 2.2, 0.0]);
}

#[test]
fn bones_may_be_listed_before_their_parents_but_never_in_a_loop() {
    let mut project = fleshed();
    project.skeleton.reverse();
    let pose = turned(&[("shoulder", [-90.0, 0.0, 0.0])]);
    close(middle(&project, &pose, "hand"), [0.0, 2.0, 1.75]);
    close(project.posed_heads(&pose)[0], [0.0, 2.0, 1.5]);

    project.skeleton[2].parent = Some("wrist".into());
    let message = Editor::new(project).unwrap_err().to_string();
    assert!(message.contains("loop"), "{message}");
}

#[test]
fn at_rest_nothing_moves() {
    let project = fleshed();
    let unbound = {
        let mut project = project.clone();
        project.parts.iter_mut().for_each(|p| p.bone = None);
        project
    };
    assert_eq!(project.surfaces(), unbound.surfaces());
}

#[test]
fn a_bone_matrix_carries_a_part_to_where_the_pose_puts_it() {
    let project = fleshed();
    let pose = turned(&[("shoulder", [0.0, 0.0, 90.0]), ("elbow", [-90.0, 0.0, 0.0])]);
    let elbow = project.skeleton.iter().position(|b| b.name == "elbow");
    let m = project.posed_matrices(&pose)[elbow.unwrap()];
    let p = middle(&project, &Pose::new(), "lower");
    let carried =
        std::array::from_fn(|a| m[a] * p[0] + m[4 + a] * p[1] + m[8 + a] * p[2] + m[12 + a]);
    close(carried, middle(&project, &pose, "lower"));
}
