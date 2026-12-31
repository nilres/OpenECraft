//! The handle of a group of items (roadmap F16.4) in the editor: a whole group selected is dragged by it onto
//! mounting points, and the properties choose it and move the group by its coordinates.

use super::pairs_ui::handle_title;
use openecraft_core::model::panel::ConstraintRef;
use openecraft_core::panel::group_handle::{self, Goal};
use openecraft_core::panel::{self, Enclosure, PanelItem};
use openecraft_core::parts::Part;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// The group whose items, with what is mounted on them, are all that is selected.
fn whole_group(e: &Enclosure, selection: &BTreeSet<u64>) -> Option<u64> {
    let group = selection.iter().find_map(|id| e.item(*id).map(|i| i.group).filter(|g| *g != 0))?;
    let members = panel::group_members(e, group);
    let moved = panel::mounted_items(e, &members);
    (members.iter().all(|id| selection.contains(id)) && selection.iter().all(|id| moved.contains(id))).then_some(group)
}

/// The selected group as a drag takes it: what stands for it and its handle.
pub(super) fn taken(e: &Enclosure, parts: &[Part], selection: &BTreeSet<u64>) -> Option<(u64, PanelItem, String)> {
    if selection.len() < 2 {
        return None;
    }
    let group = whole_group(e, selection)?;
    let (item, handle) = group_handle::held(e, parts, group)?;
    Some((group, item, handle))
}

fn title(e: &Enclosure, r: &ConstraintRef) -> String {
    let point = handle_title(&r.point);
    if r.item == 0 { tr_fmt!("Whole assembly: {}", point) } else { format!("{}: {point}", panel::item_name(e, r.item)) }
}

/// The handle of the selected group and where it is.
pub(super) fn rows(ui: &mut egui::Ui, e: &mut Enclosure, parts: &[Part], sel: &[u64]) {
    let Some(group) = whole_group(e, &sel.iter().copied().collect()) else { return };
    let (Some(now), Some(at)) = (group_handle::current(e, parts, group), group_handle::place(e, parts, group)) else { return };
    let mut chosen = None;
    let mut to = [at[0], at[1]];
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Handle"));
        let r = egui::ComboBox::from_id_salt("group_handle").selected_text(title(e, &now)).show_ui(ui, |ui| {
            for r in group_handle::choices(e, parts, group) {
                if ui.selectable_label(r == now, title(e, &r)).clicked() {
                    chosen = Some(r);
                }
            }
        });
        r.response.on_hover_text(tr("The point the assembly is moved by: dragged near a mounting point it goes onto that"));
        for (label, v) in ["X", "Y"].into_iter().zip(&mut to) {
            ui.label(label);
            ui.add(egui::DragValue::new(v).speed(1.0).max_decimals(1).suffix(" mm"));
        }
    });
    // Neither fails: the choices are the group's own, and it is on one surface.
    if let Some(r) = chosen {
        let _ = group_handle::choose(e, parts, group, r);
    } else if to != [at[0], at[1]] {
        let _ = group_handle::move_to(e, parts, group, Goal::At(to));
    }
}

#[cfg(test)]
mod tests;
