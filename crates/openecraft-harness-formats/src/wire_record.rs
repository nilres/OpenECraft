//! Which wires the wire machines got (roadmap F26.8): the project keeps each wire as it was exported
//! ([`WireExport`]), so that the next list holds only the wires that are new or changed, and the
//! wires made for nothing are listed for removal.

use crate::analysis::Analysis;
use crate::harness::HarnessWire;
use crate::harness_export::{rows_if_any, rows_of, section, wire_id, Source};
use crate::model::manufacturing::WireExport;
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

/// The wires of a list: whose, and whether all of them or only those no machine got as they are now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wires<'a> {
    pub source: Source<'a>,
    /// Only the wires not exported yet, or changed since, that have a length.
    pub open: bool,
    /// Only the wires named, separated by semicolons ([`named`]).
    pub named: Option<&'a str>,
}

impl<'a> From<Source<'a>> for Wires<'a> {
    fn from(source: Source<'a>) -> Self {
        Wires { source, open: false, named: None }
    }
}

/// Of the rows of a list those `names` names, in the order of the list. A name is the ID of a wire, its number, or its
/// two ends in either order (`-S1:13|-K1:A1`), which the fields number, cable, core, colour and cross-section may follow
/// in this order to tell parallel wires apart (`-S1:13|-K1:A1|12`); those left out at the end fit every wire, an empty
/// one only a wire without it. A name stands for every wire it fits; with `#2` behind it for the second of them only. An
/// error if a name fits none.
fn named(rows: Vec<Vec<String>>, names: &str) -> Result<Vec<Vec<String>>, String> {
    let fits = |row: &[String], name: &str| {
        let mut parts = name.split('|').map(str::trim);
        let Some(first) = parts.next() else { return false };
        match parts.next() {
            None => first == row[17] || first == row[1],
            Some(second) => {
                let ends = (row[8].as_str(), row[12].as_str());
                (ends == (first, second) || ends == (second, first)) && parts.enumerate().all(|(k, p)| k < 5 && row[1 + k] == p)
            }
        }
    };
    let all = |name: &str| -> Vec<usize> { (0..rows.len()).filter(|&i| fits(&rows[i], name)).collect() };
    let mut wanted = vec![false; rows.len()];
    for name in names.split(';').map(str::trim).filter(|n| !n.is_empty()) {
        let mut found = all(name);
        if let (true, Some((of, n))) = (found.is_empty(), name.rsplit_once('#')) {
            let n = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            found = n.and_then(|n| all(of.trim()).get(n).copied()).into_iter().collect();
        }
        if found.is_empty() {
            return Err(tr_fmt!("No wire {} in the list", name));
        }
        found.into_iter().for_each(|i| wanted[i] = true);
    }
    Ok(rows.into_iter().zip(wanted).filter_map(|(row, wanted)| wanted.then_some(row)).collect())
}

/// The names ([`Wires::named`]) of the connections `of` (their places in `an.connections`). Wires alike in everything a
/// name holds are counted: of two such wires one stands for one.
pub fn names(prj: &Project, an: &Analysis, of: &[usize]) -> String {
    let name = |i: usize| {
        let c = &an.connections[i];
        let ends = [c.a, c.b].map(|p| crate::netlist::pin_designation(prj, p));
        ends.into_iter().chain([c.number.clone(), c.cable.clone(), c.core.clone(), c.color.clone(), section(&c.cross_section)]).collect::<Vec<_>>().join("|")
    };
    let keys: HashSet<_> = of.iter().map(|&i| an.connections[i].key).collect();
    let mut alike: HashMap<String, usize> = HashMap::new();
    (0..an.connections.len()).filter(|&i| keys.contains(&an.connections[i].key)).for_each(|i| *alike.entry(name(i)).or_default() += 1);
    let mut given: HashMap<String, usize> = HashMap::new();
    let text = |i: &usize| {
        let name = name(*i);
        if alike.get(&name).is_none_or(|n| *n < 2) {
            return name;
        }
        let n = given.entry(name.clone()).or_default();
        *n += 1;
        format!("{name}#{n}")
    };
    of.iter().map(text).collect::<Vec<_>>().join(";")
}

/// The rows of [`rows_of`] of `wires`; an error when only open ones are asked for and there is none.
pub fn rows(prj: &Project, an: &Analysis, wires: Wires) -> Result<Vec<Vec<String>>, String> {
    if wires.open {
        with_id(prj)?;
    }
    let mut rows = rows_of(prj, an, wires.source)?;
    if let Some(names) = wires.named {
        rows = named(rows, names)?;
    }
    if !wires.open {
        return Ok(rows);
    }
    let now = snapshots(prj, an, &rows, "");
    let without_length = now.iter().filter(|w| !has_length(w)).count();
    let rows: Vec<Vec<String>> = rows.into_iter().zip(open(prj, &now)).filter_map(|(row, open)| open.then_some(row)).collect();
    if !rows.is_empty() {
        Ok(rows)
    } else if without_length > 0 {
        Err(tr_fmt!("{} wires have no length yet: they are not in the list of new wires", without_length))
    } else {
        Err(tr("Every wire of the list was exported already and has not changed since").into())
    }
}

/// Columns of the removal list (machine readable, not translated).
pub const REMOVAL_COLUMNS: [&str; 12] = ["reason", "wire", "harness", "cable", "core", "color", "cross_section_mm2", "cut_length_mm", "from", "to", "exported", "id"];

/// The ID of each wire there is a connection for, routed or not, with that of its connection: the ID it has as a
/// single wire, the same as its own unless it is a cable core.
fn connected(prj: &Project, an: &Analysis) -> HashMap<String, String> {
    an.connections
        .iter()
        .map(|c| {
            let single = HarnessWire { key: c.key, ..Default::default() };
            let id = wire_id(prj, &HarnessWire { cable: c.cable.clone(), core: c.core.clone(), ..single.clone() });
            (id, wire_id(prj, &single))
        })
        .collect()
}

/// The wires of the rows of a processing list ([`rows_of`]).
fn snapshots(prj: &Project, an: &Analysis, rows: &[Vec<String>], date: &str) -> Vec<WireExport> {
    let connections = connected(prj, an);
    rows.iter()
        .map(|row| {
            let f = |i: usize| row[i].clone();
            // A list names a twin ferrule at one of its two wires only, which one depends on the wires in it: the
            // record has it at both, or a wire would count as changed in the list of another enclosure.
            let terminal = |at: usize, to: usize, listed: usize| {
                let end = if row[0].is_empty() { an.ends.end(prj, &row[at], &row[to], &row[5]) } else { None };
                end.map_or_else(|| f(listed), |e| e.part())
            };
            WireExport {
                connection: connections.get(&row[17]).filter(|c| **c != row[17]).cloned().unwrap_or_default(),
                id: f(17),
                date: date.into(),
                number: f(1),
                color: f(4),
                cross_section: f(5),
                cut_length: f(7),
                was_in: f(0),
                was_cable: f(2),
                was_core: f(3),
                was_from: f(8),
                was_to: f(12),
                from_end: [f(9), terminal(8, 12, 10), f(11)],
                to_end: [f(13), terminal(12, 8, 14), f(15)],
                replaced: false,
            }
        })
        .collect()
}

/// The ID of the connection of a wire, the same whether it is a single wire or a cable core.
fn connection(w: &WireExport) -> &str {
    if w.connection.is_empty() { &w.id } else { &w.connection }
}

/// Whether a machine can make the wire: one of a harness that is not laid out may have no length yet.
fn has_length(w: &WireExport) -> bool {
    w.cut_length != "0"
}

/// Whether a machine makes the same wire of both: other names of the devices do not matter, nor which end is first.
fn same_wire(a: &WireExport, b: &WireExport) -> bool {
    let same_ends = (a.from_end == b.from_end && a.to_end == b.to_end) || (a.from_end == b.to_end && a.to_end == b.from_end);
    same_ends && (&a.id, &a.number, &a.color, &a.cross_section, &a.cut_length) == (&b.id, &b.number, &b.color, &b.cross_section, &b.cut_length)
}

/// The record of the project. One that came with a copy of another project does not count: the copy is a project of its
/// own, whose wires nobody has made.
fn record(prj: &Project) -> &[WireExport] {
    let m = &prj.layout.manufacturing;
    if m.wire_exports_of == prj.info.id { &m.wire_exports } else { &[] }
}

fn by_id(wires: &[WireExport]) -> HashMap<&str, Vec<&WireExport>> {
    let mut v: HashMap<&str, Vec<&WireExport>> = HashMap::new();
    for w in wires {
        v.entry(&w.id).or_default().push(w);
    }
    v
}

/// Of each wire of `now`, whether a machine still has to make it: none has it as it is now, and it has a length. Each
/// record stands for one wire, also where two have the same ID.
fn open(prj: &Project, now: &[WireExport]) -> Vec<bool> {
    let mut have = by_id(record(prj));
    now.iter()
        .map(|w| {
            let made = have.get_mut(w.id.as_str()).and_then(|list| {
                let i = list.iter().position(|r| !r.replaced && same_wire(r, w))?;
                Some(list.remove(i))
            });
            made.is_none() && has_length(w)
        })
        .collect()
}

fn with_id(prj: &Project) -> Result<(), String> {
    if prj.info.id.is_empty() { Err(tr("The project has no ID yet, by which its wires are recognised: save it first").into()) } else { Ok(()) }
}

/// Every wire of the lists as it is now: of the harnesses and of the panel layout.
fn all_now(prj: &Project, an: &Analysis) -> Result<Vec<WireExport>, String> {
    Ok(snapshots(prj, an, &rows_if_any(prj, an, Source::All)?, ""))
}

/// Records the wires of `source` that are new or changed as exported on `date`; gives how many. The state a machine
/// had of a changed wire stays on the removal list.
pub fn mark(prj: &mut Project, an: &Analysis, source: Source, date: &str) -> Result<usize, String> {
    with_id(prj)?;
    let wires = snapshots(prj, an, &rows_of(prj, an, source)?, date);
    let new: Vec<WireExport> = wires.iter().zip(open(prj, &wires)).filter(|(_, open)| *open).map(|(w, _)| w.clone()).collect();
    if new.is_empty() {
        return Ok(0);
    }
    let why = reasons(prj, an, &all_now(prj, an)?);
    let again: HashSet<&str> = new.iter().map(connection).collect();
    let id = prj.info.id.clone();
    let m = &mut prj.layout.manufacturing;
    if m.wire_exports_of != id {
        m.wire_exports.clear();
        m.wire_exports_of = id;
    }
    for (w, why) in m.wire_exports.iter_mut().zip(why) {
        w.replaced |= why == Some(Removal::Changed) && again.contains(connection(w));
    }
    let n = new.len();
    m.wire_exports.extend(new);
    Ok(n)
}

/// Why a wire that was made is of no use any more, or not known to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// Its connection is gone.
    Deleted,
    /// It is made otherwise now, also as the core of a cable or no longer as one.
    Changed,
    /// Its connection is there, but it has no length now: the panel layout does not route it, or its harness is not laid out.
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

/// Of each wire of the record why it is not in the project as it was exported; `now`: every wire as it is now.
fn reasons(prj: &Project, an: &Analysis, now: &[WireExport]) -> Vec<Option<Removal>> {
    let record = record(prj);
    if record.is_empty() {
        return Vec::new();
    }
    let (now, connected) = (by_id(now), connected(prj, an));
    let connections: HashSet<&str> = connected.values().map(String::as_str).collect();
    record
        .iter()
        .map(|w| match now.get(w.id.as_str()) {
            _ if w.replaced => Some(Removal::Changed),
            Some(list) if list.iter().all(|n| !has_length(n)) => Some(Removal::NotRouted),
            Some(list) => (!list.iter().any(|n| same_wire(w, n))).then_some(Removal::Changed),
            None if connected.contains_key(&w.id) => Some(Removal::NotRouted),
            None if connections.contains(connection(w)) => Some(Removal::Changed),
            None => Some(Removal::Deleted),
        })
        .collect()
}

/// The exported wires that are not in the project as they were exported, in the order of their export.
pub fn removals<'a>(prj: &'a Project, an: &Analysis) -> Result<Vec<(&'a WireExport, Removal)>, String> {
    if record(prj).is_empty() {
        return Ok(Vec::new());
    }
    let why = reasons(prj, an, &all_now(prj, an)?);
    Ok(record(prj).iter().zip(why).filter_map(|(w, why)| Some((w, why?))).collect())
}

/// How the wires of the project stand to what the machines got.
#[derive(Clone, Debug, PartialEq)]
pub struct Status<'a> {
    /// Wires no machine got yet, and those it got otherwise.
    pub new: usize,
    pub changed: usize,
    /// Wires a machine has as they are now.
    pub exported: usize,
    /// Wires no machine can make yet.
    pub without_length: usize,
    pub removals: Vec<(&'a WireExport, Removal)>,
}

/// The state of all wires of the lists: of the harnesses and of the panel layout.
pub fn status<'a>(prj: &'a Project, an: &Analysis) -> Result<Status<'a>, String> {
    let now = all_now(prj, an)?;
    let removals: Vec<(&WireExport, Removal)> = record(prj).iter().zip(reasons(prj, an, &now)).filter_map(|(w, why)| Some((w, why?))).collect();
    let otherwise: HashSet<&str> = removals.iter().filter(|(w, why)| !w.replaced && *why == Removal::Changed).map(|(w, _)| connection(w)).collect();
    let open: Vec<&WireExport> = now.iter().zip(open(prj, &now)).filter(|(_, open)| *open).map(|(w, _)| w).collect();
    let changed = open.iter().filter(|w| otherwise.contains(connection(w))).count();
    let without_length = now.iter().filter(|w| !has_length(w)).count();
    Ok(Status { new: open.len() - changed, changed, exported: now.len() - open.len() - without_length, without_length, removals })
}

/// The removal list as CSV; only its header when every exported wire is still used.
pub fn removal_list(prj: &Project, an: &Analysis) -> Result<String, String> {
    let mut out = REMOVAL_COLUMNS.join(";") + "\n";
    for (w, why) in removals(prj, an)? {
        let fields = [why.key(), &w.number, &w.was_in, &w.was_cable, &w.was_core, &w.color, &w.cross_section, &w.cut_length, &w.was_from, &w.was_to, &w.date, &w.id];
        out.push_str(&fields.map(openecraft_parts::csv_escape).join(";"));
        out.push('\n');
    }
    Ok(out)
}

/// Drops the wires deleted or changed from the record, once the workshop has taken them out; `all`: the whole record,
/// so that every wire is new again. Gives how many.
pub fn forget(prj: &mut Project, an: &Analysis, all: bool) -> Result<usize, String> {
    let why = if all { Vec::new() } else { reasons(prj, an, &all_now(prj, an)?) };
    let exports = &mut prj.layout.manufacturing.wire_exports;
    let before = exports.len();
    if all {
        exports.clear();
    } else {
        let mut why = why.into_iter();
        exports.retain(|_| !matches!(why.next().flatten(), Some(Removal::Deleted | Removal::Changed)));
    }
    Ok(before - exports.len())
}

#[cfg(test)]
mod tests;
