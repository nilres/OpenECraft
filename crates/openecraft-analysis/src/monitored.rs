//! The monitored parts ([`Project::monitored_parts`], roadmap F04.13) compared with the parts the project uses, as the
//! bill of materials counts them: an assembly counts as itself, not by its components.

use crate::reports::bom_groups;
use openecraft_core::index::Index;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::monitored::MonitoredPart;
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::netlist::Connection;
use openecraft_core::panel::RoutedWire;
use openecraft_core::production::Ends;
use openecraft_core::xlsx;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// A part of the list with the sums of all its entries.
#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub part: String,
    pub allowed: u32,
    pub used: f32,
}

impl Balance {
    /// How many are left; below zero: more are used than allowed.
    pub fn spare(&self) -> f32 {
        self.allowed as f32 - self.used
    }
}

/// The list compared with the project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    /// The parts of the list, each once, in natural order.
    pub parts: Vec<Balance>,
    /// The parts the project uses that are not on the list, with their quantity.
    pub unlisted: Vec<(String, f32)>,
}

impl Monitor {
    pub fn of(&self, part: &str) -> Option<&Balance> {
        self.parts.iter().find(|b| b.part == part)
    }
}

pub fn compare(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Monitor {
    let used: BTreeMap<String, f32> = bom_groups(prj, idx, wiring, ends, conns).into_iter().map(|(part, g)| (part, g.qty)).collect();
    let mut allowed: BTreeMap<&str, u32> = BTreeMap::new();
    for e in prj.monitored_parts.iter() {
        let sum = allowed.entry(e.part.as_str()).or_default();
        *sum = sum.saturating_add(e.allowed);
    }
    let listed: BTreeSet<&str> = allowed.keys().copied().collect();
    let mut unlisted: Vec<(String, f32)> = used.iter().filter(|(part, _)| !listed.contains(part.as_str())).map(|(part, n)| (part.clone(), *n)).collect();
    let mut parts: Vec<Balance> = allowed.into_iter().map(|(part, allowed)| Balance { part: part.to_string(), allowed, used: used.get(part).copied().unwrap_or_default() }).collect();
    parts.sort_by(|a, b| natural_cmp(&a.part, &b.part));
    unlisted.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Monitor { parts, unlisted }
}

/// A quantity without decimals where it has none.
pub fn amount(n: f32) -> String {
    if n.fract().abs() < 1e-3 { format!("{n:.0}") } else { format!("{n:.2}") }
}

/// The columns of the list in a file. *Used* and *Remaining* only inform: reading leaves them out.
const HEADER: [&str; 6] = ["Part", "Allowed", "Section", "Description", "Used", "Remaining"];

/// The largest number allowed of an entry.
pub const MAX_ALLOWED: u32 = 1_000_000;

/// The list as the rows of a file, its columns first. The used and remaining quantities are those of all entries of
/// the part together.
pub fn sheet(prj: &Project, found: &Monitor) -> Vec<Vec<String>> {
    let entry = |e: &MonitoredPart| {
        let sum = |f: fn(&Balance) -> f32| found.of(&e.part).map(|b| amount(f(b))).unwrap_or_default();
        vec![e.part.clone(), e.allowed.to_string(), e.section.clone(), e.description.clone(), sum(|b| b.used), sum(Balance::spare)]
    };
    std::iter::once(HEADER.map(String::from).to_vec()).chain(prj.monitored_parts.iter().map(entry)).collect()
}

/// The entries of a CSV file (`;` or `,`) or an Excel workbook (its first sheet) with the columns of [`sheet`], found by
/// their names in any order; only *Part* is needed. An entry without a number is allowed once, as one added by hand.
/// A row that cannot be read refuses the file: a list with a gap would look complete.
pub fn read(bytes: &[u8]) -> Result<Vec<MonitoredPart>, String> {
    let rows = if bytes.starts_with(b"PK") {
        xlsx::read(bytes)?.into_iter().next().map(|(_, rows)| rows).unwrap_or_default()
    } else {
        let text = std::str::from_utf8(bytes).map_err(|_| tr("Neither an Excel workbook (.xlsx) nor a CSV file in UTF-8").to_string())?;
        xlsx::rows_of_csv(text.trim_start_matches('\u{feff}'))
    };
    let Some((header, data)) = rows.split_first() else { return Err(tr("The file is empty").to_string()) };
    let column = |name: &str| header.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
    let part = column(HEADER[0]).ok_or_else(|| tr_fmt!("Column {} is missing", HEADER[0]))?;
    let [allowed, section, description] = [HEADER[1], HEADER[2], HEADER[3]].map(column);
    let mut entries = Vec::new();
    for (i, row) in data.iter().enumerate().filter(|(_, r)| r.iter().any(|c| !c.trim().is_empty())) {
        let cell = |at: Option<usize>| at.and_then(|c| row.get(c)).map(|c| c.trim()).unwrap_or_default();
        let number = cell(Some(part));
        if number.is_empty() {
            return Err(tr_fmt!("Row {} has no part number", i + 2));
        }
        let allowed = match cell(allowed) {
            "" => 1,
            n => whole(n).ok_or_else(|| tr_fmt!("Row {}: {} is no number of parts", i + 2, n))?,
        };
        entries.push(MonitoredPart { part: number.into(), allowed, section: cell(section).into(), description: cell(description).into() });
    }
    if entries.is_empty() {
        return Err(tr("The file names no part").to_string());
    }
    Ok(entries)
}

/// A number of parts as a spreadsheet writes it: `4`, also `4.0`.
fn whole(text: &str) -> Option<u32> {
    let n: f64 = text.replace(',', ".").parse().ok()?;
    (n.fract() == 0.0 && (0.0..=f64::from(MAX_ALLOWED)).contains(&n)).then_some(n as u32)
}

/// The findings of the check: parts used more often than allowed, parts still to be placed and how many parts are used
/// that are not on the list. A project without a list has none.
pub fn problems(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Vec<Issue> {
    if prj.monitored_parts.is_empty() {
        return Vec::new();
    }
    let found = compare(prj, idx, wiring, ends, conns);
    let mut out = Vec::new();
    for b in &found.parts {
        let spare = b.spare();
        if spare < -1e-3 {
            out.push(openecraft_core::issue!(Severity::Warning, None, "Part {}: {} used, {} allowed", b.part, amount(b.used), b.allowed));
        } else if spare > 1e-3 {
            out.push(openecraft_core::issue!(Severity::Info, None, "Part {}: {} of {} are still to be used", b.part, amount(spare), b.allowed));
        }
    }
    // One note for all: early on a list names few of the parts, and the pane shows each.
    if !found.unlisted.is_empty() {
        out.push(openecraft_core::issue!(Severity::Info, None, "Parts used that are not on the list of monitored parts: {}", found.unlisted.len()));
    }
    out
}

#[cfg(test)]
mod tests;
