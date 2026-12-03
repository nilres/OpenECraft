//! The simulation in the editor: the running simulation follows the project and the
//! clock, the page shows its state and operates the devices clicked, and the
//! Simulation pane lists the devices and the scenarios of the project. The rules are
//! in `openecraft_session::simulator` and `openecraft_core::simulation`.

use super::*;
use openecraft_core::model::simulation::Step;
use openecraft_core::simulation::{live, scenario};
use openecraft_session::simulator::{Operated, Simulator, SPEEDS};

/// Example shown in the empty steps of a scenario.
const STEPS_EXAMPLE: &str = "press -S1; wait 0.2; release -S1; expect -K1 on";

#[derive(Default)]
pub(super) struct SimulationUi {
    pub sim: Simulator,
    /// To be started when the analysis of the project just opened is there.
    wanted: bool,
    edit: Option<Edit>,
}

/// The scenario in the form of the pane.
struct Edit {
    /// Its name in the project; none: a new one.
    original: Option<String>,
    name: String,
    description: String,
    steps: String,
    error: String,
}

/// What was clicked in the list of scenarios.
enum Chosen {
    Play(String),
    Edit(usize),
    Delete(String),
    New,
}

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

impl App {
    /// Once per frame: the simulation follows the project and the clock.
    pub(super) fn simulation_frame(&mut self, ctx: &egui::Context) {
        if self.closed {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        }
        if self.simulation.wanted && self.session.opening().is_none() {
            self.simulation_start();
        }
        if !self.simulation.sim.running() {
            return;
        }
        if self.simulation.sim.follow(&self.session.prj, &self.session.analysis, &self.plugins) {
            self.notify(ctx, tr("The project changed: the simulation starts at rest again"));
        }
        let sim = &mut self.simulation.sim;
        if !sim.paused {
            sim.tick(f64::from(ctx.input(|i| i.stable_dt).min(0.1)));
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// Starts the simulation of the project at rest; of a project just opened as
    /// soon as its analysis is there, the circuit is built from it.
    pub(super) fn simulation_start(&mut self) {
        self.simulation.wanted = self.session.opening().is_some();
        if self.simulation.wanted {
            return;
        }
        self.simulation.sim.start(&self.session.prj, &self.session.analysis, &self.plugins);
        self.editor.cancel();
        self.editor.tool = Tool::Select;
        self.editor.selection.clear();
    }

    /// The simulation runs, or starts as soon as the project is analysed.
    pub(super) fn simulation_wanted(&self) -> bool {
        self.simulation.sim.running() || self.simulation.wanted
    }

    /// Run: starts the simulation in its workspace, or ends it.
    pub(super) fn simulation_toggle(&mut self) {
        if self.simulation.sim.running() || self.simulation.wanted {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        } else if self.workspace == Workspace::Simulation {
            self.simulation_start();
        } else {
            // The workspace starts it.
            self.set_workspace(Workspace::Simulation);
        }
    }

    /// The simulation belongs to its workspace: it starts with it and ends when
    /// another one is chosen.
    pub(super) fn simulation_follows_workspace(&mut self, from: Workspace, to: Workspace) {
        if to == Workspace::Simulation && !self.simulation.sim.running() && !self.closed {
            self.simulation_start();
        } else if from == Workspace::Simulation && to != Workspace::Simulation {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        }
    }

    /// What the page shows of the running simulation; while it runs the page cannot
    /// be edited.
    pub(super) fn simulation_on_page(&mut self, page: usize) {
        self.editor.live = self.simulation.sim.live(&self.session.prj, &self.session.analysis, page);
        if self.editor.live.is_some() {
            self.editor.selection.clear();
            self.editor.read_only = true;
            self.editor.read_only_reason = tr("Simulation: click a push button or a switch to operate it, with Shift a push button stays pressed").to_string();
        }
    }

    /// A click on the page while the simulation runs operates the device there.
    pub(super) fn simulation_click(&mut self, ctx: &egui::Context, page: usize, at: openecraft_core::geom::P) {
        self.editor.selection.clear();
        let hold = ctx.input(|i| i.modifiers.shift);
        let device = self.editor.hit(&self.session.prj, page, at).and_then(|id| self.simulation.sim.device_of(id));
        if let Some(device) = device {
            self.simulation_operate(ctx, device, hold);
        }
    }

    fn simulation_operate(&mut self, ctx: &egui::Context, device: usize, hold: bool) {
        if self.simulation.sim.operate(device, hold) == Operated::Fixed {
            let tag = self.simulation.sim.run().map(|r| r.circuit().devices[device].tag.clone()).unwrap_or_default();
            self.notify(ctx, tr_fmt!("{} cannot be operated by hand", tag));
        }
        ctx.request_repaint();
    }

    /// The entries of Simulation speed.
    pub(super) fn simulation_speed_menu(&mut self, ui: &mut egui::Ui) {
        for speed in SPEEDS {
            let label = if speed == 1.0 { tr("Real time").to_string() } else { format!("1/{}", (1.0 / speed).round()) };
            if ui.selectable_label(self.simulation.sim.speed() == speed, label).clicked() {
                self.simulation.sim.set_speed(speed);
                ui.close();
            }
        }
    }

    pub(super) fn simulation_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            for c in [Cmd::SimulationRun, Cmd::SimulationPause, Cmd::SimulationStep, Cmd::SimulationReset] {
                self.cmd_button(ui, c);
            }
            if let Some(run) = self.simulation.sim.run() {
                ui.label(tr_fmt!("Time: {} s", format!("{:.2}", run.time())));
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.simulation.sim.running() {
                legend(ui);
                ui.separator();
                self.simulation_devices(ui, &ctx);
            } else {
                ui.weak(tr("Run the simulation to operate the push buttons and switches on the page and to see which wires are live."));
            }
            ui.separator();
            self.simulation_scenarios(ui, &ctx);
        });
    }

    fn simulation_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let rows = self.simulation.sim.devices();
        let (mut operate, mut goto) = (None, None);
        egui::ScrollArea::horizontal().id_salt("simulation_devices_scroll").show(ui, |ui| {
            egui::Grid::new("simulation_devices").striped(true).num_columns(5).spacing([10.0, 3.0]).show(ui, |ui| {
                for h in [tr("Device"), "", tr("State"), tr("Voltage"), tr("Current")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for row in &rows {
                    if ui.link(&row.tag).on_hover_text(tr("Show on the page")).clicked() {
                        goto = row.place;
                    }
                    if row.operable {
                        if ui.small_button(tr("Operate")).on_hover_text(tr("As a click on the page: a switch changes over, a push button is pressed for a moment")).clicked() {
                            operate = Some(row.device);
                        }
                    } else {
                        ui.label(String::new());
                    }
                    if row.on {
                        ui.colored_label(crate::style::ok(), tr("On"));
                    } else {
                        ui.weak(tr("Off"));
                    }
                    ui.label(format!("{} V", scenario::rounded(row.voltage)));
                    ui.label(format!("{} A", scenario::rounded(row.current)));
                    ui.end_row();
                }
            });
        });
        if let Some(device) = operate {
            self.simulation_operate(ctx, device, false);
        }
        if let Some((page, id)) = goto {
            self.goto(page, id);
        }
    }

    fn simulation_scenarios(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new(tr("Scenarios")).strong());
        ui.weak(tr("A scenario operates devices, lets time pass and says what is expected; the project check plays every scenario."));
        let mut chosen = None;
        for (i, s) in self.session.prj.simulation.scenarios.iter().enumerate() {
            ui.horizontal(|ui| {
                if icons::button(ui, Icon::Play, tr("Play")).clicked() {
                    chosen = Some(Chosen::Play(s.name.clone()));
                }
                ui.label(&s.name).on_hover_text(&s.description);
                if ui.small_button(tr("Edit")).clicked() {
                    chosen = Some(Chosen::Edit(i));
                }
                if ui.small_button(tr("Delete")).clicked() {
                    chosen = Some(Chosen::Delete(s.name.clone()));
                }
            });
            let Some((_, played)) = self.simulation.sim.played.as_ref().filter(|(name, _)| *name == s.name) else { continue };
            ui.indent(("played", i), |ui| {
                for (n, (step, p)) in s.steps.iter().zip(played).enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak(format!("{} s", scenario::rounded(p.time)));
                        ui.label(scenario::step_text(step));
                        match (p.failure, step) {
                            (Some(failure), _) => {
                                ui.colored_label(crate::style::error(), scenario::failure_issue(&s.name, n + 1, step, failure, None).message());
                            }
                            (None, Step::Expect { .. }) => {
                                ui.colored_label(crate::style::ok(), tr("Passed"));
                            }
                            (None, _) => {}
                        }
                    });
                }
            });
        }
        if icons::text_button(ui, Icon::Plus, tr("New scenario")).clicked() {
            chosen = Some(Chosen::New);
        }
        match chosen {
            Some(Chosen::Play(name)) => self.simulation_play(&name),
            Some(Chosen::Edit(i)) => {
                let s = &self.session.prj.simulation.scenarios[i];
                self.simulation.edit = Some(Edit { original: Some(s.name.clone()), name: s.name.clone(), description: s.description.clone(), steps: scenario::format(&s.steps), error: String::new() });
            }
            Some(Chosen::Delete(name)) => {
                let args = Map::from_iter([("name".to_string(), name.into())]);
                if let Err(e) = self.simulation_command("delete_simulation_scenario", &args) {
                    self.notify_error(ctx, e);
                }
                self.simulation.sim.played = None;
            }
            Some(Chosen::New) => self.simulation.edit = Some(Edit { original: None, name: String::new(), description: String::new(), steps: String::new(), error: String::new() }),
            None => {}
        }
        self.simulation_scenario_form(ui);
    }

    /// Plays a scenario from rest; its end stays shown on the page.
    fn simulation_play(&mut self, name: &str) {
        self.simulation.sim.play(&self.session.prj, &self.session.analysis, &self.plugins, name);
        self.editor.selection.clear();
        if self.workspace != Workspace::Simulation {
            self.set_workspace(Workspace::Simulation);
        }
    }

    /// Runs a command of the simulation plugin on the project.
    fn simulation_command(&mut self, name: &str, args: &Map<String, serde_json::Value>) -> Result<(), String> {
        let command = self.plugins.command(name).ok_or_else(|| tr("The plugin of the simulation is switched off").to_string())?;
        self.plugins.run(command, &mut self.session.prj, args).map(|_| ())
    }

    fn simulation_scenario_form(&mut self, ui: &mut egui::Ui) {
        let Some(edit) = &mut self.simulation.edit else { return };
        let (mut save, mut cancel) = (false, false);
        ui.separator();
        egui::Grid::new("simulation_scenario").num_columns(2).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.add(egui::TextEdit::singleline(&mut edit.name).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(tr("Description"));
            ui.add(egui::TextEdit::singleline(&mut edit.description).desired_width(f32::INFINITY));
            ui.end_row();
        });
        ui.add(egui::TextEdit::multiline(&mut edit.steps).desired_rows(6).desired_width(f32::INFINITY).hint_text(STEPS_EXAMPLE));
        ui.weak(tr(openecraft_api::builtin::simulation::STEPS));
        if !edit.error.is_empty() {
            ui.colored_label(crate::style::error(), &edit.error);
        }
        ui.horizontal(|ui| {
            save = ui.button(tr("Save")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
        if cancel {
            self.simulation.edit = None;
        } else if save {
            let name = edit.name.trim().to_string();
            let known = self.session.prj.simulation.scenario(&name).is_some();
            let mut args = Map::new();
            args.insert("name".into(), edit.original.clone().unwrap_or_else(|| name.clone()).into());
            args.insert("new_name".into(), name.clone().into());
            args.insert("steps".into(), edit.steps.clone().into());
            args.insert("description".into(), edit.description.clone().into());
            let result = if edit.original.is_none() && known { Err(tr_fmt!("A scenario named {} already exists", name)) } else { self.simulation_command("set_simulation_scenario", &args) };
            match result {
                Ok(()) => {
                    self.simulation.edit = None;
                    self.simulation.sim.played = None;
                }
                Err(e) => {
                    if let Some(edit) = &mut self.simulation.edit {
                        edit.error = e;
                    }
                }
            }
        }
    }
}

/// What the colours on the page mean.
fn legend(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        for (color, text) in [
            (live::LIVE, tr("Live")),
            (live::RETURN, tr("Return path")),
            (live::DEAD, tr("Dead")),
            (live::WORKING, tr("Working")),
            (live::ACTUATED, tr("Actuated")),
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

#[cfg(test)]
mod tests;
