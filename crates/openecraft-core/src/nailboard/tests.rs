use super::*;
use crate::model::harness::{Fixing, Node, Place, Protection, Segment};
use crate::sample::demo_project;

fn wire(n: &str, a: &str, b: &str, length: f32) -> HarnessWire {
    HarnessWire {
        number: n.into(),
        from: (a.into(), "1".into()),
        to: (b.into(), n.into()),
        color: "BK".into(),
        cross_section: "0.75 mm²".into(),
        length,
        routed: length > 0.0,
        target: None,
        ..Default::default()
    }
}

#[test]
fn branch_lengths_fit_the_wire_lengths() {
    // A–B 1000, A–C 700, B–C 900: a = 400, b = 600, c = 300.
    let b = branch_lengths(3, &[(0, 1, 1000.0), (0, 2, 700.0), (1, 2, 900.0)]);
    let v: Vec<f32> = b.iter().map(|x| x.0).collect();
    assert!((v[0] - 400.0).abs() < 1.0 && (v[1] - 600.0).abs() < 1.0 && (v[2] - 300.0).abs() < 1.0, "{v:?}");
    assert!(b.iter().all(|x| !x.1));
    let two = branch_lengths(2, &[(0, 1, 800.0)]);
    assert!((two[0].0 + two[1].0 - 800.0).abs() < 1.0);
    let unknown = branch_lengths(2, &[(0, 1, 0.0)]);
    assert_eq!(unknown, vec![(DEFAULT_BRANCH, true), (DEFAULT_BRANCH, true)]);
}

#[test]
fn branches_carry_their_pins_and_bundle() {
    let nb = from_wires("-WH9", "Test", "", &[wire("1", "-X1", "-S1", 900.0), wire("2", "-X1", "-S2", 1100.0), wire("3", "-X1", "-S2", 1100.0)]);
    assert_eq!(nb.wires, 3);
    let devices: Vec<&str> = nb.branches.iter().map(|b| b.device.as_str()).collect();
    assert_eq!(devices, ["-S1", "-S2", "-X1"]);
    let x1 = &nb.branches[2];
    assert_eq!(x1.pins.len(), 3);
    assert_eq!(x1.pins[0][4], "-S1:1");
    assert!(x1.diameter > nb.branches[0].diameter, "the shared branch is thicker");
    let angles: std::collections::BTreeSet<i32> = nb.branches.iter().map(|b| b.angle as i32).collect();
    assert_eq!(angles.len(), 3, "spread around the node");
}

#[test]
fn the_scale_fits_the_board_on_the_sheet() {
    let small = from_wires("-W", "", "", &[wire("1", "-A", "-B", 200.0)]);
    let big = from_wires("-W", "", "", &[wire("1", "-A", "-B", 20000.0)]);
    assert!(scale(&small) <= 2.0);
    let n = scale(&big);
    assert!((50.0..=100.0).contains(&n), "{n}");
    let (lo, hi) = extent(&big, n);
    assert!(hi.x - lo.x <= SHEET.0);
}

#[test]
fn the_demo_harness_draws_as_svg() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let nb = layout(&prj, &an, "-WH1").unwrap();
    assert!(nb.branches.len() >= 2);
    assert_eq!(nb.description, "Door harness +CAB1");
    let svg = svg(&nb);
    assert!(svg.starts_with("<svg") && svg.contains("-WH1"));
    for b in &nb.branches {
        assert!(svg.contains(&b.device));
    }
    assert!(layout(&prj, &an, "-WH99").is_none());
}

#[test]
fn short_branches_are_drawn_longer_and_long_and_short_alternate() {
    let nb = from_wires("-W", "", "", &[wire("1", "-A", "-B", 3000.0), wire("2", "-A", "-C", 1600.0), wire("3", "-A", "-D", 1550.0), wire("4", "-B", "-C", 1600.0)]);
    let n = scale(&nb);
    let shortest = nb.branches.iter().map(|b| b.length).fold(f32::MAX, f32::min);
    assert!(shortest / n < MIN_DRAWN);
    assert!(nb.branches.iter().all(|b| drawn(b, n) >= MIN_DRAWN));
    // The two longest branches are not neighbours.
    let mut order: Vec<&Branch> = nb.branches.iter().collect();
    order.sort_by(|a, b| b.angle.total_cmp(&a.angle));
    let longest: Vec<usize> = {
        let mut idx: Vec<usize> = (0..order.len()).collect();
        idx.sort_by(|a, b| order[*b].length.total_cmp(&order[*a].length));
        idx[..2].to_vec()
    };
    let gap = (longest[0] as i32 - longest[1] as i32).unsigned_abs() as usize;
    assert!(gap != 1 && gap != order.len() - 1, "{longest:?}");
}

#[test]
fn tables_do_not_overlap() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let nb = layout(&prj, &an, "-WH1").unwrap();
    let n = scale(&nb);
    let pl = placement(&nb, n);
    for i in 0..pl.len() {
        for j in 0..i {
            let ((wi, hi), (wj, hj)) = (table_size(&nb.branches[i]), table_size(&nb.branches[j]));
            let (a, b) = (pl[i].1, pl[j].1);
            let overlap = a.x < b.x + wj && b.x < a.x + wi && a.y < b.y + hj && b.y < a.y + hi;
            assert!(!overlap, "{} and {}", nb.branches[i].device, nb.branches[j].device);
        }
    }
}

/// The demo harness with a topology of its own: the trunk `T` from `A` to `B`, the connectors in turn on a branch of `A`
/// and of `B`, 300 mm long.
fn branched() -> (Project, usize) {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let devices: Vec<String> = layout(&prj, &an, "-WH1").unwrap().branches.iter().map(|b| b.device.clone()).collect();
    let at = prj.harnesses.iter().position(|h| h.tag == "-WH1").unwrap();
    let node = |name: &str, x: f32, connectors: Vec<&str>| Node { name: name.into(), pos: [x, 0.0, 0.0], connectors: connectors.into_iter().map(Into::into).collect(), ..Default::default() };
    let segment = |name: &str, a: &str, b: &str, length: f32| Segment { name: name.into(), start: Place::Name(a.into()), end: Place::Name(b.into()), length, ..Default::default() };
    let h = &mut prj.harnesses[at];
    h.nodes = vec![node("A", 0.0, vec![]), node("B", 800.0, vec![])];
    h.segments = vec![segment("T", "A", "B", 800.0)];
    for (i, d) in devices.iter().enumerate() {
        let name = format!("C{i}");
        h.nodes.push(node(&name, 100.0 * i as f32, vec![d]));
        h.segments.push(segment(&format!("S{i}"), if i % 2 == 0 { "A" } else { "B" }, &name, 300.0));
    }
    h.protections = vec![Protection { name: "P1".into(), segment: Place::Name("T".into()), start: 0.25, end: 0.75, ..Default::default() }];
    h.fixings = vec![Fixing { name: "F1".into(), segment: Place::Name("T".into()), location: 0.1, ..Default::default() }];
    (prj, devices.len())
}

fn board(prj: &Project) -> Nailboard {
    layout(prj, &Analysis::build(prj), "-WH1").unwrap()
}

#[test]
fn a_stored_topology_is_drawn_with_its_branches_and_lengths() {
    let (prj, connectors) = branched();
    let nb = board(&prj);
    let b = nb.bundle.as_ref().expect("follows the topology");
    assert_eq!(b.segments.len(), connectors + 1);
    assert_eq!(b.roots.len(), 1);
    let trunk = b.segments.iter().find(|s| s.name == "T").unwrap();
    assert_eq!((trunk.length, trunk.loops), (800.0, false));
    assert!(b.segments.iter().filter(|s| s.name != "T").all(|s| s.length == 300.0));
    // The protection and the clip stay at their place along the segment, from whichever end it is drawn.
    let turned = b.nodes[trunk.start] == "B";
    assert_eq!(trunk.protections, [("P1".to_string(), 0.25, 0.75)]);
    assert!((trunk.fixings[0].1 - if turned { 0.9 } else { 0.1 }).abs() < 1e-4);
    assert!(b.list[0].starts_with("P1: ") && b.list[0].ends_with(" 400 mm"), "{:?}", b.list);
    // The way to a connector: its branch, with the trunk for those on the other side.
    assert!(nb.branches.iter().all(|c| c.length == 300.0 || c.length == 1100.0));
    assert!(nb.branches.iter().any(|c| c.length == 1100.0));
    let svg = svg(&nb);
    for text in ["T 800 mm", "S0 300 mm", "P1", "F1"] {
        assert!(svg.contains(text), "{text}");
    }
}

#[test]
fn a_harness_without_a_topology_stays_a_star() {
    let prj = demo_project();
    assert!(prj.harnesses.iter().any(|h| h.tag == "-WH1" && h.nodes.is_empty()));
    let nb = board(&prj);
    assert!(nb.bundle.is_none());
    assert_eq!(sheet(&nb).0, SHEET);
}

#[test]
fn no_segments_cross_and_everything_is_on_the_sheet() {
    let (prj, _) = branched();
    let nb = board(&prj);
    let b = nb.bundle.as_ref().unwrap();
    let ((w, h), n) = sheet(&nb);
    bundle::tests::clear(b, &nb.branches, n);
    let mut ends = Vec::new();
    draw(&mut Points(&mut ends), &nb);
    assert!(ends.iter().all(|q| q.x >= 0.0 && q.y >= 0.0 && q.x <= w && q.y <= h));
}

#[test]
fn a_loop_and_a_connector_without_a_node_are_named() {
    let (mut prj, _) = branched();
    let h = prj.harnesses.iter_mut().find(|h| h.tag == "-WH1").unwrap();
    h.segments.push(Segment { name: "L".into(), start: Place::Name("C0".into()), end: Place::Name("C1".into()), length: 500.0, ..Default::default() });
    let last = h.nodes.last_mut().unwrap();
    let gone = last.connectors.pop().unwrap().to_string();
    let nb = board(&prj);
    let b = nb.bundle.as_ref().unwrap();
    assert_eq!(b.segments.iter().filter(|s| s.loops).count(), 1);
    assert_eq!(b.at.iter().filter(|at| at.is_none()).count(), 1);
    let svg = svg(&nb);
    assert!(svg.contains("- - closes a loop, not to scale"));
    assert!(svg.contains(&format!("Without a node: {gone}")), "{gone}");
}

/// Keeps the points of the lines drawn.
struct Points<'a>(&'a mut Vec<P>);

impl Draw for Points<'_> {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.0.extend([a, b]);
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, _: Ink, _: bool) {
        self.0.extend(pts);
    }
    fn circle(&mut self, c: P, _: f32, _: f32, _: Ink, _: bool) {
        self.0.push(c);
    }
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
}
