use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::device_choice_ui::*;

impl App {
    /// The dialog to choose the device of a function; it closes when the function got another tag meanwhile.
    pub(super) fn device_choice_window(&mut self, ctx: &egui::Context) {
        let Some(mut choice) = self.device_choice.take().filter(|c| c.is_current(&self.session.prj)) else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Assign to existing device"), "device_choice", None);
        let mut open = !esc;
        let mut chosen = None;
        window.open(&mut open).resizable(true).default_width(320.0).show(ctx, |ui| {
            chosen = choice.ui(ui, &self.session, &self.plugins, &self.shell.filter_schemes, &mut self.shell.device_filter);
        });
        if let Some(tag) = chosen {
            match choice.apply(&mut self.session, &self.plugins, &self.parts_db, &tag) {
                Ok(()) => open = false,
                Err(e) => choice.error = Some(e),
            }
        }
        self.device_choice = open.then_some(choice);
    }
}

#[cfg(test)]
mod tests;
