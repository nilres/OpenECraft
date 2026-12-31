use super::*;
use openecraft_core::geom::p;

fn put(prj: &mut Project, page: usize, sym: &str, tag: &str, x: f32, y: f32) -> u64 {
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(x, y), ..Default::default() });
    id
}

fn messages(found: &[Issue]) -> Vec<String> {
    found.iter().map(|i| i.message()).collect()
}

/// The checks of this file as the registry runs them on `prj`.
fn all(prj: &Project) -> Vec<Issue> {
    [device_boxes(prj), stacked_symbols(prj), interruption_points(prj), beside_the_frame(prj), missing_forms(prj), drilling_patterns(&pattern_names(prj))].concat()
}

#[test]
fn the_demo_and_the_examples_give_no_message() {
    assert_eq!(messages(&all(&openecraft_core::sample::demo_project())), Vec::<String>::new());
    for example in openecraft_core::sample::EXAMPLES {
        assert_eq!(messages(&all(&(example.build)())), Vec::<String>::new(), "{}", example.key);
    }
}

#[test]
fn a_component_in_two_boxes_that_overlap_is_reported_one_in_nested_boxes_not() {
    let mut prj = Project::new_default();
    openecraft_core::device_boxes::add_box(&mut prj, 0, p(40.0, 40.0), p(120.0, 120.0), "-A1", "").unwrap();
    openecraft_core::device_boxes::add_box(&mut prj, 0, p(48.0, 48.0), p(112.0, 112.0), "-A2", "").unwrap();
    let coil = put(&mut prj, 0, "coil", "-K1", 80.0, 80.0);
    assert_eq!(messages(&device_boxes(&prj)), Vec::<String>::new());
    openecraft_core::device_boxes::add_box(&mut prj, 0, p(72.0, 60.0), p(200.0, 100.0), "-A3", "").unwrap();
    let found = device_boxes(&prj);
    assert_eq!(found.len(), 1, "{:?}", messages(&found));
    assert_eq!((found[0].target, found[0].message().contains("-A1") && found[0].message().contains("-A3")), (Some((0, coil)), true));
}

#[test]
fn a_device_box_without_connection_point_and_content_is_reported() {
    let mut prj = Project::new_default();
    openecraft_core::device_boxes::add_box(&mut prj, 0, p(40.0, 40.0), p(120.0, 120.0), "-A1", "").unwrap();
    assert_eq!(messages(&device_boxes(&prj)), ["Device box -A1 has no connection point"]);
    openecraft_core::device_boxes::place_point(&mut prj, 0, p(80.0, 40.0), 0, "-A1", "1").unwrap();
    assert!(device_boxes(&prj).is_empty());
}

#[test]
fn symbols_on_each_other_are_reported_once() {
    let mut prj = Project::new_default();
    put(&mut prj, 0, "coil", "-K1", 80.0, 80.0);
    put(&mut prj, 0, "coil", "-K2", 120.0, 80.0);
    assert!(stacked_symbols(&prj).is_empty());
    let on = put(&mut prj, 0, "no", "-K3", 80.0, 80.0);
    let found = stacked_symbols(&prj);
    assert_eq!((messages(&found), found[0].target), (vec!["-K3 lies on -K1 at the same place of page 1".to_string()], Some((0, on))));
}

#[test]
fn interruption_points_without_name_and_on_one_page_are_reported() {
    let mut prj = Project::new_default();
    let (a, b) = (put(&mut prj, 0, "intr", "", 80.0, 80.0), put(&mut prj, 0, "intr", "", 160.0, 80.0));
    assert_eq!(interruption_points(&prj).iter().map(|i| i.target).collect::<Vec<_>>(), [Some((0, a)), Some((0, b))]);
    prj.pages[0].symbols.iter_mut().for_each(|s| s.label = "L1".into());
    assert_eq!(messages(&interruption_points(&prj)), ["The interruption points 'L1' are all on page 1"]);
    openecraft_core::ops::add_page(&mut prj, PageKind::Schematic, 1);
    let id = put(&mut prj, 1, "intr", "", 80.0, 80.0);
    prj.pages[1].symbols.iter_mut().find(|s| s.id == id).unwrap().label = "L1".into();
    assert!(interruption_points(&prj).is_empty());
}

#[test]
fn functions_beside_the_plot_frame_are_reported() {
    let mut prj = Project::new_default();
    let frame = openecraft_core::frame::page_frame(&prj, 0);
    let area = frame.area();
    put(&mut prj, 0, "coil", "-K1", area.center().x, area.center().y);
    assert!(beside_the_frame(&prj).is_empty());
    let out = put(&mut prj, 0, "coil", "-K2", 1.0, area.center().y);
    let found = beside_the_frame(&prj);
    assert_eq!(found.iter().map(|i| i.target).collect::<Vec<_>>(), [Some((0, out))]);
    assert!(!openecraft_core::frame::cross_reference_named(&prj, 0, "1", p(1.0, area.center().y), false).contains('.'), "the reference has no column");
}

#[test]
fn frames_title_blocks_and_schemes_the_project_does_not_have_are_reported() {
    let mut prj = Project::new_default();
    prj.pages[0].frame = openecraft_core::frame::names(&prj)[0].clone();
    assert!(missing_forms(&prj).is_empty());
    (prj.pages[0].frame, prj.pages[0].title_block) = ("ZZ frame".into(), "ZZ block".into());
    assert_eq!(messages(&missing_forms(&prj)), ["Page 1: the project has no plot frame ZZ frame", "Page 1: the project has no title block ZZ block"]);
    let mut prj = Project::new_default();
    prj.pages[0].label_scheme = "ZZ labels".into();
    assert!(missing_forms(&prj).is_empty(), "only a mounting layout takes one");
    prj.pages[0].kind = PageKind::Mounting(1);
    assert_eq!(messages(&missing_forms(&prj)), ["Page 1: the project has no label scheme ZZ labels"]);
}

#[test]
fn drilling_patterns_need_names_of_their_own() {
    let names = |n: &[&str]| vec![("P1".to_string(), n.iter().map(|s| s.to_string()).collect::<Vec<_>>())];
    assert!(drilling_patterns(&names(&["Rear", "Front"])).is_empty());
    assert_eq!(messages(&drilling_patterns(&names(&["Rear", "Rear", "Rear", ""]))), ["Part P1 has a drilling pattern without a name: no mounted device can choose it", "Part P1 has several drilling patterns named Rear: only the first is used"]);
}

#[test]
fn the_checks_are_registered_with_an_explanation() {
    let checks = super::super::builtin();
    for name in ["device_boxes", "stacked_symbols", "interruption_points", "beside_the_frame", "missing_forms", "drilling_patterns"] {
        assert!(checks.iter().find(|c| c.name == name).expect(name).explanation.is_some(), "{name}");
    }
}
