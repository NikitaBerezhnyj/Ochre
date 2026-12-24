use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::clips;
use crate::insert;
use crate::loop_cut;
use crate::mesh_ops;
use crate::model::unknown;
use crate::paint;
use crate::shapes::{self, Mesh};
use crate::skeleton;
use crate::skin;
use crate::subdivide;
use crate::{
    Bone, Clip, CutEdge, Easing, Error, Face, Faces, Keyframe, Material, Part, Picture,
    PictureImage, Pose, Preset, Project, Stroke, Transform,
};

/// One change to a project. Materials, parts, bones and clips are referred to by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// A colour and surface finish that parts are made of.
    AddMaterial {
        name: String,
        /// sRGB, each channel from 0 to 1.
        color: [f32; 3],
        #[serde(default = "default_roughness")]
        roughness: f32,
        #[serde(default)]
        metallic: f32,
    },
    /// Changes only the given properties.
    SetMaterial {
        name: String,
        /// sRGB, each channel from 0 to 1.
        color: Option<[f32; 3]>,
        roughness: Option<f32>,
        metallic: Option<f32>,
    },
    /// Parts follow the new name.
    RenameMaterial { name: String, new_name: String },
    /// Copies a material under a new name.
    DuplicateMaterial { name: String, new_name: String },
    /// Only a material that no part uses can be deleted.
    DeleteMaterial { name: String },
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
    /// A box centred on `position`; `size` is along X, Y and Z.
    AddBox {
        name: String,
        material: String,
        size: [f32; 3],
        #[serde(default)]
        position: [f32; 3],
    },
    /// A flat rectangle facing up; `size` is along X and Z.
    AddPlane {
        name: String,
        material: String,
        size: [f32; 2],
        #[serde(default)]
        position: [f32; 3],
    },
    /// Stands along Y, centred on `position`.
    AddCylinder {
        name: String,
        material: String,
        radius: f32,
        height: f32,
        /// Sides around the Y axis, at least 3.
        segments: usize,
        #[serde(default)]
        position: [f32; 3],
    },
    /// Stands along Y with the tip up; `position` is halfway up.
    AddCone {
        name: String,
        material: String,
        radius: f32,
        height: f32,
        /// Sides around the Y axis, at least 3.
        segments: usize,
        #[serde(default)]
        position: [f32; 3],
    },
    /// A ball centred on `position`.
    AddSphere {
        name: String,
        material: String,
        radius: f32,
        /// Sides around the Y axis, at least 3.
        segments: usize,
        /// Bands from the bottom to the top, at least 2.
        rings: usize,
        #[serde(default)]
        position: [f32; 3],
    },
    /// A cylinder along Y with round ends, centred on `position`.
    AddCapsule {
        name: String,
        material: String,
        radius: f32,
        /// From tip to tip, more than twice the radius.
        height: f32,
        /// Sides around the Y axis, at least 3.
        segments: usize,
        /// Bands in each round end, at least 1.
        rings: usize,
        #[serde(default)]
        position: [f32; 3],
    },
    /// A line of `[radius, y]` points turned around the Y axis through `position`.
    /// Only the first and last radius may be 0; an end off the axis gets a flat cap.
    /// Face ids go band by band from the lower end of the profile, `segments` to a band:
    /// the first of each starts at +Z and the rest follow toward +X. Caps come last.
    AddRevolved {
        name: String,
        material: String,
        profile: Vec<[f32; 2]>,
        /// Sides around the Y axis, at least 3.
        segments: usize,
        #[serde(default)]
        position: [f32; 3],
    },
    /// Gives a part a new name.
    RenamePart { name: String, new_name: String },
    /// Copies a part under a new name, in the same place.
    DuplicatePart { name: String, new_name: String },
    /// Removes a part.
    DeletePart { name: String },
    /// Changes only the given components; rotation is in degrees.
    SetPartTransform {
        name: String,
        position: Option<[f32; 3]>,
        rotation: Option<[f32; 3]>,
        scale: Option<[f32; 3]>,
    },
    /// Gives a part another material. Paint on the part stays.
    SetPartMaterial { name: String, material: String },
    /// Shades a part as a rounded surface or as flat faces; its shape does not change.
    /// Edges where two faces meet at more than `sharp_angle` degrees stay sharp; left
    /// out, the angle stays as it was, or is 60.
    SetPartSmooth {
        name: String,
        smooth: bool,
        sharp_angle: Option<f32>,
    },
    /// Binds a part rigidly to a bone so that it moves with it; leave out `bone` to
    /// unbind. The part stays where it is, and no longer bends.
    SetPartBone { name: String, bone: Option<String> },
    /// Puts a part into a group, a label that parts share so that they are selected and
    /// moved together; leave out `group` to take it out. Groups do not nest, and a group
    /// lasts as long as a part names it.
    SetPartGroup { name: String, group: Option<String> },
    /// Copies every part of another project file into this one as the group `name`, with
    /// the materials, pictures and paint they use. Each part is called `name`, a space and
    /// its own name, such as "crab body". The skeleton and clips stay behind: the parts
    /// arrive as they stand at rest, attached to no bone.
    InsertProject {
        name: String,
        /// Path of the `.ochre` file, preferably absolute.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<PathBuf>,
        /// The content of the file, which `read_file` fills in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(skip)]
        data: Option<String>,
        /// Where the other model's origin goes.
        #[serde(default)]
        position: [f32; 3],
        /// Degrees about X, then Y, then Z, about that origin.
        #[serde(default)]
        rotation: [f32; 3],
    },
    /// Makes one continuous part, such as an arm or a leg, bend smoothly at joints:
    /// `bones` is a chain from the top down, such as ["UpperArm_L", "LowerArm_L"], and
    /// each vertex gets skin weights from where it is at rest. `blend` is how many metres
    /// around each joint share the two bones; left out, half the shorter bone. The part
    /// needs rings of vertices around each joint, so first cut it there with `loop_cut`
    /// (cylinders, boxes and capsules have none along their sides). Run it again after
    /// moving the part or the bones, or cutting it further.
    BendPart {
        name: String,
        bones: Vec<String>,
        blend: Option<f32>,
    },
    /// Moves, turns and resizes faces around their middle, in the part's own axes.
    /// Neighbouring faces stretch to follow.
    TransformFaces {
        name: String,
        faces: Faces,
        #[serde(default)]
        translation: [f32; 3],
        /// Degrees about X, then Y, then Z.
        #[serde(default)]
        rotation: [f32; 3],
        #[serde(default = "default_scale")]
        scale: [f32; 3],
    },
    /// Like `transform_faces`, for vertices given by their index in the part.
    TransformVertices {
        name: String,
        vertices: Vec<usize>,
        #[serde(default)]
        translation: [f32; 3],
        /// Degrees about X, then Y, then Z.
        #[serde(default)]
        rotation: [f32; 3],
        #[serde(default = "default_scale")]
        scale: [f32; 3],
    },
    /// Removes faces, leaving a hole.
    DeleteFaces { name: String, faces: Faces },
    /// Pulls faces out along their shared normal, adding walls around them; a negative
    /// distance pushes them in. Neighbouring faces move together and keep their ids.
    ExtrudeFaces {
        name: String,
        faces: Faces,
        distance: f32,
    },
    /// Makes a smaller copy inside each face, `amount` from its edges, and fills the
    /// ring between them with new faces. The smaller face keeps the id.
    InsetFaces {
        name: String,
        faces: Faces,
        amount: f32,
    },
    /// Paints faces of a part in one colour, over the paint already there; leave out
    /// `faces` to cover the whole part, faces added later included.
    PaintFill {
        name: String,
        /// sRGB, each channel from 0 to 1.
        color: [f32; 3],
        faces: Option<Faces>,
    },
    /// Paints with a round brush: one point is a dab, several are joined into a line.
    /// Points and `radius` are in the part's own axes and units, like the face centres
    /// that inspect lists, and everything within `radius` of the line is painted, on
    /// whichever face. Paint stays at its place when the mesh is edited.
    PaintBrush {
        name: String,
        /// sRGB, each channel from 0 to 1.
        color: [f32; 3],
        points: Vec<[f32; 3]>,
        radius: f32,
        /// The part of the radius, from 0 to 1, over which the colour fades out; 0 gives a
        /// crisp edge.
        #[serde(default)]
        softness: f32,
    },
    /// The same brush as `paint_brush`, taking paint off so that the material shows again.
    EraseBrush {
        name: String,
        points: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default)]
        softness: f32,
    },
    /// Imports a PNG or JPEG into the project, to put on parts with `add_sticker` or
    /// `paint_picture`. It is stored in the project, at most 1024 pixels a side.
    AddPicture {
        name: String,
        /// Path of the file, preferably absolute.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<PathBuf>,
        /// The content of the file in base64, which `read_file` fills in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(skip)]
        data: Option<String>,
    },
    /// Only a picture that no part shows can be deleted.
    DeletePicture { name: String },
    /// Lays a picture once onto a part, around `position` on its surface, upright unless
    /// turned. The height follows from the picture. Clear parts of a PNG show what is under.
    AddSticker {
        name: String,
        /// A name for this sticker, its own within the part.
        sticker: String,
        picture: String,
        /// In the part's own axes, like the face centres that inspect lists. It is moved
        /// flat onto the face the sticker lies on.
        position: [f32; 3],
        /// Of the picture, in the part's own units.
        width: f32,
        /// Degrees counter-clockwise seen from outside.
        #[serde(default)]
        rotation: f32,
        /// The face the sticker faces the way of; the nearest to `position` if left out.
        face: Option<u32>,
    },
    /// Changes only the given properties of a sticker. A new `position` or `face` lays it
    /// on the surface there.
    SetSticker {
        name: String,
        sticker: String,
        picture: Option<String>,
        position: Option<[f32; 3]>,
        width: Option<f32>,
        rotation: Option<f32>,
        face: Option<u32>,
    },
    /// Takes a sticker off its part.
    DeleteSticker { name: String, sticker: String },
    /// Repeats a picture over faces of a part, over the paint already there; leave out
    /// `faces` to cover the whole part, faces added later included.
    PaintPicture {
        name: String,
        picture: String,
        /// The width of one repeat, in the part's own units.
        width: f32,
        faces: Option<Faces>,
    },
    /// Removes paint so that the material shows again: all of it, or only on `faces`.
    ClearPaint { name: String, faces: Option<Faces> },
    /// Adds a mirror image of a part on the other side of the model's X = 0 plane,
    /// with the same face ids. A `_L` or `_R` bone is swapped for its counterpart.
    MirrorPart { name: String, new_name: String },
    /// Cuts every edge of a closed convex part with one flat strip, `amount` from the
    /// edge on both sides. The original faces shrink and keep their ids.
    BevelPart { name: String, amount: f32 },
    /// Splits every face of a part into one quad per corner. By default the part is also
    /// rounded off (Catmull-Clark): a box turns into a ball-like shape, open borders stay
    /// curves and lone corners stay put. With `flat` the shape stays exactly as it is.
    /// The first new face of each old one keeps its id, the others get new ids.
    SubdividePart {
        name: String,
        #[serde(default)]
        flat: bool,
    },
    /// Splits the ring of four-sided faces that starts at an edge: from that edge it
    /// crosses each face to the opposite side until it comes round or meets a face
    /// without four sides, which gains the new vertices on its border and is not split.
    /// The `cuts` divide every crossed edge into equal pieces; `position` only picks the
    /// edge, it is not where the cut lands. Old vertex indices do not change. The first
    /// new face of each old one keeps its id, the others get new ids.
    LoopCut {
        name: String,
        edge: CutEdge,
        #[serde(default = "default_cuts")]
        cuts: usize,
    },
    /// A joint that turns the parts bound to it and the bones below it. `head` is where
    /// the joint is in model space; leave out `parent` for a root bone.
    AddBone {
        name: String,
        parent: Option<String>,
        head: [f32; 3],
    },
    /// Puts one joint elsewhere in model space. Other bones and parts stay where they are.
    MoveBone { name: String, head: [f32; 3] },
    /// Parts, child bones and clips follow the new name.
    RenameBone { name: String, new_name: String },
    /// Its child bones and bound parts move to its parent, or become roots and unbound.
    /// Clips forget it.
    DeleteBone { name: String },
    /// A whole skeleton for a character standing on the floor, facing +Z, `height` metres
    /// tall from the floor to the top of its head. Only for a project without bones.
    AddSkeleton { preset: Preset, height: f32 },
    /// A named movement such as walk, `length` seconds long, without keyframes yet. A
    /// looping clip goes on from its last keyframe to its first, so it needs no keyframe
    /// at `length`. Godot loops an imported clip only if its name ends in `-loop`, which
    /// it then drops from the name.
    AddClip {
        name: String,
        length: f32,
        #[serde(default, rename = "loop")]
        looping: bool,
    },
    /// Changes only the given properties. No keyframe may be left beyond the length.
    SetClip {
        name: String,
        length: Option<f32>,
        #[serde(rename = "loop")]
        looping: Option<bool>,
    },
    /// Gives a clip a new name.
    RenameClip { name: String, new_name: String },
    /// Removes a clip.
    DeleteClip { name: String },
    /// The pose at `time` seconds, by bone name. Replaces a keyframe already there.
    /// Bones left out are not keyed here: they move between their other keyframes, or
    /// stay at rest if the clip never keys them.
    SetKeyframe {
        clip: String,
        time: f32,
        /// How the pose changes from this keyframe to the next.
        #[serde(default)]
        easing: Easing,
        pose: Pose,
    },
    /// Moves a keyframe to another time.
    MoveKeyframe {
        clip: String,
        time: f32,
        new_time: f32,
    },
    /// Removes the keyframe at `time`.
    DeleteKeyframe { clip: String, time: f32 },
    /// Writes the keyframe at `time` mirrored, with `_L` and `_R` bones swapped, to
    /// `new_time`, replacing a keyframe there; leave out `new_time` to mirror it in place.
    /// For the second step of a walk, mirror the first half a length later.
    MirrorKeyframe {
        clip: String,
        time: f32,
        new_time: Option<f32>,
    },
}

/// Softens a once subdivided box and keeps the rim of a cylinder.
const SHARP_ANGLE: f32 = 60.0;

fn default_scale() -> [f32; 3] {
    [1.0; 3]
}

fn default_cuts() -> usize {
    1
}

fn default_roughness() -> f32 {
    0.8
}

impl Command {
    /// Reads the file a command names into the command, so that it can
    /// be applied anywhere, also by an app that runs elsewhere. Core itself reads no files.
    pub fn read_file(
        &mut self,
        read: impl FnOnce(&Path) -> std::io::Result<Vec<u8>>,
    ) -> Result<(), Error> {
        let (file, data, text) = match self {
            Self::AddPicture { file, data, .. } => (file, data, false),
            Self::InsertProject { file, data, .. } => (file, data, true),
            _ => return Ok(()),
        };
        let Some(path) = file.take() else {
            return Ok(());
        };
        let failed = |e: String| Error::new(format!("cannot read {}: {e}", path.display()));
        let bytes = read(&path).map_err(|e| failed(e.to_string()))?;
        *data = Some(if text {
            String::from_utf8(bytes).map_err(|_| failed("it is not an Ochre project".to_owned()))?
        } else {
            STANDARD.encode(bytes)
        });
        Ok(())
    }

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
            } => push_part(project, name, material, transform, (vertices, faces)),
            Self::AddBox {
                name,
                material,
                size,
                position,
            } => push_shape(project, name, material, position, shapes::cuboid(size)?),
            Self::AddPlane {
                name,
                material,
                size,
                position,
            } => push_shape(project, name, material, position, shapes::plane(size)?),
            Self::AddCylinder {
                name,
                material,
                radius,
                height,
                segments,
                position,
            } => {
                let mesh = shapes::cylinder(radius, height, segments)?;
                push_shape(project, name, material, position, mesh);
            }
            Self::AddCone {
                name,
                material,
                radius,
                height,
                segments,
                position,
            } => {
                let mesh = shapes::cone(radius, height, segments)?;
                push_shape(project, name, material, position, mesh);
            }
            Self::AddSphere {
                name,
                material,
                radius,
                segments,
                rings,
                position,
            } => {
                let mesh = shapes::sphere(radius, segments, rings)?;
                push_shape(project, name, material, position, mesh);
            }
            Self::AddCapsule {
                name,
                material,
                radius,
                height,
                segments,
                rings,
                position,
            } => {
                let mesh = shapes::capsule(radius, height, segments, rings)?;
                push_shape(project, name, material, position, mesh);
            }
            Self::AddRevolved {
                name,
                material,
                profile,
                segments,
                position,
            } => {
                let mesh = shapes::revolved(&profile, segments)?;
                push_shape(project, name, material, position, mesh);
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
            Self::SetPartGroup { name, group } => part(project, &name)?.group = group,
            Self::InsertProject {
                name,
                data,
                position,
                rotation,
                ..
            } => {
                let data = data.ok_or_else(|| {
                    Error::new("insert_project needs the project to copy, as its `file`")
                })?;
                insert::insert(
                    project,
                    &name,
                    &Project::from_json(&data)?,
                    position,
                    rotation,
                )?;
            }
            Self::SetPartMaterial { name, material } => part(project, &name)?.material = material,
            Self::SetPartSmooth {
                name,
                smooth,
                sharp_angle,
            } => {
                let part = part(project, &name)?;
                let angle = sharp_angle.or(part.smooth).unwrap_or(SHARP_ANGLE);
                part.smooth = smooth.then_some(angle);
            }
            Self::SetPartBone { name, bone: target } => {
                if let Some(target) = &target {
                    bone(project, target)?;
                }
                let part = part(project, &name)?;
                part.bone = target;
                part.weights.clear();
            }
            Self::BendPart { name, bones, blend } => skin::bend(project, &name, &bones, blend)?,
            Self::TransformFaces {
                name,
                faces,
                translation,
                rotation,
                scale,
            } => {
                let part = part(project, &name)?;
                mesh_ops::transform_faces(part, &faces, translation, rotation, scale)?;
            }
            Self::TransformVertices {
                name,
                vertices,
                translation,
                rotation,
                scale,
            } => {
                let part = part(project, &name)?;
                mesh_ops::transform_vertices(part, &vertices, translation, rotation, scale)?;
            }
            Self::DeleteFaces { name, faces } => {
                mesh_ops::delete_faces(part(project, &name)?, &faces)?;
            }
            Self::ExtrudeFaces {
                name,
                faces,
                distance,
            } => mesh_ops::extrude_faces(part(project, &name)?, &faces, distance)?,
            Self::InsetFaces {
                name,
                faces,
                amount,
            } => mesh_ops::inset_faces(part(project, &name)?, &faces, amount)?,
            Self::PaintFill { name, color, faces } => {
                let part = part(project, &name)?;
                let faces = faces.map(|f| mesh_ops::face_ids(part, &f)).transpose()?;
                let color = Some(color);
                part.paint.push(Stroke::Fill { faces, color });
            }
            Self::PaintBrush {
                name,
                color,
                points,
                radius,
                softness,
            } => part(project, &name)?.paint.push(Stroke::Brush {
                points,
                radius,
                softness,
                color: Some(color),
            }),
            Self::EraseBrush {
                name,
                points,
                radius,
                softness,
            } => part(project, &name)?.paint.push(Stroke::Brush {
                points,
                radius,
                softness,
                color: None,
            }),
            Self::AddPicture { name, data, .. } => {
                let data = data.ok_or_else(|| {
                    Error::new("add_picture needs the file to import, as its `file`")
                })?;
                let file = STANDARD
                    .decode(data)
                    .map_err(|e| Error::new(format!("the picture data is not base64: {e}")))?;
                let image = PictureImage::import(&file)?;
                project.pictures.push(Picture { name, image });
            }
            Self::DeletePicture { name } => {
                picture(project, &name)?;
                let users: Vec<&str> = project
                    .parts
                    .iter()
                    .filter(|part| {
                        part.paint.iter().any(|stroke| {
                            matches!(stroke,
                                Stroke::Sticker { picture, .. } | Stroke::Tiles { picture, .. }
                                    if *picture == name)
                        })
                    })
                    .map(|p| p.name.as_str())
                    .collect();
                if !users.is_empty() {
                    return Err(Error::new(format!(
                        "picture '{name}' is on {}; take it off these parts first with \
                         delete_sticker or clear_paint",
                        users.join(", ")
                    )));
                }
                project.pictures.retain(|p| p.name != name);
            }
            Self::AddSticker {
                name,
                sticker,
                picture: shown,
                position,
                width,
                rotation,
                face,
            } => {
                picture(project, &shown)?;
                let part = part(project, &name)?;
                let (centre, normal) = paint::lay(part, position, face)?;
                part.paint.push(Stroke::Sticker {
                    name: sticker,
                    picture: shown,
                    centre,
                    normal,
                    rotation,
                    width,
                    flipped: false,
                });
            }
            Self::SetSticker {
                name,
                sticker,
                picture: shown,
                position,
                width,
                rotation,
                face,
            } => {
                if let Some(shown) = &shown {
                    picture(project, shown)?;
                }
                let part = part(project, &name)?;
                let at = paint::sticker(part, &sticker)?;
                let Stroke::Sticker { centre, .. } = part.paint[at] else {
                    unreachable!("`sticker` finds stickers only");
                };
                let place = (position.is_some() || face.is_some())
                    .then(|| paint::lay(part, position.unwrap_or(centre), face))
                    .transpose()?;
                if let Stroke::Sticker {
                    picture,
                    centre,
                    normal,
                    rotation: turned,
                    width: wide,
                    ..
                } = &mut part.paint[at]
                {
                    if let Some((new_centre, new_normal)) = place {
                        (*centre, *normal) = (new_centre, new_normal);
                    }
                    if let Some(shown) = shown {
                        *picture = shown;
                    }
                    *turned = rotation.unwrap_or(*turned);
                    *wide = width.unwrap_or(*wide);
                }
            }
            Self::DeleteSticker { name, sticker } => {
                let part = part(project, &name)?;
                let at = paint::sticker(part, &sticker)?;
                part.paint.remove(at);
            }
            Self::PaintPicture {
                name,
                picture: shown,
                width,
                faces,
            } => {
                picture(project, &shown)?;
                let part = part(project, &name)?;
                let faces = faces.map(|f| mesh_ops::face_ids(part, &f)).transpose()?;
                part.paint.push(Stroke::Tiles {
                    faces,
                    picture: shown,
                    width,
                    flipped: false,
                });
            }
            Self::ClearPaint { name, faces } => {
                let part = part(project, &name)?;
                match faces {
                    None => part.paint.clear(),
                    Some(faces) => {
                        let faces = Some(mesh_ops::face_ids(part, &faces)?);
                        part.paint.push(Stroke::Fill { faces, color: None });
                    }
                }
            }
            Self::MirrorPart { name, new_name } => {
                let mut copy = part(project, &name)?.clone();
                copy.name = new_name;
                mesh_ops::mirror(&mut copy);
                paint::mirror(&mut copy.paint);
                let mirrored = |bone: String| {
                    skeleton::other_side(&bone)
                        .filter(|other| project.skeleton.iter().any(|b| &b.name == other))
                        .unwrap_or(bone)
                };
                copy.bone = copy.bone.map(mirrored);
                for weights in &mut copy.weights {
                    *weights = std::mem::take(weights)
                        .into_iter()
                        .map(|(bone, weight)| (mirrored(bone), weight))
                        .collect();
                }
                project.parts.push(copy);
            }
            Self::BevelPart { name, amount } => mesh_ops::bevel(part(project, &name)?, amount)?,
            Self::SubdividePart { name, flat } => {
                subdivide::subdivide(part(project, &name)?, flat)?;
            }
            Self::LoopCut { name, edge, cuts } => {
                loop_cut::loop_cut(part(project, &name)?, &edge, cuts)?;
            }
            Self::AddBone { name, parent, head } => {
                if let Some(parent) = &parent {
                    bone(project, parent)?;
                }
                project.skeleton.push(Bone { name, parent, head });
            }
            Self::MoveBone { name, head } => bone(project, &name)?.head = head,
            Self::RenameBone { name, new_name } => {
                bone(project, &name)?;
                skeleton::rename(project, &name, new_name);
            }
            Self::DeleteBone { name } => {
                let parent = bone(project, &name)?.parent.clone();
                skeleton::delete(project, &name, parent);
            }
            Self::AddSkeleton { preset, height } => {
                skeleton::add_preset(project, preset, height)?;
            }
            Self::AddClip {
                name,
                length,
                looping,
            } => project.clips.push(Clip {
                name,
                length,
                looping,
                keyframes: Vec::new(),
            }),
            Self::SetClip {
                name,
                length,
                looping,
            } => {
                let clip = clip(project, &name)?;
                clip.length = length.unwrap_or(clip.length);
                clip.looping = looping.unwrap_or(clip.looping);
            }
            Self::RenameClip { name, new_name } => clip(project, &name)?.name = new_name,
            Self::DeleteClip { name } => {
                clip(project, &name)?;
                project.clips.retain(|c| c.name != name);
            }
            Self::SetKeyframe {
                clip: name,
                time,
                easing,
                pose,
            } => {
                for posed in pose.keys() {
                    bone(project, posed)?;
                }
                let key = Keyframe { time, easing, pose };
                clips::set_keyframe(clip(project, &name)?, key);
            }
            Self::MoveKeyframe {
                clip: name,
                time,
                new_time,
            } => clips::move_keyframe(clip(project, &name)?, time, new_time)?,
            Self::DeleteKeyframe { clip: name, time } => {
                clips::delete_keyframe(clip(project, &name)?, time)?;
            }
            Self::MirrorKeyframe {
                clip: name,
                time,
                new_time,
            } => {
                let source = clips::keyframe(clip(project, &name)?, time)?.clone();
                let key = Keyframe {
                    time: new_time.unwrap_or(source.time),
                    easing: source.easing,
                    pose: project.mirrored_pose(&source.pose),
                };
                clips::set_keyframe(clip(project, &name)?, key);
            }
        }
        Ok(())
    }
}

fn picture<'a>(project: &'a Project, name: &str) -> Result<&'a Picture, Error> {
    let found = project.pictures.iter().find(|p| p.name == name);
    found.ok_or_else(|| unknown("picture", name, project.pictures.iter().map(|p| &p.name)))
}

fn push_shape(
    project: &mut Project,
    name: String,
    material: String,
    position: [f32; 3],
    mesh: Mesh,
) {
    let transform = Transform {
        position,
        ..Transform::default()
    };
    push_part(project, name, material, transform, mesh);
}

fn push_part(
    project: &mut Project,
    name: String,
    material: String,
    transform: Transform,
    (vertices, faces): Mesh,
) {
    let faces: Vec<Face> = (0..)
        .zip(faces)
        .map(|(id, vertices)| Face { id, vertices })
        .collect();
    project.parts.push(Part {
        name,
        material,
        bone: None,
        group: None,
        weights: Vec::new(),
        smooth: None,
        transform,
        vertices,
        next_face_id: faces.len() as u32,
        faces,
        paint: Vec::new(),
    });
}

fn bone<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Bone, Error> {
    match project.skeleton.iter().position(|b| b.name == name) {
        Some(index) => Ok(&mut project.skeleton[index]),
        None => Err(unknown(
            "bone",
            name,
            project.skeleton.iter().map(|b| &b.name),
        )),
    }
}

fn clip<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Clip, Error> {
    match project.clips.iter().position(|c| c.name == name) {
        Some(index) => Ok(&mut project.clips[index]),
        None => Err(unknown("clip", name, project.clips.iter().map(|c| &c.name))),
    }
}

fn material<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Material, Error> {
    match project.materials.iter().position(|m| m.name == name) {
        Some(index) => Ok(&mut project.materials[index]),
        None => Err(unknown(
            "material",
            name,
            project.materials.iter().map(|m| &m.name),
        )),
    }
}

fn part<'a>(project: &'a mut Project, name: &str) -> Result<&'a mut Part, Error> {
    match project.parts.iter().position(|p| p.name == name) {
        Some(index) => Ok(&mut project.parts[index]),
        None => Err(unknown("part", name, project.parts.iter().map(|p| &p.name))),
    }
}
