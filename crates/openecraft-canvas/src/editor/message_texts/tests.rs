use super::*;
use openecraft_core::sample::demo_project;

fn issue(severity: Severity, text: &str, target: Option<(usize, u64)>) -> Issue {
    Issue::plain(severity, text, target)
}

#[test]
fn a_page_shows_the_open_errors_and_warnings_of_its_objects() {
    let prj = demo_project();
    let mut accepted = issue(Severity::Error, "accepted", Some((1, 5)));
    accepted.accepted = true;
    let issues = [
        issue(Severity::Warning, "warning", Some((1, 5))),
        issue(Severity::Error, "error", Some((1, 6))),
        issue(Severity::Info, "note", Some((1, 5))),
        issue(Severity::Error, "the page itself", Some((1, 0))),
        issue(Severity::Error, "another page", Some((0, 5))),
        issue(Severity::Error, "no place", None),
        accepted,
    ];
    let mut texts = MessageTexts::default();
    texts.follow(&prj, 1, &issues, true);
    let shown = |t: &MessageTexts| t.texts.iter().map(|t| t.2.clone()).collect::<Vec<_>>();
    assert_eq!(shown(&texts), ["error", "warning"]);
    // While a check runs they stay, on another page there are none yet; a finding that is gone takes its text along.
    texts.follow(&prj, 1, &[], false);
    assert_eq!(shown(&texts), ["error", "warning"]);
    let mut other = texts.clone();
    other.follow(&prj, 0, &issues, false);
    assert!(shown(&other).is_empty());
    texts.follow(&prj, 1, &[], true);
    assert!(shown(&texts).is_empty());
}

#[test]
fn texts_do_not_lie_on_each_other() {
    let at = |y: f32| Rect::from_min_size(pos2(10.0, y), vec2(50.0, 12.0));
    let mut taken = vec![at(0.0), at(13.0)];
    let place = free_place(at(5.0), &taken);
    assert!(taken.iter().all(|t| !t.intersects(place)), "{place:?}");
    taken.push(place);
    assert_eq!(free_place(at(100.0), &taken), at(100.0));
}

/// All texts a frame of the page editor paints.
fn painted(ed: &mut Editor, prj: &mut Project, page: usize, issues: Vec<Issue>) -> String {
    let ctx = egui::Context::default();
    let idx = openecraft_core::index::Index::build(prj);
    let mut an = openecraft_core::analysis::Analysis::build(prj);
    an.issues = issues;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an);
    });
    out.textures_delta.clear();
    fn texts(shape: &egui::Shape, out: &mut String) {
        match shape {
            egui::Shape::Text(t) => out.push_str(t.galley.text()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let mut all = String::new();
    out.shapes.iter().for_each(|s| texts(&s.shape, &mut all));
    all
}

#[test]
fn the_text_is_drawn_only_when_it_is_switched_on() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let found = vec![issue(Severity::Error, "Found by the test", Some((page, prj.pages[page].symbols[0].id)))];
    let mut ed = Editor { messages_current: true, ..Default::default() };
    assert!(!painted(&mut ed, &mut prj, page, found.clone()).contains("Found by the test"));
    ed.show_message_texts = true;
    assert!(painted(&mut ed, &mut prj, page, found).contains("Found by the test"));
    assert!(!painted(&mut ed, &mut prj, page, Vec::new()).contains("Found by the test"));
}
