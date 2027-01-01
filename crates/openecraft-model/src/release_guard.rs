//! The guard of released pages at the commit points, beside [`crate::model::protection`] (see `docs/architecture.md`).
//!
//! What a release protects ([`refused`]): the page with all it holds, the property values of the page and its symbols, and
//! the data of its devices and cables where the page shows it: the texts of its placed properties and the cores of its
//! connections. What a page only derives from the rest of the project goes on following it: the number of pages, cross
//! references, title block, plot frame and stamp, libraries and standards, the panel layout and reports.

use crate::model::released::{changed_pages, Refusal};
use crate::model::{line, subproject, Project, SymbolInst};
use crate::props;
use std::collections::{HashMap, HashSet};

/// The commands that may change released pages, on purpose: those that put a new project in the place of the open one, and
/// those that bring what was changed, and released, elsewhere.
pub const MAY_CHANGE: [&str; 5] = ["generate_from_specification", "generate_meter_cabinet", "branch_merge", subproject::BRANCH_UPDATE, "insert_subproject"];

/// Why the step from `before` to `after`, made by `command`, is refused: it changes or deletes pages that are released and
/// stay so (one that unlocks a page may change it), or data they show ([`beside`]). `unlocked` are the pages the step
/// unlocked, which it may delete too. `None` when it may be committed. The guard of the commit points, beside
/// [`crate::model::protection::refused`].
pub fn refused(before: &Project, after: &Project, command: &str, unlocked: &[u64]) -> Option<String> {
    if MAY_CHANGE.contains(&command) {
        return None;
    }
    let pages = changed_pages(&before.pages, &after.pages, |now| now.is_none_or(|now| now.locked));
    let gone = |id: &u64| unlocked.contains(id) && !after.pages.iter().any(|pg| pg.id == *id);
    let refusal = Refusal::of(before, pages.into_iter().map(|pg| pg.id).filter(|id| !gone(id)).chain(beside(before, after)));
    (!refusal.is_empty()).then(|| refusal.refuse())
}

/// The pages released before and after for which data changed that lies beside the pages: property values of the page and
/// its symbols, a text a property placed on it shows of a device whose data changed, and a core of a connection that ends
/// on it.
// shortcut: other texts of a page that name a value of a device by a placeholder are not looked at; read them too when one is missed.
fn beside(before: &Project, after: &Project) -> HashSet<u64> {
    if !before.pages.iter().any(|pg| pg.locked) {
        return HashSet::new();
    }
    let rows_same = before.property_rows == after.property_rows;
    let (devices_same, cables_same) = (before.devices == after.devices, before.cables == after.cables);
    if rows_same && devices_same && cables_same {
        return HashSet::new();
    }
    let rows = if rows_same { Default::default() } else { before.property_rows.changed_objects(&after.property_rows) };
    let tags = [before, after].into_iter().flat_map(|p| p.devices.keys());
    let mut devices: HashSet<&str> = if devices_same { HashSet::new() } else { tags.filter(|t| before.devices.get(t.as_str()) != after.devices.get(t.as_str())).map(String::as_str).collect() };
    devices.extend(rows.iter().filter_map(|id| before.names.tag_of(*id)));
    let ends: HashSet<u64> = if cables_same { HashSet::new() } else { recabled(before, after) };
    let places: HashMap<u64, usize> = after.pages.iter().enumerate().filter(|(_, pg)| pg.locked).map(|(i, pg)| (pg.id, i)).collect();
    let mut out = HashSet::new();
    for (i, pg) in before.pages.iter().enumerate().filter(|(_, pg)| pg.locked) {
        let Some(&at) = places.get(&pg.id) else { continue };
        let off = pg.switched_off.iter().flat_map(|s| s.item.symbols());
        let own = rows.contains(&pg.id) || pg.symbols.iter().chain(off).any(|s| rows.contains(&s.id) || ends.contains(&s.id));
        let text = |prj: &Project, page: usize, s: &SymbolInst| s.props.iter().map(|pp| props::text(prj, page, s, pp)).collect::<Vec<_>>();
        if own || pg.symbols.iter().filter(|s| !s.props.is_empty() && devices.contains(s.tag.as_str())).any(|s| text(before, i, s) != text(after, at, s)) {
            out.insert(pg.id);
        }
    }
    out
}

/// The symbols at the ends of the connections that another cable core carries after the step, or one of another name.
fn recabled(before: &Project, after: &Project) -> HashSet<u64> {
    let (was, now) = (line::carried(&before.cables, |_, _, _| true), line::carried(&after.cables, |_, _, _| true));
    was.keys().chain(now.keys()).filter(|key| was.get(key) != now.get(key)).flat_map(|key| key.ends().map(|(symbol, _)| symbol)).collect()
}
