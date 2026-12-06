//! The prompt of an edit that would change released pages: the next revision keeps what they look like,
//! unlocks them and takes the change, all as one undo step (`docs/features/revisions-and-review.md`).

use super::App;
use openecraft_core::engine::Origin;
use openecraft_core::model::{released::Refusal, Project};
use openecraft_i18n::{tr, tr_fmt};

type Retry = Box<dyn Fn(&mut Project) -> Result<(), String>>;

/// The edit that waits for the answer: what it is called in the history, the pages it would change and how to make it again
/// once they are unlocked.
pub(super) struct Prompt {
    command: &'static str,
    refusal: Refusal,
    retry: Retry,
    error: Option<String>,
}

impl App {
    /// Offers the next revision for an edit that would change the pages of `refusal`. Pages held by a subproject are never
    /// offered, nor is a shared project (its revisions are the project's, not one user's): the refusal stays an error text.
    pub(super) fn ask_next_revision(&mut self, command: &'static str, refusal: Refusal, retry: impl Fn(&mut Project) -> Result<(), String> + 'static) -> bool {
        if !refusal.can_start_revision() || self.remote.shared.is_some() {
            return false;
        }
        self.released = Some(Prompt { command, refusal, retry: Box::new(retry), error: None });
        true
    }

    pub(super) fn released_window(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.released.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Released pages"), "released_pages", None);
        let name = openecraft_core::revision::next_for_change(&self.session.prj);
        let (mut open, mut start, mut cancel) = (!esc, false, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr_fmt!("This change would edit the released pages {}.", prompt.refusal.names.join(", ")));
            ui.label(tr_fmt!("Revision {} keeps what these pages look like now, unlocks them and takes the change. Release it again when you are done.", name));
            if let Some(error) = &prompt.error {
                ui.colored_label(crate::style::error(), error);
            }
            ui.horizontal(|ui| {
                start = ui.button(tr_fmt!("Start revision {}", name)).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if start {
            let date = openecraft_ui::io::today();
            let result = self.session.edit_in_next_revision(Origin::Editor, prompt.command, &prompt.refusal, &date, |prj| (prompt.retry)(prj));
            match result {
                Ok(_) => return,
                Err(error) => prompt.error = Some(error),
            }
        }
        if open && !cancel {
            self.released = Some(prompt);
        }
    }
}

#[cfg(test)]
mod tests;
