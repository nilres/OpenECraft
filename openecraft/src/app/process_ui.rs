//! Fluid and process: hose properties of fluid wires, the hose defaults, the fluid
//! netlist, fluid device groups, the links to the electrical devices and the PCT
//! loops of the pre-planning with their engineering status.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::electrofluid::{self, DeviceGroup, GroupKind};
use openecraft_core::engine::{FieldValue, Object, Op, Origin, TypedOp};
use openecraft_core::fluid::{self, LineType, Medium};
use openecraft_core::model::{Project, ReportId, ReportKind, Wire};
use openecraft_core::netlist::Net;
use openecraft_core::process::{self, PctLoop, Status};
use openecraft_core::symbols::Category;
use egui::{Color32, RichText};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Hoses,
    Groups,
    ElectroFluid,
    Loops,
}

#[derive(Default)]
pub struct ProcessUi {
    pub open: bool,
    tab: Tab,
    /// Result of the last synchronization.
    message: String,
}

fn medium_combo(ui: &mut egui::Ui, id: &str, value: &mut Option<Medium>, default: Medium) {
    let shown = value.map(|m| m.title().to_string()).unwrap_or_else(|| tr_fmt!("{} (default)", default.title()));
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(value, None, tr_fmt!("{} (default)", default.title()));
        for m in Medium::ALL {
            ui.selectable_value(value, Some(m), m.title());
        }
    });
}

fn status_color(s: Status) -> Color32 {
    match s {
        Status::Planned => Color32::GRAY,
        Status::InProgress => crate::style::warning(),
        Status::Engineered => Color32::from_rgb(50, 170, 80),
    }
}

/// A single-line field over `value`, the text as the project holds it: `norm` of what was typed
/// (trimmed, tags joined by blanks). While the field has the focus it shows the text as typed, kept
/// in egui's temporary memory, so that a blank typed between two words survives the trimming of
/// each frame; a typed text that no longer means `value` (undo, another hose, a change from
/// elsewhere) gives way to it. Gives the text as typed when it changed in this frame.
fn typed_text(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, value: &str, norm: impl Fn(&str) -> String, hint: &str, width: f32) -> (egui::Response, Option<String>) {
    let id = ui.make_persistent_id(salt);
    let typed = id.with("typed");
    let mut text = ui.data(|d| d.get_temp::<String>(typed)).filter(|t| norm(t) == value).unwrap_or_else(|| value.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(hint).desired_width(width));
    let changed = r.changed().then(|| text.clone());
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(typed, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(typed));
    }
    (r, changed)
}

/// The device tags of a text, separated by blanks.
fn parse_tags(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

/// The text of a hose field as the wires hold it.
fn trimmed(text: &str) -> String {
    text.trim().to_string()
}

fn tags_edit(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, tags: &mut Vec<String>, hint: &str, width: f32) {
    if let (_, Some(text)) = typed_text(ui, salt, &tags.join(" "), |t| parse_tags(t).join(" "), hint, width) {
        *tags = parse_tags(&text);
    }
}

/// The values of the hose form that apply to every wire of the hose.
#[derive(Clone, Debug, PartialEq)]
struct HoseProps {
    medium: Option<Medium>,
    size: String,
    color: String,
    length: f32,
    hose: Option<fluid::HoseConfig>,
}

/// Sets the hose form's values on a wire: the properties `props` (texts trimmed) where given, and
/// the hose number `number` where given, fixed unless empty (as `wirenum::set`).
fn set_hose(w: &mut Wire, props: Option<&HoseProps>, number: Option<&str>) {
    if let Some(p) = props {
        (w.medium, w.cross_section, w.color, w.length) = (p.medium, p.size.trim().to_string(), p.color.trim().to_string(), p.length);
        w.hose = p.hose.clone();
    }
    if let Some(n) = number {
        w.number = n.trim().to_string();
        w.number_fixed = !w.number.is_empty();
    }
}

impl App {
    /// Properties of a wire of a fluid net (hose / pipe); they apply to the whole hose.
    pub(super) fn hose_properties(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(net) = self.session.analysis.open.net_of_wire(id).cloned() else { return };
        let (medium, size, color, length) = openecraft_core::fluid::props_of(&self.session.prj, &net);
        ui.label(RichText::new(tr_fmt!("Hose / pipe {}", net.name)).strong());
        let hoses: Vec<fluid::Hose> = fluid::hoses(&self.session.prj, &self.session.analysis.open).into_iter().filter(|h| h.net == net.name).collect();
        if !hoses.is_empty() {
            let lines: Vec<String> = hoses.iter().map(|h| format!("{} – {}", h.from, h.to)).collect();
            ui.label(RichText::new(lines.join("\n")).monospace());
        }
        if let Some(line) = fluid::fluid_nets(&self.session.prj, &self.session.analysis.open).into_iter().find(|n| n.net == net.name).map(|n| n.line) {
            ui.weak(line.title());
        }
        ui.separator();
        let number_now = openecraft_core::wirenum::number_of(&self.session.prj, &net);
        let mut number = None;
        let first = openecraft_core::wirenum::wires_of(&self.session.prj, &net).first().map(|w| (w.medium, w.cross_section.clone(), w.color.clone(), w.length));
        let (mut m, mut s, mut c, mut l) = first.clone().unwrap_or((None, String::new(), String::new(), 0.0));
        let config_now = fluid::config_of(&self.session.prj, &net);
        let mut cfg = config_now.clone();
        let defaults = self.session.prj.fluid.clone();
        egui::Grid::new("hoseprops").num_columns(2).show(ui, |ui| {
            ui.label(tr("Hose number"));
            number = typed_text(ui, "hnumber", &number_now, trimmed, tr("not numbered"), 90.0).1;
            ui.end_row();
            ui.label(tr("Type"));
            egui::ComboBox::from_id_salt("hline").selected_text(cfg.line.title()).show_ui(ui, |ui| {
                for t in LineType::ALL {
                    ui.selectable_value(&mut cfg.line, t, t.title());
                }
            });
            ui.end_row();
            ui.label(tr("Medium"));
            medium_combo(ui, "hmedium", &mut m, defaults.medium);
            ui.end_row();
            ui.label(tr("Nominal size"));
            let (r, typed) = typed_text(ui, "hsize", &s, trimmed, &defaults.size, 90.0);
            r.on_hover_text(tr("Outer diameter (e.g. 8 mm) or DN"));
            s = typed.map_or(s.clone(), |t| trimmed(&t));
            ui.end_row();
            ui.label(tr("Colour"));
            c = typed_text(ui, "hcolor", &c, trimmed, &defaults.color, 90.0).1.map_or(c.clone(), |t| trimmed(&t));
            ui.end_row();
            ui.label(tr("Length"));
            ui.add(egui::DragValue::new(&mut l).speed(0.05).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" m"));
            ui.end_row();
            ui.label(tr("Part"));
            ui.add(egui::TextEdit::singleline(&mut cfg.part).desired_width(110.0)).on_hover_text(tr("Hose / tube / pipe, sold by the metre"));
            ui.end_row();
            ui.label(tr("Fitting at the start"));
            ui.add(egui::TextEdit::singleline(&mut cfg.fitting_a).hint_text("QS-1/8-8").desired_width(110.0));
            ui.end_row();
            ui.label(tr("Fitting at the end"));
            ui.add(egui::TextEdit::singleline(&mut cfg.fitting_b).hint_text("QS-1/8-8").desired_width(110.0));
            ui.end_row();
            ui.label(tr("Max. pressure"));
            ui.add(egui::DragValue::new(&mut cfg.pressure).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" bar"));
            ui.end_row();
            ui.label(tr("Min. bend radius"));
            ui.add(egui::DragValue::new(&mut cfg.bend_radius).speed(1.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
        });
        ui.weak(tr_fmt!("Resulting: {} · {} · {} · {} m", medium.title(), size, color, format!("{length:.2}")));
        for h in &hoses {
            if let Some(r) = &h.routed {
                ui.weak(tr_fmt!("Routed in {}: {} m, {} bends", r.enclosure, format!("{:.2}", r.length), r.bends));
            }
        }
        let props = (first != Some((m, s.clone(), c.clone(), l)) || cfg != config_now).then(|| HoseProps { medium: m, size: s, color: c, length: l, hose: (!cfg.is_default()).then_some(cfg) });
        let number = number.filter(|n| n.trim() != number_now);
        if props.is_none() && number.is_none() {
            return;
        }
        // The hose and its number as one change of each wire, open while the user types or drags.
        let ops = wire_ops(&self.session.prj, &net, |w| set_hose(w, props.as_ref(), number.as_deref()));
        // Made from the project's own wires: the ops fit.
        _ = self.session.apply_ops(ops);
    }
}

/// The ops that change each wire of `net` by `f`, one for every wire that differs afterwards.
fn wire_ops(prj: &Project, net: &Net, f: impl Fn(&mut Wire)) -> Vec<Op> {
    let mut ops = Vec::new();
    for (pi, wid) in &net.wires {
        let Some(pg) = prj.pages.get(*pi) else { continue };
        let Some(w) = pg.wires.iter().find(|w| w.id == *wid) else { continue };
        let mut after = w.clone();
        f(&mut after);
        if after != *w {
            ops.push(Op::Typed(TypedOp::Update { object: w.id, page: pg.id, before: Object::Wire(Box::new(w.clone())), after: Object::Wire(Box::new(after)) }));
        }
    }
    ops
}

/// What the user did in the pane, done after drawing as one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Action {
    AddGroup,
    /// Deletes the group (index).
    RemoveGroup(usize),
    Synchronize,
    AddLoop,
    /// Adds the loop of the P&ID to the pre-planning.
    DefineLoop(String),
    RemoveLoop(String),
}

/// The fluid settings `after` instead of the project's, as an edit that stays open while the user
/// types or drags: one undo step at the commit after the gesture.
pub(super) fn open_fluid(session: &mut Session, after: fluid::FluidSettings) {
    if after != session.prj.fluid {
        // Made from the project's own field: the op fits.
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::fluid(session.prj.fluid.clone()), FieldValue::fluid(after)))]);
    }
}

/// The PCT loops `after` instead of the project's, as an open edit like [`open_fluid`].
pub(super) fn open_loops(session: &mut Session, after: Vec<PctLoop>) {
    if after != session.prj.pct_loops {
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::pct_loops(session.prj.pct_loops.clone()), FieldValue::pct_loops(after)))]);
    }
}

/// Sets the field to `after` as one undo step named `command`; an edit still open is committed first.
fn step(session: &mut Session, command: &str, before: FieldValue, after: FieldValue) {
    if before == after {
        return;
    }
    if session.has_open_ops() {
        session.commit(true);
    }
    // Made from the project's own field: the op fits.
    _ = session.edit_ops(Origin::Editor, command, vec![Op::Typed(TypedOp::set_field(before, after))]);
}

/// Does what the user asked for in the pane.
pub(super) fn process_action(session: &mut Session, plugins: &Plugins, st: &mut ProcessUi, action: Action) {
    let prj = &session.prj;
    let (fluid_now, loops_now) = (prj.fluid.clone(), prj.pct_loops.clone());
    let (mut fluid, mut loops) = (fluid_now.clone(), loops_now.clone());
    match action {
        Action::AddGroup => {
            let used = |t: &str| prj.fluid.groups.iter().any(|g| g.tag == t) || prj.all_tags().iter().any(|x| x == t);
            let tag = (1..).map(|n| format!("-KH{n}")).find(|t| !used(t)).unwrap_or_default();
            fluid.groups.push(DeviceGroup { tag, ..Default::default() });
            step(session, "set_fluid_group", FieldValue::fluid(fluid_now), FieldValue::fluid(fluid));
        }
        Action::RemoveGroup(i) => {
            if i < fluid.groups.len() {
                fluid.groups.remove(i);
                step(session, "delete_fluid_group", FieldValue::fluid(fluid_now), FieldValue::fluid(fluid));
            }
        }
        Action::Synchronize => {
            // Links and function texts of the pages: the command of the plugin.
            if session.has_open_ops() {
                session.commit(true);
            }
            let ran = match plugins.command("sync_electro_fluid") {
                Some(command) => session.run_command(plugins, command, Origin::Editor, &serde_json::Map::new()),
                None => Err(tr("The plugin of process engineering is switched off").to_string()),
            };
            st.message = match ran {
                Ok(v) => tr_fmt!("{} links created, {} function texts copied", v["linked"].as_array().map_or(0, Vec::len), v["texts_copied"].as_u64().unwrap_or(0)),
                Err(e) => e,
            };
        }
        Action::AddLoop => {
            let idx = openecraft_core::index::Index::build(prj);
            let shown = process::loops(prj, &idx);
            let next = (1..).map(|n| (100 + n).to_string()).find(|n| !shown.iter().any(|l| &l.name == n)).unwrap_or_default();
            loops.push(PctLoop { name: next, ..Default::default() });
            step(session, "set_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
        Action::DefineLoop(name) => {
            loops.push(PctLoop { name, ..Default::default() });
            step(session, "set_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
        Action::RemoveLoop(name) => {
            loops.retain(|l| l.name != name);
            step(session, "delete_pct_loop", FieldValue::pct_loops(loops_now), FieldValue::pct_loops(loops));
        }
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub(super) struct ProcessOut {
    /// Show this report.
    pub report: Option<ReportId>,
    /// Select the page (index) and the element.
    pub jump: Option<(usize, u64)>,
}

/// Draws the pane.
pub(super) fn process_pane(session: &mut Session, plugins: &Plugins, st: &mut ProcessUi, ui: &mut egui::Ui) -> ProcessOut {
    let (mut jump, mut report, mut action) = (None, None, None);
    ui.scope(|ui| {
        ui.horizontal(|ui| {
            let tab = &mut st.tab;
            ui.selectable_value(tab, Tab::Hoses, tr("Hoses and pipes"));
            ui.selectable_value(tab, Tab::Groups, tr("Device groups"));
            ui.selectable_value(tab, Tab::ElectroFluid, tr("Electro-fluid"));
            ui.selectable_value(tab, Tab::Loops, tr("PCT loops (pre-planning)"));
        });
        ui.separator();
        match st.tab {
            Tab::Hoses => hoses_tab(session, ui, &mut jump, &mut report),
            Tab::Groups => groups_tab(session, ui, &mut report, &mut action),
            Tab::ElectroFluid => electro_fluid_tab(session, st, ui, &mut jump, &mut report, &mut action),
            Tab::Loops => loops_tab(session, ui, &mut jump, &mut report, &mut action),
        }
    });
    if let Some(a) = action {
        process_action(session, plugins, st, a);
    }
    ProcessOut { report, jump }
}

fn hoses_tab(session: &mut Session, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>) {
    ui.weak(tr("Wires between the ports of fluid power and P&ID symbols are hoses / pipes: their own nets, numbered with the wire numbering, listed in the hose list."));
    let mut fluid = session.prj.fluid.clone();
    let f = &mut fluid;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Default medium"));
        let mut m = Some(f.medium);
        egui::ComboBox::from_id_salt("fmedium").selected_text(f.medium.title()).show_ui(ui, |ui| {
            for x in Medium::ALL {
                ui.selectable_value(&mut m, Some(x), x.title());
            }
        });
        f.medium = m.unwrap_or_default();
        ui.label(tr("Nominal size"));
        ui.add(egui::TextEdit::singleline(&mut f.size).desired_width(70.0));
        ui.label(tr("Colour"));
        ui.add(egui::TextEdit::singleline(&mut f.color).desired_width(50.0));
        ui.label(tr("Number prefix"));
        ui.add(egui::TextEdit::singleline(&mut f.prefix).desired_width(40.0));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Operating pressure"));
        ui.add(egui::DragValue::new(&mut f.pressure).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" bar")).on_hover_text(tr("Hoses rated below it are errors; 0 = not checked"));
        ui.label(tr("Cutting allowance per end"));
        ui.add(egui::DragValue::new(&mut f.allowance).speed(1.0).range(-500.0..=500.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Added to both ends of the length for the cut length (insertion depth)"));
    });
    ui.horizontal_wrapped(|ui| {
        for (k, label) in [
            (ReportKind::HoseList, tr("📊 Hose list")),
            (ReportKind::HoseConfiguration, tr("📊 Hose configuration")),
            (ReportKind::TubingList, tr("📊 Tubing / piping list")),
            (ReportKind::FluidNetlist, tr("📊 Fluid netlist")),
        ] {
            if ui.button(label).clicked() {
                *report = Some(k.into());
            }
        }
    });
    open_fluid(session, fluid);
    ui.separator();
    ui.label(RichText::new(tr("Fluid netlist")).strong());
    let nets = fluid::fluid_nets(&session.prj, &session.analysis.open);
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("fluidnets").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Net"), tr("Hose no."), tr("Line"), tr("Medium"), tr("Nominal size"), tr("Ports")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for n in &nets {
                ui.label(&n.net);
                ui.label(&n.number);
                ui.label(n.line.title());
                ui.label(n.medium.title());
                ui.label(&n.size);
                let ports: Vec<String> = n.ports.iter().map(|p| format!("{} ({})", p.designation, p.kind.title())).collect();
                if ui.link(ports.join(", ")).clicked() {
                    *jump = n.ports.first().map(|p| (p.pin.page, session.prj.pages[p.pin.page].symbols[p.pin.sym].id));
                }
                ui.end_row();
            }
        });
    });
}

fn groups_tab(session: &mut Session, ui: &mut egui::Ui, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Plus, tr("Group")).clicked() {
            *action = Some(Action::AddGroup);
        }
        if icons::text_button(ui, Icon::Report, tr("Fluid device groups")).clicked() {
            *report = Some(ReportKind::FluidDeviceGroups.into());
        }
    });
    ui.weak(tr("Valve terminals, service units and manifolds: their fluid devices in slot order, separated by blanks."));
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("fluidgroups").striped(true).num_columns(7).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Group"), tr("Kind"), tr("Description"), tr("Places"), tr("Devices"), tr("Part"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let mut fluid = session.prj.fluid.clone();
            for (i, g) in fluid.groups.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut g.tag).desired_width(60.0));
                egui::ComboBox::from_id_salt(("gkind", i)).selected_text(g.kind.title()).show_ui(ui, |ui| {
                    for k in GroupKind::ALL {
                        ui.selectable_value(&mut g.kind, k, k.title());
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut g.description).desired_width(160.0));
                ui.add(egui::DragValue::new(&mut g.slots).range(0..=128).clamp_existing_to_range(false)).on_hover_text(tr("0 = not limited"));
                tags_edit(ui, ("gmembers", i), &mut g.members, "-QM1 -QM2", 200.0);
                ui.add(egui::TextEdit::singleline(&mut g.part).desired_width(100.0));
                if icons::button(ui, Icon::Delete, tr("Delete group")).clicked() {
                    *action = Some(Action::RemoveGroup(i));
                }
                ui.end_row();
            }
            open_fluid(session, fluid);
        });
    });
}

fn electro_fluid_tab(session: &mut Session, st: &mut ProcessUi, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Rotate, tr("Synchronize")).on_hover_text(tr("Links solenoid valves with the coil of the same number (-QM3 › -MB3) and copies function texts")).clicked() {
            *action = Some(Action::Synchronize);
        }
        if icons::text_button(ui, Icon::Report, tr("Electro-fluid cross reference")).clicked() {
            *report = Some(ReportKind::ElectroFluid.into());
        }
        if !st.message.is_empty() {
            ui.weak(&st.message);
        }
    });
    ui.weak(tr("Electrical devices that actuate or monitor a fluid device (solenoid coils, position and pressure switches); both schematics show cross references to each other."));
    let idx = openecraft_core::index::Index::build(&session.prj);
    let rows: Vec<(String, String, usize, (usize, u64))> = idx
        .sorted_tags()
        .into_iter()
        .filter_map(|t| {
            let (def, _, loc) = electrofluid::main_of(&session.prj, &idx, t).filter(|(d, _, _)| d.category == Category::Fluid)?;
            Some((t.clone(), tr(def.name).to_string(), electrofluid::solenoids(&def), (loc.page, loc.sym_id)))
        })
        .collect();
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("electrofluid").striped(true).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Fluid device"), tr("Function"), tr("Electrical devices"), tr("Status")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let mut fluid = session.prj.fluid.clone();
            for (tag, function, solenoids, target) in rows {
                if ui.link(&tag).clicked() {
                    *jump = Some(target);
                }
                ui.label(function);
                let mut els = fluid.links.get(&tag).cloned().unwrap_or_default();
                let before = els.clone();
                tags_edit(ui, ("links", &tag), &mut els, "-MB1", 160.0);
                if els != before {
                    if els.is_empty() {
                        fluid.links.remove(&tag);
                    } else {
                        fluid.links.insert(tag.clone(), els.clone());
                    }
                }
                let missing: Vec<&String> = els.iter().filter(|e| !idx.devices.contains_key(*e)).collect();
                if solenoids > 0 && els.is_empty() {
                    ui.colored_label(crate::style::warning(), tr("Solenoid not linked"));
                } else if !missing.is_empty() {
                    ui.colored_label(crate::style::warning(), tr("Not in the schematic"));
                } else if !els.is_empty() {
                    ui.colored_label(Color32::from_rgb(50, 170, 80), tr("Linked"));
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
            open_fluid(session, fluid);
        });
    });
}

fn loops_tab(session: &mut Session, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, action: &mut Option<Action>) {
    let idx = openecraft_core::index::Index::build(&session.prj);
    let loops = process::loops(&session.prj, &idx);
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Plus, tr("Loop")).clicked() {
            *action = Some(Action::AddLoop);
        }
        if icons::text_button(ui, Icon::Report, tr("PCT loop overview")).clicked() {
            *report = Some(ReportKind::PctLoops.into());
        }
    });
    ui.weak(tr("Instruments in the P&ID carry function letters and loop number in their label (TIC 101); their device tag links them with the schematic."));
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("pctloops").striped(true).num_columns(8).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("PCT loop"), tr("Description"), tr("Range"), tr("Further devices"), tr("Functions"), tr("Devices"), tr("Status"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let mut defined = session.prj.pct_loops.clone();
            for l in &loops {
                match defined.iter().position(|d| d.name == l.name) {
                    Some(i) => {
                        let d = &mut defined[i];
                        ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(60.0));
                        ui.add(egui::TextEdit::singleline(&mut d.description).desired_width(200.0));
                        ui.add(egui::TextEdit::singleline(&mut d.range).desired_width(100.0));
                        tags_edit(ui, ("ldevices", i), &mut d.devices, "-KF101", 120.0);
                    }
                    None => {
                        ui.label(&l.name);
                        if ui.button(tr("Add to the pre-planning")).clicked() {
                            *action = Some(Action::DefineLoop(l.name.clone()));
                        }
                        ui.label("");
                        ui.label("");
                    }
                }
                let funcs = l.functions.join(", ");
                if l.target.is_some() && ui.link(&funcs).clicked() {
                    *jump = l.target;
                } else if l.target.is_none() {
                    ui.weak(tr("not in the P&ID"));
                }
                let devices = l.devices.iter().map(|d| if l.missing.contains(d) { format!("{d}?") } else { d.clone() }).collect::<Vec<_>>().join(", ");
                ui.label(devices).on_hover_text(tr("? = not in the schematic yet"));
                ui.colored_label(status_color(l.status), l.status.title());
                if l.defined && icons::button(ui, Icon::Delete, tr("Delete loop")).clicked() {
                    *action = Some(Action::RemoveLoop(l.name.clone()));
                }
                ui.end_row();
            }
            open_loops(session, defined);
        });
    });
}

#[cfg(test)]
mod tests;
