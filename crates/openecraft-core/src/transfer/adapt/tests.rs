use super::*;
use crate::geom::p;
use crate::model::PartRef;
use crate::numbering::{page_names, PageNumbering};

fn dt(s: &str) -> Dt {
    Dt::parse_structure(s)
}

/// Page `1` of `=A1+CAB1` with a coil and page `2` there with its contact and -K2; page 3 is
/// in `=A2` and draws a device `=B1+CAB1-K1` of its own.
fn source() -> Project {
    let mut prj = Project::new_default();
    prj.pages.clear();
    for (i, (name, structure)) in [("1", "=A1+CAB1"), ("2", "=A1+CAB1"), ("3", "=A2")].into_iter().enumerate() {
        let id = prj.new_id();
        let mut page = Page::new(id, name, &format!("Sheet {name}"), PageKind::Schematic);
        dt(structure).apply_to(&mut page);
        prj.pages.push(page);
        let symbols: &[(&str, &str)] = match i {
            0 => &[("coil", "=A1+CAB1-K1")],
            1 => &[("no", "=A1+CAB1-K1"), ("coil", "=A1+CAB1-K2")],
            _ => &[("coil", "=B1+CAB1-K1")],
        };
        for (n, (sym, tag)) in symbols.iter().enumerate() {
            let id = prj.new_id();
            prj.pages[i].symbols.push(SymbolInst { id, sym: (*sym).into(), tag: (*tag).into(), pos: p(100.0 + 40.0 * n as f32, 80.0), ..Default::default() });
        }
    }
    prj.devices.entry("=A1+CAB1-K1".into()).or_default().parts.push(PartRef { number: "SRC".into(), count: 1, ..Default::default() });
    prj
}

fn copy(from: &Project, pages: &[usize], to: &mut Project, adapt: &Adapt) -> Result<Copied, String> {
    let at = to.pages.len();
    copy_pages_adapted(from, pages, to, at, Some(Folders::default()), adapt)
}

fn tags(page: &Page) -> Vec<&str> {
    page.symbols.iter().map(|s| s.tag.as_str()).collect()
}

fn structure(s: &str) -> PageAdapt {
    PageAdapt { structure: Some(dt(s)), ..Default::default() }
}

#[test]
fn copies_get_another_structure_and_their_devices_move_along() {
    let from = source();
    let mut to = from.clone();
    let adapt = Adapt { pages: vec![structure("=A5+CAB9"), structure("=A5+CAB9")], ..Default::default() };
    let r = copy(&from, &[0, 1], &mut to, &adapt).unwrap();
    let (a, b) = (&to.pages[3], &to.pages[4]);
    assert_eq!((a.function.as_str(), a.location.as_str(), tags(a), tags(b)), ("A5", "CAB9", vec!["=A5+CAB9-K1"], vec!["=A5+CAB9-K1", "=A5+CAB9-K2"]));
    assert!(r.renamed.is_empty(), "nothing clashed: {:?}", r.renamed);
    assert_eq!(to.devices["=A5+CAB9-K1"].parts[0].number, "SRC");
    // The originals and the source stay.
    assert_eq!(tags(&to.pages[0]), ["=A1+CAB1-K1"]);
}

#[test]
fn devices_of_other_pages_of_the_source_do_not_join_a_copy() {
    let from = source();
    let mut to = Project::new_default();
    // =B1+CAB1-K1 is a device of page 3, which is not copied: its data must not come along.
    let mut from2 = from.clone();
    from2.devices.entry("=B1+CAB1-K1".into()).or_default().parts.push(PartRef { number: "OTHER".into(), count: 1, ..Default::default() });
    let r = copy(&from2, &[0], &mut to, &Adapt { pages: vec![structure("=B1+CAB1")], ..Default::default() }).unwrap();
    assert_eq!(tags(&to.pages[1]), ["=B1+CAB1-K1"]);
    assert_eq!(to.devices["=B1+CAB1-K1"].parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["SRC"]);
    assert_eq!(r.parts, Vec::<String>::new(), "the source has no part of that number");
}

#[test]
fn two_devices_that_meet_in_one_structure_stay_two() {
    let from = source();
    let mut to = Project::new_default();
    copy(&from, &[0, 2], &mut to, &Adapt { pages: vec![structure("=Z"), PageAdapt { structure: Some(dt("=Z")), ..Default::default() }], ..Default::default() }).unwrap();
    let all: BTreeSet<&str> = to.pages.iter().flat_map(tags).collect();
    assert_eq!(all.len(), 2, "{all:?}");
}

#[test]
fn aspects_the_target_does_not_use_are_left_out() {
    let from = source();
    let mut to = Project::new_default();
    to.structures.aspects = vec![Aspect::Location];
    let adapt = Adapt::fitting(&from, &[0, 1], &to);
    assert!(!adapt.is_plain() && Adapt::fitting(&from, &[0, 1], &from).is_plain());
    copy(&from, &[0, 1], &mut to, &adapt).unwrap();
    let page = &to.pages[1];
    assert_eq!((page.function.as_str(), page.location.as_str(), tags(page)), ("", "CAB1", vec!["+CAB1-K1"]));
}

#[test]
fn names_descriptions_and_tags_are_given_and_clashes_refused() {
    let from = source();
    let mut to = from.clone();
    let named = |name: &str| Adapt { pages: vec![PageAdapt { name: Some(name.into()), description: Some("New".into()), ..Default::default() }], ..Default::default() };
    assert!(copy(&from, &[0], &mut to.clone(), &named("2")).unwrap_err().contains('2'));
    let mut adapt = named("17");
    adapt.tags.insert("=A1+CAB1-K1".into(), "=A1+CAB1-K70".into());
    let r = copy(&from, &[0], &mut to, &adapt).unwrap();
    assert_eq!((to.pages[3].name.as_str(), to.pages[3].description.as_str(), tags(&to.pages[3])), ("17", "New", vec!["=A1+CAB1-K70"]));
    assert_eq!(r.renamed, [("=A1+CAB1-K1".to_string(), "=A1+CAB1-K70".to_string())]);
    // A tag of a device of the target, and one that is not on the pages.
    let tag = |old: &str, new: &str| Adapt { tags: BTreeMap::from([(old.to_string(), new.to_string())]), ..Default::default() };
    assert!(copy(&from, &[0], &mut to.clone(), &tag("=A1+CAB1-K1", "=A1+CAB1-K2")).is_err());
    assert!(copy(&from, &[0], &mut to.clone(), &tag("=A1+CAB1-K2", "=A1+CAB1-K9")).is_err());
    assert!(copy(&from, &[0], &mut to.clone(), &tag("=A1+CAB1-K1", "K 9")).is_err());
}

#[test]
fn tags_can_be_exchanged() {
    let from = source();
    let mut to = Project::new_default();
    let (a, b) = ("=A1+CAB1-K1", "=A1+CAB1-K2");
    let adapt = Adapt { tags: BTreeMap::from([(a.to_string(), b.to_string()), (b.to_string(), a.to_string())]), ..Default::default() };
    copy(&from, &[0, 1], &mut to, &adapt).unwrap();
    assert_eq!((tags(&to.pages[1]), tags(&to.pages[2])), (vec![b], vec![b, a]));
    assert_eq!((to.devices[b].parts.len(), to.devices.get(a).map_or(0, |d| d.parts.len())), (1, 0));
}

#[test]
fn automatic_names_follow_the_highest_number() {
    let from = source();
    let mut to = Project::new_default();
    to.pages[0].name = "7".into();
    copy(&from, &[1, 0], &mut to, &Adapt { automatic_names: true, ..Default::default() }).unwrap();
    assert_eq!(to.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["7", "8", "9"]);
}

#[test]
fn a_numbering_names_the_copies_with_their_new_structure() {
    let from = source();
    let mut to = Project::new_default();
    to.pages[0].name = "7".into();
    let all = [0, 1, 2];
    let mut adapt = Adapt::default();
    assert_eq!(adapt.next_number(&from, &all, &to, 1), 8);
    let opts = PageNumbering { start: 8, step: 2, ..Default::default() };
    assert_eq!(page_names(&adapt.copies_alone(&from, &all, &to, 1), &opts), ["8", "10", "12"]);
    let per = PageNumbering { per_structure: true, ..opts.clone() };
    assert_eq!(page_names(&adapt.copies_alone(&from, &all, &to, 1), &per), ["8", "10", "8"], "page 3 is of another structure");
    adapt.pages = vec![structure("=A5"); 3];
    assert_eq!(page_names(&adapt.copies_alone(&from, &all, &to, 1), &per), ["8", "10", "12"], "all copies are of one now");
    let distances = PageNumbering { start: 20, keep_interval: true, ..Default::default() };
    assert_eq!(page_names(&adapt.copies_alone(&from, &[0, 2], &to, 1), &distances), ["20", "22"]);
    let names = page_names(&adapt.copies_alone(&from, &all, &to, 1), &opts);
    for (page, name) in adapt.pages.iter_mut().zip(names) {
        page.name = Some(name);
    }
    copy(&from, &all, &mut to, &adapt).unwrap();
    assert_eq!(to.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["7", "8", "10", "12"]);
}

#[test]
fn a_numbering_counts_in_the_section_the_copies_come_into() {
    let from = source();
    let mut to = Project::new_default();
    let section = sections::add(&mut to, 0, "Part");
    to.pages[0].section = section;
    to.pages[0].name = format!("{}4", sections::prefix(&to, section));
    let adapt = Adapt::default();
    assert_eq!(adapt.next_number(&from, &[0, 1], &to, 1), 5);
    let names = page_names(&adapt.copies_alone(&from, &[0, 1], &to, 1), &PageNumbering { start: 5, ..Default::default() });
    assert_eq!(names, ["1.5", "1.6"]);
}

#[test]
fn a_page_of_the_same_name_is_replaced_in_its_place() {
    let mut from = source();
    from.pages[1].description = "Changed".into();
    from.devices.get_mut("=A1+CAB1-K1").unwrap().parts[0].number = "NEW".into();
    let mut to = source();
    to.devices.entry("=A1+CAB1-K2".into()).or_default().parts.push(PartRef { number: "OLD".into(), count: 1, ..Default::default() });
    let old = to.pages[1].id;
    let r = copy(&from, &[1], &mut to, &Adapt { overwrite: true, ..Default::default() }).unwrap();
    assert_eq!(to.pages.len(), 3);
    assert_eq!((to.pages[1].id, to.pages[1].name.as_str(), to.pages[1].description.as_str()), (old, "2", "Changed"));
    // The tags stay. -K1 is drawn on page 1 too and keeps the data of the target; -K2 was only
    // on the replaced page and has that of the source, which has none.
    assert_eq!(tags(&to.pages[1]), ["=A1+CAB1-K1", "=A1+CAB1-K2"]);
    assert!(r.renamed.is_empty());
    assert_eq!(to.devices["=A1+CAB1-K1"].parts[0].number, "SRC");
    assert!(to.devices.get("=A1+CAB1-K2").is_none_or(|d| d.parts.is_empty()));
    let ids = to.object_ids();
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "no id twice");
    // A released page is not replaced, and one of another structure is another page.
    to.pages[1].locked = true;
    assert!(copy(&from, &[1], &mut to.clone(), &Adapt { overwrite: true, ..Default::default() }).is_err());
}

/// Roadmap F03.1: the target names devices by its own schemes, also on pages that keep their structure.
#[test]
fn copies_are_named_by_the_schemes_of_the_target() {
    use crate::structure::schemes::{DeviceKind, DeviceScheme};
    let from = source();
    let scheme = DeviceScheme { describing: vec![crate::structure::Aspect::Location], ..Default::default() };
    let mut to = Project::new_default();
    to.structures.device_schemes.insert(DeviceKind::General, scheme);
    let mut moved = to.clone();
    copy(&from, &[0, 1], &mut to, &Adapt::default()).unwrap();
    assert_eq!((tags(&to.pages[1]), tags(&to.pages[2])), (vec!["=A1-K1"], vec!["=A1-K1", "=A1-K2"]));
    assert_eq!(to.devices["=A1-K1"].parts[0].number, "SRC");
    copy(&from, &[0], &mut moved, &Adapt { pages: vec![structure("=A5+CAB9")], ..Default::default() }).unwrap();
    assert_eq!(tags(&moved.pages[1]), ["=A5-K1"]);
}

#[test]
fn an_aspect_that_describes_devices_in_the_source_names_them_where_the_target_asks_for_it() {
    use crate::structure::schemes::{DeviceKind, DeviceScheme};
    let scheme = |describing: Vec<Aspect>, unavailable: Vec<Aspect>| BTreeMap::from([(DeviceKind::General, DeviceScheme { describing, unavailable })]);
    let mut from = source();
    crate::device_schemes::set(&mut from, DeviceKind::General, scheme(vec![Aspect::Location], vec![]).remove(&DeviceKind::General).unwrap()).unwrap();
    assert_eq!(tags(&from.pages[0]), ["=A1-K1"]);
    // Every aspect identifies in the target: the location of the place comes back.
    let mut to = Project::new_default();
    copy(&from, &[0, 1], &mut to, &Adapt::default()).unwrap();
    assert_eq!((tags(&to.pages[1]), tags(&to.pages[2])), (vec!["=A1+CAB1-K1"], vec!["=A1+CAB1-K1", "=A1+CAB1-K2"]));
    assert_eq!(to.devices["=A1+CAB1-K1"].parts[0].number, "SRC");
    // On a page with another structure it is that of the copy.
    let mut to = Project::new_default();
    copy(&from, &[0], &mut to, &Adapt { pages: vec![structure("=A5+CAB9")], ..Default::default() }).unwrap();
    assert_eq!(tags(&to.pages[1]), ["=A5+CAB9-K1"]);
    // The scheme of the target decides, and a copy within the project keeps its own.
    let mut to = Project::new_default();
    to.structures.device_schemes = scheme(vec![], vec![Aspect::Function]);
    copy(&from, &[0], &mut to, &Adapt::default()).unwrap();
    assert_eq!((tags(&to.pages[1]), to.pages[1].function.as_str()), (vec!["+CAB1-K1"], "A1"));
    let mut to = from.clone();
    copy(&from, &[0], &mut to, &Adapt { pages: vec![structure("=A5+CAB9")], ..Default::default() }).unwrap();
    assert_eq!(tags(&to.pages[3]), ["=A5-K1"]);
}

#[test]
fn page_aspects_the_target_does_not_know_are_left_out() {
    let mut from = source();
    from.structures.page_aspect_mut("document");
    from.pages[0].designation.insert("document".into(), "EFS".into());
    assert!(Adapt::fitting(&from, &[0], &from).is_plain());
    let mut to = Project::new_default();
    let adapt = Adapt::fitting(&from, &[0], &to);
    copy(&from, &[0], &mut to, &adapt).unwrap();
    assert!(to.pages[1].designation.is_empty());
    // One that only describes its pages stays on the copy.
    let mut to = Project::new_default();
    to.structures.page_aspect_mut("document");
    to.structures.describing = vec!["document".into()];
    assert!(Adapt::fitting(&from, &[0], &to).is_plain());
}
