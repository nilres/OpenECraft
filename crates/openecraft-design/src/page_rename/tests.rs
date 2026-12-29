use super::*;
use crate::geom::p;
use crate::model::{Cable, PageKind, SymbolInst, Wire};

fn page(id: u64, name: &str, function: &str, location: &str, tags: &[&str]) -> Page {
    let mut pg = Page::new(id, name, "", PageKind::Schematic);
    pg.function = function.into();
    pg.location = location.into();
    for (i, tag) in tags.iter().enumerate() {
        pg.symbols.push(SymbolInst { id: id * 100 + i as u64, sym: "no".into(), tag: (*tag).into(), pos: p(20.0 * (i + 1) as f32, 40.0), ..Default::default() });
    }
    pg
}

/// Two pages of =A1+C1 and one of =B1+C1; -K1 lies on the first page alone, -K2 on the first two, -K3 on the last two.
fn project() -> Project {
    let mut prj = Project { pages: vec![page(1, "1", "A1", "C1", &["=A1+C1-K1", "=A1+C1-K2"]), page(2, "2", "A1", "C1", &["=A1+C1-K2", "=A1+C1-K3"]), page(3, "3", "B1", "C1", &["=A1+C1-K3", "=B1+C1-K9"])].into(), ..Default::default() };
    prj.sync_structure_ids();
    prj
}

fn rename(pages: &[u64], aspect: Aspect, old: &str, new: &str) -> PageRename {
    PageRename { pages: pages.iter().copied().collect(), aspect, old: old.into(), new: new.into(), whole: false }
}

fn tags(prj: &Project, page: usize) -> Vec<&str> {
    prj.pages[page].symbols.iter().map(|s| s.tag.as_str()).collect()
}

#[test]
fn the_pages_of_a_node_get_the_identifier_and_the_functions_on_them_follow() {
    let mut prj = project();
    prj.devices.entry("=A1+C1-K2".into()).or_default().description = "Pump".into();
    let plan = apply(&mut prj, &rename(&[1, 2], Aspect::Function, "A1", "A3"), false).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.function.as_str()).collect::<Vec<_>>(), ["A3", "A3", "B1"]);
    assert_eq!(tags(&prj, 0), ["=A3+C1-K1", "=A3+C1-K2"]);
    assert_eq!(tags(&prj, 1), ["=A3+C1-K2", "=A3+C1-K3"]);
    // The function on the page that stays keeps its tag: the device is separated.
    assert_eq!(tags(&prj, 2), ["=A1+C1-K3", "=B1+C1-K9"]);
    assert_eq!(plan.separated, [("=A1+C1-K3".to_string(), "=A3+C1-K3".to_string())]);
    assert_eq!(plan.count(), 5);
    // A device that moves as a whole keeps its data.
    assert_eq!(prj.devices.get("=A3+C1-K2").map(|d| d.description.as_str()), Some("Pump"));
    assert!(prj.structure_ids_current());
}

#[test]
fn devices_go_along_as_a_whole_on_request() {
    let mut prj = project();
    let plan = apply(&mut prj, &PageRename { whole: true, ..rename(&[1, 2], Aspect::Function, "A1", "A3") }, false).unwrap();
    assert_eq!(tags(&prj, 2), ["=A3+C1-K3", "=B1+C1-K9"]);
    assert!(plan.separated.is_empty() && plan.functions.is_empty());
    assert_eq!(prj.pages[2].function, "B1");
}

#[test]
fn only_the_pages_below_the_node_change() {
    let mut prj = project();
    apply(&mut prj, &rename(&[3], Aspect::Location, "C1", "C2"), false).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.location.as_str()).collect::<Vec<_>>(), ["C1", "C1", "C2"]);
    assert_eq!(tags(&prj, 2), ["=A1+C2-K3", "=B1+C2-K9"]);
    assert_eq!(tags(&prj, 1), ["=A1+C1-K2", "=A1+C1-K3"]);
}

#[test]
fn a_function_in_a_structure_box_of_its_own_keeps_its_identifier() {
    let mut prj = project();
    let mut field = crate::model::structure::StructureBox { id: 900, a: p(10.0, 30.0), b: p(30.0, 50.0), ..Default::default() };
    field.structure.function = "A1".into();
    prj.pages[0].structure_boxes.push(field);
    let made = apply(&mut prj, &rename(&[1, 2], Aspect::Function, "A1", "A3"), false).unwrap();
    assert_eq!(tags(&prj, 0), ["=A1+C1-K1", "=A3+C1-K2"]);
    assert!(!made.devices.iter().any(|(from, _)| from == "=A1+C1-K1"));
}

#[test]
fn a_tag_that_exists_is_joined_only_on_request() {
    let mut prj = project();
    prj.pages[2].symbols[1].set_tag("=B1+C1-K1");
    let step = rename(&[1, 2], Aspect::Function, "A1", "B1");
    let before = prj.clone();
    assert_eq!(plan(&prj, &step).unwrap().joins, ["=B1+C1-K1"]);
    assert!(apply(&mut prj, &step, false).unwrap_err().contains("=B1+C1-K1"));
    assert_eq!(prj, before);
    apply(&mut prj, &step, true).unwrap();
    assert_eq!(tags(&prj, 0), ["=B1+C1-K1", "=B1+C1-K2"]);
    assert_eq!(tags(&prj, 2), ["=A1+C1-K3", "=B1+C1-K1"]);
}

#[test]
fn separated_functions_come_back_to_their_device() {
    let mut prj = project();
    apply(&mut prj, &rename(&[2], Aspect::Function, "A1", "A3"), false).unwrap();
    assert_eq!(tags(&prj, 1), ["=A3+C1-K2", "=A3+C1-K3"]);
    apply(&mut prj, &rename(&[2], Aspect::Function, "A3", "A1"), true).unwrap();
    assert_eq!((tags(&prj, 0), tags(&prj, 1)), (vec!["=A1+C1-K1", "=A1+C1-K2"], vec!["=A1+C1-K2", "=A1+C1-K3"]));
}

#[test]
fn two_pages_of_one_name_released_pages_and_bad_identifiers_are_refused() {
    let mut prj = project();
    prj.pages[2].name = "1".into();
    let before = prj.clone();
    let e = apply(&mut prj, &rename(&[1, 2], Aspect::Function, "A1", "B1"), true).unwrap_err();
    assert!(e.contains("=B1+C1/1"), "{e}");
    assert!(apply(&mut prj, &rename(&[1], Aspect::Function, "A1", "A=3"), false).is_err());
    assert!(apply(&mut prj, &rename(&[1], Aspect::Function, "A1", " "), false).is_err());
    assert_eq!(prj, before);
    prj.pages[2].locked = true;
    assert!(plan(&prj, &rename(&[1, 2], Aspect::Function, "A1", "A3")).is_ok());
    assert!(plan(&prj, &PageRename { whole: true, ..rename(&[1, 2], Aspect::Function, "A1", "A3") }).is_err());
    prj.pages[0].locked = true;
    assert!(plan(&prj, &rename(&[1], Aspect::Function, "A1", "A3")).is_err());
}

#[test]
fn a_cable_goes_along_or_stays_but_is_never_split() {
    let mut prj = project();
    for (id, tag) in [(501, "=A1+C1-W1"), (502, "=A1+C1-W2")] {
        prj.cables.push(Cable { id, tag: tag.into(), ..Default::default() });
    }
    let wire = |id, tag: &str| Wire { id, a: p(0.0, 0.0), b: p(0.0, 10.0), cable: tag.into(), ..Default::default() };
    prj.pages[0].wires = vec![wire(601, "=A1+C1-W1"), wire(602, "=A1+C1-W2")];
    prj.pages[2].wires = vec![wire(603, "=A1+C1-W2")];
    let step = rename(&[1, 2], Aspect::Function, "A1", "A3");
    let mut whole = prj.clone();
    assert_eq!(apply(&mut prj, &step, false).unwrap().kept, ["=A1+C1-W2"]);
    let cables = |prj: &Project| prj.pages.iter().flat_map(|p| &p.wires).map(|w| w.cable.to_string()).collect::<Vec<_>>();
    assert_eq!(cables(&prj), ["=A3+C1-W1", "=A1+C1-W2", "=A1+C1-W2"]);
    apply(&mut whole, &PageRename { whole: true, ..step }, false).unwrap();
    assert_eq!(cables(&whole), ["=A3+C1-W1", "=A3+C1-W2", "=A3+C1-W2"]);
}

#[test]
fn a_new_identifier_is_defined_and_takes_the_description_nothing_else_has() {
    let mut prj = project();
    prj.structures.define(Aspect::Function, "A1", "Pump");
    let mut all = prj.clone();
    // =A1+C1-K3 on the page of =B1 keeps the identifier in use.
    apply(&mut prj, &rename(&[1, 2], Aspect::Function, "A1", "A3"), false).unwrap();
    assert_eq!(prj.structures.entry(Aspect::Function, "A3").unwrap().description, "");
    apply(&mut all, &PageRename { whole: true, ..rename(&[1, 2], Aspect::Function, "A1", "A3") }, false).unwrap();
    assert_eq!(all.structures.entry(Aspect::Function, "A3").unwrap().description, "Pump");
}

#[test]
fn a_document_kind_changes_on_these_pages_alone() {
    let kind = structure::page_aspect("document").unwrap();
    let mut prj = project();
    prj.pages.iter_mut().for_each(|p| drop(p.designation.insert(kind.key.into(), "EFS".into())));
    assert_eq!(rename_code(&mut prj, &BTreeSet::from([1, 3]), kind, "EFS", "EMA"), Ok(2));
    assert_eq!(prj.pages.iter().map(|p| kind.of(p)).collect::<Vec<_>>(), ["EMA", "EFS", "EMA"]);
}

#[test]
fn a_piece_of_a_terminal_follows_its_function_and_does_not_take_it_along() {
    let mut prj = project();
    // -X1:1 lies on the first page with a piece on the third, -X2:1 on the third with a piece on the first.
    for (page, id, tag, function) in [(0, 110, "=A1+C1-X1", 0), (2, 310, "=A1+C1-X1", 110), (2, 311, "=A1+C1-X2", 0), (0, 111, "=A1+C1-X2", 311)] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "terminal".into(), tag: tag.into(), function, piece: function != 0, pos: p(id as f32, 80.0), ..Default::default() });
    }
    let step = rename(&[1], Aspect::Function, "A1", "A3");
    let made = plan(&prj, &step).unwrap();
    assert!(made.devices.contains(&("=A1+C1-X1".to_string(), "=A3+C1-X1".to_string())), "{made:?}");
    assert!(made.devices.iter().chain(&made.separated).all(|(from, _)| from != "=A1+C1-X2"), "{made:?}");
    let mut done = prj.clone();
    apply(&mut done, &step, false).unwrap();
    let tag = |id: u64| done.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap().tag.to_string();
    assert_eq!([110, 310, 311, 111].map(tag), ["=A3+C1-X1", "=A3+C1-X1", "=A1+C1-X2", "=A1+C1-X2"]);
    // The piece on the third page would get another tag.
    prj.pages[2].locked = true;
    assert!(plan(&prj, &step).is_err());
}
