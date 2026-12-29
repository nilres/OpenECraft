use super::*;
use std::f32::consts::TAU;

fn opening(w: f32, h: f32, angle: f32, radius: f32) -> Opening {
    Opening { item: 1, center: p(200.0, 300.0), w, h, round: false, shape: Default::default(), angle, radius, points: Vec::new() }
}

/// How far a point is from the outline of the opening: the sides and the arcs of its corners, inside positive.
fn inset(o: &Opening, q: P) -> f32 {
    let l = o.local(q);
    let r = o.radius;
    let d = p(l.x.abs() - (o.w / 2.0 - r), l.y.abs() - (o.h / 2.0 - r));
    let out = p(d.x.max(0.0), d.y.max(0.0));
    r - out.dist(p(0.0, 0.0)) - d.x.max(d.y).min(0.0)
}

#[test]
fn the_tool_touches_the_whole_outline_of_a_turned_rounded_cutout() {
    for angle in [0.0, 30.0, -47.0] {
        let o = opening(80.0, 40.0, angle, 10.0);
        let path = path(&o, 6.0).unwrap();
        // Four straight runs and four arcs, and back to the start.
        assert_eq!((path.len(), path.iter().filter(|m| m.centre.is_some()).count()), (9, 4));
        assert!(path[0].to.dist(path[8].to) < 1e-3 && path[0].centre.is_none());
        // Its centre stays a tool radius off the outline, on the arcs too.
        for q in hits(&path, 1.0) {
            assert!((inset(&o, q) - 3.0).abs() < 1e-3, "{angle}: {q:?} is {} off", inset(&o, q));
        }
        assert!((length(&path) - (2.0 * (60.0 + 20.0) + TAU * 7.0)).abs() < 0.01, "{}", length(&path));
    }
}

#[test]
fn a_sharp_corner_keeps_the_radius_of_the_tool() {
    let path = path(&opening(80.0, 40.0, 90.0, 0.0), 10.0).unwrap();
    assert!(path.len() == 5 && path.iter().all(|m| m.centre.is_none()));
    assert!((length(&path) - 2.0 * (70.0 + 30.0)).abs() < 0.01);
    // Turned by 90 degrees it is 40 wide and 80 high.
    let x: Vec<f32> = path.iter().map(|m| m.to.x).collect();
    assert!((x.iter().copied().fold(f32::MIN, f32::max) - 215.0).abs() < 1e-3);
}

#[test]
fn round_ends_leave_two_runs_and_the_arcs() {
    // The radius is half the height: no straight run at the ends.
    let path = path(&opening(60.0, 20.0, 0.0, 10.0), 6.0).unwrap();
    assert!((length(&path) - (2.0 * 40.0 + TAU * 7.0)).abs() < 0.01, "{}", length(&path));
    assert_eq!(path.iter().filter(|m| m.centre.is_none()).count(), 3);
}

#[test]
fn it_runs_counter_clockwise() {
    // From the lower left to the right: y points down on a sheet.
    let path = path(&opening(80.0, 40.0, 0.0, 10.0), 6.0).unwrap();
    assert!((path[0].to.x - 170.0).abs() < 1e-3 && (path[0].to.y - 317.0).abs() < 1e-3, "{:?}", path[0]);
    assert!((path[1].to.x - 230.0).abs() < 1e-3 && (path[1].to.y - 317.0).abs() < 1e-3, "{:?}", path[1]);
    assert!((path[2].to.x - 237.0).abs() < 1e-3 && (path[2].to.y - 310.0).abs() < 1e-3, "{:?}", path[2]);
}

/// A regular shape 40 mm across its flats: the tool stays its radius off every side.
#[test]
fn a_hexagon_and_an_octagon_are_followed_side_by_side() {
    use crate::production::CutoutShape;
    for (shape, sides) in [(CutoutShape::Hexagon, 6), (CutoutShape::Octagon, 8)] {
        let (w, h) = shape.size(40.0);
        for angle in [0.0, 20.0] {
            let o = Opening { shape, ..opening(w, h, angle, 0.0) };
            let path = path(&o, 6.0).unwrap();
            assert_eq!(path.len(), sides + 1);
            // The perimeter of the same shape 6 mm smaller across its flats.
            let side = 34.0 * (std::f32::consts::PI / sides as f32).tan();
            assert!((length(&path) - side * sides as f32).abs() < 0.01, "{shape:?}: {}", length(&path));
            let off = o.outline().iter().map(|q| q.dist(o.center)).fold(0.0, f32::max);
            assert!(path.iter().all(|m| m.to.dist(o.center) < off - 3.0));
        }
    }
}

/// An L with one corner that points inwards, 80 x 60 mm with arms 30 mm wide.
fn angle_piece(angle: f32) -> Opening {
    let points = vec![[-40.0, -30.0], [40.0, -30.0], [40.0, 0.0], [-10.0, 0.0], [-10.0, 30.0], [-40.0, 30.0]];
    Opening { shape: crate::production::CutoutShape::Free, points, ..opening(80.0, 60.0, angle, 0.0) }
}

#[test]
fn the_tool_rolls_round_a_corner_that_points_inwards() {
    for angle in [0.0, 25.0] {
        let o = angle_piece(angle);
        let path = path(&o, 10.0).unwrap();
        // Six sides, and a quarter circle the other way round.
        assert_eq!((path.len(), path.iter().filter(|m| m.clockwise).count()), (8, 1));
        let expected = (70.0 + 20.0 + 45.0 + 25.0 + 20.0 + 50.0) + TAU / 4.0 * 5.0;
        assert!((length(&path) - expected).abs() < 0.01, "{} instead of {expected}", length(&path));
        let corners = o.outline();
        let off = |q: P| (0..6).map(|i| crate::geom::dist_to_segment(q, corners[i], corners[(i + 1) % 6])).fold(f32::MAX, f32::min);
        assert!(hits(&path, 1.0).into_iter().all(|q| (off(q) - 5.0).abs() < 1e-2 && crate::geom::inside_polygon(&corners, q)));
    }
}

#[test]
fn a_tool_too_thick_for_a_narrow_place_gets_no_path() {
    assert!(path(&angle_piece(0.0), 28.0).is_some());
    assert!(path(&angle_piece(0.0), 32.0).is_none());
    // Two rooms joined by a neck 8 mm wide.
    let points = vec![[-40.0, -20.0], [-10.0, -20.0], [-10.0, -4.0], [10.0, -4.0], [10.0, -20.0], [40.0, -20.0], [40.0, 20.0], [10.0, 20.0], [10.0, 4.0], [-10.0, 4.0], [-10.0, 20.0], [-40.0, 20.0]];
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(80.0, 40.0, 0.0, 0.0) };
    assert!(path(&o, 6.0).is_some() && path(&o, 10.0).is_none());
}

/// A rounded box with a half round notch in a side: where the straight side meets the notch, the first pieces of its
/// arc are shorter than the tool needs.
fn notched() -> Opening {
    let mut points = vec![[-60.0, -30.0], [60.0, -30.0], [60.0, 30.0], [15.0, 30.0]];
    points.extend((1..36).map(|k| (-5.0 * f64::from(k)).to_radians()).map(|a| [15.0 * a.cos(), 30.0 + 15.0 * a.sin()]));
    points.extend([[-15.0, 30.0], [-60.0, 30.0]]);
    Opening { shape: crate::production::CutoutShape::Free, points, ..opening(120.0, 60.0, 20.0, 0.0) }
}

#[test]
fn a_curve_of_short_sides_is_followed() {
    let o = notched();
    let corners = o.outline();
    for d in [3.0, 6.0, 10.0] {
        let path = path(&o, d).unwrap();
        assert!(path[0].to.dist(path[path.len() - 1].to) < 0.06);
        let on = hits(&path, 0.5);
        assert!(on.iter().all(|q| clear(&corners, *q, d / 2.0)), "{d}: too near");
        // Nowhere farther off than its radius, so nothing is left but in the corners.
        let off = |q: P| sides(&corners).map(|(a, b)| crate::geom::dist_to_segment(q, a, b)).fold(f32::MAX, f32::min);
        assert!(on.iter().all(|q| off(*q) < d / 2.0 + 0.02), "{d}: off the outline");
        assert!(left_over(&o, &path, d) < d * 0.22, "{d}: {}", left_over(&o, &path, d));
    }
}

#[test]
fn what_no_tool_reaches_is_told() {
    // A slit 2 mm wide and 20 mm deep in the side of a box.
    let points = vec![[-30.0, -20.0], [30.0, -20.0], [30.0, 0.0], [1.0, 0.0], [1.0, 20.0], [-1.0, 20.0], [-1.0, 0.0], [-30.0, 0.0]];
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(60.0, 40.0, 0.0, 0.0) };
    let path = path(&o, 6.0).unwrap();
    assert!(hits(&path, 0.5).into_iter().all(|q| clear(&o.outline(), q, 3.0)));
    assert!((18.0..21.0).contains(&left_over(&o, &path, 6.0)), "{}", left_over(&o, &path, 6.0));
}

/// A cutout template as drawn by a device maker: rounded corners, a tab and a half round notch, its arcs in short sides.
#[test]
fn a_template_with_curves_in_and_out_is_followed() {
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut arc = |c: [f64; 2], r: f64, from: i32, to: i32| {
        let n = (to - from).abs() / 5;
        points.extend((0..=n).map(|k| f64::from(from + (to - from).signum() * 5 * k).to_radians()).map(|a| [c[0] + r * a.cos() - 60.0, c[1] + r * a.sin() - 22.5]));
    };
    arc([10.0, 10.0], 10.0, 180, 270);
    for corner in [[40.0, 0.0], [40.0, -15.0], [70.0, -15.0], [70.0, 0.0]] {
        arc(corner, 0.0, 0, 0);
    }
    arc([110.0, 10.0], 10.0, 270, 360);
    arc([110.0, 50.0], 10.0, 0, 90);
    arc([60.0, 60.0], 15.0, 0, -180);
    arc([10.0, 50.0], 10.0, 90, 180);
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(120.0, 75.0, 35.0, 0.0) };
    let path = path(&o, 10.0).expect("a path");
    assert!(hits(&path, 0.5).into_iter().all(|q| clear(&o.outline(), q, 5.0)) && left_over(&o, &path, 10.0) < 2.2);
}

/// Waves of many widths and depths: a thin tool always gets round, and never nearer than its radius.
#[test]
fn wavy_outlines_of_every_kind_are_followed() {
    for waves in 2..9 {
        for depth in [2.0, 5.0, 9.0] {
            for count in [40, 97, 240] {
                let point = |k: i32| {
                    let a = std::f64::consts::TAU * f64::from(k) / f64::from(count);
                    let r = 50.0 + depth * (a * f64::from(waves)).sin();
                    [r * a.cos(), r * a.sin()]
                };
                let o = Opening { shape: crate::production::CutoutShape::Free, points: (0..count).map(point).collect(), ..opening(120.0, 120.0, 13.0, 0.0) };
                for d in [3.0, 6.0] {
                    let path = path(&o, d).unwrap_or_else(|| panic!("no path: {waves} waves, {depth} mm, {count} corners, tool {d}"));
                    let corners = o.outline();
                    assert!(hits(&path, 0.7).into_iter().all(|q| clear(&corners, q, d / 2.0)), "{waves} {depth} {count} {d}");
                    assert!(left_over(&o, &path, d) < 0.22 * d, "{waves} {depth} {count} {d}: {}", left_over(&o, &path, d));
                }
            }
        }
    }
}

fn milled(kind: OpKind) -> Operation {
    Operation { seq: 1, item: 1, tool: Some(1), pos: p(500.0, 500.0), kind, tabs: Vec::new(), rework: false }
}

const FROM: [f32; 3] = [100.0, 400.0, 800.0];

#[test]
fn a_long_edge_gets_more_tabs() {
    let count = |w: f32, h: f32| tabs(&tool_path(&milled(OpKind::MillRect { w, h }), 6.0).unwrap(), 6.0, 2.0, FROM).unwrap().len();
    assert_eq!((count(99.0, 99.0), count(100.0, 99.0), count(400.0, 100.0), count(800.0, 50.0)), (0, 4, 6, 6));
    // Two edges alone get two each, or the piece would tilt out of the sheet.
    assert_eq!((count(100.0, 50.0), count(399.0, 50.0)), (4, 4));
    // A circle has four edges, each a quarter of it.
    let round = |d: f32| tabs(&tool_path(&milled(OpKind::MillCircle { diameter: d }), 6.0).unwrap(), 6.0, 2.0, FROM).unwrap().len();
    assert_eq!((round(120.0), round(130.0)), (0, 4));
    // Fewer tabs where they do not fit, and none is not silent.
    let short = |w: f32, width: f32| tabs(&tool_path(&milled(OpKind::MillRect { w, h: w }), 6.0).unwrap(), 6.0, width, [10.0; 3]);
    assert_eq!((short(30.0, 2.0).map(|t| t.len()), short(12.0, 2.0)), (Some(8), None));
}

/// What the tool leaves on its way: each tab as wide as it is to be, and everything between the tabs cut.
#[test]
fn a_tab_keeps_its_width_and_the_rest_is_cut() {
    let free = Opening { shape: crate::production::CutoutShape::Free, points: (0..60).map(|k| f64::from(6 * k).to_radians()).map(|a| [150.0 * a.cos(), 100.0 * a.sin()]).collect(), ..opening(300.0, 200.0, 15.0, 0.0) };
    let contour = |o: &Opening| OpKind::MillContour { shape: o.shape, w: o.w, h: o.h, angle: o.angle, radius: o.radius, path: path(o, 6.0).unwrap() };
    let kinds = [
        (OpKind::MillRect { w: 420.0, h: 150.0 }, 6),
        (OpKind::MillCircle { diameter: 160.0 }, 4),
        (contour(&opening(300.0, 150.0, 30.0, 20.0)), 4),
        (contour(&free), 4),
    ];
    for (kind, n) in kinds {
        for width in [1.5, 8.0] {
            let path = tool_path(&milled(kind.clone()), 6.0).unwrap();
            let tabs = tabs(&path, 6.0, width, FROM).unwrap();
            assert_eq!(tabs.len(), n, "{}", kind.key());
            let pieces = pieces(&path, &tabs);
            assert_eq!(pieces.len(), n + 1);
            let lifted: f32 = tabs.iter().map(|[a, b]| b - a).sum();
            let cut: f32 = pieces.iter().map(|p| length(p)).sum();
            assert!((cut + lifted - length(&path)).abs() < 0.05, "{} {cut} {lifted} {}", kind.key(), length(&path));
            // The metal at the middle of each tab, across half its width to both sides.
            let centres: Vec<P> = pieces.iter().flat_map(|p| hits(p, 0.05).into_iter().chain(p.last().map(|m| m.to))).collect();
            for [a, b] in &tabs {
                let (middle, end) = (along(&path, (a + b) / 2.0), along(&path, *b));
                let near = centres.iter().map(|c| c.dist(middle)).fold(f32::MAX, f32::min) - 3.0;
                assert!((near - width / 2.0).abs() < 0.1, "{}: {near} instead of {}", kind.key(), width / 2.0);
                assert!((along(&path, *a).dist(end) - width - 6.0).abs() < 0.1);
            }
            // Every other point of the path is cut.
            for k in 0..length(&path) as usize {
                let at = k as f32;
                if !tabs.iter().any(|[a, b]| (*a..*b).contains(&at)) {
                    let q = along(&path, at);
                    assert!(centres.iter().any(|c| c.dist(q) < 0.1), "{} at {at}", kind.key());
                }
            }
        }
    }
}

#[test]
fn a_path_without_tabs_stays_one_piece() {
    let path = path(&opening(80.0, 40.0, 30.0, 10.0), 6.0).unwrap();
    assert_eq!(pieces(&path, &[]), [path]);
}

#[test]
fn a_rework_cuts_the_tabs_and_nothing_else() {
    let o = Opening { shape: Default::default(), ..opening(400.0, 300.0, 20.0, 15.0) };
    let path = path(&o, 6.0).unwrap();
    let tabs = tabs(&path, 6.0, 2.0, [100.0, 250.0, 500.0]).unwrap();
    assert!(tabs.len() >= 4);
    let (cut, rework) = (pieces(&path, &tabs), tab_pieces(&path, &tabs));
    assert_eq!(rework.len(), tabs.len());
    for (piece, [from, to]) in rework.iter().zip(&tabs) {
        assert!((length(piece) - (to - from)).abs() < 1e-2);
        // It goes in where the first cut ended and ends where that went on: the tool plunges into the open slot.
        assert!(cut.iter().any(|c| c.last().unwrap().to.dist(piece[0].to) < 1e-2));
        assert!(cut.iter().any(|c| c[0].to.dist(piece.last().unwrap().to) < 1e-2));
    }
    let all: f32 = cut.iter().chain(&rework).map(|p| length(p)).sum();
    assert!((all - length(&path)).abs() < 0.05);
}
