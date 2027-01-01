use super::*;
use crate::builtin::testing::*;
use openecraft_core::settings::{with_levels, Levels, WARN_MOVED};

fn user(value: &str) -> Levels {
    Levels { user: [(WARN_MOVED.to_string(), value.to_string())].into(), ..Default::default() }
}

#[test]
fn set_setting_then_reset_through_the_registry() {
    let mut s = demo_session();
    with_levels(user("true"), || {
        let set = run(&mut s, "set_setting", json!({ "key": "warn_moved", "value": "no" })).unwrap();
        assert_eq!((set["key"].as_str(), set["value"].as_str(), set["level"].as_str()), (Some(WARN_MOVED), Some("false"), Some("project")));
        assert_eq!(set["levels"]["user"], "true");
        let reset = run(&mut s, "reset_setting", json!({ "key": WARN_MOVED })).unwrap();
        assert_eq!((reset["value"].as_str(), reset["level"].as_str()), (Some("true"), Some("user")));
    });
    assert!(run(&mut s, "set_setting", json!({ "key": "nothing", "value": "1" })).is_err());
    // The wire settings show the same value.
    run(&mut s, "set_setting", json!({ "key": WARN_MOVED, "value": "true" })).unwrap();
    assert_eq!(run(&mut s, "wire_settings", json!({})).unwrap()["warn_moved"], true);
}

#[test]
fn list_settings_shows_levels() {
    let mut s = demo_session();
    with_levels(user("true"), || {
        let all = run(&mut s, "list_settings", json!({})).unwrap();
        let found = all["settings"].as_array().unwrap().iter().find(|v| v["key"] == WARN_MOVED).unwrap().clone();
        assert_eq!(found["level"], "user");
        assert_eq!(run(&mut s, "list_settings", json!({ "level": "user" })).unwrap()["settings"].as_array().unwrap().len(), 1);
        assert!(run(&mut s, "list_settings", json!({ "level": "project" })).unwrap()["settings"].as_array().unwrap().is_empty());
        assert!(run(&mut s, "list_settings", json!({ "level": "page" })).is_err());
        assert_eq!(run(&mut s, "get_setting", json!({ "key": "warn_moved" })).unwrap()["levels"]["company"], "");
    });
}

#[test]
fn a_setting_of_this_computer_is_not_set_for_the_project() {
    let mut s = demo_session();
    let e = run(&mut s, "set_setting", json!({ "key": "reopen_last_project", "value": "true" })).unwrap_err();
    assert!(e.contains("set_setting_level"), "{e}");
    // Nor as a value for the whole project: skipped and named with the reason, the other values are set.
    let out = run(&mut s, "set_project_defaults", json!({ "values": { "project.reopen_last_project": "false", "project.reopen_last_page": "true", "device.rated_power": "5.5 kW" } })).unwrap();
    let skipped: Vec<&str> = out["skipped"].as_array().unwrap().iter().map(|v| v["key"].as_str().unwrap()).collect();
    assert_eq!(skipped, ["project.reopen_last_page", "project.reopen_last_project"]);
    assert!(out["skipped"][0]["reason"].as_str().unwrap().contains("set_setting_level"), "{out}");
    assert_eq!(out["defaults"]["device.rated_power"], "5500");
    assert!(out["defaults"].get("project.reopen_last_project").is_none());
    // One stored by hand (an older build) gives the project no value either.
    let prj = s.project_mut().unwrap();
    prj.property_db.project_defaults.insert("project.reopen_last_project".into(), "false".into());
    let resolved = openecraft_core::settings::with_levels(Default::default(), || openecraft_core::settings::resolve(prj, "project.reopen_last_project"));
    assert_ne!(resolved.1, openecraft_core::settings::SettingLevel::Project);
}

#[test]
fn upgrade_text_heights_is_one_undoable_step_that_marks_the_project() {
    use openecraft_core::history::History;
    use openecraft_core::text_sizes::is_iso;
    let p = crate::Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.properties.remove(openecraft_core::text_sizes::ISO_TEXT_HEIGHTS);
    prj.pages[0].texts.push(openecraft_core::model::TextItem { id: 999_001, text: "Old".into(), size: 2.0, ..Default::default() });
    let mut h = History::new(&prj);
    let before = prj.clone();
    let go = |prj: &mut Project, h: &mut History, mode: &str| p.run_txn(p.command("upgrade_text_heights").unwrap(), h, prj, openecraft_core::engine::Origin::Mcp, false, json!({ "mode": mode }).as_object().unwrap()).map(|(v, _)| v);
    assert!(go(&mut prj, &mut h, "shrink").is_err());
    assert_eq!(prj, before);
    let done = go(&mut prj, &mut h, "scale_round").unwrap();
    assert_eq!((done["mode"].as_str(), done["already_iso"].as_bool()), (Some("scale_round"), Some(false)));
    assert!(is_iso(&prj));
    assert_eq!(prj.pages[0].texts.last().unwrap().size, 1.8);
    assert_eq!(h.undo_steps(), 1);
    // Run again on the marked project: nothing is scaled a second time.
    let again = go(&mut prj, &mut h, "scale").unwrap();
    assert_eq!(again["already_iso"].as_bool(), Some(true));
    assert_eq!((prj.pages[0].texts.last().unwrap().size, h.undo_steps()), (1.8, 1));
    h.undo(&mut prj);
    assert_eq!(prj, before);
    assert!(!is_iso(&prj));
    // Keep: the numbers stay, the mark is set.
    go(&mut prj, &mut h, "keep").unwrap();
    assert_eq!((prj.pages[0].texts.last().unwrap().size, is_iso(&prj)), (2.0, true));
}

#[test]
fn the_search_direction_of_the_project_and_of_a_page_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let set = step(&p, &prj, "set_setting", json!({ "key": "search_direction", "value": "up" }), true, &[]);
    assert_eq!(openecraft_core::settings::resolve(&set, openecraft_core::settings::SEARCH_DIRECTION).0, "Up");
    let page = step(&p, &set, "set_properties", json!({ "object": "page:1", "values": { "page.search_direction": "Left" } }), true, &[]);
    assert_eq!(openecraft_core::ops::search_direction(&page, 0), Some(openecraft_core::geom::p(-1.0, 0.0)));
    assert!(run(&mut demo_session(), "set_setting", json!({ "key": "search_direction", "value": "sideways" })).is_err());
}

/// F04.6: the syntax rules of tags are settings, and the check follows them.
#[test]
fn the_syntax_rules_of_tags_are_set_and_checked() {
    use crate::builtin::step_testing::{setup, step};
    let (p, mut prj) = setup();
    let id = prj.new_id();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), tag: "-k77".into(), ..Default::default() });
    prj.sync_device_ids();
    let found = |prj: &openecraft_core::model::Project| openecraft_core::tag_syntax::problems(prj).iter().filter(|i| i.message().contains("-k77")).count();
    assert_eq!(found(&prj), 0);
    let set = step(&p, &prj, "set_setting", json!({ "key": "tag_letter_characters", "value": "Capitals and digits" }), true, &[]);
    assert_eq!(found(&set), 1);
    let allowed = step(&p, &set, "set_setting", json!({ "key": "tag_special_characters", "value": "k" }), true, &[]);
    assert_eq!(found(&allowed), 0);
    assert!(run(&mut demo_session(), "set_setting", json!({ "key": "tag_prefix_digits", "value": "Sometimes" })).is_err());
}
