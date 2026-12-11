use super::*;
use crate::commands;
use crate::ribbon::{Entry, Page, BACKSTAGE};
pub(crate) use openecraft_panes::app::backstage::*;

impl App {
    pub(super) fn backstage_ui(&mut self, ui: &mut egui::Ui, page: Page) {
        let ctx = ui.ctx().clone();
        // The rail of File in the tone of the tab bars, the page beside it in the content's.
        let rail = egui::Frame::side_top_panel(ui.style()).fill(crate::style::tones(ui.visuals()).header).inner_margin(egui::Margin::symmetric(10, 4));
        egui::Panel::left("backstage_nav").exact_size(250.0).frame(rail).show_separator_line(false).show(ui, |ui| {
            ui.add_space(6.0);
            let back = ui.add_enabled_ui(!self.closed, |ui| icons::text_button(ui, Icon::ChevronLeft, tr("Back"))).inner;
            if back.on_hover_text(tr("Back to the project (Esc)")).on_disabled_hover_text(tr("No project is open: open or create one")).clicked() {
                self.backstage = None;
            }
            ui.add_space(8.0);
            for e in BACKSTAGE {
                match *e {
                    Entry::Page(p) => {
                        let enabled = !(self.closed && p.needs_project());
                        let r = ui.add_enabled_ui(enabled, |ui| backstage_entry(ui, p.icon(), tr(p.title()), p == page)).inner;
                        if r.clicked() {
                            self.backstage = Some(p);
                            // Templates saved meanwhile (also by the command line) show.
                            self.templates_ui.reload();
                        }
                    }
                    Entry::Command(c) => {
                        let d = commands::def(c);
                        let enabled = self.cmd_enabled(c);
                        let title = self.save_title(c);
                        let r = ui.add_enabled_ui(enabled, |ui| backstage_entry(ui, d.icon, &title, false)).inner;
                        let tip = self.cmd_tip(c);
                        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
                        if r.clicked() {
                            self.run(&ctx, c);
                        }
                    }
                    Entry::Separator => {
                        ui.separator();
                    }
                }
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin::symmetric(24, 8))).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("backstage_page").auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(tr(page.title())).size(30.0));
                ui.add_space(12.0);
                match page {
                    Page::Start => self.start_page(ui),
                    Page::New => self.backstage_new(ui),
                    Page::Open => self.backstage_open(ui),
                    Page::Export => self.backstage_export(ui),
                    Page::Info => self.backstage_info(ui),
                    _ => {}
                }
                if !matches!(page, Page::Start) {
                    ui.add_space(12.0);
                    for &c in page.commands() {
                        self.backstage_command(ui, c);
                    }
                }
            });
        });
    }

    /// Tooltip of a command; the one of Save says where the project goes.
    pub(super) fn cmd_tip(&self, c: Cmd) -> String {
        if c != Cmd::Save {
            return tr(commands::def(c).tip).to_string();
        }
        let check_in = self.vault.origin.is_some() && self.vault.signed_in && self.remote.shared.is_none() && self.session.file_name.is_none();
        if check_in {
            self.save_title(c)
        } else {
            self.origin().save_tip()
        }
    }

    /// Title of the save command: where the project goes (file, project server, Vault, download).
    fn save_title(&self, c: Cmd) -> String {
        if c != Cmd::Save {
            return tr(commands::def(c).title).to_string();
        }
        let check_in = self.vault.origin.as_ref().filter(|_| self.vault.signed_in && self.remote.shared.is_none() && self.session.file_name.is_none());
        if self.remote.shared.is_some() {
            tr("Save to project server").to_string()
        } else if let Some(o) = check_in {
            tr_fmt!("Check in {} to Vault", o.name)
        } else if FileIo::can_save_in_place() {
            tr("Save").to_string()
        } else {
            tr("Download project").to_string()
        }
    }

    /// A command as a wide row with its tooltip below the title.
    fn backstage_command(&mut self, ui: &mut egui::Ui, c: Cmd) {
        let d = commands::def(c);
        let enabled = self.cmd_enabled(c);
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                let r = icons::text_button(ui, d.icon, &self.save_title(c));
                let tip = self.cmd_tip(c);
                if !tip.is_empty() {
                    ui.weak(tip);
                }
                if r.clicked() {
                    self.run(&ui.ctx().clone(), c);
                }
            });
        });
    }

    /// Projects opened or saved lately (desktop: open by click), pinned ones first, each
    /// with the day it was last opened and how it is stored.
    pub(super) fn recent_list(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Recent projects")).strong());
        if self.recent.is_empty() {
            ui.weak(tr("Projects you open or save appear here."));
            return;
        }
        let (mut open, mut forget, mut pin) = (None, None, None);
        for r in &self.recent {
            ui.horizontal(|ui| {
                let (icon, tip) = if r.pinned { (Icon::StarFilled, tr("Unpin from the top of the list")) } else { (Icon::Star, tr("Pin to the top of the list")) };
                if icons::button(ui, icon, tip).clicked() {
                    pin = Some((r.path.clone(), !r.pinned));
                }
                let link = ui.link(io::short_name(&r.path)).on_hover_text(&r.path);
                if link.clicked() {
                    open = Some(r.path.clone());
                }
                if icons::button(ui, Icon::Close, tr("Remove from the list")).clicked() {
                    forget = Some(r.path.clone());
                }
                ui.weak(r.mode());
                if !r.date.is_empty() {
                    ui.weak(&r.date);
                }
                ui.add(egui::Label::new(RichText::new(&r.path).weak()).truncate());
            });
        }
        if let Some(p) = open {
            self.request_replace(&ui.ctx().clone(), Replace::Path(p));
        }
        if let Some(p) = forget {
            crate::recent::forget(&mut self.recent, &p);
        }
        if let Some((p, on)) = pin {
            crate::recent::pin(&mut self.recent, &p, on);
        }
    }

    fn backstage_new(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("New project from template")).strong());
        self.backstage_templates(ui);
        self.backstage_examples(ui);
    }

    fn backstage_examples(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        self.example_list(ui);
    }

    fn backstage_open(&mut self, ui: &mut egui::Ui) {
        self.recent_list(ui);
        ui.add_space(8.0);
        if let Some(sh) = &self.remote.shared {
            ui.label(tr_fmt!("{} (project server, revision {})", sh.name, sh.revision));
        }
    }

    fn backstage_export(&mut self, ui: &mut egui::Ui) {
        let exporters: Vec<openecraft_api::Exporter> = self.plugins.exporters().cloned().collect();
        ui.horizontal_wrapped(|ui| {
            for e in exporters {
                if export_entry(ui, export_icon(&e), &format!("{}…", text(&e.title)), &e.extension).clicked() {
                    let ctx = ui.ctx().clone();
                    self.run_exporter(&ctx, &e, None);
                }
            }
        });
    }

    fn backstage_info(&mut self, ui: &mut egui::Ui) {
        let prj = &self.session.prj;
        let errors = self.session.analysis.issues.iter().filter(|i| i.severity == Severity::Error && !i.accepted).count();
        let warnings = self.session.analysis.issues.iter().filter(|i| i.severity == Severity::Warning && !i.accepted).count();
        let source = self.origin().label();
        let unknown = openecraft_core::properties::unknown_rows(prj);
        egui::Grid::new("backstage_info").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
            for (k, v) in [
                (tr("Project name"), prj.info.name.clone()),
                (tr("Description"), prj.info.description.clone()),
                (tr("Company"), prj.info.company.clone()),
                (tr("Created by"), prj.info.creator.clone()),
                (tr("Revision"), prj.info.revision.clone()),
                (tr("Pages"), prj.pages.len().to_string()),
                (tr("Devices"), self.session.index.devices.len().to_string()),
                (tr("Messages"), if !self.session.issues_outdated() { super::errors_warnings(errors, warnings) } else { format!("{} ?", super::errors_warnings(errors, warnings)) }),
                (tr("File"), self.session.file_name.clone().unwrap_or_else(|| tr("unsaved").to_string())),
                (tr("Saved to"), source.clone()),
            ] {
                ui.label(RichText::new(k).strong());
                ui.label(v);
                ui.end_row();
            }
            // Values of a removed property or a plugin: kept and written back, read only.
            if unknown > 0 {
                ui.label(RichText::new(tr("Unreadable property values")).strong());
                ui.label(unknown.to_string()).on_hover_text(tr("Kept in the file and written back, but this version cannot show them"));
                ui.end_row();
            }
        });
    }
}

#[cfg(test)]
mod tests;
