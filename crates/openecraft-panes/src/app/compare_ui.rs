//! Compare window: the changes of the project from a baseline, a revision or another
//! project file, one row per object with its changed properties (`compare::changes`,
//! objects paired by id, so a renamed device is changed); selected rows are taken over.
//! The comparison runs as a job beside the window, one kind of object after the other,
//! and can be stopped. Baselines are created and deleted here.

use openecraft_ui::icons::{self, Icon};
use super::edit_copy;
use crate::session::Session;
use openecraft_core::compare::changes::{self as records, Kind, ObjectChange};
use openecraft_core::compare::{self, Difference, Item};
use openecraft_core::model::Project;
use openecraft_core::revision::ChangeKind;
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Ctx, Handle, Outcome, Progress, Runner};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The comparison running beside the window: the differences, with the change records as partial results.
type Running = Handle<Vec<Difference>, Vec<ObjectChange>>;

#[derive(Default)]
pub struct CompareUi {
    pub open: bool,
    /// Name and project compared with.
    pub source: Option<(String, Arc<Project>)>,
    /// The differences the ticks and the take-over are of.
    pub diffs: Vec<Difference>,
    /// The changes from the source to the project (`changes(source, project)`: added is only in
    /// the project); while a comparison runs, those it found so far.
    pub changes: Vec<ObjectChange>,
    /// History revision the differences were computed for.
    pub diff_rev: u64,
    /// Where the comparison runs (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    /// The comparison running and the revision it is of.
    job: Option<(u64, Running)>,
    /// The revision whose comparison was stopped or failed, with the error: not started again by itself.
    stopped: Option<(u64, String)>,
    /// The differences ticked, by the element: a tick follows its difference when the differences are found again.
    pub checked: BTreeSet<Item>,
    pub baseline_name: String,
    pub baseline_description: String,
}

impl CompareUi {
    /// Compares with a project file that finished loading.
    pub fn set_file(&mut self, name: &str, prj: Project) {
        self.set_source(tr_fmt!("File {}", name), prj);
        self.open = true;
    }

    /// Compares with a kept version of local changes of a shared project.
    pub fn set_kept(&mut self, name: String, prj: Project) {
        self.set_source(name, prj);
        self.open = true;
    }

    pub fn set_source(&mut self, name: String, prj: Project) {
        self.source = Some((name, Arc::new(prj)));
        self.diff_rev = 0;
        self.checked.clear();
        self.diffs.clear();
        self.changes.clear();
        self.stopped = None;
        if let Some((_, job)) = self.job.take() {
            job.cancel();
        }
    }

    /// Starts the comparison of `current` at history revision `rev` when there is none of it, and takes
    /// what the running one found; the differences and their revision change only once it is done.
    pub fn update(&mut self, current: &Project, rev: u64) {
        let Some((_, other)) = &self.source else { return };
        let started = self.job.as_ref().is_some_and(|(r, _)| *r == rev);
        if self.diff_rev != rev && !started && !self.stopped.as_ref().is_some_and(|(r, _)| *r == rev) {
            if let Some((_, old)) = self.job.take() {
                old.cancel();
            }
            let (current, other) = (Arc::new(current.clone()), other.clone());
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.changes.clear();
            self.job = Some((rev, runner.start(tr("Comparing the project"), move |ctx: &Ctx<Vec<ObjectChange>>| compare_job(ctx, &current, &other))));
        }
        let Some((r, job)) = &self.job else { return };
        let r = *r;
        self.changes.extend(job.take_partials().into_iter().flatten());
        match job.take() {
            None => {}
            Some(Outcome::Done(diffs)) => {
                self.job = None;
                self.diffs = diffs;
                self.diff_rev = r;
                let items: BTreeSet<&Item> = self.diffs.iter().map(|d| &d.item).collect();
                self.checked.retain(|i| items.contains(i));
            }
            Some(Outcome::Cancelled) => {
                self.job = None;
                self.stopped = Some((r, String::new()));
            }
            Some(Outcome::Failed(e)) => {
                self.job = None;
                self.stopped = Some((r, e));
            }
        }
    }

    /// How far the running comparison is; `None` when none runs.
    pub fn progress(&self) -> Option<Progress> {
        self.job.as_ref().map(|(_, job)| job.progress())
    }

    /// Stops the running comparison; it is not started again until [`CompareUi::compare_again`].
    pub fn stop(&mut self) {
        if let Some((r, job)) = self.job.take() {
            job.cancel();
            self.stopped = Some((r, String::new()));
        }
    }

    /// The comparison was stopped (empty) or failed (the error).
    pub fn stopped(&self) -> Option<&str> {
        self.stopped.as_ref().map(|(_, e)| e.as_str())
    }

    /// Starts a stopped comparison again at the next update.
    pub fn compare_again(&mut self) {
        self.stopped = None;
    }

    /// The rows of the pane: the change records of one object together, each with the differences
    /// its tick takes over; then the differences no record names (the page order).
    pub fn rows(&self) -> Vec<Row<'_>> {
        rows(&self.changes, &self.diffs, self.source.as_ref().map(|s| &*s.1))
    }

    /// The differences the tick of `row` takes over.
    pub fn items(&self, row: &Row) -> Vec<Item> {
        row.items(&self.diffs, self.source.as_ref().map(|s| &*s.1))
    }
}

/// The rows of `changes` and `diffs`, as [`CompareUi::rows`].
fn rows<'a>(changes: &'a [ObjectChange], diffs: &'a [Difference], source: Option<&Project>) -> Vec<Row<'a>> {
    {
        let mut rows: Vec<Row> = Vec::new();
        for c in changes {
            match rows.last_mut() {
                Some(Row::Object(last)) if same_object(last[0], c) => last.push(c),
                _ => rows.push(Row::Object(vec![c])),
            }
        }
        let named: BTreeSet<Item> = changes.iter().flat_map(|c| items_of(c, diffs, source)).collect();
        rows.extend(diffs.iter().filter(|d| !named.contains(&d.item)).map(Row::Difference));
        rows
    }
}

/// A row of the pane.
#[derive(Debug, PartialEq)]
pub enum Row<'a> {
    /// The records of one object, one per changed property.
    Object(Vec<&'a ObjectChange>),
    /// A difference no record names.
    Difference(&'a Difference),
}

impl Row<'_> {
    /// The differences the tick of the row takes over.
    pub fn items(&self, diffs: &[Difference], source: Option<&Project>) -> Vec<Item> {
        match self {
            Row::Object(records) => {
                let mut items: Vec<Item> = records.iter().flat_map(|c| items_of(c, diffs, source)).collect();
                items.sort();
                items.dedup();
                items
            }
            Row::Difference(d) => vec![d.item.clone()],
        }
    }
}

fn same_object(a: &ObjectChange, b: &ObjectChange) -> bool {
    (a.kind, a.object, a.id, &a.name, a.page) == (b.kind, b.object, b.id, &b.name, b.page)
}

/// The comparison of the job: the change records one kind of object after the other as partial
/// results, then the differences; it stops between them once cancelled.
pub fn compare_job(ctx: &Ctx<Vec<ObjectChange>>, current: &Project, other: &Project) -> Vec<Difference> {
    let n = records::STEPS.len() as f32 + 1.0;
    for (i, label) in records::STEPS.iter().enumerate() {
        if ctx.cancelled() {
            return Vec::new();
        }
        ctx.progress(i as f32 / n, tr(label));
        ctx.partial(records::step(other, current, i));
    }
    if ctx.cancelled() {
        return Vec::new();
    }
    ctx.progress((n - 1.0) / n, tr("Differences"));
    compare::diff(current, other)
}

/// The differences taking `c` over changes: those of its page for an object on a page (of a moved one
/// also its page in the `source`, so that taking it over moves it back), those of the object
/// otherwise, and of a renamed one those of its old name too; only those of `diffs`.
pub fn items_of(c: &ObjectChange, diffs: &[Difference], source: Option<&Project>) -> Vec<Item> {
    let renamed = (c.property == "Device tag").then(|| c.old.clone());
    let by_name = |item: fn(String) -> Item| std::iter::once(c.name.clone()).chain(renamed.clone()).map(item).collect::<Vec<_>>();
    let mut items = match (c.object, c.page, c.id) {
        (_, Some(page), _) => vec![Item::Page(page)],
        ("Page", None, Some(id)) => vec![Item::Page(id)],
        ("Device", ..) => by_name(Item::Device),
        ("Terminal strip", ..) => by_name(Item::Strip),
        ("Plug", ..) => by_name(Item::Plug),
        ("PLC card", ..) => by_name(Item::PlcCard),
        ("Part", ..) => vec![Item::Part(c.name.clone())],
        ("Potential", ..) => vec![Item::Potential(c.name.clone())],
        ("Connection class", ..) => vec![Item::ConnectionClass(c.name.clone())],
        ("Cable", _, Some(id)) => vec![Item::Cable(id)],
        ("Harness", _, Some(id)) => vec![Item::Harness(id)],
        ("Enclosure", _, Some(id)) => vec![Item::Enclosure(id)],
        ("Settings", ..) => diffs.iter().filter(|d| matches!(d.item, Item::Section(_)) && d.name == c.name).map(|d| d.item.clone()).collect(),
        _ => Vec::new(),
    };
    if let (Kind::Moved, Some(id), Some(source)) = (c.kind, c.id, source) {
        items.extend(source.pages.iter().filter(|p| openecraft_core::options::item_ids(p).contains(&id)).map(|p| Item::Page(p.id)));
    }
    items.retain(|i| diffs.iter().any(|d| d.item == *i));
    items
}

/// The kind of a change record as the pane names it, with its colour and what taking it over does.
pub fn record_kind(k: Kind) -> ChangeKind {
    match k {
        Kind::Added => ChangeKind::Added,
        Kind::Removed => ChangeKind::Removed,
        Kind::Changed | Kind::Moved => ChangeKind::Modified,
    }
}

pub fn record_title(k: Kind) -> &'static str {
    match k {
        Kind::Moved => tr("moved"),
        k => record_kind(k).title(),
    }
}

pub fn kind_color(k: ChangeKind) -> Color32 {
    match k {
        ChangeKind::Added => crate::style::ok(),
        ChangeKind::Removed => crate::style::error(),
        ChangeKind::Modified => crate::style::changed(),
    }
}

/// What taking a difference over does to the current project.
pub fn take_text(k: ChangeKind) -> &'static str {
    match k {
        ChangeKind::Added => tr("only here: taking over removes it"),
        ChangeKind::Removed => tr("only there: taking over adds it"),
        ChangeKind::Modified => tr("different: taking over replaces it"),
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct CompareOut {
    /// Message about a baseline or a take-over.
    pub notice: Option<String>,
    /// Ask for a project file to compare with.
    pub open_file: bool,
    /// Select the page (index).
    pub jump: Option<usize>,
    /// Reasons a click could not be done.
    pub errors: Vec<String>,
}

/// A click of the pane: one undo step each.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// A baseline of the name, the date, the author and the description.
    AddBaseline { name: String, date: String, author: String, description: String },
    /// Deletes the baseline of the row, the name and the date.
    DeleteBaseline(usize, String, String),
    /// Takes the items over from the source; the number is the revision of the history the differences were found at.
    TakeOver(u64, Vec<Item>),
}

/// Draws the pane; `user` is the author of a new baseline.
#[allow(clippy::too_many_lines)]
pub fn compare_pane(session: &mut Session, st: &mut CompareUi, user: &str, ui: &mut egui::Ui) -> CompareOut {
    st.update(&session.prj, session.history.rev);
    let mut source = None;
    let mut open_file = false;
    let mut steps = Vec::new();
    let mut jump = None;
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Compare with")).strong());
                let current_name = st.source.as_ref().map(|s| s.0.clone());
                let shown = current_name.clone().unwrap_or_else(|| tr("(choose)").to_string());
                let combo_w = (ui.available_width() - 180.0).clamp(140.0, 260.0);
                egui::ComboBox::from_id_salt("compare_source").selected_text(shown).width(combo_w).show_ui(ui, |ui| {
                    for (i, b) in session.prj.baselines.iter().enumerate() {
                        let label = tr_fmt!("Baseline {}", b.name);
                        if ui.selectable_label(current_name.as_deref() == Some(label.as_str()), tr_fmt!("Baseline {} {}", b.name, b.date)).clicked() {
                            source = Some((label, Some(i), None));
                        }
                    }
                    for (i, r) in session.prj.revisions.iter().enumerate() {
                        let label = tr_fmt!("Pages of revision {}", r.name);
                        if ui.selectable_label(current_name.as_deref() == Some(label.as_str()), &label).clicked() {
                            source = Some((label, None, Some(i)));
                        }
                    }
                });
                if icons::text_button(ui, Icon::FolderOpen, tr("Project file…")).clicked() {
                    open_file = true;
                }
            });
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("Baselines ({})", session.prj.baselines.len())).strong()).id_salt("baselines").show(ui, |ui| {
                ui.weak(tr("A baseline stores the whole project (pages, devices, parts, settings). Releasing a revision stores one."));
                egui::ScrollArea::horizontal().id_salt("baseline_list_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("baseline_list").striped(true).num_columns(5).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in [tr("Name"), tr("Date"), tr("Author"), tr("Description"), ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for (i, b) in session.prj.baselines.iter().enumerate() {
                            ui.label(&b.name);
                            ui.label(&b.date);
                            ui.label(&b.author);
                            ui.label(&b.description);
                            if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                                steps.push(Step::DeleteBaseline(i, b.name.clone(), b.date.clone()));
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut st.baseline_name).hint_text(tr("Name")).desired_width(120.0));
                    ui.add(egui::TextEdit::singleline(&mut st.baseline_description).hint_text(tr("Description")).desired_width(200.0));
                    if ui.add_enabled(!st.baseline_name.trim().is_empty(), egui::Button::new(tr("Create baseline"))).clicked() {
                        let (name, description) = (st.baseline_name.trim().to_string(), st.baseline_description.trim().to_string());
                        steps.push(Step::AddBaseline { name, date: openecraft_ui::io::today(), author: user.to_string(), description });
                    }
                });
            });
        });
        ui.add_space(6.0);
        let Some((name, _)) = &st.source else {
            ui.weak(tr("Choose a baseline, a revision or a project file to compare the project with."));
            return;
        };
        let name = name.clone();
        if let Some(p) = st.progress() {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::ProgressBar::new(p.fraction).desired_width(160.0).text(p.label));
                if ui.button(tr("Cancel")).clicked() {
                    st.stop();
                }
            });
        } else if let Some(e) = st.stopped().map(str::to_string) {
            ui.horizontal_wrapped(|ui| {
                if e.is_empty() {
                    ui.label(tr("The comparison was stopped."));
                } else {
                    ui.colored_label(crate::style::error(), tr_fmt!("The comparison failed: {}", e));
                }
                if ui.button(tr("Compare again")).clicked() {
                    st.compare_again();
                }
            });
        }
        let current = st.diff_rev == session.history.rev && st.progress().is_none();
        let rows = rows(&st.changes, &st.diffs, st.source.as_ref().map(|s| &*s.1));
        if rows.is_empty() {
            if current {
                ui.label(tr_fmt!("No differences to {}.", name));
            }
            return;
        }
        let row_items: Vec<Vec<Item>> = rows.iter().map(|r| r.items(&st.diffs, st.source.as_ref().map(|s| &*s.1))).collect();
        let mut tick: Option<(Vec<Item>, bool)> = None;
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                openecraft_ui::ui_kit::card_header(ui, &tr_fmt!("{} differences to {}", rows.len(), name));
                ui.add_enabled_ui(current, |ui| {
                    if ui.small_button(tr("All")).clicked() {
                        st.checked = st.diffs.iter().map(|d| d.item.clone()).collect();
                    }
                    if ui.small_button(tr("None")).clicked() {
                        st.checked.clear();
                    }
                    let n = st.checked.len();
                    let take = ui
                        .add_enabled(n > 0, egui::Button::new(tr_fmt!("Take over selected ({})", n)))
                        .on_hover_text(tr("Make the selected elements of this project equal to the compared ones"))
                        .clicked();
                    if take {
                        let items = st.diffs.iter().map(|d| d.item.clone()).filter(|i| st.checked.contains(i)).collect();
                        steps.push(Step::TakeOver(st.diff_rev, items));
                    }
                });
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, (row, items)) in rows.iter().zip(&row_items).enumerate() {
                    let (kind, object, name, page, title) = match row {
                        Row::Object(records) => {
                            let c = records[0];
                            (record_kind(c.kind), tr(c.object), c.name.as_str(), c.page.or(c.id.filter(|_| c.object == "Page")), record_title(c.kind))
                        }
                        Row::Difference(d) => (d.kind, d.item.kind_title(), d.name.as_str(), None, d.kind.title()),
                    };
                    ui.horizontal(|ui| {
                        let mut on = !items.is_empty() && items.iter().all(|i| st.checked.contains(i));
                        let enabled = current && !items.is_empty();
                        if ui.add_enabled(enabled, egui::Checkbox::without_text(&mut on)).on_hover_text(take_text(kind)).changed() {
                            tick = Some((items.clone(), on));
                        }
                        ui.label(RichText::new(title).color(kind_color(kind)));
                        ui.label(RichText::new(object).weak());
                        match page.and_then(|id| session.prj.pages.iter().position(|p| p.id == id)) {
                            Some(pi) => {
                                if ui.link(name).clicked() {
                                    jump = Some(pi);
                                }
                            }
                            None => {
                                ui.label(name);
                            }
                        }
                    });
                    let lines: Vec<String> = match row {
                        Row::Object(records) => records.iter().filter(|c| !c.property.is_empty()).map(|c| format!("{}: {} -> {}", openecraft_i18n::translation(&c.property, openecraft_i18n::lang()).unwrap_or(&c.property), c.old, c.new)).collect(),
                        Row::Difference(d) => d.details.clone(),
                    };
                    if !lines.is_empty() {
                        egui::CollapsingHeader::new(tr_fmt!("{} details", lines.len())).id_salt(("diff", i)).show(ui, |ui| {
                            for t in &lines {
                                ui.label(t);
                            }
                        });
                    }
                }
            });
        });
        if let Some((items, on)) = tick {
            for i in items {
                if on {
                    st.checked.insert(i);
                } else {
                    st.checked.remove(&i);
                }
            }
        }
    });
    if let Some((name, baseline, rev)) = source {
        let prj = match (baseline, rev) {
            (Some(i), _) => session.prj.baselines[i].project.0.as_ref().clone(),
            (_, Some(i)) => compare::with_revision_pages(&session.prj, &session.prj.revisions[i].pages),
            _ => return CompareOut::default(),
        };
        st.set_source(name, prj);
    }
    let mut out = CompareOut { open_file, jump, ..Default::default() };
    for step in steps {
        match compare_step(session, st, step) {
            Ok(notice) => out.notice = notice.or(out.notice),
            Err(error) => out.errors.push(error),
        }
    }
    out
}

/// Runs the click `step` as one undo step named like the click did before (`add_baseline`, `delete_baseline`,
/// `take_over_differences`); gives the message of a baseline created or of a take-over. A step whose row changed
/// meanwhile is refused with the reason and changes nothing; the pane keeps its fields and ticks then.
pub fn compare_step(session: &mut Session, st: &mut CompareUi, step: Step) -> Result<Option<String>, String> {
    match step {
        Step::AddBaseline { name, date, author, description } => {
            if name.trim().is_empty() {
                return Err(tr("A baseline needs a name").to_string());
            }
            edit_copy(session, "add_baseline", |prj| {
                compare::add_baseline(prj, &name, &date, &author, &description);
                Ok(())
            })?;
            st.baseline_name.clear();
            st.baseline_description.clear();
            Ok(Some(tr_fmt!("Baseline {} created", name)))
        }
        Step::DeleteBaseline(i, name, date) => edit_copy(session, "delete_baseline", |prj| {
            if !prj.baselines.get(i).is_some_and(|b| b.name == name && b.date == date) {
                return Err(tr("The baselines changed meanwhile").to_string());
            }
            prj.baselines.remove(i);
            Ok(())
        })
        .map(|()| None),
        Step::TakeOver(rev, items) => {
            let Some((_, other)) = &st.source else { return Err(tr("The differences changed meanwhile").to_string()) };
            if rev != st.diff_rev || st.diff_rev != session.history.rev || !items.iter().all(|i| st.diffs.iter().any(|d| d.item == *i)) {
                return Err(tr("The differences changed meanwhile").to_string());
            }
            let mut msg = String::new();
            edit_copy(session, "take_over_differences", |prj| {
                msg = compare::take_all(prj, other, &items);
                Ok(())
            })?;
            st.checked.clear();
            session.page = session.page.min(session.prj.pages.len().saturating_sub(1));
            Ok(Some(msg))
        }
    }
}
