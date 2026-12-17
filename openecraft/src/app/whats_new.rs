use super::*;
pub(crate) use openecraft_panes::app::whats_new::*;

impl App {
    /// The new features of the versions since the one used last, once after an update.
    pub(super) fn whats_new_window(&mut self, ctx: &egui::Context) {
        if self.whats_new.is_empty() {
            return;
        }
        let history = history();
        let (window, esc) = self.dialogs.window(ctx, tr_fmt!("What's new in OpenECraft {}", VERSION), "whats_new", None);
        let mut open = !esc;
        let mut close = false;
        let mut versions = false;
        let height = (ctx.content_rect().height() - 120.0).clamp(240.0, 680.0);
        window.open(&mut open).resizable(true).default_size([640.0, height]).show(ctx, |ui| {
            ui.label(if self.whats_new.len() == 1 {
                tr_fmt!("OpenECraft was updated to version {}. These are its new features:", VERSION)
            } else {
                tr_fmt!("OpenECraft was updated to version {}. These are the new features of the versions since the one you used last:", VERSION)
            });
            english_note(ui);
            ui.separator();
            // The rest of the window but the row of buttons below.
            let buttons = ui.spacing().interact_size.y + 3.0 * ui.spacing().item_spacing.y + 6.0;
            let rest = (ui.available_height() - buttons).max(80.0);
            egui::ScrollArea::vertical().id_salt("whats_new").max_height(rest).auto_shrink([false, false]).show(ui, |ui| {
                for &i in &self.whats_new {
                    let Some(release) = history.get(i) else { continue };
                    ui.heading(tr_fmt!("OpenECraft {}", title(release)));
                    changes(ui, release);
                    ui.add_space(8.0);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                versions = ui.button(tr("Version history")).clicked();
                close = ui.button(tr("Close")).clicked();
            });
        });
        if versions {
            let newest = self.whats_new.first().copied();
            self.help_version(newest);
        }
        if !open || close || versions {
            self.whats_new.clear();
        }
    }
}

#[cfg(test)]
mod tests;
