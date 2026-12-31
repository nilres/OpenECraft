//! The Generate functions dialog (roadmap F11.3): the numbering pattern with the functions it gives. The run itself is
//! the command `generate_functions`.

use openecraft_core::function_gen;
use openecraft_core::model::Project;
use openecraft_core::parts::FnKind;
use openecraft_core::unplaced::symbol_for;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The most functions the dialog lists.
const LISTED: usize = 30;

/// Terminals, plug pins and PLC points are generated with their strip, plug or card.
fn offered(k: FnKind) -> bool {
    !matches!(k, FnKind::Terminal | FnKind::PlugPin | FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput) && symbol_for(k).is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenerateFunctions {
    /// The tag typed.
    pub device: String,
    pub kind: FnKind,
    pub designations: String,
}

impl GenerateFunctions {
    pub fn new(tag: &str) -> GenerateFunctions {
        GenerateFunctions { device: tag.to_string(), kind: FnKind::No, designations: String::new() }
    }

    fn symbol(&self) -> &'static str {
        symbol_for(self.kind).unwrap_or_default()
    }

    /// The arguments of `generate_functions` for these settings.
    fn args(&self) -> Value {
        json!({ "tag": self.device.trim(), "symbol": self.symbol(), "designations": self.designations })
    }

    /// The contents of the dialog; gives the arguments of the command when it is to run.
    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project) -> Option<Value> {
        ui.label(tr("New functions of a device, to be placed from the Unplaced pane later"));
        ui.add_space(4.0);
        egui::Grid::new("generate_functions").num_columns(2).show(ui, |ui| {
            ui.label(tr("Device tag"));
            ui.text_edit_singleline(&mut self.device).on_hover_text(tr("A tag no device has yet makes a new one"));
            ui.end_row();
            ui.label(tr("Function"));
            egui::ComboBox::from_id_salt("generate_function_kind").selected_text(tr(self.kind.title())).show_ui(ui, |ui| {
                for k in FnKind::ALL.into_iter().filter(|k| offered(*k)) {
                    ui.selectable_value(&mut self.kind, k, tr(k.title()));
                }
            });
            ui.end_row();
            ui.label(tr("Connection points"));
            let hint = tr("Those of the first function, separated by commas: 13, 14. A range at the end goes on: 13, 14, 23-44 gives four contacts, 1-6 three.");
            ui.add(egui::TextEdit::singleline(&mut self.designations).hint_text("13, 14, 23-44")).on_hover_text(hint);
            ui.end_row();
        });
        ui.separator();
        let empty = self.designations.trim().is_empty();
        let plan = function_gen::plan(prj, self.device.trim(), self.symbol(), &self.designations);
        match &plan {
            // Nothing is wrong before something is typed.
            Err(problem) if empty => {
                ui.weak(problem);
            }
            Err(problem) => {
                ui.colored_label(crate::style::error(), problem);
            }
            Ok(functions) => {
                ui.label(tr_fmt!("{} functions:", functions.len()));
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    for pins in functions.iter().take(LISTED) {
                        ui.monospace(pins.join(" / "));
                    }
                    if functions.len() > LISTED {
                        ui.weak("…");
                    }
                });
            }
        }
        let run = ui.add_enabled(plan.is_ok(), egui::Button::new(tr("Generate"))).clicked();
        run.then(|| self.args())
    }
}

#[cfg(test)]
mod tests;
