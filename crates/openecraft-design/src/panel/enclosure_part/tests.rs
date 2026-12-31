use super::*;
use crate::panel::{Align, Anchor, DoorLeaf, Enclosure, EnclosureExt, Face, MountingPlane, PanelItem};
use crate::parts::Part;

fn body(number: &str, [w, h, d]: [f32; 3], tech: &str) -> Part {
    Part { number: number.into(), group: "Enclosure".into(), subgroup: "Enclosure".into(), width: w, height: h, depth: d, tech_data: tech.into(), ..Default::default() }
}

fn item(id: u64, kind: ItemKind, [x, y, w, h, d]: [f32; 5]) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d, ..Default::default() }
}

/// A cabinet of 800 x 1000 x 300 with a rail near its right end and two devices, and a smaller part.
fn cabinet() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(body("BIG", [800.0, 1000.0, 300.0], "Plinth: 100"));
    prj.parts.push(body("SMALL", [500.0, 700.0, 210.0], "Door hinge: right"));
    prj.parts.push(Part { number: "FAN".into(), accessory: true, fits: vec!["BIG".into()], ..Default::default() });
    prj.parts.push(Part { number: "LAMP".into(), accessory: true, fits: vec!["BIG".into(), "SMALL".into()], ..Default::default() });
    let mut e = crate::panel::new_enclosure(&mut prj, "BIG", "+C1");
    e.set_device_tag("-UC1");
    e.items.push(item(1, ItemKind::Device, [60.0, 100.0, 45.0, 80.0, 70.0]));
    e.items.push(item(2, ItemKind::Device, [600.0, 100.0, 45.0, 80.0, 70.0]));
    e.items.push(PanelItem { part: "FAN".into(), face: Face::Left, ..item(3, ItemKind::Accessory, [50.0, 100.0, 60.0, 60.0, 20.0]) });
    e.items.push(PanelItem { part: "LAMP".into(), face: Face::Door, ..item(4, ItemKind::Accessory, [100.0, 100.0, 60.0, 60.0, 20.0]) });
    prj.layout.enclosures.push(e);
    prj.devices.entry("-UC1".into()).or_default().parts.push(serde_json::from_value(serde_json::json!({ "number": "BIG", "count": 1 })).unwrap());
    prj
}

fn listed(prj: &Project, before: &Before) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = misfits(prj, 0, before).into_iter().map(|m| m.items).collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn a_smaller_part_leaves_everything_in_place_and_lists_what_does_not_fit() {
    let mut prj = cabinet();
    let old = prj.layout.enclosures[0].clone();
    assert_eq!((old.build.plinth, old.build.plinth_included), (100.0, true));
    let before = exchange(&mut prj, 0, "SMALL").unwrap();
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.id, e.part.as_str(), e.width, e.height, e.depth), (old.id, "SMALL", 500.0, 700.0, 210.0));
    assert_eq!((e.build.plinth, e.build.plinth_included, e.door_hinge), (0.0, false, crate::panel::DoorHinge::Right));
    assert_eq!(e.items, old.items);
    // The body is the part of its device too.
    assert_eq!(prj.devices["-UC1"].parts[0].number, "SMALL");
    // The device right of the new plate, and the fan made for the part before.
    assert_eq!(listed(&prj, &before), [vec![2], vec![3]]);
    // What was put right leaves the list.
    prj.layout.enclosures[0].items[1].x = 200.0;
    assert_eq!(listed(&prj, &before), [vec![3]]);
}

#[test]
fn what_did_not_fit_before_is_not_listed_as_new() {
    let mut prj = cabinet();
    prj.layout.enclosures[0].items[0].x = -30.0;
    let before = exchange(&mut prj, 0, "SMALL").unwrap();
    assert_eq!(listed(&prj, &before), [vec![2], vec![3]]);
}

#[test]
fn a_mounting_plane_that_reaches_outside_is_listed_too() {
    let mut prj = cabinet();
    crate::panel::add_plane(&mut prj, 0, MountingPlane { x: 500.0, y: 300.0, w: 200.0, h: 200.0, distance: 80.0, ..Default::default() }).unwrap();
    let before = exchange(&mut prj, 0, "SMALL").unwrap();
    let name = prj.layout.enclosures[0].planes[0].name.clone();
    assert!(misfits(&prj, 0, &before).iter().any(|m| m.items.is_empty() && m.reason.contains(&name)));
}

#[test]
fn an_anchored_item_follows_its_edge_and_the_door_keeps_its_leaves() {
    let mut prj = cabinet();
    prj.parts[1].tech_data.clear();
    let e = &mut prj.layout.enclosures[0];
    e.door_leaves = vec![DoorLeaf { x: 0.0, w: 400.0, ..Default::default() }, DoorLeaf { x: 400.0, w: 400.0, ..Default::default() }];
    e.items[1].anchor = Anchor { x: Align::End(0.0), ..Default::default() };
    crate::panel::capture_anchors(e, &[2]);
    let gap = |e: &Enclosure| e.face_size(Face::Plate).0 - e.items[1].x - e.items[1].w;
    let was = gap(e);
    let before = exchange(&mut prj, 0, "SMALL").unwrap();
    let e = &prj.layout.enclosures[0];
    assert!((gap(e) - was).abs() < 0.01);
    assert_eq!(e.door_leaves.iter().map(|l| l.w).collect::<Vec<_>>(), [250.0, 250.0]);
    assert_eq!(listed(&prj, &before), [vec![3]]);
}

#[test]
fn a_part_that_is_no_enclosure_or_states_no_size_is_refused_and_nothing_changes() {
    let mut prj = cabinet();
    prj.parts.push(body("FLAT", [500.0, 700.0, 0.0], ""));
    let was = prj.clone();
    for number in ["FAN", "FLAT", "BIG", "NONE"] {
        assert!(exchange(&mut prj, 0, number).is_err(), "{number}");
    }
    assert_eq!(prj, was);
    let room = crate::panel::new_room(&mut prj, "+R1", 5000.0, 4000.0, 2500.0);
    prj.layout.enclosures.push(room);
    assert!(exchange(&mut prj, 1, "SMALL").is_err());
}
