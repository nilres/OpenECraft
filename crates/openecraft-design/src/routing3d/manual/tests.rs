use super::*;
use crate::model::panel::{MountingPlane, PanelItem};

fn point(x: f32, slant: bool) -> ControlPoint {
    ControlPoint { enclosure: 1, at: [x, 0.0, 0.0], on: Some(Surface::Face(Face::Plate)), slant, joint: None }
}

fn led(key: &str, xs: &[f32], follow: Option<&str>) -> RouteControl {
    RouteControl { key: key.into(), points: xs.iter().map(|x| point(*x, false)).collect(), follow: follow.map(Into::into), ..Default::default() }
}

fn layout(controls: Vec<RouteControl>) -> Layout {
    Layout { controls, ..Default::default() }
}

fn xs(h: &Hand) -> Vec<f32> {
    h.points.iter().map(|p| p.at[0]).collect()
}

/// A cabinet 600 x 800 x 250 with a cable duct 40 x 60 across its plate at y 300.
fn cabinet() -> Project {
    let mut prj = Project::default();
    let e = panel::new_enclosure(&mut prj, panel::ENCLOSURE_PART, "+CAB1");
    prj.layout.enclosures.push(e);
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Duct, face: Face::Plate, x: 20.0, y: 300.0, w: 400.0, h: 40.0, d: 60.0, ..Default::default() });
    prj
}

#[test]
fn the_first_follower_takes_over_the_points_of_a_route_that_is_gone() {
    let l = layout(vec![led("-A", &[1.0, 2.0], None), led("-B", &[9.0], Some("-A")), led("-C", &[], Some("-A")), led("-D", &[], Some("-C"))]);
    let all = hands(&l, &|_| true);
    assert_eq!((all["-B"].leader.as_deref(), all["-C"].leader.as_deref(), all["-D"].leader.as_deref()), (Some("-A"), Some("-A"), Some("-C")));
    // -A is deleted: its points lead -B, the others follow -B.
    let left = hands(&l, &|k| k != "-A");
    assert_eq!((xs(&left["-B"]), left["-B"].inherited, left["-B"].leader.clone()), (vec![1.0, 2.0], true, None));
    assert_eq!((left["-C"].leader.as_deref(), left["-D"].leader.as_deref()), (Some("-B"), Some("-C")));
    // With no points of -A left: those -B kept for it.
    let l = layout(vec![led("-B", &[9.0], Some("-A"))]);
    assert_eq!(xs(&hands(&l, &|k| k != "-A")["-B"]), vec![9.0]);
    // -C gone in the middle: -D follows the one -C followed.
    let l = layout(vec![led("-A", &[1.0], None), led("-C", &[], Some("-A")), led("-D", &[], Some("-C"))]);
    assert_eq!(hands(&l, &|k| k != "-C")["-D"].leader.as_deref(), Some("-A"));
}

#[test]
fn routes_that_follow_each_other_in_a_circle_are_led_by_their_own_points() {
    let l = layout(vec![led("-A", &[1.0], Some("-B")), led("-B", &[2.0], Some("-A"))]);
    let h = hands(&l, &|_| true);
    // One of them is let go, the other one still follows it.
    let free: Vec<&String> = h.iter().filter(|(_, h)| h.leader.is_none()).map(|(k, _)| k).collect();
    assert_eq!(free.len(), 1, "{h:?}");
}

#[test]
fn routes_are_laid_after_the_one_they_follow() {
    let l = layout(vec![led("-A", &[1.0], None), led("-B", &[], Some("-C")), led("-C", &[], Some("-A"))]);
    let h = hands(&l, &|_| true);
    let keys = ["-X", "-B", "-Y", "-C", "-A"];
    assert_eq!(order(&keys, &h).into_iter().map(|i| keys[i]).collect::<Vec<_>>(), ["-A", "-C", "-B", "-X", "-Y"]);
    // Nothing by hand: as given.
    assert_eq!(order(&keys, &BTreeMap::new()), [0, 1, 2, 3, 4]);
    // Points free in space alone are led as they always were.
    let free = RouteControl { key: "-A".into(), points: vec![ControlPoint::default()], ..Default::default() };
    assert_eq!(by_hand(&hands(&layout(vec![free]), &|_| true)).count(), 0);
}

#[test]
fn a_point_lies_in_front_of_what_is_there() {
    let mut prj = cabinet();
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Device, face: Face::Plate, x: 100.0, y: 100.0, w: 50.0, h: 80.0, z: 7.5, d: 90.0, ..Default::default() });
    let e = &prj.layout.enclosures[0];
    let depth = |x: f32, y: f32| rest_depth(e, Face::Plate, x, y, 2.0, 5.0);
    assert_eq!(depth(300.0, 500.0), 3.0);
    assert_eq!(depth(120.0, 140.0), 97.5 + 5.0 + 3.0);
    // On the floor of the cable duct (its base is 2 mm thick).
    assert_eq!(depth(200.0, 320.0), 2.0 + 3.0);
}

#[test]
fn a_point_goes_with_the_duct_and_is_gone_with_it() {
    let mut prj = cabinet();
    let duct = prj.layout.enclosures[0].items[0].id;
    let p = face_marker(&prj, 0, Face::Plate, [200.0, 303.0], 6.0);
    assert_eq!(p.on, Some(Surface::Duct(duct, 0)));
    let before = shown_at(&prj, &p, 2.0).unwrap();
    prj.layout.enclosures[0].items[0].y += 50.0;
    let after = shown_at(&prj, &p, 2.0).unwrap();
    assert!((after[1] - before[1] - 50.0).abs() < 1e-3 && (after[0] - before[0]).abs() < 1e-3);
    // Between the rim and the cover, whatever height is asked for.
    let low = ControlPoint { at: [p.at[0], 0.0, 0.0], ..p };
    let (rim, _, _) = panel::duct_walls(&prj.layout.enclosures[0].items[0]);
    let plate = shown_at(&prj, &point_in(&prj, [0.0, 0.0, 0.0]), 0.0).unwrap()[2];
    assert!((shown_at(&prj, &low, 2.0).unwrap()[2] - plate + LAID_GAP - rim - 2.0).abs() < 1e-3);
    prj.layout.enclosures[0].items.clear();
    assert_eq!(shown_at(&prj, &p, 2.0), None);
}

fn point_in(prj: &Project, at: V3) -> ControlPoint {
    ControlPoint { enclosure: prj.layout.enclosures[0].id, at, on: Some(Surface::Face(Face::Plate)), slant: false, joint: None }
}

#[test]
fn a_point_goes_with_its_mounting_plane() {
    let mut prj = cabinet();
    let id = panel::add_plane(&mut prj, 0, MountingPlane { x: 20.0, y: 20.0, w: 300.0, h: 300.0, distance: 80.0, ..Default::default() }).unwrap();
    let e = &prj.layout.enclosures[0];
    let face = panel::plane_faces(e).into_iter().find(|f| matches!(f, Face::Plane(p, _) if *p == id)).unwrap();
    let p = ControlPoint { on: Some(Surface::Face(face)), ..point_in(&prj, [50.0, 60.0, 0.0]) };
    assert!(shown_at(&prj, &p, 2.0).is_some());
    panel::remove_plane(&mut prj.layout.enclosures[0], id);
    assert_eq!(shown_at(&prj, &p, 2.0), None);
}

#[test]
fn a_moved_point_stays_on_its_face_and_a_nudged_one_too() {
    let prj = cabinet();
    let p = point_in(&prj, [300.0, 500.0, 0.0]);
    let at = shown_at(&prj, &p, 2.0).unwrap();
    // Along the face, and off it.
    assert_eq!(moved_to(&prj, &p, [at[0] + 10.0, at[1], at[2]], 2.0).at, [310.0, 500.0, 0.0]);
    let off = moved_to(&prj, &p, [at[0], at[1], at[2] + 40.0], 2.0);
    assert!((off.at[2] - 40.0).abs() < 1e-3 && off.on == p.on);
    // To the next line of the grid, which counts from the enclosure.
    assert_eq!(nudged(&prj, &p, [-1.0, 0.0]).at, [299.0, 500.0, 0.0]);
    // In the wall of a cable duct: from slot to slot, not past its end.
    let wall = face_marker(&prj, 0, Face::Plate, [200.0, 300.0], 6.0);
    let (_, step) = panel::duct_fingers(400.0);
    assert!((nudged(&prj, &wall, [5.0, 0.0]).at[0] - wall.at[0] - step).abs() < 1e-3);
    assert!(nudged(&prj, &wall, [9999.0, 0.0]).at[0] < 400.0);
    assert!(matches!(nudged(&prj, &wall, [0.0, 5.0]).on, Some(Surface::Duct(_, 1))));
}

#[test]
fn a_place_in_space_finds_the_surface_it_lies_on() {
    let prj = cabinet();
    let e = &prj.layout.enclosures[0];
    let on = |face, v| on_surface(e, panel::face_point(e, face, v)).on;
    assert_eq!(on(Face::Plate, [300.0, 500.0, 1.0]), Some(Surface::Face(Face::Plate)));
    assert_eq!(on(Face::Left, [100.0, 500.0, 1.0]), Some(Surface::Face(Face::Left)));
    // On the side wall of the cable duct.
    assert_eq!(on(Face::Plate, [200.0, 340.0, 40.0]), Some(Surface::Duct(e.items[0].id, 1)));
}

#[test]
fn from_point_to_point_there_are_two_bends_at_most() {
    let (p, q) = ([0.0, 0.0, 0.0], [200.0, 100.0, 80.0]);
    let ways = corners(p, q, 10.0);
    assert!(ways.len() >= 6);
    for w in &ways {
        assert!(w.len() <= 2, "{w:?}");
        let line: Vec<V3> = std::iter::once(p).chain(w.iter().copied()).chain([q]).collect();
        // Every stretch along one axis.
        assert!(line.windows(2).all(|s| (0..3).filter(|&k| (s[1][k] - s[0][k]).abs() > 1e-3).count() <= 1), "{line:?}");
    }
    assert!(corners(p, [200.0, 0.0, 0.0], 10.0).contains(&Vec::new()), "straight");
    // An offset too small for two bends leans the stretch instead.
    assert!(corners(p, [200.0, 6.0, 0.0], 10.0).contains(&Vec::new()));
    assert!(!corners(p, [200.0, 60.0, 0.0], 10.0).contains(&Vec::new()));
}

#[test]
fn a_lane_stays_beside_the_route_round_its_corners() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0], [100.0, 100.0, 80.0]];
    for aside in [[0.0, 5.0, 0.0], [0.0, -5.0, 0.0], [0.0, 0.0, 5.0], [0.0, 5.0, 5.0]] {
        let lane = offset(&line, aside).unwrap();
        let want = length(aside);
        for s in lane.windows(2) {
            let mid = scale(add(s[0], s[1]), 0.5);
            let d = line.windows(2).map(|l| grid::dist_to_segment(mid, l[0], l[1])).fold(f32::INFINITY, f32::min);
            assert!((d - want).abs() < 0.8 * want, "{aside:?}: {d}");
            assert!((0..3).filter(|&k| (s[1][k] - s[0][k]).abs() > 1e-2).count() == 1, "{lane:?}");
        }
        for (a, b) in lane.iter().zip(&line) {
            assert!(dist(*a, *b) >= want - 1e-3);
        }
    }
    // Back in itself: there is no lane.
    assert_eq!(offset(&[[0.0; 3], [100.0, 0.0, 0.0], [10.0, 1.0, 0.0]], [0.0, 0.0, 5.0]), None);
}

#[test]
fn parts_of_a_polyline_are_measured_along_it() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0]];
    assert_eq!(nearest_along(&line, [98.0, 20.0, 0.0]), 120.0);
    assert_eq!(between(&line, 50.0, 120.0), vec![[50.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 20.0, 0.0]]);
}

#[test]
fn a_slot_lies_between_two_fingers() {
    let (finger, step) = panel::duct_fingers(400.0);
    for along in [0.0, 3.0, 199.0, 400.0] {
        let s = slot_near(400.0, along);
        let k = ((s - finger) / step).floor();
        assert!((s - k * step - finger - (step - finger) / 2.0).abs() < 1e-2 && s > 0.0 && s < 400.0, "{along}: {s}");
    }
}

#[test]
fn small_jogs_are_no_corners_of_a_route() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 40.0, 0.0], [100.0, 45.0, 10.0], [100.0, 60.0, 10.0], [100.0, 65.0, 0.0], [100.0, 100.0, 0.0]];
    assert_eq!(main_corners(&line, 15.0), vec![line[0], line[1], line[6]]);
    assert_eq!(main_corners(&line, 0.01).len(), 7);
    assert!(main_corners(&[], 1.0).is_empty());
}

#[test]
fn all_faces_of_an_enclosure_have_the_same_grid() {
    let prj = cabinet();
    let e = &prj.layout.enclosures[0];
    let lines = |q: V3, k: usize| (q[k] / 2.0 - (q[k] / 2.0).round()).abs() < 1e-3;
    for face in faces(e) {
        let p = ControlPoint { on: Some(Surface::Face(face)), ..point_in(&prj, [101.3, 203.9, 7.0]) };
        let on = on_grid(&prj, p, [true; 2]);
        let q = panel::face_point(e, face, [on.at[0], on.at[1], 0.0]);
        assert!((0..3).filter(|k| lines(q, *k)).count() >= 2, "{face:?} {q:?}");
        assert!((on.at[0] - 101.3).abs() <= 1.01 && (on.at[1] - 203.9).abs() <= 1.01 && on.at[2] == 7.0);
        // On a ray only along it.
        assert_eq!(on_grid(&prj, p, [true, false]).at[1], 203.9);
    }
    // Beside the grid the first step goes to the next line (`x`: from the edge of the
    // enclosure, where the lines start).
    let edge = panel::face_point(e, Face::Plate, [0.0; 3])[0];
    let off = point_in(&prj, [321.0 - edge, 500.0, 0.0]);
    let x = |prj: &Project, by: f32| nudged(prj, &off, [by, 0.0]).at[0] + edge;
    let laid = |prj: &Project| on_grid(prj, off, [true; 2]).at[0] + edge;
    assert_eq!((x(&prj, 1.0), x(&prj, -1.0), x(&prj, 5.0)), (322.0, 320.0, 330.0));
    // Another grid holds for all routes at once; none leaves the points where they are.
    let mut prj = prj;
    prj.layout.routing.point_grid = 10.0;
    assert_eq!((laid(&prj), x(&prj, 1.0), x(&prj, -1.0)), (320.0, 330.0, 320.0));
    prj.layout.routing.point_grid = 0.0;
    assert_eq!((laid(&prj), x(&prj, 1.0)), (321.0, 322.0));
}
