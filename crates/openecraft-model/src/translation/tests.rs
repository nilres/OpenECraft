use super::*;
use crate::model::properties::{ObjectClass, PropDef};
use crate::model::{Page, SymbolInst};

fn project() -> Project {
    let mut prj = Project { pages: Vec::new(), ..Project::default() };
    prj.languages.targets = vec!["de".into(), "fr".into()];
    let mut pg = Page { id: 7, description: "Motor".into(), ..Default::default() };
    pg.symbols.push(SymbolInst { id: 3, function_text: "Motor\nPump 1".into(), ..Default::default() });
    pg.symbols[0].values.insert("user.note".into(), "Keep dry".into());
    pg.symbols[0].values.insert("user.code".into(), "AB".into());
    prj.pages.push(pg);
    prj.property_db.properties.push(PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, translate: true, ..Default::default() });
    prj.property_db.properties.push(PropDef { key: "user.code".into(), name: "Code".into(), class: ObjectClass::Function, ..Default::default() });
    set(&mut prj, "Motor", "de", "Motor");
    prj
}

#[test]
fn the_missing_words_of_each_language_are_the_lines_without_a_translation_with_their_places() {
    let prj = project();
    let de = missing_words(&prj, "de");
    assert_eq!(de.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Keep dry", "Pump 1"], "Motor has a German translation, a value without the Translate flag is no text");
    assert_eq!(de[0].places, [Place { kind: "symbol", page: Some(7), object: "3".into(), field: "user.note".into() }]);
    let fr = missing_words(&prj, "fr");
    let motor = fr.iter().find(|m| m.text == "Motor").unwrap();
    assert_eq!(motor.places.iter().map(|p| (p.kind, p.field.as_str())).collect::<Vec<_>>(), [("page", "description"), ("symbol", "function_text")]);
    assert!(missing_words(&prj, "en").is_empty(), "the source language misses nothing");
    assert_eq!(missing(&prj, "fr"), fr.iter().map(|m| m.text.clone()).collect::<Vec<_>>());
}

#[test]
fn the_missing_words_follow_an_edit_of_a_text_and_of_the_dictionary() {
    let mut prj = project();
    prj.pages[0].symbols[0].function_text = "Motor\nPump 2".into();
    assert!(missing_words(&prj, "de").iter().any(|m| m.text == "Pump 2"));
    assert!(!missing_words(&prj, "de").iter().any(|m| m.text == "Pump 1"));
    set(&mut prj, "Pump 2", "de", "Pumpe 2");
    assert!(!missing_words(&prj, "de").iter().any(|m| m.text == "Pump 2"));
}

#[test]
fn a_value_with_the_translate_flag_is_put_out_in_the_language() {
    let mut prj = project();
    set(&mut prj, "Keep dry", "de", "Trocken halten");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].values["user.note"], "Trocken halten");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].values["user.code"], "AB");
}
