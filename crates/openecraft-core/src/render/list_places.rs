//! Where the device tag lists of a project show its devices, for the cross references to them (roadmap F07.5).

use super::*;
use crate::index::Loc;
use crate::model::ReportKind;
use crate::report_blocks::PageTable;
use std::collections::HashMap;

/// Lets the cross references that read `idx` find the places of the devices in the device tag lists, as the reports of
/// `an` give them; nothing where the project does not refer to the lists ([`crate::model::CrossRefs::device_lists`]).
/// An analysis behind the project has no tables to rely on: the places of the one before stay until the next is there.
pub fn keep(prj: &Project, idx: &Index, an: &Analysis) {
    if prj.xref.device_lists && !an.behind {
        crate::references::keep_list_places(idx, || prj.languages.in_first(|| device_places(prj, an)));
    }
}

/// The devices by their tags, each with its first row in every list: a block of report pages, or a page of its own.
fn device_places(prj: &Project, an: &Analysis) -> HashMap<String, Vec<Loc>> {
    let mut out: HashMap<String, Vec<Loc>> = HashMap::new();
    let mut named = std::collections::HashSet::new();
    for (page, table) in crate::report_blocks::all_page_tables(prj, an, ReportKind::DeviceList.into()) {
        let block = prj.pages[page].report.as_ref().map(|r| r.block.as_str()).filter(|b| !b.is_empty());
        let list = block.ok_or(page);
        for (target, pos) in table.targets.iter().zip(rows(prj, page, &table)) {
            let Some(s) = target.and_then(|(p, id)| prj.pages.get(p)?.symbols.iter().find(|s| s.id == id)).filter(|s| !s.tag.is_empty()) else { continue };
            if named.insert((list, s.tag.as_str())) {
                out.entry(s.tag.clone()).or_default().push(Loc { page, sym_id: 0, pos });
            }
        }
    }
    out
}

/// Where the page `page_i` draws the device tag of each row of its table.
fn rows(prj: &Project, page_i: usize, t: &PageTable) -> Vec<P> {
    let frame = crate::frame::of_page(prj, page_i);
    let Some(layout) = &t.layout else { return draw_report(&mut Unseen, t, &frame) };
    let cell = crate::forms::items_bounds(&layout.row).map_or_else(P::default, |(a, b)| p(a.x + 1.2, (a.y + b.y) / 2.0));
    crate::forms::row_origins(layout, t, frame.area().min).into_iter().map(|at| at + cell).collect()
}
