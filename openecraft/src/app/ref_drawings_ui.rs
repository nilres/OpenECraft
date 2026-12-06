//! Reference drawings in the editor: a DXF or DWG of another trade put under a page or
//! a level, new revisions read from the linked file, and the section of the page
//! properties and of a level that shows and changes them. Every change runs a command of
//! the plugin Sheets.

use super::files::Done;
use super::App;
use crate::io::{self, Loaded, Purpose, RefTarget as Target};
use crate::jobs::Job;
use egui::RichText;
use openecraft_core::engine::Origin;
use openecraft_core::model::{Project, RefDrawing};
use openecraft_core::ref_drawing::{self, Owner};
use openecraft_formats::dwg;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// A drawing file read on another thread.
pub(super) struct Reading {
    target: Target,
    /// The file as it is stored: relative to the project folder where it can be.
    file: String,
    modified: u64,
    size: u64,
    dxf: Result<String, String>,
}

/// What the section of a page or a level asks for.
pub(super) enum RefAction {
    /// Choose a file for a new reference drawing.
    Add(Owner),
    /// Run `set_reference_drawing` with these options.
    Set(u64, Value),
    Delete(u64),
    /// Read the linked file again.
    Reload(u64),
    /// Choose another file for a new revision.
    ReloadFrom(u64),
}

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

/// The options of the commands that name `owner`.
fn owner_args(prj: &Project, owner: Owner) -> Option<serde_json::Map<String, Value>> {
    let v = match owner {
        Owner::Page(i) => json!({ "page": openecraft_core::structure::page_full_name(prj.pages.get(i)?) }),
        Owner::Level(id) => {
            let (bi, li) = openecraft_core::panel::buildings::find_level(&prj.layout, id)?;
            json!({ "building": prj.layout.buildings[bi].name, "level": (li + 1).to_string() })
        }
    };
    v.as_object().cloned()
}

/// The reference drawings of a page or a level: placement, linked file, layers. `folder`:
/// where linked files are found relative to. Returns what the user asked for.
pub(super) fn section(ui: &mut egui::Ui, prj: &Project, owner: Owner, folder: Option<&Path>) -> Option<RefAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Reference drawings")).strong());
        if icons::text_button(ui, Icon::Plus, tr("Reference drawing…")).on_hover_text(tr("A DXF or DWG of another trade under the drawing: linked to its file, kept as an embedded copy, placed by its origin")).clicked() {
            action = Some(RefAction::Add(owner));
        }
    });
    for r in ref_drawing::of(prj, owner) {
        ui.push_id(("refdrawing", r.id), |ui| {
            if let Some(a) = one(ui, r, owner, folder) {
                action = Some(a);
            }
        });
    }
    action
}

/// One reference drawing of [`section`].
fn one(ui: &mut egui::Ui, r: &RefDrawing, owner: Owner, folder: Option<&Path>) -> Option<RefAction> {
    let mut action = None;
    let set = |action: &mut Option<RefAction>, v: Value| *action = Some(RefAction::Set(r.id, v));
    egui::CollapsingHeader::new(r.name.as_str()).id_salt("head").default_open(true).show(ui, |ui| {
        if let Some(path) = ref_drawing::file_path(r, folder).filter(|_| openecraft_ui::io::has_file_system()) {
            let (modified, size) = dwg::file_stamp(&path);
            if (modified, size) == (0, 0) {
                ui.colored_label(crate::style::warning(), tr("The linked file is not found; the embedded copy is drawn"));
            } else if ref_drawing::changed(r, modified, size) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::style::warning(), tr("The linked file changed since it was read"));
                    if icons::text_button(ui, Icon::Download, tr("Reload")).clicked() {
                        action = Some(RefAction::Reload(r.id));
                    }
                });
            }
        }
        if let Err(e) = ref_drawing::geometry(r).as_ref() {
            ui.colored_label(crate::style::warning(), e.as_str());
        }
        egui::Grid::new("place").num_columns(2).show(ui, |ui| {
            ui.label(tr("Name"));
            let key = ui.scope_id().with("name");
            let mut name = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| r.name.clone());
            let resp = ui.text_edit_singleline(&mut name);
            if resp.lost_focus() && name.trim() != r.name && !name.trim().is_empty() {
                set(&mut action, json!({ "name": name.trim() }));
            }
            if resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(key, name));
            } else {
                ui.data_mut(|d| d.remove::<String>(key));
            }
            ui.end_row();
            ui.label(tr("Linked file"));
            ui.label(if r.path.is_empty() { tr("(none)").to_string() } else { r.path.clone() }).on_hover_text(tr("Relative to the project folder where the file lies in it or beside it"));
            ui.end_row();
            let value = |ui: &mut egui::Ui, v: f32, suffix: &str| {
                let mut x = v;
                ui.add(egui::DragValue::new(&mut x).speed(0.0).max_decimals(3).update_while_editing(false).suffix(suffix)).changed().then_some(x)
            };
            ui.label(tr("Origin x")).on_hover_text(tr("Where the drawing's origin lies"));
            if let Some(x) = value(ui, r.at.x, " mm") {
                set(&mut action, json!({ "x": x }));
            }
            ui.end_row();
            ui.label(match owner {
                Owner::Page(_) => tr("Origin y"),
                Owner::Level(_) => tr("Origin z"),
            });
            if let Some(y) = value(ui, r.at.y, " mm") {
                set(&mut action, json!({ "y": y }));
            }
            ui.end_row();
            ui.label(tr("Scale 1 :")).on_hover_text(tr("Millimetres of the drawing per millimetre of the page"));
            if let Some(s) = value(ui, r.scale, "").filter(|s| *s > 0.0) {
                set(&mut action, json!({ "scale": s }));
            }
            ui.end_row();
            ui.label(tr("Angle"));
            if let Some(a) = value(ui, r.angle, " °") {
                set(&mut action, json!({ "angle": a.clamp(-360.0, 360.0) }));
            }
            ui.end_row();
            ui.label(tr("Faded")).on_hover_text(tr("How faint it is drawn, per cent towards the paper (0: in its own colours)"));
            if let Some(f) = value(ui, f32::from(r.fade), " %") {
                set(&mut action, json!({ "fade": f.round().clamp(0.0, 100.0) as i64 }));
            }
            ui.end_row();
        });
        if !r.layers.is_empty() {
            egui::CollapsingHeader::new(tr_fmt!("Layers ({})", r.layers.len())).id_salt("layers").show(ui, |ui| {
                egui::Grid::new("layers").num_columns(3).striped(true).show(ui, |ui| {
                    ui.label(RichText::new(tr("Layer")).weak());
                    ui.label(RichText::new(tr("Shown")).weak());
                    ui.label(RichText::new(tr("Printed")).weak());
                    ui.end_row();
                    for l in &r.layers {
                        ui.label(l.name.as_str());
                        let mut visible = l.visible;
                        if ui.checkbox(&mut visible, "").changed() {
                            set(&mut action, json!({ (if visible { "show" } else { "hide" }): l.name }));
                        }
                        let mut print = l.print;
                        if ui.checkbox(&mut print, "").changed() {
                            set(&mut action, json!({ (if print { "print" } else { "no_print" }): l.name }));
                        }
                        ui.end_row();
                    }
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            if openecraft_ui::io::has_file_system() && !r.path.is_empty() && icons::text_button(ui, Icon::Download, tr("Reload")).on_hover_text(tr("Reads the linked file again: placement and the layers switched stay")).clicked() {
                action = Some(RefAction::Reload(r.id));
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Reload from…")).on_hover_text(tr("Reads a new revision from another file and links that file")).clicked() {
                action = Some(RefAction::ReloadFrom(r.id));
            }
            if icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                action = Some(RefAction::Delete(r.id));
            }
        });
    });
    action
}

#[cfg(test)]
mod tests;
