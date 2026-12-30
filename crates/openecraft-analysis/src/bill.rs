//! The bill of materials as data to look at and to edit (F13.13): its lines as the report counts them
//! (`reports::bom_groups`), each with the part references of the devices behind it, grouped by the
//! manufacturer, the product group or the structure.

use crate::reports::bom_groups;
use openecraft_core::analysis::Analysis;
use openecraft_core::bill::{bill_of_parts, Scope};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::bill_numbers::{BillNumbers, Restart};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::parts::{find_part, shown_part};
use openecraft_core::structure::{self, Aspect, Dt};
use openecraft_i18n::{tr, tr_const};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// What the lines are grouped by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupBy {
    #[default]
    None,
    Manufacturer,
    ProductGroup,
    /// The structure of the devices (`=A1+L1`).
    Structure,
    /// The location of the devices (`+L1`).
    Location,
}

impl GroupBy {
    pub const ALL: [GroupBy; 5] = [GroupBy::None, GroupBy::Manufacturer, GroupBy::ProductGroup, GroupBy::Structure, GroupBy::Location];
    pub const KEYS: [&'static str; 5] = ["none", "manufacturer", "product_group", "structure", "location"];

    pub fn from_key(key: &str) -> Option<GroupBy> {
        GroupBy::ALL.into_iter().zip(GroupBy::KEYS).find(|(_, k)| *k == key).map(|(g, _)| g)
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            GroupBy::None => tr_const!("Not grouped"),
            GroupBy::Manufacturer => tr_const!("Manufacturer"),
            GroupBy::ProductGroup => tr_const!("Product group"),
            GroupBy::Structure => tr_const!("Structure"),
            GroupBy::Location => tr_const!("Location"),
        })
    }

    fn by_device(self) -> bool {
        matches!(self, GroupBy::Structure | GroupBy::Location)
    }
}

/// A part reference of a device that a line counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub tag: String,
    /// Its place among the parts of the device, from 1 (`set_device_part_quantity`); 0 for the material
    /// of a terminal strip without a reference (end brackets, jumpers), which cannot be edited.
    pub index: usize,
    /// The quantity the line counts for it: a terminal part counts per terminal of its strip.
    pub quantity: f32,
    /// The quantity the reference holds.
    pub count: u32,
}

/// A part of the project with everything that needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub part: String,
    /// Its position number (`Project::bill_numbers`); none is given yet.
    pub item: Option<u32>,
    pub type_number: String,
    pub description: String,
    pub manufacturer: String,
    pub product_group: String,
    pub unit: String,
    /// Whether the part data is in the project or the shipped catalog.
    pub known: bool,
    pub quantity: f32,
    /// The part references of the devices.
    pub uses: Vec<Use>,
    /// What else needs it: cables, harnesses, the panel layout, the wiring and the markers.
    pub others: Vec<String>,
    /// The components of an assembly, with their quantity in this line.
    pub components: Vec<(String, f32)>,
}

impl Line {
    fn describe(&mut self, p: &openecraft_core::parts::Part) {
        self.type_number.clone_from(&p.type_number);
        self.description.clone_from(&p.description);
        self.manufacturer.clone_from(&p.manufacturer);
        self.product_group.clone_from(&p.group);
        self.unit.clone_from(&p.quantity_unit);
    }

    /// Whether the line has `text` in its number, type, description or manufacturer; empty matches all.
    pub fn matches(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        text.is_empty() || [&self.part, &self.type_number, &self.description, &self.manufacturer].iter().any(|t| t.to_lowercase().contains(&text))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Empty when nothing is grouped or the lines have no value for it.
    pub title: String,
    pub lines: Vec<Line>,
}

/// The lines of the bill of materials in groups, both in natural order, the group without a title last.
/// The quantities of a part over all groups are those of the report.
pub fn groups(prj: &Project, an: &Analysis, by: GroupBy) -> Vec<Group> {
    let mut uses: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    for r in bill_of_parts(prj, &an.index, Scope::Project).into_iter().filter(|r| !r.is_component()) {
        let held = prj.devices.get(&r.tag).and_then(|d| d.parts.iter().position(|p| p.id == r.row && r.row != 0).map(|i| (i + 1, d.parts[i].count)));
        let (index, count) = held.unwrap_or_default();
        uses.entry(r.part).or_default().push(Use { tag: r.tag, index, quantity: r.quantity, count });
    }
    let mut out: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    for (part, g) in bom_groups(prj, &an.index, &an.wiring, &an.ends, &an.connections) {
        let data = shown_part(prj, &part);
        let mut line = Line { known: data.is_some(), quantity: g.qty, uses: uses.remove(&part).unwrap_or_default(), components: g.components, ..Default::default() };
        if let Some(p) = data {
            line.describe(&p);
        }
        line.others = g.used.into_iter().filter(|t| !line.uses.iter().any(|u| u.tag == *t)).collect();
        line.others.sort_by(|a, b| natural_cmp(a, b));
        line.others.dedup();
        line.item = prj.bill_numbers.numbers.get(&part).copied();
        line.part = part;
        if !by.by_device() {
            let title = match by {
                GroupBy::Manufacturer => line.manufacturer.clone(),
                GroupBy::ProductGroup => line.product_group.clone(),
                _ => String::new(),
            };
            out.entry(title).or_default().push(line);
            continue;
        }
        for (title, line) in split(prj, an, by, line) {
            out.entry(title).or_default().push(line);
        }
    }
    let mut out: Vec<Group> = out.into_iter().map(|(title, lines)| Group { title, lines }).collect();
    out.sort_by(|a, b| a.title.is_empty().cmp(&b.title.is_empty()).then_with(|| natural_cmp(&a.title, &b.title)));
    for g in &mut out {
        g.lines.sort_by(|a, b| by_item(a.item, b.item).then_with(|| natural_cmp(&a.part, &b.part)));
    }
    out
}

/// The parts of the project without a device, in natural order: no line of the bill `of` counts them, alone or
/// as a component, and no device and nothing in the panel layout names them (they may be left out of the bill).
pub fn without_device(prj: &Project, of: &[Group]) -> Vec<Line> {
    let lines = of.iter().flat_map(|g| &g.lines);
    let mut used: BTreeSet<&str> = lines.flat_map(|l| std::iter::once(l.part.as_str()).chain(l.components.iter().map(|(part, _)| part.as_str()))).collect();
    used.extend(prj.devices.values().flat_map(|d| d.parts.iter().map(|r| r.number.as_str())));
    used.extend(prj.layout.enclosures.iter().flat_map(|e| std::iter::once(e.part.as_str()).chain(e.items.iter().map(|i| i.part.as_str()))));
    let mut out: Vec<Line> = prj
        .parts
        .iter()
        .filter(|p| !p.is_accessory_list() && !used.contains(p.number.as_str()))
        .map(|p| {
            let mut line = Line { part: p.number.clone(), known: true, ..Default::default() };
            line.describe(&shown_part(prj, &p.number).unwrap_or(std::borrow::Cow::Borrowed(p)));
            line
        })
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.part, &b.part));
    out
}

/// The line in one piece per structure of its devices; what no device needs stays in the piece without one.
fn split(prj: &Project, an: &Analysis, by: GroupBy, line: Line) -> BTreeMap<String, Line> {
    let total: f32 = line.quantity;
    let mut out: BTreeMap<String, Line> = BTreeMap::new();
    let data = Line { quantity: 0.0, uses: Vec::new(), others: Vec::new(), components: Vec::new(), ..line.clone() };
    let mut counted = 0.0;
    for u in line.uses {
        let piece = out.entry(place(prj, an, by, &u.tag)).or_insert_with(|| data.clone());
        piece.quantity += u.quantity;
        counted += u.quantity;
        piece.uses.push(u);
    }
    let rest = total - counted;
    if rest.abs() > 1e-3 || !line.others.is_empty() || out.is_empty() {
        let piece = out.entry(String::new()).or_insert(data);
        piece.quantity += rest;
        piece.others = line.others;
    }
    for piece in out.values_mut().filter(|p| total > 0.0 && p.quantity > 0.0) {
        piece.components = line.components.iter().map(|(part, n)| (part.clone(), n * piece.quantity / total)).collect();
    }
    out
}

/// The structure or the location of a device: of its tag, completed by the page of its first symbol.
fn place(prj: &Project, an: &Analysis, by: GroupBy, tag: &str) -> String {
    let page = an.index.devices.get(tag).and_then(|d| d.mains.first().or_else(|| d.others.first())).and_then(|l| prj.pages.get(l.page));
    let dt = Dt::parse(&page.map_or_else(|| tag.to_string(), |pg| structure::complete(pg, tag)));
    match by {
        GroupBy::Location if dt.location.is_empty() => String::new(),
        GroupBy::Location => Aspect::Location.format(&dt.location),
        _ => dt.structure(),
    }
}

/// By position number, those without one last.
fn by_item(a: Option<u32>, b: Option<u32>) -> Ordering {
    a.is_none().cmp(&b.is_none()).then(a.cmp(&b))
}

/// The keys of [`Restart`] in the commands, in the order of [`restarts`].
pub const RESTART_KEYS: [&str; 3] = ["never", "manufacturer", "product_group"];

/// Every restart with its key and its title.
pub fn restarts() -> [(Restart, &'static str, &'static str); 3] {
    [(Restart::Never, RESTART_KEYS[0], tr("Never")), (Restart::Manufacturer, RESTART_KEYS[1], tr("Per manufacturer")), (Restart::ProductGroup, RESTART_KEYS[2], tr("Per product group"))]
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
}

/// The largest position number and the largest start value; the largest step.
pub const MAX_NUMBER: u32 = 1_000_000;
pub const MAX_STEP: u32 = 1_000;

/// How the position numbers are given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbering {
    pub start: u32,
    pub step: u32,
    pub sort: SortBy,
    /// Not read with `only_missing`: the numbers go on as they were begun.
    pub restart: Restart,
    /// The numbers given stay; the parts without one get the next after the highest.
    pub only_missing: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering { start: 1, step: 1, sort: SortBy::default(), restart: Restart::default(), only_missing: false }
    }
}

/// What the numbers of a part count in: nothing, its manufacturer or its product group.
fn counted_in(prj: &Project, restart: Restart, part: &str) -> String {
    let data = || find_part(prj, None, part);
    match restart {
        Restart::Never => String::new(),
        Restart::Manufacturer => data().map(|p| p.manufacturer.clone()).unwrap_or_default(),
        Restart::ProductGroup => data().map(|p| p.group.clone()).unwrap_or_default(),
    }
}

/// The position numbers of the parts of the bill given by `how`.
pub fn number(prj: &Project, an: &Analysis, how: Numbering) -> BillNumbers {
    let mut lines: Vec<Line> = groups(prj, an, GroupBy::None).into_iter().flat_map(|g| g.lines).collect();
    let key = |l: &Line| match how.sort {
        SortBy::PartNumber => String::new(),
        SortBy::TypeNumber => l.type_number.clone(),
        SortBy::Manufacturer => l.manufacturer.clone(),
        SortBy::Description => l.description.clone(),
    };
    // A part without the value comes after those with it.
    lines.sort_by(|a, b| {
        let (x, y) = (key(a), key(b));
        x.is_empty().cmp(&y.is_empty()).then_with(|| natural_cmp(&x, &y)).then_with(|| natural_cmp(&a.part, &b.part))
    });
    let mut out = if how.only_missing && !prj.bill_numbers.is_empty() { prj.bill_numbers.clone() } else { BillNumbers { restart: how.restart, numbers: BTreeMap::new() } };
    let mut highest: BTreeMap<String, u32> = BTreeMap::new();
    for (part, n) in &out.numbers {
        let at = highest.entry(counted_in(prj, out.restart, part)).or_default();
        *at = (*at).max(*n);
    }
    for l in &lines {
        if out.numbers.contains_key(&l.part) {
            continue;
        }
        let group = counted_in(prj, out.restart, &l.part);
        let n = highest.get(&group).map_or(how.start.max(1), |h| h.saturating_add(how.step.max(1)));
        highest.insert(group, n);
        out.numbers.insert(l.part.clone(), n);
    }
    out
}

/// The parts in the order of the report with what it shows as their position: the position numbers, by what they
/// count in, and nothing for a part without one; while none is stored the lines are counted.
pub(crate) fn positions<'a>(prj: &Project, parts: impl Iterator<Item = &'a String>) -> Vec<(String, &'a String)> {
    let stored = &prj.bill_numbers;
    if stored.is_empty() {
        return parts.enumerate().map(|(i, part)| ((i + 1).to_string(), part)).collect();
    }
    let mut out: Vec<(Option<u32>, String, &String)> = parts.map(|part| (stored.numbers.get(part).copied(), counted_in(prj, stored.restart, part), part)).collect();
    out.sort_by(|a, b| {
        let group = a.1.is_empty().cmp(&b.1.is_empty()).then_with(|| natural_cmp(&a.1, &b.1));
        a.0.is_none().cmp(&b.0.is_none()).then(group).then(by_item(a.0, b.0)).then_with(|| natural_cmp(a.2, b.2))
    });
    out.into_iter().map(|(n, _, part)| (n.map(|n| n.to_string()).unwrap_or_default(), part)).collect()
}

/// Parts of the bill without an position number and numbers given twice, once numbers are stored.
pub(crate) fn number_problems<'a>(prj: &Project, parts: impl Iterator<Item = &'a String>) -> Vec<Issue> {
    let stored = &prj.bill_numbers;
    if stored.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut given: BTreeMap<(String, u32), BTreeSet<&str>> = BTreeMap::new();
    for part in parts {
        match stored.numbers.get(part) {
            Some(n) => _ = given.entry((counted_in(prj, stored.restart, part), *n)).or_default().insert(part),
            None => out.push(openecraft_core::issue!(Severity::Warning, None, "Part {} has no position number in the bill of materials", part)),
        }
    }
    for ((_, n), parts) in given.into_iter().filter(|(_, parts)| parts.len() > 1) {
        let parts = parts.into_iter().collect::<Vec<_>>().join(", ");
        out.push(openecraft_core::issue!(Severity::Warning, None, "Position number {} of the bill of materials is given to several parts: {}", n, parts));
    }
    out
}

#[cfg(test)]
mod tests;
