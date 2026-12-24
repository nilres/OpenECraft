use super::*;
use crate::model::{PageKind, Project, SymbolInst};

fn pages(n: u64) -> PageList {
    (1..=n)
        .map(|i| Page { symbols: vec![SymbolInst { id: 10_000 + i, tag: format!("-K{i}"), ..Default::default() }], ..Page::new(i, &i.to_string(), "", PageKind::Schematic) })
        .collect()
}

/// The places of the pages `a` and `b` do not share.
fn copied(a: &PageList, b: &PageList) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| !Arc::ptr_eq(&a.as_arcs()[i], &b.as_arcs()[i])).collect()
}

#[test]
fn a_clone_of_a_project_copies_no_page_and_an_edit_copies_one() {
    let prj = Project { pages: pages(2000), ..Project::default() };
    let mut edited = prj.clone();
    assert_eq!(copied(&prj.pages, &edited.pages), Vec::<usize>::new());
    edited.pages[700].symbols[0].tag = "-F1".into();
    edited.pages[700].description = "again".into();
    assert_eq!(copied(&prj.pages, &edited.pages), [700]);
    assert_eq!((prj.pages[700].symbols[0].tag.as_str(), prj.pages[700].description.as_str()), ("-K701", ""));
    assert!(prj != edited);
}

#[test]
fn a_walk_that_picks_its_pages_copies_those_only() {
    let list = pages(9);
    let mut now = list.clone();
    now.iter_mut().find(|pg| pg.id == 4).unwrap().scale = 2.0;
    assert_eq!(copied(&list, &now), [3]);
    now.iter_mut().filter(|pg| pg.id > 7).for_each(|pg| pg.scale = 3.0);
    assert_eq!(copied(&list, &now), [3, 7, 8]);
    now.iter_mut().nth(5).unwrap().scale = 4.0;
    assert_eq!(copied(&list, &now), [3, 5, 7, 8]);
    assert!(now.iter_mut().find(|pg| pg.id == 99).is_none());
    now.reverse();
    now.swap(0, 8);
    now.retain(|pg| pg.id < 9);
    assert_eq!(now.iter().map(|pg| pg.id).collect::<Vec<_>>(), [1, 8, 7, 6, 5, 4, 3, 2]);
    assert!(Arc::ptr_eq(&list.as_arcs()[0], &now.as_arcs()[0]), "a page moved is no copy");
}

#[test]
fn an_update_keeps_the_pages_it_leaves_equal() {
    let list = pages(5);
    let mut now = list.clone();
    now.update(|pg| pg.symbols.iter_mut().filter(|s| s.tag == "-K2").for_each(|s| s.tag = "-K9".into()));
    assert_eq!(copied(&list, &now), [1]);
    assert_eq!(now[1].symbols[0].tag, "-K9");
}

#[test]
fn shared_pages_are_equal_without_a_look_at_them() {
    let mut list = pages(2);
    list[0].scale = f32::NAN;
    assert_eq!(list, list.clone());
    let copy: PageList = list.iter().cloned().collect();
    assert!(list != copy, "a value that is not equal to itself, in a page of its own");
    assert!(list != list.iter().take(1).cloned().collect());
}

#[test]
fn the_file_holds_the_pages_as_a_list() {
    let list = pages(3);
    let json = serde_json::to_string(&list).unwrap();
    assert_eq!(json, serde_json::to_string(&list.iter().cloned().collect::<Vec<Page>>()).unwrap());
    assert_eq!(serde_json::from_str::<PageList>(&json).unwrap(), list);
}

#[test]
fn binding_the_devices_copies_only_the_pages_it_changes() {
    let mut prj = Project { pages: pages(50), ..Project::default() };
    prj.sync_device_ids();
    let before = prj.clone();
    prj.sync_device_ids();
    prj.settle_device_refs();
    prj.bind_unbound_devices();
    assert_eq!(copied(&before.pages, &prj.pages), Vec::<usize>::new());
    let id = prj.names.remove("-K7").unwrap();
    prj.names.insert("-K70".into(), id);
    prj.settle_device_refs();
    assert_eq!(copied(&before.pages, &prj.pages), [6]);
    assert_eq!((prj.pages[6].symbols[0].tag.as_str(), prj.pages[6].symbols[0].device.0), ("-K70", id));
}
