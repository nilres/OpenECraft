use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::io::Purpose;
use openecraft_core::properties::{self, Library};
use openecraft_core::props::{self};
pub(crate) use openecraft_panes::app::properties_ui::*;

impl App {
    pub(super) fn property_db_pane(&mut self, ui: &mut egui::Ui) {
        self.properties_ui.project = self.current;
        let ctx = &ui.ctx().clone();
        let mut action = None;
        ui.scope(|ui| {
            let st = &mut self.properties_ui;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.tab, Tab::Definitions, tr("Property definitions"));
                ui.selectable_value(&mut st.tab, Tab::Functions, tr("Function definitions"));
                ui.selectable_value(&mut st.tab, Tab::Schemes, tr("Placement schemes"));
                ui.selectable_value(&mut st.tab, Tab::Values, tr("Values"));
                ui.separator();
                if ui.button(tr("Import library…")).on_hover_text(tr("Adds user defined properties, function definitions and schemes of a property library file")).clicked() {
                    action = Some(Action::Import);
                }
                if ui.button(tr("Export library…")).on_hover_text(tr("Saves the project's own properties, function definitions and schemes for other projects")).clicked() {
                    action = Some(Action::Export);
                }
            });
            ui.separator();
            let prj = self.session.prj.legacy_mut();
            match st.tab {
                Tab::Definitions => definitions_tab(ui, prj, st, &mut action),
                Tab::Functions => functions_tab(ui, prj, st, &mut action),
                Tab::Schemes => schemes_tab(ui, prj, st, &mut action),
                Tab::Values => values_tab(ui, prj, st),
            }
        });
        match action {
            Some(Action::Import) => self.io.open(ctx, Purpose::PropertyLibrary),
            Some(Action::Export) => {
                // The values set for this project stay with it, out of the shared file.
                let json = self.session.prj.property_db.for_export().to_json();
                self.export(ctx, "properties.json".into(), (tr("OpenECraft property library"), "json"), json);
            }
            Some(Action::Reapply(name)) => {
                let n = props::reapply(self.session.prj.legacy_mut(), &name);
                self.notify(ctx, tr_fmt!("Scheme placed again at {} symbols", n));
            }
            Some(Action::Removed(n)) => self.notify(ctx, tr_fmt!("Property removed with {} values", n)),
            Some(Action::Error(e)) => self.notify(ctx, e),
            Some(Action::EditFormat(key)) => self.open_format(&key),
            Some(Action::FormatDraft) => self.open_format_of_draft(),
            None => {}
        }
    }

    pub(super) fn import_property_library(&mut self, ctx: &egui::Context, text: &str) {
        match Library::from_json(text) {
            Ok(lib) => {
                let n = properties::merge_library(self.session.prj.legacy_mut(), lib);
                self.notify(ctx, tr_fmt!("Imported {} entries of the property library", n));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
