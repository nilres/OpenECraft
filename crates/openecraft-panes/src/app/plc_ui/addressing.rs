//! Addressing the cards of a station in one run (F10.4): the start bytes, the preview and the run itself.

use super::{plc_run, Action, PlcOut};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::plc_hw::{Scheme, Station, StationKind};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The parameters of the start bytes, in the order of [`Form::starts`].
const STARTS: [&str; 4] = ["input_start", "output_start", "analog_input_start", "analog_output_start"];

#[derive(Default)]
pub(super) struct Form {
    /// Inputs, outputs, analog inputs, analog outputs; blank: none given.
    starts: [String; 4],
    remote: bool,
    /// The arguments of the preview shown, the revision of the project it was made of and the answer.
    preview: Option<(Value, u64, Value)>,
}

impl Form {
    /// The arguments of the command; none while a start byte is no number.
    fn args(&self, st: &Station) -> Option<Value> {
        let mut args = json!({ "station": st.name });
        for (key, text) in STARTS.iter().zip(&self.starts).filter(|(_, t)| !t.trim().is_empty()) {
            args[*key] = text.trim().parse::<u32>().ok()?.into();
        }
        if self.remote && st.kind == StationKind::Controller {
            args["remote"] = true.into();
        }
        Some(args)
    }
}

pub(super) fn show(session: &Session, form: &mut Form, ui: &mut egui::Ui, st: &Station, actions: &mut Vec<Action>) {
    // The addresses of these stations count from the slot.
    if st.scheme == Scheme::Rockwell || !session.prj.plc_cards.values().any(|c| c.station == st.id) {
        return;
    }
    openecraft_ui::ui_kit::card(ui, |ui| {
        egui::CollapsingHeader::new(tr("Address the station")).id_salt("plcaddressing").show(ui, |ui| {
            ui.weak(tr("The cards follow each other in the order of their racks. Points left out of addressing keep their address."));
            ui.horizontal_wrapped(|ui| {
                for (text, label) in form.starts.iter_mut().zip([tr("Inputs from byte"), tr("Outputs from byte"), tr("Analog inputs from byte"), tr("Analog outputs from byte")]) {
                    ui.label(label);
                    ui.add(openecraft_ui::ui_kit::text_field(ui, text, 50.0)).on_hover_text(tr("Empty: from the first byte the cards have now; analog cards run on with the others"));
                }
                if st.kind == StationKind::Controller {
                    ui.checkbox(&mut form.remote, tr("with the remote stations"));
                }
            });
            let args = form.args(st);
            // A preview of other start bytes, another station or an earlier state of the project is none of this one.
            if form.preview.as_ref().is_some_and(|(of, rev, _)| Some(of) != args.as_ref() || *rev != session.history.rev) {
                form.preview = None;
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(args.is_some(), egui::Button::new(tr("Preview"))).clicked() {
                    if let Some(mut args) = args.clone() {
                        args["dry_run"] = true.into();
                        actions.push(Action::AddressStation(args));
                    }
                }
                if ui.add_enabled(args.is_some(), egui::Button::new(tr("Address the cards"))).clicked() {
                    actions.extend(args.map(Action::AddressStation));
                }
            });
            if let Some((_, _, answer)) = &form.preview {
                preview(answer, ui);
            }
        });
    });
}

fn preview(answer: &Value, ui: &mut egui::Ui) {
    let rows = |key: &str| answer[key].as_array().cloned().unwrap_or_default();
    for text in rows("conflicts").iter().filter_map(Value::as_str) {
        ui.colored_label(ui.visuals().error_fg_color, text);
    }
    let points = rows("points");
    ui.label(tr_fmt!("{} addresses change, {} points keep theirs", points.len(), answer["kept"].as_u64().unwrap_or(0)));
    let byte = |v: &Value| v.as_u64().map_or_else(|| "-".to_string(), |n| n.to_string());
    egui::ScrollArea::vertical().id_salt("plcaddressing_scroll").max_height(240.0).show(ui, |ui| {
        egui::Grid::new("plcaddressing_cards").striped(true).num_columns(3).show(ui, |ui| {
            for h in [tr("Card"), tr("Input bytes"), tr("Output bytes")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for c in rows("cards") {
                ui.label(c["card"].as_str().unwrap_or_default());
                ui.label(format!("{} -> {}", byte(&c["input_before"]), byte(&c["input_after"])));
                ui.label(format!("{} -> {}", byte(&c["output_before"]), byte(&c["output_after"])));
                ui.end_row();
            }
        });
        egui::Grid::new("plcaddressing_points").striped(true).num_columns(3).show(ui, |ui| {
            for p in &points {
                let text = |key: &str| p[key].as_str().unwrap_or_default();
                ui.label(text("card"));
                ui.label(text("terminal"));
                ui.label(format!("{} -> {}", text("before"), text("after")));
                ui.end_row();
            }
        });
    });
}

/// Runs the command with `args`: a preview is kept to be shown, a run tells how many addresses it changed.
pub(super) fn run(session: &mut Session, plugins: &Plugins, form: &mut Form, mut args: Value, out: &mut PlcOut) {
    let dry = args["dry_run"] == true;
    let answer = plc_run(session, plugins, out, "address_station", args.clone());
    form.preview = None;
    let Some(answer) = answer else { return };
    if dry {
        if let Some(a) = args.as_object_mut() {
            a.remove("dry_run");
        }
        form.preview = Some((args, session.history.rev, answer));
    } else {
        out.told.push(Ok(tr_fmt!("{} addresses changed", answer["points"].as_array().map_or(0, Vec::len))));
    }
}

#[cfg(test)]
mod tests;
