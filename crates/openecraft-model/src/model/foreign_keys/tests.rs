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
