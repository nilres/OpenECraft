//! Cross reference settings: format, structure, interruption points, contact images.

use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::model::{InterruptionMode, XrefPage, XrefStructure, DEFAULT_INTERRUPTION_TEXT};
use openecraft_core::references;
use egui::RichText;

pub fn structure_title(s: XrefStructure) -> &'static str {
    match s {
        XrefStructure::Different => tr("When it differs from the page"),
        XrefStructure::Always => tr("Always"),
        XrefStructure::Never => tr("Never"),
    }
}

pub fn page_title(p: XrefPage) -> &'static str {
    match p {
        XrefPage::Full => tr("Full page name"),
        XrefPage::LocalInSection => tr("Number within the section if the target is in the same section"),
    }
}

pub fn interruption_title(m: InterruptionMode) -> &'static str {
    match m {
        InterruptionMode::All => tr("All other points of the name"),
        InterruptionMode::Star => tr("Star: the first point refers to all, the others to it"),
        InterruptionMode::Pairs => tr("Pairs in schematic order (1-2, 3-4 …)"),
        InterruptionMode::Chain => tr("Chain: outgoing points to the next page, incoming points to the previous one"),
    }
}

impl App {
    pub(super) fn xref_body(&mut self, ui: &mut egui::Ui) {
        let x = &mut self.session.prj.xref;
        ui.scope(|ui| {
            egui::Grid::new("xref").num_columns(2).show(ui, |ui| {
                ui.label(tr("Prefix"));
                ui.add(egui::TextEdit::singleline(&mut x.prefix).desired_width(40.0));
                ui.end_row();
                ui.label(tr("Separator"));
                ui.add(egui::TextEdit::singleline(&mut x.separator).desired_width(40.0));
                ui.end_row();
                ui.label(tr("Row"));
                ui.checkbox(&mut x.row, tr("Show the row after the column"));
                ui.end_row();
            });
            let sample = format!("{}3{}4{}", x.prefix, x.separator, if x.row { format!("{}B", x.separator) } else { String::new() });
            ui.label(RichText::new(tr_fmt!("Example: {}", sample)).monospace());
            ui.separator();
            ui.label(RichText::new(tr("Structure of the target page")).strong());
            for s in [XrefStructure::Different, XrefStructure::Always, XrefStructure::Never] {
                ui.radio_value(&mut x.structure, s, structure_title(s));
            }
            ui.separator();
            ui.label(RichText::new(tr("Page of the target")).strong());
            for p in [XrefPage::Full, XrefPage::LocalInSection] {
                ui.radio_value(&mut x.page, p, page_title(p));
            }
            ui.separator();
            ui.label(RichText::new(tr("Default for new projects")).strong())
                .on_hover_text(tr("User setting: the page of the target in projects created with New project"));
            egui::ComboBox::from_id_salt("xref_page_default").selected_text(page_title(self.shell.xref_page)).show_ui(ui, |ui| {
                for p in [XrefPage::Full, XrefPage::LocalInSection] {
                    ui.selectable_value(&mut self.shell.xref_page, p, page_title(p));
                }
            });
            ui.separator();
            ui.label(RichText::new(tr("Interruption points refer to")).strong());
            for m in [InterruptionMode::All, InterruptionMode::Star, InterruptionMode::Pairs, InterruptionMode::Chain] {
                ui.radio_value(&mut x.interruptions, m, interruption_title(m));
            }
            ui.horizontal(|ui| {
                ui.label(tr("Cross reference text"));
                ui.add(egui::TextEdit::singleline(&mut x.interruption_text).desired_width(220.0))
                    .on_hover_text(tr("An interruption point can have its own in its property Cross reference text"));
            });
            ui.label(RichText::new(tr("Placeholders: {ref}, {page}, {column}, {device}, {device.short}, {pin}, {label}")).small());
            let reference = format!("{}3{}2", x.prefix, x.separator);
            let sample = |name: &str| {
                Some(match name {
                    "ref" => format!("=DIS+C1{reference}"),
                    "page" => "3".into(),
                    "column" => "2".into(),
                    "device" => "=SUP+C1-XD1".into(),
                    "device.short" => "-XD1".into(),
                    "pin" => "1".into(),
                    "label" => "L+".into(),
                    _ => return None,
                })
            };
            let pattern = if x.interruption_text.trim().is_empty() { DEFAULT_INTERRUPTION_TEXT } else { x.interruption_text.as_str() };
            ui.label(RichText::new(tr_fmt!("Example: {}", references::fill(pattern, sample))).monospace());
            ui.separator();
            let mut image = !x.hide_contact_image;
            if ui.checkbox(&mut image, tr("Contact image below coils")).changed() {
                x.hide_contact_image = !image;
            }
        });
    }
}
