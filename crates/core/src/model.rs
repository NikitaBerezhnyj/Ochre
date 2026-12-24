use std::collections::HashSet;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::skin::MAX_BONES;
use crate::{Error, Picture, Pose, Stroke, Weights, paint};

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub version: u32,
    pub materials: Vec<Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Picture>,
    pub parts: Vec<Part>,
    pub skeleton: Vec<Bone>,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    /// sRGB, each channel from 0 to 1.
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub material: String,
    pub bone: Option<String>,
    /// The parts that name the same group are selected and moved together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// For a part that bends, the bones each vertex follows, in the order of `vertices`;
    /// `bone` is then where the bending starts. Empty for a part bound rigidly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<Weights>,
    /// Shaded as a rounded surface, except across edges where faces meet at more than
    /// this many degrees; absent for flat faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth: Option<f32>,
    pub transform: Transform,
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<Face>,
    /// Ids of deleted faces are never given out again.
    pub next_face_id: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint: Vec<Stroke>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub id: u32,
    /// Indices into the part's vertices, counter-clockwise seen from outside.
    pub vertices: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    pub position: [f32; 3],
    /// Degrees about X, then Y, then Z.
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub name: String,
    pub parent: Option<String>,
    /// Where the joint is in model space at rest, not relative to the parent.
    pub head: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub name: String,
    /// Seconds.
    pub length: f32,
    #[serde(rename = "loop")]
    pub looping: bool,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyframe {
    pub time: f32,
    pub easing: Easing,
    /// Keyed by bone name; bones left out are not keyed.
    pub pose: Pose,
}

/// How a pose changes on the way from one keyframe to the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    EaseInOut,
    Step,
}

/// How one bone is turned and moved away from rest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BonePose {
    /// Degrees about the parent's X, then Y, then Z.
    pub rotation: [f32; 3],
    /// Metres along the parent's axes.
    pub translation: [f32; 3],
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: VERSION,
            materials: Vec::new(),
            pictures: Vec::new(),
            parts: Vec::new(),
            skeleton: Vec::new(),
            clips: Vec::new(),
        }
    }
}

impl Project {
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let project: Self = serde_json::from_str(json)
            .map_err(|e| Error::new(format!("not a valid project: {e}")))?;
        project.validate()?;
        Ok(project)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a project has only string keys")
    }

    pub fn load(path: &Path) -> Result<Self, Error> {
        let json = std::fs::read_to_string(path)
            .map_err(|e| Error::new(format!("cannot read {}: {e}", path.display())))?;
        Self::from_json(&json).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        std::fs::write(path, self.to_json())
            .map_err(|e| Error::new(format!("cannot write {}: {e}", path.display())))
    }

    pub fn part(&self, name: &str) -> Result<&Part, Error> {
        let found = self.parts.iter().find(|p| p.name == name);
        found.ok_or_else(|| unknown("part", name, self.parts.iter().map(|p| &p.name)))
    }

    pub fn clip(&self, name: &str) -> Result<&Clip, Error> {
        let found = self.clips.iter().find(|c| c.name == name);
        found.ok_or_else(|| unknown("clip", name, self.clips.iter().map(|c| &c.name)))
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION {
            return Err(Error::new(format!(
                "project version {} is not supported, this Ochre reads version {VERSION}",
                self.version
            )));
        }
        let materials = unique_names("material", self.materials.iter().map(|m| &m.name))?;
        let pictures = unique_names("picture", self.pictures.iter().map(|p| &p.name))?;
        unique_names("part", self.parts.iter().map(|p| &p.name))?;
        let bones = unique_names("bone", self.skeleton.iter().map(|b| &b.name))?;
        unique_names("clip", self.clips.iter().map(|c| &c.name))?;

        for m in &self.materials {
            let values = [m.color[0], m.color[1], m.color[2], m.roughness, m.metallic];
            if !values.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(Error::new(format!(
                    "material '{}': color, roughness and metallic must be from 0 to 1",
                    m.name
                )));
            }
        }

        for part in &self.parts {
            let what = format!("part '{}'", part.name);
            if !materials.contains(part.material.as_str()) {
                let problem = missing(&what, "material", &part.material);
                let names = self.materials.iter().map(|m| &m.name);
                let instead = instead("material", names);
                return Err(Error::new(format!("{problem}; {instead}")));
            }
            if let Some(bone) = &part.bone
                && !bones.contains(bone.as_str())
            {
                return Err(missing(&what, "bone", bone));
            }
            if part.group.as_deref().is_some_and(|g| g.trim().is_empty()) {
                return Err(Error::new(format!("{what}: a group name cannot be empty")));
            }
            if part.smooth.is_some_and(|a| !(0.0..=180.0).contains(&a)) {
                return Err(Error::new(format!(
                    "{what}: the sharp angle must be from 0 to 180 degrees"
                )));
            }
            let t = &part.transform;
            finite(&what, [t.position, t.rotation, t.scale].iter().flatten())?;
            finite(&what, part.vertices.iter().flatten())?;
            validate_faces(part)?;
            validate_weights(part, &bones)?;
            paint::validate(part, &pictures)?;
        }

        for bone in &self.skeleton {
            let what = format!("bone '{}'", bone.name);
            finite(&what, &bone.head)?;
            let mut parent = bone.parent.as_ref();
            // A chain longer than the skeleton can only be a loop.
            for _ in 0..self.skeleton.len() {
                let Some(name) = parent else { break };
                parent = self
                    .skeleton
                    .iter()
                    .find(|b| &b.name == name)
                    .ok_or_else(|| missing(&what, "parent bone", name))?
                    .parent
                    .as_ref();
            }
            if parent.is_some() {
                return Err(Error::new(format!("{what}: its parents form a loop")));
            }
        }

        for clip in &self.clips {
            let what = format!("clip '{}'", clip.name);
            finite(&what, [&clip.length])?;
            if clip.length <= 0.0 {
                return Err(Error::new(format!(
                    "{what}: the length must be more than 0"
                )));
            }
            let mut previous = None;
            for key in &clip.keyframes {
                finite(&what, [&key.time])?;
                if !(0.0..=clip.length).contains(&key.time) {
                    return Err(Error::new(format!(
                        "{what}: the keyframe at {} s is outside its length of {} s",
                        key.time, clip.length
                    )));
                }
                if previous.is_some_and(|time| time >= key.time) {
                    return Err(Error::new(format!(
                        "{what}: keyframes must be in order of time, each at its own"
                    )));
                }
                previous = Some(key.time);
                for (bone, pose) in &key.pose {
                    if !bones.contains(bone.as_str()) {
                        return Err(missing(&what, "bone", bone));
                    }
                    finite(&what, pose.rotation.iter().chain(&pose.translation))?;
                }
            }
        }
        Ok(())
    }
}

fn validate_faces(part: &Part) -> Result<(), Error> {
    let mut ids = HashSet::new();
    for face in &part.faces {
        let fail = |problem: &str| {
            Err(Error::new(format!(
                "part '{}', face {}: {problem}",
                part.name, face.id
            )))
        };
        if !ids.insert(face.id) {
            return fail("the id is used twice");
        }
        if face.id >= part.next_face_id {
            return fail("the id is not below next_face_id");
        }
        if face.vertices.len() < 3 {
            return fail("needs at least 3 vertices");
        }
        if face.vertices.iter().any(|&v| v >= part.vertices.len()) {
            return fail("refers to a vertex that does not exist");
        }
        if face.vertices.iter().collect::<HashSet<_>>().len() != face.vertices.len() {
            return fail("uses a vertex twice");
        }
    }
    Ok(())
}

fn validate_weights(part: &Part, bones: &HashSet<&str>) -> Result<(), Error> {
    if part.weights.is_empty() {
        return Ok(());
    }
    let fail = |problem: &str| {
        Err(Error::new(format!(
            "part '{}': its skin weights {problem}",
            part.name
        )))
    };
    if part.bone.is_none() || part.weights.len() != part.vertices.len() {
        return fail("need a bone for the part and one entry for each vertex");
    }
    for weights in &part.weights {
        if weights.is_empty() || weights.len() > MAX_BONES {
            return fail("must name from 1 to 4 bones for each vertex");
        }
        if weights.keys().any(|bone| !bones.contains(bone.as_str())) {
            return fail("name a bone that does not exist");
        }
        let total: f32 = weights.values().sum();
        if !weights.values().all(|&w| w > 0.0) || (total - 1.0).abs() > 1e-3 {
            return fail("must be more than 0 and add up to 1 for each vertex");
        }
    }
    Ok(())
}

fn unique_names<'a>(
    kind: &str,
    names: impl Iterator<Item = &'a String>,
) -> Result<HashSet<&'a str>, Error> {
    let mut seen = HashSet::new();
    for name in names {
        if name.trim().is_empty() {
            return Err(Error::new(format!("a {kind} name cannot be empty")));
        }
        if !seen.insert(name.as_str()) {
            return Err(Error::new(format!(
                "there is already a {kind} named '{name}', choose another name"
            )));
        }
    }
    Ok(seen)
}

fn finite<'a>(what: &str, values: impl IntoIterator<Item = &'a f32>) -> Result<(), Error> {
    if values.into_iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Error::new(format!("{what}: numbers must be finite")))
    }
}

pub(crate) fn unknown<'a>(
    kind: &str,
    name: &str,
    names: impl Iterator<Item = &'a String>,
) -> Error {
    let instead = instead(kind, names);
    Error::new(format!("there is no {kind} named '{name}'; {instead}"))
}

/// Says which names there are, or how to make the first one.
fn instead<'a>(kind: &str, names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<&str> = names.map(String::as_str).collect();
    if names.is_empty() {
        let how = match kind {
            "part" => "a shape command such as add_box".to_owned(),
            _ => format!("add_{kind}"),
        };
        format!("the project has no {kind}s yet, add one first with {how}")
    } else {
        format!("use one of: {}", names.join(", "))
    }
}

fn missing(what: &str, kind: &str, name: &str) -> Error {
    Error::new(format!(
        "{what} refers to {kind} '{name}', which does not exist"
    ))
}
