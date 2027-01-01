//! Edits of many structure identifiers at once in the structure management: find and replace, upper case and rows
//! pasted from a spreadsheet, with a preview of what they change.

use super::remote_ui::kept;
use super::stale_list;
use super::structure_ui::Step;
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::Project;
use openecraft_core::structure::Aspect;
use openecraft_core::structure_edit::{self, Change, Edit};
use openecraft_i18n::{lang, tr, tr_fmt, Lang};
use openecraft_ui::table::{Column, Table};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Replace,
    UpperCase,
    Paste,
}

/// What is typed in the section, and its preview.
pub struct BulkUi {
    pub mode: Mode,
    /// The aspect to edit; none: all of them.
    pub aspect: Option<Aspect>,
    pub find: String,
    pub with: String,
    pub match_case: bool,
    pub identifiers: bool,
    pub descriptions: bool,
    /// Identifiers that get the same text become one.
    pub merge: bool,
    pub paste_aspect: Aspect,
    pub rows: String,
    preview: Option<Preview>,
}

impl Default for BulkUi {
    fn default() -> Self {
        BulkUi { mode: Mode::Replace, aspect: None, find: String::new(), with: String::new(), match_case: false, identifiers: true, descriptions: true, merge: false, paste_aspect: Aspect::Function, rows: String::new(), preview: None }
    }
}

/// What an edit changes in a state of the project: made once for it, not in every frame.
struct Preview {
    generation: u64,
    lang: Lang,
    edit: Edit,
    sections: Vec<Arc<ReadOnly>>,
    changes: Result<Vec<Change>, String>,
    /// Why a working section does not let it be made.
    kept: Option<String>,
}

/// An edit with the changes its preview showed.
#[derive(Clone)]
pub struct Bulk {
    pub edit: Edit,
    pub changes: Vec<Change>,
    pub merge: bool,
}

impl Bulk {
    /// Makes the changes shown; refused when the edit changes something else by now. Gives the number of pages and
    /// devices renamed.
    pub fn run(&self, prj: &mut Project) -> Result<usize, String> {
        if structure_edit::plan(prj, &self.edit)? != self.changes {
            return Err(stale_list().into());
        }
        structure_edit::apply(prj, &self.changes, self.merge)
    }
}

impl BulkUi {
    /// The edit chosen; none: nothing to find or to paste is typed yet.
    pub fn edit(&self) -> Option<Edit> {
        match self.mode {
            Mode::Replace if self.find.is_empty() => None,
            Mode::Replace => Some(Edit::Replace { aspect: self.aspect, find: self.find.clone(), with: self.with.clone(), match_case: self.match_case, identifiers: self.identifiers, descriptions: self.descriptions }),
            Mode::UpperCase => Some(Edit::UpperCase(self.aspect)),
            Mode::Paste if self.rows.trim().is_empty() => None,
            Mode::Paste => Some(Edit::Paste(self.paste_aspect, self.rows.clone())),
        }
    }

    /// Makes the preview of `edit` unless it is there already.
    fn look(&mut self, session: &Session, sections: &[Arc<ReadOnly>], edit: Edit) {
        let (generation, lang) = (session.prj.generation(), lang());
        let same_sections = |p: &Preview| p.sections.len() == sections.len() && p.sections.iter().zip(sections).all(|(a, b)| Arc::ptr_eq(a, b));
        if self.preview.as_ref().is_some_and(|p| p.generation == generation && p.lang == lang && p.edit == edit && same_sections(p)) {
            return;
        }
        if self.preview.as_ref().is_none_or(|p| p.edit != edit) {
            // The leave to join was given for the identifiers shown.
            self.merge = false;
        }
        let changes = structure_edit::plan(&session.prj, &edit);
        let kept = changes.as_ref().ok().and_then(|c| kept_by(&session.prj, sections, c));
        self.preview = Some(Preview { generation, lang, edit, sections: sections.to_vec(), changes, kept });
    }
}

/// The command that makes `edit`, the name of its undo step.
pub fn bulk_step(edit: &Edit) -> &'static str {
    match edit {
        Edit::Replace { .. } => "replace_in_structure",
        Edit::UpperCase(_) => "upper_case_structure",
        Edit::Paste(..) => "paste_structure",
    }
}

/// Why one of `sections` keeps a page or a device the changes reach.
fn kept_by(prj: &Project, sections: &[Arc<ReadOnly>], changes: &[Change]) -> Option<String> {
    if sections.is_empty() {
        return None;
    }
    let reach = structure_edit::reach(prj, changes);
    let page = kept(sections, |l| reach.pages.iter().find_map(|id| l.page(*id)));
    page.or_else(|| kept(sections, |l| reach.devices.keys().find_map(|tag| l.name(tag).or_else(|| l.cable_name(tag))))).map(str::to_string)
}

/// Whether the changes can be made: there are some, all are valid and those that join two identifiers are allowed.
fn ready(changes: &[Change], merge: bool) -> bool {
    !changes.is_empty() && changes.iter().all(|c| c.error.is_none() && (merge || !c.joins))
}

/// Why `command` cannot run at all.
pub fn refusal(plugins: &Plugins, command: &str, view_only: bool) -> Option<String> {
    match plugins.command(command) {
        _ if view_only => Some(tr("Read only").to_string()),
        None => Some(tr_fmt!("The plugin {} is switched off", tr("Structure"))),
        Some(c) => plugins.missing_right(c).map(openecraft_core::collab::needs),
    }
}

/// Draws the section; gives the step of its button. `sections`: the working sections that keep pages and devices.
pub fn bulk_section(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, st: &mut BulkUi, view_only: bool, sections: &[Arc<ReadOnly>]) -> Option<Step> {
    egui::CollapsingHeader::new(tr("Edit several identifiers"))
        .id_salt("structure_bulk")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (mode, text) in [(Mode::Replace, tr("Find and replace")), (Mode::UpperCase, tr("Upper case")), (Mode::Paste, tr("Paste rows"))] {
                    ui.selectable_value(&mut st.mode, mode, text);
                }
            });
            fields(ui, st);
            let edit = st.edit()?;
            let button = if st.mode == Mode::Paste { tr("Define the rows") } else { tr("Change the identifiers") };
            let refusal = refusal(plugins, bulk_step(&edit), view_only);
            st.look(session, sections, edit);
            let BulkUi { preview, merge, .. } = st;
            let preview = preview.as_ref()?;
            let changes = match &preview.changes {
                Err(e) => {
                    ui.colored_label(crate::style::error(), e);
                    return None;
                }
                Ok(changes) if changes.is_empty() => {
                    ui.weak(tr("Nothing to change"));
                    return None;
                }
                Ok(changes) => changes,
            };
            change_table(ui, changes);
            if let Some(e) = changes.iter().find_map(|c| c.error.as_ref()) {
                ui.colored_label(crate::style::error(), e);
            }
            if changes.iter().any(|c| c.joins) {
                ui.checkbox(merge, tr("Join identifiers that get the same text"));
            }
            let why = refusal.as_ref().or(preview.kept.as_ref());
            if let Some(why) = why {
                ui.colored_label(crate::style::lock(), why);
            }
            let clicked = ui.add_enabled(why.is_none() && ready(changes, *merge), egui::Button::new(button)).clicked();
            clicked.then(|| Step::Bulk(Bulk { edit: preview.edit.clone(), changes: changes.clone(), merge: *merge }))
        })
        .body_returned
        .flatten()
}

fn aspect_text(a: Aspect) -> String {
    format!("{} {}", a.prefix(), a.title())
}

/// What is typed and chosen for the mode.
fn fields(ui: &mut egui::Ui, st: &mut BulkUi) {
    if st.mode == Mode::Paste {
        ui.weak(tr("Rows copied from a spreadsheet: the identifier in the first column, its description in the second"));
        egui::ComboBox::from_id_salt("structure_paste_aspect").selected_text(aspect_text(st.paste_aspect)).show_ui(ui, |ui| {
            for a in Aspect::ALL {
                ui.selectable_value(&mut st.paste_aspect, a, aspect_text(a));
            }
        });
        egui::ScrollArea::vertical().id_salt("structure_paste_rows").max_height(120.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut st.rows).desired_rows(4).desired_width(f32::INFINITY));
        });
        return;
    }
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
            ui.checkbox(&mut st.identifiers, tr("Identifiers")).on_hover_text(tr("Of an identifier only the text of its own level is searched"));
            ui.checkbox(&mut st.descriptions, tr("Descriptions"));
        }
    });
}

/// The changes as a table; only the rows in sight are made.
fn change_table(ui: &mut egui::Ui, changes: &[Change]) {
    let cell = |c: &Change, col: usize| match col {
        0 => c.aspect.format(&c.from),
        1 if c.new || c.to != c.from => c.aspect.format(&c.to),
        1 => String::new(),
        _ => c.new_description.clone(),
    };
    let cols = [Column::new("from", tr("Identifier")), Column::new("to", tr("New identifier")), Column::new("description", tr("Description"))];
    let mut table = Table::new(ui, "structure_bulk_grid", &cols).max_height(180.0);
    let sample = |col: usize| -> Vec<String> { changes.iter().take(500).map(|c| cell(c, col)).collect() };
    if table.fit_all_requested() {
        let samples = [sample(0), sample(1), sample(2)];
        table.fit_all_content(ui, |col| samples.get(col).into_iter().flatten().map(String::as_str));
    } else if let Some(col) = table.auto_size_column() {
        let sample = sample(col);
        table.fit_content(ui, col, sample.iter().map(String::as_str));
    }
    let mut order: Vec<usize> = (0..changes.len()).collect();
    if let Some(sort) = table.sort() {
        let keys: Vec<String> = changes.iter().map(|c| cell(c, sort.column)).collect();
        order.sort_by(|&a, &b| sort.compare(&keys[a], &keys[b]));
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let c = &changes[order[row.index()]];
        row.col(|ui| {
            let from = cell(c, 0);
            ui.add(egui::Label::new(RichText::new(&from).monospace()).truncate()).on_hover_text(from);
        });
        row.col(|ui| {
            let to = cell(c, 1);
            let text = RichText::new(&to).monospace();
            let (text, why) = match &c.error {
                Some(e) => (text.color(crate::style::error()), Some(e.as_str())),
                None if c.joins => (text.color(crate::style::lock()), Some(tr("Another identifier has this text: both become one"))),
                None => (text, None),
            };
            let shown = ui.add(egui::Label::new(text).truncate());
            if !to.is_empty() {
                shown.on_hover_text(why.map_or_else(|| to.clone(), |why| format!("{to}\n{why}")));
            }
        });
        row.col(|ui| {
            let changed = c.new_description != c.description;
            let text = RichText::new(&c.new_description);
            let shown = ui.add(egui::Label::new(if changed { text } else { text.weak() }).truncate());
            if changed && !c.description.is_empty() {
                shown.on_hover_text(format!("{}\n{}", c.description, c.new_description));
            } else if !c.new_description.is_empty() {
                shown.on_hover_text(&c.new_description);
            }
        });
    });
}

#[cfg(test)]
mod tests;
