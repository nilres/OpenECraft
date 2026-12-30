use super::*;
use crate::model::DeviceData;
use crate::panel::PanelItem;
use crate::parts::{Part, PartRef};

fn part(number: &str, weight: f32) -> Part {
    Part { number: number.into(), weight, ..Default::default() }
}

fn device(id: u64, tag: &str) -> PanelItem {
    PanelItem { id, kind: ItemKind::Device, tag: tag.into(), w: 50.0, h: 80.0, d: 70.0, ..Default::default() }
}

/// An enclosure of 12 kg with five devices of 0.5, 1, 1.5, 2 and 2.5 kg.
fn project() -> Project {
    let mut prj = Project::new_default();
    prj.parts.push(part("BODY", 12.0));
    let mut items = Vec::new();
    for k in 1..=5u64 {
        let (tag, number) = (format!("-K{k}"), format!("P{k}"));
        prj.parts.push(part(&number, k as f32 * 0.5));
        prj.devices.insert(tag.clone(), DeviceData { parts: vec![PartRef { number, count: 1, total: false, ..Default::default() }], ..Default::default() });
        items.push(device(k, &tag));
    }
    prj.layout.enclosures.push(Enclosure { part: "BODY".into(), items, ..Default::default() });
    prj
}

fn weight(prj: &Project) -> Weight {
    enclosure_weight(prj, &prj.layout.enclosures[0])
}

#[test]
fn five_parts_add_up_with_the_enclosure() {
    let w = weight(&project());
    assert_eq!(w.own, 12.0);
    assert_eq!(w.mounted, 7.5);
    assert_eq!(w.total(), 19.5);
    assert!(w.without_weight.is_empty());
}

#[test]
fn swapping_a_part_changes_the_total() {
    let mut prj = project();
    prj.parts.push(part("HEAVY", 10.0));
    prj.devices.get_mut("-K1").unwrap().parts[0].number = "HEAVY".into();
    assert_eq!(weight(&prj).total(), 19.5 - 0.5 + 10.0);
}

#[test]
fn a_device_counts_once_with_all_its_parts_and_their_counts() {
    let mut prj = project();
    prj.devices.get_mut("-K2").unwrap().parts.push(PartRef { number: "P1".into(), count: 3, total: false, ..Default::default() });
    // A terminal of the device placed on its own is the same device.
    prj.layout.enclosures[0].items.push(PanelItem { terminal: "1".into(), ..device(6, "-K2") });
    assert_eq!(weight(&prj).mounted, 7.5 + 3.0 * 0.5);
}

#[test]
fn parts_without_a_weight_count_as_nothing_and_are_listed() {
    let mut prj = project();
    prj.parts.push(part("LIGHT", 0.0));
    prj.devices.get_mut("-K3").unwrap().parts[0].number = "LIGHT".into();
    prj.devices.get_mut("-K4").unwrap().parts[0].number = "UNKNOWN".into();
    prj.devices.get_mut("-K5").unwrap().parts.push(PartRef { number: "LIGHT".into(), count: 1, total: false, ..Default::default() });
    let w = weight(&prj);
    assert_eq!(w.mounted, 0.5 + 1.0 + 2.5);
    assert_eq!(w.without_weight, ["LIGHT", "UNKNOWN"]);
}

#[test]
fn profiles_count_their_cut_length_and_accessories_their_part() {
    let mut prj = project();
    prj.parts.push(Part { quantity_unit: "m".into(), ..part("RAIL", 0.4) });
    prj.parts.push(Part { width: 2000.0, ..part("DUCT", 1.0) });
    prj.parts.push(part("FAN", 0.8));
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { id: 10, kind: ItemKind::Rail, part: "RAIL".into(), w: 500.0, h: 35.0, ..Default::default() });
    e.items.push(PanelItem { id: 11, kind: ItemKind::Duct, part: "DUCT".into(), w: 40.0, h: 600.0, ..Default::default() });
    e.items.push(PanelItem { id: 12, kind: ItemKind::Accessory, part: "FAN".into(), w: 100.0, h: 100.0, ..Default::default() });
    let w = weight(&prj);
    assert!((w.mounted - (7.5 + 0.2 + 0.3 + 0.8)).abs() < 1e-4, "{}", w.mounted);
}

#[test]
fn a_device_without_parts_counts_the_part_of_its_item() {
    let mut prj = project();
    prj.parts.push(part("LOOSE", 4.0));
    prj.layout.enclosures[0].items.push(PanelItem { part: "LOOSE".into(), ..device(7, "-X9") });
    assert_eq!(weight(&prj).mounted, 7.5 + 4.0);
}

#[test]
fn an_open_assembly_and_a_room_have_no_parts_of_their_own() {
    let mut prj = project();
    // Converted from a cabinet: the body part stays behind.
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Assembly;
    assert_eq!(weight(&prj).own, 0.0);
    assert_eq!(weight(&prj).total(), 7.5);
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Room;
    assert_eq!(weight(&prj).own, 0.0);
}

#[test]
fn devices_and_items_without_a_part_are_listed() {
    let mut prj = project();
    prj.devices.get_mut("-K5").unwrap().parts.clear();
    let e = &mut prj.layout.enclosures[0];
    e.items.push(device(8, "-K8"));
    e.items.push(PanelItem { id: 9, kind: ItemKind::Rail, w: 300.0, h: 35.0, ..Default::default() });
    let w = weight(&prj);
    assert_eq!(w.mounted, 5.0);
    assert_eq!(w.without_part, ["-K5".to_string(), "-K8".into(), ItemKind::Rail.title().into()]);
    assert!(w.without_weight.is_empty());
}

#[test]
fn an_enclosure_without_a_part_is_listed() {
    let mut prj = project();
    let e = &mut prj.layout.enclosures[0];
    (e.name, e.part) = ("+CAB9".into(), String::new());
    let w = weight(&prj);
    assert_eq!(w.own, 0.0);
    assert_eq!(w.mounted, 7.5);
    assert_eq!(w.without_part, ["+CAB9"]);
    // An open assembly has no body to miss.
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Assembly;
    assert!(weight(&prj).without_part.is_empty());
}

#[test]
fn a_part_an_item_stands_for_is_not_weighed_again_with_its_device() {
    let mut prj = project();
    prj.parts.push(part("PLATE", 6.0));
    prj.devices.get_mut("-K1").unwrap().parts.push(PartRef { number: "PLATE".into(), count: 1, total: false, ..Default::default() });
    prj.layout.enclosures[0].items.push(PanelItem { id: 20, kind: ItemKind::MountingPlate, tag: "-K1".into(), part: "PLATE".into(), w: 100.0, h: 100.0, ..Default::default() });
    assert_eq!(weight(&prj).mounted, 7.5 + 6.0);
}

#[test]
fn copper_bars_weigh_their_flat_bar_without_the_holes() {
    use crate::model::manufacturing::{BarHole, Bend, CopperBar};
    let mut prj = project();
    prj.layout.enclosures[0].name = "+A1".into();
    let bar = CopperBar { id: 1, enclosure: "+A1".into(), name: "L1".into(), width: 40.0, thickness: 10.0, count: 3, segments: vec![1000.0], ..Default::default() };
    prj.layout.manufacturing.bars.push(bar.clone());
    // 1000 x 40 x 10 mm of copper are 3.572 kg, three times.
    assert!((weight(&prj).bars - 3.0 * 3.572).abs() < 1e-3, "{:?}", weight(&prj));
    assert!((weight(&prj).total() - 19.5 - 10.716).abs() < 1e-3);
    // A slot of 20 x 10 mm: the circle of 10 mm and 10 x 10 mm.
    prj.layout.manufacturing.bars[0].count = 1;
    prj.layout.manufacturing.bars[0].holes.push(BarHole { at: 500.0, diameter: 10.0, slot: 20.0, ..Default::default() });
    let gone = (std::f32::consts::PI * 25.0 + 100.0) * 10.0 * COPPER;
    assert!((weight(&prj).bars - (3.572 - gone)).abs() < 1e-4, "{:?}", weight(&prj));
    // Bent at a right angle with an inner radius of 10 mm: an L of 30 and 30 mm outside is 10 mm straight at each end and
    // a quarter circle of 15 mm between.
    let bent = CopperBar { segments: vec![30.0, 30.0], bends: vec![Bend { angle: 90.0, radius: 10.0, ..Default::default() }], count: 1, ..bar.clone() };
    let volume = (20.0 + std::f32::consts::FRAC_PI_2 * 15.0) * 400.0;
    assert!((copper::volume(&bent, &prj.layout.manufacturing.bar_rules) - volume).abs() < 0.1);
    // The bar of another enclosure is not in it; one without a section is listed.
    prj.layout.manufacturing.bars = vec![CopperBar { enclosure: "+B1".into(), ..bar.clone() }, CopperBar { name: "N".into(), width: 0.0, ..bar }];
    let w = weight(&prj);
    assert_eq!((w.bars, w.without_weight), (0.0, vec!["N".to_string()]));
}
