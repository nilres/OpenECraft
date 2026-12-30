//! Another structure identifier for some pages (roadmap F03.4): the pages below a node of the page tree
//! get it with the functions on them, the rest of the project keeps the old one.
//!
//! A device whose functions all lie on these pages is renamed with all its data. One with functions on other
//! pages is separated: the functions on these pages move to the device of the new tag, the others stay. A further
//! placement of a function, such as a piece of a terminal, follows its function wherever it is drawn.

use crate::model::released::Refusal;
use crate::model::structure_levels::{page_aspect, page_aspect_mut};
use crate::model::{Page, Project, SymbolInst};
use crate::ops;
use crate::placement_ops;
use crate::structure::{self, Aspect, PageAspectKind};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// The identifier `old` of `aspect` becomes `new` on the pages `pages`.
#[derive(Clone, Debug, PartialEq)]
pub struct PageRename {
    pub pages: BTreeSet<u64>,
    pub aspect: Aspect,
    pub old: String,
    pub new: String,
    /// Devices and cables with a place on other pages too go along as a whole.
    pub whole: bool,
}

/// What a [`PageRename`] changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Ids of the pages that get the new identifier.
    pub pages: BTreeSet<u64>,
    /// Devices renamed as a whole, old and new tag.
    pub devices: Vec<(String, String)>,
    /// Cables renamed: id, old and new tag.
    pub cables: Vec<(u64, String, String)>,
    /// Functions that leave their device: symbol id and new tag.
    pub functions: Vec<(u64, String)>,
    /// The devices these functions leave, old and new tag.
    pub separated: Vec<(String, String)>,
    /// New tags that a device has already: they join it.
    pub joins: Vec<String>,
    /// Cables that also lie on other pages and keep their tag.
    pub kept: Vec<String>,
}

impl Plan {
    /// The number of pages, devices and cables that change.
    pub fn count(&self) -> usize {
        self.pages.len() + self.devices.len() + self.cables.len() + self.separated.len()
    }
}

/// The functions of a device on the pages: symbol id and new tag.
type Functions = Vec<(u64, String)>;

/// What `rename` changes. Refused, with nothing changed, when the new identifier is not valid, two pages would get
/// one full name, a cable of the new tag exists or a released page would change.
pub fn plan(prj: &Project, rename: &PageRename) -> Result<Plan, String> {
    let PageRename { aspect, old, .. } = rename;
    let aspect = *aspect;
    let new = structure::check_identifier_in(&prj.structures.notation, aspect, &rename.new)?;
    if old.is_empty() || new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    if *old == new {
        return Ok(Plan::default());
    }
    let chosen = |pg: &Page| rename.pages.contains(&pg.id) && page_aspect(pg, aspect) == old;
    let renamed = |pg: &Page| {
        chosen(pg).then(|| {
            let mut page = pg.clone();
            page_aspect_mut(&mut page, aspect).clone_from(&new);
            page
        })
    };
    let mut out = Plan { pages: prj.pages.iter().filter(|pg| chosen(pg)).map(|pg| pg.id).collect(), ..Default::default() };
    plan_devices(prj, rename, &renamed, &mut out);
    plan_cables(prj, rename, &new, &mut out)?;
    let moved = |tag: &str| out.devices.iter().any(|(from, _)| from == tag) || out.cables.iter().any(|(_, from, _)| from == tag);
    let functions: BTreeSet<u64> = out.functions.iter().map(|(id, _)| *id).collect();
    let changes = |pg: &Page| tags_on(prj, pg).any(&moved) || pg.symbols.iter().any(|s| functions.contains(&s.function));
    let released = Refusal::of(prj, prj.pages.iter().filter(|pg| out.pages.contains(&pg.id) || changes(pg)).map(|pg| pg.id));
    if !released.is_empty() {
        return Err(released.refuse());
    }
    structure::refuse_pages_alike(prj, &renamed)?;
    Ok(out)
}

/// Whether `s` is a further placement of a function that has the tag for both.
fn follows(prj: &Project, s: &SymbolInst) -> bool {
    s.is_placement() && prj.function_place(s).is_some()
}

/// The devices of the symbols on the pages `renamed` gives.
fn plan_devices(prj: &Project, rename: &PageRename, renamed: &dyn Fn(&Page) -> Option<Page>, out: &mut Plan) {
    let kinds = prj.device_kinds();
    let mut devices: BTreeMap<&str, Functions> = BTreeMap::new();
    // Tags with a function that keeps them: on another page, or in a structure box with this identifier.
    let mut staying: BTreeSet<&str> = BTreeSet::new();
    for pg in prj.pages.iter() {
        let page = renamed(pg);
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty() && !s.is_cable_symbol() && !follows(prj, s)) {
            let new = page.as_ref().filter(|_| structure::Dt::parse(&s.tag).get(rename.aspect) == rename.old).map(|page| {
                let tag = structure::complete_at(page, s.pos, &structure::relative_at(pg, s.pos, &s.tag));
                prj.structures.identity(kinds.get(&s.tag), &tag)
            });
            match new.filter(|new| *new != *s.tag) {
                Some(new) => devices.entry(s.tag.as_str()).or_default().push((s.id, new)),
                None => {
                    staying.insert(s.tag.as_str());
                }
            }
        }
    }
    let existing = structure::device_tags(prj);
    let mut joins = BTreeSet::new();
    let mut given = BTreeSet::new();
    for (tag, functions) in devices {
        let targets: BTreeSet<&String> = functions.iter().map(|(_, new)| new).collect();
        for new in &targets {
            if existing.contains(*new) || !given.insert((*new).clone()) {
                joins.insert((*new).clone());
            }
        }
        match targets.first().filter(|_| targets.len() == 1 && (rename.whole || !staying.contains(tag))) {
            Some(new) => out.devices.push((tag.to_string(), (*new).clone())),
            None => {
                out.separated.extend(targets.iter().map(|new| (tag.to_string(), (*new).clone())));
                out.functions.extend(functions);
            }
        }
    }
    out.joins = joins.into_iter().collect();
}

/// The cables drawn on the pages of `out`: a cable is one object, so it goes along or stays.
fn plan_cables(prj: &Project, rename: &PageRename, new: &str, out: &mut Plan) -> Result<(), String> {
    let mut places: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    for pg in prj.pages.iter() {
        let here = out.pages.contains(&pg.id);
        for tag in cables_on(prj, pg) {
            let place = places.entry(tag).or_default();
            place.0 |= here;
            place.1 |= !here;
        }
    }
    let existing = structure::device_tags(prj);
    for cable in &prj.cables {
        let mut dt = structure::Dt::parse(&cable.tag);
        let Some((true, elsewhere)) = places.get(cable.tag.as_str()).copied() else { continue };
        if dt.get(rename.aspect) != rename.old {
            continue;
        }
        if elsewhere && !rename.whole {
            out.kept.push(cable.tag.to_string());
            continue;
        }
        *dt.get_mut(rename.aspect) = new.to_string();
        let tag = dt.tag();
        if existing.contains(&tag) {
            return Err(coded(ErrorKind::NameConflict, tr_fmt!("{} exists already", tag)));
        }
        out.cables.push((cable.id, cable.tag.to_string(), tag));
    }
    Ok(())
}

/// The tags of the cables drawn on a page.
fn cables_on<'a>(prj: &'a Project, pg: &'a Page) -> impl Iterator<Item = &'a str> {
    let wires = pg.wires.iter().map(|w| w.cable.as_str()).chain(pg.conn_defs.iter().map(|c| c.cable.as_str()));
    wires.chain(pg.cable_defs.iter().map(|c| c.cable.as_str())).chain(pg.symbols.iter().map(|s| prj.function_of(s).values.cable())).filter(|tag| !tag.is_empty())
}

/// The tags of the devices and cables on a page.
fn tags_on<'a>(prj: &'a Project, pg: &'a Page) -> impl Iterator<Item = &'a str> {
    pg.symbols.iter().map(|s| s.tag.as_str()).chain(cables_on(prj, pg))
}

/// Makes the changes of [`plan`]. New tags that a device has already are refused unless `merge` lets both become one.
/// After an error some changes may be made: run it on a copy or inside a step, which is dropped then.
pub fn apply(prj: &mut Project, rename: &PageRename, merge: bool) -> Result<Plan, String> {
    const SHOWN: usize = 10;
    let plan = plan(prj, rename)?;
    if plan.pages.is_empty() {
        return Ok(plan);
    }
    let new = structure::clean_aspect(&rename.new);
    if !plan.joins.is_empty() && !merge {
        let mut tags: Vec<&str> = plan.joins.iter().take(SHOWN).map(String::as_str).collect();
        if plan.joins.len() > SHOWN {
            tags.push("…");
        }
        return Err(coded(ErrorKind::NameConflict, tr_fmt!("Devices with these tags exist already: {}", tags.join(", "))));
    }
    for pg in prj.pages.iter_mut().filter(|pg| plan.pages.contains(&pg.id)) {
        page_aspect_mut(pg, rename.aspect).clone_from(&new);
    }
    for (from, to) in &plan.devices {
        if !placement_ops::meets_device(prj, from, to) {
            ops::rename_device(prj, from, to);
        } else if let Some(problem) = placement_ops::merge_problem(prj, from, to) {
            return Err(problem);
        } else {
            placement_ops::merge_device(prj, from, to);
        }
    }
    for (id, to) in &plan.functions {
        placement_ops::retag(prj, *id, to)?;
    }
    for (id, _, to) in &plan.cables {
        ops::rename_project_cable(prj, *id, to)?;
    }
    follow_report_blocks(prj, rename, &plan.pages, &new);
    define(prj, rename.aspect, &rename.old, &new);
    prj.sync_structure_ids();
    Ok(plan)
}

/// A report whose pages all got the new identifier makes its next pages with it.
fn follow_report_blocks(prj: &mut Project, rename: &PageRename, pages: &BTreeSet<u64>, new: &str) {
    let Project { report_blocks, pages: all, .. } = prj;
    for b in report_blocks.iter_mut() {
        let mut own = all.iter().filter(|pg| pg.report.as_ref().is_some_and(|r| r.is_of(b))).peekable();
        if own.peek().is_none() || !own.all(|pg| pages.contains(&pg.id)) {
            continue;
        }
        let id = match rename.aspect {
            Aspect::Function => &mut b.function,
            Aspect::Location => &mut b.location,
            _ => continue,
        };
        if *id == rename.old {
            *id = new.to_string();
        }
    }
}

/// Defines `new` where the project defines `old`; it takes the description of an identifier nothing has any more.
fn define(prj: &mut Project, aspect: Aspect, old: &str, new: &str) {
    if prj.structures.entry(aspect, new).is_some() {
        return;
    }
    let Some(description) = prj.structures.entry(aspect, old).map(|e| e.description.clone()) else { return };
    let used = structure::overview(prj).iter().any(|u| u.aspect == aspect && u.id == old && u.pages + u.devices > 0);
    prj.structures.define(aspect, new, if used { "" } else { &description });
}

/// The code `old` of the page aspect `kind` becomes `new` on the pages `pages`: devices have no such aspect. Returns the
/// number of pages changed; refused like [`plan`].
pub fn rename_code(prj: &mut Project, pages: &BTreeSet<u64>, kind: &'static PageAspectKind, old: &str, new: &str) -> Result<usize, String> {
    let new = structure::check_code(kind, new)?;
    if old.is_empty() || new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    if old == new {
        return Ok(0);
    }
    let chosen: BTreeSet<u64> = prj.pages.iter().filter(|pg| pages.contains(&pg.id) && kind.of(pg) == old).map(|pg| pg.id).collect();
    let released = Refusal::of(prj, chosen.iter().copied());
    if !released.is_empty() {
        return Err(released.refuse());
    }
    let give = |pg: &mut Page| {
        pg.designation.insert(kind.key.to_string(), new.clone());
    };
    structure::refuse_pages_alike(prj, &|pg| {
        chosen.contains(&pg.id).then(|| {
            let mut page = pg.clone();
            give(&mut page);
            page
        })
    })?;
    prj.pages.iter_mut().filter(|pg| chosen.contains(&pg.id)).for_each(give);
    Ok(chosen.len())
}

#[cfg(test)]
mod tests;
