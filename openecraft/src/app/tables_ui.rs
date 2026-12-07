use openecraft_i18n::tr_fmt;
use super::App;
use openecraft_core::tables::{self, TableKind};
pub(crate) use openecraft_panes::app::tables_ui::*;

impl App {
    /// Applies a CSV file to the table it was exported from.
    pub(super) fn import_table(&mut self, ctx: &egui::Context, kind: TableKind, text: &str) {
        self.session.analysis_now(&self.plugins);
        match tables::apply_csv(self.session.prj.legacy_mut(), &self.session.analysis.netlist, &self.session.analysis.open, kind, text) {
            Ok((n, problems)) if problems.is_empty() => self.notify(ctx, tr_fmt!("{} cells changed", n)),
            Ok((n, problems)) => self.notify(ctx, tr_fmt!("{} cells changed, {} problems: {}", n, problems.len(), problems.join("; "))),
            Err(e) => self.notify_error(ctx, tr_fmt!("Table import failed: {}", e)),
        }
    }
}

#[cfg(test)]
mod tests;
