use super::*;
use crate::page::Stroke;

fn path(segments: Vec<Segment>) -> Path {
    Path { segments, stroke: Some(Stroke { color: Default::default(), width: 0.25, dash: Vec::new() }), ..Path::default() }
}

fn line(a: Point, b: Point) -> Path {
    path(vec![Segment::Line(a, b)])
}

fn joined(paths: Vec<Path>) -> Page {
    let mut page = Page { paths, width: 420.0, height: 297.0, ..Page::default() };
    join(&mut page);
    page
}

/// Conductor, leg, blade, bar, leg and conductor from the bottom up.
fn closed_contact() -> Vec<Path> {
    vec![line([50.0, 75.0], [50.0, 60.0]), line([50.0, 60.0], [50.0, 55.0]), line([50.0, 55.0], [52.5, 49.4]), line([50.0, 50.0], [52.9, 50.0]), line([50.0, 45.0], [50.0, 50.0]), line([50.0, 45.0], [50.0, 35.0])]
}

#[test]
fn a_contact_takes_its_legs_and_the_bar_and_leaves_the_conductors() {
    let page = joined(closed_contact());
    assert_eq!(page.paths.iter().map(|p| p.segments.len()).collect::<Vec<_>>(), [1, 4, 1]);
}

#[test]
fn what_actuates_a_contact_is_a_part_of_it() {
    let mut all = closed_contact();
    all.extend([line([47.5, 52.5], [50.0, 52.5]), line([45.0, 52.5], [46.5, 52.5])]);
    all.push(path(vec![Segment::Line([42.0, 50.5], [45.0, 52.5]), Segment::Line([45.0, 52.5], [42.0, 54.5]), Segment::Line([42.0, 54.5], [42.0, 50.5])]));
    let page = joined(all);
    assert_eq!(page.paths.iter().map(|p| p.segments.len()).collect::<Vec<_>>(), [1, 9, 1]);
}

#[test]
fn a_line_that_couples_two_contacts_belongs_to_none() {
    let mut all = closed_contact();
    all.extend([line([47.5, 52.5], [49.0, 52.5]), line([49.8, 52.5], [51.4, 52.5]), line([52.4, 52.5], [54.0, 52.5])]);
    let page = joined(all);
    assert_eq!(page.paths.len(), 6);
}

#[test]
fn a_leg_at_a_joint_may_be_a_conductor() {
    let mut all = closed_contact();
    all.push(line([50.0, 60.0], [70.0, 60.0]));
    all.push(line([50.0, 45.0], [70.0, 45.0]));
    let before = all.len();
    assert_eq!(joined(all).paths.len(), before);
}

#[test]
fn a_line_through_the_gap_shows_there_is_none() {
    let mut all = closed_contact();
    all.push(line([50.0, 50.0], [50.0, 55.0]));
    let before = all.len();
    assert_eq!(joined(all).paths.len(), before);
}

#[test]
fn slanted_ends_of_conductors_belong_to_the_motor() {
    let circle = path(vec![Segment::Circle { c: [100.0, 100.0], r: 5.0 }]);
    let edge = 5.0 * std::f64::consts::FRAC_1_SQRT_2;
    let slant = line([100.0 - edge, 100.0 - edge], [94.0, 94.0]);
    let conductor = || line([94.0, 94.0], [94.0, 60.0]);
    let page = joined(vec![circle.clone(), slant.clone(), conductor()]);
    assert_eq!(page.paths.iter().map(|p| p.segments.len()).collect::<Vec<_>>(), [2, 1]);
    // Without a conductor it is a drawing.
    assert_eq!(joined(vec![circle, slant]).paths.len(), 2);
}
