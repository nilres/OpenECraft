use super::*;
use crate::geom::p;
use crate::model::PartRef;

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
            add_symbol(&mut prj, i, sym, tag, 100.0 + 40.0 * n as f32);
        }
    }
    add_part(&mut prj, "=A1+CAB1-K1", "SRC");
    prj
}

fn add_symbol(prj: &mut Project, page: usize, sym: &str, tag: &str, x: f32) {
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(x, 80.0), ..Default::default() });
}

fn add_part(prj: &mut Project, tag: &str, number: &str) {
    prj.devices.entry(tag.to_string()).or_default().parts.push(PartRef { number: number.into(), count: 1, ..Default::default() });
}

fn parts(prj: &Project, tag: &str) -> Vec<String> {
    prj.devices.get(tag).map(|d| d.parts.iter().map(|p| p.number.clone()).collect()).unwrap_or_default()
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

fn renames(list: &[(&str, &str)]) -> Adapt {
    Adapt { tags: list.iter().map(|(old, new)| (old.to_string(), new.to_string())).collect(), ..Default::default() }
}

fn overwrite() -> Adapt {
    Adapt { overwrite: true, ..Default::default() }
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
    assert_eq!(r.tags["=A1+CAB1-K1"], "=A5+CAB9-K1");
    assert_eq!(parts(&to, "=A5+CAB9-K1"), ["SRC"]);
    // The originals stay.
    assert_eq!(tags(&to.pages[0]), ["=A1+CAB1-K1"]);
}

#[test]
fn devices_of_other_pages_of_the_source_do_not_join_a_copy() {
    // =B1+CAB1-K1 is a device of page 3, which is not copied: its data must not come along.
    let mut from = source();
    add_part(&mut from, "=B1+CAB1-K1", "OTHER");
    let mut to = Project::new_default();
    copy(&from, &[0], &mut to, &Adapt { pages: vec![structure("=B1+CAB1")], ..Default::default() }).unwrap();
    assert_eq!(tags(&to.pages[1]), ["=B1+CAB1-K1"]);
    assert_eq!(parts(&to, "=B1+CAB1-K1"), ["SRC"]);
}

#[test]
fn two_devices_that_meet_in_one_structure_stay_two() {
    let mut from = source();
    from.pages[2].symbols[0].tag = "=A2-K1".into();
    // Each has a device nested in it, which stays with its own.
    add_symbol(&mut from, 0, "coil", "=A1+CAB1-K1-K5", 200.0);
    add_symbol(&mut from, 2, "coil", "=A2-K1-K5", 200.0);
    let mut to = Project::new_default();
    copy(&from, &[0, 2], &mut to, &Adapt { pages: vec![structure("=Z"), structure("=Z")], ..Default::default() }).unwrap();
    let (a, b) = (tags(&to.pages[1]), tags(&to.pages[2]));
    assert!(a[0] != b[0] && a[0].starts_with("=Z-K") && b[0].starts_with("=Z-K"), "{a:?} {b:?}");
    assert_eq!((a[1], b[1]), (format!("{}-K5", a[0]).as_str(), format!("{}-K5", b[0]).as_str()));
}

#[test]
fn nested_devices_follow_a_taken_and_a_given_tag() {
    let mut from = source();
    add_symbol(&mut from, 0, "coil", "=A1+CAB1-K1-K5", 200.0);
    let adapt = Adapt { pages: vec![structure("=A5+CAB1")], ..Default::default() };
    let mut to = from.clone();
    copy(&from, &[0], &mut to, &adapt).unwrap();
    assert_eq!(tags(&to.pages[3]), ["=A5+CAB1-K1", "=A5+CAB1-K1-K5"]);
    // Again: the tags of the new structure are taken now.
    copy(&from, &[0], &mut to, &adapt).unwrap();
    let again = tags(&to.pages[4]);
    assert!(again[0] != "=A5+CAB1-K1" && again[1] == format!("{}-K5", again[0]), "{again:?}");
    copy(&from, &[0], &mut to, &renames(&[("=A1+CAB1-K1", "=A1+CAB1-K70")])).unwrap();
    assert_eq!(tags(&to.pages[5]), ["=A1+CAB1-K70", "=A1+CAB1-K70-K5"]);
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
    let k1 = "=A1+CAB1-K1";
    let adapt = Adapt { tags: renames(&[(k1, "=A1+CAB1-K70")]).tags, ..named("17") };
    let r = copy(&from, &[0], &mut to, &adapt).unwrap();
    assert_eq!((to.pages[3].name.as_str(), to.pages[3].description.as_str(), tags(&to.pages[3])), ("17", "New", vec!["=A1+CAB1-K70"]));
    assert!(r.renamed.is_empty(), "a given tag is none that was taken");
    // A tag of a device of the target, a device that is not on the pages, no tag, and one tag for two devices.
    for wrong in [vec![(k1, "=A1+CAB1-K2")], vec![("=B1+CAB1-K1", "=A1+CAB1-K9")], vec![(k1, "K 9")], vec![(k1, "-K9"), ("=A1+CAB1-K2", "-K9")]] {
        assert!(copy(&from, &[0, 1], &mut to.clone(), &renames(&wrong)).is_err(), "{wrong:?}");
    }
    let wrong = Adapt { pages: vec![PageAdapt { structure: Some(Dt { function: "A B".into(), ..Default::default() }), ..Default::default() }], ..Default::default() };
    assert!(copy(&from, &[0], &mut to.clone(), &wrong).is_err());
}

#[test]
fn tags_can_be_exchanged() {
    let from = source();
    let mut to = Project::new_default();
    let (a, b) = ("=A1+CAB1-K1", "=A1+CAB1-K2");
    copy(&from, &[0, 1], &mut to, &renames(&[(a, b), (b, a)])).unwrap();
    assert_eq!((tags(&to.pages[1]), tags(&to.pages[2])), (vec![b], vec![b, a]));
    assert_eq!((parts(&to, b).len(), parts(&to, a).len()), (1, 0));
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
fn a_page_of_the_same_name_is_replaced_in_its_place() {
    let mut from = source();
    from.pages[1].description = "Changed".into();
    from.devices.get_mut("=A1+CAB1-K1").unwrap().parts[0].number = "NEW".into();
    let mut to = source();
    add_part(&mut to, "=A1+CAB1-K2", "OLD");
    let old = to.pages[1].id;
    let shown = preview(&from, &[1], &to, 3, Some(Folders::default()), &overwrite()).unwrap();
    assert_eq!((shown.pages[0].replaces, shown.pages[0].name.as_str(), to.pages[1].description.as_str()), (Some(old), "2", "Sheet 2"));
    let r = copy(&from, &[1], &mut to, &overwrite()).unwrap();
    assert_eq!(to.pages.len(), 3);
    assert_eq!((to.pages[1].id, to.pages[1].name.as_str(), to.pages[1].description.as_str()), (old, "2", "Changed"));
    // The tags stay. -K1 is drawn on page 1 too and keeps the data of the target; -K2 was only
    // on the replaced page and has that of the source, which has none.
    assert_eq!(tags(&to.pages[1]), ["=A1+CAB1-K1", "=A1+CAB1-K2"]);
    assert!(r.renamed.is_empty());
    assert_eq!((parts(&to, "=A1+CAB1-K1"), parts(&to, "=A1+CAB1-K2")), (vec!["SRC".to_string()], vec![]));
    let ids = to.object_ids();
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "no id twice");
}

#[test]
fn a_device_gone_with_its_page_keeps_its_data_and_a_released_page_is_not_replaced() {
    let mut from = source();
    from.pages[1].symbols.pop();
    let mut to = source();
    add_part(&mut to, "=A1+CAB1-K2", "OLD");
    let mut released = to.clone();
    released.pages[1].locked = true;
    let e = copy(&from, &[1], &mut released, &overwrite()).unwrap_err();
    assert_eq!(crate::error_kind::kind_of(&e), ErrorKind::Locked);
    // -K2 is on no copy: as after deleting its page, it is a device without a symbol.
    copy(&from, &[1], &mut to, &overwrite()).unwrap();
    assert_eq!(parts(&to, "=A1+CAB1-K2"), ["OLD"]);
}

#[test]
fn a_copy_within_the_project_does_not_replace_its_own_page() {
    let mut prj = source();
    let id = prj.pages[0].id;
    duplicate_pages_adapted(&mut prj, &[0], None, &overwrite()).unwrap();
    assert_eq!((prj.pages.len(), prj.pages[0].id, tags(&prj.pages[0])), (4, id, vec!["=A1+CAB1-K1"]));
}
