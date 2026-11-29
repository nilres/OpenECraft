use super::*;
use crate::sample::demo_project;

fn nets(prj: &Project) -> (Netlist, Netlist) {
    (Netlist::build(prj, true), Netlist::build(prj, false))
}

fn table(prj: &Project, kind: TableKind) -> Vec<Row> {
    let (nl, open) = nets(prj);
    rows(prj, &nl, &open, kind)
}

#[test]
fn devices_are_renamed_described_and_get_parts() {
    let mut prj = demo_project();
    let rows = table(&prj, TableKind::Devices);
    let k1 = rows.iter().find(|r| r.key == "-K1").unwrap();
    assert_eq!(k1.cells[1], "Conveyor motor");
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K1", 2, "Main contactor").unwrap());
    assert!(!set_cell(&mut prj, &open, TableKind::Devices, "-K1", 2, "Main contactor").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K1", 3, "GEN.CT-18A-24DC").unwrap());
    assert_eq!(prj.devices["-K1"].parts[0].number, "GEN.CT-18A-24DC");
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K1", 1, "Pump\\nmotor").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K1", 0, "-K9").unwrap());
    assert!(prj.pages.iter().flat_map(|p| &p.symbols).all(|s| s.tag != "-K1"));
    let k9 = table(&prj, TableKind::Devices).into_iter().find(|r| r.key == "-K9").unwrap();
    assert_eq!((k9.cells[1].as_str(), k9.cells[2].as_str()), ("Pump\nmotor", "Main contactor"));
    // Existing tags and read only columns are refused.
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K9", 0, "-Q1").unwrap_err().contains("already exists"));
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K9", 4, "1").is_err());
}

#[test]
fn every_kind_has_an_editable_column_and_a_key() {
    let prj = demo_project();
    for k in TableKind::ALL {
        assert!(k.columns().iter().any(|c| c.editable), "{k:?}");
        assert_eq!(TableKind::from_key(k.key()), Some(k));
        for r in table(&prj, k) {
            assert_eq!(r.cells.len(), k.columns().len(), "{k:?}");
        }
    }
}

#[test]
fn cables_pages_and_parts_are_changed_in_the_table() {
    let mut prj = demo_project();
    prj.cables.push(Cable { id: 900, tag: "-W90".into(), cores: "3G1.5".into(), ..Default::default() });
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Cables, "900", 4, "12,5").unwrap());
    assert_eq!(prj.cable("-W90").unwrap().length, 12.5);
    assert!(set_cell(&mut prj, &open, TableKind::Cables, "900", 4, "x").unwrap_err().contains("Not a number"));
    assert!(set_cell(&mut prj, &open, TableKind::Cables, "900", 0, "-W91").unwrap());
    assert!(prj.cable("-W91").is_some() && prj.cable("-W90").is_none());
    assert!(set_cell(&mut prj, &open, TableKind::Cables, "900", 7, "3").is_err(), "the wire count is read only");

    let page = prj.pages[0].id.to_string();
    assert!(set_cell(&mut prj, &open, TableKind::Pages, &page, 1, "Cover").unwrap());
    assert_eq!(prj.pages[0].description, "Cover");
    prj.pages[0].locked = true;
    assert!(set_cell(&mut prj, &open, TableKind::Pages, &page, 1, "Other").is_err());

    if let Some(part) = prj.parts.first().map(|p| p.number.clone()) {
        assert!(set_cell(&mut prj, &open, TableKind::Parts, &part, 5, "19.90").unwrap());
        assert!((prj.parts[0].price - 19.9).abs() < 1e-4);
        let row = table(&prj, TableKind::Parts).into_iter().find(|r| r.key == part).unwrap();
        assert_eq!(row.cells[5], "19.9");
    }
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "NO-SUCH-PART", 1, "x").is_err());
}

#[test]
fn plc_points_and_plug_pins_get_addresses_and_texts() {
    let mut prj = demo_project();
    let (_, open) = nets(&prj);
    if let Some(p) = table(&prj, TableKind::Plc).into_iter().next() {
        assert!(set_cell(&mut prj, &open, TableKind::Plc, &p.key, 3, "Conveyor running").unwrap());
        let row = table(&prj, TableKind::Plc).into_iter().find(|r| r.key == p.key).unwrap();
        assert_eq!(row.cells[3], "Conveyor running");
        assert!(set_cell(&mut prj, &open, TableKind::Plc, &p.key, 2, "x").is_err(), "the direction is read only");
    }
    for r in table(&prj, TableKind::Plugs) {
        assert!(!r.cells[0].is_empty() && r.target.is_some());
    }
}

#[test]
fn renaming_a_strip_keeps_its_data() {
    let mut prj = demo_project();
    prj.strips.entry("-X1".into()).or_default().spares = 3;
    let (_, open) = nets(&prj);
    set_cell(&mut prj, &open, TableKind::Devices, "-X1", 0, "-X5").unwrap();
    assert_eq!(prj.strips["-X5"].spares, 3);
}

#[test]
fn connections_change_all_their_wires() {
    let mut prj = demo_project();
    let rows = table(&prj, TableKind::Connections);
    let r = rows.iter().find(|r| r.cells[0].starts_with("-K1:14") || r.cells[1].contains("-K1:14")).unwrap().clone();
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Connections, &r.key, 4, "OG").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Connections, &r.key, 3, "W77").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Connections, &r.key, 9, "H07V-K").unwrap());
    let net = &open.nets[open.wire_net[&r.key.parse::<u64>().unwrap()]];
    for w in crate::wirenum::wires_of(&prj, net) {
        assert_eq!((w.color.as_str(), w.number.as_str(), w.number_fixed), ("OG", "W77", true));
        assert_eq!(w.wire_type, "H07V-K");
    }
    assert!(set_cell(&mut prj, &open, TableKind::Connections, &r.key, 6, "-W99").unwrap_err().contains("Unknown cable"));
    let restored: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    let row = table(&restored, TableKind::Connections).into_iter().find(|row| row.key == r.key).unwrap();
    assert_eq!(row.cells[9], "H07V-K");
    let (nl, open) = nets(&restored);
    let connections = crate::netlist::connections(&restored, &nl, &open);
    assert!(connections.iter().any(|c| c.wire_type == "H07V-K"));
}

#[test]
fn released_pages_are_not_changed() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    prj.pages[page].locked = true;
    let rows = table(&prj, TableKind::Devices);
    assert!(rows.iter().find(|r| r.key == "-K1").unwrap().locked);
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Devices, "-K1", 2, "x").is_err());
    let t = table(&prj, TableKind::Terminals).into_iter().find(|r| r.locked);
    if let Some(t) = t {
        assert!(set_cell(&mut prj, &open, TableKind::Terminals, &t.key, 2, "x").is_err());
    }
}

#[test]
fn terminals_are_renumbered_and_moved() {
    let mut prj = demo_project();
    let rows = table(&prj, TableKind::Terminals);
    let t = rows.iter().find(|r| r.cells[0] == "-X1" && r.cells[1] == "1").unwrap();
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Terminals, &t.key, 1, "11").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Terminals, &t.key, 0, "-X2").unwrap());
    let moved = table(&prj, TableKind::Terminals).into_iter().find(|r| r.key == t.key).unwrap();
    assert_eq!((moved.cells[0].as_str(), moved.cells[1].as_str()), ("-X2", "11"));
}

#[test]
fn csv_round_trip_applies_only_changed_cells() {
    let mut prj = demo_project();
    let rows = table(&prj, TableKind::Devices);
    let csv = to_csv(TableKind::Devices, &rows);
    assert!(csv.starts_with("Key;Device tag;Function text;Description;Part;Pages\n"));
    let (nl, open) = nets(&prj);
    assert_eq!(apply_csv(&mut prj, &nl, &open, TableKind::Devices, &csv).unwrap(), (0, vec![]));
    // Changed in a spreadsheet: a description, a rename and a row that does not exist.
    let edited = csv.replacen("-K1;Conveyor motor;;", "-K1;Conveyor motor;Main contactor;", 1).replacen("\n-P1;", "\n-P1;-P7;", 1).replace("-P1;-P7;-P1;", "-P1;-P7;") + "-Z9;-Z9;;;;\n";
    let (n, problems) = apply_csv(&mut prj, &nl, &open, TableKind::Devices, &edited).unwrap();
    assert_eq!(problems, vec!["Row -Z9 not found".to_string()]);
    assert!(n >= 1);
    assert_eq!(prj.devices["-K1"].description, "Main contactor");
    assert!(apply_csv(&mut prj, &nl, &open, TableKind::Devices, "Tag;x\n").is_err());
}

#[test]
fn fill_and_find_replace_on_filtered_rows() {
    let mut prj = demo_project();
    let rows: Vec<Row> = table(&prj, TableKind::Devices).into_iter().filter(|r| matches(r, "-S")).collect();
    assert!(rows.len() >= 2 && rows.iter().all(|r| r.key.contains("-S") || r.cells.iter().any(|c| c.to_lowercase().contains("-s"))));
    let (_, open) = nets(&prj);
    let (n, problems) = replace(&mut prj, &open, TableKind::Devices, &rows, 2, "", "Door");
    assert_eq!((n, problems.len()), (rows.len(), 0));
    let rows = table(&prj, TableKind::Devices);
    let doors: Vec<&Row> = rows.iter().filter(|r| r.cells[2] == "Door").collect();
    let (n, _) = replace(&mut prj, &open, TableKind::Devices, &doors.into_iter().cloned().collect::<Vec<_>>(), 2, "Door", "Door device");
    assert!(n >= 2);
    assert!(prj.devices.values().any(|d| d.description == "Door device"));
}

/// The demo's breaker -F1 (C6) is a circuit of the mains: its results are entered in
/// the table, measurements must be numbers and other circuits are refused.
#[test]
fn inspection_results_are_entered_in_the_table() {
    let mut prj = demo_project();
    let col = |name: &str| TableKind::Inspection.column(name).unwrap();
    let rows = table(&prj, TableKind::Inspection);
    let f1 = rows.iter().find(|r| r.key == "-F1").unwrap();
    assert_eq!(f1.cells[2], "C 6 A");
    assert_eq!(f1.cells[col("Result")], crate::inspection::Verdict::NotTested.title());
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Inspection, "-F1", col("Insulation L–PE (MΩ)"), "> 500").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Inspection, "-F1", col("Function test"), "OK").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Inspection, "-F1", col("Loop impedance Zs (Ω)"), "lots").is_err());
    assert!(set_cell(&mut prj, &open, TableKind::Inspection, "-F1", col("Result"), "fine").is_err());
    assert!(set_cell(&mut prj, &open, TableKind::Inspection, "-K1", col("Remark"), "x").unwrap_err().contains("-K1"));
    let f1 = table(&prj, TableKind::Inspection).into_iter().find(|r| r.key == "-F1").unwrap();
    assert_eq!((f1.cells[col("Insulation L–PE (MΩ)")].as_str(), f1.cells[col("Function test")].as_str()), ("> 500", openecraft_i18n::tr("OK")));
    assert_eq!(f1.cells[col("Result")], crate::inspection::Verdict::Incomplete.title());
    // The CSV round trip.
    let csv = to_csv(TableKind::Inspection, &table(&prj, TableKind::Inspection)).replace("> 500", "320");
    let (nl, open) = nets(&prj);
    assert_eq!(apply_csv(&mut prj, &nl, &open, TableKind::Inspection, &csv).unwrap(), (1, vec![]));
    assert_eq!(prj.inspection.result("-F1").unwrap().insulation, "320");
}

/// The data of the report and the visual inspection: one editable value per row.
#[test]
fn inspection_data_is_entered_in_the_table() {
    let mut prj = demo_project();
    let (nl, open) = nets(&prj);
    let rows = rows(&prj, &nl, &open, TableKind::InspectionData);
    // The demo is a TN system: no IT tests; its power supply is a source of 4 values;
    // a row adds an own item; the limits.
    let expected = crate::inspection::HeaderField::ALL.len() - 2 + crate::inspection::CHECKS.len() + 1 + 4 * crate::inspection::sources(&prj).len() + crate::inspection::LIMITS.len();
    assert_eq!(rows.len(), expected);
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "own.1.title", 1, "Emergency lighting").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "limit.loop_factor", 1, "0.8").unwrap());
    let rows = table(&prj, TableKind::InspectionData);
    assert!(rows.iter().any(|r| r.key == "own.1" && r.cells[0] == "Emergency lighting"));
    assert!(rows.iter().any(|r| r.key == "own.2.title"));
    assert_eq!(rows.iter().find(|r| r.key == "limit.loop_factor").unwrap().cells[1], "0.8");
    let source = crate::inspection::sources(&prj)[0].device.clone();
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, &format!("source.{source}.measure"), 1, "PELV").unwrap());
    assert_eq!(prj.inspection.source(&source).unwrap().measure, "pelv");
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "source.-X9.measure", 1, "PELV").is_err());
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "client", 1, "ACME").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "check.fire", 1, "OK").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "check.fire", 2, "x").is_err(), "the note is not editable");
    assert!(set_cell(&mut prj, &open, TableKind::InspectionData, "ze", 1, "low").is_err());
    let rows = table(&prj, TableKind::InspectionData);
    let row = |key: &str| rows.iter().find(|r| r.key == key).unwrap().cells[1].clone();
    assert_eq!((row("client"), row("check.fire")), ("ACME".to_string(), openecraft_i18n::tr("OK").to_string()));
    // The CSV round trip.
    let csv = to_csv(TableKind::InspectionData, &rows).replace("ACME", "ACME Ltd");
    let (nl, open) = nets(&prj);
    assert_eq!(apply_csv(&mut prj, &nl, &open, TableKind::InspectionData, &csv).unwrap(), (1, vec![]));
    assert_eq!(prj.inspection.header.client, "ACME Ltd");
}

#[test]
fn the_rating_of_a_part_is_changed_in_the_table() {
    // A part from a portal without technical data (the EPLAN Data Portal) gets its rated
    // voltage and current here, as the sizing reads them.
    let mut prj = demo_project();
    prj.parts.push(crate::parts::Part { number: "PORTAL.MCB".into(), ..Default::default() });
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 6, "400 V AC").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "16 A").unwrap());
    assert!(!set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "16 A").unwrap(), "unchanged");
    let part = prj.parts.iter().find(|p| p.number == "PORTAL.MCB").unwrap();
    assert_eq!((part.voltage.as_str(), part.current.as_str()), ("400 V AC", "16 A"));
    let row = table(&prj, TableKind::Parts).into_iter().find(|r| r.key == "PORTAL.MCB").unwrap();
    assert_eq!((row.cells[6].as_str(), row.cells[7].as_str()), ("400 V AC", "16 A"));
    assert!(!TableKind::Parts.columns()[8].editable, "the device count is read only");
}

#[test]
fn a_rating_the_sizing_cannot_read_is_refused() {
    let mut prj = demo_project();
    prj.parts.push(crate::parts::Part { number: "PORTAL.MCB".into(), ..Default::default() });
    let (_, open) = nets(&prj);
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "16").is_err(), "no unit");
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "16 amps").is_err());
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 6, "400").is_err());
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "2.5 - 4 A").unwrap());
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 7, "").unwrap(), "empty removes it");
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 5, "12.5").unwrap(), "price");
    assert_eq!(prj.parts.iter().find(|p| p.number == "PORTAL.MCB").unwrap().price, 12.5);
    assert!(set_cell(&mut prj, &open, TableKind::Parts, "PORTAL.MCB", 9, "1").is_err(), "no such column");
}

#[test]
fn the_rating_of_a_part_is_imported_from_a_csv() {
    // table_get / table_import find the columns by name, not by index
    let mut prj = demo_project();
    prj.parts.push(crate::parts::Part { number: "PORTAL.MCB".into(), voltage: "415 V AC".into(), current: "17 A".into(), ..Default::default() });
    let csv = to_csv(TableKind::Parts, &table(&prj, TableKind::Parts));
    let changed = csv.replace("415 V AC", "230 V AC").replace("17 A", "13 A");
    let (nl, open) = nets(&prj);
    assert_eq!(apply_csv(&mut prj, &nl, &open, TableKind::Parts, &changed).unwrap(), (2, vec![]));
    let part = prj.parts.iter().find(|p| p.number == "PORTAL.MCB").unwrap();
    assert_eq!((part.voltage.as_str(), part.current.as_str()), ("230 V AC", "13 A"));
    let bad = to_csv(TableKind::Parts, &table(&prj, TableKind::Parts)).replace("13 A", "13");
    let (changed, problems) = apply_csv(&mut prj, &nl, &open, TableKind::Parts, &bad).unwrap();
    assert_eq!(changed, 0);
    assert!(problems.len() == 1 && problems[0].starts_with("PORTAL.MCB: "), "{problems:?}");
}
