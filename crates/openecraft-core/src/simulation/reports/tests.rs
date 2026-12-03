use super::*;
use crate::issue::Severity;
use crate::model::simulation::Scenario;
use crate::simulation::models::builtin;
use crate::testkit::Kit;

fn project(steps: &str) -> Project {
    let mut prj = crate::sample::example("self_holding_relay").unwrap();
    prj.simulation.scenarios.push(Scenario { name: "Start".into(), steps: scenario::parse(steps).unwrap(), ..Default::default() });
    prj
}

#[test]
fn a_scenario_that_meets_its_expectations_raises_nothing() {
    let prj = project("press -S2; wait 0.2; release -S2; wait 0.5; expect -K1 on; expect -P1 works; expect -P2 idle");
    let nl = Netlist::build(&prj, true);
    assert!(scenario_issues(&prj, &nl, &builtin()).is_empty());
    let table = scenarios(&prj, &nl, &builtin());
    assert_eq!(table.rows.len(), 7);
    assert_eq!(table.rows[0], ["Start", "set -S2 on", "0 s", ""]);
    assert_eq!(table.rows[4], ["Start", "expect -K1 on", "0.7 s", "Passed"]);
    assert!(table.targets[4].is_some() && table.targets[1].is_none());
}

#[test]
fn an_unmet_expectation_is_a_warning_at_the_device() {
    let prj = project("expect -K1 on");
    let nl = Netlist::build(&prj, true);
    let found = scenario_issues(&prj, &nl, &builtin());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(found[0].message().ends_with("-K1 is off, expected on"), "{}", found[0].message());
    let (page, id) = found[0].target.unwrap();
    assert!(prj.pages[page].symbols.iter().any(|s| s.id == id && s.tag.ends_with("-K1")));
    assert!(scenarios(&prj, &nl, &builtin()).rows[0][3].contains("expected on"));
}

#[test]
fn the_operating_point_lists_every_function_at_rest_and_after_each_scenario() {
    let prj = project("press -S2; wait 0.2");
    let nl = Netlist::build(&prj, true);
    let table = operating_point(&prj, &nl, &builtin());
    assert_eq!(table.rows.len(), 2 * Circuit::build(&prj, &nl).elements.len());
    let coil = |state: &str| table.rows.iter().find(|r| r[0] == state && r[1].ends_with("-K1") && r[2] == "Coil").unwrap().clone();
    assert_eq!(coil("At rest")[3..], ["Off", "0 V", "0 A", "0 W"]);
    assert_eq!(coil("Start")[3], "On");
    assert!(coil("Start")[6] != "0 W");
    let contact = table.rows.iter().find(|r| r[0] == "Start" && r[1].ends_with("-K1") && r[2] == "NO contact").unwrap();
    assert_eq!((contact[3].as_str(), contact[6].as_str()), ("Actuated", ""));
}

#[test]
fn assumed_values_are_listed_with_their_device() {
    let mut k = Kit::new();
    let plus = k.sym("pot_24", 20.0, 20.0, "", "");
    let minus = k.sym("pot_0v", 20.0, 120.0, "", "");
    let p1 = k.sym("lamp", 60.0, 80.0, "-P1", "");
    k.wire((plus, ""), (p1, "X1"));
    k.wire((p1, "X2"), (minus, ""));
    let nl = Netlist::build(&k.prj, true);
    let table = assumptions(&k.prj, &nl, &builtin());
    assert_eq!(table.rows, [["-P1", "Power", "1 W"]]);
    assert_eq!(table.targets, [Some((0, p1))]);
}

#[test]
fn a_program_that_cannot_be_read_is_an_issue_of_the_project_check() {
    let mut prj = crate::sample::demo_project();
    let nl = Netlist::build(&prj, true);
    assert!(program_issues(&prj, &nl, &builtin()).is_empty());
    prj.simulation.program = "Fault := Reset;".into();
    assert!(program_issues(&prj, &nl, &builtin()).is_empty());
    prj.simulation.program = "Fault := Reset;\nValve := Nothing;".into();
    let issues = program_issues(&prj, &nl, &builtin());
    assert_eq!(issues.len(), 1);
    assert!(issues[0].severity == Severity::Error && issues[0].message().contains("2") && issues[0].message().contains("NOTHING"), "{}", issues[0].message());
}
