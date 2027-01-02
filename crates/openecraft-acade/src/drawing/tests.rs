use super::*;

#[test]
fn an_arc_of_any_angle_goes_once_around_at_most() {
    let points = |from: f64, to: f64| circle((10.0, 20.0), 5.0, from, to);
    for (from, to) in [(0.0, 1e12), (-1e12, 1e12), (1e12, 0.0), (0.0, f64::MAX), (0.0, f64::INFINITY), (0.0, f64::NAN)] {
        assert!(points(from, to).len() <= 34, "{from} to {to}");
    }
    // Once around ends where it starts.
    let all = points(0.0, 1e12);
    assert!(distance(all[0], all[all.len() - 1]) < 1e-9);
    // An arc over the zero angle is the short one.
    let quarter = points(1.5 * PI, 0.0);
    assert!(distance(quarter[0], (10.0, 15.0)) < 1e-9 && distance(quarter[quarter.len() - 1], (15.0, 20.0)) < 1e-9);
    assert_eq!(quarter.len(), 9);
}
