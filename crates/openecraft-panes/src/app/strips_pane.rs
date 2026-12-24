//! The Strips / plugs pane (roadmap 2.41 PR 6, `docs/roadmap/plans/2-41-views.md`): the terminal
//! strips and the plugs from the shipped views `terminal_strips` and `plugs` of [`Session::view`].
//! The views are asked again only when the project or its analysis changed
//! ([`StripsPane::update`]), so an idle frame evaluates no row.

use super::navigator::free_entry;
use super::plc_pane::{by_tag, PlacesOut};
use super::*;
use crate::editor::PlacePayload;
use openecraft_api::Plugins;
use openecraft_core::strips;
use openecraft_view::{PlugContact, StripTerminal, ViewParams};

/// The shipped view of the terminal strips.
pub const STRIPS: &str = "terminal_strips";
/// The shipped view of the plugs.
pub const PLUGS: &str = "plugs";

/// The strips and the plugs by tag, each with what it lists.
#[derive(Default)]
struct Kept {
    strips: Vec<(String, Vec<StripTerminal>)>,
    plugs: Vec<(String, Vec<PlugContact>)>,
}

/// The Strips / plugs pane: the terminals and pins of the views.
#[derive(Default)]
pub struct StripsPane {
    /// Drawn since the last [`StripsPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The generation of the project and the analysis the views were last asked for, also when
    /// they could not be had: the error holds until something changes.
    asked: Option<(u64, u64)>,
    kept: Kept,
    error: Option<String>,
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct StripsOut {
    pub places: PlacesOut,
    /// The dialog of a new terminal strip.
    pub new_strip: bool,
    /// The strip that gets a spare terminal.
    pub spare: Option<String>,
}

impl StripsPane {
    /// Whether the strips and plugs are those of the project and the analysis of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked == Some((session.prj.generation(), session.analysis.id))
    }

    /// Brings the strips and plugs up to date, if the pane was drawn since the last call.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins) {
        if !std::mem::take(&mut self.shown) || self.is_current(session) {
            return;
        }
        self.asked = Some((session.prj.generation(), session.analysis.id));
        (self.kept, self.error) = match kept(session, plugins) {
            Ok(kept) => (kept, None),
            Err(e) => (Kept::default(), Some(e)),
        };
    }

    /// The strips (terminals in rail order, spares) and the plugs (pins, unused pins of the plug
    /// parts): a click on a placed one leads to it, the others are dragged into the page or placed
    /// by a click. `can_add`: strips and spare terminals can be added.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can_add: bool) -> StripsOut {
        let mut out = StripsOut::default();
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Terminal strips")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    out.new_strip = ui.add_enabled_ui(can_add, |ui| icons::button(ui, Icon::Plus, tr("New terminal strip…"))).inner.clicked();
                });
            });
        });
        self.shown = true;
        if !self.is_current(session) {
            // The strips and plugs follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        let places = &mut out.places;
        egui::ScrollArea::vertical().id_salt("strips_nav").auto_shrink([false, false]).show(ui, |ui| {
            if let Some(e) = &self.error {
                ui.label(e.as_str());
            } else if self.kept.strips.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for (tag, terminals) in &self.kept.strips {
                let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{tag}  ({})", terminals.len())).monospace()), ("strip_nav", tag), |ui| {
                    for t in terminals {
                        if t.spare {
                            let payload = PlacePayload { symbol: "term", tag: tag.clone(), label: t.label.clone(), pins: Vec::new() };
                            if free_entry(ui, ("strip_free", tag, &t.label), payload.clone(), t.title()) {
                                places.place = Some(payload);
                            }
                        } else if t.place.is_none() {
                            ui.weak(t.title());
                        } else if ui.selectable_label(false, t.title()).clicked() {
                            places.jump = t.place;
                        }
                    }
                });
                header.header_response.context_menu(|ui| {
                    if ui.add_enabled(can_add, egui::Button::new(tr("Add a spare terminal"))).clicked() {
                        out.spare = Some(tag.clone());
                        ui.close();
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Plugs")).strong());
            if self.kept.plugs.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for (plug, pins) in &self.kept.plugs {
                openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{plug}  ({})", pins.len())).monospace()), ("plug_nav", plug), |ui| {
                    for p in pins {
                        if p.place.is_none() {
                            let payload = PlacePayload { symbol: "plug_pair", tag: plug.clone(), label: p.label.clone(), pins: Vec::new() };
                            if free_entry(ui, ("plug_free", plug, &p.label), payload.clone(), p.title()) {
                                places.place = Some(payload);
                            }
                        } else if ui.selectable_label(false, p.title()).clicked() {
                            places.jump = p.place;
                        }
                    }
                });
            }
        });
        out
    }
}

/// The strips and plugs of the views. A strip without a terminal has no row in the view, but
/// takes spare terminals: it is listed empty.
fn kept(session: &mut Session, plugins: &Plugins) -> Result<Kept, String> {
    let (_, rows) = session.view(plugins, STRIPS, &ViewParams::default())?;
    let mut strips: Vec<_> = by_tag(rows.rows.iter().filter_map(|r| r.strip_terminal().cloned()), |t| &t.strip);
    let (_, rows) = session.view(plugins, PLUGS, &ViewParams::default())?;
    let plugs = by_tag(rows.rows.iter().filter_map(|r| r.plug_contact().cloned()), |p| &p.plug);
    for (i, tag) in strips::strip_tags(&session.prj).into_iter().enumerate() {
        if strips.get(i).is_none_or(|s| s.0 != tag) {
            strips.insert(i, (tag, Vec::new()));
        }
    }
    Ok(Kept { strips, plugs })
}

#[cfg(test)]
mod tests;
