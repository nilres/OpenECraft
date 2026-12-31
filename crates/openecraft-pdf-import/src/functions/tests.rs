use super::*;

fn of(names: &[&str]) -> Option<Named> {
    named(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
}

#[test]
fn the_numbers_of_the_connections_tell_a_contact() {
    assert_eq!(of(&["A1", "A2"]), Some(Named::Coil));
    assert_eq!(of(&["14", "13"]), Some(Named::Contact(ContactKind::No)));
    assert_eq!(of(&["21", "22"]), Some(Named::Contact(ContactKind::Nc)));
    assert_eq!(of(&["11", "12", "14"]), Some(Named::Contact(ContactKind::Changeover)));
    assert_eq!(of(&["95", "96"]), Some(Named::Contact(ContactKind::Nc)));
    assert_eq!(of(&["1/L1", "2/T1"]), Some(Named::Poles));
}

#[test]
fn what_the_numbers_do_not_say_stays_open() {
    for names in [&["13", "24"][..], &["15", "16"], &["13", ""], &["2", "3"], &["U1", "V1"], &[]] {
        assert_eq!(of(names), None, "{names:?}");
    }
}
