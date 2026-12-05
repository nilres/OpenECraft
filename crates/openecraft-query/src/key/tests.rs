use super::*;

#[test]
fn fnv_matches_the_reference_values() {
    assert_eq!(Fnv::new().finish(), 0xcbf2_9ce4_8422_2325);
    let mut h = Fnv::new();
    h.bytes(b"a");
    assert_eq!(h.finish(), 0xaf63_dc4c_8601_ec8c);
}

#[test]
fn keys_have_golden_values() {
    assert_eq!(Key::new("page_index", &7u64), Key(15_054_277_736_809_158_269));
}

#[test]
fn name_and_argument_both_count() {
    assert_ne!(Key::new("a", &1u64), Key::new("a", &2u64));
    assert_ne!(Key::new("a", &1u64), Key::new("b", &1u64));
    assert_ne!(Key::new("ab", "c"), Key::new("a", "bc"));
    assert_eq!(Key::new("a", &(1u64, String::from("x"))), Key::new("a", &(1u64, String::from("x"))));
}
