use super::*;
use crate::symlib::{UserPin, UserSymbol};

#[test]
fn the_wires_of_a_replaced_symbol_stay_square() {
    let mut start = Project::default();
    for (key, pins) in [("user:a", [(0.0, "1"), (8.0, "2")]), ("user:b", [(4.0, "1"), (16.0, "2")])] {
        let pins = pins.map(|(x, label)| UserPin { pos: p(x, -8.0), label: label.into(), ..Default::default() });
        start.symbols.push(UserSymbol { key: key.into(), pins: pins.into(), ..Default::default() });
    }
    for (id, x) in [(1, 100.0), (2, 160.0)] {
        start.pages[0].symbols.push(SymbolInst { id, sym: "user:a".into(), pos: p(x, 100.0), tag: format!("-A{id}"), pins: vec!["1".into(), "2".into()], ..Default::default() });
        for (k, x) in [(0, x), (1, x + 8.0)] {
            start.pages[0].wires.push(Wire { id: 10 * id + k, a: p(x, 64.0), b: p(x, 92.0), ..Default::default() });
        }
    }
    start.fix_next_id();
    let check = |prj: &Project, xs: &[f32]| {
        let wires = &prj.pages[0].wires;
        assert!(wires.iter().all(|w| upright(w) || level(w)), "{wires:?}");
        for q in xs.iter().map(|x| p(*x, 92.0)) {
            assert!(wires.iter().any(|w| w.a.same(q) || w.b.same(q)), "{q:?}: {wires:?}");
        }
    };
    let mut prj = start.clone();
    replace_symbol(&mut prj, 0, 1, "user:b").unwrap();
    check(&prj, &[104.0, 116.0, 160.0, 168.0]);

    let mut prj = start;
    assert_eq!(replace_symbol_for_all(&mut prj, "user:a", "user:b", &BTreeSet::new()).unwrap().replaced, 2);
    check(&prj, &[104.0, 116.0, 164.0, 176.0]);
}

/// The conductor through a current transformer: its connection points lie beside it, its graphics on it. The editor stops
/// there, a page of a program that connects through symbols does not; a connection point on the way ends it in both.
#[test]
fn connections_run_through_symbols_only_where_asked() {
    let user = |key: &str, pins: &[(f32, f32, u8)], half: f32| UserSymbol {
        key: key.into(),
        pins: pins.iter().map(|(x, y, _)| UserPin { pos: p(*x, *y), label: "1".into(), ..Default::default() }).collect(),
        pin_directions: pins.iter().enumerate().map(|(i, q)| (i, q.2)).collect(),
        prims: vec![crate::symbols::Prim::Line { a: p(-half, -half), b: p(half, half), dashed: Default::default(), color: None, width: 0.0 }],
        ..Default::default()
    };
    let mut start = Project::default();
    start.symbols.extend([user("user:up", &[(0.0, 0.0, 1)], 1.0), user("user:down", &[(0.0, 0.0, 4)], 1.0), user("user:beside", &[(8.0, 0.0, 2)], 4.0)]);
    for (id, sym, y) in [(1, "user:down", 40.0), (2, "user:beside", 80.0), (3, "user:up", 120.0)] {
        start.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(100.0, y), pins: vec!["1".into()], ..Default::default() });
    }
    start.fix_next_id();
    let ids: BTreeSet<u64> = [1, 2, 3].into();
    let mut prj = start.clone();
    assert!(apply_autoconnect_to(&mut prj, 0, &ids, Some(&ids)).is_empty());
    assert_eq!(connect_through_symbols(&mut prj, 0, &ids).len(), 1);
    assert_eq!((prj.pages[0].wires[0].a, prj.pages[0].wires[0].b), (p(100.0, 40.0), p(100.0, 120.0)));
    start.pages[0].symbols.push(SymbolInst { id: 4, sym: "user:beside".into(), pos: p(92.0, 60.0), pins: vec!["1".into()], ..Default::default() });
    assert!(connect_through_symbols(&mut start, 0, &[1, 2, 3, 4].into()).is_empty(), "the point of the fourth lies on the way");
}

/// [`merge_collinear_where`] as it was: every wire compared with every other one.
fn merge_by_pairs(symbols: &Symbols, page: &mut Page, pick: impl Fn(&Wire) -> bool) -> Vec<(u64, u64)> {
    let mut removed = Vec::new();
    loop {
        let all = pins(symbols, page);
        let mut merged = None;
        'outer: for i in 0..page.wires.len() {
            for j in i + 1..page.wires.len() {
                let (w, v) = (&page.wires[i], &page.wires[j]);
                let shared = [(w.a, w.b, v.a, v.b), (w.a, w.b, v.b, v.a), (w.b, w.a, v.a, v.b), (w.b, w.a, v.b, v.a)].into_iter().find(|(m, _, n, _)| m.same(*n));
                let Some((m, far_w, _, far_v)) = shared else { continue };
                let collinear = (far_w.x == m.x && far_v.x == m.x) || (far_w.y == m.y && far_v.y == m.y);
                let opposite = (far_w - m).x * (far_v - m).x + (far_w - m).y * (far_v - m).y < 0.0;
                let alone = page.wires.iter().filter(|x| x.a.same(m) || x.b.same(m) || on_segment_interior(m, x.a, x.b)).count() == 2 && !all.iter().any(|(_, q, _)| q.same(m));
                if collinear && opposite && alone && w.same_properties(v) && (pick(w) || pick(v)) {
                    merged = Some((i, j, far_w, far_v));
                    break 'outer;
                }
            }
        }
        let Some((i, j, a, b)) = merged else { break };
        (page.wires[i].a, page.wires[i].b) = (a, b);
        removed.push((page.wires[j].id, page.wires[i].id));
        page.wires.remove(j);
    }
    removed
}

#[test]
fn wires_join_as_when_every_pair_was_compared() {
    let mut seed = 7u32;
    let mut below = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    let mut joined = [0, 0];
    for _ in 0..400 {
        let mut prj = Project::default();
        for id in 1..=(4 + below(14) as u64) {
            let a = p(4.0 * below(6) as f32, 4.0 * below(3) as f32);
            let len = 4.0 * (1 + below(2)) as f32;
            let b = if below(4) == 0 { a + p(0.0, len) } else { a + p(len, 0.0) };
            let (a, b) = if below(2) == 0 { (a, b) } else { (b, a) };
            let color = if below(6) == 0 { "RD" } else { "" };
            prj.pages[0].wires.push(Wire { id, a, b, color: color.into(), ..Default::default() });
        }
        prj.fix_next_id();
        let symbols = prj.symbol_table();
        let mut before = shapes(&prj.pages[0]);
        before.retain(|_| below(3) != 0);
        let changed = |w: &Wire| !before.iter().any(|&(id, a, b)| id == w.id && a.same(w.a) && b.same(w.b));
        let (mut old, mut new) = (prj.pages[0].clone(), prj.pages[0].clone());
        assert_eq!(join_changed(&symbols, &mut new, &before), merge_by_pairs(&symbols, &mut old, changed));
        assert_eq!(shapes(&new), shapes(&old));
        joined[0] += prj.pages[0].wires.len() - new.wires.len();
        let (mut old, mut new) = (prj.pages[0].clone(), prj.pages[0].clone());
        assert_eq!(merge_collinear(&symbols, &mut new), merge_by_pairs(&symbols, &mut old, |_| true).len());
        assert_eq!(shapes(&new), shapes(&old));
        joined[1] += prj.pages[0].wires.len() - new.wires.len();
    }
    assert!(joined[0] > 100 && joined[1] > joined[0], "{joined:?}");
}
