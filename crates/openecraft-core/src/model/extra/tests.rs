use super::*;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Holder {
    known: u32,
    #[serde(flatten, skip_serializing_if = "Extra::is_empty")]
    extra: Extra,
}

#[test]
fn unknown_fields_are_kept_and_known_ones_are_not() {
    let plain: Holder = serde_json::from_str(r#"{"known":1}"#).unwrap();
    assert!(plain.extra.is_empty());
    assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"known":1}"#);

    let text = r#"{"known":1,"future":{"a":[1,2.5,"x",null]},"flag":true}"#;
    let held: Holder = serde_json::from_str(text).unwrap();
    assert_eq!(held.known, 1);
    assert_eq!(held.extra.get("flag"), Some(&Value::Bool(true)));
    assert_eq!(held.extra.fields().count(), 2);
    let back: Value = serde_json::from_str(&serde_json::to_string(&held).unwrap()).unwrap();
    assert_eq!(back, serde_json::from_str::<Value>(text).unwrap());
}
