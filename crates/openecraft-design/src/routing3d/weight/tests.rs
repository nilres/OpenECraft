use super::*;
use crate::panel::Enclosure;

#[test]
fn a_cable_across_a_line_up_is_shared_by_the_widths_it_crosses() {
    let mut layout = Layout::default();
    for id in 1..=2 {
        layout.enclosures.push(Enclosure { id, width: 600.0, bayed_to: id - 1, ..Default::default() });
    }
    let places = Places::new(&layout);
    assert_eq!(places.pos[1][0] - places.pos[0][0], 600.0);
    // 100 mm down in the first, then 400 mm of it and 200 mm of the second.
    let way: &[V3] = &[[200.0, 0.0, 0.0], [200.0, 100.0, 0.0], [800.0, 100.0, 0.0]];
    let rounded = |shares: Vec<(usize, f32)>| shares.iter().map(|s| (s.0, s.1.round())).collect::<Vec<_>>();
    assert_eq!(rounded(places.shares(&[(None, way)], Some(0))), [(0, 500.0), (1, 200.0)]);
    // A way without points, or in an enclosure that is gone, is nowhere.
    assert!(places.shares(&[(None, &[])], Some(0)).is_empty());
    assert!(places.shares(&[(Some(7), way)], None).is_empty());
}
