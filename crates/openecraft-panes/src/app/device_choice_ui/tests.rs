use super::super::testkit::{click, frame};
use super::*;
use crate::test_steps::{no_step, one_step};
use openecraft_core::model::SymbolInst;
use openecraft_view::filter_schemes::FilterScheme;

const QUICK: &str = "(true or quick_input(ilike(device.tag, \"\")))";

/// Two contactors with their coils, a contact of the first and a strip.
fn session() -> (Session, Plugins, u64) {
    let mut prj = Project::new_default();
    let mut add = |sym: &str, tag: &str, y: f32| {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: openecraft_core::geom::p(40.0, y), ..Default::default() });
        id
    };
    add("coil", "-K1", 40.0);
    add("coil", "-K2", 80.0);
    add("term", "-X1", 120.0);
    let contact = add("no", "-K1", 160.0);
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    session.refresh(&plugins, false);
    (session, plugins, contact)
}

fn schemes(filter: &str) -> FilterSchemes {
    let mut out = FilterSchemes::default();
    out.save(FilterScheme { name: "Mine".into(), root: ReportRoot::Device, filter: filter.into() }).unwrap();
    out
}

fn shown(texts: &[(String, egui::Rect)]) -> Vec<&str> {
    ["-K1", "-K2", "-X1"].into_iter().filter(|t| texts.iter().any(|(s, _)| s == t)).collect()
}

#[test]
fn the_devices_a_contact_can_belong_to_are_listed_and_chosen() {
    let (mut session, plugins, id) = session();
    let (ctx, mut choice, mut filter) = (egui::Context::default(), DeviceChoice::new(&session.prj, id).unwrap(), DeviceFilter::default());
    let none = FilterSchemes::default();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| choice.ui(ui, &session, &plugins, &none, &mut filter));
    assert_eq!(shown(&texts), ["-K1", "-K2"], "a strip has no main function");
    choice.search = "k2".into();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| choice.ui(ui, &session, &plugins, &none, &mut filter));
    assert_eq!(shown(&texts), ["-K2"]);
    let tag = click(&ctx, "-K2", egui::Modifiers::NONE, &mut |ui| choice.ui(ui, &session, &plugins, &none, &mut filter)).unwrap();
    let db = PartsDb::default();
    no_step(&mut session, |s| choice.apply(s, &plugins, &db, "-K1")).unwrap();
    one_step(&mut session, "move_function_to_device", |s| choice.apply(s, &plugins, &db, &tag)).unwrap();
    assert_eq!(find_symbol(&session.prj, id).unwrap().1.tag, "-K2");
    assert!(!choice.is_current(&session.prj), "the dialog was for the device before");
    assert!(DeviceChoice::new(&session.prj, 9999).is_none());
}

#[test]
fn a_scheme_and_its_quick_input_narrow_the_list() {
    let (session, plugins, id) = session();
    let (ctx, mut choice, mut filter) = (egui::Context::default(), DeviceChoice::new(&session.prj, id).unwrap(), DeviceFilter::default());
    let mine = schemes(QUICK);
    click(&ctx, "All devices", egui::Modifiers::NONE, &mut |ui| choice.ui(ui, &session, &plugins, &mine, &mut filter));
    click(&ctx, "Mine", egui::Modifiers::NONE, &mut |ui| choice.ui(ui, &session, &plugins, &mine, &mut filter));
    assert_eq!(filter.chosen, Chosen::Scheme("Mine".into()));
    let mut list = |filter: &mut DeviceFilter, schemes: &FilterSchemes| {
        let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| choice.ui(ui, &session, &plugins, schemes, filter));
        shown(&texts).join(" ")
    };
    assert_eq!(list(&mut filter, &mine), "-K1 -K2", "an empty box has no effect");
    filter.typed.insert("device.tag".into(), "*2".into());
    assert_eq!(list(&mut filter, &mine), "-K2");
    // What is typed is not kept with the settings; a scheme deleted since lists all.
    assert_eq!(serde_json::to_string(&filter).unwrap(), r#"{"chosen":{"Scheme":"Mine"}}"#);
    assert_eq!(list(&mut filter, &FilterSchemes::default()), "-K1 -K2");
    // A filter that cannot be evaluated says so and lists nothing.
    assert_eq!(list(&mut filter, &schemes("device.tag < 3 kW")), "");
}

#[test]
fn a_filtered_view_of_the_project_is_offered() {
    let (mut session, plugins, id) = session();
    let view = |name: &str, root, filter: &str| ViewDef { name: name.into(), root, filter: filter.into(), ..Default::default() };
    session.prj.test_edit().forms.view_defs = vec![view("ones", ReportRoot::Device, "ilike(device.tag, \"*1\")"), view("all", ReportRoot::Device, ""), view("pages", ReportRoot::Page, "true")].into_iter().collect();
    let names: Vec<String> = offers(&session.prj, &FilterSchemes::default()).into_iter().map(|o| o.title).collect();
    assert_eq!(names, ["ones"]);
    let (mut choice, mut filter) = (DeviceChoice::new(&session.prj, id).unwrap(), DeviceFilter { chosen: Chosen::View("ones".into()), ..Default::default() });
    let (_, texts) = frame(&egui::Context::default(), Vec::new(), &mut |ui| choice.ui(ui, &session, &plugins, &FilterSchemes::default(), &mut filter));
    assert_eq!(shown(&texts), ["-K1"]);
}

#[test]
fn a_filter_that_keeps_every_device_drops_none_of_the_demo() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let def = ViewDef { name: "device_choice".into(), root: ReportRoot::Device, filter: "true".into(), ..Default::default() };
    let kept = kept(&session, &plugins, &def).unwrap();
    let gone: Vec<&String> = session.index.sorted_tags().into_iter().filter(|t| !kept.contains(*t)).collect();
    assert!(gone.is_empty(), "{gone:?}");
}
