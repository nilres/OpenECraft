use super::*;
use super::super::test_steps::{last_step, project};
// uses of the module
use crate::dock::{LeftTab, Pane, ToolPane};
use crate::session::Session;
use openecraft_core::search::{self, Kind, Query};

#[test]
fn replacing_a_project_discards_page_references_but_keeps_find_criteria() {
    let mut old = openecraft_core::model::Project::default();
    old.pages = vec![old.pages[0].clone(); 6].into();
    old.pages[5].description = "Previous project marker".into();
    let mut st = FindUi {
        open: true, query: Query { text: "Previous project marker".into(), case_sensitive: true, ..Default::default() },
        with: "Replacement marker".into(), searched: true, rev: 0, ..Default::default()
    };
    st.hits = search::find(&old, &st.query).unwrap();
    assert!(st.hits.iter().any(|h| h.page == Some(5)));
    let next = openecraft_core::model::Project::default();
    assert!(st.hits.iter().any(|h| h.page.is_some_and(|p| p >= next.pages.len())));
    // A newly opened project's history can have the same revision as the old one.
    st.clear_results();
    assert!(st.hits.is_empty());
    assert!(!st.searched);
    assert!(st.open);
    assert!(st.query.case_sensitive);
    assert_eq!(st.query.text, "Previous project marker");
    assert_eq!(st.with, "Replacement marker");
    assert!(search::find(&next, &st.query).unwrap().is_empty());
}

#[test]
fn hits_without_a_page_lead_to_their_pane() {
    assert_eq!(pane_of(Kind::Part), Some(Pane::Tool(ToolPane::Parts)));
    assert_eq!(pane_of(Kind::Cable), Some(Pane::Tool(ToolPane::Cables)));
    assert_eq!(pane_of(Kind::Device), Some(Pane::Navigator(LeftTab::Devices)));
    // Hits of these kinds are always on a page.
    assert_eq!(pane_of(Kind::Text), None);
}

/// A query for the description of the first page that has one, whole and in its case.
fn page_query(session: &Session) -> Query {
    let text = session.prj.pages.iter().map(|p| p.description.clone()).find(|d| !d.trim().is_empty()).expect("a page description");
    Query { text, case_sensitive: true, kinds: vec![Kind::Page], ..Default::default() }
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let query = page_query(&session);
    let mut st = FindUi { open: true, query, with: "Other".into(), ..Default::default() };
    let (rev, writes, before) = (session.history.rev, session.prj.writes(), project(&session));
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
            let out = find_pane(&mut session, &mut st, ui);
            assert_eq!(out, FindOut::default());
        })
        .drop_without_applying_deltas();
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
    assert_eq!(project(&session), before);
}

#[test]
fn replacing_everywhere_is_one_named_step_with_exact_undo_and_redo() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let query = page_query(&session);
    let (before, rev) = (project(&session), session.history.rev);
    let n = find_step(&mut session, Step::ReplaceAll(query.clone(), "Other".into())).unwrap();
    assert!(n >= 1);
    let after = project(&session);
    assert_ne!(after, before);
    assert_eq!(n, before.pages.iter().filter(|p| !p.locked && p.description == query.text).count());
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_step(&session), "replace_all");
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(project(&session), after);
}

#[test]
fn a_replacement_that_finds_nothing_writes_nothing_and_records_no_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let query = Query { text: "no page says this at all".into(), ..Default::default() };
    let (before, rev, writes) = (project(&session), session.history.rev, session.prj.writes());
    assert_eq!(find_step(&mut session, Step::ReplaceAll(query, "x".into())), Ok(0));
    assert_eq!((project(&session), session.history.rev), (before, rev));
    assert!(!session.has_open_ops());
    assert_eq!(session.prj.writes(), writes);
}

#[test]
fn a_replacement_commits_an_edit_still_open_as_a_step_of_its_own() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let query = page_query(&session);
    let rev = session.history.rev;
    let mut potentials = session.prj.potentials.clone();
    potentials.push(Default::default());
    session.apply_ops(vec![openecraft_core::engine::Op::Typed(openecraft_core::engine::TypedOp::set_field(
        openecraft_core::engine::FieldValue::potentials(session.prj.potentials.clone()),
        openecraft_core::engine::FieldValue::potentials(potentials),
    ))]).unwrap();
    find_step(&mut session, Step::ReplaceAll(query, "Other".into())).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    assert!(!session.has_open_ops());
}

#[test]
fn the_chosen_hits_alone_are_replaced_in_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    for i in 0..5 {
        prj.pages[i].description = format!("Zeta {i}");
    }
    let mut session = Session::new(prj, None);
    let query = Query { kinds: vec![Kind::Page], ..Query::new("Zeta") };
    let hits = search::find(&session.prj, &query).unwrap();
    assert_eq!(hits.len(), 5);
    let chosen = [0, 2, 4].map(|i: usize| hits[i].key.clone()).into();
    let before = project(&session);
    let rev = session.history.rev;
    assert_eq!(find_step(&mut session, Step::ReplaceChosen(query, "Eta".into(), chosen)), Ok(3));
    assert_eq!(session.history.rev, rev + 1);
    let now: Vec<String> = (0..5).map(|i| session.prj.pages[i].description.clone()).collect();
    assert_eq!(now, ["Eta 0", "Zeta 1", "Eta 2", "Zeta 3", "Eta 4"]);
    session.undo();
    assert_eq!(project(&session), before);
}

#[test]
fn next_and_previous_go_round_the_hits_on_pages() {
    let hit = |page: Option<usize>, item| search::Hit { kind: Kind::Text, page, item, text: "x".into(), key: String::new() };
    let mut st = FindUi { hits: vec![hit(Some(0), 1), hit(None, 2), hit(Some(9), 3), hit(Some(1), 4)], ..Default::default() };
    // The hit without a page and the one on a page that is gone are passed over.
    assert_eq!([st.step(true, 2), st.step(true, 2), st.step(true, 2)], [Some((0, 1)), Some((1, 4)), Some((0, 1))]);
    assert_eq!([st.step(false, 2), st.step(false, 2)], [Some((1, 4)), Some((0, 1))]);
    st.clear_results();
    assert_eq!((st.step(true, 2), st.step(false, 2)), (None, None));
}

#[test]
fn hits_on_a_page_deleted_since_are_drawn_without_it() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = FindUi { searched: true, hits: vec![search::Hit { kind: Kind::Text, page: Some(session.prj.pages.len()), item: 1, text: "gone".into(), key: "text:1".into() }], ..Default::default() };
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        find_pane(&mut session, &mut st, ui);
    })
    .drop_without_applying_deltas();
}
