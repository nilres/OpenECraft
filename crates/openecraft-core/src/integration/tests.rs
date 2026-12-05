use super::*;
use crate::sample::demo_project;

fn setup() -> (Project, Analysis) {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    (prj, an)
}

#[test]
fn field_codes_are_unique_and_found_by_alias() {
    for (i, f) in Field::ALL.iter().enumerate() {
        assert!(Field::ALL[..i].iter().all(|o| o.code() != f.code()));
        assert_eq!(Field::from_code(f.code()), Some(*f));
        assert_eq!(column_field(f.code(), &BTreeMap::new()), Some(*f));
    }
    let none = BTreeMap::new();
    assert_eq!(column_field("Material", &none), Some(Field::PartNumber));
    assert_eq!(column_field("Lager-Bestand", &none), Some(Field::Stock));
    assert_eq!(column_field("Part No.", &none), Some(Field::PartNumber));
    let mapping = BTreeMap::from([("erp_number".to_string(), "Matnr".to_string())]);
    assert_eq!(column_field("MATNR", &mapping), Some(Field::ErpNumber));
}

#[test]
fn numbers_of_other_systems() {
    assert_eq!(number("12,5"), Some(12.5));
    assert_eq!(number("1.234,5"), Some(1234.5));
    assert_eq!(number("1,234.5"), Some(1234.5));
    assert_eq!(number("3 pcs"), Some(3.0));
    assert_eq!(number("abc"), None);
    assert_eq!(fmt_number(2.50), "2.5");
    assert_eq!(fmt_number(3.0), "3");
}

#[test]
fn pdm_documents_and_project() {
    let (mut prj, an) = setup();
    let c = connector("pdm").unwrap();
    let page = prj.pages[0].name.clone();
    let mut v: Value = serde_json::from_str(&(c.export)(&prj, &an)).unwrap();
    v["project"]["document_number"] = "DOC-100".into();
    v["documents"][0]["state"] = "Released".into();
    let p = import(&prj, &an, c, &v.to_string(), &BTreeMap::new()).unwrap();
    assert_eq!(p.changes.len(), 2, "{:?}", p.changes);
    apply(&mut prj, &an, c, &p.changes, false, "");
    assert_eq!(prj.integration.project.number, "DOC-100");
    assert_eq!(prj.integration.documents[&page].state, "Released");
}

#[test]
fn ecad_assigns_parts_to_devices() {
    let (mut prj, an) = setup();
    let c = connector("ecad").unwrap();
    let tag = prj.devices.keys().next().unwrap().clone();
    let text = format!("refdes;part;description\n{tag};GEN.NEW-PART;From PCB\n");
    let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
    assert_eq!(p.changes.len(), 2);
    apply(&mut prj, &an, c, &p.changes, false, "");
    assert_eq!(prj.devices[&tag].parts[0].number, "GEN.NEW-PART");
    assert_eq!(prj.devices[&tag].description, "From PCB");
}

#[test]
fn mcad_moves_devices() {
    let (mut prj, an) = setup();
    let c = connector("mcad").unwrap();
    let text = (c.export)(&prj, &an);
    let rows = openecraft_parts::parse_csv(&text);
    let (tag, x) = (rows[1][1].clone(), number(&rows[1][4]).unwrap());
    let moved = format!("tag;x\n{tag};{}\n", x + 25.0);
    let p = import(&prj, &an, c, &moved, &BTreeMap::new()).unwrap();
    assert_eq!(p.changes.len(), 1);
    apply(&mut prj, &an, c, &p.changes, false, "");
    let (e, i) = placement(&prj, &tag).unwrap();
    assert_eq!(prj.layout.enclosures[e].items[i].x, x + 25.0);
}

#[test]
fn wiring_machine_feedback_sets_wiring_marks() {
    let (mut prj, an) = setup();
    assert!(!an.wiring.is_empty());
    let c = connector("wiring_machine").unwrap();
    let text = (c.export)(&prj, &an);
    assert!(text.lines().count() == an.wiring.len() + 1);
    let (a, b) = (an.wiring[0].from.clone(), an.wiring[1].from.clone());
    let (a_to, b_to) = (an.wiring[0].to.clone(), an.wiring[1].to.clone());
    let feedback = format!("from;to;result;comment\n{a};{a_to};OK;\n{b};{b_to};NOK;Crimp height\n");
    let p = import(&prj, &an, c, &feedback, &BTreeMap::new()).unwrap();
    apply(&mut prj, &an, c, &p.changes, false, "");
    assert_eq!(wiring::status(&prj, &an.wiring[0]), wiring::Status::Done);
    assert_eq!(wiring::status(&prj, &an.wiring[1]), wiring::Status::Problem);
    assert_eq!(wiring::mark_of(&prj, &an.wiring[1]).unwrap().note, "Crimp height");
}

#[test]
fn exchange_file_is_read_by_the_connectors() {
    let (prj, an) = setup();
    let text = exchange(&prj, &an);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["format"], "openecraft.exchange/1");
    for c in CONNECTORS {
        let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
        assert!(p.changes.is_empty(), "{}: {:?}", c.id, p.changes);
    }
}

#[test]
fn bad_files_are_reported() {
    let (prj, an) = setup();
    let c = connector("erp").unwrap();
    assert!(import(&prj, &an, c, "foo;bar\n1;2\n", &BTreeMap::new()).is_err());
    assert!(import(&prj, &an, c, "{ nope", &BTreeMap::new()).is_err());
}

#[test]
fn integration_data_survives_saving() {
    let (mut prj, an) = setup();
    let c = connector("erp").unwrap();
    export(&mut prj, &an, c, "2026-10-24");
    prj.integration.profiles.push(Profile { name: "SAP".into(), connector: "erp".into(), mapping: BTreeMap::from([("erp_number".into(), "MATNR".into())]) });
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.integration, prj.integration);
    assert!(Project::default().integration.is_empty());
}
