use super::*;

const LINE: [V3; 4] = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 200.0, 0.0], [300.0, 200.0, 0.0]];
const BENDS: [f32; 4] = [0.0, 10.0, 10.0, 0.0];

fn ends(p: &Part) -> (V3, V3) {
    (p.points[0], p.points[p.points.len() - 1])
}

#[test]
fn a_line_without_an_open_way_stays_whole() {
    let all = pieces(&LINE, &BENDS, &[]);
    assert_eq!(all, [Part { points: LINE.to_vec(), bends: BENDS.to_vec(), held: true, ..Default::default() }]);
}

#[test]
fn the_end_behind_a_point_in_the_middle_of_a_stretch_is_open() {
    let open = [vec![[100.0, 80.0, 0.0], LINE[2], LINE[3]]];
    let all = pieces(&LINE, &BENDS, &open);
    assert_eq!(all.iter().map(|p| p.held).collect::<Vec<_>>(), [true, false]);
    assert_eq!((ends(&all[0]), ends(&all[1])), ((LINE[0], open[0][0]), (open[0][0], LINE[3])));
    assert_eq!(all[1].bends, [0.0, 10.0, 0.0]);
    let ways: Vec<Vec<V3>> = all.into_iter().map(|p| p.points).collect();
    assert_eq!(joined(&ways), [LINE[0], LINE[1], open[0][0], LINE[2], LINE[3]]);
}

#[test]
fn a_bend_at_the_place_they_meet_is_held() {
    let all = pieces(&LINE, &BENDS, &[LINE[..2].to_vec(), LINE[2..].to_vec()]);
    assert_eq!(all.iter().map(|p| p.held).collect::<Vec<_>>(), [false, true, false]);
    let (from, to) = ends(&all[1]);
    assert!(dist(from, [90.0, 0.0, 0.0]) < 0.1 && dist(to, [110.0, 200.0, 0.0]) < 0.1, "{from:?} {to:?}");
    assert_eq!(all[1].bends, [0.0, 10.0, 10.0, 0.0]);
}

#[test]
fn an_open_way_too_short_for_its_bends_is_held() {
    assert_eq!(pieces(&LINE[..3], &[0.0, 90.0, 0.0], &[LINE[..2].to_vec()]).len(), 1);
}

/// Behind the point it comes to its level at once: along the cable duct it runs level, as the others there.
#[test]
fn an_open_way_that_slopes_runs_level_from_near_its_point() {
    let line = [[0.0, 0.0, 60.0], [0.0, 0.0, 20.0], [300.0, 0.0, 30.0], [300.0, 90.0, 30.0]];
    let got = pieces(&line, &[0.0, 0.0, 5.0, 0.0], &[line[1..].to_vec()]);
    assert_eq!(got.iter().map(|p| p.held).collect::<Vec<_>>(), [true, false]);
    assert_eq!(got[1].leave, [[1.0, 0.0, 0.0], [0.0; 3]]);
    assert_eq!(got[1].points, [[0.0, 0.0, 20.0], [4.0, 0.0, 20.0], [34.0, 0.0, 30.0], [300.0, 0.0, 30.0], [300.0, 90.0, 30.0]]);
    let back: Vec<V3> = line.iter().rev().copied().collect();
    let got = pieces(&back, &[0.0, 5.0, 0.0, 0.0], &[back[..3].to_vec()]);
    assert_eq!(got[0].points, [[300.0, 90.0, 30.0], [300.0, 0.0, 30.0], [34.0, 0.0, 30.0], [4.0, 0.0, 20.0], [0.0, 0.0, 20.0]]);
}

/// Where its first stretch is too short, the way is open from the next one on.
#[test]
fn a_short_stretch_at_its_beginning_does_not_hold_all_of_an_open_way() {
    let line = [[0.0, 0.0, 200.0], [0.0, 0.0, 30.0], [0.5, 0.0, 30.0], [0.5, 200.0, 30.0]];
    let got = pieces(&line, &[0.0; 4], &[line[1..].to_vec()]);
    assert_eq!(got.iter().map(|p| (p.held, p.points.len())).collect::<Vec<_>>(), [(true, 3), (false, 2)]);
}

/// Between the point it is open from and the cable duct it stays where it is, up to its device it does not.
#[test]
fn a_way_is_open_from_the_cable_duct_on() {
    let line = [[0.0, 0.0, 200.0], [8.0, 0.0, 100.0], [16.0, 0.0, 30.0], [200.0, 0.0, 30.0], [200.0, 100.0, 30.0]];
    let duct = |q: V3| (20.0..=180.0).contains(&q[0]);
    let along = [1.0, 0.0, 0.0];
    assert_eq!(from_ducts(&line[1..], &line, along, &duct), line[2..]);
    assert_eq!(from_ducts(&line[1..4], &line, along, &duct), line[2..4]);
    assert_eq!(from_ducts(&line, &line, along, &duct), line);
    assert!(from_ducts(&line[..3], &line, along, &duct).is_empty());
    // Down to the duct from above, from halfway down.
    let up = [0.0, 0.0, 1.0];
    assert_eq!(from_ducts(&line[1..], &line, up, &duct), [&[[12.0, 0.0, 65.0]], &line[2..]].concat());
}
