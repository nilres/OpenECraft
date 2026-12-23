//! The state of the repository of a project folder or split project: its branch against the upstream branch, what is
//! under way in it, and the changes not committed, as files and as the two projects to compare. Only reads: neither
//! the index nor the network is touched, so ahead and behind count against the last fetch.

use crate::repo::{files_at, folder_files, git, git_path, git_status, in_work_tree, project_paths};
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::model::Project;
use openecraft_core::storage::snapshots;
use openecraft_core::store::{fold, journal_history, layout, split_stopped_save};
use openecraft_i18n::tr;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// None while HEAD is no branch (a commit checked out, a rebase).
    pub branch: Option<String>,
    /// The commit of HEAD; none before the first one.
    pub commit: Option<String>,
    pub upstream: Option<String>,
    /// Commits HEAD has and the upstream branch lacks, and the other way round; none without an upstream branch.
    pub ahead_behind: Option<(u64, u64)>,
    pub under_way: Option<UnderWay>,
    /// The files below the folder that differ from HEAD, by their paths in it; ignored ones are left out.
    pub files: BTreeMap<String, FileChange>,
}

/// What git stopped in, or waits to be finished with a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnderWay {
    Merge,
    SquashMerge,
    Rebase,
    CherryPick,
    Revert,
}

impl UnderWay {
    /// The name in machine readable answers.
    pub fn key(self) -> &'static str {
        match self {
            UnderWay::Merge => "merge",
            UnderWay::SquashMerge => "squash_merge",
            UnderWay::Rebase => "rebase",
            UnderWay::CherryPick => "cherry_pick",
            UnderWay::Revert => "revert",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChange {
    Added,
    Removed,
    Changed,
    /// Left unmerged by a merge that stopped.
    Conflict,
}

impl FileChange {
    /// The name in machine readable answers.
    pub fn key(self) -> &'static str {
        match self {
            FileChange::Added => "added",
            FileChange::Removed => "removed",
            FileChange::Changed => "changed",
            FileChange::Conflict => "conflict",
        }
    }
}

/// The state of the repository around the folder `dir`, the changes of that folder only.
pub fn status(dir: &Path) -> Result<Status, String> {
    in_work_tree(dir)?;
    // The paths of `git status` start at the top of the work tree.
    let prefix = git(dir, &["rev-parse", "--show-prefix"], None)?.trim_ascii_end().len();
    // Without the locks git writes no index, and with that runs no hook; a submodule's own settings are not used.
    let args = ["--no-optional-locks", "status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--ignore-submodules=dirty", "--no-renames", "--", "."];
    let mut found = parse(&git(dir, &args, None)?, prefix);
    found.under_way = under_way(dir)?;
    Ok(found)
}

/// The output of `git status --porcelain=v2 --branch -z`; `prefix` bytes of each path lead to the folder.
fn parse(out: &[u8], prefix: usize) -> Status {
    let mut found = Status::default();
    for line in out.split(|b| *b == 0) {
        let line = String::from_utf8_lossy(line);
        if let Some(header) = line.strip_prefix("# ") {
            match header.split_once(' ') {
                Some(("branch.oid", oid)) => found.commit = (oid != "(initial)").then(|| oid.to_string()),
                Some(("branch.head", name)) => found.branch = (name != "(detached)").then(|| name.to_string()),
                Some(("branch.upstream", name)) => found.upstream = Some(name.to_string()),
                Some(("branch.ab", counts)) => found.ahead_behind = counts.split_once(' ').and_then(|(a, b)| Some((a.strip_prefix('+')?.parse().ok()?, b.strip_prefix('-')?.parse().ok()?))),
                _ => {}
            }
            continue;
        }
        // The path is the last field and may hold spaces.
        let (path, change) = match line.split_once(' ') {
            Some(("1", rest)) => {
                let fields: Vec<&str> = rest.splitn(8, ' ').collect();
                let &[_, _, in_head, _, in_folder, _, _, path] = &fields[..] else { continue };
                let there = |mode: &str| mode != "000000";
                match (there(in_head), there(in_folder)) {
                    (true, true) => (path.to_string(), FileChange::Changed),
                    (true, false) => (path.to_string(), FileChange::Removed),
                    (false, true) => (path.to_string(), FileChange::Added),
                    (false, false) => continue,
                }
            }
            Some(("u", rest)) => match rest.splitn(10, ' ').nth(9) {
                Some(path) => (path.to_string(), FileChange::Conflict),
                None => continue,
            },
            Some(("?", path)) => (path.to_string(), FileChange::Added),
            _ => continue,
        };
        let Some(path) = path.get(prefix..).filter(|p| !p.is_empty()) else { continue };
        // A file taken out of the index and still in the folder comes twice, as removed and as not tracked.
        let twice = found.files.insert(path.to_string(), change).is_some();
        if twice {
            found.files.insert(path.to_string(), FileChange::Changed);
        }
    }
    found
}

fn under_way(dir: &Path) -> Result<Option<UnderWay>, String> {
    // A rebase that stopped has a CHERRY_PICK_HEAD too.
    if git_path(dir, "rebase-merge")?.exists() || git_path(dir, "rebase-apply")?.exists() {
        return Ok(Some(UnderWay::Rebase));
    }
    for (head, what) in [("MERGE_HEAD", UnderWay::Merge), ("CHERRY_PICK_HEAD", UnderWay::CherryPick), ("REVERT_HEAD", UnderWay::Revert)] {
        if git_status(dir, &["rev-parse", "-q", "--verify", head])?.0 == 0 {
            return Ok(Some(what));
        }
    }
    Ok(git_path(dir, "SQUASH_MSG")?.exists().then_some(UnderWay::SquashMerge))
}

/// Whether `path` is a file of the project of the manifest or index `entry`, its history and snapshots included.
pub fn of_project(entry: &str, path: &str) -> bool {
    let below = |folder: &str| path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    path.eq_ignore_ascii_case(entry) || project_paths(entry).iter().any(|p| below(p)) || below(journal_history::DIR) || below(snapshots::DIR)
}

/// The project of the manifest or index `entry` in `dir` as HEAD has it, none when it is in no commit yet, and as its
/// files are now: `openecraft_core::compare::changes` of the two names what is not committed. `status`: that of `dir`.
pub fn states(dir: &Path, entry: &str, status: &Status) -> Result<(Option<Project>, Project), String> {
    // Some files are of the state before that save, some of the one after it.
    if split_stopped_save(&dir.join(entry)).is_some() || fsys::Native.exists(&dir.join(fold::JOURNAL)) {
        return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
    }
    // The content of a document or model counts only where git found it changed.
    let changed = |path: &str| status.files.contains_key(path);
    let before = match &status.commit {
        Some(head) => files_at(dir, head, entry, &[], &changed)?.map(|files| layout::read_files(entry, &files)).transpose()?,
        None => None,
    };
    let mut files = folder_files(dir, entry, &changed)?;
    files.retain(|path, _| !path.starts_with(&format!("{}/", journal_history::DIR)));
    Ok((before, layout::read_files(entry, &files)?))
}

#[cfg(test)]
mod tests;
