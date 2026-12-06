use super::App;
use openecraft_core::preplanning::{self as pp};
use openecraft_i18n::tr_fmt;
pub(crate) use openecraft_panes::app::preplanning_ui::*;

impl App {
    pub(super) fn import_preplanning(&mut self, ctx: &egui::Context, bytes: &[u8]) {
        let rows = if bytes.starts_with(b"PK") {
            match openecraft_core::xlsx::read(bytes) {
                Ok(sheets) => sheets.into_iter().next().map(|(_, r)| r).unwrap_or_default(),
                Err(e) => return self.notify_error(ctx, e),
            }
        } else {
            openecraft_core::xlsx::rows_of_csv(String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}'))
        };
        match pp::import_rows(self.session.prj.legacy_mut(), &rows) {
            Ok((s, a, u)) => self.notify(ctx, tr_fmt!("{} segments created, {} devices added, {} updated", s, a, u)),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
