//! Branches pane (roadmap 3.12): the branches of the open project folder, made, shown, reviewed, merged and
//! discarded (`Session::create_branch` and the others); a merge with conflicts asks for a side per file.

use crate::session::Session;
use egui::RichText;
use openecraft_core::branch::{Conflict, Side};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct BranchesUi {
    pub open: bool,
    /// The name of a new branch as typed.
    pub new_name: String,
    /// The branch whose merge stopped on conflicts, with them and the sides chosen.
    pub conflicts: Option<(String, Vec<Conflict>, BTreeMap<String, Side>)>,
    /// The branch asked about before it is discarded.
    pub discard: Option<String>,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct BranchesOut {
    /// Show the branch of the name, or the project again (`Some(None)`).
    pub switch: Option<Option<String>>,
    /// Review the branch of the name in the Compare pane.
    pub review: Option<String>,
    pub notes: Vec<String>,
    pub errors: Vec<String>,
}

pub fn branches_pane(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui) -> BranchesOut {
    let mut out = BranchesOut::default();
    if !session.has_branches() {
        ui.label(tr("Branches need a project folder"));
        return out;
    }
    let shown = session.branch_name().map(str::to_string);
    match &shown {
        Some(name) => {
            ui.label(RichText::new(tr_fmt!("The branch {} is shown: its changes stay apart from the project", name)).strong());
            ui.horizontal(|ui| {
                if ui.button(tr("Back to the project")).clicked() {
                    out.switch = Some(None);
                }
                if ui.button(tr("Review changes")).clicked() {
                    out.review = Some(name.clone());
                }
            });
        }
        None => {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.new_name).hint_text(tr("Name of the new branch")).desired_width(180.0));
                let valid = openecraft_core::branch::valid_name(st.new_name.trim());
                if ui.add_enabled(valid, egui::Button::new(tr("New branch"))).on_disabled_hover_text(tr("Letters, digits, - and _")).clicked() {
                    match session.create_branch(st.new_name.trim()) {
                        Ok(()) => st.new_name.clear(),
                        Err(e) => out.errors.push(e),
                    }
                }
            });
        }
    }
    ui.separator();
    let names = session.branch_names();
    if names.is_empty() {
        ui.weak(tr("No branches yet"));
    }
    egui::Grid::new("branches").striped(true).show(ui, |ui| {
        for name in &names {
            let current = shown.as_deref() == Some(name.as_str());
            ui.label(if current { RichText::new(name).strong() } else { RichText::new(name) });
            ui.add_enabled_ui(!current, |ui| {
                if ui.button(tr("Show")).on_hover_text(tr("Edit the branch; the project waits unchanged")).clicked() {
                    out.switch = Some(Some(name.clone()));
                }
            });
            if ui.button(tr("Review changes")).clicked() {
                out.review = Some(name.clone());
            }
            ui.add_enabled_ui(shown.is_none(), |ui| {
                if ui.button(tr("Merge")).on_hover_text(tr("Take the branch's changes into the project as one undo step")).clicked() {
                    merge(session, st, name, BTreeMap::new(), &mut out);
                }
            });
            ui.add_enabled_ui(!current, |ui| {
                if ui.button(tr("Discard")).clicked() {
                    st.discard = Some(name.clone());
                }
            });
            ui.end_row();
        }
    });
    discard(session, st, ui, &mut out);
    conflicts(session, st, ui, &mut out);
    out
}

fn merge(session: &mut Session, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    match session.merge_branch(name, &take) {
        Ok(()) => {
            st.conflicts = None;
            out.notes.push(tr_fmt!("The branch {} was merged into the project", name));
        }
        // A conflict without a file is a refusal.
        Err(list) if list.iter().any(|c| c.file.is_empty()) => out.errors.extend(list.into_iter().map(|c| c.place)),
        Err(list) => st.conflicts = Some((name.to_string(), list, take)),
    }
}

/// Asks before a branch goes: nothing brings it back.
fn discard(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some(name) = st.discard.clone() else { return };
    ui.separator();
    ui.label(RichText::new(tr_fmt!("Discard the branch {} with its changes? This cannot be undone.", name)).strong());
    ui.horizontal(|ui| {
        if ui.button(tr("Discard")).clicked() {
            match session.discard_branch(&name) {
                Ok(()) => out.notes.push(tr_fmt!("The branch {} was discarded", name)),
                Err(e) => out.errors.push(e),
            }
            st.discard = None;
        }
        if ui.button(tr("Cancel")).clicked() {
            st.discard = None;
        }
    });
}

/// The conflicts of a merge, a side to take per file.
fn conflicts(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some((name, list, take)) = &mut st.conflicts else { return };
    ui.separator();
    ui.label(RichText::new(tr_fmt!("The branch {} and the project changed the same values", name)).strong());
    let mut files: Vec<&String> = list.iter().map(|c| &c.file).collect();
    files.dedup();
    for file in files {
        ui.horizontal(|ui| {
            let places: Vec<&str> = list.iter().filter(|c| &c.file == file).map(|c| c.place.as_str()).collect();
            ui.label(file).on_hover_text(places.join("\n"));
            let side = take.entry(file.clone()).or_insert(Side::Ours);
            ui.radio_value(side, Side::Ours, tr("Keep the project's"));
            ui.radio_value(side, Side::Theirs, tr("Take the branch's"));
        });
    }
    let (name, take) = (name.clone(), take.clone());
    ui.horizontal(|ui| {
        if ui.button(tr("Merge")).clicked() {
            merge(session, st, &name, take, out);
        }
        if ui.button(tr("Cancel")).clicked() {
            st.conflicts = None;
        }
    });
}
