use super::*;

#[test]
fn conversion_steps_of_older_versions_are_read_as_expressions() {
    let old = serde_json::json!({
        "name": "ERP",
        "key": { "column": "Kennzeichen", "convert": "trim|upper" },
        "id": { "column": "Materialnr", "convert": "upper(value)" },
        "fields": [{ "field": "part", "column": "Artikel", "convert": "lower" }, { "field": "description", "column": "Text" }]
    });
    let s: ImportScheme = serde_json::from_value(old).unwrap();
    assert_eq!(s.key.convert, "upper(trim(value))");
    assert_eq!(s.id.convert, "upper(value)", "an expression stays as it is");
    assert_eq!(s.fields[0].from.convert, "lower(value)", "also in a field, whose column is flattened");
    assert_eq!(s.fields[1].from.convert, "");
    let again: ImportScheme = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(again, s, "written as the expression");
    let unknown: ColumnMap = serde_json::from_value(serde_json::json!({ "column": "A", "convert": "reverse" })).unwrap();
    assert_eq!(unknown.convert, "reverse", "a step it does not know stays, the check reports it");
}
