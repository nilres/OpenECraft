//! History pane (roadmap 4.12): the audit of the history of the open project folder, the author,
//! time, front end and change of every operation kept there, for the whole project, the selected
//! object, a page or a revision. It reads the answer of the tool `project_history`
//! (`journal_history::query`) when a filter changes or on *Refresh*; selecting a change shows its
//! object. The rows ([`rows`]) are kept apart from the drawing.

use super::library_items_ui::{folder, time_text};
use crate::session::Session;
use egui::RichText;
use openecraft_api::builtin::history::DEFAULT_LIMIT;
use openecraft_core::engine::{kind_on, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::store::journal_history::{self, Query};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::Value;
use std::path::PathBuf;

/// What the changes are listed of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Project,
    /// The object of this ID.
    Object(u64),
    /// The page of this ID: the page itself and what is on it.
    Page(u64),
}

/// The filters of the pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub scope: Scope,
    /// Only the changes of this author; empty: of all.
    pub author: String,
    /// Only the changes made for the revision of this index (`Project::revisions`).
    pub revision: Option<usize>,
}

/// One change of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// As written ([`time_text`] shows it).
    pub time: String,
    pub author: String,
    pub front_end: String,
    pub command: String,
    /// The kinds of its operations, each once, in their order.
    pub ops: Vec<String>,
    /// The IDs of the objects (and their pages) its operations touch.
    pub objects: Vec<u64>,
}

/// The rows of an answer with how many matched, the number of broken segments and the day a
/// clean-up dropped the lines before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub rows: Vec<Row>,
    pub matched: usize,
    pub broken: usize,
    pub cleaned_before: Option<String>,
}

#[derive(Default)]
pub struct HistoryUi {
    pub filter: Filter,
    /// The author as typed, taken over when the field is left.
    author: String,
    read: Option<Read>,
}

/// A listing with the folder and the filter it was read for.
struct Read {
    dir: PathBuf,
    filter: Filter,
    listing: Listing,
    /// Whether the object of each row was in the project then ([`target`] is too slow for every frame).
    shown: Vec<bool>,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct HistoryOut {
    /// Select the page (index) and item (0: the page).
    pub jump: Option<(usize, u64)>,
}

/// The query of the history for `filter` on `prj`: a revision is the time from the date of the
/// revision before (none for the first) to its own date, both days included.
/// shortcut: revisions carry a day, no time, so a change on the day of a release counts for both
/// revisions; take the time of the release line of the history if that is asked for.
pub fn query(prj: &Project, filter: &Filter) -> Query {
    let day = |i: usize| prj.revisions.get(i).map(|r| r.date.trim().to_string()).filter(|d| journal_history::is_day(d));
    let (since, until) = match filter.revision {
        Some(i) => (i.checked_sub(1).and_then(day), day(i)),
        None => (None, None),
    };
    let object = match filter.scope {
        Scope::Project => None,
        Scope::Object(id) | Scope::Page(id) => Some(id),
    };
    let author = Some(filter.author.trim().to_string()).filter(|a| !a.is_empty());
    Query { object, author, since, until, limit: DEFAULT_LIMIT, ..Query::default() }
}

/// The rows of the answer of `project_history` in the order of the changes.
pub fn rows(answer: &Value) -> Listing {
    let text = |l: &Value, key: &str| l[key].as_str().unwrap_or_default().to_string();
    let rows = answer["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let mut ops: Vec<String> = Vec::new();
            let mut objects: Vec<u64> = Vec::new();
            for op in l["ops"].as_array().into_iter().flatten() {
                let Some((kind, body)) = op.as_object().and_then(|o| o.iter().next()) else { continue };
                if !ops.contains(kind) {
                    ops.push(kind.clone());
                }
                // A compressed op names its objects, a whole one its object and page.
                let ids = body["objects"].as_array().into_iter().flatten().chain([&body["object"], &body["page"]]).filter_map(Value::as_u64);
                for id in ids.filter(|&id| id != PROJECT) {
                    if !objects.contains(&id) {
                        objects.push(id);
                    }
                }
            }
            Row { time: text(l, "time"), author: text(l, "author"), front_end: text(l, "front_end"), command: text(l, "command"), ops, objects }
        })
        .collect();
    Listing {
        rows,
        matched: answer["matched"].as_u64().unwrap_or_default() as usize,
        broken: answer["broken"].as_array().map_or(0, Vec::len),
        cleaned_before: answer["cleaned_before"].as_str().map(str::to_string),
    }
}

/// Where a change of `objects` is shown in `prj`: the page (index) of the first object still there
/// and the object (0 for a page itself).
pub fn target(prj: &Project, objects: &[u64]) -> Option<(usize, u64)> {
    objects.iter().find_map(|&id| {
        prj.pages.iter().position(|pg| pg.id == id).map(|i| (i, 0)).or_else(|| prj.pages.iter().position(|pg| kind_on(pg, id).is_some()).map(|i| (i, id)))
    })
}

/// Draws the pane; `selected` is the single object selected in the editor.
pub fn history_pane(session: &mut Session, st: &mut HistoryUi, selected: Option<u64>, ui: &mut egui::Ui) -> HistoryOut {
    let mut out = HistoryOut::default();
    let Some(dir) = folder(session) else {
        ui.label(tr("The history is kept in a project folder (.oecproj)"));
        return out;
    };
    // The objects and revisions of another project are others.
    if st.read.as_ref().is_some_and(|read| read.dir != dir) {
        *st = HistoryUi::default();
    }
    let page_id = session.prj.pages.get(session.page).map_or(PROJECT, |pg| pg.id);
    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        let f = &mut st.filter;
        ui.label(tr("Changes of"));
        let shown = match f.scope {
            Scope::Project => tr("Whole project").to_string(),
            Scope::Object(id) => tr_fmt!("Object {}", id),
            Scope::Page(id) => session.prj.pages.iter().find(|pg| pg.id == id).map_or_else(|| tr_fmt!("Object {}", id), |pg| tr_fmt!("Page {}", pg.name)),
        };
        egui::ComboBox::from_id_salt("history_scope").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.scope, Scope::Project, tr("Whole project"));
            if let Some(pg) = session.prj.pages.get(session.page) {
                ui.selectable_value(&mut f.scope, Scope::Page(page_id), tr_fmt!("Page {}", pg.name));
            }
            ui.add_enabled_ui(selected.is_some(), |ui| {
                if ui.selectable_label(selected.is_some_and(|id| f.scope == Scope::Object(id)), tr("Selected object")).on_disabled_hover_text(tr("Select one object on the page")).clicked() {
                    if let Some(id) = selected {
                        f.scope = Scope::Object(id);
                    }
                }
            });
        });
        ui.label(tr("Revision"));
        let shown = f.revision.and_then(|i| session.prj.revisions.get(i)).map_or_else(|| tr("All").to_string(), |r| r.name.clone());
        egui::ComboBox::from_id_salt("history_revision").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut f.revision, None, tr("All"));
            for (i, r) in session.prj.revisions.iter().enumerate() {
                ui.selectable_value(&mut f.revision, Some(i), &r.name);
            }
        });
        ui.label(tr("Author"));
        if ui.add(egui::TextEdit::singleline(&mut st.author).hint_text(tr("All")).desired_width(120.0)).lost_focus() {
            f.author.clone_from(&st.author);
        }
        refresh = ui.button(tr("Refresh")).clicked();
    });
    let stale = st.read.as_ref().is_none_or(|read| read.filter != st.filter);
    if refresh || stale {
        // The changes of this session are written to the folder first.
        session.fold_committed();
        let answer = journal_history::query(&*session.file_system(), &dir, &query(&session.prj, &st.filter));
        let listing = rows(&answer);
        let shown = listing.rows.iter().map(|r| target(&session.prj, &r.objects).is_some()).collect();
        st.read = Some(Read { dir, filter: st.filter.clone(), listing, shown });
    }
    let Some(Read { listing, shown, .. }) = &st.read else { return out };
    if listing.broken > 0 {
        ui.colored_label(crate::style::error(), tr_fmt!("{} segments of the history are missing or were changed", listing.broken));
    }
    if let Some(day) = &listing.cleaned_before {
        ui.weak(tr_fmt!("The history before {} was cleaned up", day));
    }
    if listing.rows.is_empty() {
        ui.weak(tr("No changes in the history"));
        return out;
    }
    if listing.matched > listing.rows.len() {
        ui.weak(tr_fmt!("The latest {} of {} changes", listing.rows.len(), listing.matched));
    }
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("history").striped(true).num_columns(5).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Time"), tr("Author"), tr("Front end"), tr("Command"), tr("Kinds of operations")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            // Newest first.
            for (r, shown) in listing.rows.iter().zip(shown).rev() {
                let time = time_text(&r.time);
                if *shown {
                    let link = ui.link(time).on_hover_text(tr("Show the object of the change"));
                    if link.clicked() {
                        out.jump = target(&session.prj, &r.objects);
                    }
                    link.context_menu(|ui| {
                        if ui.button(tr("Show")).clicked() {
                            out.jump = target(&session.prj, &r.objects);
                            ui.close();
                        }
                    });
                } else {
                    ui.label(time);
                }
                ui.label(&r.author);
                ui.label(&r.front_end);
                ui.label(&r.command);
                ui.label(r.ops.join(", "));
                ui.end_row();
            }
        });
    });
    out
}

#[cfg(test)]
mod tests;
