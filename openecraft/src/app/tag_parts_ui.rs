use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::tag_parts_ui::*;

impl App {
    /// The dialog with the parts of a tag; it closes when the function got another tag meanwhile.
    pub(super) fn tag_parts_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.tag_parts.take().filter(|d| d.is_current(&self.session.prj)) else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Parts of the tag"), "tag_parts", None);
        let mut open = !esc;
        let mut answer = None;
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            let devices = &self.session.index.devices;
            answer = tag_parts_form(ui, &self.session.prj, &mut draft, |tag| devices.contains_key(tag));
        });
        match answer {
            Some(Answer::Cancel) => open = false,
            Some(Answer::Apply) => match draft.apply(&mut self.session, &self.plugins) {
                Ok(()) => open = false,
                Err(e) => draft.error = Some(e),
            },
            None => {}
        }
        if open {
            self.tag_parts = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests;
