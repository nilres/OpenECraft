//! What a project export lacks: jumpers and references to parts, made from the properties of the functions, and what
//! remains, said in the report.

#[cfg(test)]
mod tests;

use openecraft_import::sort::natural;
use super::{Import};
use crate::autoconnect::Found;
use crate::project::{Connection, End, EndKind, Function, PartRef, Project};
use crate::pxf::Export;
use openecraft_import::model::LossKind;
use std::collections::BTreeMap;

const TERMINAL: i64 = 100;
/// Definition of the connections of jumpers in a strip.
const JUMPER: (Option<i64>, Option<i64>, Option<i64>) = (Some(4), Some(1), Some(7));
/// The connection point of a terminal a jumper is put into.
const SLOT: usize = 2;

/// The jumpers of terminal strips.
#[derive(Debug, Default)]
pub(super) struct Jumpers {
    pub connections: Vec<Connection>,
    /// Why one is not made, and where it begins.
    pub left_out: Vec<(&'static str, String)>,
}

/// A terminal of the strip in its order.
struct Place<'a> {
    id: u32,
    function: &'a Function,
}

/// Jumpers as the terminal they begin at has them: for each the steps to the next terminal and the level, `1/0;3/0`.
/// If the text of one does not fit its strip none is made, as the texts of the project are not reliable then.
pub(super) fn jumpers(project: &Project) -> Jumpers {
    let mut strips: BTreeMap<&str, Vec<Place>> = BTreeMap::new();
    for (id, function) in project.functions.iter().filter(|(_, f)| f.readable && f.definition.0 == Some(TERMINAL) && !f.tag.is_empty()) {
        strips.entry(&function.tag).or_default().push(Place { id, function });
    }
    let mut out = Jumpers::default();
    let (mut chains, mut reliable) = (Vec::new(), true);
    for (tag, mut strip) in strips {
        strip.sort_by_cached_key(|p| (p.function.terminal.position.unwrap_or(i64::MAX), p.function.terminal.order.unwrap_or(i64::MAX), natural(&p.function.terminal.name), p.id));
        let placed = strip.iter().filter(|p| p.function.terminal.position.is_some()).count();
        for (first, p) in strip.iter().enumerate().filter(|(_, p)| !p.function.terminal.bridge.trim().is_empty()) {
            let at = format!("{tag}:{}", p.function.terminal.name);
            if placed != 0 && placed != strip.len() {
                out.left_out.push(("jumper in a strip where not all terminals have a place, not made", at));
                continue;
            }
            let Some(chain) = chain(&p.function.terminal.bridge, first, strip.len()) else {
                reliable = false;
                out.left_out.push(("jumper that does not fit its strip, not made", at));
                continue;
            };
            if chain.iter().map(|&i| strip[i].function.terminal.name.as_str()).any(str::is_empty) {
                out.left_out.push(("jumper at a terminal without a number, not made", at));
                continue;
            }
            let ends: Vec<End> = chain.iter().map(|&i| End { kind: EndKind::Function, id: strip[i].id, pin: if strip[i].function.pins.len() > SLOT { SLOT as i64 } else { 0 } }).collect();
            chains.push((at, ends));
        }
    }
    for (at, ends) in chains {
        if reliable {
            out.connections.extend(ends.windows(2).map(|e| Connection { readable: true, definition: JUMPER, ends: [Some(e[0]), Some(e[1])], ..Default::default() }));
        } else {
            out.left_out.push(("jumper not made, as others of the project do not fit their strips", at));
        }
    }
    out
}

/// The terminals of a jumper from the first one; `None` if it leaves the strip or the level.
fn chain(steps: &str, first: usize, terminals: usize) -> Option<Vec<usize>> {
    let mut out = vec![first];
    for entry in steps.trim().split(';') {
        let (step, level) = entry.split_once('/').unwrap_or((entry, "0"));
        let step: usize = step.trim().parse().ok().filter(|&s| s > 0)?;
        let next = out.last()?.checked_add(step).filter(|&n| n < terminals && level.trim() == "0")?;
        out.push(next);
    }
    Some(out)
}

/// The parts of the functions, one for each number.
pub(super) fn part_references(project: &Project) -> Vec<PartRef> {
    let parts = project.functions.iter().filter(|(_, f)| f.readable).flat_map(|(id, f)| f.part_numbers.iter().map(move |n| (id, n)));
    parts.enumerate().map(|(i, (id, number))| PartRef { id: i as u32 + 1, readable: true, function: Some(id), number: number.clone(), ..Default::default() }).collect()
}

impl Import<'_> {
    pub(super) fn exported(&mut self, export: &Export, found: &Found, jumpers: &Jumpers) {
        self.find(LossKind::Note, "connections made from the places of the connection points: the project export has none", "");
        for (number, name) in &export.libraries {
            if self.libraries.assigned(*number).is_none() {
                self.find(LossKind::Missing, "symbol library that is not beside the project export: put it into the archive", name.as_str());
            }
        }
        for (&page, &count) in &found.unknown {
            let sheet = self.sheet_name(Some(page));
            self.find_some(LossKind::Missing, "symbol that is in none of the libraries, not connected", count, sheet);
        }
        for (&page, &count) in &found.blocked {
            let sheet = self.sheet_name(Some(page));
            self.find_some(LossKind::Missing, "connection not made as a symbol that is not known is in between", count, sheet);
        }
        for (why, at) in &jumpers.left_out {
            self.find(LossKind::Missing, why, at.as_str());
        }
    }
}
