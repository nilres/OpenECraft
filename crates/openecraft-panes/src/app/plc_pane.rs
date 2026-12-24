//! The PLC pane (roadmap 2.41 PR 6, `docs/roadmap/plans/2-41-views.md`): the PLC cards with their
//! channels in address order from the shipped view `plc`, which [`Session::view`] builds once per
//! analysis. The view is asked again only when the analysis changed ([`PlcPane::update`]), so an
//! idle frame evaluates no row.

use super::navigator::free_entry;
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_view::{PlcPoint, ViewParams};

/// The shipped view the pane shows.
pub const VIEW: &str = "plc";

/// The PLC pane: the channels of the view by card.
#[derive(Default)]
pub struct PlcPane {
    /// Drawn since the last [`PlcPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The state the view was last asked for ([`stamp`]), also when it could not be had: the error
    /// holds until something changes.
    asked: Option<(u64, u64)>,
    kept: Vec<(String, Vec<PlcPoint>)>,
    error: Option<String>,
}

/// What a click in the pane of the PLC cards or the strips asks for.
#[derive(Default)]
pub struct PlacesOut {
    /// A placed one: the page and its symbol.
    pub jump: Option<(usize, u64)>,
    /// A free one, placed with the next click into the page.
    pub place: Option<PlacePayload>,
}

/// The analysis of the moment; while there is only the empty one (ID 0: the project is opened, or
/// built again after pages or devices changed) also the generation of the project.
fn stamp(session: &Session) -> (u64, u64) {
    let id = session.analysis.id;
    (id, if id == 0 { session.prj.generation() } else { 0 })
}

impl PlcPane {
    /// Whether the channels are those of the analysis of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked == Some(stamp(session))
    }

    /// The cards shown with their channels, in their order.
    pub fn cards(&self) -> &[(String, Vec<PlcPoint>)] {
        &self.kept
    }

    /// Brings the channels up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins) {
        if !std::mem::take(&mut self.shown) || self.is_current(session) {
            return;
        }
        self.asked = Some(stamp(session));
        (self.kept, self.error) = match session.view(plugins, VIEW, &ViewParams::default()) {
            Ok((_, rows)) => (by_tag(rows.rows.iter().filter_map(|r| r.plc_point().cloned()), PlcPoint::card), None),
            Err(e) => (Vec::new(), Some(e)),
        };
    }

    /// The cards, each open with its channels: a click on a placed one leads to it, a free one is
    /// dragged into the page or placed by a click.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session) -> PlacesOut {
        let mut out = PlacesOut::default();
        self.shown = true;
        if !self.is_current(session) {
            // The channels follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        egui::ScrollArea::vertical().id_salt("plc_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.is_empty() {
                ui.weak(tr("No PLC cards in the project."));
            }
            for (card, points) in &self.kept {
                openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(card_title(card, points)).monospace()), ("plc_card", card), |ui| {
                    for point in points {
                        match point {
                            PlcPoint::Placed(p) => {
                                if ui.selectable_label(false, point.title()).on_hover_text(&p.location).clicked() {
                                    out.jump = point.place();
                                }
                            }
                            PlcPoint::Free(u) => {
                                let payload = PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone() };
                                if free_entry(ui, ("plc_free", &u.tag, &u.label), payload.clone(), point.title()) {
                                    out.place = Some(payload);
                                }
                            }
                        }
                    }
                });
            }
        });
        out
    }
}

/// The title of a card: how many of its channels are placed and free.
fn card_title(card: &str, points: &[PlcPoint]) -> String {
    let placed = points.iter().filter(|p| p.place().is_some()).count();
    match points.len() - placed {
        0 => format!("{card}  ({placed})"),
        free => tr_fmt!("{}  ({} placed, {} free)", card, placed, free),
    }
}

/// The rows of a view that lists them device by device, by the tag of each.
pub(super) fn by_tag<T>(rows: impl Iterator<Item = T>, tag: impl Fn(&T) -> &str) -> Vec<(String, Vec<T>)> {
    let mut out: Vec<(String, Vec<T>)> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some((t, list)) if t == tag(&row) => list.push(row),
            _ => out.push((tag(&row).to_string(), vec![row])),
        }
    }
    out
}

#[cfg(test)]
mod tests;
