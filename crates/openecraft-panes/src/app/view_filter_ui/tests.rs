use super::super::testkit::{click, click_nth};
use super::*;

#[test]
fn a_filtered_copy_of_a_built_in_view_is_one_step_and_the_pane_can_show_it() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut views = pane_views::PaneViews::default();
    let shown = views.shown(&plugins, &session.prj, ReportRoot::Device);
    let mut st = ViewFilter::new(&session.prj, &shown);
    assert!(st.copy && st.text.is_none() && st.lines.lines.len() == 1);
    st.lines.lines[0] = Line::One(Criterion { property: "device.tag".into(), operator: Operator::Is, value: "-K*".into(), ..Default::default() });
    let rev = session.history.rev;
    let name = st.save(&mut session, &plugins).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    views.choose(&ReportRoot::Device, &name);
    let now = views.shown(&plugins, &session.prj, ReportRoot::Device);
    assert_eq!((now.name.as_str(), now.levels.len()), (name.as_str(), shown.levels.len()));
    // Opened again, its lines are there, and it is changed in place.
    let again = ViewFilter::new(&session.prj, &now);
    assert!(!again.copy);
    assert_eq!(again.lines, st.lines);
    assert_eq!(again.save(&mut session, &plugins).unwrap(), name);
    // Another copy of the built-in view takes another name.
    assert_ne!(st.save(&mut session, &plugins).unwrap(), name);
}

#[test]
fn an_expression_the_lines_cannot_say_is_edited_as_text() {
    let plugins = Plugins::new(Vec::<String>::new());
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter: "count(device.parts) > 1".into(), ..Default::default() };
    let mut st = ViewFilter::new(&session.prj, &def);
    assert_eq!(st.text.as_deref(), Some("count(device.parts) > 1"));
    let ctx = egui::Context::default();
    let mut schemes = FilterSchemes::default();
    assert_eq!(click(&ctx, "As an expression", egui::Modifiers::NONE, &mut |ui| st.ui(ui, &session, &plugins, &mut schemes)), None);
    assert!(st.text.is_some() && st.error.is_some());
    assert_eq!(click_nth(&ctx, "Save", 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut |ui| st.ui(ui, &session, &plugins, &mut schemes)), Some(Ask::Save));
}

#[test]
fn a_bracket_and_a_line_switched_off_are_kept_with_the_view() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let shown = pane_views::PaneViews::default().shown(&plugins, &session.prj, ReportRoot::Device);
    let mut st = ViewFilter::new(&session.prj, &shown);
    let is = |v: &str| Line::One(Criterion { property: "device.tag".into(), operator: Operator::Is, value: v.into(), ..Default::default() });
    st.lines.lines[0] = is("-K*");
    let ctx = egui::Context::default();
    click(&ctx, "Add bracket", egui::Modifiers::NONE, &mut |ui| st.ui(ui, &session, &plugins, &mut FilterSchemes::default()));
    let Line::Bracket(b) = &mut st.lines.lines[1] else { panic!("no bracket") };
    assert!(b.any && b.lines.len() == 1, "joined the other way, with a line to fill in");
    b.lines = vec![is("*1"), Line::One(Criterion { property: "device.location".into(), operator: Operator::Empty, ..Default::default() })];
    let Line::One(c) = &mut st.lines.lines[0] else { unreachable!() };
    c.off = true;
    let name = st.save(&mut session, &plugins).unwrap();
    let def = session.prj.forms.view_defs.iter().find(|d| d.name == name).unwrap();
    assert_eq!(ViewFilter::new(&session.prj, def).lines, st.lines);
}

#[test]
fn the_values_of_a_property_are_offered_and_taken_into_the_line() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter: "ilike(device.tag, \"-Q1\")".into(), ..Default::default() };
    let mut line = Criterion { property: "device.tag".into(), operator: Operator::Is, ..Default::default() };
    let ctx = egui::Context::default();
    let mut values = None;
    for label in ["-K1 (1)", "-Q1 (1)"] {
        click(&ctx, label, egui::Modifiers::NONE, &mut |ui| values_ui(ui, &mut Of { session: &session, plugins: &plugins, def: &def, values: &mut values }, &mut line));
    }
    assert_eq!(line.value, "-K1; -Q1", "the filter of the view leaves no value out");
    // A value that is no property is an error, and the next property is read anew.
    let mut of = Of { session: &session, plugins: &plugins, def: &def, values: &mut values };
    assert!(of.values("device.no_such_property").is_err());
    assert!(of.values("device.tag").as_ref().is_ok_and(|v| v.len() > 2));
}

#[test]
fn a_line_offers_the_languages_of_the_project_and_the_values_in_its_own() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Device("-Q1".into()), "device.description", "Feed pump").unwrap();
    prj.languages.targets = vec!["de".into()];
    prj.languages.set("Feed pump", "de", "Speisepumpe");
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    let mut line = Criterion { property: "device.description".into(), operator: Operator::Is, ..Default::default() };
    let ctx = egui::Context::default();
    click(&ctx, "As entered", egui::Modifiers::NONE, &mut |ui| language_ui(ui, &session.prj, &mut line));
    click(&ctx, &language_name("de"), egui::Modifiers::NONE, &mut |ui| language_ui(ui, &session.prj, &mut line));
    assert_eq!(line.language, "de");
    let def = ViewDef { name: "x".into(), root: ReportRoot::Device, ..Default::default() };
    let mut values = None;
    click(&ctx, "Speisepumpe (1)", egui::Modifiers::NONE, &mut |ui| values_ui(ui, &mut Of { session: &session, plugins: &plugins, def: &def, values: &mut values }, &mut line));
    assert_eq!(line.value, "Speisepumpe");
}

#[test]
fn a_filter_is_kept_as_a_scheme_and_chosen_again_for_another_view() {
    let plugins = Plugins::new(Vec::<String>::new());
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let def = |name: &str, root, filter: &str| ViewDef { name: name.into(), root, filter: filter.into(), ..Default::default() };
    let (ctx, mut schemes) = (egui::Context::default(), FilterSchemes::default());
    let mut st = ViewFilter::new(&session.prj, &def("x", ReportRoot::Device, "ilike(device.tag, \"-K*\")"));
    st.scheme = "Relays".into();
    let press = |st: &mut ViewFilter, schemes: &mut FilterSchemes, label: &str| click(&ctx, label, egui::Modifiers::NONE, &mut |ui| st.ui(ui, &session, &plugins, schemes));
    press(&mut st, &mut schemes, "Save scheme");
    let kept = schemes.find(&ReportRoot::Device, "Relays").cloned().unwrap();
    assert_eq!((kept.filter.as_str(), &st.error), ("ilike(device.tag, \"-K*\")", &None));
    assert_eq!(press(&mut st, &mut schemes, "Export…"), Some(Ask::Export { name: "Relays".into(), content: to_json(&[kept]) }));
    assert_eq!(press(&mut st, &mut schemes, "Import…"), Some(Ask::Import));
    // Another view of devices without a filter takes it; one of pages is not offered it.
    let mut other = ViewFilter::new(&session.prj, &def("y", ReportRoot::Device, ""));
    press(&mut other, &mut schemes, "Choose a scheme");
    press(&mut other, &mut schemes, "Relays");
    assert_eq!((&other.lines, other.scheme.as_str()), (&st.lines, "Relays"));
    assert_eq!(schemes.of(&ReportRoot::Page).count(), 0);
    press(&mut other, &mut schemes, "Delete scheme");
    assert_eq!(schemes, FilterSchemes::default());
    // Lines that say nothing are no scheme.
    let mut empty = ViewFilter::new(&session.prj, &def("z", ReportRoot::Device, ""));
    empty.scheme = "Nothing".into();
    press(&mut empty, &mut schemes, "Save scheme");
    assert!(empty.error.is_some() && schemes == FilterSchemes::default());
}
