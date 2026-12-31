use super::*;
use crate::page::Stroke;

fn path(points: &[Point]) -> Path {
    Path { segments: points.windows(2).map(|w| Segment::Line(w[0], w[1])).collect(), stroke: Some(Stroke { color: Default::default(), width: 0.25, dash: Vec::new() }), ..Path::default() }
}

fn line(z: usize, a: Point, b: Point) -> Path {
    Path { z, ..path(&[a, b]) }
}

#[test]
fn only_a_long_line_a_trace_off_its_axis_is_made_square() {
    let of = |b: Point| {
        let mut page = Page { paths: vec![line(0, [10.0, 10.0], b)], ..Page::default() };
        square_up(&mut page);
        page.paths[0].segments.len()
    };
    assert_eq!([of([10.2, 40.0]), of([10.0, 40.0]), of([10.2, 14.0]), of([12.0, 40.0])], [3, 1, 1, 1]);
}

fn tidied(paths: Vec<Path>) -> Vec<Path> {
    let mut page = Page { paths, width: 420.0, height: 297.0, ..Page::default() };
    tidy(&mut page);
    page.paths
}

/// A half circle to the right from the first point down to the second.
fn hop(a: Point, b: Point) -> Path {
    let r = (b[1] - a[1]) / 2.0;
    Path { segments: vec![Segment::Arc { c: [a[0], a[1] + r], a, b, r, start: -90.0, end: 90.0 }], ..path(&[]) }
}

#[test]
fn rings_around_one_middle_are_a_dot() {
    let ring = |r: f64| Path { segments: vec![Segment::Circle { c: [10.0, 10.0], r }], ..path(&[]) };
    let dot = tidied(vec![ring(0.1), ring(0.3), ring(0.5)]);
    assert_eq!(dot.len(), 1);
    assert!(dot[0].fill.is_some());
    // The circle of a terminal is alone.
    assert!(tidied(vec![ring(0.5)])[0].fill.is_none());
}

#[test]
fn an_arc_over_another_conductor_is_straight() {
    let all = |across: bool| {
        let mut all = vec![line(0, [50.0, 20.0], [50.0, 40.0]), hop([50.0, 40.0], [50.0, 43.0]), line(0, [50.0, 43.0], [50.0, 60.0])];
        if across {
            all.push(line(0, [30.0, 41.5], [80.0, 41.5]));
        }
        tidied(all)
    };
    assert_eq!(all(true)[1].segments, [Segment::Line([50.0, 40.0], [50.0, 43.0])]);
    assert!(matches!(all(false)[1].segments[..], [Segment::Arc { .. }]));
}

#[test]
fn a_path_is_taken_apart_where_it_goes_straight_on() {
    assert_eq!(tidied(vec![path(&[[10.0, 10.0], [10.0, 20.0], [10.0, 40.0]])]).len(), 2);
    assert_eq!(tidied(vec![path(&[[10.0, 10.0], [10.0, 20.0], [30.0, 20.0]])]).len(), 1);
}

#[test]
fn the_element_of_an_overload_release_belongs_to_its_box() {
    let frame = path(&[[45.0, 50.0], [55.0, 50.0], [55.0, 58.0], [45.0, 58.0], [45.0, 50.0]]);
    let through = path(&[[50.0, 40.0], [50.0, 52.0], [52.5, 52.0], [52.5, 56.0], [50.0, 56.0], [50.0, 70.0]]);
    let all = tidied(vec![frame.clone(), through]);
    assert_eq!(all.iter().map(|p| p.segments.len()).collect::<Vec<_>>(), [9, 2]);
    // A conductor that only passes stays whole.
    assert_eq!(tidied(vec![frame, line(0, [50.0, 40.0], [50.0, 70.0])])[1].segments.len(), 1);
}
