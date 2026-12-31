//! The PLC address schemes of the library (F10.4): their formats, with an example while they are typed.

use super::{plc_run, Action, PlcOut};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::address_schemes::AddressScheme;
use openecraft_core::plc_hw;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Form {
    /// The scheme shown, by name; empty: a new one.
    of: String,
    scheme: AddressScheme,
}

impl Form {
    fn choose(&mut self, scheme: Option<&AddressScheme>) {
        self.scheme = scheme.cloned().unwrap_or_default();
        self.of = self.scheme.name.clone();
    }

    fn args(&self) -> Value {
        let s = &self.scheme;
        json!({ "name": s.name.trim(), "input": s.input, "output": s.output, "analog_input": s.analog_input, "analog_output": s.analog_output })
    }
}

pub(super) fn show(session: &Session, form: &mut Form, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        egui::CollapsingHeader::new(tr("PLC address schemes")).id_salt("plcschemes").show(ui, |ui| {
            let all = plc_hw::schemes::all(&session.prj);
            // One removed or renamed elsewhere, or by an undo, is no scheme to change.
            if !form.of.is_empty() && !all.iter().any(|s| s.name == form.of) {
                form.choose(None);
            }
            let title = if form.of.is_empty() { tr("New scheme") } else { &form.of };
            let mut chosen = None;
            egui::ComboBox::from_id_salt("plcschemes_of").selected_text(title).show_ui(ui, |ui| {
                if ui.selectable_label(form.of.is_empty(), tr("New scheme")).clicked() {
                    chosen = Some(None);
                }
                for s in &all {
                    if ui.selectable_label(form.of == s.name, &s.name).clicked() {
                        chosen = Some(Some(*s));
                    }
                }
            });
            if let Some(scheme) = chosen {
                form.choose(scheme);
            }
            let new = form.of.is_empty();
            let s = &mut form.scheme;
            egui::Grid::new("plcschemes_form").num_columns(2).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.add_enabled(new, openecraft_ui::ui_kit::text_field(ui, &mut s.name, 160.0));
                ui.end_row();
                for (label, field, hint) in [
                    (tr("Digital inputs"), &mut s.input, "X{point:03o}"),
                    (tr("Digital outputs"), &mut s.output, "Y{point:03o}"),
                    (tr("Analog inputs"), &mut s.analog_input, "IW{byte}"),
                    (tr("Analog outputs"), &mut s.analog_output, "QW{byte}"),
                ] {
                    ui.label(label);
                    ui.add(openecraft_ui::ui_kit::text_field(ui, field, 160.0).hint_text(hint));
                    ui.end_row();
                }
            });
            ui.weak(tr("Counters: {byte}, {bit}, {word}, {bit16} (bit of a word), {point} (all bits). {point+1} counts from 1, {bit:02} fills up with zeros, {point:o} is octal, {byte:x} hexadecimal."));
            let usable = form.scheme.check();
            match &usable {
                Ok(()) => {
                    let s = &form.scheme;
                    let of = [s.bit(true, 2, 1), s.bit(false, 2, 1), s.word(true, 2), s.word(false, 2)];
                    ui.label(tr_fmt!("Byte 2, bit 1: {}", of.into_iter().flatten().collect::<Vec<_>>().join(", ")));
                }
                // An untouched form of a new scheme has nothing to complain about yet.
                Err(_) if form.scheme == AddressScheme::default() => {}
                Err(e) => _ = ui.colored_label(ui.visuals().error_fg_color, e),
            }
            ui.horizontal(|ui| {
                let changed = session.prj.library_address_scheme(&form.of) != Some(&form.scheme);
                if ui.add_enabled(usable.is_ok() && changed, egui::Button::new(tr("Save"))).clicked() {
                    actions.push(Action::AddressScheme(form.args()));
                }
                if !new && ui.button(tr("Remove")).clicked() {
                    actions.push(Action::AddressScheme(json!({ "name": form.of, "remove": true })));
                }
            });
        });
    });
}

/// Runs the command with `args`; the scheme saved stays the one shown.
pub(super) fn run(session: &mut Session, plugins: &Plugins, form: &mut Form, args: Value, out: &mut PlcOut) {
    let Some(answer) = plc_run(session, plugins, out, "set_address_scheme", args.clone()) else { return };
    form.choose(session.prj.library_address_scheme(args["name"].as_str().unwrap_or_default()));
    if let Some(n) = answer["addresses_changed"].as_u64().filter(|n| *n > 0) {
        out.told.push(Ok(tr_fmt!("{} addresses changed", n)));
    }
}

#[cfg(test)]
mod tests;
