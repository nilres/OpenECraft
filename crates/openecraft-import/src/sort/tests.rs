use super::*;

#[test]
fn names_are_sorted_by_their_numbers() {
    let mut names = ["K10", "k2", "K1.10", "K1.9", "K", "K003"];
    names.sort_by_key(|n| natural(n));
    assert_eq!(names, ["K", "K1.9", "K1.10", "k2", "K003", "K10"]);
    assert!(natural("-X01:00") == natural("-x1:0") && natural("100") != natural("1"));
}
