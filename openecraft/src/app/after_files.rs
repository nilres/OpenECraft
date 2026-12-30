//! What needs the files of a project with its last edits waits for them in the frames (roadmap 3.14): git, the library sync,
//! branches, a copy, a folder to reorganise. The folder is written beside the window meanwhile
//! ([`crate::session::Session::settle`]), and what waits runs once that is over, in the order it was asked for. After a fold
//! that failed it runs too, and tells what it cannot do. Leaving a project comes after all of it; closing waits for the saves
//! and copies and drops the rest ([`App::go_on_leaving`]).

use super::App;
use crate::session::Session;
use super::Replace;
use crate::dock::Pane;
use openecraft_i18n::tr;

/// What waits for the files of a project.
pub(super) struct AfterFiles {
    project: u32,
    /// What the project showed when it was asked for.
    shown: Shown,
    need: Need,
    /// How often steps made meanwhile were waited for too.
    again: u32,
    /// The project it opens over this one, whose window shows only that meanwhile.
    opens: Option<String>,
    run: Run,
}

/// So often steps made while it waited are written beside the window too; then what waits writes them itself, so that nobody
/// who goes on editing holds it up.
const AGAIN: u32 = 3;

/// The file and the branch of a project, and its number ([`Session::shown_number`]).
type Shown = (Option<String>, Option<String>, u64);

/// What runs once the files are written.
type Run = Box<dyn FnOnce(&mut App, &egui::Context)>;

/// What it is, for the views that offer it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Need {
    Reorganize,
    Git,
    Branches,
    /// The sync of the library with a folder that may be that of another open project.
    Library,
    /// Definitions of a file are taken where the history of the project has none newer.
    Import,
    SaveAs,
    /// The files of the project are copied.
    Copy,
    /// Those of projects of the database, which may be open.
    Copies,
    /// They are packed by a job, which ends with the program.
    Archive,
    /// Files are read that may be those of any open project.
    Read,
    /// Another project takes the place of this one.
    Open,
}

impl AfterFiles {
    /// Whether it is something of `need` for `project`.
    pub(super) fn is_for(&self, project: u32, need: Need) -> bool {
        self.project == project && self.need == need
    }
}

impl Need {
    /// The files of all open projects are waited for.
    fn of_all(self) -> bool {
        matches!(self, Need::Library | Need::Copies | Need::Read | Need::Open)
    }

    /// An edit still open is to be in the files: it ends. Else it goes on.
    fn ends_edit(self) -> bool {
        !matches!(self, Need::Copy | Need::Copies | Need::Archive | Need::Read)
    }

    /// Closing the program waits for it: the user counts on the files it writes.
    fn before_closing(self) -> bool {
        matches!(self, Need::SaveAs | Need::Copy | Need::Copies)
    }
}

fn shown(session: &Session) -> Shown {
    (session.file_name.clone(), session.branch_name().map(str::to_string), session.shown_number())
}

/// Whether the session still shows `before`; one saved as another file since does.
fn still_shows(session: &Session, before: &Shown) -> bool {
    let now = shown(session);
    now.2 == before.2 || (&now.0, &now.1) == (&before.0, &before.1)
}

impl App {
    /// Runs `run` on the project in front once the files have its last edits: now, where nothing is left to write or nothing
    /// can be done beside the window.
    pub(super) fn after_files(&mut self, ctx: &egui::Context, need: Need, run: impl FnOnce(&mut App, &egui::Context) + 'static) {
        self.queue(ctx, need, None, run);
    }

    /// [`App::after_files`] for the project `name`, read already, that takes the place of the one in front.
    pub(super) fn open_after_files(&mut self, ctx: &egui::Context, name: String, run: impl FnOnce(&mut App, &egui::Context) + 'static) {
        self.queue(ctx, Need::Open, Some(name), run);
    }

    fn queue(&mut self, ctx: &egui::Context, need: Need, opens: Option<String>, run: impl FnOnce(&mut App, &egui::Context) + 'static) {
        if need.ends_edit() && self.session.commit(true) {
            self.editor.cancel();
        }
        // What a job or a merge holds the files for is refused, not waited for.
        let ready = self.session.files_held() || if need.of_all() { self.folders_settled() } else { self.session.is_settled() };
        if ready && !self.after_files.iter().any(|a| a.project == self.current) {
            return run(self, ctx);
        }
        self.after_files.push(AfterFiles { project: self.current, shown: shown(&self.session), need, again: 0, opens, run: Box::new(run) });
        ctx.request_repaint();
    }

    /// Whether something of `need` waits for the files of the project in front: it is not offered again meanwhile.
    pub(super) fn waits_for_files(&self, need: Need) -> bool {
        self.after_files.iter().any(|a| a.is_for(self.current, need))
    }

    /// The project that waits to be opened ([`App::open_after_files`]): nothing is edited until it is.
    pub(super) fn opens_after_files(&self) -> Option<&str> {
        self.after_files.iter().find_map(|a| a.opens.as_deref())
    }

    pub(super) fn cancel_open_after_files(&mut self) {
        let waited = self.after_files.len();
        self.after_files.retain(|a| a.opens.is_none());
        if self.after_files.len() < waited {
            self.stop_settling();
        }
    }

    /// A Save as of the project in front waits already: a second one is refused with a message.
    pub(super) fn save_as_waits(&mut self, ctx: &egui::Context) -> bool {
        let waits = self.waits_for_files(Need::SaveAs);
        if waits {
            self.notify_warning(ctx, tr("The project is being saved."));
        }
        waits
    }

    /// The projects that `goes` names close: what that does not wait for is dropped, and told, as the window may stay. Whether
    /// saves and copies of them still wait.
    pub(super) fn drop_for_closing(&mut self, ctx: &egui::Context, goes: impl Fn(u32) -> bool) -> bool {
        let waited = self.after_files.len();
        self.after_files.retain(|a| a.need.before_closing() || !goes(a.project));
        if self.after_files.len() < waited {
            self.notify_warning(ctx, tr("What waited for the files of the project was not done: the window closes"));
        }
        self.after_files.iter().any(|a| goes(a.project))
    }

    /// What was not done so far, and whether the user is asked something: a save or copy that adds to that was not made.
    fn trouble(&self) -> (u64, bool) {
        (self.failures, self.project_asked() || !self.changed_files.is_empty())
    }

    /// [`App::go_on_after_files`] while the program closes: the window stays when a save or copy was not made since that was
    /// asked for, whichever part of a frame told it.
    pub(super) fn go_on_closing(&mut self, ctx: &egui::Context) {
        self.drop_for_closing(ctx, |_| true);
        self.go_on_after_files(ctx);
        if self.unmade != self.unmade_before && matches!(self.leaving, Some((_, Replace::Close { .. }))) {
            self.leaving = None;
        }
    }

    /// Goes on with the first of what waits ([`App::after_files`]).
    pub(super) fn go_on_after_files(&mut self, ctx: &egui::Context) {
        let Some(AfterFiles { project, need, .. }) = self.after_files.first() else { return };
        let (project, need) = (*project, *need);
        if self.session_of(project).is_none_or(|session| !still_shows(session, &self.after_files[0].shown)) {
            self.after_files.remove(0);
            self.unmade += u64::from(need.before_closing());
            self.stop_settling();
            ctx.request_repaint();
            return self.tell_dropped(ctx);
        }
        let ends = |other: u32| other == project && need.ends_edit();
        if !self.settle_folders(ctx, |other| other == project || need.of_all(), ends) {
            return;
        }
        ctx.request_repaint();
        // What was edited since goes too: it is written first.
        let written = !need.ends_edit()
            || self.with_project(project, |app| {
                if app.session.commit(true) {
                    app.editor.cancel();
                }
                app.session.stop_settling();
                app.session.is_settled()
            });
        if !written && self.after_files[0].again < AGAIN {
            self.after_files[0].again += 1;
            return;
        }
        let AfterFiles { run, .. } = self.after_files.remove(0);
        // What it asks for itself waits for what it changes.
        self.stop_settling();
        if need == Need::Open {
            // It stays in front with the project opened.
            self.bring_to_front(project);
            return run(self, ctx);
        }
        let before = self.trouble();
        self.with_project(project, |app| run(app, ctx));
        let after = self.trouble();
        if need.before_closing() && (after.0 != before.0 || after.1 && !before.1) {
            self.unmade += 1;
            // The window of the project was closed: it comes back.
            if self.projects.orphans(&self.shell.windows).contains(&project) {
                self.shell.windows.open(&mut self.dock, Pane::Project(project));
            }
        }
    }

    /// What waited cannot be done any more.
    pub(super) fn tell_dropped(&mut self, ctx: &egui::Context) {
        self.failures += 1;
        self.notify_warning(ctx, tr("What waited for the files of the project was not done: another project or branch is shown there now"));
    }

    /// Nothing waits for the project folders any more: folds are made when they are due.
    pub(super) fn stop_settling(&mut self) {
        self.session.stop_settling();
        self.parked.iter_mut().for_each(|p| p.session.stop_settling());
    }
}

#[cfg(test)]
mod tests;
