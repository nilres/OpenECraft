use super::*;
use crate::geom::dist_to_segment;

/// No table lies on another or on a segment, and no two segments of the tree cross or touch but at a common node.
pub(in crate::nailboard) fn clear(bundle: &Bundle, branches: &[Branch], n: f32) {
    let pl = place(bundle, branches, n);
    let boxes: Vec<(P, P)> = branches.iter().zip(&pl.tables).map(|(b, (t, _))| (*t, p(t.x + table_size(b).0, t.y + table_size(b).1))).collect();
    let tree: Vec<&Segment> = bundle.segments.iter().filter(|s| !s.loops).collect();
    for (i, (a, b)) in boxes.iter().enumerate() {
        assert!(!boxes[..i].iter().any(|(c, d)| a.x < d.x && c.x < b.x && a.y < d.y && c.y < b.y), "{}", branches[i].device);
        assert!(!tree.iter().any(|s| crosses(pl.nodes[s.start], pl.nodes[s.end], *a, *b)), "{}", branches[i].device);
    }
    let side = |a: P, b: P, c: P| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    for (i, s) in tree.iter().enumerate() {
        for o in tree[..i].iter().filter(|o| ![o.start, o.end].contains(&s.start) && ![o.start, o.end].contains(&s.end)) {
            let (a, b, c, d) = (pl.nodes[s.start], pl.nodes[s.end], pl.nodes[o.start], pl.nodes[o.end]);
            let crossing = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
            // Two on one line, as those of a chain, are apart where no end of one is on the other.
            let gap = [dist_to_segment(a, c, d), dist_to_segment(b, c, d), dist_to_segment(c, a, b), dist_to_segment(d, a, b)].into_iter().fold(f32::MAX, f32::min);
            assert!(!crossing && gap > 0.1, "{} and {}", s.name, o.name);
        }
    }
}

fn node(name: &str, connector: Option<&str>) -> harness::topology::Node {
    harness::topology::Node { id: 0, name: name.into(), pos: [0.0; 3], connectors: connector.into_iter().map(str::to_string).collect(), bend_radius: 0.0 }
}

fn segment(start: usize, end: usize, length: f32) -> harness::topology::Segment {
    harness::topology::Segment { id: 0, name: format!("S{end}"), start, end, closed: false, points: Vec::new(), physical: length, length, wires: Vec::new(), diameter: 4.0 }
}

/// A bundle of `n` nodes, each hanging on a node before it, with short and long segments in turn.
fn tree(n: usize, up: impl Fn(usize) -> usize) -> (Bundle, Vec<Branch>) {
    let names: Vec<String> = (0..n).map(|i| format!("-X{i}")).collect();
    let nodes: Vec<_> = (0..n).map(|i| node(&format!("N{i}"), (i % 2 == 1).then_some(names[i].as_str()))).collect();
    let segments: Vec<_> = (1..n).map(|i| segment(up(i), i, if i % 3 == 0 { 40.0 } else { 350.0 })).collect();
    let wires: Vec<HarnessWire> = (3..n)
        .step_by(2)
        .map(|i| HarnessWire { from: (names[1].clone(), i.to_string()), to: (names[i].clone(), "1".into()), ..Default::default() })
        .collect();
    of(&Harness::default(), &Topology { source: harness::topology::Source::Stored, nodes, segments, routes: Vec::new(), skipped: Vec::new() }, &wires)
}

#[test]
fn a_tree_of_any_shape_stays_apart() {
    for (b, branches) in [tree(12, |i| i / 2), tree(16, |i| (i * 7) % i.max(1)), tree(10, |i| i - 1), tree(14, |i| i.saturating_sub(3))] {
        let (_, n) = sheet(&b, &branches);
        assert_eq!(b.segments.len(), b.nodes.len() - 1);
        clear(&b, &branches, n);
    }
}

#[test]
fn a_short_segment_is_drawn_longer_with_a_note() {
    let (b, branches) = tree(6, |i| i / 2);
    let short = b.segments.iter().find(|s| s.length == 40.0).unwrap();
    assert_eq!(drawn(short, 20.0), MIN_SEGMENT);
    assert!(notes(&b, &branches, 20.0).iter().any(|t| t.starts_with("//")));
    assert!(notes(&b, &branches, 1.0).is_empty());
}

#[test]
fn a_large_bundle_gets_a_larger_sheet() {
    let (b, branches) = tree(60, |i| i / 3);
    let ((w, _), n) = sheet(&b, &branches);
    assert!(w > SHEETS[0].0, "1:{n}");
    clear(&b, &branches, n);
}

#[test]
fn a_line_passes_a_rectangle() {
    let (lo, hi) = (p(0.0, 0.0), p(10.0, 10.0));
    assert!(crosses(p(-5.0, 5.0), p(15.0, 5.0), lo, hi));
    assert!(crosses(p(5.0, 5.0), p(6.0, 6.0), lo, hi));
    assert!(!crosses(p(-5.0, 5.0), p(-1.0, 5.0), lo, hi));
    assert!(!crosses(p(-5.0, 12.0), p(15.0, 12.0), lo, hi));
}
