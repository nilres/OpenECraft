use super::*;
use crate::model::SymbolInst;

#[test]
fn a_function_keeps_the_template_of_its_designations() {
    let mut prj = Project::default();
    let part = Part {
        number: "T.K1".into(),
        functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24"), FunctionTemplate::new(FnKind::No, "33 34")],
        ..Default::default()
    };
    prj.parts.push(part);
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false });
    let no = |id: u64, x: f32, pins: &[&str]| SymbolInst { id, sym: "no".into(), tag: "-K1".into(), pos: crate::geom::p(x, 0.0), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
    // The left contact has no designations, the right one those of the second template.
    prj.pages[0].symbols.extend([no(7, 10.0, &[]), no(8, 20.0, &["23", "24"])]);
    let pairing = pair_templates(&prj, None, "-K1");
    let pins: Vec<(u64, &str)> = pairing.pairs.iter().map(|(id, t)| (*id, t.pins.as_str())).collect();
    assert_eq!(pins, vec![(7, "13 14"), (8, "23 24")]);
    assert_eq!(pairing.open, vec![FunctionTemplate::new(FnKind::No, "33 34")]);
    assert!(pairing.unpaired.is_empty());
    assert_eq!(reserve_functions(&prj, None, "-K1"), pairing.open);
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 1);
    let pins = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.join(" ");
    assert_eq!((pins(7), pins(8)), ("13 14".to_string(), "23 24".to_string()));
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 0);
}

#[test]
fn a_part_brings_its_assembly_into_the_project() {
    let mut db = PartsDb::default();
    let part = |number: &str, of: &[&str]| Part { number: number.into(), components: of.iter().map(|n| Component { number: n.to_string(), quantity: 2.0 }).collect(), ..Default::default() };
    // A cycle (T.C names T.A again) ends where a part is already there.
    for p in [part("T.A", &["T.B"]), part("T.B", &["T.C"]), part("T.C", &["T.A"]), part("T.OTHER", &[])] {
        db.upsert(p);
    }
    let mut prj = Project::default();
    ensure_in_project(&mut prj, &db, "T.A");
    let numbers: Vec<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers, vec!["T.A", "T.B", "T.C"]);
    assert_eq!(assembly_components(&prj, "T.A", 1.0), vec![("T.B".to_string(), 2.0), ("T.C".to_string(), 4.0)]);
}
