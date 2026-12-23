//! The open project and what the window draws of it.

use std::path::{Path, PathBuf};

use ochre_core::{Command, Editor, Error, Project};
use serde::Serialize;

#[derive(Default)]
pub struct Document {
    editor: Editor,
    path: Option<PathBuf>,
    /// What is on disk, or an empty project if nothing is.
    saved: Project,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    path: Option<PathBuf>,
    unsaved: bool,
    can_undo: bool,
    can_redo: bool,
    parts: Vec<PartView>,
}

#[derive(Serialize)]
struct PartView {
    name: String,
    material: String,
    color: [f32; 3],
    position: [f32; 3],
    bone: Option<String>,
    /// Three corners of three numbers per triangle, in model space.
    positions: Vec<f32>,
    /// One per corner, so that faces are shaded flat.
    normals: Vec<f32>,
}

impl Document {
    /// Leaves the open project as it is if the file cannot be read.
    pub fn open(&mut self, path: PathBuf) -> Result<(), Error> {
        let project = Project::load(&path)?;
        *self = Self {
            editor: Editor::new(project.clone())?,
            path: Some(path),
            saved: project,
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

    pub fn export(&self, path: &Path) -> Result<(), Error> {
        ochre_export::export(self.editor.project(), path)
    }

    pub fn apply(&mut self, command: &Command) -> Result<(), Error> {
        self.editor.apply(command)
    }

    pub fn undo(&mut self) {
        self.editor.undo();
    }

    pub fn redo(&mut self) {
        self.editor.redo();
    }

    pub fn view(&self) -> View {
        let project = self.editor.project();
        let surfaces = project.surfaces();
        let parts = project.parts.iter().map(|part| {
            let material = project.materials.iter().find(|m| m.name == part.material);
            let mut positions = Vec::new();
            let mut normals = Vec::new();
            for surface in surfaces.iter().filter(|s| s.part == part.name) {
                for &corner in surface.triangles.iter().flatten() {
                    positions.extend(surface.points[corner]);
                    normals.extend(surface.normal);
                }
            }
            PartView {
                name: part.name.clone(),
                material: part.material.clone(),
                color: material
                    .expect("a valid project has every material it names")
                    .color,
                position: part.transform.position,
                bone: part.bone.clone(),
                positions,
                normals,
            }
        });
        View {
            path: self.path.clone(),
            unsaved: project != &self.saved,
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            parts: parts.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed() -> Document {
        let mut document = Document::default();
        for command in [
            r#"{"type":"add_material","name":"Skin","color":[1,0.5,0]}"#,
            r#"{"type":"add_box","name":"Body","material":"Skin","size":[1,1,1]}"#,
        ] {
            document
                .apply(&serde_json::from_str(command).unwrap())
                .unwrap();
        }
        document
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
