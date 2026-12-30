use super::*;
use crate::app::testkit;
use crate::test_steps::one_step;
use openecraft_api::Plugins;
use openecraft_core::model::{Page, PageKind, SymbolInst};

/// Pages of =A1+C1, =A1+C2 and =B1+C1; -K1 of the first page has a function on the last one too.
fn project() -> Project {
    let mut prj = Project { pages: Vec::<Page>::new().into(), ..Default::default() };
    for (i, (function, location)) in [("A1", "C1"), ("A1", "C2"), ("B1", "C1")].into_iter().enumerate() {
        let id = i as u64 + 1;
        let mut page = Page::new(id, &id.to_string(), "", PageKind::Schematic);
        (page.function, page.location) = (function.into(), location.into());
        prj.pages.push(page);
    }
    for (i, id) in [(0, 11), (2, 12)] {
        prj.pages[i].symbols.push(SymbolInst { id, sym: "no".into(), tag: "=A1+C1-K1".into(), ..Default::default() });
    }
    prj.sync_structure_ids();
    prj
}

fn levels(draft: &Draft) -> Vec<String> {
    draft.levels.iter().map(|(l, id)| l.format(id)).collect()
}

#[test]
fn a_node_offers_its_own_identifier() {
    let mut prj = project();
    // Without levels a node is a whole designation: each of its identifiers can be renamed.
    assert_eq!(levels(&Draft::of_node(&prj, "=A1+C1", vec![0]).unwrap()), ["=A1", "+C1"]);
    assert!(Draft::of_node(&prj, "", vec![0]).is_none());
    prj.structures.page_tree = vec!["function".into(), "location".into()];
    let top = Draft::of_node(&prj, "=A1", vec![0, 1]).unwrap();
    assert_eq!((levels(&top), top.pages.len(), top.text.as_str()), (vec!["=A1".to_string()], 2, "A1"));
    assert_eq!(levels(&Draft::of_node(&prj, "=A1+C2", vec![1]).unwrap()), ["+C2"]);
}

#[test]
fn renaming_a_node_is_one_step_on_its_pages() {
    let mut prj = project();
    prj.structures.page_tree = vec!["function".into(), "location".into()];
    let mut session = Session::new(prj, None);
    let mut draft = Draft::of_node(&session.prj, "=B1+C1", vec![2]).unwrap();
    draft.text = "C9".into();
    one_step(&mut session, "rename_page_structure", |s| rename_step(s, &draft)).unwrap();
    assert_eq!(session.prj.pages.iter().map(|p| p.location.as_str()).collect::<Vec<_>>(), ["C1", "C2", "C9"]);
    assert_eq!((session.prj.pages[0].symbols[0].tag.as_str(), session.prj.pages[2].symbols[0].tag.as_str()), ("=A1+C1-K1", "=A1+C9-K1"));
}

#[test]
fn the_dialog_shows_what_changes_and_waits_for_a_choice() {
    let (ctx, prj) = (egui::Context::default(), project());
    let mut draft = Draft::of_node(&prj, "=A1+C1", vec![0]).unwrap();
    let texts = |draft: &mut Draft| testkit::frame(&ctx, Vec::new(), &mut |ui| dialog(ui, draft, &prj, 1)).1.into_iter().map(|(t, _)| t).collect::<Vec<_>>().join("\n");
    assert!(texts(&mut draft).contains("Pages: 0,"));
    draft.text = "A3".into();
    let shown = texts(&mut draft);
    assert!(shown.contains("Pages: 1, devices and cables renamed: 0") && shown.contains("Separated from their functions on other pages: =A1+C1-K1"), "{shown}");
    draft.whole = true;
    assert!(texts(&mut draft).contains("Pages: 1, devices and cables renamed: 1"));
    draft.text = "A=3".into();
    assert!(!texts(&mut draft).contains("Pages:"));
    draft.text = "A3".into();
    assert_eq!(testkit::click(&ctx, "Rename", egui::Modifiers::NONE, &mut |ui| dialog(ui, &mut draft, &prj, 1)), Some(Answer::Rename));
}

#[test]
fn the_menu_and_a_double_click_of_a_node_ask_for_its_name() {
    use crate::app::navigator::{pages_pane, PageAction, PageMarks, PagesEnv};
    static NONE: std::sync::LazyLock<crate::app::fault_marks::FaultMarks> = std::sync::LazyLock::new(Default::default);
    let env = PagesEnv { faults: &NONE, area: None, filter: None, scroll: false, limits: Default::default(), copy_targets: Vec::new(), can_paste: false, hide_switched_off: false, stamp: 1 };
    let mut prj = project();
    prj.structures.page_tree = vec!["function".into(), "location".into()];
    let (ctx, plugins, mut session) = (egui::Context::default(), Plugins::new(Vec::<String>::new()), Session::new(prj, None));
    let view = openecraft_view::shipped().into_iter().find(|v| v.name == "pages_by_structure").unwrap();
    let (mut marks, mut off) = (PageMarks::default(), switched_off_ui::PageRows::default());
    let mut draw = |ui: &mut egui::Ui| pages_pane(&mut session, &plugins, view.clone(), &mut marks, &mut off, &env, ui).action;
    let asks = |action: PageAction| match action {
        PageAction::Rename(draft) => Some((levels(&draft), draft.pages.len())),
        _ => None,
    };
    let wanted = Some((vec!["=A1".to_string()], 2));
    testkit::click_nth(&ctx, "=A1", 0, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
    assert_eq!(asks(testkit::click(&ctx, "Rename…", egui::Modifiers::NONE, &mut draw)), wanted);
    let (_, texts) = testkit::frame(&ctx, Vec::new(), &mut draw);
    let pos = texts.iter().find(|(t, _)| t.starts_with("=A1")).unwrap().1.center();
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    testkit::frame(&ctx, vec![egui::Event::PointerMoved(pos)], &mut draw);
    let twice = vec![button(true), button(false), button(true), button(false)];
    assert_eq!(asks(testkit::frame(&ctx, twice, &mut draw).0), wanted);
}
