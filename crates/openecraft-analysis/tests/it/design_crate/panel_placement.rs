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

/// A plate of 800 x 1000 mm with a duct down its left side, one on the right that ends half way, and what `items` adds.
fn between_ducts(items: Vec<PanelItem>) -> Enclosure {
    let duct = |id, x, h| PanelItem { id, kind: ItemKind::Duct, x, w: 40.0, h, ..Default::default() };
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    let (w, h) = e.face_size(Face::Plate);
    e.items = [duct(1, 0.0, h), duct(2, w - 40.0, h / 2.0)].into_iter().chain(items).collect();
    e
}

fn rail(id: u64, x: f32, y: f32, w: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Rail, x, y, w, h: 35.0, ..Default::default() }
}

#[test]
fn rails_fit_between_the_ducts_or_to_the_edge() {
    use openecraft_core::panel::placement::{fit, set_lengths, End};
    let device = PanelItem { id: 9, kind: ItemKind::Device, tag: "-K1".into(), x: 200.0, y: 90.0, w: 45.0, h: 80.0, mounted_on: 3, ..Default::default() };
    let mut e = between_ducts(vec![rail(3, 150.0, 100.0, 300.0), rail(4, 20.0, 200.0, 700.0), rail(5, 300.0, 700.0, 100.0), device.clone()]);
    let (w, h) = e.face_size(Face::Plate);
    let at = |e: &Enclosure, id: u64| e.item(id).map(|i| (i.x, i.x + i.w)).unwrap();
    // Longer, shorter where it ran into the duct, and to the edge below the end of the right one.
    assert_eq!(fit(&mut e, &[3, 4, 5, 9], &End::ALL, 5.0), [3, 4, 5]);
    assert_eq!([at(&e, 3), at(&e, 4), at(&e, 5)], [(45.0, w - 45.0), (45.0, w - 45.0), (45.0, w - 5.0)]);
    assert_eq!(e.item(9).unwrap(), &device, "a device stays where it is on its rail");
    assert!(fit(&mut e, &[3, 4, 5], &End::ALL, 5.0).is_empty());
    // One end only, which for a rail across is not the top.
    set_lengths(&mut e, &[3, 5, 9], 120.0);
    assert_eq!([at(&e, 3), at(&e, 5)], [(45.0, 165.0); 2]);
    assert!(fit(&mut e, &[3], &[End::Top], 0.0).is_empty());
    assert_eq!(fit(&mut e, &[3], &[End::Right], 0.0), [3]);
    assert_eq!(at(&e, 3), (45.0, w - 40.0));
    // The duct on the right goes down to the edge.
    fit(&mut e, &[2], &[End::Bottom], 0.0);
    assert_eq!((e.item(2).unwrap().y, e.item(2).unwrap().h), (0.0, h));
    // No room: nothing changes.
    let kept = e.clone();
    assert!(fit(&mut e, &[3], &End::ALL, 500.0).is_empty());
    assert_eq!(e, kept);
}

#[test]
fn items_are_packed_row_by_row() {
    use openecraft_core::panel::placement::{pack, End};
    let device = |id: u64, x: f32, y: f32, w: f32| PanelItem { id, kind: ItemKind::Accessory, x, y, w, h: 50.0, ..Default::default() };
    let all = [1, 2, 3, 4, 5];
    let placed = || Enclosure { width: 800.0, height: 1000.0, items: vec![device(1, 300.0, 100.0, 40.0), device(2, 100.0, 110.0, 20.0), device(3, 500.0, 90.0, 30.0), device(4, 200.0, 400.0, 10.0), device(5, 90.0, 400.0, 15.0)], ..Default::default() };
    let xs = |e: &Enclosure| all.map(|id| e.item(id).unwrap().x);
    let ys = |e: &Enclosure| all.map(|id| e.item(id).unwrap().y);
    let mut e = placed();
    pack(&mut e, &all, End::Left, 2.0);
    assert_eq!(xs(&e), [122.0, 100.0, 164.0, 107.0, 90.0]);
    assert_eq!(ys(&e), ys(&placed()), "their height stays");
    let mut e = placed();
    pack(&mut e, &all, End::Right, 0.0);
    assert_eq!(xs(&e), [460.0, 440.0, 500.0, 200.0, 185.0]);
    let mut e = placed();
    pack(&mut e, &[2, 5], End::Bottom, 10.0);
    assert_eq!((e.item(5).unwrap().y, e.item(2).unwrap().y), (400.0, 340.0));
    assert_eq!(xs(&e), xs(&placed()));
}

#[test]
fn a_rail_packed_with_its_devices_keeps_them() {
    use openecraft_core::panel::placement::{pack, End};
    let on = |id, x, rail| PanelItem { mounted_on: rail, ..item(id, ItemKind::Device, x, 90.0, 20.0, 60.0) };
    let mut e = Enclosure { items: vec![rail(1, 50.0, 100.0, 200.0), on(2, 80.0, 1), on(3, 150.0, 1), rail(4, 300.0, 100.0, 200.0), on(5, 340.0, 4), on(6, 400.0, 4)], ..Default::default() };
    pack(&mut e, &[1, 2, 3, 4, 5, 6], End::Left, 10.0);
    let at = |e: &Enclosure| e.items.iter().map(|i| (i.id, i.x)).collect::<Vec<_>>();
    // The second rail takes its devices along to the first, and those of each are packed on it.
    assert_eq!(at(&e), [(1, 50.0), (2, 80.0), (3, 110.0), (4, 260.0), (5, 300.0), (6, 330.0)]);
}
