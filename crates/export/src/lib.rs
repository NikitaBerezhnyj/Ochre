//! Writes a project as a file that game engines read.

mod fbx;
mod glb;

use std::collections::HashMap;
use std::path::Path;

use ochre_core::{Error, Part, Project, Surface, Texture};

pub use glb::glb;

/// Keyframe samples per second.
const RATE: f32 = 30.0;

/// Writes the project to `path` in the format its extension names.
pub fn export(project: &Project, path: &Path) -> Result<(), Error> {
    let extension = path.extension().and_then(|e| e.to_str());
    let file = match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("glb") => glb(project)?,
        Some("fbx") => {
            let model = path.file_stem().unwrap_or_default().to_string_lossy();
            fbx::fbx(project, &model)?
        }
        _ => {
            return Err(Error::new(format!(
                "cannot export to {}: give the file a name ending in .glb or .fbx",
                path.display()
            )));
        }
    };
    std::fs::write(path, file)
        .map_err(|e| Error::new(format!("cannot write {}: {e}", path.display())))
}

fn surfaces(project: &Project) -> Result<Vec<Surface<'_>>, Error> {
    let surfaces = project.surfaces();
    if surfaces.is_empty() {
        return Err(Error::new(
            "there is nothing to export; add a part first with a shape command such as add_box",
        ));
    }
    Ok(surfaces)
}

/// How the parts are divided into the meshes of a file.
struct Layout<'a> {
    /// The painted parts. Each has a material of its own after the project's, to hold its
    /// texture.
    painted: Vec<&'a Part>,
    meshes: Vec<Mesh<'a>>,
}

struct Mesh<'a> {
    name: &'a str,
    skinned: bool,
    /// With the number of the material of each.
    faces: Vec<(usize, &'a Part, &'a Surface<'a>)>,
}

/// Parts bound to bones become one skinned mesh; every other part is a static mesh of its
/// own.
fn layout<'a>(
    project: &'a Project,
    surfaces: &'a [Surface<'a>],
    textures: &HashMap<&str, Texture>,
) -> Layout<'a> {
    let painted: Vec<&Part> = project
        .parts
        .iter()
        .filter(|p| textures.contains_key(p.name.as_str()))
        .collect();
    let mut meshes = Vec::new();
    let mut skinned = Vec::new();
    for part in &project.parts {
        let material = match painted.iter().position(|p| p.name == part.name) {
            Some(index) => project.materials.len() + index,
            None => material_index(project, &part.material),
        };
        let faces = surfaces.iter().filter(|s| s.part == part.name);
        let faces: Vec<_> = faces.map(|s| (material, part, s)).collect();
        if part.bone.is_some() {
            skinned.extend(faces);
        } else if !faces.is_empty() {
            meshes.push(Mesh {
                name: &part.name,
                skinned: false,
                faces,
            });
        }
    }
    if !skinned.is_empty() {
        meshes.push(Mesh {
            name: "Body",
            skinned: true,
            faces: skinned,
        });
    }
    Layout { painted, meshes }
}

fn png(texture: &Texture) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, texture.size, texture.size);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(texture.pixels.as_flattened()))
        .expect("the pixels match the size and memory can be written");
    data
}

fn material_index(project: &Project, name: &str) -> usize {
    let found = project.materials.iter().position(|m| m.name == name);
    found.expect("a valid project has every material it names")
}

fn joint(project: &Project, name: &str) -> usize {
    let found = project.skeleton.iter().position(|b| b.name == name);
    found.expect("a valid project has every bone it names")
}

/// A node name no bone has. Godot names other nodes before bones, so a bone sharing its
/// name with one would be renamed.
fn free(project: &Project, name: &str) -> String {
    let mut name = name.to_owned();
    while project.skeleton.iter().any(|b| b.name == name) {
        name.push_str(" mesh");
    }
    name
}

/// Where a bone's joint is from its parent's at rest.
fn rest(project: &Project, name: &str) -> [f32; 3] {
    let bone = &project.skeleton[joint(project, name)];
    let parent = bone.parent.as_ref();
    let origin = parent.map_or([0.0; 3], |p| project.skeleton[joint(project, p)].head);
    std::array::from_fn(|a| bone.head[a] - origin[a])
}

/// Any tangent will do, there being no normal maps, but without one Godot's import bends
/// normals when it compresses the mesh.
fn tangent([x, y, z]: [f32; 3]) -> [f32; 4] {
    // A face with no area has no normal to stand square to.
    let [a, b, c] = if [x, y, z] == [0.0; 3] {
        [1.0, 0.0, 0.0]
    } else if x.abs() < 0.9 {
        [0.0, z, -y]
    } else {
        [-z, 0.0, x]
    };
    let length = (a * a + b * b + c * c).sqrt();
    [a / length, b / length, c / length, 1.0]
}

/// From sRGB, which the project keeps, to the linear light glTF wants.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Every 1/30 s from the start, and the end itself.
fn times(length: f32) -> Vec<f32> {
    let steps = (length * RATE - 1e-3).ceil().max(1.0) as u32;
    let mut times: Vec<f32> = (0..steps).map(|i| i as f32 / RATE).collect();
    times.push(length);
    times
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_face_with_no_area_still_gets_a_tangent() {
        assert_eq!(super::tangent([0.0; 3]), [1.0, 0.0, 0.0, 1.0]);
    }
}
