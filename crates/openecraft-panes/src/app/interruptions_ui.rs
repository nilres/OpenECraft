//! The Interruption points pane (roadmap F06.11): the names of the interruption points of the project with the points
//! of each in their order, those without a counterpart, a name to place once more and the order to change.

use super::drawing_ui::steps::Step;
use crate::session::Session;
use openecraft_core::index::Loc;
use openecraft_core::references;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use std::collections::BTreeSet;
use std::sync::Arc;

/// A name with its interruption points in their order ([`names_of`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub name: String,
    pub points: Vec<Point>,
    /// The order decides what the points refer to: pairs, a chain or a star, not each to all others.
    pub ordered: bool,
    /// Some of them have a place given by hand.
    pub by_hand: bool,
}

/// An interruption point of a [`Name`].
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub at: Loc,
    /// Its place on the pages, and those of the points it refers to; none: it has no counterpart.
    pub reference: String,
    pub targets: Vec<String>,
    /// The source of the star of its name.
    pub source: bool,
}

/// The names of the interruption points of the project shown, in natural order.
pub fn names_of(session: &Session) -> Vec<Name> {
    let (prj, idx) = (&session.prj, &session.analysis.index);
    let mut out: Vec<Name> = idx.interruptions.keys().filter_map(|key| {
        let all = idx.interruption_points(prj, key);
        let symbol = |l: &Loc| prj.pages.get(l.page).and_then(|p| p.symbols.iter().find(|s| s.id == l.sym_id));
        let name = all.first().and_then(symbol)?.label.clone();
        let sources = references::star_sources(prj, &all);
        let points = all.iter().map(|l| Point {
            at: *l,
            reference: l.reference(prj),
            targets: idx.interruption_targets(prj, key, l.sym_id).iter().map(|t| t.reference(prj)).chain(symbol(l).map(|s| references::external::shown(prj, s)).into_iter().flatten().map(|r| r.text)).collect(),
            source: sources.iter().any(|s| s.sym_id == l.sym_id),
        });
        Some(Name {
            name,
            points: points.collect(),
            ordered: prj.xref.interruptions != openecraft_core::model::InterruptionMode::All || !sources.is_empty(),
            by_hand: idx.by_hand.contains_key(key),
        })
    }).collect();
    out.sort_by(|a, b| openecraft_core::model::natural_cmp(&a.name, &b.name));
    out
}

/// The names read from a project: the change of its history and the analysis they are of.
struct Kept {
    of: (u64, u64),
    names: Arc<Vec<Name>>,
}

/// The filter of the pane and what it keeps for the project shown.
#[derive(Default)]
pub struct InterruptionsPane {
    filter: String,
    /// Only the names with a point that has no counterpart.
    only_alone: bool,
    open: BTreeSet<String>,
    kept: Option<Kept>,
}

/// What a click in the pane asks of the window.
#[derive(Default)]
pub struct Asked {
    /// Show the point (page index, id).
    pub jump: Option<(usize, u64)>,
    /// Place an interruption point of this name with the next click on the page.
    pub place: Option<String>,
    /// A change of the order.
    pub steps: Vec<Step>,
}

/// A line of the pane: a name, or a point of it.
#[derive(Clone, Copy)]
enum Line {
    Name(usize),
    Point(usize, usize),
}

impl InterruptionsPane {
    fn names(&mut self, session: &Session) -> Arc<Vec<Name>> {
        let of = (session.history.rev, session.analysis.id);
        if let Some(kept) = self.kept.as_ref().filter(|k| k.of == of) {
            return kept.names.clone();
        }
        let names = Arc::new(names_of(session));
        self.kept = Some(Kept { of, names: names.clone() });
        names
    }

    /// Draws the pane; `can_sort`: the command that sorts the points is there; `selected`: the items selected on the page.
    pub fn ui(&mut self, session: &Session, can_sort: bool, selected: &BTreeSet<u64>, ui: &mut egui::Ui) -> Asked {
        let mut asked = Asked::default();
        let names = self.names(session);
        let alone = |n: &Name| n.points.iter().any(|p| p.targets.is_empty());
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter by name")).desired_width(140.0));
                ui.checkbox(&mut self.only_alone, tr_fmt!("Only without a counterpart ({})", names.iter().filter(|n| alone(n)).count()));
            });
        });
        if names.is_empty() {
            ui.weak(tr("No interruption point is placed yet"));
            return asked;
        }
        // The interruption points among them, in the order of the names.
        let chosen: Vec<u64> = names.iter().flat_map(|n| &n.points).map(|p| p.at.sym_id).filter(|id| selected.contains(id)).collect();
        let filter = self.filter.trim().to_lowercase();
        let mut lines = Vec::new();
        for (i, n) in names.iter().enumerate().filter(|(_, n)| n.name.to_lowercase().contains(&filter) && (!self.only_alone || alone(n))) {
            lines.push(Line::Name(i));
            if self.open.contains(&n.name) {
                lines.extend((0..n.points.len()).map(|j| Line::Point(i, j)));
            }
        }
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::both().id_salt("interruptions").auto_shrink([false, false]).show_rows(ui, height, lines.len(), |ui, rows| {
            for line in &lines[rows] {
                let menu = match *line {
                    Line::Name(i) => row_menu::begin(ui, ("interruption name", &names[i].name)),
                    Line::Point(i, j) => row_menu::begin(ui, ("interruption", names[i].points[j].at.sym_id)),
                };
                ui.horizontal(|ui| match *line {
                    Line::Name(i) => self.name_line(ui, &names[i], can_sort, &chosen, &mut asked),
                    Line::Point(i, j) => point_line(ui, &names[i], j, can_sort, &chosen, &mut asked),
                });
                menu.end(ui);
            }
        });
        asked
    }

    fn name_line(&mut self, ui: &mut egui::Ui, n: &Name, can_sort: bool, chosen: &[u64], asked: &mut Asked) {
        let open = self.open.contains(&n.name);
        let title = if n.name.is_empty() { tr("(no name)").to_string() } else { n.name.clone() };
        if ui.selectable_label(open, egui::RichText::new(tr_fmt!("{} ({})", title, n.points.len())).strong()).clicked() && !self.open.remove(&n.name) {
            self.open.insert(n.name.clone());
        }
        if n.points.iter().any(|p| p.targets.is_empty()) {
            ui.colored_label(crate::style::warning(), tr("no counterpart"));
        }
        if !n.name.is_empty() && icons::button(ui, Icon::Plus, tr("Place an interruption point of this name with the next click on the page")).clicked() {
            asked.place = Some(n.name.clone());
        }
        let others = n.points.iter().filter(|p| chosen.contains(&p.at.sym_id)).count() < chosen.len();
        if others && !n.name.is_empty() && icons::button(ui, Icon::Interruption, tr("Give this name to the interruption points selected on the page")).clicked() {
            asked.steps.push(Step::NamePoints(chosen.to_vec(), Ok(n.name.clone())));
        }
        if n.by_hand && ui.add_enabled(can_sort, egui::Button::new(tr("Schematic order"))).offered(tr("Schematic order")).clicked() {
            asked.steps.push(Step::InterruptionOrder(n.points.iter().take(1).map(|p| p.at.sym_id).collect(), true));
        }
    }
}

fn point_line(ui: &mut egui::Ui, n: &Name, j: usize, can_sort: bool, chosen: &[u64], asked: &mut Asked) {
    let p = &n.points[j];
    ui.add_space(16.0);
    if ui.link(&p.reference).on_hover_text(tr("Show")).offered(tr("Show")).clicked() {
        asked.jump = Some((p.at.page, p.at.sym_id));
    }
    if p.targets.is_empty() {
        ui.colored_label(crate::style::warning(), tr("no counterpart"));
    } else {
        ui.weak(tr_fmt!("refers to {}", p.targets.join(", ")));
    }
    if p.source {
        ui.weak(tr("Source of the star"));
    }
    let others: Vec<u64> = chosen.iter().copied().filter(|id| *id != p.at.sym_id).collect();
    if !others.is_empty() && icons::button(ui, Icon::Copy, tr("The interruption points selected on the page take the name, the function text and the properties of this one")).clicked() {
        asked.steps.push(Step::NamePoints(others, Err(p.at.sym_id)));
    }
    if !n.ordered {
        return;
    }
    for (icon, tip, to) in [(Icon::ChevronUp, tr("Move up"), j.checked_sub(1)), (Icon::ChevronDown, tr("Move down"), (j + 1 < n.points.len()).then_some(j + 1))] {
        if ui.add_enabled_ui(can_sort && to.is_some(), |ui| icons::button(ui, icon, tip)).inner.clicked() {
            let mut ids: Vec<u64> = n.points.iter().map(|p| p.at.sym_id).collect();
            ids.swap(j, to.unwrap_or(j));
            asked.steps.push(Step::InterruptionOrder(ids, false));
        }
    }
}

#[cfg(test)]
mod tests;
