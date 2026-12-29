use super::*;

fn scheme(name: &str, root: ReportRoot, filter: &str) -> FilterScheme {
    FilterScheme { name: name.into(), root, filter: filter.into() }
}

fn names(s: &FilterSchemes, root: ReportRoot) -> Vec<String> {
    s.of(&root).map(|s| s.name.clone()).collect()
}

#[test]
fn a_scheme_is_kept_once_for_its_name_and_kind() {
    let mut s = FilterSchemes::default();
    s.save(scheme("Relays 10", ReportRoot::Device, "ilike(device.tag, \"-K*\")")).unwrap();
    s.save(scheme(" Relays 2 ", ReportRoot::Device, "ilike(device.tag, \"-K2*\")")).unwrap();
    s.save(scheme("Relays 2", ReportRoot::Page, "ilike(page.name, \"2\")")).unwrap();
    assert_eq!(names(&s, ReportRoot::Device), ["Relays 2", "Relays 10"]);
    s.save(scheme("Relays 2", ReportRoot::Device, "ilike(device.tag, \"-K3*\")")).unwrap();
    assert!(s.find(&ReportRoot::Device, "Relays 2").unwrap().filter.contains("K3") && names(&s, ReportRoot::Device).len() == 2);
    s.remove(&ReportRoot::Device, "Relays 2");
    assert_eq!((names(&s, ReportRoot::Device).len(), names(&s, ReportRoot::Page).len()), (1, 1), "that of the pages stays");
    for wrong in [scheme(" ", ReportRoot::Device, "true"), scheme("a", ReportRoot::Device, ""), scheme("a", ReportRoot::Device, "ilike(")] {
        assert!(s.save(wrong).is_err());
    }
}

#[test]
fn an_import_replaces_nothing() {
    let mut s = FilterSchemes::default();
    let (mine, other) = (scheme("Relays", ReportRoot::Device, "ilike(device.tag, \"-K*\")"), scheme("Relays", ReportRoot::Device, "ilike(device.tag, \"-R*\")"));
    s.save(mine.clone()).unwrap();
    let file = to_json(&[mine.clone(), other.clone()]);
    assert_eq!(read(&file).unwrap(), [mine.clone(), other.clone()]);
    assert_eq!(s.import(&file).unwrap(), ["Relays (2)"]);
    assert_eq!(s.find(&ReportRoot::Device, "Relays"), Some(&mine));
    assert_eq!(s.find(&ReportRoot::Device, "Relays (2)").unwrap().filter, other.filter);
    assert!(s.import(&file).unwrap().is_empty(), "a second time brings nothing new");
}

#[test]
fn a_file_with_a_scheme_that_cannot_be_used_is_refused_whole() {
    let good = scheme("a", ReportRoot::Device, "true");
    let mut s = FilterSchemes::default();
    for text in ["", "{}", r#"{ "filter_schemes": [] }"#, r#"{ "checks_off": [] }"#, r#"{ "filter_schemes": [{ "name": "a", "filter": "true" }] }"#, &to_json(&[good, scheme("b", ReportRoot::Device, "ilike(")])] {
        assert!(s.import(text).is_err(), "{text}");
    }
    assert_eq!(s, FilterSchemes::default());
}
