use super::*;

fn point(x: f32, slant: bool) -> ControlPoint {
    ControlPoint { enclosure: 1, at: [x, 0.0, 0.0], slant, ..Default::default() }
}

#[test]
fn a_turned_route_keeps_the_slant_of_each_stretch() {
    let mut c = RouteControl { points: vec![point(1.0, true), point(2.0, false)], slant_end: false, ..Default::default() };
    c.turn();
    assert_eq!(c.points.iter().map(|p| (p.at[0], p.slant)).collect::<Vec<_>>(), vec![(2.0, false), (1.0, false)]);
    assert!(c.slant_end, "the first stretch is the last one now");
    c.turn();
    assert_eq!((c.points[0].slant, c.points[1].slant, c.slant_end), (true, false, false));
}
