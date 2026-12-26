use super::*;

/// The settings as a project without other standards applies them.
fn applied(settings: &CheckSettings) -> Checks<'_> {
    let scheme = settings.schemes.iter().find(|s| !s.id.is_empty() && s.id == settings.scheme_id);
    Checks { settings, scheme }
}

#[test]
fn the_settings_of_an_earlier_version_become_the_scheme_of_the_project() {
    let old = r#"{"disabled": ["cables"], "levels": {"devices.3f9a1c": "Info"}, "accepted": [{"id": "wires.1:2:3", "message": "m"}]}"#;
    let mut s: CheckSettings = serde_json::from_str(old).unwrap();
    s.upgrade();
    assert!(s.disabled.is_empty() && s.levels.is_empty());
    let scheme = applied(&s).scheme.unwrap();
    assert_eq!(scheme.name, OWN);
    assert_eq!(scheme.disabled(), ["cables"]);
    assert_eq!(scheme.levels.get("devices.3f9a1c"), Some(&Level::Info));
    assert_eq!(s.accepted.len(), 1, "accepted messages stay with the project");
    assert!(!applied(&s).is_enabled("cables") && applied(&s).is_enabled("devices"));
    // A second upgrade changes nothing.
    let once = s.clone();
    s.upgrade();
    assert_eq!(s, once);
}

#[test]
fn a_message_level_comes_before_the_severity_of_its_check() {
    let mut scheme = CheckScheme { id: "s1".into(), name: "strict".into(), ..Default::default() };
    scheme.change("devices", |e| e.severity = Some(Level::Error));
    scheme.levels.insert("devices.abc".into(), Level::Info);
    let s = CheckSettings { scheme_id: "s1".into(), schemes: vec![scheme], ..Default::default() };
    assert_eq!(applied(&s).level("devices.abc"), Some(Level::Info));
    assert_eq!(applied(&s).level("devices.def"), Some(Level::Error));
    assert_eq!(applied(&s).level("wires.abc"), None);
}

#[test]
fn a_scheme_the_project_does_not_name_changes_nothing() {
    let mut scheme = CheckScheme { id: "s1".into(), name: "strict".into(), ..Default::default() };
    scheme.change("devices", |e| e.enabled = false);
    let mut s = CheckSettings { schemes: vec![scheme], ..Default::default() };
    assert!(applied(&s).is_enabled("devices"));
    s.scheme_id = "missing".into();
    assert!(applied(&s).is_enabled("devices"));
    s.scheme_id = "strict".into();
    assert!(applied(&s).is_enabled("devices"), "a name is no reference");
    s.scheme_id = "s1".into();
    assert!(!applied(&s).is_enabled("devices"));
}

#[test]
fn a_rename_keeps_the_scheme_the_project_uses() {
    let mut s = CheckSettings::default();
    let id = s.add(CheckScheme { name: "strict".into(), ..Default::default() });
    s.scheme_id = id.clone();
    s.set_enabled("cables", false);
    s.schemes[0].name = "release".into();
    assert_eq!(applied(&s).scheme.map(|a| (a.id.as_str(), a.name.as_str())), Some((id.as_str(), "release")));
    assert!(!applied(&s).is_enabled("cables"));
    // A new scheme of the old name gets an ID of its own.
    let other = s.add(CheckScheme { name: "strict".into(), ..Default::default() });
    assert_ne!(other, id);
}

#[test]
fn a_scheme_id_no_scheme_has_makes_a_scheme_of_a_name_not_taken() {
    let mut s = CheckSettings::default();
    let own = s.add(CheckScheme { name: OWN.into(), ..Default::default() });
    s.scheme_id = "gone".into();
    s.set_enabled("cables", false);
    let names: Vec<&str> = s.schemes.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, [OWN, "project 2"], "two schemes never share the key of their files");
    assert_eq!(applied(&s).scheme.map(|a| a.id.as_str()), Some("gone"));
    assert!(!applied(&s).is_enabled("cables"));
    assert!(s.schemes[0].id == own && s.schemes[0].checks.is_empty(), "the scheme of that name stays as it was");
}

#[test]
fn a_file_that_named_the_scheme_by_its_name_is_resolved_once() {
    let old = r#"{"scheme": "strict", "schemes": [{"name": "loose"}, {"name": "strict", "checks": {"cables": {"enabled": false}}}]}"#;
    let mut s: CheckSettings = serde_json::from_str(old).unwrap();
    assert!(applied(&s).scheme.is_none());
    s.resolve_ids(|name| format!("id-{name}"));
    assert_eq!(s.scheme_id, "id-strict");
    assert!(s.scheme_name.is_empty());
    assert_eq!(s.schemes.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["id-loose", "id-strict"]);
    assert!(!applied(&s).is_enabled("cables"), "nothing is lost");
    let once = s.clone();
    s.resolve_ids(|name| format!("other-{name}"));
    assert_eq!(s, once, "a second run changes nothing");
    let written = serde_json::to_value(&s).unwrap();
    assert_eq!((written["scheme_id"].as_str(), written.get("scheme")), (Some("id-strict"), None));
}

#[test]
fn an_entry_that_says_nothing_goes() {
    let mut s = CheckSettings::default();
    s.set_enabled("cables", false);
    assert_eq!(applied(&s).disabled_checks(), ["cables"]);
    s.set_enabled("cables", true);
    assert!(applied(&s).scheme.unwrap().checks.is_empty());
    let id = crate::model::Project::derived_library_id("check_scheme", OWN);
    assert_eq!(serde_json::to_string(&applied(&s).scheme.unwrap()).unwrap(), format!(r#"{{"id":"{id}","name":"project"}}"#));
}

#[test]
fn a_check_off_by_default_runs_where_its_scheme_switches_it_on() {
    let check = OFF_BY_DEFAULT[0];
    let mut s = CheckSettings::default();
    assert!(!applied(&s).is_enabled(check) && applied(&s).is_enabled("cables"));
    s.set_enabled(check, true);
    assert!(applied(&s).is_enabled(check));
    let back: CheckSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert!(applied(&back).is_enabled(check));
    s.set_enabled(check, false);
    assert!(!applied(&s).is_enabled(check) && applied(&s).scheme.unwrap().checks.is_empty());
}

#[test]
fn types_of_check_go_by_kind_then_check_and_none_folds_into_off() {
    let json = r#"{"name": "s", "types": {"wires": "prevent", "wires.3f9a1c": "online", "devices.1": "none", "cables": "none", "pdf": "of_a_newer_build"}}"#;
    let mut scheme: CheckScheme = serde_json::from_str(json).unwrap();
    assert_eq!(scheme.check_type("wires.3f9a1c"), CheckType::Online);
    assert_eq!(scheme.check_type("wires.000001"), CheckType::Prevent);
    assert_eq!(scheme.check_type("pdf"), CheckType::Offline, "a type of a newer build runs offline");
    assert_eq!(scheme.check_type("other.1"), CheckType::Offline);
    assert!(scheme.prevents("wires") && !scheme.prevents("wire"));
    scheme.fold_none();
    assert!(!scheme.types.values().any(|t| *t == CheckType::None));
    assert_eq!(scheme.level("devices.1"), Some(Level::Off));
    assert_eq!(scheme.level("cables.2"), Some(Level::Off));
}
