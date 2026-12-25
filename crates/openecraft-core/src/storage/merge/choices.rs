//! The conflicts of a merge of git resolved with a side per value (roadmap 3.29 PR 7): the files git left unmerged are merged
//! again from their three sides, as the merge driver does, with the sides the user took. A page that one side deleted
//! and the other changed is one conflict, whichever of its two files git names: both stay or both go. A file of records that
//! one side emptied, and git so deleted, is merged record by record.

use super::super::canonical::{written, Node};
use super::{client_clash, client_conflict, graphics, group_file, keep_names, merge_both, Change, Found, Side};
use crate::storage::{Files, INDEX_EXT, PAGES};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The place of a conflict about a whole file: one side deleted it, the other changed it.
pub const WHOLE_FILE: &str = "modify/delete";

/// The sides taken, by the file and the place of a [`Conflict`].
pub type Choices = BTreeMap<(String, String), Side>;

/// A place at which both sides differ.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub file: String,
    pub place: String,
    pub change: Change,
    /// What the base, ours and theirs have there: a text as it is, all else as the files hold it; none where a side has nothing.
    pub values: [Option<String>; 3],
    /// A side can be taken. Not of a change that no value of the file shows (what a side of an older layout removed):
    /// it stays as the merge has it.
    pub free: bool,
}

/// The files resolved, and what was in conflict.
#[derive(Debug, Default)]
pub struct Resolved {
    /// The content by path; none: the file goes.
    pub files: BTreeMap<String, Option<Vec<u8>>>,
    pub conflicts: Vec<Conflict>,
}

/// Merges the files `unmerged` of the three sides with the sides `taken`; where none is, as [`super::merge_files`] does.
pub fn resolve(base: &Files, ours: &Files, theirs: &Files, unmerged: &BTreeSet<String>, taken: &Choices) -> Resolved {
    let mut out = Resolved::default();
    let page_of = |name: &str| graphics::page_file(name).unwrap_or_else(|| name.to_string());
    let mut pages = BTreeSet::new();
    for name in unmerged {
        let page = page_of(name);
        let whole = page.starts_with(&format!("{PAGES}/")) && base.contains_key(&page) && ours.contains_key(&page) != theirs.contains_key(&page);
        if whole {
            if pages.insert(page.clone()) {
                deleted(&mut out, &page, [base, ours, theirs], taken);
            }
            continue;
        }
        let emptied = b"{}".to_vec();
        let side = |files: &'_ Files| files.get(name).cloned().or_else(|| (group_file(name) && base.contains_key(name)).then(|| emptied.clone()));
        match (base.get(name), side(ours), side(theirs)) {
            (b, Some(o), Some(t)) => {
                let here = taken.iter().filter(|((file, _), _)| file == name).map(|((_, place), side)| (place.clone(), *side)).collect();
                let (content, mut found) = merge_both(name, base, b, [&o, &t], &here);
                if client_clash(name, &o, &t).is_some() {
                    found = vec![Found::new("/".into(), Change::Refused(client_conflict(name)))];
                }
                let holds = !group_file(name) || content.iter().any(|byte| !byte.is_ascii_whitespace() && !b"{}".contains(byte));
                out.files.insert(name.clone(), holds.then_some(content));
                out.conflicts.extend(found.into_iter().filter(|f| f.change.is_conflict() || matches!(f.change, Change::Refused(_))).map(|f| conflict(name, f)));
            }
            (Some(_), Some(_), None) | (Some(_), None, Some(_)) => deleted(&mut out, name, [base, ours, theirs], taken),
            // git placed a side under another name (a rename it saw).
            _ => {
                let refused = openecraft_i18n::tr("Git took it for a renamed file").to_string();
                out.conflicts.push(conflict(name, Found::new("/".into(), Change::Refused(refused))));
            }
        }
    }
    if out.conflicts.iter().any(|c| matches!(c.change, Change::Deleted(_))) {
        keep_index_names(&mut out, [base, ours, theirs], unmerged);
    }
    out
}

/// An index only one side changed was taken as it is, without the names it removed: what the other side changed, and a
/// choice keeps, may be named there ([`keep_names`]).
fn keep_index_names(out: &mut Resolved, [base, ours, theirs]: [&Files; 3], unmerged: &BTreeSet<String>) {
    let index = |name: &&String| *name == "project.json" || !name.contains('/') && name.ends_with(&format!(".{INDEX_EXT}"));
    for name in ours.keys().filter(index).filter(|name| !unmerged.contains(*name)) {
        let (o, Some(t)) = (&ours[name], theirs.get(name)) else { continue };
        let taken = match base.get(name) {
            Some(b) if b == o => t,
            Some(b) if b == t => o,
            // The driver merged it.
            _ => continue,
        };
        let read = |bytes: &[u8]| serde_json::from_slice::<Node>(bytes).ok();
        if let (Some(mut merged), Some(o), Some(t)) = (read(taken), read(o), read(t)) {
            if keep_names(&mut merged, [&o, &t]) {
                out.files.insert(name.clone(), Some(written(&merged)));
            }
        }
    }
}

/// The file `name`, with the drawing of a page, that one side deleted and the other changed: as the side taken has it.
fn deleted(out: &mut Resolved, name: &str, sides: [&Files; 3], taken: &Choices) {
    let by = if sides[1].contains_key(name) { Side::Theirs } else { Side::Ours };
    let kept = if by == Side::Ours { Side::Theirs } else { Side::Ours };
    let keep = taken.get(&(name.to_string(), WHOLE_FILE.to_string())).is_none_or(|side| *side == kept);
    let from = sides[if kept == Side::Ours { 1 } else { 2 }];
    let drawing = name.strip_suffix(".json").filter(|_| name.starts_with(&format!("{PAGES}/"))).map(|stem| format!("{stem}{}", graphics::EXT));
    for file in std::iter::once(name.to_string()).chain(drawing.filter(|drawing| sides.iter().any(|side| side.contains_key(drawing)))) {
        let content = from.get(&file).filter(|_| keep).cloned();
        out.files.insert(file, content);
    }
    let values = sides.map(|side| side.get(name).map(|content| String::from_utf8_lossy(content).trim_end().to_string()));
    out.conflicts.push(Conflict { file: name.to_string(), place: WHOLE_FILE.into(), change: Change::Deleted(by), values, free: true });
}

fn conflict(file: &str, found: Found) -> Conflict {
    let free = found.values.is_some();
    let values = found.values.map_or([None, None, None], |values| values.map(|node| node.as_ref().map(shown)));
    Conflict { file: file.to_string(), place: found.place, change: found.change, values, free }
}

fn shown(node: &Node) -> String {
    match node {
        Node::Value(Value::String(text)) => text.clone(),
        node => String::from_utf8_lossy(&written(node)).trim_end().to_string(),
    }
}

#[cfg(test)]
mod tests;
