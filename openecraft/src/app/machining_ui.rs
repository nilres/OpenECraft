use super::App;
pub(crate) use openecraft_panes::app::machining_ui::*;

impl App {
    /// The file of a machine chosen in the pane has been read.
    pub(super) fn machine_loaded(&mut self, ctx: &egui::Context, text: &str) {
        match load_machine(&mut self.machining_ui, &self.session.prj, text) {
            Ok(note) => note.into_iter().for_each(|n| self.notify(ctx, n)),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
