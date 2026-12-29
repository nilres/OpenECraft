use super::*;
use crate::builtin::testing::*;

fn demo() -> Session {
    demo_session()
}

#[test]
fn module_channels_are_listed_and_edited_independently() {
    use openecraft_core::model::SymbolInst;
    use openecraft_core::symbols::{Func,PlcChannelDef};
    use openecraft_core::symlib::UserSymbol;
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:module".into(),func:Func::Plc,
        plc_channels:(0..8).map(|i|PlcChannelDef {key:format!("c{i}"),index:i,input:Some(true),data_type:"Bool".into(),..Default::default()}).collect(),..Default::default()});
    prj.pages[0].symbols.push(SymbolInst {id:123,sym:"user:module".into(),tag:"-A1".into(),..Default::default()});
    let mut session=with_project(prj);
    let points=run(&mut session,"get_plc_points",json!({})).unwrap();
    assert_eq!(points.as_array().unwrap().len(),8);
    assert_eq!(points[3]["symbolic"],"");
    run(&mut session,"set_plc_channel",json!({"symbol":123,"channel":3,"address":"I12.3","symbolic":"Ready","comment":"Drive ready"})).unwrap();
    let points=run(&mut session,"get_plc_points",json!({})).unwrap();
    let edited=points.as_array().unwrap().iter().find(|p|p["channel"]==3).unwrap();
    assert_eq!(edited["address"],"I12.3");
    assert_eq!(edited["symbolic"],"Ready");
    let untouched=points.as_array().unwrap().iter().find(|p|p["channel"]==4).unwrap();
    assert_eq!(untouched["address"],"");
    assert!(run(&mut session,"set_plc_channel",json!({"symbol":123,"channel":8,"address":"I99.0"})).is_err());
    let hardware=run(&mut session,"set_plc_card",json!({"card":"-A1","rack":2})).unwrap();
    assert_eq!(hardware["addresses_changed"],0);
    let points=run(&mut session,"get_plc_points",json!({})).unwrap();
    assert_eq!(points.as_array().unwrap().iter().find(|p|p["channel"]==3).unwrap()["address"],"I12.3");
    assert_eq!(run(&mut session,"set_plc_card",json!({"card":"-A1","start_byte":42})).unwrap()["addresses_changed"],8);
}

#[test]
fn hardware_is_configured_and_changed() {
    let mut s = demo();
    let hw = run(&mut s, "get_plc_hardware", json!({})).unwrap();
    assert_eq!(hw["unassigned_cards"], json!(["-A1", "-A2"]));
    let hw = run(&mut s, "configure_plc_hardware", json!({ "cables": true })).unwrap();
    assert_eq!(hw["created"]["stations"], 1);
    assert_eq!(hw["created"]["cables"], 0, "a single station has no connections");
    assert_eq!(hw["stations"][0]["modules"][1]["card"], "-A2");
    assert_eq!(hw["stations"][0]["modules"][1]["slot"], 3);
    assert_eq!(hw["problems"], json!([]));

    let hw = run(&mut s, "set_station", json!({ "name": "PLC1", "scheme": "iec", "new_name": "Main" })).unwrap();
    assert_eq!(hw["addresses_changed"], 5);
    assert_eq!(hw["stations"][0]["name"], "Main");
    assert!(run(&mut s, "set_station", json!({ "name": "Main", "scheme": "x" })).unwrap_err().contains("Unknown address scheme"));

    run(&mut s, "set_station", json!({ "name": "ET1", "kind": "io_device", "device": "GEN.IM-PN", "network": "BUS_1", "controller": "Main", "address": "192.168.0.5" })).unwrap();
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "station": "ET1", "slot": 1, "start_byte": 4 })).unwrap();
    assert_eq!(hw["addresses_changed"], 2);
    assert!(run(&mut s, "set_plc_card", json!({ "card": "-A2", "station": "NONE" })).is_err());

    let hw = run(&mut s, "connect_ports", json!({ "a": "Main:X1 P2", "b": "ET1:X1 P1", "cable": "-W5" })).unwrap();
    assert_eq!(hw["connections"], json!([{ "network": "BUS_1", "a": "Main:X1 P2", "b": "ET1:X1 P1", "cable": "-W5" }]));
    assert!(hw["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("cable -W5 does not exist")));
    let hw = run(&mut s, "create_bus_cables", json!({})).unwrap();
    assert_eq!(hw["created"], 0, "the connection names a cable");
    run(&mut s, "connect_ports", json!({ "a": "Main:X1 P2", "b": "ET1:X1 P1", "create_cable": true })).unwrap();
    let hw = run(&mut s, "get_plc_hardware", json!({})).unwrap();
    let cable = hw["connections"][0]["cable"].as_str().unwrap().to_string();
    let bus = hw["bus_cables"].as_array().unwrap().iter().find(|c| c["cable"] == cable.as_str()).unwrap();
    assert_eq!((bus["bus"].as_str(), bus["connections"].as_u64()), (Some("profinet"), Some(1)));
    // Cards, remote I/O and connections refer to the station by ID: a rename changes only its name.
    let hw = run(&mut s, "set_station", json!({ "name": "Main", "new_name": "CPU" })).unwrap();
    assert_eq!((hw["stations"][1]["controller"].as_str(), hw["connections"][0]["a"].as_str()), (Some("CPU"), Some("CPU:X1 P2")));
    assert_eq!(hw["stations"][0]["modules"][0]["card"], "-A1");
    assert!(run(&mut s, "set_station", json!({ "name": "ET1", "controller": "NONE" })).unwrap_err().contains("No station"));
    // Stations and connections refer to the bus system by ID: a rename changes only its name.
    let hw = run(&mut s, "set_bus_system", json!({ "name": "BUS_1", "new_name": "PN/IE_1" })).unwrap();
    assert_eq!((hw["stations"][1]["network"].as_str(), hw["connections"][0]["network"].as_str()), (Some("PN/IE_1"), Some("PN/IE_1")));
    assert_eq!(hw["problems"], json!([]));
    run(&mut s, "set_bus_system", json!({ "name": "BUS_2" })).unwrap();
    assert!(run(&mut s, "set_bus_system", json!({ "name": "BUS_2", "new_name": "PN/IE_1" })).unwrap_err().contains("exists already"));
    assert!(run(&mut s, "set_station", json!({ "name": "ET1", "network": "NONE" })).unwrap_err().contains("No bus system"));
    run(&mut s, "set_bus_system", json!({ "name": "BUS_2", "remove": true })).unwrap();
    run(&mut s, "disconnect_port", json!({ "port": "ET1:X1 P1" })).unwrap();
    assert!(run(&mut s, "disconnect_port", json!({ "port": "ET1:X1 P1" })).is_err());
    let hw = run(&mut s, "set_bus_system", json!({ "name": "PN/IE_1", "remove": true })).unwrap();
    assert_eq!(hw["bus_systems"], json!([]));
    let hw = run(&mut s, "remove_station", json!({ "name": "ET1" })).unwrap();
    assert_eq!(hw["unassigned_cards"], json!(["-A2"]));
}

#[test]
fn stations_and_bus_systems_named_with_spaces_are_changed_not_duplicated() {
    use openecraft_core::plc_hw::{BusSystem, Station};
    let mut prj = Project::default();
    prj.plc.stations.push(Station { name: "PLC_1 ".into(), ..Default::default() });
    prj.plc.networks.push(BusSystem { name: "PN 1 ".into(), ..Default::default() });
    let mut s = with_project(prj);
    let hw = run(&mut s, "set_station", json!({ "name": "PLC_1 ", "scheme": "iec" })).unwrap();
    assert_eq!(hw["stations"].as_array().unwrap().len(), 1);
    assert_eq!((hw["stations"][0]["name"].as_str(), hw["stations"][0]["scheme"].as_str()), (Some("PLC_1 "), Some("iec")));
    let hw = run(&mut s, "set_station", json!({ "name": "PLC_1 ", "new_name": "PLC_1" })).unwrap();
    assert_eq!(hw["stations"][0]["name"], "PLC_1");
    let hw = run(&mut s, "set_bus_system", json!({ "name": "PN 1 ", "remove": true })).unwrap();
    assert_eq!(hw["bus_systems"], json!([]));
    assert!(run(&mut s, "set_station", json!({ "name": " " })).is_err(), "no new station without a name");
    assert!(run(&mut s, "set_bus_system", json!({ "name": " " })).is_err(), "no new bus system without a name");
    let mut prj = Project::default();
    prj.plc.stations.push(Station::default());
    let mut s = with_project(prj);
    let hw = run(&mut s, "set_station", json!({ "name": "", "scheme": "iec" })).unwrap();
    assert_eq!(hw["stations"].as_array().unwrap().len(), 1);
    assert_eq!((hw["stations"][0]["name"].as_str(), hw["stations"][0]["scheme"].as_str()), (Some(""), Some("iec")));
}

/// A station of an older file on a bus system that did not exist is on it once one of that name is made.
#[test]
fn a_bus_system_made_with_the_name_an_older_file_gave_takes_its_stations() {
    use openecraft_core::plc_hw::Station;
    let mut prj = Project::default();
    prj.plc.stations.push(Station { name: "PLC_1".into(), network_name: "PN1".into(), ..Default::default() });
    let mut s = with_project(prj);
    let missing = |hw: &Value| hw["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("bus system PN1 does not exist"));
    assert!(missing(&run(&mut s, "get_plc_hardware", json!({})).unwrap()));
    let hw = run(&mut s, "set_bus_system", json!({ "name": "PN1" })).unwrap();
    assert!(!missing(&hw), "{}", hw["problems"]);
    assert_eq!(hw["stations"][0]["network"], "PN1");
}

/// A card of an older file on a station that did not exist is on it once one of that name is made.
#[test]
fn a_station_made_with_the_name_an_older_file_gave_takes_its_cards() {
    use openecraft_core::model::PlcCard;
    let mut prj = Project::default();
    prj.plc_cards.insert("-A1".into(), PlcCard { station_name: "PLC_1".into(), ..Default::default() });
    let mut s = with_project(prj);
    let missing = |hw: &Value| hw["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("station PLC_1 does not exist"));
    assert!(missing(&run(&mut s, "get_plc_hardware", json!({})).unwrap()));
    let hw = run(&mut s, "set_station", json!({ "name": "PLC_1" })).unwrap();
    assert!(!missing(&hw), "{}", hw["problems"]);
    assert_eq!(hw["stations"][0]["modules"][0]["card"], "-A1");
}

#[test]
fn the_plc_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::SymbolInst;
    use openecraft_core::symbols::{Func, PlcChannelDef};
    use openecraft_core::symlib::UserSymbol;
    let (p, mut prj) = setup();
    prj.symbols.push(UserSymbol {
        key: "user:module".into(), func: Func::Plc,
        plc_channels: (0..8).map(|i| PlcChannelDef { key: format!("c{i}"), index: i, input: Some(true), data_type: "Bool".into(), ..Default::default() }).collect(),
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 123_456, sym: "user:module".into(), tag: "-A9".into(), ..Default::default() });
    let prj = step(&p, &prj, "set_plc_channel", json!({ "symbol": 123_456, "channel": 3, "address": "I12.3", "symbolic": "Ready" }), true, &[]);
    let prj = step(&p, &prj, "configure_plc_hardware", json!({ "cables": true }), true, &[]);
    let prj = step(&p, &prj, "set_station", json!({ "name": "PLC1", "scheme": "iec", "new_name": "Main" }), true, &[]);
    let prj = step(&p, &prj, "set_station", json!({ "name": "ET1", "kind": "io_device", "device": "GEN.IM-PN", "network": "BUS_1", "controller": "Main", "address": "192.168.0.5" }), true, &[]);
    let prj = step(&p, &prj, "set_plc_card", json!({ "card": "-A2", "station": "ET1", "slot": 1, "start_byte": 4 }), true, &[]);
    let prj = step(&p, &prj, "connect_ports", json!({ "a": "Main:X1 P2", "b": "ET1:X1 P1", "cable": "-W5" }), true, &[]);
    let prj = step(&p, &prj, "disconnect_port", json!({ "port": "ET1:X1 P1" }), true, &[]);
    let prj = step(&p, &prj, "connect_ports", json!({ "a": "Main:X1 P2", "b": "ET1:X1 P1" }), true, &[]);
    let prj = step(&p, &prj, "create_bus_cables", json!({}), true, &[]);
    let prj = step(&p, &prj, "set_bus_system", json!({ "name": "BUS_1", "remove": true }), true, &[]);
    step(&p, &prj, "remove_station", json!({ "name": "ET1" }), true, &[]);
}

#[test]
fn automationml_is_imported_as_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let configured = step(&p, &prj, "configure_plc_hardware", json!({}), true, &[]);
    let aml = openecraft_aml::aml::export(&configured, &openecraft_core::netlist::Netlist::build(&configured, true));
    let after = step(&p, &prj, "import_automationml", json!({ "text": aml }), true, &[]);
    assert_eq!(after.plc.stations.len(), 1);
    // The translations of the function texts come with it and go with it.
    let mut german = configured.clone();
    german.languages.targets = vec!["de".into()];
    let text = openecraft_core::plc::tags(&german, &openecraft_core::netlist::Netlist::build(&german, true)).into_iter().map(|(_, p)| p.function_text).find(|t| !t.is_empty()).unwrap();
    let untranslated = german.clone();
    german.languages.set(&text, "de", "Auf Deutsch");
    let file = openecraft_aml::aml::export(&german, &openecraft_core::netlist::Netlist::build(&german, true));
    let after = step(&p, &untranslated, "import_automationml", json!({ "text": file, "language": "en" }), true, &[]);
    assert_eq!(after.languages.translate(&text, "de"), "Auf Deutsch");
    let mut s = with_project(prj);
    let dry = run(&mut s, "import_automationml", json!({ "text": aml, "dry_run": true })).unwrap();
    assert_eq!((dry["system"].as_str(), dry["whole"].as_bool()), (Some("automationml"), Some(true)), "{dry}");
    assert!(dry["rows"].as_array().is_some_and(|r| !r.is_empty()));
    assert!(s.project().unwrap().plc.stations.is_empty(), "a dry run changes nothing");
    let hw = run(&mut s, "import_automationml", json!({ "text": aml })).unwrap();
    assert_eq!((hw["imported"]["stations"].as_u64(), hw["stations"][0]["modules"].as_array().map(Vec::len)), (Some(1), Some(2)));
    assert!(run(&mut s, "import_automationml", json!({ "text": "<x/>" })).is_err());
}

/// Roadmap 2.30 PR 3, done when: a rack with cards, channels and addresses is stored and reloaded,
/// and an address conflict of two of its cards is reported.
#[test]
fn a_rack_with_cards_is_stored_and_an_address_conflict_of_its_cards_is_reported() {
    let mut s = demo();
    run(&mut s, "configure_plc_hardware", json!({})).unwrap();
    let hw = run(&mut s, "set_rack", json!({ "station": "PLC1", "number": "0", "slots": 8, "part": "6ES7 390" })).unwrap();
    assert_eq!(hw["stations"][0]["racks"], json!([{ "number": "0", "slots": 8, "part": "6ES7 390", "cards": ["-A1", "-A2"] }]), "the configuration made rack 0, which is changed");
    for card in ["-A1", "-A2"] {
        run(&mut s, "set_plc_card", json!({ "card": card, "rack": 0, "device": "GEN.PLC-DIO16", "start_byte": 4, "output_byte": 4 })).unwrap();
    }
    let prj = s.project().unwrap();
    let rack = prj.plc.station("PLC1").unwrap().racks[0].id;
    assert!(rack != 0 && prj.plc_cards.values().all(|c| c.rack == rack));
    let hw = run(&mut s, "get_plc_hardware", json!({})).unwrap();
    assert_eq!(hw["stations"][0]["modules"][0]["rack"], 0);
    assert!(hw["problems"].as_array().unwrap().iter().any(|p| p == "Address ranges of -A1 and -A2 overlap"), "{}", hw["problems"]);
    // Saved and reloaded.
    let text = serde_json::to_string(s.project().unwrap()).unwrap();
    let mut again = with_project(serde_json::from_str(&text).unwrap());
    assert_eq!(run(&mut again, "get_plc_hardware", json!({})).unwrap(), hw);
    // A slot beyond the rack's, a rack the station lacks after it was removed.
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "slot": 8 })).unwrap();
    assert!(hw["problems"].as_array().unwrap().iter().any(|p| p == "PLC card -A2: slot 8 is beyond the 8 slots of rack 0 of PLC1"), "{}", hw["problems"]);
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "rack": 1 })).unwrap();
    assert_eq!(hw["stations"][0]["racks"][1]["number"], "1", "a rack number the station lacks makes the rack");
    let hw = run(&mut s, "remove_rack", json!({ "station": "PLC1", "number": "0" })).unwrap();
    assert_eq!(s.project().unwrap().plc_cards["-A1"].rack, 0, "its card stays on the station without rack");
    assert_eq!(hw["stations"][0]["racks"].as_array().unwrap().len(), 1);
    assert!(run(&mut s, "remove_rack", json!({ "station": "PLC1", "number": "0" })).unwrap_err().contains("No rack 0 in station PLC1"));
    assert!(run(&mut s, "set_rack", json!({ "station": "NONE", "number": "0" })).is_err());
}

/// Roadmap 2.30 PR 4, done when: two cards with overlapping output areas are reported.
#[test]
fn stored_address_areas_set_the_start_bytes_and_overlapping_ones_are_reported() {
    let mut s = demo();
    let hw = run(&mut s, "configure_plc_hardware", json!({})).unwrap();
    let areas = |hw: &Value, i: usize| hw["stations"][0]["modules"][i]["areas"].clone();
    assert_eq!((areas(&hw, 0), areas(&hw, 1)), (json!(["I0:16"]), json!(["Q0:16"])), "derived from the start bytes and the description");
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A1", "areas": "I0:16, Q2:8" })).unwrap();
    assert_eq!(areas(&hw, 0), json!(["I0:16", "Q2:8"]));
    assert_eq!(s.project().unwrap().plc_cards["-A1"].output_byte, Some(2), "the areas set the start bytes");
    assert!(hw["problems"].as_array().unwrap().is_empty(), "{}", hw["problems"]);
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "areas": "Q0:24" })).unwrap();
    assert!(hw["problems"].as_array().unwrap().iter().any(|p| p == "Address ranges of -A1 and -A2 overlap"), "{}", hw["problems"]);
    // A new start byte moves the stored areas with it.
    let mut hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "start_byte": 3 })).unwrap();
    hw.as_object_mut().unwrap().remove("addresses_changed");
    assert_eq!(areas(&hw, 1), json!(["Q3:24"]));
    assert!(hw["problems"].as_array().unwrap().is_empty(), "{}", hw["problems"]);
    // Saved and reloaded; empty text goes back to the derived areas.
    let text = serde_json::to_string(s.project().unwrap()).unwrap();
    let mut again = with_project(serde_json::from_str(&text).unwrap());
    assert_eq!(run(&mut again, "get_plc_hardware", json!({})).unwrap(), hw);
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "areas": "" })).unwrap();
    assert!(s.project().unwrap().plc_cards["-A2"].areas.is_empty());
    assert_eq!(areas(&hw, 1), json!(["Q3:16"]));
    assert!(run(&mut s, "set_plc_card", json!({ "card": "-A2", "areas": "X1:8" })).unwrap_err().contains("Invalid address area X1:8"));
}

#[test]
fn address_areas_are_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "configure_plc_hardware", json!({}), true, &[]);
    step(&p, &prj, "set_plc_card", json!({ "card": "-A1", "areas": "I4:16" }), true, &[]);
}

/// A project with the controller PLC1 on the PROFINET network PN and the drive -T1, which is no station.
fn with_drive() -> Session {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id: 123, sym: "motor".into(), tag: "-T1".into(), ..Default::default() });
    let mut s = with_project(prj);
    run(&mut s, "set_bus_system", json!({ "name": "PN" })).unwrap();
    run(&mut s, "set_station", json!({ "name": "PLC1", "device": "GEN.CPU-PN", "network": "PN", "address": "192.168.0.1" })).unwrap();
    s
}

#[test]
fn a_drive_without_station_joins_a_bus_through_its_port() {
    let mut s = with_drive();
    let hw = run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "X150 P1", "network": "PN", "address": "192.168.0.7" })).unwrap();
    assert_eq!(hw["bus_ports"], json!([{ "device": "-T1", "port": "X150 P1", "kind": "profinet", "network": "PN", "address": "192.168.0.7" }]));
    assert_eq!(hw["problems"], json!([]));
    let hw = run(&mut s, "connect_ports", json!({ "a": "PLC1:X1 P1", "b": "-T1:X150 P1", "create_cable": true })).unwrap();
    assert_eq!((&hw["connections"][0]["network"], &hw["connections"][0]["b"]), (&json!("PN"), &json!("-T1:X150 P1")));
    assert_eq!(hw["bus_cables"].as_array().unwrap().len(), 1);
    assert_eq!(hw["problems"], json!([]));
    // The connection refers to the ID: it follows a rename.
    let hw = run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "X150 P1", "new_name": "X1" })).unwrap();
    assert_eq!(hw["connections"][0]["b"], "-T1:X1");
    let hw = run(&mut s, "remove_bus_port", json!({ "device": "-T1", "port": "X1" })).unwrap();
    assert_eq!((&hw["bus_ports"], &hw["connections"]), (&json!([]), &json!([])));
}

#[test]
fn a_device_on_a_bus_is_checked_like_a_station() {
    let mut s = with_drive();
    let problems = |hw: Value| hw["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect::<Vec<_>>();
    run(&mut s, "set_station", json!({ "name": "ET1", "kind": "io_device", "device": "GEN.IM-PN", "network": "PN", "controller": "PLC1" })).unwrap();
    run(&mut s, "connect_ports", json!({ "a": "PLC1:X1 P1", "b": "ET1:X1 P1" })).unwrap();
    // Two ports of a device share its address; the address of the controller is taken.
    run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P1", "network": "PN", "address": "192.168.0.1" })).unwrap();
    let hw = run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P2", "network": "PN", "address": "192.168.0.1" })).unwrap();
    assert_eq!(problems(hw), ["Address 192.168.0.1 is used by PLC1 and -T1", "Device -T1 is not connected to bus PN"]);
    run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P2", "address": "192.168.0.9" })).unwrap();
    run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P1", "address": "192.168.0.9" })).unwrap();
    let hw = run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P1", "kind": "ethercat" })).unwrap();
    assert_eq!(problems(hw), ["-T1: port P1 is not a PROFINET port", "Device -T1 is not connected to bus PN"]);
    // Refused: no such device, the head of a station, a port the device lacks.
    assert!(run(&mut s, "set_bus_port", json!({ "device": "-T9", "port": "P1" })).unwrap_err().contains("No device -T9"));
    assert!(run(&mut s, "connect_ports", json!({ "a": "PLC1:X1 P1", "b": "-T1:P3" })).unwrap_err().contains("no bus port P3"));
    run(&mut s, "set_station", json!({ "name": "ET1", "tag": "-T1" })).unwrap();
    assert!(run(&mut s, "set_bus_port", json!({ "device": "-T1", "port": "P3" })).unwrap_err().contains("is the station ET1"));
}

/// A project with the PLC boxes -A1 to -A4 drawn and the non-PLC device -K1.
fn with_boxes() -> Session {
    use openecraft_core::model::SymbolInst;
    use openecraft_core::symbols::{Func, PlcChannelDef};
    use openecraft_core::symlib::UserSymbol;
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol {
        key: "user:module".into(), func: Func::Plc,
        plc_channels: (0..8).map(|i| PlcChannelDef { key: format!("c{i}"), index: i, input: Some(true), data_type: "Bool".into(), ..Default::default() }).collect(),
        ..Default::default()
    });
    for (i, tag) in ["-A1", "-A2", "-A3", "-A4"].into_iter().enumerate() {
        prj.pages[0].symbols.push(SymbolInst { id: 100 + i as u64, sym: "user:module".into(), tag: tag.into(), ..Default::default() });
    }
    prj.pages[0].symbols.push(SymbolInst { id: 200, sym: "motor".into(), tag: "-K1".into(), ..Default::default() });
    with_project(prj)
}

fn problems(hw: &Value) -> Vec<String> {
    hw["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
}

/// F10.1, done when: a project holds two configuration projects; a rack with a head station, three cards and a card
/// with two subdevices is edited, reordered by manual order, and a card that is not a PLC device is refused.
#[test]
fn a_rack_with_a_head_station_and_subdevices_is_ordered_in_two_configuration_projects() {
    let mut s = with_boxes();
    run(&mut s, "set_configuration_project", json!({ "name": "Line1" })).unwrap();
    run(&mut s, "set_configuration_project", json!({ "name": "Line2", "comment": "Packaging" })).unwrap();
    run(&mut s, "set_station", json!({ "name": "PLC1", "configuration": "Line1" })).unwrap();
    let hw = run(&mut s, "set_station", json!({ "name": "PLC2", "configuration": "Line2" })).unwrap();
    assert_eq!(hw["configurations"], json!([{ "name": "Line1", "comment": "", "stations": ["PLC1"] }, { "name": "Line2", "comment": "Packaging", "stations": ["PLC2"] }]));
    assert!(problems(&hw).contains(&"Configuration project Line1 has no CPU on a main rack".to_string()), "{:?}", problems(&hw));
    // The head station and three cards on rack 0 of PLC1.
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "rack": 0, "slot": 1, "start_byte": 0, "cpu": true, "cpu_name": "CPU1" })).unwrap();
    for (card, slot) in [("-A2", 2), ("-A3", 3), ("-A4", 4)] {
        run(&mut s, "set_plc_card", json!({ "card": card, "station": "PLC1", "rack": 0, "slot": slot, "start_byte": slot, "on_head": true })).unwrap();
    }
    run(&mut s, "set_plc_subdevice", json!({ "card": "-A3", "index": 1, "name": "Counter", "position": "1", "input_start": 20, "input_bits": 32 })).unwrap();
    let hw = run(&mut s, "set_plc_subdevice", json!({ "card": "-A3", "index": 2, "name": "Safety", "position": "2", "file_index": "M/1000", "safety_source": "1", "safety_target": "200" })).unwrap();
    let rack = &hw["stations"][0]["racks"][0];
    assert_eq!(rack["cards"], json!(["-A1", "-A2", "-A3", "-A4"]), "by slot before any move");
    let a3 = hw["stations"][0]["modules"].as_array().unwrap().iter().find(|m| m["card"] == "-A3").unwrap();
    assert_eq!(a3["on_head"], true);
    assert_eq!(a3["subdevices"][1], json!({ "index": 2, "name": "Safety", "position": "2", "safety_source": "1", "safety_target": "200", "file_index": "M/1000" }));
    assert_eq!(hw["stations"][0]["modules"][0]["cpu_name"], "CPU1");
    // Reordered by manual order, then numbered in that order.
    run(&mut s, "move_plc_card", json!({ "card": "-A4", "before": "-A2" })).unwrap();
    let hw = run(&mut s, "number_rack", json!({ "station": "PLC1", "number": "0", "start": 1 })).unwrap();
    assert_eq!(hw["stations"][0]["racks"][0]["cards"], json!(["-A1", "-A4", "-A2", "-A3"]));
    assert_eq!(hw["numbered"], 4);
    assert_eq!(s.project().unwrap().plc_cards["-A4"].slot, "2");
    assert_eq!(problems(&hw), ["Configuration project Line2 has no CPU on a main rack"]);
    // Saved and reloaded.
    let text = serde_json::to_string(s.project().unwrap()).unwrap();
    let mut again = with_project(serde_json::from_str(&text).unwrap());
    let mut hw = hw;
    hw.as_object_mut().unwrap().retain(|k, _| k != "numbered" && k != "addresses_changed");
    assert_eq!(run(&mut again, "get_plc_hardware", json!({})).unwrap(), hw);
    // A device that is not a PLC box, a card of another rack, a subdevice out of range.
    assert!(run(&mut s, "set_plc_card", json!({ "card": "-K1", "station": "PLC1" })).unwrap_err().contains("-K1 is not a PLC device"));
    assert!(run(&mut s, "set_plc_card", json!({ "card": "-X9" })).unwrap_err().contains("is not a PLC device"));
    assert!(run(&mut s, "set_plc_subdevice", json!({ "card": "-A3", "index": 13, "name": "x" })).is_err());
    assert!(run(&mut s, "set_plc_subdevice", json!({ "card": "-A3", "index": 3, "file_index": "1000" })).unwrap_err().contains("needs the prefix"));
    assert!(run(&mut s, "set_plc_card", json!({ "card": "-A1", "cpu_name": "CPU.1" })).unwrap_err().contains("must not contain a period"));
    assert!(run(&mut s, "set_configuration_project", json!({ "name": "A.B" })).unwrap_err().contains("must not contain a period"));
    assert!(run(&mut s, "set_station", json!({ "name": "PLC1", "configuration": "None" })).unwrap_err().contains("No configuration project None"));
    // A rename changes only the name; a removed one leaves its stations without one.
    let hw = run(&mut s, "set_configuration_project", json!({ "name": "Line1", "new_name": "Main" })).unwrap();
    assert_eq!(hw["stations"][0]["configuration"], "Main");
    let hw = run(&mut s, "set_configuration_project", json!({ "name": "Line2", "remove": true })).unwrap();
    assert_eq!((hw["stations"][1]["configuration"].as_str(), hw["configurations"].as_array().map(Vec::len)), (Some(""), Some(1)));
    let hw = run(&mut s, "set_plc_subdevice", json!({ "card": "-A3", "index": 1, "remove": true })).unwrap();
    assert_eq!(hw["stations"][0]["modules"].as_array().unwrap().iter().find(|m| m["card"] == "-A3").unwrap()["subdevices"].as_array().map(Vec::len), Some(1));
}

#[test]
fn the_plc_structure_is_checked() {
    let mut s = with_boxes();
    run(&mut s, "set_configuration_project", json!({ "name": "Line1" })).unwrap();
    run(&mut s, "set_station", json!({ "name": "PLC1", "configuration": "Line1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "rack": 0, "slot": 1, "start_byte": 0, "cpu": true, "cpu_name": "CPU1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A2", "station": "PLC1", "rack": 0, "slot": 2, "start_byte": 1, "cpu": true, "cpu_name": "CPU1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A3", "station": "PLC1", "rack": 1, "slot": 1, "start_byte": 2, "on_head": true })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A4", "station": "PLC1", "rack": 0, "slot": 3, "start_byte": 3, "cpu": true })).unwrap();
    run(&mut s, "set_plc_subdevice", json!({ "card": "-A4", "index": 1, "name": "A", "position": "1" })).unwrap();
    let hw = run(&mut s, "set_plc_subdevice", json!({ "card": "-A4", "index": 2, "position": "1" })).unwrap();
    assert_eq!(problems(&hw), [
        "PLC card -A4 is a CPU without a CPU name",
        "CPU name CPU1 is used by -A1 and -A2",
        "PLC card -A3 is placed on a head station its rack does not have",
        "PLC card -A4: subdevices 1 and 2 have the position 1",
        "PLC card -A4: subdevice 2 needs a name and a position",
    ]);
}

#[test]
fn the_plc_structure_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "configure_plc_hardware", json!({}), true, &[]);
    let prj = step(&p, &prj, "set_configuration_project", json!({ "name": "Line1" }), true, &[]);
    let prj = step(&p, &prj, "set_station", json!({ "name": "PLC1", "configuration": "Line1" }), true, &[]);
    let prj = step(&p, &prj, "set_plc_card", json!({ "card": "-A1", "cpu": true, "cpu_name": "CPU1" }), true, &[]);
    let prj = step(&p, &prj, "set_plc_subdevice", json!({ "card": "-A2", "index": 1, "name": "Counter", "position": "1" }), true, &[]);
    let prj = step(&p, &prj, "move_plc_card", json!({ "card": "-A2", "before": "-A1" }), true, &[]);
    step(&p, &prj, "number_rack", json!({ "station": "PLC1", "number": "0" }), true, &[]);
}

/// A card -A1 with two inputs, two card supply points and an input of its subdevice 2, and two motors of drives.
fn with_supply_and_drives() -> Session {
    with_project(supply_and_drives())
}

fn supply_and_drives() -> Project {
    use openecraft_core::model::{DeviceData, PartRef, SymbolInst};
    let mut prj = Project::default();
    prj.parts.push(openecraft_core::parts::Part { number: "GEN.SERVO".into(), drive_device_type: "Synchronous motor".into(), ..Default::default() });
    prj.devices.insert("-M1".into(), DeviceData { parts: vec![PartRef { number: "GEN.SERVO".into(), count: 1, ..Default::default() }], ..Default::default() });
    let symbols = &mut prj.pages[0].symbols;
    for (id, tag, sym, x) in [(10, "-M1", "motor3", 0.0), (11, "-M2", "motor3", 20.0)] {
        symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: openecraft_core::geom::p(x, 100.0), ..Default::default() });
    }
    for (id, x) in [(20, 0.0), (21, 10.0), (22, 20.0), (23, 30.0), (24, 40.0)] {
        symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), function_text: if id == 22 || id == 23 { "24 V DC".into() } else { String::new() }, pos: openecraft_core::geom::p(x, 0.0), ..Default::default() });
    }
    prj
}

fn point(points: &Value, id: u64) -> Value {
    points.as_array().unwrap().iter().find(|p| p["symbol"] == id).unwrap_or_else(|| panic!("no point {id}: {points}")).clone()
}

#[test]
fn card_supply_points_are_told_apart_and_a_point_of_a_subdevice_is_addressed_from_its_start_byte() {
    let mut s = with_supply_and_drives();
    run(&mut s, "set_plc_subdevice", json!({ "card": "-A1", "index": 2, "name": "Counter", "position": "2", "input_start": 20 })).unwrap();
    for id in [22, 23] {
        assert_eq!(run(&mut s, "set_plc_point", json!({ "symbol": id, "group": "card_supply" })).unwrap()["group"], "card_supply");
    }
    let set = run(&mut s, "set_plc_point", json!({ "symbol": 24, "subdevice": 2, "readdress": true })).unwrap();
    assert_eq!((set["subdevice"].as_u64(), set["address"].as_str()), (Some(2), Some("I20.0")));
    let points = run(&mut s, "get_plc_points", json!({})).unwrap();
    assert_eq!([20, 21].map(|id| point(&points, id)["address"].as_str().unwrap().to_string()), ["I0.0", "I0.1"], "the card counts without its supply points");
    for id in [22, 23] {
        let p = point(&points, id);
        assert_eq!((p["kind"].as_str(), p["group"].as_str(), p["input"].is_null(), p["address"].as_str(), p["comment"].as_str()), (Some("CS"), Some("card_supply"), true, Some(""), Some("24 V DC")));
    }
    assert_eq!((point(&points, 20)["kind"].as_str(), point(&points, 24)["subdevice"].as_u64()), (Some("DI"), Some(2)));
    assert!(problems(&run(&mut s, "get_plc_hardware", json!({})).unwrap()).is_empty());

    // Saved and read again, the points keep their group and subdevice.
    let text = serde_json::to_string(s.project().unwrap()).unwrap();
    let mut again = with_project(serde_json::from_str(&text).unwrap());
    assert_eq!(run(&mut again, "get_plc_points", json!({})).unwrap(), points);

    run(&mut s, "set_plc_point", json!({ "symbol": 20, "subdevice": 5 })).unwrap();
    assert!(problems(&run(&mut s, "get_plc_hardware", json!({})).unwrap()).iter().any(|p| p.contains("names subdevice 5")));
    run(&mut s, "set_plc_point", json!({ "symbol": 22, "group": "io" })).unwrap();
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 22)["kind"], "DI");
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 10, "group": "io" })).is_err(), "a motor is no PLC point");
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 21, "group": "signal" })).unwrap_err().contains("Unknown function definition group"));
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 21, "subdevice": 13 })).is_err());
}

#[test]
fn a_supply_point_loses_its_address_and_a_subdevice_without_a_start_byte_counts_with_its_card() {
    let mut s = with_supply_and_drives();
    run(&mut s, "set_plc_subdevice", json!({ "card": "-A1", "index": 1, "name": "Inputs", "position": "1" })).unwrap();
    run(&mut s, "set_plc_point", json!({ "symbol": 21, "subdevice": 1, "readdress": true })).unwrap();
    let addresses = |s: &mut Session| {
        let points = run(s, "get_plc_points", json!({})).unwrap();
        [20, 21, 22, 23, 24].map(|id| point(&points, id)["address"].as_str().unwrap().to_string())
    };
    assert_eq!(addresses(&mut s), ["I0.0", "I0.1", "I0.2", "I0.3", "I0.4"], "no address twice");
    assert_eq!(run(&mut s, "set_plc_point", json!({ "symbol": 22, "group": "card_supply" })).unwrap()["address"], "");
    run(&mut s, "set_plc_point", json!({ "symbol": 20, "readdress": true })).unwrap();
    assert_eq!(addresses(&mut s), ["I0.0", "I0.1", "", "I0.2", "I0.3"]);
}

#[test]
fn functions_are_listed_by_drive_with_the_device_type_of_their_part() {
    let mut s = with_supply_and_drives();
    assert_eq!(run(&mut s, "set_drive", json!({ "symbol": 10, "drive": "Axis 1" })).unwrap()["device_type"], "Synchronous motor");
    run(&mut s, "set_drive", json!({ "symbol": 11, "drive": "Axis 1", "device_type": "Encoder" })).unwrap();
    let set = run(&mut s, "set_drive", json!({ "symbol": 10, "drive": "Axis 2" })).unwrap();
    assert_eq!(set["drives"], json!([{ "index": 1, "drive": "Axis 1" }, { "index": 2, "drive": "Axis 2" }]));
    assert_eq!(run(&mut s, "set_drive", json!({ "symbol": 10, "drive": "Axis 2" })).unwrap()["drives"], set["drives"], "a drive the function is in already");
    let drives = run(&mut s, "get_drives", json!({})).unwrap();
    let tags = |d: &Value| d["functions"].as_array().unwrap().iter().map(|f| format!("{} {}", f["tag"].as_str().unwrap(), f["device_type"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(drives.as_array().unwrap().iter().map(|d| d["drive"].as_str().unwrap()).collect::<Vec<_>>(), ["Axis 1", "Axis 2"]);
    assert_eq!(tags(&drives[0]), ["-M1 Synchronous motor", "-M2 Encoder"]);
    assert_eq!(tags(&drives[1]), ["-M1 Synchronous motor"]);

    run(&mut s, "set_drive", json!({ "symbol": 10, "index": 1, "drive": "" })).unwrap();
    let drives = run(&mut s, "get_drives", json!({})).unwrap();
    assert_eq!(tags(&drives[0]), ["-M2 Encoder"]);
    assert!(run(&mut s, "set_drive", json!({ "symbol": 10, "index": 65, "drive": "x" })).is_err());
    assert!(run(&mut s, "set_drive", json!({ "symbol": 999, "drive": "x" })).is_err());
    assert!(run(&mut s, "set_drive", json!({ "symbol": 10, "drive": "" })).is_err(), "taken out of which drive?");
    assert!(run(&mut s, "set_drive", json!({ "symbol": 10, "index": 2 })).is_err(), "an index without a drive");
}

#[test]
fn the_point_and_drive_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), supply_and_drives());
    let prj = step(&p, &prj, "set_plc_point", json!({ "symbol": 22, "group": "card_supply", "subdevice": 1 }), true, &[]);
    let prj = step(&p, &prj, "set_drive", json!({ "symbol": 10, "drive": "Axis 1", "device_type": "Converter" }), true, &[]);
    let prj = step(&p, &prj, "set_station", json!({ "name": "PLC1" }), true, &[]);
    let prj = step(&p, &prj, "set_plc_card", json!({ "card": "-A1", "station": "PLC1" }), true, &[]);
    step(&p, &prj, "address_station", json!({ "station": "PLC1", "input_start": 12 }), true, &[]);
}

#[test]
fn a_card_put_on_another_rack_leaves_its_place_and_only_cards_of_the_rack_are_numbered() {
    let mut s = with_boxes();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    for (card, rack, slot) in [("-A1", 0, 1), ("-A2", 0, 2), ("-A3", 1, 1), ("-A4", 1, 2)] {
        run(&mut s, "set_plc_card", json!({ "card": card, "station": "PLC1", "rack": rack, "slot": slot })).unwrap();
    }
    run(&mut s, "move_plc_card", json!({ "card": "-A2", "before": "-A1" })).unwrap();
    run(&mut s, "move_plc_card", json!({ "card": "-A4", "before": "-A3" })).unwrap();
    // The same rack again keeps the place, another one does not.
    run(&mut s, "set_plc_card", json!({ "card": "-A2", "rack": 0 })).unwrap();
    assert!(!s.project().unwrap().plc_cards["-A2"].sort_key.is_empty());
    let hw = run(&mut s, "set_plc_card", json!({ "card": "-A2", "rack": 1 })).unwrap();
    assert!(s.project().unwrap().plc_cards["-A2"].sort_key.is_empty());
    assert_eq!(hw["stations"][0]["racks"][1]["cards"], json!(["-A4", "-A3", "-A2"]));
    assert!(run(&mut s, "number_rack", json!({ "station": "PLC1", "number": "1", "cards": "-A3, -A1" })).unwrap_err().contains("-A1 is not on rack 1"));
}

#[test]
fn a_device_with_a_plc_part_is_a_card_before_it_is_drawn() {
    use openecraft_core::model::{DeviceData, PartRef};
    let mut prj = Project::default();
    prj.parts.push(openecraft_core::parts::Part { number: "CPU-1".into(), group: "PLC".into(), ..Default::default() });
    prj.devices.insert("-A9".into(), DeviceData { parts: vec![PartRef { number: "CPU-1".into(), count: 1, ..Default::default() }], ..Default::default() });
    let mut s = with_project(prj);
    run(&mut s, "set_plc_card", json!({ "card": "-A9", "cpu": true, "cpu_name": "CPU1" })).unwrap();
    assert!(s.project().unwrap().plc_cards["-A9"].cpu);
}

/// A part with functions of PLC points makes a PLC device, drawn or not: the commands and the PLC tab ask the same.
#[test]
fn a_device_with_plc_functions_is_a_plc_device() {
    let mut prj = templates_card();
    assert!(openecraft_core::plc_hw::is_plc_device(&prj, "-A3"));
    prj.pages[0].symbols.clear();
    assert!(openecraft_core::plc_hw::is_plc_device(&prj, "-A3"));
    prj.parts.clear();
    assert!(!openecraft_core::plc_hw::is_plc_device(&prj, "-A3") && !openecraft_core::plc_hw::is_plc_device(&prj, ""));
}

/// The report of the racks lists the cards of every rack in the order of its table with their card name and roles.
#[test]
fn the_rack_report_lists_the_cards_in_table_order() {
    let mut s = with_boxes();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "rack": 0, "slot": 1, "cpu": true, "cpu_name": "CPU1", "description": " Head " })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A2", "station": "PLC1", "rack": 0, "slot": 2, "power_supply": true, "on_head": true })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A3", "station": "PLC1", "rack": 0, "slot": 3 })).unwrap();
    run(&mut s, "move_plc_card", json!({ "card": "-A3", "before": "-A1" })).unwrap();
    let prj = s.project().unwrap();
    assert_eq!(prj.plc_cards["-A1"].description, "Head");
    let table = openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || (s.plugins.report("plc_racks").unwrap().run)(prj, &openecraft_core::analysis::Analysis::build(prj)).unwrap());
    assert_eq!(table.rows, [
        ["PLC1", "0", "3", "-A3", "", "", ""],
        ["PLC1", "0", "1", "-A1", "", "Head", "CPU"],
        ["PLC1", "0", "2", "-A2", "", "", "Power supply, On the head station"],
    ]);
}

/// The address space lists the areas of the cards, what is taken in them and the free areas between.
#[test]
fn the_address_space_report_shows_the_cards_and_the_gaps() {
    let mut s = with_supply_and_drives();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "slot": 2, "areas": "I4:16" })).unwrap();
    let prj = s.project().unwrap();
    let table = openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || (s.plugins.report("plc_address_space").unwrap().run)(prj, &openecraft_core::analysis::Analysis::build(prj)).unwrap());
    assert_eq!(table.rows[0], ["PLC1", "Input", "0", "3", "Free", "0", "32"]);
    assert_eq!(table.rows[1][..5], ["PLC1", "Input", "4", "5", "-A1"]);
}

/// A card -A3 whose part has function templates with channels and signal ranges, two of its points placed:
/// analog input 1 (symbol 30) and the multi-function point 3 (symbol 31).
fn card_with_templates() -> Session {
    with_project(templates_card())
}

fn templates_card() -> Project {
    use openecraft_core::model::{DeviceData, PartRef, SymbolInst};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let t = |kind, pins: &str, channel: &str, signal_type: &str, range: &str| FunctionTemplate {
        channel: channel.into(), signal_type: signal_type.into(), signal_range: range.into(), ..FunctionTemplate::new(kind, pins)
    };
    let mut prj = Project::default();
    let functions = vec![t(FnKind::PlcAnalogInput, "1", "CH0", "AI", "4-20 mA"), t(FnKind::PlcAnalogInput, "2", "CH1", "AI", "0-10 V"), t(FnKind::PlcInput, "3", "CH2", "DI/DO", "24 V DC")];
    prj.parts.push(Part { number: "AI2DIQ1".into(), functions, ..Default::default() });
    prj.devices.insert("-A3".into(), DeviceData { parts: vec![PartRef { number: "AI2DIQ1".into(), count: 1, ..Default::default() }], ..Default::default() });
    for (id, sym, pin, x) in [(30, "plc_ai", "1", 0.0), (31, "plc_in", "3", 20.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-A3".into(), pins: vec![pin.into()], pos: openecraft_core::geom::p(x, 0.0), ..Default::default() });
    }
    prj
}

#[test]
fn a_card_from_a_part_with_templates_offers_channels_with_signal_ranges() {
    let mut s = card_with_templates();
    let points = run(&mut s, "get_plc_points", json!({})).unwrap();
    let ai = point(&points, 30);
    assert_eq!((ai["designation"].as_str(), ai["signal_type"].as_str(), ai["signal_range"].as_str(), ai["placed"].as_bool()), (Some("CH0"), Some("AI"), Some("4-20 mA"), Some(true)));
    // The point's own values win over the template's.
    let set = run(&mut s, "set_plc_point", json!({ "symbol": 30, "signal_range": "0-20 mA", "channel": "AI0", "data_type": "INT" })).unwrap();
    assert_eq!((set["channel"].as_str(), set["signal_range"].as_str(), set["signal_type"].as_str(), set["data_type"].as_str()), (Some("AI0"), Some("0-20 mA"), Some("AI"), Some("INT")));
    let ai = point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 30);
    assert_eq!((ai["designation"].as_str(), ai["signal_range"].as_str(), ai["data_type"].as_str()), (Some("AI0"), Some("0-20 mA"), Some("INT")));
    // The template of the second analog input is offered as an unplaced point of the card, with its signal range.
    let unplaced = openecraft_core::unplaced::plc_channels(s.project().unwrap());
    assert_eq!(unplaced.len(), 1, "{unplaced:?}");
    assert_eq!((unplaced[0].symbol, unplaced[0].pins.clone()), ("plc_ai", vec!["2".to_string()]));
    assert!(unplaced[0].title.contains("CH1") && unplaced[0].title.contains("0-10 V"), "{}", unplaced[0].title);
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 30, "signal_type": "XX" })).unwrap_err().contains("Unknown signal type"));
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 30, "signal_type": "DI/XX" })).is_err());
}

#[test]
fn a_point_with_two_functions_shows_both() {
    let mut s = card_with_templates();
    let points = run(&mut s, "get_plc_points", json!({})).unwrap();
    assert_eq!((point(&points, 31)["kind"].as_str(), point(&points, 31)["signal_type"].as_str()), (Some("DI/DO"), Some("DI/DO")));
    run(&mut s, "set_plc_point", json!({ "symbol": 31, "signal_type": "DO" })).unwrap();
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 31)["kind"], "DI", "a single signal type keeps the symbol's direction");
    let set = run(&mut s, "set_plc_point", json!({ "symbol": 31, "signal_type": "do / di" })).unwrap();
    assert_eq!(set["signal_type"], "DI/DO", "as the property lists it");
    assert!(run(&mut s, "set_plc_point", json!({ "symbol": 31, "signal_type": "DI/DI" })).is_err());
    run(&mut s, "set_plc_point", json!({ "symbol": 30, "signal_type": "AI/AO" })).unwrap();
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 30)["kind"], "AI/AO");
}

#[test]
fn a_point_without_a_placed_symbol_stays_in_the_project_and_is_listed() {
    let mut s = card_with_templates();
    let set = run(&mut s, "set_plc_card_point", json!({ "card": "-A3", "designation": "4", "channel": "CH3", "signal_type": "DO", "signal_range": "24 V DC", "address": "Q8.0", "comment": "Horn" })).unwrap();
    assert_eq!((set["placed"].as_bool(), set["channel"].as_str()), (Some(false), Some("CH3")));
    let kept = |s: &mut Session| run(s, "get_plc_points", json!({})).unwrap().as_array().unwrap().iter().filter(|p| p["placed"] == false).cloned().collect::<Vec<_>>();
    assert_eq!(kept(&mut s).len(), 1);
    assert_eq!(kept(&mut s)[0]["address"], "Q8.0");
    let unplaced = openecraft_core::unplaced::plc_channels(s.project().unwrap());
    let horn = unplaced.iter().find(|u| u.pins == ["4"]).expect("listed as unplaced");
    assert_eq!((horn.symbol, horn.label.as_str()), ("plc_out", "Q8.0"));

    // Saved and read again, it stays.
    let text = serde_json::to_string(s.project().unwrap()).unwrap();
    let mut again = with_project(serde_json::from_str(&text).unwrap());
    assert_eq!(kept(&mut again), kept(&mut s));

    // Placed, the point takes the channel data it lacks from the kept one and leaves the list.
    let mut prj = s.project().unwrap().clone();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id: 32, sym: "plc_out".into(), tag: "-A3".into(), pins: vec!["4".into()], label: "Q8.0".into(), ..Default::default() });
    let mut s = with_project(prj);
    assert!(kept(&mut s).is_empty());
    let p = point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 32);
    assert_eq!((p["designation"].as_str(), p["signal_range"].as_str()), (Some("CH3"), Some("24 V DC")));

    assert!(run(&mut s, "set_plc_card_point", json!({ "card": "-A3", "designation": "4", "remove": true })).unwrap()["removed"].as_bool().unwrap());
    assert!(run(&mut s, "set_plc_card_point", json!({ "card": "-A3", "designation": "4", "remove": true })).is_err());
    assert!(run(&mut s, "set_plc_card_point", json!({ "card": "-M7", "designation": "1" })).unwrap_err().contains("is not a PLC device"));
    assert!(run(&mut s, "set_plc_card_point", json!({ "card": "-A3", "designation": " " })).is_err());
}

#[test]
fn a_direction_without_templates_keeps_its_free_addresses() {
    use openecraft_core::model::devdesc::{DeviceDescription, ModuleKind};
    let mut prj = templates_card();
    prj.pages[0].symbols.clear();
    prj.parts[0].functions.retain(|t| t.kind == openecraft_core::parts::FnKind::PlcInput);
    prj.parts[0].functions[0].signal_type = "DI".into();
    prj.plc.descriptions.push(DeviceDescription { id: "MIX".into(), kind: ModuleKind::DigitalMixed, inputs: 2, outputs: 2, ..Default::default() });
    prj.plc_cards.entry("-A3".into()).or_default().device = "MIX".into();
    let offered = |prj: &Project| openecraft_core::unplaced::plc_channels(prj).into_iter().map(|u| (u.symbol, u.pins)).collect::<Vec<_>>();
    let output = ("plc_out", Vec::<String>::new());
    assert_eq!(offered(&prj), [("plc_in", vec!["3".to_string()]), output.clone(), output]);
    // A point of two functions serves the outputs too.
    prj.parts[0].functions[0].signal_type = "DI/DO".into();
    assert_eq!(offered(&prj), [("plc_in", vec!["3".to_string()])]);
}

#[test]
fn an_analog_point_is_exported_with_the_data_type_chosen_for_it() {
    let mut prj = templates_card();
    prj.pages[0].symbols[0].label = "IW64".into();
    prj.put_function_value(30, "plc.data_type", "WORD");
    let nl = openecraft_core::netlist::Netlist::build(&prj, true);
    let table = openecraft_core::plc::symbol_table(&prj, &nl);
    assert!(table.contains(";WORD;%IW64;"), "{table}");
}

#[test]
fn the_card_point_command_makes_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::step;
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), templates_card());
    let prj = step(&p, &prj, "set_plc_card_point", json!({ "card": "-A3", "designation": "4", "signal_range": "24 V DC" }), true, &[]);
    step(&p, &prj, "set_plc_point", json!({ "symbol": 30, "signal_range": "0-20 mA" }), true, &[]);
}

/// A station addressed in one run: the preview changes nothing, a clash is refused as a whole, the run is one step and
/// a point left out keeps its address.
#[test]
fn a_station_is_addressed_in_one_step_after_a_preview() {
    let mut s = with_supply_and_drives();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "slot": 2, "readdress": true })).unwrap();
    assert_eq!(run(&mut s, "set_plc_point", json!({ "symbol": 21, "not_addressed": true })).unwrap()["not_addressed"], true);
    let address = |s: &mut Session, id: u64| point(&run(s, "get_plc_points", json!({})).unwrap(), id)["address"].as_str().unwrap().to_string();
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    let dry = run(&mut s, "address_station", json!({ "station": "PLC1", "input_start": 30, "dry_run": true })).unwrap();
    assert_eq!((dry["cards"][0]["input_after"].as_u64(), dry["kept"].as_u64(), dry["conflicts"].as_array().unwrap().len()), (Some(30), Some(1), 0));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before);
    let done = run(&mut s, "address_station", json!({ "station": "PLC1", "input_start": 30 })).unwrap();
    assert_eq!(done["points"], dry["points"]);
    assert_eq!([20, 21, 22].map(|id| address(&mut s, id)), ["I30.0", "I0.1", "I30.1"]);
    // The bytes of a card of the remote station stand against a run.
    let mut prj = s.project().unwrap().clone();
    let controller = prj.plc.station_id("PLC1");
    prj.plc.stations.push(Station { id: 900, name: "ET1".into(), kind: StationKind::IoDevice, controller, ..Default::default() });
    prj.plc_cards.insert("-A2".into(), openecraft_core::model::PlcCard { station: 900, areas: vec![plc_hw::AddressArea::new(true, 40, 8)], start_byte: 40, ..Default::default() });
    let mut s = with_project(prj);
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    assert!(run(&mut s, "address_station", json!({ "station": "PLC1", "input_start": 40 })).unwrap_err().contains("-A2"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before, "refused as a whole");
    assert!(run(&mut s, "address_station", json!({ "station": "PLC9" })).is_err());
    assert!(run(&mut s, "address_station", json!({ "station": "PLC1", "input_start": -1 })).is_err());
}

/// A scheme of the library is stored, taken by a station, changed with its addresses and refused while it cannot go.
#[test]
fn a_station_takes_an_address_scheme_of_the_library() {
    use crate::builtin::step_testing::step;
    let mut s = with_supply_and_drives();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "slot": 2, "readdress": true })).unwrap();
    let address = |s: &mut Session, id: u64| point(&run(s, "get_plc_points", json!({})).unwrap(), id)["address"].as_str().unwrap().to_string();
    let before = address(&mut s, 21);
    let made = run(&mut s, "set_address_scheme", json!({ "name": "Octal", "input": "X{point:03o}", "output": "Y{point:03o}" })).unwrap();
    assert_eq!((&made["schemes"][0]["examples"], &made["addresses_changed"]), (&json!(["X021", "Y021", "IW2", "QW2"]), &json!(0)));
    let taken = run(&mut s, "set_station", json!({ "name": "PLC1", "scheme": "Octal" })).unwrap();
    assert!(taken["addresses_changed"].as_u64().unwrap() > 0 && taken["stations"][0]["scheme"] == "Octal", "{taken}");
    assert!(address(&mut s, 21).starts_with('X'));
    assert_eq!(run(&mut s, "list_address_schemes", json!({})).unwrap()["schemes"][0]["stations"], json!(["PLC1"]));
    for (args, why) in [
        (json!({ "name": "Octal", "remove": true }), "used by PLC1"),
        (json!({ "name": "Octal", "input": "X{byte}" }), "names no bit"),
        (json!({ "name": "Siemens", "input": "X{point}", "output": "Y{point}" }), "a built-in scheme"),
        (json!({ "name": "Gone", "remove": true }), "no such scheme"),
    ] {
        assert!(run(&mut s, "set_address_scheme", args).is_err(), "{why}");
    }
    assert!(run(&mut s, "set_station", json!({ "name": "PLC1", "scheme": "Gone" })).is_err());
    // Each is one typed step that undo takes back.
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), s.project().unwrap().clone());
    let prj = step(&p, &prj, "set_address_scheme", json!({ "name": "Octal", "input": "E{word}.{bit16:02}" }), true, &[]);
    let prj = step(&p, &prj, "set_station", json!({ "name": "PLC1", "scheme": "siemens" }), true, &[]);
    step(&p, &prj, "set_address_scheme", json!({ "name": "Octal", "remove": true }), true, &[]);
    let mut s = with_project(prj);
    assert_eq!(address(&mut s, 21), before);
}

/// Any kind of bus system can be made; ports and stations keep their network data, and what cannot be right is named.
#[test]
fn a_port_has_the_network_data_of_its_bus_system() {
    use crate::builtin::step_testing::step;
    let mut s = with_supply_and_drives();
    let kinds = run(&mut s, "list_bus_kinds", json!({})).unwrap();
    assert!(kinds["kinds"].as_array().unwrap().iter().any(|k| k["key"] == "io_link" && k["ip"] == false && k["ports"] == json!(["X1"])), "{kinds}");
    run(&mut s, "set_bus_system", json!({ "name": "IOL", "kind": "IO-Link" })).unwrap();
    run(&mut s, "set_bus_system", json!({ "name": "PN", "kind": "profinet" })).unwrap();
    run(&mut s, "set_station", json!({ "name": "PLC1", "network": "PN", "subnet_mask": "255.255.255.0", "logical_network": "IO system 1", "master": true })).unwrap();
    let hw = run(&mut s, "set_station", json!({ "name": "PLC2", "network": "PN", "logical_network": "IO system 1", "master": true, "interface": "X1" })).unwrap();
    assert_eq!((&hw["bus_systems"][0]["kind"], &hw["stations"][0]["subnet_mask"], &hw["stations"][1]["interface"]), (&json!("io_link"), &json!("255.255.255.0"), &json!("X1")));
    assert!(hw["stations"][1].get("subnet_mask").is_none(), "only what is set");
    let clash = |hw: &Value| hw["problems"].as_array().unwrap().iter().filter(|p| p.as_str().unwrap().contains("IO system 1")).count();
    assert_eq!(clash(&hw), 1, "{}", hw["problems"]);
    assert_eq!(clash(&run(&mut s, "set_station", json!({ "name": "PLC2", "master": false })).unwrap()), 0);
    assert!(run(&mut s, "set_station", json!({ "name": "PLC1", "subnet_mask": "255.0.255.0" })).is_err());
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), s.project().unwrap().clone());
    step(&p, &prj, "set_bus_port", json!({ "device": "-A1", "port": "X9", "network": "PN", "subnet_mask": "255.255.0.0", "master": true }), true, &[]);
}

#[test]
fn lines_drawn_between_bus_ports_are_entered_as_bus_connections() {
    use crate::builtin::step_testing::step;
    use openecraft_core::geom::p;
    use openecraft_core::model::{SymbolInst, Wire};
    use openecraft_core::netlist::PinRef;
    let mut prj = Project::default();
    for (id, tag, x) in [(30, "-T1", 0.0), (31, "-T2", 20.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plug_f".into(), tag: tag.into(), label: "X1".into(), pos: p(x, 40.0), ..Default::default() });
    }
    let ends: Vec<_> = [0, 1].iter().map(|&sym| PinRef { page: 0, sym, pin: 0 }.world(&prj).unwrap()).collect();
    prj.pages[0].wires.push(Wire { id: 40, a: ends[0], b: ends[1], ..Default::default() });
    let mut s = with_project(prj);
    for (tag, network) in [("-T1", "PN"), ("-T2", "")] {
        run(&mut s, "set_bus_system", json!({ "name": "PN", "kind": "profinet" })).unwrap();
        run(&mut s, "set_bus_port", json!({ "device": tag, "port": "X1", "network": network })).unwrap();
    }
    let (plugins, before) = (crate::Plugins::new(Vec::<String>::new()), s.project().unwrap().clone());
    let after = step(&plugins, &before, "connect_drawn_ports", json!({}), true, &[]);
    assert_eq!(after.plc.connections.len(), 1);
    assert_eq!(after.plc.port_of("-T2", "X1").unwrap().bus, after.plc.network("PN").unwrap().id, "the port joins the bus system");
    let v = run(&mut s, "connect_drawn_ports", json!({})).unwrap();
    assert_eq!((v["connected"].as_array().unwrap().len(), &v["not_connected"]), (1, &json!([])), "{v}");
    let v = run(&mut s, "connect_drawn_ports", json!({})).unwrap();
    assert_eq!(v["connected"], json!([]), "entered already");
}

#[test]
fn a_scheme_numbers_what_is_connected_to_the_plc_points() {
    use crate::builtin::step_testing::step;
    use openecraft_core::geom::p;
    use openecraft_core::model::{SymbolInst, Wire};
    use openecraft_core::netlist::PinRef;
    let mut prj = Project::default();
    for (i, (id, sym, tag, label)) in [(30, "plc_in", "-A1", "I10.4"), (31, "term", "-X1", "1"), (32, "pb_no", "-S1", "")].into_iter().enumerate() {
        let pins = prj.symbol(sym).unwrap().pins.iter().map(|p| p.label.to_string()).collect();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pins, pos: p(40.0, 20.0 + 40.0 * i as f32), ..Default::default() });
    }
    for sym in [0, 1] {
        let last = prj.symbol(&prj.pages[0].symbols[sym].sym).unwrap().pins.len() - 1;
        let [a, b] = [PinRef { page: 0, sym, pin: last }, PinRef { page: 0, sym: sym + 1, pin: 0 }].map(|x| x.world(&prj).unwrap());
        prj.pages[0].wires.push(Wire { id: 40 + sym as u64, a, b, ..Default::default() });
    }
    let plugins = crate::Plugins::new(Vec::<String>::new());
    let prj = step(&plugins, &prj, "set_plc_numbering", json!({ "name": "GOST", "format": "{address}" }), true, &[]);
    let prj = step(&plugins, &prj, "set_plc_numbering", json!({ "name": "GOST", "group": "devices", "format": "{letter}{byte}.{bit}", "extent": "first_sensor", "beyond": "terminals" }), true, &[]);
    assert_eq!(prj.library_plc_numbering_scheme("GOST").unwrap().groups.len(), 2);
    let mut s = with_project(prj.clone());
    assert!(run(&mut s, "set_plc_numbering", json!({ "name": "GOST", "format": "{letter}" })).is_err(), "no data of the point");
    assert!(run(&mut s, "set_plc_numbering", json!({ "name": "GOST", "beyond": "coils" })).is_err());
    let v = run(&mut s, "number_with_plc_data", json!({ "dry_run": true, "points": [30] })).unwrap();
    assert_eq!(v["numbered"].as_array().unwrap().iter().map(|r| (r["old"].as_str().unwrap(), r["new"].as_str().unwrap())).collect::<Vec<_>>(), [("1", "I10.4"), ("-S1", "-S10.4")], "{v}");
    assert_eq!(s.project().unwrap().pages[0].symbols[1].label, "1", "a dry run changes nothing");
    let after = step(&plugins, &prj, "number_with_plc_data", json!({ "scheme": "GOST" }), true, &[]);
    assert_eq!((after.pages[0].symbols[1].label.as_str(), after.pages[0].symbols[2].tag.as_str()), ("I10.4", "-S10.4"));
    // A point moved leaves the names made of its address outdated (F10.5).
    let mut moving = after.clone();
    moving.pages[0].symbols[0].pins = vec!["4".into()];
    let moving = step(&plugins, &moving, "set_plc_card_point", json!({ "card": "-A1", "designation": "5", "address": "I10.5" }), true, &[]);
    let moved = step(&plugins, &moving, "move_plc_points", json!({ "from": "-A1:4", "to": "-A1:5" }), true, &[]);
    assert_eq!((moved.pages[0].symbols[0].label.as_str(), moved.pages[0].symbols[0].pins[0].as_str()), ("I10.5", "5"));
    let mut m = with_project(moving);
    let before = m.project().unwrap().clone();
    let v = run(&mut m, "move_plc_points", json!({ "from": "I10.4", "to": "-A1:5", "dry_run": true })).unwrap();
    assert_eq!((v["moved"][0]["to_address"].as_str(), &v["outdated"]), (Some("I10.5"), &json!(["-S10.4", "-X1:I10.4"])), "{v}");
    assert_eq!(v["parted_pairs"], json!([]));
    assert!(*m.project().unwrap() == before, "a dry run changes nothing");
    // A fail-safe input does not go to an ordinary point, neither in the preview nor when moved.
    run(&mut m, "set_plc_point", json!({ "symbol": 30, "signal_type": "F-DI" })).unwrap();
    for dry in [true, false] {
        let why = run(&mut m, "move_plc_points", json!({ "from": "I10.4", "to": "-A1:5", "dry_run": dry })).unwrap_err();
        assert!(why.contains("fail-safe"), "{why}");
    }
    let v = run(&mut m, "list_plc_places", json!({ "card": "-A1" })).unwrap();
    assert_eq!((&v[0]["fail_safe"], &v[1]["fail_safe"]), (&json!(true), &json!(false)), "{v}");
    let v = run(&mut m, "list_plc_places", json!({ "card": "-A1", "free": true })).unwrap();
    assert_eq!((v.as_array().map(Vec::len), v[0]["point"].as_str()), (Some(1), Some("-A1:5")), "{v}");
    let v = run(&mut s, "set_plc_numbering", json!({ "name": "GOST", "remove": true })).unwrap();
    assert_eq!(v["schemes"], json!([]));
    assert!(run(&mut s, "number_with_plc_data", json!({})).is_err(), "without a scheme");
}

#[test]
fn terminals_numbered_with_plc_data_can_keep_their_designations() {
    use openecraft_core::model::SymbolInst;
    let mut prj = Project::default();
    for (id, label) in [(30, "I10.4"), (31, "7"), (32, "9")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), tag: "-X1".into(), label: label.into(), pos: openecraft_core::geom::p(id as f32 * 10.0 - 280.0, 40.0), ..Default::default() });
    }
    prj.put_function_value(30, "function.plc_numbered", "true");
    let mut s = with_project(prj);
    let labels = |s: &Session| s.project().unwrap().pages[0].symbols.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
    run(&mut s, "number_terminals", json!({ "strip": "-X1", "keep_plc": true, "letters": "replace" })).unwrap();
    assert_eq!(labels(&s), ["I10.4", "1", "2"]);
    // Those of a list and by a scheme of the library too.
    run(&mut s, "number_terminals", json!({ "strip": "-X1", "keep_plc": true, "designations": "U1,V1", "letters": "replace" })).unwrap();
    assert_eq!(labels(&s), ["I10.4", "U1", "V1"]);
    run(&mut s, "set_member_numbering", json!({ "name": "Rest", "keep_plc": true, "letters": "replace", "start": 5 })).unwrap();
    run(&mut s, "number_terminals", json!({ "strip": "-X1", "scheme": "Rest" })).unwrap();
    assert_eq!(labels(&s), ["I10.4", "5", "6"]);
    let v = run(&mut s, "set_plc_numbering", json!({ "name": "A", "groups": [{ "group": "pins", "format": "{address}", "extent": "net" }, { "group": "terminals", "format": "{byte}{bit}" }] })).unwrap();
    assert_eq!(v["schemes"][0]["groups"].as_array().unwrap().len(), 2, "{v}");
    assert!(run(&mut s, "set_plc_numbering", json!({ "name": "A", "groups": [{ "group": "cables", "format": "{address}" }] })).is_err());
}

#[test]
fn the_export_of_the_hardware_is_checked_before() {
    let mut s = with_supply_and_drives();
    run(&mut s, "set_station", json!({ "name": "PLC1" })).unwrap();
    run(&mut s, "set_plc_card", json!({ "card": "-A1", "station": "PLC1" })).unwrap();
    let v = run(&mut s, "check_plc_export", json!({})).unwrap();
    assert!(v["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("-A1")), "{v}");
    assert!(run(&mut s, "check_plc_export", json!({ "configuration": "none" })).is_err());
}

#[test]
fn the_active_point_of_a_safety_pair_is_set_and_listed() {
    let mut s = card_with_templates();
    run(&mut s, "set_plc_point", json!({ "symbol": 31, "signal_type": "F-DI" })).unwrap();
    let p = point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 31);
    assert_eq!((p["fail_safe"].as_bool(), p["active"].as_bool()), (Some(true), Some(false)));
    run(&mut s, "set_plc_point", json!({ "symbol": 31, "active": true })).unwrap();
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 31)["active"], true);
    run(&mut s, "set_plc_point", json!({ "symbol": 31, "active": false })).unwrap();
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 31)["active"], false);
    assert_eq!(point(&run(&mut s, "get_plc_points", json!({})).unwrap(), 30)["fail_safe"], false);
}

/// The ports of a card plugged into its head station are managed there (F10.3).
#[test]
fn bus_ports_of_a_plugged_card_are_managed_at_the_superior_device() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_station", json!({ "name": "PLC1" }), true, &[]);
    let prj = step(&p, &prj, "set_plc_card", json!({ "card": "-A1", "station": "PLC1", "rack": 0, "slot": 0, "bus_coupler": true }), true, &[]);
    let prj = step(&p, &prj, "set_bus_port", json!({ "device": "-A2", "port": "X1 P1" }), true, &[]);
    let prj = step(&p, &prj, "set_bus_port", json!({ "device": "-A2", "port": "X1 P2" }), true, &[]);
    let about = |s: &mut Session| run(s, "get_plc_hardware", json!({})).unwrap();
    let refused = |v: &Value| v["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("managed at the superior device"));
    let loose = step(&p, &prj, "set_plc_card", json!({ "card": "-A2", "station": "PLC1", "rack": 0, "slot": 1, "ports_at_head": true }), true, &[]);
    let v = about(&mut with_project(loose.clone()));
    assert!(refused(&v) && v["bus_ports"][0]["managed_at"].is_null(), "it is plugged into nothing: {v}");
    let prj = step(&p, &loose, "set_plc_card", json!({ "card": "-A2", "on_head": true }), true, &[]);
    let mut s = with_project(prj);
    let v = about(&mut s);
    assert_eq!((refused(&v), &v["bus_ports"][0]["device"], &v["bus_ports"][0]["managed_at"]), (false, &json!("-A2"), &json!("-A1")), "{v}");
    // Such a port also goes by the tag of the superior device.
    let v = run(&mut s, "connect_ports", json!({ "a": "-A1:X1 P1", "b": "PLC1:X1 P1" })).unwrap();
    assert_eq!(v["connections"][0]["a"], "-A2:X1 P1", "{v}");
    assert!(run(&mut s, "connect_ports", json!({ "a": "-A1:X9", "b": "-A2:X1 P2" })).is_err());
}
