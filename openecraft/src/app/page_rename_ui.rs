use super::App;
use openecraft_i18n::tr;
use openecraft_panes::app::page_rename_ui::*;

impl App {
    /// The dialog that gives the pages below a node of the page tree another identifier; released pages are offered the
    /// next revision.
    pub(super) fn rename_pages_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.rename_pages.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Rename in the page tree"), "rename_page_structure", None);
        let mut open = !esc;
        let mut answer = None;
        let rev = self.session.prj.generation();
        window.open(&mut open).default_width(480.0).show(ctx, |ui| answer = dialog(ui, &mut draft, &self.session.prj, rev));
        match answer {
            Some(Answer::Rename) => {
                openecraft_core::model::released::clear();
                match rename_step(&mut self.session, &draft) {
                    Ok(text) => self.notify(ctx, text),
                    Err(e) => {
                        let retry = draft.clone();
                        let asked = openecraft_core::model::released::take(&e).is_some_and(|refusal| self.ask_next_revision("rename_page_structure", refusal, move |prj| retry.apply(prj).map(|_| ())));
                        if !asked {
                            self.notify_error(ctx, e);
                            self.rename_pages = Some(draft);
                        }
                    }
                }
            }
            Some(Answer::Cancel) => {}
            None if open => self.rename_pages = Some(draft),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
