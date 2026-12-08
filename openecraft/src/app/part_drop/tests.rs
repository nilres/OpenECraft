use super::*;
use openecraft_core::geom::p;

const CABINET: &str = "SJ.2CPX052032R9999";

/// The editor with the demo project open and `db` holding a catalog part that has a symbol.
fn app() -> (App, String) {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.session.commit(true);
    let part = parts::catalog().iter().find(|p| openecraft_core::unplaced::part_symbol(p).is_some()).expect("a part with a symbol").clone();
    let number = part.number.clone();
    app.parts_db.upsert(part);
    (app, number)
}

fn project(app: &App) -> Project {
    Project::clone(&app.session.prj)
}

fn page(app: &App) -> (usize, u64) {
    (0, app.session.prj.pages[0].id)
}

/// Runs `f`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step<T>(app: &mut App, f: impl FnOnce(&mut App) -> T) -> T {
    let before = project(app);
    let rev = app.session.history.rev;
    let out = f(app);
    let after = project(app);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "undone");
    app.session.redo();
    assert_eq!(project(app), after, "redone");
    out
}

/// Runs `f`, checks that it changed nothing and recorded no step.
fn no_step<T>(app: &mut App, f: impl FnOnce(&mut App) -> T) -> T {
    let before = project(app);
    let rev = app.session.history.rev;
    let out = f(app);
    assert_eq!(project(app), before, "nothing changed");
    assert_eq!(app.session.history.rev, rev, "no step");
    out
}

fn place(app: &mut App, page: (usize, u64), number: &str) -> Result<u64, PlaceError> {
    place_part_step(&mut app.session, &mut app.editor, &app.parts_db, page, number, p(120.0, 80.0))
}

#[test]
fn placing_a_part_is_one_named_undo_step_with_the_symbol_it_brings() {
    let (mut app, number) = app();
    let at = page(&app);
    let id = one_step(&mut app, |app| place(app, at, &number).unwrap());
    assert!(app.session.prj.pages[0].symbols.iter().any(|s| s.id == id), "the symbol is on the page");
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "place_dropped_part");
    assert!(!openecraft_api::builtin::TYPED.contains(&"place_dropped_part"));
    assert!(!openecraft_api::builtin::TYPED.contains(&"drop_enclosure"));
}

#[test]
fn drawing_writes_nothing() {
    let (mut app, _) = app();
    let ctx = egui::Context::default();
    app.session.refresh(&app.plugins, false);
    let idx = Index::build(&app.session.prj);
    no_step(&mut app, |app| {
        for n in 0..2 {
            let input = egui::RawInput { time: Some(f64::from(n) * 0.1), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
            ctx.run_ui(input, |ui| app.page_pane(ui, &idx)).drop_without_applying_deltas();
        }
    });
}

#[test]
fn a_part_without_a_symbol_or_a_stale_page_changes_nothing() {
    let (mut app, number) = app();
    let at = page(&app);
    // A cabinet has no function with a symbol.
    app.parts_db.upsert(parts::Part { number: "X.EMPTY".into(), ..Default::default() });
    assert_eq!(no_step(&mut app, |app| place(app, at, "X.EMPTY")), Err(PlaceError::NoSymbol));
    assert_eq!(no_step(&mut app, |app| place(app, at, "NO.SUCH.PART")), Err(PlaceError::Unknown));
    // The id at the row changed.
    assert!(matches!(no_step(&mut app, |app| place(app, (0, at.1 + 1_000), &number)), Err(PlaceError::Refused(_))));
    assert!(matches!(no_step(&mut app, |app| place(app, (99, at.1), &number)), Err(PlaceError::Refused(_))));
    // After the refusals the part still places.
    assert!(place(&mut app, at, &number).is_ok());
}

#[test]
fn dropping_an_enclosure_is_one_named_undo_step() {
    let (mut app, _) = app();
    app.panel_ui.new_room(app.session.prj.legacy_mut());
    app.session.commit(true);
    let ei = one_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), CABINET, Some(0)).unwrap());
    assert_eq!(app.session.prj.layout.enclosures[ei].part, CABINET);
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "drop_enclosure");
}

#[test]
fn dropping_what_is_no_enclosure_changes_nothing() {
    let (mut app, number) = app();
    let err = no_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), &number, None).unwrap_err());
    assert!(!err.is_empty());
    let err = no_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), "NO.SUCH.PART", None).unwrap_err());
    assert!(!err.is_empty());
}
