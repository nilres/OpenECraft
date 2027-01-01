use super::*;
use std::collections::HashSet;

#[test]
fn the_lowest_number_stands_for_a_set() {
    let mut g = Groups::new(4);
    g.join(3, 1);
    g.join(2, 3);
    assert_eq!([0, 1, 2, 3].map(|i| g.find(i)), [0, 1, 1, 1]);
    assert_eq!((g.add(), g.root(4)), (4, 4));
}

#[test]
fn sets_come_in_the_order_their_things_were_named_in() {
    let mut u: Union<&str> = Union::default();
    u.root("c");
    u.join("b", "a");
    u.join("d", "c");
    assert_eq!(u.sets(), [vec!["c", "d"], vec!["b", "a"]]);
    assert_eq!((u.find(&"d"), u.find(&"x"), u.knows(&"x")), (Some(0), None, false));
}

#[test]
fn the_first_of_a_group_stands_for_it() {
    let n = 60;
    let mut groups = Groups::new(n);
    // The group of each thing, told by looking at all of them.
    let mut of: Vec<usize> = (0..n).collect();
    let mut k = 7;
    for _ in 0..45 {
        k = (k * 31 + 17) % 3600;
        let (a, b) = (k / 60, k % 60);
        groups.join(a, b);
        let (x, y) = (of[a].min(of[b]), of[a].max(of[b]));
        of.iter_mut().filter(|o| **o == y).for_each(|o| *o = x);
        assert_eq!((0..n).map(|k| groups.find(k)).collect::<Vec<_>>(), of);
    }
    assert!(of.iter().collect::<HashSet<_>>().len() < n / 2);
}
