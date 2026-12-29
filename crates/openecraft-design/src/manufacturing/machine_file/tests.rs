use super::*;
use crate::model::manufacturing::Dialect;

fn shop_machine() -> Machine {
    let mut m = machines::builtin().remove(0);
    m.id = "shop_mill".into();
    m.name = "Ø mill of the shop".into();
    m.dialect = Dialect::Template;
    m.template = "extension = mpf\n[drill]\nX{x} Y{y}\n".into();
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
    for bad in ["", "[]", "{}", "{\"format\": \"openecraft-enclosure/1\"}", "{\"format\": \"openecraft-cnc-machine/1\"}"] {
        assert!(read(bad).is_err(), "{bad}");
    }
    let changed = |change: fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(&text).unwrap();
        change(&mut v);
        read(&v.to_string())
    };
    assert!(changed(|_| ()).is_ok());
    assert!(changed(|v| v["format"] = "openecraft-cnc-machine/2".into()).is_err());
    assert!(changed(|v| v["machine"]["id"] = "".into()).is_err());
    assert!(changed(|v| v["machine"]["dialect"] = "of_tomorrow".into()).is_err());
    assert!(changed(|v| v["machine"]["feed"] = (-1).into()).is_err());
    assert!(changed(|v| v["machine"]["feed"] = 1e300.into()).is_err());
    assert!(changed(|v| v["machine"]["tools"][0]["diameter"] = 0.into()).unwrap_err().contains("no size"));
    assert!(changed(|v| v["machine"]["tools"][1]["number"] = 1.into()).unwrap_err().contains("used twice"));
    assert!(changed(|v| v["machine"]["exceptions"][0]["tool"] = 99.into()).is_err());
    assert!(changed(|v| v["machine"]["program_name"] = "same".into()).is_err());
    assert!(changed(|v| v["machine"]["template"] = "[drill]\nX{nothing}".into()).unwrap_err().contains("line 2"));
}

#[test]
fn settings_of_a_newer_version_are_named() {
    let mut v: Value = serde_json::from_str(&write(&shop_machine()).unwrap()).unwrap();
    v["machine"]["coolant"] = true.into();
    v["machine"]["tools"][0]["lift"] = 5.into();
    v["machine"]["tools"][3]["lift"] = 5.into();
    let read = read(&v.to_string()).unwrap();
    assert_eq!(read.machine, shop_machine());
    assert_eq!(read.unknown, ["coolant", "tools.lift"]);
}
