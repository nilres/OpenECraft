//! The shared selection of the views of a project: the device being probed. Whichever
//! view the user selects in (schematic, panel layout and 3D view, bill of materials,
//! PLC overview) sets it, and [`Probe::shown`] says what it is in every view, so
//! each pair of views is in step through the one state, not through a mapping per
//! pair. No UI: the front ends read `shown` and draw their selections from it.

use super::{in_layout, in_schematic, LayoutPick};
use crate::analysis::Analysis;
use crate::cross_select::BomLine;
use crate::model::Project;
use crate::plc;
use std::collections::BTreeSet;

/// The device being probed, by tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub tag: Option<String>,
}

/// What the probed device is in each view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// (page, item id) of its symbols.
    pub schematic: Vec<(usize, u64)>,
    /// Its place in the panel layout and the 3D view (the 2D layout shows the same).
    pub layout: LayoutPick,
    /// Indices of the lines of the bill of materials it is a device of.
    pub bom: Vec<usize>,
    /// (page, symbol id) of the PLC points of the card or wired to it.
    pub plc: Vec<(usize, u64)>,
}

/// The device a PLC point belongs to or is wired to: the card, otherwise the first
/// connected device.
fn tag_of_point(p: &plc::Point) -> Option<String> {
    Some(p.card.clone()).filter(|c| !c.is_empty()).or_else(|| connected(p).next().map(str::to_string))
}

/// The device tags a PLC point is wired to (`-K1:A1, -K2:A1` gives `-K1`, `-K2`).
fn connected(p: &plc::Point) -> impl Iterator<Item = &str> {
    p.connected.split(", ").filter_map(|d| d.split(':').next()).filter(|t| !t.is_empty())
}

impl Probe {
    /// The first device with a tag among the items `sel` of page `page`.
    pub fn from_schematic(&mut self, prj: &Project, page: usize, sel: &BTreeSet<u64>) {
        let tag = prj.pages.get(page).and_then(|p| p.symbols.iter().find(|s| sel.contains(&s.id) && !s.tag.is_empty()));
        self.tag = tag.map(|s| s.tag.clone());
    }

    /// The first placed device of a selection of the panel layout or 3D view.
    pub fn from_layout(&mut self, prj: &Project, pick: &LayoutPick) {
        let item = pick.items.iter().find_map(|&(ei, id)| prj.layout.enclosures.get(ei)?.item(id)).filter(|it| !it.tag.is_empty());
        self.tag = item.map(|it| it.tag.clone());
    }

    /// The first device of line `row` of the bill of materials.
    pub fn from_bom(&mut self, lines: &[BomLine], row: usize) {
        self.tag = lines.get(row).and_then(|l| l.devices.first().cloned());
    }

    pub fn from_plc(&mut self, point: &plc::Point) {
        self.tag = tag_of_point(point);
    }

    /// The symbols of the probed device on page `page`: its coil and its contacts, drawn
    /// highlighted on every page while it is probed (View › Highlight device).
    pub fn on_page(&self, prj: &Project, page: usize) -> BTreeSet<u64> {
        let (Some(tag), Some(page)) = (self.tag.as_deref(), prj.pages.get(page)) else { return BTreeSet::new() };
        page.symbols.iter().filter(|s| s.tag == tag).map(|s| s.id).collect()
    }

    /// What the probed device is in every view; nothing when none is probed.
    pub fn shown(&self, prj: &Project, an: &Analysis, bom: &[BomLine], points: &[plc::Point]) -> Shown {
        let Some(tag) = self.tag.as_deref() else { return Shown::default() };
        let mut out = Shown::default();
        for (pi, page) in prj.pages.iter().enumerate() {
            let ids: BTreeSet<u64> = page.symbols.iter().filter(|s| s.tag == tag).map(|s| s.id).collect();
            if ids.is_empty() {
                continue;
            }
            for item in in_layout(prj, an, pi, &ids).items {
                if !out.layout.items.contains(&item) {
                    out.layout.items.push(item);
                }
            }
        }
        out.schematic = in_schematic(prj, an, &out.layout);
        if out.schematic.is_empty() {
            // Not placed in the layout: its symbols alone.
            out.schematic = prj.pages.iter().enumerate().flat_map(|(pi, p)| p.symbols.iter().filter(|s| s.tag == tag).map(move |s| (pi, s.id))).collect();
        }
        out.bom = bom.iter().enumerate().filter(|(_, l)| l.devices.iter().any(|d| d == tag)).map(|(i, _)| i).collect();
        out.plc = points.iter().filter(|p| p.card == tag || connected(p).any(|t| t == tag)).map(|p| (p.page, p.id)).collect();
        out
    }
}

#[cfg(test)]
mod tests;
