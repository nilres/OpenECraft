#![allow(unused_imports)]
use openecraft_core::plc_hw::*;
// uses of the module
use openecraft_core::devdesc::{BusKind, DescPort, DeviceDescription, ModuleKind};

use openecraft_core::model::*;

use openecraft_core::issue::{Issue, Severity};

use openecraft_i18n::tr_fmt;

use std::collections::{BTreeMap, HashMap};

use openecraft_core::model::plc_hw::{Address, BusConnection, BusSystem, Hardware, PortRef, Scheme, Station, StationKind};

use openecraft_core::model::plc_hw::card_address;

use openecraft_core::model::plc_hw::{card_word_address, parse_word_address, word_width};
use openecraft_core::netlist::Netlist;
use openecraft_core::sample::demo_project;

#[test]
fn an_imported_cpu_without_network_data_does_not_gain_profinet_ports() {
    let mut prj=Project::default();
    prj.plc.descriptions.push(DeviceDescription {id:"SourceCPU".into(),kind:ModuleKind::Cpu,..Default::default()});
    let mut station=Station {name:"Source".into(),device:"SourceCPU".into(),..Default::default()};
    assert!(ports(&prj,&station).is_empty());
    prj.plc.networks.push(BusSystem {id:7,name:"Configured".into(),kind:BusKind::EtherCat,..Default::default()});
    station.bus=7;
    assert_eq!(ports(&prj,&station).iter().map(|p|p.name.as_str()).collect::<Vec<_>>(),["IN","OUT"]);
    assert!(ports(&prj,&station).iter().all(|p|p.bus==BusKind::EtherCat));
}

fn addresses(prj: &Project) -> Vec<(String, String)> {
    openecraft_core::plc::points(prj, &Netlist::build(prj, true)).into_iter().map(|p| (p.card, p.address)).collect()
}

fn messages(prj: &Project) -> Vec<String> {
    problems(prj).into_iter().map(|i| i.message()).collect()
}

#[test]
fn schemes_format_and_parse_addresses() {
    assert_eq!(Scheme::Siemens.format(true, 2, 9, 0), "I3.1");
    assert_eq!(Scheme::Iec.format(false, 0, 3, 0), "%QX0.3");
    assert_eq!(Scheme::Rockwell.format(true, 4, 9, 3), "Local:3:I.Data.9");
    assert_eq!(parse_address("%IX3.1"), Some(Address { input: true, byte: 3, bit: 1, slot: None }));
    assert_eq!(parse_address("A1.0"), Some(Address { input: false, byte: 1, bit: 0, slot: None }));
    assert_eq!(parse_address("Local:3:O.Data.9"), Some(Address { input: false, byte: 1, bit: 1, slot: Some(3) }));
    assert_eq!(parse_address("I1.8"), None);
    assert_eq!(parse_address("M0.0"), None);
}

#[test]
fn automatic_configuration_of_the_demo() {
    let mut prj = demo_project();
    assert!(messages(&prj).is_empty(), "no checks without hardware");
    let res = auto_configure(&mut prj, false);
    assert_eq!((res.stations, res.networks, res.assigned), (1, 1, 2));
    let st = &prj.plc.stations[0];
    assert_eq!((st.name.as_str(), st.kind, st.device.as_str(), prj.plc.bus_name(st.bus)), ("PLC1", StationKind::Controller, "GEN.CPU-PN", "BUS_1"));
    assert_eq!(st.address, "192.168.0.1");
    let mods = modules(&prj, "PLC1");
    assert_eq!(mods.iter().map(|m| (m.card.as_str(), m.slot)).collect::<Vec<_>>(), [("-A1", 2), ("-A2", 3)]);
    // DI16 takes input bytes 0 and 1, DO16 output bytes 0 and 1.
    assert_eq!((mods[0].input_start, mods[0].input_bytes, mods[1].output_start, mods[1].output_bytes), (0, 2, 0, 2));
    assert!(messages(&prj).is_empty(), "{:?}", messages(&prj));
    assert!(openecraft_core::analysis::Analysis::build(&prj).issues.iter().all(|i| i.severity != Severity::Error));
    // Nothing left to do.
    assert_eq!(auto_configure(&mut prj, false), AutoResult::default());
}

#[test]
fn remote_io_shares_the_controller_address_space() {
    let mut prj = demo_project();
    prj.plc.stations.push(Station { name: "CPU".into(), device: "GEN.CPU-PN".into(), ..Default::default() });
    prj.plc.stations.push(Station { name: "ET1".into(), kind: StationKind::IoDevice, device: "GEN.IM-PN".into(), ..Default::default() });
    prj.plc_cards.insert("-A1".into(), PlcCard { station: "CPU".into(), ..Default::default() });
    prj.plc_cards.insert("-A2".into(), PlcCard { station: "ET1".into(), output_byte: Some(7), ..Default::default() });
    let res = auto_configure(&mut prj, false);
    assert_eq!((res.stations, res.networks, res.assigned, res.connections), (0, 1, 0, 1));
    let et = prj.plc.station("ET1").unwrap();
    assert_eq!((et.controller.as_str(), et.device_number, et.address.as_str()), ("CPU", 1, "192.168.0.2"));
    assert_eq!(prj.plc_cards["-A2"].slot, "1", "remote I/O: modules from slot 1");
    let c = &prj.plc.connections[0];
    assert_eq!((c.a.to_string(), c.b.to_string()), ("CPU:X1 P2".to_string(), "ET1:X1 P1".to_string()));
    assert_eq!(card_domain(&prj, "-A2"), "CPU");
    let a = addresses(&prj);
    assert!(a.contains(&("-A2".into(), "Q0.0".into())), "{a:?}");

    // Overlapping ranges in one address space are found, also by the address check.
    prj.plc_cards.get_mut("-A2").unwrap().start_byte = 0;
    prj.plc_cards.get_mut("-A1").unwrap().output_byte = Some(1);
    prj.plc_cards.get_mut("-A1").unwrap().start_byte = 0;
    let mut prj2 = prj.clone();
    prj2.plc_cards.get_mut("-A1").unwrap().device = "GEN.PLC-DIO16".into();
    prj2.plc_cards.get_mut("-A1").unwrap().output_byte = Some(0);
    assert!(messages(&prj2).iter().any(|m| m == "Address ranges of -A1 and -A2 overlap"), "{:?}", messages(&prj2));
}

#[test]
fn schemes_change_the_addresses_of_the_points() {
    let mut prj = demo_project();
    auto_configure(&mut prj, false);
    prj.plc.stations[0].scheme = Scheme::Iec;
    assert_eq!(convert_addresses(&mut prj), 5);
    let a = addresses(&prj);
    assert!(a.contains(&("-A1".into(), "%IX0.2".into())) && a.contains(&("-A2".into(), "%QX0.1".into())), "{a:?}");
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    convert_addresses(&mut prj);
    let a = addresses(&prj);
    assert!(a.contains(&("-A2".into(), "Local:3:O.Data.1".into())), "{a:?}");
    prj.plc.stations[0].scheme = Scheme::Siemens;
    convert_addresses(&mut prj);
    assert!(addresses(&prj).contains(&("-A1".into(), "I0.1".into())));
    // New points continue in the scheme of the station.
    prj.plc.stations[0].scheme = Scheme::Iec;
    convert_addresses(&mut prj);
    let mut ctx = openecraft_core::ops::PlaceCtx::default();
    ctx.last_plc.insert("plc_in".into(), "-A1".into());
    let def = prj.symbol("plc_in").unwrap();
    let s = openecraft_core::ops::new_symbol(&mut prj, 0, &ctx, &def, openecraft_core::geom::p(200.0, 200.0), 0, false);
    assert_eq!((s.tag.as_str(), s.label.as_str()), ("-A1", "%IX0.3"));
}

#[test]
fn checks_of_the_hardware() {
    let mut prj = demo_project();
    auto_configure(&mut prj, false);
    prj.plc_cards.get_mut("-A2").unwrap().slot = "2".into();
    prj.plc_cards.get_mut("-A1").unwrap().device = "GEN.PLC-DI8".into();
    prj.plc.stations.push(Station { name: "HMI".into(), kind: StationKind::Hmi, bus: prj.plc.bus_id("BUS_1"), address: "192.168.0.1".into(), ..Default::default() });
    prj.plc.connections.push(BusConnection { bus: prj.plc.bus_id("BUS_1"), a: PortRef::new("PLC1", "X1 P1"), b: PortRef::new("PLC1", "X9"), ..Default::default() });
    prj.plc.connections.push(BusConnection { bus: prj.plc.bus_id("BUS_1"), a: PortRef::new("PLC1", "X1 P1"), b: PortRef::new("NONE", "P1"), ..Default::default() });
    let m = messages(&prj);
    for expected in [
        "PLC1: slot 2 of rack 0 is used by -A1 and -A2",
        "Address 192.168.0.1 is used by PLC1 and HMI",
        "Station HMI is not connected to bus BUS_1",
        "PLC1: the station has no port X9",
        "Bus connection to NONE:P1: the station does not exist",
        "Port PLC1:X1 P1 is connected more than once",
    ] {
        assert!(m.iter().any(|x| x == expected), "{expected}: {m:#?}");
    }
    // 3 inputs on an 8 channel module are fine; 9 are not.
    assert!(!m.iter().any(|x| x.contains("inputs used")));
    prj.plc_cards.insert("-A9".into(), PlcCard { station: "GONE".into(), ..Default::default() });
    assert!(messages(&prj).iter().any(|x| x == "PLC card -A9: station GONE does not exist"));
}

#[test]
fn renaming_stations_and_devices() {
    let mut prj = demo_project();
    auto_configure(&mut prj, false);
    prj.plc.stations[0].tag = "-A0".into();
    rename_station(&mut prj, "PLC1", "Main");
    assert_eq!(prj.plc_cards["-A1"].station, "Main");
    openecraft_core::ops::rename_device(&mut prj, "-A0", "-A10");
    assert_eq!(prj.plc.stations[0].tag, "-A10");
    connect(&mut prj, PortRef::new("Main", "X1 P1"), PortRef::new("Main", "X1 P2"), "-W1").unwrap();
    assert!(connect(&mut prj, PortRef::new("Main", "X1 P1"), PortRef::new("Other", "X1 P2"), "").is_err());
    remove_station(&mut prj, "Main");
    assert!(prj.plc.connections.is_empty() && prj.plc_cards["-A1"].station.is_empty());
}

/// Controller and two remote I/O stations on one bus system of `kind`.
fn line(kind: BusKind) -> Project {
    let mut prj = demo_project();
    let bus = prj.new_id();
    prj.plc.networks.push(BusSystem { id: bus, name: "NET".into(), kind, subnet: String::new() });
    prj.plc.stations.push(Station { name: "CPU".into(), tag: "-A0".into(), bus, ..Default::default() });
    for n in ["ET1", "ET2"] {
        prj.plc.stations.push(Station { name: n.into(), kind: StationKind::IoDevice, controller: "CPU".into(), bus, ..Default::default() });
    }
    prj
}

#[test]
fn line_buses_take_two_cables_per_port() {
    let mut prj = line(BusKind::ProfibusDp);
    let res = auto_configure(&mut prj, false);
    assert_eq!(res.connections, 2);
    // The middle station has its incoming and outgoing cable on X1.
    let on_et1: Vec<String> = prj.plc.connections.iter().flat_map(|c| [&c.a, &c.b]).filter(|p| p.station == "ET1").map(|p| p.port.clone()).collect();
    assert_eq!(on_et1, ["X1", "X1"]);
    assert!(messages(&prj).is_empty(), "{:?}", messages(&prj));
    // A third cable on a full port replaces its oldest one.
    connect(&mut prj, PortRef::new("ET1", "X1"), PortRef::new("ET2", "X1"), "").unwrap();
    connect(&mut prj, PortRef::new("CPU", "X1"), PortRef::new("ET1", "X1"), "").unwrap();
    assert!(messages(&prj).iter().all(|m| !m.contains("more than")), "{:?}", messages(&prj));
    prj.plc.connections.push(BusConnection { bus: prj.plc.bus_id("NET"), a: PortRef::new("ET1", "X1"), b: PortRef::new("CPU", "X1"), ..Default::default() });
    prj.plc.connections.push(BusConnection { bus: prj.plc.bus_id("NET"), a: PortRef::new("ET1", "X1"), b: PortRef::new("ET2", "X1"), ..Default::default() });
    assert!(messages(&prj).iter().any(|m| m == "Port ET1:X1 has more than 2 cables"), "{:?}", messages(&prj));

    // Ethernet ports take one cable.
    let mut prj = line(BusKind::Profinet);
    auto_configure(&mut prj, false);
    prj.plc.connections.push(BusConnection { bus: prj.plc.bus_id("NET"), a: PortRef::new("ET1", "X1 P1"), b: PortRef::new("ET2", "X1 P2"), ..Default::default() });
    assert!(messages(&prj).iter().any(|m| m == "Port ET1:X1 P1 is connected more than once"));
}

#[test]
fn bus_systems_named_by_older_files_are_referred_to_by_id() {
    let mut prj = line(BusKind::Profinet);
    auto_configure(&mut prj, false);
    assert_eq!(prj.plc.connections.len(), 2);
    // As files before roadmap 2.30 PR 1: bus systems without ID, which stations and connections name.
    let mut v = serde_json::to_value(&prj).unwrap();
    for n in v["plc"]["networks"].as_array_mut().unwrap() {
        n.as_object_mut().unwrap().remove("id");
    }
    for key in ["stations", "connections"] {
        for r in v["plc"][key].as_array_mut().unwrap() {
            let r = r.as_object_mut().unwrap();
            r.remove("bus");
            r.insert("network".into(), "NET".into());
        }
    }
    let mut old: Project = serde_json::from_value(v).unwrap();
    old.normalize();
    let id = old.plc.bus_id("NET");
    assert_ne!(id, 0);
    assert!(old.plc.stations.iter().all(|s| s.bus == id && s.network_name.is_empty()));
    assert!(old.plc.connections.iter().all(|c| c.bus == id && c.network_name.is_empty()));
    assert_eq!(messages(&old), messages(&prj));
    let again: Project = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
    assert_eq!(again.plc, old.plc, "saved and reloaded");
    // A name without a bus system stays and is reported.
    let mut v = serde_json::to_value(&old).unwrap();
    v["plc"]["stations"][0].as_object_mut().unwrap().insert("network".into(), "GONE".into());
    let mut gone: Project = serde_json::from_value(v).unwrap();
    gone.normalize();
    assert_eq!(gone.plc.stations[0].network_name, "GONE");
    assert!(messages(&gone).iter().any(|m| m == "Station CPU: bus system GONE does not exist"), "{:?}", messages(&gone));
}

#[test]
fn a_card_that_is_a_variant_has_the_description_of_its_base() {
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part, PartRef};
    let mut prj = Project::default();
    let functions = (0..8).map(|i| FunctionTemplate::new(FnKind::PlcInput, &format!("{}", i + 1))).collect();
    prj.parts.push(Part { number: "DI8".into(), group: "PLC".into(), functions, ..Default::default() });
    prj.parts.push(Part { number: "DI8.SPRING".into(), variant_of: "DI8".into(), description: "Spring terminals".into(), ..Default::default() });
    prj.devices.insert("-A2".into(), DeviceData { parts: vec![PartRef { number: "DI8.SPRING".into(), count: 1, ..Default::default() }], ..Default::default() });
    let d = description_of(&prj, "-A2").expect("the variant is a PLC card");
    assert_eq!((d.kind, d.inputs), (ModuleKind::DigitalInput, 8));
    assert_eq!(find_description(&prj, "DI8.SPRING").map(|d| d.inputs), Some(8));
}
