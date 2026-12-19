use super::*;

fn sorted(items: &[(&str, &str)]) -> Vec<String> {
    let mut v: Vec<(String, String)> = items.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
    sort(&mut v, |t| t.0.clone(), |t| &t.1, |a, b| natural_cmp(&a.1, &b.1));
    v.into_iter().map(|t| t.1).collect()
}

#[test]
fn keyed_items_go_by_key_and_the_others_by_designation_among_them() {
    assert_eq!(sorted(&[("", "1"), ("", "PE"), ("", "2")]), ["1", "2", "PE"]);
    assert_eq!(sorted(&[("V", "3"), ("F", "1"), ("k", "2")]), ["1", "3", "2"]);
    // As `manual_rank` ranks a designation an order does not list: after the one of its kind
    // that comes last by designation before it, else before the first of its kind.
    assert_eq!(sorted(&[("V", "3"), ("F", "1"), ("", "4"), ("", "0"), ("", "PE")]), ["0", "1", "3", "4", "PE"]);
}

#[test]
fn a_move_changes_the_moved_keys_alone() {
    let keys: Vec<String> = ["F", "V", "k"].map(String::from).to_vec();
    // `k` moved to the front.
    let new = keys_after_move(&[keys[2].clone(), keys[0].clone(), keys[1].clone()], &[true, false, false]);
    assert_eq!(new[1..], keys[..2]);
    assert!(new[0] < new[1]);
}

#[test]
fn a_move_keys_the_items_without_a_key_where_they_are_and_rekeys_a_broken_list() {
    let new = keys_after_move(&["F".into(), String::new(), "V".into()], &[false, false, false]);
    assert_eq!((new[0].as_str(), new[2].as_str()), ("F", "V"));
    assert!("F" < new[1].as_str() && new[1].as_str() < "V");
    let new = keys_after_move(&["V".into(), "F".into()], &[false, false]);
    assert_eq!(new, sort_key::spread(2));
}
