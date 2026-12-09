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
}
