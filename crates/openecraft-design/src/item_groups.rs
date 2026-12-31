//! Groups of page items (roadmap F02.8): making and breaking them up, what a pick of one item takes along, and which
//! object of a group its properties are about.

use crate::model::page_groups::{remapped, Group};
use crate::model::{Page, Project};
use crate::{ops, representation};
use openecraft_i18n::tr;
use std::collections::BTreeSet;

/// The items `sel` of the page with the other items of their outermost groups.
pub fn whole(page: &Page, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    let mut all = sel.clone();
    let touched: Vec<&Group> = page.groups.iter().filter(|g| touches(g, sel)).collect();
    if !touched.is_empty() {
        let there: BTreeSet<u64> = ops::all_ids(page).into_iter().collect();
        all.extend(touched.into_iter().flat_map(Group::all).filter(|id| there.contains(id)));
    }
    all
}

fn touches(g: &Group, sel: &BTreeSet<u64>) -> bool {
    sel.iter().any(|id| g.contains(*id))
}

/// Joins the items `sel`, with the groups they are in, to one group; returns its items.
pub fn group(page: &mut Page, sel: &BTreeSet<u64>) -> Result<BTreeSet<u64>, String> {
    let there: BTreeSet<u64> = ops::all_ids(page).into_iter().collect();
    let live = remapped(&page.groups, |id| there.contains(&id).then_some(id));
    let (inner, others): (Vec<Group>, Vec<Group>) = live.into_iter().partition(|g| touches(g, sel));
    let items: BTreeSet<u64> = sel.iter().copied().filter(|id| there.contains(id) && !inner.iter().any(|g| g.contains(*id))).collect();
    match (items.len(), inner.len()) {
        (0, 1) => return Err(tr("The selection is one group already").to_string()),
        (items, groups) if items + groups < 2 => return Err(tr("A group needs at least two objects").to_string()),
        _ => {}
    }
    let new = Group { items, groups: inner };
    let all = new.all();
    page.groups = others;
    page.groups.push(new);
    Ok(all)
}

/// Breaks up the outermost groups of the items `sel`; the groups in them stay. Returns how many it were.
pub fn ungroup(page: &mut Page, sel: &BTreeSet<u64>) -> Result<usize, String> {
    let (broken, mut left): (Vec<Group>, Vec<Group>) = page.groups.iter().cloned().partition(|g| touches(g, sel));
    if broken.is_empty() {
        return Err(tr("None of the objects is in a group").to_string());
    }
    let n = broken.len();
    left.extend(broken.into_iter().flat_map(|g| g.groups));
    page.groups = left;
    Ok(n)
}

/// The order in which the functions of a group are the one its properties are about.
const PRIORITY: [&str; 6] = ["multi_line", "fluid", "overview", "pair_cross_reference", "single_line", "pid"];

/// The object the properties and the functions of one object are about when `sel` is one group of page `page_i`: the
/// item `picked` in it, but for a text, a graphic or none the function of the first representation type. None when
/// `sel` is no group, or one without a function: that is edited as a block.
pub fn object(prj: &Project, page_i: usize, sel: &BTreeSet<u64>, picked: Option<u64>) -> Option<u64> {
    let page = prj.pages.get(page_i)?;
    let first = *sel.first()?;
    let g = page.groups.iter().find(|g| g.contains(first))?;
    if !sel.iter().all(|id| g.contains(*id)) || sel.len() < 2 {
        return None;
    }
    let rank = |s: &crate::model::SymbolInst| {
        let ty = representation::placed_type(prj, page_i, s);
        ty.has_function.then(|| PRIORITY.iter().position(|k| *k == ty.key).unwrap_or(PRIORITY.len()))
    };
    let logical = |id: u64| match page.symbols.iter().find(|s| s.id == id) {
        Some(s) => rank(s).is_some(),
        None => {
            page.wires.iter().any(|w| w.id == id)
                || page.conn_defs.iter().any(|c| c.id == id)
                || page.cable_defs.iter().any(|c| c.id == id)
                || page.junctions.iter().any(|j| j.id == id)
                || page.structure_boxes.iter().any(|b| b.id == id)
                || page.regions.iter().any(|r| r.id == id)
        }
    };
    let functions = page.symbols.iter().filter(|s| sel.contains(&s.id)).filter_map(|s| Some((rank(s)?, s.id)));
    picked.filter(|id| sel.contains(id) && logical(*id)).or_else(|| functions.min_by_key(|(rank, _)| *rank).map(|(_, id)| id))
}

#[cfg(test)]
mod tests;
