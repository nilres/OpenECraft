use super::*;
use openecraft_edz::report::Report;
pub(crate) use openecraft_panes::app::parts_import_ui::*;

impl App {
    /// Shows the result of an import of parts: in the list of messages and in its dialog.
    pub(super) fn show_parts_import(&mut self, ctx: &egui::Context, report: Report) {
        self.post(ctx, message(&report));
        self.parts_import = Some(PartsImport::new(report));
    }

    /// The dialog of the last import of parts.
    pub(super) fn parts_import_window(&mut self, ctx: &egui::Context) {
        let Some(import) = &mut self.parts_import else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Parts import"), "parts_import", None);
        let mut open = true;
        let mut chosen = Chosen::Nothing;
        window.open(&mut open).default_width(520.0).show(ctx, |ui| chosen = form(ui, import));
        match chosen {
            Chosen::Show(number) => {
                self.parts_ui.show_part(&number, false);
                open = false;
            }
            Chosen::ReportBug => {
                self.bug_report_about = Some(import.report.issue());
                self.bug_report_wanted = true;
            }
            Chosen::Close => open = false,
            Chosen::Nothing => {}
        }
        if !open || esc {
            self.parts_import = None;
        }
    }
}

#[cfg(test)]
mod tests;
