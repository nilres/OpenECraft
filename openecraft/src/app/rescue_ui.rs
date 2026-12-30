//! File › Rescue copy: joins the dialog of `openecraft_panes::app::rescue_ui` to the window. The project is read in a job; a
//! project that did not open is looked at by itself, and nothing is asked when a missing number is not why.

use super::App;
use crate::io::{self, FileIo, Purpose};
use crate::jobs::Job;
use openecraft_core::rescue::Rescue;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_panes::app::rescue_ui::{RescueUi, Step};
use std::path::Path;

/// The project a copy is made of.
pub(super) enum Rescuing {
    /// It is read; `asked`: the user chose it, so that nothing to rescue is told.
    Reading { job: Job<Result<Option<Rescue>, String>>, name: String, asked: bool },
    Asking(Box<RescueUi>),
}

impl App {
    /// File › Rescue copy: of the open project when it cannot be saved, otherwise of a file the user chooses.
    pub(super) fn rescue_copy(&mut self, ctx: &egui::Context) {
        if !self.may_export(ctx) {
            return;
        }
        match Rescue::of_project(&self.session.prj) {
            Ok(Some(rescue)) => self.rescue = Some(Rescuing::Asking(Box::new(RescueUi::new(rescue, self.session.prj.info.name.clone())))),
            Ok(None) => self.io.open(ctx, Purpose::Rescue),
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// The project file `name` did not open, which is told already: offers a copy when missing numbers are why.
    pub(super) fn offer_rescue(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>) {
        self.read_rescue(ctx, name, bytes, false);
    }

    /// Reads the project file, archive or folder `name` for a copy.
    pub(super) fn read_rescue(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, asked: bool) {
        // One being asked about is not thrown away for one nobody asked for.
        if !asked && matches!(self.rescue, Some(Rescuing::Asking(_))) {
            return;
        }
        let path = name.clone();
        let job = Job::start(tr_fmt!("Reading {}", io::short_name(&name)), ctx, move || Rescue::read(Path::new(&path), &bytes));
        self.rescue = Some(Rescuing::Reading { job, name, asked });
    }

    pub(super) fn rescue_window(&mut self, ctx: &egui::Context) {
        let mut dialog = match self.rescue.take() {
            None => return,
            Some(Rescuing::Asking(dialog)) => dialog,
            Some(Rescuing::Reading { job, name, asked }) => {
                let Some(read) = job.take() else {
                    self.rescue = Some(Rescuing::Reading { job, name, asked });
                    return;
                };
                let stem = Path::new(io::short_name(&name)).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                match read.and_then(|read| read) {
                    Ok(Some(rescue)) => Box::new(RescueUi::new(rescue, stem)),
                    Ok(None) if asked => return self.notify(ctx, tr("The project holds no number that keeps it from being saved or opened")),
                    Err(e) if asked => return self.notify_error(ctx, e),
                    _ => return,
                }
            }
        };
        let (window, esc) = self.dialogs.window(ctx, tr("Rescue copy"), "rescue_copy", None);
        let mut open = !esc;
        let step = window.open(&mut open).resizable(false).show(ctx, |ui| dialog.ui(ui)).and_then(|shown| shown.inner).unwrap_or(Step::Stay);
        let done = match step {
            Step::Stay => !open,
            Step::Close => true,
            Step::Save => {
                let path = if FileIo::can_save_in_place() {
                    let ext = self.project_ext();
                    let picked = self.io.pick_save_in(io::projects_folder().as_deref(), &dialog.file_name(ext), (tr("OpenECraft project"), ext)).map(|p| io::with_ext(&p, ext));
                    picked.is_some().then_some(picked)
                } else {
                    Some(None)
                };
                path.is_some_and(|path| self.save_rescue(ctx, &dialog, path))
            }
        };
        if !done {
            self.rescue = Some(Rescuing::Asking(dialog));
        }
    }

    /// Writes the copy to the new file `path`, without one downloads it. False when it was not written.
    pub(super) fn save_rescue(&mut self, ctx: &egui::Context, dialog: &RescueUi, path: Option<String>) -> bool {
        let (Some(values), by, date) = (dialog.values(), self.user_name(), openecraft_ui::io::today()) else { return false };
        let written = match path {
            Some(path) => dialog.rescue().write(&values, &by, &date, Path::new(&path)).map(|_| Some(path)),
            None => dialog.rescue().copy(&values, &by, &date).and_then(|(copy, _)| {
                self.io.save_as(&dialog.file_name(io::PROJECT_EXT), (tr("OpenECraft project"), io::PROJECT_EXT), &copy.checked_json()?)
            }),
        };
        match written {
            Ok(Some(path)) => self.notify_ok(ctx, tr_fmt!("Copied the project to {}", io::short_name(&path))),
            Ok(None) => return false,
            Err(e) => {
                self.notify_error(ctx, tr_fmt!("Copying failed: {}", e));
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
