//! Edits of many structure identifiers at once (roadmap F03.4): one renamed without the levels below it, find and
//! replace and upper case over the identifiers, rows copied from a spreadsheet. [`plan`] lists what an [`Edit`]
//! changes, [`apply`] makes exactly these changes.

use crate::model::structure::split_level;
use crate::model::structure_refs::is_missing_row;
use crate::model::Project;
use crate::ops::{rename_level, rename_levels_by};
use crate::structure::{self, at_or_below, Aspect, Reach};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashMap};

/// Renames `old` alone: the levels below it (`A1.1`) stay and keep `old` as the level above them, which then is an
/// identifier in use without a definition. Returns the number of pages and devices renamed.
pub fn rename_alone(prj: &mut Project, aspect: Aspect, old: &str, new: &str) -> Result<usize, String> {
    let old = structure::clean_aspect(old);
    if old.is_empty() || !has_levels_below(prj, aspect, &old) {
        return rename_level(prj, aspect, &old, new);
    }
    let new = structure::check_identifier(aspect, new)?;
    if new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    if old == new {
        return Ok(0);
    }
    let n = rename_levels_by(prj, &|a, id| (a == aspect && id == old).then(|| new.clone()))?;
    // The levels that stayed need a row above them.
    prj.sync_structure_ids();
    Ok(n)
}

/// Whether an identifier in use or defined lies below `id`.
pub fn has_levels_below(prj: &Project, aspect: Aspect, id: &str) -> bool {
    identifiers(prj, Some(aspect)).iter().any(|(_, s)| s != id && at_or_below(aspect, s, id))
}

/// A change of many identifiers; the aspect none: every one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Puts `with` in place of every `find` in the identifiers and / or their descriptions. Of an identifier only the
    /// text of its own level is searched.
    Replace { aspect: Option<Aspect>, find: String, with: String, match_case: bool, identifiers: bool, descriptions: bool },
    /// Turns the identifiers into upper case.
    UpperCase(Option<Aspect>),
    /// Defines the identifiers of rows copied from a spreadsheet: the identifier and, after a tab, its description.
    Paste(Aspect, String),
}

impl Edit {
    /// The command that makes this edit.
    pub fn command(&self) -> &'static str {
        match self {
            Edit::Replace { .. } => "replace_in_structure",
            Edit::UpperCase(_) => "upper_case_structure",
            Edit::Paste(..) => "paste_structure",
        }
    }
}

/// An identifier an [`Edit`] changes. Both texts are whole (`A1.P2`), `to` with the levels above it as they are
/// after the edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub aspect: Aspect,
    pub from: String,
    pub to: String,
    /// The new text of its own level.
    pub own: String,
    pub description: String,
    pub new_description: String,
    /// It is not defined yet and gets a definition.
    pub new: bool,
    /// Another identifier has or gets the same text: both become one.
    pub joins: bool,
    /// Why the new text is not valid.
    pub error: Option<String>,
}

/// What `edit` changes, in the order of the structure management (pasted rows: in theirs).
pub fn plan(prj: &Project, edit: &Edit) -> Result<Vec<Change>, String> {
    let aspect = match edit {
        Edit::Paste(aspect, text) => return pasted(prj, *aspect, text),
        Edit::Replace { find, .. } if find.is_empty() => return Err(tr("The text to find must not be empty").into()),
        Edit::Replace { aspect, .. } | Edit::UpperCase(aspect) => *aspect,
    };
    let known = identifiers(prj, aspect);
    let mut changes = Vec::new();
    for (aspect, from) in &known {
        // The program's marks of a missing row (`?12`) are no identifiers.
        if is_missing_row(from) {
            continue;
        }
        let aspect = *aspect;
        let own = own_text(aspect, from);
        let description = prj.structures.entry(aspect, from).map(|e| e.description.clone()).unwrap_or_default();
        let (text, new_description) = match edit {
            Edit::Replace { find, with, match_case, identifiers, descriptions, .. } => {
                let put = |s: &str, on: bool| if on { replace(s, find, with, *match_case) } else { s.to_string() };
                (put(own, *identifiers), put(&description, *descriptions))
            }
            _ => (own.to_uppercase(), description.clone()),
        };
        if text == own && new_description == description {
            continue;
        }
        let error = if text == own { None } else { problem(prj, aspect, &text) };
        changes.push(Change { aspect, from: from.clone(), to: String::new(), own: text, description, new_description, new: false, joins: false, error });
    }
    let ends = ends(&known, &changes);
    for (c, (to, joins)) in changes.iter_mut().zip(ends) {
        (c.to, c.joins) = (to, joins);
    }
    Ok(changes)
}

/// The whole new text of each change and whether another of the identifiers `known` has or gets the same.
fn ends(known: &[(Aspect, String)], changes: &[Change]) -> Vec<(String, bool)> {
    let to = renamer(changes);
    let after = |aspect: Aspect, id: &str| to(aspect, id).unwrap_or_else(|| id.to_string());
    let mut held: HashMap<(Aspect, String), usize> = HashMap::new();
    for (aspect, id) in known {
        *held.entry((*aspect, after(*aspect, id))).or_default() += 1;
    }
    let end = |c: &Change| {
        let to = after(c.aspect, &c.from);
        let joins = to != c.from && held.get(&(c.aspect, to.clone())).is_some_and(|n| *n > 1);
        (to, joins)
    };
    changes.iter().map(end).collect()
}

/// What renaming the identifiers of `changes` reaches, nothing checked.
pub fn reach(prj: &Project, changes: &[Change]) -> Reach {
    structure::rename_reach(prj, &renamer(changes))
}

/// Makes the changes of [`plan`], the renames all at once. One that joins another identifier is refused unless `merge`
/// allows it. After an error the project may be changed in part: run it on a copy or in a step, which is dropped then.
/// Returns the number of pages and devices renamed.
pub fn apply(prj: &mut Project, changes: &[Change], merge: bool) -> Result<usize, String> {
    if let Some(e) = changes.iter().find_map(|c| c.error.clone()) {
        return Err(e);
    }
    if let Some(c) = changes.iter().find(|c| c.joins && !merge) {
        return Err(coded(ErrorKind::NameConflict, tr_fmt!("{} exists already", c.aspect.format(&c.to))));
    }
    for c in changes.iter().filter(|c| c.new || c.description != c.new_description) {
        prj.structures.define(c.aspect, &c.from, &c.new_description);
    }
    let n = if changes.iter().any(|c| c.from != c.to) { rename_levels_by(prj, &renamer(changes))? } else { 0 };
    prj.sync_structure_ids();
    Ok(n)
}

/// Every identifier the project defines or uses and the levels above them, in the order of the structure management.
fn identifiers(prj: &Project, only: Option<Aspect>) -> Vec<(Aspect, String)> {
    let used = structure::overview(prj).into_iter().map(|u| (u.aspect, u.id));
    // The rows also hold what only switched-off pages, report blocks or the pre-planning use.
    let rows = prj.structures.segments.iter().map(|s| (s.aspect, s.identifier.clone()));
    let mut all: BTreeSet<(Aspect, String)> = BTreeSet::new();
    for (aspect, id) in used.chain(rows).filter(|(a, _)| only.is_none_or(|o| o == *a)) {
        all.extend(structure::levels(aspect, &id).into_iter().map(|l| (aspect, l)));
    }
    let order = prj.structures.identifier_order();
    let mut all: Vec<(Aspect, String)> = all.into_iter().collect();
    all.sort_by_cached_key(|(a, id)| order.rank(*a, id));
    all
}

/// The text of the last level of `id` (`P2` of `A1.P2`).
fn own_text(aspect: Aspect, id: &str) -> &str {
    split_level(aspect, id).map_or(id, |(_, _, own)| own)
}

/// Why `text` cannot be the text of a level.
fn problem(prj: &Project, aspect: Aspect, text: &str) -> Option<String> {
    match structure::check_identifier_in(&prj.structures.notation, aspect, text) {
        Err(e) => Some(e),
        Ok(id) if id.is_empty() => Some(tr("The identifier must not be empty").into()),
        // The check drops the sign of an aspect in front: here it would be lost without a word.
        Ok(id) if id != text => Some(tr_fmt!("Structure identifier {} must not contain blanks or the signs = + - & # / :", text)),
        Ok(_) => None,
    }
}

/// The new text of an identifier after `changes` (None: it stays): each level gets its own new text.
fn renamer(changes: &[Change]) -> impl Fn(Aspect, &str) -> Option<String> + '_ {
    let own: HashMap<(Aspect, String), &str> = changes.iter().filter(|c| own_text(c.aspect, &c.from) != c.own).map(|c| ((c.aspect, c.from.clone()), c.own.as_str())).collect();
    move |aspect, id| {
        let (mut out, mut changed) = (String::new(), false);
        for level in structure::levels(aspect, id) {
            let text = own_text(aspect, &level);
            // The sign that joins the level to the one above.
            let at = level.len() - text.len();
            if at > 0 {
                out.push_str(&level[at - 1..at]);
            }
            let new = own.get(&(aspect, level.clone())).copied();
            changed |= new.is_some();
            out.push_str(new.unwrap_or(text));
        }
        changed.then_some(out)
    }
}

/// `text` with `with` for every `find`; without `match_case` upper and lower case are the same.
fn replace(text: &str, find: &str, with: &str, match_case: bool) -> String {
    if match_case {
        return text.replace(find, with);
    }
    let find: Vec<char> = find.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        if chars[i..].len() >= find.len() && chars[i..].iter().zip(&find).all(|(a, b)| same(*a, *b)) {
            out.push_str(with);
            i += find.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The identifiers of pasted rows that are new or get another description. Without a second cell a description stays;
/// rows without an identifier are left out; one that is not valid is refused with its number.
fn pasted(prj: &Project, aspect: Aspect, text: &str) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, cells) in cells(text).into_iter().enumerate() {
        let number = i + 1;
        let Some(typed) = cells.first().map(|c| c.trim()).filter(|c| !c.is_empty()) else { continue };
        let id = structure::check_identifier_in(&prj.structures.notation, aspect, typed).map_err(|e| tr_fmt!("Row {}: {}", number, e))?;
        if id.is_empty() {
            return Err(tr_fmt!("Row {}: {}", number, tr("The identifier must not be empty")));
        }
        if let Some(first) = seen.insert(id.clone(), number) {
            return Err(tr_fmt!("Rows {} and {} have the same identifier {}", first, number, aspect.format(&id)));
        }
        let known = prj.structures.entry(aspect, &id);
        let description = known.map(|e| e.description.clone()).unwrap_or_default();
        // A description is one line.
        let new_description = cells.get(1).map_or_else(|| description.clone(), |d| d.trim().replace('\n', " "));
        if known.is_some() && new_description == description {
            continue;
        }
        let own = own_text(aspect, &id).to_string();
        changes.push(Change { aspect, from: id.clone(), to: id, own, description, new_description, new: known.is_none(), joins: false, error: None });
    }
    Ok(changes)
}

/// The cells of rows copied from a spreadsheet: tabs between the cells; a cell with a line break, a tab or a quote
/// stands in quotes, a quote in it twice.
fn cells(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n");
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\t' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows
}

#[cfg(test)]
mod tests;
