use super::files::Done;
use super::App;
use crate::io::{self, Loaded, Purpose, RefTarget as Target};
use crate::jobs::Job;
use openecraft_core::engine::Origin;
use openecraft_core::model::RefDrawing;
use openecraft_core::ref_drawing::{self, Owner};
use openecraft_dwg::dwg;
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
pub(crate) use openecraft_panes::app::ref_drawings_ui::*;

impl App {
    /// The folder the linked files of the open project are found relative to.
    pub(super) fn ref_folder(&self) -> Option<PathBuf> {
        self.session.file_name.as_deref().and_then(|f| ref_drawing::base_folder(Path::new(f)))
    }

    /// Runs the command `name` of the plugin Sheets as one undo step.
    fn sheets_command(&mut self, name: &str, args: Value) -> Result<Value, String> {
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        let command = self.plugins.command(name).ok_or_else(|| tr("The plugin Sheets is switched off").to_string())?;
        let args = args.as_object().cloned().unwrap_or_default();
        self.session.run_command(&self.plugins, command, Origin::Editor, &args)
    }

    /// A file the user chose for a reference drawing: read on another thread (a DWG
    /// takes a moment to convert).
    pub(super) fn ref_drawing_file(&mut self, ctx: &egui::Context, target: Target, loaded: &Loaded) {
        let path = Path::new(&loaded.name);
        let file = ref_drawing::stored_path(path, self.ref_folder().as_deref());
        let (modified, size) = dwg::file_stamp(path);
        let bytes = loaded.bytes.clone();
        let label = tr_fmt!("Reading {}", io::short_name(&loaded.name));
        self.jobs.push(Job::start(label, ctx, move || {
            let dxf = dwg::drawing_dxf(&bytes);
            Done::RefDrawings(vec![Reading { target, file, modified, size, dxf }])
        }));
    }

    /// Reads the linked files of the reference drawings `ids` again (all: none given),
    /// on another thread. In the browser, where files cannot be read by their path, the
    /// file of the first one is asked for.
    pub(super) fn reload_ref_drawings(&mut self, ctx: &egui::Context, ids: Option<&[u64]>) {
        let prj = &self.session.prj;
        let chosen: Vec<&RefDrawing> = ref_drawing::all(prj).into_iter().map(|(_, r)| r).filter(|r| ids.is_none_or(|ids| ids.contains(&r.id))).collect();
        if chosen.is_empty() {
            return self.notify(ctx, tr("The project has no reference drawings"));
        }
        if !openecraft_ui::io::has_file_system() {
            let id = ref_drawing::of(prj, Owner::Page(self.session.page)).first().map_or(chosen[0].id, |r| r.id);
            return self.io.open(ctx, Purpose::RefDrawing(Target::Revision(id)));
        }
        let folder = self.ref_folder();
        let files: Vec<(u64, String, Option<PathBuf>)> = chosen.iter().map(|r| (r.id, r.name.clone(), ref_drawing::file_path(r, folder.as_deref()))).collect();
        let label = tr("Reading the reference drawings");
        self.jobs.push(Job::start(label.into(), ctx, move || {
            let read = files.into_iter().map(|(id, name, path)| {
                let read = path.ok_or_else(|| tr_fmt!("The reference drawing {} has no linked file", name)).and_then(|p| dwg::read_linked(&p));
                let (dxf, modified, size) = match read {
                    Ok((dxf, modified, size)) => (Ok(dxf), modified, size),
                    Err(e) => (Err(e), 0, 0),
                };
                Reading { target: Target::Revision(id), file: String::new(), modified, size, dxf }
            });
            Done::RefDrawings(read.collect())
        }));
    }

    /// Puts the drawings read into the project.
    pub(super) fn ref_drawings_read(&mut self, ctx: &egui::Context, read: Vec<Reading>) {
        let mut messages = Vec::new();
        let mut failed = false;
        for r in read {
            let dxf = match r.dxf {
                Ok(dxf) => dxf,
                Err(e) => {
                    failed = true;
                    messages.push(tr_fmt!("Reading the reference drawing failed: {}", e));
                    continue;
                }
            };
            let mut args = json!({ "dxf": dxf, "modified": r.modified, "size": r.size });
            if !r.file.is_empty() {
                args["file"] = json!(r.file);
            }
            let command = match r.target {
                Target::New(owner) => {
                    match owner_args(&self.session.prj, owner) {
                        Some(owner) => args.as_object_mut().expect("an object").extend(owner),
                        None => continue,
                    }
                    "insert_reference_drawing"
                }
                Target::Revision(id) => {
                    args["reference"] = json!(id.to_string());
                    "update_reference_drawing"
                }
            };
            match self.sheets_command(command, args) {
                Ok(v) => {
                    let (name, elements) = (v["name"].as_str().unwrap_or_default(), v["elements"].as_u64().unwrap_or(0));
                    let skipped: Vec<&str> = v["not_shown"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                    messages.push(match (matches!(r.target, Target::New(_)), skipped.is_empty()) {
                        (true, true) => tr_fmt!("Reference drawing {} placed: {} drawing elements", name, elements),
                        (true, false) => tr_fmt!("Reference drawing {} placed: {} drawing elements (not shown: {})", name, elements, skipped.join(", ")),
                        (false, true) => tr_fmt!("Reference drawing {} read again: {} drawing elements", name, elements),
                        (false, false) => tr_fmt!("Reference drawing {} read again: {} drawing elements (not shown: {})", name, elements, skipped.join(", ")),
                    });
                }
                Err(e) => {
                    failed = true;
                    messages.push(e);
                }
            }
        }
        let text = messages.join("\n");
        if failed {
            self.notify_error(ctx, text);
        } else if !text.is_empty() {
            self.notify(ctx, text);
        }
    }

    /// Does what a section of reference drawings asked for.
    pub(super) fn ref_drawing_action(&mut self, ctx: &egui::Context, action: RefAction) {
        let result = match action {
            RefAction::Add(owner) => return self.io.open(ctx, Purpose::RefDrawing(Target::New(owner))),
            RefAction::ReloadFrom(id) => return self.io.open(ctx, Purpose::RefDrawing(Target::Revision(id))),
            RefAction::Reload(id) => return self.reload_ref_drawings(ctx, Some(&[id])),
            RefAction::Set(id, mut args) => {
                args["reference"] = json!(id.to_string());
                self.sheets_command("set_reference_drawing", args)
            }
            RefAction::Delete(id) => self.sheets_command("delete_reference_drawing", json!({ "reference": id.to_string() })),
        };
        if let Err(e) = result {
            self.notify_error(ctx, e);
        }
    }
}

#[cfg(test)]
mod tests;
