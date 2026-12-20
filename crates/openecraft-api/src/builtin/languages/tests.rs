use super::*;
use crate::builtin::testing::*;

fn demo() -> Session {
    let mut s = demo_session();
    s.project_mut().unwrap().info.name = "Demo".into();
    s
}

#[test]
fn languages_and_dictionary() {
    let mut s = demo();
    let v = run(&mut s, "set_project_languages", json!({ "source": "EN", "targets": "de pl en" })).unwrap();
    assert_eq!(v["source"], "en");
    assert_eq!(v["targets"].as_array().unwrap().len(), 2);
    assert!(run(&mut s, "set_project_languages", json!({ "targets": "deutsch" })).unwrap_err().contains("deutsch"));
    let c = run(&mut s, "collect_texts", json!({})).unwrap();
    let n = c["added"].as_u64().unwrap();
    assert!(n > 0);
    assert_eq!(c["targets"][0]["untranslated"].as_u64(), Some(n));
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    assert!(run(&mut s, "set_translation", json!({ "text": "x", "language": "en", "translation": "y" })).is_err());
    let missing = run(&mut s, "list_dictionary", json!({ "missing": "de" })).unwrap();
    assert_eq!(missing.as_array().unwrap().len() as u64, n - 1);
    let found = run(&mut s, "list_dictionary", json!({ "query": "förderband" })).unwrap();
    assert_eq!(found[0]["translations"]["de"], "Einspeisung Förderbandmotor");
}

#[test]
fn the_language_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_project_languages", json!({ "source": "en", "targets": "de pl" }), true, &[]);
    let prj = step(&p, &prj, "collect_texts", json!({}), true, &[]);
    step(&p, &prj, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "fr", "translation": "Alimentation" }), true, &[]);
}

#[test]
fn missing_words_lists_the_untranslated_texts_of_each_language_and_follows_an_edit() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr" })).unwrap();
    run(&mut s, "define_property", json!({ "key": "user.note", "name": "Note", "class": "project", "translate": true })).unwrap();
    assert!(run(&mut s, "define_property", json!({ "key": "user.count", "name": "Count", "class": "project", "type": "integer", "translate": true })).unwrap_err().contains("user.count"));
    run(&mut s, "set_properties", json!({ "object": "project", "values": { "user.note": "Keep dry" } })).unwrap();
    let words = |s: &mut Session, lang: &str| -> Vec<Value> {
        let v = run(s, "missing_words", json!({ "language": lang })).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["language"], lang);
        v[0]["words"].as_array().unwrap().clone()
    };
    let de = words(&mut s, "de");
    let note = de.iter().find(|w| w["text"] == "Keep dry").expect("a value with the Translate flag is a text");
    assert_eq!(note["places"], json!([{ "kind": "project", "page": null, "object": "", "field": "user.note" }]));
    assert!(de.iter().any(|w| w["text"] == "Power supply conveyor motor" && w["places"][0]["kind"] == "page"));
    assert_eq!(run(&mut s, "missing_words", json!({})).unwrap().as_array().unwrap().len(), 2, "one list for each target language");
    run(&mut s, "set_translation", json!({ "text": "Keep dry", "language": "de", "translation": "Trocken halten" })).unwrap();
    assert!(!words(&mut s, "de").iter().any(|w| w["text"] == "Keep dry"));
    assert!(words(&mut s, "fr").iter().any(|w| w["text"] == "Keep dry"));
    run(&mut s, "set_properties", json!({ "object": "project", "values": { "user.note": "Keep cool" } })).unwrap();
    assert!(words(&mut s, "de").iter().any(|w| w["text"] == "Keep cool"));
}

#[test]
fn the_system_dictionary_is_named_by_missing_words_and_taken_in_one_step() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    let system = translation::dictionary_from_csv("en;de_DE\nPower supply conveyor motor;Einspeisung Förderbandmotor\n").unwrap();
    translation::with_system_dictionary(system, || {
        let v = run(&mut s, "missing_words", json!({ "language": "de" })).unwrap();
        let line = v[0]["words"].as_array().unwrap().iter().find(|w| w["text"] == "Power supply conveyor motor").unwrap().clone();
        assert_eq!(line["system"], "Einspeisung Förderbandmotor");
        let before = translation::missing(s.project().unwrap(), "de").len();
        assert_eq!(run(&mut s, "take_system_translations", json!({})).unwrap()["taken"], 1);
        assert_eq!(translation::missing(s.project().unwrap(), "de").len(), before - 1);
        assert_eq!(s.project().unwrap().languages.lookup("Power supply conveyor motor", "de"), Some("Einspeisung Förderbandmotor"));
    });
}

#[test]
fn a_machine_fills_the_missing_words_in_one_step_marked_until_a_person_sets_them() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    let words: Vec<String> = run(&mut s, "missing_words", json!({ "language": "de" })).unwrap()[0]["words"].as_array().unwrap().iter().map(|w| w["text"].as_str().unwrap().to_string()).collect();
    assert!(words.len() >= 2);
    let mut made: Map<String, Value> = words.iter().map(|w| (w.clone(), Value::String(format!("[de] {w}")))).collect();
    made.insert("Power supply conveyor motor".into(), "Maschine".into());
    let v = run(&mut s, "fill_translations", json!({ "language": "de", "translations": made })).unwrap();
    assert_eq!((v["filled"].as_u64(), v["skipped"].as_u64()), (Some(words.len() as u64), Some(1)), "a translation of a person stays");
    assert_eq!(v["targets"][0]["untranslated"], 0);
    let marked = run(&mut s, "list_dictionary", json!({ "machine": "de" })).unwrap();
    assert_eq!(marked.as_array().unwrap().len(), words.len());
    assert_eq!(marked[0]["machine"], json!(["de"]));
    run(&mut s, "set_translation", json!({ "text": words[0], "language": "de", "translation": "Geprüft" })).unwrap();
    assert_eq!(run(&mut s, "list_dictionary", json!({ "machine": "de" })).unwrap().as_array().unwrap().len(), words.len() - 1, "reviewed by a person");
    assert!(run(&mut s, "fill_translations", json!({ "language": "en", "translations": {} })).unwrap_err().contains("source"));
    assert!(run(&mut s, "fill_translations", json!({ "language": "de", "translations": { "Motor": 1 } })).is_err());
}

#[test]
fn a_fill_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_project_languages", json!({ "source": "en", "targets": "de" }), true, &[]);
    step(&p, &prj, "fill_translations", json!({ "language": "de", "translations": { "Power supply conveyor motor": "Einspeisung" } }), true, &[]);
}
