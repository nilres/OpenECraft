use super::*;
use crate::page::Stroke;

fn path(segments: Vec<Segment>, color: Rgb) -> Path {
    Path { segments, stroke: Some(Stroke { color, width: 0.25, dash: Vec::new() }), ..Path::default() }
}

/// Level lines at y = 10, each from and to, held by a line down from the first and the last end.
fn row(lines: &[(f64, f64)]) -> Vec<Path> {
    let mut all: Vec<Path> = lines.iter().map(|l| path(vec![Segment::Line([l.0, 10.0], [l.1, 10.0])], [0; 3])).collect();
    let ends = [lines[0].0, lines[lines.len() - 1].1];
    all.extend(ends.map(|x| path(vec![Segment::Line([x, 10.0], [x, 40.0])], [0; 3])));
    all
}

fn wiring(all: &[Path]) -> Wiring {
    let paths: Vec<(usize, &Path)> = all.iter().enumerate().collect();
    recognise(&paths, &[], &BTreeSet::from([250]), &HashSet::new())
}

/// How many level wires there are, how many are dashed, and what is reported as open.
fn level(all: &[Path]) -> (usize, usize, usize) {
    let w = wiring(all);
    let level: Vec<&Wire> = w.wires.iter().filter(|w| w.a[1] == w.b[1]).collect();
    (level.len(), level.iter().filter(|w| w.dashed).count(), w.findings.iter().filter(|f| f.text.starts_with("Pieces of lines")).count())
}

#[test]
fn conductors_in_a_row_with_small_gaps_stay_apart() {
    // As long as each other, a hair apart and as wide apart as dashes are.
    for gap in [0.2, 1.4] {
        let all = row(&[(10.0, 20.0), (20.0 + gap, 30.0 + gap), (30.0 + 2.0 * gap, 40.0 + 2.0 * gap)]);
        assert_eq!(level(&all), (3, 0, 2), "{gap}");
        let w = wiring(&all);
        let net = |x: f64| w.wires.iter().position(|w| w.a[1] == w.b[1] && w.a[0] <= x && x <= w.b[0]).map(|k| w.net_of[k]);
        assert_ne!(net(15.0), net(35.0 + 2.0 * gap));
    }
}

#[test]
fn short_dashes_do_not_join_the_conductors_at_their_ends() {
    let (count, dashed, open) = level(&row(&[(10.0, 30.0), (31.0, 33.0), (34.0, 36.0), (37.0, 39.0), (40.0, 60.0)]));
    assert_eq!((count, dashed, open), (3, 1, 2));
}

#[test]
fn unequal_gaps_make_no_dashed_line() {
    assert_eq!(level(&row(&[(10.0, 13.0), (13.3, 16.3), (17.8, 20.8), (21.1, 24.1)])), (4, 0, 3));
}

#[test]
fn a_box_or_another_color_in_a_row_is_no_gap() {
    let lines = [(10.0, 13.0), (14.2, 17.2), (18.4, 21.4)];
    let mut all = row(&lines);
    // Terminals drawn as squares.
    for x in [13.0, 17.2] {
        let c = [[x, 9.4], [x + 1.2, 9.4], [x + 1.2, 10.6], [x, 10.6], [x, 9.4]];
        all.push(path(c.windows(2).map(|w| Segment::Line(w[0], w[1])).collect(), [0; 3]));
    }
    assert_eq!(level(&all).1, 0);
    let mut all = row(&lines);
    all[1] = path(all[1].segments.clone(), [255, 0, 0]);
    assert_eq!(level(&all).1, 0);
}

#[test]
fn a_gap_filled_by_a_line_a_trace_beside_is_not_reported() {
    let mut all = row(&[(10.0, 20.0), (21.2, 31.2), (32.4, 42.4)]);
    all.extend([20.0, 31.2].map(|x| path(vec![Segment::Line([x, 10.02], [x + 1.2, 10.02])], [0; 3])));
    assert_eq!(level(&all), (5, 0, 0));
    let w = wiring(&all);
    assert!(w.net_of.iter().all(|n| *n == w.net_of[0]));
}

#[test]
fn a_dashed_conductor_is_one() {
    let dashes: Vec<(f64, f64)> = (0..12).map(|k| (10.0 + 3.0 * f64::from(k), 12.0 + 3.0 * f64::from(k))).collect();
    assert_eq!(level(&row(&dashes)), (1, 1, 0));
    // The last dash is cut off, the first is a short solid part.
    let mut cut = dashes.clone();
    cut[0].0 = 7.0;
    cut[11].1 -= 1.2;
    assert_eq!(level(&row(&cut)), (1, 1, 0));
}

#[test]
fn the_first_of_a_group_stands_for_it() {
    let n = 60;
    let mut union = Union::new(n);
    // The group of each thing, told by looking at all of them.
    let mut of: Vec<usize> = (0..n).collect();
    let mut k = 7;
    for _ in 0..45 {
        k = (k * 31 + 17) % 3600;
        let (a, b) = (k / 60, k % 60);
        union.join(a, b);
        let (x, y) = (of[a].min(of[b]), of[a].max(of[b]));
        of.iter_mut().filter(|o| **o == y).for_each(|o| *o = x);
        assert_eq!((0..n).map(|k| union.find(k)).collect::<Vec<_>>(), of);
    }
    assert!(of.iter().collect::<HashSet<_>>().len() < n / 2);
}
