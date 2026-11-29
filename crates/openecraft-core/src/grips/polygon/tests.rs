use super::*;

fn square() -> Vec<P> {
    vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)]
}

#[test]
fn a_closed_outline_is_picked_inside_an_open_path_on_its_edges() {
    let s = square();
    assert_eq!(distance(&s, true, p(5.0, 5.0)), 0.0);
    assert_eq!(distance(&s, false, p(5.0, 5.0)), 5.0);
    // The open path has no edge back to its start.
    assert_eq!(distance(&s, true, p(-1.0, 5.0)), 1.0);
    assert!((distance(&s, false, p(-1.0, 5.0)) - 26.0f32.sqrt()).abs() < 1e-4);
    assert_eq!(grips(&s)[2], (Grip::Point(2), p(10.0, 10.0)));
}

#[test]
fn points_turn_about_the_middle_of_their_extent() {
    let s = square();
    let (pivot, base) = turn_handle(&s).unwrap();
    assert_eq!((pivot, base), (p(5.0, 5.0), p(5.0, 0.0)));
    let t = turned(&s, pivot, 90.0);
    assert!(t[0].dist(p(0.0, 10.0)) < 1e-4 && t[1].dist(p(0.0, 0.0)) < 1e-4, "{t:?}");
    assert_eq!(turn_handle(&s[..1]), None);
}
