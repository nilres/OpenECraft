use super::App;
use openecraft_i18n::tr_fmt;
pub(crate) use openecraft_panes::app::schemes_ui::*;

impl App {
    /// Shows the scheme of a file in the pane, to be applied there.
    pub(super) fn scheme_loaded(&mut self, ctx: &egui::Context, text: &str) {
        if let Err(e) = self.schemes_ui.import(text) {
            self.notify_error(ctx, tr_fmt!("Import failed: {}", e));
        }
    }
}
