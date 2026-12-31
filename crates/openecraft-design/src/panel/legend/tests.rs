use super::*;

/// Two rows of devices of different heights on two rails, a duct between them.
fn enclosure() -> Enclosure {
    let device = |id: u64, tag: &str, part: &str, x: f32, y: f32, h: f32| PanelItem { id, tag: tag.into(), part: part.into(), x, y, w: 20.0, h, ..Default::default() };
    let profile = |id: u64, kind, y: f32| PanelItem { id, kind, part: format!("P{id}"), x: 0.0, y, w: 500.0, h: 35.0, ..Default::default() };
    let items = vec![
        profile(1, ItemKind::Rail, 100.0),
        profile(2, ItemKind::Rail, 300.0),
        profile(3, ItemKind::Duct, 200.0),
        device(4, "-K10", "RELAY", 40.0, 90.0, 55.0),
        device(5, "-K2", "RELAY", 10.0, 70.0, 95.0),
        device(6, "-F1", "FUSE", 10.0, 290.0, 55.0),
        PanelItem { id: 7, kind: ItemKind::Cutout, ..Default::default() },
    ];
    Enclosure { width: 600.0, height: 800.0, items, ..Default::default() }
}

fn order(e: &Enclosure) -> Vec<(u32, u64)> {
    numbered(e).into_iter().map(|(n, i)| (n, i.id)).collect()
}

#[test]
fn items_are_numbered_in_the_order_chosen() {
    let mut e = enclosure();
    // Counted: devices by their upper edge, then rails, then ducts; no cutout.
    assert_eq!(order(&e), [(1, 5), (2, 4), (3, 6), (4, 1), (5, 2), (6, 3)]);
    assert!(given(&e).is_empty());
    // The second relay is the second in its row and, 90 mm further right, the second column.
    e.items[3].x = 100.0;
    for (by, expected) in [(NumberOrder::Rows, [5, 4, 6, 1, 2, 3]), (NumberOrder::Columns, [5, 6, 4, 1, 2, 3]), (NumberOrder::Tag, [6, 5, 4, 1, 2, 3])] {
        assert_eq!(renumber(&mut e, Numbering { start: 10, step: 5, order: by, same: false }), 6);
        assert_eq!(order(&e), expected.into_iter().enumerate().map(|(i, id)| (10 + 5 * i as u32, id)).collect::<Vec<_>>(), "{by:?}");
    }
    clear(&mut e);
    assert!(given(&e).is_empty());
}

#[test]
fn items_of_one_part_share_a_number_when_asked() {
    let mut e = enclosure();
    renumber(&mut e, Numbering { same: true, ..Default::default() });
    assert_eq!(order(&e), [(1, 5), (1, 4), (2, 6), (3, 1), (4, 2), (5, 3)]);
}

#[test]
fn an_item_added_later_keeps_the_numbers_given() {
    let mut e = enclosure();
    renumber(&mut e, Numbering::default());
    let before = given(&e);
    e.items.push(PanelItem { id: 8, tag: "-K1".into(), ..Default::default() });
    // It gets the next number, though it stands before the others.
    assert_eq!(given(&e)[&8], 7);
    assert!(before.iter().all(|(id, n)| given(&e)[id] == *n));
}

#[test]
fn copies_have_no_number_of_their_own() {
    let mut e = enclosure();
    renumber(&mut e, Numbering::default());
    assert!(e.item(1).unwrap().legend_number > 0);
    assert!(super::super::copy_items(&e, &[1, 3]).items.iter().all(|i| i.legend_number == 0));
    let mut prj = crate::model::Project { next_id: 100, ..Default::default() };
    prj.layout.enclosures.push(e);
    let copies = super::super::pattern_copy(&mut prj, 0, &[3], 1, 2, 0.0, 100.0);
    assert_eq!(prj.layout.enclosures[0].item(copies[0]).unwrap().legend_number, 0);
}
