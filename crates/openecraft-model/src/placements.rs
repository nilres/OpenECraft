//! Further placements of a function (roadmap 2.19 PR 2, `docs/roadmap/plans/2-19-placements.md`):
//! a placed symbol with [`SymbolInst::function`] set shows a function drawn elsewhere.
//!
//! It keeps what belongs to its place (position, turn, placed texts, its connection point
//! designations), its tag and the values of [`PLACEMENT_KEYS`]; the rest of the function data
//! (text, definition, values) is read at the function, through [`Project::function_of`].
//! On its page it counts as [`Func::Overview`] whatever its symbol says, so it is neither
//! analysed nor a main function ([`SymbolInst::func`]).

use crate::engine::{Object, Op, PropRef, TypedOp};
use crate::model::released::Refusal;
use crate::model::{Page, Project, SymbolInst};
use crate::symbols::{Category, Func, SymbolDef};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// The property values a further placement has of its own.
pub const PLACEMENT_KEYS: [&str; 1] = ["function.xref_display"];

impl SymbolInst {
    /// Whether the symbol is a further placement of a function drawn elsewhere.
    pub fn is_placement(&self) -> bool {
        self.function != 0
    }

    /// What the symbol is in the evaluation: the function of its definition, or an overview
    /// for a further placement.
    pub fn func(&self, def: &SymbolDef) -> Func {
        if self.is_placement() {
            Func::Overview
        } else {
            def.func
        }
    }
}

/// Where the functions were last found: page and symbol index by hidden id. Every hit is checked
/// against the project, so an edit needs no invalidation; clones of a project share it.
#[derive(Clone, Default)]
pub struct FunctionPlaces(Arc<Mutex<HashMap<u64, (usize, usize)>>>);

impl PartialEq for FunctionPlaces {
    /// Caches never make projects differ.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for FunctionPlaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FunctionPlaces")
    }
}

impl Project {
    /// The symbol that is the function of `s`: `s` itself, or the function a further placement
    /// shows. A link that leads nowhere (see [`Self::function_place`]) gives `s`.
    pub fn function_of<'a>(&'a self, s: &'a SymbolInst) -> &'a SymbolInst {
        self.function_place(s).map_or(s, |(_, f)| f)
    }

    /// The function of a further placement and its page. None for a function itself and for a
    /// link that does not hold: no such symbol on the pages, a symbol that is a further placement
    /// itself, or one of another device (a page copied by a version without placements can
    /// bring a number that names something else here).
    pub fn function_place<'a>(&'a self, s: &'a SymbolInst) -> Option<(usize, &'a SymbolInst)> {
        if !s.is_placement() {
            return None;
        }
        let (page, f) = self.placed_symbol(s.function)?;
        (!f.is_placement() && f.tag == s.tag).then_some((page, f))
    }

    /// The hidden id an edit of the function data of symbol `id` goes to: its function.
    pub fn function_id(&self, id: u64) -> Result<u64, String> {
        let Some((_, s)) = self.placed_symbol(id) else { return Ok(id) };
        if !s.is_placement() {
            return Ok(id);
        }
        self.function_place(s).map(|(_, f)| f.id).ok_or_else(|| tr_fmt!("The function shown by {} is not in the project", s.tag))
    }

    /// [`Self::function_id`] for an edit made at the symbol `id`: refused where the function is
    /// drawn on a released page (the page of `id` itself is the caller's to check).
    pub fn editable_function(&self, id: u64) -> Result<u64, String> {
        let function = self.function_id(id)?;
        if let Some((page, _)) = self.placed_symbol(function).filter(|_| function != id) {
            let refusal = Refusal::of(self, [self.pages[page].id]);
            if !refusal.is_empty() {
                return Err(refusal.refuse());
            }
        }
        Ok(function)
    }

    /// The symbol with hidden id `id` on the pages, and its page.
    fn placed_symbol(&self, id: u64) -> Option<(usize, &SymbolInst)> {
        let at = |(page, i): (usize, usize)| self.pages.get(page).and_then(|p| p.symbols.get(i)).filter(|s| s.id == id).map(|s| (page, s));
        let mut places = self.function_places.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = places.get(&id).copied().and_then(at) {
            return Some(found);
        }
        let place = self.pages.iter().enumerate().find_map(|(page, p)| p.symbols.iter().position(|s| s.id == id).map(|i| (page, i)));
        match place {
            Some(place) => {
                places.insert(id, place);
                at(place)
            }
            None => {
                places.remove(&id);
                None
            }
        }
    }
}

// ------------------------------------------------------- the function data

/// The value keys a placement keeps apart from its function's.
fn is_own(key: &str) -> bool {
    PLACEMENT_KEYS.contains(&key)
}

/// Whether the symbol holds function data itself, which a further placement never does.
fn holds_data(s: &SymbolInst) -> bool {
    !s.label.is_empty() || !s.function_text.is_empty() || !s.function_def.is_empty() || !s.plc_bindings.is_empty() || s.level.is_some() || s.values.keys().any(|k| !is_own(k))
}

/// Gives `to` the function data of `from`; the values of the placement `to` stay.
fn take_data(to: &mut SymbolInst, from: &SymbolInst) {
    to.label = from.label.clone();
    to.function_text = from.function_text.clone();
    to.function_def = from.function_def.clone();
    to.plc_bindings = from.plc_bindings.clone();
    to.level = from.level;
    to.values.retain(|k, _| is_own(k));
    to.values.extend(from.values.iter().filter(|(k, _)| !is_own(k)).map(|(k, v)| (k.clone(), v.clone())));
}

/// Copies the property rows of `from` in `source` to the object `to`.
fn take_rows(prj: &mut Project, to: u64, source: &Project, from: u64) {
    for (prop, index, value) in source.property_rows.of_object(from) {
        prj.property_rows.set(to, prop, index, Some(value.clone()));
    }
}

fn symbol_mut(prj: &mut Project, id: u64) -> Option<&mut SymbolInst> {
    prj.pages.iter_mut().flat_map(|p| &mut p.symbols).find(|s| s.id == id)
}

/// Makes the symbol `placement` a further placement of `function`, or with 0 a function of its
/// own that keeps what it showed. A text the symbol has goes to a function without one.
pub fn link(prj: &mut Project, placement: u64, function: u64) -> Result<(), String> {
    let missing = |id: u64| tr_fmt!("No symbol with id {}", id);
    let (page, s) = prj.placed_symbol(placement).ok_or_else(|| missing(placement))?;
    let released = |pages: &[usize]| Some(Refusal::of(prj, pages.iter().map(|i| prj.pages[*i].id))).filter(|r| !r.is_empty()).map(|r| r.refuse());
    if function == 0 {
        if let Some(refusal) = released(&[page]) {
            return Err(refusal);
        }
        let Some(from) = prj.function_place(s).map(|(_, f)| f.clone()) else {
            if let Some(s) = symbol_mut(prj, placement) {
                s.function = 0;
            }
            return Ok(());
        };
        let source = prj.clone();
        take_rows(prj, placement, &source, from.id);
        if let Some(s) = symbol_mut(prj, placement) {
            take_data(s, &from);
            s.function = 0;
        }
        return Ok(());
    }
    let (target_page, f) = prj.placed_symbol(function).ok_or_else(|| missing(function))?;
    let kind = |s: &SymbolInst| prj.symbol(&s.sym).map(|d| (d.func, d.category));
    let single = |s: &SymbolInst| kind(s).is_some_and(|(_, c)| c == Category::SingleLine);
    if !single(s) && !kind(s).is_some_and(|(func, _)| func == Func::Overview) {
        return Err(tr_fmt!("{}: only a single-line or overview symbol can be a further placement", s.tag));
    }
    let is_function = !f.is_placement() && !f.tag.is_empty() && !f.is_cable_symbol() && kind(f).is_some_and(|(func, _)| func.has_tag() && func != Func::Overview);
    if !is_function || f.tag != s.tag {
        return Err(tr_fmt!("{}: symbol {} is no function of this device", s.tag, function));
    }
    if prj.pages.iter().flat_map(|p| &p.symbols).any(|o| o.function == placement) {
        return Err(tr_fmt!("{}: the symbol is the function of further placements", s.tag));
    }
    if single(s) && prj.pages.iter().flat_map(|p| &p.symbols).any(|o| o.function == function && o.id != placement && single(o)) {
        return Err(tr_fmt!("{}: the function has a single-line placement already", s.tag));
    }
    if !s.function_text.is_empty() && !f.function_text.is_empty() && s.function_text != f.function_text {
        return Err(tr_fmt!("{}: the function texts of the two symbols differ", s.tag));
    }
    if let Some(refusal) = released(&[page, target_page]) {
        return Err(refusal);
    }
    let text = s.function_text.clone();
    if let Some(f) = symbol_mut(prj, function).filter(|f| f.function_text.is_empty()) {
        f.function_text = text;
    }
    if let Some(s) = symbol_mut(prj, placement) {
        take_data(s, &SymbolInst::default());
        s.function = function;
    }
    Ok(())
}

// --------------------------------------------- placements follow their function

/// Whether the ops can change what placements depend on: anything of a symbol or a page but
/// moving, turning and mirroring symbols.
pub fn touched(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Typed(TypedOp::SetProp { prop, .. }) => !matches!(prop, PropRef::SymbolPos | PropRef::SymbolRot | PropRef::SymbolMirror),
        Op::Typed(TypedOp::Create { object, .. } | TypedOp::Delete { object, .. } | TypedOp::Update { after: object, .. }) => matches!(object, Object::Symbol(_) | Object::Page(_)),
        Op::Typed(TypedOp::SetField { after, .. }) => matches!(after.name(), "pages" | "model_options"),
        _ => false,
    })
}

/// What the placements have to change after an edit of their functions ([`changes`]).
#[derive(Debug, Default, PartialEq)]
pub struct Follow {
    /// Placements and the new device tag of their function.
    tags: Vec<(u64, String)>,
    /// Functions that are gone, each with the placement that takes its data over.
    heirs: BTreeMap<u64, u64>,
}

/// What the further placements have to follow between `before` and `prj`: the new device tag of
/// their function, and a function that was deleted, which lives on in its first placement in
/// page order. A function parked in an inactive option is not gone.
pub fn changes(prj: &Project, before: &Project) -> Follow {
    let mut out = Follow::default();
    let placed: Vec<&SymbolInst> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.is_placement()).collect();
    for s in placed {
        match prj.placed_symbol(s.function) {
            Some((_, f)) => {
                let retagged = || before.placed_symbol(f.id).is_some_and(|(_, old)| old.tag == s.tag);
                if f.tag != s.tag && !f.is_placement() && retagged() {
                    out.tags.push((s.id, f.tag.clone()));
                }
            }
            None if out.heirs.contains_key(&s.function) => {}
            None => {
                let was = before.placed_symbol(s.function).is_some_and(|(_, f)| !f.is_placement() && f.tag == s.tag);
                if was && !prj.model_options.ids().contains(&s.function) {
                    out.heirs.insert(s.function, s.id);
                }
            }
        }
    }
    out
}

impl Follow {
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.heirs.is_empty()
    }

    /// Makes the changes; the data of the functions that are gone comes from `before`.
    pub fn apply(&self, prj: &mut Project, before: &Project) {
        for (id, tag) in &self.tags {
            if let Some(s) = symbol_mut(prj, *id) {
                s.set_tag(tag.clone());
            }
        }
        for (&gone, &heir) in &self.heirs {
            let Some((_, from)) = before.placed_symbol(gone) else { continue };
            if let Some(s) = symbol_mut(prj, heir) {
                take_data(s, from);
            }
            for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.function == gone) {
                s.function = if s.id == heir { 0 } else { heir };
            }
            take_rows(prj, heir, before, gone);
            let keys: Vec<(String, String)> = before.foreign_keys.iter().filter(|k| k.object == gone).map(|k| (k.system.to_string(), k.foreign.to_string())).collect();
            for (system, foreign) in keys {
                prj.foreign_keys.put(&system, &foreign, Some(heir));
            }
        }
    }
}

/// Whether the placement has another device tag than the symbol its link names.
fn astray(prj: &Project, s: &SymbolInst) -> bool {
    prj.placed_symbol(s.function).is_some_and(|(_, f)| f.tag != s.tag)
}

/// Why the step from `before` to `after` is refused: it gives a further placement data of its
/// own, which nothing would show, or another device tag than its function's. What an older
/// version left that way does not stop other edits.
pub fn refused(before: &Project, after: &Project) -> Option<String> {
    after.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.is_placement()).find_map(|s| {
        let (data, tag) = (holds_data(s), astray(after, s));
        if !data && !tag {
            return None;
        }
        let old = before.placed_symbol(s.id).map(|(_, o)| o).filter(|o| o.function == s.function);
        if data && !old.is_some_and(holds_data) {
            return Some(tr_fmt!("{} is a further placement: its data is changed at its function", s.tag));
        }
        (tag && old.is_some_and(|o| !astray(before, o))).then(|| tr_fmt!("{} is a further placement: its device tag is changed at its function", s.tag))
    })
}

// ------------------------------------------------------------- copies

/// Points the placements of `page` to the new ids of their functions; a link without one stays.
pub fn remap(page: &mut Page, new: impl Fn(u64) -> Option<u64>) {
    for s in page.symbols.iter_mut().filter(|s| s.is_placement()) {
        s.function = new(s.function).unwrap_or(s.function);
    }
}

/// Makes the placements among the copied `symbols` whose function is not copied with them functions of
/// their own, with the data of the function in `from`; its property rows come as text in the values (`properties::row_texts`).
pub fn detach_lone(symbols: &mut [&mut SymbolInst], from: &Project, row_texts: fn(&Project, u64) -> Vec<(String, String)>) {
    let copied: BTreeSet<u64> = symbols.iter().map(|s| s.id).collect();
    for s in symbols.iter_mut().filter(|s| s.is_placement() && !copied.contains(&s.function)) {
        if let Some(f) = from.function_place(s).map(|(_, f)| f.clone()) {
            take_data(s, &f);
            for (key, text) in row_texts(from, f.id) {
                s.values.entry(key).or_insert(text);
            }
        }
        s.function = 0;
    }
}

// ---------------------------------------------------------- verification

/// What is wrong with a further placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No symbol has the id of its function.
    Missing,
    /// Its function is hidden in an inactive option, or on a page a subproject was extracted without.
    Away,
    /// The symbol it names is a placement itself.
    Chain,
    /// Its device tag is not its function's.
    Tag,
    /// It holds data of its own, which nothing shows.
    Data,
}

/// The placements something is wrong with, each with the place of its page and its id.
pub fn faults(prj: &Project) -> Vec<(usize, u64, Fault)> {
    let parked: BTreeSet<u64> = prj.model_options.ids().into_iter().collect();
    let mut out = Vec::new();
    for (page, s) in prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s))).filter(|(_, s)| s.is_placement()) {
        match prj.placed_symbol(s.function) {
            None if parked.contains(&s.function) || prj.subprojects.parent.is_some() => out.push((page, s.id, Fault::Away)),
            None => out.push((page, s.id, Fault::Missing)),
            Some((_, f)) if f.is_placement() => out.push((page, s.id, Fault::Chain)),
            Some(_) if astray(prj, s) => out.push((page, s.id, Fault::Tag)),
            Some(_) if holds_data(s) => out.push((page, s.id, Fault::Data)),
            Some(_) => {}
        }
    }
    out
}

/// Repairs the faults that need no decision: a missing function and a circle of links make the
/// placement a function of its own, a chain ends at the function it leads to, and data a placement
/// holds goes to its function where that has none. Gives the number of placements repaired and the
/// texts dropped because the function has others.
pub fn repair(prj: &mut Project) -> (usize, Vec<String>) {
    let links: BTreeMap<u64, u64> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| (s.id, s.function)).collect();
    let root = |mut id: u64| {
        for _ in 0..=links.len() {
            match links.get(&id) {
                Some(0) => return id,
                Some(next) => id = *next,
                None => return 0,
            }
        }
        0
    };
    let (mut repaired, mut dropped) = (0, Vec::new());
    for (_, id, fault) in faults(prj) {
        if !matches!(fault, Fault::Missing | Fault::Chain) {
            continue;
        }
        if let Some(s) = symbol_mut(prj, id) {
            s.function = if fault == Fault::Chain { root(s.function) } else { 0 };
            repaired += 1;
        }
    }
    // After the links, which can end a chain at a function: the data of its placements goes there.
    for (_, id, fault) in faults(prj) {
        if fault != Fault::Data {
            continue;
        }
        let Some(own) = symbol_mut(prj, id).map(|s| {
            let own = s.clone();
            take_data(s, &SymbolInst::default());
            own
        }) else { continue };
        let Some(f) = symbol_mut(prj, own.function) else { continue };
        for (to, text) in [(&mut f.label, own.label), (&mut f.function_text, own.function_text), (&mut f.function_def, own.function_def)] {
            if to.is_empty() {
                *to = text;
            } else if !text.is_empty() && *to != text {
                dropped.push(text);
            }
        }
        if f.plc_bindings.is_empty() {
            f.plc_bindings = own.plc_bindings;
        }
        f.level = f.level.or(own.level);
        for (key, text) in own.values.into_iter().filter(|(k, _)| !is_own(k)) {
            match f.values.get(&key) {
                None => {
                    f.values.insert(key, text);
                }
                Some(v) if *v != text => dropped.push(text),
                Some(_) => {}
            }
        }
        repaired += 1;
    }
    (repaired, dropped)
}

#[cfg(test)]
mod tests;
