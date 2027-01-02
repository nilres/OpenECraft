use super::*;
use crate::app::testkit::{click, click_nth};
use openecraft_api::Plugins;
use openecraft_core::geom::p;
use openecraft_core::model::{InterruptionMode, Project, SymbolInst};

/// Nothing keeps a page.
const FREE: PageLimits<'static> = PageLimits { shared: None, sections: Vec::new() };

/// A session with two interruption points `A`, one `B` and one that is no interruption point.
fn session(mode: InterruptionMode) -> (Session, Vec<u64>) {
    let mut prj = Project::default();
    prj.xref.interruptions = mode;
    let mut ids = Vec::new();
    for (sym, x, name) in [("intr", 60.0, "A"), ("intr", 140.0, "A"), ("intr", 220.0, "B"), ("pot_l1", 260.0, "C")] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, 100.0), label: name.into(), ..Default::default() });
        ids.push(id);
    }
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    (session, ids)
}

#[test]
fn the_names_have_their_points_and_say_which_has_no_counterpart() {
    let (session, ids) = session(InterruptionMode::All);
    let names = names_of(&session);
    let found: Vec<(&str, Vec<u64>, Vec<usize>)> = names.iter().map(|n| (n.name.as_str(), n.points.iter().map(|p| p.at.sym_id).collect(), n.points.iter().map(|p| p.targets.len()).collect())).collect();
    assert_eq!(found, [("A", vec![ids[0], ids[1]], vec![1, 1]), ("B", vec![ids[2]], vec![0])]);
    assert!(names.iter().all(|n| !n.ordered && !n.by_hand));
}

#[test]
fn a_click_shows_sorts_and_places() {
    let (session, ids) = session(InterruptionMode::Chain);
    let mut pane = InterruptionsPane::default();
    let ctx = egui::Context::default();
    let none = egui::Modifiers::NONE;
    let reference = names_of(&session)[0].points[1].reference.clone();
    click(&ctx, "A (2)", none, &mut |ui| pane.ui(&session, true, &FREE, &BTreeSet::new(), ui));
    // The first text with the reference is what the point before refers to.
    let asked = click_nth(&ctx, &reference, 1, egui::PointerButton::Primary, none, &mut |ui| pane.ui(&session, true, &FREE, &BTreeSet::new(), ui));
    assert_eq!((asked.jump, asked.place, asked.steps.len()), (Some((0, ids[1])), None, 0));
    pane.only_alone = true;
    let (_, texts) = crate::app::testkit::frame(&ctx, Vec::new(), &mut |ui| pane.ui(&session, true, &FREE, &BTreeSet::new(), ui));
    let shown = |t: &str| texts.iter().any(|x| x.0 == t);
    assert!(shown("B (1)") && !shown("A (2)"));
    pane.filter = "a".into();
    let (_, texts) = crate::app::testkit::frame(&ctx, Vec::new(), &mut |ui| pane.ui(&session, true, &FREE, &BTreeSet::new(), ui));
    assert!(texts.iter().all(|x| x.0 != "B (1)"));
}

/// A released page keeps the order: a new one would write to its point.
#[test]
fn the_order_of_points_on_a_released_page_stays() {
    for locked in [false, true] {
        let (session, ids) = session(InterruptionMode::Pairs);
        let mut prj = Project::clone(&session.prj);
        prj.pages[0].locked = locked;
        let all: Vec<Loc> = openecraft_core::index::Index::build(&prj).interruption_points(&prj, "A");
        assert_eq!(all.iter().map(|l| l.sym_id).collect::<Vec<_>>(), ids[..2]);
        assert_eq!(order_kept(&prj, &FREE, &all).is_some(), locked);
    }
}

/// The points selected on the page take the name of another, or all its data. The buttons are there only for a selection.
#[test]
fn the_selected_points_take_a_name_or_the_data_of_a_point() {
    use crate::app::drawing_ui::steps::drawing_step;
    let (mut session, ids) = session(InterruptionMode::All);
    let plugins = Plugins::new(Vec::<String>::new());
    drawing_step(&mut session, &plugins, Step::InterruptionName(0, vec![(2, ids[2])], "A".into())).unwrap();
    session.refresh(&plugins, false);
    let names = names_of(&session);
    assert_eq!((names.len(), names[0].points.len()), (1, 3));
    drawing_step(&mut session, &plugins, Step::InterruptionName(0, vec![(2, ids[2])], "B".into())).unwrap();
    drawing_step(&mut session, &plugins, Step::InterruptionData(vec![ids[0]], ids[2])).unwrap();
    session.refresh(&plugins, false);
    let found: Vec<(String, usize)> = names_of(&session).into_iter().map(|n| (n.name, n.points.len())).collect();
    assert_eq!(found, [("A".to_string(), 1), ("B".to_string(), 2)]);
}
