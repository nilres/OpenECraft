//! Edits of many structure identifiers at once (roadmap F03.4): one renamed without the
//! levels below it, find and replace and upper case over an aspect, rows of a spreadsheet.

use crate::model::structure::split_level;
use crate::model::Project;
use crate::ops::{rename_level, rename_level_devices};
use crate::structure::{self, Aspect};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

/// Renames `old` alone: the levels below it (`A1.1`) stay and keep `old` as the level above them.
/// Without levels below it this is [`rename_level`]. Returns the number of pages and devices renamed.
pub fn rename_alone(prj: &mut Project, aspect: Aspect, old: &str, new: &str) -> Result<usize, String> {
    let old = structure::clean_aspect(old);
    let new = structure::check_identifier(aspect, new)?;
    if !has_levels_below(prj, aspect, &old) {
        return rename_level(prj, aspect, &old, &new);
    }
    if old.is_empty() || new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    if old == new {
        return Ok(0);
    }
    let to = |id: &str| (id == old).then(|| new.clone());
    let plan = structure::plan_rename_by(prj, aspect, &to)?;
    prj.sync_structure_ids();
    prj.visit_levels(&mut |_, a, s| {
        if a == aspect && *s == old {
            s.clone_from(&new);
        }
    });
    rename_level_devices(prj, aspect, &to, &plan);
    let row = prj.structures.segment(aspect, &old).cloned();
    if let Some(row) = row.as_ref().filter(|r| r.defined) {
        // An identifier that is defined already keeps its description.
        if prj.structures.entry(aspect, &new).is_none() {
            prj.structures.define(aspect, &new, &row.description);
        }
        prj.structures.remove(aspect, &old);
    }
    prj.sync_structure_ids();
    // In a level ordered by hand the new identifier takes the place before the old one.
    let level = |id: &str| split_level(aspect, id).map(|(above, _, _)| above.to_string());
    if row.is_some_and(|r| !r.sort_key.is_empty()) && level(&old) == level(&new) && prj.structures.segment(aspect, &old).is_some() {
        prj.structures.move_segment(aspect, &new, Some(&old))?;
    }
    Ok(plan.count())
}

/// Whether an identifier in use or defined lies below `id`.
pub fn has_levels_below(prj: &Project, aspect: Aspect, id: &str) -> bool {
    let below = |s: &str| s != id && crate::model::structure_levels::at_or_below(aspect, s, id);
    structure::overview(prj).iter().any(|u| u.aspect == aspect && below(&u.id))
}

/// What [`plan`] does with the identifiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Puts `with` in place of every `find` in the texts chosen.
    Replace { find: String, with: String, match_case: bool, designations: bool, descriptions: bool },
    /// Turns the designations into upper case.
    UpperCase,
}

/// A row [`plan`] changes. The identifiers are whole (`A1.P2`); `to` has the levels above as
/// they are now, so that a change of a level above is a row of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub aspect: Aspect,
    pub from: String,
    pub to: String,
    pub description: String,
    pub new_description: String,
    /// The new designation is one another identifier has or gets: both become one.
    pub joins: bool,
    /// Why the new designation is not valid.
    pub error: Option<String>,
}

/// The rows `edit` changes in `aspect` (None: in every aspect), in the order of the structure
/// management. Of a designation only the text of its own level is searched.
pub fn plan(prj: &Project, aspect: Option<Aspect>, edit: &Edit) -> Vec<Change> {
    let mut rows: Vec<(Aspect, String)> = Vec::new();
    for u in structure::tree_rows(&structure::overview(prj)) {
        if aspect.is_none_or(|a| a == u.1) {
            rows.push((u.1, u.2));
        }
    }
    let mut changes = Vec::new();
    for (aspect, from) in rows {
        let own = split_level(aspect, &from).map_or(0, |(_, _, own)| from.len() - own.len());
        let description = prj.structures.entry(aspect, &from).map(|e| e.description.clone()).unwrap_or_default();
        let (text, new_description) = match edit {
            Edit::Replace { find, with, match_case, designations, descriptions } => {
                let put = |s: &str, on: bool| if on { replace(s, find, with, *match_case) } else { s.to_string() };
                (put(&from[own..], *designations), put(&description, *descriptions))
            }
            Edit::UpperCase => (from[own..].to_uppercase(), description.clone()),
        };
        let to = format!("{}{text}", &from[..own]);
        if to == from && new_description == description {
            continue;
        }
        let error = match structure::check_identifier_in(&prj.structures.notation, aspect, &text) {
            _ if to == from => None,
            Err(e) => Some(e),
            Ok(id) if id.is_empty() => Some(tr("The identifier must not be empty").into()),
            // `check_identifier` drops the sign of an aspect in front: here it would be lost without a word.
            Ok(id) if id != text => Some(tr_fmt!("Structure identifier {} must not contain blanks or the signs = + - & # / :", text)),
            Ok(_) => None,
        };
        changes.push(Change { aspect, from, to, description, new_description, joins: false, error });
    }
    mark_joins(prj, &mut changes);
    changes
}

/// Marks the changes whose new designation an identifier that stays has, or that two of them get.
fn mark_joins(prj: &Project, changes: &mut [Change]) {
    let mut held: BTreeMap<(Aspect, String), usize> = BTreeMap::new();
    for (_, aspect, id, _) in structure::tree_rows(&structure::overview(prj)) {
        *held.entry((aspect, id)).or_default() += 1;
    }
    for c in changes.iter().filter(|c| c.from != c.to) {
        *held.entry((c.aspect, c.from.clone())).or_default() -= 1;
        *held.entry((c.aspect, c.to.clone())).or_default() += 1;
    }
    for c in changes.iter_mut().filter(|c| c.from != c.to) {
        c.joins = held.get(&(c.aspect, c.to.clone())).is_some_and(|n| *n > 1);
    }
}

/// `text` with `with` for every `find`; without `match_case` upper and lower case are the same.
fn replace(text: &str, find: &str, with: &str, match_case: bool) -> String {
    if find.is_empty() {
        return text.to_string();
    }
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

/// Makes the changes of [`plan`]. After an error some of them are made: run it on a copy or inside a step,
/// which is dropped then. A designation another identifier has is refused unless `merge`
/// makes both one. Returns the number of pages and devices renamed.
pub fn apply(prj: &mut Project, changes: &[Change], merge: bool) -> Result<usize, String> {
    if let Some(e) = changes.iter().find_map(|c| c.error.clone()) {
        return Err(e);
    }
    for c in changes.iter().filter(|c| c.description != c.new_description) {
        prj.structures.define(c.aspect, &c.from, &c.new_description);
    }
    let mut open: Vec<&Change> = changes.iter().filter(|c| c.from != c.to).collect();
    // A level below first, while the text of the level above is still the one it was planned with.
    let depth = |c: &Change| structure::levels(c.aspect, &c.from).len();
    open.sort_by_key(|c| std::cmp::Reverse(depth(c)));
    let mut n = 0;
    while !open.is_empty() {
        prj.sync_structure_ids();
        // One whose new text is free: `A1` waits until `A11` has become `A111`.
        let deepest = depth(open[0]);
        let level = open.iter().take_while(|c| depth(c) == deepest).count();
        let free = open[..level].iter().position(|c| prj.structures.segment(c.aspect, &c.to).is_none());
        if free.is_none() && !merge {
            return Err(openecraft_base::error_kind::coded(openecraft_base::error_kind::ErrorKind::NameConflict, tr_fmt!("{} exists already", open[0].aspect.format(&open[0].to))));
        }
        let c = open.remove(free.unwrap_or(0));
        n += rename_level(prj, c.aspect, &c.from, &c.to)?;
    }
    Ok(n)
}

/// The rows copied from a spreadsheet: an identifier and, after a tab, its description on each line
/// (without a second cell the description stays). Rows without an identifier are left out; one that is not valid
/// is refused with its line.
pub fn rows(prj: &Project, aspect: Aspect, text: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut rows: Vec<(String, Option<String>)> = Vec::new();
    let mut lines: BTreeMap<String, usize> = BTreeMap::new();
    for (i, cells) in cells(text).into_iter().enumerate() {
        let id = cells[0].trim();
        if id.is_empty() {
            continue;
        }
        let id = structure::check_identifier_in(&prj.structures.notation, aspect, id).map_err(|e| tr_fmt!("Row {}: {}", i + 1, e))?;
        if id.is_empty() {
            return Err(tr_fmt!("Row {}: {}", i + 1, tr("The identifier must not be empty")));
        }
        if let Some(first) = lines.insert(id.clone(), i + 1) {
            return Err(tr_fmt!("Rows {} and {} have the same identifier {}", first, i + 1, aspect.format(&id)));
        }
        rows.push((id, cells.get(1).map(|d| d.trim().to_string())));
    }
    Ok(rows)
}

/// Defines the identifiers of [`rows`]. Returns how many were new.
pub fn define_rows(prj: &mut Project, aspect: Aspect, rows: &[(String, Option<String>)]) -> usize {
    let mut new = 0;
    for (id, description) in rows {
        let known = prj.structures.entry(aspect, id).map(|e| e.description.clone());
        new += usize::from(known.is_none());
        let description = description.clone().or(known).unwrap_or_default();
        prj.structures.define(aspect, id, &description);
    }
    new
}

/// The cells of rows copied from a spreadsheet: tabs between the cells; a cell with a line break, a tab or a
/// quote stands in quotes, a quote in it twice.
fn cells(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut chars = text.chars().filter(|c| *c != '\r').peekable();
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("a row");
        let cell = row.last_mut().expect("a cell");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\t' if !quoted => row.push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            c => cell.push(c),
        }
    }
    rows
}

#[cfg(test)]
mod tests;
