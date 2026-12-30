//! Cables window (cable list with type, cores, part and usage) and the wire
//! numbering window.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use super::remote_ui::kept;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::engine::{self, FieldValue, Op, TypedOp};
use openecraft_core::model::*;
use openecraft_core::wirenum::{Overwrite, Remove};
use openecraft_core::{cable_voltage, ops, parts::{self, PartsDb}, structure};
use serde_json::{json, Value};
use std::sync::Arc;

/// Example format of the wires at PLC points (a format, not a text to translate).
pub const PLC_FORMAT_HINT: &str = "{address}";
/// Example format of the wire numbering (a format, not a text to translate).
pub const FORMAT_HINT: &str = "{page}.{column}.{n}";

/// A field that keeps what is typed until it is left or Enter is pressed: then the text, if it is another one than
/// `now`. Escape takes it back.
fn typed(ui: &mut egui::Ui, key: egui::Id, now: &str, edit: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response) -> Option<String> {
    let mut text = ui.data(|data| data.get_temp::<String>(key)).unwrap_or_else(|| now.to_string());
    let response = edit(ui, &mut text);
    let pressed = |key| ui.input(|input| input.key_pressed(key));
    if (response.has_focus() || response.lost_focus()) && pressed(egui::Key::Escape) {
        ui.data_mut(|data| data.remove_temp::<String>(key));
        response.surrender_focus();
        return None;
    }
    if response.lost_focus() || response.has_focus() && pressed(egui::Key::Enter) {
        ui.data_mut(|data| data.remove_temp::<String>(key));
        response.surrender_focus();
        return (text.trim() != now).then(|| text.trim().to_string());
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(key, text));
    }
    None
}

pub fn cable_tag_input(ui: &mut egui::Ui, cable: &Cable) -> Option<String> {
    let key = ui.make_persistent_id(("cable_tag", cable.id, cable.tag.as_str()));
    typed(ui, key, &cable.tag, |ui, text| {
        ui.add_sized([240., ui.spacing().interact_size.y], egui::TextEdit::singleline(text).id(key).font(egui::TextStyle::Monospace)).on_hover_text(tr("Cable tag, e.g. -W20"))
    })
}

/// The cores of the cable, as designations or a notation such as 4G1.5 (`cabledef::core_notation`).
pub fn cable_cores_input(ui: &mut egui::Ui, cable: &Cable) -> Option<String> {
    let key = ui.make_persistent_id(("cable_cores", cable.id, cable.tag.as_str()));
    typed(ui, key, &cable.cores, |ui, text| {
        ui.add_sized([140., ui.spacing().interact_size.y], egui::TextEdit::singleline(text).id(key)).on_hover_text(tr("Core designations separated by blanks")).on_hover_text(tr("Or cores and cross-section: 4x1.5, 4G1.5 (with a protective conductor), 2x2x0.5 (pairs)"))
    })
}

/// The name of the shield drawn at the line `def`, given when it was typed.
pub fn shield_name_input(ui: &mut egui::Ui, def: &CableDef, on: bool) -> Option<String> {
    let key = ui.make_persistent_id(("shield_name", def.id));
    typed(ui, key, &def.shield_name, |ui, text| {
        let edit = egui::TextEdit::singleline(text).id(key).hint_text(tr("Name of the shield"));
        ui.add_enabled(on, edit)
            .on_hover_text(tr("Lines of the cable with the same name show the same shield, on other pages too. It covers the cores these lines cross."))
            .on_disabled_hover_text(tr("The plugin of this command is switched off"))
    })
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct CablesOut {
    /// Reason a cable could not be renamed.
    pub errors: Vec<String>,
    /// Show the cable overview report.
    pub overview: bool,
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// A new cable in the structure given.
    Add(String),
    /// Removes the cable of the row and the id.
    Remove(usize, u64),
    /// Gives the cable of the id the tag.
    Rename(u64, String),
    /// Gives the cable of the row and the id the cores typed.
    Cores(usize, u64, String),
    /// Gives the cable of the row and the id the rated voltage typed; empty: that of its part.
    Voltage(usize, u64, String),
    /// Gives the cable of the row and the id the part (and its type, cores and cross-section).
    Pick(usize, u64, Box<Part>),
}

/// The cable parts a row offers.
struct PartChoices<'a> {
    prj: &'a Project,
    parts: Vec<&'a Part>,
    /// Why no part may be added to the project.
    no_new: Option<&'a str>,
}

/// The rated voltage entered at the cable; without one that of its part shows faintly. The text typed, when the field is left.
fn rated_voltage(ui: &mut egui::Ui, c: &Cable, prj: &Project) -> Option<String> {
    let (text, of_part) = cable_voltage::rating(prj, c);
    let (now, hint) = if of_part { ("", &*text) } else { (&*text, "") };
    let key = ui.make_persistent_id(("cable_voltage", c.id, c.tag.as_str()));
    typed(ui, key, now, |ui, typed| {
        let field = egui::TextEdit::singleline(typed).id(key).hint_text(hint);
        ui.add_sized([80.0, ui.spacing().interact_size.y], field).on_hover_text(tr("Rated voltage of the cable where it is not that of its part, e.g. 300/500 V; empty: that of the part"))
    })
}

/// The cells of the cable `c` in the row `i` whose data may change, from its type to its description.
fn cable_fields(ui: &mut egui::Ui, i: usize, c: &mut Cable, sections: &[Arc<ReadOnly>], choices: &PartChoices, steps: &mut Vec<Step>) {
    ui.add_sized([120.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut c.cable_type));
    egui::ComboBox::from_id_salt(("cablebus", i)).width(90.0).selected_text(c.bus.map(|b| b.title()).unwrap_or("–")).show_ui(ui, |ui| {
        ui.selectable_value(&mut c.bus, None, "–").on_hover_text(tr("Ordinary cable"));
        for b in openecraft_core::plc_hw::BusKind::ALL {
            ui.selectable_value(&mut c.bus, Some(b), b.title());
        }
    });
    if let Some(text) = cable_cores_input(ui, c) {
        steps.push(Step::Cores(i, c.id, text));
    }
    ui.add_sized([70.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut c.cross_section));
    if let Some(text) = rated_voltage(ui, c, choices.prj) {
        steps.push(Step::Voltage(i, c.id, text));
    }
    let unit = choices.prj.wire_settings.cable_length_unit;
    let mut length = unit.from_metres(c.length);
    if super::forms_ui::drag(ui, &mut length, |d| d.speed(0.5).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(format!(" {}", unit.key()))).changed() {
        c.length = unit.to_metres(length);
    }
    if let Some(why) = kept(sections, |l| l.cable_part(&c.tag)) {
        ui.label(&c.part).on_hover_text(why);
    } else {
        ui.horizontal(|ui| {
            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.part, 120.0));
            ui.menu_button("…", |ui| {
                for p in &choices.parts {
                    // A part the project does not have yet comes into its parts.
                    let new = choices.no_new.filter(|_| !choices.prj.parts.iter().any(|x| x.number == p.number));
                    if ui.add_enabled(new.is_none(), egui::Button::new(format!("{}  {}", p.number, p.description))).on_disabled_hover_text(new.unwrap_or_default()).clicked() {
                        steps.push(Step::Pick(i, c.id, Box::new(Part::clone(p))));
                    }
                }
                if choices.parts.is_empty() {
                    ui.weak(tr("No parts of the product group Cables in the parts database."));
                }
            });
        });
    }
    ui.add_sized([160.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut c.description));
}

/// Draws the pane; `parts_db` offers the cable parts. `sections`: what working sections keep off the project, shown read only.
pub fn cables_pane(session: &mut Session, parts_db: &PartsDb, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> CablesOut {
    let mut out = CablesOut::default();
    let mut steps = Vec::new();
    let mut used: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
    // The cable and core of a wire as its connection reads them from the core rows.
    let cores = openecraft_core::netlist::wire_cores(&session.analysis.connections);
    let wires = session.prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().map(move |w| ((pi, w.id), w)));
    for (cable, core) in wires.map(|(at, w)| cores.get(&at).copied().unwrap_or((&w.cable, &w.core))).filter(|(cable, _)| !cable.is_empty()) {
        used.entry(cable.to_string()).or_default().insert(core.to_string());
    }
    let mut bus_links: std::collections::HashMap<String, usize> = Default::default();
    for l in session.prj.plc.connections.iter().filter(|l| !l.cable.is_empty()) {
        *bus_links.entry(l.cable.to_string()).or_default() += 1;
    }
    let structure = structure::page_structure(&session.prj.pages[session.page]);
    let mut cables = session.prj.cables.clone();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Plus, tr("New cable")).on_hover_text(tr("In the structure of the current page")).clicked() {
                    steps.push(Step::Add(structure.clone()));
                }
                if icons::text_button(ui, Icon::Report, tr("Cable overview")).clicked() {
                    out.overview = true;
                }
                ui.weak(tr("Assign wires: select them in the schematic › Assign to cable."));
            });
        });
        let prj = &session.prj;
        let choices = PartChoices { prj, parts: parts::group_choices(&prj.parts, Some(parts_db), "Cables"), no_new: kept(sections, |l| l.parts()) };
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            openecraft_ui::ui_kit::table("cables").num_columns(11).spacing([8.0, 4.0]).show(ui, |ui| {
                openecraft_ui::ui_kit::table_header(ui, &[tr("Cable"), tr("Type"), tr("Bus"), tr("Cores"), tr("Cross-section"), tr("Rated voltage"), tr("Length"), tr("Part"), tr("Description"), tr("Used"), ""]);
                for (i, c) in cables.iter_mut().enumerate() {
                    let menu = row_menu::begin(ui, c.id);
                    let (row, name, gone) = (kept(sections, |l| l.cable(&c.tag)), kept(sections, |l| l.cable_name(&c.tag)), kept(sections, |l| l.cable_row(&c.tag)));
                    ui.horizontal(|ui| {
                        if let Some(why) = row.or(name).or(gone) {
                            ui.label(egui::RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
                        }
                        if let Some(why) = name {
                            ui.monospace(&c.tag).on_hover_text(why);
                        } else if let Some(tag) = cable_tag_input(ui, c) {
                            steps.push(Step::Rename(c.id, tag));
                        }
                    });
                    if let Some(why) = row {
                        for text in [c.cable_type.as_str(), c.bus.map_or("–", |b| b.title()), &c.cores, &c.cross_section, &cable_voltage::rating(choices.prj, c).0, &format!("{} {}", choices.prj.wire_settings.cable_length_unit.from_metres(c.length), choices.prj.wire_settings.cable_length_unit.key()), &c.part, &c.description] {
                            ui.label(text).on_hover_text(why);
                        }
                    } else {
                        cable_fields(ui, i, c, sections, &choices, &mut steps);
                    }
                    let links = bus_links.get(&c.tag).copied().unwrap_or(0);
                    if links > 0 {
                        ui.label(tr_fmt!("{} bus connections", links));
                    } else {
                        let n = used.get(&c.tag).map(|s| s.len()).unwrap_or(0);
                        ui.label(format!("{n}/{}", c.core_list().len()));
                    }
                    let delete = ui.add_enabled_ui(gone.is_none(), |ui| icons::button(ui, Icon::Delete, tr("Delete cable (its wires are removed from it)"))).inner;
                    if delete.refused(gone.unwrap_or_default()).clicked() {
                        steps.push(Step::Remove(i, c.id));
                    }
                    ui.end_row();
                    menu.end(ui);
                }
            });
            if cables.is_empty() {
                ui.weak(tr("No cables defined."));
            }
        });
    });
    if let Err(error) = open_cables(session, cables) {
        out.errors.push(error);
    }
    for step in steps {
        if let Err(error) = cables_step(session, parts_db, step) {
            out.errors.push(error);
        }
    }
    out
}

/// The cables `after` (the project's in the same order, edited) instead of the project's, as an edit that stays
/// open while the user types: one undo step at the commit after the gesture. A part typed in moves the function
/// references of the cable's old part along. Rows are paired by place: old files may repeat cable ids.
pub fn open_cables(session: &mut Session, after: Vec<Cable>) -> Result<(), String> {
    let prj: &Project = &session.prj;
    if Cable::same_list(&after, &prj.cables) {
        return Ok(());
    }
    let parts: Vec<(String, String, String)> = prj.cables.iter().zip(&after)
        .filter(|(c, now)| now.part != c.part)
        .map(|(c, now)| (c.tag.clone(), c.part.clone(), now.part.clone()))
        .collect();
    // Made from the project's own fields: the ops fit.
    let ops = if parts.is_empty() {
        vec![TypedOp::set_field(FieldValue::cables(prj.cables.clone()), FieldValue::cables(after))]
    } else {
        let mut next = prj.clone();
        next.cables = after;
        for (tag, old, new) in parts {
            ops::retarget_cable_part_references(&mut next, &tag, &old, &new);
        }
        engine::diff(prj, &next)
    };
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step; a rename refused gives the reason and changes nothing.
pub fn cables_step(session: &mut Session, parts_db: &PartsDb, step: Step) -> Result<(), String> {
    // The row clicked, unless the cables changed since: then the cable of the id.
    let row = |prj: &Project, i: usize, id: u64| prj.cables.get(i).is_some_and(|c| c.id == id).then_some(i).or_else(|| prj.cables.iter().position(|c| c.id == id));
    match step {
        Step::Add(structure) => edit_copy(session, "add_cable", |prj| {
            ops::add_cable(prj, &structure);
            Ok(())
        }),
        Step::Remove(i, id) => edit_copy(session, "remove_cable", |prj| {
            if let Some(i) = row(prj, i, id) {
                ops::remove_cable(prj, i);
            }
            Ok(())
        }),
        Step::Rename(id, tag) => edit_copy(session, "rename_cable", |prj| ops::rename_project_cable(prj, id, &tag).map(|_| ())),
        Step::Cores(i, id, text) => edit_copy(session, "set_cable", |prj| match row(prj, i, id) {
            Some(i) => openecraft_core::cabledef::set_cores(prj, i, &text).map(|_| ()),
            None => Ok(()),
        }),
        Step::Voltage(i, id, text) => edit_copy(session, "set_cable", |prj| {
            if let Some(tag) = row(prj, i, id).map(|i| prj.cables[i].tag.clone()) {
                prj.put_cable_value(&tag, cable_voltage::PROPERTY, text.trim());
            }
            Ok(())
        }),
        Step::Pick(i, id, part) => edit_copy(session, "apply_cable_part", |prj| {
            if let Some(i) = row(prj, i, id) {
                ops::apply_project_cable_part(prj, i, &part);
                parts::ensure_in_project(prj, parts_db, &part.number);
            }
            Ok(())
        }),
    }
}

/// The numbering settings `after` instead of the project's, as an edit that stays open while the user types or
/// drags: one undo step at the commit after the gesture.
pub fn open_numbering(session: &mut Session, after: WireNumbering) -> Result<(), String> {
    if after == session.prj.wire_numbering {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::wire_numbering(session.prj.wire_numbering.clone()), FieldValue::wire_numbering(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Which connections a numbering run is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunFor {
    #[default]
    Project,
    Page,
    Selection,
}

/// The settings of a numbering run in the wire numbering, with the preview asked for last.
#[derive(Default)]
pub struct WireRun {
    pub scope: RunFor,
    pub overwrite: Overwrite,
    /// Counts from `start` instead of the start of the project's settings.
    pub own_start: bool,
    pub start: u32,
    /// The arguments and the state of the project (`Prj::generation`) the preview is of, and its lines.
    pub preview_of: Option<(Value, u64, Vec<String>)>,
}

/// What the user asked the numbering run for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStep {
    Preview,
    Number,
    Remove(Remove),
}

/// The wires a run on the selection `selected` of page `page` is for: the selected ones and those under the
/// selected definition points.
pub fn wires_of_selection(prj: &Project, page: usize, selected: &std::collections::BTreeSet<u64>) -> Vec<u64> {
    let Some(pg) = prj.pages.get(page) else { return Vec::new() };
    let mut wires: Vec<u64> = pg.wires.iter().map(|w| w.id).filter(|id| selected.contains(id)).chain(pg.conn_defs.iter().filter(|c| selected.contains(&c.id) && c.line != 0).map(|c| c.line)).collect();
    wires.sort_unstable();
    wires.dedup();
    wires
}

impl WireRun {
    /// The scope as parameters of the commands; a page or a selection without wires is an error, not the whole project.
    fn scope_args(&self, prj: &Project, page: usize, selected: &[u64]) -> Result<Value, String> {
        match self.scope {
            RunFor::Project => Ok(json!({})),
            RunFor::Page if prj.pages.get(page).is_none_or(|p| p.wires.is_empty()) => Err(tr("The page has no wires").into()),
            RunFor::Page => Ok(json!({ "pages": super::numbering_ui::page_name(prj, page)? })),
            RunFor::Selection if selected.is_empty() => Err(tr("No wires are selected").into()),
            RunFor::Selection => Ok(json!({ "wires": selected.iter().map(u64::to_string).collect::<Vec<_>>().join(",") })),
        }
    }

    /// The parameters of `renumber_wires`.
    pub fn args(&self, prj: &Project, page: usize, selected: &[u64]) -> Result<Value, String> {
        let mut args = self.scope_args(prj, page, selected)?;
        args["overwrite"] = self.overwrite.key().into();
        if self.own_start {
            args["start"] = self.start.into();
        }
        Ok(args)
    }

    /// The lines of the preview while it is of the project and the settings as they are.
    pub fn preview(&self, session: &Session, selected: &[u64]) -> Option<&[String]> {
        let (args, generation, lines) = self.preview_of.as_ref()?;
        (*generation == session.prj.generation() && self.args(&session.prj, session.page, selected).as_ref() == Ok(args)).then_some(lines)
    }

    /// Does `step` by the commands of the wiring plugin: numbering and removing are one undo step after an edit still
    /// open, the preview is their dry run. Gives how many connections or wires it was for.
    pub fn step(&mut self, session: &mut Session, plugins: &Plugins, selected: &[u64], step: RunStep) -> Result<usize, String> {
        let page = session.page;
        match step {
            RunStep::Preview => {
                let args = self.args(&session.prj, page, selected)?;
                let mut dry = args.clone();
                dry["dry_run"] = true.into();
                let command = plugins.command("renumber_wires").ok_or_else(|| tr_fmt!("Unknown command: {}", "renumber_wires"))?;
                let answer = plugins.run_read(command, &session.prj, dry.as_object().expect("an object"))?;
                let text = |c: &Value, key: &str| c[key].as_str().filter(|t| !t.is_empty()).unwrap_or("–").to_string();
                let lines: Vec<String> = answer["changes"].as_array().into_iter().flatten().map(|c| format!("{:<12} {:>10} › {}", text(c, "page"), text(c, "old"), text(c, "new"))).collect();
                let n = lines.len();
                self.preview_of = Some((args, session.prj.generation(), lines));
                Ok(n)
            }
            RunStep::Number => {
                let args = self.args(&session.prj, page, selected)?;
                let answer = super::plugins_ui::run_named(session, plugins, "renumber_wires", args)?;
                Ok(answer["renumbered"].as_u64().unwrap_or(0) as usize)
            }
            RunStep::Remove(which) => {
                let mut args = self.scope_args(&session.prj, page, selected)?;
                args["which"] = which.key().into();
                let answer = super::plugins_ui::run_named(session, plugins, "remove_wire_numbers", args)?;
                Ok(answer["removed"].as_u64().unwrap_or(0) as usize)
            }
        }
    }

    /// Draws the run: scope, what is replaced, start, the buttons and the preview. `can`: the wiring plugin is on.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, selected: &[u64], can: bool) -> Option<RunStep> {
        let mut step = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Numbers for"));
            ui.radio_value(&mut self.scope, RunFor::Project, tr("Whole project"));
            ui.radio_value(&mut self.scope, RunFor::Page, tr("The current page"));
            ui.radio_value(&mut self.scope, RunFor::Selection, tr_fmt!("Selected wires ({})", selected.len()));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Replace"));
            ui.radio_value(&mut self.overwrite, Overwrite::Automatic, tr("Automatic numbers"));
            ui.radio_value(&mut self.overwrite, Overwrite::All, tr("All numbers"));
            ui.radio_value(&mut self.overwrite, Overwrite::None, tr("None, only fill the gaps")).on_hover_text(tr("Only connections without a number get one; every number there is stays"));
        });
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.own_start, tr("Start this run at")).changed() && self.start == 0 {
                self.start = session.prj.wire_numbering.start;
            }
            ui.add_enabled(self.own_start, egui::DragValue::new(&mut self.start).range(0..=1_000_000).clamp_existing_to_range(false));
        });
        ui.label(egui::RichText::new(tr("Connections on released pages keep their numbers.")).weak());
        let args = self.args(&session.prj, session.page, selected);
        let why = match &args {
            _ if !can => tr("The plugin of wiring is switched off").to_string(),
            Err(e) => e.clone(),
            Ok(_) => String::new(),
        };
        ui.horizontal_wrapped(|ui| {
            for (title, does) in [(tr("Preview"), RunStep::Preview), (tr("Number wires"), RunStep::Number)] {
                if ui.add_enabled(why.is_empty(), egui::Button::new(title)).on_disabled_hover_text(&why).clicked() {
                    step = Some(does);
                }
            }
            ui.add_enabled_ui(why.is_empty(), |ui| {
                ui.menu_button(tr("Remove numbers"), |ui| {
                    for (title, which) in [(tr("Automatic numbers"), Remove::Automatic), (tr("Numbers set by hand"), Remove::Manual), (tr("All numbers"), Remove::All)] {
                        if ui.button(title).clicked() {
                            step = Some(RunStep::Remove(which));
                            ui.close();
                        }
                    }
                });
            });
        });
        if let Some(lines) = self.preview(session, selected) {
            if lines.is_empty() {
                ui.label(tr("No number changes."));
            } else {
                ui.label(tr_fmt!("Numbers that change: {}", lines.len()));
                let height = ui.text_style_height(&egui::TextStyle::Monospace);
                egui::ScrollArea::vertical().id_salt("wire_run").max_height(220.0).auto_shrink([false, true]).show_rows(ui, height, lines.len(), |ui, rows| {
                    for line in &lines[rows] {
                        ui.monospace(line);
                    }
                });
            }
        }
        step
    }
}
