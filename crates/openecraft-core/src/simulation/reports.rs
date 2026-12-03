//! The simulation as tables and as issues of the project check: the voltages and
//! currents at rest and after every scenario, the values assumed without data, and
//! the steps of the scenarios with what they found.

use super::circuit::{Circuit, Kind};
use super::models::Model;
use super::run::Run;
use super::scenario::{self, rounded};
use crate::issue::{Issue, Severity};
use crate::model::simulation::Step;
use crate::model::Project;
use crate::netlist::Netlist;
use crate::table::Table;
use openecraft_i18n::{tr, tr_const};

/// The first symbol of a device.
fn place(c: &Circuit, device: usize) -> Option<(usize, u64)> {
    c.devices[device].elements.first().map(|&e| (c.elements[e].page, c.elements[e].id))
}

fn place_of(c: &Circuit, step: &Step) -> Option<(usize, u64)> {
    scenario::device_of(step).and_then(|d| c.find_device(d)).and_then(|d| place(c, d))
}

/// What the scenarios of the project found that they did not expect.
pub fn scenario_issues(prj: &Project, nl: &Netlist, models: &[Model]) -> Vec<Issue> {
    if prj.simulation.scenarios.is_empty() {
        return Vec::new();
    }
    let circuit = Circuit::build_with(prj, nl, models);
    let mut out = Vec::new();
    for s in &prj.simulation.scenarios {
        let outcome = scenario::play(circuit.clone(), &s.steps);
        for (i, (step, played)) in s.steps.iter().zip(&outcome.steps).enumerate() {
            if let Some(failure) = played.failure {
                out.push(scenario::failure_issue(&s.name, i + 1, step, failure, place_of(&circuit, step)));
            }
        }
    }
    out
}

/// What is wrong with the motions of the project: devices the circuit lacks.
pub fn motion_issues(prj: &Project, nl: &Netlist, models: &[Model]) -> Vec<Issue> {
    if prj.simulation.motions.is_empty() {
        return Vec::new();
    }
    super::motion::issues(prj, &Circuit::build_with(prj, nl, models))
}

/// What is wrong with the program of the PLC: it cannot be read.
pub fn program_issues(prj: &Project, nl: &Netlist, models: &[Model]) -> Vec<Issue> {
    if prj.simulation.program.trim().is_empty() {
        return Vec::new();
    }
    let run = Run::new(Circuit::build_with(prj, nl, models));
    run.plc().error().map(|e| crate::issue!(Severity::Error, None, "PLC program, line {}: {}", e.line, e.message)).into_iter().collect()
}

/// How an element stands: a load works or not, a contact is actuated or not.
fn state(run: &Run, element: usize) -> &'static str {
    let c = run.circuit();
    let has = |f: fn(&Kind) -> bool| c.elements[element].branches.clone().any(|i| f(&c.branches[i].kind));
    if has(|k| matches!(k, Kind::Load { .. })) {
        if run.works(element) { tr("On") } else { tr("Off") }
    } else if has(|k| matches!(k, Kind::Pole { .. })) {
        if run.actuated(element) { tr("Actuated") } else { tr("Not actuated") }
    } else {
        ""
    }
}

fn state_rows(table: &mut Table, name: &str, run: &Run) {
    let c = run.circuit();
    for (i, e) in c.elements.iter().enumerate() {
        let loads = e.branches.clone().any(|b| matches!(c.branches[b].kind, Kind::Load { .. } | Kind::Input { .. }));
        let power = if loads { format!("{} W", rounded(run.power(i))) } else { String::new() };
        let row = vec![name.to_string(), e.tag.clone(), tr(e.kind.title()).to_string(), state(run, i).to_string(), format!("{} V", rounded(run.element_voltage(i))), format!("{} A", rounded(run.element_current(i))), power];
        table.push(row, Some((e.page, e.id)));
    }
}

/// Voltage, current and power of every function at rest and after each scenario.
pub fn operating_point(prj: &Project, nl: &Netlist, models: &[Model]) -> Table {
    let mut table = Table::with_widths(&[
        (tr_const!("Scenario"), 1.4),
        (tr_const!("Device"), 1.0),
        (tr_const!("Function"), 1.6),
        (tr_const!("State"), 0.9),
        (tr_const!("Voltage"), 0.7),
        (tr_const!("Current"), 0.7),
        (tr_const!("Power"), 0.7),
    ]);
    let circuit = Circuit::build_with(prj, nl, models);
    state_rows(&mut table, tr("At rest"), &Run::new(circuit.clone()));
    for s in &prj.simulation.scenarios {
        state_rows(&mut table, &s.name, &scenario::play(circuit.clone(), &s.steps).run);
    }
    table
}

/// The values the simulation assumes because the project has no data for them.
pub fn assumptions(prj: &Project, nl: &Netlist, models: &[Model]) -> Table {
    let mut table = Table::with_widths(&[(tr_const!("Device"), 1.0), (tr_const!("Assumed"), 1.6), (tr_const!("Value"), 1.0)]);
    let c = Circuit::build_with(prj, nl, models);
    for a in &c.assumptions {
        let row = vec![a.device.clone(), a.what.title().to_string(), format!("{} {}", rounded(a.value), a.what.unit())];
        table.push(row, c.device(&a.device).and_then(|d| place(&c, d)));
    }
    table
}

/// The steps of the scenarios with the time they ended at and what they found.
pub fn scenarios(prj: &Project, nl: &Netlist, models: &[Model]) -> Table {
    let mut table = Table::with_widths(&[(tr_const!("Scenario"), 1.4), (tr_const!("Scenario step"), 1.8), (tr_const!("Time"), 0.6), (tr_const!("Result"), 3.2)]);
    if prj.simulation.scenarios.is_empty() {
        return table;
    }
    let circuit = Circuit::build_with(prj, nl, models);
    for s in &prj.simulation.scenarios {
        let outcome = scenario::play(circuit.clone(), &s.steps);
        for (i, (step, played)) in s.steps.iter().zip(&outcome.steps).enumerate() {
            let result = match (played.failure, step) {
                (Some(failure), _) => scenario::failure_issue(&s.name, i + 1, step, failure, None).message(),
                (None, Step::Expect { .. }) => tr("Passed").to_string(),
                (None, _) => String::new(),
            };
            table.push(vec![s.name.clone(), scenario::step_text(step), format!("{} s", rounded(played.time)), result], place_of(&circuit, step));
        }
    }
    table
}

#[cfg(test)]
mod tests;
