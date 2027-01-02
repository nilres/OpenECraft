//! The Interruption points pane (roadmap F06.11): the names of the interruption points of the project with the points
//! of each in their order, those without a counterpart, a name to place once more and the order to change.

use super::drawing_ui::{order_kept, steps::Step};
use super::remote_ui::PageLimits;
use crate::session::Session;
use openecraft_core::index::Loc;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use std::collections::{BTreeMap, BTreeSet};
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
        let sources = idx.star_sources.get(key).map(Vec::as_slice).unwrap_or_default();
        let points = all.iter().map(|l| Point {
            at: *l,
            reference: l.reference(prj),
            targets: idx.interruption_targets(prj, key, l.sym_id).iter().map(|t| t.reference(prj)).collect(),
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

/// The interruption points selected on the page shown: its row, and the row and id of each.
struct Chosen {
    page: usize,
    rows: Vec<(usize, u64)>,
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

    /// Draws the pane; `can_sort`: the command that sorts the points is there, `limits`: what keeps the pages,
    /// `selected`: the items selected on the page shown.
    pub fn ui(&mut self, session: &Session, can_sort: bool, limits: &PageLimits<'_>, selected: &BTreeSet<u64>, ui: &mut egui::Ui) -> Asked {
        let mut asked = Asked::default();
        let names = self.names(session);
        // The interruption points among them that may change, as the steps take them.
        let on_page = |p: &&Point| p.at.page == session.page && selected.contains(&p.at.sym_id);
        let free = selected.is_empty() || names.iter().flat_map(|n| &n.points).find(on_page).is_some_and(|p| order_kept(&session.prj, limits, &[p.at]).is_none());
        let symbols = session.prj.pages.get(session.page).filter(|_| free).map(|p| p.symbols.as_slice()).unwrap_or_default();
        let points: BTreeSet<u64> = names.iter().flat_map(|n| &n.points).filter(on_page).map(|p| p.at.sym_id).collect();
        let chosen = Chosen { page: session.page, rows: symbols.iter().enumerate().filter(|(_, s)| points.contains(&s.id)).map(|(i, s)| (i, s.id)).collect() };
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
            // Why the order of a name may not change, asked once for its lines.
            let mut kept: BTreeMap<usize, Result<(), String>> = BTreeMap::new();
            for line in &lines[rows] {
                let (Line::Name(i) | Line::Point(i, _)) = *line;
                let sort = kept.entry(i).or_insert_with(|| {
                    if !can_sort {
                        return Err(tr("The plugin of this command is switched off").to_string());
                    }
                    let all: Vec<Loc> = names[i].points.iter().map(|p| p.at).collect();
                    order_kept(&session.prj, limits, &all).map_or(Ok(()), Err)
                });
                let menu = match *line {
                    Line::Name(i) => row_menu::begin(ui, ("interruption name", &names[i].name)),
                    Line::Point(i, j) => row_menu::begin(ui, ("interruption", names[i].points[j].at.sym_id)),
                };
                ui.horizontal(|ui| match *line {
                    Line::Name(i) => self.name_line(ui, &names[i], sort, &chosen, &mut asked),
                    Line::Point(i, j) => point_line(ui, &names[i], j, sort, &chosen, &mut asked),
                });
                menu.end(ui);
            }
        });
        asked
    }

    fn name_line(&mut self, ui: &mut egui::Ui, n: &Name, sort: &Result<(), String>, chosen: &Chosen, asked: &mut Asked) {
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
        let others = chosen.rows.iter().any(|(_, id)| !n.points.iter().any(|p| p.at.sym_id == *id));
        if others && !n.name.is_empty() && icons::button(ui, Icon::Interruption, tr("Give this name to the interruption points selected on the page")).clicked() {
            asked.steps.push(Step::InterruptionName(chosen.page, chosen.rows.clone(), n.name.clone()));
        }
        if n.by_hand && ui.add_enabled(sort.is_ok(), egui::Button::new(tr("Schematic order"))).on_disabled_hover_text(why(sort)).offered(tr("Schematic order")).clicked() {
            asked.steps.push(Step::InterruptionOrder(n.points.iter().take(1).map(|p| p.at.sym_id).collect(), true));
        }
    }
}

/// The reason of an order that may not change.
fn why(sort: &Result<(), String>) -> &str {
    sort.as_ref().err().map_or("", String::as_str)
}

fn point_line(ui: &mut egui::Ui, n: &Name, j: usize, sort: &Result<(), String>, chosen: &Chosen, asked: &mut Asked) {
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
        ui.weak(tr("Star source"));
    }
    let others: Vec<u64> = chosen.rows.iter().map(|(_, id)| *id).filter(|id| *id != p.at.sym_id).collect();
    if !others.is_empty() && icons::button(ui, Icon::Copy, tr("The interruption points selected on the page take the name, the function text and the properties of this one")).clicked() {
        asked.steps.push(Step::InterruptionData(others, p.at.sym_id));
    }
    if !n.ordered {
        return;
    }
    for (icon, tip, to) in [(Icon::ChevronUp, tr("Move up"), j.checked_sub(1)), (Icon::ChevronDown, tr("Move down"), (j + 1 < n.points.len()).then_some(j + 1))] {
        if ui.add_enabled_ui(sort.is_ok() && to.is_some(), |ui| icons::button(ui, icon, tip).on_disabled_hover_text(why(sort))).inner.clicked() {
            let mut ids: Vec<u64> = n.points.iter().map(|p| p.at.sym_id).collect();
            ids.swap(j, to.unwrap_or(j));
            asked.steps.push(Step::InterruptionOrder(ids, false));
        }
    }
}

#[cfg(test)]
mod tests;
