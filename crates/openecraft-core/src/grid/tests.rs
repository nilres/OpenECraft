use super::*;

#[test]
fn bundled_profiles_read_and_overlay_the_national_rules() {
    let lib = library(&Project::default());
    assert!(countries(&lib).iter().any(|(c, _)| c == "DE"));
    let r = rules_for(&lib, "DE", "de-bayernwerk").unwrap();
    assert_eq!(r.mountings(), vec![MeterMounting::Ehz]);
    assert_eq!(r.rules.main_breaker_default, Some(35.0));
    assert!(rules_for(&lib, "", "").is_none());
}

#[test]
fn postcodes_suggest_the_operator() {
    let lib = library(&Project::default());
    let found = lookup(&lib, "DE", "10115", "");
    assert_eq!(found[0].0.id, "de-stromnetz-berlin");
    assert!(lookup(&lib, "DE", "99999", "").is_empty());
    assert_eq!(lookup(&lib, "DE", "", "Braunschweig")[0].1, Match::Town);
}

#[test]
fn a_project_without_a_grid_connection_has_no_messages() {
    assert!(problems(&Project::default()).is_empty());
}
