use super::*;
use crate::page::{Point, Stroke};

fn line(a: Point, b: Point) -> Path {
    Path { segments: vec![Segment::Line(a, b)], stroke: Some(Stroke { color: Default::default(), width: 0.25, dash: Vec::new() }), ..Path::default() }
}

fn read(paths: Vec<Path>, text: &str, bounds: Rect) -> Page {
    let mut page = Page { paths, ..Page::default() };
    letters(&mut page, &[Drawn { text: text.to_string(), bounds }]);
    page
}

#[test]
fn a_note_makes_a_text_of_its_letters_and_leaves_what_is_around() {
    let wire = line([0.0, 20.0], [50.0, 20.0]);
    let page = read(vec![wire.clone(), line([10.0, 10.0], [10.0, 13.0]), line([12.0, 10.0], [12.0, 13.0]), line([14.0, 10.0], [16.0, 13.0])], "K12", [9.5, 9.5, 16.5, 13.5]);
    assert_eq!(page.paths.len(), 1);
    assert_eq!(page.paths[0].segments, wire.segments);
    let t = &page.texts[0];
    assert_eq!((t.text.as_str(), t.at, t.angle), ("K12", [10.0, 13.0], 0.0));
}

#[test]
fn two_letters_are_level_or_upright_by_where_the_second_stands() {
    let level = read(vec![line([10.0, 10.0], [10.0, 13.0]), line([12.0, 10.0], [12.0, 13.0])], "L1", [9.5, 9.0, 12.5, 14.0]);
    assert_eq!(level.texts[0].angle, 0.0);
    let upright = read(vec![line([10.0, 13.0], [13.0, 13.0]), line([10.0, 11.0], [13.0, 11.0])], "L1", [9.0, 10.5, 14.0, 13.5]);
    assert_eq!(upright.texts[0].angle, 270.0);
}

#[test]
fn a_note_over_a_long_line_does_nothing() {
    let page = read(vec![line([10.0, 10.0], [10.0, 13.0]), line([10.0, 13.0], [40.0, 13.0])], "K1", [9.0, 9.0, 41.0, 14.0]);
    assert_eq!((page.paths.len(), page.texts.len()), (2, 0));
}
