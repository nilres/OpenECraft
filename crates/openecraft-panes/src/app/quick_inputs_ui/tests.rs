use super::super::testkit::{click, frame};
use super::*;
use openecraft_core::forms::ViewDef;

const FILTER: &str = "ilike(device.tag, \"-*1\") and (true or quick_input(ilike(device.tag, \"\")))";

fn listed(session: &mut Session, plugins: &Plugins, views: &PaneViews) -> usize {
    let def = views.drawn(plugins, &session.prj, ReportRoot::Device);
    session.view_as(plugins, &def, &Default::default()).unwrap().1.rows.len()
}

fn with_view() -> (Session, Plugins, PaneViews) {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.view_defs.push(ViewDef { name: "ones".into(), root: ReportRoot::Device, filter: FILTER.into(), ..Default::default() });
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    let mut views = PaneViews::default();
    views.choose(&ReportRoot::Device, "ones");
    (session, plugins, views)
}

#[test]
fn a_value_typed_counts_from_enter_and_leaves_the_project_as_it_is() {
    let (mut session, plugins, mut views) = with_view();
    let (rev, all) = (session.history.rev, listed(&mut session, &plugins, &views));
    assert!(all > 1);
    let (ctx, mut boxes) = (egui::Context::default(), QuickInputs::default());
    let mut draw = |events: Vec<egui::Event>, session: &mut Session, views: &mut PaneViews| {
        frame(&ctx, events, &mut |ui| boxes.ui(ui, session, &plugins, views, &ReportRoot::Device));
        listed(session, &plugins, views)
    };
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    draw(Vec::new(), &mut session, &mut views);
    draw(vec![key(egui::Key::Tab)], &mut session, &mut views);
    draw(Vec::new(), &mut session, &mut views);
    assert_eq!(draw(vec![egui::Event::Text("-K1".into())], &mut session, &mut views), all, "not while typing");
    assert_eq!(draw(vec![key(egui::Key::Enter)], &mut session, &mut views), 1);
    assert_eq!((session.history.rev, session.prj.forms.view_defs[0].filter.as_str()), (rev, FILTER));
    assert_eq!(views.shown(&plugins, &session.prj, ReportRoot::Device).filter, FILTER);
    // It is not kept with the settings of the user, and goes with a change of the filter.
    assert_eq!(serde_json::to_string(&views).unwrap(), r#"{"devices_by_structure":"ones"}"#);
    views.forget_typed("ones");
    assert_eq!(listed(&mut session, &plugins, &views), all);
}

#[test]
fn a_value_of_the_project_is_chosen() {
    let (mut session, plugins, mut views) = with_view();
    let (ctx, mut boxes) = (egui::Context::default(), QuickInputs::default());
    let mut press = |label: &str| click(&ctx, label, egui::Modifiers::NONE, &mut |ui| boxes.ui(ui, &session, &plugins, &mut views, &ReportRoot::Device));
    press("…");
    press("-K1 (1)");
    assert_eq!(listed(&mut session, &plugins, &views), 1);
}

#[test]
fn a_copy_with_other_columns_does_not_take_what_is_typed() {
    let (mut session, plugins, mut views) = with_view();
    session.prj.test_edit().forms.view_defs[0].working_section = true;
    views.type_into("ones", "device.tag", "-K1".into());
    let drawn = views.drawn(&plugins, &session.prj, ReportRoot::Device);
    assert_ne!(drawn.filter, FILTER);
    let name = super::super::pane_views::set_columns(&mut session, &plugins, &drawn, Vec::new()).unwrap();
    assert_eq!(session.prj.forms.view_defs.iter().find(|d| d.name == name).unwrap().filter, FILTER);
}
