use super::after_files::Need;
use super::windows::name_line;
use super::App;
use openecraft_core::model::standards::GENERAL;
use openecraft_i18n::{tr, tr_fmt};
pub(crate) use openecraft_panes::app::library_sync_ui::*;

/// Seconds between two looks at the library files of the project folder.
const LIBRARY_POLL: f64 = 2.0;

impl App {
    /// Looks at the library files of the project folder every [`LIBRARY_POLL`] seconds and
    /// reads those another program changed back as one undo step (roadmap 3.5). Not for a
    /// folder on the app's own file system (the browser's): only the app writes there.
    pub(super) fn watch_library(&mut self, ctx: &egui::Context) {
        if self.library_master_due.remove(&self.current) && openecraft_ui::io::has_file_system() {
            self.look_at_library_masters(ctx);
        }
        if self.session.on_own_file_system() || !self.session.saves_per_operation() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LIBRARY_POLL));
        let now = ctx.input(|i| i.time);
        if (now - self.library_polled).abs() < LIBRARY_POLL {
            return;
        }
        self.library_polled = now;
        let Some(seen) = self.session.poll_library() else { return };
        self.tell_library_files(ctx, seen);
    }

    /// Check library files: every library file of the project folder read and hashed, those
    /// another program changed applied as one undo step (roadmap 3.5 PR 3).
    pub(super) fn check_library_files(&mut self, ctx: &egui::Context) {
        self.after_files(ctx, Need::Library, |app, ctx| app.look_at_library_files(ctx));
    }

    fn look_at_library_files(&mut self, ctx: &egui::Context) {
        match self.session.check_library(openecraft_core::engine::Origin::Editor) {
            Some(seen) if seen.is_empty() => self.notify_ok(ctx, tr("No library file was changed by another program")),
            Some(seen) => self.tell_library_files(ctx, seen),
            None => self.notify_warning(ctx, tr("The library files cannot be checked now: the project is not in a project folder, or an edit is open")),
        }
    }

    fn tell_library_files(&mut self, ctx: &egui::Context, seen: openecraft_session::session::LibraryFiles) {
        if !seen.applied.is_empty() {
            self.session.refresh_analysis(&self.plugins);
            self.notify_ok(ctx, tr_fmt!("Library files changed by another program were applied ({}): {}", seen.applied.len(), seen.applied.join(", ")));
        }
        for invalid in seen.notes.into_iter().chain(seen.invalid) {
            self.notify_warning(ctx, invalid);
        }
    }

    /// Whether the user has a question or a plan of the sync to answer.
    fn library_sync_asks(&self) -> bool {
        self.library_sync.dialog.is_some() || !self.library_sync.waiting.is_empty() || !self.library_masters.asking.is_empty()
    }

    /// Takes up the dialogs and questions of `project`; those of the project before wait.
    fn library_sync_of(&mut self, project: u32) {
        if self.library_sync.project == project {
            return;
        }
        let asks = self.library_sync_asks();
        let mut next = self.library_syncs.remove(&project).unwrap_or_else(|| LibrarySyncUi { project, ..Default::default() });
        let asking = std::mem::replace(&mut self.library_masters.asking, std::mem::take(&mut next.asking));
        let before = LibrarySyncUi { asking, ..std::mem::replace(&mut self.library_sync, next) };
        if asks {
            self.library_syncs.insert(before.project, before);
        }
    }

    /// The window of `project` was closed.
    pub(super) fn forget_library_sync(&mut self, project: u32) {
        if self.library_sync.project == project {
            self.library_sync_of(crate::projects::MAIN);
        }
        self.library_syncs.remove(&project);
        self.library_master_due.remove(&project);
    }

    /// The master libraries of the project just opened (roadmap 3.5 PR 2), one of each standard that has one, General's
    /// last: the items newer than the project's are offered in the dialog of the sync, with their diff, one standard after
    /// the other; nothing is taken without it. A master that cannot be read is told, not asked again. Only a master
    /// this user trusted is read; another one is asked for ([`MasterTrust`]). What is taken from one is in the files before
    /// the next is read.
    fn look_at_library_masters(&mut self, ctx: &egui::Context) {
        self.library_sync_of(self.current);
        self.library_masters.asking.clear();
        self.library_sync = LibrarySyncUi { project: self.current, ..Default::default() };
        let standards = &self.session.prj.standards;
        let mut named: Vec<String> = standards.named().into_iter().filter(|s| standards.master(s).is_some()).map(String::from).collect();
        named.push(GENERAL.to_string());
        // shortcut: read on the editor's thread, a master on a slow share holds the frame; a job when that hurts.
        for standard in named {
            let Some(master) = self.library_masters.may_read(&standard, self.session.prj.standards.master(&standard)) else { continue };
            self.after_files(ctx, Need::Library, move |app, ctx| app.read_library_master(ctx, standard, &master, App::library_master_read));
        }
    }

    /// A master library was read as the project opened: `read`.
    fn library_master_read(&mut self, ctx: &egui::Context, standard: &str, read: Result<SyncDialog, String>) {
        match read {
            Ok(dialog) if dialog.has_newer() => {
                self.notify_ok(ctx, if standard == GENERAL { tr("The master library has newer library items: check them before you synchronize").to_string() } else { tr_fmt!("The master library of the standard {} has newer library items: check them before you synchronize", standard) });
                self.library_sync.waiting.push_back(dialog);
            }
            Ok(_) => {}
            Err(e) => self.notify_warning(ctx, if standard == GENERAL { tr_fmt!("The master library could not be read: {}", e) } else { tr_fmt!("The master library of the standard {} could not be read: {}", standard, e) }),
        }
    }

    /// The dialog shown closes, if any, and the next one that waits is made for the project as its files have it.
    fn close_library_sync(&mut self, ctx: &egui::Context) {
        self.after_files(ctx, Need::Library, |app, ctx| {
            app.library_sync_of(app.current);
            app.next_library_sync(ctx);
        });
    }

    /// The dialog of the next standard that waits, if any.
    fn next_library_sync(&mut self, ctx: &egui::Context) {
        self.library_sync.next(&mut self.session);
        if let Some(e) = self.library_sync.error.take() {
            self.notify_warning(ctx, e);
        }
    }

    /// Synchronize library…: shows the plan of the sync of the items of `standard` from its master library,
    /// else from a folder the user picks (also with Other folder… of the dialog: `pick`).
    /// A master this user has not trusted yet is asked for first.
    pub(super) fn start_library_sync(&mut self, ctx: &egui::Context, standard: &str, pick: bool) {
        self.library_sync_of(self.current);
        let named = self.session.prj.standards.master(standard).filter(|_| !pick);
        let master = self.library_masters.may_read(standard, named);
        if master.is_none() && named.is_some() {
            return;
        }
        let from_master = master.is_some();
        let Some(folder) = master.or_else(openecraft_ui::io::pick_folder) else { return };
        let standard = standard.to_string();
        // The folder may be that of a project open in another window.
        self.after_files(ctx, Need::Library, move |app, ctx| {
            if from_master {
                return app.read_library_master(ctx, standard, &folder, App::show_library_sync);
            }
            let read = SyncDialog::read(openecraft_core::fsys::native(), &mut app.session, std::path::Path::new(&folder), &standard);
            app.show_library_sync(ctx, &standard, read);
        });
    }

    fn show_library_sync(&mut self, ctx: &egui::Context, _standard: &str, read: Result<SyncDialog, String>) {
        self.library_sync_of(self.current);
        match read {
            Ok(dialog) => self.library_sync.show(dialog),
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Gives `then` the plan of a sync of the items of `standard` from its master library `master`; when the project follows
    /// it (`set_library_follow`, roadmap 3.8) its newer items are taken first, as one undo step, and the plan of what is left
    /// is made once the files have them. Called where the files of the project have its last edits.
    fn read_library_master(&mut self, ctx: &egui::Context, standard: String, master: &str, then: fn(&mut App, &egui::Context, &str, Result<SyncDialog, String>)) {
        self.library_sync_of(self.current);
        let (fs, master) = (openecraft_core::fsys::native(), std::path::Path::new(master));
        if !self.session.prj.standards.follows(&standard) {
            let read = SyncDialog::read(fs, &mut self.session, master, &standard);
            return then(self, ctx, &standard, read);
        }
        match take_followed(fs, &mut self.session, master, &standard) {
            Ok((0, dialog)) => then(self, ctx, &standard, Ok(dialog)),
            Ok((n, dialog)) => {
                self.session.refresh_analysis(&self.plugins);
                self.notify_ok(ctx, tr_fmt!("{} library items taken from the master library the project follows", n));
                self.after_files(ctx, Need::Library, move |app, ctx| {
                    app.library_sync_of(app.current);
                    let read = dialog.replan(&mut app.session);
                    then(app, ctx, &standard, read);
                });
            }
            Err(e) => then(self, ctx, &standard, Err(e)),
        }
    }

    /// What the pane *Standards* asked for: a master folder chosen there is read without asking, and a sync shows its dialog.
    pub(super) fn standards_asked(&mut self, ctx: &egui::Context) {
        if let Some(folder) = self.standards_ui.chosen.take() {
            self.library_masters.trust(&folder);
        }
        if let Some(standard) = self.standards_ui.sync.take() {
            self.start_library_sync(ctx, &standard, false);
        }
    }

    /// The question for a master library this user has not trusted yet: Check trusts the
    /// folder and compares the project with it. Several are asked for one after the other.
    fn library_master_window(&mut self, ctx: &egui::Context) {
        let Some((standard, folder)) = self.library_masters.asking.first().cloned() else { return };
        let name = self.name_among_others(self.current);
        let (window, esc) = self.dialogs.window(ctx, tr("Master library"), "library_master", None);
        let mut open = !esc;
        let mut check = false;
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            name_line(ui, name.as_deref());
            if standard != GENERAL {
                ui.label(tr_fmt!("Standard: {}", standard));
            }
            ui.label(tr_fmt!("The project names the master library {}, which this computer has not read for you yet. It is read only when you check it, and from then on when a project names it.", folder));
            check = ui.button(tr("Check master library")).clicked();
        });
        if check {
            // The folder may be that of several standards: all of them are read now.
            let standards: Vec<String> = self.library_masters.asking.iter().filter(|(_, f)| *f == folder).map(|(s, _)| s.clone()).collect();
            self.library_masters.trust(&folder);
            for standard in standards.iter().rev() {
                self.start_library_sync(ctx, standard, false);
            }
        } else if !open {
            self.library_masters.asking.remove(0);
        }
    }

    /// The dialogs of the sync, of one project after the other, whichever is in front: they are drawn in the main window,
    /// which a click there brings to the front.
    pub(super) fn library_sync_window(&mut self, ctx: &egui::Context) {
        if !self.library_sync_asks() {
            let Some(next) = self.library_syncs.keys().next().copied() else { return };
            self.library_sync_of(next);
        }
        // A plan of one project is not taken into another.
        let project = self.library_sync.project;
        if self.session_of(project).is_some() {
            self.with_project(project, |app| app.library_sync_dialogs(ctx));
        }
    }

    /// The question or the plan of the project shown.
    fn library_sync_dialogs(&mut self, ctx: &egui::Context) {
        self.library_master_window(ctx);
        if self.library_sync.dialog.is_none() {
            // All masters of the project are read first.
            if !self.library_sync.waiting.is_empty() && !self.waits_for_files(Need::Library) {
                self.close_library_sync(ctx);
            }
            return;
        }
        let name = self.name_among_others(self.current);
        let waits = self.waits_for_files(Need::Library);
        let (window, esc) = self.dialogs.window(ctx, tr("Synchronize library"), "library_sync", None);
        let mut open = !esc;
        let mut action = None;
        window.open(&mut open).default_size([820.0, 520.0]).resizable(true).show(ctx, |ui| {
            name_line(ui, name.as_deref());
            if waits {
                ui.disable();
            }
            action = library_sync_body(&mut self.library_sync, ui);
        });
        if waits {
            // Closed once what was asked for is done.
            return;
        }
        match action {
            Some(Action::Apply) => self.after_files(ctx, Need::Library, App::take_library_sync),
            Some(Action::Choose) => {
                let standard = self.library_sync.dialog.as_ref().map_or(GENERAL, |d| d.standard()).to_string();
                self.start_library_sync(ctx, &standard, true);
            }
            Some(Action::OpenSend) => self.after_files(ctx, Need::Library, |app, _| {
                app.library_sync_of(app.current);
                app.library_sync.open_send(&mut app.session);
            }),
            Some(Action::Send) => self.after_files(ctx, Need::Library, App::send_library_items),
            Some(Action::Close) => open = false,
            None => {}
        }
        if !open {
            self.close_library_sync(ctx);
        }
    }

    /// Apply of the dialog of the sync.
    fn take_library_sync(&mut self, ctx: &egui::Context) {
        self.library_sync_of(self.current);
        let Some(dialog) = self.library_sync.dialog.as_mut() else { return };
        match dialog.apply(&mut self.session) {
            Ok(n) => {
                self.session.refresh_analysis(&self.plugins);
                self.notify_ok(ctx, tr_fmt!("{} library items synchronized", n));
                self.close_library_sync(ctx);
            }
            Err(e) => self.library_sync.error = Some(e),
        }
    }

    /// Send of the dialog.
    fn send_library_items(&mut self, ctx: &egui::Context) {
        self.library_sync_of(self.current);
        if let Some(sent) = self.library_sync.send(&mut self.session) {
            self.notify_ok(ctx, tr_fmt!("{} library items sent", sent.sent.len()));
            for note in sent.plan.unsure.into_iter().chain(sent.notes) {
                self.notify_warning(ctx, note);
            }
        }
    }
}
