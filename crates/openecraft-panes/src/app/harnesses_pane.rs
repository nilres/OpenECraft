//! The Harness navigator (roadmap 2.42 PR 11, `docs/roadmap/plans/2-42-harness-design.md`): the
//! harnesses with their connectors, wires, protections, fixings and parts from the view chosen
//! ([`PaneViews`]), which [`Session::view`] builds once per analysis. The view is asked again only when
//! the analysis, the language or the filter changed ([`HarnessesPane::update`]), so an idle frame evaluates no row.

use super::pane_views::{self, PaneViews};
use super::plc_pane::by_tag;
use super::*;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_view::ViewParams;
pub use openecraft_view::{harness_items, HarnessItem, HarnessKind};
use std::collections::BTreeSet;

/// The harnesses with their rows, below the heading of their group.
type Groups = Vec<(String, Vec<(String, Vec<HarnessItem>)>)>;

/// The Harness navigator: the filter and the rows of the view.
#[derive(Default)]
pub struct HarnessesPane {
    pub filter: String,
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`HarnessesPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The analysis, the generation of the project while there is only the empty analysis, the language
    /// and the filter the view was last asked for, also when it could not be had.
    asked: Option<((u64, u64, openecraft_i18n::Lang), String)>,
    kept: Groups,
    error: Option<String>,
    /// The page and its selection of the last frame: the row of what is newly selected comes into sight.
    seen: (usize, BTreeSet<u64>),
}

/// What the Harness navigator asks the window for.
#[derive(Default)]
pub struct HarnessesOut {
    /// The places of the row chosen, to select on the page and in the panel layout.
    pub select: Option<Vec<(usize, u64)>>,
    /// The harness to open in the Harnesses window.
    pub edit: Option<String>,
}

/// The heading of the rows of a kind.
fn title(kind: HarnessKind) -> &'static str {
    match kind {
        HarnessKind::Harness => tr("Harnesses"),
        HarnessKind::Connector => tr("Connectors"),
        HarnessKind::Wire => tr("Wires"),
        HarnessKind::Protection => tr("Protections"),
        HarnessKind::Fixing => tr("Fixings"),
        HarnessKind::Part => tr("Parts"),
    }
}

fn stamp(session: &Session) -> (u64, u64, openecraft_i18n::Lang) {
    let id = session.analysis.id;
    (id, if id == 0 { session.prj.generation() } else { 0 }, openecraft_i18n::lang())
}

impl HarnessesPane {
    /// Whether the rows are those of the analysis, the language and the filter of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked.as_ref().is_some_and(|(at, filter)| *at == stamp(session) && *filter == self.filter)
    }

    /// The rows shown, in their order.
    pub fn items(&self) -> impl Iterator<Item = &HarnessItem> {
        self.kept.iter().flat_map(|g| &g.1).flat_map(|h| &h.1)
    }

    /// Brings the rows up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::HarnessItem);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some((stamp(session), self.filter.clone()));
        let params = ViewParams { inputs: pane_views::inputs(&self.def, &self.filter), ..Default::default() };
        (self.kept, self.error) = match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                let groups = pane_views::groups(&self.def, &tree, &["harness.tag", "harness.kind"]);
                let of = |at: Vec<usize>| by_tag(at.into_iter().filter_map(|i| rows.rows[i].harness_item().cloned()), |h| &h.harness);
                (groups.into_iter().map(|(heading, at)| (heading, of(at))).collect(), rows.error.clone())
            }
            Err(e) => (Groups::new(), Some(e)),
        };
    }

    /// The harnesses, each with its rows by kind. A click on a row chooses it; the rows of what is
    /// selected on the page (`selection`) are marked and come into sight when the selection changes.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, selection: &BTreeSet<u64>) -> HarnessesOut {
        let mut out = HarnessesOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.add_enabled(pane_views::takes_filter(&self.def), egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter…")).desired_width(w));
        });
        self.shown = true;
        if !self.is_current(session) {
            // The rows follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        let page = session.page;
        let changed = self.seen.0 != page || self.seen.1 != *selection;
        if changed {
            self.seen = (page, selection.clone());
        }
        // A protection covers wires, so only a wire or a connector is what was selected.
        let chosen = |h: &HarnessItem| matches!(h.kind, HarnessKind::Wire | HarnessKind::Connector) && h.places.iter().any(|(p, id)| *p == page && selection.contains(id));
        let mut reveal = changed;
        egui::ScrollArea::vertical().id_salt("harness_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for (n, (heading, harnesses)) in self.kept.iter().enumerate() {
                pane_views::headed(ui, n, heading, |ui| {
                    for (tag, items) in harnesses {
                        let open = (changed && items.iter().any(chosen)).then_some(true);
                        let wires = items.iter().filter(|h| h.kind == HarnessKind::Wire).count();
                        let header = egui::CollapsingHeader::new(RichText::new(format!("{tag}  ({wires})")).monospace()).open(open);
                        let header = openecraft_ui::tree::node(ui, header, ("harness_nav", n, tag), |ui| rows(ui, tag, items, &chosen, changed, &mut reveal, &mut out));
                        header.header_response.context_menu(|ui| {
                            if ui.button(tr("Edit harness")).clicked() {
                                out.edit = Some(tag.clone());
                                ui.close();
                            }
                        });
                    }
                });
            }
        });
        out
    }
}

/// The rows of the harness `tag`: the harness itself, then a heading for each kind it has. The first
/// row chosen scrolls into sight while `reveal`.
fn rows(ui: &mut egui::Ui, tag: &str, items: &[HarnessItem], chosen: &dyn Fn(&HarnessItem) -> bool, changed: bool, reveal: &mut bool, out: &mut HarnessesOut) {
    let mut row = |ui: &mut egui::Ui, n: usize, h: &HarnessItem, text: String| {
        let menu = row_menu::begin(ui, ("harness row", tag, h.kind.key(), n));
        let marked = chosen(h);
        let r = ui.selectable_label(marked, text);
        if marked && std::mem::take(reveal) {
            r.scroll_to_me(None);
        }
        if h.places.is_empty() {
            r.on_hover_text(tr("Not in the schematic"));
        } else if r.offered(tr("Show")).clicked() {
            out.select = Some(h.places.clone());
        }
        menu.end(ui);
    };
    for h in items.iter().filter(|h| h.kind == HarnessKind::Harness) {
        row(ui, 0, h, if h.text.is_empty() { tr("All wires").to_string() } else { h.text.clone() });
    }
    for kind in [HarnessKind::Connector, HarnessKind::Wire, HarnessKind::Protection, HarnessKind::Fixing, HarnessKind::Part] {
        let of: Vec<&HarnessItem> = items.iter().filter(|h| h.kind == kind).collect();
        if of.is_empty() {
            continue;
        }
        let open = (changed && of.iter().any(|h| chosen(h))).then_some(true);
        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(tr_fmt!("{} ({})", title(kind), of.len())).open(open), ("harness_kind", tag, kind.key()), |ui| {
            for (n, h) in of.into_iter().enumerate() {
                row(ui, n, h, h.title());
            }
        });
    }
}

#[cfg(test)]
mod tests;
