use super::*;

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
    u.join(&"d", &"c");
    assert_eq!(u.sets(), [vec!["c", "d"], vec!["b", "a"]]);
    assert_eq!((u.find(&"d"), u.find(&"x"), u.knows(&"x")), (Some(0), None, false));
}
