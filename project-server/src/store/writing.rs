//! A write of a project in three steps, so that the store is free while the disk works: the store gives a [`Write`]
//! ([`Prepared`], [`Store::begin`]), [`Write::run`] writes the files without the store, and
//! [`Store::finish`] takes over what came of it. From the first to the last step nobody else may write the project
//! (`crate::project_locks`); [`Store::save`] and [`Store::create`] make the three steps at once.
//!
//! The save counts as made once its files are recorded ([`FolderStore::save_recorded`]): nothing after it fails it.
//! When the second step is broken off by a panic nobody knows on which side it was: the project is read again from its
//! files ([`Store::interrupted`], [`Store::reread`]).

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A new project: nothing of it stays when it cannot be written.
    New,
    Save,
    /// The project is stored, its state file is not.
    Record,
    /// The project is stored, but its save is recorded only: its files are to take their places.
    Finish,
}

/// A project ready to be stored, compared with the stored one without the store: that takes long for a large project.
pub struct Prepared {
    name: String,
    /// [`Kind::Record`]: it is as it is stored.
    kind: Kind,
    entry: Entry,
    raised_from: Option<FileFormat>,
}

impl Prepared {
    /// Whether the project stays as it is stored.
    pub fn is_as_stored(&self) -> bool {
        self.kind == Kind::Record
    }

    /// `project` as the revision of `user` at `now` that follows `old`, the project `name` as it is stored: nobody may
    /// store another one before it is.
    pub fn save(name: &str, old: &Entry, mut project: Project, user: &str, now: u64) -> io::Result<Prepared> {
        refuse_newer(&project)?;
        project.next_id = old.next_id;
        project.format = project.file_format();
        let name = name.to_string();
        if project == old.project {
            return Ok(Prepared { name, kind: Kind::Record, entry: old.clone(), raised_from: None });
        }
        let mut meta = old.meta.clone();
        meta.changed(user, now);
        let revision = old.revision + 1;
        let mut saves = old.saves.clone();
        saves.push(Saved { revision, user: user.into(), at: now, targets: changes(&old.project, &project).into_iter().collect() });
        saves.drain(..saves.len().saturating_sub(KEPT_SAVES));
        let raised_from = Some(old.format).filter(|from| *from < project.format);
        let entry = Entry { format: project.format, project, revision, next_id: old.next_id, meta, copied_from: old.copied_from.clone(), saves };
        Ok(Prepared { name, kind: Kind::Save, entry, raised_from })
    }

    /// `project` as the new project `name` of `user`, made at `now`; `from`: the project it is a copy of.
    pub fn create(name: &str, mut project: Project, user: &str, now: u64, from: Option<CopySource>) -> io::Result<Prepared> {
        refuse_newer(&project)?;
        project.normalize();
        project.format = project.file_format();
        let (next_id, format) = (project.next_id, project.format);
        let entry = Entry { project, revision: 1, next_id, meta: ProjectMeta::created(user, now), copied_from: from, format, saves: Vec::new() };
        Ok(Prepared { name: name.to_string(), kind: Kind::New, entry, raised_from: None })
    }

    /// The file format its files get.
    pub fn format(&self) -> FileFormat {
        self.entry.format
    }
}

/// What the store wants written.
pub enum Begun {
    /// The project is stored as it is, with this revision.
    Stored(u64),
    Write(Box<Write>),
}

/// The files of a project to write: everything the second step needs.
pub struct Write {
    dir: Option<PathBuf>,
    pub name: String,
    kind: Kind,
    /// The project as it is stored after the write.
    entry: Entry,
    /// The file format of its files before, when this write raises it.
    raised_from: Option<FileFormat>,
    /// What is known of its files.
    files: Option<Tracked>,
    /// The revision before, when it is not recorded yet.
    due: Option<Entry>,
    #[cfg(test)]
    pub gate: Option<Gate>,
}

/// Called in the second step of a write, in the tests.
#[cfg(test)]
pub type Gate = std::sync::Arc<dyn Fn(Point) + Send + Sync>;

/// Where a [`Gate`] is called.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Point {
    /// A save is compared with the stored project and not merged into it yet (`routes::save`).
    Compared,
    /// Before anything is written.
    Before,
    /// The files another program changed are kept ([`backup::keep_changed`]) and not replaced yet.
    Kept,
    /// The files are new, the state file is not.
    Made,
    /// Before a skipped project is looked at.
    Look,
}

/// What came of a [`Write`].
pub struct Written {
    name: String,
    kind: Kind,
    entry: Entry,
    files: Option<Tracked>,
    /// What was out of order in its files and dealt with, for the administrators; also when the write failed.
    notes: Vec<String>,
    /// The save counts: the files are recorded.
    made: bool,
    /// The stored revision is not recorded in the state file.
    due: bool,
    /// Why the recorded save could not be finished, where its files do not tell ([`why_unfinished`]).
    unfinished: Option<String>,
    error: Option<io::Error>,
}

impl Write {
    /// Writes the files; the store is not needed meanwhile.
    pub fn run(self) -> Written {
        #[cfg(test)]
        let gate = self.gate.clone();
        #[cfg(test)]
        let at = |point: Point| gate.iter().for_each(|gate| gate(point));
        #[cfg(test)]
        at(Point::Before);
        #[cfg(test)]
        let kept = || at(Point::Kept);
        #[cfg(not(test))]
        let kept = || ();
        let Write { dir, name, kind, entry, raised_from, files, due, .. } = self;
        let mut written = Written { name, kind, entry, files, notes: Vec::new(), made: false, due: due.is_some(), unfinished: None, error: None };
        let Some(dir) = dir else {
            written.made = true;
            return written;
        };
        if kind == Kind::Finish {
            // An error leaves it as it is: tried again later.
            let path = index(&dir, &written.name);
            let mut done = FolderStore::finish_recorded(&path, &mut written.files);
            written.notes = taken_notes(&mut written.files);
            // A file another program changed first: the server's project counts as at every save, before a restart takes theirs.
            if done.is_ok() && written.files.as_ref().is_some_and(Tracked::lacks_files) {
                let (saved, copy) = save_over(&dir, &written.name, &written.entry, &mut written.files, &kept);
                done = saved.map(|_| {
                    written.notes.extend(taken_notes(&mut written.files));
                    tell_replaced(&written.name, &written.files, copy, &mut written.notes);
                });
                written.unfinished = done.as_ref().err().cloned();
            }
            if let Err(e) = done {
                log::info!("the save of {} is not finished yet: {e}", written.name);
            }
            written.made = true;
            return written;
        }
        if let Some(before) = &due {
            // One revision at most is not recorded: with a second one a restart would give the number of the first to the
            // files of the second, and a client that knows the first would count as up to date.
            if let Err(e) = write_state(&dir, &written.name, before, written.files.as_ref()) {
                written.error = Some(io::Error::other(format!("not saved: the server could not record the revision before ({e}); an administrator has to make room on the disk of the server or correct the rights of its data directory")));
                return written;
            }
            written.due = false;
        }
        if kind == Kind::New {
            #[cfg(test)]
            let made = || at(Point::Made);
            #[cfg(not(test))]
            let made = || ();
            written.error = make(&dir, &mut written, &made).err();
            written.made = written.error.is_none();
            return written;
        }
        if kind != Kind::Record {
            if let Err(e) = write_files(&dir, &written.name, &written.entry, raised_from, &mut written.files, &mut written.notes, &kept) {
                written.error = Some(e);
                return written;
            }
        }
        written.made = true;
        #[cfg(test)]
        at(Point::Made);
        let state = write_state(&dir, &written.name, &written.entry, written.files.as_ref());
        written.due = state.is_err();
        written.error = state.err();
        written
    }
}

/// The waits before the files of a save are tried again: another program may hold one for a moment (a virus scanner, a sync client).
const AGAIN: [Duration; 2] = [Duration::from_millis(100), Duration::from_millis(400)];

/// The most replaced files a note names; the log names all.
const NAMED: usize = 20;

/// The folder in the data directory where new projects are written until they are whole. No project has such a name, so
/// nothing there is listed, opened or served.
const NEW: &str = ".new";

/// Makes the files of a new project: in a folder of the server ([`NEW`]), which takes the place of the project as the last
/// step. A create that is stopped leaves nothing there, and what the server did not write is neither changed nor removed.
/// `made` is called when the files are written.
fn make(dir: &Path, written: &mut Written, made: &dyn Fn()) -> io::Result<()> {
    let own = dir.join(NEW);
    let (from, to) = (own.join(&written.name), dir.join(&written.name));
    if !is_free(&to)? {
        return Err(occupied(&written.name));
    }
    discard(dir, &written.name)?;
    std::fs::create_dir_all(&from)?;
    let files = write_files(&own, &written.name, &written.entry, None, &mut written.files, &mut written.notes, &|| ());
    let done = files.and_then(|()| {
        made();
        // Without its project a state file says nothing: the next create writes it again.
        write_state(dir, &written.name, &written.entry, written.files.as_ref())
    });
    let placed = done.and_then(|()| {
        // Only an empty folder goes.
        let gone = std::fs::remove_dir(&to).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
        gone.and_then(|()| backup::rename(&from, &to)).map_err(|e| {
            let _ = std::fs::remove_file(state_file(dir, &written.name));
            if is_free(&to).unwrap_or(true) { e } else { occupied(&written.name) }
        })
    });
    if let Err(e) = placed {
        let _ = discard(dir, &written.name);
        return Err(e);
    }
    fsys::flush_folders(&fsys::Native, dir, [dir.to_path_buf()]);
    written.files.iter_mut().for_each(|files| files.move_to(&index(dir, &written.name)));
    Ok(())
}

/// Whether a new project may take the place `path`: nothing is there, or an empty folder.
fn is_free(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(std::fs::read_dir(path)?.next().is_none()),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

fn occupied(name: &str) -> io::Error {
    let text = format!("the data directory of the server has something named '{name}' already that is no project of the server: choose another name, or ask an administrator to look at it");
    io::Error::new(io::ErrorKind::AlreadyExists, text)
}

/// Removes what a create of the project `name` that failed or was stopped left in the folder of the server.
fn discard(dir: &Path, name: &str) -> io::Result<()> {
    match std::fs::remove_dir_all(dir.join(NEW).join(name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The files of another program a save replaces, kept before ([`backup::keep_changed`]): where, and how many bytes.
type Copy = (String, usize);

/// Saves the project `entry` over the files another program changed too, once a copy of them is on the disk: without it
/// nothing is written. `kept` is called between the two.
fn save_over(dir: &Path, name: &str, entry: &Entry, files: &mut Option<Tracked>, kept: &dyn Fn()) -> (Result<openecraft_core::store::Saved, String>, Option<Copy>) {
    let mut copy = None;
    let saved = FolderStore::save_replacing(&index(dir, name), &entry.project, files, &mut |theirs| {
        let place = backup::keep_changed(dir, name, entry.revision, theirs).map_err(|e| openecraft_i18n::tr_fmt!("the server could not keep a copy of the files another program changed: {}", e))?;
        log::info!("{name}: the files another program changed are kept in {place}");
        copy = Some((place, theirs.values().map(Vec::len).sum()));
        kept();
        Ok(())
    });
    (saved, copy)
}

/// Writes the files of the project `entry` in its format; the first time they are raised to a newer one (`raised_from`)
/// the state before is kept, without that copy nothing is written.
///
/// Files that are recorded count as written, also when another program holds one: the next access finishes them.
///
/// The server's project counts: a file changed by it and by another program is replaced, and named in `notes`; one only
/// the other program changed stays. What is replaced is kept first ([`save_over`]). An error is no reason to replace anything: the files are tried again shortly, then the
/// save fails, the stored project stays and the next save compares with the same files.
fn write_files(dir: &Path, name: &str, entry: &Entry, raised_from: Option<FileFormat>, files: &mut Option<Tracked>, notes: &mut Vec<String>, kept: &dyn Fn()) -> io::Result<()> {
    if let Some(from) = raised_from {
        match backup::keep(dir, name, entry.format) {
            Ok(Some(kept)) => log::info!("{name} changes from file format {from} to {}: the project as it was is kept in {}", entry.format, kept.display()),
            Ok(None) => {}
            Err(e) => {
                let e = format!("{name} was not saved: it would change from file format {from} to {}, and the server could not keep a copy of it before ({e}); the stored project is unchanged", entry.format);
                return Err(io::Error::other(e));
            }
        }
    }
    let path = index(dir, name);
    // A new project has no files another program could hold for a moment.
    let mut waits = AGAIN.iter().filter(|_| files.is_some()).collect::<Vec<_>>().into_iter();
    let (saved, copy) = loop {
        let (saved, copy) = save_over(dir, name, entry, files, kept);
        // The end of a stopped save is told once, by the try that found it.
        notes.extend(taken_notes(files));
        match (saved, waits.next()) {
            (Ok(saved), _) => break (saved, copy),
            (Err(e), Some(wait)) => {
                log::warn!("{name}: {e}; trying again");
                std::thread::sleep(*wait);
            }
            (Err(e), None) if files.is_none() => return Err(io::Error::other(e)),
            (Err(e), None) => {
                // A file that can never be read fails every save until somebody repairs it.
                notes.push(openecraft_i18n::tr_fmt!("A save failed, the stored project is unchanged: {}", e));
                return Err(io::Error::other(format!("{name} was not saved, the stored project is unchanged ({e}): save it again")));
            }
        }
    };
    if saved.foreign > 0 {
        log::warn!("{}: {} files were changed by another program; they are not part of the project until the server is started again", path.display(), saved.foreign);
    }
    tell_replaced(name, files, copy, notes);
    Ok(())
}

/// Why the last save of a project is not in its files yet, although it is confirmed.
fn why_unfinished(files: &Option<Tracked>) -> Option<&str> {
    let files = files.as_ref()?;
    files.pending().or_else(|| files.lacks_files().then(|| openecraft_i18n::tr("another program changed it")))
}

/// Names the files the last save replaced, and where they are kept, in the log and in `notes`.
fn tell_replaced(name: &str, files: &Option<Tracked>, copy: Option<Copy>, notes: &mut Vec<String>) {
    let pending = files.as_ref().and_then(Tracked::pending);
    let replaced: Vec<&str> = files.iter().flat_map(Tracked::replaced).map(String::as_str).collect();
    if !replaced.is_empty() {
        log::warn!("{name}: replaced by the project of the server: {}", replaced.join(", "));
        let more = if replaced.len() > NAMED { ", \u{2026}" } else { "" };
        let named = format!("{}{more}", replaced[..replaced.len().min(NAMED)].join(", "));
        let mut note = if pending.is_some() {
            openecraft_i18n::tr_fmt!("Files another program changed and a save changed too are to be replaced by the project of the server: {}", named)
        } else {
            openecraft_i18n::tr_fmt!("Files another program changed and a save changed too were replaced by the project of the server, also where a note before this one says that its version is kept: {}", named)
        };
        if let Some((place, bytes)) = copy {
            note.push_str(". ");
            note.push_str(&openecraft_i18n::tr_fmt!("What the other program had written is kept in {} in the data directory of the server ({})", place, openecraft_core::document::size_text(bytes)));
        }
        notes.push(note);
    }
}

/// A project whose write was broken off, to be read again.
pub struct Interrupted {
    dir: PathBuf,
    pub name: String,
    /// It was a create: nothing of it is to stay.
    new: bool,
}

/// What the files of an [`Interrupted`] project hold; none for a create, whose files are gone.
pub struct Reread(Option<Result<(Entry, Option<Tracked>), String>>);

impl Interrupted {
    /// Reads the project; the store is not needed meanwhile.
    pub fn read(&self) -> Reread {
        if self.new {
            let _ = discard(&self.dir, &self.name);
            return Reread(None);
        }
        Reread(Some(load(&self.dir, &self.name, false).map(|(entry, files, _)| (entry, files))))
    }
}

/// A skipped project to be looked at again.
pub struct Due {
    dir: PathBuf,
    pub name: String,
    old: bool,
    /// Its files at the last look.
    files: Listing,
    #[cfg(test)]
    gate: Option<Gate>,
}

/// A project as [`load`] reads it: with what is known of its files, and whether its state file still has to be written.
type Loadable = (Entry, Option<Tracked>, bool);

/// What a look at a skipped project found.
pub enum Looked {
    /// Its files changed since: they are being restored.
    Changed(Listing),
    Read(Box<Result<Loadable, String>>),
}

impl Due {
    /// Lists and reads the project; the store is not needed meanwhile.
    pub fn look(&self) -> Looked {
        #[cfg(test)]
        self.gate.iter().for_each(|gate| gate(Point::Look));
        let files = listing(&self.dir, &self.name);
        if files != self.files {
            return Looked::Changed(files);
        }
        Looked::Read(Box::new(load(&self.dir, &self.name, self.old)))
    }
}

impl Store {
    /// The first step of [`Store::save`], all of it at once.
    #[cfg(test)]
    pub fn begin_save(&mut self, name: &str, project: Project, user: &str, now: u64) -> io::Result<Begun> {
        let Some(old) = self.projects.get(name) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()));
        };
        let prepared = Prepared::save(name, old, project, user, now)?;
        self.begin(prepared)
    }

    /// The first step of [`Store::create`], all of it at once.
    #[cfg(test)]
    pub fn begin_create(&mut self, name: &str, project: Project, user: &str, now: u64, from: Option<CopySource>) -> io::Result<Write> {
        match self.begin(Prepared::create(name, project, user, now, from)?)? {
            Begun::Write(write) => Ok(*write),
            Begun::Stored(_) => Err(io::ErrorKind::AlreadyExists.into()),
        }
    }

    /// The end of the first step: gives what is to be written of `prepared`, with what the store knows of the files.
    pub fn begin(&mut self, prepared: Prepared) -> io::Result<Begun> {
        let Prepared { name, kind, entry, raised_from } = prepared;
        if kind == Kind::New {
            // The files of a skipped project are not written over (nor removed when that fails).
            if let Some(other) = self.taken(&name) {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{other} is a project already, or one on disk that the server could not open")));
            }
            return Ok(Begun::Write(Box::new(self.write(&name, kind, entry, None, None))));
        }
        let Some(old) = self.projects.get(&name) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, name));
        };
        let due = self.state_due.contains(&name);
        if kind == Kind::Record && !due {
            return Ok(Begun::Stored(old.revision));
        }
        let due = (due && kind == Kind::Save).then(|| old.clone());
        Ok(Begun::Write(Box::new(self.write(&name, kind, entry, raised_from, due))))
    }

    fn write(&mut self, name: &str, kind: Kind, entry: Entry, raised_from: Option<FileFormat>, due: Option<Entry>) -> Write {
        // Nobody else writes the project meanwhile: what is known of its files goes along and comes back.
        let files = self.tracked.get_mut(name).and_then(Option::take);
        Write { dir: self.dir.clone(), name: name.to_string(), kind, entry, raised_from, files, due, #[cfg(test)] gate: self.gate.clone() }
    }

    /// The third step of a save or a create: stores what came of the second. Returns the revision; an error also when the
    /// project is stored but its revision is not recorded.
    pub fn finish(&mut self, written: Written) -> io::Result<u64> {
        let Written { name, kind, entry, files, notes, made, due, unfinished, error } = written;
        if kind == Kind::New && !made {
            return Err(error.unwrap_or_else(|| io::Error::other(name)));
        }
        note(&mut self.notes, &name, notes);
        self.see_unfinished(&name, unfinished.as_deref().or_else(|| why_unfinished(&files)));
        self.tracked.insert(name.clone(), files);
        if kind == Kind::Finish {
            return Ok(entry.revision);
        }
        if due {
            self.state_due.insert(name.clone());
        } else {
            self.state_due.remove(&name);
        }
        if !made {
            return Err(error.unwrap_or_else(|| io::Error::other(name)));
        }
        let revision = entry.revision;
        if kind != Kind::Record {
            self.store(name, entry);
        }
        error.map_or(Ok(revision), |e| Err(unrecorded(revision, &e)))
    }

    /// Keeps that the last save of the project `name` is recorded only, and `why`; none: it is in the files. A note tells the
    /// administrators as long as it lasts, since the client was told that the project is saved.
    fn see_unfinished(&mut self, name: &str, why: Option<&str>) {
        let before = self.unfinished.remove(name);
        let same = before.as_ref().is_some_and(|before| Some(before.why.as_str()) == why);
        if let Some(before) = before.as_ref().filter(|_| !same) {
            if let Some(kept) = self.notes.get_mut(name) {
                kept.retain(|note| *note != before.note);
                if kept.is_empty() {
                    self.notes.remove(name);
                }
            }
        }
        let Some(why) = why else { return };
        // Longer after every try.
        let wait = before.as_ref().filter(|before| before.trying).map_or(RETRY.0, |before| (before.wait * 2).min(RETRY.1));
        let note_text = match before.filter(|_| same) {
            Some(before) => before.note,
            None => {
                let text = openecraft_i18n::tr_fmt!("A confirmed save is not in the files yet, the server keeps trying: {}", why);
                note(&mut self.notes, name, vec![text]).pop().unwrap_or_default()
            }
        };
        self.unfinished.insert(name.to_string(), Unfinished { why: why.to_string(), note: note_text, next: Instant::now() + wait, wait, trying: false });
    }

    /// The projects whose save is to be finished at `now`, for [`Store::finishing`]: another program held a file, and nobody
    /// may save for days. Each is given once, until [`Store::finish`] says what came of it.
    pub fn due_unfinished(&mut self, now: Instant) -> Vec<String> {
        let due = self.unfinished.iter_mut().filter(|(_, save)| !save.trying && save.next <= now);
        due.map(|(name, save)| {
            save.trying = true;
            name.clone()
        }).collect()
    }

    /// The write that finishes the recorded save of the project `name`; none when a later one did.
    pub fn finishing(&mut self, name: &str) -> Option<Box<Write>> {
        self.unfinished.get(name)?;
        let entry = self.projects.get(name)?.clone();
        Some(Box::new(self.write(name, Kind::Finish, entry, None, None)))
    }

    /// Stores `entry`, and the one before as a past revision.
    fn store(&mut self, name: String, entry: Entry) {
        let Some(old) = self.projects.insert(name.clone(), entry) else { return };
        let past = self.past.entry(name).or_default();
        past.push_back((old.revision, old.project));
        if past.len() > KEPT_REVISIONS {
            past.pop_front();
        }
    }

    /// The write of the project `name` was broken off: how to read it again. None for a store without files, which has the
    /// project as it was.
    pub fn interrupted(&self, name: &str) -> Option<Interrupted> {
        Some(Interrupted { dir: self.dir.clone()?, name: name.to_string(), new: !self.projects.contains_key(name) })
    }

    /// Takes over what the files of an interrupted project hold: the project as it was, or the save, which counts when its
    /// files are there, as a revision of its own. One that cannot be read is skipped from now on.
    pub fn reread(&mut self, name: &str, read: Reread) {
        let Some(read) = read.0.filter(|_| self.projects.contains_key(name)) else { return };
        match read {
            Ok((read, mut files)) => {
                note(&mut self.notes, name, taken_notes(&mut files));
                self.see_unfinished(name, why_unfinished(&files));
                self.tracked.insert(name.to_string(), files);
                let Some(old) = self.projects.get(name) else { return };
                let mut project = read.project;
                project.next_id = old.next_id.max(read.next_id);
                if project == old.project {
                    return;
                }
                log::warn!("{name}: the files hold the save that was broken off");
                // The state file may still name an earlier revision: the next save records this one first.
                let entry = Entry { revision: read.revision.max(old.revision + 1), next_id: project.next_id, project, format: read.format, ..old.clone() };
                self.state_due.insert(name.to_string());
                self.store(name.to_string(), entry);
            }
            Err(why) => {
                log::error!("skipping project {name}, whose save was broken off, its files are left as they are: {why}");
                self.see_unfinished(name, None);
                self.projects.remove(name);
                self.past.remove(name);
                self.tracked.remove(name);
                self.state_due.remove(name);
                let files = self.dir.as_ref().map(|dir| listing(dir, name)).unwrap_or_default();
                self.skipped.insert(name.to_string(), Skipped { why, old: false, next: Instant::now() + RETRY.0, wait: RETRY.0, files, looked_at: false });
            }
        }
    }

    /// The skipped projects to be looked at again at `now`: a file another program held, a drive that was not ready or a
    /// project restored from a backup needs no restart. Each is given once, until [`Store::looked`] says what was found.
    pub fn due_skipped(&mut self, now: Instant) -> Vec<Due> {
        let Some(dir) = &self.dir else { return Vec::new() };
        let mut due = Vec::new();
        for (name, skipped) in self.skipped.iter_mut().filter(|(_, skipped)| !skipped.looked_at && skipped.next <= now) {
            skipped.looked_at = true;
            due.push(Due { dir: dir.clone(), name: name.clone(), old: skipped.old, files: skipped.files.clone(), #[cfg(test)] gate: self.gate.clone() });
        }
        due
    }

    /// What a look at the skipped project `name` found at `now`; none: it was broken off. The wait doubles with every try.
    /// A project whose files changed since the last look is being restored: it is looked at again after the first wait, and
    /// read once its files stay as they are.
    pub fn looked(&mut self, name: &str, now: Instant, found: Option<Looked>) {
        let Some(skipped) = self.skipped.get_mut(name) else { return };
        skipped.looked_at = false;
        let why = match found {
            Some(Looked::Changed(files)) => {
                (skipped.files, skipped.wait, skipped.next) = (files, RETRY.0, now + RETRY.0);
                return;
            }
            Some(Looked::Read(read)) => match *read {
                Ok((entry, mut files, due)) => {
                    if due {
                        self.state_due.insert(name.to_string());
                    }
                    log::info!("project {name} is served now");
                    note(&mut self.notes, name, taken_notes(&mut files));
                    self.skipped.remove(name);
                    self.tracked.insert(name.to_string(), files);
                    self.projects.insert(name.to_string(), entry);
                    return;
                }
                Err(e) => e,
            },
            None => skipped.why.clone(),
        };
        skipped.wait = (skipped.wait * 2).min(RETRY.1);
        (skipped.next, skipped.why) = (now + skipped.wait, why);
    }
}

#[cfg(test)]
mod tests;
