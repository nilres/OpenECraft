#![allow(unused_imports)]
use openecraft_core::translation::*;
// uses of the module
use openecraft_i18n::{tr, Lang};
use openecraft_core::model::Project;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::model::translation::Languages;
use openecraft_core::model::ReportKind;
use openecraft_core::sample::demo_project;

fn page_of(prj: &Project, kind: ReportKind) -> usize {
    prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Report(kind.into())).unwrap()
}

#[test]
fn codes_are_normalized() {
    assert_eq!(normalize_code(" DE "), Some("de".into()));
    assert_eq!(normalize_code("pt_BR"), Some("pt-br".into()));
    assert_eq!(normalize_code("zh-Hans"), Some("zh-hans".into()));
    assert_eq!(normalize_code("german"), None);
    assert_eq!(normalize_code("d"), None);
    assert_eq!(language_name("de"), "Deutsch (de)");
    assert_eq!(language_name("pl"), "Polski (pl)");
    assert_eq!(language_name("el"), "el");
}

#[test]
fn texts_are_translated_line_by_line() {
    let mut langs = Languages { targets: vec!["de".into()], ..Default::default() };
    langs.dictionary.insert("Motor".into(), [("de".to_string(), "Motor".to_string())].into());
    langs.dictionary.insert("conveyor belt".into(), [("de".to_string(), "Förderband".to_string())].into());
    assert_eq!(langs.translate("Motor\n  conveyor belt\nspare", "de"), "Motor\n  Förderband\nspare");
    assert_eq!(langs.translate("conveyor belt", "en"), "conveyor belt");
    assert_eq!(langs.translate("conveyor belt", "fr"), "conveyor belt");
    assert_eq!(langs.translate("24", "de"), "24");
}

#[test]
fn output_is_generated_in_the_target_language() {
    let mut prj = demo_project();
    prj.languages.targets = vec!["de".into(), "el".into()];
    set(&mut prj, "Power supply conveyor motor", "de", "Einspeisung Förderbandmotor");
    set(&mut prj, "Power supply conveyor motor", "el", "Τροφοδοσία κινητήρα μεταφορέα");
    let page = prj.pages.iter().position(|p| p.description == "Power supply conveyor motor").unwrap();
    let de = with_language(&prj, "de", |p| openecraft_core::svg::page_svg_with(p, &openecraft_core::analysis::Analysis::build(p), page));
    assert!(de.contains("Einspeisung Förderbandmotor"));
    // Generated texts follow the language; the project itself is unchanged.
    let report = page_of(&prj, ReportKind::DeviceList);
    let title = openecraft_i18n::translate("Device list", Lang::De);
    assert_ne!(title, "Device list");
    assert!(with_language(&prj, "de", |p| openecraft_core::svg::page_svg_with(p, &openecraft_core::analysis::Analysis::build(p), report)).contains(title));
    assert!(with_language(&prj, "el", |p| openecraft_core::svg::page_svg_with(p, &openecraft_core::analysis::Analysis::build(p), report)).contains("Device list"));
    assert_eq!(prj.pages[page].description, "Power supply conveyor motor");
    assert!(with_language(&prj, "en", |p| openecraft_core::svg::page_svg_with(p, &openecraft_core::analysis::Analysis::build(p), page)).contains("Power supply conveyor motor"));
}

#[test]
fn csv_round_trip_for_translators() {
    let mut prj = demo_project();
    prj.languages.targets = vec!["de".into()];
    collect(&mut prj);
    set(&mut prj, "Power supply conveyor motor", "de", "Einspeisung; Motor");
    let csv = to_csv(&prj);
    assert!(csv.starts_with("en;de\n"));
    assert!(csv.contains("Power supply conveyor motor;\"Einspeisung; Motor\""));
    let mut other = demo_project();
    let text = format!("{csv}\"Power supply conveyor motor\";;Alimentation moteur\n").replace("en;de\n", "en;de;FR\n");
    let n = from_csv(&mut other, &text).unwrap();
    assert_eq!(n, 2);
    assert_eq!(other.languages.targets, ["de", "fr"]);
    assert_eq!(other.languages.lookup("Power supply conveyor motor", "de").as_deref(), Some("Einspeisung; Motor"));
    assert_eq!(other.languages.lookup("Power supply conveyor motor", "fr").as_deref(), Some("Alimentation moteur"));
    assert!(from_csv(&mut other, "en;Deutsch\n").unwrap_err().contains("Deutsch"));
    assert!(from_csv(&mut other, "").is_err());
}

#[test]
fn language_codes_are_those_of_iso_639() {
    assert_eq!(normalize_code("de_AT").as_deref(), Some("de-at"));
    assert_eq!(normalize_code("deu").as_deref(), Some("deu"));
    assert_eq!(normalize_code("xx"), None);
    assert_eq!(normalize_code("en,"), None);
    assert!(ISO_639_1.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn texts_with_tabs_survive_the_csv() {
    let mut prj = Project::default();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    set(&mut prj, "Motor\tleft", "de", "Motor links");
    set(&mut prj, "Motor\tleft", "fr", "Moteur gauche");
    let mut other = Project::default();
    from_csv(&mut other, &to_csv(&prj)).unwrap();
    assert_eq!(other.languages.lookup("Motor\tleft", "de").as_deref(), Some("Motor links"));
    assert_eq!(other.languages.lookup("Motor\tleft", "fr").as_deref(), Some("Moteur gauche"));
}
