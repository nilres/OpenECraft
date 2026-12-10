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

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// The CSV of the device table of the demo with the description of -K1 changed.
fn edited_csv(session: &mut Session, plugins: &openecraft_api::Plugins) -> String {
    session.analysis_now(plugins);
    let rows = openecraft_core::tables::rows(&session.prj, &session.analysis.netlist, &session.analysis.open, TableKind::Devices);
    let csv = openecraft_core::tables::to_csv(&session.prj, TableKind::Devices, &rows);
    let edited = csv.replacen("-K1;Conveyor motor;;", "-K1;Conveyor motor;Main contactor;", 1);
    assert_ne!(edited, csv);
    edited
}

#[test]
fn importing_a_csv_is_one_named_step_with_exact_undo_and_redo() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let csv = edited_csv(&mut session, &plugins);
    let (before, rev) = (project(&session), session.history.rev);
    let (n, problems) = import_csv(&mut session, &plugins, TableKind::Devices, &csv).unwrap();
    assert_eq!((n, problems.len()), (1, 0));
    assert_eq!(session.prj.devices["-K1"].description, "Main contactor");
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.history.log().entries().last().unwrap().txn.command, "import_table");
    let after = project(&session);
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(project(&session), after);
}

#[test]
fn a_file_refused_as_a_whole_changes_nothing_and_makes_no_step() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (before, rev, writes) = (project(&session), session.history.rev, session.prj.writes());
    for text in ["", "Tag;x\n"] {
        assert!(import_csv(&mut session, &plugins, TableKind::Devices, text).is_err());
    }
    assert_eq!((project(&session), session.history.rev, session.prj.writes()), (before, rev, writes));
}

#[test]
fn a_row_that_is_not_there_is_a_problem_and_a_file_with_no_change_makes_no_step() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let csv = edited_csv(&mut session, &plugins);
    let rev = session.history.rev;
    let only_stale = "Key;Description\n-Z9;x\n";
    let (n, problems) = import_csv(&mut session, &plugins, TableKind::Devices, only_stale).unwrap();
    assert_eq!((n, problems), (0, vec!["Row -Z9 not found".to_string()]));
    assert_eq!(session.history.rev, rev);
    // The rows that are there change; the one that is not is a problem.
    let (n, problems) = import_csv(&mut session, &plugins, TableKind::Devices, &(csv + "-Z9;-Z9;;;;\n")).unwrap();
    assert_eq!((n, problems.len()), (1, 1));
    assert_eq!(session.history.rev, rev + 1);
}

#[test]
fn an_edit_still_open_is_committed_before_the_import() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let csv = edited_csv(&mut session, &plugins);
    let rev = session.history.rev;
    let mut s = session.prj.wire_settings.clone();
    s.reroute = !s.reroute;
    openecraft_panes::app::wires_ui::open_wire_settings(&mut session, s).unwrap();
    import_csv(&mut session, &plugins, TableKind::Devices, &csv).unwrap();
    assert_eq!(session.history.rev, rev + 2);
}
