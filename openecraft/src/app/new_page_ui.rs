use super::App;
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::new_page_ui::*;

impl App {
    pub(super) fn new_page_window(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.new_page else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("New page with properties"), "new_page", None);
        let mut open = !esc;
        let mut action = None;
        window.open(&mut open).resizable(false).show(ctx, |ui| action = new_page(ui, form, &self.session));
        if let Some(action) = action.or((!open).then_some(Action::Close)) {
            self.new_page_action(ctx, action);
        }
    }

    /// Does what the window was asked and shows the page created; a refused one leaves the window as it is.
    pub(super) fn new_page_action(&mut self, ctx: &egui::Context, action: Action) {
        if let (Some(form), Action::Apply | Action::Create) = (&mut self.new_page, action) {
            match form.create(&mut self.session) {
                Ok(page) => self.goto_page(page, 0),
                Err(e) => return self.notify_error(ctx, e),
            }
        }
        if action != Action::Apply {
            self.new_page = None;
        }
    }
}
