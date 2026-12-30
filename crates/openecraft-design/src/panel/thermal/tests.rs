use super::*;
use crate::model::DeviceData;
use crate::parts::PartRef;

fn device(id: u64, tag: &str, part: &str, x: f32, y: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Device, tag: tag.into(), part: part.into(), x, y, w: 60.0, h: 100.0, d: 100.0, ..Default::default() }
}

/// A power supply of 40 W at the bottom and a PLC above it.
fn project() -> Project {
    let mut prj = Project::new_default();
    prj.parts.push(Part { number: "PS".into(), tech_data: "Power loss: 40 W".into(), ..Default::default() });
    prj.parts.push(Part { number: "PLC".into(), tech_data: "Operating temperature: 0 … +55 °C".into(), ..Default::default() });
    for (tag, part) in [("-T1", "PS"), ("-A1", "PLC")] {
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: part.into(), count: 1, total:false, ..Default::default() }], ..Default::default() });
    }
    let items = vec![device(1, "-T1", "PS", 100.0, 500.0), device(2, "-A1", "PLC", 100.0, 300.0)];
    prj.layout.enclosures.push(Enclosure { items, ..Default::default() });
    prj
}

#[test]
fn limits_from_the_part_data() {
    let p = |t: &str| Part { tech_data: t.into(), ..Default::default() };
    assert_eq!(temperature_limit(&p("Operating temperature: -25 … +60 °C")), Some(60.0));
    assert_eq!(temperature_limit(&p("Max temperature: 45 °C")), Some(45.0));
    assert_eq!(temperature_limit(&p("Ambient temperature: -5...40 C")), Some(40.0));
    assert_eq!(temperature_limit(&p("Power loss: 3 W")), None);
    // In another unit.
    assert_eq!(temperature_limit(&p("Max temperature: 131 °F")).map(f32::round), Some(55.0));
    assert_eq!(temperature_limit(&p("Operating temperature: -13 … 140 °F")).map(f32::round), Some(60.0));
    assert_eq!(temperature_limit(&p("Operating temperature: -25 to 60 °C (-13 to 140 °F)")).map(f32::round), Some(60.0));
    assert_eq!(temperature_limit(&p("Operating temperature: 0 to 55")), Some(55.0));
    assert_eq!(temperature_limit(&p("Operating temperature: 0 to 55 ℃")), Some(55.0));
    assert_eq!(temperature_limit(&p("Max temperature: 55 °R")), None);
    assert_eq!(temperature_limit(&p("Operating temperature: 0 … 55 °R")), None);
}

#[test]
fn warm_air_rises_above_the_sources() {
    let prj = project();
    let e = &prj.layout.enclosures[0];
    let map = heat_map(&prj, e);
    assert_eq!(map.sources.len(), 1);
    assert_eq!((map.cols, map.rows), (55, 75));
    // Stratified: the top is warmer than the bottom.
    assert!(map.top > map.bottom);
    let above = map.at(p(130.0, 450.0)).unwrap();
    let below = map.at(p(130.0, 650.0)).unwrap();
    let beside = map.at(p(400.0, 450.0)).unwrap();
    assert!(above > below + 5.0, "{above} {below}");
    assert!(above > beside + 5.0, "{above} {beside}");
    assert!(map.max >= above && map.hottest.x > 100.0 && map.hottest.x < 160.0, "{:?}", map.hottest);
}

#[test]
fn devices_in_the_plume_get_too_warm() {
    let mut prj = project();
    let e = &prj.layout.enclosures[0];
    let map = heat_map(&prj, e);
    let t = device_temperatures(&prj, e, &map);
    let plc = t.iter().find(|t| t.tag == "-A1").unwrap();
    let ps = t.iter().find(|t| t.tag == "-T1").unwrap();
    assert_eq!((plc.limit, plc.loss, ps.loss), (Some(55.0), None, Some(40.0)));
    assert!(plc.temperature > ps.temperature, "the PLC sits in the warm air of the supply");
    // Hot ambient: the PLC above the supply exceeds its 55 °C.
    prj.layout.enclosures[0].climate.ambient_max = 45.0;
    prj.layout.enclosures[0].climate.inside_max = 50.0;
    let f = crate::panel::validate(&prj, &prj.layout.enclosures[0]);
    assert!(f.iter().any(|f| f.kind == crate::panel::CheckKind::Thermal && f.items == vec![2]), "{f:#?}");
    // Side by side it stays cool enough.
    prj.layout.enclosures[0].items[1].x = 400.0;
    let f = crate::panel::validate(&prj, &prj.layout.enclosures[0]);
    assert!(!f.iter().any(|f| f.kind == crate::panel::CheckKind::Thermal && f.items == vec![2]), "{f:#?}");
}

#[test]
fn a_duct_above_holds_the_plume_back() {
    let mut prj = project();
    let free = heat_map(&prj, &prj.layout.enclosures[0]);
    let duct = PanelItem { id: 3, kind: ItemKind::Duct, x: 0.0, y: 440.0, w: 500.0, h: 40.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures[0].items.push(duct);
    let e = &prj.layout.enclosures[0];
    let held = heat_map(&prj, e);
    assert_eq!(held.sources[0].ceiling, Some(480.0));
    // Warmer between the supply and the duct, cooler above the duct.
    let (below, above) = (p(130.0, 482.0), p(130.0, 400.0));
    assert!(held.air(below, 0) > free.air(below, 0) + 0.5, "{} {}", held.air(below, 0), free.air(below, 0));
    assert!(held.air(above, 0) < free.air(above, 0) - 1.0, "{} {}", held.air(above, 0), free.air(above, 0));
    // The PLC above the duct gets less of it.
    let plc = |m: &HeatMap| device_temperatures(&prj, e, m).into_iter().find(|t| t.tag == "-A1").unwrap().temperature;
    assert!(plc(&held) < plc(&free));
}

#[test]
fn forced_air_weakens_the_plumes() {
    let mut prj = project();
    let still = heat_map(&prj, &prj.layout.enclosures[0]).sources[0].rise;
    prj.layout.enclosures[0].climate.extra_loss = 500.0;
    let forced = heat_map(&prj, &prj.layout.enclosures[0]).sources[0].rise;
    assert!((forced - still * 0.5).abs() < 1e-4, "{forced} {still}");
}

#[test]
fn an_open_assembly_stands_in_the_room_air() {
    let mut prj = project();
    let closed = heat_map(&prj, &prj.layout.enclosures[0]);
    assert!(!closed.open && closed.mean > closed.bottom);
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Assembly;
    let ambient = prj.layout.enclosures[0].climate.ambient_max;
    let open = heat_map(&prj, &prj.layout.enclosures[0]);
    // No inside air: room air at the plate, not stratified; only the plume rises.
    assert!(open.open);
    assert_eq!((open.mean, open.bottom, open.top), (ambient, ambient, ambient));
    assert!((open.min - ambient).abs() < 0.1, "{}", open.min);
    assert!(open.max > ambient + 5.0 && open.max < closed.max, "{} {}", open.max, closed.max);
    // The depth of the assembly does not matter.
    prj.layout.enclosures[0].depth *= 3.0;
    assert_eq!(heat_map(&prj, &prj.layout.enclosures[0]).temps, open.temps);
    // The hot spot is told against the room air.
    prj.layout.enclosures[0].climate.ambient_max = 40.0;
    let f = crate::panel::validate(&prj, &prj.layout.enclosures[0]);
    let hot = f.iter().find(|f| f.kind == crate::panel::CheckKind::Thermal && f.items.is_empty()).expect("hot spot");
    assert!(hot.message.contains("room air"), "{}", hot.message);
}

/// The plate project with a second device of 40 W, both at given heights of the door.
fn halves(a: f32, b: f32) -> Project {
    let mut prj = project();
    let mut second = prj.devices["-T1"].clone();
    second.parts[0].number = "PS".into();
    prj.devices.insert("-T2".into(), second);
    prj.devices.remove("-A1");
    let items = [device(1, "-T1", "PS", 100.0, a), device(2, "-T2", "PS", 300.0, b)];
    prj.layout.enclosures[0].items = items.into_iter().map(|i| PanelItem { face: Face::Door, ..i }).collect();
    prj
}

fn balance_of(prj: &Project) -> Balance {
    balance(prj, &prj.layout.enclosures[0]).unwrap()
}

#[test]
fn the_halves_of_an_enclosure_are_compared() {
    // 800 mm high: one device in each half.
    let b = balance_of(&halves(100.0, 600.0));
    assert_eq!((b.upper, b.lower, b.difference(), b.state(25.0)), (40.0, 40.0, Some(0.0), BalanceState::Even));
    // Both above the middle.
    let b = balance_of(&halves(100.0, 200.0));
    assert_eq!((b.upper, b.lower, b.difference(), b.state(25.0)), (80.0, 0.0, Some(100.0), BalanceState::Unequal));
    assert_eq!(b.items, vec![1, 2]);
    // A quarter of the second one above the middle: 50 W against 30 W, exactly 25 % apart.
    let b = balance_of(&halves(100.0, 375.0));
    assert!((b.upper - 50.0).abs() < 1e-3 && (b.lower - 30.0).abs() < 1e-3, "{b:?}");
    assert_eq!((b.state(25.0), b.state(26.0), b.state(0.0)), (BalanceState::Unequal, BalanceState::Even, BalanceState::NotChecked));
    assert_eq!(b.items, vec![1], "the one in the half that has more");
}

#[test]
fn a_loss_too_small_to_warm_the_enclosure_is_not_reported() {
    let mut prj = halves(100.0, 200.0);
    prj.parts.iter_mut().find(|p| p.number == "PS").unwrap().tech_data = "Power loss: 2 W".into();
    let b = balance_of(&prj);
    assert!(b.rise > 0.0 && b.rise < BALANCE_RISE, "{b:?}");
    assert_eq!((b.difference(), b.state(25.0)), (Some(100.0), BalanceState::Negligible));
    assert!(!crate::panel::validate(&prj, &prj.layout.enclosures[0]).iter().any(|f| f.message.contains("unequal power loss")));
    prj.layout.enclosures[0].climate.extra_loss = 5.0;
    assert_eq!(balance_of(&prj).state(25.0), BalanceState::NotVerified);
}

#[test]
fn unknown_power_loss_is_never_even() {
    let mut prj = halves(100.0, 600.0);
    prj.layout.enclosures[0].climate.extra_loss = 5.0;
    assert_eq!(balance_of(&prj).state(25.0), BalanceState::NotVerified, "a loss without a place");
    prj.layout.enclosures[0].climate.extra_loss = 0.0;
    prj.layout.enclosures[0].items.push(device(3, "-A1", "", 400.0, 100.0));
    let b = balance_of(&prj);
    assert_eq!((b.state(25.0), b.without_data), (BalanceState::NotVerified, vec!["-A1".to_string()]));
    prj.layout.enclosures[0].items = Default::default();
    assert_eq!(balance_of(&prj).state(25.0), BalanceState::NotVerified, "no power loss at all");
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Assembly;
    assert_eq!(balance(&prj, &prj.layout.enclosures[0]), None, "an open assembly");
}

#[test]
fn the_layout_check_reports_unequal_halves_by_its_limit() {
    let found = |prj: &Project| crate::panel::validate(prj, &prj.layout.enclosures[0]).into_iter().find(|f| f.message.contains("unequal power loss"));
    let mut prj = halves(100.0, 200.0);
    let f = found(&prj).unwrap();
    assert_eq!((f.kind, f.items), (crate::panel::CheckKind::Thermal, vec![1, 2]));
    assert!(f.message.contains("80 W in the upper half and 0 W in the lower half (100 % apart, limit 25 %): move devices down"), "{}", f.message);
    prj.layout.checks.loss_difference = 0.0;
    assert!(found(&prj).is_none());
    assert!(found(&halves(100.0, 600.0)).is_none());
    let mut low = halves(500.0, 600.0);
    low.layout.enclosures[0].items.push(device(3, "-A1", "", 400.0, 100.0));
    let text = found(&low).unwrap().message;
    assert!(text.contains("move devices up") && text.ends_with("no power loss data: -A1"), "{text}");
}

#[test]
fn the_halves_are_compared_with_the_simultaneity_factors() {
    use crate::properties::{set, Object};
    let mut prj = halves(100.0, 600.0);
    let t2 = Object::Device("-T2".into());
    set(&mut prj, &t2, "device.simultaneity_factor", "0.5").unwrap();
    let b = balance_of(&prj);
    assert_eq!((b.upper, b.lower, b.state(25.0)), (40.0, 20.0, BalanceState::Unequal));
    set(&mut prj, &t2, "device.simultaneity_factor", "2").unwrap();
    let b = balance_of(&prj);
    assert_eq!((b.lower, b.state(25.0), b.bad_factors), (40.0, BalanceState::NotVerified, vec!["-T2".to_string()]));
}
