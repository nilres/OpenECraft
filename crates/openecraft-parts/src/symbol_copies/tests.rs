use super::*;
use crate::{merge::merge_imported, variant, FunctionTemplate, PartsDb};
use serde_json::json;

fn copy(key: &str, name: &str) -> Shared<Value> {
    json!({ "symbol": { "key": key, "name": name, "pins": [{ "label": "1" }] }, "copied_from": { "key": "user:x", "name": "X", "date": "2026-12-29" } }).into()
}

fn part(symbol: &str) -> Part {
    Part { number: "P.1".into(), functions: vec![FunctionTemplate { pins: "1".into(), symbol: symbol.into(), ..Default::default() }], ..Default::default() }
}

#[test]
fn copies_go_through_json_and_a_part_without_them_is_written_as_before() {
    let mut p = part("user:x");
    assert!(!serde_json::to_string(&p).unwrap().contains("symbols"));
    // One a later version writes as a reference stays as it is.
    let stored: Shared<Value> = json!({ "symbol": { "key": "user:y" }, "stored": { "id": 7 } }).into();
    p.symbols = vec![copy("user:x", "X"), stored.clone()];
    let text = serde_json::to_string(&PartsDb::new(vec![p.clone()])).unwrap();
    let read: PartsDb = serde_json::from_str(&text).unwrap();
    assert_eq!(read.get("P.1").unwrap(), &p);
    assert_eq!(list(&p)[0], Copied { key: "user:x", name: "X", from_key: "user:x", from_name: "X", date: "2026-12-29" });
    assert_eq!((list(&p).len(), list(&p)[1].from_key), (2, ""));
}

#[test]
fn broken_entries_do_not_keep_the_part_from_being_read() {
    let p: Part = serde_json::from_value(json!({ "number": "P.1", "symbols": [null, 7, "x", {}, { "symbol": 3, "copied_from": [] }, { "symbol": { "key": "user:x" }, "copied_from": 5 }] })).unwrap();
    assert_eq!(p.symbols.len(), 6);
    assert_eq!(list(&p).iter().map(|c| (c.key, c.from_key)).collect::<Vec<_>>(), [("user:x", "")]);
}

#[test]
fn another_import_and_a_variant_keep_the_copies_the_part_names() {
    let mut known = part("user:x@0.5");
    known.symbols = vec![copy("user:x", "X"), copy("user:other", "Other")];
    let merged = merge_imported(vec![part("")], &[known.clone()]).parts.remove(0);
    assert_eq!((merged.functions[0].symbol.as_str(), &merged.symbols), ("user:x@0.5", &known.symbols));
    let mut fresh = part("");
    fresh.keep_eplan_choices(&known);
    assert_eq!(fresh.symbols, [copy("user:x", "X")]);
    // A copy that comes with the import goes before the known one.
    let mut newer = part("user:x");
    newer.symbols = vec![copy("user:x", "Newer")];
    newer.keep_eplan_choices(&known);
    assert_eq!(newer.symbols, [copy("user:x", "Newer")]);

    let inherits = Part { number: "P.2".into(), variant_of: "P.1".into(), plan_symbol: "user:y".into(), symbols: vec![copy("user:y", "Y")], ..Default::default() };
    let whole = variant::resolve(&inherits, &|n| (n == "P.1").then_some(&known));
    assert_eq!(whole.symbols, [copy("user:y", "Y"), copy("user:x", "X")]);
}
