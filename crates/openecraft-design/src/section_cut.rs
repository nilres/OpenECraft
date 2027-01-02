//! A section of a page taken out with its connections kept (roadmap F06.1): every wire that
//! leaves the section is interrupted at its border, with an interruption point of the same new
//! name on both sides, so that the section pasted on another page is still connected.

use crate::geom::{on_segment_interior, P};
use crate::model::{Page, Project, SymbolInst, Wire};
use crate::ops::{self, Clip};
use crate::symbols::Func;
use std::collections::{BTreeSet, HashSet};

/// How far the interruption point of the side a connection point stays on is from it, in millimetres: the first with
/// nothing else of that side on the way, which it would connect.
pub const DISTANCES: [f32; 5] = [12.0, 8.0, 4.0, 2.0, 1.0];

/// Where the section meets what stays: the place, the direction the wire leaves it in and whether
/// that wire stays on the page (else it belongs to the section).
struct Border {
    at: P,
    out: P,
    wire_stays: bool,
}

/// The unit vector from `a` to `b` along the axis the way between them follows most.
fn axis(a: P, b: P) -> P {
    let d = b - a;
    if d.x.abs() >= d.y.abs() { crate::geom::p(if d.x < 0.0 { -1.0 } else { 1.0 }, 0.0) } else { crate::geom::p(0.0, if d.y < 0.0 { -1.0 } else { 1.0 }) }
}

/// The places where the items `sel` of the page are connected with the others, one for each point.
fn borders(prj: &Project, page: &Page, sel: &BTreeSet<u64>) -> Vec<Border> {
    let symbols = prj.symbol_table();
    let mut out: Vec<Border> = Vec::new();
    let mut add = |b: Border| {
        if !out.iter().any(|o| o.at.same(b.at)) {
            out.push(b);
        }
    };
    let own = ops::selection_points(&symbols, page, sel);
    // A wire that stays ends at a connection point or a wire of the section.
    for w in page.wires.iter().filter(|w| !sel.contains(&w.id) && !w.a.same(w.b)) {
        for (end, far) in [(w.a, w.b), (w.b, w.a)] {
            let inside = page.wires.iter().any(|x| sel.contains(&x.id) && x.contact_inside(end));
            if inside || own.iter().any(|q| q.same(end)) {
                add(Border { at: end, out: axis(end, w.leaving_towards(end, far)), wire_stays: true });
            }
        }
    }
    // A wire of the section ends at a connection point or on a wire that stays.
    let others: BTreeSet<u64> = page.symbols.iter().map(|s| s.id).filter(|id| !sel.contains(id)).collect();
    let stay = ops::selection_points(&symbols, page, &others);
    for w in page.wires.iter().filter(|w| sel.contains(&w.id) && !w.a.same(w.b)) {
        for (end, far) in [(w.a, w.b), (w.b, w.a)] {
            let on_wire = page.wires.iter().any(|x| !sel.contains(&x.id) && on_segment_interior(end, x.a, x.b));
            if on_wire || stay.iter().any(|q| q.same(end)) {
                add(Border { at: end, out: axis(end, w.leaving_towards(end, far)), wire_stays: false });
            }
        }
    }
    out
}

/// An interruption point named `label` at `at` whose wire leaves in the direction `towards`.
fn point(prj: &mut Project, at: P, towards: P, label: &str) -> SymbolInst {
    // Its connection point faces up, turned clockwise by `rot`.
    let rot = if towards.y < 0.0 { 0 } else if towards.x > 0.0 { 1 } else if towards.y > 0.0 { 2 } else { 3 };
    SymbolInst { id: prj.new_id(), sym: "intr".into(), pos: at, rot, label: label.into(), pins: vec![String::new()], ..Default::default() }
}

/// Whether a wire from `at` to `far` connects `at` with nothing else of the items `side` of the page, whose connection
/// points and wire ends are `points`.
fn is_clear(page: &Page, side: &BTreeSet<u64>, points: &[P], at: P, far: P) -> bool {
    let meets = |q: &P| !q.same(at) && (q.same(far) || on_segment_interior(*q, at, far));
    !points.iter().any(meets) && !page.wires.iter().any(|w| side.contains(&w.id) && w.contact_inside(far))
}

/// Interrupts the connections between the items `sel` of page `page` and the others: the items that
/// belong to the section then, and the names given, counted on from the free numbers behind `prefix`.
/// Connection points of the section in one net that stays joined outside get one name each.
pub fn interrupt(prj: &mut Project, page: usize, sel: &BTreeSet<u64>, prefix: &str) -> (BTreeSet<u64>, Vec<String>) {
    let borders = borders(prj, &prj.pages[page], sel);
    let mut used: HashSet<String> = prj.pages.iter().flat_map(|p| &p.symbols)
        .filter(|s| prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Interruption | Func::Potential)))
        .map(|s| s.label.clone()).collect();
    let (mut section, mut names, mut n) = (sel.clone(), Vec::new(), 1u32);
    for b in borders {
        let name = loop {
            let name = format!("{prefix}{n}");
            n += 1;
            if used.insert(name.clone()) {
                break name;
            }
        };
        // The side whose wire ends at the border keeps its wire; the other one gets a short wire
        // from its connection point.
        let far = {
            let pg = &prj.pages[page];
            let side: BTreeSet<u64> = pg.symbols.iter().map(|s| s.id).chain(pg.wires.iter().map(|w| w.id)).filter(|id| section.contains(id) == b.wire_stays).collect();
            let points = ops::selection_points(&prj.symbol_table(), pg, &side);
            let ends = DISTANCES.map(|d| b.at + b.out * d);
            ends.into_iter().find(|&far| is_clear(pg, &side, &points, b.at, far)).unwrap_or(ends[ends.len() - 1])
        };
        let on_wire = point(prj, b.at, b.out, &name);
        let on_stub = point(prj, far, b.out * -1.0, &name);
        let stub = Wire { id: prj.new_id(), a: b.at, b: far, ..Default::default() };
        let mine = if b.wire_stays { vec![on_stub.id, stub.id] } else { vec![on_wire.id] };
        section.extend(mine);
        prj.pages[page].symbols.extend([on_wire, on_stub]);
        prj.pages[page].wires.push(stub);
        names.push(name);
    }
    (section, names)
}

/// Cuts the items `sel` out of page `page` with their connections interrupted ([`interrupt`]): the
/// clip to paste and the names of the interruption points.
pub fn cut(prj: &mut Project, page: usize, sel: &BTreeSet<u64>, prefix: &str) -> (Clip, Vec<String>) {
    let (section, names) = interrupt(prj, page, sel, prefix);
    let clip = ops::cut_with_data(prj, page, &section);
    ops::delete(&mut prj.pages[page], &section);
    (clip, names)
}

#[cfg(test)]
mod tests;
