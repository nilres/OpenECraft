use super::*;

fn counter(characters: &str, width: u32, filler: &str) -> Element {
    Element::Counter { characters: characters.into(), width, filler: filler.into() }
}

fn separator(text: &str) -> Element {
    Element::Separator { text: text.into() }
}

fn scheme(elements: Vec<Element>) -> IndexScheme {
    IndexScheme { name: "Scheme".into(), elements, ..IndexScheme::default() }
}

#[test]
fn an_alphanumeric_counter_counts_like_spreadsheet_columns() {
    let aks = scheme(vec![counter("AKS", 0, "")]);
    assert_eq!(aks.preview(5), ["A", "K", "S", "AA", "AK"]);
    assert_eq!(aks.index(6), "AS");
    assert_eq!(aks.index(7), "KA");
    assert_eq!(aks.index(12), "SS");
    assert_eq!(aks.index(13), "AAA");
    assert_eq!(aks.index(39), "SSS");
    assert_eq!(aks.index(40), "AAAA");
    for n in 1..200 {
        assert_eq!(aks.number(&aks.index(n)), Some(n), "{n}");
    }
    assert_eq!(aks.after("S").as_deref(), Some("AA"));
    assert_eq!(aks.after(" AK ").as_deref(), Some("AS"), "an index is taken without its blanks");
    assert_eq!(aks.number("B"), None, "not a character of the counter");
    assert_eq!(aks.number(""), None);
    assert_eq!(aks.after("B"), None);
}

#[test]
fn a_numeric_counter_is_filled_up_to_its_width() {
    let numbers = scheme(vec![separator("Rev. "), counter("", 2, "")]);
    assert_eq!(numbers.preview(3), ["Rev. 01", "Rev. 02", "Rev. 03"]);
    assert_eq!(numbers.index(123), "Rev. 123");
    assert_eq!(numbers.number("Rev. 07"), Some(7));
    assert_eq!(numbers.number("Rev. 00"), Some(0));
    assert_eq!(numbers.number("Rev. 7"), None, "not as the scheme writes it");
    assert_eq!(numbers.number("Rev 07"), None, "another separator");
    assert_eq!(numbers.after("Rev. 09").as_deref(), Some("Rev. 10"));
    let plain = scheme(vec![counter("", 0, "")]);
    assert_eq!(plain.preview(3), ["1", "2", "3"]);
    assert_eq!(plain.number("01"), None);
    let blanks = scheme(vec![counter("XY", 3, "_"), separator("-"), separator("a")]);
    assert_eq!(blanks.preview(3), ["__X-a", "__Y-a", "_XX-a"]);
    assert_eq!(blanks.number("_XY-a"), Some(4));
}

#[test]
fn a_scheme_numbers_only_with_one_counter_and_fitting_characters() {
    assert!(scheme(vec![counter("AKS", 0, "")]).check().is_ok());
    assert!(scheme(vec![counter("", 3, "0")]).check().is_ok());
    assert!(scheme(vec![separator("R")]).check().is_err(), "no counter");
    assert!(scheme(vec![counter("", 0, ""), counter("AB", 0, "")]).check().is_err(), "two counters");
    assert!(scheme(vec![counter("A-B", 0, "")]).check().is_err(), "not a letter or digit");
    assert!(scheme(vec![counter("ABA", 0, "")]).check().is_err(), "a character twice");
    assert!(scheme(vec![counter("", 0, "0")]).check().is_err(), "a filler without a width");
    assert!(scheme(vec![counter("AB", 2, "A")]).check().is_err(), "the filler is counted with");
    assert!(scheme(vec![counter("", 2, "5")]).check().is_err(), "a digit as the filler of numbers");
    assert!(scheme(vec![counter("", 2, "ab")]).check().is_err(), "two characters");
    assert_eq!(scheme(vec![separator("R")]).index(1), "");
    assert_eq!(scheme(vec![separator("R")]).number("R"), None);
}

#[test]
fn the_project_numbers_by_the_scheme_it_chooses_by_id() {
    let mut prj = Project::default();
    let was = prj.clone();
    prj.revision_marking.index_schemes.push(scheme(vec![counter("AKS", 0, "")]));
    prj.revision_marking.index_schemes.push(IndexScheme { name: "Broken".into(), elements: vec![separator("x")], ..IndexScheme::default() });
    prj.sync_library_ids(&was);
    assert!(prj.revision_index_scheme().is_none(), "none chosen");
    let id = prj.library_id(KIND, "Scheme");
    assert!(!id.is_empty());
    prj.choose_revision_index_scheme(&id).unwrap();
    assert_eq!(prj.revision_index_scheme().unwrap().name, "Scheme");
    let broken = prj.library_id(KIND, "Broken");
    prj.choose_revision_index_scheme(&broken).unwrap();
    assert!(prj.revision_index_scheme().is_none(), "a scheme that cannot number counts as the built-in counting");
    assert!(prj.choose_revision_index_scheme("no such id").is_err());
    prj.choose_revision_index_scheme("").unwrap();
    assert!(prj.revision_index_scheme().is_none());
}

#[test]
fn a_scheme_reads_back_as_it_was_written_and_keeps_fields_it_does_not_know() {
    let mut aks = scheme(vec![separator("R"), counter("AKS", 2, "_"), counter("", 0, "")]);
    let text = serde_json::to_string(&aks).unwrap();
    assert_eq!(text, r#"{"name":"Scheme","elements":[{"kind":"separator","text":"R"},{"kind":"counter","characters":"AKS","width":2,"filler":"_"},{"kind":"counter"}]}"#);
    assert_eq!(serde_json::from_str::<IndexScheme>(&text).unwrap(), aks);
    let newer: IndexScheme = serde_json::from_str(r#"{"name":"N","elements":[],"colour":"red"}"#).unwrap();
    assert_eq!(serde_json::to_value(&newer).unwrap()["colour"], "red");
    aks.elements.clear();
    assert_eq!(serde_json::to_string(&aks).unwrap(), r#"{"name":"Scheme","elements":[]}"#);
}
