use openecraft_integration::integration::*;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Project;
use openecraft_core::analysis::Analysis;
use std::collections::BTreeMap;

fn setup() -> (Project, Analysis) {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    (prj, an)
}

fn first_part(prj: &Project, an: &Analysis) -> String {
    bom(prj, an).first().expect("demo project has a BOM").part.clone()
}

#[test]
fn changes_on_both_sides_are_conflicts() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    let c = connector("erp").unwrap();
    export(&mut prj, &an, c, "2026-10-01");
    // Changed in the project after the export …
    part_mut(&mut prj, &part).unwrap().description = "Local text".into();
    // … unchanged in the ERP system: the import keeps the project's value.
    let exported = (c.export)(&demo_project(), &an);
    assert!(import(&prj, &an, c, &exported, &BTreeMap::new()).unwrap().changes.is_empty());
    // … and changed there as well: a conflict.
    let text = format!("part_number;description\n{part};ERP text\n");
    let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
    assert_eq!(p.conflicts(), 1);
    assert_eq!(apply(&mut prj, &an, c, &p.changes, false, ""), 0);
    assert_eq!(prj.integration.log.last().unwrap().conflicts, 1);
    assert_eq!(apply(&mut prj, &an, c, &p.changes, true, ""), 1);
    assert_eq!(prj.parts.iter().find(|x| x.number == part).unwrap().description, "ERP text");
}

#[test]
fn erp_import_takes_over_numbers_prices_and_stock() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    let c = connector("erp").unwrap();
    let text = format!("Material;Matnr;Preis;Bestand;Lieferzeit\n{part};4711;12,50;7;14\nNOPE.PART;1;1;1;1\n");
    let mapping = BTreeMap::from([("erp_number".to_string(), "Matnr".to_string())]);
    let p = import(&prj, &an, c, &text, &mapping).unwrap();
    assert_eq!(p.records, 2);
    assert_eq!(p.unmatched, vec!["NOPE.PART".to_string()]);
    let fields: Vec<Field> = p.changes.iter().map(|c| c.field).collect();
    assert!(fields.contains(&Field::ErpNumber) && fields.contains(&Field::Stock) && fields.contains(&Field::LeadTime), "{fields:?}");
    let n = apply(&mut prj, &an, c, &p.changes, false, "2026-10-24");
    assert_eq!(n, p.changes.len());
    let link = &prj.integration.items[&part];
    assert_eq!((link.erp_number.as_str(), link.stock, link.lead_time), ("4711", Some(7.0), Some(14)));
    assert_eq!(prj.parts.iter().find(|x| x.number == part).unwrap().price, 12.5);
    assert_eq!(prj.integration.log.last().unwrap().direction, Direction::Import);
    // Parts are found by their ERP number alone afterwards.
    let again = import(&prj, &an, c, "erp_number;stock\n4711;9\n", &BTreeMap::new()).unwrap();
    assert_eq!(again.changes.len(), 1);
    assert_eq!(again.changes[0].key, part);
}

#[test]
fn every_connector_has_an_id_of_its_own_and_exports() {
    let (prj, an) = setup();
    for (i, c) in CONNECTORS.iter().enumerate() {
        assert!(CONNECTORS[..i].iter().all(|o| o.id != c.id), "{}", c.id);
        assert!(!c.accepts.is_empty());
        let text = (c.export)(&prj, &an);
        assert!(!text.is_empty(), "{}", c.id);
        // Exports read back by the same connector change nothing.
        let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
        assert!(p.changes.is_empty(), "{}: {:?}", c.id, p.changes);
        assert!(p.unmatched.is_empty(), "{}: {:?}", c.id, p.unmatched);
    }
    for s in System::ALL {
        assert!(CONNECTORS.iter().any(|c| c.system == s), "{s:?}");
    }
}

#[test]
fn plm_lifecycle_and_obsolete_parts_warning() {
    let (mut prj, an) = setup();
    let c = connector("plm").unwrap();
    let used = prj.devices.iter().find_map(|(_, d)| d.parts.first().map(|r| r.number.clone())).unwrap();
    let text = format!(r#"{{"items": [{{"part_number": "{used}", "item_id": "PLM-1", "revision": "B", "lifecycle": "Obsolete"}}]}}"#);
    let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
    assert_eq!(p.changes.len(), 3);
    apply(&mut prj, &an, c, &p.changes, false, "");
    let issues = problems(&prj);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message().contains(&used));
    assert!(openecraft_analysis::checked_analysis(&prj).issues.iter().any(|i| i.message() == issues[0].message()));
}

#[test]
fn procurement_rounds_to_packs_and_reads_confirmations() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    part_mut(&mut prj, &part).unwrap().pack_quantity = 50;
    let c = connector("procurement").unwrap();
    let text = (c.export)(&prj, &an);
    let rows = openecraft_parts::parse_csv(&text);
    let col = |f: Field| rows[0].iter().position(|h| h == f.code()).unwrap();
    let row = rows.iter().find(|r| r[col(Field::PartNumber)] == part).unwrap();
    assert_eq!(number(&row[col(Field::ToOrder)]).unwrap() % 50.0, 0.0);
    let confirm = format!("Artikel;Bestellstatus;Liefertermin\n{part};confirmed;2026-11-02\n");
    let p = import(&prj, &an, c, &confirm, &BTreeMap::new()).unwrap();
    apply(&mut prj, &an, c, &p.changes, false, "");
    assert_eq!(prj.integration.items[&part].order_status, "confirmed");
    assert_eq!(prj.integration.items[&part].delivery, "2026-11-02");
}
