use super::*;

fn drawn(connection: usize, net: usize, way: &[Key]) -> Drawn {
    Drawn { connection, net, way: way.to_vec() }
}

fn kept(ways: Vec<Drawn>, pins: &[(Key, usize)]) -> Vec<usize> {
    let pins = pins.iter().map(|&(q, net)| (q, BTreeSet::from([net]))).collect();
    without_contact(ways, &pins).iter().map(|d| d.connection).collect()
}

#[test]
fn ways_of_two_nets_may_cross_but_not_touch() {
    let level = || drawn(0, 0, &[(0, 500), (1000, 500)]);
    assert_eq!(kept(vec![level(), drawn(1, 1, &[(500, 0), (500, 1000)])], &[]), [0, 1]);
    // It ends on the other one, or has its corner there: the program would join them.
    assert_eq!(kept(vec![level(), drawn(1, 1, &[(500, 500), (500, 1000)])], &[]), [1]);
    assert_eq!(kept(vec![level(), drawn(1, 0, &[(500, 500), (500, 1000)])], &[]), [0, 1]);
    // A connection point of another net on the way.
    assert_eq!(kept(vec![level()], &[((300, 500), 1)]), Vec::<usize>::new());
    assert_eq!(kept(vec![level()], &[((300, 500), 0)]), [0]);
}

#[test]
fn a_common_piece_is_one_wire_with_what_all_have_in_common() {
    let connection = |id: &str, color: &str, number: &str| Connection { id: id.into(), color: color.into(), cross_section: "1,5".into(), number: number.into(), ..Default::default() };
    let all = [connection("a", "BK", "1"), connection("b", "RD", "2")];
    let ways = [drawn(0, 0, &[(0, 0), (1000, 0), (2000, 0)]), drawn(1, 0, &[(0, 0), (1000, 0), (1000, 1000)])];
    let (wires, junctions) = wires(&ways, &all, &HashSet::from([(0, 0), (2000, 0), (1000, 1000)]));
    let shown: Vec<_> = wires.iter().map(|w| (w.points[1], w.color.as_str(), w.cross_section.as_str(), w.number.as_str(), w.connection.as_str())).collect();
    assert_eq!(shown, [((10.0, 0.0), "", "1,5", "", ""), ((20.0, 0.0), "BK", "1,5", "1", "a"), ((10.0, 10.0), "RD", "1,5", "2", "b")]);
    assert_eq!(junctions, [(10.0, 0.0)]);
}
