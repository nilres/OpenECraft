//! The simulation in the editor: the running simulation follows the project and the
//! clock, the page shows its state, reads the values under the pointer and operates
//! the devices clicked, the Simulation pane lists the devices and the scenarios of
//! the project, the timing diagram shows what happened and the PLC program pane holds
//! the program of the PLC with its variables. The rules are in
//! `openecraft_session::simulator` and `openecraft_core::simulation`.

use super::*;
use openecraft_canvas::simulation::rgb;
use openecraft_core::simulation::{live, motion};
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
