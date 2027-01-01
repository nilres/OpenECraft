use super::*;
use crate::test_steps::{last_step, project, refused, text_sizes, texts_seen};

#[test]
fn filters_split_the_checklist() {
    assert!(Filter::Todo.shows(Status::Open) && Filter::Todo.shows(Status::Changed) && Filter::Todo.shows(Status::Problem));
    assert!(!Filter::Todo.shows(Status::Done));
    assert!(Filter::Mounted.shows(Status::Done) && Filter::Mounted.shows(Status::Changed));
    assert!(!Filter::Mounted.shows(Status::Open) && !Filter::Mounted.shows(Status::Problem));
    assert!([Status::Open, Status::Done, Status::Changed, Status::Problem].into_iter().all(|s| Filter::All.shows(s)));
}

#[test]
fn every_status_has_its_own_icon() {
    let badges: std::collections::BTreeSet<StepBadge> = [Status::Open, Status::Done, Status::Changed, Status::Problem].into_iter().map(badge_of).collect();
    assert_eq!(badges.len(), 4);
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// The demo with its analysis: it has panel items to mount.
fn demo(prj: Project) -> Session {
    let mut session = Session::new(prj, None);
    session.analysis = Analysis::build(&session.prj);
    session
}

fn demo_project() -> Project {
    let prj = openecraft_core::sample::demo_project();
    assert!(mounting::steps(&prj, None).len() > 1, "the demo has panel items");
    prj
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
    let (mut st, mut panel) = (MountingUi { active: true, filter: Filter::All, ..Default::default() }, PanelUi::default());
    st.sync(&session.prj, &mut panel);
    assert!(st.current.is_some(), "an item to mount is the current one");
    let (rev, writes) = (session.history.rev, session.prj.writes());
    for _ in 0..2 {
        frame(|ui| {
            assert_eq!(st.checklist(ui, &session.prj, &mut panel), vec![]);
            assert_eq!(st.workbench(ui, &session.prj, &session.analysis, &mut panel), vec![]);
        });
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
}

#[test]
fn drawing_the_checklist_and_the_workbench_twice_writes_nothing() {
    drawing_twice_writes_nothing(demo_project());
}

#[test]
fn a_cable_length_that_is_no_number_is_no_edit_of_the_3d_view() {
    let mut prj = demo_project();
    prj.cables.first_mut().expect("the demo has cables").length = f32::NAN;
    drawing_twice_writes_nothing(prj);
}

#[test]
fn a_mark_is_one_step_of_mark_mounted_and_goes_on_with_the_next_item() {
    let mut session = demo(demo_project());
    let (plugins, mut st, mut panel) = (plugins(), MountingUi::default(), PanelUi::default());
    st.sync(&session.prj, &mut panel);
    let steps = mounting::steps(&session.prj, None);
    let s = steps[0].clone();
    assert_eq!(st.current, Some((s.enclosure, s.id)));
    let mark = |mark, note: &str, advance| Action::Mark { id: s.id, mark, note: note.into(), advance };
    let after = one_step(&mut session, "mark_mounted", |se| st.apply(se, &plugins, &mut panel, mark(Some(Mark::Done), " cutout ok ", true)));
    let m = mounting::mark_of(&after, s.id).unwrap();
    assert_eq!((m.mark, m.note.as_str()), (Mark::Done, "cutout ok"));
    assert_eq!(st.current, Some((steps[1].enclosure, steps[1].id)), "the next open item");
    let after = one_step(&mut session, "mark_mounted", |se| st.apply(se, &plugins, &mut panel, mark(Some(Mark::Problem), "part missing", true)));
    assert_eq!(mounting::mark_of(&after, s.id).unwrap().mark, Mark::Problem);
    let after = one_step(&mut session, "mark_mounted", |se| st.apply(se, &plugins, &mut panel, mark(None, "", false)));
    assert!(mounting::mark_of(&after, s.id).is_none());
}

#[test]
fn a_mark_of_a_removed_item_is_refused_and_does_not_go_on() {
    let mut session = demo(demo_project());
    let (plugins, mut st, mut panel) = (plugins(), MountingUi::default(), PanelUi::default());
    st.sync(&session.prj, &mut panel);
    let current = st.current;
    let gone = Action::Mark { id: u64::MAX >> 12, mark: Some(Mark::Done), note: String::new(), advance: true };
    let error = refused(&mut session, |se| st.apply(se, &plugins, &mut panel, gone));
    assert!(error.contains("No panel item"), "{error}");
    assert_eq!(st.current, current);
}

#[test]
fn removing_old_marks_is_one_step_of_remove_old_mounting_marks() {
    let mut prj = demo_project();
    prj.mounting_marks.push(openecraft_core::mounting::MountingMark { item: u64::MAX >> 12, mark: Mark::Done, note: String::new(), x: 0.0, y: 0.0, part: String::new() });
    let mut session = demo(prj);
    let (plugins, mut st, mut panel) = (plugins(), MountingUi::default(), PanelUi::default());
    let after = one_step(&mut session, "remove_old_mounting_marks", |se| st.apply(se, &plugins, &mut panel, Action::RemoveStale));
    assert!(mounting::stale(&after).is_empty());
}

/// The ops of the 3D view moving the item of the step `s` 10 mm to the right in `prj`.
fn moved(prj: &Project, s: &mounting::Step) -> Vec<TypedOp> {
    let mut after = prj.clone();
    after.layout.enclosures[s.enclosure].items[s.item].x += 10.0;
    openecraft_core::engine::diff(prj, &after)
}

#[test]
fn the_edits_of_the_3d_view_are_one_step() {
    let mut session = demo(demo_project());
    let (plugins, mut st, mut panel) = (plugins(), MountingUi::default(), PanelUi::default());
    let s = mounting::steps(&session.prj, None)[0].clone();
    let x = session.prj.layout.enclosures[s.enclosure].items[s.item].x;
    let ops = moved(&session.prj, &s);
    let after = one_step(&mut session, "", |se| st.apply(se, &plugins, &mut panel, Action::View(ops)));
    assert_eq!(after.layout.enclosures[s.enclosure].items[s.item].x, x + 10.0);
}

#[test]
fn a_mark_and_an_edit_of_the_3d_view_of_one_frame_both_stay() {
    let mut session = demo(demo_project());
    let (plugins, mut st, mut panel) = (plugins(), MountingUi::default(), PanelUi::default());
    let s = mounting::steps(&session.prj, None)[0].clone();
    let x = session.prj.layout.enclosures[s.enclosure].items[s.item].x;
    // As the workbench gives them: the buttons first, then the view drawn on the same project.
    let actions = [Action::Mark { id: s.id, mark: Some(Mark::Done), note: String::new(), advance: true }, Action::View(moved(&session.prj, &s))];
    for action in actions {
        st.apply(&mut session, &plugins, &mut panel, action).unwrap();
    }
    session.commit(true);
    let it = &session.prj.layout.enclosures[s.enclosure].items[s.item];
    assert_eq!(it.x, x + 10.0);
    assert_eq!(mounting::mark_of(&session.prj, s.id).map(|m| m.mark), Some(Mark::Done));
}

/// Issue #811: the workbench writes in the text styles of the theme, as the other panes do; its title is a heading.
#[test]
fn the_workbench_writes_no_larger_than_a_heading() {
    let session = demo(demo_project());
    let (mut st, mut panel) = (MountingUi::default(), PanelUi::default());
    st.sync(&session.prj, &mut panel);
    assert!(st.current.is_some());
    let (sizes, heading) = text_sizes(|ui| {
        st.workbench(ui, &session.prj, &session.analysis, &mut panel);
    });
    assert!(sizes.iter().all(|&s| s <= heading), "{sizes:?} larger than the heading {heading}");
    assert!(sizes.contains(&heading), "the title is a heading");
}

/// Issue #1657: the list scrolls to an item picked in the 2D or 3D view, unless the setting is off.
#[test]
fn the_checklist_scrolls_to_an_item_picked_in_the_view() {
    let session = demo(demo_project());
    for follow in [true, false] {
        let (mut st, mut panel) = (MountingUi { active: true, filter: Filter::All, follow, ..Default::default() }, PanelUi::default());
        let steps = st.steps(&session.prj);
        let last = steps.last().unwrap();
        let it = item_of(&session.prj, last);
        let (title, place) = (format!("{}\n", mounting::item_title(it)), format!("X {:.0} · Y {:.0} ·", it.x, it.y));
        let ctx = egui::Context::default();
        let mut seen = |panel: &mut PanelUi| {
            let texts = texts_seen(&ctx, |ui| {
                st.sync(&session.prj, panel);
                st.checklist(ui, &session.prj, panel);
            });
            texts.iter().any(|t| t.starts_with(&title) && t.contains(&place))
        };
        assert!(!seen(&mut panel), "the last item is below the list");
        panel.selection = [last.id].into_iter().collect();
        assert_eq!(seen(&mut panel), follow);
    }
}

#[test]
fn a_code_selects_the_item_of_its_tag_also_in_another_enclosure() {
    let mut prj = demo_project();
    let mut other = prj.layout.enclosures[0].clone();
    other.items.clear();
    prj.layout.enclosures.push(other);
    let (mut st, mut panel) = (MountingUi { enclosure: Some(prj.layout.enclosures.len() - 1), ..Default::default() }, PanelUi::default());
    st.find(&prj, &mut panel, "-S1");
    st.sync(&prj, &mut panel);
    let (e, id) = st.current.unwrap();
    assert_eq!(prj.layout.enclosures[e].item(id).unwrap().tag, "-S1");
    assert_eq!(st.enclosure, None);
    st.find(&prj, &mut panel, "no such code");
    assert_eq!(st.current, Some((e, id)));
}
