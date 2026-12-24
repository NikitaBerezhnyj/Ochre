//! Skin weights: how much each bone carries each vertex of a part that bends.

use std::collections::BTreeMap;

use crate::eval::place;
use crate::mesh_ops::{add, dot, sub, unit};
use crate::model::unknown;
use crate::{Error, Part, Project};

/// The share of each bone, by name, in one vertex. The shares add up to 1.
pub type Weights = BTreeMap<String, f32>;

/// The most bones one vertex can follow, which is what graphics cards expect.
pub(crate) const MAX_BONES: usize = 4;

/// The weights of a vertex made from others, each counting for its share; nothing for a
/// part bound rigidly.
pub(crate) fn mix(part: &Part, sources: &[(usize, f32)]) -> Option<Weights> {
    if part.weights.is_empty() {
        return None;
    }
    let mut sum = Weights::new();
    for &(vertex, share) in sources {
        for (bone, weight) in &part.weights[vertex] {
            *sum.entry(bone.clone()).or_default() += weight * share;
        }
    }
    Some(normalised(sum))
}

/// Like `mix`, with equal shares.
pub(crate) fn average(part: &Part, vertices: &[usize]) -> Option<Weights> {
    let sources: Vec<_> = vertices.iter().map(|&v| (v, 1.0)).collect();
    mix(part, &sources)
}

/// Keeps the four largest shares and makes them add up to 1.
fn normalised(weights: Weights) -> Weights {
    let mut list: Vec<_> = weights.into_iter().filter(|w| w.1 > 1e-4).collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    list.truncate(MAX_BONES);
    let total: f32 = list.iter().map(|w| w.1).sum();
    list.into_iter()
        .map(|(bone, weight)| (bone, weight / total))
        .collect()
}

/// Gives every vertex of a part weights along a chain of bones. Around each joint of the
/// chain the weight passes smoothly from the bone above to the bone below, over `blend`
/// metres, by default half the shorter of the two.
pub(crate) fn bend(
    project: &mut Project,
    name: &str,
    bones: &[String],
    blend: Option<f32>,
) -> Result<(), Error> {
    if bones.len() < 2 {
        return Err(Error::new(
            "a part bends between bones: name at least two, such as [\"UpperArm_L\", \"LowerArm_L\"]",
        ));
    }
    if blend.is_some_and(|b| !(b > 0.0 && b.is_finite())) {
        return Err(Error::new("the blend width must be more than 0"));
    }
    let mut chain = Vec::new();
    for (i, wanted) in bones.iter().enumerate() {
        let bone = project.skeleton.iter().find(|b| &b.name == wanted);
        let names = project.skeleton.iter().map(|b| &b.name);
        let bone = bone.ok_or_else(|| unknown("bone", wanted, names))?;
        if i > 0 && bone.parent.as_ref() != Some(&bones[i - 1]) {
            return Err(Error::new(format!(
                "bones must form a chain, each a child of the one before, \
                 and '{wanted}' is not a child of '{}'",
                bones[i - 1]
            )));
        }
        chain.push(bone.head);
    }
    // How far the last bone reaches, where a bone hangs on it to say so.
    let end = project
        .skeleton
        .iter()
        .find(|b| b.parent.as_ref() == bones.last());
    let end = end.map(|b| b.head);

    let part = project.parts.iter().position(|p| p.name == name);
    let Some(part) = part else {
        let names = project.parts.iter().map(|p| &p.name);
        return Err(unknown("part", name, names));
    };
    let part = &mut project.parts[part];
    let points: Vec<_> = part
        .vertices
        .iter()
        .map(|&v| place(&part.transform, v))
        .collect();

    // For each vertex, the shares of the bones of the chain.
    let mut shares = vec![vec![1.0f32]; points.len()];
    for joint in 1..chain.len() {
        let length = |v: [f32; 3]| dot(v, v).sqrt();
        let incoming = sub(chain[joint], chain[joint - 1]);
        let outgoing = chain
            .get(joint + 1)
            .copied()
            .or(end)
            .map_or(incoming, |next| sub(next, chain[joint]));
        let shorter = length(incoming).min(length(outgoing));
        // The joint's plane halves the angle between the bones that meet there.
        let across = unit(add(unit(incoming), unit(outgoing)));
        if shorter <= 1e-5 || across == [0.0; 3] {
            return Err(Error::new(format!(
                "no part can bend at '{}': the bones there have no length or fold back \
                 on each other; move them apart with move_bone",
                bones[joint]
            )));
        }
        let width = blend.unwrap_or(shorter / 2.0);
        let beyond: Vec<f32> = points
            .iter()
            .map(|&p| dot(sub(p, chain[joint]), across) / width)
            .collect();
        if beyond.iter().any(|&d| d < -0.5)
            && beyond.iter().any(|&d| d > 0.5)
            && !beyond.iter().any(|&d| d.abs() <= 0.5)
        {
            return Err(Error::new(format!(
                "part '{name}' has no vertices near '{}', so it cannot bend there; first \
                 cut a few rings across it around the joint (loop_cut, or the Cut tool)",
                bones[joint]
            )));
        }
        for (share, d) in shares.iter_mut().zip(beyond) {
            let t = (d + 0.5).clamp(0.0, 1.0);
            let passed = share[joint - 1] * t * t * (3.0 - 2.0 * t);
            share[joint - 1] -= passed;
            share.push(passed);
        }
    }

    part.weights = shares
        .into_iter()
        .map(|share| normalised(bones.iter().cloned().zip(share).collect()))
        .collect();
    part.bone = Some(bones[0].clone());
    Ok(())
}

impl Project {
    /// What carries one vertex of a part, as graphics cards and model files want it: four
    /// indices into the skeleton with their shares, the unused ones 0. None for a part on
    /// no bone.
    pub fn vertex_skin(&self, part: &Part, vertex: usize) -> Option<([u16; 4], [f32; 4])> {
        let index = |name: &str| {
            let found = self.skeleton.iter().position(|b| b.name == name);
            found.expect("a valid project has every bone it names") as u16
        };
        let (mut joints, mut shares) = ([0; 4], [0.0; 4]);
        match part.weights.get(vertex) {
            None => (joints[0], shares[0]) = (index(part.bone.as_deref()?), 1.0),
            Some(weights) => {
                for (slot, (bone, &weight)) in weights.iter().enumerate() {
                    (joints[slot], shares[slot]) = (index(bone), weight);
                }
            }
        }
        Some((joints, shares))
    }

    /// The bones a part bends between, from the top of the chain down; none for a part
    /// bound rigidly.
    pub fn bending_bones(&self, part: &Part) -> Vec<&str> {
        let depth = |name: &str| {
            std::iter::successors(Some(name), |name| {
                let bone = self.skeleton.iter().find(|b| b.name == *name);
                bone.and_then(|b| b.parent.as_deref())
            })
            .count()
        };
        let mut bones: Vec<&str> = self
            .skeleton
            .iter()
            .map(|b| b.name.as_str())
            .filter(|&name| part.weights.iter().any(|w| w.contains_key(name)))
            .collect();
        bones.sort_by_key(|&name| depth(name));
        bones
    }
}
