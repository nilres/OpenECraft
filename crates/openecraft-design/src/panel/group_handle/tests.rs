use super::*;
use crate::model::panel::ItemGroup;
use crate::model::Project;
use crate::panel::Face;

fn item(id: u64, kind: ItemKind, [x, y, w, h, d]: [f32; 5]) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d, group: 50, ..Default::default() }
}

/// A rail with a device on it and a duct over it as a group, and a plate beside them.
fn cabinet() -> Enclosure {
    let mut e = Enclosure { id: 1, name: "+C1".into(), width: 1000.0, height: 1200.0, depth: 300.0, ..Default::default() };
    e.items.push(item(11, ItemKind::Rail, [50.0, 300.0, 200.0, 35.0, 7.5]));
    let mut device = PanelItem { group: 0, ..item(12, ItemKind::Device, [60.0, 0.0, 45.0, 80.0, 70.0]) };
    device.seat_on(&e.items[0].clone());
    e.items.push(device);
    e.items.push(item(13, ItemKind::Duct, [50.0, 200.0, 200.0, 40.0, 60.0]));
    e.items.push(PanelItem { group: 0, ..item(14, ItemKind::MountingPlate, [500.0, 500.0, 300.0, 300.0, 3.0]) });
    e.groups.push(ItemGroup { id: 50, name: "Row".into(), ..Default::default() });
    e
}

fn at(e: &Enclosure) -> Vec<[f32; 2]> {
    e.items.iter().map(|i| [i.x, i.y]).collect()
}

fn on(item: u64, point: &str) -> ConstraintRef {
    ConstraintRef { item, point: point.into() }
}

#[test]
fn a_group_moves_by_the_corner_of_its_box_with_what_is_mounted_on_it() {
    let mut e = cabinet();
    let was = at(&e);
    assert_eq!(place(&e, &[], 50), Some([50.0, 200.0, 0.0]));
    move_to(&mut e, &[], 50, Goal::At([100.0, 260.0])).unwrap();
    let moved = |k: usize| [was[k][0] + 50.0, was[k][1] + 60.0];
    // The device on the rail is no member and goes along; the plate stays.
    assert_eq!(at(&e), [moved(0), moved(1), moved(2), was[3]]);
}

#[test]
fn a_group_goes_with_a_handle_of_its_item_onto_a_mounting_point() {
    let mut e = cabinet();
    choose(&mut e, &[], 50, on(13, "bottom_right")).unwrap();
    assert_eq!(place(&e, &[], 50).map(|p| [p[0], p[1]]), Some([250.0, 240.0]));
    move_to(&mut e, &[], 50, Goal::On(14, "top_left")).unwrap();
    assert_eq!(place(&e, &[], 50).map(|p| [p[0], p[1]]), Some([500.0, 500.0]));
    assert_eq!((e.items[0].x, e.items[0].y), (300.0, 560.0));
    // Beside the plate it lies on the face; with the middles of its items on the plate it is mounted there.
    assert_eq!((e.items[0].mounted_on, e.items[2].z), (0, 0.0));
    choose(&mut e, &[], 50, on(0, "middle")).unwrap();
    let device = e.items[1].z;
    move_to(&mut e, &[], 50, Goal::On(14, "middle")).unwrap();
    assert_eq!(e.items.iter().map(|i| i.mounted_on).collect::<Vec<_>>(), [14, e.items[1].mounted_on, 14, 0]);
    assert_eq!((e.items[0].z, e.items[1].z, e.items[2].z), (3.0, device + 3.0, 3.0));
    assert!(e.items[1].seated_on(&e.items[0]));
    // Moved off it is on the face again.
    let there = e.clone();
    move_to(&mut e, &[], 50, Goal::At([200.0, 200.0])).unwrap();
    assert_eq!((e.items[0].mounted_on, e.items[0].z, e.items[1].z), (0, 0.0, device));
    e = there;
    // Not on what moves with it, not on a point there is none of.
    let before = e.clone();
    assert!(move_to(&mut e, &[], 50, Goal::On(12, "top_left")).is_err());
    assert!(move_to(&mut e, &[], 50, Goal::On(14, "nowhere")).is_err());
    assert_eq!(e, before);
}

#[test]
fn the_handle_stays_with_its_group_and_falls_back_to_the_box() {
    let mut e = cabinet();
    choose(&mut e, &[], 50, on(13, "middle")).unwrap();
    // The group gets another item: ID and handle are the same.
    e.items[3].group = 50;
    assert_eq!(current(&e, &[], 50), Some(on(13, "middle")));
    // The item of the handle leaves it.
    e.items[2].group = 0;
    assert_eq!(current(&e, &[], 50), Some(on(0, "top_left")));
    assert!(choose(&mut e, &[], 50, on(13, "middle")).is_err());
    choose(&mut e, &[], 50, on(0, "top_left")).unwrap();
    assert_eq!(e.groups[0].handle, None);
}

#[test]
fn a_group_on_several_surfaces_is_not_moved() {
    let mut e = cabinet();
    e.items[2].face = Face::Door;
    let before = e.clone();
    assert!(move_to(&mut e, &[], 50, Goal::At([0.0, 0.0])).is_err());
    assert!(move_to(&mut e, &[], 51, Goal::At([0.0, 0.0])).is_err());
    assert_eq!(e, before);
}

#[test]
fn copies_of_a_group_have_its_handle_on_their_own_items() {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let mut e = cabinet();
    choose(&mut e, &[], 50, on(13, "right")).unwrap();
    prj.layout.enclosures.push(e);
    let clip = crate::panel::clipboard::copy_items(&prj.layout.enclosures[0], &[11, 13]);
    let mut new = crate::panel::clipboard::paste_items(&mut prj, 0, &clip, Face::Plate, P { x: 400.0, y: 50.0 });
    new.extend(crate::panel::pattern_copy(&mut prj, 0, &[11, 13], 2, 1, 300.0, 0.0));
    let e = &prj.layout.enclosures[0];
    assert_eq!(e.groups.len(), 3);
    for g in &e.groups[1..] {
        let r = current(e, &[], g.id).unwrap();
        assert!(new.contains(&r.item) && r.point == "right" && e.item(r.item).unwrap().kind == ItemKind::Duct);
    }
}
