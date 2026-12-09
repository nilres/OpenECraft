use super::*;

fn values(pairs: &[(&str, &str)]) -> Values {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn levels(company: &str, workstation: &str, user: &str) -> Levels {
    let at = |v: &str| if v.is_empty() { Values::new() } else { values(&[(WARN_MOVED, v)]) };
    Levels { company: at(company), workstation: at(workstation), user: at(user) }
}

#[test]
fn a_setting_resolves_project_then_user_then_workstation_then_company_then_default() {
    let mut prj = Project::default();
    assert_eq!(resolve(&prj, WARN_MOVED), (String::new(), SettingLevel::Default));
    with_levels(levels("true", "", ""), || assert_eq!(resolve(&prj, WARN_MOVED), ("true".into(), SettingLevel::Company)));
    with_levels(levels("true", "false", ""), || assert_eq!(resolve(&prj, WARN_MOVED), ("false".into(), SettingLevel::Workstation)));
    with_levels(levels("true", "false", "true"), || assert_eq!(resolve(&prj, WARN_MOVED), ("true".into(), SettingLevel::User)));
    set(&mut prj, "warn_moved", "no").unwrap();
    with_levels(levels("true", "true", "true"), || {
        assert_eq!(resolve(&prj, WARN_MOVED), ("false".into(), SettingLevel::Project));
        assert!(!get_bool(&prj, WARN_MOVED));
    });
}

#[test]
fn origin_names_the_level_a_setting_comes_from() {
    let prj = Project::default();
    let origin = || properties::origin(&prj, &Object::Project, WARN_MOVED);
    with_levels(levels("true", "", ""), || assert_eq!(origin(), Origin::Company));
    with_levels(levels("", "true", ""), || assert_eq!(origin(), Origin::Workstation));
    with_levels(levels("", "", "true"), || assert_eq!(origin(), Origin::User));
    assert_eq!(origin(), Origin::None);
    // Another thread sees the installed levels, not those of with_levels.
    with_levels(levels("", "", "true"), || assert_eq!(std::thread::spawn(|| outer(WARN_MOVED)).join().unwrap(), None));
}

fn user(pairs: &[(&str, &str)]) -> Levels {
    Levels { user: values(pairs), ..Levels::default() }
}

#[test]
fn the_override_identity_takes_the_place_of_the_account_name() {
    let mut prj = Project::default();
    assert_eq!(identity_or(&prj, " jdoe "), "jdoe");
    with_levels(user(&[(IDENTITY, "J. Doe")]), || {
        assert_eq!(identity_or(&prj, "jdoe"), "J. Doe");
        sign_new(&mut prj);
    });
    assert_eq!(prj.info.creator, "J. Doe");
    // A project that names its creator keeps it.
    with_levels(user(&[(IDENTITY, "Someone else")]), || sign_new(&mut prj));
    assert_eq!(prj.info.creator, "J. Doe");
    let mut fresh = Project::default();
    sign_new(&mut fresh);
    assert_eq!(fresh.info.creator, "");
}

#[test]
fn the_override_identity_is_the_author_of_a_new_revision() {
    let mut prj = Project::default();
    prj.info.creator = "Creator".into();
    with_levels(user(&[(IDENTITY, "Editor")]), || assert_eq!(identity_or(&prj, &prj.info.creator), "Editor"));
    assert_eq!(identity_or(&prj, &prj.info.creator), "Creator");
}

#[test]
fn the_undo_steps_limit_the_history() {
    let mut prj = Project::default();
    assert_eq!(undo_steps(&prj), crate::history::MAX_STEPS);
    let mut h = crate::history::History::new(&prj);
    h.set_limit(with_levels(user(&[(UNDO_STEPS, "3")]), || undo_steps(&prj)));
    assert_eq!(h.limit(), 3);
    for name in ["A", "B", "C", "D", "E"] {
        prj.info.name = name.into();
        h.track(&prj, true);
    }
    assert_eq!(h.undo_steps(), 3);
    while h.can_undo() {
        h.undo(&mut prj);
    }
    assert_eq!(prj.info.name, "B");
    // Fewer steps drop the oldest at once; a project's own value wins over the user's.
    for name in ["F", "G", "H"] {
        prj.info.name = name.into();
        h.track(&prj, true);
    }
    h.set_limit(2);
    assert_eq!(h.undo_steps(), 2);
    h.undo(&mut prj);
    h.undo(&mut prj);
    assert!(!h.can_undo());
    assert_eq!(prj.info.name, "F");
    set(&mut prj, UNDO_STEPS, "7").unwrap();
    with_levels(user(&[(UNDO_STEPS, "3")]), || assert_eq!(undo_steps(&prj), 7));
}

#[test]
fn counts_of_settings_stay_in_their_range() {
    let mut prj = Project::default();
    set(&mut prj, UNDO_STEPS, "0").unwrap();
    assert_eq!(undo_steps(&prj), 1);
    set(&mut prj, UNDO_STEPS, "1000000").unwrap();
    assert_eq!(undo_steps(&prj), 10_000);
    assert!(set(&mut prj, UNDO_STEPS, "many").is_err());
    assert_eq!(recent_projects(), RECENT_PROJECTS_DEFAULT);
    with_levels(user(&[(RECENT_PROJECTS, "4")]), || assert_eq!(recent_projects(), 4));
    with_levels(user(&[(RECENT_PROJECTS, "-2")]), || assert_eq!(recent_projects(), 0));
    with_levels(user(&[(RECENT_PROJECTS, "500")]), || assert_eq!(recent_projects(), 100));
}

#[test]
fn the_settings_of_the_user_are_read_from_their_file() {
    let (values, notes) = parse(r#"{ "identity": "J. Doe", "undo_steps": 50, "recent_projects": "5" }"#).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(values.get(IDENTITY).map(String::as_str), Some("J. Doe"));
    assert_eq!(values.get(UNDO_STEPS).map(String::as_str), Some("50"));
    assert_eq!(values.get(RECENT_PROJECTS).map(String::as_str), Some("5"));
}

#[test]
fn reset_falls_back_to_the_level_above() {
    let mut prj = Project::default();
    with_levels(levels("", "", "true"), || {
        set(&mut prj, WARN_MOVED, "false").unwrap();
        assert_eq!(resolve(&prj, WARN_MOVED).1, SettingLevel::Project);
        reset(&mut prj, WARN_MOVED).unwrap();
        assert_eq!(resolve(&prj, WARN_MOVED), ("true".into(), SettingLevel::User));
        let at = at_levels(&prj, WARN_MOVED);
        assert_eq!(at.iter().find(|(l, _)| *l == SettingLevel::User).map(|(_, v)| v.as_str()), Some("true"));
        assert_eq!(at.iter().find(|(l, _)| *l == SettingLevel::Project).map(|(_, v)| v.as_str()), Some(""));
    });
    assert!(set(&mut prj, "no_such_setting", "1").is_err());
    assert!(set(&mut prj, WARN_MOVED, "maybe").is_err());
}

#[test]
fn the_legacy_warn_moved_field_is_read_and_cleared_on_set() {
    let mut prj = Project::default();
    prj.wire_settings.warn_moved = true;
    with_levels(levels("", "", "false"), || assert_eq!(resolve(&prj, WARN_MOVED), ("true".into(), SettingLevel::Project)));
    assert_eq!(project_values(&prj), values(&[(WARN_MOVED, "true")]));
    set(&mut prj, WARN_MOVED, "false").unwrap();
    assert!(!prj.wire_settings.warn_moved);
    assert_eq!(resolve(&prj, WARN_MOVED), ("false".into(), SettingLevel::Project));
    // A write through the property clears it too, so a reset does not bring the old value back.
    prj.wire_settings.warn_moved = true;
    properties::set(&mut prj, &Object::Project, WARN_MOVED, "").unwrap();
    assert!(!prj.wire_settings.warn_moved);
    assert_eq!(resolve(&prj, WARN_MOVED), (String::new(), SettingLevel::Default));
}

#[test]
fn levels_round_trip_through_json_and_ignore_unknown_keys() {
    let (read, notes) = parse(r#"{ "project.warn_moved": true, "setting.unknown": "x" }"#).unwrap();
    assert_eq!(read, values(&[(WARN_MOVED, "true")]));
    assert_eq!(notes.len(), 1);
    assert_eq!(parse(r#"{ "warn_moved": "maybe" }"#).unwrap().1.len(), 1);
    assert!(parse("[1]").is_err());
    let mut v = Values::new();
    assert_eq!(set_in(&mut v, "warn_moved", "yes"), Ok(WARN_MOVED));
    assert_eq!(v, values(&[(WARN_MOVED, "true")]));
    set_in(&mut v, WARN_MOVED, "").unwrap();
    assert!(v.is_empty());
    assert_eq!(SettingLevel::parse("workstation"), Ok(SettingLevel::Workstation));
    assert!(SettingLevel::parse("page").is_err());
}

#[test]
fn a_project_without_its_own_value_follows_the_user_level() {
    let prj = Project::default();
    with_levels(levels("", "", "true"), || {
        assert!(get_bool(&prj, WARN_MOVED));
        assert_eq!(properties::get(&prj, &Object::Project, WARN_MOVED), "true");
    });
    assert!(!get_bool(&prj, WARN_MOVED));
}

#[test]
fn the_project_file_holds_only_the_project_level() {
    let mut prj = Project::default();
    with_levels(levels("true", "true", "true"), || {
        let json = serde_json::to_string(&prj).unwrap();
        assert!(!json.contains(WARN_MOVED), "outer levels are not saved");
        set(&mut prj, WARN_MOVED, "true").unwrap();
    });
    assert_eq!(prj.info.properties.get(WARN_MOVED).map(String::as_str), Some("true"));
    let json = serde_json::to_string(&prj).unwrap();
    assert!(json.contains(WARN_MOVED) && !json.contains("\"warn_moved\""));
}

#[test]
fn a_level_file_with_a_byte_order_mark_is_read() {
    let (read, notes) = parse("\u{feff}{ \"project.warn_moved\": \"true\" }").unwrap();
    assert_eq!((read, notes), (values(&[(WARN_MOVED, "true")]), Vec::new()));
}

#[test]
fn the_full_key_wins_over_the_short_name_with_a_note() {
    // The short name sorts after the full key, so the order of the file must not decide.
    let (read, notes) = parse(r#"{ "warn_moved": true, "project.warn_moved": "false" }"#).unwrap();
    assert_eq!(read, values(&[(WARN_MOVED, "false")]));
    assert_eq!(notes.len(), 1);
}
