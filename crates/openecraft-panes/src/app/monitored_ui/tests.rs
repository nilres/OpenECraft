use super::*;
use crate::test_steps::{click, one_step, texts_seen};

#[test]
fn a_part_typed_is_monitored_and_one_used_is_put_on_the_list() {
    let ctx = egui::Context::default();
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    let mut st = MonitoredUi { new_part: " NOT.USED ".into(), ..Default::default() };
    one_step(&mut session, "set_monitored_part", |s| click(&ctx, "Monitor this part", |ui| assert_eq!(monitored_pane(s, &plugins, &mut st, ui), MonitoredOut::default())));
    assert_eq!((session.prj.monitored_parts[0].part.as_str(), session.prj.monitored_parts[0].allowed, st.new_part.as_str()), ("NOT.USED", 1, ""));
    session.refresh(&plugins, false);
    one_step(&mut session, "set_monitored_part", |s| click(&ctx, "Monitor", |ui| assert_eq!(monitored_pane(s, &plugins, &mut st, ui), MonitoredOut::default())));
    let taken = session.prj.monitored_parts[1].clone();
    session.refresh(&plugins, false);
    texts_seen(&ctx, |ui| drop(monitored_pane(&mut session, &plugins, &mut st, ui)));
    let found = &st.made.as_ref().unwrap().1;
    assert!(taken.allowed >= 1 && found.of(&taken.part).unwrap().spare().abs() < 1.0);
    assert!(!found.unlisted.iter().any(|u| u.0 == taken.part));
}

#[test]
fn an_entry_is_placed_and_the_list_exchanged() {
    let ctx = egui::Context::default();
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    let mut st = MonitoredUi::default();
    one_step(&mut session, "import_monitored_parts", |s| assert_eq!(import(s, b"Part;Allowed;Section\nA.1;2;Paint shop\n", false), Ok(1)));
    one_step(&mut session, "import_monitored_parts", |s| assert_eq!(import(s, b"Part\nA.2\n", false), Ok(1)));
    assert_eq!(session.prj.monitored_parts.iter().map(|e| (e.part.as_str(), e.allowed)).collect::<Vec<_>>(), [("A.1", 2), ("A.2", 1)]);
    assert!(import(&mut session, b"Part;Allowed\nA.3;x\n", true).is_err());
    assert_eq!(session.prj.monitored_parts.len(), 2);
    session.refresh(&plugins, false);

    let mut asked = MonitoredOut::default();
    click(&ctx, "Place device", |ui| {
        let out = monitored_pane(&mut session, &plugins, &mut st, ui);
        if out.place.is_some() {
            asked = out;
        }
    });
    assert_eq!(asked.place.as_deref(), Some("A.1"));
    click(&ctx, "Export CSV…", |ui| {
        let out = monitored_pane(&mut session, &plugins, &mut st, ui);
        if out.export.is_some() {
            asked = out;
        }
    });
    let (name, _, bytes) = asked.export.unwrap();
    assert_eq!((name.as_str(), monitored::read(&bytes).unwrap()), ("monitored_parts.csv", session.prj.monitored_parts.to_vec()));

    one_step(&mut session, "import_monitored_parts", |s| assert_eq!(import(s, b"Part\nA.3\n", true), Ok(1)));
    assert_eq!(session.prj.monitored_parts.iter().map(|e| e.part.as_str()).collect::<Vec<_>>(), ["A.3"]);
}
