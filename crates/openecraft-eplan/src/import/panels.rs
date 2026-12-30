//! Layouts: each mounting plate with its devices.

use super::Import;
use crate::layout::{Evidence, Layout, NoDepth, Unplaced};
use openecraft_import::model::{Enclosure, LossKind, Mounted};
use serde_json::json;

fn evidence(e: &Evidence) -> String {
    format!("{e:?}")
}

impl Import<'_> {
    pub(super) fn panels(&mut self) {
        let layout = Layout::read(self.project, self.graphics);
        for d in &layout.devices {
            let why = match d.unplaced {
                None | Some(Unplaced::Plate) => continue,
                Some(Unplaced::NoPlate) => "device in a layout whose mounting plate has no known size and place",
                Some(Unplaced::NoOutline) => "device in a layout without an outline",
                Some(Unplaced::Outside) => "device in a layout outside the mounting plate",
                Some(Unplaced::OnSeveralPlates) => "device in a layout on several mounting plates",
                Some(Unplaced::InView) => "device on a door or side wall",
                Some(Unplaced::PageOfViews) => "device on a sheet with doors and side walls that is on none of them",
            };
            let tag = if d.tag.is_empty() { format!("#{}", d.function) } else { d.tag.clone() };
            self.find(LossKind::GraphicOnly, why, format!("{tag} ({})", self.sheet_name(Some(d.page))));
        }
        for p in &layout.plates {
            let sheet = self.sheet_name(Some(p.page));
            let first = if p.location.is_empty() { sheet.clone() } else { p.location.clone() };
            let several = layout.plates.iter().filter(|o| o.page == p.page).count() > 1;
            let taken = |out: &openecraft_import::model::Source, name: &str| out.enclosures.iter().any(|e| e.name == name);
            let name = if several || taken(&self.out, &first) { (1..).map(|i| format!("{first} {i}")).find(|n| !taken(&self.out, n)).unwrap_or_default() } else { first };
            let depth = p.depth.unwrap_or_else(|why| {
                let text = match why {
                    NoDepth::NoCabinet => "depth of an enclosure: the sheet has no cabinet",
                    NoDepth::SeveralCabinets => "depth of an enclosure: the sheet has several cabinets",
                    NoDepth::SeveralPlates => "depth of an enclosure: the sheet has several mounting plates",
                    NoDepth::NotStated => "depth of an enclosure: the part does not state it",
                    NoDepth::TooSmall => "depth of an enclosure: the mounting plate does not fit into the cabinet",
                };
                let mut place = name.clone();
                if !p.might_be_in.is_empty() {
                    place += &format!(" (fits into {})", p.might_be_in.join(", "));
                }
                self.find(LossKind::Missing, text, place);
                0.0
            });
            let mut enclosure = Enclosure { name, width: p.size.0, height: p.size.1, depth, kind: "Assembly".into(), ..Default::default() };
            enclosure.source = [("eplan.sheet".to_string(), json!(sheet)), ("eplan.evidence".to_string(), json!(evidence(&p.evidence)))].into();
            enclosure.parts.push(Mounted { kind: "MountingPlate".into(), width: p.size.0, height: p.size.1, ..Default::default() });
            for d in &p.devices {
                let source = if d.legend.is_empty() { Default::default() } else { [("eplan.legend".to_string(), json!(d.legend))].into() };
                let kind = if d.rail { "Rail" } else { "Device" };
                enclosure.parts.push(Mounted { kind: kind.into(), at: d.pos, width: d.size.0, height: d.size.1, depth: d.depth.unwrap_or_default(), tag: d.tag.clone(), part: d.part.clone(), source, ..Default::default() });
                if d.depth.is_none() {
                    self.find(LossKind::Missing, "depth of a device in a layout", d.tag.clone());
                }
                if d.over_edge {
                    self.find(LossKind::Note, "device in a layout over the edge of the mounting plate", d.tag.clone());
                }
            }
            self.out.enclosures.push(enclosure);
        }
        self.find_some(LossKind::GraphicOnly, "drawing in a layout that is not clearly a mounting plate", layout.refused.len(), layout.refused.first().map(|r| self.sheet_name(Some(r.0))).unwrap_or_default());
    }
}
