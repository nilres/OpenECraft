//! The checks of a whole parts library (roadmap F15.6): those of [`check_parts_with`](super::check_parts_with) and
//! the ones that need every part of it, a part another one names, a number of the ERP or PDM system on several
//! parts and the replacements of parts no longer made. A catalog, an import or the parts of a project are a
//! selection: what they name may stand elsewhere, so they are not checked this way.

use super::{check_parts_with, Finding, Severity};
use crate::portal::Lifecycle;
use crate::{variant, Manufacturers, Part};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The checks [`check_library`] adds to [`super::CHECKS`].
pub const CHECKS: &[&str] = &["reference", "system_number", "lifecycle"];

/// The texts of their findings, as [`super::TEXTS`].
pub const TEXTS: &[&str] = &[NO_ACCESSORY, NO_COMPONENT, NO_FIT, NO_SUCCESSOR, NO_BASE, HOLDS_ITSELF, SAME_ERP, SAME_PDM, NO_REPLACEMENT, REPLACED_BY_OLD, REPLACED_IN_CIRCLE];

const NO_ACCESSORY: &str = "the accessory {} is not in the parts library";
const NO_COMPONENT: &str = "the component {} is not in the parts library";
const NO_FIT: &str = "the part {} this accessory fits is not in the parts library";
const NO_SUCCESSOR: &str = "the replacement {} is not in the parts library";
const NO_BASE: &str = "the part {} this is a variant of is not in the parts library";
const HOLDS_ITSELF: &str = "the assembly contains itself through its component {}";
const SAME_ERP: &str = "the ERP number {} is also that of {}";
const SAME_PDM: &str = "the PDM number {} is also that of {}";
const NO_REPLACEMENT: &str = "the part is discontinued and names no replacement";
const REPLACED_BY_OLD: &str = "the last replacement {} is discontinued too";
const REPLACED_IN_CIRCLE: &str = "the replacements lead back to {}";

/// Every check of a parts library but those in `without`, by the order of the parts, with the index of the part each
/// finding is about. A variant that takes fields from its base is checked with them.
pub fn check_library(parts: &[Part], shared: bool, makers: &Manufacturers, without: &BTreeSet<String>) -> Vec<(usize, Finding)> {
    let index = Index::new(parts);
    let whole: Cow<[Part]> = if parts.iter().any(Part::inherits) { Cow::Owned(parts.iter().map(|p| variant::resolve(p, &|n| index.part(n)).into_owned()).collect()) } else { Cow::Borrowed(parts) };
    let mut out = check_parts_with(&whole, shared, makers);
    out.extend(check_whole(parts, without));
    out.retain(|(_, f)| !without.contains(f.check));
    // By part; those of one part stay in the order of the checks.
    out.sort_by_key(|(i, _)| *i);
    out
}

/// The findings of [`CHECKS`] alone.
fn check_whole(parts: &[Part], without: &BTreeSet<String>) -> Vec<(usize, Finding)> {
    let index = Index::new(parts);
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let mut add = |check, text, args| out.push((i, Finding::new(Severity::Warning, check, text, args)));
        if !without.contains("reference") {
            references(part, &index, &mut |text, args| add("reference", text, args));
        }
        if !without.contains("lifecycle") {
            if let Some((text, args)) = replacement(part, &index) {
                add("lifecycle", text, args);
            }
        }
    }
    if !without.contains("system_number") {
        out.extend(same_numbers(parts, SAME_ERP, |p| &p.erp_number));
        out.extend(same_numbers(parts, SAME_PDM, |p| &p.pdm_number));
    }
    out
}

/// The parts by number. Numbers that differ only in case are one part, as for the parts server.
struct Index<'a> {
    parts: &'a [Part],
    by_number: HashMap<String, usize>,
}

impl<'a> Index<'a> {
    fn new(parts: &'a [Part]) -> Index<'a> {
        let mut by_number = HashMap::with_capacity(parts.len());
        for (i, p) in parts.iter().enumerate() {
            by_number.entry(key(&p.number)).or_insert(i);
        }
        Index { parts, by_number }
    }

    fn part(&self, number: &str) -> Option<&'a Part> {
        self.by_number.get(&key(number)).map(|&i| &self.parts[i])
    }
}

fn key(number: &str) -> String {
    number.trim().to_lowercase()
}

/// The numbers `part` names that no part of the library has, each once, and an assembly that contains itself.
fn references(part: &Part, index: &Index, add: &mut dyn FnMut(&'static str, Vec<String>)) {
    let accessories = part.accessories.iter().chain(&part.required_accessories).map(String::as_str);
    let named = accessories
        .map(|n| (NO_ACCESSORY, n))
        .chain(part.components.iter().map(|c| (NO_COMPONENT, c.number.as_str())))
        .chain(part.fits.iter().map(|n| (NO_FIT, n.as_str())))
        .chain([(NO_SUCCESSOR, part.successor.as_str()), (NO_BASE, part.variant_of.as_str())]);
    let mut met = BTreeSet::new();
    for (text, number) in named {
        let number = number.trim().to_string();
        if !number.is_empty() && index.part(&number).is_none() && met.insert((text, key(&number))) {
            add(text, vec![number]);
        }
    }
    if let Some(through) = part.components.iter().find(|c| contains(&c.number, &part.number, index)) {
        add(HOLDS_ITSELF, vec![through.number.clone()]);
    }
}

/// Whether the part `number` is `wanted` or an assembly with it at any depth.
fn contains(number: &str, wanted: &str, index: &Index) -> bool {
    let wanted = key(wanted);
    let mut met = BTreeSet::new();
    let mut open = vec![key(number)];
    while let Some(n) = open.pop() {
        if n == wanted {
            return true;
        }
        if met.insert(n.clone()) {
            open.extend(index.part(&n).into_iter().flat_map(|p| &p.components).map(|c| key(&c.number)));
        }
    }
    false
}

/// What is wrong with the replacement of a part that is no longer made: there is none, the last one along the chain is
/// no longer made either, or the chain comes back to a part met before. A replacement that is missing in the library is
/// a finding of `reference`.
fn replacement(part: &Part, index: &Index) -> Option<(&'static str, Vec<String>)> {
    let mut met = BTreeSet::from([key(&part.number)]);
    let mut last = part;
    while !last.successor.trim().is_empty() {
        let next = index.part(&last.successor)?;
        if !met.insert(key(&next.number)) {
            return Some((REPLACED_IN_CIRCLE, vec![next.number.clone()]));
        }
        last = next;
    }
    match last.lifecycle {
        Lifecycle::Discontinued if std::ptr::eq(last, part) => Some((NO_REPLACEMENT, Vec::new())),
        Lifecycle::Discontinued => Some((REPLACED_BY_OLD, vec![last.number.clone()])),
        _ => None,
    }
}

/// The parts that share a number of another system, a finding at each of them that names the others. A variant that takes
/// the number from its base has none of its own, and a number given twice in the library is a finding of its own.
fn same_numbers(parts: &[Part], text: &'static str, number: impl Fn(&Part) -> &str) -> Vec<(usize, Finding)> {
    /// The others named in one finding.
    const NAMED: usize = 5;
    let mut by: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in parts.iter().enumerate() {
        let n = number(p).trim();
        if !n.is_empty() {
            by.entry(n).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    for (n, with) in by.into_iter().filter(|(_, with)| with.len() > 1) {
        for &i in &with {
            let mine = key(&parts[i].number);
            let others: Vec<&str> = with.iter().map(|&o| parts[o].number.as_str()).filter(|o| key(o) != mine).collect();
            if others.is_empty() {
                continue;
            }
            let more = if others.len() > NAMED { ", …" } else { "" };
            let named = format!("{}{more}", others[..others.len().min(NAMED)].join(", "));
            out.push((i, Finding::new(Severity::Warning, "system_number", text, vec![n.to_string(), named])));
        }
    }
    out
}

#[cfg(test)]
mod tests;
