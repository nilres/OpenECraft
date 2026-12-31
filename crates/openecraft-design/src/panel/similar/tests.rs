use super::*;
use crate::parts::Part;
use crate::model::panel::{MountingPlane, Side};

fn item(id: u64, part: &str, x: f32, y: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Accessory, part: part.into(), x, y, w: 60.0, h: 80.0, d: 70.0, ..Default::default() }
}

fn cabinet(id: u64, width: f32, items: Vec<PanelItem>) -> Enclosure {
    Enclosure { id, name: format!("+C{id}"), width, height: 800.0, depth: 300.0, items, ..Default::default() }
}

fn project(enclosures: Vec<Enclosure>) -> Project {
    let mut prj = Project { next_id: 1000, ..Default::default() };
    prj.layout.enclosures = enclosures.into();
    let part = |number: &str, description: &str| Part { number: number.into(), description: description.into(), ..Default::default() };
    prj.parts = vec![part("T-1", "Transformer 230 V, 100 VA"), part("T-2", "Transformer 230 V, 160 VA"), part("X-9", "Socket")];
    prj
}

#[test]
fn the_cabinet_with_the_same_items_comes_first() {
    let items = |k: u64| vec![item(k + 1, "T-1", 100.0, 100.0), item(k + 2, "X-9", 300.0, 400.0)];
    let mut far = items(50);
    far[1].x = 20.0;
    let room = Enclosure { kind: crate::panel::EnclosureKind::Room, ..cabinet(6, 600.0, items(60)) };
    let prj = project(vec![cabinet(1, 600.0, items(10)), cabinet(2, 600.0, Vec::new()), cabinet(3, 600.0, items(30)), cabinet(4, 600.0, items(40)[..1].to_vec()), cabinet(5, 600.0, far), room]);
    let list = rank(&prj, 0);
    assert_eq!(list.iter().map(|s| s.enclosure).collect::<Vec<_>>(), [2, 4, 3, 1], "neither itself nor a room");
    assert_eq!((list[0].percent, list[0].pairs, list[0].items), (100, 2, 2));
    // Only the size of the cabinet is the same.
    assert_eq!((list[3].percent, list[3].pairs), (25, 0));
    assert!(list[1].percent < 100);
    assert!(rank(&prj, 5).is_empty() && rank(&prj, 9).is_empty());
}

#[test]
fn empty_cabinets_are_compared_by_their_size_and_ten_are_listed() {
    let prj = project((0..14).map(|k| cabinet(k + 1, 600.0 + 100.0 * k as f32, Vec::new())).collect());
    let list = rank(&prj, 0);
    assert_eq!(list.len(), LISTED);
    assert!(list.windows(2).all(|w| w[0].percent >= w[1].percent) && list[0].enclosure == 1 && list[0].percent < 100);
}

#[test]
fn a_part_with_a_similar_description_is_more_alike_than_another_one() {
    let with = |k: u64, part: &str| cabinet(k, 600.0, vec![item(10 * k, part, 100.0, 100.0)]);
    let prj = project(vec![with(1, "T-1"), with(2, "X-9"), with(3, "T-2")]);
    let list = rank(&prj, 0);
    assert_eq!(list.iter().map(|s| s.enclosure).collect::<Vec<_>>(), [2, 1]);
    assert!(list[0].percent > list[1].percent && list[0].percent < 100);
}

#[test]
fn what_the_template_has_is_added_and_what_the_cabinet_states_stays() {
    let mut mine = cabinet(1, 800.0, vec![item(11, "T-1", 150.0, 100.0), item(12, "T-1", 150.0, 500.0), item(13, "X-9", 600.0, 700.0)]);
    mine.items[1].fastening = Fastening::Through;
    mine.planes.push(MountingPlane { id: 19, name: "Kept".into(), w: 50.0, h: 50.0, ..Default::default() });
    let mut template = cabinet(2, 600.0, vec![item(21, "T-1", 100.0, 100.0), item(22, "T-1", 100.0, 500.0)]);
    for it in &mut template.items {
        it.fastening = Fastening::Tapped;
    }
    template.mounting_size = Some([500.0, 700.0]);
    let sheet = |id, name: &str| MountingPlane { id, name: name.into(), x: 20.0, y: 30.0, w: 300.0, h: 200.0, distance: 60.0, thickness: 2.0, part: "SHEET".into(), ..Default::default() };
    template.planes = vec![sheet(28, "Kept"), sheet(29, "Upper")];
    let mut prj = project(vec![mine, template]);
    item_surfaces::add_surface(&mut prj, 1, 21, Side::Right).unwrap();
    let (before, model) = (prj.clone(), prj.layout.enclosures[1].clone());
    let done = take_over(&mut prj, 0, 1).unwrap();
    let e = &prj.layout.enclosures[0];
    assert_eq!((done.planes.as_slice(), done.plate, done.items.as_slice()), (&["Upper".to_string()][..], true, &[11][..]));
    // 200 wider, as the cabinet is; not the sheet of that part any more.
    assert_eq!(e.mounting_size, Some([700.0, 700.0]));
    let upper = &e.planes[1];
    assert!((upper.w - 500.0).abs() < 0.1 && (upper.h - 200.0).abs() < 0.1 && upper.part.is_empty() && upper.id >= 1000, "{upper:?}");
    assert_eq!(e.planes[0], before.layout.enclosures[0].planes[0]);
    assert_eq!((e.items[0].fastening, e.items[1].fastening), (Fastening::Tapped, Fastening::Through));
    assert_eq!(done.surfaces, [item_surfaces::of(e, 11, Side::Right).unwrap()]);
    assert_eq!(done.open.iter().map(|m| m.items.clone()).collect::<Vec<_>>(), [vec![13]]);
    let places = |e: &Enclosure| e.items.iter().map(|i| (i.id, i.x, i.y)).collect::<Vec<_>>();
    assert_eq!(places(e), places(&before.layout.enclosures[0]), "no item is added or moved");
    assert_eq!(prj.layout.enclosures[1], model);
    // Once more there is nothing left to take over.
    let once = prj.clone();
    assert!(take_over(&mut prj, 0, 1).unwrap().is_empty());
    assert_eq!(prj, once);
}

#[test]
fn only_another_cabinet_is_a_template() {
    let mut prj = project(vec![cabinet(1, 600.0, Vec::new()), Enclosure { kind: crate::panel::EnclosureKind::Room, ..cabinet(2, 600.0, Vec::new()) }]);
    let before = prj.clone();
    for (to, from) in [(0, 0), (0, 1), (1, 0), (0, 7)] {
        assert!(take_over(&mut prj, to, from).is_err(), "{to} {from}");
    }
    assert_eq!(prj, before);
}
