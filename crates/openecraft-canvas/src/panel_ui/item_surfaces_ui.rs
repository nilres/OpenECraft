//! The sides of an item that carry other items (roadmap F16.4) among its properties.

use super::PanelUi;
use openecraft_core::model::Project;
use openecraft_core::panel::item_surfaces::{self, Side};
use openecraft_core::panel::{EnclosureExt, Face, ItemKind};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};

fn side_title(side: Side) -> &'static str {
    match side {
        Side::Front => tr("Front"),
        Side::Left => tr("Left"),
        Side::Right => tr("Right"),
        Side::Top => tr("Top"),
        Side::Bottom => tr("Bottom"),
    }
}

impl PanelUi {
    /// A side chosen carries items from then on and is shown to put them there; those that do are listed.
    pub(super) fn item_surfaces_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize, id: u64) {
        let e = &prj.layout.enclosures[ei];
        let Some(it) = e.item(id).filter(|i| i.kind != ItemKind::Cutout && i.face != Face::Door) else { return };
        if e.is_room() || e.is_assembly() {
            return;
        }
        let (mut show, mut remove, mut add) = (None, None, None);
        egui::CollapsingHeader::new(tr("Mount on its sides")).id_salt("item_surfaces").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for side in Side::ALL {
                    let on = item_surfaces::of(e, it.id, side);
                    let hint = tr("Shows this side to mount items on it; they go along with the item");
                    if ui.selectable_label(on.is_some(), side_title(side)).on_hover_text(hint).clicked() {
                        (show, add) = (on, on.is_none().then_some(side));
                    }
                }
            });
            for face in Side::ALL.into_iter().filter_map(|side| item_surfaces::of(e, it.id, side)) {
                ui.horizontal(|ui| {
                    let n = e.items.iter().filter(|i| i.face == face).count();
                    ui.label(tr_fmt!("{} ({} items)", e.face_title(face), n));
                    if icons::text_button(ui, Icon::Delete, tr("Remove")).on_hover_text(tr("Takes the surface away with everything mounted on it")).clicked() {
                        remove = Some(face);
                    }
                });
            }
        });
        if let Some(side) = add {
            match item_surfaces::add_surface(prj, ei, id, side) {
                Ok(face) => show = Some(face),
                Err(e) => self.status = e,
            }
        }
        if let Some(face) = remove {
            item_surfaces::remove_surface(&mut prj.layout.enclosures[ei], face);
            if self.face == face {
                self.front_face(Face::Plate, false);
            }
        }
        if let Some(face) = show {
            self.front_face(face, false);
        }
    }
}

#[cfg(test)]
mod tests;
