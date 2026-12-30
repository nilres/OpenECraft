use super::*;
use std::collections::BTreeSet;

fn line(id: u64, a: P, b: P) -> Shape {
    Shape { id, a, b, ..Default::default() }
}

fn of(id: u64, kind: ShapeKind, a: P, b: P) -> Shape {
    Shape { id, kind, a, b, ..Default::default() }
}

fn poly(id: u64, kind: ShapeKind, pts: &[P]) -> Shape {
    Shape { id, kind, pts: pts.to_vec(), ..Default::default() }
}

fn near(a: P, b: P) -> bool {
    a.dist(b) < 0.02
}

#[track_caller]
fn same(a: &[P], b: &[P]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b)), "{a:?} is not {b:?}");
}

fn cut_of(s: &Shape, others: &[Shape], at: P) -> Cut {
    cut(s, others.iter(), at).unwrap()
}

/// A project whose first page has the shapes, and new ids above theirs.
fn project(shapes: Vec<Shape>) -> Project {
    let mut prj = Project::default();
    if prj.pages.is_empty() {
        prj.pages.push(Page::default());
    }
    while prj.new_id() < 1000 {}
    *prj.pages[0].graphics_mut().shapes_mut() = shapes;
    prj
}

fn shapes(prj: &Project) -> &[Shape] {
    prj.pages[0].graphics().shapes()
}

#[test]
fn a_line_loses_the_section_between_two_crossings() {
    let l = line(1, p(0.0, 0.0), p(100.0, 0.0));
    let across = [line(2, p(30.0, -10.0), p(30.0, 10.0)), line(3, p(60.0, -10.0), p(60.0, 10.0))];
    let c = cut_of(&l, &across, p(40.0, 1.0));
    same(&c.section, &[p(30.0, 0.0), p(60.0, 0.0)]);
    assert_eq!(c.rest.len(), 2);
    same(&[c.rest[0].a, c.rest[0].b, c.rest[1].a, c.rest[1].b], &[p(0.0, 0.0), p(30.0, 0.0), p(60.0, 0.0), p(100.0, 0.0)]);
    // Between a crossing and an end one line is left, without a crossing none.
    assert_eq!(cut_of(&l, &across, p(80.0, 0.0)).rest.len(), 1);
    assert!(cut_of(&l, &[], p(80.0, 0.0)).rest.is_empty());
}

#[test]
fn a_line_that_only_touches_another_bounds_a_section_too() {
    let l = line(1, p(0.0, 0.0), p(100.0, 0.0));
    let up = [line(2, p(40.0, 0.0), p(40.0, 20.0)), line(3, p(70.0, 0.0), p(150.0, 0.0))];
    same(&cut_of(&l, &up, p(50.0, 0.0)).section, &[p(40.0, 0.0), p(70.0, 0.0)]);
}

#[test]
fn an_arrow_stays_at_its_end() {
    let l = Shape { start_arrow: LineEnd::Open, end_arrow: LineEnd::Filled, ..line(1, p(0.0, 0.0), p(100.0, 0.0)) };
    let across = [line(2, p(30.0, -10.0), p(30.0, 10.0)), line(3, p(60.0, -10.0), p(60.0, 10.0))];
    let ends = |s: &Shape| (s.start_arrow, s.end_arrow);
    let c = cut_of(&l, &across, p(40.0, 0.0));
    assert_eq!((ends(&c.rest[0]), ends(&c.rest[1])), ((LineEnd::Open, LineEnd::None), (LineEnd::None, LineEnd::Filled)));
    assert_eq!(ends(&cut_of(&l, &across, p(10.0, 0.0)).rest[0]), (LineEnd::None, LineEnd::Filled));
}

#[test]
fn a_circle_opens_to_an_arc_and_is_erased_when_nothing_crosses_it() {
    let c = Shape { fill: true, no_stroke: true, ..of(1, ShapeKind::Circle, p(50.0, 50.0), p(60.0, 50.0)) };
    assert!(cut_of(&c, &[], p(50.0, 40.0)).rest.is_empty());
    let level = [line(2, p(0.0, 50.0), p(100.0, 50.0))];
    let done = cut_of(&c, &level, p(50.0, 40.0));
    let [arc] = &done.rest[..] else { panic!("{done:?}") };
    assert_eq!((arc.kind, arc.fill, arc.no_stroke), (ShapeKind::Arc, false, false));
    assert!(near(arc.b, p(40.0, 50.0)) && (arc.sweep - 180.0).abs() < 0.1, "the lower half: {arc:?}");
    // The section across the start of the circle.
    let upright = [line(2, p(50.0, 0.0), p(50.0, 100.0))];
    let done = cut_of(&c, &upright, p(60.0, 52.0));
    assert!(near(done.rest[0].b, p(50.0, 40.0)) && (done.rest[0].sweep - 180.0).abs() < 0.1, "{done:?}");
    let done = cut_of(&c, &upright, p(40.0, 52.0));
    assert_eq!((done.rest.len(), done.rest[0].kind), (1, ShapeKind::Arc), "the two parts about the start are one arc");
    assert!((done.rest[0].sweep - 180.0).abs() < 0.1);
}

#[test]
fn arcs_cross_arcs() {
    let a = of(1, ShapeKind::Circle, p(0.0, 0.0), p(5.0, 0.0));
    let b = [of(2, ShapeKind::Circle, p(6.0, 0.0), p(11.0, 0.0))];
    let done = cut_of(&a, &b, p(5.0, 0.0));
    let ends = [done.section[0], *done.section.last().unwrap()];
    same(&ends, &[p(3.0, 4.0), p(3.0, -4.0)]);
}

#[test]
fn a_closed_shape_loses_a_side_between_its_corners() {
    let r = of(1, ShapeKind::Rect, p(0.0, 0.0), p(40.0, 20.0));
    let done = cut_of(&r, &[], p(20.0, 0.0));
    assert_eq!(done.rest[0].kind, ShapeKind::Polyline);
    same(&done.rest[0].pts, &[p(40.0, 0.0), p(40.0, 20.0), p(0.0, 20.0), p(0.0, 0.0)]);
    // Between two crossings of one side the outline runs on round the shape.
    let across = [line(2, p(10.0, -5.0), p(10.0, 5.0)), line(3, p(30.0, -5.0), p(30.0, 5.0))];
    let done = cut_of(&r, &across, p(20.0, 0.0));
    same(&done.rest[0].pts, &[p(30.0, 0.0), p(40.0, 0.0), p(40.0, 20.0), p(0.0, 20.0), p(0.0, 0.0), p(10.0, 0.0)]);
}

#[test]
fn a_sector_without_a_radius_keeps_its_arc() {
    let s = Shape { sweep: 90.0, pie: true, ..of(1, ShapeKind::Arc, p(0.0, 0.0), p(10.0, 0.0)) };
    let done = cut_of(&s, &[], p(5.0, 0.0));
    let left = &done.rest[0];
    assert_eq!((left.kind, left.pie, left.pts.len()), (ShapeKind::Polyline, false, 3));
    assert!((left.arcs[0] - 90.0).abs() < 0.01 && graphics::has_arcs(left));
    assert!(near(left.pts[1], p(0.0, -10.0)));
    assert!(graphics::shape_hit(left, p(7.071, -7.071), 0.05), "it bends as before");
}

#[test]
fn ellipses_are_cut_and_splines_are_not() {
    let e = of(1, ShapeKind::Ellipse, p(0.0, 0.0), p(40.0, 20.0));
    let upright = [line(2, p(20.0, -5.0), p(20.0, 25.0))];
    let done = cut_of(&e, &upright, p(40.0, 10.0));
    assert_eq!(done.rest[0].kind, ShapeKind::Polyline);
    assert!(done.rest[0].pts.iter().all(|q| q.x < 20.01));
    let s = Shape { spline: true, ..poly(3, ShapeKind::Polyline, &[p(0.0, 0.0), p(10.0, 5.0), p(20.0, 0.0)]) };
    assert!(cut(&s, [].iter(), p(10.0, 5.0)).is_none());
    let l = line(1, p(10.0, -10.0), p(10.0, 10.0));
    assert!(cut_of(&l, &[s], p(10.0, 0.0)).rest.is_empty(), "a spline bounds no section");
}

#[test]
fn a_shape_without_a_length_is_erased() {
    assert!(cut_of(&line(1, p(5.0, 5.0), p(5.0, 5.0)), &[], p(5.0, 5.0)).rest.is_empty());
}

#[test]
fn the_second_part_gets_an_id_and_the_group_of_the_shape() {
    let mut prj = project(vec![line(1, p(0.0, 0.0), p(100.0, 0.0)), line(2, p(30.0, -10.0), p(30.0, 10.0)), line(3, p(60.0, -10.0), p(60.0, 10.0))]);
    prj.pages[0].groups = vec![Group { items: BTreeSet::from([1, 2]), groups: Vec::new() }];
    let ids = cut_off(&mut prj, 0, 1, p(40.0, 0.0)).unwrap();
    assert_eq!((ids.len(), ids[0]), (2, 1));
    assert_eq!(shapes(&prj).iter().map(|s| s.id).collect::<Vec<_>>(), [1, ids[1], 2, 3], "on the place of the shape in the stack");
    assert_eq!(prj.pages[0].groups[0].items, BTreeSet::from([1, 2, ids[1]]));
    assert!(cut_off(&mut prj, 0, 99, p(0.0, 0.0)).is_err());
}

#[test]
fn a_hidden_layer_bounds_no_section() {
    let mut prj = project(vec![line(1, p(0.0, 0.0), p(100.0, 0.0)), Shape { layer: "Hidden".into(), ..line(2, p(30.0, -10.0), p(30.0, 10.0)) }]);
    prj.layers.push(graphics::Layer { visible: false, ..graphics::Layer::new("Hidden") });
    assert!(cut_off(&mut prj, 0, 1, p(10.0, 0.0)).unwrap().is_empty());
}

#[test]
fn an_end_moves_along_its_line_or_arc() {
    let l = line(1, p(0.0, 0.0), p(30.0, 40.0));
    let longer = stretched(&l, End::End, 50.0).unwrap();
    same(&[longer.a, longer.b], &[p(0.0, 0.0), p(60.0, 80.0)]);
    same(&[stretched(&l, End::Start, -25.0).unwrap().a], &[p(15.0, 20.0)]);
    assert!(stretched(&l, End::End, -50.0).is_none(), "nothing left");
    let arc = Shape { sweep: 90.0, ..of(2, ShapeKind::Arc, p(0.0, 0.0), p(10.0, 0.0)) };
    let quarter = 10.0 * std::f32::consts::FRAC_PI_2;
    let half = stretched(&arc, End::End, quarter).unwrap();
    assert!(near(half.b, p(10.0, 0.0)) && (half.sweep - 180.0).abs() < 0.01);
    let half = stretched(&arc, End::Start, quarter).unwrap();
    assert!(near(half.b, p(0.0, 10.0)) && (half.sweep - 180.0).abs() < 0.01, "{half:?}");
    assert!(stretched(&arc, End::End, 3.0 * quarter).is_none(), "a full circle");
    assert!(stretched(&of(3, ShapeKind::Rect, p(0.0, 0.0), p(5.0, 5.0)), End::End, 1.0).is_none());
    let way = poly(4, ShapeKind::Polyline, &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)]);
    same(&stretched(&way, End::End, 5.0).unwrap().pts, &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 15.0)]);
}

#[test]
fn the_pointer_and_the_crossings_say_how_far_an_end_goes() {
    let l = line(1, p(0.0, 0.0), p(50.0, 0.0));
    let way = Stretch::of(&l, End::End).unwrap();
    assert!((way.by(p(62.0, 9.0)) - 12.0).abs() < 1e-3);
    assert!(near(way.at(-20.0).unwrap(), p(30.0, 0.0)));
    let wall = [line(2, p(80.0, -10.0), p(80.0, 10.0))];
    assert!(near(way.crossing(wall.iter(), p(79.0, 0.5), 2.0).unwrap(), p(80.0, 0.0)));
    assert_eq!(way.crossing(wall.iter(), p(70.0, 0.0), 2.0), None);
    let arc = Shape { sweep: -90.0, ..of(2, ShapeKind::Arc, p(0.0, 0.0), p(10.0, 0.0)) };
    let way = Stretch::of(&arc, End::End).unwrap();
    assert!(near(way.at(way.by(p(-20.0, 0.0))).unwrap(), p(-10.0, 0.0)));
}

#[test]
fn a_rectangle_with_a_round_corner_is_a_polygon() {
    let mut prj = project(vec![of(1, ShapeKind::Rect, p(0.0, 0.0), p(40.0, 20.0))]);
    let corner = corner_at(shapes(&prj).iter(), p(39.5, 0.5), 2.0).unwrap();
    assert_eq!(corner.at, p(40.0, 0.0));
    assert_eq!(round_corner(&mut prj, 0, &corner, Rounding::Fillet, 5.0).unwrap(), [1]);
    let s = &shapes(&prj)[0];
    assert_eq!(s.kind, ShapeKind::Polygon);
    same(&s.pts, &[p(0.0, 0.0), p(35.0, 0.0), p(40.0, 5.0), p(40.0, 20.0), p(0.0, 20.0)]);
    let d = 5.0 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(graphics::shape_hit(s, p(35.0 + d, 5.0 - d), 0.05), "round outwards");
    assert!(s.arcs[0] == 0.0 && (s.arcs[1] + 90.0).abs() < 0.01);
}

#[test]
fn the_ends_of_a_slot_use_up_its_sides() {
    let mut prj = project(vec![of(1, ShapeKind::Rect, p(0.0, 0.0), p(40.0, 20.0))]);
    for (at, too_much) in [(p(0.0, 0.0), 20.5), (p(40.0, 0.0), 20.5), (p(40.0, 20.0), 10.5), (p(0.0, 20.0), 10.5)] {
        let corner = corner_at(shapes(&prj).iter(), at, 1.0).unwrap();
        assert!(corner.rounded(&prj.pages[0], Rounding::Fillet, too_much).is_err(), "the sides are used up to the corner before");
        round_corner(&mut prj, 0, &corner, Rounding::Fillet, 10.0).unwrap();
    }
    let s = &shapes(&prj)[0];
    assert_eq!(s.pts.len(), 6, "{s:?}");
    assert_eq!(s.arcs.iter().filter(|a| **a != 0.0).count(), 4);
    let r = graphics::shape_bounds(s);
    assert!(near(r.min, p(0.0, 0.0)) && near(r.max, p(40.0, 20.0)));
    assert!(graphics::shape_hit(s, p(0.0, 10.0), 0.05) && !graphics::shape_hit(s, p(0.0, 5.0), 0.5));
}

#[test]
fn two_lines_get_an_arc_or_a_line_between_them() {
    let lines = vec![Shape { width: 0.5, end_arrow: LineEnd::Open, ..line(1, p(0.0, 0.0), p(40.0, 0.0)) }, line(2, p(40.0, 30.0), p(40.0, 0.0))];
    let mut prj = project(lines.clone());
    prj.pages[0].groups = vec![Group { items: BTreeSet::from([1, 2]), groups: Vec::new() }];
    let corner = corner_at(shapes(&prj).iter(), p(40.0, 0.0), 1.0).unwrap();
    let ids = round_corner(&mut prj, 0, &corner, Rounding::Fillet, 10.0).unwrap();
    assert_eq!(ids.len(), 3);
    let at = |id: u64| shapes(&prj).iter().find(|s| s.id == id).unwrap();
    same(&[at(1).b, at(2).b], &[p(30.0, 0.0), p(40.0, 10.0)]);
    assert_eq!(at(1).end_arrow, LineEnd::None, "no arrow into the arc");
    let arc = shapes(&prj).iter().find(|s| s.kind == ShapeKind::Arc).unwrap();
    assert!(near(arc.a, p(30.0, 10.0)) && (arc.sweep.abs() - 90.0).abs() < 0.01 && arc.id >= 1000, "{arc:?}");
    assert!(prj.pages[0].groups[0].items.contains(&arc.id));
    let mut prj = project(lines);
    round_corner(&mut prj, 0, &corner, Rounding::Chamfer, 10.0).unwrap();
    let added = shapes(&prj).iter().find(|s| s.id >= 1000).unwrap();
    assert_eq!(added.kind, ShapeKind::Line);
    assert!((added.a.dist(added.b) - 200f32.sqrt()).abs() < 0.01);
}

#[test]
fn lines_that_do_not_meet_or_run_straight_on_make_no_corner() {
    let apart = [line(1, p(0.0, 0.0), p(40.0, 0.0)), line(2, p(41.0, 0.0), p(41.0, 30.0))];
    assert_eq!(corner_at(apart.iter(), p(40.0, 0.0), 2.0), None);
    let straight = project(vec![line(1, p(0.0, 0.0), p(40.0, 0.0)), line(2, p(40.0, 0.0), p(80.0, 0.0))]);
    let corner = corner_at(shapes(&straight).iter(), p(40.0, 0.0), 2.0).unwrap();
    assert!(corner.rounded(&straight.pages[0], Rounding::Fillet, 1.0).is_err());
    let full = project(vec![line(1, p(0.0, 0.0), p(10.0, 0.0)), line(2, p(10.0, 0.0), p(10.0, 30.0))]);
    let corner = corner_at(shapes(&full).iter(), p(10.0, 0.0), 2.0).unwrap();
    assert!(corner.rounded(&full.pages[0], Rounding::Chamfer, 10.0).is_err(), "the short line would be gone");
    assert!(corner.rounded(&full.pages[0], Rounding::Chamfer, 0.0).is_err());
}

#[test]
fn a_polyline_and_a_line_and_a_pointed_corner() {
    let mut prj = project(vec![poly(1, ShapeKind::Polyline, &[p(0.0, 20.0), p(20.0, 20.0), p(20.0, 0.0)]), line(2, p(20.0, 0.0), p(60.0, 40.0))]);
    let corner = corner_at(shapes(&prj).iter(), p(20.0, 0.0), 1.0).unwrap();
    round_corner(&mut prj, 0, &corner, Rounding::Fillet, 4.0).unwrap();
    let arc = shapes(&prj).iter().find(|s| s.kind == ShapeKind::Arc).unwrap();
    assert!((arc.a.dist(arc.b) - 4.0).abs() < 0.01 && (arc.sweep.abs() - 135.0).abs() < 0.05, "{arc:?}");
    assert!(near(*shapes(&prj)[0].pts.last().unwrap(), arc.b));
}
