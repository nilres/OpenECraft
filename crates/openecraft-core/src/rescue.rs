//! A copy of a project that holds numbers no file can (`model::unreadable`): of the open project, whose save is refused, or
//! of a project file, archive or folder that cannot be opened. The original is only read.

use crate::model::unreadable::{self, copy::{as_in, Damaged, Missing, Rule, NOTE}};
use crate::error_kind::{coded, ErrorKind};
use crate::model::Project;
use crate::projects;
use crate::signoff;
use crate::storage::Joined;
use crate::engine::journal::Line;
use crate::engine::replay::{Conflict, Report};
use crate::engine::TypedOp;
use crate::store::{replay, undecided, ProjectFolderStore};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The values for the numbers asked for, by path; `None`: unknown, or no limit.
pub type Values = BTreeMap<String, Option<f64>>;

/// A project to copy without the numbers that are missing.
pub struct Rescue {
    damaged: Damaged,
    /// The project of files, which name the embedded files.
    joined: Option<Joined>,
    /// The manifest of the project folder the project is in.
    folder: Option<PathBuf>,
    /// The program that makes the copy, unless it is a person ([`Rescue::by_program`]).
    program: Option<String>,
}

impl Rescue {
    /// The copy is made by the program `name`: what it enters is judged as a step of it ([`signoff::settle_file`]). A released
    /// revision, an approval or a signature over a number that is missing is left to a person, and what the safety checks
    /// work with is recorded as changed by the program.
    pub fn by_program(self, name: String) -> Rescue {
        Rescue { program: Some(name), ..self }
    }

    /// Of the open project; none when it can be saved.
    pub fn of_project(prj: &Project) -> Result<Option<Rescue>, String> {
        Ok(Damaged::of_project(prj)?.map(|damaged| Rescue { damaged, joined: None, folder: None, program: None }))
    }

    /// Of the project at `path`; none when it opens and can be saved, an error when it is damaged in another way.
    pub fn of_path(path: &Path) -> Result<Option<Rescue>, String> {
        if crate::store::is_split_index(path) || crate::store::layout::is_manifest(path) {
            return Rescue::read(path, &[]);
        }
        Rescue::read(path, &std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))?)
    }

    /// [`Rescue::of_path`] of a project file or archive with the content `bytes`; a folder is read from the disk.
    pub fn read(path: &Path, bytes: &[u8]) -> Result<Option<Rescue>, String> {
        let folder = crate::store::is_split_index(path) || crate::store::layout::is_manifest(path);
        let (error, joined) = match crate::storage::broken(|| if folder { projects::peek_path(path) } else { projects::read_file(path, bytes) }) {
            Ok((prj, ..)) => {
                let folder = crate::store::layout::is_manifest(path).then(|| path.to_path_buf());
                return Ok(Rescue::of_project(&prj)?.map(|rescue| Rescue { folder, ..rescue }));
            }
            Err(failed) => failed,
        };
        let damaged = match &joined {
            Some(joined) => joined.reading(|| Damaged::of_file(&joined.text)),
            // A project file; files that cannot be put together are damaged in another way.
            None if folder => return Err(error),
            None => Damaged::of_file(&String::from_utf8_lossy(bytes)),
        };
        let folder = crate::store::layout::is_manifest(path).then(|| path.to_path_buf());
        Ok(damaged.map_err(|_| error)?.map(|damaged| Rescue { damaged, joined, folder, program: None }))
    }

    /// The numbers that are missing.
    pub fn missing(&self) -> &[Missing] {
        &self.damaged.missing
    }

    /// Those a value has to be given for.
    pub fn asked(&self) -> Vec<&Missing> {
        self.damaged.asked()
    }

    /// Writes the copy as the new project `to` ([`Damaged::copy`]) and returns what stands in it for the missing numbers.
    pub fn write(&self, values: &Values, by: &str, date: &str, to: &Path) -> Result<Vec<String>, String> {
        if to.exists() {
            return Err(tr_fmt!("{} exists already: choose a new file for the copy", to.display()));
        }
        let (prj, lines) = self.copy(values, by, date)?;
        projects::write_new(to, &prj, &crate::archive::ArchiveOptions { date: date.into(), ..Default::default() }, &[])?;
        // Nobody is told of a copy that does not open.
        projects::peek_path(to).map_err(|e| tr_fmt!("The copy {} cannot be opened: {}", to.display(), e))?;
        Ok(lines)
    }

    /// The copy, and what stands in it for the missing numbers, with what became of the changes in the journal of a folder
    /// that are not in its files.
    pub fn copy(&self, values: &Values, by: &str, date: &str) -> Result<(Project, Vec<String>), String> {
        let left_to_a_person = |why: String| coded(ErrorKind::Refused, tr_fmt!("{}. A person makes this copy in the editor (File › Rescue copy)", why));
        if self.program.is_some() {
            if let Some(m) = self.missing().iter().find(|m| m.rule == Rule::Limit && values.get(&m.path) == Some(&None)) {
                return Err(left_to_a_person(tr_fmt!("Only a person says that a limit does not hold: {}", m.place)));
            }
        }
        // The project it is a copy of is needed to judge what a program puts in.
        let read = || Ok::<_, String>((self.damaged.copy(values, by, date)?, self.program.is_some().then(|| self.damaged.original()).transpose()?));
        let ((mut prj, mut lines), mut before) = match &self.joined {
            Some(joined) => joined.reading(read)?,
            None => read()?,
        };
        if let Some(manifest) = &self.folder {
            for prj in std::iter::once(&mut prj).chain(&mut before) {
                crate::store::layout::fill_revisions(&crate::fsys::Native, manifest, prj);
            }
            // A copy elsewhere has no other place to read them from.
            if let Some(r) = prj.revisions.iter().find(|r| (!r.snapshot.is_empty() && r.pages.0.is_empty()) || (!r.project_snapshot.is_empty() && r.project.is_default())) {
                return Err(tr_fmt!("The revision {} cannot be read: a copy would lack it. Put back its files first.", r.name));
            }
            let from_journal = with_journal(manifest, &mut prj, before.as_mut())?;
            if !from_journal.is_empty() {
                prj.info.properties.entry(NOTE.into()).or_default().push_str(&format!("\n{}", from_journal.join("\n")));
                lines.extend(from_journal);
            }
            if let Some(why) = unreadable::refused(&prj) {
                return Err(why);
            }
        }
        if let (Some(program), Some(before)) = (&self.program, &before) {
            signoff::settle_file(before, &mut prj, program, date).map_err(left_to_a_person)?;
        }
        Ok((prj, lines))
    }
}

/// Makes the changes of the journal of the project folder `manifest` that are not in its files in `prj` and `before`, as
/// opening the folder does, and tells of them: how many, and each that does not fit, may not go in or waits for a decision
/// ([`undecided`]).
fn with_journal(manifest: &Path, prj: &mut Project, before: Option<&mut Project>) -> Result<Vec<String>, String> {
    let dir = manifest.parent().unwrap_or(Path::new(""));
    let unread = |e: std::io::Error| tr_fmt!("The operation journal cannot be read: {}", openecraft_i18n::io_error(&e));
    let mut pending = replay::pending(&crate::fsys::Native, dir).map_err(unread)?;
    if let Some(e) = pending.take_unread() {
        return Err(unread(e));
    }
    let waiting = undecided::read(&crate::fsys::Native, dir)?;
    // What the steps of a damaged part hold of the lost numbers is what the copy has there.
    let raw = pending.lines().to_vec();
    pending.each_part(|part| prj.parts.iter().find(|p| p.number == part.number).and_then(|now| as_in(part, now)));
    // Files changed since the last fold: a page may be released or protected since.
    if ProjectFolderStore::open(manifest).ok().and_then(|folder| folder.changed_on_disk()).is_none_or(|changed| !changed.is_empty()) {
        pending.judge(prj, &|before, after, line| signoff::gate(before, after, line, &|_, _, _| None));
    }
    if let Some(before) = before {
        let fitted: BTreeMap<u64, usize> = pending.lines().iter().enumerate().map(|(i, line)| (line.seq, i)).collect();
        let mut report = Report::default();
        for line in raw {
            let Some(judged) = fitted.get(&line.seq).map(|i| &pending.lines()[*i]) else { continue };
            // What the judging added to the step.
            let added = judged.ops.get(line.ops.len()..).unwrap_or_default().to_vec();
            let line = Line { ops: line.ops.iter().cloned().chain(added).collect(), ..line };
            crate::engine::replay::replay(before, &line, &mut report);
        }
    }
    let mut replayed = pending.replay(prj, false);
    let mut waits = Report { conflicts: waiting, ..Default::default() };
    waits.settle(prj);
    for c in waits.conflicts {
        if !replayed.report.conflicts.iter().any(|known| known.is(&c)) {
            replayed.report.conflicts.push(c);
        }
    }
    let mut notes = replayed.notes();
    notes.extend(replayed.report.conflicts.iter().map(|c| match &c.step {
        Some(step) => tr_fmt!("Not in the copy: the step {} (line {} of the journal): {}", step.command, c.seq, step.reason),
        None => {
            let (target, property) = named(c);
            tr_fmt!("Not in the copy: the change of {} {} (line {} of the journal)", target, property, c.seq)
        }
    }));
    Ok(notes)
}

/// What the change of `c` is of, and its property: a part by its number instead of its place, with what the change set.
fn named(c: &Conflict) -> (String, String) {
    let TypedOp::PartRow { before, after, .. } = &c.line else { return (c.target.clone(), crate::engine::replay::path_text(&c.property)) };
    let Some(part) = after.as_ref().or(before.as_ref()) else { return (c.target.clone(), String::new()) };
    let json = |part: &Option<Box<crate::model::Part>>| part.as_ref().and_then(|p| serde_json::to_value(p).ok()).unwrap_or_default();
    let (was, is) = (json(before), json(after));
    let keys = [&was, &is].into_iter().filter_map(|v| v.as_object()).flat_map(|map| map.keys()).collect::<std::collections::BTreeSet<_>>();
    let changed: Vec<&str> = keys.into_iter().filter(|key| before.is_some() && after.is_some() && was.get(key) != is.get(key)).map(String::as_str).collect();
    (part.number.clone(), changed.join(", "))
}

#[cfg(test)]
mod tests;
