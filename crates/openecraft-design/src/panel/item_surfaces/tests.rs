use super::*;
use crate::panel::surfaces;

fn item(id: u64, kind: ItemKind, [x, y, w, h, d]: [f32; 5]) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d, ..Default::default() }
}

/// A cabinet with one box on its plate.
fn cabinet() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let host = item(11, ItemKind::Accessory, [200.0, 300.0, 120.0, 80.0, 90.0]);
    prj.layout.enclosures.push(Enclosure { id: 1, name: "+C1".into(), width: 800.0, height: 1000.0, depth: 400.0, items: vec![host], ..Default::default() });
    prj
}

fn close(a: V3, b: V3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn a_side_that_carries_items_lies_where_the_side_of_the_item_is_however_it_is_turned() {
    for face in [Face::Plate, Face::Left, Face::Right, Face::Rear, Face::Roof] {
        for rotation in [PanelRotation::Deg0, PanelRotation::Deg90, PanelRotation::Deg180, PanelRotation::Deg270] {
            let mut prj = cabinet();
            let it = &mut prj.layout.enclosures[0].items[0];
            (it.face, it.rotation) = (face, Some(rotation));
            for side in Side::ALL {
                let on = add_surface(&mut prj, 0, 11, side).unwrap();
                let e = &prj.layout.enclosures[0];
                let asked = surfaces::item_surfaces(&prj, e, &e.items[0]).into_iter().find(|s| s.key.surface == side.key()).unwrap();
                let frame = face_frame(e, on);
                assert!((0..4).all(|k| close(frame[k], asked.frame[k])), "{face:?} {rotation:?} {side:?}: {frame:?} {:?}", asked.frame);
                let (w, h) = e.face_size(on);
                assert!((w - asked.size.0).abs() < 0.01 && (h - asked.size.1).abs() < 0.01, "{face:?} {rotation:?} {side:?}");
                assert_eq!((e.face_title(on), e.face_from_key(&e.face_key(on))), (asked.title, Some(on)));
                assert_eq!(surfaces::find(&prj, &asked.key).map(|f| f.1.of), Some(surfaces::Of::Face(on)));
            }
            let e = &prj.layout.enclosures[0];
            assert_eq!(surfaces::surfaces(&prj, e).len(), 7 + 5, "each side once");
        }
    }
}

#[test]
fn what_is_on_a_side_goes_along_with_the_item() {
    let mut prj = cabinet();
    let on = add_surface(&mut prj, 0, 11, Side::Right).unwrap();
    assert_eq!(add_surface(&mut prj, 0, 11, Side::Right), Ok(on), "one surface for one side");
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { face: on, ..item(12, ItemKind::Accessory, [10.0, 20.0, 40.0, 30.0, 25.0]) });
    let middle = |e: &Enclosure, k: usize| {
        let (a, b) = crate::panel::item_box(e, &e.items[k]);
        [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0)
    };
    // Beside the right side of the box, 25 deep.
    let (lo, hi) = crate::panel::item_box(e, &e.items[1]);
    let host = crate::panel::item_box(e, &e.items[0]);
    assert!((lo[0] - host.1[0]).abs() < 0.01 && (hi[0] - lo[0] - 25.0).abs() < 0.01);
    let apart = |e: &Enclosure| [0, 1, 2].map(|i| middle(e, 1)[i] - middle(e, 0)[i]);
    let was = apart(e);
    e.items[0].x += 100.0;
    assert!(close(apart(e), was));
    // Turned by a quarter what was on the right is below.
    e.items[0].rotation = Some(PanelRotation::Deg90);
    let it = &mut e.items[0];
    std::mem::swap(&mut it.w, &mut it.h);
    let now = apart(e);
    assert!(now[1] > 0.0 && now[1].abs() > now[0].abs(), "{now:?}");
}

#[test]
fn an_item_does_not_go_on_a_side_of_itself_or_of_what_it_carries() {
    let mut prj = cabinet();
    let a = add_surface(&mut prj, 0, 11, Side::Left).unwrap();
    prj.layout.enclosures[0].items.push(PanelItem { face: a, ..item(12, ItemKind::Accessory, [10.0, 10.0, 40.0, 30.0, 25.0]) });
    let b = add_surface(&mut prj, 0, 12, Side::Front).unwrap();
    let e = &mut prj.layout.enclosures[0];
    assert!(can_go_on(e, 12, Face::Plate) && can_go_on(e, 12, a) && !can_go_on(e, 11, a) && !can_go_on(e, 11, b) && !can_go_on(e, 12, b));
    // A project in which they run in a loop is drawn, and the surface is not offered.
    e.items[0].face = b;
    assert!(!is_there(e, a) && !is_there(e, b));
    assert!(face_frame(e, a) == face_frame(e, Face::Plate) && !crate::panel::types::takes_items(e, a));
}

#[test]
fn an_exchange_leaves_an_item_off_its_own_side() {
    let mut prj = cabinet();
    let a = add_surface(&mut prj, 0, 11, Side::Left).unwrap();
    let before = prj.clone();
    assert!(surfaces::exchange(&mut prj, 0, Face::Plate, a, false).is_err());
    assert_eq!(prj, before);
}

#[test]
fn a_deleted_item_takes_its_sides_with_all_on_them() {
    let mut prj = cabinet();
    let a = add_surface(&mut prj, 0, 11, Side::Left).unwrap();
    prj.layout.enclosures[0].items.push(PanelItem { face: a, ..item(12, ItemKind::Accessory, [10.0, 10.0, 40.0, 30.0, 25.0]) });
    let b = add_surface(&mut prj, 0, 12, Side::Front).unwrap();
    prj.layout.enclosures[0].items.push(PanelItem { face: b, ..item(13, ItemKind::Accessory, [1.0, 1.0, 10.0, 10.0, 5.0]) });
    prj.layout.enclosures[0].items.push(item(14, ItemKind::Accessory, [1.0, 1.0, 10.0, 10.0, 5.0]));
    let mut other = prj.layout.enclosures[0].clone();
    crate::panel::remove_items(&mut prj.layout.enclosures[0], &[11]);
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.items.iter().map(|i| i.id).collect::<Vec<_>>(), e.item_surfaces.len()), (vec![14], 0));
    // The surface alone: the item it belongs to stays.
    assert!(remove_surface(&mut other, a));
    assert_eq!((other.items.iter().map(|i| i.id).collect::<Vec<_>>(), other.item_surfaces.len()), (vec![11, 14], 0));
}

#[test]
fn a_side_is_no_sheet_and_not_every_item_has_one() {
    let mut prj = cabinet();
    let parts = crate::panel::components(&prj.layout.enclosures[0]).len();
    let sheets = crate::production::sheets(&prj.layout.enclosures[0]).len();
    add_surface(&mut prj, 0, 11, Side::Left).unwrap();
    let e = &mut prj.layout.enclosures[0];
    assert_eq!((crate::panel::components(e).len(), crate::production::sheets(e).len()), (parts, sheets));
    e.items.push(PanelItem { face: Face::Door, ..item(12, ItemKind::Accessory, [10.0, 10.0, 40.0, 30.0, 25.0]) });
    e.items.push(item(13, ItemKind::Cutout, [10.0, 10.0, 40.0, 30.0, 1.0]));
    for id in [12, 13, 99] {
        assert!(add_surface(&mut prj, 0, id, Side::Front).is_err(), "{id}");
    }
}

#[test]
fn the_dimensions_on_a_side_go_with_it() {
    for deleted in [false, true] {
        let mut prj = cabinet();
        let on = add_surface(&mut prj, 0, 11, Side::ALL[0]).unwrap();
        let e = &mut prj.layout.enclosures[0];
        let dimension = |id, face| crate::panel::LayoutDimension { id, face, kind: crate::model::DimKind::Horizontal, a: Default::default(), b: Default::default(), offset: 10.0 };
        e.face_dimensions = vec![dimension(31, on), dimension(32, Face::Plate)];
        if deleted {
            crate::panel::remove_items(e, &[11]);
        } else {
            assert!(remove_surface(e, on));
        }
        assert_eq!(e.face_dimensions.iter().map(|d| d.id).collect::<Vec<_>>(), [32], "{deleted}");
    }
}
