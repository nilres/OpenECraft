use super::*;
use openecraft_core::sample::demo_project;

fn issue(severity: Severity, target: Option<(usize, u64)>) -> Issue {
    Issue::plain(severity, "message", target)
}

/// A page of the demo and a symbol on it with a tag.
fn placed(prj: &Project) -> (usize, u64, String) {
    prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().find(|s| !s.tag.is_empty()).map(|s| (i, s.id, s.tag.clone()))).unwrap()
}

#[test]
fn errors_and_warnings_mark_the_page_and_the_device_notes_and_accepted_ones_nothing() {
    let prj = demo_project();
    let (page, item, tag) = placed(&prj);
    let mut accepted = issue(Severity::Error, Some((page, item)));
    accepted.accepted = true;
    let issues = [issue(Severity::Error, Some((page, item))), issue(Severity::Warning, Some((page, 0))), issue(Severity::Info, Some((page, item))), issue(Severity::Error, None), issue(Severity::Error, Some((999, item))), accepted];
    let marks = FaultMarks::of(&prj, &issues);
    assert_eq!(marks.page(prj.pages[page].id), Some(Faults { errors: 1, warnings: 1 }));
    assert_eq!(marks.device(&tag), Some(Faults { errors: 1, warnings: 0 }));
    assert_eq!((marks.pages.len(), marks.devices.len()), (1, 1));
}

#[test]
fn the_marks_follow_the_messages_and_go_when_the_fault_is_gone() {
    let prj = demo_project();
    let (page, item, tag) = placed(&prj);
    let id = prj.pages[page].id;
    let mut session = Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    for _ in 0..12_000 {
        session.refresh(&plugins, false);
        if session.issues_current() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(session.issues_current());
    session.analysis.issues = vec![issue(Severity::Warning, Some((page, item)))];
    let mut marks = FaultMarks::default();
    marks.follow(&session);
    assert_eq!(marks.device(&tag), Some(Faults { errors: 0, warnings: 1 }));
    session.analysis.issues[0].accepted = true;
    marks.follow(&session);
    assert_eq!((marks.device(&tag), marks.page(id)), (None, None));
}

#[test]
fn the_panes_draw_the_mark_behind_the_title() {
    use crate::app::{navigator, switched_off_ui, testkit};
    let prj = demo_project();
    let (page, item, _) = placed(&prj);
    let (id, name) = (prj.pages[page].id, prj.pages[page].description.clone());
    let marks = FaultMarks::of(&prj, &[issue(Severity::Error, Some((page, item)))]);
    let (ctx, plugins, mut session) = (egui::Context::default(), openecraft_api::Plugins::new(Vec::<String>::new()), Session::new(prj, None));
    let def = openecraft_view::shipped().into_iter().find(|v| v.name == "pages").unwrap();
    let mut texts = |faults: &FaultMarks| {
        let env = navigator::PagesEnv { area: None, filter: None, scroll: false, limits: Default::default(), faults, copy_targets: Vec::new(), can_paste: false, hide_switched_off: false, stamp: 1 };
        let mut draw = |ui: &mut egui::Ui| {
            navigator::pages_pane(&mut session, &plugins, def.clone(), &mut Default::default(), &mut switched_off_ui::PageRows::default(), &env, ui);
        };
        testkit::frame(&ctx, Vec::new(), &mut draw).1.into_iter().map(|(t, _)| t).filter(|t| t.contains(&name)).collect::<Vec<_>>()
    };
    assert!(texts(&marks)[0].ends_with('!') && marks.page(id).is_some());
    assert!(!texts(&FaultMarks::default())[0].ends_with('!'));
}
