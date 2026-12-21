//! The simulation in the editor: the running simulation follows the project and the
//! clock, the page shows its state, reads the values under the pointer and operates
//! the devices clicked, the Simulation pane lists the devices and the scenarios of
//! the project, the timing diagram shows what happened and the PLC program pane holds
//! the program of the PLC with its variables. The rules are in
//! `openecraft_session::simulator` and `openecraft_core::simulation`.

use super::*;
use openecraft_canvas::simulation::rgb;
use openecraft_core::simulation::st::{Type, Value};
use openecraft_core::simulation::{live, motion, reports, scenario, trace};
use openecraft_session::simulator::Simulator;

/// The time spans the timing diagram offers, s; 0: everything since the start.
pub const SPANS: [f64; 4] = [0.0, 60.0, 10.0, 1.0];
/// Points of the screen per millimetre of the timing diagram.
pub const DIAGRAM_ZOOM: f32 = 4.0;

/// Example shown in the empty program of the PLC.
pub const PROGRAM_EXAMPLE: &str = "Lamp := Start AND NOT Stop;";
/// Cycle time shown for a PLC that has none set, ms.
pub const CYCLE_MS: u32 = 10;

/// Example shown in the empty steps of a scenario.
pub const STEPS_EXAMPLE: &str = "press -S1; wait 0.2; release -S1; expect -K1 on";

#[derive(Default)]
pub struct SimulationUi {
    pub sim: Simulator,
    /// To be started when the analysis of the project just opened is there.
    pub wanted: bool,
    /// Started in this session: the workspace restored at startup does not start it.
    pub started: bool,
    /// Where the beads that mark the currents are on their way; stands still while
    /// the simulation is paused.
    pub phase: f32,
    /// Index into `SPANS`.
    pub span: usize,
    pub edit: Option<Edit>,
    pub program: ProgramEdit,
    pub motion: Option<MotionEdit>,
}

/// A motion in the form of the pane.
pub struct MotionEdit {
    /// Its name in the project; none: a new one, or one made for a cylinder.
    pub original: Option<String>,
    pub name: String,
    pub forward: String,
    pub back: String,
    pub time: f64,
    pub returns: bool,
    pub switches: String,
    pub error: String,
}

impl MotionEdit {
    pub fn of(m: &openecraft_core::model::simulation::Motion, original: Option<String>) -> MotionEdit {
        MotionEdit {
            original,
            name: m.name.clone(),
            forward: m.forward.join(" "),
            back: m.back.join(" "),
            time: if m.time > 0.0 { m.time } else { motion::STROKE },
            returns: m.returns,
            switches: motion::switches_text(&m.switches),
            error: String::new(),
        }
    }
}

/// Example shown in the empty position switches of a motion.
pub const SWITCHES_EXAMPLE: &str = "-BG1 95-100, -BG2 0-5";

/// The program of the PLC in the editor of its pane.
#[derive(Default)]
pub struct ProgramEdit {
    pub text: String,
    pub cycle_ms: u32,
    /// What the project had when the text was taken from it.
    pub of: Option<(String, u32)>,
    /// What is wrong with the program of the project, as the analysis `checked` has it.
    pub problem: String,
    pub checked: u64,
}

/// The scenario in the form of the pane.
pub struct Edit {
    /// Its name in the project; none: a new one.
    pub original: Option<String>,
    pub name: String,
    pub description: String,
    pub steps: String,
    pub error: String,
}

/// What was clicked in the list of scenarios.
pub enum Chosen {
    Play(String),
    Edit(usize),
    Delete(String),
    New,
}

/// What the colours on the page mean.
pub fn legend(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        for (color, text) in [
            (live::LIVE, tr("Live")),
            (live::RETURN, tr("Return path")),
            (live::DEAD, tr("Dead")),
            (live::WORKING, tr("Working")),
            (live::ACTUATED, tr("Actuated")),
            (live::FAULT, tr("Fault")),
        ] {
            // One piece, so that a line never ends between the colour and its name.
            let ink = ui.visuals().text_color();
            let galley = ui.painter().layout_no_wrap(text.to_string(), egui::TextStyle::Body.resolve(ui.style()), ink);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0 + galley.size().x, galley.size().y.max(10.0)), egui::Sense::hover());
            let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + 5.0, rect.center().y), egui::vec2(10.0, 10.0));
            ui.painter().rect_filled(mark, 2.0, rgb(color));
            ui.painter().galley(egui::pos2(rect.left() + 14.0, rect.top()), galley, ink);
        }
    });
}

/// What is wrong with the program of the PLC in the project.
pub fn program_problem(session: &Session, plugins: &openecraft_api::Plugins) -> String {
    let models: Vec<_> = plugins.device_models().cloned().collect();
    reports::program_issues(&session.prj, &session.analysis.netlist, &models).first().map(|i| i.message()).unwrap_or_default()
}

/// The program of the PLC (Structured Text) and, while the simulation runs, its inputs, outputs and variables to watch
/// and to set by hand. It changes only its own state and the simulation; it writes nothing into the project: it
/// answers whether the program typed is to be applied.
pub fn simulation_plc_pane(session: &Session, plugins: &openecraft_api::Plugins, st: &mut SimulationUi, ui: &mut egui::Ui) -> bool {
    let stored = (session.prj.simulation.program.clone(), session.prj.simulation.cycle_ms);
    let shown = (stored.0.clone(), if stored.1 == 0 { CYCLE_MS } else { stored.1 });
    let taken = st.program.of.as_ref() == Some(&stored);
    if !taken || st.program.checked != session.analysis.id {
        let problem = program_problem(session, plugins);
        let edit = &mut st.program;
        if !taken {
            (edit.text, edit.cycle_ms) = shown.clone();
            edit.of = Some(stored);
        }
        edit.problem = problem;
        edit.checked = session.analysis.id;
    }
    let (mut apply, mut discard, mut set) = (false, false, None);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let edit = &mut st.program;
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.weak(tr("Structured Text (IEC 61131-3): the inputs and outputs of the PLC by their name or address, timers, counters and edges declared between VAR and END_VAR."));
            ui.add(egui::TextEdit::multiline(&mut edit.text).code_editor().desired_rows(12).desired_width(f32::INFINITY).hint_text(PROGRAM_EXAMPLE));
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Cycle time"));
                ui.add(egui::DragValue::new(&mut edit.cycle_ms).range(1..=10_000).clamp_existing_to_range(false).suffix(" ms"));
                let changed = (edit.text.as_str(), edit.cycle_ms) != (shown.0.as_str(), shown.1);
                apply = ui.add_enabled(changed, egui::Button::new(tr("Apply"))).on_hover_text(tr("Writes the program into the project; a running simulation starts at rest with it")).clicked();
                discard = ui.add_enabled(changed, egui::Button::new(tr("Discard"))).clicked();
            });
            let run = st.sim.run();
            let plc = run.as_deref().map(|r| r.plc());
            match (plc, plc.and_then(|p| p.error())) {
                (_, Some(e)) => {
                    let text = match e.line {
                        Some(line) => tr_fmt!("The PLC stopped in line {}: {}", line, e.message),
                        None => tr_fmt!("The PLC stopped: {}", e.message),
                    };
                    ui.colored_label(crate::style::error(), text);
                }
                (Some(p), None) if p.running() => {
                    ui.colored_label(crate::style::ok(), tr_fmt!("The PLC runs: {} cycles of {} ms", p.scans(), scenario::rounded(p.cycle() * 1000.0)));
                }
                (Some(_), None) => {
                    ui.weak(tr("No program: the outputs are what is set by hand."));
                }
                (None, None) if !edit.problem.is_empty() => {
                    ui.colored_label(crate::style::error(), &edit.problem);
                }
                (None, None) => {
                    ui.weak(tr("Run the simulation to watch the inputs, outputs and variables of the PLC and to set them by hand."));
                }
            }
        });
        set = watch_card(ui, &st.sim);
    });
    if discard {
        st.program.of = None;
    }
    if let Some((variable, value)) = set {
        st.sim.set_variable(variable, value);
        ui.ctx().request_repaint();
    }
    apply && !discard
}

/// The inputs, outputs and variables of the running PLC; answers the one set or let go by hand.
fn watch_card(ui: &mut egui::Ui, sim: &openecraft_session::simulator::Simulator) -> Option<(openecraft_core::simulation::plc::Variable, Option<Value>)> {
    let rows = sim.watch();
    if rows.is_empty() {
        return None;
    }
    let mut set = None;
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("simulation_watch_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("simulation_watch").striped(true).num_columns(5).spacing([10.0, 3.0]).show(ui, |ui| {
                for h in [tr("Variable"), tr("Address"), tr("Type"), tr("Value"), tr("Set by hand")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for w in &rows {
                    ui.label(&w.name).on_hover_text(match w.input {
                        Some(true) => tr("Input of the PLC"),
                        Some(false) => tr("Output of the PLC"),
                        None => tr("Variable of the program"),
                    });
                    ui.label(&w.address);
                    ui.weak(w.type_name);
                    let value = if w.block.is_empty() { w.value.text() } else { w.block.clone() };
                    if w.forced {
                        ui.colored_label(rgb(live::ACTUATED), value).on_hover_text(tr("This value is set by hand"));
                    } else if w.ty == Type::Bool && w.value.truth() {
                        ui.colored_label(crate::style::ok(), value);
                    } else {
                        ui.label(value);
                    }
                    ui.horizontal(|ui| {
                        // What a function block holds is its own.
                        if !w.block.is_empty() {
                            return;
                        }
                        if w.ty == Type::Bool {
                            for value in [Value::Bool(true), Value::Bool(false)] {
                                if ui.selectable_label(w.forced && w.value == value, value.text()).clicked() {
                                    set = Some((w.variable, Some(value)));
                                }
                            }
                        } else {
                            let mut number = w.value.number();
                            if ui.add(egui::DragValue::new(&mut number).speed(if w.ty == Type::Int { 1.0 } else { 0.1 })).changed() {
                                set = Some((w.variable, Some(Value::Real(number))));
                            }
                        }
                        if w.forced && ui.small_button(tr("Let go")).on_hover_text(tr("The input reads its connection again, the output follows the program")).clicked() {
                            set = Some((w.variable, None));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        ui.weak(tr("An input or output stays as it is set until it is let go, also with a click on its symbol on the page; a variable of the program is written once."));
    });
    set
}

/// The timing diagram: a row for every device that changed its state and for every probe. It changes only its own
/// state and the probes of the simulation.
pub fn simulation_timing_pane(st: &mut SimulationUi, ui: &mut egui::Ui) {
    let Some(now) = st.sim.run().map(|r| r.time()) else {
        ui.weak(tr("Run the simulation to record its timing diagram."));
        return;
    };
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Time span"));
            let name = |span: f64| if span == 0.0 { tr("Everything").to_string() } else { tr_fmt!("Last {} s", span) };
            egui::ComboBox::from_id_salt("simulation_span").selected_text(name(SPANS[st.span])).show_ui(ui, |ui| {
                for (i, span) in SPANS.into_iter().enumerate() {
                    ui.selectable_value(&mut st.span, i, name(span));
                }
            });
            ui.label(tr_fmt!("Time: {} s", format!("{now:.2}")));
        });
    });
    let rec = st.sim.diagram();
    if rec.traces.is_empty() {
        ui.weak(tr("Nothing has changed yet. Operate a device, or Alt+click a wire or a symbol on the page to follow its voltage or current."));
        return;
    }
    let span = SPANS[st.span];
    let (from, to) = (if span > 0.0 { (now - span).max(0.0) } else { 0.0 }, now.max(1e-3));
    let mut removed = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let width = ui.available_width().max(200.0);
        let size = egui::vec2(width, trace::height(rec.traces.len()) * DIAGRAM_ZOOM);
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
        let pal = crate::editor::Palette::new(ui.visuals().dark_mode);
        let mut d = crate::editor::EguiDraw { painter: &painter, origin: resp.rect.min, zoom: DIAGRAM_ZOOM, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
        trace::draw(&mut d, &rec, from, to, width / DIAGRAM_ZOOM);
        // The name of a probe takes it away.
        let probe = resp.hover_pos().and_then(|pos| {
            let (x, y) = ((pos.x - resp.rect.min.x) / DIAGRAM_ZOOM, (pos.y - resp.rect.min.y) / DIAGRAM_ZOOM);
            rec.traces.get((y / trace::ROW) as usize).filter(|t| x < trace::NAMES && !t.signal.digital()).map(|t| t.signal)
        });
        if probe.is_some() && resp.clicked() {
            removed = probe;
        } else if probe.is_some() {
            resp.on_hover_text(tr("Click to take this probe away"));
        }
    });
    if let Some(signal) = removed {
        st.sim.remove_probe(signal);
    }
}
