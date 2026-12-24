use super::*;

/// The edges by their number, between two nodes with a length.
fn ways(nodes: usize, list: &[(usize, usize, u64)], start: usize, stop: Option<usize>) -> Reached<u64, usize> {
    let edges = |n: usize| {
        let of = list.iter().enumerate();
        of.filter_map(move |(by, &(a, b, length))| (a == n || b == n).then_some(Edge { to: if a == n { b } else { a }, length, by })).collect::<Vec<_>>().into_iter()
    };
    reach(nodes, &[(start, 0)], stop, edges, |new, old| new < old)
}

#[test]
fn the_shortest_way_is_found_and_what_is_cut_off_is_not_reached() {
    let r = ways(5, &[(0, 1, 10), (1, 2, 10), (0, 2, 25), (3, 4, 1)], 0, None);
    assert_eq!(r.length, [0, 10, 20, u64::MAX, u64::MAX]);
    assert_eq!(r.before, [None, Some((0, 0)), Some((1, 1)), None, None]);
}

#[test]
fn of_two_equal_ways_the_caller_chooses_in_whatever_order_they_are_found() {
    // Through node 1 or 2, both 20 long: by the last edge, 1 or 3.
    let r = ways(4, &[(0, 1, 5), (2, 3, 10), (0, 2, 10), (1, 3, 15)], 0, Some(3));
    assert_eq!(r.before[3], Some((2, 1)), "found last");
    let r = ways(4, &[(0, 1, 5), (1, 3, 15), (0, 2, 10), (2, 3, 10)], 0, Some(3));
    assert_eq!(r.before[3], Some((1, 1)), "found first");
}

#[test]
fn a_way_that_is_too_long_to_count_is_no_way() {
    let r = ways(3, &[(0, 1, u64::MAX), (1, 2, 5)], 0, None);
    assert_eq!(r.before[2], None);
}
