use super::*;
use openecraft_parts::areas::KEPT;

#[test]
fn every_field_a_comparison_shows_has_a_name() {
    // Of the record, never shown, or a reference only a parts XML of another program has.
    let unnamed = ["accessory_list", "source_data", "revision", "modified", "portal_id", "eplan_macro", "eplan_choices", "accessory_mount"];
    for field in Area::ALL.iter().flat_map(|a| a.fields()).chain(KEPT).filter(|f| !unnamed.contains(f)) {
        assert_ne!(field_title(field), *field, "{field}");
    }
}

#[test]
fn values_are_short_texts() {
    use serde_json::json;
    let parts = [Part { weight: 0.3, ..Default::default() }];
    assert_eq!(value_text(&serde_json::to_value(&parts[0]).unwrap()["weight"]), "0.3");
    assert_eq!(value_text(&json!(["A", "B"])), "A, B");
    assert_eq!(value_text(&json!([{ "x": 1 }, { "x": 2 }])), "2");
    assert_eq!(value_text(&json!({ "de": "Schütz", "fr": "" })), "de: Schütz");
    assert_eq!(value_text(&Value::Null), "");
}
