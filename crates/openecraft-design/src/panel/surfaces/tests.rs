use super::*;
use crate::model::manufacturing::{BarPlace, CopperBar};
use crate::panel::{in_frame, item_box, mounted_items, Align, Anchor, MountingPlane, PanelRotation, PlaneKind};

fn item(id: u64, kind: ItemKind, [x, y, w, h, d]: [f32; 5]) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d, ..Default::default() }
}

/// A cabinet 600 x 800 x 250 with a rail that carries a device, a lamp on the door and a plate on stand-offs.
fn cabinet() -> (Project, u64) {
    let mut prj = Project::default();
    let mut e = Enclosure { id: 1, name: "+C1".into(), ..Default::default() };
    e.items.push(item(11, ItemKind::Rail, [50.0, 300.0, 400.0, 35.0, 7.5]));
    let mut device = PanelItem { tag: "-K1".into(), ..item(12, ItemKind::Device, [60.0, 0.0, 45.0, 80.0, 70.0]) };
    device.seat_on(&e.items[0].clone());
    e.items.push(device);
    e.items.push(PanelItem { face: Face::Door, ..item(13, ItemKind::Accessory, [100.0, 100.0, 60.0, 60.0, 40.0]) });
    prj.layout.enclosures.push(e);
    let plane = MountingPlane { x: 20.0, y: 100.0, w: 200.0, h: 200.0, distance: 100.0, thickness: 3.0, ..Default::default() };
    let id = crate::panel::add_plane(&mut prj, 0, plane).unwrap();
    (prj, id)
}

fn close(a: V3, b: V3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn every_surface_is_found_again_by_its_key() {
    let (mut prj, _) = cabinet();
    let mut room = crate::panel::new_room(&mut prj, "+R1", 5000.0, 4000.0, 2500.0);
    room.inner_walls.push(crate::panel::InnerWall { id: 77, a: [2000.0, 500.0], b: [2000.0, 3000.0], thickness: 100.0 });
    prj.layout.enclosures.push(room);
    let mut keys = std::collections::BTreeSet::new();
    for (ei, e) in prj.layout.enclosures.iter().enumerate() {
        for s in surfaces(&prj, e) {
            assert!(keys.insert(s.key.clone()), "{} twice", s.key);
            assert_eq!(SurfaceRef::parse(&s.key.to_string()), Some(s.key.clone()));
            assert!(!s.title.is_empty());
            assert_eq!(find(&prj, &s.key), Some((ei, s)));
        }
    }
    // Seven faces, two sides of the plate, five sides of three items; the walls of the room inside and outside.
    assert_eq!(keys.iter().filter(|k| find(&prj, k).unwrap().0 == 0).count(), 7 + 2 + 15);
    assert!(keys.contains(&SurfaceRef { owner: 77, surface: "b".into() }));
}

#[test]
fn a_key_stays_when_others_go_and_finds_nothing_once_its_own_is_gone() {
    let (mut prj, first) = cabinet();
    let second = crate::panel::add_plane(&mut prj, 0, MountingPlane { w: 100.0, h: 100.0, distance: 50.0, ..Default::default() }).unwrap();
    let key = face_ref(&prj.layout.enclosures[0], Face::Plane(second, 1));
    let of = |prj: &Project, key: &SurfaceRef| find(prj, key).map(|s| s.1.of);
    crate::panel::remove_plane(&mut prj.layout.enclosures[0], first);
    prj.layout.enclosures[0].name = "+C9".into();
    assert_eq!(of(&prj, &key), Some(Of::Face(Face::Plane(second, 1))));
    crate::panel::remove_plane(&mut prj.layout.enclosures[0], second);
    assert_eq!(of(&prj, &key), None);
    let front = SurfaceRef { owner: 12, surface: "front".into() };
    assert_eq!(of(&prj, &front), Some(Of::Item(12, Side::Front)));
    crate::panel::remove_items(&mut prj.layout.enclosures[0], &[12]);
    assert_eq!(of(&prj, &front), None);
    assert_eq!(SurfaceRef::parse("plate"), None);
}

#[test]
fn the_sides_of_an_item_lie_on_its_box_and_turn_with_it() {
    let (mut prj, plane) = cabinet();
    for face in [Face::Plate, Face::Left, Face::Bottom, Face::Door, Face::Plane(plane, 1)] {
        for turn in [PanelRotation::Deg0, PanelRotation::Deg90, PanelRotation::Deg180] {
            let it = &mut prj.layout.enclosures[0].items[2];
            (it.face, it.rotation) = (face, Some(turn));
            let e = &prj.layout.enclosures[0];
            let it = &e.items[2];
            let (lo, hi) = item_box(e, it);
            let centre: V3 = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
            for s in item_surfaces(&prj, e, it) {
                let (w, h) = s.size;
                for corner in [[0.0, 0.0, 0.0], [w, 0.0, 0.0], [0.0, h, 0.0], [w, h, 0.0]] {
                    let q = in_frame(&s.frame, corner);
                    assert!((0..3).all(|k| (q[k] - lo[k]).abs() < 0.01 || (q[k] - hi[k]).abs() < 0.01), "{face:?} {turn:?} {}: {q:?} in {lo:?} {hi:?}", s.title);
                }
                // The normal leads out of the item.
                let out = in_frame(&s.frame, [w / 2.0, h / 2.0, 0.0]);
                let n = s.frame[3];
                assert!((0..3).map(|k| (out[k] - centre[k]) * n[k]).sum::<f32>() > 0.0, "{face:?} {turn:?} {}", s.title);
            }
        }
    }
    // The left side of a device turned by a quarter looks up.
    let normal = |prj: &Project, turn| {
        let mut e = prj.layout.enclosures[0].clone();
        let it = &mut e.items[2];
        (it.face, it.rotation) = (Face::Plate, Some(turn));
        item_surfaces(prj, &e, &e.items[2])[1].frame[3]
    };
    assert!(close(normal(&prj, PanelRotation::Deg0), [-1.0, 0.0, 0.0]));
    assert!(close(normal(&prj, PanelRotation::Deg90), [0.0, -1.0, 0.0]));
}

#[test]
fn two_faces_exchange_what_is_on_them_and_what_does_not_fit_is_listed() {
    let (mut prj, plane) = cabinet();
    let on = |prj: &Project, id: u64| prj.layout.enclosures[0].item(id).unwrap().face;
    let small = Face::Plane(plane, 0);
    prj.layout.enclosures[0].items.push(PanelItem { face: small, anchor: Anchor { x: Align::End(10.0), y: Align::Free }, ..item(14, ItemKind::Accessory, [130.0, 50.0, 60.0, 60.0, 30.0]) });
    let bar = CopperBar { id: 21, enclosure: "+C1".into(), place: Some(BarPlace { at: [100.0, 600.0, 20.0], ..Default::default() }), ..Default::default() };
    prj.layout.manufacturing.bars.push(bar);
    let dimension = |id, face| crate::panel::LayoutDimension { id, face, kind: crate::model::DimKind::Horizontal, a: Default::default(), b: Default::default(), offset: 10.0 };
    prj.layout.enclosures[0].face_dimensions = vec![dimension(31, Face::Plate), dimension(32, small), dimension(33, Face::Door)];
    let before = prj.clone();
    let done = exchange(&mut prj, 0, Face::Plate, small, false).unwrap();
    assert_eq!((done.moved.clone(), done.bars.clone()), (vec![11, 12, 14], vec![21]));
    assert_eq!((on(&prj, 11), on(&prj, 12), on(&prj, 13), on(&prj, 14)), (small, small, Face::Door, Face::Plate));
    assert_eq!(prj.layout.manufacturing.bars[0].place.as_ref().unwrap().face, small);
    assert_eq!(prj.layout.enclosures[0].face_dimensions.iter().map(|d| d.face).collect::<Vec<_>>(), [small, Face::Plate, Face::Door]);
    // The rail still carries its device, and the places are those from before.
    let e = &prj.layout.enclosures[0];
    assert_eq!(mounted_items(e, &[11]), vec![11, 12]);
    assert_eq!((e.items[0].x, e.items[0].y), (50.0, 300.0));
    assert_eq!(e.item(14).unwrap().anchor.x, Align::End(e.face_size(Face::Plate).0 - 190.0));
    // The rail is longer than the plate on stand-offs, the accessory has room on the mounting plate.
    let listed = |id: u64| done.misfits.iter().any(|m| m.items.contains(&id));
    assert!(listed(11) && listed(12), "{:?}", done.misfits);
    assert!(!listed(14) && !listed(13), "{:?}", done.misfits);
    // Back again all is as it was.
    exchange(&mut prj, 0, small, Face::Plate, false).unwrap();
    assert_eq!(prj.layout.enclosures[0].items.iter().map(|i| (i.id, i.face, i.x, i.y, i.mounted_on)).collect::<Vec<_>>(), before.layout.enclosures[0].items.iter().map(|i| (i.id, i.face, i.x, i.y, i.mounted_on)).collect::<Vec<_>>());
    assert_eq!(prj.layout.manufacturing, before.layout.manufacturing);
    assert_eq!(prj.layout.enclosures[0].face_dimensions, before.layout.enclosures[0].face_dimensions);
}

#[test]
fn a_device_moved_over_keeps_its_own_support() {
    // A rail on the door lies where the device comes to: the device does not become one of that rail.
    let (mut prj, _) = cabinet();
    let e = &mut prj.layout.enclosures[0];
    let rail = PanelItem { face: Face::Door, ..item(15, ItemKind::Rail, [50.0, 300.0, 400.0, 35.0, 7.5]) };
    e.items.push(rail);
    e.items.retain(|i| i.id != 11);
    let it = e.items.iter_mut().find(|i| i.id == 12).unwrap();
    (it.mounted_on, it.mounting_explicit, it.seated_on_rail) = (0, false, false);
    assert!(support(e, e.item(12).unwrap()).is_none());
    let done = exchange(&mut prj, 0, Face::Plate, Face::Door, true).unwrap();
    assert_eq!(done.moved, vec![12]);
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.item(12).unwrap().face, e.item(13).unwrap().face), (Face::Door, Face::Door));
    assert!(support(e, e.item(12).unwrap()).is_none());
    assert!(done.misfits.iter().any(|m| m.items.contains(&12)), "{:?}", done.misfits);
}

#[test]
fn an_accessory_not_made_for_the_surface_is_listed() {
    let (mut prj, _) = cabinet();
    prj.parts.push(crate::parts::Part { number: "FAN".into(), tech_data: "Faces: door".into(), ..Default::default() });
    prj.layout.enclosures[0].items[2].part = "FAN".into();
    assert!(misfits(&prj, 0, &[13]).is_empty());
    let done = exchange(&mut prj, 0, Face::Door, Face::Plate, true).unwrap();
    assert!(done.misfits.iter().any(|m| m.items == [13] && m.reason.contains("not made for this surface")), "{:?}", done.misfits);
}

#[test]
fn faces_that_take_nothing_are_refused_and_nothing_changes() {
    let (mut prj, _) = cabinet();
    let barrier = crate::panel::add_plane(&mut prj, 0, MountingPlane { kind: PlaneKind::Barrier, w: 100.0, h: 100.0, distance: 50.0, ..Default::default() }).unwrap();
    let before = prj.layout.clone();
    for (a, b) in [(Face::Plate, Face::Plate), (Face::Plate, Face::Plane(barrier, 0)), (Face::Wall(1), Face::Plate)] {
        assert!(exchange(&mut prj, 0, a, b, false).is_err());
    }
    assert!(exchange(&mut prj, 5, Face::Plate, Face::Door, false).is_err());
    assert_eq!(prj.layout, before);
}
