use super::*;
// uses of the module

#[test]
fn move_by_has_its_own_distance_of_zero() {
    let st = ArrangeUi::default();
    // A reflexive Move must not shift the selection: the copies' distance is separate.
    assert!(!moves(st.move_by));
    assert!(moves(st.copy_by));
    assert!(moves((0.0, -4.0)) && moves((8.0, 0.0)));
}

use crate::session::Session;
use std::collections::BTreeSet;
use openecraft_core::geom::p;
use openecraft_core::model::*;

/// Five wires crossed by a cable definition, with core names, and a symbol-less page.
fn project() -> Project {
    let mut prj = Project::default();
    for i in 0..5 {
        let x = 80. + i as f32 * 12.;
        prj.pages[0].wires.push(Wire { id: 20 + i, a: p(x, 60.), b: p(x, 140.), ..Default::default() });
    }
    prj.fix_next_id();
    openecraft_core::cabledef::add(&mut prj, 0, p(70., 100.), p(140., 100.), "");
    for (w, name) in prj.pages[0].wires.iter_mut().zip(["BN", "BK", "GY", "BU", "GNYE"]) {
        w.core = name.into();
    }
    prj
}

fn project_of(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Runs `f`, checks that it wrote the one undo step `name` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (project_of(session), session.history.rev);
    let r = f(session);
    let after = project_of(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.history.log().entries().last().map(|e| e.txn.command.as_str()), Some(name));
    session.undo();
    assert_eq!(project_of(session), before);
    session.redo();
    assert_eq!(project_of(session), after);
    r
}

/// Runs `f`, checks that nothing changed and no step was recorded.
fn no_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (project_of(session), session.history.rev);
    let r = f(session);
    assert_eq!(project_of(session), before);
    assert_eq!(session.history.rev, rev);
    r
}

fn ids(session: &Session) -> (u64, u64) {
    (session.prj.pages[0].id, session.prj.pages[0].cable_defs[0].id)
}

fn align(_session: &Session, page_id: u64, definition: u64, gap: f32) -> Step {
    Step::AlignCoreLabels { page: 0, page_id, definition, before: false, gap }
}

fn wires(range: std::ops::Range<u64>) -> BTreeSet<u64> {
    range.collect()
}

#[test]
fn drawing_the_windows_twice_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(project(), None);
    let (page_id, definition) = ids(&app.session);
    app.arrange_ui.core_labels = Some((page_id, definition, true, 0.8));
    app.arrange_ui.show_move = true;
    app.arrange_ui.show_copy = true;
    let (before, rev, writes) = (app.session.prj.clone(), app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput::default(), |ui| app.arrange_windows(ui.ctx())).drop_without_applying_deltas();
    }
    assert_eq!(app.session.prj, before);
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
}

#[test]
fn aligning_core_labels_is_one_named_step_with_the_count() {
    let mut session = Session::new(project(), None);
    let (page_id, definition) = ids(&session);
    let done = one_step(&mut session, "align_wire_core_labels", |s| arrange_step(s, align(s, page_id, definition, 2.)));
    assert_eq!(done, Ok(Done::Aligned(5)));
    assert!(session.prj.pages[0].wires.iter().all(|w| w.core_offset.is_some()));
}

#[test]
fn aligning_with_a_gap_that_is_no_number_or_a_gone_definition_changes_nothing() {
    let mut session = Session::new(project(), None);
    let (page_id, definition) = ids(&session);
    for gap in [f32::NAN, f32::INFINITY, 0.1, 11.] {
        assert_eq!(no_step(&mut session, |s| arrange_step(s, align(s, page_id, definition, gap))), Ok(Done::Aligned(0)));
    }
    assert_eq!(no_step(&mut session, |s| arrange_step(s, align(s, page_id, definition + 99, 2.))), Ok(Done::Nothing));
    assert!(no_step(&mut session, |s| arrange_step(s, align(s, page_id + 1, definition, 2.))).is_err());
}

#[test]
fn moving_is_one_named_step_and_refuses_what_is_not_a_distance() {
    let mut session = Session::new(project(), None);
    let page_id = session.prj.pages[0].id;
    let by = (5., 0.);
    let step = |items: BTreeSet<u64>, by: (f32, f32), page_id: u64| Step::MoveSelection { page: 0, page_id, items, by, keep: false };
    one_step(&mut session, "move_selection", |s| arrange_step(s, step(wires(20..22), by, page_id))).unwrap();
    assert_eq!(session.prj.pages[0].wires[0].a.x, 85.);
    assert_eq!(session.prj.pages[0].wires[2].a.x, 104.);
    for bad in [(f32::NAN, 0.), (0., f32::INFINITY)] {
        assert!(no_step(&mut session, |s| arrange_step(s, step(wires(20..22), bad, page_id))).is_err());
    }
    // Only ids that are gone: nothing moves. A stale id beside live ones: the live ones move.
    assert_eq!(no_step(&mut session, |s| arrange_step(s, step(wires(40..60), by, page_id))), Ok(Done::Nothing));
    let done = one_step(&mut session, "move_selection", |s| arrange_step(s, step(wires(22..60), by, page_id)));
    assert_eq!(done, Ok(Done::Moved));
    assert!(no_step(&mut session, |s| arrange_step(s, step(wires(20..22), by, page_id + 1))).is_err());
}

#[test]
fn a_multiple_copy_is_one_named_step_that_gives_the_new_ids() {
    let mut session = Session::new(project(), None);
    let page_id = session.prj.pages[0].id;
    let step = |items: BTreeSet<u64>, by: (f32, f32), page_id: u64| Step::MultipleCopy { page: 0, page_id, items, count: 2, by };
    let done = one_step(&mut session, "multiple_copy", |s| arrange_step(s, step(wires(20..22), (0., 40.), page_id))).unwrap();
    let Done::Copied(copies) = done else { panic!("copied") };
    assert_eq!(copies.len(), 4);
    assert_eq!(session.prj.pages[0].wires.len(), 9);
    assert!(copies.iter().all(|id| session.prj.pages[0].wires.iter().any(|w| w.id == *id)));
    assert!(no_step(&mut session, |s| arrange_step(s, step(wires(20..22), (f32::NAN, 40.), page_id))).is_err());
    assert_eq!(no_step(&mut session, |s| arrange_step(s, step(wires(40..60), (0., 40.), page_id))), Ok(Done::Nothing));
    let Ok(Done::Copied(more)) = one_step(&mut session, "multiple_copy", |s| arrange_step(s, step(wires(22..25).into_iter().chain([900]).collect(), (0., 40.), page_id))) else { panic!("copied") };
    assert_eq!(more.len(), 6, "three live wires, two copies");
    assert!(no_step(&mut session, |s| arrange_step(s, step(wires(20..22), (0., 40.), page_id + 1))).is_err());
}

#[test]
fn wires_that_share_an_id_do_not_trip_the_typed_check() {
    let mut prj = project();
    let twin = Wire { id: 20, a: p(300., 60.), b: p(300., 140.), ..Default::default() };
    prj.pages[0].wires.push(twin);
    let mut session = Session::new(prj, None);
    session.history.set_typed(openecraft_api::builtin::TYPED);
    let (page_id, definition) = ids(&session);
    let step = align(&session, page_id, definition, 2.);
    let done = arrange_step(&mut session, step);
    assert!(done.is_ok(), "{done:?}");
}
