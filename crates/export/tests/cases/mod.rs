//! Exports sample models and has Godot load them, in the format of the test that includes
//! this. Godot is where docs/SPEC.md says, or wherever the `GODOT` variable points.

use std::path::{Path, PathBuf};
use std::process::Command;

use ochre_core::{Command as Change, Editor, Project, Surface};
use serde_json::{Value, json};

use super::EXTENSION;

const GODOT: &str = r"C:\Program Files\Godot\Godot_v4.7.2-stable_win64_console.exe";
/// Printed by the script once every check has run to its end.
const PASSED: &str = "ochre: all checks passed";

fn project(commands: Value) -> Project {
    let commands: Vec<Change> = serde_json::from_value(commands).unwrap();
    let mut editor = Editor::default();
    editor.apply_batch(&commands).unwrap();
    editor.project().clone()
}

/// A humanoid with a part on several bones, two materials and two clips.
fn character() -> Project {
    let cube = |name: &str, material: &str, bone: &str, position: [f32; 3]| {
        [
            json!({"type": "add_box", "name": name, "material": material,
                   "size": [0.15, 0.2, 0.15], "position": position}),
            json!({"type": "set_part_bone", "name": name, "bone": bone}),
        ]
    };
    let mut commands = vec![
        json!({"type": "add_material", "name": "skin", "color": [0.8, 0.6, 0.5]}),
        json!({"type": "add_material", "name": "cloth", "color": [0.2, 0.3, 0.7],
               "roughness": 0.4, "metallic": 0.1}),
        json!({"type": "add_skeleton", "preset": "humanoid", "height": 2.0}),
    ];
    commands.extend(cube("Torso", "cloth", "Chest", [0.0, 1.45, 0.0]));
    commands.extend(cube("Skull", "skin", "Head", [0.0, 1.85, 0.0]));
    commands.extend(cube("Hand", "skin", "Hand_L", [0.24, 0.9, 0.05]));
    commands.extend(cube("Shin", "cloth", "LowerLeg_R", [-0.14, 0.3, 0.0]));
    commands.extend([
        // Bound to nothing, and named like a bone: it must not take the bone's name.
        json!({"type": "add_box", "name": "Hips", "material": "cloth",
               "size": [1.0, 0.05, 1.0], "position": [0.0, -0.025, 0.0]}),
        json!({"type": "add_clip", "name": "wave", "length": 1.0, "loop": true}),
        json!({"type": "set_keyframe", "clip": "wave", "time": 0.0,
               "pose": {"UpperArm_L": {}, "Hips": {}}}),
        json!({"type": "set_keyframe", "clip": "wave", "time": 0.5, "pose": {
            "Hips": {"translation": [0.1, 0.2, -0.3], "rotation": [0, 40, 0]},
            "UpperArm_L": {"rotation": [-70, 35, 50]},
            "LowerArm_L": {"rotation": [20, -60, 15]},
            "Chest": {"rotation": [10, 20, 30]},
            "UpperLeg_R": {"rotation": [-30, 10, -20]},
        }}),
        json!({"type": "add_clip", "name": "rest pose", "length": 0.25, "loop": false}),
    ]);
    project(commands.into())
}

fn triangles(project: &Project) -> usize {
    project.surfaces().iter().map(|s| s.triangles.len()).sum()
}

/// The smallest and largest corner of the model in a pose.
fn bounds(project: &Project, clip: &str, time: f32) -> [[f32; 3]; 2] {
    let pose = project.clip(clip).unwrap().pose_at(time);
    extent(&project.posed_surfaces(&pose))
}

fn extent(surfaces: &[Surface]) -> [[f32; 3]; 2] {
    let points = surfaces.iter().flat_map(|s| &s.points);
    let start = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    points.fold(start, |[low, high], p| {
        [
            std::array::from_fn(|a| low[a].min(p[a])),
            std::array::from_fn(|a| high[a].max(p[a])),
        ]
    })
}

/// Where the bones and the model should be at these moments.
fn poses(project: &Project, times: &[(&str, f32)]) -> Vec<Value> {
    times
        .iter()
        .map(|&(clip, time)| {
            let heads = project.posed_heads(&project.clip(clip).unwrap().pose_at(time));
            json!({"clip": clip, "time": time, "heads": heads,
                   "bounds": bounds(project, clip, time)})
        })
        .collect()
}

fn godot(dir: &Path, args: &[&str]) -> String {
    let program = std::env::var_os("GODOT").map_or_else(|| GODOT.into(), PathBuf::from);
    assert!(
        program.is_file(),
        "there is no Godot at {}; set the GODOT variable to its console executable",
        program.display()
    );
    let output = Command::new(&program)
        .args(["--headless", "--path"])
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{args:?} failed:\n{said}");
    said
}

/// Has Godot load the model both ways it can, through the editor's import and at run time,
/// and check what it got.
fn check(name: &str, model: &Project, mut expected: Value) {
    let file = format!("model.{EXTENSION}");
    expected["model"] = file.as_str().into();
    // The size of the model and which way it faces, at rest.
    expected["rest"] = json!(extent(&model.surfaces()));
    let finish: std::collections::BTreeMap<_, _> = model
        .materials
        .iter()
        .map(|m| (&m.name, [m.roughness, m.metallic]))
        .collect();
    expected["finish"] = json!(finish);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{EXTENSION}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
    std::fs::write(dir.join("check.gd"), include_str!("check.gd")).unwrap();
    std::fs::write(dir.join("expected.json"), expected.to_string()).unwrap();
    ochre_export::export(model, &dir.join(file)).unwrap();

    let imported = godot(&dir, &["--import"]);
    assert!(!imported.contains("ERROR:"), "{imported}");
    // The limit ends a run whose script broke before it could quit.
    let said = godot(&dir, &["--quit-after", "600", "--script", "check.gd"]);
    assert!(!said.contains("SCRIPT ERROR"), "{said}");
    assert!(said.contains(PASSED), "{said}");
}

#[test]
fn a_character_arrives_with_its_skeleton_and_clips() {
    let model = character();
    let bones: Vec<_> = model.skeleton.iter().map(|b| &b.name).collect();
    // Times on the 1/30 grid, where the samples are exact.
    let times = [
        ("wave", 0.0),
        ("wave", 0.5),
        ("wave", 0.8),
        ("rest pose", 0.0),
    ];
    check(
        "character",
        &model,
        json!({
            "bones": bones,
            "clips": {"wave": 1.0, "rest pose": 0.25},
            "triangles": triangles(&model),
            // Two materials on the skinned mesh, one on the part bound to nothing.
            "surfaces": 3,
            "materials": {"skin": [0.8, 0.6, 0.5], "cloth": [0.2, 0.3, 0.7]},
            "poses": poses(&model, &times),
        }),
    );
}

/// The character an AI built through MCP.
#[test]
fn the_example_character_arrives_walking() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/character.ochre");
    let model = Project::load(&file).unwrap();
    let bones: Vec<_> = model.skeleton.iter().map(|b| &b.name).collect();
    for name in ["idle", "walk"] {
        assert!(model.clip(name).unwrap().looping, "{name} does not loop");
    }
    for part in ["Arm_L", "Arm_R", "Leg_L", "Leg_R"] {
        let part = model.parts.iter().find(|p| p.name == part).unwrap();
        assert!(part.smooth.is_some(), "{} is not smooth", part.name);
        assert!(
            model.bending_bones(part).len() > 1,
            "{} does not bend",
            part.name
        );
    }
    // A painted part arrives with a textured material of its own.
    let materials: std::collections::BTreeMap<_, _> = model
        .parts
        .iter()
        .map(|part| {
            if part.paint.is_empty() {
                let material = model.materials.iter().find(|m| m.name == part.material);
                (part.material.clone(), material.unwrap().color)
            } else {
                (format!("{} ({})", part.material, part.name), [1.0; 3])
            }
        })
        .collect();
    // The first two must differ, which the script checks.
    let times = [
        ("walk", 0.0),
        ("walk", 0.4),
        ("walk", 0.5),
        ("idle", 0.0),
        ("idle", 1.2),
    ];
    let (leather, cream) = ([0.46, 0.27, 0.15], [0.93, 0.83, 0.62]);
    let (skin, gold) = ([0.93, 0.70, 0.54], [0.96, 0.77, 0.26]);
    check(
        "example",
        &model,
        json!({
            "bones": bones,
            "clips": {"idle": 2.4, "walk": 0.8},
            "triangles": triangles(&model),
            "surfaces": materials.len(),
            "materials": materials,
            "poses": poses(&model, &times),
            "paint": spots(&[
                // The sticker on the chest, the belt and its buckle, the collar.
                ([0.0, 1.27, 0.1296], gold),
                ([0.1068, 1.0075, 0.0769], leather),
                ([0.0, 1.0075, 0.1087], gold),
                ([0.0, 1.4525, 0.1033], cream),
                // A cuff, a wrist band on each arm and bare skin between them.
                ([0.232, 1.205, 0.053], cream),
                ([0.232, 0.884, 0.0345], leather),
                ([-0.232, 0.884, 0.0345], leather),
                ([0.232, 1.01, 0.046], skin),
            ]),
        }),
    );
}

#[test]
fn a_bent_limb_arrives_bending_the_same_way() {
    let bone = |name: &str, parent: Option<&str>, y: f32| json!({"type": "add_bone", "name": name, "parent": parent, "head": [0.0, y, 0.0]});
    let model = project(json!([
        {"type": "add_material", "name": "skin", "color": [0.8, 0.6, 0.5]},
        bone("upper", None, 1.6),
        bone("lower", Some("upper"), 1.0),
        bone("hand", Some("lower"), 0.4),
        {"type": "add_box", "name": "arm", "material": "skin",
         "size": [0.2, 1.4, 0.2], "position": [0.0, 0.9, 0.0]},
        {"type": "loop_cut", "name": "arm", "edge": {"axis": "y", "position": 0.0}, "cuts": 13},
        {"type": "bend_part", "name": "arm", "bones": ["upper", "lower", "hand"]},
        {"type": "add_clip", "name": "flex", "length": 1.0},
        {"type": "set_keyframe", "clip": "flex", "time": 0.0, "pose": {"lower": {}}},
        {"type": "set_keyframe", "clip": "flex", "time": 0.5, "pose": {
            "upper": {"rotation": [20, 30, 40]},
            "lower": {"rotation": [-90, 45, 10]},
            "hand": {"rotation": [30, -20, -50]},
        }},
    ]));
    let clip = model.clip("flex").unwrap();
    let moved = model.posed_surfaces(&clip.pose_at(0.5));
    let points: Vec<_> = model
        .surfaces()
        .iter()
        .zip(&moved)
        .flat_map(|(rest, posed)| rest.points.iter().zip(&posed.points))
        .map(|(rest, posed)| json!([rest, posed]))
        .collect();
    let times = [("flex", 0.0), ("flex", 0.5)];
    check(
        "bent",
        &model,
        json!({
            "bones": ["upper", "lower", "hand"],
            "clips": {"flex": 1.0},
            "triangles": triangles(&model),
            "surfaces": 1,
            "materials": {"skin": [0.8, 0.6, 0.5]},
            "poses": poses(&model, &times),
            "bent": {"clip": "flex", "time": 0.5, "points": points},
        }),
    );
}

#[test]
fn smooth_normals_arrive_as_exported() {
    let model = project(json!([
        {"type": "add_material", "name": "stone", "color": [0.5, 0.5, 0.5]},
        {"type": "add_box", "name": "pebble", "material": "stone",
         "size": [1.0, 1.0, 1.0], "position": [0.0, 0.5, 0.0]},
        {"type": "subdivide_part", "name": "pebble"},
        {"type": "set_part_smooth", "name": "pebble", "smooth": true},
    ]));
    let shading: Vec<_> = model
        .surfaces()
        .iter()
        .flat_map(|s| s.points.iter().zip(&s.normals))
        .map(|(point, normal)| json!([point, normal]))
        .collect();
    check(
        "smooth",
        &model,
        json!({
            "bones": [],
            "clips": {},
            "triangles": triangles(&model),
            "surfaces": 1,
            "materials": {"stone": [0.5, 0.5, 0.5]},
            "poses": [],
            "shading": shading,
        }),
    );
}

/// What Godot should find in the texture at these points of the model at rest.
fn spots(points: &[([f32; 3], [f32; 3])]) -> Vec<Value> {
    points
        .iter()
        .map(|(point, colour)| json!([point, colour]))
        .collect()
}

#[test]
fn paint_arrives_where_it_was_put() {
    let (red, blue) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (skin, grey) = ([0.8, 0.6, 0.4], [0.4, 0.4, 0.4]);
    let model = project(json!([
        {"type": "add_material", "name": "skin", "color": skin},
        {"type": "add_material", "name": "grey", "color": grey},
        {"type": "add_bone", "name": "root", "head": [0.0, 0.0, 0.0]},
        // One painted part on a bone, one on none and one without paint.
        {"type": "add_box", "name": "head", "material": "skin",
         "size": [1.0, 1.0, 1.0], "position": [0.0, 1.5, 0.0]},
        {"type": "set_part_bone", "name": "head", "bone": "root"},
        {"type": "add_box", "name": "base", "material": "grey",
         "size": [2.0, 0.2, 2.0], "position": [0.0, -0.1, 0.0]},
        {"type": "add_box", "name": "block", "material": "grey",
         "size": [0.2, 0.2, 0.2], "position": [2.0, 0.5, 0.0]},
        {"type": "paint_brush", "name": "head", "color": red,
         "points": [[0.25, 0.25, 0.5]], "radius": 0.15},
        {"type": "paint_fill", "name": "head", "color": blue, "faces": "+x"},
        {"type": "paint_fill", "name": "base", "color": red, "faces": "+y"},
    ]));
    check(
        "paint",
        &model,
        json!({
            "bones": ["root"],
            "clips": {},
            "triangles": triangles(&model),
            "surfaces": 3,
            "materials": {"skin (head)": [1, 1, 1], "grey (base)": [1, 1, 1], "grey": grey},
            "poses": [],
            "paint": spots(&[
                ([0.25, 1.75, 0.5], red),
                ([-0.25, 1.75, 0.5], skin),
                ([0.25, 1.25, 0.5], skin),
                ([0.5, 1.5, 0.0], blue),
                ([-0.5, 1.5, 0.0], skin),
                ([0.6, 0.0, 0.7], red),
                ([0.6, -0.2, 0.7], grey),
            ]),
        }),
    );
}

/// A PNG of four colours: red and green above, blue and white below.
fn quarters() -> Vec<u8> {
    let colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
    let pixels: Vec<u8> = (0..64 * 64)
        .flat_map(|i| colours[(i / 64 / 32 * 2 + i % 64 / 32) as usize])
        .collect();
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 64, 64);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    file
}

#[test]
fn pictures_arrive_where_they_were_put() {
    let grey = [0.4, 0.4, 0.4];
    let (red, green) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let (blue, white) = ([0.0, 0.0, 1.0], [1.0, 1.0, 1.0]);
    let mut add: Change =
        serde_json::from_value(json!({"type": "add_picture", "name": "flag", "file": "flag.png"}))
            .unwrap();
    add.read_file(|_| Ok(quarters())).unwrap();
    let commands: Vec<Change> = serde_json::from_value(json!([
        {"type": "add_material", "name": "grey", "color": grey},
        {"type": "add_box", "name": "head", "material": "grey",
         "size": [1.0, 1.0, 1.0], "position": [0.0, 1.5, 0.0]},
        {"type": "add_box", "name": "floor", "material": "grey",
         "size": [2.0, 0.2, 2.0], "position": [0.0, -0.1, 0.0]},
        {"type": "add_sticker", "name": "head", "sticker": "badge", "picture": "flag",
         "position": [0.0, 0.0, 0.5], "width": 0.5},
        {"type": "paint_picture", "name": "floor", "picture": "flag", "width": 1.0,
         "faces": "+y"},
    ]))
    .unwrap();
    let mut editor = Editor::default();
    editor.apply(&add).unwrap();
    editor.apply_batch(&commands).unwrap();
    let model = editor.project();
    check(
        "pictures",
        model,
        json!({
            "bones": [],
            "clips": {},
            "triangles": triangles(model),
            "surfaces": 2,
            "materials": {"grey (head)": [1, 1, 1], "grey (floor)": [1, 1, 1]},
            "poses": [],
            "paint": spots(&[
                ([-0.12, 1.62, 0.5], red),
                ([0.12, 1.62, 0.5], green),
                ([-0.12, 1.38, 0.5], blue),
                ([0.12, 1.38, 0.5], white),
                ([0.4, 1.5, 0.5], grey),
                ([-0.25, 0.0, -0.25], red),
                ([0.25, 0.0, -0.25], green),
                ([-0.25, 0.0, 0.25], blue),
                ([0.25, 0.0, 0.25], white),
                // One repeat further along.
                ([0.75, 0.0, -0.25], red),
                ([0.6, -0.2, 0.7], grey),
            ]),
        }),
    );
}

#[test]
fn a_model_without_a_skeleton_arrives_as_static_meshes() {
    let model = project(json!([
        {"type": "add_material", "name": "stone", "color": [0.5, 0.5, 0.5]},
        {"type": "add_sphere", "name": "rock", "material": "stone",
         "radius": 0.5, "segments": 12, "rings": 8, "position": [0.0, 0.5, 0.0]},
        {"type": "add_box", "name": "base", "material": "stone",
         "size": [2.0, 0.2, 2.0], "position": [0.0, -0.1, 0.0]},
    ]));
    check(
        "static",
        &model,
        json!({
            "bones": [],
            "clips": {},
            "triangles": triangles(&model),
            "surfaces": 2,
            "materials": {"stone": [0.5, 0.5, 0.5]},
            "poses": [],
        }),
    );
}
