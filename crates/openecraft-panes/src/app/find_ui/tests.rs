use super::*;
use crate::app::testkit::{click, frame};

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

#[test]
fn a_saved_search_finds_the_same_after_a_restart() {
    let mut session = session();
    let mut st = FindUi { this_page: true, ..Default::default() };
    st.query = Query { text: "k*".into(), mode: Mode::Wildcard, kinds: vec![Kind::Device], pages: vec![7], ..Default::default() };
    st.save("  Relays ");
    let found = search::find(&session.prj, &Query { pages: Vec::new(), ..st.query.clone() }).unwrap();
    assert!(!found.is_empty());
    // As the settings keep them.
    let kept: Vec<SavedSearch> = serde_json::from_str(&serde_json::to_string(&st.saved).unwrap()).unwrap();
    let mut st = FindUi::new(kept);
    assert_eq!((st.saved[0].name.as_str(), st.saved[0].this_page, st.saved[0].query.pages.len()), ("Relays", true, 0));
    st.saved[0].this_page = false;

    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| assert_eq!(find_pane(&mut session, &mut st, ui).notice, None);
    click(&ctx, "Saved searches", egui::Modifiers::NONE, &mut draw);
    click(&ctx, "Relays", egui::Modifiers::NONE, &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    assert_eq!((st.searched, st.query.mode, &st.hits), (true, Mode::Wildcard, &found), "chosen and run in one click");
}

#[test]
fn a_search_saved_under_a_name_in_use_replaces_it() {
    let mut st = FindUi::default();
    for (name, text) in [("b", "1"), ("a 10", "2"), ("a 2", "3"), ("b", "4"), (" ", "5")] {
        st.query.text = text.into();
        st.save(name);
    }
    assert_eq!(st.saved.iter().map(|s| (s.name.as_str(), s.query.text.as_str())).collect::<Vec<_>>(), [("a 2", "3"), ("a 10", "2"), ("b", "4")]);
    (st.searched, st.rev) = (true, 3);
    st.load(0);
    assert_eq!((st.query.text.as_str(), st.searched, st.rev), ("3", false, 0));
    st.load(9);
    assert_eq!(st.query.text, "3", "no such search");
}
