mod clips;
mod command;
mod editor;
mod eval;
mod insert;
mod loop_cut;
mod mesh_ops;
mod model;
mod paint;
mod picture;
mod shapes;
mod skeleton;
mod skin;
mod subdivide;

pub use command::Command;
pub use editor::Editor;
pub use eval::{Pose, Surface};
pub use loop_cut::{Axis, CutEdge};
pub use mesh_ops::{Direction, Faces};
pub use model::{Bone, BonePose, Clip, Easing, Face, Keyframe, Material, Part, Project, Transform};
pub use paint::{Sticker, Stroke, Texture};
pub use picture::{Picture, PictureImage};
pub use skeleton::Preset;
pub use skin::Weights;

/// A message saying what was wrong, meant to be shown to a person or an AI.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
