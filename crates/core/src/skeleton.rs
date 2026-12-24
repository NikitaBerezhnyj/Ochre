//! Ready-made skeletons, and changes to bones that reach everything naming them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Bone, Error, Project};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// Standing, arms hanging down: Hips, Spine, Chest, Neck, Head, and on each side
    /// UpperArm, LowerArm, Hand, UpperLeg, LowerLeg and Foot.
    Humanoid,
    /// On four legs: Hips, Spine, Chest, Neck, Head, Tail, and on each side FrontUpperLeg,
    /// FrontLowerLeg, FrontFoot, BackUpperLeg, BackLowerLeg and BackFoot.
    Quadruped,
}

/// Name, parent and head of a bone, as parts of the whole height. A name ending in `_L`
/// stands for both sides.
type Joint = (&'static str, Option<&'static str>, [f32; 3]);

const HUMANOID: &[Joint] = &[
    ("Hips", None, [0.0, 0.52, 0.0]),
    ("Spine", Some("Hips"), [0.0, 0.6, 0.0]),
    ("Chest", Some("Spine"), [0.0, 0.7, 0.0]),
    ("Neck", Some("Chest"), [0.0, 0.82, 0.0]),
    ("Head", Some("Neck"), [0.0, 0.86, 0.0]),
    ("UpperArm_L", Some("Chest"), [0.12, 0.8, 0.0]),
    ("LowerArm_L", Some("UpperArm_L"), [0.12, 0.63, 0.0]),
    ("Hand_L", Some("LowerArm_L"), [0.12, 0.47, 0.0]),
    ("UpperLeg_L", Some("Hips"), [0.07, 0.5, 0.0]),
    ("LowerLeg_L", Some("UpperLeg_L"), [0.07, 0.28, 0.0]),
    ("Foot_L", Some("LowerLeg_L"), [0.07, 0.05, 0.0]),
];

const QUADRUPED: &[Joint] = &[
    ("Hips", None, [0.0, 0.65, -0.35]),
    ("Spine", Some("Hips"), [0.0, 0.66, -0.1]),
    ("Chest", Some("Spine"), [0.0, 0.66, 0.2]),
    ("Neck", Some("Chest"), [0.0, 0.72, 0.38]),
    ("Head", Some("Neck"), [0.0, 0.85, 0.5]),
    ("Tail", Some("Hips"), [0.0, 0.68, -0.48]),
    ("FrontUpperLeg_L", Some("Chest"), [0.14, 0.55, 0.3]),
    ("FrontLowerLeg_L", Some("FrontUpperLeg_L"), [0.14, 0.3, 0.3]),
    ("FrontFoot_L", Some("FrontLowerLeg_L"), [0.14, 0.05, 0.3]),
    ("BackUpperLeg_L", Some("Hips"), [0.14, 0.55, -0.35]),
    ("BackLowerLeg_L", Some("BackUpperLeg_L"), [0.14, 0.3, -0.35]),
    ("BackFoot_L", Some("BackLowerLeg_L"), [0.14, 0.05, -0.35]),
];

pub(crate) fn add_preset(project: &mut Project, preset: Preset, height: f32) -> Result<(), Error> {
    if !(height > 0.0 && height.is_finite()) {
        return Err(Error::new("the height of a skeleton must be more than 0"));
    }
    if !project.skeleton.is_empty() {
        return Err(Error::new(
            "the project already has bones; delete them first or add single bones with add_bone",
        ));
    }
    let joints = match preset {
        Preset::Humanoid => HUMANOID,
        Preset::Quadruped => QUADRUPED,
    };
    for &(name, parent, head) in joints {
        let left = Bone {
            name: name.to_owned(),
            parent: parent.map(str::to_owned),
            head: head.map(|c| c * height),
        };
        let right = other_side(name).map(|name| {
            let [x, y, z] = left.head;
            Bone {
                name,
                parent: left
                    .parent
                    .as_ref()
                    .map(|p| other_side(p).unwrap_or_else(|| p.clone())),
                head: [-x, y, z],
            }
        });
        project.skeleton.push(left);
        project.skeleton.extend(right);
    }
    Ok(())
}

/// The same bone on the other side of the body, if the name says it has one.
pub(crate) fn other_side(bone: &str) -> Option<String> {
    bone.strip_suffix("_L")
        .map(|stem| format!("{stem}_R"))
        .or_else(|| bone.strip_suffix("_R").map(|stem| format!("{stem}_L")))
}

pub(crate) fn rename(project: &mut Project, name: &str, new_name: String) {
    let parents = project.skeleton.iter_mut().map(|b| &mut b.parent);
    let bound = project.parts.iter_mut().map(|p| &mut p.bone);
    for reference in parents.chain(bound) {
        if reference.as_deref() == Some(name) {
            *reference = Some(new_name.clone());
        }
    }
    for weights in project.parts.iter_mut().flat_map(|p| &mut p.weights) {
        if let Some(weight) = weights.remove(name) {
            weights.insert(new_name.clone(), weight);
        }
    }
    for key in project.clips.iter_mut().flat_map(|c| &mut c.keyframes) {
        if let Some(pose) = key.pose.remove(name) {
            key.pose.insert(new_name.clone(), pose);
        }
    }
    for bone in &mut project.skeleton {
        if bone.name == name {
            bone.name.clone_from(&new_name);
        }
    }
}

/// `parent` takes over what hung on the bone.
pub(crate) fn delete(project: &mut Project, name: &str, parent: Option<String>) {
    project.skeleton.retain(|b| b.name != name);
    for part in &mut project.parts {
        let weighted = part.weights.iter().any(|w| w.contains_key(name));
        match &parent {
            // What hung on a root bone is left unbound, so it stops bending too.
            None if weighted || part.bone.as_deref() == Some(name) => part.weights.clear(),
            None => {}
            Some(parent) => {
                for weights in &mut part.weights {
                    if let Some(weight) = weights.remove(name) {
                        *weights.entry(parent.clone()).or_default() += weight;
                    }
                }
            }
        }
    }
    let parents = project.skeleton.iter_mut().map(|b| &mut b.parent);
    let bound = project.parts.iter_mut().map(|p| &mut p.bone);
    for reference in parents.chain(bound) {
        if reference.as_deref() == Some(name) {
            reference.clone_from(&parent);
        }
    }
    for key in project.clips.iter_mut().flat_map(|c| &mut c.keyframes) {
        key.pose.remove(name);
    }
}
