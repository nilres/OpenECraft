use super::*;
use crate::geom::p;
use crate::model::{SymbolInst, Wire};

fn symbol(id: u64, sym: &str, pos: P, tag: &str, label: &str) -> SymbolInst {
    SymbolInst { id, sym: sym.into(), pos, tag: tag.into(), label: label.into(), ..Default::default() }
}

fn wire(id: u64, a: P, b: P) -> Wire {
    Wire { id, a, b, ..Default::default() }
}

/// An interruption point at (20, 100) and terminals whose upper connection point lies
/// on the conductor at x = 60 and x = 100.
fn page() -> Project {
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![
        symbol(1, "intr", p(20.0, 100.0), "", "L+"),
        symbol(2, "term", p(60.0, 104.0), "-XD1", "1"),
        symbol(3, "term", p(100.0, 104.0), "-XD2", "7"),
    ];
    prj
}

fn landed(prj: &Project) -> Option<(String, String)> {
    landings(prj, 0).get(&1).map(|pin| {
        let s = &prj.pages[0].symbols[pin.sym];
        (s.tag.clone(), s.label.clone())
    })
}

#[test]
fn the_conductor_lands_on_the_first_device_connection_point() {
    let mut prj = page();
    prj.pages[0].wires = vec![wire(10, p(20.0, 100.0), p(60.0, 100.0)), wire(11, p(60.0, 100.0), p(100.0, 100.0))];
    assert_eq!(landed(&prj), Some(("-XD1".into(), "1".into())));
    // A wire running across a terminal's connection point does not end there.
    prj.pages[0].wires = vec![wire(10, p(20.0, 100.0), p(100.0, 100.0))];
    assert_eq!(landed(&prj), Some(("-XD2".into(), "7".into())));
}

#[test]
fn of_two_branches_the_shorter_way_wins() {
    let mut prj = page();
    prj.pages[0].symbols[1].pos = p(70.0, 64.0);
    // A branch at (30, 100): up and over to -XD1 is 90 mm long, on to -XD2 80 mm.
    prj.pages[0].wires = vec![
        wire(10, p(20.0, 100.0), p(30.0, 100.0)),
        wire(11, p(30.0, 100.0), p(30.0, 60.0)),
        wire(12, p(30.0, 60.0), p(70.0, 60.0)),
        wire(13, p(30.0, 100.0), p(100.0, 100.0)),
    ];
    assert_eq!(landed(&prj), Some(("-XD2".into(), "7".into())));
    prj.pages[0].symbols[1].pos = p(40.0, 64.0);
    prj.pages[0].wires[2] = wire(12, p(30.0, 60.0), p(40.0, 60.0));
    assert_eq!(landed(&prj), Some(("-XD1".into(), "1".into())));
}

#[test]
fn a_point_on_a_connection_point_lands_there_and_a_loose_one_nowhere() {
    let mut prj = page();
    prj.pages[0].symbols[0].pos = p(100.0, 100.0);
    assert_eq!(landed(&prj), Some(("-XD2".into(), "7".into())));
    prj.pages[0].symbols[0].pos = p(20.0, 100.0);
    prj.pages[0].wires = vec![wire(10, p(20.0, 100.0), p(40.0, 100.0))];
    assert_eq!(landed(&prj), None);
}
