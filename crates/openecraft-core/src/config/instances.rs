//! The pages of a configuration (roadmap 2.24): a macro with components and its values
//! ([`crate::macro_class::instances`]). Each component whose macro is a page gives one, which names the
//! configuration and the path of the component. Generating inserts the pages that are missing and lists those
//! that no longer fit; pages that are there are not touched.

use super::leave_a_page;
use crate::macro_boxes::{self, MacroBox, MadeBy};
use crate::macro_class::components::{Node, State};
use crate::macro_class::{instances, MacroClassExt, Placed, VARIANT};
use crate::macros::{self, Macro};
use crate::model::config::{ConfigInstance, Pin};
use crate::model::structure::{Aspect, Dt};
use crate::model::{released::Refusal, Page, Project};
use crate::{ops, sections};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// A page with the path of its component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub path: String,
    pub id: u64,
    pub page: String,
}

/// Result of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub inserted: Vec<Made>,
    /// Pages left as they are that are not what their component gives now, or whose component is gone or switched off.
    pub outdated: Vec<Made>,
    /// Components that fail, by path with the reason; their pages stay as they are.
    pub errors: Vec<(String, String)>,
}

/// What becomes of the generated pages of a configuration that is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pages {
    /// They stay as pages drawn by hand.
    Keep,
    Delete,
}

/// Inserts the pages of the configuration `id` that are missing, in the order of its components: each after the page
/// before it, in the section of the configuration if it has one. A page a project option switches off is not missing. A
/// component that fails is listed, the others are generated; refused when the tree fails as a whole.
pub fn generate(prj: &mut Project, id: u64) -> Result<Run, String> {
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let tree = instances::tree(prj, &i)?;
    let mut run = Run { errors: tree.iter().filter_map(|n| if let State::Failed(e) = &n.state { Some((n.path.clone(), e.clone())) } else { None }).collect(), ..Default::default() };
    run.outdated = outdated(prj, &i, &tree);
    let section = sections::get(prj, i.section).map_or(0, |s| s.id);
    let there: BTreeSet<String> = prj.whole_pages().filter_map(|p| p.component_of(id)).map(str::to_string).collect();
    for (n, node) in tree.iter().enumerate().filter(|(_, node)| gives_page(node) && !there.contains(&node.path)) {
        match drawing(prj, node).and_then(|m| {
            let placed = m.placed(prj, &node.given)?;
            Ok((structure(prj, node, &placed)?, placed, m))
        }) {
            Ok((structure, placed, m)) => {
                macros::import_properties(prj, &m, false);
                let at = place(prj, id, section, tree[..n].iter().rev(), tree[n + 1..].iter());
                run.inserted.push(insert(prj, at, &placed, &structure, record(node, &m, id), &m));
            }
            Err(e) => run.errors.push((node.path.clone(), e)),
        }
    }
    Ok(run)
}

/// Whether the component has a page the configuration generates.
fn gives_page(n: &Node) -> bool {
    n.page && n.state == State::On && n.pin != Some(Pin::Detached)
}

/// The macro of `node` in the variant its values choose; one with parameters chooses it itself.
fn drawing(prj: &Project, node: &Node) -> Result<Macro, String> {
    let m = macros::of_project(prj, &node.macro_name).ok_or_else(|| tr_fmt!("No macro named {}", node.macro_name))?;
    if m.is_class() {
        return Ok(m.clone());
    }
    let variant = node.completed.values.get(VARIANT).map_or("", String::as_str);
    m.drawn(variant).ok_or_else(|| tr_fmt!("Macro {} has no variant {}", m.name, variant))
}

/// The structure of the page of `node`: that of its drawing with the identifiers of the component.
fn structure(prj: &Project, node: &Node, placed: &Placed) -> Result<Dt, String> {
    let mut dt = placed.clip.structure();
    for aspect in Aspect::ALL {
        if let Some(text) = node.structure.get(aspect.key()) {
            *dt.get_mut(aspect) = crate::structure::check_identifier_in(&prj.structures.notation, aspect, text)?;
        }
    }
    Ok(dt)
}

/// The box of the page of `node`, without id, items and children.
fn record(node: &Node, m: &Macro, instance: u64) -> MacroBox {
    MacroBox { structure: node.structure.clone(), ..macro_boxes::of_page(m, &node.given, MadeBy { instance, path: node.path.clone() }) }
}

/// The pages of the configuration `i` that are not what `tree` gives. A page of a component that fails, or is below
/// one, is not among them, nor is one whose component is detached.
fn outdated(prj: &Project, i: &ConfigInstance, tree: &[Node]) -> Vec<Made> {
    let id = i.id;
    let fails = |path: &str| {
        tree.iter().filter(|n| matches!(n.state, State::Failed(_))).any(|n| match path.strip_prefix(n.path.as_str()) {
            // Without a number the node stands for all of its components.
            Some(rest) => n.path.is_empty() || rest.is_empty() || rest.starts_with(['/', '[']),
            None => false,
        })
    };
    let fits = |p: &Page, path: &str| match tree.iter().find(|n| n.path == path) {
        Some(n) if n.page && n.state == State::On => {
            drawing(prj, n).is_ok_and(|m| {
                let now = record(n, &m, id);
                p.generated_box().is_some_and(|b| *b == MacroBox { id: b.id, items: b.items.clone(), children: b.children.clone(), ..now })
            })
        }
        _ => false,
    };
    let mut seen = BTreeSet::new();
    prj.whole_pages()
        .filter_map(|p| Some((p, p.component_of(id)?)))
        // Two branches that each generated it give a page twice when they are merged.
        .filter(|(p, path)| i.pins.get(*path) != Some(&Pin::Detached) && !fails(path) && (!seen.insert(*path) || !fits(p, path)))
        .map(|(p, path)| Made { path: path.into(), id: p.id, page: p.name.clone() })
        .collect()
}

/// Where the page of a component comes, with its section: after the page of the nearest component of `before`, else
/// before that of `after`. With a `section` only pages in it count, and without one of them it comes at its end.
fn place<'n>(prj: &Project, id: u64, section: u64, mut before: impl Iterator<Item = &'n Node>, mut after: impl Iterator<Item = &'n Node>) -> (usize, u64) {
    let of = |n: &Node| prj.pages.iter().position(|p| p.component_of(id) == Some(n.path.as_str())).filter(|i| section == 0 || sections::of_page(prj, *i) == section);
    let beside = before.find_map(of).map(|i| (i + 1, i)).or_else(|| after.find_map(of).map(|i| (i, i)));
    if let Some((at, i)) = beside {
        return (at, sections::of_page(prj, i));
    }
    let order: Vec<u64> = std::iter::once(0).chain(sections::tree(prj).into_iter().map(|(s, _)| s)).collect();
    let rank = |s: u64| order.iter().position(|x| *x == s);
    let last = (0..prj.pages.len()).rev().find(|i| rank(sections::of_page(prj, *i)) <= rank(section));
    (last.map_or(0, |i| i + 1), section)
}

/// Inserts the page of a component at `at` in `section`: `placed`, the drawing of `m`, with the box `record`.
fn insert(prj: &mut Project, (at, section): (usize, u64), placed: &Placed, structure: &Dt, record: MacroBox, m: &Macro) -> Made {
    let mut page = Page::new(prj.new_id(), "", "", macros::page_kind(m));
    page.section = section;
    structure.apply_to(&mut page);
    prj.pages.insert(at, page);
    prj.pages[at].name = sections::next_name_like(prj, at);
    prj.page_number_given(at);
    macros::fill_page(prj, at, &placed.clip, structure, &placed.page_description);
    let id = prj.new_id();
    let page = &mut prj.pages[at];
    let items = ops::all_ids(page);
    let children = macro_boxes::children_of_page(page, m, &items, placed);
    let record = MacroBox { id, items, children, ..record };
    page.generated = true;
    page.made_by.clone_from(&record.made_by);
    page.macro_boxes.push(record);
    Made { path: page.made_by.clone().unwrap_or_default().path, id: page.id, page: page.name.clone() }
}

/// Deletes the configuration `id` and gives the names of its generated pages, which `pages` keeps or deletes; those of
/// detached components are the user's and always stay. Refused without `pages` when there are generated pages, when one
/// of them is released, and for deleting one a project option switches off.
pub fn delete(prj: &mut Project, id: u64, pages: Option<Pages>) -> Result<Vec<String>, String> {
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let of = |p: &Page| p.component_of(id).is_some();
    let deleted = |p: &Page| p.component_of(id).is_some_and(|path| i.pins.get(path) != Some(&Pin::Detached));
    let names: Vec<String> = prj.whole_pages().filter(|p| if pages == Some(Pages::Delete) { deleted(p) } else { of(p) }).map(|p| p.name.clone()).collect();
    let locked = Refusal::of(prj, prj.pages.iter().filter(|p| of(p)).map(|p| p.id));
    match pages {
        None if names.is_empty() => {}
        None => {
            return Err(tr_fmt!("The configuration {} has generated pages ({}): choose whether to keep or delete them", i.name, names.join(", ")));
        }
        Some(_) if !locked.is_empty() => return Err(locked.refuse()),
        Some(Pages::Keep) => prj.whole_pages_mut().filter(|p| of(p)).for_each(Page::drop_provenance),
        Some(Pages::Delete) => {
            if let Some(p) = prj.whole_pages().skip(prj.pages.len()).find(|p| deleted(p)) {
                return Err(tr_fmt!("A project option switches page {} off: switch it on, or keep the pages", p.name));
            }
            for p in prj.pages.iter().filter(|p| deleted(p)) {
                prj.integration.page_links.remove(&p.id);
            }
            prj.pages.retain(|p| !deleted(p));
            prj.whole_pages_mut().filter(|p| of(p)).for_each(Page::drop_provenance);
            leave_a_page(prj);
        }
    }
    prj.configuration.instances.retain(|i| i.id != id);
    Ok(names)
}

#[cfg(test)]
mod tests;
