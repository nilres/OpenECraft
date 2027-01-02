use super::*;
use crate::sample::demo_project;
use crate::tables::{apply_file, apply_scheme, csv};
use std::collections::BTreeMap;

fn profile(columns: &str, information: &str, language: &str) -> ExportProfile {
    let options = BTreeMap::from([("table".to_string(), "devices".to_string()), ("columns".into(), columns.into()), ("information".into(), information.into())]);
    ExportProfile { name: "List".into(), exporter: XLSX.into(), language: language.into(), options, charset: None }
}

/// The file the host writes with the profile: generated in its language.
fn file(prj: &Project, p: &ExportProfile) -> String {
    let language = if p.language.is_empty() { prj.languages.source.clone() } else { p.language.clone() };
    translation::with_language(prj, &language, |prj| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        csv(&Scheme::of_profile(prj, p).unwrap().export(prj, &nl, &open).unwrap())
    })
}

fn apply(prj: &mut Project, p: &ExportProfile, text: &str) -> crate::tables::Imported {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let scheme = Scheme::of_profile(prj, p).unwrap();
    apply_scheme(prj, &nl, &open, &scheme, text.as_bytes(), &|_, _, _, _| None).unwrap()
}

#[test]
fn a_scheme_writes_its_columns_in_its_order_and_language_and_reads_them_back() {
    let mut prj = demo_project();
    prj.languages.targets.push("de".into());
    prj.devices.entry("-K1".into()).or_default().description = "Contactor".into();
    let p = profile("Description; Part=Artikelnummer; Function text", "Part", "de");
    let text = file(&prj, &p);
    assert!(text.starts_with("Key;Beschreibung;Artikelnummer;Funktionstext\n"), "{}", text.lines().next().unwrap());
    let before = prj.clone();
    let done = apply(&mut prj, &p, &text);
    assert_eq!((done.changed, done.created.len(), done.problems), (0, 0, vec![]), "an unchanged file changes nothing");
    assert!(prj == before);

    let line = text.lines().find(|l| l.starts_with("-K1;")).unwrap();
    let cells: Vec<&str> = line.split(';').collect();
    // The part only informs: its change is left out, that of the description is applied.
    let edited = text.replacen(line, &format!("-K1;Main contactor;OTHER;{}", cells[3]), 1);
    let done = apply(&mut prj, &p, &edited);
    assert_eq!((done.changed, done.problems), (1, vec![]));
    assert_eq!(prj.devices["-K1"].description, "Main contactor");
    assert_eq!(prj.devices["-K1"].parts, before.devices["-K1"].parts);
}

#[test]
fn a_translated_cell_is_no_change_and_never_overwrites_the_source_text() {
    let mut prj = demo_project();
    prj.languages.targets.push("de".into());
    prj.devices.entry("-K1".into()).or_default().description = "Contactor".into();
    prj.languages.dictionary.insert("Contactor".into(), BTreeMap::from([("de".to_string(), "Schütz".to_string())]));
    let p = profile("Description", "", "de");
    let text = file(&prj, &p);
    assert!(text.contains("-K1;Schütz\n"));
    let done = apply(&mut prj, &p, &text);
    assert_eq!((done.changed, done.problems), (0, vec![]));
    let done = apply(&mut prj, &p, &text.replace("-K1;Schütz", "-K1;Hauptschütz"));
    assert_eq!((done.changed, done.problems.len()), (0, 1), "{:?}", done.problems);
    assert_eq!(prj.devices["-K1"].description, "Contactor");
}

#[test]
fn the_filter_of_a_scheme_limits_the_rows() {
    let prj = demo_project();
    let mut p = profile("Device tag", "", "");
    p.options.insert("filter".into(), "-K1".into());
    let text = file(&prj, &p);
    assert!(text.lines().count() > 1 && text.lines().skip(1).all(|l| l.contains("-K1")), "{text}");
}

#[test]
fn new_rows_need_a_designation_that_is_no_information() {
    let mut prj = demo_project();
    let p = profile("Device tag; Description", "", "");
    let text = file(&prj, &p) + ";-K77;Spare\n";
    let done = apply(&mut prj, &p, &text);
    assert_eq!(done.created, ["-K77"]);
    assert_eq!(prj.devices["-K77"].description, "Spare");
    let p = profile("Device tag; Description", "Device tag", "");
    assert!(!Scheme::of_profile(&prj, &p).unwrap().creates());
    let text = file(&prj, &p) + ";-K78;Spare\n";
    let done = apply(&mut prj, &p, &text);
    assert_eq!((done.created.len(), done.problems.len()), (0, 1), "the row is reported, not dropped");
}

#[test]
fn a_scheme_that_could_not_be_read_back_is_refused() {
    let prj = demo_project();
    let new = |columns: &str, information: &str| Scheme::new(&prj, "devices", columns, information, "");
    assert!(new("Rocket", "").unwrap_err().contains("Unknown column"));
    assert!(new("Part", "Rocket").is_err());
    assert!(new("Part; Part", "").is_err());
    assert!(Scheme::new(&prj, "rockets", "", "", "").is_err());
    assert!(new("Part=A; Description=A", "").unwrap().headings(&prj).is_err());
    assert!(new("Part=Key", "").unwrap().headings(&prj).is_err());
    assert_eq!(new("", "").unwrap().columns.len(), column_count(&prj, TableKind::Devices));
}

/// The export of a profile without a table is that of the devices: the profile reads it back.
#[test]
fn a_scheme_without_a_table_is_one_of_the_devices() {
    let mut prj = demo_project();
    let mut p = profile("Description", "", "");
    p.options.remove("table");
    assert_eq!(Scheme::of_profile(&prj, &p).unwrap().kind, TableKind::Devices);
    prj.integration.export_profiles.push(p);
    assert_eq!(schemes(&prj, TableKind::Devices).len(), 1);
    assert!(schemes(&prj, TableKind::Cables).is_empty());
}

#[test]
fn a_file_with_foreign_headings_is_refused_without_its_scheme() {
    let mut prj = demo_project();
    prj.languages.targets.push("de".into());
    let text = file(&prj, &profile("Description", "", "de"));
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    assert!(apply_file(&mut prj, &nl, &open, TableKind::Devices, text.as_bytes(), &|_, _, _, _| None).is_err());
}
