use openecraft_core::geom::p;
use openecraft_core::parts::{FunctionTemplate, Part, PartRef};

use openecraft_core::model::*;
use openecraft_core::parts::FnKind;

fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str, label: &str) -> u64 {
    let def = prj.symbol(key).unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst {
        id,
        sym: key.into(),
        pos: p(x, y),
        tag: tag.into(),
        label: label.into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(),
        ..Default::default()
    });
    id
}

fn wire(prj: &mut Project, x1: f32, y1: f32, x2: f32, y2: f32) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(x1, y1), b: p(x2, y2), ..Default::default() });
    id
}

/// +24V → pin pair -X10:1 → coil -K1 at x = 100.
fn pair_circuit(prj: &mut Project) -> (u64, u64) {
    sym(prj, "pot_24", 100.0, 76.0, "", "+24V");
    let w1 = wire(prj, 100.0, 80.0, 100.0, 96.0);
    sym(prj, "plug_pair", 100.0, 100.0, "-X10", "1");
    let w2 = wire(prj, 100.0, 104.0, 100.0, 116.0);
    sym(prj, "coil", 100.0, 120.0, "-K1", "");
    (w1, w2)
}

fn plug_part(number: &str, pins: usize) -> Part {
    Part { number: number.into(), functions: (1..=pins).map(|i| FunctionTemplate::new(FnKind::PlugPin, &i.to_string())).collect(), ..Default::default() }
}

fn assign(prj: &mut Project, tag: &str, part: Part) {
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: part.number.clone(), count: 1, total:false, ..Default::default() });
    prj.parts.push(part);
}

#[test]
fn more_pins_than_the_parts_have_are_reported() {
    let mut prj = Project::default();
    pair_circuit(&mut prj);
    sym(&mut prj, "plug_pair", 140.0, 100.0, "-X10", "2");
    assign(&mut prj, "-X10", plug_part("ACME.PLUG1", 1));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "-X10: 2 pins used, the plug parts have 1"));
    // The generic function template check leaves plug pins to this one.
    assert!(!an.issues.iter().any(|i| i.message().contains("Plug pin")));
}

#[test]
fn plug_diagram_report() {
    let mut prj = Project::default();
    pair_circuit(&mut prj);
    let an = openecraft_analysis::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::PlugDiagram).unwrap();
    assert_eq!(t.rows, vec![["-X10", "1", "=+24V", "-K1:A1", "+24V", "/1.3", ""].iter().map(|s| s.to_string()).collect::<Vec<_>>()]);
}
