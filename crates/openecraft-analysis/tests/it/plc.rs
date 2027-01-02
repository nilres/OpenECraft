use openecraft_core::plc::*;
use openecraft_core::sample::demo_project;

use openecraft_core::model::*;
use crate::design_crate::plc::{nl, place};

#[test]
fn addresses_used_on_two_cards_are_reported() {
    let mut prj = demo_project();
    let s = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.label == "I0.2").unwrap();
    s.tag = "-A3".into();
    s.label = "I0.0".into();
    let msgs: Vec<String> = openecraft_analysis::checked_analysis(&prj).issues.into_iter().map(|i| i.message()).collect();
    assert!(msgs.iter().any(|m| m == "PLC address I0.0 used on several cards: -A1, -A3"), "{msgs:#?}");
}

#[test]
fn addresses_used_twice_on_one_card_are_reported() {
    let mut prj = demo_project();
    let s = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.label == "I0.2").unwrap();
    s.label = "I0.0".into();
    let msgs: Vec<String> = openecraft_analysis::checked_analysis(&prj).issues.into_iter().map(|i| i.message()).collect();
    assert!(msgs.iter().any(|m| m == "PLC address I0.0 used 2 times on card -A1"), "{msgs:#?}");
    // Analog words too.
    let mut prj = Project::default();
    let card = place(&mut prj, "plc_ai", None).tag;
    place(&mut prj, "plc_ai", Some(&card));
    prj.pages[0].symbols[1].label = "IW0".into();
    let dup = duplicate_addresses(&prj, &nl(&prj));
    assert_eq!(dup.len(), 1);
    assert_eq!((dup[0].0.as_str(), dup[0].1.len()), ("IW0", 2));
}

/// Roadmap 2.30 PR 4 (E-10-036): two points with one symbolic address in an address space.
#[test]
fn symbolic_addresses_used_twice_are_reported() {
    let mut prj = demo_project();
    let ids: Vec<u64> = ["I0.0", "I0.2"].iter().map(|a| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.label == *a).unwrap().id).collect();
    prj.put_function_value(ids[0], "plc.symbolic", "Start");
    assert!(duplicate_symbols(&prj, &nl(&prj)).is_empty());
    prj.put_function_value(ids[1], "plc.symbolic", "start");
    let msgs: Vec<String> = openecraft_analysis::checked_analysis(&prj).issues.into_iter().map(|i| i.message()).collect();
    assert!(msgs.iter().any(|m| m == "Symbolic address Start used by 2 points: I0.0, I0.2"), "{msgs:#?}");
}

/// E-10-039: a symbolic address in a user-defined data type is unique with the name of the type before it.
#[test]
fn a_user_defined_data_type_holds_symbolic_addresses() {
    let mut prj = demo_project();
    let ids: Vec<u64> = ["I0.0", "I0.2"].iter().map(|a| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.label == *a).unwrap().id).collect();
    for (id, udt) in ids.iter().zip(["Motor1", "Motor2"]) {
        prj.put_function_value(*id, "plc.symbolic", "Start");
        prj.put_function_value(*id, "plc.udt_name", udt);
        prj.put_function_value(*id, "plc.udt_type", "MotorData");
    }
    let all = points(&prj, &nl(&prj));
    let full: Vec<String> = ids.iter().map(|id| all.iter().find(|p| p.id == *id).unwrap().full_symbolic()).collect();
    assert_eq!(full, ["Motor1.Start", "Motor2.Start"]);
    assert!(duplicate_symbols(&prj, &nl(&prj)).is_empty());
    let names: Vec<String> = openecraft_core::plc::tags(&prj, &nl(&prj)).into_iter().filter(|(_, p)| ids.contains(&p.id)).map(|(n, _)| n).collect();
    assert_eq!(names, ["Motor1_Start", "Motor2_Start"]);

    prj.put_function_value(ids[1], "plc.udt_name", "motor1");
    let twice = duplicate_symbols(&prj, &nl(&prj));
    assert_eq!((twice.len(), twice[0].0.as_str()), (1, "Motor1.Start"));

    // The name of the type alone is no symbolic address.
    prj.put_function_value(ids[0], "plc.symbolic", "");
    assert_eq!(points(&prj, &nl(&prj)).iter().find(|p| p.id == ids[0]).unwrap().full_symbolic(), "");
}

/// F10.6 (E-10-036 to E-10-038): the symbolic address determined by target tracking, through a terminal to the
/// device, the last terminal without one, the address as fallback, and the one entered before both.
#[test]
fn symbolic_addresses_are_determined_by_target_tracking() {
    use openecraft_core::geom::p;
    use openecraft_core::settings;
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|pg| pg.name == "4").unwrap();
    let id = |prj: &Project, address: &str| prj.pages[page].symbols.iter().find(|s| s.label == address).unwrap().id;
    let tag = |prj: &Project, tag: &str| prj.pages[page].symbols.iter().find(|s| s.tag.ends_with(tag)).unwrap().tag.clone();
    // A terminal between -B1 and I0.0.
    let wire = prj.pages[page].wires.iter().position(|w| (w.a, w.b) == (p(60.0, 64.0), p(60.0, 80.0))).unwrap();
    prj.pages[page].wires.remove(wire);
    let def = prj.symbol("term").unwrap();
    let mut terminal = openecraft_core::ops::new_symbol(&mut prj, page, &openecraft_core::ops::PlaceCtx::default(), &def, p(60.0, 72.0), 0, false);
    (terminal.tag, terminal.label) = ("-X2".into(), "1".into());
    prj.pages[page].symbols.push(terminal);
    for (a, b) in [(p(60.0, 64.0), p(60.0, 68.0)), (p(60.0, 76.0), p(60.0, 80.0))] {
        let id = prj.new_id();
        prj.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
    }
    let determined = |prj: &Project| -> Vec<(String, String, String)> {
        points(prj, &nl(prj)).into_iter().map(|p| (p.address.clone(), p.determined.clone(), p.shown_symbolic().to_string())).collect()
    };
    // Off: nothing is determined.
    assert!(determined(&prj).iter().all(|(_, d, _)| d.is_empty()));
    settings::set(&mut prj, settings::PLC_SYMBOLIC_AUTOMATIC, "true").unwrap();
    let (b1, s4, y1) = (tag(&prj, "-B1"), tag(&prj, "-S4"), tag(&prj, "-Y1"));
    let found = determined(&prj);
    assert_eq!(found[0], ("I0.0".into(), b1.clone(), b1.clone()), "through the terminal: {found:?}");
    assert_eq!((found[1].1.as_str(), found[3].1.as_str()), (s4.as_str(), y1.as_str()));
    // The one entered is shown, and exported.
    prj.put_function_value(id(&prj, "I0.0"), "plc.symbolic", "PartPresent");
    assert_eq!(determined(&prj)[0].2, "PartPresent");
    assert!(symbol_table(&prj, &nl(&prj)).contains("PartPresent;Bool;%I0.0"));
    // Without a device the last terminal, without anything the address with the fallback setting only.
    let (x2, b1_at, s4_at) = (tag(&prj, "-X2"), prj.pages[page].symbols.iter().position(|s| s.tag == b1).unwrap(), prj.pages[page].symbols.iter().position(|s| s.tag == s4).unwrap());
    for at in [b1_at.max(s4_at), b1_at.min(s4_at)] {
        prj.pages[page].symbols.remove(at);
    }
    let found = determined(&prj);
    assert_eq!((found[0].1.as_str(), found[1].1.as_str()), (format!("{x2}:1").as_str(), ""), "{found:?}");
    // A format names a terminal with its designation, also without a block for it (E-10-122).
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "{tag}").unwrap();
    assert_eq!(determined(&prj)[0].1, "X2:1");
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "").unwrap();
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FALLBACK, "true").unwrap();
    assert_eq!(determined(&prj)[1].1, "I0.1");
    // A point without sensor / actuator search takes the fallback.
    prj.put_function_value(id(&prj, "Q0.0"), "plc.no_target_search", "true");
    assert_eq!(determined(&prj)[3].1, "Q0.0");
    // A supply point is determined nothing, neither the device on its net nor its address.
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FALLBACK, "").unwrap();
    assert!(!found[0].1.is_empty());
    prj.put_function_value(id(&prj, "I0.0"), "plc.function_group", openecraft_core::model::plc_hw::PointGroup::PowerSupply.value());
    let supply = points(&prj, &nl(&prj)).into_iter().find(|p| p.direction.is_none()).unwrap();
    assert_eq!(supply.determined, "");
}

/// F10.9 (E-10-092): an input passes by the actuators on its net and an output by the sensors, unless the setting
/// treats them alike.
#[test]
fn target_tracking_tells_sensors_from_actuators() {
    use openecraft_core::settings;
    let mut prj = demo_project();
    settings::set(&mut prj, settings::PLC_SYMBOLIC_AUTOMATIC, "true").unwrap();
    let determined = |prj: &Project, address: &str| points(prj, &nl(prj)).into_iter().find(|p| p.address == address).unwrap().determined;
    let (sensor, valve) = (determined(&prj, "I0.0"), determined(&prj, "Q0.0"));
    assert!(sensor.ends_with("-B1") && valve.ends_with("-Y1"), "{sensor} {valve}");
    // The sensor counts as a valve and the valve as a sensor: neither point finds its target.
    prj.devices.entry(sensor.clone()).or_default().values.insert("device.letter_class".into(), "valve".into());
    prj.devices.entry(valve.clone()).or_default().values.insert("device.letter_class".into(), "sensor".into());
    assert_eq!((determined(&prj, "I0.0"), determined(&prj, "Q0.0")), (String::new(), String::new()));
    // A class that is neither is a target of both.
    prj.devices.entry(sensor.clone()).or_default().values.insert("device.letter_class".into(), "frequency_converter".into());
    assert_eq!(determined(&prj, "I0.0"), sensor);
    settings::set(&mut prj, settings::PLC_TARGETS_ALIKE, "true").unwrap();
    assert_eq!(determined(&prj, "Q0.0"), valve);
}

/// The channels of a complete module symbol have their direction themselves, not the symbol.
#[test]
fn target_tracking_of_a_module_takes_the_direction_of_the_channel() {
    use openecraft_core::{settings, symbols, symlib};
    let mut prj = demo_project();
    settings::set(&mut prj, settings::PLC_SYMBOLIC_AUTOMATIC, "true").unwrap();
    let point = points(&prj, &nl(&prj)).into_iter().find(|p| p.address == "I0.0").unwrap();
    let (id, sensor) = (point.id, point.determined);
    let sym = prj.pages[point.page].symbols[point.sym].sym.clone();
    let def = prj.symbol(&sym).unwrap();
    let pins: Vec<symlib::UserPin> = def.pins.iter().map(|p| symlib::UserPin { pos: p.pos, label: p.label.to_string(), internal: false, ..Default::default() }).collect();
    let channel = symbols::PlcChannelDef { key: "di0".into(), input: Some(true), pins: vec![0], signal_pin: Some(0), ..Default::default() };
    prj.symbols.push(symlib::UserSymbol { key: "user:di".into(), func: symbols::Func::Plc, plc_channels: vec![channel], pins, ..Default::default() });
    prj.pages[point.page].symbols[point.sym].sym = "user:di".into();
    let determined = |prj: &Project| points(prj, &nl(prj)).into_iter().find(|p| p.id == id).unwrap().determined;
    assert_eq!(determined(&prj), sensor);
    prj.devices.entry(sensor.clone()).or_default().values.insert("device.letter_class".into(), "valve".into());
    assert_eq!(determined(&prj), "", "an input passes by a valve");
}

/// F10.2 PR 2 (E-10-020): the fail-safe points of a card that share a channel designation are a pair, one of
/// them active; the pair shares its symbolic address, two pairs on one are reported.
#[test]
fn a_safety_channel_pair_is_marked_and_checked() {
    let mut prj = Project::default();
    let card = place(&mut prj, "plc_in", None).tag;
    for _ in 0..3 {
        place(&mut prj, "plc_in", Some(&card));
    }
    let ids: Vec<u64> = prj.pages[0].symbols.iter().map(|s| s.id).collect();
    for (i, id) in ids.iter().enumerate() {
        prj.put_function_value(*id, "plc.signal_type", "F-DI");
        prj.put_function_value(*id, "plc.channel_designation", if i < 2 { "F0" } else { "F1" });
    }
    let msgs = |prj: &Project| openecraft_analysis::checked_analysis(prj).issues.into_iter().map(|i| i.message()).filter(|m| m.starts_with("Safety channel pair")).collect::<Vec<String>>();
    let all = points(&prj, &nl(&prj));
    let pairs = safety_pairs(&all);
    assert_eq!(pairs.keys().cloned().collect::<Vec<_>>(), [(card.clone(), "F0".to_string()), (card.clone(), "F1".to_string())]);
    assert!(all.iter().all(|p| p.fail_safe && !p.active));
    assert_eq!(msgs(&prj), [format!("Safety channel pair F0 of card {card} has no active point"), format!("Safety channel pair F1 of card {card} has no active point")]);
    for id in [ids[0], ids[2]] {
        prj.put_function_value(id, "plc.active_channel", "true");
    }
    assert!(msgs(&prj).is_empty());
    prj.put_function_value(ids[1], "plc.active_channel", "true");
    assert_eq!(msgs(&prj), [format!("Safety channel pair F0 of card {card} has 2 active points")]);
    prj.put_function_value(ids[1], "plc.active_channel", "");

    // The two points of a pair share their symbolic address; a second pair on it is reported.
    for id in &ids[..2] {
        prj.put_function_value(*id, "plc.symbolic", "EStop");
    }
    assert!(duplicate_symbols(&prj, &nl(&prj)).is_empty());
    prj.put_function_value(ids[2], "plc.symbolic", "estop");
    assert_eq!(duplicate_symbols(&prj, &nl(&prj)).len(), 1);

    // Points that are not fail-safe are no pair.
    for id in &ids {
        prj.put_function_value(*id, "plc.signal_type", "DI");
    }
    assert!(safety_pairs(&points(&prj, &nl(&prj))).is_empty());
    prj.put_function_value(ids[0], "plc.fail_safe", "true");
    prj.put_function_value(ids[1], "plc.fail_safe", "true");
    assert_eq!(safety_pairs(&points(&prj, &nl(&prj))).len(), 1, "marked fail-safe");
}

/// F10.2 PR 2 (E-10-076, E-10-155): a supply point feeds the channel typed on it, else that of the nearest I/O
/// point of its card above it on the page.
#[test]
fn a_supply_point_lists_with_the_channel_it_feeds() {
    let mut prj = Project::default();
    let input = place(&mut prj, "plc_in", None);
    let far = place(&mut prj, "plc_in", Some(&input.tag));
    let supply = place(&mut prj, "plc_in", Some(&input.tag));
    prj.pages[0].symbols[0].pos = openecraft_core::geom::p(40.0, 100.0);
    prj.pages[0].symbols[1].pos = openecraft_core::geom::p(200.0, 60.0);
    prj.pages[0].symbols[2].pos = openecraft_core::geom::p(40.0, 140.0);
    prj.put_function_value(input.id, "plc.channel_designation", "CH0");
    prj.put_function_value(far.id, "plc.channel_designation", "CH1");
    prj.put_function_value(supply.id, "plc.function_group", "Power supply");
    let of = |prj: &Project| points(prj, &nl(prj)).into_iter().find(|p| p.id == supply.id).unwrap();
    assert_eq!((of(&prj).io_kind(), of(&prj).channel.as_str()), ("PS", "CH0"));
    prj.put_function_value(supply.id, "plc.channel_designation", "CH7");
    assert_eq!(of(&prj).channel, "CH7", "the channel typed on it wins");
    prj.put_function_value(supply.id, "plc.channel_designation", "");
    prj.pages[0].symbols[2].pos = openecraft_core::geom::p(40.0, 20.0);
    assert_eq!(of(&prj).channel, "", "no I/O point above it");
}

/// E-10-122: the format of the project writes the name target tracking determines.
#[test]
fn a_format_writes_the_symbolic_addresses_determined() {
    use openecraft_core::settings;
    let mut prj = demo_project();
    settings::set(&mut prj, settings::PLC_SYMBOLIC_AUTOMATIC, "true").unwrap();
    let name = |prj: &Project| points(prj, &nl(prj)).into_iter().find(|p| p.address == "I0.0").unwrap().determined;
    let whole = name(&prj);
    let dt = openecraft_core::structure::Dt::parse(&whole);
    let tag = dt.name.trim_start_matches('-');
    for format in ["{location}", "{tag}{tag}", "{tag}{colour}", "{tag}_", "{tag", "a}{tag}"] {
        assert!(settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, format).is_err(), "{format}");
    }
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "S_{tag}").unwrap();
    assert_eq!(name(&prj), format!("S_{tag}"));
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "{tag}_{point}").unwrap();
    let with_point = name(&prj);
    assert!(with_point.starts_with(&format!("{tag}_")) && with_point.len() > tag.len() + 1, "{with_point}");
    // A block without a value goes with the text before it, also at the start.
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "{other}_{function}_{location}_{tag}").unwrap();
    let parts: Vec<&str> = [dt.other.as_str(), dt.function.as_str(), dt.location.as_str(), tag].into_iter().filter(|v| !v.is_empty()).collect();
    assert_eq!(name(&prj), parts.join("_"));
    settings::set(&mut prj, settings::PLC_SYMBOLIC_FORMAT, "").unwrap();
    assert_eq!(name(&prj), whole);
}
