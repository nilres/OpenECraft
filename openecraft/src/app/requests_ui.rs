//! Change requests window: requests from inside or outside the project with
//! status, affected pages and devices, the implementing revision and linked
//! comments; exchange with other systems as CSV or JSON.

use openecraft_ui::icons::{self, Icon};
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::review::{self, ChangeRequest, Hit, Priority, Record, RequestStatus};
use openecraft_core::structure;
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct RequestsUi {
    pub open: bool,
    selected: Option<u64>,
    /// Also list rejected and closed requests.
    show_done: bool,
    /// Devices as edited (comma separated).
    devices: String,
    devices_for: u64,
}

fn status_color(s: RequestStatus) -> Color32 {
    match s {
        RequestStatus::New => crate::style::lock(),
        RequestStatus::Accepted | RequestStatus::InWork => Color32::from_rgb(70, 130, 220),
        RequestStatus::Implemented => crate::style::ok(),
        RequestStatus::Rejected | RequestStatus::Closed => Color32::GRAY,
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct RequestsOut {
    /// Ask for a file of requests to import.
    pub import: bool,
    /// File name, filter and content to save.
    pub export: Option<(String, (&'static str, &'static str), String)>,
    /// Select the page (index).
    pub jump: Option<usize>,
    /// Show the review tab with this hit selected.
    pub review: Option<Hit>,
}

/// Draws the pane; `user` is the author of a new request or comment.
pub(super) fn requests_pane(session: &mut Session, st: &mut RequestsUi, user: &str, ui: &mut egui::Ui) -> RequestsOut {
    let mut out = RequestsOut::default();
    {
        let mut new = false;
        let mut export = None;
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                new = icons::text_button(ui, Icon::Plus, tr("New request")).clicked();
                out.import = icons::text_button(ui, Icon::FolderOpen, tr("Import…")).on_hover_text(tr("CSV or JSON from another system; known numbers are updated")).clicked();
                if icons::text_button(ui, Icon::Download, tr("Export CSV")).clicked() {
                    export = Some(false);
                }
                if icons::text_button(ui, Icon::Download, tr("Export JSON")).clicked() {
                    export = Some(true);
                }
                ui.checkbox(&mut st.show_done, tr("Rejected and closed ones too"));
            });
            ui.separator();
            egui::Panel::left("request_list").resizable(true).default_size(330.0).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for r in review::sorted_requests(&session.prj) {
                        if r.status.is_done() && !st.show_done && st.selected != Some(r.id) {
                            continue;
                        }
                        let mut job = egui::text::LayoutJob::default();
                        let normal = egui::TextFormat { color: ui.visuals().text_color(), ..Default::default() };
                        job.append(&format!("{} ", r.number), 0.0, egui::TextFormat { color: ui.visuals().strong_text_color(), ..normal.clone() });
                        job.append(&format!("• {} ", r.status.title()), 0.0, egui::TextFormat { color: status_color(r.status), ..normal.clone() });
                        if r.priority == Priority::High {
                            job.append("! ", 0.0, egui::TextFormat { color: crate::style::error(), ..normal.clone() });
                        }
                        job.append(&r.title, 0.0, normal);
                        if ui.selectable_label(st.selected == Some(r.id), job).clicked() {
                            st.selected = Some(r.id);
                        }
                    }
                    if session.prj.review.live_requests().next().is_none() {
                        ui.weak(tr("No change requests yet."));
                    }
                });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("request_details").auto_shrink([false, false]).show(ui, |ui| {
                    match st.selected.and_then(|id| session.prj.review.request(id).cloned()) {
                        Some(r) => request_details(session, st, user, &mut out, ui, r),
                        None => {
                            ui.weak(tr("Select a request."));
                        }
                    }
                });
            });
        });
        if new {
            let date = openecraft_ui::io::today();
            let id = session.edit(Origin::Editor, "add_request", |prj| review::add_request(prj, tr("New change request"), user, &date));
            st.selected = Some(id);
        }
        out.export = match export {
            Some(true) => Some(("change-requests.json".into(), ("JSON", "json"), review::requests_json(&session.prj))),
            Some(false) => Some(("change-requests.csv".into(), ("CSV", "csv"), review::requests_csv(&session.prj))),
            None => None,
        };
    }
    out
}

fn request_details(session: &mut Session, st: &mut RequestsUi, user: &str, out: &mut RequestsOut, ui: &mut egui::Ui, r: ChangeRequest) {
    {
        let mut e = r.clone();
        egui::Grid::new(("request", r.id)).num_columns(2).show(ui, |ui| {
            ui.label(tr("Number"));
            ui.text_edit_singleline(&mut e.number);
            ui.end_row();
            ui.label(tr("Title"));
            ui.add(egui::TextEdit::singleline(&mut e.title).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(tr("Description"));
            ui.add(egui::TextEdit::multiline(&mut e.description).desired_rows(3).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(tr("Requester"));
            ui.text_edit_singleline(&mut e.requester);
            ui.end_row();
            ui.label(tr("Origin"));
            ui.add(egui::TextEdit::singleline(&mut e.origin).hint_text(tr("e.g. customer, ERP, PLM")));
            ui.end_row();
            ui.label(tr("Date"));
            ui.add(egui::TextEdit::singleline(&mut e.date).hint_text(tr("YYYY-MM-DD")).desired_width(100.0));
            ui.end_row();
            ui.label(tr("Priority"));
            egui::ComboBox::from_id_salt(("request_priority", r.id)).selected_text(e.priority.title()).show_ui(ui, |ui| {
                for p in Priority::ALL {
                    ui.selectable_value(&mut e.priority, p, p.title());
                }
            });
            ui.end_row();
            ui.label(tr("Status"));
            egui::ComboBox::from_id_salt(("request_status", r.id)).selected_text(RichText::new(e.status.title()).color(status_color(e.status))).show_ui(ui, |ui| {
                for s in RequestStatus::ALL {
                    ui.selectable_value(&mut e.status, s, RichText::new(s.title()).color(status_color(s)));
                }
            });
            ui.end_row();
            ui.label(tr("Revision"));
            let shown = if e.revision.is_empty() { tr("(none)").to_string() } else { e.revision.clone() };
            egui::ComboBox::from_id_salt(("request_revision", r.id)).selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut e.revision, String::new(), tr("(none)"));
                let mut names: Vec<String> = session.prj.revisions.iter().map(|r| r.name.clone()).collect();
                let next = openecraft_core::revision::next_name(&session.prj);
                if !names.contains(&next) {
                    names.push(next);
                }
                for n in names {
                    ui.selectable_value(&mut e.revision, n.clone(), n);
                }
            });
            ui.end_row();
            ui.label(tr("Devices"));
            if st.devices_for != r.id {
                st.devices = r.devices.join(", ");
                st.devices_for = r.id;
            }
            if ui.add(egui::TextEdit::singleline(&mut st.devices).hint_text(tr("Device tags, separated by commas")).desired_width(f32::INFINITY)).changed() {
                e.devices = st.devices.split(',').map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).collect();
            }
            ui.end_row();
        });
        let mut goto = None;
        egui::CollapsingHeader::new(tr_fmt!("Affected pages ({})", e.pages.len())).id_salt(("request_pages", r.id)).show(ui, |ui| {
            for (i, pg) in session.prj.pages.iter().enumerate() {
                let mut on = e.pages.contains(&pg.id);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, format!("{} {}", structure::page_full_name(pg), pg.description)).changed() {
                        if on {
                            e.pages.push(pg.id);
                        } else {
                            e.pages.retain(|p| *p != pg.id);
                        }
                    }
                    if on && icons::button(ui, Icon::Next, tr("Go to page")).clicked() {
                        goto = Some(i);
                    }
                });
            }
        });
        let comments: Vec<(u64, u64, String)> = session.prj.review.live_comments().filter(|c| c.request == r.id).map(|c| (c.id, c.page, format!("#{} {}: {}", session.prj.review.comment_number(c.id), c.status.title(), c.text.lines().next().unwrap_or("")))).collect();
        ui.label(RichText::new(tr_fmt!("Comments ({})", comments.len())).strong());
        let mut show_comment = None;
        for (id, page, text) in comments {
            if ui.link(text).clicked() {
                show_comment = Some((id, page));
            }
        }
        let add_comment = icons::text_button(ui, Icon::Comment, tr("Comment on the current page")).on_hover_text(tr("Linked to this request")).clicked();
        ui.separator();
        let delete = icons::text_button(ui, Icon::Delete, tr("Delete request")).clicked();

        if delete {
            e.deleted = true;
            st.selected = None;
        }
        if e != r {
            e.bump();
            session.edit(Origin::Editor, "edit_request", |prj| {
                if let Some(old) = prj.review.requests.iter_mut().find(|o| o.id == r.id) {
                    *old = e;
                }
            });
        }
        if add_comment {
            let page = session.prj.pages[session.page].id;
            let date = openecraft_ui::io::today();
            let id = session.edit(Origin::Editor, "add_comment", |prj| {
                let id = review::add_comment(prj, page, openecraft_core::geom::p(20.0, 20.0), user, &date, "");
                if let Some(c) = prj.review.comment_mut(id) {
                    c.request = r.id;
                }
                id
            });
            out.review = Some(Hit::Comment(id));
        }
        if let Some((id, page)) = show_comment {
            if let Some(pi) = session.prj.pages.iter().position(|p| p.id == page) {
                out.jump = Some(pi);
            }
            out.review = Some(Hit::Comment(id));
        }
        if let Some(i) = goto {
            out.jump = Some(i);
        }
    }
}

#[cfg(test)]
mod tests;
