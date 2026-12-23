//! Writes a project as a file that game engines read.

mod glb;

use std::path::Path;

use ochre_core::{Error, Project};

pub use glb::glb;

/// Writes the project to `path` in the format its extension names.
pub fn export(project: &Project, path: &Path) -> Result<(), Error> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
    {
        return Err(Error::new(format!(
            "cannot export to {}: give the file a name ending in .glb",
            path.display()
        )));
    }
    std::fs::write(path, glb(project)?)
        .map_err(|e| Error::new(format!("cannot write {}: {e}", path.display())))
}
