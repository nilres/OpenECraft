use openecraft_analysis::checks;
use openecraft_core::geom::{p, P};
use openecraft_core::model::*;
use openecraft_core::routing::*;
use openecraft_core::symlib::Symbols;
use std::collections::BTreeSet;

/// A three pole main contact with a wire up from each upper and down from each lower
/// connection point.
fn contact_with_wires() -> (Project, u64) {
    let mut prj = Project::default();
    let id = sym(&mut prj, "main3", p(100.0, 100.0));
    let symbols = prj.symbol_table();
    for q in symbol_pins(&prj, &symbols, id) {
        let wid = prj.new_id();
        let far = p(q.x, if q.y < 100.0 { q.y - 16.0 } else { q.y + 16.0 });
        prj.pages[0].wires.push(Wire { id: wid, a: far, b: q, ..Default::default() });
    }
    (prj, id)
}

fn symbol_pins(prj: &Project, symbols: &Symbols, id: u64) -> Vec<P> {
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    let def = symbols.get(&s.sym).unwrap();
    (0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect()
}

fn all_attached(prj: &Project, id: u64) -> bool {
    symbol_pins(prj, &prj.symbol_table(), id).iter().all(|q| prj.pages[0].wires.iter().any(|w| w.a.same(*q) || w.b.same(*q)))
}

fn sym(prj: &mut Project, key: &str, pos: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos, ..Default::default() });
    id
}

fn wire(prj: &mut Project, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    id
}

#[test]
fn a_move_reconnects_the_lines_or_lists_a_warning_per_line_by_the_setting() {
    let moved_open = |warn: bool| {
        let (mut prj, id) = contact_with_wires();
        openecraft_core::settings::set(&mut prj, openecraft_core::settings::WARN_MOVED, if warn { "true" } else { "false" }).unwrap();
        move_selection(&mut prj, 0, &BTreeSet::from([id]), p(40.0, 0.0));
        let found = checks::check_moved_lines(&prj);
        (prj, id, found)
    };
    let (prj, id, found) = moved_open(false);
    assert!(all_attached(&prj, id) && prj.pages[0].moved_lines.is_empty() && found.is_empty());

    let (prj, id, found) = moved_open(true);
    assert!(!all_attached(&prj, id), "the lines stay where they were");
    assert_eq!(prj.pages[0].wires.len(), 6);
    assert_eq!(prj.pages[0].moved_lines.len(), 6);
    assert_eq!(found.len(), 6, "a warning per line: {found:?}");
    assert!(found.iter().all(|i| i.severity == openecraft_core::issue::Severity::Warning));

    // A line drawn to the device again is no longer listed.
    let (mut prj, id, _) = moved_open(true);
    let symbols = prj.symbol_table();
    let q = symbol_pins(&prj, &symbols, id)[0];
    let line = prj.pages[0].moved_lines[0];
    let w = prj.pages[0].wires.iter_mut().find(|w| w.id == line.wire).unwrap();
    *(if w.a.same(line.at) { &mut w.a } else { &mut w.b }) = q;
    assert_eq!(checks::check_moved_lines(&prj).len(), 5);
}

#[test]
fn a_moved_wire_leaving_what_stays_is_listed_once() {
    let mut prj = Project::default();
    let a = sym(&mut prj, "main3", p(100.0, 100.0));
    let b = sym(&mut prj, "main3", p(300.0, 100.0));
    let symbols = prj.symbol_table();
    let (qa, qb) = (symbol_pins(&prj, &symbols, a)[0], symbol_pins(&prj, &symbols, b)[0]);
    let w = wire(&mut prj, qa, qb);
    prj.wire_settings.warn_moved = true; // the field of older files is still read
    move_selection(&mut prj, 0, &BTreeSet::from([a, w]), p(0.0, 40.0));
    let found = checks::check_moved_lines(&prj);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(prj.pages[0].moved_lines.len(), 1);
}

