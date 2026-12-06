//! Revisions window: revisions with their status, the release workflow (submit
//! for review, approve / reject, release) and the changes since the last released
//! revision.

use openecraft_ui::icons::{self, Icon};
use crate::session::Session;
use openecraft_core::engine::{self, FieldValue, Op, Origin, PropRef, TypedOp, Value};
use openecraft_core::model::Project;
use openecraft_core::revision::{self, Status};
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct RevisionsUi {
    name: String,
    date: String,
    author: String,
    description: String,
    /// Lock all pages when releasing.
    lock: bool,
    /// Note of an approval / rejection.
    note: String,
    /// Approvers as edited (comma separated).
    approvers: String,
    editing_approvers: bool,
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Draft => Color32::GRAY,
        Status::InReview => Color32::from_rgb(70, 130, 220),
        Status::Approved => crate::style::ok(),
        Status::Rejected => crate::style::error(),
        Status::Released => Color32::from_rgb(140, 140, 160),
    }
}

/// What a button of the open revision asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Submit,
    Withdraw,
    Discard,
    Decide(bool),
    Release,
}

/// What the user did in the pane, done after drawing as one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    Workflow(revision::Workflow),
    /// Locks or unlocks the page (index).
    LockPage(usize, bool),
    /// Locks or unlocks all pages.
    LockAll(bool),
    /// Creates the revision of the form.
    Create,
    /// A button of the open revision (index).
    Revision(usize, Action),
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct RevisionsOut {
    /// Message of a revision step, or the reason it failed.
    pub notice: Option<Result<String, String>>,
    /// Select the page (index) and item.
    pub jump: Option<(usize, u64)>,
    /// Show the revision overview report.
    pub overview: bool,
}

/// Draws the pane; `user` signs a decision, `marks` is the editor's setting to mark changes.
#[allow(clippy::too_many_lines)]
pub(super) fn revisions_pane(session: &mut Session, st: &mut RevisionsUi, user: &str, marks: &mut bool, ui: &mut egui::Ui) -> RevisionsOut {
    let mut out = RevisionsOut::default();
    {
        let mut create = false;
        let mut lock = None;
        let mut action = None;
        let r = &mut *st;
        if r.name.is_empty() {
            r.name = revision::next_name(&session.prj);
            r.date = session.prj.info.date.clone();
            r.author = session.prj.info.creator.clone();
        }
        let mut wf = session.prj.workflow.clone();
        let mut page_locked = session.prj.pages[session.page].locked;
        let locked = session.prj.pages.iter().filter(|p| p.locked).count();
        let open_rev = revision::open_revision(&session.prj);
        ui.scope(|ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("revs").striped(true).num_columns(5).show(ui, |ui| {
                    for h in [tr("Index"), tr("Status"), tr("Date"), tr("Author"), tr("Description")] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (i, r) in session.prj.revisions.iter().enumerate() {
                        let s = revision::status(&session.prj, i);
                        ui.label(&r.name);
                        ui.label(RichText::new(s.title()).color(status_color(s)));
                        ui.label(&r.date);
                        ui.label(&r.author);
                        ui.label(&r.description);
                        ui.end_row();
                    }
                });
                if session.prj.revisions.is_empty() {
                    ui.weak(tr("No revision yet. Changes are tracked from the first revision on."));
                }

                ui.separator();
                egui::CollapsingHeader::new(RichText::new(tr("Approval workflow")).strong()).id_salt("workflow").default_open(wf.active()).show(ui, |ui| {
                    let rui = &mut *st;
                    if !rui.editing_approvers {
                        rui.approvers = wf.approvers.join(", ");
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Approvers"));
                        let resp = ui.add(egui::TextEdit::singleline(&mut rui.approvers).hint_text(tr("User names, separated by commas")).desired_width(300.0));
                        if resp.changed() {
                            wf.approvers = rui.approvers.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
                        }
                        rui.editing_approvers = resp.has_focus();
                    });
                    if wf.active() {
                        ui.horizontal(|ui| {
                            ui.label(tr("Approvals needed"));
                            let n = wf.approvers.len();
                            ui.add(egui::DragValue::new(&mut wf.required).range(0..=n).clamp_existing_to_range(false));
                            ui.weak(if wf.required == 0 { tr("0 = all approvers") } else { "" });
                        });
                        ui.weak(tr("New revisions start as drafts, are submitted for review and can be released once approved."));
                    } else {
                        ui.weak(tr("Without approvers a new revision is released directly."));
                    }
                });

                if let Some(i) = open_rev {
                    ui.separator();
                    let rev = &session.prj.revisions[i];
                    let s = revision::status(&session.prj, i);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr_fmt!("Revision {}", rev.name)).strong());
                        ui.label(RichText::new(s.title()).color(status_color(s)).strong());
                        if rev.round > 0 {
                            ui.weak(tr_fmt!("review round {}", rev.round));
                        }
                    });
                    let decisions = revision::decisions(&session.prj, i);
                    if s != Status::Draft {
                        let approved = decisions.iter().filter(|a| a.approved).count();
                        ui.label(tr_fmt!("{} of {} approvals", approved, wf.needed()));
                        for a in &decisions {
                            let (text, color) = if a.approved { (tr("approved"), crate::style::ok()) } else { (tr("rejected"), crate::style::error()) };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(text).color(color));
                                ui.label(format!("{} {}", a.user, a.date));
                                if !a.note.is_empty() {
                                    ui.weak(&a.note);
                                }
                            });
                        }
                    }
                    let is_approver = wf.is_approver(user);
                    let rui = &mut *st;
                    ui.horizontal_wrapped(|ui| match s {
                        Status::Draft => {
                            if wf.active() {
                                if ui.button(tr("Submit for review")).clicked() {
                                    action = Some(Action::Submit);
                                }
                            } else if ui.button(tr("Release")).clicked() {
                                action = Some(Action::Release);
                            }
                            if ui.button(tr("Discard draft")).clicked() {
                                action = Some(Action::Discard);
                            }
                        }
                        _ => {
                            if is_approver {
                                ui.add(egui::TextEdit::singleline(&mut rui.note).hint_text(tr("Note")).desired_width(160.0));
                                if icons::text_button(ui, Icon::Check, tr("Approve")).clicked() {
                                    action = Some(Action::Decide(true));
                                }
                                if icons::text_button(ui, Icon::Close, tr("Reject")).clicked() {
                                    action = Some(Action::Decide(false));
                                }
                            } else {
                                ui.weak(tr_fmt!("Approving needs an approver; you are \"{}\".", user));
                            }
                            if ui.button(tr("Submit again")).on_hover_text(tr("With the current pages; the approvals so far become void")).clicked() {
                                action = Some(Action::Submit);
                            }
                            if ui.button(tr("Withdraw")).clicked() {
                                action = Some(Action::Withdraw);
                            }
                            if s == Status::Approved {
                                ui.checkbox(&mut rui.lock, tr("Lock all pages"));
                                if ui.button(RichText::new(tr("Release")).strong()).clicked() {
                                    action = Some(Action::Release);
                                }
                            }
                        }
                    });
                } else {
                    ui.separator();
                    let rui = &mut *st;
                    ui.label(RichText::new(tr("New revision")).strong());
                    egui::Grid::new("newrev").num_columns(2).show(ui, |ui| {
                        ui.label(tr("Index"));
                        ui.add(egui::TextEdit::singleline(&mut rui.name).desired_width(60.0));
                        ui.end_row();
                        ui.label(tr("Date"));
                        ui.add(egui::TextEdit::singleline(&mut rui.date).hint_text(tr("YYYY-MM-DD")).desired_width(100.0));
                        ui.end_row();
                        ui.label(tr("Author"));
                        ui.text_edit_singleline(&mut rui.author);
                        ui.end_row();
                        ui.label(tr("Description"));
                        ui.text_edit_multiline(&mut rui.description);
                        ui.end_row();
                    });
                    let label = if wf.active() {
                        tr("Create draft")
                    } else {
                        ui.checkbox(&mut rui.lock, tr("Release: lock all pages"));
                        tr("Create revision")
                    };
                    create = ui.add_enabled(!rui.name.trim().is_empty(), egui::Button::new(label)).clicked();
                }

                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr_fmt!("{} of {} pages locked", locked, session.prj.pages.len()));
                    if ui.button(tr("Lock all")).clicked() {
                        lock = Some(true);
                    }
                    if ui.button(tr("Unlock all")).clicked() {
                        lock = Some(false);
                    }
                    ui.checkbox(&mut page_locked, tr_fmt!("Page {} locked", session.prj.pages[session.page].name));
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let since = revision::last_released(&session.prj).map(|r| r.name.clone()).unwrap_or_default();
                    ui.label(RichText::new(if since.is_empty() { tr("Changes").to_string() } else { tr_fmt!("Changes since revision {}", since) }).strong());
                    ui.checkbox(&mut *marks, tr("Revision marks"));
                    out.overview = icons::text_button(ui, Icon::Report, tr("Revision overview")).clicked();
                });
                for pc in &session.analysis.changes {
                    let title = match pc.page {
                        Some(_) => tr_fmt!("Page {} ({})", pc.name, pc.changes.len()),
                        None => tr_fmt!("Page {} (deleted)", pc.name),
                    };
                    egui::CollapsingHeader::new(title).id_salt(("chg", pc.page_id)).show(ui, |ui| {
                        for c in &pc.changes {
                            let text = if c.details.is_empty() { format!("{} {} {}", tr(c.what), c.kind.title(), c.label) } else { format!("{} {} {} ({})", tr(c.what), c.kind.title(), c.label, c.details_text()) };
                            match pc.page {
                                Some(pi) if c.kind != revision::ChangeKind::Removed => {
                                    if ui.link(text.trim()).clicked() {
                                        out.jump = Some((pi, if c.what == "Page" { 0 } else { c.id }));
                                    }
                                }
                                _ => {
                                    ui.label(RichText::new(text.trim()).color(Color32::from_rgb(200, 80, 80)));
                                }
                            }
                        }
                    });
                }
                if session.analysis.changes.is_empty() && revision::last_released(&session.prj).is_some() {
                    ui.weak(tr("No changes since the last revision."));
                }
            });
        });
        let mut steps = Vec::new();
        if wf != session.prj.workflow {
            steps.push(Step::Workflow(wf));
        }
        if page_locked != session.prj.pages[session.page].locked {
            steps.push(Step::LockPage(session.page, page_locked));
        }
        if create {
            steps.push(Step::Create);
        }
        if let (Some(action), Some(i)) = (action, open_rev) {
            steps.push(Step::Revision(i, action));
        }
        if let Some(l) = lock {
            steps.push(Step::LockAll(l));
        }
        for s in steps {
            if let Some(notice) = revisions_step(session, st, user, s) {
                out.notice = Some(notice);
            }
        }
    }
    out
}

/// Does what the user asked for in the pane, as one undo step; gives the message of a revision step or the
/// reason it failed (nothing changed then).
pub(super) fn revisions_step(session: &mut Session, st: &mut RevisionsUi, user: &str, step: Step) -> Option<Result<String, String>> {
    match step {
        Step::Workflow(wf) => {
            if wf != session.prj.workflow {
                let before = FieldValue::workflow(session.prj.workflow.clone());
                apply(session, "edit_workflow", vec![TypedOp::set_field(before, FieldValue::workflow(wf))]);
            }
            None
        }
        Step::LockPage(page, locked) => {
            let ops = session.prj.pages.get(page).and_then(|pg| TypedOp::set(&session.prj, pg.id, PropRef::PageLocked, Value::Flag(locked)));
            apply(session, "lock_page", ops.into_iter().collect());
            None
        }
        Step::LockAll(locked) => {
            let ops = session.prj.pages.iter().filter(|pg| pg.locked != locked).filter_map(|pg| TypedOp::set(&session.prj, pg.id, PropRef::PageLocked, Value::Flag(locked))).collect();
            apply(session, "lock_pages", ops);
            None
        }
        Step::Create => {
            let name = st.name.trim().to_string();
            let (date, author, description, lock) = (st.date.clone(), st.author.clone(), st.description.clone(), st.lock);
            let result = edit(session, "create_revision", |prj| {
                revision::create(prj, &name, &date, &author, &description, lock);
                Ok(())
            });
            Some(result.map(|_| {
                st.name.clear();
                st.description.clear();
                if session.prj.workflow.active() { tr_fmt!("Draft of revision {} created", name) } else { tr_fmt!("Revision {} created", name) }
            }))
        }
        Step::Revision(i, action) => {
            let name = session.prj.revisions.get(i)?.name.clone();
            Some(match action {
                Action::Submit => edit(session, "submit_revision", |prj| revision::submit(prj, i)).map(|_| tr_fmt!("Revision {} submitted for review", name)),
                Action::Withdraw => edit(session, "withdraw_revision", |prj| {
                    revision::withdraw(prj, i);
                    Ok(())
                })
                .map(|_| tr_fmt!("Revision {} withdrawn", name)),
                Action::Discard => edit(session, "discard_revision", |prj| {
                    revision::discard(prj, i);
                    Ok(())
                })
                .map(|_| {
                    st.name.clear();
                    tr_fmt!("Draft of revision {} discarded", name)
                }),
                Action::Decide(approved) => {
                    let note = std::mem::take(&mut st.note);
                    let date = openecraft_ui::io::today();
                    edit(session, "decide_revision", |prj| revision::decide(prj, i, user, &date, approved, note.trim()))
                        .map(|_| if approved { tr_fmt!("Revision {} approved by {}", name, user) } else { tr_fmt!("Revision {} rejected by {}", name, user) })
                }
                Action::Release => edit(session, "release_revision", |prj| revision::release(prj, i, st.lock)).map(|_| tr_fmt!("Revision {} released", name)),
            })
        }
    }
}

/// Applies `ops` as one undo step named `command`; an edit still open is committed first.
fn apply(session: &mut Session, command: &str, ops: Vec<TypedOp>) {
    if ops.is_empty() {
        return;
    }
    if session.has_open_ops() {
        session.commit(true);
    }
    // Made from the project's own fields: the ops fit.
    _ = session.edit_ops(Origin::Editor, command, ops.into_iter().map(Op::Typed).collect());
}

/// Changes the project by `f` as one undo step named `command`, made of the typed ops of what it did; when `f`
/// fails nothing changes.
fn edit(session: &mut Session, command: &str, f: impl FnOnce(&mut Project) -> Result<(), String>) -> Result<(), String> {
    let mut next = Project::clone(&session.prj);
    f(&mut next)?;
    let ops = engine::diff(&session.prj, &next);
    // A revision step changes the lists beside the pages and page properties only, never gives ids that repeat.
    debug_assert!(!ops.iter().any(TypedOp::is_whole_objects), "{command} set the pages, devices or parts whole");
    apply(session, command, ops);
    Ok(())
}

#[cfg(test)]
mod tests;
