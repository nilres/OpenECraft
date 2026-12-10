use super::*;

fn n(text: &str) -> ItemNumber {
    ItemNumber::parse(text).unwrap()
}

#[test]
fn segments_compare_numerically() {
    assert!(n("1.20.9") < n("1.20.10"));
    assert!(n("1.9") < n("1.10.5"));
    assert!(n("1.010") > n("1.9"));
    assert!(n("1.10") < n("1.10.1"), "a number comes before its children");
    assert_ne!(n("1.010").cmp(&n("1.10")), Ordering::Equal, "the order agrees with ==");
    let mut list = [n("2"), n("1.100"), n("1.20"), n("1.3")];
    list.sort();
    assert_eq!(list.iter().map(ToString::to_string).collect::<Vec<_>>(), ["1.3", "1.20", "1.100", "2"]);
}

#[test]
fn digits_before_text() {
    assert!(n("1.2") < n("1.n"));
    assert!(n("A3.9") < n("A3.landscape"));
    assert!(n("1.A") < n("1.H"));
    assert!(n("A3.landscape") < n("A3.portrait"));
}

#[test]
fn text_segments_in_natural_order() {
    // Like the macro library (`natural_cmp`): the numbers in a name by value.
    assert!(n("Motors.Motor 2 kW") < n("Motors.Motor 10 kW"));
    assert!(n("DOL 2.2 kW") < n("DOL 11 kW"), "{:?}", n("DOL 2.2 kW").segments());
    assert!(n("Level 2") < n("Level 10"));
    assert_ne!(n("Level 02").cmp(&n("Level 2")), Ordering::Equal, "the order agrees with ==");
}

#[test]
fn rest_segment_keeps_dots() {
    let p = ItemNumber::parse_with_rest("10.20.SIE.3RT2016.1AP01", 2).unwrap();
    assert_eq!(p.segments(), ["10", "20", "SIE.3RT2016.1AP01"]);
    assert_eq!(p.to_string(), "10.20.SIE.3RT2016.1AP01");
    assert_eq!(ItemNumber::parse_with_rest("10.20", 2).unwrap().len(), 2);
    let m = ItemNumber::from_segments(["Motors", "Star-delta 1.5 kW"]).unwrap();
    assert_eq!(m.len(), 2);
}

#[test]
fn parse_refuses_empty_segment() {
    for bad in ["", " ", "1..2", ".1", "1."] {
        assert_eq!(ItemNumber::parse(bad), None, "{bad:?}");
    }
    assert_eq!(ItemNumber::from_segments(Vec::<String>::new()), None);
    assert_eq!(n(" 1.2 ").to_string(), "1.2");
}

#[test]
fn parent_and_prefix() {
    let x = n("1.10.20.10.2.0.1.A");
    assert_eq!(x.prefix(3), n("1.10.20"));
    assert_eq!(x.prefix(20), x);
    assert_eq!(x.parent(), Some(n("1.10.20.10.2.0.1")));
    assert_eq!(n("1").parent(), None);
    assert!(x.starts_with(&n("1.10")));
    assert!(!x.starts_with(&n("1.1")));
    assert!(!n("1.10").starts_with(&x));
}

#[test]
fn next_child_steps_by_ten() {
    let parent = n("1.10");
    assert_eq!(parent.next_child(10, []), n("1.10.10"));
    let taken = [n("1.10.10"), n("1.10.20"), n("1.10.25.5"), n("1.20.90"), n("1.10.n")];
    assert_eq!(parent.next_child(10, &taken), n("1.10.30"));
    assert_eq!(parent.next_child(10, &[n("1.10.3")]), n("1.10.10"));
    assert_eq!(parent.next_child(1, &[n("1.10.3")]), n("1.10.4"));
}
