use crate::{Command, Error, Project};

/// Owns a project and its undo history. Commands are the only way to change it.
#[derive(Debug, Default)]
pub struct Editor {
    project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
}

impl Editor {
    pub fn new(project: Project) -> Result<Self, Error> {
        project.validate()?;
        Ok(Self {
            project,
            ..Self::default()
        })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn apply(&mut self, command: &Command) -> Result<(), Error> {
        let mut next = self.project.clone();
        command.apply(&mut next)?;
        next.validate()?;
        self.commit(next);
        Ok(())
    }

    /// Applies every command or none, as one undo step.
    pub fn apply_batch(&mut self, commands: &[Command]) -> Result<(), Error> {
        let mut next = self.project.clone();
        for (index, command) in commands.iter().enumerate() {
            command
                .apply(&mut next)
                .and_then(|()| next.validate())
                .map_err(|e| {
                    Error::new(format!("command {} of {}: {e}", index + 1, commands.len()))
                })?;
        }
        if !commands.is_empty() {
            self.commit(next);
        }
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        step(&mut self.project, &mut self.undo, &mut self.redo)
    }

    /// Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        step(&mut self.project, &mut self.redo, &mut self.undo)
    }

    fn commit(&mut self, next: Project) {
        self.undo.push(std::mem::replace(&mut self.project, next));
        self.redo.clear();
    }
}

fn step(current: &mut Project, from: &mut Vec<Project>, to: &mut Vec<Project>) -> bool {
    let Some(project) = from.pop() else {
        return false;
    };
    to.push(std::mem::replace(current, project));
    true
}
