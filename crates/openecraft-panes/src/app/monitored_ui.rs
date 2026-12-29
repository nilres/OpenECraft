//! The pane *Monitored parts* (roadmap F04.13): the parts the project is meant to use, with how many are allowed, used
//! and left, and the parts used that are not on the list.

use crate::session::Session;
use openecraft_analysis::monitored::{amount, compare, Monitor};
use openecraft_api::Plugins;
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use serde_json::{json, Value};

/// A field of an entry that is typed into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Part,
    Section,
    Description,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Field::Part => "part",
            Field::Section => "section",
            Field::Description => "description",
        }
    }
}

#[derive(Default)]
pub struct MonitoredUi {
    /// The counts and the analysis they were made of.
    made: Option<(u64, Monitor)>,
    /// The part number typed for a new entry.
    pub new_part: String,
    /// The text being typed: place in the list, field and text.
    typed: Option<(usize, Field, String)>,
    /// The number being typed or dragged.
    allowed: Option<(usize, u32)>,
}

/// A change asked for: the command and its arguments.
type Asked = Option<(&'static str, Value)>;

/// The pane; what went wrong.
pub fn monitored_pane(session: &mut Session, plugins: &Plugins, st: &mut MonitoredUi, ui: &mut egui::Ui) -> Option<String> {
    let mut asked: Asked = None;
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut st.new_part).hint_text(tr("Part number")).desired_width(200.0));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !st.new_part.trim().is_empty();
            if ui.add_enabled(ready, egui::Button::new(tr("Monitor this part"))).clicked() || (enter && ready) {
                asked = Some(("set_monitored_part", json!({ "part": st.new_part.trim() })));
            }
        });
    });
    // While the project is ahead of its analysis the counts stay as they were.
    if st.made.as_ref().is_none_or(|m| m.0 != session.analysis.id) && !session.analysis.behind {
        let an = &session.analysis;
        st.made = Some((an.id, compare(&session.prj, &an.index, &an.wiring, &an.connections)));
    }
    let found = st.made.as_ref().map(|m| m.1.clone()).unwrap_or_default();
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        if session.prj.monitored_parts.is_empty() {
            ui.weak(tr("Enter the parts the project is meant to use. The list then shows how many of each are used and how many are left."));
        } else if let Some(edit) = entries(ui, session, st, &found) {
            asked = Some(edit);
        }
        if !session.prj.monitored_parts.is_empty() && !found.unlisted.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr("Used, but not on the list")).id_salt("unlisted").default_open(true).show(ui, |ui| {
                egui::Grid::new("unlisted_parts").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    for (part, used) in &found.unlisted {
                        let menu = row_menu::begin(ui, ("unlisted", part));
                        ui.monospace(part);
                        ui.label(amount(*used));
                        if ui.small_button(tr("Monitor")).on_hover_text(tr("Puts the part on the list with the number used")).offered(tr("Monitor")).clicked() {
                            asked = Some(("set_monitored_part", json!({ "part": part, "allowed": used.ceil().max(0.0) as u32 })));
                        }
                        ui.end_row();
                        menu.end(ui);
                    }
                });
            });
        }
    });
    let (name, args) = asked?;
    match super::plugins_ui::run_named(session, plugins, name, args) {
        Ok(_) => {
            // The part typed is on the list now; another button leaves it.
            if session.prj.monitored_parts.last().is_some_and(|e| e.part == st.new_part.trim()) {
                st.new_part.clear();
            }
            None
        }
        Err(e) => Some(e),
    }
}

fn entries(ui: &mut egui::Ui, session: &Session, st: &mut MonitoredUi, found: &Monitor) -> Asked {
    let mut asked = None;
    egui::Grid::new("monitored_parts").num_columns(7).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        for title in [tr("Part number"), tr("Allowed"), tr("Used"), tr("Remaining"), tr("Part of the plant"), tr("Description"), ""] {
            ui.strong(title);
        }
        ui.end_row();
        for (i, e) in session.prj.monitored_parts.iter().enumerate() {
            let menu = row_menu::begin(ui, ("monitored", row_menu::content(e)));
            let sum = found.of(&e.part);
            text_field(ui, &mut st.typed, i, Field::Part, &e.part, 170.0, &mut asked);
            let mut allowed = st.allowed.filter(|a| a.0 == i).map_or(e.allowed, |a| a.1);
            let r = ui.add(egui::DragValue::new(&mut allowed).range(0..=1_000_000).clamp_existing_to_range(false));
            if r.changed() {
                st.allowed = Some((i, allowed));
            }
            if !r.dragged() && !r.has_focus() {
                if let Some((_, n)) = st.allowed.take_if(|a| a.0 == i).filter(|a| a.1 != e.allowed) {
                    asked = Some(("set_monitored_part", json!({ "index": i + 1, "allowed": n })));
                }
            }
            match sum {
                Some(b) => {
                    let all = tr("All entries of the part together");
                    ui.label(amount(b.used)).on_hover_text(all);
                    let left = egui::RichText::new(amount(b.spare()));
                    ui.label(if b.spare() < -1e-3 { left.color(crate::style::warning()).strong() } else { left }).on_hover_text(all);
                }
                None => {
                    ui.weak("…");
                    ui.weak("…");
                }
            }
            text_field(ui, &mut st.typed, i, Field::Section, &e.section, 130.0, &mut asked);
            text_field(ui, &mut st.typed, i, Field::Description, &e.description, 180.0, &mut asked);
            if icons::button(ui, Icon::Delete, tr("Take the part off the list")).clicked() {
                asked = Some(("remove_monitored_part", json!({ "index": i + 1 })));
            }
            ui.end_row();
            menu.end(ui);
        }
    });
    // The places after a removed entry have moved up.
    if asked.as_ref().is_some_and(|(name, _): &(&str, Value)| *name == "remove_monitored_part") {
        st.typed = None;
        st.allowed = None;
    }
    asked
}

fn text_field(ui: &mut egui::Ui, typed: &mut Option<(usize, Field, String)>, i: usize, field: Field, now: &str, width: f32, asked: &mut Asked) {
    let mut text = typed.as_ref().filter(|t| (t.0, t.1) == (i, field)).map_or_else(|| now.to_string(), |t| t.2.clone());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(ui.scope_id().with((i, field.key()))).desired_width(width).min_size(egui::vec2(width, 0.0)));
    if r.changed() {
        *typed = Some((i, field, text));
    }
    if r.lost_focus() {
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some((_, _, text)) = typed.take_if(|t| (t.0, t.1) == (i, field)).filter(|t| !esc && t.2.trim() != now) {
            *asked = Some(("set_monitored_part", json!({ "index": i + 1, (field.key()): text.trim() })));
        }
    }
}

#[cfg(test)]
mod tests;
