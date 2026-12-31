use super::*;
use crate::page::Stroke;

fn line(z: usize, a: Point, b: Point) -> Path {
    Path { segments: vec![Segment::Line(a, b)], stroke: Some(Stroke { color: Default::default(), width: 0.25, dash: Vec::new() }), z, ..Path::default() }
}

fn ring(apart: usize) -> Page {
    let c = [[10.0, 10.0], [40.0, 10.0], [40.0, 30.0], [10.0, 30.0]];
    Page { paths: (0..4).map(|k| line(k * apart, c[k], c[(k + 1) % 4])).collect(), ..Page::default() }
}

#[test]
fn four_lines_around_make_a_box() {
    for apart in [1, 50] {
        let mut page = ring(apart);
        join_boxes(&mut page);
        assert_eq!((page.paths.len(), page.paths[0].segments.len()), (1, 4));
    }
}

#[test]
fn a_ring_of_conductors_is_no_box() {
    let mut page = ring(50);
    page.paths.push(Path { segments: vec![Segment::Circle { c: [20.0, 10.0], r: 0.5 }], fill: Some(Default::default()), z: 300, ..Path::default() });
    join_boxes(&mut page);
    assert_eq!(page.paths.len(), 5);
}

#[test]
fn a_slant_at_a_joint_becomes_its_corner() {
    // A conductor down from a rail, its first piece drawn a second time beside the slant.
    let mut page = Page { paths: vec![line(0, [10.0, 10.0], [60.0, 10.0]), line(1, [30.0, 11.4], [30.0, 40.0]), line(2, [30.0, 11.4], [31.4, 10.0])], ..Page::default() };
    join_nodes(&mut page);
    let lines: Vec<Stretch> = page.paths.iter().flat_map(all_stretches).collect();
    assert!(lines.iter().all(|(a, b)| (a[0] - b[0]).abs() < 0.01 || (a[1] - b[1]).abs() < 0.01), "{lines:?}");
    assert!(lines.iter().any(|(a, b)| dist(*a, [30.0, 10.0]).min(dist(*b, [30.0, 10.0])) < 0.01), "{lines:?}");
}

#[test]
fn a_conductor_that_goes_on_from_the_leg_of_a_contact_is_no_part_of_it() {
    let contact = Path { segments: vec![Segment::Line([50.0, 55.0], [47.5, 50.0]), Segment::Line([50.0, 55.0], [50.0, 58.0]), Segment::Line([50.0, 50.5], [50.0, 48.0])], ..line(0, [0.0; 2], [0.0; 2]) };
    assert!(goes_on(&contact, &line(1, [50.0, 48.0], [50.0, 44.0])));
    assert!(!goes_on(&contact, &line(1, [50.0, 48.0], [56.0, 48.0])));
    assert!(!goes_on(&contact, &line(1, [47.5, 50.0], [47.5, 44.0])));
}

#[test]
fn a_conductor_ends_at_the_slanted_line_of_a_motor() {
    let motor = Path { segments: vec![Segment::Circle { c: [50.0, 50.0], r: 5.0 }, Segment::Line([46.5, 46.5], [44.0, 44.0])], ..line(0, [0.0; 2], [0.0; 2]) };
    assert!(meets_slant([44.0, 44.0], Dir::Up, &motor));
    assert!(!meets_slant([44.0, 44.0], Dir::Down, &motor));
    assert!(!meets_slant([46.5, 46.5], Dir::Up, &motor));
}

#[test]
fn a_slanted_line_is_looked_up_along_itself_alone() {
    let (a, b) = ([0.0, 0.0], [400.0, 300.0]);
    let cells = Cells::new([(a, b)].into_iter());
    // Not the 30 000 squares of its extent.
    assert!((200..2000).contains(&cells.by.len()), "{}", cells.by.len());
    for k in 0..=1000 {
        let t = f64::from(k) / 1000.0;
        assert_eq!(cells.at([a[0] + t * b[0], a[1] + t * b[1]]).collect::<Vec<_>>(), [0]);
    }
    assert_eq!(cells.at([300.0, 50.0]).count(), 0);
}

#[test]
fn a_line_of_any_length_takes_no_room() {
    let cells = Cells::new([([0.0, 0.0], [4e7, 3e7]), ([0.0, 0.0], [1e300, 1e299]), ([5.0, 5.0], [9.0, 8.0])].into_iter());
    assert!(cells.by.len() < 100);
    // It is still found, at both ends and everywhere between.
    assert_eq!(cells.at([4e7, 3e7]).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(cells.at([7.0, 6.5]).collect::<Vec<_>>(), [2, 0, 1]);
}
