mod inspect;
mod mcp;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ochre_core::{Command, Editor, Error, Project};
use ochre_render::{Image, View};
use serde_json::Value;

/// A very simple editor for low-poly models.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Create an empty project.
    New { file: PathBuf },
    /// Print a JSON summary of a project.
    Inspect {
        file: PathBuf,
        /// Also list the vertices and faces of this part, in the part's own axes.
        #[arg(long)]
        part: Option<String>,
    },
    /// Change a project by one command, or by an array of commands as one step.
    Apply {
        file: PathBuf,
        /// Such as {"type":"delete_part","name":"Head"}; `-` reads it from stdin.
        json: String,
    },
    /// Draw a project into a PNG.
    Render {
        file: PathBuf,
        out: PathBuf,
        /// front, back, left, right, top or three-quarter, separated by commas.
        #[arg(long, value_delimiter = ',')]
        views: Vec<View>,
        /// Side of one view in pixels, 384 if left out.
        #[arg(long)]
        size: Option<u32>,
        /// Mark the faces of this part with their ids.
        #[arg(long, value_name = "PART")]
        labels: Option<String>,
        /// Draw the skeleton over the model.
        #[arg(long)]
        bones: bool,
    },
    /// Draw evenly spaced frames of a clip into one PNG, row by row.
    Sheet {
        file: PathBuf,
        clip: String,
        out: PathBuf,
        /// front, back, left, right, top or three-quarter, which is used if left out.
        #[arg(long)]
        view: Option<View>,
        /// How many frames, 8 if left out.
        #[arg(long)]
        frames: Option<u32>,
        /// Side of one frame in pixels, 256 if left out.
        #[arg(long)]
        size: Option<u32>,
    },
    /// Write a project as a model for a game engine.
    Export {
        file: PathBuf,
        /// A name ending in .glb, or .fbx for Unity.
        out: PathBuf,
    },
    /// Serve the same actions to an AI as MCP tools over stdin and stdout.
    Mcp,
}

fn main() -> ExitCode {
    match run(Cli::parse().action) {
        // Nothing may be added to the protocol on stdout.
        Ok(output) if output.is_empty() => ExitCode::SUCCESS,
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Returns what to print.
fn run(action: Action) -> Result<String, Error> {
    match action {
        Action::New { file } => {
            if file.exists() {
                return Err(Error::new(format!(
                    "{} already exists; choose another name or change it with `ochre apply`",
                    file.display()
                )));
            }
            Project::default().save(&file)?;
            Ok(format!("created {}", file.display()))
        }
        Action::Inspect { file, part } => {
            inspect::inspect(&load(&file)?, part.as_deref(), None).map(|summary| summary.to_json())
        }
        Action::Apply { file, json } => {
            let (count, live) = apply(&file, parse(&read(json)?)?)?;
            Ok(if live {
                format!("applied {count} command(s) to the project open in Ochre; save it there")
            } else {
                format!("applied {count} command(s) to {}", file.display())
            })
        }
        Action::Render {
            file,
            out,
            views,
            size,
            labels,
            bones,
        } => {
            let image = draw(&load(&file)?, views, size, labels.as_deref(), bones)?;
            write(&out, &image)
        }
        Action::Sheet {
            file,
            clip,
            out,
            view,
            frames,
            size,
        } => {
            let (image, times) = sheet(&load(&file)?, &clip, view, frames, size)?;
            Ok(format!("{}\n{}", write(&out, &image)?, frame_times(&times)))
        }
        Action::Export { file, out } => {
            ochre_export::export(&load(&file)?, &out)?;
            Ok(format!("wrote {}", out.display()))
        }
        Action::Mcp => mcp::serve().map(|()| String::new()),
    }
}

/// The project as it is in the app that has it open, or else in the file.
fn load(file: &Path) -> Result<Project, Error> {
    if let Some(project) = open_in_app(file, &[])? {
        return Ok(project);
    }
    if !file.exists() {
        return Err(Error::new(format!(
            "there is no file {0}; create it with `ochre new {0}`",
            file.display()
        )));
    }
    Project::load(file)
}

fn read(json: String) -> Result<String, Error> {
    if json != "-" {
        return Ok(json);
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| Error::new(format!("cannot read stdin: {e}")))?;
    // Windows PowerShell starts piped text with a byte order mark.
    Ok(input.trim_start_matches('\u{feff}').to_owned())
}

/// No views means all of them.
fn draw(
    project: &Project,
    views: Vec<View>,
    size: Option<u32>,
    labels: Option<&str>,
    bones: bool,
) -> Result<Image, Error> {
    let views = if views.is_empty() {
        View::ALL.to_vec()
    } else {
        views
    };
    ochre_render::render(project, &views, size.unwrap_or(384), labels, bones)
}

fn sheet(
    project: &Project,
    clip: &str,
    view: Option<View>,
    frames: Option<u32>,
    size: Option<u32>,
) -> Result<(Image, Vec<f32>), Error> {
    ochre_render::sheet(
        project,
        clip,
        view.unwrap_or(View::ThreeQuarter),
        frames.unwrap_or(8),
        size.unwrap_or(256),
    )
}

fn frame_times(times: &[f32]) -> String {
    let times: Vec<_> = times
        .iter()
        .map(|t| ((t * 1e3).round() / 1e3).to_string())
        .collect();
    format!("frames at {} s", times.join(", "))
}

/// Returns what to say about the written picture.
fn write(out: &Path, image: &Image) -> Result<String, Error> {
    std::fs::write(out, image.to_png())
        .map_err(|e| Error::new(format!("cannot write {}: {e}", out.display())))?;
    Ok(format!(
        "wrote {} ({}x{})",
        out.display(),
        image.width,
        image.height
    ))
}

fn parse(json: &str) -> Result<Value, Error> {
    serde_json::from_str(json).map_err(|e| {
        Error::new(format!(
            "not valid JSON: {e}; if the shell removed the quotes, pass `-` and pipe the JSON to stdin"
        ))
    })
}

fn open_in_app(file: &Path, commands: &[Command]) -> Result<Option<Project>, Error> {
    match ochre_link::folder() {
        Some(folder) => ochre_link::send(&folder, file, commands),
        None => Ok(None),
    }
}

/// Takes one command or an array of them. Returns how many were applied, and whether that
/// was in the app that has the file open, which leaves saving to the person there.
fn apply(file: &Path, value: Value) -> Result<(usize, bool), Error> {
    let (commands, batch) = match value {
        Value::Array(values) => {
            let total = values.len();
            let commands = values
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    command(value)
                        .map_err(|e| Error::new(format!("command {} of {total}: {e}", index + 1)))
                })
                .collect::<Result<Vec<_>, _>>()?;
            (commands, true)
        }
        value => (vec![command(value)?], false),
    };
    let mut commands = commands;
    // Read here, as paths are meant from where this process runs, not the app.
    for command in &mut commands {
        command.read_file(|path| std::fs::read(path))?;
    }
    if open_in_app(file, &commands)?.is_some() {
        return Ok((commands.len(), true));
    }
    let mut editor = Editor::new(load(file)?)?;
    if batch {
        editor.apply_batch(&commands)?;
    } else {
        editor.apply(&commands[0])?;
    }
    editor.project().save(file)?;
    Ok((commands.len(), false))
}

fn command(value: Value) -> Result<Command, Error> {
    serde_json::from_value(value).map_err(|e| Error::new(format!("not a command: {e}")))
}
