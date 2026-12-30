use super::*;

#[test]
fn a_place_in_front_of_a_title_is_split_off() {
    assert_eq!(split_place("S1 Control"), Some(("S1", "Control")));
    assert_eq!(split_place("S1.2  Control box"), Some(("S1.2", "Control box")));
    assert_eq!(split_place("Main drive"), None);
    assert!(is_number("12") && is_number("1.2") && is_number("12a") && !is_number("12ab") && !is_number("a"));
}
