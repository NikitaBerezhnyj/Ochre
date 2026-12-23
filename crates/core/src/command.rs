use serde::{Deserialize, Serialize};

use crate::{Error, Face, Material, Part, Project, Transform};

/// One change to a project. Materials, parts and bones are referred to by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    AddMaterial {
        name: String,
        color: [f32; 3],
        #[serde(default = "default_roughness")]
        roughness: f32,
        #[serde(default)]
        metallic: f32,
    },
    /// Changes only the given properties.
    SetMaterial {
        name: String,
        color: Option<[f32; 3]>,
        roughness: Option<f32>,
        metallic: Option<f32>,
    },
    RenameMaterial {
        name: String,
        new_name: String,
    },
    DuplicateMaterial {
        name: String,
        new_name: String,
    },
    DeleteMaterial {
        name: String,
    },
    /// Faces list indices into `vertices`, counter-clockwise seen from outside.
    /// Face ids are numbered from 0 in the given order.
    AddPart {
        name: String,
        material: String,
        vertices: Vec<[f32; 3]>,
        faces: Vec<Vec<usize>>,
        #[serde(default)]
        transform: Transform,
    },
    RenamePart {
        name: String,
        new_name: String,
    },
    DuplicatePart {
        name: String,
        new_name: String,
    },
    DeletePart {
        name: String,
    },
    /// Changes only the given components; rotation is in degrees.
    SetPartTransform {
        name: String,
        position: Option<[f32; 3]>,
        rotation: Option<[f32; 3]>,
        scale: Option<[f32; 3]>,
    },
    SetPartMaterial {
        name: String,
        material: String,
    },
}

fn default_roughness() -> f32 {
    0.8
}

impl Command {
    /// May leave the project invalid; the editor validates afterwards.
    pub(crate) fn apply(&self, project: &mut Project) -> Result<(), Error> {
        match self.clone() {
            Self::AddMaterial {
                name,
                color,
                roughness,
                metallic,
            } => project.materials.push(Material {
                name,
                color,
                roughness,
                metallic,
            }),
            Self::SetMaterial {
                name,
                color,
                roughness,
                metallic,
            } => {
                let material = material(project, &name)?;
                material.color = color.unwrap_or(material.color);
                material.roughness = roughness.unwrap_or(material.roughness);
                material.metallic = metallic.unwrap_or(material.metallic);
            }
            Self::RenameMaterial { name, new_name } => {
                material(project, &name)?.name = new_name.clone();
                for part in project.parts.iter_mut().filter(|p| p.material == name) {
                    part.material = new_name.clone();
                }
            }
            Self::DuplicateMaterial { name, new_name } => {
                let mut copy = material(project, &name)?.clone();
                copy.name = new_name;
                project.materials.push(copy);
            }
            Self::DeleteMaterial { name } => {
                material(project, &name)?;
                let users: Vec<&str> = project
                    .parts
                    .iter()
                    .filter(|p| p.material == name)
                    .map(|p| p.name.as_str())
                    .collect();
                if !users.is_empty() {
                    return Err(Error::new(format!(
                        "material '{name}' is used by {}; give these parts another material first",
                        users.join(", ")
                    )));
                }
                project.materials.retain(|m| m.name != name);
            }
            Self::AddPart {
                name,
                material,
                vertices,
                faces,
                transform,
            } => {
                let faces: Vec<Face> = (0..)
                    .zip(faces)
                    .map(|(id, vertices)| Face { id, vertices })
                    .collect();
                project.parts.push(Part {
                    name,
                    material,
                    bone: None,
                    transform,
                    vertices,
                    next_face_id: faces.len() as u32,
                    faces,
                });
            }
            Self::RenamePart { name, new_name } => part(project, &name)?.name = new_name,
            Self::DuplicatePart { name, new_name } => {
                let mut copy = part(project, &name)?.clone();
                copy.name = new_name;
                project.parts.push(copy);
            }
            Self::DeletePart { name } => {
                part(project, &name)?;
                project.parts.retain(|p| p.name != name);
            }
            Self::SetPartTransform {
                name,
                position,
                rotation,
                scale,
            } => {
                let transform = &mut part(project, &name)?.transform;
                transform.position = position.unwrap_or(transform.position);
                transform.rotation = rotation.unwrap_or(transform.rotation);
                transform.scale = scale.unwrap_or(transform.scale);
            }
            Self::SetPartMaterial { name, material } => part(project, &name)?.material = material,
        }
        Ok(())
    }
}

fn material<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Material, Error> {
    project
        .materials
        .iter_mut()
        .find(|m| m.name == name)
        .ok_or_else(|| Error::new(format!("there is no material named '{name}'")))
}

fn part<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Part, Error> {
    project
        .parts
        .iter_mut()
        .find(|p| p.name == name)
        .ok_or_else(|| Error::new(format!("there is no part named '{name}'")))
}
