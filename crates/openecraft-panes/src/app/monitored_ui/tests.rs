use super::*;
use crate::test_steps::{click, one_step, texts_seen};

#[test]
fn a_part_typed_is_monitored_and_one_used_is_put_on_the_list() {
    let ctx = egui::Context::default();
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    let mut st = MonitoredUi { new_part: " NOT.USED ".into(), ..Default::default() };
    one_step(&mut session, "set_monitored_part", |s| click(&ctx, "Monitor this part", |ui| assert_eq!(monitored_pane(s, &plugins, &mut st, ui), None)));
    assert_eq!((session.prj.monitored_parts[0].part.as_str(), session.prj.monitored_parts[0].allowed, st.new_part.as_str()), ("NOT.USED", 1, ""));
    session.refresh(&plugins, false);
    one_step(&mut session, "set_monitored_part", |s| click(&ctx, "Monitor", |ui| assert_eq!(monitored_pane(s, &plugins, &mut st, ui), None)));
    let taken = session.prj.monitored_parts[1].clone();
    session.refresh(&plugins, false);
    texts_seen(&ctx, |ui| drop(monitored_pane(&mut session, &plugins, &mut st, ui)));
    let found = &st.made.as_ref().unwrap().1;
    assert!(taken.allowed >= 1 && found.of(&taken.part).unwrap().spare().abs() < 1.0);
    assert!(!found.unlisted.iter().any(|u| u.0 == taken.part));
}
