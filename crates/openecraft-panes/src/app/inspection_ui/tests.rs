use super::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

fn last_command(session: &Session) -> String {
    session.history.log().entries().last().unwrap().txn.command.clone()
}

/// The demo with its analysis, and the report the pane shows.
fn demo() -> (Session, Report) {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.analysis = Analysis::build(&session.prj);
    let report = Report::of(&session.prj, &session.analysis.netlist, &session.analysis.connections);
    assert!(!report.circuits.is_empty(), "the demo has circuits fed from the mains");
    (session, report)
}

/// Runs `f`, checks that it wrote one undo step named `edit_inspection` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_command(session), "edit_inspection");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

/// Checks that `f` was refused and left the project and the history as they were.
fn refused(session: &mut Session, f: impl FnOnce(&mut Session) -> Result<(), String>) -> String {
    let (before, rev, writes) = (project(session), session.history.rev, session.prj.writes());
    let error = f(session).expect_err("refused");
    assert_eq!((project(session), session.history.rev, session.prj.writes()), (before, rev, writes));
    assert!(!session.has_open_ops());
    error
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let (mut session, _) = demo();
    let mut st = InspectionUi::default();
    let (rev, writes, before) = (session.history.rev, session.prj.writes(), project(&session));
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 900.))), ..Default::default() }, |ui| {
            let out = inspection_pane(&mut session, &mut st, "Ann", ui);
            assert_eq!((out.jump, out.reports, out.excel), (None, false, None));
        })
        .drop_without_applying_deltas();
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
    assert_eq!(project(&session), before);
    assert_eq!(st.error, None);
}

#[test]
fn a_first_value_of_a_circuit_is_one_step_with_who_tests_the_date_and_the_voltage() {
    let (mut session, report) = demo();
    let circuit = report.circuits[0].circuit.clone();
    assert!(session.prj.inspection.result(&circuit).is_none());
    one_step(&mut session, |s| inspection_step(s, &report, "Ann", Change::Circuit(circuit.clone(), Field::Continuity, "0,2".into()))).unwrap();
    let result = session.prj.inspection.result(&circuit).unwrap();
    assert_eq!(Field::Continuity.get(result), "0,2");
    assert_eq!(Field::Tester.get(result), "Ann");
    assert!(!Field::Date.get(result).is_empty() && !Field::InsulationVoltage.get(result).is_empty());
}

#[test]
fn the_report_data_and_the_signature_are_one_step_each() {
    let (mut session, report) = demo();
    one_step(&mut session, |s| inspection_step(s, &report, "Ann", Change::Header("client".into(), "ACME".into()))).unwrap();
    assert_eq!(session.prj.inspection.header.client, "ACME");
    one_step(&mut session, |s| inspection_step(s, &report, "Ann", Change::Sign)).unwrap();
    assert_eq!(session.prj.inspection.header.signed_by, "Ann");
}

#[test]
fn a_change_that_is_refused_changes_nothing_and_records_no_step() {
    let (mut session, report) = demo();
    let circuit = report.circuits[0].circuit.clone();
    // Nobody to sign.
    refused(&mut session, |s| inspection_step(s, &report, "  ", Change::Sign));
    // A value that is no number.
    refused(&mut session, |s| inspection_step(s, &report, "Ann", Change::Circuit(circuit.clone(), Field::Continuity, "abc".into())));
    // A field that does not exist.
    refused(&mut session, |s| inspection_step(s, &report, "Ann", Change::Header("no_such_field".into(), "x".into())));
    assert!(session.prj.inspection.result(&circuit).is_none());
}

#[test]
fn a_circuit_or_source_the_report_does_not_show_is_refused() {
    let (mut session, report) = demo();
    refused(&mut session, |s| inspection_step(s, &report, "Ann", Change::Circuit("-NOPE".into(), Field::Continuity, "0,2".into())));
    refused(&mut session, |s| inspection_step(s, &report, "Ann", Change::Source("-NOPE".into(), SourceField::Measure, "SELV".into())));
    assert!(session.prj.inspection.results.iter().all(|r| r.circuit != "-NOPE"));
}

#[test]
fn a_refused_change_shows_its_reason_and_the_others_are_taken_over() {
    let (mut session, report) = demo();
    let mut st = InspectionUi::default();
    let rev = session.history.rev;
    let changes = vec![Change::Header("client".into(), "ACME".into()), Change::Header("no_such_field".into(), "x".into())];
    apply_inspection(&mut session, &mut st, "Ann", changes, &report);
    assert!(st.error.is_some());
    assert_eq!(session.prj.inspection.header.client, "ACME");
    assert_eq!(session.history.rev, rev + 1, "only the change that fits is a step");
    apply_inspection(&mut session, &mut st, "Ann", vec![Change::Header("client".into(), "Other".into())], &report);
    assert_eq!(st.error, None);
    assert_eq!(session.history.rev, rev + 2);
}

#[test]
fn a_step_commits_an_edit_still_open_first() {
    use openecraft_core::engine::{FieldValue, Op, TypedOp};
    let (mut session, report) = demo();
    let rev = session.history.rev;
    let colors = !session.prj.wire_colors;
    session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::wire_colors(session.prj.wire_colors), FieldValue::wire_colors(colors)))]).unwrap();
    inspection_step(&mut session, &report, "Ann", Change::Header("client".into(), "ACME".into())).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    assert!(!session.has_open_ops());
}
