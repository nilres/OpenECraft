use super::*;
use crate::project::{Connection, Point};

fn device(tag: &str, definition: (i64, i64, i64), pins: &[&str]) -> Function {
    let definition = (Some(definition.0), Some(definition.1), Some(definition.2));
    Function { readable: true, tag: tag.into(), definition, pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() }
}

fn wire(kinds: [EndKind; 2], ends: [(u32, i64, &str); 2]) -> Connection {
    let end = |i: usize| Some(End { kind: kinds[i], id: ends[i].0, pin: ends[i].1 });
    Connection { readable: true, ends: [end(0), end(1)], texts: ends.map(|e| Some(e.2.to_string())), ..Default::default() }
}

/// An input (1), a terminal (2) and buttons (3, 4); interruptions 7 and 8 with the same tag.
fn project(wires: Vec<Connection>) -> (Project, Definitions) {
    let functions = [(1, device("-A1", (300, 1, 2), &["DI 1"])), (2, device("-X1", (100, 1, 1), &["1", "1"])), (3, device("-S1", (200, 1, 1), &["3", "4"])), (4, device("-S2", (200, 1, 1), &["3", "4"])), (5, device("", (110, 1, 1), &["7"]))];
    let mut p = Project { functions: functions.into_iter().collect(), connections: (1..).zip(wires).collect(), ..Default::default() };
    p.interruptions = [7, 8].map(|id| (id, Point { readable: true, tag: "L1".into(), ..Default::default() })).into_iter().collect();
    let sensor = Pin { signal: Some(SENSOR), ..Default::default() };
    let through = |to| Pin { target: Some(to), ..Default::default() };
    let all = [((Some(200), Some(1), Some(1)), vec![sensor.clone(), sensor]), ((Some(100), Some(1), Some(1)), vec![through(2), through(1)])];
    (p, Definitions { all: all.into_iter().collect(), ..Default::default() })
}

const FF: [EndKind; 2] = [EndKind::Function; 2];

#[test]
fn an_input_is_followed_to_its_sensor() {
    let (p, d) = project(vec![
        wire(FF, [(1, 0, "-A1:DI 1"), (2, 0, "-X1:1")]),
        wire([EndKind::Function, EndKind::Interruption], [(2, 1, "-X1:1"), (7, 0, "L1")]),
        wire([EndKind::Interruption, EndKind::Function], [(8, 1, "L1"), (3, 1, "-S1:4")]),
    ]);
    let c = Plc::new(&p, &d).channel(1).unwrap();
    assert_eq!((c.address, c.signal), (Some(("DI 1".into(), Source::PinName)), Some(Signal::DigitalInput)));
    assert_eq!(c.target, Some(Target::Device { tag: "-S1".into(), with_pin: "-S1:4".into() }));
}

#[test]
fn several_sensors_and_ways_without_one() {
    let target = |wires| {
        let (p, d) = project(wires);
        Plc::new(&p, &d).target(1, 0)
    };
    let to = |id, pin, text| wire(FF, [(1, 0, "-A1:DI 1"), (id, pin, text)]);
    assert_eq!(target(vec![to(4, 0, "-S2:3"), to(3, 0, "-S1:3")]), Target::Several(vec!["-S1".into(), "-S2".into()]));
    // Otherwise the last device on the way.
    assert_eq!(target(vec![to(2, 0, "-X1:1")]), Target::Device { tag: "-X1".into(), with_pin: "-X1:1".into() });
    assert_eq!(target(vec![to(5, 0, "=+:7")]), Target::Untagged("=+:7".into()));
    assert_eq!(target(Vec::new()), Target::Nothing);
    let (p, d) = project(Vec::new());
    assert_eq!((Plc::new(&p, &d).target(3, 0), Plc::new(&p, &d).channel(3)), (Target::NoSignal, None));
    assert_eq!(Plc::new(&p, &d).cards().keys().copied().collect::<Vec<_>>(), ["-A1"]);
}

#[test]
fn names_of_inputs_and_outputs() {
    for name in ["DI 1", "q0.3", "IN2", "OUT 4", "E1", "I0", "AE7"] {
        assert!(is_channel_name(name), "{name}");
    }
    for name in ["", "D1", "INPUT", "OUT", "24V", "A", "Übung 1", "IX1"] {
        assert!(!is_channel_name(name), "{name}");
    }
}
