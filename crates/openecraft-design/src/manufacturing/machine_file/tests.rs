use super::*;
use crate::model::manufacturing::Dialect;

fn shop_machine() -> Machine {
    let mut m = machines::builtin().remove(0);
    m.id = "shop_mill".into();
    m.name = "Ø mill of the shop".into();
    m.dialect = Dialect::Template;
    m.template = "extension = mpf\n[drill]\nX{x} Y{y} T{tool}\n".into();
    m.exceptions = vec![Exception { diameter: 4.1, tool: 4 }];
    m.program_name = "{enclosure_number}{number:3}".into();
    m.time_factor = 1.15;
    m
}

#[test]
fn a_machine_is_read_as_it_was_written() {
    for m in machines::builtin().into_iter().chain([shop_machine()]) {
        let read = read(&write(&m).unwrap()).unwrap();
        assert_eq!(read, Read { machine: m, unknown: Vec::new() });
    }
}

#[test]
fn a_wrong_file_is_refused() {
    let text = write(&shop_machine()).unwrap();
    for bad in ["", "[]", "{}", "{\"format\": \"openecraft-enclosure/1\"}", "{\"format\": \"openecraft-cnc-machine/1\"}", "{\"format\": \"openecraft-cnc-machine/1\", \"machine\": {}}"] {
        assert!(read(bad).is_err(), "{bad}");
    }
    let changed = |change: fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(&text).unwrap();
        change(&mut v);
        read(&v.to_string())
    };
    assert!(changed(|_| ()).is_ok());
    let refused = |change: fn(&mut Value), what: &str| {
        let e = changed(change).unwrap_err();
        assert!(e.contains(what), "{what}: {e}");
    };
    refused(|v| v["format"] = "openecraft-cnc-machine/2".into(), "no file");
    refused(|v| v["machine"]["dialect"] = "of_tomorrow".into(), "of_tomorrow");
    refused(|v| v["machine"]["name"] = "a\nb".into(), "name");
    refused(|v| v["machine"]["feed"] = (-1).into(), "feed");
    refused(|v| v["machine"]["feed"] = 0.into(), "feed");
    refused(|v| v["machine"]["rapid"] = 1e300.into(), "rapid");
    refused(|v| v["machine"]["tools"][0]["diameter"] = 0.into(), "size");
    refused(|v| v["machine"]["tools"][0]["diameter"] = 1e9.into(), "size");
    refused(|v| v["machine"]["tools"][1]["number"] = 1.into(), "used twice");
    refused(|v| v["machine"]["exceptions"][0]["tool"] = 99.into(), "T99");
    refused(|v| v["machine"]["exceptions"][0]["diameter"] = (-4).into(), "exceptions");
    refused(|v| v["machine"]["program_name"] = "same".into(), "same name");
    refused(|v| v["machine"]["template"] = "[drill]\nX{nothing}".into(), "line 2");
    // Also where the machine uses another format now.
    refused(|v| (v["machine"]["dialect"], v["machine"]["template"]) = ("iso".into(), "[drill]\nX{nothing}".into()), "line 2");
    // A setting that is missing is no default of this version.
    refused(|v| drop(v["machine"].as_object_mut().unwrap().remove("feed")), "feed");
    refused(|v| drop(v["machine"]["tools"][0].as_object_mut().unwrap().remove("kind")), "kind");
    assert!(read(&format!("{text}{}", " ".repeat(LONGEST))).unwrap_err().contains("too large"));
    assert!(read(&"[".repeat(100_000)).is_err());
}

#[test]
fn a_machine_that_would_be_refused_is_not_written() {
    assert!(write(&Machine { feed: f32::NAN, ..shop_machine() }).is_err());
    let twice = Machine { tools: machines::parse_tools("D4 T1; D5 T1").unwrap(), ..Default::default() };
    assert!(write(&twice).unwrap_err().contains("used twice"));
}

#[test]
fn settings_of_a_newer_version_are_named() {
    let mut v: Value = serde_json::from_str(&write(&shop_machine()).unwrap()).unwrap();
    v["author"] = "x".into();
    v["machine"]["coolant"] = true.into();
    v["machine"]["tools"][0]["lift"] = 5.into();
    v["machine"]["tools"][3]["lift"] = 5.into();
    let read = read(&v.to_string()).unwrap();
    assert_eq!(read.machine, shop_machine());
    assert_eq!(read.unknown, ["author", "machine.coolant", "machine.tools.lift"]);
}
