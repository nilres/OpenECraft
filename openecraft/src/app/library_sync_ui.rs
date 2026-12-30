//! The library sync in the window: the masters looked at as a project opens, the dialogs, and the library files other
//! programs change. A folder synchronized with may be on a share that is slow or does not answer: it is read by a job
//! ([`LibraryReads`], roadmap 3.14), and the window compares it with the project once that is over.

use super::after_files::Need;
use super::windows::name_line;
use super::App;
use egui::RichText;
use openecraft_core::model::standards::GENERAL;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome, Runner};
pub(crate) use openecraft_panes::app::library_sync_ui::*;
use std::path::{Path, PathBuf};

/// Seconds between two looks at the library files of the project folder.
const LIBRARY_POLL: f64 = 2.0;

/// The folders read beside the window for syncs. No action waits for them, and nobody waits for the threads: the program
/// closes while a share hangs. One thread at most reads a folder: a read asked for while another goes on there begins once
/// that is over, also when nobody wants that one any more, and so never shows a state from before it was asked for.
#[derive(Default)]
pub(crate) struct LibraryReads {
    list: Vec<LibraryRead>,
    /// The jobs still on their way whose result nobody wants any more, with the place they read ([`place`]).
    left: Vec<(PathBuf, Handle<Result<Source, String>>)>,
    /// The number of the last one.
    last: u64,
    /// Starts the jobs; none: on threads of their own.
    runner: Option<Runner>,
}

/// A folder read for a project.
struct LibraryRead {
    id: u64,
    project: u32,
    /// The project shown when it was asked for ([`crate::session::Session::shown_number`]): the result is of no other one.
    shown: u64,
    standard: String,
    folder: String,
    what: What,
    /// The number of the click that asked for it: the dialogs of one come together.
    click: u64,
    /// None: not begun yet.
    job: Option<Handle<Result<Source, String>>>,
    /// Its next step waits for the files of the projects.
    waits: bool,
}

/// What a folder is read for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// The master of a project just opened.
    Opened,
    /// The master, for the dialog the user asked for.
    Master,
    /// A folder the user picked, for the dialog.
    Folder,
    /// The folder of the dialog shown, whose plan is stale: the user clicked Synchronize.
    Again,
    /// The same for a dialog that came back from waiting: nobody clicked.
    Waited,
    /// The folder of the dialog shown, for what can be sent back.
    Send,
}

impl LibraryRead {
    fn is_over(&self) -> bool {
        self.job.as_ref().is_some_and(Handle::is_over)
    }
}

impl LibraryReads {
    /// The read of `project` that can go on. The masters of a project just opened go one after the other: what is taken
    /// from one is in the files before the next is read. What the user asked for waits for none of them, and only the
    /// dialogs of one click come together, in the order asked for.
    fn next(&self, project: u32) -> Option<u64> {
        let of = |opened: bool| self.list.iter().filter(move |r| r.project == project && (r.what == What::Opened) == opened);
        let can_start = |r: &LibraryRead| r.job.is_none() && !self.is_busy(&r.folder);
        let come = |r: &LibraryRead| of(false).filter(|other| other.click == r.click).all(LibraryRead::is_over);
        let asked = of(false).find(|r| can_start(r)).or_else(|| of(false).find(|r| come(r)));
        asked.or_else(|| of(true).next().filter(|r| can_start(r) || r.is_over())).map(|r| r.id)
    }

    /// Whether a thread reads `folder`, wanted or not.
    fn is_busy(&self, folder: &str) -> bool {
        let at = place(folder);
        self.left.iter().any(|(left, job)| *left == at && !job.is_over()) || self.list.iter().any(|r| r.job.as_ref().is_some_and(|job| !job.is_over()) && place(&r.folder) == at)
    }

    /// Whether masters of `project`, just opened, are still to be read.
    fn opens(&self, project: u32) -> bool {
        self.list.iter().any(|r| r.project == project && r.what == What::Opened)
    }

    /// Nobody wants the reads any more that `drop` names: they stop before their next file.
    fn drop_reads(&mut self, drop: impl Fn(&LibraryRead) -> bool) {
        for read in std::mem::take(&mut self.list) {
            if !drop(&read) {
                self.list.push(read);
            } else if let Some(job) = read.job.filter(|job| !job.is_over()) {
                job.cancel();
                self.left.push((place(&read.folder), job));
            }
        }
    }

    pub(super) fn forget(&mut self, project: u32) {
        self.drop_reads(|r| r.project == project);
    }

    /// The user took back what waits for the files of the projects.
    pub(super) fn take_back(&mut self) {
        self.drop_reads(|r| r.waits);
    }
}

/// What tells whether two names are of one folder, without asking the share: a manifest stands for its folder, and
/// Windows knows no case. Two shares or drives that lead to one folder are not seen.
fn place(folder: &str) -> PathBuf {
    let path = Path::new(folder);
    let dir = if openecraft_core::store::layout::is_manifest(path) { path.parent().unwrap_or(path) } else { path };
    let dir: PathBuf = dir.components().collect();
    if cfg!(windows) { dir.to_string_lossy().to_lowercase().into() } else { dir }
}

impl App {
    /// Looks at the library files of the project folder every [`LIBRARY_POLL`] seconds and
    /// reads those another program changed back as one undo step (roadmap 3.5). Not for a
    /// folder on the app's own file system (the browser's): only the app writes there.
    pub(super) fn watch_library(&mut self, ctx: &egui::Context) {
        if self.library_master_due.remove(&self.current) && openecraft_ui::io::has_file_system() {
            self.look_at_library_masters();
        }
        self.go_on_library_reads(ctx);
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
        self.library_reads.forget(project);
    }

    /// The master libraries of the project just opened (roadmap 3.5 PR 2), one of each standard that has one, General's
    /// last: the items newer than the project's are offered in the dialog of the sync, with their diff, one standard after
    /// the other; nothing is taken without it. A master that cannot be read is told, not asked again. Only a master
    /// this user trusted is read; another one is asked for ([`MasterTrust`]). What is taken from one is in the files before
    /// the next is read. They are read beside the window ([`App::go_on_library_reads`]).
    fn look_at_library_masters(&mut self) {
        self.library_reads.forget(self.current);
        self.library_sync_of(self.current);
        self.library_masters.asking.clear();
        self.library_sync = LibrarySyncUi { project: self.current, ..Default::default() };
        let standards = &self.session.prj.standards;
        let mut named: Vec<String> = standards.named().into_iter().filter(|s| standards.master(s).is_some()).map(String::from).collect();
        named.push(GENERAL.to_string());
        for standard in named {
            let Some(master) = self.library_masters.may_read(&standard, self.session.prj.standards.master(&standard)) else { continue };
            self.read_library_folder(&standard, master, What::Opened, None);
        }
    }

    /// Has `folder` read beside the window for the items of `standard` of the project in front, from the next frame on, in
    /// the place of a read for the same standard: that one may hang. `click`: the number of the click, when it asks for more
    /// than this one.
    fn read_library_folder(&mut self, standard: &str, folder: String, what: What, click: Option<u64>) {
        let (project, shown) = (self.current, self.session.shown_number());
        let reads = &mut self.library_reads;
        reads.drop_reads(|r| r.project == project && r.standard == standard);
        reads.last += 1;
        let (id, standard) = (reads.last, standard.to_string());
        reads.list.push(LibraryRead { id, project, shown, standard, folder, what, click: click.unwrap_or(id), job: None, waits: false });
    }

    /// Has the folder of the dialog shown read again.
    fn read_dialog_folder(&mut self, ctx: &egui::Context, what: What) {
        let Some((standard, folder)) = self.library_sync.dialog.as_ref().map(|d| (d.standard().to_string(), d.source.display().to_string())) else { return };
        self.read_library_folder(&standard, folder, what, None);
        ctx.request_repaint();
    }

    /// Goes on with the reads of library folders, each for the project it was asked for, whichever is in front: starts
    /// them, and takes the results once the files have the last edits. Between two edits. One for a project or branch that
    /// is shown no more is dropped.
    fn go_on_library_reads(&mut self, ctx: &egui::Context) {
        self.library_reads.left.retain(|(_, job)| !job.is_over());
        // A project that is left waits for none, and takes nothing more.
        if self.library_reads.list.is_empty() || self.leaving.is_some() {
            return;
        }
        let mut reads = std::mem::take(&mut self.library_reads);
        reads.drop_reads(|r| self.session_of(r.project).is_none_or(|session| session.shown_number() != r.shown));
        let projects: std::collections::BTreeSet<u32> = reads.list.iter().map(|r| r.project).collect();
        self.library_reads = reads;
        for project in projects {
            while !self.after_files.iter().any(|a| a.is_for(project, Need::Library)) {
                let Some(id) = self.library_reads.next(project) else { break };
                let busy = self.with_project(project, |app| {
                    if app.editor.busy() {
                        return true;
                    }
                    app.library_reads.list.iter_mut().filter(|r| r.id == id).for_each(|r| r.waits = true);
                    // The folder may be that of a project open in another window.
                    app.after_files(ctx, Need::Library, move |app, ctx| app.library_read_step(ctx, id));
                    false
                });
                if busy {
                    break;
                }
            }
        }
    }

    /// Starts the read `id` of the project in front or, once it is over, takes what it brought.
    fn library_read_step(&mut self, ctx: &egui::Context, id: u64) {
        let Some(at) = self.library_reads.list.iter().position(|r| r.id == id) else { return };
        // The project may name another master by now, or none: that one is not read, and nothing is taken from it.
        let LibraryRead { standard, folder, what, .. } = &self.library_reads.list[at];
        if matches!(what, What::Opened | What::Master) && self.session.prj.standards.master(standard) != Some(folder.as_str()) {
            self.library_reads.list.remove(at);
            return;
        }
        if self.library_reads.list[at].job.is_none() {
            // Another project may have begun to read it since this one waits for the files.
            if self.library_reads.is_busy(&self.library_reads.list[at].folder) {
                self.library_reads.list[at].waits = false;
                return;
            }
            let own = folder_of(&self.session);
            let runner = self.library_reads.runner.clone().unwrap_or_else(|| crate::jobs::runner(ctx));
            let read = &mut self.library_reads.list[at];
            read.waits = false;
            read.job = Some(start_read(&runner, read, own));
            return;
        }
        let LibraryRead { standard, folder, what, job, .. } = self.library_reads.list.remove(at);
        let source = match job.and_then(|job| job.take()) {
            Some(Outcome::Done(read)) => read,
            Some(Outcome::Failed(why)) => Err(why),
            _ => return,
        };
        match what {
            What::Opened => self.library_master_there(ctx, standard, source, App::library_master_read),
            What::Master => self.library_master_there(ctx, standard, source, App::show_library_sync),
            What::Folder => {
                let read = source.and_then(|source| SyncDialog::of(source, &mut self.session));
                self.show_library_sync(ctx, &standard, read);
            }
            What::Send | What::Again | What::Waited => {
                // Those of another project may be shown by now: they stay.
                let of_project = if self.library_sync.project == self.current { Some(&mut self.library_sync) } else { self.library_syncs.get_mut(&self.current) };
                // The dialog it was asked in may be closed, or be another one.
                let asked_in = of_project.filter(|ui| ui.dialog.as_ref().is_some_and(|d| d.standard() == standard && d.source.display().to_string() == folder));
                match asked_in {
                    Some(ui) if what == What::Send => ui.open_send_to(source, &mut self.session),
                    Some(ui) => ui.show_again(source, what == What::Again, &mut self.session),
                    None => {}
                }
            }
        }
    }

    /// The folders being read, in the status bar: one on a share that does not answer can be given up.
    pub(super) fn library_read_status(&mut self, ui: &mut egui::Ui) {
        let mut cancelled = None;
        // Also one that waits for a thread nobody wants any more to leave its folder.
        for read in self.library_reads.list.iter().filter(|r| r.job.is_some() || self.library_reads.is_busy(&r.folder)) {
            ui.label(RichText::new(format!("{}: {}", tr("Synchronize library"), read.folder)).small());
            ui.add(egui::Spinner::new().size(12.0));
            if ui.add(egui::Button::new(RichText::new(tr("Cancel")).small()).frame(false)).clicked() {
                cancelled = Some(read.id);
            }
            ui.separator();
        }
        if let Some(id) = cancelled {
            self.library_reads.drop_reads(|r| r.id == id);
        }
    }

    /// The dialogs of the project in front, without showing them in the place of those of another one.
    fn library_sync_waiting(&mut self) -> &mut LibrarySyncUi {
        let project = self.current;
        if self.library_sync.project == project {
            return &mut self.library_sync;
        }
        self.library_syncs.entry(project).or_insert_with(|| LibrarySyncUi { project, ..Default::default() })
    }

    /// A master library was read as the project opened: `read`.
    fn library_master_read(&mut self, ctx: &egui::Context, standard: &str, read: Result<SyncDialog, String>) {
        match read {
            Ok(dialog) if dialog.has_newer() => {
                self.notify_ok(ctx, if standard == GENERAL { tr("The master library has newer library items: check them before you synchronize").to_string() } else { tr_fmt!("The master library of the standard {} has newer library items: check them before you synchronize", standard) });
                self.library_sync_waiting().waiting.push_back(dialog);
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

    /// The dialog of the next standard that waits, if any. When the project changed while it waited its folder is read again
    /// at once, unless one is already read for it.
    fn next_library_sync(&mut self, ctx: &egui::Context) {
        self.library_sync.next(&mut self.session);
        if let Some(e) = self.library_sync.error.take() {
            self.notify_warning(ctx, e);
        }
        let Some(dialog) = &self.library_sync.dialog else { return };
        let is_read = self.library_reads.list.iter().any(|r| r.project == self.current && r.standard == dialog.standard());
        if dialog.is_stale(&self.session) && !is_read {
            self.read_dialog_folder(ctx, What::Waited);
        }
    }

    /// Synchronize library…: shows the plan of the sync of the items of `standard` from its master library,
    /// else from a folder the user picks (also with Other folder… of the dialog: `pick`), once the folder is read.
    /// A master this user has not trusted yet is asked for first.
    pub(super) fn start_library_sync(&mut self, ctx: &egui::Context, standard: &str, pick: bool) {
        self.ask_library_sync(ctx, standard, pick, None);
    }

    /// [`App::start_library_sync`] as one of several of the click `click`.
    fn ask_library_sync(&mut self, ctx: &egui::Context, standard: &str, pick: bool, click: Option<u64>) {
        let named = self.session.prj.standards.master(standard).filter(|_| !pick).map(String::from);
        let named = named.as_deref();
        // Only the question for a master not trusted yet comes at once: the dialog of another project waits meanwhile.
        if named.is_some_and(|master| !self.library_masters.trusted.contains(master)) {
            self.library_sync_of(self.current);
        }
        let master = self.library_masters.may_read(standard, named);
        if master.is_none() && named.is_some() {
            return;
        }
        let what = if master.is_some() { What::Master } else { What::Folder };
        let Some(folder) = master.or_else(openecraft_ui::io::pick_folder) else { return };
        self.read_library_folder(standard, folder, what, click);
        ctx.request_repaint();
    }

    /// Shows what a sync the user asked for brought. While the dialog of another standard or project is shown, which the user
    /// may be working in, it waits until that is closed.
    fn show_library_sync(&mut self, ctx: &egui::Context, _standard: &str, read: Result<SyncDialog, String>) {
        let dialog = match read {
            Ok(dialog) => dialog,
            Err(e) => return self.notify_error(ctx, e),
        };
        // What only waits is not shown: it does not keep this one back.
        if self.library_sync.dialog.is_none() && self.library_masters.asking.is_empty() {
            self.library_sync_of(self.current);
        }
        let source = dialog.source.display().to_string();
        let in_front = self.library_sync.project == self.current;
        if !self.library_sync_waiting().show(dialog) || !in_front {
            self.notify_ok(ctx, tr_fmt!("The library in {} was read. It is shown once the open dialog is closed", source));
        }
    }

    /// Gives `then` the plan of a sync of the items of `standard` from its master library, read as `master`; when the project
    /// follows it (`set_library_follow`, roadmap 3.8) its newer items are taken first, as one undo step, and the plan of what is
    /// left is made once the files have them. Called where the files of the project have its last edits.
    fn library_master_there(&mut self, ctx: &egui::Context, standard: String, master: Result<Source, String>, then: fn(&mut App, &egui::Context, &str, Result<SyncDialog, String>)) {
        let master = match master {
            Ok(master) => master,
            Err(e) => return then(self, ctx, &standard, Err(e)),
        };
        if !self.session.prj.standards.follows(&standard) {
            let read = SyncDialog::of(master, &mut self.session);
            return then(self, ctx, &standard, read);
        }
        match take_followed(master, &mut self.session) {
            Ok((0, dialog)) => then(self, ctx, &standard, Ok(dialog)),
            Ok((n, dialog)) => {
                self.session.refresh_analysis(&self.plugins);
                self.notify_ok(ctx, tr_fmt!("{} library items taken from the master library the project follows", n));
                self.after_files(ctx, Need::Library, move |app, ctx| {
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
            self.library_reads.last += 1;
            let click = self.library_reads.last;
            // The first comes first, the others once it is closed.
            for standard in &standards {
                self.ask_library_sync(ctx, standard, false, Some(click));
            }
        } else if !open {
            self.library_masters.asking.remove(0);
        }
    }

    /// The dialogs of the sync, of one project after the other, whichever is in front: they are drawn in the main window,
    /// which a click there brings to the front.
    pub(super) fn library_sync_window(&mut self, ctx: &egui::Context) {
        // What waits until all masters of its project are read keeps no dialog of another project back.
        let has_to_wait = |ui: &LibrarySyncUi, asking: bool| ui.dialog.is_none() && !asking && self.library_reads.opens(ui.project);
        if !self.library_sync_asks() || has_to_wait(&self.library_sync, !self.library_masters.asking.is_empty()) {
            let next = self.library_syncs.values().find(|ui| !has_to_wait(ui, !ui.asking.is_empty())).map(|ui| ui.project);
            let Some(next) = next else { return };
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
            if !self.library_sync.waiting.is_empty() && !self.waits_for_files(Need::Library) && !self.library_reads.opens(self.current) {
                self.close_library_sync(ctx);
            }
            return;
        }
        let name = self.name_among_others(self.current);
        let waits = self.waits_for_files(Need::Library);
        // What the user asked for in this dialog is being read: it can be closed, as the share may not answer.
        let standard = self.library_sync.dialog.as_ref().map_or(GENERAL, |d| d.standard()).to_string();
        let reads = self.library_reads.list.iter().any(|r| r.project == self.current && r.what != What::Opened && r.standard == standard);
        let (window, esc) = self.dialogs.window(ctx, tr("Synchronize library"), "library_sync", None);
        let mut open = !esc;
        let mut action = None;
        window.open(&mut open).default_size([820.0, 520.0]).resizable(true).show(ctx, |ui| {
            name_line(ui, name.as_deref());
            if waits || reads {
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
            Some(Action::Choose) => self.start_library_sync(ctx, &standard, true),
            Some(Action::OpenSend) => self.read_dialog_folder(ctx, What::Send),
            Some(Action::Send) => self.after_files(ctx, Need::Library, App::send_library_items),
            Some(Action::Close) => open = false,
            None => {}
        }
        if !open {
            // Nothing of what is still read for this dialog is shown later.
            let project = self.current;
            self.library_reads.drop_reads(|r| r.project == project && r.what != What::Opened && r.standard == standard);
            self.close_library_sync(ctx);
        }
    }

    /// Apply of the dialog of the sync. When the project changed since the plan was made nothing is taken: the folder is read
    /// again first, as others may have changed it too.
    fn take_library_sync(&mut self, ctx: &egui::Context) {
        self.library_sync_of(self.current);
        let Some(dialog) = self.library_sync.dialog.as_mut() else { return };
        if dialog.is_stale(&self.session) {
            return self.read_dialog_folder(ctx, What::Again);
        }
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

/// Starts the job that reads the folder of `read`; `own`: the folder of the project.
fn start_read(runner: &Runner, read: &LibraryRead, own: Option<PathBuf>) -> Handle<Result<Source, String>> {
    let (folder, standard, what, lang) = (PathBuf::from(&read.folder), read.standard.clone(), read.what, openecraft_i18n::lang());
    runner.start("", move |ctx: &openecraft_jobs::Ctx| {
        openecraft_i18n::with_lang(lang, || {
            let fs = openecraft_core::fsys::native();
            match what {
                What::Send => Source::read_target(fs, own.as_deref(), &folder, &standard, &|| ctx.cancelled()),
                _ => Source::read_until(fs, &folder, &standard, &|| ctx.cancelled()),
            }
        })
    })
}

#[cfg(test)]
mod tests;
