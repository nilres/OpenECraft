use super::*;
use crate::model::{DeviceData, Page, PageKind, PartRef};

/// Two pages with the functions of -K1 and -K2, -K1 with a part of the project.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), ..Project::default() };
    for (page, id, tag) in [(0, 10, "-K1"), (1, 11, "-K1"), (1, 12, "-K2")] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), function_text: format!("Text {id}"), ..Default::default() });
    }
    prj.parts.push(Part { number: "P1".into(), type_number: "T1".into(), ..Default::default() });
    prj.devices.insert("-K1".into(), DeviceData { parts: vec![PartRef { number: "P1".into(), count: 1, ..Default::default() }], ..Default::default() });
    prj
}

/// Every built-in property of the devices of `prj` and whether they exist, with the reads that
/// went through all symbols.
fn read_all(prj: &Project) -> (Vec<String>, usize) {
    let before = WALKS.with(|n| n.get());
    let keys: Vec<&PropDef> = builtin().iter().filter(|d| crate::schema::applies(d, ObjectClass::Device)).collect();
    let mut values = Vec::new();
    for tag in ["-K1", "-K2", "-K9"] {
        let device = Object::Device(tag.into());
        values.push(device.exists(prj).to_string());
        values.extend(keys.iter().map(|d| get(prj, &device, &d.key)));
        values.push(crate::structure::type_designation(prj, tag).unwrap_or_default());
    }
    (values, WALKS.with(|n| n.get()) - before)
}

#[test]
fn no_property_of_a_device_walks_the_project_while_its_symbols_are_kept() {
    let prj = project();
    let (plain, walks) = read_all(&prj);
    assert!(walks > 0, "without them a read goes through the pages");
    let kept = keep_device_symbols(&prj);
    let again = keep_device_symbols(&prj);
    assert_eq!(read_all(&prj), (plain.clone(), 0));
    drop(again);
    assert_eq!(read_all(&prj), (plain.clone(), 0), "kept by the outer one still");
    drop(kept);
    assert!(read_all(&prj).1 > 0);
    assert!(plain.contains(&"%T1".to_string()));
}

#[test]
fn the_functions_of_a_device_are_found_on_its_pages_while_its_symbols_are_kept() {
    let mut prj = project();
    prj.parts[0].functions = vec![crate::parts::FunctionTemplate::new(crate::parts::FnKind::Coil, "A1 A2"), crate::parts::FunctionTemplate::new(crate::parts::FnKind::No, "13 14")];
    let read = || {
        let before = WALKS.with(|n| n.get());
        let read: Vec<_> = ["-K1", "-K2", "-K9"].iter().map(|tag| (crate::parts::placed_functions(&prj, tag), crate::parts::pair_templates(&prj, None, tag))).collect();
        (read, WALKS.with(|n| n.get()) - before)
    };
    let (plain, walks) = read();
    assert!(walks > 0 && plain[0].0.len() == 2 && !plain[0].1.open.is_empty());
    let _kept = keep_device_symbols(&prj);
    assert_eq!(read(), (plain, 0));
}

#[test]
fn no_channel_of_a_plc_card_walks_the_project_while_its_symbols_are_kept() {
    use crate::model::plc_hw::{bindings, ChannelBinding};
    let mut prj = project();
    let channel = |i: u16| crate::symbols::PlcChannelDef { key: format!("ch{i}"), index: i + 4, input: Some(true), ..Default::default() };
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:card".into(), func: Func::Plc, plc_channels: vec![channel(0), channel(1)], ..Default::default() });
    // Channel 1 is shown on both pages, linked; the second representation holds the address.
    for (page, id) in [(0, 20), (1, 21)] {
        let mut s = SymbolInst { id, sym: "user:card".into(), tag: "-A1".into(), ..Default::default() };
        s.plc_bindings.insert(1, ChannelBinding { group: "a".into(), primary: page == 1, ..Default::default() });
        prj.pages[page].symbols.push(s);
    }
    bindings::set_value(&mut prj.pages[1].symbols[2], "address", 1, "I0.5");
    let read = || {
        let before = WALKS.with(|n| n.get());
        let values: Vec<_> = [20, 21].into_iter().flat_map(|id| [0, 1].map(|i| (bindings::index(&prj, id, i), bindings::value(&prj, id, i, "address"), bindings::references(&prj, id, 1)))).collect();
        (values, WALKS.with(|n| n.get()) - before)
    };
    let (plain, walks) = read();
    assert!(walks > 0, "without them a read goes through the pages");
    assert_eq!(plain[1], (Some(5), Some("I0.5".into()), vec![(1, 2, 1), (0, 1, 1)]));
    let _kept = keep_device_symbols(&prj);
    assert_eq!(read(), (plain, 0));
}

#[test]
fn shared_properties_are_those_of_every_kind_with_the_value_all_have() {
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![
        SymbolInst { id: 1, sym: "coil".into(), tag: "-K1".into(), ..Default::default() },
        SymbolInst { id: 2, sym: "term".into(), tag: "-X1".into(), label: "1".into(), ..Default::default() },
    ];
    let def = |key: &str, class| PropDef { key: key.into(), name: key.into(), class, ..Default::default() };
    define(&mut prj, def("user.bay", ObjectClass::Function)).unwrap();
    define(&mut prj, def("user.clamp", ObjectClass::Terminal)).unwrap();
    let objects = [Object::Function(1), Object::Function(2)];
    let value = |prj: &Project, key: &str| shared(prj, &objects).into_iter().find(|s| s.key == key).map(|s| s.value);
    assert_eq!(value(&prj, "user.bay"), Some(Some(String::new())), "none has one yet");
    assert_eq!(value(&prj, "user.clamp"), None, "only terminals have it");
    assert_eq!(value(&prj, "function.label"), None, "it names one of them");
    set(&mut prj, &objects[0], "user.bay", "B1").unwrap();
    assert_eq!(value(&prj, "user.bay"), Some(None), "it differs");
    set(&mut prj, &objects[1], "user.bay", "B1").unwrap();
    assert_eq!(value(&prj, "user.bay"), Some(Some("B1".into())));
    assert!(shared(&prj, &[]).is_empty());
}

/// As typing the cores: renamed ones keep their pairs by their places, another number of cores has none.
#[test]
fn another_number_of_cores_has_no_pairs() {
    let mut prj = Project::default();
    prj.cables.push(crate::model::Cable { tag: "-W1".into(), cores: "WH BN GN YE".into(), core_pairs: "1 1 2 2".into(), ..Default::default() });
    let cable = Object::Cable("-W1".into());
    set(&mut prj, &cable, "cable.cores", "1 2 3 4").unwrap();
    assert_eq!(prj.cables[0].core_pairs, "1 1 2 2");
    set(&mut prj, &cable, "cable.cores", "1 2 3").unwrap();
    assert_eq!((prj.cables[0].cores.as_str(), prj.cables[0].core_pairs.as_str()), ("1 2 3", ""));
}

/// The data of the bus ports a function shows can be written beside it (F10.3).
#[test]
fn a_function_has_the_data_of_the_bus_ports_it_shows() {
    use crate::model::devdesc::BusKind;
    use crate::model::plc_hw::{BusPort, BusSystem, PortNet, Station};
    use crate::model::{Page, SymbolInst};
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    for (id, sym, tag, pin) in [(11, "coil", "-T1", "A1"), (12, "no", "-T1", "X1 P2"), (13, "no", "-T1", "13"), (14, "coil", "-A0", "A1")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pins: vec![pin.into()], ..Default::default() });
    }
    prj.plc.networks.push(BusSystem { id: 1, name: "PN".into(), kind: BusKind::Profinet, ..Default::default() });
    let port = |id: u64, name: &str, address: &str| BusPort { id, device: "-T1".into(), name: name.into(), kind: BusKind::Profinet, bus: 1, address: address.into(), net: PortNet { subnet_mask: "255.255.255.0".into(), ..Default::default() }, ..Default::default() };
    prj.plc.ports = vec![port(2, "X1 P1", "10.0.0.1"), port(3, "X1 P2", "10.0.0.2")];
    prj.plc.stations.push(Station { id: 4, name: "CPU".into(), tag: "-A0".into(), bus: 1, address: "10.0.0.9".into(), ..Default::default() });
    let of = |id: u64, key: &str| get(&prj, &Object::Function(id), key);
    assert_eq!(of(11, "function.bus_address"), "10.0.0.1; 10.0.0.2", "a main function that names no port shows all");
    assert_eq!((of(11, "function.bus_network").as_str(), of(11, "function.bus_subnet_mask").as_str()), ("PN", "255.255.255.0"), "each value once");
    assert_eq!(of(12, "function.bus_address"), "10.0.0.2");
    assert_eq!(of(12, "function.bus_system"), BusKind::Profinet.title());
    assert_eq!(of(13, "function.bus_address"), "", "a contact that is no port shows none");
    assert_eq!((of(14, "function.bus_address").as_str(), of(14, "function.bus_network").as_str()), ("10.0.0.9", "PN"));
}
