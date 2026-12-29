use super::*;
use crate::geom::p;
use crate::model::subproject::Parent;
use crate::model::{InterruptionMode, Page, PageKind};

/// A project with a page `1`, `2` … (ids from 101) for each of `pages`, with symbols of a key, a tag or name and
/// designations; their ids count from 1.
fn project(pages: &[&[(&str, &str, &[&str])]]) -> Project {
    let mut prj = Project { pages: Vec::new().into(), ..Default::default() };
    let mut id = 0;
    for (i, symbols) in pages.iter().enumerate() {
        let mut page = Page::new(101 + i as u64, &(i + 1).to_string(), "", PageKind::Schematic);
        for (k, (sym, name, pins)) in symbols.iter().enumerate() {
            id += 1;
            let mut s = SymbolInst { id, sym: (*sym).into(), pos: p(40. + 40. * k as f32, 60.), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
            if *sym == "intr" { s.label = (*name).into() } else { s.tag = (*name).into() }
            page.symbols.push(s);
        }
        prj.pages.push(page);
    }
    prj
}

/// The subproject of the pages with the names `names`.
fn taken_out(prj: &Project, names: &[&str]) -> Project {
    let ids: BTreeSet<u64> = prj.pages.iter().filter(|p| names.contains(&p.name.as_str())).map(|p| p.id).collect();
    let references = collect(prj, &ids);
    let mut sub = prj.clone();
    sub.pages.retain(|p| ids.contains(&p.id));
    sub.subprojects.parent = Some(Parent { references, ..Default::default() });
    sub
}

/// The references the symbol `id` shows, without their columns.
fn refs(prj: &Project, id: u64) -> Vec<String> {
    let (page, s) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.id == id)?))).unwrap();
    let shown = super::super::shown(prj, &Index::build(prj), page, &prj.symbol(&s.sym).unwrap(), s);
    shown.into_iter().map(|r| r.text.rsplit_once('.').map(|(page, _)| page.to_string()).unwrap_or(r.text)).collect()
}

fn external_contacts(prj: &Project, id: u64) -> Vec<ExternalContact> {
    let symbol = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap();
    contacts(prj, symbol).into_iter().map(|(contact, _)| contact.clone()).collect()
}

#[test]
fn a_contact_refers_to_its_coil_in_the_main_project_and_the_coil_to_its_contacts() {
    let prj = project(&[&[("coil", "-K1", &["A1", "A2"])], &[("no", "-K1", &["13", "14"])], &[("nc", "-K1", &["21", "22"])]]);
    let mut contacts = taken_out(&prj, &["2"]);
    assert_eq!(refs(&contacts, 2), ["/1"], "in place of the question mark");
    contacts.xref.format.prefixes.insert("external".into(), "^".into());
    assert_eq!(refs(&contacts, 2), ["^1"], "the prefix follows the settings of the subproject");
    let shown = shown(&contacts, &contacts.pages[0].symbols[0]);
    assert!(shown[0].page.is_none() && shown[0].sym_id == 0, "it leads to no page here");

    // The contact of page 3 is for the contact image, which names its connection points.
    let coil = taken_out(&prj, &["1", "2"]);
    assert_eq!(refs(&coil, 1), ["/2", "/3"]);
    let contact = &external_contacts(&coil, 1)[0];
    assert_eq!((contact.symbol.as_str(), contact.pins.as_slice()), ("nc", ["21".to_string(), "22".into()].as_slice()));
    let def = coil.symbol("coil").unwrap();
    assert!(super::super::in_tag_block(&coil, &Index::build(&coil), 0, &def, &coil.pages[0].symbols[0]).is_empty());
    assert_eq!(refs(&coil, 2), ["/1"]);
    assert!(of(&coil, &coil.pages[1].symbols[0]).is_none(), "its coil went along");
}

#[test]
fn a_function_with_another_tag_no_longer_refers_to_the_main_project() {
    let prj = project(&[&[("coil", "-K1", &[])], &[("no", "-K1", &[])]]);
    let mut sub = taken_out(&prj, &["2"]);
    sub.pages[0].symbols[0].tag = "-K7".into();
    assert_eq!(refs(&sub, 2), ["?"]);
    sub.pages[0].symbols[0].tag = "-K1".into();
    crate::properties::put(&mut sub, &crate::properties::Object::Function(2), super::super::DISPLAY_PROPERTY, "Never");
    assert!(refs(&sub, 2).is_empty(), "the display switch holds for them too");
}

#[test]
fn the_texts_keep_the_prefix_of_the_kind_of_page_until_there_is_one_for_the_main_project() {
    let mut prj = project(&[&[("coil", "-K1", &[])], &[("no", "-K1", &[])]]);
    prj.xref.format.prefixes.insert("schematic".into(), "#".into());
    prj.xref.format.parentheses = true;
    prj.pages[0].function = "A1".into();
    let sub = taken_out(&prj, &["2"]);
    let text = shown(&sub, &sub.pages[0].symbols[0]).remove(0).text;
    assert!(text.starts_with("(=A1#1.") && text.ends_with(')'), "{text}");
}

#[test]
fn interruption_points_refer_to_the_same_points_as_in_the_main_project() {
    let point = |_| [("intr", "L1", &[] as &[&str])];
    let pages: Vec<_> = (0..4).map(point).collect();
    let mut prj = project(&pages.iter().map(|p| p.as_slice()).collect::<Vec<_>>());
    let names = |ids: &[u64], prj: &Project| ids.iter().map(|id| refs(prj, *id)).collect::<Vec<_>>();

    // Pairs 1-2 and 3-4: without page 2 the first point does not join the third.
    prj.xref.interruptions = InterruptionMode::Pairs;
    let sub = taken_out(&prj, &["1", "3", "4"]);
    assert_eq!(names(&[1, 3, 4], &sub), [["/2"], ["/4"], ["/3"]]);
    // A star from page 1: without it the others do not refer to each other.
    prj.xref.interruptions = InterruptionMode::Star;
    let sub = taken_out(&prj, &["2", "3"]);
    assert_eq!(names(&[2, 3], &sub), [["/1"], ["/1"]]);
    let sub = taken_out(&prj, &["1", "3"]);
    assert_eq!(names(&[1, 3], &sub), [vec!["/3", "/2", "/4"], vec!["/1"]]);
    // From page to page: the point of page 4 comes from page 3.
    prj.xref.interruptions = InterruptionMode::Chain;
    let sub = taken_out(&prj, &["1", "4"]);
    assert_eq!(names(&[1, 4], &sub), [["/2"], ["/3"]]);
    prj.xref.interruptions = InterruptionMode::All;
    let mut sub = taken_out(&prj, &["2"]);
    assert_eq!(refs(&sub, 2), ["/1", "/3", "/4"]);
    // One drawn in the subproject joins it.
    sub.pages.push(Page::new(200, "2a", "", PageKind::Schematic));
    sub.pages[1].symbols.push(SymbolInst { id: 50, sym: "intr".into(), label: "L1".into(), pos: p(40., 60.), ..Default::default() });
    assert_eq!((refs(&sub, 2), refs(&sub, 50)), (vec!["/2a".to_string(), "/1".into(), "/3".into(), "/4".into()], vec!["/2".to_string()]));
}

#[test]
fn a_star_by_the_property_of_a_point_stays_one() {
    let mut prj = project(&[&[("intr", "L1", &[])], &[("intr", "L1", &[])], &[("intr", "L1", &[])]]);
    crate::properties::put(&mut prj, &crate::properties::Object::Function(1), super::super::STAR_PROPERTY, "true");
    let sub = taken_out(&prj, &["2", "3"]);
    assert_eq!([refs(&sub, 2), refs(&sub, 3)], [["/1"], ["/1"]]);
}

#[test]
fn a_subproject_of_a_subproject_keeps_the_references_to_the_first_project() {
    let prj = project(&[&[("intr", "L1", &[])], &[("intr", "L1", &[])], &[("intr", "L1", &[])]]);
    let sub = taken_out(&taken_out(&prj, &["2", "3"]), &["3"]);
    assert_eq!(refs(&sub, 3), ["/2", "/1"]);
}
