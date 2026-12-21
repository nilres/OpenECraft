use openecraft_analysis::reports;
use openecraft_core::model::*;
use openecraft_core::model::panel::{Roof, RoofShape};
use openecraft_core::panel::buildings::add_building;
use openecraft_core::model::panel::{PvArray, PvString};

/// A building with a gable roof and a PV array of `columns` × `rows` generic 430 W
/// modules, and an inverter =PV-T1 (2 trackers, 1000 V, MPP range 160 - 950 V, 16 A /
/// 20 A per tracker).
fn plant(columns: u32, rows: u32) -> Project {
    let mut prj = Project::default();
    let bi = add_building(&mut prj, "+B1").unwrap();
    let a = PvArray { name: "PV1".into(), x: 5000.0, z: 6000.0, columns, rows, ..Default::default() };
    prj.layout.buildings[bi].roofs.push(Roof { name: "R1".into(), shape: RoofShape::Gable, width: 30_000.0, depth: 30_000.0, pitch: 30.0, solar: vec![a], ..Default::default() });
    let mut inv = openecraft_core::model::DeviceData::default();
    inv.parts.push(openecraft_parts::PartRef { number: "GEN.INV-PV-10KW".into(), count: 1, total: false, ..Default::default() });
    prj.devices.insert("=PV-T1".into(), inv);
    prj
}

fn strings(prj: &mut Project, list: &[(u32, u32, &str, u32)]) {
    let a = &mut prj.layout.buildings[0].roofs[0].solar[0];
    a.strings = list.iter().enumerate().map(|(k, &(series, parallel, inverter, mppt))| PvString { id: k as u64 + 1, name: format!("S{}", k + 1), series, parallel, inverter: inverter.into(), mppt }).collect();
}

#[test]
fn the_report_lists_every_string_with_its_values() {
    let mut prj = plant(4, 2);
    strings(&mut prj, &[(4, 1, "=PV-T1", 1), (4, 1, "=PV-T1", 2)]);
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let t = reports::table(&prj, &an, openecraft_core::model::ReportKind::PvStrings);
    assert_eq!(t.rows.len(), 4, "two strings, the total and the temperatures");
    assert_eq!(t.rows[0][..7], ["+B1", "PV1", "S1", "4 × 1", "GEN.PV-430W", "=PV-T1", "1"]);
    assert_eq!(t.rows[0][7..], ["171", "130", "113", "13.2", "14.2", "1.72"]);
    assert_eq!((t.rows[2][0].as_str(), t.rows[2][12].as_str()), ("Total", "3.44"));
    assert!(t.rows[3][0].contains("-10 °C"));
}

