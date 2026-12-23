//! The git repository of a project folder (`git_status`, roadmap 3.29): its state and the changes not committed, by
//! the names of pages and objects instead of files. Nothing is written.

use super::files::OnDisk;
use super::{optional, Args, Kind, Tool};
use crate::session::{same_file, Session};
use openecraft_api::output::{changes_json, PREVIEW_LIMIT};
use openecraft_core::model::Project;
use openecraft_git::status::{of_project, states, status, FileChange};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[Tool {
    name: "git_status",
    help: tr_const!("Shows the state of the git repository of a project folder or split project: the branch, how many commits it is ahead of and behind its upstream branch (as of the last fetch), a merge or rebase under way, and the changes not committed as pages and objects by name instead of files (added, removed, changed, moved). Only reads: the folder, the index and the branches stay as they are"),
    params: &[optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp); default: the open project, on the command line the current folder"))],
    needs_project: false,
    run: git_status,
}];

fn git_status(s: &mut Session, a: &Args) -> Result<Value, String> {
    let on = OnDisk::asked(s, a)?;
    // The folder this MCP server hosts gets the steps of its journal first.
    s.files_current(&on.dir)?;
    if s.unsaved() && s.path.as_deref().is_some_and(|open| same_file(open, &on.opener)) {
        return Err(tr("Save the open project first").into());
    }
    let entry = on.opener.file_name().unwrap_or_default().to_string_lossy();
    let found = status(&on.dir)?;
    // Without a changed file of the project there is nothing to read.
    let compared = if found.files.keys().any(|path| of_project(&entry, path)) { states(&on.dir, &entry, &found) } else { Ok((Some(Project::default()), Project::default())) };
    let (ahead, behind) = found.ahead_behind.unzip();
    let mut out = json!({ "branch": found.branch, "commit": found.commit, "upstream": found.upstream, "ahead": ahead, "behind": behind, "under_way": found.under_way.map(|u| u.key()), "changed_files": found.files.len() });
    let mut note = None;
    match &compared {
        Ok((before, after)) => {
            if before.is_none() {
                note = Some(tr("The project is in no commit yet").to_string());
            }
            let mut changes = changes_json(before.as_ref().unwrap_or(&Project::default()), after);
            let limited = changes["changes"].as_array().is_some_and(|l| l.len() > PREVIEW_LIMIT);
            if limited {
                changes["changes"] = json!([]);
            }
            out["changes"] = changes;
            out["changes_limited"] = limited.into();
        }
        Err(e) => {
            note = Some(tr_fmt!("The changes are listed as files only: {}", e));
            out["changes"] = Value::Null;
        }
    }
    // What the changes of the project do not show: other files, those git left unmerged and, unread, all of them.
    let files = found.files.iter().filter(|(path, change)| compared.is_err() || **change == FileChange::Conflict || !of_project(&entry, path));
    out["files"] = files.take(PREVIEW_LIMIT).map(|(path, change)| json!({ "file": path, "change": change.key() })).collect();
    if let Some(note) = note {
        out["note"] = note.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
