//! The shape of a project: what the positions in an analysis refer to. The netlists,
//! connections and the device index name pages, symbols and pins by their place in the
//! project (`PinRef`), so an analysis may be read against a project that changed after
//! it was built only while that place still holds the same object. A move, a text or a
//! property edit keeps the shape; adding, deleting or reordering pages, symbols, wires,
//! junctions or enclosures changes it (`Session::refresh_analysis` shows an empty
//! analysis until the one of the new shape is built).

use openecraft_core::model::Project;
use std::hash::{Hash, Hasher};

/// The shape of `prj` as a hash of the ids and counts the analysis addresses by position.
pub fn of(prj: &Project) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    prj.pages.len().hash(&mut h);
    for p in &prj.pages {
        (p.id, p.symbols.len(), p.wires.len(), p.junctions.len(), p.texts.len(), p.conn_defs.len(), p.cable_defs.len(), p.macro_boxes.len(), p.structure_boxes.len()).hash(&mut h);
        for s in &p.symbols {
            (s.id, s.sym.as_str(), s.pins.len()).hash(&mut h);
        }
        for w in &p.wires {
            w.id.hash(&mut h);
        }
        for j in &p.junctions {
            j.id.hash(&mut h);
        }
    }
    prj.symbols.len().hash(&mut h);
    for u in prj.symbols.iter() {
        (u.key.as_str(), u.pins.len()).hash(&mut h);
    }
    prj.layout.enclosures.len().hash(&mut h);
    for e in &prj.layout.enclosures {
        (e.id, e.items.len(), e.paths.len()).hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
mod tests;
