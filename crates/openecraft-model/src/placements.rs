//! Further placements of a function (roadmap 2.19 PR 2, `docs/roadmap/plans/2-19-placements.md`):
//! a placed symbol with [`SymbolInst::function`] set shows a function drawn elsewhere.
//!
//! It keeps what belongs to its place (position, turn, placed texts, its connection point
//! designations), its tag and the values of [`PLACEMENT_KEYS`]; the rest of the function data
//! (text, definition, values) is read at the function, through [`Project::function_of`].
//! On its page it counts as [`Func::Overview`] whatever its symbol says, so it is neither
//! analysed nor a main function ([`SymbolInst::func`]).

use crate::model::{Project, SymbolInst};
use crate::symbols::{Func, SymbolDef};
use std::collections::HashMap;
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
        self.function_place(s).map(|(_, f)| f.id).ok_or_else(|| openecraft_i18n::tr_fmt!("The function shown by {} is not in the project", s.tag))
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

#[cfg(test)]
mod tests;
