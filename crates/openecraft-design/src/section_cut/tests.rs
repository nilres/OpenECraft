use super::*;
use crate::geom::p;
use crate::model::PageKind;
use crate::netlist::Netlist;
use std::collections::HashMap;

/// Which connection points are connected, over all pages: the groups of points by symbol and pin,
/// for the check that a cut and a paste keep them.
fn joined(prj: &Project) -> BTreeSet<BTreeSet<(String, usize)>> {
    let nl = Netlist::build(prj, false);
    let mut nets: HashMap<usize, BTreeSet<(String, usize)>> = HashMap::new();
    for (n, net) in nl.nets.iter().enumerate() {
        for q in &net.pins {
            let s = &prj.pages[q.page].symbols[q.sym];
            if !s.tag.is_empty() {
                nets.entry(n).or_default().insert((format!("{} {}", s.tag, s.sym), q.pin));
            }
        }
    }
    nets.into_values().filter(|n| n.len() > 1).collect()
}

fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str) -> u64 {
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), ..Default::default() });
    id
}

fn wire(prj: &mut Project, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    id
}

/// Three contacts in a row over a rail and under coils, and a second page.
fn circuit() -> (Project, BTreeSet<u64>) {
    let mut prj = Project::default();
    let mut section = BTreeSet::new();
    wire(&mut prj, p(40.0, 40.0), p(160.0, 40.0));
    for (i, x) in [60.0, 100.0, 140.0].into_iter().enumerate() {
        wire(&mut prj, p(x, 40.0), p(x, 76.0));
        sym(&mut prj, "no", x, 80.0, &format!("-S{}", i + 1));
        let between = wire(&mut prj, p(x, 84.0), p(x, 116.0));
        section.insert(sym(&mut prj, "coil", x, 120.0, &format!("-K{}", i + 1)));
        if i == 2 {
            // The wire goes with its coil here.
            section.insert(between);
        }
    }
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[0].name = "1".into();
    (prj, section)
}

/// F06.1: a section cut out and pasted on another page is still connected as before, over a pair
/// of numbered interruption points for each wire cut.
#[test]
fn a_section_keeps_its_connections_over_numbered_interruption_points() {
    let (mut prj, section) = circuit();
    let before = joined(&prj);
    assert_eq!(before.len(), 4, "the rail and three coils: {before:?}");
    let (clip, names) = cut(&mut prj, 0, &section, "");
    assert_eq!(names, ["1", "2", "3"]);
    let left = joined(&prj);
    assert!(left.iter().all(|n| n.iter().all(|(s, _)| !s.starts_with("-K"))), "{left:?}");
    ops::paste(&mut prj, 1, &clip, p(40.0, 40.0));
    assert_eq!(joined(&prj), before);
    let points = |prj: &Project, page: usize| {
        let mut v: Vec<String> = prj.pages[page].symbols.iter().filter(|s| s.sym == "intr").map(|s| s.label.clone()).collect();
        v.sort();
        v
    };
    assert_eq!((points(&prj, 0), points(&prj, 1)), (names.clone(), names), "a pair for each");
    // The next cut counts on.
    let coil = prj.pages[1].symbols.iter().find(|s| s.tag == "-K1").unwrap().id;
    let (_, more) = cut(&mut prj, 1, &BTreeSet::from([coil]), "");
    assert_eq!(more, ["4"]);
}

/// Nothing is interrupted where the whole circuit goes, and each point faces its wire.
#[test]
fn only_the_border_of_the_section_is_interrupted() {
    let (mut prj, section) = circuit();
    let all: BTreeSet<u64> = ops::all_ids(&prj.pages[0]).into_iter().collect();
    let mut whole = prj.clone();
    assert!(cut(&mut whole, 0, &all, "").1.is_empty());
    assert!(whole.pages[0].symbols.is_empty() && whole.pages[0].wires.is_empty());
    let (own, names) = interrupt(&mut prj, 0, &section, "X");
    assert_eq!(names, ["X1", "X2", "X3"]);
    let symbols = prj.symbol_table();
    let pg = &prj.pages[0];
    for s in pg.symbols.iter().filter(|s| s.sym == "intr") {
        let (pin, dir) = symbols.get("intr").unwrap().arrow(s.pos, s.rot, s.mirror);
        let w = pg.wires.iter().filter(|w| own.contains(&w.id) == own.contains(&s.id)).find(|w| w.a.same(pin) || w.b.same(pin)).expect("a wire of its side ends at it");
        let far = if w.a.same(pin) { w.b } else { w.a };
        let along = (far - pin).x * dir.x + (far - pin).y * dir.y;
        assert!(along < 0.0, "the arrow of {} points away from its wire", s.label);
    }
}

/// The short wire of an interruption point reached the far connection point of the contact beside it and bridged the contact.
#[test]
fn contacts_close_together_are_not_bridged() {
    let mut prj = Project::default();
    wire(&mut prj, p(60.0, 40.0), p(60.0, 76.0));
    sym(&mut prj, "coil", 60.0, 36.0, "-K1");
    let section = BTreeSet::from([sym(&mut prj, "no", 60.0, 80.0, "-S1"), sym(&mut prj, "no", 60.0, 92.0, "-S2")]);
    wire(&mut prj, p(60.0, 84.0), p(60.0, 88.0));
    wire(&mut prj, p(60.0, 96.0), p(60.0, 116.0));
    sym(&mut prj, "coil", 60.0, 120.0, "-K2");
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    let before = joined(&prj);
    assert_eq!(before.len(), 3, "{before:?}");
    let (clip, _) = cut(&mut prj, 0, &section, "");
    ops::paste(&mut prj, 1, &clip, p(40.0, 40.0));
    assert_eq!(joined(&prj), before);
}
