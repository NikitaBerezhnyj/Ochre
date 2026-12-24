//! Copying the parts of one project into another.

use crate::mesh_ops::{add, rotate};
use crate::{Error, Material, Picture, Project, Stroke};

/// Adds the parts of `source` as the group `name`, with what they are made and painted with.
pub(crate) fn insert(
    project: &mut Project,
    name: &str,
    source: &Project,
    position: [f32; 3],
    rotation: [f32; 3],
) -> Result<(), Error> {
    if source.parts.is_empty() {
        return Err(Error::new("that project has no parts to insert"));
    }
    if project
        .parts
        .iter()
        .any(|p| p.group.as_deref() == Some(name))
    {
        return Err(Error::new(format!(
            "there is already a group named '{name}', choose another name"
        )));
    }
    for part in &source.parts {
        let mut copy = part.clone();
        copy.name = format!("{name} {}", part.name);
        copy.group = Some(name.to_owned());
        // Moving a part does not move bones, so a copied skeleton would not follow it.
        copy.bone = None;
        copy.weights.clear();

        let used = source.materials.iter().find(|m| m.name == part.material);
        copy.material = material(project, name, used.expect("a valid project has it"));
        for stroke in &mut copy.paint {
            if let Stroke::Sticker { picture: shown, .. } | Stroke::Tiles { picture: shown, .. } =
                stroke
            {
                let used = source.pictures.iter().find(|p| p.name == *shown);
                *shown = picture(project, name, used.expect("a valid project has it"));
            }
        }

        let transform = &mut copy.transform;
        transform.position = add(rotate(transform.position, rotation), position);
        if rotation != [0.0; 3] {
            transform.rotation = turned(transform.rotation, rotation);
        }
        project.parts.push(copy);
    }
    Ok(())
}

/// The name under which the project has this material, adding it if it has none. If both
/// names are taken by something else, validation reports the second one.
fn material(project: &mut Project, group: &str, wanted: &Material) -> String {
    let mut copy = wanted.clone();
    let taken = |name: &str| project.materials.iter().find(|m| m.name == name);
    if taken(&copy.name).is_some_and(|found| *found != copy) {
        copy.name = format!("{group} {}", copy.name);
    }
    let name = copy.name.clone();
    if taken(&name) != Some(&copy) {
        project.materials.push(copy);
    }
    name
}

/// Like `material`.
fn picture(project: &mut Project, group: &str, wanted: &Picture) -> String {
    let mut copy = wanted.clone();
    let taken = |name: &str| project.pictures.iter().find(|p| p.name == name);
    if taken(&copy.name).is_some_and(|found| *found != copy) {
        copy.name = format!("{group} {}", copy.name);
    }
    let name = copy.name.clone();
    if taken(&name) != Some(&copy) {
        project.pictures.push(copy);
    }
    name
}

/// A rotation followed by another, as one rotation about X, then Y, then Z.
fn turned(first: [f32; 3], then: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        .map(|axis| rotate(rotate(axis, first), then));
    let sine = -x[2];
    let angles = if sine.abs() < 0.999_999 {
        [y[2].atan2(z[2]), sine.asin(), x[1].atan2(x[0])]
    } else {
        // Straight up or down, only the difference of the other two shows.
        [
            (-z[1]).atan2(y[1]),
            sine.signum() * std::f32::consts::FRAC_PI_2,
            0.0,
        ]
    };
    angles.map(f32::to_degrees)
}
