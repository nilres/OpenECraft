use super::App;
pub(crate) use openecraft_panes::app::languages_ui::*;

impl App {
    /// PDF of all pages with the project texts and generated texts in `lang`.
    pub(super) fn export_pdf_in(&mut self, ctx: &egui::Context, lang: &str) {
        if let Some(e) = self.plugins.exporter("pdf").cloned() {
            self.run_exporter(ctx, &e, Some(lang));
        }
    }
}

#[cfg(test)]
mod tests;
