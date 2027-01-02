//! The bill of parts (roadmap 2.22 PR 4, plan `docs/roadmap/plans/2-22-part-references.md`): the
//! parts of the devices as the bill of materials counts them, one row per part reference with its
//! device by id, and below it the components of an assembly at any depth.
//!
//! An accessory is a part reference of its own (`PartRole::Accessory`, the row it accompanies in
//! `accessory_of`), so its row is listed like the others, an accessory of an accessory too. The
//! accessories a part's data names are not added: `select_part` and `add_accessories` make them
//! rows.

use crate::index::{DeviceEntry, Index};
use crate::model::{natural_cmp, Project};
use crate::symbols::Func;
use crate::{panel, parts, strips};
use std::collections::BTreeSet;

/// The devices a bill of parts covers.
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// Every device of the project.
    Project,
    /// The devices of these tags.
    Devices(&'a [String]),
}

/// One row of the bill of parts.
#[derive(Clone, Debug, PartialEq)]
pub struct BillRow {
    /// The hidden id of the device (`ByDevice`), 0 for a device without one yet.
    pub device: u64,
    /// The device's tag, as shown.
    pub tag: String,
    /// The part reference the row comes from; 0 for the material of a terminal strip that has
    /// none (end brackets, end plates, jumpers).
    pub row: u64,
    pub part: String,
    pub quantity: f32,
    /// For a component: the assemblies it is in, from the device's part down to the one that
    /// holds it. Empty for a part of the device itself.
    pub within: Vec<String>,
}

impl BillRow {
    /// Whether the row is a component of an assembly, which counts with the assembly.
    pub fn is_component(&self) -> bool {
        !self.within.is_empty()
    }
}

/// The parts of the devices of `scope` in the order of their tags, each followed by the
/// components of its assembly: terminal strips count their terminal parts as often as their
/// layout uses them ([`strips::device_parts`]); a device left out of the bill of materials, and a
/// part an item or an enclosure of the panel layout stands for already, are left out.
pub fn bill_of_parts(prj: &Project, idx: &Index, scope: Scope) -> Vec<BillRow> {
    let physical: BTreeSet<(&str, &str)> = prj
        .layout
        .enclosures
        .iter()
        .flat_map(|e| {
            std::iter::once((e.device_tag.as_str(), e.part.as_str()))
                .filter(|_| !e.is_assembly() && !e.is_room() && !e.bom_excluded && !parts::excluded_from_bom(prj, &e.device_tag))
                .chain(e.items.iter().filter(|i| i.kind != panel::ItemKind::Device && !i.bom_excluded && !parts::excluded_from_bom(prj, &i.tag)).map(|i| (i.tag.as_str(), i.part.as_str())))
        })
        .filter(|(tag, part)| !tag.is_empty() && !part.is_empty())
        .collect();
    let placed = panel::material_tags(prj);
    // Only a device with parts has rows, so the devices are asked, not the tags of the project.
    let in_scope = |tag: &String| match scope {
        Scope::Project => true,
        Scope::Devices(only) => only.contains(tag),
    };
    let mut tags: Vec<&String> = prj
        .devices
        .iter()
        .filter(|(_, d)| !d.parts.is_empty())
        .filter(|(tag, _)| in_scope(tag))
        .filter(|(tag, d)| {
            // A defined plug without a placed pin counts too.
            let plug = || prj.plugs.get(*tag).is_some_and(|p| p.definition.is_some());
            idx.devices.contains_key(*tag) || placed.contains(*tag) || strips::has_spares(prj, tag) || plug() || parts::is_material_device(prj, tag, d)
        })
        .map(|(tag, _)| tag)
        .filter(|tag| !parts::excluded_from_bom(prj, tag))
        .collect();
    // Without parts of its own a strip still has those of its areas.
    let bare = |tag: &&String| prj.devices.get(tag.as_str()).is_none_or(|d| d.parts.is_empty());
    let with_areas: BTreeSet<&String> = strips::areas::with_parts(prj).collect();
    tags.extend(with_areas.into_iter().filter(bare).filter(|t| in_scope(t) && idx.devices.contains_key(*t) && !parts::excluded_from_bom(prj, t)));
    // Only what is listed is put in the order of the tags.
    tags.sort_by(|a, b| natural_cmp(a, b));
    let empty = DeviceEntry::default();
    let strip_set: BTreeSet<&str> = tags.iter().filter(|tag| is_strip(prj, tag, idx.devices.get(**tag).unwrap_or(&empty))).map(|tag| tag.as_str()).collect();
    // Their terminals are read from the pages once, not for every strip.
    let _kept = (!strip_set.is_empty()).then(|| strips::keep_strips(prj, &strip_set));
    let mut out = Vec::new();
    for tag in tags {
        if bare(&tag) && !strip_set.contains(tag.as_str()) {
            continue;
        }
        let device = prj.devices.id_of(tag).unwrap_or(0);
        for (row, part, quantity) in strips::device_part_rows(prj, tag, strip_set.contains(tag.as_str()), &|n| physical.contains(&(tag.as_str(), n))) {
            let components = parts::assembly_rows(prj, &part, quantity);
            out.push(BillRow { device, tag: tag.clone(), row, part, quantity, within: Vec::new() });
            out.extend(components.into_iter().map(|(within, part, quantity)| BillRow { device, tag: tag.clone(), row, part, quantity, within }));
        }
    }
    out
}

/// Terminal strips are counted per terminal, everything else per device: a device without a main
/// function whose other functions include terminals, or that has spare ones ([`strips::is_strip`], from the index).
fn is_strip(prj: &Project, tag: &str, dev: &DeviceEntry) -> bool {
    let terminal = |l: &crate::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).and_then(|s| prj.symbol(&s.sym)).is_some_and(|d| d.func == Func::Terminal);
    dev.mains.is_empty() && (strips::has_spares(prj, tag) || dev.others.iter().any(terminal))
}

/// The quantity of each part the rows need, components included, in the order of first use.
pub fn totals(rows: &[BillRow]) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    for r in rows {
        match out.iter_mut().find(|(p, _)| *p == r.part) {
            Some(t) => t.1 += r.quantity,
            None => out.push((r.part.clone(), r.quantity)),
        }
    }
    out
}

#[cfg(test)]
mod tests;
