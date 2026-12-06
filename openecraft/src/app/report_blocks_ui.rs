//! Report blocks window: report pages generated together (report, scheme, one page
//! set per strip, plug, cable …), generating them again, and the output of report
//! pages into another project.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::forms;
use crate::io;
use openecraft_core::model::ReportId;
use openecraft_core::report_blocks::{self, ReportBlock};
use egui::RichText;

#[derive(Default)]
pub struct ReportBlocksUi {
    pub open: bool,
    selected: Option<usize>,
    /// Name being edited (applied when it is unique).
    name: String,
    /// Output only the pages of the selected block, otherwise all report pages.
    output_block: bool,
    /// Pages to output, until the target project is loaded.
    pending_output: Option<Vec<usize>>,
}

enum Action {
    Generate(usize),
    GenerateAll,
    Delete(usize),
    Output,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct ReportBlocksOut {
    /// Message of a generation, or the reason it failed.
    pub notice: Option<Result<String, String>>,
    /// Generate the pages of all blocks again.
    pub generate_all: bool,
    /// Generate the pages of this block.
    pub generate: Option<usize>,
    /// Ask for the project file to output the report pages to.
    pub output_target: bool,
}

#[allow(clippy::too_many_lines)]
/// Draws the pane; `reports` are the reports a block can generate, by id and title.
pub(super) fn report_blocks_pane(session: &mut Session, st: &mut ReportBlocksUi, reports: &[(ReportId, String)], ui: &mut egui::Ui) -> ReportBlocksOut {
    let mut out = ReportBlocksOut::default();
    {
        let mut action = None;
        let title_of = |id: ReportId| reports.iter().find(|(k, _)| *k == id).map(|(_, t)| t.clone()).unwrap_or_else(|| id.title());
        let (blocks, new_name) = ui.scope(|ui| {
            let ru = &mut *st;
            let prj = &session.prj;
            let mut blocks = prj.report_blocks.clone();
            let mut new_name = None;
            ui.horizontal(|ui| {
                if icons::text_button(ui, Icon::Plus, tr("New block")).clicked() {
                    let name = (1..).map(|i| tr_fmt!("Block {}", i)).find(|n| !blocks.iter().any(|b| &b.name == n)).unwrap_or_default();
                    blocks.push(ReportBlock { name, ..Default::default() });
                    ru.selected = Some(blocks.len() - 1);
                    ru.name.clear();
                }
                let any = !blocks.is_empty();
                if ui.add_enabled_ui(any, |ui| icons::text_button(ui, Icon::Rotate, tr("Generate all"))).inner.on_hover_text(tr("Generates the pages of all report blocks again")).clicked() {
                    action = Some(Action::GenerateAll);
                }
            });
            ui.separator();
            if ru.selected.is_some_and(|i| i >= blocks.len()) {
                ru.selected = None;
            }
            ui.columns(2, |cols| {
                for (i, b) in blocks.iter().enumerate() {
                    let pages = report_blocks::report_pages(prj, Some(&b.name)).len();
                    if cols[0].selectable_label(ru.selected == Some(i), tr_fmt!("{} – {} ({} pages)", b.name, b.kind.title(), pages)).clicked() {
                        ru.selected = Some(i);
                        ru.name.clear();
                    }
                }
                if blocks.is_empty() {
                    cols[0].weak(tr("A report block generates the pages of a report, e.g. one terminal diagram per strip, and updates them."));
                }
                let Some(i) = ru.selected else {
                    cols[1].weak(tr("Select a report block."));
                    return;
                };
                let schemes = forms::scheme_names(prj, blocks[i].kind);
                if ru.name.is_empty() {
                    ru.name = blocks[i].name.clone();
                }
                let ui = &mut cols[1];
                let mut rename = false;
                egui::Grid::new("rblock").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    let b = &mut blocks[i];
                    ui.label(tr("Name"));
                    rename = ui.add(egui::TextEdit::singleline(&mut ru.name).desired_width(240.0)).lost_focus();
                    ui.end_row();
                    ui.label(tr("Report"));
                    let kind = b.kind;
                    egui::ComboBox::from_id_salt("rbkind").selected_text(title_of(kind)).width(240.0).show_ui(ui, |ui| {
                        for (k, title) in reports {
                            ui.selectable_value(&mut b.kind, *k, title);
                        }
                    });
                    if b.kind != kind {
                        b.scheme.clear();
                    }
                    ui.end_row();
                    ui.label(tr("Scheme"));
                    let standard = tr("Standard form of the report");
                    let current = if b.scheme.is_empty() { standard.to_string() } else { b.scheme.clone() };
                    egui::ComboBox::from_id_salt("rbscheme").selected_text(current).width(240.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.scheme, String::new(), standard);
                        for s in &schemes {
                            ui.selectable_value(&mut b.scheme, s.clone(), s);
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut b.per_group, tr("New pages for every group (strip, plug, cable, device …)"));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut b.auto, tr("Follows the project: pages added and removed with the rows"));
                    ui.end_row();
                    ui.label(tr("Groups"));
                    ui.add_enabled(b.per_group, egui::TextEdit::singleline(&mut b.groups).hint_text(tr("all, or e.g. -X*, -W1")).desired_width(240.0));
                    ui.end_row();
                    ui.label(tr("Function"));
                    ui.add(egui::TextEdit::singleline(&mut b.function).desired_width(120.0).prefix("="));
                    ui.end_row();
                    ui.label(tr("Location"));
                    ui.add(egui::TextEdit::singleline(&mut b.location).desired_width(120.0).prefix("+"));
                    ui.end_row();
                });
                if rename && ru.name != blocks[i].name {
                    new_name = Some((blocks[i].name.clone(), ru.name.clone()));
                }
                // The table comes from the worker where there is one (nothing is shown until it is ready).
                if let Some(table) = session.report(blocks[i].kind) {
                    let n = report_blocks::block_pages_of(prj, Some(&table), &blocks[i]).len();
                    ui.weak(tr_fmt!("Generates {} pages", n));
                } else if session.report_pending(blocks[i].kind) {
                    ui.spinner();
                }
                ui.horizontal(|ui| {
                    if icons::text_button(ui, Icon::Rotate, tr("Generate")).on_hover_text(tr("Replaces the pages of this block")).clicked() {
                        action = Some(Action::Generate(i));
                    }
                    if icons::text_button(ui, Icon::Delete, tr("Delete")).on_hover_text(tr("The pages it generated stay")).clicked() {
                        action = Some(Action::Delete(i));
                    }
                });
            });
            ui.separator();
            ui.label(RichText::new(tr("Output to another project")).strong());
            ui.horizontal(|ui| {
                ui.radio_value(&mut ru.output_block, false, tr("All report pages"));
                ui.add_enabled_ui(ru.selected.is_some(), |ui| ui.radio_value(&mut ru.output_block, true, tr("Pages of the selected block")));
                if ui
                    .button(tr("Output to project…"))
                    .on_hover_text(tr("Copies the report pages as fixed pages into another project file; pages output from this project before are replaced"))
                    .clicked()
                {
                    action = Some(Action::Output);
                }
            });
            (blocks, new_name)
        })
        .inner;
        if blocks != session.prj.report_blocks {
            session.edit(Origin::Editor, "edit_report_blocks", |prj| prj.report_blocks = blocks);
        }
        if let Some((old, new)) = new_name {
            if !session.edit(Origin::Editor, "rename_report_block", |prj| report_blocks::rename_block(prj, &old, &new)) {
                st.name = old;
            }
        }
        match action {
            // The app generates them from the analysis of the project as it is now ([`App::generate_report_block`]).
            Some(Action::Generate(i)) => out.generate = Some(i),
            Some(Action::GenerateAll) => out.generate_all = true,
            Some(Action::Delete(i)) => {
                session.edit(Origin::Editor, "delete_report_block", |prj| _ = prj.report_blocks.remove(i));
                st.selected = None;
            }
            Some(Action::Output) => {
                let block = st.selected.filter(|_| st.output_block).map(|i| session.prj.report_blocks[i].name.clone());
                let pages = report_blocks::report_pages(&session.prj, block.as_deref());
                if pages.is_empty() {
                    out.notice = Some(Ok(tr("No report pages to output").to_string()));
                } else {
                    st.pending_output = Some(pages);
                    out.output_target = true;
                }
            }
            None => {}
        }
        session.page = session.page.min(session.prj.pages.len() - 1);
    }
    out
}

impl App {
    /// Generates the pages of block `i` from the analysis of the project as it is now.
    pub(super) fn generate_report_block(&mut self, i: usize) -> Result<String, String> {
        let Some(name) = self.session.prj.report_blocks.get(i).map(|b| b.name.clone()) else { return Err(tr_fmt!("No report block {}", i + 1)) };
        self.session.analysis_now(&self.plugins);
        // The analysis is only read; it is moved out while the session commits.
        let analysis = std::mem::take(&mut self.session.analysis);
        let result = self.session.edit(Origin::Editor, "generate_report_block", |prj| report_blocks::generate(prj, &analysis, i));
        self.session.analysis = analysis;
        result.map(|n| tr_fmt!("Report block {}: {} pages generated", name, n))
    }

    pub(super) fn generate_report_blocks(&mut self, ctx: &egui::Context) {
        match report_blocks::generate_all_with(self.session.prj.legacy_mut(), openecraft_analysis::reports::builtin()) {
            Ok(n) => self.notify(ctx, tr_fmt!("Report blocks updated: {} pages", n)),
            Err(e) => self.notify_error(ctx, e),
        }
        self.session.page = self.session.page.min(self.session.prj.pages.len() - 1);
    }

    /// Writes the chosen report pages into the loaded project file.
    pub(super) fn output_reports(&mut self, ctx: &egui::Context, loaded: &io::Loaded) {
        let pages = self.report_blocks_ui.pending_output.take().unwrap_or_else(|| report_blocks::report_pages(&self.session.prj, None));
        self.session.analysis_now(&self.plugins);
        let result = report_blocks::output_to_file(&self.session.prj, &self.session.analysis, &pages, &loaded.text())
            .and_then(|(json, n)| self.io.save_to(&loaded.name, &json).map(|_| n));
        match result {
            Ok(n) => self.notify(ctx, tr_fmt!("{} report pages output to {}", n, io::short_name(&loaded.name))),
            Err(e) => self.notify_error(ctx, tr_fmt!("Output failed: {}", e)),
        }
    }
}

#[cfg(test)]
mod tests;
