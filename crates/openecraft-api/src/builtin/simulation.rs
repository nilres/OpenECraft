//! Simulation: the scenarios of the project, a simulation played from steps, the
//! devices of the circuit, the check of the scenarios, the reports and the exports
//! (pages with the live state, the timing diagram, the recorded values). The circuit
//! is built with the device models of all plugins of the host.

use super::{add_commands, info, Spec};
use crate::params::{optional, param, Args, Kind, Param};
use crate::{Info, Plugin, Registry};
use openecraft_core::analysis::Analysis;
use openecraft_core::ext::Export;
use openecraft_core::model::simulation::{Scenario, Step};
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::simulation::models::{self, Model};
use openecraft_core::simulation::scenario::{self, Failure, Played};
use openecraft_core::simulation::trace::Recorder;
use openecraft_core::simulation::{reports, snapshot, Circuit, Drive, Run};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

/// The device models of the enabled plugins of a host, kept current by `Plugins`.
pub type Models = Arc<RwLock<Vec<Model>>>;

pub struct Simulation {
    models: Models,
}

impl Simulation {
    pub fn new(models: Models) -> Simulation {
        Simulation { models }
    }
}

/// The models of the host; the built-in ones while it has set none.
fn current(models: &Models) -> Vec<Model> {
    let set = models.read().map(|m| m.clone()).unwrap_or_default();
    if set.is_empty() { models::builtin() } else { set }
}

pub const STEPS: &str =tr_const!("Steps separated by ; or line breaks: press <tag>, release <tag>, set <tag> on|off, wait <seconds>, expect <tag> on|off|works|idle, expect <tag> voltage|current|power >|< <value>");

const SIMULATE: &[Param] = &[optional("scenario", Kind::Str, tr_const!("Name of a scenario of the project to play")), optional("steps", Kind::Str, STEPS)];
const PAGE: Param = param("page", Kind::Str, tr_const!("Page name as shown by list_pages"));
const PAGES: Param = optional("pages", Kind::Str, tr_const!("Pages: names and ranges, e.g. 1-3, 5 (default: all pages)"));

impl Plugin for Simulation {
    fn info(&self) -> Info {
        info("simulation", tr_const!("Simulation"), tr_const!("The circuits simulated: buttons, relays, lamps and motors with their voltages and currents, scenarios with expectations"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        for model in models::builtin() {
            reg.device_model(model);
        }
        add_commands(reg, COMMANDS)?;
        let m = self.models.clone();
        reg.command(
            "simulate",
            tr_const!("Simulates the circuits of the project: plays a scenario or steps on the circuit at rest and returns what the expectations found and the state after the last step (devices with voltage, current and power, potentials, events)"),
            SIMULATE.to_vec(),
            move |prj, a| simulate(prj, a, &current(&m)),
        );
        let m = self.models.clone();
        reg.command("list_simulation_devices", tr_const!("Lists the devices of the simulated circuit: what moves them, whether they can be operated by hand, and the values assumed without data"), vec![], move |prj, _| {
            Ok(devices(&circuit(prj, &current(&m))))
        });
        let m = self.models.clone();
        reg.check("simulation_scenarios", tr_const!("Simulation scenarios"), move |prj, an| Ok(reports::scenario_issues(prj, &an.netlist, &current(&m))));
        let m = self.models.clone();
        reg.report("simulation_operating_point", tr_const!("Simulation: voltages and currents"), move |prj, an| Ok(reports::operating_point(prj, &an.netlist, &current(&m))));
        let m = self.models.clone();
        reg.report("simulation_assumptions", tr_const!("Simulation: assumed values"), move |prj, an| Ok(reports::assumptions(prj, &an.netlist, &current(&m))));
        let m = self.models.clone();
        reg.report("simulation_scenarios", tr_const!("Simulation: scenarios"), move |prj, an| Ok(reports::scenarios(prj, &an.netlist, &current(&m))));
        self.exporters(reg);
        Ok(())
    }
}

impl Simulation {
    /// The exports show the circuit after a scenario or steps, at rest without.
    fn exporters(&self, reg: &mut Registry) {
        let with = |first: Param| [&[first][..], SIMULATE].concat();
        let m = self.models.clone();
        reg.exporter_with("simulation_svg", tr_const!("Simulation: page in the simulated state (SVG)"), "svg", false, with(PAGE), move |prj, an, a| {
            let name = a.req("page");
            let page = openecraft_core::page_select::find_page(prj, name)?.ok_or_else(|| tr_fmt!("No page named {}", name))?;
            let (run, _) = recorded(prj, an, a, &current(&m))?;
            Ok(Export::Text(snapshot::page_svg(&run, prj, an, page)))
        });
        let m = self.models.clone();
        reg.exporter_with("simulation_pdf", tr_const!("Simulation: pages in the simulated state (PDF)"), "pdf", false, with(PAGES), move |prj, an, a| {
            let pages = openecraft_core::page_select::parse(prj, a.str("pages").unwrap_or_default())?;
            let (run, _) = recorded(prj, an, a, &current(&m))?;
            Ok(Export::Text(snapshot::pages_pdf(&run, prj, an, &pages)))
        });
        let m = self.models.clone();
        reg.exporter_with("simulation_timing", tr_const!("Simulation: timing diagram (SVG)"), "svg", false, SIMULATE.to_vec(), move |prj, an, a| {
            let (run, rec) = recorded(prj, an, a, &current(&m))?;
            Ok(Export::Text(snapshot::timing_svg(&changed(rec), run.time())))
        });
        let m = self.models.clone();
        reg.exporter_with("simulation_traces", tr_const!("Simulation: recorded values (CSV)"), "csv", false, SIMULATE.to_vec(), move |prj, an, a| {
            let (run, rec) = recorded(prj, an, a, &current(&m))?;
            Ok(Export::Text(changed(rec).csv(run.time())))
        });
    }
}

/// The devices that changed their state: the rows worth showing.
fn changed(rec: Recorder) -> Recorder {
    Recorder { traces: rec.traces.into_iter().filter(|t| t.points.len() > 1).collect() }
}

/// The steps the parameters ask for: a scenario of the project or steps as text.
fn steps_of(prj: &Project, a: &Args) -> Result<Vec<Step>, String> {
    Ok(match (a.str("scenario"), a.str("steps")) {
        (Some(name), _) => prj.simulation.scenario(name).ok_or_else(|| tr_fmt!("No scenario named {}", name))?.steps.clone(),
        (None, Some(text)) => scenario::parse(text)?,
        (None, None) => Vec::new(),
    })
}

/// Plays what the parameters ask for and records the states of the devices.
fn recorded(prj: &Project, an: &Analysis, a: &Args, models: &[Model]) -> Result<(Run, Recorder), String> {
    let steps = steps_of(prj, a)?;
    let mut rec: Option<Recorder> = None;
    let outcome = scenario::play_with(Circuit::build_with(prj, &an.netlist, models), &steps, &mut |run| match rec.as_mut() {
        Some(rec) => rec.sample(run),
        None => rec = Some(Recorder::states(run)),
    });
    Ok((outcome.run, rec.unwrap_or_default()))
}

pub static COMMANDS: &[Spec] = &[
    Spec { name: "list_simulation_scenarios", help: tr_const!("Lists the simulation scenarios of the project with their steps"), params: &[], run: list_scenarios },
    Spec {
        name: "set_simulation_scenario",
        help: tr_const!("Creates or changes a simulation scenario: steps that operate devices, let time pass and say what is expected; the project check plays the scenarios and reports what they did not expect"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scenario")),
            optional("steps", Kind::Str, STEPS),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("new_name", Kind::Str, tr_const!("New name")),
        ],
        run: set_scenario,
    },
    Spec { name: "delete_simulation_scenario", help: tr_const!("Deletes a simulation scenario"), params: &[param("name", Kind::Str, tr_const!("Name of the scenario"))], run: delete_scenario },
];

fn scenario_json(s: &Scenario) -> Value {
    json!({ "name": s.name, "description": s.description, "steps": s.steps.iter().map(scenario::step_text).collect::<Vec<_>>() })
}

fn list_scenarios(prj: &mut Project, _: &Args) -> Result<Value, String> {
    Ok(json!({ "scenarios": prj.simulation.scenarios.iter().map(scenario_json).collect::<Vec<_>>() }))
}

fn set_scenario(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if name.is_empty() {
        return Err(tr_fmt!("Missing parameter: {}", "name"));
    }
    let list = &mut prj.simulation.scenarios;
    let i = list.iter().position(|s| s.name == name).unwrap_or_else(|| {
        list.push(Scenario { name: name.into(), ..Default::default() });
        list.len() - 1
    });
    if let Some(steps) = a.str("steps") {
        list[i].steps = scenario::parse(steps)?;
    }
    if let Some(description) = a.str("description") {
        list[i].description = description.into();
    }
    if let Some(new) = a.str("new_name").map(str::trim).filter(|n| !n.is_empty() && *n != name) {
        if list.iter().any(|s| s.name == new) {
            return Err(tr_fmt!("A scenario named {} already exists", new));
        }
        list[i].name = new.into();
    }
    Ok(scenario_json(&list[i]))
}

fn delete_scenario(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name");
    let list = &mut prj.simulation.scenarios;
    let i = list.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("No scenario named {}", name))?;
    list.remove(i);
    Ok(json!({ "deleted": name }))
}

/// The circuit of the project with the device models of a host.
pub fn circuit(prj: &Project, models: &[Model]) -> Circuit {
    Circuit::build_with(prj, &Netlist::build(prj, true), models)
}

fn simulate(prj: &mut Project, a: &Args, models: &[Model]) -> Result<Value, String> {
    let steps = steps_of(prj, a)?;
    let outcome = scenario::play(circuit(prj, models), &steps);
    Ok(json!({ "passed": outcome.passed(), "steps": steps_json(&steps, &outcome.steps), "state": state_json(&outcome.run) }))
}

/// Four decimals are enough for volts, amperes, watts and seconds.
fn round(v: f64) -> f64 {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The steps with the time they ended at and what they found: `error` for a device
/// that is unknown or cannot be operated, `found` for a value other than expected.
pub fn steps_json(steps: &[Step], played: &[Played]) -> Value {
    steps
        .iter()
        .zip(played)
        .map(|(step, p)| {
            let mut v = json!({ "step": scenario::step_text(step), "time": round(p.time), "passed": p.failure.is_none() });
            match p.failure {
                Some(Failure::Unknown) => v["error"] = "unknown_device".into(),
                Some(Failure::Fixed) => v["error"] = "not_operable".into(),
                Some(Failure::Value(found)) => v["found"] = round(found).into(),
                Some(Failure::State) | None => {}
            }
            v
        })
        .collect()
}

fn operable(drive: Drive) -> bool {
    !matches!(drive, Drive::None | Drive::Coil)
}

/// The devices of a circuit and the values it assumes.
pub fn devices(c: &Circuit) -> Value {
    let list: Vec<Value> = c
        .devices
        .iter()
        .filter(|d| !d.tag.is_empty())
        .map(|d| {
            let functions: Vec<&str> = d.elements.iter().map(|&e| c.elements[e].kind.title()).collect();
            json!({ "tag": d.tag, "drive": d.drive, "operable": operable(d.drive), "latching": d.latching, "functions": functions })
        })
        .collect();
    let assumed: Vec<Value> = c.assumptions.iter().map(|a| json!({ "device": a.device, "what": a.what.name(), "value": round(a.value), "unit": a.what.unit() })).collect();
    json!({ "devices": list, "assumptions": assumed })
}

/// The state of a running simulation: its devices with what is measured at them, the
/// voltages of the potentials and the changes of state so far.
pub fn state_json(run: &Run) -> Value {
    let c = run.circuit();
    let devices: Vec<Value> = c
        .devices
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.tag.is_empty())
        .map(|(i, d)| {
            json!({
                "tag": d.tag,
                "on": run.is_on(i),
                "works": run.device_works(i),
                "voltage": round(run.device_voltage(i)),
                "current": round(run.device_current(i)),
                "power": round(run.device_power(i)),
            })
        })
        .collect();
    let potentials: Vec<Value> = c
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.named)
        .map(|(i, n)| {
            let v = run.voltage(i);
            json!({ "name": n.name, "voltage": round(v.abs()), "angle": round(v.angle()), "alternating": run.alternating(i), "fed": run.fed(i) })
        })
        .collect();
    let events: Vec<Value> = run.events().iter().map(|e| json!({ "time": round(e.time), "device": c.devices[e.device].tag, "on": e.on })).collect();
    json!({ "time": round(run.time()), "devices": devices, "potentials": potentials, "events": events })
}

#[cfg(test)]
mod tests;
