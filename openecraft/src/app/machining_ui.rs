use super::App;
use openecraft_i18n::{tr, tr_fmt};
pub(crate) use openecraft_panes::app::machining_ui::*;

impl App {
    /// What the Machining pane asked for: messages, files to save and the file of a machine to read.
    pub(super) fn machining_asked(&mut self, ctx: &egui::Context, out: MachiningOut) {
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        for n in out.notes {
            self.notify_ok(ctx, n);
        }
        if out.load_machine {
            self.io.open(ctx, crate::io::Purpose::CncMachine);
        }
        if let Some((name, content)) = out.save {
            let extension = name.rsplit('.').next().unwrap_or("nc").to_string();
            self.export_bytes(ctx, name, (tr("CNC programs"), &extension), content.as_bytes());
        }
        if let Some((exporter, name, args)) = out.export {
            match self.plugins.exporter(exporter).cloned() {
                Some(e) => self.start_export(ctx, &e, None, name, args.as_object().cloned().unwrap_or_default(), None),
                None => self.notify_error(ctx, tr_fmt!("Unknown export: {}", exporter)),
            }
        }
    }

    /// The file of a machine chosen in the pane has been read.
    pub(super) fn machine_loaded(&mut self, ctx: &egui::Context, text: &str) {
        match load_machine(&mut self.session, &self.plugins, &mut self.machining_ui, text) {
            Ok(note) => note.into_iter().for_each(|n| self.notify_ok(ctx, n)),
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
