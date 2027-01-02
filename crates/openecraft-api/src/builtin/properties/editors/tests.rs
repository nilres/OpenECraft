use super::*;
use crate::builtin::testing::*;
use crate::{Info, Origin, Plugin, PropertyForm, Text};

/// An editor that makes the mounting site of the hall and the field typed, and one that fails.
struct Halls;

impl Plugin for Halls {
    fn info(&self) -> Info {
        Info { id: "halls".into(), name: Text::Borrowed("Halls"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.property_dialog(
            "hall",
            "Hall and field",
            &["device.mounting_site"],
            |q| Ok(PropertyForm { title: Text::Owned(format!("Hall of {} objects, now {}", q.objects.len(), q.value)), fields: vec![optional("hall", Kind::Int, "Number of the hall")] }),
            |_, a| a.value("hall").map(|h| format!("Hall {h}")).ok_or_else(|| "no hall".to_string()),
        )
        .property_choices("broken", "Broken", &["device.mounting_site"], |_| Err("no list".into()));
        Ok(())
    }
}

/// Registers the editor `used_mounting_sites`, which is there already.
struct Again;

impl Plugin for Again {
    fn info(&self) -> Info {
        Info { id: "again".into(), name: Text::Borrowed("Again"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.property_choices("used_mounting_sites", "Again", &["device.mounting_site"], |_| Ok(vec![PropertyChoice::default()]));
        Ok(())
    }
}

/// -K1 with the mounting site "Hall 7", -K2 without one.
fn contactors() -> Session {
    let mut s = new_session();
    for (tag, x) in [("-K1", 40), ("-K2", 80)] {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "tag": tag, "x": x, "y": 40 })).unwrap();
    }
    run(&mut s, "set_properties", json!({ "object": "device:-K1", "values": { "device.mounting_site": "Hall 7" } })).unwrap();
    s
}

fn names(listed: &Value) -> Vec<&str> {
    listed.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect()
}

#[test]
fn the_mounting_sites_the_project_uses_are_offered() {
    let mut s = contactors();
    let before = s.project().unwrap().clone();
    let of = |key: &str| json!({ "editor": "used_mounting_sites", "object": "device:-K2", "key": key });
    let offered = run(&mut s, "get_property_editor", of("device.mounting_site")).unwrap();
    assert_eq!(offered["choices"], json!([{ "value": "Hall 7", "title": "" }]));
    assert!(run(&mut s, "get_property_editor", of("device.function_text")).is_err(), "not one of its properties");
    assert!(run(&mut s, "get_property_editor", of("function.mounting_site")).is_err(), "a device has no function property");
    assert!(run(&mut s, "get_property_editor", json!({ "editor": "none", "object": "device:-K2", "key": "device.mounting_site" })).is_err());
    assert_eq!(s.project().unwrap(), &before, "asking writes nothing");
    let listed = run(&mut s, "list_property_editors", json!({ "key": "function.mounting_site" })).unwrap();
    assert_eq!(names(&listed), ["used_mounting_sites"]);
    assert_eq!(listed[0]["dialog"], false);
}

#[test]
fn a_dialog_of_a_plugin_gives_its_fields_and_then_the_value() {
    let mut s = contactors();
    s.plugins.add(&Halls, Origin::BuiltIn).unwrap();
    assert_eq!(names(&run(&mut s, "list_property_editors", json!({ "key": "device.mounting_site" })).unwrap()), ["used_mounting_sites", "hall", "broken"]);
    let mut ask = |editor: &str, fields: Value| {
        let mut args = json!({ "editor": editor, "object": "device:-K1", "key": "device.mounting_site" });
        if !fields.is_null() {
            args["fields"] = fields;
        }
        run(&mut s, "get_property_editor", args)
    };
    let form = ask("hall", Value::Null).unwrap();
    assert_eq!((form["title"].as_str(), form["fields"][0]["name"].as_str()), (Some("Hall of 1 objects, now Hall 7"), Some("hall")));
    assert_eq!(ask("hall", json!({ "hall": 3 })).unwrap()["value"], "Hall 3");
    assert!(ask("hall", json!({ "hall": "three" })).is_err(), "the fields are checked like parameters");
    assert_eq!(ask("hall", json!({})).unwrap_err(), "no hall");
    assert_eq!(ask("broken", Value::Null).unwrap_err(), "no list");
}

#[test]
fn a_second_editor_of_the_same_name_is_refused_and_a_plugin_switched_off_offers_none() {
    let mut s = contactors();
    assert!(s.plugins.add(&Again, Origin::BuiltIn).is_err());
    s.plugins.add(&Halls, Origin::BuiltIn).unwrap();
    assert!(s.plugins.property_editors().any(|e| e.name == "hall"));
    s.plugins.set_enabled("halls", false);
    assert!(s.plugins.property_editors().all(|e| e.name != "hall"));
    let listed = run(&mut s, "list_property_editors", json!({})).unwrap();
    assert!(!names(&listed).contains(&"hall"));
}
