//! Compare window: differences of the project to a baseline, a revision or another
//! project file; selected differences are taken over. Baselines are created and
//! deleted here.

use openecraft_ui::icons::{self, Icon};
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::compare::{self, Difference, Item};
use openecraft_core::model::Project;
use openecraft_core::revision::ChangeKind;
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct CompareUi {
    pub open: bool,
    /// Name and project compared with.
    source: Option<(String, Project)>,
    diffs: Vec<Difference>,
    /// History revision the differences were computed for.
    diff_rev: u64,
    checked: BTreeSet<usize>,
    baseline_name: String,
    baseline_description: String,
}

impl CompareUi {
    /// Compares with a project file that finished loading.
    pub fn set_file(&mut self, name: &str, prj: Project) {
        self.set_source(tr_fmt!("File {}", name), prj);
        self.open = true;
    }

    /// Compares with a kept version of local changes of a shared project.
    pub fn set_kept(&mut self, name: String, prj: Project) {
        self.set_source(name, prj);
        self.open = true;
    }

    fn set_source(&mut self, name: String, prj: Project) {
        self.source = Some((name, prj));
        self.diff_rev = 0;
        self.checked.clear();
    }
}

fn kind_color(k: ChangeKind) -> Color32 {
    match k {
        ChangeKind::Added => crate::style::ok(),
        ChangeKind::Removed => crate::style::error(),
        ChangeKind::Modified => Color32::from_rgb(70, 130, 220),
    }
}

/// What taking a difference over does to the current project.
fn take_text(k: ChangeKind) -> &'static str {
    match k {
        ChangeKind::Added => tr("only here: taking over removes it"),
        ChangeKind::Removed => tr("only there: taking over adds it"),
        ChangeKind::Modified => tr("different: taking over replaces it"),
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub(super) struct CompareOut {
    /// Message about a baseline or a take-over.
    pub notice: Option<String>,
    /// Ask for a project file to compare with.
    pub open_file: bool,
    /// Select the page (index).
    pub jump: Option<usize>,
}

/// Draws the pane; `user` is the author of a new baseline.
#[allow(clippy::too_many_lines)]
pub(super) fn compare_pane(session: &mut Session, st: &mut CompareUi, user: &str, ui: &mut egui::Ui) -> CompareOut {
    if let Some((_, other)) = &st.source {
        if st.diff_rev != session.history.rev {
            st.diffs = compare::diff(&session.prj, other);
            st.diff_rev = session.history.rev;
            let n = st.diffs.len();
            st.checked.retain(|i| *i < n);
        }
    }
    let mut source = None;
    let mut open_file = false;
    let mut add_baseline = false;
    let mut delete_baseline = None;
    let mut take = false;
    let mut jump = None;
    ui.scope(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Compare with")).strong());
            let shown = st.source.as_ref().map(|s| s.0.clone()).unwrap_or_else(|| tr("(choose)").to_string());
            egui::ComboBox::from_id_salt("compare_source").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                for (i, b) in session.prj.baselines.iter().enumerate() {
                    if ui.selectable_label(false, tr_fmt!("Baseline {} {}", b.name, b.date)).clicked() {
                        source = Some((tr_fmt!("Baseline {}", b.name), Some(i), None));
                    }
                }
                for (i, r) in session.prj.revisions.iter().enumerate() {
                    if ui.selectable_label(false, tr_fmt!("Pages of revision {}", r.name)).clicked() {
                        source = Some((tr_fmt!("Pages of revision {}", r.name), None, Some(i)));
                    }
                }
            });
            if icons::text_button(ui, Icon::FolderOpen, tr("Project file…")).clicked() {
                open_file = true;
            }
        });
        egui::CollapsingHeader::new(tr_fmt!("Baselines ({})", session.prj.baselines.len())).id_salt("baselines").show(ui, |ui| {
            ui.weak(tr("A baseline stores the whole project (pages, devices, parts, settings). Releasing a revision stores one."));
            egui::Grid::new("baseline_list").striped(true).num_columns(5).show(ui, |ui| {
                for (i, b) in session.prj.baselines.iter().enumerate() {
                    ui.label(&b.name);
                    ui.label(&b.date);
                    ui.label(&b.author);
                    ui.label(&b.description);
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        delete_baseline = Some(i);
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.baseline_name).hint_text(tr("Name")).desired_width(120.0));
                ui.add(egui::TextEdit::singleline(&mut st.baseline_description).hint_text(tr("Description")).desired_width(220.0));
                add_baseline = ui.add_enabled(!st.baseline_name.trim().is_empty(), egui::Button::new(tr("Create baseline"))).clicked();
            });
        });
        ui.separator();
        let Some((name, _)) = &st.source else {
            ui.weak(tr("Choose a baseline, a revision or a project file to compare the project with."));
            return;
        };
        let diffs = &st.diffs;
        if diffs.is_empty() {
            ui.label(tr_fmt!("No differences to {}.", name));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr_fmt!("{} differences to {}", diffs.len(), name)).strong());
            if ui.small_button(tr("All")).clicked() {
                st.checked = (0..diffs.len()).collect();
            }
            if ui.small_button(tr("None")).clicked() {
                st.checked.clear();
            }
            let n = st.checked.len();
            take = ui
                .add_enabled(n > 0, egui::Button::new(tr_fmt!("Take over selected ({})", n)))
                .on_hover_text(tr("Make the selected elements of this project equal to the compared ones"))
                .clicked();
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (i, d) in diffs.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut on = st.checked.contains(&i);
                    if ui.checkbox(&mut on, "").on_hover_text(take_text(d.kind)).changed() {
                        if on {
                            st.checked.insert(i);
                        } else {
                            st.checked.remove(&i);
                        }
                    }
                    ui.label(RichText::new(d.kind.title()).color(kind_color(d.kind)));
                    ui.label(RichText::new(d.item.kind_title()).weak());
                    if let Item::Page(id) = d.item {
                        match session.prj.pages.iter().position(|p| p.id == id) {
                            Some(pi) => {
                                if ui.link(&d.name).clicked() {
                                    jump = Some(pi);
                                }
                            }
                            None => {
                                ui.label(&d.name);
                            }
                        }
                    } else {
                        ui.label(&d.name);
                    }
                });
                if !d.details.is_empty() {
                    egui::CollapsingHeader::new(tr_fmt!("{} details", d.details.len())).id_salt(("diff", i)).show(ui, |ui| {
                        for t in &d.details {
                            ui.label(t);
                        }
                    });
                }
            }
        });
    });
    if let Some((name, baseline, rev)) = source {
        let prj = match (baseline, rev) {
            (Some(i), _) => session.prj.baselines[i].project.0.as_ref().clone(),
            (_, Some(i)) => compare::with_revision_pages(&session.prj, &session.prj.revisions[i].pages),
            _ => return CompareOut::default(),
        };
        st.set_source(name, prj);
    }
    let mut out = CompareOut { open_file, jump, ..Default::default() };
    if add_baseline {
        let name = st.baseline_name.trim().to_string();
        let (date, description) = (openecraft_ui::io::today(), st.baseline_description.trim().to_string());
        session.edit(Origin::Editor, "add_baseline", |prj| compare::add_baseline(prj, &name, &date, user, &description));
        st.baseline_name.clear();
        st.baseline_description.clear();
        out.notice = Some(tr_fmt!("Baseline {} created", name));
    }
    if let Some(i) = delete_baseline {
        session.edit(Origin::Editor, "delete_baseline", |prj| _ = prj.baselines.remove(i));
    }
    if take {
        if let Some((_, other)) = &st.source {
            let items: Vec<Item> = st.checked.iter().filter_map(|i| st.diffs.get(*i)).map(|d| d.item.clone()).collect();
            let msg = session.edit(Origin::Editor, "take_over_differences", |prj| compare::take_all(prj, other, &items));
            st.checked.clear();
            session.page = session.page.min(session.prj.pages.len().saturating_sub(1));
            out.notice = Some(msg);
        }
    }
    out
}

#[cfg(test)]
mod tests;
