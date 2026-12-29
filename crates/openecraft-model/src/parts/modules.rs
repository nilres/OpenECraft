//! Modules (roadmap F04.13): assemblies whose components name devices nested in the device of the module
//! ([`super::Component::tag`]). Placing a module gives these devices their parts; the parts come with the module, so
//! the bill of materials counts them once.

use super::{ensure_in_project, find_part, PartRef, PartRole, PartsDb};
use crate::model::Project;

/// A part a module has for a device nested in its own.
#[derive(Clone, Debug, PartialEq)]
pub struct ModulePosition {
    /// The nested device (`-A1-K1`).
    pub tag: String,
    pub number: String,
    pub count: u32,
}

/// Pieces of a component: a part of a piece takes the whole one.
fn pieces(quantity: f32) -> u32 {
    quantity.ceil().clamp(1.0, 9999.0) as u32
}

/// The parts the module `number` has for the devices nested in `tag`, those of the modules in it too (one that
/// contains itself ends there).
pub fn module_positions(prj: &Project, db: Option<&PartsDb>, tag: &str, number: &str) -> Vec<ModulePosition> {
    fn walk(prj: &Project, db: Option<&PartsDb>, tag: &str, number: &str, path: &mut Vec<String>, out: &mut Vec<ModulePosition>) {
        let Some(part) = find_part(prj, db, number) else { return };
        path.push(number.to_string());
        for c in part.components.iter().filter(|c| !c.tag.is_empty() && !path.contains(&c.number)) {
            let at = format!("{tag}{}", c.tag);
            out.push(ModulePosition { tag: at.clone(), number: c.number.clone(), count: pieces(c.quantity) });
            if !path.contains(&c.number) {
                walk(prj, db, &at, &c.number, path, out);
            }
        }
        path.pop();
    }
    let mut out = Vec::new();
    walk(prj, db, tag, number, &mut Vec::new(), &mut out);
    out
}

/// What the modules of device `tag` have for the devices nested in it.
pub fn device_module_positions(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<ModulePosition> {
    let rows = prj.devices.get(tag).map(|d| d.parts.as_slice()).unwrap_or_default();
    rows.iter().flat_map(|r| module_positions(prj, db, tag, &r.number)).collect()
}

/// A position of a module that its nested device does not fill.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleGap {
    pub at: ModulePosition,
    pub reason: GapReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapReason {
    /// There is no such device.
    NoDevice,
    /// The device has no part, or only others of the module.
    NoPart,
    /// The device has a part that is not the module's.
    OtherPart,
}

/// The positions of the modules of device `tag` their devices do not fill; `exists`: whether a device is there.
pub fn module_gaps(prj: &Project, db: Option<&PartsDb>, tag: &str, exists: &dyn Fn(&str) -> bool) -> Vec<ModuleGap> {
    let positions = device_module_positions(prj, db, tag);
    let reason = |at: &ModulePosition| {
        if !exists(&at.tag) {
            return Some(GapReason::NoDevice);
        }
        let rows = prj.devices.get(&at.tag).map(|d| d.parts.as_slice()).unwrap_or_default();
        if rows.iter().any(|r| r.number == at.number) {
            return None;
        }
        let foreign = rows.iter().any(|r| r.role != PartRole::Accessory && !positions.iter().any(|p| p.tag == at.tag && p.number == r.number));
        Some(if foreign { GapReason::OtherPart } else { GapReason::NoPart })
    };
    positions.iter().filter_map(|at| Some(ModuleGap { at: at.clone(), reason: reason(at)? })).collect()
}

/// Gives the devices nested in `tag` the parts its modules have for them; gives the positions filled. With `replace`
/// a device with another part gets the module's in its place, else it keeps what it has.
pub fn distribute_module(prj: &mut Project, db: &PartsDb, tag: &str, replace: bool, exists: &dyn Fn(&str) -> bool) -> Vec<ModulePosition> {
    let gaps: Vec<ModuleGap> = module_gaps(prj, Some(db), tag, exists).into_iter().filter(|g| g.reason == GapReason::NoPart || replace && g.reason == GapReason::OtherPart).collect();
    let positions = device_module_positions(prj, Some(db), tag);
    for ModuleGap { at, reason } in &gaps {
        ensure_in_project(prj, db, &at.number);
        let d = prj.devices.entry(at.tag.clone()).or_default();
        if *reason == GapReason::OtherPart {
            // The accessories of the part go with it.
            d.parts.retain(|r| positions.iter().any(|p| p.tag == at.tag && p.number == r.number));
        }
        d.parts.push(PartRef { number: at.number.clone(), count: at.count, ..Default::default() });
    }
    if !gaps.is_empty() {
        prj.settle_part_refs();
    }
    gaps.into_iter().map(|g| g.at).collect()
}

/// How many units of the part `number` of device `tag` come with modules of the devices it is nested in, of those that
/// `counted` says are in the bill themselves.
pub fn in_modules(prj: &Project, tag: &str, number: &str, counted: &dyn Fn(&str) -> bool) -> u32 {
    let outer = tag.rmatch_indices('-').map(|(i, _)| tag.split_at(i)).filter(|(outer, _)| outer.contains('-') && counted(outer));
    outer
        .flat_map(|(outer, own)| prj.devices.get(outer).into_iter().flat_map(|d| &d.parts).map(move |r| (r, own)))
        .filter_map(|(r, own)| {
            let part = find_part(prj, None, &r.number)?;
            let of_one: u32 = part.components.iter().filter(|c| c.tag == own && c.number == number).map(|c| pieces(c.quantity)).sum();
            Some(of_one.saturating_mul(r.pieces().max(1)))
        })
        .sum()
}

#[cfg(test)]
mod tests;
