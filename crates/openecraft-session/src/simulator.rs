//! The running simulation of the open project ([`Simulator`]): started and stopped by
//! the user, advanced with the clock of the application and operated by clicks on the
//! page. It is not part of the project and not saved. No UI code; the editor and the
//! website draw what `live` returns.

use openecraft_api::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::simulation::live::{self, Live};
use openecraft_core::simulation::models::Model;
use openecraft_core::simulation::scenario::{self, Played};
use openecraft_core::simulation::{Circuit, Drive, Run};

/// How long a push button stays pressed after a click (s of the simulation): longer
/// than a relay needs to pick up.
pub const TAP: f64 = 0.2;
/// What a single step lets pass (s of the simulation).
pub const STEP: f64 = 0.01;
/// The speeds offered: seconds of the simulation per second.
pub const SPEEDS: [f64; 4] = [1.0, 0.5, 0.1, 0.01];

/// What a click on a device did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operated {
    /// Switched on or off and staying there.
    Set(bool),
    /// Pressed, to be released after `TAP`.
    Tapped,
    /// Nothing but its coil moves the device, or nothing moves it at all.
    Fixed,
}

/// A device of the running simulation as a list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceRow {
    pub device: usize,
    pub tag: String,
    /// The device has left its rest position; one nothing moves: its loads work.
    pub on: bool,
    /// A click operates it.
    pub operable: bool,
    /// Largest voltage (V), largest current (A) and power taken (W).
    pub voltage: f64,
    pub current: f64,
    pub power: f64,
    /// Its first symbol: page and id.
    pub place: Option<(usize, u64)>,
}

#[derive(Default)]
pub struct Simulator {
    run: Option<Run>,
    /// The time stands still until a single step or until the pause ends.
    pub paused: bool,
    /// Index into `SPEEDS`.
    speed: usize,
    /// The analysis the circuit was built from.
    analysis: u64,
    /// Push buttons to release: time and device.
    releases: Vec<(f64, usize)>,
    /// The scenario played last: its name and what each of its steps found.
    pub played: Option<(String, Vec<Played>)>,
}

fn circuit(prj: &Project, an: &Analysis, plugins: &Plugins) -> Circuit {
    let mut models: Vec<Model> = plugins.device_models().cloned().collect();
    // Without the plugin of the simulation the built-in models still apply.
    if models.is_empty() {
        models = openecraft_core::simulation::models::builtin();
    }
    Circuit::build_with(prj, &an.netlist, &models)
}

impl Simulator {
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    pub fn run(&self) -> Option<&Run> {
        self.run.as_ref()
    }

    /// Seconds of the simulation per second.
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed.min(SPEEDS.len() - 1)]
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = SPEEDS.iter().position(|s| *s == speed).unwrap_or(0);
    }

    /// Builds the circuit of the project with the device models of the plugins and
    /// starts at rest; a running simulation starts anew.
    pub fn start(&mut self, prj: &Project, an: &Analysis, plugins: &Plugins) {
        self.run = Some(Run::new(circuit(prj, an, plugins)));
        self.analysis = an.id;
        self.releases.clear();
        self.played = None;
        self.paused = false;
    }

    pub fn stop(&mut self) {
        *self = Simulator { speed: self.speed, ..Default::default() };
    }

    /// Follows a changed project: the circuit is built anew and starts at rest. True
    /// when it did.
    pub fn follow(&mut self, prj: &Project, an: &Analysis, plugins: &Plugins) -> bool {
        let changed = self.running() && self.analysis != an.id;
        if changed {
            let paused = self.paused;
            self.start(prj, an, plugins);
            self.paused = paused;
        }
        changed
    }

    /// Lets seconds of the simulation pass; push buttons clicked before are released
    /// at their time.
    pub fn advance(&mut self, seconds: f64) {
        let Some(run) = &mut self.run else { return };
        let end = run.time() + seconds.max(0.0);
        self.releases.sort_by(|a, b| a.0.total_cmp(&b.0));
        while self.releases.first().is_some_and(|r| r.0 <= end) {
            let (at, device) = self.releases.remove(0);
            run.advance(at - run.time());
            run.operate(device, false);
        }
        run.advance(end - run.time());
    }

    /// Lets the time of a frame pass (seconds of the clock) unless paused.
    pub fn tick(&mut self, seconds: f64) {
        if !self.paused {
            self.advance(seconds * self.speed());
        }
    }

    /// A single step while paused.
    pub fn step(&mut self) {
        self.advance(STEP);
    }

    /// The device of a symbol of the page, if it takes part in the simulation.
    pub fn device_of(&self, symbol: u64) -> Option<usize> {
        let c = self.run.as_ref()?.circuit();
        c.element(symbol).map(|e| c.elements[e].device)
    }

    /// A click on a device: a switch, a protective device or a sensor changes over
    /// and stays; a push button is pressed and released after `TAP`, or stays as it
    /// is put with `hold`.
    pub fn operate(&mut self, device: usize, hold: bool) -> Operated {
        let Some(run) = &mut self.run else { return Operated::Fixed };
        let d = &run.circuit().devices[device];
        if matches!(d.drive, Drive::Coil | Drive::None) {
            return Operated::Fixed;
        }
        let stays = d.latching || d.drive != Drive::Hand || hold;
        self.releases.retain(|r| r.1 != device);
        if stays {
            let on = !run.is_on(device);
            run.operate(device, on);
            Operated::Set(on)
        } else {
            run.operate(device, true);
            self.releases.push((run.time() + TAP, device));
            Operated::Tapped
        }
    }

    /// The devices with a tag, in the order of the circuit.
    pub fn devices(&self) -> Vec<DeviceRow> {
        let Some(run) = &self.run else { return Vec::new() };
        let c = run.circuit();
        let row = |(i, d): (usize, &openecraft_core::simulation::Device)| DeviceRow {
            device: i,
            tag: d.tag.clone(),
            on: if d.drive == Drive::None { run.device_works(i) } else { run.is_on(i) },
            operable: !matches!(d.drive, Drive::Coil | Drive::None),
            voltage: run.device_voltage(i),
            current: run.device_current(i),
            power: run.device_power(i),
            place: d.elements.first().map(|&e| (c.elements[e].page, c.elements[e].id)),
        };
        c.devices.iter().enumerate().filter(|(_, d)| !d.tag.is_empty()).map(row).collect()
    }

    /// What the page shows of the running simulation (nothing of a project that
    /// changed since: `follow`).
    pub fn live(&self, prj: &Project, an: &Analysis, page: usize) -> Option<Live> {
        self.run.as_ref().filter(|_| self.analysis == an.id).map(|run| live::page(run, prj, &an.netlist, page))
    }

    /// Plays a scenario of the project from rest and stays in the state it ends in,
    /// paused. False for an unknown scenario.
    pub fn play(&mut self, prj: &Project, an: &Analysis, plugins: &Plugins, name: &str) -> bool {
        let Some(s) = prj.simulation.scenario(name) else { return false };
        let outcome = scenario::play(circuit(prj, an, plugins), &s.steps);
        self.run = Some(outcome.run);
        self.analysis = an.id;
        self.releases.clear();
        self.played = Some((s.name.clone(), outcome.steps));
        self.paused = true;
        true
    }
}

#[cfg(test)]
mod tests;
