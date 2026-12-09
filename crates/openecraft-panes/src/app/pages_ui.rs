//! Plot frames and page templates (tabs of the forms window), the "save page as
//! template" dialog and the files of document pages.

use super::edit_copy;
use crate::session::Session;
use openecraft_core::document::Document;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::frame::{self, PlotFrame};
use openecraft_core::model::PageKind;
use openecraft_core::ops;
use openecraft_core::page_templates::{self, PageTemplate};
use egui::{vec2, Color32, Sense};

#[derive(Default)]
pub struct PagesUi {
    /// Name of the frame shown in the plot frame tab.
    pub frame: String,
    /// New name of the edited frame.
    pub rename: String,
    /// Name entered in the "save page as template" dialog (open while set).
    pub template_name: Option<String>,
    /// Document page that gets the next loaded file; `None`: a new page.
    pub replace_document: Option<usize>,
}

pub enum TemplateAction {
    Import,
    Export,
}

/// A click of the plot frames or page templates tab, or a file for a document page, run by [`pages_step`] as one
/// undo step named by its command. None runs a command's step, as in the forms pane: the tabs work with the sheets
/// plugin switched off, and on the pages of old files, whose ids repeat, where a command's step is refused. Saving and
/// deleting a template use the core functions of the sheets commands (`page_templates::save` / `remove`); the
/// default frame and the frame delete do what those commands do; copy, rename, template insert and the documents
/// exist only in the pane.
#[derive(Clone, Debug)]
pub enum Step {
    /// An editable copy of the frame `from` named `name`.
    CopyFrame { from: String, name: String },
    /// The frame of that name becomes the frame of the pages that choose none.
    DefaultFrame(String),
    /// Deletes the project's frame of the row `index` named so (by its name when the frames changed since).
    DeleteFrame(usize, String),
    /// Renames the project's frame of the row `index` named `old`; the pages, page templates (also those of the
    /// standards), a pin and the project default that chose it follow.
    RenameFrame { index: usize, old: String, new: String },
    /// A new page from the template at the page index `at`.
    InsertTemplate(Box<PageTemplate>, usize),
    /// Saves the template, replacing the project's one of its name.
    SaveTemplate(Box<PageTemplate>),
    DeleteTemplate(String),
    /// A file for the document page `replace` (when it still is one), otherwise a new document page after `after`.
    Document { replace: Option<usize>, after: usize, name: String, bytes: Vec<u8> },
}

/// Runs the click `step` as one undo step, an edit still open committed first. Gives the index of a page it added.
pub fn pages_step(session: &mut Session, step: Step) -> Result<Option<usize>, String> {
    let mut added = None;
    match step {
        Step::CopyFrame { from, name } => edit_copy(session, "copy_frame", |prj| {
            let f = PlotFrame { name, ..frame::find(prj, &from) };
            prj.forms.frames.push(f);
            Ok(())
        })?,
        Step::DefaultFrame(name) => edit_copy(session, "set_default_frame", |prj| {
            prj.forms.default_frame = name;
            Ok(())
        })?,
        Step::DeleteFrame(i, name) => edit_copy(session, "delete_frame", |prj| {
            prj.refuse_shadowed("plot_frame", &name)?;
            if let Some(i) = frame_row(prj, i, &name) {
                prj.forms.frames.remove(i);
                prj.drop_general_pin("plot_frame", &name);
            }
            Ok(())
        })?,
        Step::RenameFrame { index, old, new } => edit_copy(session, "rename_frame", |prj| {
            prj.refuse_shadowed("plot_frame", &old)?;
            prj.refuse_shadowed("plot_frame", &new)?;
            let Some(i) = frame_row(prj, index, &old) else { return Ok(()) };
            for pg in prj.pages.iter_mut().filter(|p| p.frame == old) {
                pg.frame.clone_from(&new);
            }
            // A standard that has a frame `old` of its own keeps its templates as they are.
            let standards = prj.standards.libraries.values_mut().filter(|l| !l.plot_frame.iter().any(|f| f.name == old)).flat_map(|l| l.page_template.iter_mut());
            for t in prj.page_templates.iter_mut().chain(standards).filter(|t| t.frame == old) {
                t.frame.clone_from(&new);
            }
            if prj.standards.pins.get("plot_frame").and_then(|p| p.get(&old)).is_some_and(|s| s == openecraft_core::model::standards::GENERAL) {
                let pins = prj.standards.pins.entry("plot_frame".into()).or_default();
                pins.remove(&old);
                pins.insert(new.clone(), openecraft_core::model::standards::GENERAL.into());
            }
            if prj.forms.default_frame == old {
                prj.forms.default_frame.clone_from(&new);
            }
            prj.forms.frames[i].name = new;
            Ok(())
        })?,
        Step::InsertTemplate(t, at) => edit_copy(session, "insert_page_template", |prj| {
            added = Some(page_templates::insert(prj, &t, at.min(prj.pages.len())));
            Ok(())
        })?,
        Step::SaveTemplate(t) => edit_copy(session, "save_page_template", |prj| page_templates::save(prj, *t))?,
        Step::DeleteTemplate(name) => edit_copy(session, "delete_page_template", |prj| page_templates::remove(prj, &name).map(|_| ()))?,
        Step::Document { replace, after, name, bytes } => match replace.filter(|&i| session.prj.pages.get(i).is_some_and(|p| p.kind == PageKind::Document)) {
            Some(i) => edit_copy(session, "replace_document", |prj| {
                *prj.pages[i].graphics_mut().document_mut() = Some(Document::new(&name, &bytes));
                Ok(())
            })?,
            None => edit_copy(session, "add_document_page", |prj| {
                added = Some(ops::add_document_page(prj, after.min(prj.pages.len().saturating_sub(1)), &name, &bytes));
                Ok(())
            })?,
        },
    }
    Ok(added)
}

/// The row `i` of the project's frames when it still holds the frame `name`, otherwise the first frame of that name.
fn frame_row(prj: &openecraft_core::model::Project, i: usize, name: &str) -> Option<usize> {
    prj.forms.frames.get(i).is_some_and(|f| f.name == name).then_some(i).or_else(|| prj.forms.frames.iter().position(|f| f.name == name))
}

/// The project's frame of the row `i` as the controls leave it `after`, as an edit that stays open while the user
/// types or drags; the editor commits it when its main window sees no gesture.
pub fn open_frame(session: &mut Session, i: usize, after: PlotFrame) -> Result<(), String> {
    let forms = &session.prj.forms;
    if forms.frames.get(i).is_none_or(|f| f.same(&after)) {
        return Ok(());
    }
    session.prj.refuse_shadowed("plot_frame", &forms.frames[i].name)?;
    let mut next = forms.clone();
    next.frames[i] = after;
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::forms(forms.clone()), FieldValue::forms(next));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The selected frame, including authored artwork and live page fields.
pub fn frame_preview(ui: &mut egui::Ui, f: &PlotFrame, prj: &openecraft_core::model::Project, page_i: usize) {
    let (w, h) = f.size();
    let k = (220.0 / w).min(160.0 / h);
    let (resp, painter) = ui.allocate_painter(vec2(w * k + 4.0, h * k + 4.0), Sense::hover());
    let o = resp.rect.min + vec2(2.0, 2.0);
    painter.rect_filled(egui::Rect::from_min_size(o, vec2(w*k,h*k)), 0.0, Color32::WHITE);
    let pal = crate::editor::Palette::new(false);
    let mut draw = crate::editor::EguiDraw { painter: &painter, origin: o, zoom: k, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    openecraft_core::render::draw_plot_frame(&mut draw, prj, page_i, f);
}
