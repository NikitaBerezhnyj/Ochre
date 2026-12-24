//! What a project contains, in a form meant for an AI to read.

use ochre_core::{Bone, Clip, Error, Material, Part, Pose, Project, Stroke, Surface};
use serde::Serialize;

#[derive(Serialize)]
pub struct Summary<'a> {
    /// In model space, like the bounds of each part. Absent when there are no faces.
    bounds: Option<Bounds>,
    materials: &'a [Material],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pictures: Vec<PictureSummary<'a>>,
    parts: Vec<PartSummary<'a>>,
    bones: Vec<Bone>,
    clips: &'a [Clip],
}

/// A picture without its pixels.
#[derive(Serialize)]
struct PictureSummary<'a> {
    name: &'a str,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct StickerSummary<'a> {
    sticker: &'a str,
    picture: &'a str,
    /// In the part's own axes.
    position: [f32; 3],
    width: f32,
    rotation: f32,
}

#[derive(Serialize)]
struct PartSummary<'a> {
    name: &'a str,
    material: &'a str,
    bone: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<&'a str>,
    /// The chain a smoothly bending part follows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bends: Vec<&'a str>,
    position: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
    /// The sharp angle of a smoothly shaded part; null when its faces are flat.
    smooth: Option<f32>,
    /// How many times it has been painted on.
    #[serde(skip_serializing_if = "is_zero")]
    paint_strokes: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stickers: Vec<StickerSummary<'a>>,
    bounds: Option<Bounds>,
    vertex_count: usize,
    face_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    part_space: Option<Mesh<'a>>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Serialize)]
struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

/// In the part's own axes, before its transform, as mesh commands see it.
#[derive(Serialize)]
struct Mesh<'a> {
    /// The position in this list is the vertex index.
    vertices: Vec<[f32; 3]>,
    faces: Vec<Face<'a>>,
}

#[derive(Serialize)]
struct Face<'a> {
    id: u32,
    normal: [f32; 3],
    centre: [f32; 3],
    vertices: &'a [usize],
}

impl Summary<'_> {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a summary has only string keys")
    }
}

/// `detail` names the part whose mesh is listed too. With a clip and a time, bounds and
/// bone heads are those of that moment instead of the rest pose.
pub fn inspect<'a>(
    project: &'a Project,
    detail: Option<&str>,
    at: Option<(&str, f32)>,
) -> Result<Summary<'a>, Error> {
    if let Some(name) = detail {
        project.part(name)?;
    }
    let pose = match at {
        Some((clip, time)) => project.clip(clip)?.pose_at(time),
        None => Pose::new(),
    };
    let surfaces = project.posed_surfaces(&pose);
    let bones = project
        .skeleton
        .iter()
        .zip(project.posed_heads(&pose))
        .map(|(bone, head)| Bone {
            head: tidy(head),
            ..bone.clone()
        })
        .collect();
    let parts = project
        .parts
        .iter()
        .map(|part| PartSummary {
            name: &part.name,
            material: &part.material,
            bone: part.bone.as_deref(),
            group: part.group.as_deref(),
            bends: project.bending_bones(part),
            position: part.transform.position,
            rotation: part.transform.rotation,
            scale: part.transform.scale,
            smooth: part.smooth,
            paint_strokes: part.paint.len(),
            stickers: stickers(part),
            bounds: bounds(surfaces.iter().filter(|s| s.part == part.name)),
            vertex_count: part.vertices.len(),
            face_count: part.faces.len(),
            part_space: (detail == Some(&part.name)).then(|| mesh(part)),
        })
        .collect();
    Ok(Summary {
        bounds: bounds(surfaces.iter()),
        materials: &project.materials,
        pictures: project
            .pictures
            .iter()
            .map(|picture| PictureSummary {
                name: &picture.name,
                width: picture.image.width(),
                height: picture.image.height(),
            })
            .collect(),
        parts,
        bones,
        clips: &project.clips,
    })
}

fn stickers(part: &Part) -> Vec<StickerSummary<'_>> {
    part.paint
        .iter()
        .filter_map(|stroke| match stroke {
            Stroke::Sticker {
                name,
                picture,
                centre,
                width,
                rotation,
                ..
            } => Some(StickerSummary {
                sticker: name,
                picture,
                position: tidy(*centre),
                width: *width,
                rotation: *rotation,
            }),
            _ => None,
        })
        .collect()
}

fn bounds<'a>(surfaces: impl Iterator<Item = &'a Surface<'a>>) -> Option<Bounds> {
    let mut points = surfaces.flat_map(|s| &s.points);
    let &first = points.next()?;
    let (min, max) = points.fold((first, first), |(min, max), p| {
        (
            std::array::from_fn(|a| min[a].min(p[a])),
            std::array::from_fn(|a| max[a].max(p[a])),
        )
    });
    Some(Bounds {
        min: tidy(min),
        max: tidy(max),
    })
}

fn mesh(part: &Part) -> Mesh<'_> {
    Mesh {
        vertices: part.vertices.iter().map(|&v| tidy(v)).collect(),
        faces: part
            .faces
            .iter()
            .map(|face| {
                let (normal, centre) = part.face_geometry(face);
                Face {
                    id: face.id,
                    normal: tidy(normal),
                    centre: tidy(centre),
                    vertices: &face.vertices,
                }
            })
            .collect(),
    }
}

/// Rounds away the noise of computed coordinates, `-0.0` included.
fn tidy(v: [f32; 3]) -> [f32; 3] {
    v.map(|c| (c * 1e5).round() / 1e5 + 0.0)
}
