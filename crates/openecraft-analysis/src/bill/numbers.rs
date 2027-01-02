//! The position numbers of the bill of materials (F13.13, [`BillNumbers`]): how they are given, in what order the report
//! shows its parts with them, and what is wrong with them.

use super::Line;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::bill_numbers::{BillNumbers, Restart};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::parts::find_part;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

/// The largest position number, and the largest step between two.
pub const MAX_NUMBER: u32 = 1_000_000;
pub const MAX_STEP: u32 = 1_000;

/// Where the numbers can begin again, and their names in commands in the same order.
pub const RESTARTS: [Restart; 3] = [Restart::Never, Restart::Manufacturer, Restart::ProductGroup];
pub const RESTART_KEYS: [&str; 3] = ["never", "manufacturer", "product_group"];

pub fn restart_title(restart: Restart) -> &'static str {
    tr(match restart {
        Restart::Never => tr_const!("Never"),
        Restart::Manufacturer => tr_const!("Per manufacturer"),
        Restart::ProductGroup => tr_const!("Per product group"),
    })
}

pub fn restart_key(restart: Restart) -> &'static str {
    RESTART_KEYS[RESTARTS.iter().position(|r| *r == restart).unwrap_or_default()]
}

/// What the parts are sorted by before they get their numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    PartNumber,
    TypeNumber,
    Manufacturer,
    Description,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [SortBy::PartNumber, SortBy::TypeNumber, SortBy::Manufacturer, SortBy::Description];
    /// Their names in commands, in the order of [`SortBy::ALL`].
    pub const KEYS: [&'static str; 4] = ["part_number", "type_number", "manufacturer", "description"];

    pub fn key(self) -> &'static str {
        SortBy::KEYS[SortBy::ALL.iter().position(|s| *s == self).unwrap_or_default()]
    }

    pub fn from_key(key: &str) -> Option<SortBy> {
        SortBy::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            SortBy::PartNumber => tr_const!("Part number"),
            SortBy::TypeNumber => tr_const!("Type number"),
            SortBy::Manufacturer => tr_const!("Manufacturer"),
            SortBy::Description => tr_const!("Description"),
        })
    }

    fn of(self, line: &Line) -> &str {
        match self {
            SortBy::PartNumber => "",
            SortBy::TypeNumber => &line.type_number,
            SortBy::Manufacturer => &line.manufacturer,
            SortBy::Description => &line.description,
        }
    }
}

/// How the position numbers are given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbering {
    pub start: u32,
    pub step: u32,
    pub sort: SortBy,
    /// Not read with `only_missing`: the numbers go on as they were begun.
    pub restart: Restart,
    /// The numbers given stay; a part without one gets the next after the highest.
    pub only_missing: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering { start: 1, step: 1, sort: SortBy::default(), restart: Restart::default(), only_missing: false }
    }
}

/// What the number of `part` counts in: nothing, its manufacturer or its product group.
fn counted_in(prj: &Project, restart: Restart, part: &str) -> String {
    let data = || find_part(prj, None, part);
    match restart {
        Restart::Never => String::new(),
        Restart::Manufacturer => data().map(|p| p.manufacturer.clone()).unwrap_or_default(),
        Restart::ProductGroup => data().map(|p| p.group.clone()).unwrap_or_default(),
    }
}

/// An empty text after all others.
fn by_text(a: &str, b: &str) -> Ordering {
    a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b))
}

/// The position numbers of the `lines` of the bill, each part once, given by `how`.
pub fn number(prj: &Project, mut lines: Vec<Line>, how: Numbering) -> Result<BillNumbers, String> {
    lines.sort_by(|a, b| by_text(how.sort.of(a), how.sort.of(b)).then_with(|| natural_cmp(&a.part, &b.part)));
    let goes_on = how.only_missing && !prj.bill_numbers.is_empty();
    let mut out = if goes_on { prj.bill_numbers.clone() } else { BillNumbers { restart: how.restart, numbers: BTreeMap::new() } };
    let mut highest: HashMap<String, u32> = HashMap::new();
    for (part, n) in &out.numbers {
        let at = highest.entry(counted_in(prj, out.restart, part)).or_default();
        *at = (*at).max(*n);
    }
    for l in lines {
        if out.numbers.contains_key(&l.part) {
            continue;
        }
        let count = counted_in(prj, out.restart, &l.part);
        let n = highest.get(&count).map_or(how.start.max(1), |h| h.saturating_add(how.step.max(1)));
        if n > MAX_NUMBER {
            return Err(tr_fmt!("The position numbers would go beyond {}: choose a smaller start or step", MAX_NUMBER));
        }
        highest.insert(count, n);
        out.numbers.insert(l.part, n);
    }
    Ok(out)
}

/// The other parts that the project gave the number of `part`, where the numbers begin again only those of its count.
pub fn same_number(prj: &Project, part: &str) -> Vec<String> {
    let stored = &prj.bill_numbers;
    let Some(n) = stored.numbers.get(part) else { return Vec::new() };
    let count = counted_in(prj, stored.restart, part);
    stored.numbers.iter().filter(|(p, m)| *m == n && *p != part && counted_in(prj, stored.restart, p) == count).map(|(p, _)| p.clone()).collect()
}

/// The numbers given to several of `parts`, each with these parts.
pub(super) fn given_twice<'a>(prj: &Project, parts: impl Iterator<Item = &'a String>) -> Vec<(u32, Vec<&'a String>)> {
    let stored = &prj.bill_numbers;
    let mut by_number: BTreeMap<u32, Vec<&String>> = BTreeMap::new();
    for part in parts {
        if let Some(n) = stored.numbers.get(part) {
            by_number.entry(*n).or_default().push(part);
        }
    }
    let mut out = Vec::new();
    for (n, parts) in by_number.into_iter().filter(|(_, parts)| parts.len() > 1) {
        let mut counts: BTreeMap<String, Vec<&String>> = BTreeMap::new();
        for part in parts {
            counts.entry(counted_in(prj, stored.restart, part)).or_default().push(part);
        }
        out.extend(counts.into_values().filter(|parts| parts.len() > 1).map(|parts| (n, parts)));
    }
    out
}

/// The parts in the order of the report with what it shows as their position: the position numbers, by what they count
/// in, and nothing for a part without one, these last. While no number is stored the lines are counted as they come.
pub(crate) fn positions<'a>(prj: &Project, parts: impl Iterator<Item = &'a String>) -> Vec<(String, &'a String)> {
    let stored = &prj.bill_numbers;
    if stored.is_empty() {
        return parts.enumerate().map(|(i, part)| ((i + 1).to_string(), part)).collect();
    }
    let mut out: Vec<(Option<u32>, String, &String)> = parts.map(|part| (stored.numbers.get(part).copied(), counted_in(prj, stored.restart, part), part)).collect();
    out.sort_by(|a, b| a.0.is_none().cmp(&b.0.is_none()).then_with(|| by_text(&a.1, &b.1)).then(a.0.cmp(&b.0)).then_with(|| natural_cmp(a.2, b.2)));
    out.into_iter().map(|(n, _, part)| (n.map(|n| n.to_string()).unwrap_or_default(), part)).collect()
}

/// The `parts` of the bill without a position number and the numbers given twice, once numbers are stored.
pub(crate) fn problems<'a>(prj: &Project, parts: impl Iterator<Item = &'a String> + Clone) -> Vec<Issue> {
    let stored = &prj.bill_numbers;
    if stored.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Issue> = parts
        .clone()
        .filter(|part| !stored.numbers.contains_key(*part))
        .map(|part| openecraft_core::issue!(Severity::Warning, None, "Part {} has no position number in the bill of materials", part))
        .collect();
    for (n, parts) in given_twice(prj, parts) {
        let parts = parts.into_iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        out.push(openecraft_core::issue!(Severity::Warning, None, "Position number {} of the bill of materials is given to several parts: {}", n, parts));
    }
    out
}

#[cfg(test)]
mod tests;
