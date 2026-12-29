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

#[test]
fn a_file_with_foreign_headings_is_refused_without_its_scheme() {
    let mut prj = demo_project();
    prj.languages.targets.push("de".into());
    let text = file(&prj, &profile("Description", "", "de"));
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    assert!(apply_file(&mut prj, &nl, &open, TableKind::Devices, text.as_bytes(), &|_, _, _, _| None).is_err());
}

fn columns(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, h)| (k.to_string(), h.to_string())).collect()
}

#[test]
fn a_scheme_of_the_table_of_objects_is_an_export_profile_that_reads_back() {
    let mut prj = demo_project();
    let list = columns(&[("tag.letters", "Kind"), ("device.description", ""), ("tag.counter", "")]);
    let p = object_profile(&prj, " Tags ", &list).unwrap();
    crate::interchange::put_profile(&mut prj, p.clone()).unwrap();
    assert_eq!(object_schemes(&prj).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Tags"]);
    assert_eq!(object_columns(&prj, &p).unwrap(), list);
    // It is none of the tables with fixed rows, and one of those is none of the objects.
    assert!(TableKind::ALL.into_iter().all(|k| schemes(&prj, k).is_empty()) && Scheme::of_profile(&prj, &p).is_err());
    crate::interchange::put_profile(&mut prj, profile("Tag", "", "")).unwrap();
    assert_eq!(object_schemes(&prj).len(), 1);
    assert!(object_profile(&prj, "List", &list).is_err(), "that name is another table's");
    for refused in [columns(&[]), columns(&[("nope.nope", "")]), columns(&[("tag.letters", "a;b")]), columns(&[("tag.letters", ""), ("tag.letters", "")])] {
        assert!(object_profile(&prj, "New", &refused).is_err(), "{refused:?}");
    }
    assert!(object_profile(&prj, " ", &list).is_err());
    // Saved again it keeps its language.
    let mut german = p;
    german.language = "de".into();
    crate::interchange::put_profile(&mut prj, german).unwrap();
    assert_eq!(object_profile(&prj, "Tags", &list[..1]).unwrap().language, "de");
}

#[test]
fn the_export_of_the_table_of_objects_has_the_rows_with_a_column() {
    let mut prj = demo_project();
    prj.devices.entry("-K1".into()).or_default().description = "Contactor".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let run = |list: &str| {
        let args = serde_json::json!({ "table": "objects", "columns": list });
        super::file(&prj, &nl, &open, &Args(args.as_object().unwrap())).map(|f| f.1)
    };
    let rows = run("device.description;tag.letters=Kind").unwrap();
    assert_eq!(rows[0][0], "Key");
    assert_eq!(rows[0][2], "Kind");
    let k1 = rows.iter().find(|r| r[0] == "device:-K1").unwrap();
    assert_eq!((k1[1].as_str(), k1[2].as_str()), ("Contactor", "K"));
    assert!(rows.iter().any(|r| r[0].starts_with("function:")) && rows.iter().any(|r| r[0].starts_with("cable:")));
    // Functions have no description of a device.
    assert!(run("device.description").unwrap()[1..].iter().all(|r| r[0].starts_with("device:")));
    assert!(run("").is_err() && run("nope").is_err());
}
