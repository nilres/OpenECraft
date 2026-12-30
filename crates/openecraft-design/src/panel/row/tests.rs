use super::*;
use crate::model::DeviceData;
use crate::parts::{Part, PartRef};

/// A cabinet with a rail of 300 mm from x = 50 and devices of 40 x 80 x 60 mm to place.
fn project(devices: usize) -> (Project, Vec<String>) {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(Part { number: "WIDE".into(), width: 40.0, height: 80.0, depth: 60.0, ..Default::default() });
    let tags: Vec<String> = (1..=devices).map(|n| format!("-K{n}")).collect();
    for tag in &tags {
        prj.devices.insert(tag.clone(), DeviceData { parts: vec![PartRef { number: "WIDE".into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 300.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![rail], ..Default::default() });
    (prj, tags)
}

fn xs(prj: &Project, ids: &[u64]) -> Vec<f32> {
    ids.iter().map(|id| prj.layout.enclosures[0].item(*id).unwrap().x).collect()
}

#[test]
fn a_row_on_a_rail_stands_side_by_side_and_ends_with_the_rail() {
    let (mut prj, tags) = project(8);
    // Put down over the start of the rail: it begins at the rail.
    let (ids, left) = place_row(&mut prj, 0, &tags, p(35.0, 80.0), Face::Plate, RowOptions { distance: 2.5, ..Default::default() });
    assert_eq!(xs(&prj, &ids), [50.0, 92.5, 135.0, 177.5, 220.0, 262.5, 305.0]);
    assert_eq!(left, ["-K8"]);
    let e = &prj.layout.enclosures[0];
    assert!(ids.iter().all(|id| e.item(*id).unwrap().seated_on(e.item(1).unwrap())));
    assert!(super::super::collisions(e, &prj.parts).is_empty());
    assert_eq!(super::super::devices_to_place(&prj).iter().map(|d| d.tag.as_str()).collect::<Vec<_>>(), ["-K8"]);
}

#[test]
fn a_row_passes_over_devices_in_its_way() {
    // One stands from 140 to 180 already.
    let with_one = || {
        let (mut prj, tags) = project(4);
        let there = place_row(&mut prj, 0, &tags[3..], p(140.0, 80.0), Face::Plate, RowOptions::default()).0;
        assert_eq!(xs(&prj, &there), [140.0]);
        (prj, tags)
    };
    let (mut prj, tags) = with_one();
    let (ids, left) = place_row(&mut prj, 0, &tags[..3], p(55.0, 80.0), Face::Plate, RowOptions { distance: 10.0, ..Default::default() });
    // 55 + 40 + 10 = 105 reaches into it: the next one stands 10 mm behind it.
    assert_eq!((xs(&prj, &ids), left.len()), (vec![55.0, 190.0, 240.0], 0));
    let (mut prj, tags) = with_one();
    let (ids, left) = place_row(&mut prj, 0, &tags[..3], p(220.0, 80.0), Face::Plate, RowOptions { direction: RowDirection::Left, distance: 0.0 });
    assert_eq!((xs(&prj, &ids), left.len()), (vec![220.0, 180.0, 100.0], 0));
}

#[test]
fn a_column_beside_the_rail_keeps_its_line_and_ends_with_the_plate() {
    let (mut prj, tags) = project(9);
    let (ids, left) = place_row(&mut prj, 0, &tags, p(400.0, 200.0), Face::Plate, RowOptions { direction: RowDirection::Down, distance: 0.0 });
    let e = &prj.layout.enclosures[0];
    let at: Vec<_> = ids.iter().map(|id| e.item(*id).unwrap()).map(|i| (i.x, i.y, i.z)).collect();
    assert!(at.iter().enumerate().all(|(n, q)| *q == (400.0, 200.0 + 80.0 * n as f32, 0.0)), "{at:?}");
    assert_eq!(ids.len() + left.len(), 9);
    assert!(super::super::outside(e).is_empty() && !left.is_empty());
}

#[test]
fn a_device_placed_before_moves_into_the_row() {
    let (mut prj, tags) = project(2);
    let first = place_row(&mut prj, 0, &tags[1..], p(300.0, 400.0), Face::Plate, RowOptions::default()).0;
    let (ids, _) = place_row(&mut prj, 0, &tags, p(60.0, 80.0), Face::Plate, RowOptions::default());
    assert_eq!(xs(&prj, &ids), [60.0, 100.0]);
    let e = &prj.layout.enclosures[0];
    assert!(e.item(first[0]).is_none());
    assert_eq!(e.items.iter().filter(|i| i.tag == "-K2").count(), 1);
}

#[test]
fn a_row_across_its_rail_has_room_for_one_device() {
    for direction in [RowDirection::Down, RowDirection::Up] {
        let across = |distance| RowOptions { direction, distance };
        let (mut prj, tags) = project(3);
        let (ids, left) = place_row(&mut prj, 0, &tags, p(200.0, 80.0), Face::Plate, across(10.0));
        assert_eq!((xs(&prj, &ids), left), (vec![200.0], tags[1..].to_vec()), "{direction:?}");
        let e = &prj.layout.enclosures[0];
        assert!(e.item(ids[0]).unwrap().seated_on(e.item(1).unwrap()));
        // Where a device stands on the rail already there is no way past it.
        let (ids, left) = place_row(&mut prj, 0, &tags[1..], p(210.0, 80.0), Face::Plate, across(0.0));
        assert_eq!((ids, left), (vec![], tags[1..].to_vec()), "{direction:?}");
    }
}
