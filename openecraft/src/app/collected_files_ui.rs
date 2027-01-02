//! The files the links of the project name by a path, in Project maintenance: looked up on the disk and listed with
//! their size, then the ticked ones read, both beside the window, and taken into the project by the step of the
//! command `embed_referenced_files`. A collected file (`document:<name>`) is opened as a copy, or saved when its type
//! may run something.

use super::{edit_step, App, Message};
use crate::jobs::Job;
use egui::RichText;
use openecraft_core::collab::{self, ProjectRight, Right as _};
use openecraft_core::collected_files::{self as files, Found, Place, State};
use openecraft_core::document::{size_text, Document};
use openecraft_core::store::{is_split_index, layout};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_panes::app::files::{Done, ProjectKey};
use openecraft_ui::io;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

/// The most bytes taken at once: the project keeps its files in memory, and a project server or another program with the
/// folder open gets them in one message.
const MOST: u64 = 150 << 20;

/// The command whose step takes the files into the project.
const TAKE: &str = "embed_referenced_files";

/// The part of the window for the files links name.
#[derive(Default)]
pub struct Files {
    /// The files found and the project they are of.
    listed: Option<(ProjectKey, Vec<Found>)>,
    /// The places in the list that are ticked.
    on: BTreeSet<usize>,
    /// Alive while a job looks for files or reads them.
    job: Weak<()>,
}

/// What the user asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Find,
    Take,
}

/// Why the files cannot be looked for.
fn unavailable(file_system: bool, busy: bool) -> Option<&'static str> {
    if !file_system {
        Some(tr("The browser cannot read the files links name: collect them with OpenECraft for the desktop"))
    } else {
        busy.then(|| tr("The files are being read"))
    }
}

/// Where the links to a file are, for the tip of its row.
fn places(found: &Found) -> String {
    let place = |p: &Place| match p {
        Place::Text { page } => tr_fmt!("Page {}", page),
        Place::Property { key, .. } => key.clone(),
        Place::Part { number } => tr_fmt!("Part {}", number),
    };
    let all: BTreeSet<String> = found.places.iter().map(place).collect();
    let mut text = all.iter().take(20).fold(found.path.clone(), |text, p| format!("{text}\n{p}"));
    if all.len() > 20 {
        text.push_str("\n…");
    }
    text
}

impl Files {
    fn list(&mut self, of: ProjectKey, found: Vec<Found>) {
        self.on = found.iter().enumerate().filter(|(_, f)| f.taken()).map(|(i, _)| i).collect();
        self.listed = Some((of, found));
    }

    /// The ticked files.
    fn ticked(&self) -> Vec<Found> {
        self.listed.iter().flat_map(|(_, found)| found.iter().enumerate()).filter(|(i, _)| self.on.contains(i)).map(|(_, f)| f.clone()).collect()
    }

    /// How many files are ticked and their size; two links to one file count once.
    fn total(&self) -> (usize, u64) {
        let ticked = self.ticked();
        let sizes: BTreeMap<&Path, u64> = ticked.iter().map(|f| (f.file(), f.size.unwrap_or(0))).collect();
        (sizes.len(), sizes.values().sum())
    }

    /// Draws the button and the list; `refused`: why this user may not change the project.
    pub fn ui(&mut self, ui: &mut egui::Ui, project: &ProjectKey, refused: Option<&str>) -> Option<Ask> {
        // Another project came into the window.
        if self.listed.as_ref().is_some_and(|(of, _)| of != project) {
            self.listed = None;
        }
        let busy = self.job.strong_count() > 0;
        let not = unavailable(io::has_file_system(), busy);
        let mut ask = None;
        ui.horizontal(|ui| {
            let r = ui.add_enabled(not.is_none(), egui::Button::new(tr("Find linked files")));
            let r = r.on_hover_text(tr("Lists the files that links of texts, properties and parts name by a path. Taken into the project, they are in its archives, backups and copies; the originals stay."));
            ask = r.on_disabled_hover_text(not.unwrap_or_default()).clicked().then_some(Ask::Find);
            if busy {
                ui.spinner();
            }
        });
        let Some((_, found)) = &self.listed else { return ask };
        if found.is_empty() {
            ui.label(tr("No link of the project names a file by a path."));
            return ask;
        }
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().id_salt("linked_files").max_height(200.0).show_rows(ui, height, found.len(), |ui, rows| {
            for i in rows {
                let f = &found[i];
                ui.horizontal(|ui| {
                    let mut on = self.on.contains(&i);
                    let name = io::short_name(&f.path);
                    let name = f.size.map_or(name.to_string(), |size| format!("{name} ({})", size_text(size as usize)));
                    let there = !matches!(f.state, State::Missing | State::Refused);
                    if ui.add_enabled(there, egui::Checkbox::new(&mut on, name)).on_hover_text(places(f)).on_disabled_hover_text(places(f)).changed() {
                        if on { self.on.insert(i) } else { self.on.remove(&i) };
                    }
                    ui.label(RichText::new(files::reason(f)).weak());
                });
            }
        });
        let missing = found.iter().filter(|f| f.state == State::Missing).count();
        if missing > 0 {
            ui.colored_label(crate::style::warning(), tr_fmt!("{} linked files were not found", missing));
        }
        ui.label(RichText::new(tr("Files outside the project folder and large ones are only taken when you tick them.")).weak());
        let (n, size) = self.total();
        let large = (size > MOST).then(|| tr_fmt!("At most {} are taken at once: the project keeps its files in memory", size_text(MOST as usize)));
        let refused = refused.or(large.as_deref());
        let take = egui::Button::new(tr_fmt!("Take {} files into the project ({})", n, size_text(size as usize)));
        let clicked = ui.add_enabled(n > 0 && !busy && refused.is_none(), take).on_disabled_hover_text(refused.unwrap_or(tr("No file is ticked"))).clicked();
        if clicked { Some(Ask::Take) } else { ask }
    }
}

/// Reads `chosen` one after the other, together at most `most` bytes, a file several links lead to once: the files by
/// their link, and why others were not read.
fn read_all(chosen: &[Found], most: u64, mut before: impl FnMut(usize) -> bool) -> (Vec<(String, Document)>, Vec<String>) {
    let (mut read, mut failed, mut left) = (Vec::new(), Vec::new(), most);
    let mut files: BTreeMap<&Path, Option<Document>> = BTreeMap::new();
    for (i, f) in chosen.iter().enumerate() {
        if !before(i) {
            break;
        }
        let file = files.entry(f.file()).or_insert_with(|| {
            let file = files::read(f, left).map_err(|e| failed.push(e)).ok()?;
            left = left.saturating_sub(file.size() as u64);
            Some(file)
        });
        read.extend(file.clone().map(|file| (f.link.clone(), file)));
    }
    (read, failed)
}

impl App {
    /// The project in front, for a job that works for it.
    pub(super) fn project_key(&self) -> ProjectKey {
        (self.current, self.session.prj.info.id.clone())
    }

    /// Why this user may not take files into the project.
    pub(super) fn may_not_collect(&self) -> Option<String> {
        let missing = self.plugins.command(TAKE).and_then(|c| self.plugins.missing_right(c));
        missing.or(self.view_only().then(|| ProjectRight::EditProject.title())).map(collab::refusal)
    }

    /// Looks for the files, or reads the ticked ones, beside the window.
    pub(super) fn collect_files(&mut self, ctx: &egui::Context, ask: Ask) {
        let of = self.project_key();
        let Some(m) = &mut self.maintenance else { return };
        let running = Arc::new(());
        m.files.job = Arc::downgrade(&running);
        if ask == Ask::Find {
            let prj = (*self.session.prj).clone();
            let path = self.session.file_name.as_ref().map(PathBuf::from);
            let own = path.as_deref().is_some_and(|p| layout::is_manifest(p) || is_split_index(p));
            self.jobs.push(Job::start(tr("Looking for linked files").into(), ctx, move || {
                let _running = running;
                Done::Referenced { of, found: files::scan(&prj, path.as_deref(), own, None) }
            }));
            return;
        }
        let chosen = m.files.ticked();
        self.jobs.push(Job::start_with(tr("Reading linked files").into(), ctx, move |job| {
            let _running = running;
            let (files, failed) = read_all(&chosen, MOST, |i| {
                job.progress(i as f32 / chosen.len() as f32, io::short_name(&chosen[i].path));
                !job.cancelled()
            });
            Done::Collected { of, files, failed }
        }));
    }

    /// The job that looked for the files ended.
    pub(super) fn referenced_found(&mut self, of: ProjectKey, found: Vec<Found>) {
        if let Some(m) = &mut self.maintenance {
            m.files.list(of, found);
        }
    }

    /// The files read are taken into the project they were read for, whichever is in front now.
    pub(super) fn files_collected(&mut self, ctx: &egui::Context, of: &ProjectKey, read: Vec<(String, Document)>, failed: &[String]) {
        if self.session_of(of.0).is_none_or(|s| s.prj.info.id != of.1) {
            return self.notify_warning(ctx, tr("The project the files were read for is closed: none was taken"));
        }
        let taken = self.with_project(of.0, |app| {
            // A link changed meanwhile names its file no more.
            let links: HashSet<String> = files::links(&app.session.prj).into_iter().map(|(link, _)| link).collect();
            let read: Vec<(String, Document)> = read.into_iter().filter(|(link, _)| links.contains(link)).collect();
            if read.is_empty() {
                return Ok(0);
            }
            if app.plugins.command(TAKE).is_none() {
                return Err(tr_fmt!("Unknown command: {}", TAKE));
            }
            // What the command does, without its arguments: as JSON the content would be copied and checked in the window's thread.
            let done = edit_step(&mut app.session, TAKE, |prj| files::embed(prj, read))?;
            Ok::<_, String>(done.into_iter().map(|e| e.name).collect::<HashSet<_>>().len())
        });
        let n = match taken {
            Ok(n) => n,
            Err(e) => return self.notify_error(ctx, e),
        };
        if let Some(m) = self.maintenance.as_mut().filter(|_| n > 0) {
            // It names the links before.
            m.files.listed = None;
        }
        if failed.is_empty() {
            self.notify_ok(ctx, tr_fmt!("{} linked files are in the project now", n));
        } else {
            let text = tr_fmt!("{} linked files are in the project now, {} could not be read", n, failed.len());
            self.post(ctx, Message { text, detail: failed.join("\n"), level: crate::style::Level::Warning });
        }
    }

    /// Opens the collected files whose links were clicked in this frame.
    pub(super) fn open_collected_links(&mut self, ctx: &egui::Context) {
        for (project, link) in openecraft_ui::links::take(ctx) {
            self.with_project(project, |app| app.open_collected(ctx, &link));
        }
    }

    fn open_collected(&mut self, ctx: &egui::Context, link: &str) {
        let Some(file) = files::resolve(&self.session.prj, link).cloned() else {
            return self.notify_error(ctx, tr_fmt!("The project has no collected file {}", link.get(files::SCHEME.len()..).unwrap_or(link)));
        };
        // The copy leaves the project, like an export.
        if !self.may_export(ctx) {
            return;
        }
        let name = io::plain_file_name(&file.name);
        // A large file takes a while to be decoded and written.
        self.jobs.push(Job::start(tr_fmt!("Opening {}…", name), ctx, move || {
            let bytes = file.bytes();
            if io::opens_copy(&name) {
                let result = bytes.and_then(|bytes| io::open_as_copy(&name, &bytes));
                return Done::Opened { name, result };
            }
            Done::Export { name, title: file.kind().title().into(), extension: file.extension(), out: bytes.map(|bytes| (bytes, Vec::new())), left_out: Vec::new(), lacks: Vec::new() }
        }));
    }

    /// The job that opened the copy of a collected file ended.
    pub(super) fn collected_opened(&mut self, ctx: &egui::Context, name: &str, result: Result<(), String>) {
        match result {
            Ok(()) => self.notify(ctx, tr_fmt!("{} is opened as a copy: changes to it do not reach the project", name)),
            Err(e) => self.notify_error(ctx, tr_fmt!("Cannot open {}: {}", name, e)),
        }
    }
}

#[cfg(test)]
mod tests;
