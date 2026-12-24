use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;

use ochre_core::{Editor, Project};

use serde_json::{Value, json};

/// An empty directory of its own for each test.
fn workspace(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ochre"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that fails early may not read its input at all.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn ok(dir: &Path, args: &[&str], stdin: &str) -> String {
    let output = run(dir, args, stdin);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    String::from_utf8(output.stdout).unwrap()
}

/// Returns the error message of a command that must fail.
fn fails(dir: &Path, args: &[&str]) -> String {
    let output = run(dir, args, "");
    assert!(!output.status.success(), "{args:?} succeeded");
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

fn inspect(dir: &Path, args: &[&str]) -> Value {
    let args = [&["inspect", "m.ochre"], args].concat();
    serde_json::from_str(&ok(dir, &args, "")).unwrap()
}

fn apply(dir: &Path, command: Value) {
    ok(dir, &["apply", "m.ochre", &command.to_string()], "");
}

fn model(test: &str) -> PathBuf {
    let dir = workspace(test);
    ok(&dir, &["new", "m.ochre"], "");
    apply(
        &dir,
        json!({"type": "add_material", "name": "skin", "color": [0.8, 0.6, 0.5]}),
    );
    let batch = json!([
        {"type": "add_box", "name": "body", "material": "skin",
         "size": [1.0, 2.0, 0.5], "position": [0.0, 1.0, 0.0]},
        {"type": "add_box", "name": "arm", "material": "skin", "size": [0.2, 1.0, 0.2]},
    ]);
    // With the byte order mark that Windows PowerShell puts in front.
    ok(
        &dir,
        &["apply", "m.ochre", "-"],
        &format!("\u{feff}{batch}"),
    );
    dir
}

#[test]
fn creates_changes_inspects_and_renders_a_model() {
    let dir = model("flow");

    let summary = inspect(&dir, &[]);
    assert_eq!(summary["materials"][0]["name"], "skin");
    assert_eq!(summary["parts"][0]["name"], "body");
    assert_eq!(summary["parts"][0]["face_count"], 6);
    assert_eq!(
        summary["parts"][0]["bounds"],
        json!({"min": [-0.5, 0.0, -0.25], "max": [0.5, 2.0, 0.25]})
    );
    assert_eq!(summary["bounds"]["max"], json!([0.5, 2.0, 0.25]));
    assert!(summary["parts"][0].get("part_space").is_none());

    ok(&dir, &["render", "m.ochre", "all.png"], "");
    assert_eq!(png_size(&dir, "all.png"), (3 * 385 - 1, 2 * 385 - 1));

    let args = [
        "render",
        "m.ochre",
        "two.png",
        "--views",
        "front,three-quarter",
    ];
    ok(
        &dir,
        &[&args[..], &["--size", "128", "--labels", "arm"]].concat(),
        "",
    );
    assert_eq!(png_size(&dir, "two.png"), (257, 128));
}

fn png_size(dir: &Path, name: &str) -> (u32, u32) {
    let bytes = std::fs::read(dir.join(name)).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

#[test]
fn lists_faces_of_one_part_in_its_own_axes() {
    let dir = model("faces");
    apply(
        &dir,
        json!({"type": "set_part_transform", "name": "arm",
               "position": [2.0, 0.0, 0.0], "rotation": [0.0, 0.0, 90.0]}),
    );

    let summary = inspect(&dir, &["--part", "arm"]);
    assert!(summary["parts"][0].get("part_space").is_none());
    let arm = &summary["parts"][1];
    // Lying on its side in the model.
    assert_eq!(arm["bounds"]["min"], json!([1.5, -0.1, -0.1]));
    assert_eq!(arm["part_space"]["vertices"].as_array().unwrap().len(), 8);
    let faces = arm["part_space"]["faces"].as_array().unwrap();
    assert_eq!(faces.len(), 6);
    let top = faces
        .iter()
        .find(|f| f["normal"] == json!([0.0, 1.0, 0.0]))
        .expect("a face looking along the part's own +y");
    assert_eq!(top["centre"], json!([0.0, 0.5, 0.0]));
    assert_eq!(top["vertices"].as_array().unwrap().len(), 4);

    // The reported id is the one a command takes.
    apply(
        &dir,
        json!({"type": "extrude_faces", "name": "arm", "faces": [top["id"]], "distance": 0.5}),
    );
    assert_eq!(inspect(&dir, &[])["parts"][1]["bounds"]["min"][0], 1.0);
}

#[test]
fn a_failing_batch_leaves_the_file_as_it_was() {
    let dir = model("batch");
    let before = std::fs::read(dir.join("m.ochre")).unwrap();
    let good = json!({"type": "delete_part", "name": "arm"});

    for (bad, expected) in [
        (
            json!({"type": "delete_part", "name": "tail"}),
            "use one of: body",
        ),
        (json!({"type": "explode"}), "expected one of"),
    ] {
        let batch = json!([good, bad]).to_string();
        let error = fails(&dir, &["apply", "m.ochre", &batch]);
        assert!(error.contains("command 2 of 2"), "{error}");
        assert!(error.contains(expected), "{error}");
        assert_eq!(std::fs::read(dir.join("m.ochre")).unwrap(), before);
    }
}

#[test]
fn errors_say_what_to_do_instead() {
    let dir = workspace("errors");
    let says = |args: &[&str], expected: &str| {
        let error = fails(&dir, args);
        assert!(error.contains(expected), "{args:?}: {error}");
    };
    says(&["inspect", "m.ochre"], "ochre new m.ochre");

    ok(&dir, &["new", "m.ochre"], "");
    says(&["new", "m.ochre"], "choose another name");
    says(&["apply", "m.ochre", "{type:delete_part}"], "pipe the JSON");
    let add = json!({"type": "add_box", "name": "a", "material": "red", "size": [1, 1, 1]});
    says(&["apply", "m.ochre", &add.to_string()], "add_material");
    says(&["inspect", "m.ochre", "--part", "head"], "no parts yet");
    says(
        &["render", "m.ochre", "a.png", "--labels", "head"],
        "no parts yet",
    );
    says(
        &["render", "m.ochre", "a.png", "--views", "side"],
        "three-quarter",
    );
}

#[test]
fn draws_a_clip_as_a_contact_sheet() {
    let dir = model("sheet");
    apply(
        &dir,
        json!({"type": "add_clip", "name": "idle", "length": 1.0, "loop": true}),
    );

    let said = ok(&dir, &["sheet", "m.ochre", "idle", "idle.png"], "");
    assert!(said.contains("frames at 0, 0.125, 0.25"), "{said}");
    assert_eq!(png_size(&dir, "idle.png"), (3 * 257 - 1, 3 * 257 - 1));

    let args = ["sheet", "m.ochre", "idle", "two.png"];
    let options = ["--view", "left", "--frames", "2", "--size", "128"];
    ok(&dir, &[&args[..], &options].concat(), "");
    assert_eq!(png_size(&dir, "two.png"), (257, 128));

    let error = fails(&dir, &["sheet", "m.ochre", "walk", "walk.png"]);
    assert!(error.contains("idle"), "{error}");
}

#[test]
fn exports_a_model_only_as_glb_or_fbx() {
    let dir = model("export");

    let said = ok(&dir, &["export", "m.ochre", "m.glb"], "");
    assert!(said.contains("m.glb"), "{said}");
    assert!(
        std::fs::read(dir.join("m.glb"))
            .unwrap()
            .starts_with(b"glTF")
    );

    ok(&dir, &["export", "m.ochre", "m.fbx"], "");
    assert!(
        std::fs::read(dir.join("m.fbx"))
            .unwrap()
            .starts_with(b"Kaydara FBX Binary")
    );

    // Such as the two names given the wrong way round.
    let before = std::fs::read(dir.join("m.ochre")).unwrap();
    let error = fails(&dir, &["export", "m.ochre", "m.ochre"]);
    assert!(error.contains(".glb or .fbx"), "{error}");
    assert_eq!(std::fs::read(dir.join("m.ochre")).unwrap(), before);

    ok(&dir, &["new", "empty.ochre"], "");
    let error = fails(&dir, &["export", "empty.ochre", "empty.glb"]);
    assert!(error.contains("add a part"), "{error}");
}

#[test]
fn works_on_the_project_in_the_app_that_has_it_open() {
    let dir = model("cli_live");
    let file = dir.join("m.ochre");
    let before = std::fs::read(&file).unwrap();
    let editor = Editor::new(Project::load(&file).unwrap()).unwrap();
    let (open, served) = (file.clone(), Mutex::new(editor));
    ochre_link::serve(&dir.join("Ochre"), move |asked, commands| {
        ochre_link::same_file(asked, &open).then(|| {
            let mut editor = served.lock().unwrap();
            if !commands.is_empty() {
                editor.apply_batch(commands)?;
            }
            Ok(editor.project().clone())
        })
    })
    .unwrap();
    let linked = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_ochre"))
            .args(args)
            .current_dir(&dir)
            .env("LOCALAPPDATA", &dir)
            .env("XDG_DATA_HOME", &dir)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {errors}");
        String::from_utf8(output.stdout).unwrap()
    };

    let command = json!({"type": "delete_part", "name": "body"}).to_string();
    let said = linked(&["apply", "m.ochre", &command]);
    assert!(said.contains("open in Ochre"), "{said}");
    let summary: Value = serde_json::from_str(&linked(&["inspect", "m.ochre"])).unwrap();
    assert!(
        !summary["parts"].to_string().contains("\"body\""),
        "{summary}"
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn imports_a_picture_from_a_file_and_lists_it_without_its_pixels() {
    let dir = model("picture");
    // Any PNG will do; a render is one at hand.
    ok(&dir, &["render", "m.ochre", "logo.png", "--size", "64"], "");
    apply(
        &dir,
        json!({"type": "add_picture", "name": "logo", "file": "logo.png"}),
    );
    apply(
        &dir,
        json!({"type": "add_sticker", "name": "body", "sticker": "badge", "picture": "logo",
               "position": [0.0, 0.0, 0.25], "width": 0.5}),
    );
    let summary = inspect(&dir, &[]);
    assert_eq!(
        summary["pictures"],
        json!([{"name": "logo", "width": 194, "height": 129}])
    );
    assert_eq!(summary["parts"][0]["stickers"][0]["sticker"], "badge");
    let missing = json!({"type": "add_picture", "name": "cat", "file": "cat.png"}).to_string();
    let error = fails(&dir, &["apply", "m.ochre", &missing]);
    assert!(error.contains("cannot read cat.png"), "{error}");
}

#[test]
fn inserts_another_project_named_by_a_relative_path() {
    let dir = model("insert");
    ok(&dir, &["new", "scene.ochre"], "");
    let command = json!({"type": "insert_project", "name": "a", "file": "m.ochre"});
    ok(&dir, &["apply", "scene.ochre", &command.to_string()], "");
    let summary: Value = serde_json::from_str(&ok(&dir, &["inspect", "scene.ochre"], "")).unwrap();
    assert_eq!(summary["parts"][0]["group"], "a");

    let gone = json!({"type": "insert_project", "name": "b", "file": "gone.ochre"});
    let error = fails(&dir, &["apply", "scene.ochre", &gone.to_string()]);
    assert!(error.contains("gone.ochre"), "{error}");
}
