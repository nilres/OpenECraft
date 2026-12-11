//! The project of a view that is drawn every frame and may write it (the page editor, the panel
//! layout): read where it lies, copied at its first write, so that a frame that writes nothing
//! copies and compares nothing, and one that writes gives its change as typed ops
//! ([`CopyOnWrite::ops`]) for the front end to apply as an edit.

use crate::model::Project;

use super::ctx::diff;
use super::object::TypedOp;

pub struct CopyOnWrite<'a> {
    base: Base<'a>,
    copy: Option<Box<Project>>,
}

enum Base<'a> {
    Read(&'a Project),
    /// A front end that still writes the project in place: writes go to it.
    Write(&'a mut Project),
}

impl<'a> CopyOnWrite<'a> {
    /// Reads `prj`; the first write copies it.
    pub fn new(prj: &'a Project) -> CopyOnWrite<'a> {
        CopyOnWrite { base: Base::Read(prj), copy: None }
    }

    /// Writes go to `prj` itself, with no copy and no ops: for a caller that hands the view a
    /// project it writes in place.
    pub fn direct(prj: &'a mut Project) -> CopyOnWrite<'a> {
        CopyOnWrite { base: Base::Write(prj), copy: None }
    }

    /// The project to write: the copy, made now when it is the first write.
    pub fn write(&mut self) -> &mut Project {
        match &mut self.base {
            Base::Write(prj) => prj,
            Base::Read(prj) => self.copy.get_or_insert_with(|| Box::new(Project::clone(prj))),
        }
    }

    /// Whether a copy was written (always false for [`CopyOnWrite::direct`]).
    pub fn written(&self) -> bool {
        self.copy.is_some()
    }

    /// The typed ops from the project read to the copy written ([`diff`]); none when nothing
    /// was written or the writes changed nothing.
    pub fn ops(&self) -> Vec<TypedOp> {
        match (&self.base, &self.copy) {
            (Base::Read(prj), Some(copy)) => diff(prj, copy),
            _ => Vec::new(),
        }
    }
}

impl std::ops::Deref for CopyOnWrite<'_> {
    type Target = Project;
    fn deref(&self) -> &Project {
        match (&self.base, &self.copy) {
            (_, Some(copy)) => copy,
            (Base::Read(prj), None) => prj,
            (Base::Write(prj), None) => prj,
        }
    }
}

#[cfg(test)]
mod tests;
