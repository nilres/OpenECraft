//! Branches of the open project folder (roadmap 3.12): `branches/<name>/` beside its manifest holds the project when
//! the branch started and the branch's operations (`openecraft_core::branch`). On a branch the session shows the
//! branch's project, unattached to the folder, and writes the branch's operations after every committed step; the
//! project waits beside it and comes back when the branch is left. Merging is one undo step of the project.

use super::*;
use openecraft_core::branch::{self, Branch, Side, BASE_FILE, OPS_FILE};
use openecraft_core::compare::changes::ObjectChange;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The branch the session shows, with the project it left.
pub struct OnBranch {
    pub branch: Branch,
    main: Project,
    main_file: Option<String>,
    main_fs: Option<Fs>,
    /// The project's writes when the branch was last written.
    written: u64,
}

/// A name of a branch: letters, digits, `-` and `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Session {
    /// `branches/` of the project folder (of the project a branch left); none without a project folder.
    pub fn branches_dir(&self) -> Option<PathBuf> {
        let file = match &self.on_branch {
            Some(on) => on.main_file.as_deref(),
            None => self.file_name.as_deref(),
        }?;
        let manifest = Path::new(file);
        layout::is_manifest(manifest).then(|| manifest.parent().map(|d| d.join("branches"))).flatten()
    }

    /// The name of the branch shown, if any.
    pub fn branch_name(&self) -> Option<&str> {
        self.on_branch.as_ref().map(|on| on.branch.name.as_str())
    }

    /// The branches stored in the project folder, by name.
    pub fn branch_names(&self) -> Vec<String> {
        let Some(dir) = self.branches_dir() else { return Vec::new() };
        let fs = self.file_system();
        let mut names: Vec<String> = fs.list(&dir).unwrap_or_default().into_iter().filter(|e| fs.stat(&e.path.join(BASE_FILE)).is_ok()).map(|e| e.name).collect();
        names.sort();
        names
    }

    fn branch_dir(&self, name: &str) -> Result<PathBuf, String> {
        if !valid_name(name) {
            return Err(tr_fmt!("Not a name of a branch: {}", name));
        }
        Ok(self.branches_dir().ok_or_else(|| tr("Branches need a project folder").to_string())?.join(name))
    }

    /// Makes the branch `name` of the project shown (not of a branch) and stores it.
    pub fn create_branch(&mut self, name: &str) -> Result<(), String> {
        if let Some(on) = &self.on_branch {
            return Err(tr_fmt!("The branch {} is shown; go back to the project first", on.branch.name));
        }
        let dir = self.branch_dir(name)?;
        let fs = self.file_system();
        if fs.stat(&dir.join(BASE_FILE)).is_ok() {
            return Err(tr_fmt!("The branch {} exists already", name));
        }
        fs.create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (file, bytes) in Branch::fork(name, &self.prj.project).to_files() {
            fs.write(&dir.join(file), &bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The branch `name` as stored, or the one shown with its latest changes.
    pub fn read_branch(&self, name: &str) -> Result<Branch, String> {
        if let Some(on) = self.on_branch.as_ref().filter(|on| on.branch.name == name) {
            let mut b = on.branch.clone();
            b.record(&self.prj.project);
            return Ok(b);
        }
        let dir = self.branch_dir(name)?;
        let fs = self.file_system();
        if fs.stat(&dir.join(BASE_FILE)).is_err() {
            return Err(tr_fmt!("There is no branch {}", name));
        }
        let files = [BASE_FILE, OPS_FILE].iter().filter_map(|f| Some((f.to_string(), fs.read(&dir.join(f)).ok()?))).collect();
        Branch::from_files(name, &files)
    }

    /// What the branch `name` changed since it started, for a review.
    pub fn branch_changes(&self, name: &str) -> Result<Vec<ObjectChange>, String> {
        self.read_branch(name)?.changes()
    }

    /// Shows the branch `name`: the project is folded into its folder and waits; the branch's project is not attached
    /// to the folder, its steps are written as the branch's operations.
    pub fn enter_branch(&mut self, name: &str) -> Result<(), String> {
        if self.branch_name() == Some(name) {
            return Ok(());
        }
        self.leave_branch();
        let b = self.read_branch(name)?;
        let head = b.project()?;
        let (main, main_file, main_fs) = (self.prj.project.clone(), self.file_name.clone(), self.fs.clone());
        self.replace_in(main_fs.clone(), head, None, None);
        let written = self.prj.writes();
        self.on_branch = Some(OnBranch { branch: b, main, main_file, main_fs, written });
        Ok(())
    }

    /// Back on the project the branch left; the branch is written once more. Gives the branch's name.
    pub fn leave_branch(&mut self) -> Option<String> {
        self.write_branch();
        let on = self.on_branch.take()?;
        self.replace_in(on.main_fs, on.main, on.main_file, None);
        Some(on.branch.name)
    }

    /// Records the project shown as the head of its branch and writes the branch's operations when it changed.
    pub(super) fn write_branch(&mut self) {
        let writes = self.prj.writes();
        let Some(dir) = self.branches_dir() else { return };
        let Some(on) = self.on_branch.as_mut().filter(|on| on.written != writes) else { return };
        on.branch.record(&self.prj.project);
        on.written = writes;
        let ops = on.branch.to_files().remove(OPS_FILE).unwrap_or_default();
        let path = dir.join(&on.branch.name).join(OPS_FILE);
        if let Err(e) = self.file_system().write(&path, &ops) {
            self.refused.push(e.to_string());
        }
    }

    /// Merges the branch `name` into the project as one undo step. Conflicts refuse it unless `take` names a side for
    /// every file with conflicts.
    pub fn merge_branch(&mut self, name: &str, take: &BTreeMap<String, Side>) -> Result<(), Vec<branch::Conflict>> {
        let one = |place: String| vec![branch::Conflict { file: String::new(), place }];
        if let Some(on) = &self.on_branch {
            return Err(one(tr_fmt!("The branch {} is shown; go back to the project first", on.branch.name)));
        }
        let merged = self.read_branch(name).map_err(one)?.merge(&self.prj.project, take)?;
        self.edit_typed(openecraft_core::engine::Origin::Editor, "branch_merge", |prj| Ok(openecraft_core::engine::diff(prj, &merged))).map_err(one)
    }

    /// Removes the branch `name` (not the one shown).
    pub fn discard_branch(&mut self, name: &str) -> Result<(), String> {
        if self.branch_name() == Some(name) {
            return Err(tr_fmt!("The branch {} is shown; go back to the project first", name));
        }
        let dir = self.branch_dir(name)?;
        let fs = self.file_system();
        for entry in fs.list(&dir).map_err(|e| e.to_string())? {
            fs.remove_file(&entry.path).map_err(|e| e.to_string())?;
        }
        fs.remove_dir(&dir).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests;
