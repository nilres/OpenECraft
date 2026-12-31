//! Machining pane: the sheets of an enclosure with the machine that makes each, its operations and time, what is left
//! out or assumed and why, the programs to save, and the machines with their tools. Every change runs a command of
//! the plugin of the panel production.

use super::plugins_ui::run_named;
use crate::session::Session;
use egui::{DragValue, RichText};
use openecraft_api::params::Args;
use openecraft_api::Plugins;
use openecraft_core::manufacturing::machines::{self, Dialect, Exception, Machine, MachineKind, Tool, ToolKind};
use openecraft_core::manufacturing::machines::ToolExt;
use openecraft_core::manufacturing::strategy::NextTool;
use openecraft_core::manufacturing::{handoff, machine_file, post, program_names, strategy, template, Method, Strategy};
use openecraft_core::model::Project;
use openecraft_core::panel::Face;
use openecraft_core::production::nc_dxf::{self, NcDxf, ThreadCircle};
use openecraft_core::production::{self, SheetExt};
use openecraft_core::zip::ZipWriter;
use openecraft_harness_formats::wire_record::{self, Removal};
use openecraft_i18n::{lang, tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::ui_kit;
use serde_json::{json, Value};
use std::rc::Rc;

/// What the sheets are made of: the state of the project (`Prj::generation`), the enclosure and the language.
pub type MadeOf = (u64, usize, Lang);

#[derive(Default)]
pub struct MachiningUi {
    pub open: bool,
    /// The enclosure shown, by name; empty: the one of the panel layout.
    pub enclosure: String,
    /// The machine shown, by id; empty: the one of the sheets.
    pub machine: String,
    /// The machine as it is being edited, not in the project yet.
    pub draft: Option<Machine>,
    /// The draft came from a file.
    pub loaded: bool,
    /// The strategy while a number of it is dragged or typed.
    pub numbers: Option<Strategy>,
    /// The settings of the NC data as they are being edited, not in the project yet.
    pub nc: Option<NcDxf>,
    /// The sheets as they were last planned, and what of.
    pub sheets: Option<(MadeOf, Rc<Vec<SheetRow>>)>,
    /// The wires as they were last counted, and what of: the state of the project and its analysis.
    pub wires: Option<((u64, u64), WireCounts)>,
    /// The row of [`WIRE_LISTS`] saved.
    pub wire_list: usize,
}

/// The lists for wire machines the pane saves (their exporters).
pub const WIRE_LISTS: [&str; 4] = ["harness_processing", "wire_komax", "wire_schleuniger", "wire_rittal"];

/// How the wires stand to what the wire machines got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WireCounts {
    pub new: usize,
    pub changed: usize,
    pub exported: usize,
    /// Exported wires to be taken out: deleted or changed.
    pub removals: usize,
}

/// A sheet of the enclosure as its machine makes it.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRow {
    pub title: String,
    /// Key of the face the machine is chosen for: the leaves of a door share theirs. None for a mounting plane, which
    /// is made on the sheet machine.
    pub face: Option<&'static str>,
    pub machine: String,
    pub operations: usize,
    pub time: f32,
    /// What the machine cannot make, with the reason.
    pub problems: Vec<String>,
    pub assumed: Vec<String>,
    pub left_out: Vec<String>,
    /// The holes made with a tool of another size.
    pub other_size: Vec<String>,
    /// Holding tabs left in the milled cutouts.
    pub tabs: usize,
    /// Name and content of the program; none for a sheet without machining.
    pub program: Option<(String, String)>,
    /// The one that mills what stays of the holding tabs, when the strategy asks for it.
    pub rework: Option<(String, String)>,
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct MachiningOut {
    /// A file to save: its name, its extension and its content.
    pub save: Option<(String, String, Vec<u8>)>,
    /// Once the file is saved, its wires are recorded as exported ([`record_wires`]).
    pub record_wires: bool,
    /// The file of a machine is to be chosen and given to [`load_machine`].
    pub load_machine: bool,
    /// What was done, to tell the user.
    pub note: Option<String>,
    /// What a command refused.
    pub error: Option<String>,
}

/// The sheets of an enclosure that have something to make or something left out.
pub fn sheet_rows(prj: &Project, enc: usize) -> Vec<SheetRow> {
    let e = &prj.layout.enclosures[enc];
    let mf = &prj.layout.manufacturing;
    production::sheets(e)
        .into_iter()
        .filter_map(|sheet| {
            let id = mf.machine_of(sheet.face).to_string();
            let mut row = SheetRow { title: sheet.title(e), face: Some(sheet.face.key()).filter(|k| Face::from_key(k).is_some()), machine: id.clone(), operations: 0, time: 0.0, problems: Vec::new(), assumed: Vec::new(), left_out: Vec::new(), other_size: Vec::new(), tabs: 0, program: None, rework: None };
            match machines::get(prj, &id) {
                Ok(m) => {
                    let plan = strategy::plan(prj, enc, sheet, &m, &mf.strategy);
                    if plan.ops.is_empty() && plan.left_out.is_empty() && plan.problems.is_empty() {
                        return None;
                    }
                    if !plan.ops.is_empty() {
                        row.program = Some((post::file_name(&plan, &m), post::program(&plan, &m)));
                        let rework = plan.rework(&m, &mf.strategy.rework_suffix).filter(|_| mf.strategy.rework);
                        row.problems.extend(rework.iter().flat_map(|r| r.problems.clone()));
                        row.rework = rework.map(|r| (post::file_name(&r, &m), post::program(&r, &m)));
                    }
                    (row.operations, row.time, row.tabs) = (plan.ops.len(), plan.time, plan.tabs());
                    row.problems.extend(plan.problems);
                    (row.assumed, row.left_out, row.other_size) = ( plan.assumed, plan.left_out, plan.other_size);
                }
                Err(e) => row.problems.push(e),
            }
            Some(row)
        })
        .collect()
}

/// All programs of an enclosure (its sheets and its copper bars) in one ZIP file: its name and content.
pub fn programs_zip(prj: &Project, enc: usize) -> Result<(String, Vec<u8>), String> {
    let name = &prj.layout.enclosures[enc].name;
    let list = handoff::programs(prj, enc)?;
    if list.is_empty() {
        return Err(tr_fmt!("{} has nothing to manufacture", name));
    }
    // Without a date: the same programs give the same file.
    let mut zip = ZipWriter::new("");
    for p in &list {
        zip.add(&p.name, p.content.as_bytes());
    }
    Ok((format!("{}_programs.zip", openecraft_core::manufacturing::file_stem(name)), zip.finish()))
}

/// The file of the exporter `name` with the arguments `args`: its name, extension and content.
fn exported(session: &Session, plugins: &Plugins, name: &str, args: Value) -> Result<(String, String, Vec<u8>), String> {
    let e = plugins.exporter(name).ok_or_else(|| tr_fmt!("Unknown export: {}", name))?;
    let file = (e.run)(&session.prj, &session.analysis, &Args(&args.as_object().cloned().unwrap_or_default()))?;
    let ext = ["xml", "zip", "json"].into_iter().find(|x| *x == e.extension).unwrap_or("csv");
    Ok((format!("{name}.{ext}"), ext.into(), file.into_bytes()))
}

/// Records the wires just saved as given to the machine, as one step.
pub fn record_wires(session: &mut Session, plugins: &Plugins) -> Result<String, String> {
    let v = run_named(session, plugins, "mark_wires_exported", json!({ "source": "all", "date": openecraft_ui::io::today() }))?;
    Ok(tr_fmt!("{} wires recorded as exported", v["marked"].as_u64().unwrap_or(0)))
}

/// The wires for the wire machines: what is new or changed, and what is to be taken out.
fn wires_card(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, st: &mut MachiningUi, out: &mut MachiningOut, commands: &mut Vec<(&'static str, Value)>) {
    ui_kit::card_header(ui, tr("Wires for wire machines"));
    // Not before every wire is routed: one without its length yet would be missing in the list, but recorded.
    let current = session.analysis_current() && !session.analysis.routes_pending;
    let made_of = (session.prj.generation(), session.analysis.id);
    if current && st.wires.is_none_or(|(m, _)| m != made_of) {
        let counts = wire_record::status(&session.prj, &session.analysis)
            .map(|s| WireCounts { new: s.new, changed: s.changed, exported: s.exported, removals: s.removals.iter().filter(|r| r.1 != Removal::NotRouted).count() })
            .unwrap_or_default();
        st.wires = Some((made_of, counts));
    }
    let n = st.wires.map(|w| w.1).unwrap_or_default();
    if !current {
        ui.weak(tr("Calculating …"));
    }
    ui.label(tr_fmt!("{} new, {} changed, {} exported and unchanged", n.new, n.changed, n.exported));
    ui.add_enabled_ui(current, |ui| {
        ui.horizontal_wrapped(|ui| {
            let title = |name: &str| plugins.exporter(name).map_or_else(|| name.to_string(), |e| openecraft_api::params::text(&e.title).to_string());
            egui::ComboBox::from_id_salt("machining_wire_list").selected_text(title(WIRE_LISTS[st.wire_list])).show_ui(ui, |ui| {
                for (i, name) in WIRE_LISTS.iter().enumerate() {
                    ui.selectable_value(&mut st.wire_list, i, title(name));
                }
            });
            if ui.add_enabled(n.new + n.changed > 0, egui::Button::new(tr("Save new wires…"))).on_hover_text(tr("Only the wires that are new or changed since the last list, of all harnesses and enclosures; once saved they are recorded as exported")).clicked() {
                match exported(session, plugins, WIRE_LISTS[st.wire_list], json!({ "source": "all", "scope": "new" })) {
                    Ok(file) => (out.save, out.record_wires) = (Some(file), true),
                    Err(e) => out.error = Some(e),
                }
            }
        });
        if n.removals > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().warn_fg_color, tr_fmt!("{} exported wires were deleted or changed", n.removals));
                if ui.button(tr("Save removal list…")).clicked() {
                    match exported(session, plugins, "wire_removals", json!({})) {
                        Ok(file) => out.save = Some(file),
                        Err(e) => out.error = Some(e),
                    }
                }
                if ui.button(tr("Taken out")).on_hover_text(tr("The workshop has taken these wires out: they leave the removal list")).clicked() {
                    commands.push(("forget_exported_wires", json!({})));
                }
            });
        }
    });
}

fn kind_title(k: MachineKind) -> &'static str {
    match k {
        MachineKind::Machining => tr("Drilling and milling"),
        MachineKind::Punching => tr("Punching"),
        MachineKind::Busbar => tr("Copper bars"),
    }
}

fn dialect_title(d: Dialect) -> &'static str {
    match d {
        Dialect::Iso => tr("ISO G-code"),
        Dialect::Heidenhain => "Heidenhain",
        Dialect::Punch => tr("Punching code"),
        Dialect::Csv => "CSV",
        Dialect::Template => tr("Own template"),
    }
}

fn tool_title(k: ToolKind) -> &'static str {
    match k {
        ToolKind::Drill => tr("Drill"),
        ToolKind::Tap => tr("Tap"),
        ToolKind::Mill => tr("End mill"),
        ToolKind::PunchRound => tr("Round punch"),
        ToolKind::PunchRect => tr("Rectangular punch"),
    }
}

/// The arguments of `set_cnc_machine` that store `m`.
pub fn machine_args(m: &Machine) -> Value {
    json!({
        "id": m.id, "name": m.name, "kind": m.kind.key(), "dialect": m.dialect.key(), "tools": machines::tools_text(&m.tools), "exceptions": machines::exceptions_text(&m.exceptions), "template": m.template, "program_name": m.program_name,
        "area_x": m.area.0, "area_y": m.area.1, "max_thickness": m.max_thickness, "rapid": m.rapid, "feed": m.feed,
        "hit_time": m.hit_time, "tool_change": m.tool_change, "time_factor": m.time_factor,
    })
}

/// Why the machine cannot be stored as it is edited.
pub fn machine_problem(m: &Machine) -> Option<String> {
    machine_file::check(m).err()
}

/// Shows the machine of a file as a draft, in the project once it is applied: what to tell the user, if anything.
pub fn load_machine(st: &mut MachiningUi, prj: &Project, text: &str) -> Result<Option<String>, String> {
    if st.draft.is_some() {
        return Err(tr("Apply or discard the changes of the machine first").to_string());
    }
    let machine_file::Read { machine, unknown } = machine_file::read(text)?;
    st.machine = machine.id.clone();
    if machines::find(prj, &machine.id).is_some_and(|m| m == machine) {
        return Ok(Some(tr_fmt!("{} is in the project already as the file has it", machine.name)));
    }
    st.draft = Some(machine);
    st.loaded = true;
    Ok((!unknown.is_empty()).then(|| tr_fmt!("The file has settings this version does not know, they are left out: {}", unknown.join(", "))))
}

/// An id no machine has yet, made from `id`.
fn free_id(all: &[Machine], id: &str) -> String {
    (2..).map(|n| format!("{id}_{n}")).find(|new| all.iter().all(|m| m.id != *new)).unwrap_or_default()
}

fn mm(ui: &mut egui::Ui, v: &mut f32) -> egui::Response {
    ui.add(DragValue::new(v).speed(0.1).range(0.0..=100_000.0).clamp_existing_to_range(false).max_decimals(2).suffix(" mm"))
}

/// Draws the pane; `current` is the enclosure of the panel layout.
pub fn machining_pane(session: &mut Session, plugins: &Plugins, st: &mut MachiningUi, current: usize, ui: &mut egui::Ui) -> MachiningOut {
    let mut out = MachiningOut::default();
    let mut commands: Vec<(&'static str, Value)> = Vec::new();
    let cabinets: Vec<usize> = (0..session.prj.layout.enclosures.len()).filter(|&i| !session.prj.layout.enclosures[i].is_room()).collect();
    let named = cabinets.iter().copied().find(|&i| session.prj.layout.enclosures[i].name == st.enclosure);
    let Some(enc) = named.or_else(|| cabinets.iter().copied().find(|&i| i == current)).or(cabinets.first().copied()) else {
        ui.weak(tr("No enclosure in the panel layout yet."));
        return out;
    };
    let key = (session.prj.generation(), enc, lang());
    if st.sheets.as_ref().is_none_or(|(k, _)| *k != key) {
        st.sheets = Some((key, Rc::new(sheet_rows(&session.prj, enc))));
    }
    let rows = st.sheets.as_ref().map(|(_, r)| r.clone()).unwrap_or_default();
    let all = machines::all(&session.prj);
    let on = ["machining_strategy", "nc_dxf_settings", "set_cnc_machine", "manufacturing_handoff", "mark_wires_exported", "forget_exported_wires"].iter().all(|c| plugins.command(c).is_some());
    let prj = &session.prj;
    let name = prj.layout.enclosures[enc].name.clone();
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Enclosure"));
            egui::ComboBox::from_id_salt("machining_enclosure").selected_text(&name).show_ui(ui, |ui| {
                for &i in &cabinets {
                    let n = &prj.layout.enclosures[i].name;
                    if ui.selectable_label(i == enc, n).clicked() {
                        st.enclosure = n.clone();
                    }
                }
            });
            ui.separator();
            if icons::text_button(ui, Icon::Download, tr("Save programs…")).on_hover_text(tr("All programs of the enclosure, also those of its copper bars, in one ZIP file")).clicked() {
                match programs_zip(prj, enc) {
                    Ok((file, zip)) => out.save = Some((file, "zip".into(), zip)),
                    Err(e) => out.error = Some(e),
                }
            }
            if ui.add_enabled(on, egui::Button::new(tr("Hand off as a job"))).on_hover_text(tr("Records the programs as they are now as a job of the production; the check reports programs that change afterwards")).clicked() {
                commands.push(("manufacturing_handoff", json!({ "enclosure": name, "date": openecraft_ui::io::today() })));
            }
        });
        if !on {
            ui.weak(tr("The plugin Panel manufacturing is switched off"));
        }
    });
    egui::ScrollArea::vertical().id_salt("machining_pane").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_enabled_ui(on, |ui| {
            ui_kit::card(ui, |ui| sheets_table(ui, &rows, &all, &mut out, &mut commands));
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| left_out(ui, &rows));
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| wires_card(ui, session, plugins, st, &mut out, &mut commands));
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| strategy_row(ui, &prj.layout.manufacturing.strategy, &mut st.numbers, &mut commands));
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| nc_card(ui, session, plugins, &name, &mut st.nc, &mut out, &mut commands));
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| machine_editor(ui, session, plugins, &all, st, &rows, &mut out, &mut commands));
        });
    });
    for (command, args) in commands {
        match run_named(session, plugins, command, args) {
            Ok(v) if command == "manufacturing_handoff" => out.note = v["job"].as_str().map(|job| tr_fmt!("Handed off as job {}", job)),
            // Stored: shown as the project has it.
            Ok(_) if command == "set_cnc_machine" => st.draft = None,
            Ok(_) if command == "nc_dxf_settings" => st.nc = None,
            Ok(_) => {}
            Err(e) => out.error = Some(e),
        }
    }
    out
}

fn sheets_table(ui: &mut egui::Ui, rows: &[SheetRow], all: &[Machine], out: &mut MachiningOut, commands: &mut Vec<(&'static str, Value)>) {
    ui_kit::card_header(ui, tr("Machined faces"));
    if rows.is_empty() {
        ui.weak(tr("Nothing to machine: no item of the enclosure needs a hole or a cutout."));
        return;
    }
    egui::ScrollArea::horizontal().id_salt("machining_sheets_scroll").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("machining_sheets").striped(true).num_columns(6).spacing([12.0, 4.0]).show(ui, |ui| {
            for h in [tr("Face"), tr("Machine"), tr("Operations"), tr("Time"), tr("Problems"), tr("Program")] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, r) in rows.iter().enumerate() {
                let menu = row_menu::begin(ui, ("machined face", &r.title));
                ui.label(&r.title);
                let shown = all.iter().find(|m| m.id == r.machine).map_or(r.machine.as_str(), |m| m.name.as_str());
                match r.face {
                    Some(face) => {
                        egui::ComboBox::from_id_salt(("machining_machine", i)).selected_text(shown).show_ui(ui, |ui| {
                            for m in all.iter().filter(|m| m.kind != MachineKind::Busbar) {
                                if ui.selectable_label(m.id == r.machine, m.name.as_str()).clicked() && m.id != r.machine {
                                    commands.push(("machining_strategy", json!({ "face": face, "machine": m.id })));
                                }
                            }
                        });
                    }
                    None => {
                        ui.label(shown);
                    }
                }
                ui.label(r.operations.to_string());
                ui.label(if r.operations > 0 { strategy::duration(r.time) } else { "–".into() });
                if r.problems.is_empty() {
                    ui.label("–");
                } else {
                    ui.colored_label(ui.visuals().warn_fg_color, r.problems.len().to_string()).on_hover_text(r.problems.join("\n"));
                }
                if r.program.is_none() {
                    ui.label("–");
                }
                ui.horizontal(|ui| {
                    for ((file, content), tip) in r.program.iter().map(|p| (p, tr("Save this program"))).chain(r.rework.iter().map(|p| (p, tr("Save the program that mills the holding tabs away once the pieces are broken out")))) {
                        if ui.link(file).on_hover_text(tip).offered(tip).clicked() {
                            let ext = file.rsplit('.').next().unwrap_or_default();
                            out.save = Some((file.clone(), ext.into(), content.clone().into_bytes()));
                        }
                    }
                });
                ui.end_row();
                menu.end(ui);
            }
        });
    });
}

/// What is not made, or made by assumption, with the reason.
fn left_out(ui: &mut egui::Ui, rows: &[SheetRow]) {
    ui_kit::card_header(ui, tr("Left out or assumed"));
    let mut any = false;
    for r in rows {
        for p in &r.problems {
            any = true;
            ui.label(format!("{}: {p}", r.title));
        }
        for (items, why) in [(&r.assumed, tr("no drilling data, holes or cutouts are assumed")), (&r.left_out, tr("not machined, switched off at the item")), (&r.other_size, tr("made with a tool of another size"))] {
            if !items.is_empty() {
                any = true;
                ui.label(format!("{}: {} – {why}", r.title, items.join(", ")));
            }
        }
        if r.tabs > 0 {
            any = true;
            ui.label(tr_fmt!("{}: {} holding tabs are left in the cutouts, to be removed by hand", r.title, r.tabs));
            if let Some((file, _)) = &r.rework {
                ui.colored_label(ui.visuals().warn_fg_color, format!("{file}: {}", tr("Cuts the holding tabs away: a piece that is still in the sheet comes loose, break it out or hold it first")));
            }
        }
    }
    if !any {
        ui.weak(tr("Nothing: every hole and cutout is made as its part says."));
    }
}

fn strategy_row(ui: &mut egui::Ui, now: &Strategy, numbers: &mut Option<Strategy>, commands: &mut Vec<(&'static str, Value)>) {
    ui_kit::card_header(ui, tr("Machining strategy"));
    ui.horizontal_wrapped(|ui| {
        let mut set = |args: Value| commands.push(("machining_strategy", args));
        ui.label(tr("Cutouts"));
        let title = |m: Method| if m == Method::Auto { tr("Punch of the size, else contour") } else { tr("Always the contour") };
        egui::ComboBox::from_id_salt("machining_cutouts").selected_text(title(now.cutouts)).show_ui(ui, |ui| {
            for m in [Method::Auto, Method::Contour] {
                if ui.selectable_label(m == now.cutouts, title(m)).clicked() && m != now.cutouts {
                    set(json!({ "cutouts": m.key() }));
                }
            }
        });
        let (mut tap, mut optimize) = (now.tap, now.optimize);
        if ui.checkbox(&mut tap, tr("Cut threads on the machine")).changed() {
            set(json!({ "tap": tap }));
        }
        if ui.checkbox(&mut optimize, tr("Shortest path between the hits of a tool")).changed() {
            set(json!({ "optimize": optimize }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        let mut s = numbers.clone().unwrap_or_else(|| now.clone());
        ui.label(tr("Larger round holes are milled, mm"));
        let a = mm(ui, &mut s.drill_max);
        ui.label(tr("Largest difference between hole and tool, mm"));
        let b = ui.add(DragValue::new(&mut s.tolerance).speed(0.01).range(0.0..=5.0).clamp_existing_to_range(false).max_decimals(2).suffix(" mm"));
        ui.label(tr("Holes without a tool of their size"));
        let title = |n: NextTool| match n {
            NextTool::None => tr("Mill, nibble or by hand"),
            NextTool::Smaller => tr("Next smaller tool"),
            NextTool::Bigger => tr("Next bigger tool"),
        };
        egui::ComboBox::from_id_salt("machining_next_tool").selected_text(title(now.next_tool)).show_ui(ui, |ui| {
            for n in NextTool::ALL {
                if ui.selectable_label(n == now.next_tool, title(n)).clicked() && n != now.next_tool {
                    commands.push(("machining_strategy", json!({ "next_tool": n.key() })));
                }
            }
        })
        .response
        .on_hover_text(tr("Only plain holes: a thread keeps its tap drill, a cutout its size"));
        let limit = DragValue::new(&mut s.next_limit).speed(0.01).range(0.0..=5.0).clamp_existing_to_range(false).max_decimals(2).prefix("± ").suffix(" mm");
        let c = ui.add_enabled(now.next_tool != NextTool::None, limit).on_hover_text(tr("Largest difference of the next tool from the hole, mm"));
        ui.label(tr("Holding tabs"));
        let d = mm(ui, &mut s.tab_width).on_hover_text(tr("Width of the holding tabs that keep the piece of a milled cutout in the sheet, mm; 0: none"));
        ui.label(tr("One, two and three per edge from"));
        let [e, f, g] = &mut s.tabs_from;
        let [e, f, g] = [
            (e, tr("Length from which an edge of a cutout gets one holding tab, mm")),
            (f, tr("Length from which an edge of a cutout gets two holding tabs, mm")),
            (g, tr("Length from which an edge of a cutout gets three holding tabs, mm")),
        ]
        .map(|(v, hint)| ui.add_enabled_ui(now.tab_width > 0.0, |ui| mm(ui, v)).inner.on_hover_text(hint));
        let mut rework = now.rework;
        if ui.add_enabled(now.tab_width > 0.0, egui::Checkbox::new(&mut rework, tr("Rework program"))).on_hover_text(tr("A second program for each one that leaves holding tabs: it mills what stays of them once the pieces are broken out")).changed() {
            commands.push(("machining_strategy", json!({ "rework": rework })));
        }
        let end = egui::TextEdit::singleline(&mut s.rework_suffix).desired_width(70.0);
        let h = ui.add_enabled(now.tab_width > 0.0 && rework, end).on_hover_text(tr("What the name of that second program ends with, e.g. _rework"));
        let fields = [a, b, c, d, e, f, g, h];
        // A number is one step when it is let go or left, not one per pixel.
        if fields.iter().any(|r| r.drag_stopped() || r.lost_focus()) {
            let stored = |s: &Strategy| (s.drill_max, s.tolerance, s.next_limit, s.tab_width, s.tabs_from, s.rework_suffix.clone());
            if stored(&s) != stored(now) {
                let [one, two, three] = s.tabs_from;
                commands.push(("machining_strategy", json!({ "drill_max": s.drill_max, "tolerance": s.tolerance, "next_limit": s.next_limit, "tab_width": s.tab_width, "one_tab_from": one, "two_tabs_from": two, "three_tabs_from": three, "rework_suffix": s.rework_suffix })));
            }
            *numbers = None;
        } else if fields.iter().any(|r| r.changed()) {
            *numbers = Some(s);
        }
    });
}

/// The arguments of `nc_dxf_settings` that store `s`.
pub fn nc_args(s: &NcDxf) -> Value {
    let mut v = json!({ "limit_diameter": s.limit_diameter, "thread_circle": s.thread_circle.key(), "file_name": s.file_name });
    for ((key, _, _), layer) in nc_dxf::LAYERS.iter().zip(nc_dxf::layers_of(s)) {
        v[format!("{key}_layer")] = layer.name.clone().into();
        v[format!("{key}_color")] = layer.color.into();
    }
    v
}

fn circle_title(c: ThreadCircle) -> &'static str {
    match c {
        ThreadCircle::Both => tr("Tap drill and nominal diameter"),
        ThreadCircle::Core => tr("Tap drill only"),
        ThreadCircle::Nominal => tr("Nominal diameter only"),
    }
}

/// How the sheets are written as DXF and DWG for machines that take a drawing.
fn nc_card(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, enclosure: &str, draft: &mut Option<NcDxf>, out: &mut MachiningOut, commands: &mut Vec<(&'static str, Value)>) {
    ui_kit::card_header(ui, tr("NC data as DXF and DWG"));
    let stored = &session.prj.layout.manufacturing.nc_dxf;
    let mut s = draft.clone().unwrap_or_else(|| stored.clone());
    ui.horizontal_wrapped(|ui| {
        if draft.is_some() {
            let problem = nc_dxf::check(&s).err();
            if ui.add_enabled(problem.is_none(), egui::Button::new(tr("Apply"))).clicked() {
                commands.push(("nc_dxf_settings", nc_args(&s)));
            }
            if ui.button(tr("Discard changes")).clicked() {
                s = stored.clone();
            }
            if let Some(p) = problem {
                ui.colored_label(ui.visuals().warn_fg_color, p);
            }
            return;
        }
        for (label, files) in [(tr("Save all sheets as DXF…"), "dxf"), (tr("Save all sheets as DWG…"), "dwg")] {
            if icons::text_button(ui, Icon::Download, label).on_hover_text(tr("Every sheet of the enclosure with a hole or a cutout, in one ZIP file")).clicked() {
                match exported(session, plugins, "nc_zip", json!({ "enclosure": enclosure, "files": files })) {
                    Ok(file) => out.save = Some(file),
                    Err(e) => out.error = Some(e),
                }
            }
        }
        if !stored.is_default() && ui.button(tr("Default settings")).clicked() {
            commands.push(("nc_dxf_settings", json!({ "reset": true })));
        }
    });
    egui::Grid::new("machining_nc_layers").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
        for h in [tr("Kind"), tr("Layer"), tr("Colour")] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for ((_, title, known), layer) in nc_dxf::LAYERS.iter().zip(nc_dxf::layers_mut(&mut s)) {
            ui.label(tr(title));
            let list: Vec<String> = known.iter().map(|k| format!("{{{k}}}")).collect();
            ui.text_edit_singleline(&mut layer.name).on_hover_text(tr_fmt!("Placeholders: {}", list.join(", ")));
            ui.add(DragValue::new(&mut layer.color).range(1..=255).clamp_existing_to_range(false)).on_hover_text(tr("AutoCAD colour index, 1 to 255"));
            ui.end_row();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Limit diameter")).on_hover_text(tr("Round holes and cutouts up to this diameter are written as holes, larger ones as cutouts; 0: each as it is defined. A tapped hole is always a hole."));
        mm(ui, &mut s.limit_diameter);
        ui.label(tr("Tapped holes"));
        egui::ComboBox::from_id_salt("machining_nc_threads").selected_text(circle_title(s.thread_circle)).show_ui(ui, |ui| {
            for c in ThreadCircle::ALL {
                ui.selectable_value(&mut s.thread_circle, c, circle_title(c));
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("File name"));
        ui.text_edit_singleline(&mut s.file_name).on_hover_text(tr_fmt!("Placeholders: {}", "{project}, {enclosure}, {face}"));
    });
    *draft = (s != *stored).then_some(s);
}

#[allow(clippy::too_many_arguments)]
fn machine_editor(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, all: &[Machine], st: &mut MachiningUi, rows: &[SheetRow], out: &mut MachiningOut, commands: &mut Vec<(&'static str, Value)>) {
    let prj = &session.prj;
    ui_kit::card_header(ui, tr("Machines and tools"));
    if !all.iter().any(|m| m.id == st.machine) && st.draft.is_none() {
        st.machine = rows.first().map_or(prj.layout.manufacturing.sheet_machine.clone(), |r| r.machine.clone());
    }
    let stored = all.iter().find(|m| m.id == st.machine);
    let Some(mut m) = st.draft.clone().or_else(|| stored.cloned()) else { return };
    let editing = st.draft.is_some();
    st.loaded &= editing;
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(!editing, |ui| {
            egui::ComboBox::from_id_salt("machining_edit").selected_text(m.name.as_str()).show_ui(ui, |ui| {
                for x in all {
                    if ui.selectable_label(x.id == st.machine, x.name.as_str()).clicked() {
                        st.machine = x.id.clone();
                    }
                }
            });
            if icons::text_button(ui, Icon::Plus, tr("Copy as a new machine")).clicked() {
                let id = free_id(all, &m.id);
                st.machine = id.clone();
                st.draft = Some(Machine { name: tr_fmt!("{} (copy)", m.name), id, ..m.clone() });
            }
            // A machine of the project: gone, or as the built-in one of its id again.
            if prj.layout.manufacturing.machines.iter().any(|x| x.id == m.id) && icons::text_button(ui, Icon::Delete, tr("Remove from the project")).on_hover_text(tr("A built-in machine is as it was again")).clicked() {
                commands.push(("set_cnc_machine", json!({ "id": m.id, "remove": true })));
            }
            if icons::text_button(ui, Icon::Download, tr("Save machine…")).on_hover_text(tr("The machine with its tools, exceptions and program format as a file for other projects")).clicked() {
                match exported(session, plugins, "cnc_machine", json!({ "machine": m.id })) {
                    Ok((_, ext, content)) => out.save = Some((format!("{}.{ext}", machine_file::file_name(&m)), ext, content)),
                    Err(e) => out.error = Some(e),
                }
            }
            if icons::text_button(ui, Icon::Upload, tr("Load machine…")).on_hover_text(tr("A machine saved from another project")).clicked() {
                out.load_machine = true;
            }
        });
        if editing {
            let problem = machine_problem(&m);
            if ui.add_enabled(problem.is_none(), egui::Button::new(tr("Apply"))).clicked() {
                commands.push(("set_cnc_machine", machine_args(&m)));
            }
            if ui.button(tr("Discard changes")).clicked() {
                st.draft = None;
            }
            if let Some(p) = problem {
                ui.colored_label(ui.visuals().warn_fg_color, p);
            }
            if let Some(there) = stored.filter(|_| st.loaded && st.draft.is_some()) {
                ui.label(tr_fmt!("Replaces {} of the project", there.name));
                if ui.button(tr("Add as a new machine")).clicked() {
                    m.id = free_id(all, &m.id);
                    st.machine = m.id.clone();
                    st.draft = Some(m.clone());
                }
            }
        }
    });
    if editing != st.draft.is_some() {
        return;
    }
    let before = m.clone();
    egui::Grid::new("machining_data").num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut m.name);
        ui.label(tr("Kind"));
        egui::ComboBox::from_id_salt("machining_kind").selected_text(kind_title(m.kind)).show_ui(ui, |ui| {
            for k in [MachineKind::Machining, MachineKind::Punching, MachineKind::Busbar] {
                ui.selectable_value(&mut m.kind, k, kind_title(k));
            }
        });
        ui.end_row();
        ui.label(tr("Program format"));
        egui::ComboBox::from_id_salt("machining_dialect").selected_text(dialect_title(m.dialect)).show_ui(ui, |ui| {
            for d in Dialect::ALL {
                ui.selectable_value(&mut m.dialect, d, dialect_title(d));
            }
        });
        ui.label(tr("Working area"));
        ui.horizontal(|ui| {
            mm(ui, &mut m.area.0);
            ui.label("×");
            mm(ui, &mut m.area.1);
        });
        ui.end_row();
        ui.label(tr("Thickest sheet or bar, mm"));
        mm(ui, &mut m.max_thickness);
        ui.label(tr("Names of the programs"));
        let list = program_names::PLACEHOLDERS.map(|k| format!("{{{k}}}")).join(", ");
        ui.add(egui::TextEdit::singleline(&mut m.program_name).hint_text(program_names::DEFAULT)).on_hover_text(tr_fmt!("Placeholders: {}", list));
        ui.end_row();
    });
    if m.dialect == Dialect::Template {
        if m.template.trim().is_empty() {
            m.template = template::EXAMPLE.into();
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new(tr("Program format template")).id_salt("machining_template").show(ui, |ui| {
            ui.weak(tr("Settings, then a section of lines for every step of a program. The names in braces are replaced; in capitals the text is too."));
            ui.add(egui::TextEdit::multiline(&mut m.template).code_editor().desired_width(f32::INFINITY).desired_rows(12));
            egui::CollapsingHeader::new(tr("Sections and placeholders")).id_salt("machining_sections").show(ui, |ui| {
                for (name, own) in template::SECTIONS {
                    let list: Vec<&str> = own.iter().chain([&template::SHEET]).flat_map(|k| k.iter().copied()).collect();
                    ui.label(format!("[{name}]  {}", list.join(", ")));
                }
            });
        });
    }
    ui.add_space(4.0);
    tools_table(ui, &mut m);
    if m.kind != MachineKind::Busbar {
        ui.add_space(4.0);
        exceptions_table(ui, &mut m);
    }
    if m != before {
        st.draft = Some(m);
    }
}

/// The diameters the machine makes with a tool of another size.
fn exceptions_table(ui: &mut egui::Ui, m: &mut Machine) {
    ui.label(RichText::new(tr("Exceptions")).strong()).on_hover_text(tr("Round holes and cutouts of this diameter are made with this drill or round punch, whatever its size"));
    let mut remove = None;
    let tools: Vec<Tool> = m.tools.iter().filter(|t| matches!(t.kind, ToolKind::Drill | ToolKind::PunchRound)).cloned().collect();
    let shown = |n: u32| tool_name(&tools, n);
    egui::Grid::new("machining_exceptions").striped(true).num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
        for (i, x) in m.exceptions.iter_mut().enumerate() {
            mm(ui, &mut x.diameter);
            egui::ComboBox::from_id_salt(("machining_exception", i)).selected_text(shown(x.tool)).show_ui(ui, |ui| {
                for t in &tools {
                    ui.selectable_value(&mut x.tool, t.number, shown(t.number));
                }
            });
            if icons::button(ui, Icon::Delete, tr("Remove the exception")).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        m.exceptions.remove(i);
    }
    if let Some(t) = tools.first().filter(|_| icons::text_button(ui, Icon::Plus, tr("New exception")).clicked()) {
        // A size that has none yet.
        let size = (1..).map(|k| k as f32 / 10.0 + t.diameter).find(|s| m.exceptions.iter().all(|x| (x.diameter - s).abs() > 0.05)).unwrap_or(t.diameter);
        m.exceptions.push(Exception { diameter: size, tool: t.number });
    }
}

fn tool_name(tools: &[Tool], number: u32) -> String {
    tools.iter().find(|t| t.number == number).map_or_else(|| format!("T{number}"), |t| format!("T{number} {}", t.name()))
}

fn tools_table(ui: &mut egui::Ui, m: &mut Machine) {
    let mut remove = None;
    egui::Grid::new("machining_tools").striped(true).num_columns(5).spacing([12.0, 4.0]).show(ui, |ui| {
        for h in [tr("Number"), tr("Kind"), tr("Diameter"), tr("Height"), ""] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for (i, t) in m.tools.iter_mut().enumerate() {
            ui.add(DragValue::new(&mut t.number).range(1..=9999).clamp_existing_to_range(false).prefix("T"));
            egui::ComboBox::from_id_salt(("machining_tool", i)).selected_text(tool_title(t.kind)).show_ui(ui, |ui| {
                for k in [ToolKind::Drill, ToolKind::Tap, ToolKind::Mill, ToolKind::PunchRound, ToolKind::PunchRect] {
                    if ui.selectable_value(&mut t.kind, k, tool_title(k)).clicked() && k == ToolKind::PunchRect && t.height <= 0.0 {
                        t.height = t.diameter;
                    }
                }
            });
            mm(ui, &mut t.diameter);
            if t.kind == ToolKind::PunchRect {
                mm(ui, &mut t.height);
            } else {
                t.height = 0.0;
                ui.label("–");
            }
            if icons::button(ui, Icon::Delete, tr("Remove the tool")).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        m.tools.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("New tool")).clicked() {
        let number = m.tools.iter().map(|t| t.number).max().unwrap_or(0) + 1;
        let kind = if m.kind == MachineKind::Machining { ToolKind::Drill } else { ToolKind::PunchRound };
        m.tools.push(Tool { number, kind, diameter: 5.0, height: 0.0 });
    }
}

#[cfg(test)]
mod tests;
