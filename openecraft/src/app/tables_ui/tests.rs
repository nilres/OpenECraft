use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::tables::TableKind;
use openecraft_core::model::Project;

fn frame(session: &mut Session, st: &mut TablesUi) -> TablesOut {
    let ctx = egui::Context::default();
    let mut out = TablesOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = tables_pane(session, st, ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn every_table_draws_from_the_session_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = TablesUi::default();
    for kind in TableKind::ALL {
        st.show(kind, "");
        assert_eq!(frame(&mut session, &mut st), TablesOut::default());
    }
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_bad_filter_shows_no_rows_and_asks_for_nothing() {
    let mut session = Session::new(Project::default(), None);
    let mut st = TablesUi::default();
    st.show(TableKind::Devices, "(((");
    assert_eq!(frame(&mut session, &mut st), TablesOut::default());
}

fn snapshot(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// The demo with its analysis, as the pane has it.
fn demo_session() -> Session {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.analysis_now(&openecraft_api::Plugins::new(Vec::<String>::new()));
    session
}

/// Runs the step, checks that it made one undo step named `command` whose undo and redo are exact, and gives its answer.
fn tables_named_step(session: &mut Session, command: &str, step: Step) -> (usize, Vec<String>) {
    let (before, rev) = (snapshot(session), session.history.rev);
    let done = tables_step(session, TableKind::Devices, &openecraft_core::tables::ViewUnits::new(), step).unwrap();
    let after = snapshot(session);
    assert_ne!(after, before);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.history.log().entries().last().unwrap().txn.command, command);
    session.undo();
    assert_eq!(snapshot(session), before);
    session.redo();
    assert_eq!(snapshot(session), after);
    done
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = demo_session();
    let (rev, writes) = (session.history.rev, session.prj.writes());
    let mut st = TablesUi::default();
    st.show(TableKind::Devices, "-K");
    for _ in 0..2 {
        assert_eq!(frame(&mut session, &mut st), TablesOut::default());
    }
    assert_eq!((session.history.rev, session.prj.writes()), (rev, writes));
}

#[test]
fn a_cell_typed_is_one_named_step_with_exact_undo_and_redo() {
    let mut session = demo_session();
    let done = tables_named_step(&mut session, "set_table_cell", Step::Set("-K1".into(), 2, "Main contactor".into()));
    assert_eq!(done, (1, Vec::new()));
    assert_eq!(session.prj.devices["-K1"].description, "Main contactor");
}

#[test]
fn replace_and_fill_are_one_named_step_each_with_exact_undo_and_redo() {
    let mut session = demo_session();
    let units = openecraft_core::tables::ViewUnits::new();
    let rows: Vec<openecraft_core::tables::Row> = openecraft_core::tables::rows_in(&session.prj, &session.analysis.netlist, &session.analysis.open, TableKind::Devices, &units)
        .into_iter()
        .filter(|r| r.key == "-K1" || r.key == "-Q1")
        .collect();
    assert_eq!(rows.len(), 2);
    let (n, problems) = tables_named_step(&mut session, "replace_in_table", Step::Replace { rows: rows.clone(), column: 2, find: String::new(), replace: "Filled".into() });
    assert_eq!((n, problems.len()), (2, 0));
    assert!(["-K1", "-Q1"].iter().all(|t| session.prj.devices[*t].description == "Filled"));
    let rows = openecraft_core::tables::rows_in(&session.prj, &session.analysis.netlist, &session.analysis.open, TableKind::Devices, &units).into_iter().filter(|r| r.key == "-K1").collect();
    let (n, _) = tables_named_step(&mut session, "replace_in_table", Step::Replace { rows, column: 2, find: "ill".into(), replace: "all".into() });
    assert_eq!(n, 1);
    assert_eq!(session.prj.devices["-K1"].description, "Falled");
}

#[test]
fn a_refused_cell_or_a_row_that_is_gone_changes_nothing_and_makes_no_step() {
    let mut session = demo_session();
    let units = openecraft_core::tables::ViewUnits::new();
    let (before, rev, writes) = (snapshot(&session), session.history.rev, session.prj.writes());
    // A row whose key is not there any more (renamed or deleted since the pane was drawn).
    assert!(tables_step(&mut session, TableKind::Devices, &units, Step::Set("-Z9".into(), 2, "x".into())).is_err());
    // A tag that is not one.
    assert!(tables_step(&mut session, TableKind::Devices, &units, Step::Set("-K1".into(), 0, "".into())).is_err());
    // A replace that finds nothing to change.
    let rows = openecraft_core::tables::rows_in(&session.prj, &session.analysis.netlist, &session.analysis.open, TableKind::Devices, &units);
    assert_eq!(tables_step(&mut session, TableKind::Devices, &units, Step::Replace { rows, column: 2, find: "no such text".into(), replace: "x".into() }).unwrap().0, 0);
    assert_eq!((snapshot(&session), session.history.rev, session.prj.writes()), (before, rev, writes));
}
