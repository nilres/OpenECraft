use super::*;
use crate::geom::p;
use crate::netlist::Netlist;
use crate::parts::{FunctionTemplate, PartRef, PartRole};
use crate::protection::of_device;
use crate::sizing::protective_current;

fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str, label: &str) {
    let def = prj.symbol(key).unwrap();
    let id = prj.new_id();
    let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), label: label.into(), pins, ..Default::default() });
}

fn assign(prj: &mut Project, tag: &str, part: Part) {
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: part.number.clone(), count: 1, ..Default::default() });
    prj.parts.push(part);
}

fn part_with(number: &str, kind: Option<FnKind>, current: &str, power: &str) -> Part {
    let functions = kind.map(|k| FunctionTemplate::new(k, "1 2")).into_iter().collect();
    Part { number: number.into(), functions, current: current.into(), power: power.into(), ..Default::default() }
}

fn set(prj: &mut Project, tag: &str, key: &str, value: &str) {
    properties::set(prj, &Object::Device(tag.into()), key, value).unwrap();
}

/// A device drawn as `symbol` with a part of the kind.
fn device(symbol: &str, tag: &str, kind: FnKind, current: &str, power: &str) -> Project {
    let mut prj = Project::default();
    sym(&mut prj, symbol, 100.0, 100.0, tag, "");
    assign(&mut prj, tag, part_with("P1", Some(kind), current, power));
    prj
}

/// The current and power a calculation reads, A and W.
fn read(prj: &Project, tag: &str, kind: FnKind) -> (Option<f32>, Option<f32>) {
    let p = rated_part(prj, tag, kind).unwrap();
    (parse_current(&p.current), parse_power(&p.power))
}

#[test]
fn the_ratings_of_the_device_come_before_those_of_its_part() {
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(8.0), Some(4000.0)));
    // Units of the value set are read; the one that is not set follows in proportion.
    for (value, amps) in [("20 A", 20.0), ("20", 20.0), ("2,5", 2.5), ("500 mA", 0.5)] {
        set(&mut prj, "-M1", CURRENT, value);
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(amps), Some(amps * 500.0)), "{value}");
    }
    set(&mut prj, "-M1", CURRENT, "");
    for value in ["5.5 kW", "5500 W"] {
        set(&mut prj, "-M1", POWER, value);
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(11.0), Some(5500.0)), "{value}");
    }
    // A number without a unit in an older file is in kW.
    set(&mut prj, "-M1", POWER, "");
    prj.devices.get_mut("-M1").unwrap().values.insert(POWER.into(), "5,5".into());
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(11.0), Some(5500.0)));
    set(&mut prj, "-M1", CURRENT, "20 A");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(20.0), Some(5500.0)));
    // A part that has only the other one: it is not taken for the device's.
    prj.parts[0].power.clear();
    set(&mut prj, "-M1", CURRENT, "");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (None, Some(5500.0)));
    // A device without parts.
    prj.devices.get_mut("-M1").unwrap().parts.clear();
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (None, Some(5500.0)));
    assert!(rated_part(&prj, "-M2", FnKind::Motor3).is_none());
}

#[test]
fn a_rating_that_is_no_number_above_0_falls_back_to_the_part_with_a_finding() {
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    // As an imported or hand-written file may hold them.
    for (key, value) in [(CURRENT, "about 20"), (CURRENT, "0"), (CURRENT, "-3"), (POWER, "4 kW star"), (POWER, "0")] {
        let d = prj.devices.get_mut("-M1").unwrap();
        d.values.clear();
        d.values.insert(key.into(), value.into());
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(8.0), Some(4000.0)), "{value}");
        let found = problems(&prj);
        assert_eq!(found.len(), 1, "{value}");
        assert!(found[0].message().starts_with("-M1: the rated ") && found[0].message().contains(&format!("\"{value}\"")), "{}", found[0].message());
        assert_eq!(found[0].target, Some((0, prj.pages[0].symbols[0].id)));
    }
    prj.devices.get_mut("-M1").unwrap().values.clear();
    set(&mut prj, "-M1", CURRENT, "20 A");
    assert!(problems(&prj).is_empty());
}

#[test]
fn a_power_supply_and_a_transformer_keep_their_kind_of_power() {
    let mut prj = device("psu", "-T1", FnKind::PowerSupply, "5 A", "");
    prj.parts[0].voltage = "230 V AC / 24 V DC".into();
    set(&mut prj, "-T1", CURRENT, "10 A");
    assert_eq!(read(&prj, "-T1", FnKind::PowerSupply), (Some(10.0), Some(240.0)));
    set(&mut prj, "-T1", CURRENT, "");
    set(&mut prj, "-T1", POWER, "480 W");
    assert_eq!(read(&prj, "-T1", FnKind::PowerSupply), (Some(20.0), Some(480.0)));
    let mut prj = device("trafo", "-T2", FnKind::Transformer, "", "100 VA");
    set(&mut prj, "-T2", POWER, "0.4 kW");
    assert_eq!(parse_apparent(&rated_part(&prj, "-T2", FnKind::Transformer).unwrap().power), Some(400.0));
}

#[test]
fn the_ratings_are_those_of_the_leading_function() {
    // A circuit breaker with a motor operator, a motor with a brake.
    let mut prj = device("cb3", "-Q1", FnKind::Breaker3, "100 - 160 A", "");
    sym(&mut prj, "motor1", 150.0, 100.0, "-Q1", "");
    assign(&mut prj, "-Q1", part_with("OPERATOR", Some(FnKind::Motor1), "0.5 A", ""));
    set(&mut prj, "-Q1", CURRENT, "125 A");
    assert_eq!(protective_current(&prj, "-Q1"), Some(125.0));
    assert_eq!(read(&prj, "-Q1", FnKind::Motor1).0, Some(0.5));
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Brake).power, None);
    set(&mut prj, "-M1", POWER, "5.5 kW");
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Brake).power, None);
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Motor3).power, Some(5500.0));
}

#[test]
fn a_protective_device_protects_at_the_rated_current_set_for_it_where_its_part_can_be_set() {
    let both = |prj: &Project| (protective_current(prj, "-F1"), of_device(prj, "-F1").map(|p| p.rated));
    let mut prj = device("cb1", "-F1", FnKind::Breaker1, "8 - 16 A", "");
    set(&mut prj, "-F1", CURRENT, "10 A");
    assert_eq!((both(&prj), of_device(&prj, "-F1").unwrap().part.as_str()), ((Some(10.0), Some(10.0)), "P1"));
    // One current that may be the top of a range: not known.
    prj.parts[0].current = "16 A".into();
    prj.parts[0].tech_data = "Characteristic: LSI".into();
    assert_eq!(both(&prj), (None, None));
    // Not known whether it can be set: the larger current counts.
    prj.parts[0].tech_data.clear();
    for (value, counts) in [("20", 20.0), ("10", 16.0)] {
        set(&mut prj, "-F1", CURRENT, value);
        assert_eq!(both(&prj), (Some(counts), Some(counts)));
        assert_eq!(problems(&prj).iter().map(|i| i.message()).collect::<Vec<_>>(), [format!("-F1: {value} A set for the device, but its part P1 states 16 A and not whether it can be set: the calculations take the larger, {counts} A")]);
    }
    // A characteristic that is not adjustable: the part counts.
    prj.parts[0].tech_data = "Characteristic: C".into();
    assert_eq!(both(&prj), (Some(16.0), Some(16.0)));
    // The rated current of a fuse is that of its links.
    prj.parts[0].tech_data.clear();
    prj.parts[0].subgroup = crate::sizing::FUSE_LINK.into();
    assert_eq!(both(&prj), (Some(16.0), Some(16.0)));
    // Enough without any part, nothing for one with solid links.
    prj.devices.get_mut("-F1").unwrap().parts.clear();
    assert_eq!(both(&prj), (Some(10.0), Some(10.0)));
    assign(&mut prj, "-F1", Part { subgroup: crate::sizing::SOLID_LINK.into(), ..part_with("SOLID", None, "400 A", "") });
    assert_eq!(protective_current(&prj, "-F1"), None);
}

/// What counts for a part and a value set by hand, and whether it is told.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// This current, without a message: the part is set to it, or none is set.
    Quiet(f32),
    /// This current, with a message.
    Told(f32),
    /// No current, with a message.
    Open,
}

#[test]
fn every_form_of_a_current_meets_every_value_set_by_hand() {
    use Row::*;
    const VALUES: [&str; 5] = ["", "10", "40", "100", "0"];
    // The current of the part, how it can be set, and what counts without a value, for 10, 40, 100 and 0 A.
    let kinds = [("fixed", "Characteristic: C"), ("adjustable", "Characteristic: LSI"), ("unknown", "")];
    const RANGE: [[Row; 5]; 3] = [[Quiet(63.0), Told(63.0), Told(63.0), Told(63.0), Told(63.0)], [Quiet(63.0), Told(25.0), Quiet(40.0), Told(63.0), Told(63.0)], [Quiet(63.0), Told(25.0), Quiet(40.0), Told(63.0), Told(63.0)]];
    const UNREAD: [[Row; 5]; 3] = [[Open, Told(10.0), Told(40.0), Told(100.0), Open]; 3];
    let rows: [(&str, [[Row; 5]; 3]); 18] = [
        ("63 A", [[Quiet(63.0), Told(63.0), Told(63.0), Told(63.0), Told(63.0)], [Quiet(63.0), Open, Open, Told(63.0), Told(63.0)], [Quiet(63.0), Told(63.0), Told(63.0), Told(100.0), Told(63.0)]]),
        ("3 x 63 A", [[Quiet(63.0), Told(63.0), Told(63.0), Told(63.0), Told(63.0)], [Quiet(63.0), Open, Open, Told(63.0), Told(63.0)], [Quiet(63.0), Told(63.0), Told(63.0), Told(100.0), Told(63.0)]]),
        ("63 A (IEC 60947-2)", [[Quiet(63.0), Told(63.0), Told(63.0), Told(63.0), Told(63.0)], [Quiet(63.0), Open, Open, Told(63.0), Told(63.0)], [Quiet(63.0), Told(63.0), Told(63.0), Told(100.0), Told(63.0)]]),
        // With a fixed characteristic the range is that of a family of parts.
        ("25 - 63 A", RANGE),
        ("630 mA", [[Quiet(0.63), Told(0.63), Told(0.63), Told(0.63), Told(0.63)], [Quiet(0.63), Told(0.63), Told(0.63), Told(0.63), Told(0.63)], [Quiet(0.63), Told(10.0), Told(40.0), Told(100.0), Told(0.63)]]),
        ("0.63 A", [[Quiet(0.63), Told(0.63), Told(0.63), Told(0.63), Told(0.63)], [Quiet(0.63), Told(0.63), Told(0.63), Told(0.63), Told(0.63)], [Quiet(0.63), Told(10.0), Told(40.0), Told(100.0), Told(0.63)]]),
        ("25...63 A", RANGE),
        ("25..63 A", RANGE),
        ("25 … 63 A", RANGE),
        ("25 to 63 A", RANGE),
        ("25 A - 63 A", RANGE),
        // Not to be read: the value set by hand is all there is, and that is told.
        ("630", UNREAD),
        ("63", UNREAD),
        ("C63", UNREAD),
        ("63 AT", UNREAD),
        ("on request", UNREAD),
        // Not above 0: as if nothing were stated.
        ("0 A", [[Open, Quiet(10.0), Quiet(40.0), Quiet(100.0), Open]; 3]),
        // Nothing stated: the value set by hand is all there is.
        ("", [[Open, Quiet(10.0), Quiet(40.0), Quiet(100.0), Open]; 3]),
    ];
    for (text, of_kinds) in rows {
        for ((kind, tech), of_values) in kinds.into_iter().zip(of_kinds) {
            for (value, expected) in VALUES.into_iter().zip(of_values) {
                for key in [CURRENT, SETTING] {
                    let mut prj = device("cb1", "-F1", FnKind::Breaker1, text, "");
                    prj.parts[0].tech_data = tech.into();
                    // As a file may hold it: the properties refuse some of them.
                    if !value.is_empty() {
                        prj.devices.get_mut("-F1").unwrap().values.insert(key.into(), value.into());
                    }
                    let current = protective_current(&prj, "-F1");
                    assert_eq!(current, of_device(&prj, "-F1").map(|p| p.rated), "one current for all: {text:?} {kind} {value:?} {key}");
                    // A device without a current is named by the checks that need it.
                    let told = current.is_none() || !problems(&prj).is_empty();
                    let found = match current {
                        None => Open,
                        Some(i) if told => Told(i),
                        Some(i) => Quiet(i),
                    };
                    assert_eq!(found, expected, "{text:?} {kind} {value:?} {key}");
                }
            }
        }
    }
}

#[test]
fn a_setting_above_the_rated_current_of_the_device_is_told() {
    let mut prj = device("cb3", "-Q1", FnKind::MotorProtection, "4 - 63 A", "");
    set(&mut prj, "-Q1", CURRENT, "25");
    set(&mut prj, "-Q1", SETTING, "20");
    assert!(problems(&prj).is_empty());
    set(&mut prj, "-Q1", SETTING, "40");
    assert_eq!(problems(&prj).iter().map(|i| i.message()).collect::<Vec<_>>(), ["-Q1: set to 40 A, above the rated current 25 A set for the device"]);
    assert_eq!(protective_current(&prj, "-Q1"), Some(40.0));
}

#[test]
fn a_setting_range_goes_before_a_letter_in_the_type() {
    let mut prj = device("cb3", "-Q1", FnKind::Breaker3, "12.5 - 63 A", "");
    prj.parts[0].type_number = "XT C63".into();
    set(&mut prj, "-Q1", CURRENT, "40 A");
    assert_eq!((protective_current(&prj, "-Q1"), problems(&prj).len()), (Some(40.0), 0));
    // Stated in words the characteristic counts.
    prj.parts[0].tech_data = "Characteristic: C".into();
    assert_eq!((protective_current(&prj, "-Q1"), problems(&prj).len()), (Some(63.0), 1));
    // A motor protection switch with a range as other catalogs write it keeps its setting.
    let mut prj = device("cb3", "-Q1", FnKind::MotorProtection, "10...16 A", "");
    set(&mut prj, "-Q1", CURRENT, "12 A");
    assert_eq!((of_device(&prj, "-Q1").map(|p| p.rated), problems(&prj).len()), (Some(12.0), 0));
}

#[test]
fn a_fuse_base_with_an_unreadable_link_counts_with_the_current_set() {
    let mut prj = device("fuse", "-F1", FnKind::Fuse, "160 A", "");
    assign(&mut prj, "-F1", Part { subgroup: crate::sizing::FUSE_LINK.into(), ..part_with("LINK", None, "63", "") });
    set(&mut prj, "-F1", CURRENT, "63 A");
    assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").map(|p| p.rated)), (Some(63.0), Some(63.0)));
    let found: Vec<String> = problems(&prj).iter().map(|i| i.message()).collect();
    assert_eq!(found, ["-F1: the current \"63\" of its part LINK cannot be read (expected as 63 A), the calculations take the 63 A set for the device: a lower current than that of the part can hide errors"]);
}

#[test]
fn the_magnetic_release_of_a_motor_protection_switch_does_not_follow_its_setting() {
    let mut prj = device("cb3", "-Q1", FnKind::MotorProtection, "6.3 - 10 A", "");
    let release = |prj: &Project| of_device(prj, "-Q1").map(|p| (p.rated, (p.instantaneous.0 * p.rated).round(), (p.instantaneous.1 * p.rated).round())).unwrap();
    let (_, lo, hi) = release(&prj);
    set(&mut prj, "-Q1", CURRENT, "8 A");
    assert_eq!(release(&prj), (8.0, lo, hi));
    // It follows the top of a setting range, whatever way the range is written.
    prj.parts[0].current = "16 A".into();
    set(&mut prj, "-Q1", CURRENT, "");
    let (_, lo, hi) = release(&prj);
    set(&mut prj, "-Q1", CURRENT, "12 A");
    for range in ["10 - 16 A", "10...16 A", "10..16 A", "10 … 16 A", "10 to 16 A", "10 A - 16 A"] {
        prj.parts[0].current = range.into();
        assert_eq!(release(&prj), (12.0, lo, hi), "{range}");
    }
}

#[test]
fn the_main_part_protects_whatever_the_order_of_the_parts() {
    // A circuit breaker and its auxiliary contact, neither with function templates (#1842).
    let mut prj = device("cb1", "-F1", FnKind::Breaker1, "16 A", "");
    prj.parts[0].functions.clear();
    assign(&mut prj, "-F1", part_with("AUX", None, "6 A", ""));
    prj.settle_part_refs();
    let roles = |prj: &Project| prj.devices["-F1"].parts.iter().map(|r| r.role).collect::<Vec<_>>();
    assert_eq!(roles(&prj), [PartRole::Main, PartRole::Further]);
    prj.devices.get_mut("-F1").unwrap().parts.reverse();
    assert_eq!(of_device(&prj, "-F1").map(|p| (p.part, p.rated)), Some(("P1".into(), 16.0)));
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    // The contact has a template: no part before it hides the breaker either.
    prj.parts[1].functions = vec![FunctionTemplate::new(FnKind::No, "13 14")];
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    // With the contact as the main part no part protects, and the check says so.
    let nl = Netlist::build(&prj, true);
    let found = |prj: &Project| crate::shortcircuit::problems(prj, &nl, &[]).iter().filter(|i| i.message().starts_with("-F1: drawn as a protective device")).count();
    assert_eq!(found(&prj), 0);
    for r in prj.devices.get_mut("-F1").unwrap().parts.iter_mut() {
        r.role = if r.number == "AUX" { PartRole::Main } else { PartRole::Further };
    }
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (None, 1));
    // Without a template and without a rated current: left out as well.
    prj.parts[1].functions.clear();
    prj.parts[1].current.clear();
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (None, 1));
    // An accessory is passed over, also with the role.
    prj.parts[1].accessory = true;
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (Some(16.0), 0));
}
