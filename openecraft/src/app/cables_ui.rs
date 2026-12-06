//! Cables window (cable list with type, cores, part and usage) and the wire
//! numbering window.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::model::*;
use openecraft_core::{ops, parts::{self, PartsDb}, structure, wirenum};

use egui::RichText;

/// Example format of the wire numbering (a format, not a text to translate).
const FORMAT_HINT: &str = "{page}.{column}.{n}";

fn cable_tag_input(ui:&mut egui::Ui,cable:&Cable)->Option<String> {
    let key=ui.make_persistent_id(("cable_tag",cable.id,cable.tag.as_str()));
    let mut text=ui.data(|data|data.get_temp::<String>(key)).unwrap_or_else(||cable.tag.clone());
    let response=ui.add_sized([240.,20.],egui::TextEdit::singleline(&mut text).id(key).font(egui::TextStyle::Monospace))
        .on_hover_text(tr("Cable tag, e.g. -W20"));
    if (response.has_focus() || response.lost_focus()) && ui.input(|input|input.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|data|data.remove_temp::<String>(key));response.surrender_focus();return None
    }
    if response.lost_focus() || response.has_focus() && ui.input(|input|input.key_pressed(egui::Key::Enter)) {
        ui.data_mut(|data|data.remove_temp::<String>(key));response.surrender_focus();
        return (text.trim()!=cable.tag).then(||text.trim().to_string())
    }
    if response.has_focus() {ui.data_mut(|data|data.insert_temp(key,text));}
    None
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct CablesOut {
    /// Reason a cable could not be renamed.
    pub errors: Vec<String>,
    /// Show the cable overview report.
    pub overview: bool,
}

/// Draws the pane; `parts_db` offers the cable parts.
pub(super) fn cables_pane(session: &mut Session, parts_db: &PartsDb, ui: &mut egui::Ui) -> CablesOut {
    let mut out = CablesOut::default();
    {
        let mut renamed: Vec<(u64, String)> = Vec::new();
        let mut remove = None;
        let mut picked: Vec<String> = Vec::new();
        let mut recored: Vec<(String, Vec<String>)> = Vec::new();
        let mut article_changes=Vec::new();
        let mut used: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
        for w in session.prj.pages.iter().flat_map(|pg| pg.wires.iter()).filter(|w| !w.cable.is_empty()) {
            used.entry(w.cable.clone()).or_default().insert(w.core.clone());
        }
        let mut bus_links: std::collections::HashMap<String, usize> = Default::default();
        for l in session.prj.plc.connections.iter().filter(|l| !l.cable.is_empty()) {
            *bus_links.entry(l.cable.clone()).or_default() += 1;
        }
        let structure = structure::page_structure(&session.prj.pages[session.page]);
        let mut add = false;
        let mut cables = session.prj.cables.clone();
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Plus, tr("New cable")).on_hover_text(tr("In the structure of the current page")).clicked() {
                    add = true;
                }
                if icons::text_button(ui, Icon::Report, tr("Cable overview")).clicked() {
                    out.overview = true;
                }
                ui.weak(tr("Assign wires: select them in the schematic › Assign to cable."));
            });
            ui.separator();
            let prj = &session.prj;
            let cable_parts = parts::group_choices(&prj.parts, Some(parts_db), "Cables");
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("cables").striped(true).num_columns(10).spacing([8.0, 4.0]).show(ui, |ui| {
                    for h in [tr("Cable"), tr("Type"), tr("Bus"), tr("Cores"), tr("Cross-section"), tr("Length"), tr("Part"), tr("Description"), tr("Used"), ""] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (i, c) in cables.iter_mut().enumerate() {
                        let old = c.tag.clone();
                        let old_part=c.part.clone();
                        if let Some(tag)=cable_tag_input(ui,c) {renamed.push((c.id,tag));}
                        ui.add_sized([120.0, 20.0], egui::TextEdit::singleline(&mut c.cable_type));
                        egui::ComboBox::from_id_salt(("cablebus", i)).width(90.0).selected_text(c.bus.map(|b| b.title()).unwrap_or("–")).show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.bus, None, "–").on_hover_text(tr("Ordinary cable"));
                            for b in openecraft_core::plc_hw::BusKind::ALL {
                                ui.selectable_value(&mut c.bus, Some(b), b.title());
                            }
                        });
                        ui.add_sized([140.0, 20.0], egui::TextEdit::singleline(&mut c.cores)).on_hover_text(tr("Core designations separated by blanks"));
                        ui.add_sized([70.0, 20.0], egui::TextEdit::singleline(&mut c.cross_section));
                        ui.add(egui::DragValue::new(&mut c.length).speed(0.5).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(" m"));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut c.part).desired_width(120.0));
                            ui.menu_button("…", |ui| {
                                for p in &cable_parts {
                                    if ui.button(format!("{}  {}", p.number, p.description)).clicked() {
                                        recored.push((c.tag.clone(), c.core_list()));
                                        ops::apply_cable_part(c, p);
                                        picked.push(p.number.clone());
                                    }
                                }
                                if cable_parts.is_empty() {
                                    ui.weak(tr("No parts of the product group Cables in the parts database."));
                                }
                            });
                        });
                        ui.add_sized([160.0, 20.0], egui::TextEdit::singleline(&mut c.description));
                        let links = bus_links.get(&old).copied().unwrap_or(0);
                        if links > 0 {
                            ui.label(tr_fmt!("{} bus connections", links));
                        } else {
                            let n = used.get(&old).map(|s| s.len()).unwrap_or(0);
                            ui.label(format!("{n}/{}", c.core_list().len()));
                        }
                        if icons::button(ui, Icon::Delete, tr("Delete cable (its wires are removed from it)")).clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                        if c.part!=old_part {article_changes.push((old,old_part,c.part.clone()));}
                    }
                });
                if cables.is_empty() {
                    ui.weak(tr("No cables defined."));
                }
            });
        });
        if cables != session.prj.cables {
            session.edit(Origin::Editor, "edit_cables", |prj| prj.cables = cables);
        }
        if add {
            session.edit(Origin::Editor, "add_cable", |prj| ops::add_cable(prj, &structure));
        }
        for (tag, cores) in recored {
            session.edit(Origin::Editor, "remap_cable_cores", |prj| ops::remap_cable_cores(prj, &tag, &cores));
        }
        for (tag, old, new) in article_changes {
            session.edit(Origin::Editor, "retarget_cable_part", |prj| ops::retarget_cable_part_references(prj, &tag, &old, &new));
        }
        for (id, new) in renamed {
            if let Err(error) = session.edit(Origin::Editor, "rename_cable", |prj| ops::rename_project_cable(prj, id, &new)) {
                out.errors.push(error);
            }
        }
        if let Some(i) = remove {
            session.edit(Origin::Editor, "remove_cable", |prj| ops::remove_cable(prj, i));
        }
        for n in picked {
            session.edit(Origin::Editor, "add_part", |prj| parts::ensure_in_project(prj, parts_db, &n));
        }
    }
    out
}

impl App {
    pub(super) fn wire_numbering_body(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let (mut number, mut remove) = (false, false);
        let units = wirenum::units(&self.session.prj, &self.session.analysis.open);
        let nets: Vec<&openecraft_core::netlist::Net> = units.iter().map(|n| &**n).filter(|n| !n.wires.is_empty() && !n.pins.is_empty()).collect();
        let numbered = nets.iter().filter(|n| !wirenum::number_of(&self.session.prj, n).is_empty()).count();
        let total = nets.len();
        ui.scope(|ui| {
            let s = &mut self.session.prj.legacy_mut().wire_numbering;
            for per in NumberPer::ALL {
                ui.radio_value(&mut s.per, per, per.title());
            }
            ui.label(RichText::new(match s.per {
                NumberPer::Connection => tr("Every connection gets one number for all its wires; the two sides of a terminal are separate connections."),
                NumberPer::Wire => tr("Every wire between two connection points gets its own number, e.g. for pre-cut wires: a connection looped from A over B to C gets two."),
            }).weak());
            ui.separator();
            for scheme in NumberScheme::ALL {
                ui.radio_value(&mut s.scheme, scheme, scheme.title());
            }
            egui::Grid::new("numbering").num_columns(2).show(ui, |ui| {
                ui.label(tr("Prefix"));
                ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(60.0).hint_text(tr("e.g. W")));
                ui.end_row();
                ui.label(tr("Start at"));
                ui.add(egui::DragValue::new(&mut s.start).range(0..=1_000_000).clamp_existing_to_range(false));
                ui.end_row();
                ui.label(tr("Step"));
                ui.add(egui::DragValue::new(&mut s.step).range(1..=1000).clamp_existing_to_range(false));
                ui.end_row();
                ui.label(tr("Digits"));
                ui.add(egui::DragValue::new(&mut s.digits).range(0..=9).clamp_existing_to_range(false)).on_hover_text(tr("Minimum digits of the counter (leading zeros)"));
                ui.end_row();
                if s.scheme == NumberScheme::Format {
                    ui.label(tr("Format"));
                    ui.add(egui::TextEdit::singleline(&mut s.format).desired_width(160.0).hint_text(FORMAT_HINT).font(egui::TextStyle::Monospace));
                    ui.end_row();
                }
            });
            if s.scheme == NumberScheme::Format {
                ui.label(RichText::new(tr("Placeholders: {n} counter (counted per value of the rest), {page}, {column}, {row}, {potential}, {kind}, {color}, {cross_section}. Without {n}, connections with the same text share the number.")).weak());
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("No numbers for"));
                for kind in openecraft_core::potentials::PotentialKind::ALL {
                    let mut on = s.skip_kinds.contains(&kind);
                    if ui.checkbox(&mut on, kind.title()).changed() {
                        s.skip_kinds.retain(|k| *k != kind);
                        if on {
                            s.skip_kinds.push(kind);
                        }
                    }
                }
            });
            ui.checkbox(&mut self.numbering_overwrite, tr("Include manually set numbers"));
            ui.label(match s.per {
                NumberPer::Connection => tr_fmt!("{} of {} connections numbered", numbered, total),
                NumberPer::Wire => tr_fmt!("{} of {} wires numbered", numbered, total),
            });
            ui.horizontal(|ui| {
                number = ui.button(tr("Number wires")).clicked();
                remove = ui.button(tr("Remove numbers")).clicked();
            });
        });
        if number {
            self.session.analysis_now(&self.plugins);
            let n = wirenum::renumber(self.session.prj.legacy_mut(), &self.session.analysis.open, &self.session.analysis.netlist, self.numbering_overwrite);
            let text = match self.session.prj.wire_numbering.per {
                NumberPer::Connection => tr_fmt!("{} connections numbered", n),
                NumberPer::Wire => tr_fmt!("{} wires numbered", n),
            };
            self.notify(ctx, text);
        }
        if remove {
            let n = wirenum::clear(self.session.prj.legacy_mut(), self.numbering_overwrite);
            self.notify(ctx, tr_fmt!("Numbers removed from {} wires", n));
        }
    }
}

#[cfg(test)]
mod tests;
