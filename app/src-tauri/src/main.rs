#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use document::{Document, Loop, PartView, Posed, View};
use ochre_core::{Command, Error};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

type Open<'a> = State<'a, Mutex<Document>>;

#[tauri::command]
fn view(document: Open) -> View {
    lock(&document).view()
}

#[tauri::command]
fn new_project(document: Open) -> View {
    let mut document = lock(&document);
    *document = Document::default();
    document.view()
}

#[tauri::command]
fn open(document: Open, path: PathBuf) -> Result<View, String> {
    change(&document, |d| d.open(path))
}

#[tauri::command]
fn save(document: Open, path: Option<PathBuf>) -> Result<View, String> {
    change(&document, |d| d.save(path))
}

#[tauri::command]
fn export(document: Open, path: PathBuf) -> Result<(), String> {
    lock(&document).export(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn apply(document: Open, commands: Vec<Command>) -> Result<View, String> {
    change(&document, |d| d.import(commands))
}

#[tauri::command]
fn preview(document: Open, commands: Vec<Command>) -> Result<Vec<PartView>, String> {
    lock(&document)
        .preview(&commands)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn texture(document: Open, paint: String) -> Result<Response, String> {
    let pixels = lock(&document).texture(&paint);
    pixels
        .map(Response::new)
        .ok_or_else(|| "that paint is gone".to_owned())
}

#[tauri::command]
fn pose(
    document: Open,
    commands: Vec<Command>,
    clip: Option<String>,
    time: f32,
) -> Result<Posed, String> {
    lock(&document)
        .pose(&commands, clip.as_deref(), time)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn pull_axis(document: Open, part: String, faces: Vec<u32>, face: u32) -> Result<[f32; 3], String> {
    lock(&document)
        .pull_axis(&part, faces, face)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn loop_at(document: Open, part: String, face: u32, point: [f32; 3]) -> Result<Loop, String> {
    lock(&document)
        .loop_at(&part, face, point)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn undo(document: Open) -> View {
    let mut document = lock(&document);
    document.undo();
    document.view()
}

#[tauri::command]
fn redo(document: Open) -> View {
    let mut document = lock(&document);
    document.redo();
    document.view()
}

fn lock<'a>(document: &'a Open) -> MutexGuard<'a, Document> {
    document.lock().expect("no command panics holding the lock")
}

fn change(
    document: &Open,
    action: impl FnOnce(&mut Document) -> Result<(), Error>,
) -> Result<View, String> {
    let mut document = lock(document);
    action(&mut document).map_err(|e| e.to_string())?;
    Ok(document.view())
}

/// Lets the CLI and MCP work on the open project. Returns the discovery file.
fn link(app: AppHandle) -> Result<PathBuf, Error> {
    let folder =
        ochre_link::folder().ok_or_else(|| Error::new("no folder for application data"))?;
    ochre_link::serve(&folder, move |file, commands| {
        let served = lock(&app.state()).serve(file, commands);
        if !commands.is_empty() && matches!(served, Some(Ok(_))) {
            // The window asks for the project itself, so it never gets an outdated one.
            let _ = app.emit("changed", ());
        }
        served
    })
}

fn main() {
    let mut discovery = None;
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(Document::default()))
        .invoke_handler(tauri::generate_handler![
            view,
            new_project,
            open,
            save,
            export,
            apply,
            preview,
            texture,
            pose,
            pull_axis,
            loop_at,
            undo,
            redo
        ])
        .build(tauri::generate_context!())
        .expect("failed to run Ochre")
        .run(move |app, event| match event {
            RunEvent::Ready => {
                discovery = link(app.clone())
                    .inspect_err(|e| eprintln!("the CLI and MCP cannot reach this window: {e}"))
                    .ok();
            }
            RunEvent::Exit => {
                if let Some(file) = &discovery {
                    let _ = std::fs::remove_file(file);
                }
            }
            _ => {}
        });
}
