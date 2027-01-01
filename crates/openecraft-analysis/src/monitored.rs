//! The monitored parts ([`Project::monitored_parts`], roadmap F04.13) compared with the parts the project uses, as the
//! bill of materials counts them: an assembly counts as itself, not by its components.

use crate::reports::bom_groups;
use openecraft_core::harness::Wired;
use openecraft_core::index::Index;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::production::Ends;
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

pub fn compare(prj: &Project, idx: &Index, an: &dyn Wired, ends: &Ends) -> Monitor {
    let used: BTreeMap<String, f32> = bom_groups(prj, idx, an, ends).into_iter().map(|(part, g)| (part, g.qty)).collect();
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

/// The findings of the check: parts used more often than allowed, parts still to be placed and how many parts are used
/// that are not on the list. A project without a list has none.
pub fn problems(prj: &Project, idx: &Index, an: &dyn Wired, ends: &Ends) -> Vec<Issue> {
    if prj.monitored_parts.is_empty() {
        return Vec::new();
    }
    let found = compare(prj, idx, an, ends);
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
