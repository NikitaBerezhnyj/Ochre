#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use document::{Document, PartView, Posed, View};
use ochre_core::{Command, Error};
use tauri::State;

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
    change(&document, |d| d.apply(&commands))
}

#[tauri::command]
fn preview(document: Open, commands: Vec<Command>) -> Result<Vec<PartView>, String> {
    lock(&document)
        .preview(&commands)
        .map_err(|e| e.to_string())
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

fn main() {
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
            pose,
            pull_axis,
            undo,
            redo
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Ochre");
}
