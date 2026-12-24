use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ochre_core::{Command, Editor, Error};
use ochre_link::{same_file, send, serve};
use serde_json::{Value, json};

struct App {
    folder: PathBuf,
    file: PathBuf,
    editor: Arc<Mutex<Editor>>,
    discovery: PathBuf,
}

/// Serves an empty project as the app does.
fn app(test: &str) -> App {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("open.ochre");
    std::fs::write(&file, "").unwrap();
    let folder = dir.join("link");
    let editor = Arc::new(Mutex::new(Editor::default()));
    let (open, served) = (file.clone(), editor.clone());
    let discovery = serve(&folder, move |asked, commands| {
        same_file(asked, &open).then(|| {
            let mut editor = served.lock().unwrap();
            if !commands.is_empty() {
                editor.apply_batch(commands)?;
            }
            Ok::<_, Error>(editor.project().clone())
        })
    })
    .unwrap();
    App {
        folder,
        file,
        editor,
        discovery,
    }
}

fn commands(json: Value) -> Vec<Command> {
    serde_json::from_value(json).unwrap()
}

fn material(name: &str) -> Value {
    json!({"type": "add_material", "name": name, "color": [1, 1, 1]})
}

fn materials(app: &App) -> usize {
    app.editor.lock().unwrap().project().materials.len()
}

#[test]
fn applies_to_the_served_project_as_one_undo_step() {
    let app = app("link_apply");
    let batch = commands(json!([material("skin"), material("hair")]));

    let project = send(&app.folder, &app.file, &batch).unwrap().unwrap();
    assert_eq!(project.materials.len(), 2);
    assert_eq!(materials(&app), 2);
    assert_eq!(send(&app.folder, &app.file, &[]).unwrap(), Some(project));

    assert!(app.editor.lock().unwrap().undo());
    assert_eq!(materials(&app), 0);
    assert_eq!(std::fs::read(&app.file).unwrap(), b"");
}

#[test]
fn a_failing_batch_says_why_and_changes_nothing() {
    let app = app("link_failure");
    let batch = commands(json!([material("skin"), material("skin")]));

    let error = send(&app.folder, &app.file, &batch).unwrap_err();
    assert!(error.to_string().contains("command 2 of 2"), "{error}");
    assert_eq!(materials(&app), 0);
}

#[test]
fn a_wrong_token_is_refused() {
    let app = app("link_token");
    let mut discovery: Value =
        serde_json::from_str(&std::fs::read_to_string(&app.discovery).unwrap()).unwrap();
    assert_eq!(discovery["token"].as_str().unwrap().len(), 64);
    discovery["token"] = json!("guess");
    std::fs::write(&app.discovery, discovery.to_string()).unwrap();

    let error = send(&app.folder, &app.file, &commands(json!([material("skin")]))).unwrap_err();
    assert!(error.to_string().contains("refused the token"), "{error}");
    assert_eq!(materials(&app), 0);
}

#[test]
fn finds_the_open_file_however_its_path_is_written() {
    let app = app("link_paths");
    let dir = app.file.parent().unwrap();
    let roundabout = dir.join("link").join("..").join("OPEN.ochre");

    let found = send(&app.folder, &roundabout, &[]).unwrap();
    assert_eq!(found.is_some(), cfg!(windows));
    assert_eq!(
        send(&app.folder, &dir.join("other.ochre"), &[]).unwrap(),
        None
    );
}

#[test]
fn no_app_and_a_leftover_discovery_file_mean_nothing_is_open() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("link_gone");
    let _ = std::fs::remove_dir_all(&dir);
    let file = Path::new("any.ochre");
    assert_eq!(send(&dir, file, &[]).unwrap(), None);

    std::fs::create_dir_all(&dir).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let leftover = dir.join("link-1.json");
    std::fs::write(&leftover, json!({"port": port, "token": "old"}).to_string()).unwrap();
    assert_eq!(send(&dir, file, &[]).unwrap(), None);
    assert!(!leftover.exists());
}
