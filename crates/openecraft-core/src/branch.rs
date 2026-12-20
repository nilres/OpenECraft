//! Branches of a project (roadmap 3.12): a named copy that starts from the project as it was and records its edits as
//! typed operations. Merging a branch into the project merges as git with the merge driver does
//! ([`crate::storage::merge::merge_files`] on the split files of the start, the project and the branch), so that both
//! kinds of branch follow one set of rules. A conflict is a value both sides changed differently; the merge is refused
//! until a side is taken for each file with conflicts.

use crate::compare::changes::{changes, ObjectChange};
use crate::engine::{diff, TypedOp};
use crate::model::Project;
use crate::storage::{self, Files};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;

/// The files of a stored branch, below `branches/<name>/` of a project folder.
pub const BASE_FILE: &str = "base.oecz";
pub const OPS_FILE: &str = "ops.jsonl";

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub name: String,
    /// The project when the branch started.
    pub base: Project,
    /// What the branch changed of `base`, applied in order.
    pub ops: Vec<TypedOp>,
}

/// A value both the project and the branch changed differently: the place in a file of the split project.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Conflict {
    pub file: String,
    pub place: String,
}

/// Which side a merge takes in a file with conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The project's values (the branch is merged into it).
    Ours,
    /// The branch's values.
    Theirs,
}

impl Branch {
    /// A new branch `name` of `prj` without changes.
    pub fn fork(name: &str, prj: &Project) -> Branch {
        Branch { name: name.to_string(), base: prj.clone(), ops: Vec::new() }
    }

    /// The project of the branch: its start with its operations applied.
    pub fn project(&self) -> Result<Project, String> {
        let mut prj = self.base.clone();
        for op in &self.ops {
            op.apply(&mut prj).map_err(|e| e.to_string())?;
        }
        Ok(prj)
    }

    /// Records `head`, the project of the branch after an edit: its operations become what turns the start into it.
    pub fn record(&mut self, head: &Project) {
        self.ops = diff(&self.base, head);
    }

    /// What the branch changed of its start, object by object, for a review.
    pub fn changes(&self) -> Result<Vec<ObjectChange>, String> {
        Ok(changes(&self.base, &self.project()?))
    }

    /// Merges the branch into `main`. Conflicts refuse the merge unless `take` names a side for every file with
    /// conflicts; the files of a side taken keep that side's values where both changed.
    pub fn merge(&self, main: &Project, take: &BTreeMap<String, Side>) -> Result<Project, Vec<Conflict>> {
        let fail = |e: String| vec![Conflict { file: String::new(), place: e }];
        let base = storage::split(&self.base).map_err(fail)?;
        let ours = storage::split(main).map_err(fail)?;
        let theirs = storage::split(&self.project().map_err(fail)?).map_err(fail)?;
        let (mut files, found) = storage::merge::merge_files(&base, &ours, &theirs);
        let conflicts = conflicts_of(&found);
        let open: Vec<Conflict> = conflicts.iter().filter(|c| !take.contains_key(&c.file)).cloned().collect();
        if !open.is_empty() {
            return Err(open);
        }
        // A file with the branch's side taken: merged with the sides swapped, so that the branch's values are kept.
        for (file, side) in take {
            if *side == Side::Theirs && conflicts.iter().any(|c| &c.file == file) {
                let (swapped, _) = storage::merge::merge_files(&only(&base, file), &only(&theirs, file), &only(&ours, file));
                match swapped.get(file) {
                    Some(content) => files.insert(file.clone(), content.clone()),
                    None => files.remove(file),
                };
            }
        }
        storage::join(&files).map(|(prj, _)| prj).map_err(fail)
    }

    /// The branch as the files of `branches/<name>/`.
    pub fn to_files(&self) -> Files {
        let ops: String = self.ops.iter().map(|op| serde_json::to_string(op).unwrap_or_default() + "\n").collect();
        Files::from([(BASE_FILE.to_string(), crate::archive::pack(&self.base).into_bytes()), (OPS_FILE.to_string(), ops.into_bytes())])
    }

    /// Reads a branch stored by [`Branch::to_files`].
    pub fn from_files(name: &str, files: &Files) -> Result<Branch, String> {
        let base = files.get(BASE_FILE).ok_or_else(|| tr_fmt!("The branch {} has no start", name))?;
        let base = crate::archive::unpack(&String::from_utf8_lossy(base))?;
        let ops = files.get(OPS_FILE).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        let ops = ops.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(|e| tr_fmt!("The branch {} cannot be read: {}", name, e))).collect::<Result<_, _>>()?;
        Ok(Branch { name: name.to_string(), base, ops })
    }
}

/// The conflicts of [`storage::merge::merge_files`] (`<file>: <place>`), sorted.
fn conflicts_of(found: &[String]) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = found.iter().map(|c| {
        let (file, place) = c.split_once(": ").unwrap_or((c, ""));
        Conflict { file: file.to_string(), place: place.to_string() }
    }).collect();
    out.sort();
    out
}

/// The file `name` of `files` alone.
fn only(files: &Files, name: &str) -> Files {
    files.get(name).map(|c| Files::from([(name.to_string(), c.clone())])).unwrap_or_default()
}

#[cfg(test)]
mod tests;
