//! Points and cards the data of a PLC tool did not have any more when they were last imported (roadmap F10.7): marked for
//! deletion, never deleted. What the next import has again loses its mark.

use crate::issue::{Issue, Severity};
use crate::model::released::Refusal;
use crate::model::{Project, SymbolInst};
use crate::symlib::Symbols;

/// The property of a point and of a card.
pub const POINT: &str = "plc.marked_for_deletion";
pub const CARD: &str = "device.marked_for_deletion";

pub fn is_marked(prj: &Project, s: &SymbolInst) -> bool {
    prj.function_of(s).own(prj, POINT).is_some_and(|v| v.trim() == "true")
}

pub fn is_card_marked(prj: &Project, card: &str) -> bool {
    prj.device_own(card, CARD).is_some_and(|v| v.trim() == "true")
}

/// Marks the point drawn by the symbol `id` or takes its mark away; tells whether that changed anything.
pub fn mark_point(prj: &mut Project, id: u64, on: bool) -> Result<bool, String> {
    let Some((page, marked)) = prj.pages.iter().find_map(|pg| pg.symbols.iter().find(|s| s.id == id).map(|s| (pg.id, is_marked(prj, s)))) else { return Ok(false) };
    if marked == on {
        return Ok(false);
    }
    let refusal = Refusal::of(prj, [page]);
    if !refusal.is_empty() {
        return Err(refusal.refuse());
    }
    let function = prj.editable_function(id)?;
    prj.put_function_value(function, POINT, if on { "true" } else { "" });
    Ok(true)
}

/// [`mark_point`] for a card.
pub fn mark_card(prj: &mut Project, card: &str, on: bool) -> bool {
    let changed = is_card_marked(prj, card) != on;
    if changed {
        prj.put_device_value(card, CARD, if on { "true" } else { "" });
    }
    changed
}

/// What is marked, for the check of the PLC hardware.
pub fn problems(prj: &Project, symbols: &Symbols) -> Vec<Issue> {
    let mut out = Vec::new();
    for card in super::cards(prj).iter().filter(|c| is_card_marked(prj, c)) {
        out.push(crate::issue!(Severity::Warning, None, "PLC card {} is marked for deletion: the last import did not have it", card));
    }
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| !s.is_placement() && super::is_plc(symbols, s) && is_marked(prj, s)) {
            out.push(crate::issue!(Severity::Warning, Some((pi, s.id)), "The PLC point {} of {} is marked for deletion: the last import did not have it", s.label, s.tag));
        }
    }
    out
}

#[cfg(test)]
mod tests;
