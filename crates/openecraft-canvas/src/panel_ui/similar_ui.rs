//! Similar cabinets of the project as templates among the properties of an enclosure (roadmap F16.4).

use super::PanelUi;
use openecraft_core::model::Project;
use openecraft_core::panel::similar;
use openecraft_core::panel::surfaces::Misfit;
use openecraft_i18n::{tr, tr_fmt};

/// What was found last, for the enclosure with this ID.
#[derive(Clone, Debug, Default)]
pub struct Templates {
    of: u64,
    /// ID and name of a cabinet, how similar it is, its items with a counterpart and all of them.
    found: Vec<(u64, String, similar::Similar)>,
    /// Looked for, also where nothing was found.
    looked: bool,
    open: Vec<Misfit>,
}

impl PanelUi {
    pub(super) fn similar_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) {
        let e = &prj.layout.enclosures[ei];
        if e.is_room() || e.is_assembly() || prj.layout.enclosures.len() < 2 {
            return;
        }
        if self.templates.of != e.id {
            self.templates = Templates { of: e.id, ..Default::default() };
        }
        let (mut find, mut take, mut select) = (false, None, None);
        egui::CollapsingHeader::new(tr("Similar enclosures")).id_salt("similar").show(ui, |ui| {
            let hint = tr("Compares the size of the cabinets and the number, size, place and parts of their items");
            find = ui.button(tr("Find similar enclosures")).on_hover_text(hint).clicked();
            if self.templates.looked && self.templates.found.is_empty() {
                ui.label(tr("No other cabinet in the project"));
            }
            for (id, name, s) in &self.templates.found {
                ui.horizontal(|ui| {
                    ui.label(tr_fmt!("{}: {} %, {} of {} items alike", name, s.percent, s.pairs, s.items));
                    let hint = tr("Adds the mounting planes, the area of the mounting plate, the sides that carry items and the fastening of items that this enclosure lacks; no item is added or moved");
                    if ui.button(tr("Take over")).on_hover_text(hint).clicked() {
                        take = Some(*id);
                    }
                });
            }
            self.templates.open.retain(|m| m.items.iter().any(|id| e.item(*id).is_some()));
            if !self.templates.open.is_empty() {
                ui.label(tr("To be set by hand:"));
            }
            for m in &self.templates.open {
                let text = egui::RichText::new(&m.reason).color(crate::style::warning());
                if ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text(tr("Selects the items")).clicked() {
                    select = Some(m.items.clone());
                }
            }
        });
        if find {
            let named = |s: similar::Similar| (prj.layout.enclosures[s.enclosure].id, prj.layout.enclosures[s.enclosure].name.clone(), s);
            self.templates.found = similar::rank(prj, ei).into_iter().map(named).collect();
            self.templates.looked = true;
            self.templates.open.clear();
        }
        if let Some(id) = take {
            self.take_over(prj, ei, id);
        }
        if let Some(ids) = select {
            if let Some(face) = prj.layout.enclosures[ei].item(ids[0]).map(|i| i.face).filter(|f| *f != self.face && self.view == super::View::Front) {
                self.front_face(face, false);
            }
            self.selection = ids.into_iter().collect();
        }
    }

    /// Takes over from the cabinet with this ID and says how much.
    fn take_over(&mut self, prj: &mut Project, ei: usize, id: u64) {
        let Some(from) = prj.layout.enclosures.iter().position(|e| e.id == id) else {
            self.templates.found.retain(|f| f.0 != id);
            self.status = tr("The enclosure is gone").into();
            return;
        };
        match similar::take_over(prj, ei, from) {
            Ok(done) => {
                self.status = if done.is_empty() {
                    tr("Nothing to take over: the enclosure has all of it").into()
                } else {
                    tr_fmt!("Taken over: {} mounting planes, {} sides of items, {} items changed", done.planes.len(), done.surfaces.len(), done.items.len())
                };
                self.templates.open = done.open;
            }
            Err(e) => self.status = e,
        }
    }
}

#[cfg(test)]
mod tests;
