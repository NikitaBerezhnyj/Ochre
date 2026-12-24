//! The MCP server: the same actions as the command line, as tools over stdio.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ochre_core::{Command, Error, Project};
use ochre_render::{Image, View};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::schemars::{self, JsonSchema};
use rmcp::transport::stdio;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::Value;

use crate::inspect::inspect;

pub fn serve() -> Result<(), Error> {
    let stopped = |e: String| Error::new(format!("the MCP server stopped: {e}"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| stopped(e.to_string()))?;
    runtime.block_on(async {
        let service = Server::default()
            .serve(stdio())
            .await
            .map_err(|e| stopped(e.to_string()))?;
        service
            .waiting()
            .await
            .map_err(|e| stopped(e.to_string()))?;
        Ok(())
    })
}

/// Only the path is kept, so that changes made by others are never overwritten.
#[derive(Default)]
struct Server {
    file: Mutex<Option<PathBuf>>,
}

#[derive(Deserialize, JsonSchema)]
struct OpenArgs {
    /// Path of the .ochre file, preferably absolute. An empty project is created if there is
    /// no such file.
    path: PathBuf,
}

#[derive(Deserialize, JsonSchema)]
struct InspectArgs {
    /// Also list the vertices and faces of this part, in the part's own axes.
    part: Option<String>,
    /// Give bounds and bone heads as they are in this clip instead of at rest, for
    /// instance to check that a foot stands on the floor at Y = 0.
    clip: Option<String>,
    /// Seconds into `clip`, 0 if left out.
    time: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
struct ApplyArgs {
    /// Applied in order as one step: all of them or, if one fails, none.
    #[schemars(with = "Vec<Command>")]
    commands: Vec<Value>,
}

#[derive(Deserialize, JsonSchema)]
struct RenderArgs {
    /// Any of front, back, left, right, top, three-quarter; all six if left out.
    #[serde(default)]
    views: Vec<String>,
    /// Side of one view in pixels, 384 if left out.
    size: Option<u32>,
    /// Outline the visible faces of this part and mark them with their ids.
    labels: Option<String>,
    /// Draw the skeleton over the model.
    #[serde(default)]
    bones: bool,
}

#[derive(Deserialize, JsonSchema)]
struct RenderClipArgs {
    /// Name of the clip.
    clip: String,
    /// front, back, left, right, top or three-quarter, which is used if left out. A walk is
    /// seen best from left or right.
    view: Option<String>,
    /// How many evenly spaced frames, 8 if left out.
    frames: Option<u32>,
    /// Side of one frame in pixels, 256 if left out.
    size: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
struct ExportArgs {
    /// Where to write the model, preferably absolute; the name ends in .glb, or .fbx for Unity.
    path: PathBuf,
}

#[tool_router]
impl Server {
    #[tool(
        description = "Open a project, creating it if the file does not exist. \
        The other tools work on the project opened last."
    )]
    fn open_project(
        &self,
        Parameters(OpenArgs { path }): Parameters<OpenArgs>,
    ) -> Result<String, String> {
        let mut file = self.file();
        let path = std::path::absolute(&path).map_err(|e| format!("not a usable path: {e}"))?;
        let done = if path.exists() {
            crate::load(&path).map_err(text)?;
            "opened"
        } else {
            Project::default().save(&path).map_err(text)?;
            "created"
        };
        let message = format!("{done} {}", path.display());
        *file = Some(path);
        Ok(message)
    }

    #[tool(
        description = "Summarise the open project as JSON: materials, parts, bones, bounds and, \
        for one part on request, its vertices and faces."
    )]
    fn inspect(
        &self,
        Parameters(InspectArgs { part, clip, time }): Parameters<InspectArgs>,
    ) -> Result<String, String> {
        if clip.is_none() && time.is_some() {
            return Err("a time means a moment of a clip; name the clip too".to_owned());
        }
        let at = clip.as_deref().map(|clip| (clip, time.unwrap_or(0.0)));
        let file = self.file();
        let project = crate::load(opened(&file)?).map_err(text)?;
        let summary = inspect(&project, part.as_deref(), at).map_err(text)?;
        Ok(summary.to_json())
    }

    #[tool(
        description = "Change the open project and save it. If the Ochre window has it open, \
        the change appears there instead and the person saves it."
    )]
    fn apply(
        &self,
        Parameters(ApplyArgs { commands }): Parameters<ApplyArgs>,
    ) -> Result<String, String> {
        let file = self.file();
        let (count, live) = crate::apply(opened(&file)?, Value::Array(commands)).map_err(text)?;
        let note = if live {
            " in the Ochre window, which has the project open; it is saved from there"
        } else {
            ""
        };
        Ok(format!("applied {count} command(s){note}"))
    }

    #[tool(
        description = "Draw the open project and return the picture: one square per view, \
        row by row in the order asked for, each framed to fit the model."
    )]
    fn render(
        &self,
        Parameters(RenderArgs {
            views,
            size,
            labels,
            bones,
        }): Parameters<RenderArgs>,
    ) -> Result<CallToolResult, String> {
        let file = self.file();
        let project = crate::load(opened(&file)?).map_err(text)?;
        let views = views
            .iter()
            .map(|name| name.parse())
            .collect::<Result<Vec<View>, _>>()
            .map_err(text)?;
        let image = crate::draw(&project, views, size, labels.as_deref(), bones).map_err(text)?;
        Ok(CallToolResult::success(vec![picture(&image)]))
    }

    #[tool(
        description = "Draw a clip of the open project as a contact sheet: frames read row by \
        row, all framed alike so that movement shows. Returns the picture and the time of each \
        frame."
    )]
    fn render_clip(
        &self,
        Parameters(RenderClipArgs {
            clip,
            view,
            frames,
            size,
        }): Parameters<RenderClipArgs>,
    ) -> Result<CallToolResult, String> {
        let file = self.file();
        let project = crate::load(opened(&file)?).map_err(text)?;
        let view = view.map(|name| name.parse()).transpose().map_err(text)?;
        let (image, times) = crate::sheet(&project, &clip, view, frames, size).map_err(text)?;
        Ok(CallToolResult::success(vec![
            picture(&image),
            ContentBlock::text(crate::frame_times(&times)),
        ]))
    }

    #[tool(
        description = "Write the open project as a model for a game engine, with its \
        materials, skeleton and clips: GLB for Godot, FBX for Unity."
    )]
    fn export(
        &self,
        Parameters(ExportArgs { path }): Parameters<ExportArgs>,
    ) -> Result<String, String> {
        let file = self.file();
        let project = crate::load(opened(&file)?).map_err(text)?;
        let path = std::path::absolute(&path).map_err(|e| format!("not a usable path: {e}"))?;
        ochre_export::export(&project, &path).map_err(text)?;
        Ok(format!("wrote {}", path.display()))
    }

    fn file(&self) -> MutexGuard<'_, Option<PathBuf>> {
        // The path is assigned in one step, so a panic cannot leave it half written.
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[tool_handler(
    name = "ochre",
    instructions = "Ochre builds low-poly game models. Call open_project first, \
change the model with apply, then look at it with render and check numbers with inspect.

Units are metres. The axes are right-handed with Y up and the floor at Y = 0. Models face +Z, \
so the model's own left is +X. Rotations are in degrees about X, then Y, then Z. A part's \
position, rotation and scale place it in the model; mesh commands (extrude, inset, move faces or \
vertices, bevel, loop cut) and the face normals and centres that inspect lists use the part's own axes, \
before that transform.

Materials, parts and bones are referred to by name, faces by id. Add a material before the \
first part.

For details such as eyes, a mouth or stripes, paint on a part instead of adding geometry: \
paint_fill colours faces and paint_brush dabs or draws lines at points on the surface, both over \
the material colour; erase_brush takes paint off again. Brush points are in the part's own axes, so take them from the face centres \
and vertices that inspect lists. Shape a part before painting it, since brush paint stays where \
it was put when the surface moves. Check the result with render.

To put a PNG or JPEG file on a model, import it once with add_picture and its file path. \
add_sticker lays it on one spot of a part, such as a logo or a face; set_sticker moves, resizes \
and turns it. paint_picture repeats it over a part or faces, such as bricks or cloth. Neither \
needs UVs, and both are paint: later paint covers them and clear_paint removes them.

set_part_group puts parts into a named group, which the person selects and moves as one. To build \
a scene, make each model as its own project and copy it in with insert_project, which takes the \
file path, a group name, and where and how turned it goes. The copies are called \
\"group part\" and arrive at rest without the skeleton and clips.

To animate a model, give it bones (add_skeleton fits a whole set to a height, move_bone adjusts \
them) and bind each part to one with set_part_bone. A bone's head is its joint, in model space. \
At rest every bone has the model's axes, so for a limb hanging down a negative X rotation swings \
it forward. Render with bones to see the joints. For one continuous arm or leg, cut rings around each joint (loop_cut) and use \
bend_part, which makes it bend smoothly instead of turning with one bone.

Then add a clip (add_clip) and pose it with set_keyframe; a keyframe lists only the bones it \
poses. mirror_keyframe swaps left and right, which gives the second step of a walk. inspect lists \
the keyframes. Look at the movement with render_clip, and check heights with inspect at a clip and time. export writes the finished model for a game."
)]
impl ServerHandler for Server {}

fn picture(image: &Image) -> ContentBlock {
    ContentBlock::image(STANDARD.encode(image.to_png()), "image/png")
}

fn opened(file: &Option<PathBuf>) -> Result<&Path, String> {
    file.as_deref()
        .ok_or_else(|| "no project is open; call open_project with a file path first".to_owned())
}

fn text(error: Error) -> String {
    error.to_string()
}
