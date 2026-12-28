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

/// The list with every page a copy of its own.
fn apart(list: &PageList) -> PageList {
    list.iter().cloned().collect()
}

#[test]
fn sharing_takes_the_equal_pages_and_reads_the_others_only_once() {
    let list = pages(6);
    let mut now = list.clone();
    now[1] = list[1].clone();
    now[4].scale = 2.0;
    assert_eq!(now.share_same(&list, |_| true), 2, "the pages both share are not looked at");
    assert_eq!(copied(&list, &now), [4]);
    // Pages beside those asked for stay as they are.
    let mut now = apart(&list);
    assert_eq!(now.share_same(&list, |id| id == 3), 1);
    assert_eq!(copied(&list, &now), [0, 1, 3, 4, 5]);
    // The place of a page in the list does not matter, nor pages one side lacks.
    let mut now = apart(&list);
    now.remove(0);
    now.swap(0, 3);
    now.push(Page::new(99, "99", "", PageKind::Schematic));
    now.share_same(&list, |_| true);
    assert_eq!(now.iter().map(|pg| pg.id).collect::<Vec<_>>(), [5, 3, 4, 2, 6, 99]);
    assert!(now.as_arcs()[..5].iter().all(|pg| list.as_arcs().iter().any(|own| Arc::ptr_eq(own, pg))));
}

#[test]
fn sharing_leaves_apart_what_equality_does_not_tell() {
    use crate::model::options::{Item, SwitchedOff};
    use crate::model::{CableDef, ConnDef, Wire};
    let off = SwitchedOff { index: 0, item: Item::Symbol(Box::new(SymbolInst { id: 105, tag: "-K9".into(), ..Default::default() })) };
    let holders = Page { wires: vec![Wire { id: 101, ..Default::default() }], conn_defs: vec![ConnDef { id: 102, ..Default::default() }], cable_defs: vec![CableDef { id: 103, ..Default::default() }], switched_off: vec![off], ..pages(1)[0].clone() };
    let list: PageList = vec![holders].into();
    // A page bound to another device or cable is equal and not the same.
    let binds: [fn(&mut Page); 6] = [
        |pg| pg.symbols[0].device.0 = 7,
        |pg| pg.symbols[0].cable_ref.0 = 7,
        |pg| pg.wires[0].cable_ref.0 = 7,
        |pg| pg.conn_defs[0].cable_ref.0 = 7,
        |pg| pg.cable_defs[0].cable_ref.0 = 7,
        |pg| match &mut pg.switched_off[0].item {
            Item::Symbol(s) => s.device.0 = 7,
            _ => unreachable!(),
        },
    ];
    for (i, bind) in binds.into_iter().enumerate() {
        let mut now = list.clone();
        bind(&mut now[0]);
        assert_eq!(now, list);
        now.share_same(&list, |_| true);
        assert_eq!(copied(&list, &now), [0], "holder {i}");
    }
}

#[test]
fn a_page_with_a_value_that_is_not_a_number_is_shared_when_the_rest_is_the_same() {
    let mut list = pages(2);
    list[0].scale = f32::NAN;
    let mut now = apart(&list);
    now.share_same(&list, |_| true);
    assert_eq!(copied(&list, &now), Vec::<usize>::new());
    now[0].name = "Other".into();
    now.share_same(&list, |_| true);
    assert_eq!(copied(&list, &now), [0]);
}

#[test]
fn sharing_pages_with_one_id_keeps_what_each_holds() {
    let mut list = pages(3);
    list[1].id = 1;
    let mut now = apart(&list);
    now.remove(0);
    let held = apart(&now);
    now.share_same(&list, |_| true);
    assert_eq!(now, held);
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

fn cabinets(n: u64) -> EnclosureList {
    use crate::model::panel::{ItemKind, PanelItem};
    (1..=n)
        .map(|i| Enclosure { id: i, name: format!("+CAB{i}"), items: vec![PanelItem { id: 100 + i, kind: ItemKind::Device, tag: format!("-K{i}"), ..Default::default() }], ..Default::default() })
        .collect()
}

/// The places of the enclosures `a` and `b` do not share.
fn copied_cabinets(a: &Project, b: &Project) -> Vec<usize> {
    let (a, b) = (a.layout.enclosures.as_arcs(), b.layout.enclosures.as_arcs());
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| !Arc::ptr_eq(&a[i], &b[i])).collect()
}

#[test]
fn a_clone_of_a_layout_copies_no_enclosure_and_an_edit_copies_one() {
    let mut prj = Project::default();
    prj.layout.enclosures = cabinets(40);
    let mut edited = prj.clone();
    assert_eq!(copied_cabinets(&prj, &edited), Vec::<usize>::new());
    edited.layout.enclosures[7].items[0].x = 50.0;
    assert_eq!(copied_cabinets(&prj, &edited), [7]);
    assert_eq!(prj.layout.enclosures[7].items[0].x, 0.0);
    assert!(prj != edited);
    // The file holds them as a list of enclosures.
    let list: Vec<Enclosure> = prj.layout.enclosures.iter().cloned().collect();
    assert_eq!(serde_json::to_string(&prj.layout.enclosures).unwrap(), serde_json::to_string(&list).unwrap());
}

#[test]
fn walks_over_the_layout_copy_only_the_enclosures_they_change() {
    let mut prj = Project::default();
    prj.layout.enclosures = cabinets(9);
    prj.sync_device_ids();
    prj.refresh_rail_mounts();
    let before = prj.clone();
    prj.sync_device_ids();
    prj.settle_device_refs();
    prj.bind_unbound_devices();
    prj.refresh_rail_mounts();
    assert_eq!(copied_cabinets(&before, &prj), Vec::<usize>::new());
    // A device renamed by its row, and one bound to the device of another tag.
    let id = prj.names.remove("-K3").unwrap();
    prj.names.insert("-K30".into(), id);
    prj.settle_device_refs();
    assert_eq!(copied_cabinets(&before, &prj), [2]);
    let item = &prj.layout.enclosures[2].items[0];
    assert_eq!((item.tag.as_str(), item.device.0), ("-K30", id));
    prj.layout.enclosures[4].owner_device = "-K1".into();
    prj.bind_devices();
    assert_eq!(copied_cabinets(&before, &prj), [2, 4]);
    assert_eq!(Some(&prj.layout.enclosures[4].owner.0), prj.names.get("-K1"));
}

/// `page_settled` leaves out no page that still has a holder to bind or to name, whichever kind of holder it is.
#[test]
fn every_kind_of_holder_is_bound_and_named_on_a_page_of_its_own() {
    use crate::model::options::{Item, SwitchedOff};
    use crate::model::{Cable, CableDef, ConnDef, Wire};
    let symbol = SymbolInst { id: 101, tag: "-K1".into(), ..Default::default() };
    let mut cable_symbol = SymbolInst { id: 102, tag: "-W1".into(), ..Default::default() };
    cable_symbol.values.set_cable("-W1");
    let wire = Wire { id: 103, cable: "-W1".into(), ..Default::default() };
    let point = ConnDef { id: 104, cable: "-W1".into(), ..Default::default() };
    let line = CableDef { id: 105, cable: "-W1".into(), ..Default::default() };
    let off = |item: Item| Page { switched_off: vec![SwitchedOff { index: 0, item }], ..Default::default() };
    let kinds = [
        Page { symbols: vec![symbol.clone()], ..Default::default() },
        Page { symbols: vec![cable_symbol.clone()], ..Default::default() },
        Page { wires: vec![wire.clone()], ..Default::default() },
        Page { conn_defs: vec![point.clone()], ..Default::default() },
        Page { cable_defs: vec![line.clone()], ..Default::default() },
        off(Item::Symbol(Box::new(symbol))),
        off(Item::Symbol(Box::new(cable_symbol))),
        off(Item::Wire(Box::new(wire))),
        off(Item::ConnDef(point)),
        off(Item::CableDef(line)),
    ];
    for (kind, page) in kinds.into_iter().enumerate() {
        let mut prj = Project { pages: vec![Page { id: 1, ..page }].into(), cables: vec![Cable { id: 7, tag: "-W1".into(), ..Default::default() }], next_id: 1000, ..Project::default() };
        prj.names.insert("-K1".into(), 8);
        prj.bind_devices();
        let ids = prj.bound_ids();
        assert!(ids.contains(&7) || ids.contains(&8), "kind {kind} is bound: {ids:?}");
        let id = prj.names.remove("-K1").unwrap();
        prj.names.insert("-K2".into(), id);
        prj.cables[0].tag = "-W2".into();
        prj.settle_device_refs();
        assert_eq!(prj.bound_ids(), ids, "kind {kind} keeps its id");
        let text = serde_json::to_string(&prj.pages).unwrap();
        assert!(!text.contains("-K1") && !text.contains("-W1"), "kind {kind} takes the new name: {text}");
    }
}

/// A value that is not a number is the same as itself; everything else is compared as `==` does it: without the ids a text
/// is bound to, and 0.0 is -0.0. A text of the user is compared as it is written.
#[test]
fn a_value_that_is_not_a_number_changes_nothing_else_of_a_comparison() {
    use crate::model::device_ref::{CableRef, DeviceRef};
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Row(f32, DeviceRef, CableRef, f32, &'static str, char);
    let row = |text| Row(f32::NAN, DeviceRef(7), CableRef(0), 0.0, text, '"');
    let a = row("a \"-0.0\" \\");
    assert!(same(&a, &row(a.4)));
    assert!(same(&a, &Row { 1: DeviceRef(12), 2: CableRef(3), 3: -0.0, ..a }));
    assert!(!same(&a, &Row { 3: -0.05, ..a }) && !same(&Row { 3: 0.05, ..a }, &Row { 3: -0.05, ..a }));
    assert!(!same(&a, &Row { 0: f32::INFINITY, ..a }) && !same(&a, &Row { 0: 1.0, ..a }));
    assert!(!same(&a, &row("a \"0.0\" \\")) && !same(&row("DeviceRef(1)"), &row("DeviceRef(2)")));
}
