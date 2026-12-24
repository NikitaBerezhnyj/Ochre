use ochre_core::{BonePose, Command, Editor, Part, Pose, Project};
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

/// An arm hanging from a shoulder two metres up: a square tube 1.5 m long, bones at its
/// top, one metre down and half a metre further.
fn arm() -> Editor {
    let bone = |name: &str, parent: Option<&str>, y: f32| json!({"type": "add_bone", "name": name, "parent": parent, "head": [0.0, y, 0.0]});
    let mut editor = Editor::default();
    apply(
        &mut editor,
        json!([
            {"type": "add_material", "name": "skin", "color": [0.8, 0.6, 0.5]},
            bone("upper_L", None, 2.0),
            bone("lower_L", Some("upper_L"), 1.0),
            bone("hand_L", Some("lower_L"), 0.5),
            {"type": "add_box", "name": "arm", "material": "skin",
             "size": [0.12, 1.5, 0.12], "position": [0.0, 1.25, 0.0]},
        ]),
    );
    editor
}

/// The arm with a ring every tenth of a metre, bending at the elbow.
fn bent_arm() -> Editor {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([
            {"type": "loop_cut", "name": "arm", "edge": {"axis": "y", "position": 0.0}, "cuts": 14},
            {"type": "bend_part", "name": "arm", "bones": ["upper_L", "lower_L"], "blend": 0.4},
        ]),
    );
    editor
}

fn part(editor: &Editor) -> &Part {
    editor.project().part("arm").unwrap()
}

fn elbow(degrees: f32) -> Pose {
    let turned = BonePose {
        rotation: [degrees, 0.0, 0.0],
        ..BonePose::default()
    };
    [("lower_L".to_owned(), turned)].into()
}

fn points(project: &Project, pose: &Pose) -> Vec<[f32; 3]> {
    let surfaces = project.posed_surfaces(pose);
    surfaces.iter().flat_map(|s| s.points.clone()).collect()
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
}

/// What every operation must leave behind.
fn sound(part: &Part) {
    assert_eq!(part.weights.len(), part.vertices.len());
    for weights in &part.weights {
        assert!((1..=4).contains(&weights.len()), "{weights:?}");
        assert!(weights.values().all(|&w| w > 0.0), "{weights:?}");
        assert!(
            (weights.values().sum::<f32>() - 1.0).abs() < 1e-4,
            "{weights:?}"
        );
    }
}

/// The height of a vertex of the arm in the model.
fn height(part: &Part, vertex: usize) -> f32 {
    part.vertices[vertex][1] + part.transform.position[1]
}

#[test]
fn parts_are_bound_rigidly_until_told_to_bend() {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([{"type": "set_part_bone", "name": "arm", "bone": "lower_L"}]),
    );
    assert!(part(&editor).weights.is_empty());
    assert!(!editor.project().to_json().contains("weights"));
}

#[test]
fn the_weight_passes_smoothly_across_the_joint() {
    let editor = bent_arm();
    let part = part(&editor);
    sound(part);
    assert_eq!(part.bone.as_deref(), Some("upper_L"));
    let lower = |v: usize| part.weights[v].get("lower_L").copied().unwrap_or(0.0);
    let mut by_height: Vec<_> = (0..part.vertices.len())
        .map(|v| (height(part, v), lower(v)))
        .collect();
    by_height.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert!(by_height.windows(2).all(|w| w[1].1 >= w[0].1 - 1e-4));
    for &(y, weight) in &by_height {
        if y > 1.2 - 1e-4 {
            assert_eq!(weight, 0.0, "at {y}");
        } else if y < 0.8 + 1e-4 {
            assert!((weight - 1.0).abs() < 1e-4, "at {y}");
        } else if (y - 1.0).abs() < 1e-4 {
            assert!((weight - 0.5).abs() < 1e-4);
        }
    }
}

#[test]
fn a_bent_elbow_moves_each_vertex_by_its_weights() {
    let editor = bent_arm();
    let project = editor.project();
    let rest = points(project, &Pose::new());
    let posed = points(project, &elbow(-90.0));
    for (&from, &to) in rest.iter().zip(&posed) {
        let [x, y, z] = from;
        // A quarter turn forward about the elbow, at height 1.
        let carried = [x, 1.0 + z, 1.0 - y];
        let share = ((1.2 - y) / 0.4).clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        let expected = std::array::from_fn(|a| from[a] + (carried[a] - from[a]) * share);
        assert!(close(to, expected), "{from:?} went to {to:?}");
    }
}

#[test]
fn a_bent_limb_has_no_gap_or_hard_fold() {
    let mut editor = arm();
    apply(
        &mut editor,
        json!([
            {"type": "loop_cut", "name": "arm", "edge": {"axis": "y", "position": 0.0}, "cuts": 29},
            {"type": "bend_part", "name": "arm", "bones": ["upper_L", "lower_L"]},
        ]),
    );
    let part = part(&editor);
    // The outside of the elbow up to a right angle, the inside, where the skin bunches
    // up, up to a common bend of the arm.
    for (side, degrees, sharpest) in [(-1.0, -90.0, 45f32), (1.0, -45.0, 45.0)] {
        let surfaces = editor.project().posed_surfaces(&elbow(degrees));
        // Faces that shared a vertex still meet there.
        for a in &surfaces {
            for b in &surfaces {
                for (i, v) in a.vertices.iter().enumerate() {
                    if let Some(j) = b.vertices.iter().position(|w| w == v) {
                        assert!(close(a.points[i], b.points[j]));
                    }
                }
            }
        }
        let strip: Vec<_> = surfaces
            .iter()
            .filter(|s| s.vertices.iter().all(|&v| part.vertices[v][2] * side > 0.0))
            .collect();
        assert_eq!(strip.len(), 30);
        for a in &strip {
            for b in &strip {
                if a.vertices.iter().filter(|v| b.vertices.contains(v)).count() == 2 {
                    let cos: f32 = (0..3).map(|i| a.normal[i] * b.normal[i]).sum();
                    assert!(cos > sharpest.to_radians().cos(), "{} {}", a.face, b.face);
                }
            }
        }
    }
}

#[test]
fn a_part_without_rings_at_a_joint_is_told_to_cut_them() {
    let mut editor = arm();
    let message = refused(
        &mut editor,
        json!({"type": "bend_part", "name": "arm", "bones": ["upper_L", "lower_L"]}),
    );
    assert!(message.contains("loop_cut"), "{message}");
}

#[test]
fn only_a_chain_of_bones_is_accepted() {
    let mut editor = arm();
    for bones in [
        json!(["upper_L"]),
        json!(["lower_L", "upper_L"]),
        json!(["upper_L", "hand_L"]),
        json!(["upper_L", "nobody"]),
    ] {
        refused(
            &mut editor,
            json!({"type": "bend_part", "name": "arm", "bones": bones}),
        );
    }
    refused(
        &mut editor,
        json!({"type": "bend_part", "name": "arm", "bones": ["upper_L", "lower_L"], "blend": 0}),
    );
}

#[test]
fn mesh_operations_give_new_vertices_weights() {
    for operation in [
        json!({"type": "extrude_faces", "name": "arm", "faces": "+z", "distance": 0.1}),
        json!({"type": "inset_faces", "name": "arm", "faces": "+z", "amount": 0.02}),
        json!({"type": "delete_faces", "name": "arm", "faces": "+y"}),
        json!({"type": "subdivide_part", "name": "arm"}),
        json!({"type": "subdivide_part", "name": "arm", "flat": true}),
        json!({"type": "loop_cut", "name": "arm", "edge": {"axis": "y", "position": 0.01}}),
        json!({"type": "bevel_part", "name": "arm", "amount": 0.01}),
        json!({"type": "duplicate_part", "name": "arm", "new_name": "other"}),
    ] {
        let mut editor = bent_arm();
        apply(&mut editor, json!([operation.clone()]));
        for part in &editor.project().parts {
            sound(part);
            // Nothing far above the elbow follows the forearm, nor far below the upper arm.
            for (v, weights) in part.weights.iter().enumerate() {
                let y = height(part, v);
                assert!(
                    y < 1.35 || !weights.contains_key("lower_L"),
                    "{operation} {y}"
                );
                assert!(
                    y > 0.65 || !weights.contains_key("upper_L"),
                    "{operation} {y}"
                );
            }
        }
    }
}

#[test]
fn a_cut_between_two_rings_gets_weights_in_between() {
    let mut editor = bent_arm();
    let before = part(&editor).vertices.len();
    apply(
        &mut editor,
        json!([{"type": "loop_cut", "name": "arm", "edge": {"axis": "y", "position": 0.01}}]),
    );
    let part = part(&editor);
    let upper = |v: usize| part.weights[v]["upper_L"];
    let ring = |y: f32| {
        (0..before)
            .find(|&v| (height(part, v) - y).abs() < 1e-4)
            .unwrap()
    };
    for v in before..part.vertices.len() {
        let y = height(part, v);
        let between = (upper(ring(y - 0.05)) + upper(ring(y + 0.05))) / 2.0;
        assert!((upper(v) - between).abs() < 1e-4);
    }
}

#[test]
fn weights_follow_bones_that_are_renamed_mirrored_or_deleted() {
    let mut editor = bent_arm();
    let used = |part: &Part| {
        let mut bones: Vec<_> = part
            .weights
            .iter()
            .flat_map(|w| w.keys().cloned())
            .collect();
        bones.sort();
        bones.dedup();
        bones
    };
    apply(
        &mut editor,
        json!([
            {"type": "add_bone", "name": "upper_R", "head": [0.0, 2.0, 0.0]},
            {"type": "add_bone", "name": "lower_R", "parent": "upper_R", "head": [0.0, 1.0, 0.0]},
            {"type": "mirror_part", "name": "arm", "new_name": "other"},
        ]),
    );
    let other = editor.project().part("other").unwrap();
    assert_eq!(used(other), ["lower_R", "upper_R"]);
    assert_eq!(other.bone.as_deref(), Some("upper_R"));

    apply(
        &mut editor,
        json!([{"type": "rename_bone", "name": "lower_L", "new_name": "forearm"}]),
    );
    assert_eq!(used(part(&editor)), ["forearm", "upper_L"]);

    apply(
        &mut editor,
        json!([{"type": "delete_bone", "name": "forearm"}]),
    );
    assert_eq!(used(part(&editor)), ["upper_L"]);
    sound(part(&editor));

    apply(
        &mut editor,
        json!([{"type": "delete_bone", "name": "upper_L"}]),
    );
    assert!(part(&editor).weights.is_empty());
    assert_eq!(part(&editor).bone, None);
}

#[test]
fn bending_is_undone_saved_and_switched_off() {
    let mut editor = bent_arm();
    let project = editor.project().clone();
    assert_eq!(Project::from_json(&project.to_json()).unwrap(), project);
    editor.undo();
    assert!(part(&editor).weights.is_empty());
    editor.redo();
    apply(
        &mut editor,
        json!([{"type": "set_part_bone", "name": "arm", "bone": "upper_L"}]),
    );
    assert!(part(&editor).weights.is_empty());
}

#[test]
fn a_file_with_wrong_weights_is_refused() {
    let project = bent_arm().project().clone();
    for spoil in [
        |p: &mut Project| drop(p.parts[0].weights.pop()),
        |p: &mut Project| p.parts[0].weights[0].clear(),
        |p: &mut Project| {
            p.parts[0].weights[0].insert("nobody".to_owned(), 0.5);
        },
        |p: &mut Project| p.parts[0].bone = None,
    ] {
        let mut broken = project.clone();
        spoil(&mut broken);
        assert!(Project::from_json(&broken.to_json()).is_err());
    }
}
