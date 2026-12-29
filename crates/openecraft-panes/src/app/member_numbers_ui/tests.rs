use super::*;
use crate::app::engineering::steps::{engineering_step, Step};
use crate::app::engineering::{strips_pane, EngineeringUi};
use crate::app::plugs_ui::{plugs_pane, PlugsUi};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::{plugs, strips};

/// The marks of the rows as clicks on their boxes set them.
#[test]
fn a_click_with_shift_marks_the_rows_between() {
    let ctx = egui::Context::default();
    let mut st = NumberingUi::default();
    let rows = [1, 2, 3, 4, 5];
    // Clicks the box of row `id`, which stands left of its number.
    let click = |st: &mut NumberingUi, id: u64, modifiers: egui::Modifiers| {
        let mut draw = |ui: &mut egui::Ui| {
            for id in rows {
                ui.horizontal(|ui| {
                    st.mark(ui, &rows, id);
                    ui.label(format!("row {id}"));
                });
            }
        };
        crate::app::testkit::frame(&ctx, vec![], &mut draw);
        let (_, texts) = crate::app::testkit::frame(&ctx, vec![], &mut draw);
        let text = texts.iter().find(|(t, _)| *t == format!("row {id}")).unwrap().1;
        let pos = egui::pos2(text.left() - 16.0, text.center().y);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
        crate::app::testkit::frame(&ctx, vec![egui::Event::PointerMoved(pos), egui::Event::ModifiersChanged(modifiers)], &mut draw);
        crate::app::testkit::frame(&ctx, vec![button(true)], &mut draw);
        crate::app::testkit::frame(&ctx, vec![button(false)], &mut draw);
    };
    click(&mut st, 2, Default::default());
    assert_eq!(st.ids(), [2]);
    click(&mut st, 4, egui::Modifiers::SHIFT);
    assert_eq!(st.ids(), [2, 3, 4]);
    click(&mut st, 3, Default::default());
    assert_eq!(st.ids(), [2, 4]);
    // Rows that are gone lose their marks.
    st.keep(&[1, 2]);
    assert_eq!(st.ids(), [2]);
}

#[test]
fn the_number_button_of_the_strip_pane_numbers_the_marked_terminals_in_one_step() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let ids: Vec<u64> = strips::terminals(&session.prj, "-X1").iter().map(|t| t.id).collect();
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.open = true;
    st.numbering.rule.start = 20;
    st.numbering.marked = [ids[1], ids[2]].into();
    let out = crate::app::testkit::click(&ctx, tr("Assign numbers"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    let [step @ Step::Number { .. }] = out.steps.as_slice() else { panic!("{:?}", out.steps) };
    let rev = session.history.rev;
    let message = engineering_step(&mut session, &plugins, &Default::default(), &mut Default::default(), step.clone()).unwrap();
    assert_eq!(message.as_deref(), Some("-X1: 2 terminals renumbered"));
    let labels = |s: &Session| strips::terminals(&s.prj, "-X1").into_iter().map(|t| t.label).collect::<Vec<_>>();
    assert_eq!(labels(&session), ["1", "20", "21", "PE"]);
    assert_eq!(session.history.rev, rev + 1);
    session.undo();
    assert_eq!(labels(&session), ["1", "2", "3", "PE"]);
}

#[test]
fn the_number_button_of_the_plug_pane_numbers_both_sides_of_a_coupled_plug() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::example("connector_handling").unwrap(), None);
    session.refresh(&plugins, false);
    let mut st = PlugsUi::default();
    st.plug = "-X2".into();
    st.numbering.open = true;
    st.numbering.rule = Numbering { start: 11, letters: Letters::Replace, ..Default::default() };
    let out = crate::app::testkit::click(&ctx, tr("Assign numbers"), Default::default(), &mut |ui| plugs_pane(&mut session, &plugins, &mut Default::default(), &mut st, &[], ui));
    assert_eq!(out.error, None);
    let pins = plugs::designations(&session.prj, "-X2");
    assert!(!pins.is_empty() && pins.iter().enumerate().all(|(n, l)| *l == (n + 11).to_string()), "{pins:?}");
    let mates = plugs::designations(&session.prj, "-X3");
    assert!(pins.iter().all(|l| mates.contains(l)), "{mates:?}");
}

/// Roadmap F08.12: the marked rows go to the end in one step.
#[test]
fn the_marked_rows_move_together() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let ids: Vec<u64> = strips::terminals(&session.prj, "-X1").iter().map(|t| t.id).collect();
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.marked = [ids[0], ids[2]].into();
    let out = crate::app::testkit::click(&ctx, tr("Marked rows to the end"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    let [step @ Step::MoveMarked { .. }] = out.steps.as_slice() else { panic!("{:?}", out.steps) };
    let rev = session.history.rev;
    engineering_step(&mut session, &plugins, &Default::default(), &mut Default::default(), step.clone()).unwrap();
    assert_eq!(strips::terminals(&session.prj, "-X1").iter().map(|t| t.id).collect::<Vec<_>>(), [ids[1], ids[3], ids[0], ids[2]]);
    assert_eq!(session.history.rev, rev + 1);
}

/// Terminals that a working section keeps are not numbered or moved with the marked ones.
#[test]
fn what_a_working_section_keeps_is_not_numbered_or_moved() {
    use openecraft_core::collab::held;
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    for t in strips::terminals(&prj, "-X1") {
        prj.pages[t.page].description = "Kept".into();
    }
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Page, filter: "page.description = \"Kept\"".into(), working_section: true, ..Default::default() });
    let limit = held::take(&prj, "sub", "Kept").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let sections = [Arc::new(held::read_only(&prj))];
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    let ids: Vec<u64> = strips::terminals(&session.prj, "-X1").iter().map(|t| t.id).collect();
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.open = true;
    st.numbering.rule.start = 20;
    st.numbering.marked = ids.iter().copied().collect();
    for button in ["Assign numbers", "Marked rows to the end"] {
        let out = crate::app::testkit::click(&ctx, tr(button), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &sections, ui));
        assert!(out.steps.is_empty(), "{button}: {:?}", out.steps);
    }
    let changes = openecraft_core::member_numbers::plan_terminals(&session.prj, &session.analysis.netlist, &session.analysis.connections, "-X1", &[], &st.numbering.rule).unwrap();
    assert!(!changes.is_empty() && open_changes(&session.prj, changes.clone(), &[]).is_ok());
    assert!(open_changes(&session.prj, changes, &sections).unwrap_err().contains("Kept"));
}

/// A terminal on no page yet is judged as well: a working section lets nobody change it.
#[test]
fn a_working_section_keeps_the_terminals_not_placed_yet() {
    use openecraft_core::collab::held;
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let pattern = openecraft_core::terminal_gen::Pattern::read("1", 3, false).unwrap();
    openecraft_core::terminal_gen::generate(&mut prj, "-X90", &pattern).unwrap();
    prj.pages[0].description = "Kept".into();
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Page, filter: "page.description = \"Kept\"".into(), working_section: true, ..Default::default() });
    let limit = held::take(&prj, "sub", "Kept").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let sections = [Arc::new(held::read_only(&prj))];
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    let mut st = EngineeringUi { strip: "-X90".into(), ..Default::default() };
    st.numbering.open = true;
    st.numbering.rule.start = 20;
    let out = crate::app::testkit::click(&ctx, tr("Assign numbers"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &sections, ui));
    assert_eq!(out.steps.is_empty(), sections[0].unplaced().is_some());
    let changes = openecraft_core::member_numbers::plan_terminals(&session.prj, &session.analysis.netlist, &session.analysis.connections, "-X90", &[], &st.numbering.rule).unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(open_changes(&session.prj, changes, &sections).err().as_deref(), sections[0].unplaced());
}

/// A rule saved as a scheme by the strip pane is offered to the plugs, and removed again.
#[test]
fn the_card_saves_and_removes_a_scheme() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.open = true;
    st.numbering.rule = Numbering { start: 20, levels: Levels::Block, ..Default::default() };
    let click = |session: &mut Session, st: &mut EngineeringUi, button: &'static str| {
        let out = crate::app::testkit::click(&ctx, tr(button), Default::default(), &mut |ui| strips_pane(session, &plugins, st, true, &[], ui));
        for step in &out.steps {
            engineering_step(session, &plugins, &Default::default(), &mut Default::default(), step.clone()).unwrap();
        }
        out.steps.len()
    };
    // Without a name nothing is saved.
    assert_eq!(click(&mut session, &mut st, "Save scheme"), 0);
    st.numbering.name = "Motors".into();
    let rev = session.history.rev;
    assert_eq!(click(&mut session, &mut st, "Save scheme"), 1);
    assert_eq!(session.history.rev, rev + 1);
    let [scheme] = session.prj.member_numberings.as_slice() else { panic!("{:?}", session.prj.member_numberings) };
    assert_eq!((scheme.name.as_str(), &scheme.rule), ("Motors", &st.numbering.rule));
    // The same rule again is nothing to save.
    assert_eq!(click(&mut session, &mut st, "Save scheme"), 0);
    assert_eq!(click(&mut session, &mut st, "Remove scheme"), 1);
    assert!(session.prj.member_numberings.is_empty());
    crate::app::testkit::frame(&ctx, vec![], &mut |ui| _ = strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert!(st.numbering.scheme.is_empty() && st.numbering.rule.start == 20);
}

/// Roadmap F08.5: the marked terminals become main terminals, and the menu of an area gives it a part.
#[test]
fn the_strip_pane_makes_main_terminals_and_gives_an_area_its_part() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let ids: Vec<u64> = strips::terminals(&session.prj, "-X1").iter().map(|t| t.id).collect();
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.marked = [ids[1]].into();
    let run = |session: &mut Session, out: &[Step]| {
        for step in out {
            engineering_step(session, &plugins, &Default::default(), &mut Default::default(), step.clone()).unwrap();
        }
    };
    let out = crate::app::testkit::click(&ctx, tr("Make main terminals"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert_eq!(out.steps, [Step::SetMain { strip: "-X1".into(), ids: vec![ids[1]], main: true }]);
    run(&mut session, &out.steps);
    session.refresh(&plugins, false);
    let mains = |s: &Session| strips::areas::areas(&s.prj, "-X1").iter().filter_map(|a| a.main).collect::<Vec<_>>();
    assert_eq!(mains(&session), [ids[1]]);
    run(&mut session, &[Step::AreaPart { strip: "-X1".into(), id: ids[1], part: "GEN.TB-DISC-4".into() }]);
    assert_eq!(strips::areas::areas(&session.prj, "-X1")[1].part, "GEN.TB-DISC-4");
    session.refresh(&plugins, false);
    let (_, texts) = crate::app::testkit::frame(&ctx, vec![], &mut |ui| _ = strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert!(texts.iter().any(|(t, _)| t.contains("GEN.TB-DISC-4")), "the area shows its part");
    // The marked terminal after it takes its place, with the part.
    st.numbering.marked = [ids[2]].into();
    let out = crate::app::testkit::click(&ctx, tr("Main terminal of its area"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert_eq!(out.steps, [Step::AssignMain { strip: "-X1".into(), id: ids[2] }]);
    run(&mut session, &out.steps);
    session.refresh(&plugins, false);
    assert_eq!((mains(&session), strips::areas::areas(&session.prj, "-X1")[1].part.as_str()), (vec![ids[2]], "GEN.TB-DISC-4"));
    let out = crate::app::testkit::click(&ctx, tr("Use main terminals"), Default::default(), &mut |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    run(&mut session, &out.steps);
    assert!(mains(&session).is_empty() && session.prj.strips["-X1"].no_main_terminals);
}

/// Roadmap F08.13: the list of the card gives its designations; switched off, numbers are given again.
#[test]
fn the_card_numbers_by_a_list() {
    let ctx = egui::Context::default();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let rule = Numbering { designations: Numbering::read_designations("U1,V1,W1"), ..Default::default() };
    openecraft_core::model::member_numbering::set(&mut prj, openecraft_core::model::member_numbering::MemberNumbering { name: "Motor".into(), rule: rule.clone() }).unwrap();
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    st.numbering.open = true;
    let click = |session: &mut Session, st: &mut EngineeringUi, text: &'static str| crate::app::testkit::click(&ctx, text, Default::default(), &mut |ui| strips_pane(session, &plugins, st, true, &[], ui)).steps;
    assert!(click(&mut session, &mut st, tr("Designations from a list")).is_empty());
    assert_eq!(st.numbering.list.as_deref(), Some(""));
    st.numbering.rule = rule;
    let steps = click(&mut session, &mut st, tr("Assign numbers"));
    let [step] = steps.as_slice() else { panic!("{steps:?}") };
    engineering_step(&mut session, &plugins, &Default::default(), &mut Default::default(), step.clone()).unwrap();
    assert_eq!(strips::terminals(&session.prj, "-X1").iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["U1", "V1", "W1", "PE"]);
    click(&mut session, &mut st, tr("Designations from a list"));
    assert!(st.numbering.list.is_none() && st.numbering.rule.designations.is_empty());
}
