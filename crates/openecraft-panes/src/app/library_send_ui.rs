//! Send back… in the *Synchronize library* dialog (roadmap 3.8 PR 3): the library items of the project
//! sent to the folder the dialog compares with, by the rule of `openecraft_core::store::library_send`. The
//! items newer in the project are chosen, a new one only by the user; one the other folder has in a newer or another
//! state is shown and cannot be chosen. One the history does not show to be made from the state in that folder is chosen
//! only by the user, with a warning. Undo of the project does not reach that folder, and the view says so. The
//! choices ([`SendDialog`]) are kept apart from the drawing.

use super::library_items_ui::time_text;
use super::library_sync_ui::{diff_body, folder_of, writes, Source, SyncDialog};
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::fsys::Fs;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::store::library_send::{self, Case, SendPlan, SendRow, Sent};
use openecraft_core::store::library_sync::{self, Field, Side};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The plan of a send and what the user chose.
pub struct SendDialog {
    fs: Fs,
    pub target: PathBuf,
    pub plan: SendPlan,
    project: Side,
    master: Side,
    /// The names of the items to send ([`SendRow::name`]).
    chosen: BTreeSet<String>,
    /// The writes of the project the plan was made for.
    made: (u64, u64),
    /// The row whose diff is shown, with the fields sending it changes there.
    pub shown: Option<(String, Option<Vec<Field>>)>,
}

impl SendDialog {
    /// The plan of a send of the session's project to the folder the sync `dialog` compares with; none for the folder of
    /// the project itself.
    pub fn read(dialog: &SyncDialog, session: &mut Session) -> Result<SendDialog, String> {
        let own = folder_of(session);
        SendDialog::of(Source::read_target(dialog.fs().clone(), own.as_deref(), &dialog.source, dialog.standard(), &|| false)?, session)
    }

    /// [`SendDialog::read`] with the target read already ([`Source::read_target`]).
    pub fn of(target: Source, session: &mut Session) -> Result<SendDialog, String> {
        session.fold_settled();
        let folder = folder_of(session);
        let (fs, target, master) = target.into_parts();
        let project = library_sync::our_side(&*fs, &session.prj, folder.as_deref(), master.standard())?;
        let plan = library_send::plan(&project, &master);
        let chosen = plan.rows.iter().filter(|r| r.by_default()).map(SendRow::name).collect();
        Ok(SendDialog { fs, target, plan, project, master, chosen, made: writes(session), shown: None })
    }

    pub fn is_chosen(&self, row: &SendRow) -> bool {
        self.chosen.contains(&row.name())
    }

    /// Sends the row of the name `name` or leaves it out; one that cannot be sent stays out.
    pub fn choose(&mut self, name: &str, send: bool) {
        if !send {
            self.chosen.remove(name);
        } else if self.plan.rows.iter().any(|r| r.sendable() && r.name() == name) {
            self.chosen.insert(name.to_string());
        }
    }

    /// The number of rows chosen.
    pub fn count(&self) -> usize {
        self.chosen.len()
    }

    /// What the user has to know of the items chosen.
    pub fn warnings(&self) -> Vec<String> {
        self.plan.rows.iter().filter(|r| self.is_chosen(r)).filter_map(SendRow::warning).collect()
    }

    /// Shows what sending the row of the name `name` changes.
    pub fn show(&mut self, name: &str) {
        let row = self.plan.rows.iter().find(|r| r.name() == name);
        self.shown = row.map(|r| (r.name(), library_sync::item_diff(&self.master, &self.project, &r.row)));
    }

    /// Writes the chosen items into the folder. When the project changed since the plan was made, nothing is sent; an item
    /// the folder has in another state than the one shown is kept.
    pub fn send(&self, session: &Session) -> Result<Sent, String> {
        if writes(session) != self.made {
            return Err(super::stale_list().to_string());
        }
        let mut writer = session.writer.beside();
        writer.set_origin(Origin::Editor);
        library_send::send(&self.fs, &self.target, &self.project, &self.plan.choose(|r| self.is_chosen(r)), writer)
    }
}

/// The case of a row as shown.
pub fn case_text(case: Case) -> &'static str {
    match case {
        Case::Newer => tr("Newer in the project"),
        Case::Earlier => tr("Earlier state of the target"),
        Case::New => tr("Only in the project"),
        Case::NewerInMaster => tr("Newer in the target"),
        Case::BothChanged => tr("Changed on both sides"),
        Case::NoHistory => tr("Changed on both sides, no history"),
        Case::RemovedInMaster => tr("Removed in the target"),
        Case::RemovedInProject => tr("Removed in the project"),
    }
}

/// What a click asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendAction {
    Send,
    /// Back to the sync.
    Back,
}

/// The body of the view.
pub fn library_send_body(d: &mut SendDialog, error: Option<&str>, ui: &mut egui::Ui) -> Option<SendAction> {
    let mut action = None;
    ui.label(tr_fmt!("Target: {}", d.target.display()));
    if d.master.standard() != GENERAL {
        ui.label(tr_fmt!("Standard: {}", d.master.standard()));
    }
    ui.colored_label(ui.visuals().warn_fg_color, tr("The items are written into this folder for everyone who uses it. Undo does not take them back there."));
    if let Some(why) = &d.plan.unsure {
        ui.colored_label(ui.visuals().error_fg_color, why);
    }
    if let Some(e) = error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.weak(tr_fmt!("{} library items are the same on both sides.", d.plan.same));
    ui.separator();
    let rows = d.plan.rows.clone();
    if rows.is_empty() {
        ui.label(tr("Nothing to send: the target has every library item of the project as it is."));
    } else {
        let height = if d.shown.is_some() { (ui.available_height() - 40.0) * 0.5 } else { ui.available_height() - 40.0 };
        egui::ScrollArea::vertical().id_salt("library_send_rows").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("library_send_grid").striped(true).num_columns(6).show(ui, |ui| {
                for title in [tr("Send"), tr("Kind"), tr("Key"), tr("Case"), tr("Project"), tr("Target folder")] {
                    ui.strong(title);
                }
                ui.end_row();
                for r in &rows {
                    let name = r.name();
                    let mut send = d.is_chosen(r);
                    let hover = match &r.blocked {
                        Some(why) => why.clone(),
                        None if r.case.sendable() => r.warning().unwrap_or_else(|| tr("Chosen: the item is written into the target with its revisions").to_string()),
                        None => tr("The target's state is never overwritten: synchronize the item first").to_string(),
                    };
                    if ui.add_enabled(r.sendable(), egui::Checkbox::without_text(&mut send)).on_hover_text(&hover).on_disabled_hover_text(&hover).changed() {
                        d.choose(&name, send);
                    }
                    ui.label(&r.row.kind);
                    let selected = d.shown.as_ref().is_some_and(|(n, _)| *n == name);
                    let key = ui.selectable_label(selected, &r.row.key);
                    if key.clicked() {
                        d.show(&name);
                    }
                    if r.sendable() && r.warning().is_none() {
                        ui.label(case_text(r.case));
                    } else {
                        ui.colored_label(ui.visuals().warn_fg_color, case_text(r.case));
                    }
                    ui.label(r.project_changed().map(time_text).unwrap_or_default());
                    ui.label(r.master_changed().map(time_text).unwrap_or_default());
                    ui.end_row();
                }
            });
        });
    }
    if let Some((name, fields)) = &d.shown {
        ui.separator();
        diff_body(ui, name, fields.as_deref(), [tr("Target folder"), tr("Project")]);
    }
    ui.separator();
    for warning in d.warnings() {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(d.count() > 0, egui::Button::new(tr("Send"))).clicked() {
            action = Some(SendAction::Send);
        }
        ui.weak(tr_fmt!("{} of {} items chosen", d.count(), rows.len()));
        if ui.button(tr("Back")).clicked() {
            action = Some(SendAction::Back);
        }
    });
    action
}

#[cfg(test)]
mod tests;
