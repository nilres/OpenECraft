use super::*;
use std::collections::BTreeSet;

#[test]
fn a_new_id_is_a_uuid_of_version_7_with_the_time_now() {
    let before = system_ms();
    let id = v7();
    let after = system_ms();
    assert!(is_v7(&id), "{id}");
    let ms = millis(&id).unwrap();
    assert!(before <= ms && ms <= after, "{ms} not in {before}..={after}");
}

#[test]
fn ids_are_unique_and_follow_the_time() {
    let ids: Vec<String> = (0..10_000).map(|_| v7()).collect();
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
    assert!(ids.windows(2).all(|w| millis(&w[0]) <= millis(&w[1])));
}

#[test]
fn the_fields_are_where_rfc_9562_puts_them() {
    let id = format_v7(0x0123_4567_89ab, u64::MAX, u64::MAX);
    assert_eq!(id, "01234567-89ab-7fff-bfff-ffffffffffff");
    assert_eq!(millis(&id), Some(0x0123_4567_89ab));
    assert_eq!(format_v7(0, 0, 0), "00000000-0000-7000-8000-000000000000");
    for no in ["", "01234567-89ab-4fff-bfff-ffffffffffff", "01234567-89ab-7fff-cfff-ffffffffffff", "01234567-89AB-7fff-bfff-ffffffffffff", "0123456789ab7fffbfffffffffffffff"] {
        assert!(!is_v7(no), "{no}");
    }
}

#[test]
fn without_a_source_the_system_clock_and_distinct_random_numbers_are_used() {
    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(now_ms() >= before.saturating_sub(1000));
    assert_ne!(random(), random(), "never the same twice in a run");
}
