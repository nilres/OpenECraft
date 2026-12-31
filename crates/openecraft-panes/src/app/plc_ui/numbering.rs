//! The numbering with PLC data (F10.11): the schemes with their formats, and the run with its preview.

use super::{combo, plc_run, Action, PlcOut};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::model::plc_hw::numbering::{Beyond, Extent, Format, Group, Numbered, PointNumbering, FIELDS};
use openecraft_core::plc_numbering::{schemes, Overwrite};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Form {
    /// The scheme shown, by name; empty: a new one.
    of: String,
    scheme: PointNumbering,
    /// The page whose PLC points number; empty: all.
    page: String,
    overwrite: Overwrite,
    /// What is numbered is not marked so.
    unmarked: bool,
    /// The answer of the last dry run.
    preview: Option<Value>,
}

impl Form {
    fn choose(&mut self, scheme: Option<&PointNumbering>) {
        self.scheme = scheme.cloned().unwrap_or_default();
        self.of = self.scheme.name.clone();
        self.preview = None;
    }

    /// The arguments that save the scheme; one shown under another name than it had is renamed.
    fn args(&self) -> Value {
        let s = &self.scheme;
        let groups: Vec<Value> = s.groups.iter().map(|g| json!({ "group": g.of.key(), "extent": g.extent.key(), "format": g.format })).collect();
        let beyond: Vec<&str> = s.beyond.iter().map(|b| b.key()).collect();
        let name = if self.of.is_empty() { s.name.trim() } else { &self.of };
        json!({ "name": name, "new_name": s.name.trim(), "groups": groups, "beyond": beyond.join(",") })
    }

    fn run_args(&self, dry: bool) -> Value {
        let mut args = json!({ "scheme": self.of, "overwrite": Overwrite::KEYS[self.overwrite as usize], "mark": !self.unmarked });
        if !self.page.is_empty() {
            args["pages"] = self.page.as_str().into();
        }
        if dry {
            args["dry_run"] = true.into();
        }
        args
    }
}

pub(super) fn show(session: &Session, form: &mut Form, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.label(tr("Terminals, pins and devices connected to PLC inputs and outputs take the data of the point into their designation."));
        ui.add_space(4.0);
        scheme(session, form, ui, actions);
    });
    if !form.of.is_empty() {
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| numbering(session, form, ui, actions));
    }
}

fn scheme(session: &Session, form: &mut Form, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let all = schemes(&session.prj);
    // One removed or renamed elsewhere, or by an undo, is no scheme to change.
    if !form.of.is_empty() && !all.iter().any(|s| s.name == form.of) {
        form.choose(None);
    }
    let mut chosen = None;
    let title = if form.of.is_empty() { tr("New scheme") } else { &form.of };
    egui::ComboBox::from_id_salt("plcnumbering_of").selected_text(title).show_ui(ui, |ui| {
        if ui.selectable_label(form.of.is_empty(), tr("New scheme")).clicked() {
            chosen = Some(None);
        }
        for s in &all {
            if ui.selectable_label(form.of == s.name, &s.name).clicked() {
                chosen = Some(Some(*s));
            }
        }
    });
    if let Some(s) = chosen {
        form.choose(s);
    }
    ui.horizontal(|ui| {
        ui.label(tr("Name"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut form.scheme.name, 160.0));
    });
    groups(&mut form.scheme, ui);
    ui.horizontal(|ui| {
        ui.label(tr("A net goes on behind"));
        for &b in Beyond::ALL {
            let mut set = form.scheme.beyond.contains(&b);
            if ui.checkbox(&mut set, b.title()).changed() {
                form.scheme.beyond.retain(|x| *x != b);
                if set {
                    form.scheme.beyond.push(b);
                    form.scheme.beyond.sort_unstable();
                }
            }
        }
    });
    egui::CollapsingHeader::new(tr("Placeholders")).id_salt("plcnumbering_fields").show(ui, |ui| {
        egui::Grid::new("plcnumbering_fields_grid").num_columns(2).show(ui, |ui| {
            for (name, title) in FIELDS {
                ui.monospace(format!("{{{name}}}"));
                ui.label(tr(title));
                ui.end_row();
            }
        });
        ui.weak(tr("{byte:3} fills up with zeros; a part in square brackets is left out while a placeholder in it is empty."));
    });
    let problem = form.scheme.problem();
    let new = form.of.is_empty();
    if let Some(p) = problem.as_ref().filter(|_| !form.scheme.groups.is_empty()) {
        ui.colored_label(ui.visuals().error_fg_color, p);
    }
    ui.horizontal(|ui| {
        let changed = session.prj.library_plc_numbering_scheme(&form.of) != Some(&form.scheme);
        if ui.add_enabled(problem.is_none() && changed && !form.scheme.name.trim().is_empty(), egui::Button::new(tr("Save"))).clicked() {
            actions.push(Action::NumberingScheme(form.args()));
        }
        if !new && ui.button(tr("Remove")).clicked() {
            actions.push(Action::NumberingScheme(json!({ "name": form.of, "remove": true })));
        }
    });
}

/// The format and the extent of each kind; one without a format is not numbered.
fn groups(scheme: &mut PointNumbering, ui: &mut egui::Ui) {
    egui::Grid::new("plcnumbering_groups").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
        for h in [tr("What is numbered"), tr("Format"), tr("Extent"), tr("Example")] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for &of in Numbered::ALL {
            let mut group = scheme.group(of).cloned().unwrap_or(Group { of, ..Default::default() });
            let before = group.clone();
            ui.label(of.title());
            let hint = if of == Numbered::Devices { "{letter}{byte}.{bit}" } else { "{address}" };
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut group.format, 200.0).hint_text(hint));
            egui::ComboBox::from_id_salt(("plcnumbering_extent", of.key())).width(220.0).selected_text(group.extent.title()).show_ui(ui, |ui| {
                for &e in Extent::ALL {
                    ui.selectable_value(&mut group.extent, e, e.title());
                }
            });
            ui.label(Format::parse(&group.format, of).map(|f| f.fill(&example)).unwrap_or_default());
            ui.end_row();
            if group != before {
                scheme.groups.retain(|g| g.of != of);
                if !group.format.trim().is_empty() {
                    scheme.groups.push(group);
                    scheme.groups.sort_by_key(|g| g.of);
                }
            }
        }
    });
}

/// The fields of the point `I10.4` of the card `-A1` for the example of a format.
fn example(field: &str) -> String {
    match field {
        "address" => "I10.4",
        "bit" => "4",
        "byte" => "10",
        "identifier" => "I",
        "card" => "A1",
        "letter" => "S",
        "point" | "page" | "plc_page" => "5",
        "column" | "plc_column" => "3",
        "row" | "plc_row" => "B",
        "signal" => "DI",
        _ => "",
    }
    .into()
}

fn numbering(session: &Session, form: &mut Form, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let before = form.run_args(true);
    ui.horizontal(|ui| {
        ui.label(tr("PLC points on page"));
        let pages: Vec<String> = session.prj.pages.iter().map(|p| p.name.clone()).collect();
        combo(ui, "plcnumbering_page", &mut form.page, &pages, 90.0);
        ui.label(tr("Replace"));
        let titles = [tr("All designations"), tr("Only those numbered with PLC data"), tr("Only designations with ?")];
        egui::ComboBox::from_id_salt("plcnumbering_overwrite").width(200.0).selected_text(titles[form.overwrite as usize]).show_ui(ui, |ui| {
            for (o, title) in Overwrite::ALL.into_iter().zip(titles) {
                ui.selectable_value(&mut form.overwrite, o, title);
            }
        });
        let mut mark = !form.unmarked;
        ui.checkbox(&mut mark, tr("Mark as numbered with PLC data"));
        form.unmarked = !mark;
    });
    if form.run_args(true) != before {
        form.preview = None;
    }
    ui.horizontal(|ui| {
        // The scheme as it is saved is the one that numbers.
        let saved = session.prj.library_plc_numbering_scheme(&form.of) == Some(&form.scheme);
        if ui.add_enabled(saved, egui::Button::new(tr("Preview"))).clicked() {
            actions.push(Action::NumberPoints(form.run_args(true)));
        }
        if ui.add_enabled(saved, egui::Button::new(tr("Number with this scheme"))).clicked() {
            actions.push(Action::NumberPoints(form.run_args(false)));
        }
    });
    if let Some(v) = &form.preview {
        preview(v, ui);
    }
}

fn preview(v: &Value, ui: &mut egui::Ui) {
    let rows = |key: &str| v[key].as_array().cloned().unwrap_or_default();
    let (numbered, refused) = (rows("numbered"), rows("refused"));
    if numbered.is_empty() && refused.is_empty() {
        ui.weak(tr("No designation would change."));
        return;
    }
    egui::ScrollArea::both().id_salt("plcnumbering_preview").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("plcnumbering_rows").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Address"), tr("Device"), tr("Old"), tr("New"), tr("Page"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for r in numbered.iter().chain(&refused) {
                for key in ["address", "tag", "old", "new", "page"] {
                    ui.label(r[key].as_str().unwrap_or_default());
                }
                ui.colored_label(ui.visuals().warn_fg_color, r["reason"].as_str().unwrap_or_default());
                ui.end_row();
            }
        });
    });
}

/// Saves or removes a scheme; the one saved stays the one shown.
pub(super) fn save(session: &mut Session, plugins: &Plugins, form: &mut Form, args: Value, out: &mut PlcOut) {
    if plc_run(session, plugins, out, "set_plc_numbering", args.clone()).is_some() {
        let name = args["new_name"].as_str().or(args["name"].as_str()).filter(|_| args["remove"] != true).unwrap_or_default();
        form.choose(session.prj.library_plc_numbering_scheme(name));
    }
}

/// Numbers, or shows with `dry_run` what would change.
pub(super) fn run(session: &mut Session, plugins: &Plugins, form: &mut Form, args: Value, out: &mut PlcOut) {
    let Some(answer) = plc_run(session, plugins, out, "number_with_plc_data", args.clone()) else { return };
    let count = |key: &str| answer[key].as_array().map_or(0, Vec::len);
    if args["dry_run"] == true {
        form.preview = Some(answer);
        return;
    }
    form.preview = None;
    out.told.push(Ok(tr_fmt!("{} designations taken from PLC points", count("numbered"))));
    if count("refused") > 0 {
        out.told.push(Err(tr_fmt!("{} designations could not be given: the preview says why", count("refused"))));
    }
}

#[cfg(test)]
mod tests;
