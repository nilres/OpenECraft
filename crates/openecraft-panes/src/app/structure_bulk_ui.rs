//! Edits of many structure identifiers at once in the structure management: find and replace,
//! upper case and rows pasted from a spreadsheet, with what they change shown before.

use super::structure_ui::Step;
use openecraft_core::model::Project;
use openecraft_core::structure::Aspect;
use openecraft_core::structure_edit::{self, Change, Edit};
use openecraft_i18n::{tr, tr_fmt};
use egui::RichText;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Replace,
    UpperCase,
    Paste,
}

/// What is typed in the section.
pub struct BulkUi {
    pub mode: Mode,
    /// The aspect to edit; none: all of them.
    pub aspect: Option<Aspect>,
    pub find: String,
    pub with: String,
    pub match_case: bool,
    pub designations: bool,
    pub descriptions: bool,
    /// Identifiers that get the text of another one become one with it.
    pub merge: bool,
    pub paste_aspect: Aspect,
    pub rows: String,
}

impl Default for BulkUi {
    fn default() -> Self {
        BulkUi { mode: Mode::Replace, aspect: None, find: String::new(), with: String::new(), match_case: false, designations: true, descriptions: true, merge: false, paste_aspect: Aspect::Function, rows: String::new() }
    }
}

impl BulkUi {
    /// The edit chosen; none: nothing to find is typed yet.
    pub fn edit(&self) -> Option<Edit> {
        match self.mode {
            Mode::Replace if self.find.is_empty() => None,
            Mode::Replace => Some(Edit::Replace { find: self.find.clone(), with: self.with.clone(), match_case: self.match_case, designations: self.designations, descriptions: self.descriptions }),
            Mode::UpperCase => Some(Edit::UpperCase),
            Mode::Paste => None,
        }
    }

    /// Whether the changes can be made: there are some, all are valid and those that join two identifiers are allowed.
    pub fn ready(&self, changes: &[Change]) -> bool {
        !changes.is_empty() && changes.iter().all(|c| c.error.is_none() && (self.merge || !c.joins))
    }
}

/// Draws the section; gives the step of its button.
pub fn bulk_section(ui: &mut egui::Ui, prj: &Project, st: &mut BulkUi) -> Option<Step> {
    egui::CollapsingHeader::new(tr("Edit several identifiers")).id_salt("structure_bulk").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (mode, text) in [(Mode::Replace, tr("Find and replace")), (Mode::UpperCase, tr("Upper case")), (Mode::Paste, tr("Paste rows"))] {
                ui.selectable_value(&mut st.mode, mode, text);
            }
        });
        if st.mode == Mode::Paste { paste(ui, prj, st) } else { change(ui, prj, st) }
    })
    .body_returned
    .flatten()
}

fn aspect_text(a: Aspect) -> String {
    format!("{} {}", a.prefix(), a.title())
}

fn change(ui: &mut egui::Ui, prj: &Project, st: &mut BulkUi) -> Option<Step> {
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("structure_bulk_aspect").selected_text(st.aspect.map_or_else(|| tr("All aspects").to_string(), aspect_text)).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.aspect, None, tr("All aspects"));
            for a in Aspect::ALL {
                ui.selectable_value(&mut st.aspect, Some(a), aspect_text(a));
            }
        });
        if st.mode == Mode::Replace {
            ui.add(egui::TextEdit::singleline(&mut st.find).hint_text(tr("Find")).desired_width(110.0));
            ui.add(egui::TextEdit::singleline(&mut st.with).hint_text(tr("Replace with")).desired_width(110.0));
            ui.checkbox(&mut st.match_case, tr("Match case"));
            ui.checkbox(&mut st.designations, tr("Identifiers")).on_hover_text(tr("Of an identifier only the text of its own level is searched"));
            ui.checkbox(&mut st.descriptions, tr("Descriptions"));
        }
    });
    let edit = st.edit()?;
    let changes = structure_edit::plan(prj, st.aspect, &edit);
    if changes.is_empty() {
        ui.weak(tr("Nothing to change"));
        return None;
    }
    egui::ScrollArea::both().id_salt("structure_bulk_changes").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("structure_bulk_grid").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong(tr("Identifier"));
            ui.strong(tr("New identifier"));
            ui.strong(tr("Description"));
            ui.end_row();
            for c in &changes {
                ui.label(RichText::new(c.aspect.format(&c.from)).monospace());
                let to = RichText::new(c.aspect.format(&c.to)).monospace();
                match &c.error {
                    Some(e) => ui.colored_label(crate::style::error(), to).on_hover_text(e),
                    None if c.joins => ui.colored_label(crate::style::lock(), to).on_hover_text(tr("Another identifier has this text: both become one")),
                    None if c.to != c.from => ui.label(to),
                    None => ui.weak("–"),
                };
                if c.new_description == c.description { ui.weak(&c.description) } else { ui.label(&c.new_description).on_hover_text(&c.description) };
                ui.end_row();
            }
        });
        // Else the area cuts the last row.
        ui.add_space(4.0);
    });
    if let Some(e) = changes.iter().find_map(|c| c.error.as_ref()) {
        ui.colored_label(crate::style::error(), e);
    }
    if changes.iter().any(|c| c.joins) {
        ui.checkbox(&mut st.merge, tr("Join identifiers that get the same text"));
    }
    let ready = st.ready(&changes);
    ui.add_enabled(ready, egui::Button::new(tr("Change the identifiers"))).clicked().then_some(Step::Bulk(st.aspect, edit, st.merge))
}

fn paste(ui: &mut egui::Ui, prj: &Project, st: &mut BulkUi) -> Option<Step> {
    ui.weak(tr("Rows copied from a spreadsheet: the identifier in the first column, its description in the second"));
    egui::ComboBox::from_id_salt("structure_paste_aspect").selected_text(aspect_text(st.paste_aspect)).show_ui(ui, |ui| {
        for a in Aspect::ALL {
            ui.selectable_value(&mut st.paste_aspect, a, aspect_text(a));
        }
    });
    ui.add(egui::TextEdit::multiline(&mut st.rows).desired_rows(4).desired_width(f32::INFINITY));
    if st.rows.trim().is_empty() {
        return None;
    }
    let rows = match structure_edit::rows(prj, st.paste_aspect, &st.rows) {
        Ok(rows) => rows,
        Err(e) => {
            ui.colored_label(crate::style::error(), e);
            return None;
        }
    };
    let known = rows.iter().filter(|(id, _)| prj.structures.entry(st.paste_aspect, id).is_some()).count();
    ui.label(tr_fmt!("{} new identifiers, {} defined already", rows.len() - known, known));
    ui.add_enabled(!rows.is_empty(), egui::Button::new(tr("Define the rows"))).clicked().then(|| Step::Paste(st.paste_aspect, std::mem::take(&mut st.rows)))
}

#[cfg(test)]
mod tests;
