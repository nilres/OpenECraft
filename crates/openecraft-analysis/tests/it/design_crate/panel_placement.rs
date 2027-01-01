use openecraft_core::panel::placement::*;
// uses of the module
use openecraft_core::panel::EnclosureExt;
use openecraft_core::panel::{Enclosure, ItemKind, PanelItem};
use openecraft_core::model::panel::{Align, Anchor};
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

fn item(id: u64, kind: ItemKind, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d: 20.0, ..Default::default() }
}

#[test]
fn align_kinds_place_and_capture() {
    assert_eq!(Align::Start(20.0).place(500.0, 0.0, 100.0), (20.0, 100.0));
    assert_eq!(Align::Center(10.0).place(500.0, 0.0, 100.0), (210.0, 100.0));
    assert_eq!(Align::End(20.0).place(500.0, 0.0, 100.0), (380.0, 100.0));
    assert_eq!(Align::Stretch(40.0, 60.0).place(500.0, 0.0, 100.0), (40.0, 400.0));
    assert_eq!(Align::Free.place(500.0, 7.0, 100.0), (7.0, 100.0));
    for a in [Align::Start(20.0), Align::Center(-15.0), Align::End(5.0), Align::Stretch(10.0, 30.0)] {
        let (pos, size) = a.place(800.0, 0.0, 50.0);
        assert_eq!(a.capture(800.0, pos, size), a);
        assert_eq!(Align::parse(&a.text()), Some(a));
    }
    assert_eq!(Align::parse("stretch:10"), Some(Align::Stretch(10.0, 10.0)));
    assert_eq!(Align::parse("middle:1"), None);
}

#[test]
fn anchored_items_follow_the_enclosure_size() {
    let mut e = Enclosure::default();
    let mut duct = item(1, ItemKind::Duct, 0.0, 0.0, 100.0, 40.0);
    duct.anchor = Anchor { x: Align::Stretch(0.0, 0.0), y: Align::End(0.0) };
    let mut fan = item(2, ItemKind::Accessory, 0.0, 0.0, 204.0, 204.0);
    fan.face = Face::Left;
    fan.anchor = Anchor { x: Align::Center(0.0), y: Align::End(150.0) };
    e.items = vec![duct, fan];
    apply_anchors(&mut e);
    let (pw, ph) = e.plate_size();
    let d = e.item(1).unwrap();
    assert_eq!((d.x, d.w, d.y), (0.0, pw, ph - 40.0));
    e.width = 800.0;
    e.height = 1000.0;
    e.depth = 300.0;
    apply_anchors(&mut e);
    let (pw, ph) = e.plate_size();
    let d = e.item(1).unwrap();
    assert_eq!((d.w, d.y), (pw, ph - 40.0));
    let f = e.item(2).unwrap();
    assert_eq!((f.x, f.y), ((300.0 - 204.0) / 2.0, 1000.0 - 150.0 - 204.0));
    // Moving an anchored item keeps the kind of anchor with the new distance.
    e.items[1].y -= 100.0;
    capture_anchors(&mut e, &[2]);
    assert_eq!(e.item(2).unwrap().anchor.y, Align::End(250.0));
}

#[test]
fn pattern_of_copies() {
    let mut prj = demo_project();
    prj.layout.enclosures[0].items.clear();
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(item(id, ItemKind::Cutout, 10.0, 20.0, 30.0, 30.0));
    let copies = pattern_copy(&mut prj, 0, &[id], 3, 2, 50.0, 60.0);
    assert_eq!(copies.len(), 5);
    let e = &prj.layout.enclosures[0];
    let last = e.item(*copies.last().unwrap()).unwrap();
    assert_eq!((last.x, last.y), (110.0, 80.0));
    // Devices are not copied.
    let (_, k1) = demo_project().layout.find_device("-K1").map(|(i, it)| (i, it.id)).unwrap();
    let mut prj = demo_project();
    assert!(pattern_copy(&mut prj, 0, &[k1], 2, 1, 50.0, 0.0).is_empty());
}

#[test]
fn align_distribute_and_rail() {
    let items = vec![
        item(1, ItemKind::Device, 10.0, 100.0, 40.0, 60.0),
        item(2, ItemKind::Device, 100.0, 120.0, 20.0, 40.0),
        item(3, ItemKind::Device, 300.0, 90.0, 40.0, 50.0),
    ];
    let mut e = Enclosure { items, ..Default::default() };
    align(&mut e, &[1, 2, 3], AlignTo::Top);
    assert!(e.items.iter().all(|i| i.y == 90.0));
    align(&mut e, &[1, 2, 3], AlignTo::Bottom);
    assert!(e.items.iter().all(|i| i.y + i.h == 150.0));
    distribute(&mut e, &[1, 2, 3], true);
    // Gap: (340 - 10 - 100) / 2 = 115
    assert_eq!(e.item(2).unwrap().x, 10.0 + 40.0 + 115.0);
    // Line up on a rail at y 300 (centre 317.5), 5 mm apart.
    e.items.push(PanelItem { id: 9, kind: ItemKind::Rail, x: 0.0, y: 300.0, w: 200.0, h: 35.0, d: 7.5, ..Default::default() });
    assert!(arrange_on_rail(&mut e, 9, &[1, 2, 3], 5.0));
    let xs: Vec<f32> = [1, 2, 3].iter().map(|id| e.item(*id).unwrap().x).collect();
    assert_eq!(xs, vec![5.0, 50.0, 75.0]);
    assert!(e.items.iter().filter(|i| i.kind == ItemKind::Device).all(|i| i.z == 7.5 && (i.center().y - 317.5).abs() < 0.01));
    e.items[0].w = 100.0;
    assert!(!arrange_on_rail(&mut e, 9, &[1, 2, 3], 50.0));
}

fn profile(id: u64, kind: ItemKind, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { d: if kind == ItemKind::Duct { 60.0 } else { 7.5 }, ..item(id, kind, x, y, w, h) }
}

fn rail(id: u64, x: f32, y: f32, w: f32) -> PanelItem {
    profile(id, ItemKind::Rail, x, y, w, 35.0)
}

/// A cabinet with a mounting plate of 750 x 950 mm.
fn cabinet(items: Vec<PanelItem>) -> Enclosure {
    let e = Enclosure { width: 800.0, height: 1000.0, items, ..Default::default() };
    assert_eq!(e.face_size(Face::Plate), (750.0, 950.0));
    e
}

/// Where the items begin and end from left to right.
fn across<const N: usize>(e: &Enclosure, ids: [u64; N]) -> [(f32, f32); N] {
    ids.map(|id| e.item(id).map(|i| (i.x, i.x + i.w)).unwrap())
}

#[test]
fn rails_fit_between_the_ducts_or_to_the_edge() {
    // A duct down the left side, one on the right that ends half way.
    let ducts = [profile(1, ItemKind::Duct, 0.0, 0.0, 40.0, 950.0), profile(2, ItemKind::Duct, 710.0, 0.0, 40.0, 475.0)];
    let mut long = rail(4, 20.0, 200.0, 700.0);
    long.anchor.x = Align::Stretch(20.0, 30.0);
    let device = PanelItem { mounted_on: 3, ..item(9, ItemKind::Device, 200.0, 90.0, 45.0, 60.0) };
    let mut e = cabinet(ducts.into_iter().chain([rail(3, 150.0, 100.0, 300.0), long, rail(5, 300.0, 700.0, 100.0), device.clone()]).collect());
    let mut other = e.clone();
    // Longer, shorter where it ran into the duct, and to the edge below the end of the right one.
    assert!(fit(&mut e, &[3, 4, 5, 9], &End::ALL, 5.0).is_empty());
    assert_eq!(across(&e, [3, 4, 5]), [(45.0, 705.0), (45.0, 705.0), (45.0, 745.0)]);
    assert_eq!(e.item(4).unwrap().anchor.x, Align::Stretch(45.0, 45.0));
    assert_eq!(e.item(9).unwrap(), &device, "a device stays where it is on its rail");
    fit(&mut other, &[9, 5, 4, 3], &End::ALL, 5.0);
    assert_eq!(e, other, "the order of the ids does not matter");
    fit(&mut e, &[3, 4, 5], &End::ALL, 5.0);
    assert_eq!(e, other, "they fit already");
    // One length; the device of the first rail would be beyond its end.
    assert_eq!(set_lengths(&mut e, &[3, 5, 9], 120.0), [3]);
    assert_eq!(across(&e, [3, 5]), [(45.0, 705.0), (45.0, 165.0)]);
    assert_eq!(set_lengths(&mut e, &[5], 20.0), [5], "shorter than it is wide");
    // One end only, which for a rail across is not the top.
    assert_eq!(fit(&mut e, &[5], &[End::Top], 0.0), [5]);
    assert!(fit(&mut e, &[5], &[End::Right], 0.0).is_empty());
    assert_eq!(across(&e, [5]), [(45.0, 750.0)]);
    // The duct on the right goes down to the rail there.
    assert!(fit(&mut e, &[2], &[End::Bottom], 0.0).is_empty());
    assert_eq!((e.item(2).unwrap().y, e.item(2).unwrap().h), (0.0, 700.0));
    // The gap leaves nothing.
    let kept = e.clone();
    assert_eq!(fit(&mut e, &[4], &End::ALL, 500.0), [4]);
    assert_eq!(e, kept);
}

#[test]
fn what_is_in_the_way_of_a_fitted_rail_or_duct() {
    let on = |id, x, rail| PanelItem { mounted_on: rail, ..item(id, ItemKind::Device, x, 190.0, 20.0, 55.0) };
    let plate = PanelItem { d: 2.0, ..item(20, ItemKind::MountingPlate, 400.0, 800.0, 300.0, 100.0) };
    let mut e = cabinet(vec![
        profile(1, ItemKind::Duct, 300.0, 0.0, 40.0, 950.0),
        rail(2, 200.0, 100.0, 250.0),
        rail(3, 100.0, 200.0, 600.0),
        on(10, 120.0, 3),
        rail(4, 100.0, 300.0, 600.0),
        rail(5, 350.0, 400.0, 100.0),
        rail(6, 500.0, 400.0, 100.0),
        profile(7, ItemKind::Duct, 400.0, 600.0, 100.0, 40.0),
        item(8, ItemKind::Device, 600.0, 610.0, 50.0, 20.0),
        plate,
        PanelItem { mounted_on: 20, z: 2.0, ..rail(21, 450.0, 820.0, 100.0) },
    ]);
    let mut other = e.clone();
    // The duct lies across the middle of 2; the device on 3 would be left beyond its new end.
    let mut refused = fit(&mut e, &[2, 3, 4, 5, 6, 7, 21], &End::ALL, 0.0);
    refused.sort_unstable();
    assert_eq!(refused, [2, 3]);
    assert_eq!(across(&e, [2, 3]), [(200.0, 450.0), (100.0, 700.0)]);
    // Rails in line do not run into each other, the duct ends before the device, the last rail at the edge of its plate.
    assert_eq!(across(&e, [4, 5, 6, 7, 21]), [(340.0, 750.0), (340.0, 500.0), (500.0, 750.0), (340.0, 600.0), (400.0, 700.0)]);
    fit(&mut other, &[21, 7, 6, 5, 4, 3, 2], &End::ALL, 0.0);
    assert_eq!(e, other);
}

#[test]
fn a_duct_on_a_double_door_keeps_to_its_leaf() {
    use openecraft_core::panel::{doors, mounting_area};
    let on_door = |it: PanelItem| PanelItem { face: Face::Door, ..it };
    let mut e = cabinet(vec![on_door(profile(1, ItemKind::Duct, 450.0, 200.0, 100.0, 40.0))]);
    doors::split(&mut e, Some(400.0));
    assert!(fit(&mut e, &[1], &End::ALL, 0.0).is_empty());
    assert_eq!(across(&e, [1]), [(400.0, mounting_area(&e, Face::Door).max.x)]);
    // Devices are packed on each leaf for itself.
    e.items = [(1, 100.0), (2, 200.0), (3, 450.0), (4, 550.0)].map(|(id, x)| on_door(item(id, ItemKind::Device, x, 300.0, 40.0, 40.0))).to_vec();
    assert!(pack(&mut e, &[1, 2, 3, 4], End::Left, 0.0));
    assert_eq!(across(&e, [1, 2, 3, 4]).map(|x| x.0), [100.0, 140.0, 450.0, 490.0]);
}

#[test]
fn a_device_held_at_the_end_of_a_rail_stays_when_the_end_moves() {
    use openecraft_core::model::panel::MountPair;
    let mut device = item(2, ItemKind::Device, 210.0, 0.0, 40.0, 50.0);
    device.seat_on(&rail(1, 50.0, 100.0, 200.0));
    device.pair = MountPair { handle: "end".into(), receiver: "end".into() };
    let mut e = cabinet(vec![rail(1, 50.0, 100.0, 200.0), device.clone()]);
    assert!(fit(&mut e, &[1], &[End::Left], 0.0).is_empty());
    assert_eq!(e.item(2), Some(&device), "the other end");
    assert!(fit(&mut e, &[1], &[End::Right], 0.0).is_empty());
    assert_eq!(e.item(2), Some(&PanelItem { pair: MountPair::default(), ..device }));
}

#[test]
fn items_are_packed_row_by_row() {
    let device = |id, x, y, w| item(id, ItemKind::Accessory, x, y, w, 50.0);
    let all = [1, 2, 3, 4, 5];
    let placed = || cabinet(vec![device(1, 300.0, 100.0, 40.0), device(2, 100.0, 110.0, 20.0), device(3, 500.0, 90.0, 30.0), device(4, 200.0, 400.0, 10.0), device(5, 90.0, 400.0, 15.0)]);
    let xs = |e: &Enclosure| across(e, all).map(|x| x.0);
    let ys = |e: &Enclosure| all.map(|id| e.item(id).unwrap().y);
    let mut e = placed();
    assert!(pack(&mut e, &all, End::Left, 2.0));
    assert_eq!(xs(&e), [122.0, 100.0, 164.0, 107.0, 90.0]);
    assert_eq!(ys(&e), ys(&placed()), "their height stays");
    let mut other = placed();
    assert!(pack(&mut other, &[5, 3, 1, 4, 2], End::Left, 2.0));
    assert_eq!(e, other, "the order of the ids does not matter");
    let mut e = placed();
    assert!(pack(&mut e, &all, End::Right, 0.0));
    assert_eq!(xs(&e), [460.0, 440.0, 500.0, 200.0, 185.0]);
    let mut e = placed();
    assert!(pack(&mut e, &[2, 5], End::Bottom, 10.0));
    assert_eq!((e.item(5).unwrap().y, e.item(2).unwrap().y), (400.0, 340.0));
    assert_eq!(xs(&e), xs(&placed()));
    // A tall item beside two rows does not make them one.
    let mut e = cabinet(vec![device(1, 100.0, 100.0, 40.0), device(2, 200.0, 300.0, 40.0), item(3, ItemKind::Accessory, 300.0, 100.0, 20.0, 250.0)]);
    assert!(pack(&mut e, &[1, 2, 3], End::Left, 0.0));
    assert_eq!(across(&e, [1, 2, 3]).map(|x| x.0), [100.0, 200.0, 240.0]);
}

#[test]
fn a_rail_packed_with_its_devices_keeps_them() {
    let on = |id, x, rail| PanelItem { mounted_on: rail, ..item(id, ItemKind::Device, x, 90.0, 20.0, 60.0) };
    let mut e = cabinet(vec![rail(1, 50.0, 100.0, 200.0), on(2, 80.0, 1), on(3, 150.0, 1), rail(4, 300.0, 100.0, 200.0), on(5, 340.0, 4), on(6, 400.0, 4)]);
    assert!(pack(&mut e, &[6, 2, 3, 4, 5, 1], End::Left, 10.0));
    // The second rail takes its devices along to the first, and those of each are packed on it.
    assert_eq!(across(&e, [1, 2, 3, 4, 5, 6]).map(|x| x.0), [50.0, 80.0, 110.0, 260.0, 300.0, 330.0]);
}

#[test]
fn packed_items_stop_at_what_is_between_them_and_keep_their_place() {
    let device = |id, x| item(id, ItemKind::Device, x, 100.0, 40.0, 50.0);
    let mut e = cabinet(vec![profile(9, ItemKind::Duct, 200.0, 0.0, 40.0, 950.0), device(1, 100.0), device(2, 300.0), device(3, 400.0), device(4, 500.0), device(5, 600.0)]);
    // The duct and the device that is not packed stay and are not run over.
    assert!(pack(&mut e, &[1, 2, 3, 5], End::Left, 5.0));
    assert_eq!(across(&e, [1, 2, 3, 4, 5]).map(|x| x.0), [100.0, 245.0, 290.0, 500.0, 545.0]);
    // Two that overlap are put beside each other, but not off their rail nor off the plate.
    let on_rail = |id, x| {
        let mut it = device(id, x);
        it.seat_on(&rail(9, 50.0, 100.0, 200.0));
        it
    };
    let placed = cabinet(vec![rail(9, 50.0, 100.0, 200.0), on_rail(1, 180.0), on_rail(2, 200.0), item(3, ItemKind::Device, 700.0, 500.0, 40.0, 50.0), item(4, ItemKind::Device, 705.0, 500.0, 40.0, 50.0)]);
    let mut e = placed.clone();
    assert!(pack(&mut e, &[1, 2], End::Left, 0.0));
    assert_eq!(across(&e, [1, 2]), [(180.0, 220.0), (220.0, 260.0)]);
    for (ids, to, gap) in [([1, 2], End::Left, 40.0), ([1, 2], End::Top, 0.0), ([3, 4], End::Left, 0.0)] {
        let mut e = placed.clone();
        assert!(!pack(&mut e, &ids, to, gap), "{ids:?} {to:?}");
        assert_eq!(e, placed);
    }
}
