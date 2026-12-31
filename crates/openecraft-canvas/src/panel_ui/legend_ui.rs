//! The numbers of the panel legend in the properties of an enclosure (roadmap F16.8).

use super::*;
use openecraft_core::panel::legend::{self, NumberOrder};

impl PanelUi {
    pub(super) fn legend_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) {
        egui::CollapsingHeader::new(tr("Legend numbers")).id_salt("legend").show(ui, |ui| {
            let how = &mut self.numbering;
            egui::Grid::new("plegend").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                ui.label(tr("Start value"));
                ui.add(egui::DragValue::new(&mut how.start).speed(0.1).range(1..=99_999).clamp_existing_to_range(false));
                ui.end_row();
                ui.label(tr("Step"));
                ui.add(egui::DragValue::new(&mut how.step).speed(0.1).range(1..=1000).clamp_existing_to_range(false));
                ui.end_row();
                ui.label(tr("Order"));
                egui::ComboBox::from_id_salt("legendorder").selected_text(how.order.title()).show_ui(ui, |ui| {
                    for o in NumberOrder::ALL {
                        ui.selectable_value(&mut how.order, o, o.title());
                    }
                });
                ui.end_row();
            });
            ui.checkbox(&mut how.same, tr("Same number for the same part"));
            let e = &mut prj.layout.enclosures[ei];
            let given = e.items.iter().any(|i| i.legend_number > 0);
            ui.horizontal(|ui| {
                let tip = tr("Numbers the devices, rails, cable ducts and busbars anew; the panel legend and the mounting layout pages show the numbers");
                if ui.button(tr("Number the legend")).on_hover_text(tip).clicked() {
                    self.status = tr_fmt!("Items numbered: {}", legend::renumber(e, *how));
                }
                if ui.add_enabled(given, egui::Button::new(tr("Remove the numbers"))).on_hover_text(tr("The legend counts its items again")).clicked() {
                    legend::clear(e);
                }
            });
        });
    }
}
