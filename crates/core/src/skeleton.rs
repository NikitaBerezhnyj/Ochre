//! Changes to bones that reach everything referring to them by name.

use crate::Project;

pub(crate) fn rename(project: &mut Project, name: &str, new_name: String) {
    let parents = project.skeleton.iter_mut().map(|b| &mut b.parent);
    let bound = project.parts.iter_mut().map(|p| &mut p.bone);
    for reference in parents.chain(bound) {
        if reference.as_deref() == Some(name) {
            *reference = Some(new_name.clone());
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
