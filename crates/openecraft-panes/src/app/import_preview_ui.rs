//! Import preview (roadmap 3.22): what importing a file of another system into the open
//! project would change, row by row with a tick each (`openecraft_core::interchange`);
//! the ticked rows are applied as one undo step. The file is read once per value of the
//! parameters of the import; when the project changes only the matching is made again,
//! so the preview never shows an older state.

use super::edit_copy;
use crate::session::Session;
use egui::{Color32, RichText};
use openecraft_api::params::text;
use openecraft_api::{Args, Merger};
use openecraft_core::interchange::{self, Action, Incoming, Proposal, Row};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use std::collections::BTreeSet;

/// The file being imported and the import that reads it.
pub struct Source {
    pub merger: Merger,
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct ImportPreviewUi {
    pub open: bool,
    pub source: Option<Source>,
    /// The values typed for the parameters of the import, one per parameter.
    pub texts: Vec<String>,
    /// The records of the file as the import read them with `read_with`, or why it cannot.
    pub read: Option<Result<Incoming, String>>,
    /// The parameter texts the file was read with.
    pub read_with: Vec<String>,
    /// What the import would change, or why the file cannot be read.
    pub proposal: Option<Result<Proposal, String>>,
    /// History revision the proposal was made at.
    pub rev: u64,
    /// A parameter was committed (ticked, or its field left) since the file was read.
    pub dirty: bool,
    /// The proposal is the first of the file: its rows are ticked as proposed.
    pub fresh: bool,
    /// The rows ticked, by device tag: a tick follows its row when the proposal is made again.
    pub checked: BTreeSet<String>,
    /// Show the rows the import leaves as they are.
    pub show_unchanged: bool,
    /// Only the rows whose tag or ID contains this.
    pub filter: String,
}

/// Whether a row can be ticked: it adds or changes something.
pub fn selectable(r: &Row) -> bool {
    matches!(r.action, Action::Add | Action::Change) || (r.records_key && r.action != Action::Ambiguous)
}

pub fn action_title(a: Action) -> &'static str {
    match a {
        Action::Add => tr("New"),
        Action::Change => tr("Changed"),
        Action::Unchanged => tr("Unchanged"),
        Action::Ambiguous => tr("Ambiguous"),
    }
}

/// The order of the groups of rows: what the import adds, changes, cannot match, leaves.
fn group(a: Action) -> u8 {
    match a {
        Action::Add => 0,
        Action::Change => 1,
        Action::Ambiguous => 2,
        Action::Unchanged => 3,
    }
}

fn action_color(a: Action) -> Color32 {
    match a {
        Action::Add => crate::style::ok(),
        Action::Change => Color32::from_rgb(70, 130, 220),
        Action::Unchanged => Color32::GRAY,
        Action::Ambiguous => crate::style::warning(),
    }
}

impl ImportPreviewUi {
    /// Shows the proposal of a file that finished loading.
    pub fn set_file(&mut self, merger: Merger, name: &str, bytes: Vec<u8>) {
        self.texts = merger.params.iter().map(|_| String::new()).collect();
        self.source = Some(Source { merger, name: name.to_string(), bytes });
        self.read = None;
        self.proposal = None;
        self.dirty = true;
        self.fresh = true;
        self.checked.clear();
        self.open = true;
    }

    /// Closes the preview without importing.
    pub fn discard(&mut self) {
        *self = ImportPreviewUi::default();
    }

    /// Reads the file again when a parameter was committed with another value (a plugin's
    /// import may ask its process), and makes the proposal again when the project changed.
    pub fn refresh(&mut self, session: &Session) {
        let Some(src) = &self.source else { return };
        if self.read.is_none() || (self.dirty && self.texts != self.read_with) {
            self.read = Some(super::plugins_ui::form_args(&src.merger.params, &self.texts).and_then(|args| (src.merger.run)(&src.bytes, &Args(&args))));
            self.read_with = self.texts.clone();
            self.proposal = None;
        }
        self.dirty = false;
        if self.rev == session.history.rev && self.proposal.is_some() {
            return;
        }
        let proposal = match &self.read {
            Some(Ok(incoming)) => interchange::propose(&session.prj, incoming),
            Some(Err(e)) => Err(e.clone()),
            None => return,
        };
        if let Ok(p) = &proposal {
            let ticks: BTreeSet<String> = p.rows.iter().filter(|r| selectable(r)).map(|r| r.key.clone()).collect();
            if self.fresh {
                self.checked = ticks;
            } else {
                self.checked.retain(|k| ticks.contains(k));
            }
            self.fresh = false;
        }
        self.proposal = Some(proposal);
        self.rev = session.history.rev;
    }

    /// Applies the ticked rows as one undo step named `import_into`; gives the message.
    pub fn apply(&mut self, session: &mut Session) -> Result<String, String> {
        let (Some(src), Some(Ok(p))) = (&self.source, &self.proposal) else { return Err(tr("There is nothing to import").to_string()) };
        if self.dirty || self.texts != self.read_with || self.rev != session.history.rev {
            return Err(tr("The project changed meanwhile; check the preview again").to_string());
        }
        let chosen = p.only(&self.checked);
        if !chosen.changes_anything() {
            return Err(tr("Tick the rows to import").to_string());
        }
        edit_copy(session, "import_into", |prj| {
            interchange::apply(prj, &chosen);
            Ok(())
        })?;
        let msg = tr_fmt!("{} of {} records of {} imported", chosen.rows.len(), p.rows.len(), src.name);
        self.checked.clear();
        Ok(msg)
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct ImportPreviewOut {
    pub notice: Option<String>,
    /// Ask for a file to import.
    pub open_file: bool,
    pub errors: Vec<String>,
}

/// Draws the pane.
pub fn import_preview_pane(session: &mut Session, st: &mut ImportPreviewUi, ui: &mut egui::Ui) -> ImportPreviewOut {
    st.refresh(session);
    let mut out = ImportPreviewOut::default();
    let mut apply = false;
    let mut discard = false;
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::FolderOpen, tr("File…")).clicked() {
            out.open_file = true;
        }
        if let Some(src) = &st.source {
            ui.label(RichText::new(&src.name).strong());
            ui.weak(text(&src.merger.title));
        }
    });
    let Some(src) = &st.source else {
        ui.weak(tr("Choose a file of another system, e.g. a device list, to see what importing it into the open project would change."));
        return out;
    };
    for (p, t) in src.merger.params.iter().zip(st.texts.iter_mut()) {
        if super::plugins_ui::param_row(ui, p, t) {
            st.dirty = true;
        }
    }
    ui.separator();
    match &st.proposal {
        None => {}
        Some(Err(e)) => {
            ui.colored_label(crate::style::error(), tr_fmt!("{} cannot be read: {}", src.name, e));
        }
        Some(Ok(p)) => {
            ui.label(tr_fmt!(
                "System {}: {} new, {} changed, {} unchanged, {} ambiguous",
                p.system,
                p.count(Action::Add),
                p.count(Action::Change),
                p.count(Action::Unchanged),
                p.count(Action::Ambiguous)
            ));
            if !p.ignored.is_empty() {
                ui.weak(tr_fmt!("Columns not imported: {}", p.ignored.iter().cloned().collect::<Vec<_>>().join(", ")));
            }
            for note in &p.left_out {
                ui.weak(tr_fmt!("Not imported: {}", note));
            }
            ui.horizontal(|ui| {
                if ui.small_button(tr("All")).clicked() {
                    st.checked = p.rows.iter().filter(|r| selectable(r)).map(|r| r.key.clone()).collect();
                }
                if ui.small_button(tr("None")).clicked() {
                    st.checked.clear();
                }
                ui.checkbox(&mut st.show_unchanged, tr("Show unchanged"));
                ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter")).desired_width(160.0));
            });
            let filter = st.filter.trim().to_lowercase();
            let mut rows: Vec<&Row> = p
                .rows
                .iter()
                .filter(|r| st.show_unchanged || r.action != Action::Unchanged || r.records_key)
                .filter(|r| filter.is_empty() || r.key.to_lowercase().contains(&filter) || r.foreign.to_lowercase().contains(&filter))
                .collect();
            // Grouped by what happens to them, in the order of the file within a group.
            rows.sort_by_key(|r| group(r.action));
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 32.0).show(ui, |ui| {
                egui::Grid::new("import_preview_rows").striped(true).num_columns(4).show(ui, |ui| {
                    for r in rows {
                        let mut on = st.checked.contains(&r.key);
                        if ui.add_enabled(selectable(r), egui::Checkbox::without_text(&mut on)).changed() {
                            if on {
                                st.checked.insert(r.key.clone());
                            } else {
                                st.checked.remove(&r.key);
                            }
                        }
                        ui.label(RichText::new(action_title(r.action)).color(action_color(r.action)));
                        ui.label(&r.key).on_hover_text(if r.foreign.is_empty() { String::new() } else { tr_fmt!("ID {}", r.foreign) });
                        ui.vertical(|ui| {
                            for c in &r.changes {
                                let old = if c.old.is_empty() { "-" } else { c.old.as_str() };
                                let field = match c.field.as_str() {
                                    "description" => tr("Description"),
                                    "part" => tr("Part"),
                                    f => f,
                                };
                                ui.label(tr_fmt!("{}: {} becomes {}", field, old, c.new));
                            }
                            if !r.reason.is_empty() {
                                ui.weak(&r.reason);
                            } else if r.records_key {
                                ui.weak(tr_fmt!("Remembers the ID {}", r.foreign));
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        }
    }
    ui.horizontal(|ui| {
        let n = st.checked.len();
        apply = ui
            .add_enabled(n > 0, egui::Button::new(tr_fmt!("Import selected ({})", n)))
            .on_hover_text(tr("Imports the ticked rows into the open project as one step that can be undone"))
            .clicked();
        discard = ui.button(tr("Discard")).clicked();
    });
    if apply {
        match st.apply(session) {
            Ok(msg) => out.notice = Some(msg),
            Err(e) => out.errors.push(e),
        }
    }
    if discard {
        st.discard();
    }
    out
}

#[cfg(test)]
mod tests;
