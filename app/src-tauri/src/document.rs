//! The open project and what the window draws of it.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use ochre_core::{
    Clip, Command, CutEdge, Editor, Error, Faces, Pose, Project, Sticker, Surface, Texture,
};
use serde::Serialize;

#[derive(Default)]
pub struct Document {
    editor: Editor,
    path: Option<PathBuf>,
    /// What is on disk, or an empty project if nothing is.
    saved: Project,
    baked: Baked,
}

/// Textures by what they were baked from, so that only a part that changed is baked anew.
#[derive(Default)]
struct Baked {
    textures: HashMap<String, Texture>,
    /// Those of the parts sent last, which the window may still be about to ask for.
    sent: HashSet<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    path: Option<PathBuf>,
    unsaved: bool,
    can_undo: bool,
    can_redo: bool,
    parts: Vec<PartView>,
    materials: Vec<MaterialView>,
    bones: Vec<BoneView>,
    clips: Vec<Clip>,
    /// The names of the imported pictures.
    pictures: Vec<String>,
}

#[derive(Serialize)]
struct BoneView {
    name: String,
    parent: Option<String>,
    head: [f32; 3],
}

/// A moment of a clip: the pose, and the matrix of each bone in the order of the view.
#[derive(Serialize)]
pub struct Posed {
    pose: Pose,
    matrices: Vec<[f32; 16]>,
}

/// A loop cut that could be made, and the line it would draw.
#[derive(Serialize)]
pub struct Loop {
    /// The ends of the edge it starts from.
    edge: [usize; 2],
    /// Two ends of three numbers per segment, in model space.
    lines: Vec<f32>,
}

#[derive(Serialize)]
struct MaterialView {
    name: String,
    color: [f32; 3],
}

#[derive(Serialize)]
pub struct PartView {
    name: String,
    material: String,
    color: [f32; 3],
    position: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
    bone: Option<String>,
    group: Option<String>,
    /// The chain a smoothly bending part follows, from the top down; empty otherwise.
    bends: Vec<String>,
    /// For a bending part, four bone indices and their shares for each corner.
    joints: Vec<u16>,
    weights: Vec<f32>,
    /// The sharp angle of a smoothly shaded part.
    smooth: Option<f32>,
    /// Three corners of three numbers per triangle, in model space.
    positions: Vec<f32>,
    /// One per corner.
    normals: Vec<f32>,
    /// The face id of each triangle.
    faces: Vec<u32>,
    /// Names the texture of a painted part.
    paint: Option<String>,
    /// Where each corner is on the texture.
    uvs: Vec<f32>,
    /// The topmost last.
    stickers: Vec<Sticker>,
}

impl Document {
    /// Leaves the open project as it is if the file cannot be read.
    pub fn open(&mut self, path: PathBuf) -> Result<(), Error> {
        let project = Project::load(&path)?;
        *self = Self {
            editor: Editor::new(project.clone())?,
            path: Some(path),
            saved: project,
            baked: Baked::default(),
        };
        Ok(())
    }

    /// Without a path, saves where the project came from.
    pub fn save(&mut self, path: Option<PathBuf>) -> Result<(), Error> {
        let path = path
            .or_else(|| self.path.clone())
            .ok_or_else(|| Error::new("choose where to save the project"))?;
        self.editor.project().save(&path)?;
        self.path = Some(path);
        self.saved = self.editor.project().clone();
        Ok(())
    }

    /// Answers the CLI and MCP, which mean `file`: `None` if another project is open,
    /// otherwise the project after the commands.
    pub fn serve(&mut self, file: &Path, commands: &[Command]) -> Option<Result<Project, Error>> {
        if !ochre_link::same_file(self.path.as_deref()?, file) {
            return None;
        }
        let applied = match commands {
            [] => Ok(()),
            _ => self.apply(commands),
        };
        Some(applied.map(|()| self.editor.project().clone()))
    }

    pub fn export(&self, path: &Path) -> Result<(), Error> {
        ochre_export::export(self.editor.project(), path)
    }

    /// Applies the commands as one undo step, reading the files they name.
    pub fn import(&mut self, mut commands: Vec<Command>) -> Result<(), Error> {
        read_files(&mut commands)?;
        self.apply(&commands)
    }

    /// Applies the commands as one undo step.
    pub fn apply(&mut self, commands: &[Command]) -> Result<(), Error> {
        run(&mut self.editor, commands)
    }

    /// The parts as they would be after the commands, which are not applied.
    pub fn preview(&mut self, mut commands: Vec<Command>) -> Result<Vec<PartView>, Error> {
        read_files(&mut commands)?;
        let mut editor = Editor::new(self.editor.project().clone())?;
        run(&mut editor, &commands)?;
        Ok(parts(editor.project(), &mut self.baked))
    }

    /// The RGBA pixels of a texture that a recent view or preview named.
    pub fn texture(&self, paint: &str) -> Option<Vec<u8>> {
        let pixels = self.baked.textures.get(paint)?.pixels.iter();
        Some(pixels.flat_map(|&[r, g, b]| [r, g, b, 255]).collect())
    }

    /// The skeleton `time` seconds into a clip, or at rest without one, as it would be
    /// after the commands, which are not applied.
    pub fn pose(
        &self,
        commands: &[Command],
        clip: Option<&str>,
        time: f32,
    ) -> Result<Posed, Error> {
        if commands.is_empty() {
            return posed(self.editor.project(), clip, time);
        }
        let mut editor = Editor::new(self.editor.project().clone())?;
        run(&mut editor, commands)?;
        posed(editor.project(), clip, time)
    }

    /// How far the middle of `face` moves in model space when `faces` are pulled out by 1.
    pub fn pull_axis(&self, name: &str, faces: Vec<u32>, face: u32) -> Result<[f32; 3], Error> {
        let mut editor = Editor::new(self.editor.project().clone())?;
        editor.apply(&Command::ExtrudeFaces {
            name: name.to_owned(),
            faces: Faces::Ids(faces),
            distance: 1.0,
        })?;
        let middle = |project: &Project| {
            let surfaces = project.surfaces();
            let surface = surfaces.iter().find(|s| s.part == name && s.face == face);
            let points = &surface
                .ok_or_else(|| Error::new("that face is gone"))?
                .points;
            Ok::<[f32; 3], Error>(std::array::from_fn(|a| {
                points.iter().map(|p| p[a]).sum::<f32>() / points.len() as f32
            }))
        };
        let (from, to) = (middle(self.editor.project())?, middle(editor.project())?);
        Ok(std::array::from_fn(|a| to[a] - from[a]))
    }

    /// The loop cut across the edge of `face` nearest to `point`, given in model space.
    pub fn loop_at(&self, name: &str, face: u32, point: [f32; 3]) -> Result<Loop, Error> {
        let project = self.editor.project();
        let old = project.part(name)?.vertices.len();
        let surfaces = project.surfaces();
        let surface = surfaces
            .iter()
            .find(|s| s.part == name && s.face == face)
            .ok_or_else(|| Error::new("that face is gone"))?;
        let edge = sides(surface)
            .min_by(|&(a, b), &(c, d)| {
                let away =
                    |i: usize, j: usize| distance(point, surface.points[i], surface.points[j]);
                away(a, b).total_cmp(&away(c, d))
            })
            .map(|(a, b)| [surface.vertices[a], surface.vertices[b]])
            .expect("a face has sides");

        let mut editor = Editor::new(project.clone())?;
        editor.apply(&Command::LoopCut {
            name: name.to_owned(),
            edge: CutEdge::Vertices(edge),
            cuts: 1,
        })?;
        let mut lines = Vec::new();
        for surface in editor.project().surfaces() {
            if surface.part != name {
                continue;
            }
            // With one cut, only the new line joins two new vertices.
            for (a, b) in sides(&surface) {
                if surface.vertices[a] >= old && surface.vertices[b] >= old {
                    lines.extend(surface.points[a]);
                    lines.extend(surface.points[b]);
                }
            }
        }
        Ok(Loop { edge, lines })
    }

    pub fn undo(&mut self) {
        self.editor.undo();
    }

    pub fn redo(&mut self) {
        self.editor.redo();
    }

    pub fn view(&mut self) -> View {
        let project = self.editor.project();
        View {
            path: self.path.clone(),
            unsaved: project != &self.saved,
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            parts: parts(project, &mut self.baked),
            materials: project
                .materials
                .iter()
                .map(|m| MaterialView {
                    name: m.name.clone(),
                    color: m.color,
                })
                .collect(),
            bones: project
                .skeleton
                .iter()
                .map(|b| BoneView {
                    name: b.name.clone(),
                    parent: b.parent.clone(),
                    head: b.head,
                })
                .collect(),
            clips: project.clips.clone(),
            pictures: project.pictures.iter().map(|p| p.name.clone()).collect(),
        }
    }
}

/// A single command keeps its error free of its place in a batch.
fn run(editor: &mut Editor, commands: &[Command]) -> Result<(), Error> {
    match commands {
        [command] => editor.apply(command),
        _ => editor.apply_batch(commands),
    }
}

/// The corners at the two ends of each side of a face.
fn sides(surface: &Surface) -> impl Iterator<Item = (usize, usize)> {
    let count = surface.points.len();
    (0..count).map(move |i| (i, (i + 1) % count))
}

/// From a point to the nearest point of a segment.
fn distance(point: [f32; 3], from: [f32; 3], to: [f32; 3]) -> f32 {
    let along: [f32; 3] = std::array::from_fn(|a| to[a] - from[a]);
    let off: [f32; 3] = std::array::from_fn(|a| point[a] - from[a]);
    let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let t = (dot(off, along) / dot(along, along).max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    let gap: [f32; 3] = std::array::from_fn(|a| off[a] - along[a] * t);
    dot(gap, gap).sqrt()
}

fn posed(project: &Project, clip: Option<&str>, time: f32) -> Result<Posed, Error> {
    let pose = match clip {
        Some(name) => {
            let clip = project.clip(name)?;
            // A loop wraps its end onto its start, which would hide a keyframe there.
            if clip.looping && time >= clip.length {
                let mut held = clip.clone();
                held.looping = false;
                held.pose_at(time)
            } else {
                clip.pose_at(time)
            }
        }
        None => Pose::new(),
    };
    let matrices = project.posed_matrices(&pose);
    Ok(Posed { pose, matrices })
}

fn parts(project: &Project, baked: &mut Baked) -> Vec<PartView> {
    let surfaces = project.surfaces();
    let mut sent = HashSet::new();
    let parts = project.parts.iter().map(|part| {
        let color = project
            .materials
            .iter()
            .find(|m| m.name == part.material)
            .expect("a valid project has every material it names")
            .color;
        let own: Vec<&Surface> = surfaces.iter().filter(|s| s.part == part.name).collect();
        let paint = (!part.paint.is_empty()).then(|| {
            let mut hasher = DefaultHasher::new();
            format!("{part:?}{color:?}{:?}", project.pictures).hash(&mut hasher);
            format!("{:x}", hasher.finish())
        });
        let texture = paint.as_ref().map(|key| {
            sent.insert(key.clone());
            let entry = baked.textures.entry(key.clone());
            &*entry.or_insert_with(|| Texture::bake(part, &own, &project.pictures))
        });
        let mut uvs = Vec::new();
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut faces = Vec::new();
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        for surface in own {
            for triangle in &surface.triangles {
                faces.push(surface.face);
                for &corner in triangle {
                    positions.extend(surface.points[corner]);
                    normals.extend(surface.normals[corner]);
                    if let Some(texture) = texture {
                        uvs.extend(texture.uvs(surface.face)[corner]);
                    }
                    if !part.weights.is_empty()
                        && let Some((four, shares)) =
                            project.vertex_skin(part, surface.vertices[corner])
                    {
                        joints.extend(four);
                        weights.extend(shares);
                    }
                }
            }
        }
        PartView {
            name: part.name.clone(),
            material: part.material.clone(),
            color,
            position: part.transform.position,
            rotation: part.transform.rotation,
            scale: part.transform.scale,
            bone: part.bone.clone(),
            group: part.group.clone(),
            bends: project
                .bending_bones(part)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            joints,
            weights,
            smooth: part.smooth,
            positions,
            normals,
            faces,
            paint,
            uvs,
            stickers: project.stickers(part),
        }
    });
    let parts = parts.collect();
    baked
        .textures
        .retain(|key, _| sent.contains(key) || baked.sent.contains(key));
    baked.sent = sent;
    parts
}

fn read_files(commands: &mut [Command]) -> Result<(), Error> {
    for command in commands {
        command.read_file(|path| std::fs::read(path))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(json: &str) -> Vec<Command> {
        serde_json::from_str(json).unwrap()
    }

    fn boxed() -> Document {
        let mut document = Document::default();
        for command in [
            r#"[{"type":"add_material","name":"Skin","color":[1,0.5,0]}]"#,
            r#"[{"type":"add_box","name":"Body","material":"Skin","size":[1,1,1]}]"#,
        ] {
            document.apply(&commands(command)).unwrap();
        }
        document
    }

    #[test]
    fn a_batch_is_one_step_and_a_preview_changes_nothing() {
        let mut document = boxed();
        let copy = commands(
            r#"[{"type":"duplicate_part","name":"Body","new_name":"Arm"},
                {"type":"set_part_transform","name":"Arm","position":[2,0,0]}]"#,
        );
        assert_eq!(
            document.preview(copy.clone()).unwrap()[1].position,
            [2.0, 0.0, 0.0]
        );
        assert_eq!(document.view().parts.len(), 1);

        document.apply(&copy).unwrap();
        assert_eq!(document.view().parts.len(), 2);
        document.undo();
        assert_eq!(document.view().parts.len(), 1);
        assert!(document.view().can_redo);
    }

    #[test]
    fn the_pull_axis_follows_the_turn_and_size_of_the_part() {
        let mut document = boxed();
        document
            .apply(&commands(
                r#"[{"type":"set_part_transform","name":"Body","rotation":[0,0,90],"scale":[1,3,1]}]"#,
            ))
            .unwrap();
        // Face 2 is the +y side of a box, which this turn points towards -x.
        let axis = document.pull_axis("Body", vec![2], 2).unwrap();
        for (got, expected) in axis.into_iter().zip([-3.0, 0.0, 0.0]) {
            assert!((got - expected).abs() < 1e-4, "{axis:?}");
        }
    }

    #[test]
    fn a_loop_is_found_from_a_point_on_a_placed_part() {
        let mut document = boxed();
        document
            .apply(&commands(
                r#"[{"type":"set_part_transform","name":"Body","position":[5,0,0],"scale":[-2,1,1]}]"#,
            ))
            .unwrap();
        // Face 4 is the +z side; the point is by its right edge, which is upright.
        let found = document.loop_at("Body", 4, [5.9, 0.1, 0.5]).unwrap();
        assert_eq!(found.lines.len(), 4 * 2 * 2 * 3);
        assert!(found.lines.chunks(3).all(|p| p[1] == 0.0));
        assert_eq!(document.view().parts[0].faces.len(), 6 * 2);
    }

    #[test]
    fn the_view_has_triangles_and_follows_undo() {
        let mut document = boxed();
        let view = document.view();
        assert_eq!(view.parts[0].positions.len(), 6 * 2 * 3 * 3);
        assert_eq!(view.parts[0].normals.len(), view.parts[0].positions.len());
        assert!(view.unsaved && view.can_undo && !view.can_redo);

        document.undo();
        assert!(document.view().parts.is_empty());
        document.redo();
        assert_eq!(document.view().parts.len(), 1);
    }

    #[test]
    fn paint_comes_with_a_texture_that_changes_only_with_the_part() {
        let mut document = boxed();
        document
            .apply(&commands(
                r#"[{"type":"duplicate_part","name":"Body","new_name":"Head"},
                    {"type":"paint_fill","name":"Body","color":[0,0,1]}]"#,
            ))
            .unwrap();
        let view = document.view();
        let paint = view.parts[0].paint.clone().unwrap();
        assert_eq!(
            view.parts[0].uvs.len(),
            view.parts[0].positions.len() / 3 * 2
        );
        assert!(view.parts[1].paint.is_none() && view.parts[1].uvs.is_empty());
        let pixels = document.texture(&paint).unwrap();
        assert!(pixels.chunks(4).any(|p| p == [0, 0, 255, 255]));

        let dab = commands(
            r#"[{"type":"paint_brush","name":"Head","color":[0,0,0],"points":[[0,0,0.5]],"radius":0.1}]"#,
        );
        let previewed = document.preview(dab.clone()).unwrap();
        assert_eq!(previewed[0].paint.as_ref(), Some(&paint));
        assert!(
            document
                .texture(previewed[1].paint.as_ref().unwrap())
                .is_some()
        );
        assert!(document.view().parts[1].paint.is_none());
    }

    #[test]
    fn a_bending_part_comes_with_its_skin() {
        let mut document = boxed();
        document
            .apply(&commands(
                r#"[{"type":"add_bone","name":"Upper","head":[0,0.5,0]},
                    {"type":"add_bone","name":"Lower","parent":"Upper","head":[0,0,0]},
                    {"type":"loop_cut","name":"Body","edge":{"axis":"y","position":0}},
                    {"type":"bend_part","name":"Body","bones":["Upper","Lower"]}]"#,
            ))
            .unwrap();
        let part = &document.view().parts[0];
        assert_eq!(part.bends, ["Upper", "Lower"]);
        assert_eq!(part.joints.len(), part.positions.len() / 3 * 4);
        assert_eq!(part.weights.len(), part.joints.len());
    }

    #[test]
    fn a_pose_follows_the_clip_and_a_preview_of_it_changes_nothing() {
        let mut document = boxed();
        document
            .apply(&commands(
                r#"[{"type":"add_bone","name":"Root","head":[0,0,0]},
                    {"type":"add_clip","name":"Wave","length":1,"loop":true},
                    {"type":"set_keyframe","clip":"Wave","time":0,"pose":{"Root":{}}},
                    {"type":"set_keyframe","clip":"Wave","time":1,"pose":{"Root":{"rotation":[0,0,90]}}}]"#,
            ))
            .unwrap();
        let turn = |posed: Posed| posed.pose["Root"].rotation[2];
        assert_eq!(turn(document.pose(&[], Some("Wave"), 0.5).unwrap()), 45.0);
        assert_eq!(turn(document.pose(&[], Some("Wave"), 1.0).unwrap()), 90.0);
        assert!(document.pose(&[], None, 0.5).unwrap().pose.is_empty());

        let key = commands(
            r#"[{"type":"set_keyframe","clip":"Wave","time":0.5,"pose":{"Root":{"rotation":[0,0,10]}}}]"#,
        );
        assert_eq!(turn(document.pose(&key, Some("Wave"), 0.5).unwrap()), 10.0);
        assert_eq!(document.view().clips[0].keyframes.len(), 2);
    }

    #[test]
    fn saves_reopens_and_keeps_the_project_when_a_file_is_broken() {
        let folder = std::env::temp_dir().join(format!("ochre-app-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("box.ochre");
        let broken = folder.join("broken.ochre");
        std::fs::write(&broken, "{").unwrap();

        let mut document = boxed();
        assert!(document.save(None).is_err());
        document.save(Some(file.clone())).unwrap();
        assert!(!document.view().unsaved);
        assert!(document.open(broken).is_err());
        assert_eq!(document.view().path.as_ref(), Some(&file));

        let mut reopened = Document::default();
        reopened.open(file).unwrap();
        let view = reopened.view();
        assert_eq!(view.parts[0].name, "Body");
        assert!(!view.unsaved && !view.can_undo);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
