//! Functions the source draws several times: one placement is the function, the others show it.

use super::{is_representation, Import};
use crate::project::{Function, Project};
use openecraft_import::model::{self, LossKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Type of a page with an overview of controllers.
const OVERVIEW: i64 = 3;

/// A placement of a function with a tag.
#[derive(Clone, Copy)]
struct Shown {
    sheet: usize,
    index: usize,
    id: u32,
    function: model::Function,
    /// It is shown again, whatever its page.
    again: bool,
    overview: bool,
}

/// Tag, first connection point, plug and category.
pub(super) type Same<'a> = (&'a str, &'a str, &'a str, Option<i64>);

fn key(f: &Function) -> Option<Same<'_>> {
    let pin = f.pins.first()?.trim();
    (!pin.is_empty()).then_some((f.tag.as_str(), pin, f.plug.trim(), f.definition.0))
}

pub(super) fn same_functions(project: &Project) -> HashMap<Same<'_>, Vec<u32>> {
    let mut out: HashMap<Same, Vec<u32>> = HashMap::new();
    for (id, f) in project.functions.iter().filter(|(_, f)| f.readable && f.pos.is_some()) {
        if let Some(key) = key(f) {
            out.entry(key).or_default().push(id);
        }
    }
    out
}

impl Import<'_> {
    pub(super) fn shown_again(&mut self) {
        let project = self.project;
        let mut devices: BTreeMap<&str, Vec<Shown>> = BTreeMap::new();
        for (sheet, page) in self.out.pages.iter().enumerate() {
            for (index, q) in page.placements.iter().enumerate().filter(|(_, q)| !q.tag.is_empty()) {
                let Some((id, f)) = q.id.strip_prefix('F').and_then(|i| i.parse().ok()).and_then(|id| Some((id, project.functions.get(id)?))) else { continue };
                let overview = f.page.and_then(|p| project.pages.get(p)).is_some_and(|p| p.kind == Some(OVERVIEW));
                devices.entry(&f.tag).or_default().push(Shown { sheet, index, id, function: self.out.definitions[&q.definition].function, again: is_representation(f), overview });
            }
        }
        let mut shows: Vec<(Shown, u32)> = Vec::new();
        for all in devices.values().filter(|a| a.len() > 1) {
            for q in all.iter().filter(|q| q.again || q.overview) {
                // A placement that shows a function has no connection points: one with connections of its own stays.
                if self.connected.contains_key(&q.id) {
                    continue;
                }
                let counterpart = self.counterpart(q.id).and_then(|id| all.iter().find(|o| o.id == id));
                if let Some(o) = counterpart.filter(|o| !o.again && !o.overview) {
                    shows.push((*q, o.id));
                    continue;
                }
                // Another channel of the card is not this one.
                if q.function == model::Function::Plc || !q.again {
                    continue;
                }
                let alike = || all.iter().filter(|o| o.function == q.function);
                let target = alike().find(|o| !o.again && o.id != q.id && self.shows_pins(q.id, o.id));
                // All are shown alike: the first one stays.
                let target = target.or_else(|| alike().find(|o| o.id == q.id || self.shows_pins(q.id, o.id)).filter(|o| o.id != q.id));
                if let Some(o) = target {
                    shows.push((*q, o.id));
                }
            }
        }
        // No placement shows one that shows another itself.
        let targets: HashMap<u32, u32> = shows.iter().map(|(q, o)| (q.id, *o)).collect();
        for (q, o) in shows {
            if !targets.contains_key(&o) {
                self.out.pages[q.sheet].placements[q.index].shows = format!("F{o}");
            }
        }
    }

    /// The same function on other pages, better those with a symbol.
    pub(super) fn counterparts(&self, id: u32) -> Vec<u32> {
        let functions = &self.project.functions;
        let Some(f) = functions.get(id) else { return Vec::new() };
        let same = key(f).and_then(|k| self.same.get(&k)).into_iter().flatten().copied();
        let others: Vec<(u32, &Function)> = same.filter(|&o| o != id).filter_map(|o| Some((o, functions.get(o)?))).filter(|(_, o)| o.page != f.page).collect();
        let symbols = others.iter().any(|(_, o)| o.symbol.symbol.is_some());
        others.into_iter().filter(|(_, o)| !symbols || o.symbol.symbol.is_some()).map(|o| o.0).collect()
    }

    fn counterpart(&mut self, id: u32) -> Option<u32> {
        match self.counterparts(id)[..] {
            [one] => Some(one),
            [] => None,
            _ => {
                let place = self.project.functions.get(id).map(|f| self.place(f)).unwrap_or_default();
                self.find(LossKind::Ambiguous, "function shown again that is on several other sheets", place);
                None
            }
        }
    }

    /// Whether another function has the connection points of this one.
    fn shows_pins(&self, id: u32, other: u32) -> bool {
        let names = |id: u32| -> BTreeSet<&str> { self.project.functions.get(id).into_iter().flat_map(|f| &f.pins).map(String::as_str).filter(|n| !n.is_empty()).collect() };
        if self.project.functions.get(id).is_none_or(|f| f.pins.is_empty()) {
            return true;
        }
        let own = names(id);
        !own.is_empty() && own.is_subset(&names(other))
    }
}
