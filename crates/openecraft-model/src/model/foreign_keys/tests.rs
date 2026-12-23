use super::*;

#[test]
fn keys_by_system_and_object() {
    let mut keys = ForeignKeys::default();
    keys.put("eplan", "O17-1", Some(5));
    keys.put("erp", "4711", Some(5));
    assert_eq!(keys.object("eplan", "O17-1"), Some(5));
    assert_eq!(keys.foreign("erp", 5), Some("4711"));
    assert_eq!(keys.foreign("erp", 6), None);
    assert_eq!(keys.systems().collect::<Vec<_>>(), ["eplan", "erp"]);
    assert_eq!(keys.of_system("erp").map(|k| k.foreign).collect::<Vec<_>>(), ["4711"]);
    keys.put("eplan", "O17-1", None);
    assert_eq!(keys.systems().collect::<Vec<_>>(), ["erp"], "an empty system is removed");
}

#[test]
fn changed_keys() {
    let mut a = ForeignKeys::default();
    a.put("eplan", "1", Some(10));
    a.put("eplan", "2", Some(20));
    let mut b = a.clone();
    b.put("eplan", "1", None);
    b.put("eplan", "2", Some(21));
    b.put("erp", "x", Some(30));
    let mut seen = Vec::new();
    a.changed(&b, |s, f, x, y| seen.push((s.to_string(), f.to_string(), x, y)));
    assert_eq!(
        seen,
        [("eplan".into(), "1".into(), Some(10), None), ("eplan".into(), "2".into(), Some(20), Some(21)), ("erp".into(), "x".into(), None, Some(30))]
    );
}

#[test]
fn serialized_as_a_map() {
    let mut keys = ForeignKeys::default();
    keys.put("eplan", "7", Some(3));
    assert_eq!(serde_json::to_value(&keys).unwrap(), serde_json::json!({ "eplan": { "7": 3 } }));
    assert_eq!(serde_json::from_value::<ForeignKeys>(serde_json::json!({ "eplan": { "7": 3 } })).unwrap(), keys);
}

#[test]
fn an_object_with_two_keys_of_a_system_keeps_the_other() {
    // `put` alone does not keep one key per object (a hand-edited or merged file).
    let mut keys = ForeignKeys::default();
    keys.put("erp", "b", Some(5));
    assert_eq!(keys.foreign("erp", 5), Some("b"));
    keys.put("erp", "a", Some(5));
    assert_eq!(keys.foreign("erp", 5), Some("a"), "the first in order");
    keys.put("erp", "a", None);
    assert_eq!(keys.foreign("erp", 5), Some("b"));
    // A key moved to another object leaves the first.
    keys.put("erp", "b", Some(6));
    assert_eq!((keys.foreign("erp", 5), keys.foreign("erp", 6)), (None, Some("b")));
}

/// The index by object answers as a search through the keys of the system did, over a
/// sequence of keys set, moved and taken away, before and after it is built.
#[test]
fn the_index_by_object_answers_as_a_search() {
    let search = |keys: &ForeignKeys, system: &str, object: u64| keys.of_system(system).find(|k| k.object == object).map(|k| k.foreign.to_string());
    let mut keys = ForeignKeys::default();
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for step in 0..4000 {
        let system = ["eplan", "erp"][next(2) as usize];
        let foreign = format!("F{}", next(60));
        let object = (next(5) > 0).then(|| next(40));
        keys.put(system, &foreign, object);
        // The index is built at different times: copies share it until one of them changes.
        let probe = if step % 3 == 0 { keys.clone() } else { ForeignKeys::default() };
        for object in 0..40 {
            for system in ["eplan", "erp"] {
                assert_eq!(keys.foreign(system, object).map(str::to_string), search(&keys, system, object), "step {step}");
            }
        }
        drop(probe);
    }
}

#[test]
fn a_copy_keeps_its_keys_when_the_other_changes() {
    let mut keys = ForeignKeys::default();
    keys.put("erp", "1", Some(10));
    assert_eq!(keys.foreign("erp", 10), Some("1"));
    let copy = keys.clone();
    keys.put("erp", "1", Some(11));
    keys.put("erp", "2", Some(10));
    assert_eq!((copy.foreign("erp", 10), copy.foreign("erp", 11)), (Some("1"), None));
    assert_eq!((keys.foreign("erp", 10), keys.foreign("erp", 11)), (Some("2"), Some("1")));
    assert_ne!(copy, keys);
    let mut back = keys.clone();
    back.put("erp", "1", Some(10));
    back.put("erp", "2", None);
    assert_eq!(back, copy, "equal keys are equal tables, whatever their index");
    // Taking away a key the system lacks changes nothing.
    let before = copy.clone();
    let mut same = copy;
    same.put("erp", "9", None);
    same.put("plm", "9", None);
    assert_eq!(same, before);
}
