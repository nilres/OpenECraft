//! Branches of a project folder (roadmap 3.12): `branches/<name>/` holds the project when the branch started and the
//! branch's operations (`openecraft_core::branch`). The tools make, list, switch to, review, merge and discard them;
//! an agent can be kept on one branch (`OPENECRAFT_MCP_BRANCH`), where it cannot merge.

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::branch::{Branch, Side, BASE_FILE, OPS_FILE};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

const NAME: &str = tr_const!("Name of the branch (letters, digits, - and _)");

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "branch_create",
        help: tr_const!("Makes a branch of the open project folder: a copy whose changes stay apart until they are merged (branch_switch works on it)"),
        params: &[param("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_create,
    },
    Tool {
        name: "branch_list",
        help: tr_const!("Lists the branches of the open project folder and the one the tools work on"),
        params: &[],
        needs_project: true,
        run: branch_list,
    },
    Tool {
        name: "branch_switch",
        help: tr_const!("Works on a branch from now on, or without a name on the project again; the branch keeps its changes"),
        params: &[optional("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_switch,
    },
    Tool {
        name: "branch_changes",
        help: tr_const!("Lists what a branch changed since it started, object by object, for a review"),
        params: &[optional("name", Kind::Str, tr_const!("Name of the branch (default: the one the tools work on)"))],
        needs_project: true,
        run: branch_changes,
    },
    Tool {
        name: "branch_merge",
        help: tr_const!("Merges a branch into the project as one undo step; a value both changed differently is a conflict, which needs a side taken for its file"),
        params: &[
            param("name", Kind::Str, NAME),
            optional("take", Kind::Str, tr_const!("Side per file with conflicts: <file>=ours|theirs, comma separated")),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the conflicts, changes nothing")),
        ],
        needs_project: true,
        run: branch_merge,
    },
    Tool {
        name: "branch_discard",
        help: tr_const!("Removes a branch with its changes"),
        params: &[param("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_discard,
    },
];

/// The tools an agent kept on a branch does not get.
pub const LEAVE: [&str; 3] = ["branch_switch", "branch_merge", "branch_discard"];

/// `branches/<name>/` of the open project folder, the name checked.
fn dir(s: &Session, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(tr_fmt!("Not a name of a branch: {}", name));
    }
    let folder = s.folder().or_else(|| s.branch.as_ref().and_then(|on| on.dir.parent()?.parent().map(PathBuf::from)));
    Ok(folder.ok_or_else(|| tr("Branches need a project folder").to_string())?.join("branches").join(name))
}

/// The branch `name` as stored, or the one the tools work on with its latest changes.
fn read(s: &Session, name: &str) -> Result<Branch, String> {
    if let Some(on) = s.branch.as_ref().filter(|on| on.branch.name == name) {
        let mut b = on.branch.clone();
        b.record(s.project()?);
        return Ok(b);
    }
    let d = dir(s, name)?;
    if !d.join(BASE_FILE).is_file() {
        return Err(tr_fmt!("There is no branch {}", name));
    }
    let files = [BASE_FILE, OPS_FILE].iter().filter_map(|f| Some((f.to_string(), std::fs::read(d.join(f)).ok()?))).collect();
    Branch::from_files(name, &files)
}

fn on_project(s: &Session) -> Result<(), String> {
    match &s.branch {
        Some(on) => Err(tr_fmt!("The tools work on the branch {}; switch back to the project first", on.branch.name)),
        None => Ok(()),
    }
}

/// Makes the branch `name` of the open project and writes it.
pub fn create(s: &mut Session, name: &str) -> Result<PathBuf, String> {
    on_project(s)?;
    let d = dir(s, name)?;
    if d.exists() {
        return Err(tr_fmt!("The branch {} exists already", name));
    }
    let b = Branch::fork(name, s.project()?);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    for (file, bytes) in b.to_files() {
        std::fs::write(d.join(file), bytes).map_err(|e| e.to_string())?;
    }
    Ok(d)
}

/// Works on the branch `name`, made first when `make` and it does not exist.
pub fn switch(s: &mut Session, name: &str, make: bool) -> Result<(), String> {
    if s.branch.as_ref().is_some_and(|on| on.branch.name == name) {
        return Ok(());
    }
    s.leave_branch();
    let d = dir(s, name)?;
    if make && !d.exists() {
        create(s, name)?;
    }
    let b = read(s, name)?;
    s.enter_branch(b, d)
}

fn branch_create(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    create(s, name)?;
    Ok(json!({ "branch": name }))
}

fn branch_list(s: &mut Session, _: &Args) -> Result<Value, String> {
    let root = dir(s, "x")?.parent().map(PathBuf::from).unwrap_or_default();
    let mut names: Vec<String> = std::fs::read_dir(&root).into_iter().flatten().flatten().filter(|e| e.path().join(BASE_FILE).is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    Ok(json!({ "branches": names, "current": s.branch.as_ref().map(|on| on.branch.name.clone()) }))
}

fn branch_switch(s: &mut Session, a: &Args) -> Result<Value, String> {
    match a.str("name").filter(|n| !n.is_empty()) {
        Some(name) => switch(s, name, false)?,
        None => {
            s.leave_branch();
        }
    }
    Ok(json!({ "current": s.branch.as_ref().map(|on| on.branch.name.clone()) }))
}

fn branch_changes(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = match a.str("name") {
        Some(n) => n.to_string(),
        None => s.branch.as_ref().map(|on| on.branch.name.clone()).ok_or_else(|| tr("Name the branch").to_string())?,
    };
    let changes = read(s, &name)?.changes()?;
    let rows: Vec<Value> = changes.iter().map(|c| json!({ "kind": format!("{:?}", c.kind).to_lowercase(), "object": c.object, "id": c.id, "name": c.name, "page": c.page, "property": c.property, "old": c.old, "new": c.new })).collect();
    Ok(json!({ "branch": name, "changes": rows }))
}

/// `<file>=ours|theirs,…`.
fn sides(take: &str) -> Result<BTreeMap<String, Side>, String> {
    take.split(',').map(str::trim).filter(|t| !t.is_empty()).map(|t| {
        let (file, side) = t.rsplit_once('=').ok_or_else(|| tr_fmt!("Not a side taken: {}", t))?;
        let side = match side {
            "ours" => Side::Ours,
            "theirs" => Side::Theirs,
            _ => return Err(tr_fmt!("Not a side taken: {}", t)),
        };
        Ok((file.to_string(), side))
    }).collect()
}

fn branch_merge(s: &mut Session, a: &Args) -> Result<Value, String> {
    on_project(s)?;
    let name = a.str("name").unwrap_or_default();
    let b = read(s, name)?;
    let take = sides(a.str("take").unwrap_or_default())?;
    let conflicts = |list: &[openecraft_core::branch::Conflict]| list.iter().map(|c| json!({ "file": c.file, "place": c.place })).collect::<Vec<_>>();
    match b.merge(s.project()?, &take) {
        Ok(_) if a.flag("dry_run") => Ok(json!({ "branch": name, "conflicts": [] })),
        Ok(merged) => {
            super::edit_copy(s, "branch_merge", |prj| {
                *prj = merged;
                Ok(())
            })?;
            Ok(json!({ "branch": name, "merged": true }))
        }
        Err(list) if a.flag("dry_run") => Ok(json!({ "branch": name, "conflicts": conflicts(&list) })),
        Err(list) => {
            let places: Vec<String> = list.iter().map(|c| format!("{}: {}", c.file, c.place)).collect();
            Err(tr_fmt!("The branch {} has {} conflicts; take a side per file with --take: {}", name, list.len(), places.join(", ")))
        }
    }
}

fn branch_discard(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    if s.branch.as_ref().is_some_and(|on| on.branch.name == name) {
        return Err(tr_fmt!("The tools work on the branch {}; switch back to the project first", name));
    }
    let d = dir(s, name)?;
    if !d.join(BASE_FILE).is_file() {
        return Err(tr_fmt!("There is no branch {}", name));
    }
    std::fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(json!({ "discarded": name }))
}

#[cfg(test)]
mod tests;
