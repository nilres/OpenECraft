//! Which wires the wire machines got (roadmap F26.8): the project keeps each wire as it was exported
//! ([`WireExport`]), so that the next list holds only the wires that are new or changed, and the
//! wires made for nothing are listed for removal.

use crate::analysis::Analysis;
use crate::harness::HarnessWire;
use crate::harness_export::{rows_of, wire_id, Source};
use crate::model::manufacturing::WireExport;
use crate::model::Project;
use openecraft_i18n::tr;
use std::collections::{HashMap, HashSet};

/// The wires of a list: whose, and whether all of them or only those no machine got as they are now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wires<'a> {
    pub source: Source<'a>,
    /// Only the wires not exported yet, or changed since.
    pub open: bool,
}

impl<'a> From<Source<'a>> for Wires<'a> {
    fn from(source: Source<'a>) -> Self {
        Wires { source, open: false }
    }
}

/// The rows of [`rows_of`] of `wires`; an error when only open ones are asked for and there is none.
pub fn rows(prj: &Project, an: &Analysis, wires: Wires) -> Result<Vec<Vec<String>>, String> {
    let rows = rows_of(prj, an, wires.source)?;
    if !wires.open {
        return Ok(rows);
    }
    with_ids(prj)?;
    let rows = open(prj, rows);
    if rows.is_empty() { Err(tr("Every wire of the list was exported already and has not changed since").into()) } else { Ok(rows) }
}

/// Columns of the removal list (machine readable, not translated).
pub const REMOVAL_COLUMNS: [&str; 10] = ["reason", "wire", "harness", "color", "cross_section_mm2", "cut_length_mm", "from", "to", "exported", "id"];

/// The wire of a row of the processing list ([`rows_of`]).
fn snapshot(row: &[String], date: &str) -> WireExport {
    let f = |i: usize| row[i].clone();
    WireExport {
        id: f(17),
        date: date.into(),
        number: f(1),
        color: f(4),
        cross_section: f(5),
        cut_length: f(7),
        was_in: f(0),
        was_from: f(8),
        was_to: f(12),
        from_end: [f(9), f(10), f(11)],
        to_end: [f(13), f(14), f(15)],
        replaced: false,
    }
}

/// Whether a machine makes the same wire of both: other names of the devices do not matter, nor which end is first.
fn same_wire(a: &WireExport, b: &WireExport) -> bool {
    let ends = |w: &WireExport| {
        let mut v = [w.from_end.clone(), w.to_end.clone()];
        v.sort();
        v
    };
    (&a.id, &a.number, &a.color, &a.cross_section, &a.cut_length) == (&b.id, &b.number, &b.color, &b.cross_section, &b.cut_length) && ends(a) == ends(b)
}

/// The wires a machine has, as they were last exported.
fn recorded(prj: &Project) -> impl Iterator<Item = &WireExport> {
    prj.layout.manufacturing.wire_exports.iter().filter(|w| !w.replaced)
}

/// The rows of the wires no machine has as they are now; each record stands for one wire, also where two have the same ID.
fn open(prj: &Project, rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let mut have: HashMap<&str, Vec<&WireExport>> = HashMap::new();
    for w in recorded(prj) {
        have.entry(&w.id).or_default().push(w);
    }
    rows.into_iter()
        .filter(|row| {
            let now = snapshot(row, "");
            let Some(list) = have.get_mut(now.id.as_str()) else { return true };
            let Some(i) = list.iter().position(|w| same_wire(w, &now)) else { return true };
            list.remove(i);
            false
        })
        .collect()
}

fn with_ids(prj: &Project) -> Result<(), String> {
    if prj.info.id.is_empty() { Err(tr("The project has no ID yet, by which its wires are recognised: save it first").into()) } else { Ok(()) }
}

/// Records the wires of `source` that are new or changed as exported on `date`; gives how many. The state a machine
/// had of a changed wire stays on the removal list.
pub fn mark(prj: &mut Project, an: &Analysis, source: Source, date: &str) -> Result<usize, String> {
    with_ids(prj)?;
    let rows = open(prj, rows_of(prj, an, source)?);
    let new: Vec<WireExport> = rows.iter().map(|r| snapshot(r, date)).collect();
    let ids: HashSet<&str> = new.iter().map(|w| w.id.as_str()).collect();
    // As the wires are now, to tell the state that is replaced from another wire of the same ID.
    let now: Vec<WireExport> = rows_of(prj, an, Source::All)?.iter().map(|r| snapshot(r, "")).collect();
    let exports = &mut prj.layout.manufacturing.wire_exports;
    for w in exports.iter_mut().filter(|w| ids.contains(w.id.as_str())) {
        w.replaced |= !now.iter().any(|n| same_wire(w, n));
    }
    let n = new.len();
    exports.extend(new);
    Ok(n)
}

/// Why a wire that was made is of no use any more, or not known to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Its connection is gone.
    Deleted,
    /// It is made otherwise now.
    Changed,
    /// Its connection is there, but the panel layout does not route it now.
    NotRouted,
}

impl Removal {
    pub fn key(self) -> &'static str {
        match self {
            Removal::Deleted => "deleted",
            Removal::Changed => "changed",
            Removal::NotRouted => "not_routed",
        }
    }
}

/// The exported wires that are not in the project as they were exported, in the order of their export.
pub fn removals<'a>(prj: &'a Project, an: &Analysis) -> Result<Vec<(&'a WireExport, Removal)>, String> {
    if prj.layout.manufacturing.wire_exports.is_empty() {
        return Ok(Vec::new());
    }
    let now: Vec<WireExport> = rows_of(prj, an, Source::All)?.iter().map(|r| snapshot(r, "")).collect();
    let listed: HashSet<&str> = now.iter().map(|w| w.id.as_str()).collect();
    let connected: HashSet<String> = an.connections.iter().map(|c| wire_id(prj, &HarnessWire { key: c.key, cable: c.cable.clone(), core: c.core.clone(), ..Default::default() })).collect();
    Ok(prj
        .layout
        .manufacturing
        .wire_exports
        .iter()
        .filter_map(|w| {
            if w.replaced {
                Some((w, Removal::Changed))
            } else if listed.contains(w.id.as_str()) {
                (!now.iter().any(|n| same_wire(w, n))).then_some((w, Removal::Changed))
            } else if connected.contains(&w.id) {
                Some((w, Removal::NotRouted))
            } else {
                Some((w, Removal::Deleted))
            }
        })
        .collect())
}

/// How the wires of the project stand to what the machines got.
#[derive(Clone, Debug, PartialEq)]
pub struct Status<'a> {
    /// Wires no machine got yet, and those it got otherwise.
    pub new: usize,
    pub changed: usize,
    /// Wires a machine has as they are now.
    pub exported: usize,
    pub removals: Vec<(&'a WireExport, Removal)>,
}

/// The state of all wires of the lists: of the harnesses and of the panel layout.
pub fn status<'a>(prj: &'a Project, an: &Analysis) -> Result<Status<'a>, String> {
    let rows = rows_of(prj, an, Source::All)?;
    let all = rows.len();
    let open = open(prj, rows);
    let had: HashSet<&str> = recorded(prj).map(|w| w.id.as_str()).collect();
    let changed = open.iter().filter(|r| had.contains(r[17].as_str())).count();
    Ok(Status { new: open.len() - changed, changed, exported: all - open.len(), removals: removals(prj, an)? })
}

/// The removal list as CSV; only its header when every exported wire is still used.
pub fn removal_list(prj: &Project, an: &Analysis) -> Result<String, String> {
    let mut out = REMOVAL_COLUMNS.join(";") + "\n";
    for (w, why) in removals(prj, an)? {
        let fields = [why.key(), &w.number, &w.was_in, &w.color, &w.cross_section, &w.cut_length, &w.was_from, &w.was_to, &w.date, &w.id];
        out.push_str(&fields.map(openecraft_parts::csv_escape).join(";"));
        out.push('\n');
    }
    Ok(out)
}

/// Drops the wires deleted or changed from the record, once the workshop has taken them out; `all`: the whole record,
/// so that every wire is new again. Gives how many.
pub fn forget(prj: &mut Project, an: &Analysis, all: bool) -> Result<usize, String> {
    let gone: Vec<WireExport> = if all { prj.layout.manufacturing.wire_exports.clone() } else { removals(prj, an)?.into_iter().filter(|(_, why)| *why != Removal::NotRouted).map(|(w, _)| w.clone()).collect() };
    let exports = &mut prj.layout.manufacturing.wire_exports;
    let before = exports.len();
    exports.retain(|w| !gone.contains(w));
    Ok(before - exports.len())
}

#[cfg(test)]
mod tests;
