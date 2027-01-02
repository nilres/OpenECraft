//! The legend of the structure: every identifier and page aspect code of the project
//! with its description and how many pages and devices use it.

use openecraft_core::model::Project;
use openecraft_core::page_tree::{self, Level};
use openecraft_core::structure;
use openecraft_core::table::Table;
use openecraft_i18n::tr_const;

/// One row per identifier and code, the levels of the page tree first, then the other
/// aspects in the order of a designation; identifiers in the order of the structure
/// tree, codes in their defined order.
pub(super) fn structure_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Aspect"), 1.2),
        (tr_const!("Identifier"), 1.0),
        (tr_const!("Description"), 3.0),
        (tr_const!("Pages"), 0.5),
        (tr_const!("Devices"), 0.5),
    ]);
    let mut levels = page_tree::levels(&prj.structures);
    let rest: Vec<Level> = Level::all().into_iter().filter(|l| !levels.contains(l)).collect();
    levels.extend(rest);
    let usage = structure::overview(prj);
    let codes = structure::code_overview(prj);
    let tree = structure::tree_rows(&usage);
    for level in levels {
        // (identifier, description, pages, devices)
        let rows: Vec<(String, String, usize, String)> = match level {
            Level::Aspect(a) => tree
                .iter()
                .filter_map(|(_, aspect, id, own)| own.map(|i| &usage[i]).filter(|u| *aspect == a && u.id == *id))
                .map(|u| (u.id.clone(), structure::description(prj, a, &u.id), u.pages, u.devices.to_string()))
                .collect(),
            Level::Page(kind) => codes.iter().filter(|c| c.kind == kind).map(|c| (c.id.clone(), c.description.clone(), c.pages, String::new())).collect(),
            // No identifier of the structure.
            Level::Type => Vec::new(),
        };
        for (id, description, pages, devices) in rows {
            let page = prj.pages.iter().position(|pg| level.of(prj, pg) == id);
            t.push(vec![level.title().into(), level.format(&id), description, pages.to_string(), devices], page.map(|p| (p, 0)));
        }
    }
    t
}

#[cfg(test)]
mod tests;
