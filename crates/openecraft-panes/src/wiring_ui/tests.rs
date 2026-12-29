use super::*;
use openecraft_core::wiring::Mark;
use crate::test_steps::{last_step, project, refused, text_sizes, texts_seen};

#[test]
fn filters_split_the_checklist() {
    assert!(Filter::Todo.shows(Status::Open) && Filter::Todo.shows(Status::Changed) && Filter::Todo.shows(Status::Problem));
    assert!(!Filter::Todo.shows(Status::Done));
    assert!(Filter::Wired.shows(Status::Done) && Filter::Wired.shows(Status::Changed));
    assert!(!Filter::Wired.shows(Status::Open) && !Filter::Wired.shows(Status::Problem));
    // One end is still to be connected, and a lock is not the end of the work.
    let half = Status::OneEnd(Side::From);
    assert!(Filter::Todo.shows(half) && Filter::Todo.shows(Status::Locked) && !Filter::Wired.shows(half) && !Filter::Wired.shows(Status::Locked));
    assert!(Filter::Changed.shows(Status::Changed) && ![Status::Open, half, Status::Locked, Status::Done, Status::Problem].into_iter().any(|s| Filter::Changed.shows(s)));
    assert!([Status::Open, half, Status::Locked, Status::Done, Status::Changed, Status::Problem].into_iter().all(|s| Filter::All.shows(s)));
}

#[test]
fn every_status_has_its_own_icon() {
    let badges: std::collections::BTreeSet<StepBadge> = [Status::Open, Status::Done, Status::Changed, Status::Problem].into_iter().map(badge_of).collect();
    assert_eq!(badges.len(), 4);
}


/// The demo with its analysis: it has routed wires.
fn demo(prj: Project) -> Session {
    let mut session = Session::new(prj, None);
    session.analysis = Analysis::build(&session.prj);
    assert!(session.analysis.wiring.len() > 1, "the demo has routed wires");
    session
}

/// Runs `f`, checks that it wrote one undo step named `command` that takes the project back exactly, and redoes it.
fn one_step(session: &mut Session, command: &str, f: impl FnOnce(&mut Session) -> Result<(), String>) -> Project {
    let before = project(session);
    let rev = session.history.rev;
    f(session).unwrap();
    session.commit(true);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_step(session), command);
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    after
}

fn frame(f: impl FnMut(&mut egui::Ui)) {
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 900.))), ..Default::default() }, f)
        .drop_without_applying_deltas();
}

/// Draws the checklist and the workbench twice and checks that they asked for nothing and wrote nothing.
fn drawing_twice_writes_nothing(prj: Project) {
    let session = demo(prj);
    let (mut st, mut panel) = (WiringUi { filter: Filter::All, ..Default::default() }, PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    assert!(st.current.is_some(), "a wire to wire is the current one");
    let (rev, writes) = (session.history.rev, session.prj.writes());
    for _ in 0..2 {
        frame(|ui| {
            assert_eq!(st.checklist(ui, &session.prj, &session.analysis, &mut panel), vec![]);
            assert_eq!(st.workbench(ui, &session.prj, &session.analysis, &mut panel), vec![]);
        });
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
}

#[test]
fn drawing_the_checklist_and_the_workbench_twice_writes_nothing() {
    drawing_twice_writes_nothing(openecraft_core::sample::demo_project());
}

#[test]
fn a_cable_length_that_is_no_number_is_no_edit_of_the_3d_view() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.cables.first_mut().expect("the demo has cables").length = f32::NAN;
    drawing_twice_writes_nothing(prj);
}

#[test]
fn a_mark_is_one_step_on_a_copy_from_the_wires_of_the_analysis_and_goes_on_with_the_next_wire() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    let steps = st.steps(&session.prj, &session.analysis);
    let (wire, next) = (steps[0].wire, steps[1].wire);
    let w = session.analysis.wiring[wire].clone();
    assert_eq!(st.current, Some(w.key()));
    // Not the command `mark_wire`, which analyses the project anew: the step of the pane, from the wire it holds.
    let mut held = session.analysis.wiring.clone();
    held[wire].color = "held".into();
    session.analysis.wiring = held;
    let mark = |state, note: &str, advance| Action::Mark { wire, key: w.key(), state, note: note.into(), advance };
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Wired, " ok ", true)));
    let m = wiring::mark_of(&after, &w).unwrap();
    assert_eq!((m.mark, m.note.as_str(), m.color.as_str()), (Mark::Done, "ok", "held"));
    assert_eq!(st.current, Some(session.analysis.wiring[next].key()), "the next open wire");
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Problem, "too short", true)));
    assert_eq!(wiring::mark_of(&after, &w).unwrap().mark, Mark::Problem);
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Open, "", false)));
    assert!(wiring::mark_of(&after, &w).is_none());
}

#[test]
fn a_mark_of_a_moved_row_follows_the_ends_and_one_of_a_removed_wire_is_refused() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let w = session.analysis.wiring[1].clone();
    let moved = Action::Mark { wire: 0, key: w.key(), state: State::Wired, note: String::new(), advance: false };
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, moved));
    assert!(wiring::mark_of(&after, &w).is_some());
    let current = st.current.clone();
    let gone = Action::Mark { wire: 1, key: ("-Z1:1".into(), "-Z1:2".into()), state: State::Wired, note: String::new(), advance: true };
    let error = refused(&mut session, |se| st.apply(se, &mut panel, gone));
    assert!(error.contains("No routed wire"), "{error}");
    assert_eq!(st.current, current);
}

#[test]
fn removing_old_marks_is_one_step_on_a_copy() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.wiring_marks.push(openecraft_core::wiring::WiringMark { from: "-Z1:1".into(), to: "-Z1:2".into(), mark: Mark::Done, note: String::new(), color: String::new(), cross_section: String::new(), ..Default::default() });
    let mut session = demo(prj);
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let after = one_step(&mut session, "remove_stale_wire_marks", |se| st.apply(se, &mut panel, Action::RemoveStale));
    assert!(after.wiring_marks.is_empty());
}

#[test]
fn a_mark_and_an_edit_of_the_3d_view_of_one_frame_both_stay() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let w = session.analysis.wiring[0].clone();
    let mut viewed = project(&session);
    let item = &mut viewed.layout.enclosures[0].items[0];
    item.x += 10.0;
    let x = item.x;
    let actions = [Action::Mark { wire: 0, key: w.key(), state: State::Wired, note: String::new(), advance: true }, Action::View(openecraft_core::engine::diff(&session.prj, &viewed))];
    for action in actions {
        st.apply(&mut session, &mut panel, action).unwrap();
    }
    session.commit(true);
    assert_eq!(session.prj.layout.enclosures[0].items[0].x, x);
    assert!(wiring::mark_of(&session.prj, &w).is_some());
}

/// Issue #811: the workbench writes in the text styles of the theme, as the other panes do; its title is a heading.
#[test]
fn the_workbench_writes_no_larger_than_a_heading() {
    let session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    assert!(st.current.is_some());
    let (sizes, heading) = text_sizes(|ui| {
        st.workbench(ui, &session.prj, &session.analysis, &mut panel);
    });
    assert!(sizes.iter().all(|&s| s <= heading), "{sizes:?} larger than the heading {heading}");
    assert!(sizes.contains(&heading), "the title is a heading");
}

/// Issue #1657: the list scrolls to a wire picked in the 2D or 3D view, unless the setting is off.
#[test]
fn the_checklist_scrolls_to_a_wire_picked_in_the_view() {
    let session = demo(openecraft_core::sample::demo_project());
    for follow in [true, false] {
        let (mut st, mut panel) = (WiringUi { filter: Filter::All, follow, ..Default::default() }, PanelUi::default());
        let steps = st.steps(&session.prj, &session.analysis);
        let last = &session.analysis.wiring[steps.last().unwrap().wire];
        let title = format!("{} – {}\n", last.from, last.to);
        let ctx = egui::Context::default();
        let mut seen = |panel: &mut PanelUi| {
            let texts = texts_seen(&ctx, |ui| {
                st.sync(&session.prj, &session.analysis, panel);
                st.checklist(ui, &session.prj, &session.analysis, panel);
            });
            assert_eq!(st.current, panel.selected_wire);
            texts.iter().any(|t| t.starts_with(&title))
        };
        assert!(!seen(&mut panel), "the last wire is below the list");
        panel.selected_wire = Some(last.key());
        assert_eq!(seen(&mut panel), follow);
    }
}

#[test]
fn the_ends_are_connected_one_after_the_other_and_a_locked_wire_is_only_opened() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let ctx = egui::Context::default();
    let w = session.analysis.wiring[0].clone();
    st.select(&session.prj, &mut panel, &w);
    // The button of an end carries its connection point; the one of the wire is "Wired".
    let click = |session: &Session, st: &mut WiringUi, panel: &mut PanelUi, text: &str| crate::test_steps::click(&ctx, text, |ui| st.workbench(ui, &session.prj, &session.analysis, panel));
    let state = |a: &[Action]| a.iter().find_map(|a| if let Action::Mark { state, .. } = a { Some(*state) } else { None });
    let a = click(&session, &mut st, &mut panel, &w.from);
    assert_eq!(state(&a), Some(State::End(Side::From)));
    let run = |session: &mut Session, st: &mut WiringUi, panel: &mut PanelUi, state| {
        let action = Action::Mark { wire: 0, key: w.key(), state, note: String::new(), advance: false };
        st.apply(session, panel, action)
    };
    let after = one_step(&mut session, "set_wire_mark", |se| run(se, &mut st, &mut panel, State::End(Side::From)));
    assert_eq!(wiring::status(&after, &w), Status::OneEnd(Side::From));
    let after = one_step(&mut session, "set_wire_mark", |se| run(se, &mut st, &mut panel, State::End(Side::To)));
    assert_eq!(wiring::status(&after, &w), Status::Done);
    one_step(&mut session, "set_wire_mark", |se| run(se, &mut st, &mut panel, State::Locked));
    let error = refused(&mut session, |se| run(se, &mut st, &mut panel, State::Wired));
    assert!(error.contains("locked"), "{error}");
    let a = click(&session, &mut st, &mut panel, "Reset");
    assert_eq!(state(&a), Some(State::Open));
}

#[test]
fn wired_wires_are_checked_under_the_name_of_the_user() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let ctx = egui::Context::default();
    let mut panel = PanelUi::default();
    let mut st = WiringUi { checking: true, ..Default::default() };
    let (w, other) = (session.analysis.wiring[0].clone(), session.analysis.wiring[1].clone());
    for w in [&w, &other] {
        crate::app::edit_copy(&mut session, "set_wire_mark", |prj| wiring::set_state(prj, w, State::Wired, "")).unwrap();
    }
    st.select(&session.prj, &mut panel, &w);
    let verdict = |a: &[Action]| a.iter().find_map(|a| if let Action::Check { verdict, .. } = a { Some(*verdict) } else { None });
    let click = |session: &Session, st: &mut WiringUi, panel: &mut PanelUi, text: &str| crate::test_steps::click(&ctx, text, |ui| st.workbench(ui, &session.prj, &session.analysis, panel));
    let actions = click(&session, &mut st, &mut panel, "Correct");
    assert_eq!(verdict(&actions), Some(Some(Verdict::Correct)));
    let give = |verdict| Action::Check { wire: 0, key: w.key(), verdict, note: String::new(), advance: true };
    // Nobody checks without a name.
    let error = refused(&mut session, |se| st.apply(se, &mut panel, give(Some(Verdict::Correct))));
    assert!(error.contains("your name"), "{error}");
    st.user = "Anna".into();
    let after = one_step(&mut session, "check_wire", |se| st.apply(se, &mut panel, give(Some(Verdict::Correct))));
    let c = wiring::verdict_of(&after, &w).unwrap();
    assert_eq!((c.verdict, c.by.as_str(), c.date.clone()), (Verdict::Correct, "Anna", openecraft_ui::io::today()));
    assert_eq!(st.current, Some(other.key()), "on with the next wire to be checked");
    st.select(&session.prj, &mut panel, &w);
    assert_eq!(verdict(&click(&session, &mut st, &mut panel, "Wrong")), Some(Some(Verdict::Wrong)));
    assert_eq!(verdict(&click(&session, &mut st, &mut panel, "Take back")), Some(None));
    // A wire that is not wired has no verdict to give.
    st.select(&session.prj, &mut panel, &session.analysis.wiring[2].clone());
    assert!(crate::test_steps::texts_seen(&ctx, |ui| _ = st.workbench(ui, &session.prj, &session.analysis, &mut panel)).iter().all(|t| t != "Correct"));
    assert!(CheckFilter::ToCheck.shows(Check::ToCheck) && !CheckFilter::All.shows(Check::NotWired) && CheckFilter::Wrong.shows(Check::Wrong) && !CheckFilter::Checked.shows(Check::ToCheck));
}

#[test]
fn a_code_selects_its_wire_and_the_next_one_when_it_comes_again() {
    let session = demo(openecraft_core::sample::demo_project());
    let (prj, an) = (&session.prj, &session.analysis);
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let count = |code: &str| openecraft_harness_formats::workshop_code::wires(prj, an, code).len();
    let devices = an.wiring.iter().map(|w| w.from.rsplit_once(':').unwrap().0);
    let device = devices.max_by_key(|d| count(d)).unwrap();
    let hits = count(device);
    assert!(hits > 1);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..hits {
        st.find(prj, an, &mut panel, device);
        st.sync(prj, an, &mut panel);
        seen.insert(st.current.clone().unwrap());
    }
    assert_eq!(seen.len(), hits);
    // Nothing has the code: the current wire stays.
    let current = st.current.clone();
    st.find(prj, an, &mut panel, "no such code");
    assert_eq!(st.current, current);
    // The wires of another enclosure than the one shown are found too.
    if prj.layout.enclosures.len() > 1 {
        let w = an.wiring.last().unwrap();
        st.enclosure = (0..prj.layout.enclosures.len()).find(|e| !w.in_enclosure(*e));
        st.find(prj, an, &mut panel, &w.from);
        assert!(st.current.as_ref().is_some_and(|(a, b)| *a == w.from || *b == w.from));
    }
}
