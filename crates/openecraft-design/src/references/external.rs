//! Cross references of a subproject to its main project (roadmap F07.5): the pages they lead to stay there, so what the
//! main project showed is taken along as texts when the subproject is taken out ([`collect`]) and shown with the
//! references within the subproject. They end with the subproject: its pages refer to the others again once inserted.

use super::{in_contact_image, point_symbol, Reference};
use crate::index::{Index, Loc};
use crate::model::subproject::{ExternalContact, ExternalReference, ExternalReferences};
use crate::model::{Project, ReferenceFormat, SymbolInst};
use crate::symbols::{Func, SymbolDef};
use std::collections::{BTreeMap, BTreeSet};

/// What the references of a function are found by: the name of an interruption point, else the device tag.
fn name(prj: &Project, symbol: &SymbolInst) -> String {
    if prj.symbol(&symbol.sym).is_some_and(|d| symbol.func(&d).is_interruption()) { symbol.interruption_key().to_string() } else { symbol.tag.to_string() }
}

/// The references of the functions and interruption points on the pages `pages` of `prj` to its other pages, and those
/// `prj`, a subproject itself, has to its main project.
pub fn collect(prj: &Project, pages: &BTreeSet<u64>) -> BTreeMap<u64, ExternalReferences> {
    let mut marked = prj.clone();
    marked.xref.prefix = ExternalReference::PREFIX.into();
    marked.xref.format.prefixes.clear();
    marked.subprojects.parent = None;
    let idx = Index::build(&marked);
    let mut found = BTreeMap::new();
    for (page_i, page) in marked.pages.iter().enumerate().filter(|(_, p)| pages.contains(&p.id)) {
        for symbol in &page.symbols {
            let Some(def) = marked.symbol(&symbol.sym) else { continue };
            let mut refs = ExternalReferences { name: name(prj, symbol), outside: true, texts: Vec::new() };
            for r in super::of_symbol(&marked, &idx, page_i, &def, symbol) {
                let Some(target) = r.page.and_then(|p| marked.pages.get(p)) else { continue };
                if pages.contains(&target.id) {
                    refs.outside = false;
                } else {
                    refs.texts.push(ExternalReference { contact: contact(&marked, symbol, &def, &r), class: ReferenceFormat::class_of(target.kind).into(), text: r.text });
                }
            }
            refs.texts.extend(of(prj, symbol).into_iter().flat_map(|e| e.texts.iter().cloned()));
            if !refs.texts.is_empty() {
                found.insert(symbol.id, refs);
            }
        }
    }
    found
}

/// The auxiliary function a reference of the main function `symbol` leads to, if a contact image shows it.
fn contact(prj: &Project, symbol: &SymbolInst, def: &SymbolDef, r: &Reference) -> Option<ExternalContact> {
    let target = point_symbol(prj, &Loc { page: r.page?, sym_id: r.sym_id, pos: symbol.pos }).filter(|_| matches!(symbol.func(def), Func::Main { .. }))?;
    let of = prj.symbol(&target.sym)?;
    let auxiliary = matches!(target.func(&of), Func::Aux(_) | Func::Auxiliary) && in_contact_image(prj, symbol, &of, target);
    auxiliary.then(|| ExternalContact { symbol: target.sym.clone(), pins: target.pins.iter().map(|p| p.to_string()).collect() })
}

/// The references of `symbol` to the main project; none once it has another name.
pub fn of<'a>(prj: &'a Project, symbol: &SymbolInst) -> Option<&'a ExternalReferences> {
    let refs = prj.subprojects.parent.as_ref()?.references.get(&symbol.id)?;
    (refs.name == name(prj, symbol)).then_some(refs)
}

/// Whether the project is a subproject with references to its main project.
pub(crate) fn any(prj: &Project) -> bool {
    prj.subprojects.parent.as_ref().is_some_and(|p| !p.references.is_empty())
}

/// [`of`] the symbol at a place.
pub fn at<'a>(prj: &'a Project, loc: &Loc) -> Option<&'a ExternalReferences> {
    any(prj).then_some(())?;
    of(prj, point_symbol(prj, loc)?)
}

fn reference(prj: &Project, r: &ExternalReference) -> Reference {
    Reference { text: r.text.replacen(ExternalReference::PREFIX, prj.xref.external_prefix(&r.class), 1), page: None, sym_id: 0 }
}

/// The references of `symbol` to the main project as they are shown: they lead to no page.
pub fn shown(prj: &Project, symbol: &SymbolInst) -> Vec<Reference> {
    of(prj, symbol).into_iter().flat_map(|e| &e.texts).map(|r| reference(prj, r)).collect()
}

/// The auxiliary functions in the main project for the contact image of `main`, each with its reference.
pub fn contacts<'a>(prj: &'a Project, main: &SymbolInst) -> Vec<(&'a ExternalContact, String)> {
    of(prj, main).into_iter().flat_map(|e| &e.texts).filter_map(|r| Some((r.contact.as_ref()?, reference(prj, r).text))).collect()
}

/// Adds the references of `symbol` to the main project to those within the subproject, in place of the question mark
/// for a counterpart that is not there; without `contacts` leaves out those its contact image shows.
pub(super) fn add(prj: &Project, symbol: &SymbolInst, contacts: bool, refs: &mut Vec<Reference>) {
    let Some(outside) = of(prj, symbol) else { return };
    let all = shown(prj, symbol);
    refs.retain(|r| match r.text.strip_suffix('?') {
        Some(device) if r.page.is_none() => !all.iter().any(|o| o.text.starts_with(device)),
        _ => true,
    });
    refs.extend(outside.texts.iter().filter(|r| contacts || r.contact.is_none()).map(|r| reference(prj, r)));
}

/// The reference of a plug pin after one that names the plug: the place alone.
pub(super) fn without_tag(r: Reference) -> Reference {
    let text = r.text.split_once(' ').map(|(_, place)| place.to_string()).unwrap_or(r.text);
    Reference { text, ..r }
}

/// Of the interruption points `all` of the name `name`, in their order, those the point `me` can refer to, with itself: a
/// point whose counterparts are all in the main project does not take part in the star, the pairs and the chain of
/// the others, and two such points do not belong together.
pub(crate) fn retain_joined(prj: &Project, name: &str, me: u64, all: &mut Vec<Loc>) {
    let Some(references) = prj.subprojects.parent.as_ref().map(|p| &p.references).filter(|_| any(prj)) else { return };
    let outside = |id: u64| references.get(&id).is_some_and(|r| r.outside && r.name == name);
    let mine = outside(me);
    let any = prj.xref.interruptions == crate::model::InterruptionMode::All;
    all.retain(|l| l.sym_id == me || !outside(l.sym_id) && !mine || any && outside(l.sym_id) != mine);
}

#[cfg(test)]
mod tests;
