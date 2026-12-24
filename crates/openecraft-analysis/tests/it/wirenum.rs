use openecraft_analysis::checks;
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::wirenum::*;

/// -K1:A1 looped over -K2:A1 to -K3:A1, with -K4:A1 on a T-junction of the first
/// wire.
fn looped() -> Project {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    for (id, x, tag) in [(1, 100.0, "-K1"), (2, 200.0, "-K2"), (3, 300.0, "-K3"), (4, 150.0, "-K4")] {
        let def = openecraft_core::symbols::builtin("coil").unwrap();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        page.symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 100.0), tag: tag.into(), pins, ..Default::default() });
    }
    for (id, a, b) in [(20, (100.0, 96.0), (100.0, 80.0)), (21, (100.0, 80.0), (200.0, 80.0)), (22, (200.0, 80.0), (200.0, 96.0)), (23, (200.0, 96.0), (300.0, 96.0)), (24, (150.0, 80.0), (150.0, 96.0))] {
        page.wires.push(Wire { id, a: p(a.0, a.1), b: p(b.0, b.1), ..Default::default() });
    }
    prj
}

#[test]
fn the_check_accepts_different_numbers_on_the_wires_of_a_connection_only_when_numbered_per_wire() {
    let mut prj = looped();
    let (open, bridged) = (Netlist::build(&prj, false), Netlist::build(&prj, true));
    renumber(&mut prj, &open, &bridged, false);
    prj.wire_numbering.per = NumberPer::Wire;
    renumber(&mut prj, &open, &bridged, false);
    // Different numbers on the wires of one connection are what was asked for.
    let issues = checks::check_wires(&prj, &bridged, &open, &[]);
    assert!(!issues.iter().any(|i| i.message().contains("Different wire numbers")), "{:?}", issues.iter().map(|i| i.message()).collect::<Vec<_>>());
    prj.wire_numbering.per = NumberPer::Connection;
    let issues = checks::check_wires(&prj, &bridged, &open, &[]);
    assert!(issues.iter().any(|i| i.message().contains("Different wire numbers")));
}
