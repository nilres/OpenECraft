//! Pre-planning window: the segment tree with the planned power, the selected
//! segment with its structure and planned devices (state against the schematic),
//! templates, page generation from page macros and the CSV / Excel exchange.

use openecraft_ui::icons::{self, Icon};
use super::App;
use crate::session::Session;
use egui::{Color32, RichText};
use openecraft_core::index::Index;
use openecraft_core::macros::{MacroKind, MacroLibrary};
use openecraft_core::preplanning::{self as pp, PlannedDevice, State};
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct PreplanningUi {
    pub open: bool,
    selected: Option<u64>,
    template: String,
    message: String,
}

fn state_color(s: State) -> Color32 {
    match s {
        State::Planned => Color32::GRAY,
        State::Engineered => crate::style::ok(),
        State::PartDiffers => crate::style::warning(),
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct PreplanningOut {
    /// Ask for a CSV / Excel file to import.
    pub import: bool,
    /// File name, filter and content to save.
    pub export: Option<(String, (&'static str, &'static str), Vec<u8>)>,
}

/// Draws the pane; `macros` are the page macros generated pages come from.
pub(super) fn preplanning_pane(session: &mut Session, st: &mut PreplanningUi, macros: &MacroLibrary, ui: &mut egui::Ui) -> PreplanningOut {
    let mut out = PreplanningOut::default();
    let (mut export, mut generate) = (None, false);
    ui.scope(|ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Segment")).on_hover_text(tr("At the top level")).clicked() {
                let n = session.prj.preplanning.segments.iter().filter(|s| s.parent == 0).count() + 1;
                st.selected = Some(pp::add_segment(session.prj.legacy_mut(), 0, &tr_fmt!("Segment {}", n)));
            }
            let sel = st.selected.filter(|id| pp::segment(&session.prj, *id).is_some());
            if ui.add_enabled_ui(sel.is_some(), |ui| icons::text_button(ui, Icon::Plus, tr("Sub-segment"))).inner.clicked() {
                if let Some(p) = sel {
                    let n = session.prj.preplanning.segments.iter().filter(|s| s.parent == p).count() + 1;
                    st.selected = Some(pp::add_segment(session.prj.legacy_mut(), p, &tr_fmt!("Segment {}", n)));
                }
            }
            if ui.add_enabled_ui(sel.is_some(), |ui| icons::text_button(ui, Icon::Delete, tr("Remove segment"))).inner.on_hover_text(tr("With everything below it")).clicked() {
                if let Some(id) = sel {
                    pp::remove_segment(session.prj.legacy_mut(), id);
                    st.selected = None;
                }
            }
            ui.separator();
            out.import = ui.button(tr("Import CSV / Excel…")).clicked();
            if ui.button(tr("Export CSV…")).clicked() {
                export = Some(false);
            }
            if ui.button(tr("Export Excel…")).clicked() {
                export = Some(true);
            }
            generate = ui.button(tr("Generate pages")).on_hover_text(tr("A schematic page per planned device with a page macro that is not in the schematic yet (selected segment, otherwise all)")).clicked();
        });
        if !st.message.is_empty() {
            ui.weak(&st.message);
        }
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                preplanning_tree(session, st, ui);
            });
            ui.separator();
            ui.vertical(|ui| preplanning_segment(session, st, macros, ui));
        });
    });
    match export {
        Some(true) => {
            let bytes = openecraft_core::xlsx::write(&[("Preplanning".into(), pp::sheet(&session.prj))]);
            out.export = Some(("preplanning.xlsx".into(), ("Excel", "xlsx"), bytes));
        }
        Some(false) => out.export = Some(("preplanning.csv".into(), ("CSV", "csv"), pp::csv(&session.prj).into_bytes())),
        None => {}
    }
    if generate {
        let roots: Vec<u64> = match st.selected.filter(|id| pp::segment(&session.prj, *id).is_some()) {
            Some(id) => vec![id],
            None => session.prj.preplanning.segments.iter().filter(|s| s.parent == 0).map(|s| s.id).collect(),
        };
        let (mut pages, mut missing) = (Vec::new(), Vec::new());
        for r in roots {
            let (p, m) = pp::generate(session.prj.legacy_mut(), r, macros);
            pages.extend(p);
            missing.extend(m);
        }
        st.message = if missing.is_empty() {
            tr_fmt!("{} pages generated", pages.len())
        } else {
            tr_fmt!("{} pages generated; page macros not found: {}", pages.len(), missing.join(", "))
        };
    }
    out
}

fn preplanning_tree(session: &Session, st: &mut PreplanningUi, ui: &mut egui::Ui) {
    ui.label(RichText::new(tr("Segments")).strong());
    egui::ScrollArea::vertical().id_salt("pp_tree").max_height(400.0).show(ui, |ui| {
        let rows: Vec<(usize, u64, String, f32, usize)> =
            pp::tree(&session.prj).into_iter().map(|(d, s)| (d, s.id, s.name.clone(), pp::power(&session.prj, s.id), s.devices.len())).collect();
        if rows.is_empty() {
            ui.weak(tr("No segments yet: add one, or import a CSV / Excel file."));
        }
        for (depth, id, name, power, n) in rows {
            ui.horizontal(|ui| {
                ui.add_space(16.0 * depth as f32);
                let text = if power > 0.0 { format!("{name}   ({n} · {power:.1} kW)") } else { format!("{name}   ({n})") };
                if ui.selectable_label(st.selected == Some(id), text).clicked() {
                    st.selected = Some(id);
                }
            });
        }
    });
}

fn preplanning_segment(session: &mut Session, st: &mut PreplanningUi, macros: &MacroLibrary, ui: &mut egui::Ui) {
    let Some(id) = st.selected.filter(|id| pp::segment(&session.prj, *id).is_some()) else {
        ui.weak(tr("Select a segment."));
        return;
    };
    let idx = Index::build(&session.prj);
    let page_macros: Vec<String> = macros.macros.iter().filter(|m| m.kind == MacroKind::Page).map(|m| m.name.clone()).collect();
    let prj = &session.prj;
    let tags: Vec<(String, State)> = pp::segment(prj, id)
        .map(|s| {
            s.devices
                .iter()
                .map(|d| {
                    let t = pp::full_tag(prj, id, d);
                    let st = pp::state(prj, &idx, &t, d);
                    (t, st)
                })
                .collect()
        })
        .unwrap_or_default();
    let path = pp::path(&session.prj, id);
    let (inh_f, inh_l) = pp::structure(&session.prj, id);
    let Some(s) = pp::segment_mut(session.prj.legacy_mut(), id) else { return };
    ui.label(RichText::new(path).strong());
    egui::Grid::new("pp_seg").num_columns(2).show(ui, |ui| {
        ui.label(tr("Name"));
        let mut name = s.name.clone();
        if ui.text_edit_singleline(&mut name).changed() && !name.contains(pp::PATH_SEP) && !name.trim().is_empty() {
            s.name = name;
        }
        ui.end_row();
        ui.label(tr("Description"));
        ui.text_edit_singleline(&mut s.description);
        ui.end_row();
        ui.label(tr("Function (=)"));
        ui.add(egui::TextEdit::singleline(&mut s.function).hint_text(inh_f));
        ui.end_row();
        ui.label(tr("Location (+)"));
        ui.add(egui::TextEdit::singleline(&mut s.location).hint_text(inh_l));
        ui.end_row();
    });
    ui.separator();
    let mut remove = None;
    egui::ScrollArea::both().id_salt("pp_devices").max_height(260.0).show(ui, |ui| {
        egui::Grid::new("pp_dev").striped(true).num_columns(9).spacing([6.0, 3.0]).show(ui, |ui| {
            for h in [tr("Tag"), tr("Kind"), tr("Description"), tr("kW"), tr("Voltage"), tr("Part"), tr("Page macro"), tr("State"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, d) in s.devices.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut d.tag).desired_width(60.0).font(egui::TextStyle::Monospace));
                ui.add(egui::TextEdit::singleline(&mut d.kind).desired_width(70.0));
                ui.add(egui::TextEdit::singleline(&mut d.description).desired_width(120.0));
                ui.add(egui::DragValue::new(&mut d.power).speed(0.1).range(0.0..=100000.0).clamp_existing_to_range(false));
                ui.add(egui::TextEdit::singleline(&mut d.voltage).desired_width(55.0));
                ui.add(egui::TextEdit::singleline(&mut d.part).desired_width(90.0));
                egui::ComboBox::from_id_salt(("pp_macro", i)).width(110.0).selected_text(d.macro_name.as_str()).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.macro_name, String::new(), "–");
                    for m in &page_macros {
                        ui.selectable_value(&mut d.macro_name, m.clone(), m);
                    }
                });
                match tags.get(i) {
                    Some((t, st)) => ui.label(RichText::new(st.title()).color(state_color(*st))).on_hover_text(t),
                    None => ui.label(""),
                };
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    });
    if let Some(i) = remove {
        s.devices.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Device")).clicked() {
        let n = s.devices.len() + 1;
        s.devices.push(PlannedDevice { tag: format!("-M{n}"), ..Default::default() });
    }
    ui.separator();
    let templates: Vec<String> = session.prj.preplanning.templates.iter().map(|t| t.name.clone()).collect();
    let (mut apply, mut save) = (false, false);
    ui.horizontal(|ui| {
        ui.label(tr("Template"));
        egui::ComboBox::from_id_salt("pp_template").selected_text(st.template.as_str()).show_ui(ui, |ui| {
            for t in &templates {
                ui.selectable_value(&mut st.template, t.clone(), t);
            }
        });
        apply = ui.add_enabled(templates.contains(&st.template), egui::Button::new(tr("Apply"))).clicked();
        ui.add(egui::TextEdit::singleline(&mut st.template).desired_width(120.0).hint_text(tr("name")));
        save = ui.add_enabled(!st.template.trim().is_empty(), egui::Button::new(tr("Save as template"))).clicked();
    });
    let name = st.template.clone();
    if apply {
        match pp::apply_template(session.prj.legacy_mut(), id, &name) {
            Ok(n) => st.message = tr_fmt!("{} devices added", n),
            Err(e) => st.message = e,
        }
    }
    if save {
        let _ = pp::save_template(session.prj.legacy_mut(), id, &name);
    }
}

impl App {
    pub(super) fn import_preplanning(&mut self, ctx: &egui::Context, bytes: &[u8]) {
        let rows = if bytes.starts_with(b"PK") {
            match openecraft_core::xlsx::read(bytes) {
                Ok(sheets) => sheets.into_iter().next().map(|(_, r)| r).unwrap_or_default(),
                Err(e) => return self.notify_error(ctx, e),
            }
        } else {
            openecraft_core::xlsx::rows_of_csv(String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}'))
        };
        match pp::import_rows(self.session.prj.legacy_mut(), &rows) {
            Ok((s, a, u)) => self.notify(ctx, tr_fmt!("{} segments created, {} devices added, {} updated", s, a, u)),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
