//! The exchange of the part of an enclosure (roadmap F16.4): the enclosure takes what the new part
//! states, everything in it stays at its place on its surface, and what does not fit any more is listed.

use super::surfaces::Misfit;
use super::{doors, item_name, pairs, part_by_number, take_part, validate, ItemKind};
use crate::issue::Severity;
use crate::model::Project;
use crate::parts::{accessory, is_enclosure};
use openecraft_i18n::{tr, tr_fmt};

/// What an exchange of the part was made from, to read again what does not fit after it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Before {
    /// The part before.
    pub part: String,
    /// What did not fit then already.
    known: Vec<Misfit>,
}

/// Gives the enclosure `ei` another part, known to the project: size, system and mounting plate are the part's,
/// the hinge, the leaves of the door and a plinth of its own stay where the part states none. The items keep their distance from the left
/// top corner of their surface, or from the edges they are anchored to. Nothing is refused for want of room.
pub fn exchange(prj: &mut Project, ei: usize, number: &str) -> Result<Before, String> {
    let e = prj.layout.enclosures.get(ei).ok_or_else(|| tr_fmt!("No enclosure {}", ei))?;
    if e.is_room() || e.is_assembly() {
        return Err(tr_fmt!("{} is not an enclosure with a part", e.name));
    }
    let part = part_by_number(prj, number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?.into_owned();
    if !is_enclosure(&part) || part.depth <= 0.0 {
        return Err(tr_fmt!("{} is not an enclosure with a width, height and depth", number));
    }
    if e.part == part.number {
        return Err(tr("The enclosure has this part already").into());
    }
    let before = Before { part: e.part.clone(), known: warnings(prj, ei) };
    let tag = e.device_tag.clone();
    let e = &mut prj.layout.enclosures[ei];
    let width = e.width;
    // What came with the part before goes with it.
    if e.build.plinth_included || part.tech_value("Enclosure system").is_none() {
        e.build.system.clear();
    }
    if std::mem::take(&mut e.build.plinth_included) {
        e.build.plinth = 0.0;
    }
    (e.mounting_origin, e.mounting_size, e.no_implicit_plate) = (None, None, false);
    e.part.clone_from(&part.number);
    let leaves = std::mem::take(&mut e.door_leaves);
    take_part(e, &part);
    let stated = std::mem::replace(&mut e.door_leaves, leaves);
    doors::fit_width(e, width);
    if !stated.is_empty() {
        doors::change(e, stated);
    }
    e.part = part.number;
    super::apply_anchors(e);
    let ids: Vec<u64> = e.items.iter().map(|i| i.id).collect();
    pairs::release_moved(e, &ids, &prj.parts);
    crate::parts::replace_device_part(prj, &tag, &before.part, number);
    Ok(before)
}

fn warnings(prj: &Project, ei: usize) -> Vec<Misfit> {
    validate(prj, &prj.layout.enclosures[ei]).into_iter().filter(|f| f.severity != Severity::Info).map(|f| Misfit { items: f.items, reason: f.message }).collect()
}

/// What does not fit since the part was exchanged: the warnings of the checks of the layout that were not there
/// before, and accessories made for the part before but not for this one.
pub fn misfits(prj: &Project, ei: usize, before: &Before) -> Vec<Misfit> {
    let e = &prj.layout.enclosures[ei];
    let mut out: Vec<Misfit> = warnings(prj, ei).into_iter().filter(|m| !before.known.contains(m)).collect();
    if let (Some(old), Some(new)) = (part_by_number(prj, &before.part), part_by_number(prj, &e.part)) {
        for it in e.items.iter().filter(|i| i.kind == ItemKind::Accessory) {
            if part_by_number(prj, &it.part).is_some_and(|p| accessory::fits(&p, &old) && !accessory::fits(&p, &new)) {
                out.push(Misfit { items: vec![it.id], reason: tr_fmt!("{}: {} is no accessory of {}", e.name, item_name(e, it.id), e.part) });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
