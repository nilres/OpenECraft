use openecraft_analysis::checks;
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::parts::{Part, PartRef};
use openecraft_core::props::*;

fn project() -> Project {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "SIE.3RT2015".into(), type_number: "3RT2015-1BB41".into(), manufacturer: "Siemens".into(), ..Default::default() });
    prj.devices.insert(
        "-K1".into(),
        DeviceData { description: "Main contactor".into(), parts: vec![PartRef { number: "SIE.3RT2015".into(), count: 1, total:false, ..Default::default() }], ..Default::default() },
    );
    prj.pages[0].symbols.push(SymbolInst { id: 50, sym: "coil".into(), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj
}

fn arrangement(name: &str) -> Scheme {
    Scheme {
        name: name.into(),
        entries: vec![PlacedProp { key: "device.description".into(), offset: p(1.0, 2.0), ..Default::default() }],
        pin_labels: Some(ArrangedText { size: 3.0, ..Default::default() }),
        contact_image: Some(ArrangedText { offset: p(5.0, 0.0), text: PropText { bold: true, ..Default::default() }, ..Default::default() }),
        ..Default::default()
    }
}

#[test]
fn schemes_nothing_uses_are_reported_by_a_check() {
    let mut prj = project();
    for n in ["Used", "Variant", "Function", "Unused"] {
        define_scheme(&mut prj, arrangement(n)).unwrap();
    }
    apply_to(&mut prj, "Used", &[50]).unwrap();
    set_default(&mut prj, "no", "Variant").unwrap();
    prj.property_db.functions.push(openecraft_core::functions::FunctionDef { key: "mine".into(), scheme: "Function".into(), ..Default::default() });
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let check = checks::builtin().into_iter().find(|c| c.name == "property_arrangements").unwrap();
    let issues = (check.run)(&prj, &an).unwrap();
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message().contains("Unused"));
}
