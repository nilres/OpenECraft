//! What the connections of a net read of where things are drawn, page by page ([`super::queries`]).
//!
//! Most nets have no cable, no value set on a wire, no directed junction, no drawn target and no device a conductor runs through. Their connections read two
//! things of the drawing only: the order of the connection points on each page, and which definition points lie on their
//! wire. [`PageEnds`] has the first, [`undrawn`] keeps the second. Both stay equal when a symbol is moved with its wires,
//! so that a potential over every page is not collected again for it.

use super::*;
use crate::model::Wire;
use std::collections::btree_map::Entry;

/// The nets on one page as [`chain`] reads them, without their index, which shifts when an edit splits another net.
#[derive(Default, PartialEq)]
pub(super) struct PageEnds {
    parts: Vec<Part>,
    /// The part each wire belongs to, by its ID.
    of: HashMap<u64, usize>,
}

/// One net on the page.
#[derive(Default, PartialEq)]
struct Part {
    /// Its connection points on devices (symbol, pin), left to right, top to bottom, as [`chained_pins`] has them.
    pins: Vec<(usize, usize)>,
    /// The definition points placed by hand on its wires.
    points: usize,
    /// Its connections read more of the drawing.
    drawn: bool,
}

impl PageEnds {
    /// Those of `page`; `prj` has the symbols.
    pub fn new(prj: &Project, page: &Page, open: &Netlist) -> PageEnds {
        let symbols = prj.symbol_table();
        let ids: HashSet<u64> = page.symbols.iter().map(|s| s.id).collect();
        // An ID the page repeats names the connection points of two symbols.
        let drawn = ids.len() < page.symbols.len() || authored_targets(prj, page);
        let mut out = PageEnds::default();
        let mut at: HashMap<usize, usize> = HashMap::new();
        let mut part = |parts: &mut Vec<Part>, ni: usize| {
            *at.entry(ni).or_insert_with(|| {
                parts.push(Part { drawn, ..Part::default() });
                parts.len() - 1
            })
        };
        for w in &page.wires {
            let Some(&ni) = open.wire_net.get(&w.id) else { continue };
            let i = part(&mut out.parts, ni);
            out.of.insert(w.id, i);
            out.parts[i].drawn |= !w.cable.is_empty() || w.sets_values();
        }
        // More than those that fit their wires (`junctions::fits`): the others only cost the short way.
        for j in page.junctions.iter().filter(|j| !j.is_corner()) {
            for w in page.wires.iter().filter(|w| junctions::touches(w, j.pos)) {
                if let Some(&i) = out.of.get(&w.id) {
                    out.parts[i].drawn = true;
                }
            }
        }
        // The devices a conductor runs through are those that lie on its wires.
        for (_, a, b) in junctions::passed_devices(prj, page) {
            for w in page.wires.iter().filter(|w| junctions::touches(w, a) || junctions::touches(w, b)) {
                if let Some(&i) = out.of.get(&w.id) {
                    out.parts[i].drawn = true;
                }
            }
        }
        for (c, _) in page.conn_defs.iter().zip(on_line(page)).filter(|(c, on)| *on && !c.hidden) {
            if let Some(&i) = out.of.get(&c.line) {
                out.parts[i].points += 1;
            }
        }
        let mut pins: Vec<(P, (usize, usize), usize)> = Vec::new();
        for (si, s) in page.symbols.iter().enumerate() {
            let Some(def) = symbols.get(&s.sym).filter(|d| s.func(d).has_tag()) else { continue };
            for pin in 0..def.pins.len() {
                if let Some(&ni) = open.pin_net.get(&(s.id, pin)) {
                    pins.push((def.pin_world(pin, s.pos, s.rot, s.mirror), (si, pin), part(&mut out.parts, ni)));
                }
            }
        }
        // Stable: by symbol and pin at the same place.
        pins.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
        for (_, pin, i) in pins {
            out.parts[i].pins.push(pin);
        }
        out
    }

    /// The part a connection point on a device is on.
    fn with_pin(&self, pin: (usize, usize)) -> Option<&Part> {
        self.parts.iter().find(|p| p.pins.contains(&pin))
    }
}

/// [`chained_pins`] of `net` from what `ends` has of its pages (by their index); `None` where its connections read more of
/// the drawing than this order. `prj` has the symbols of these pages, drawn anywhere.
pub(super) fn chain(prj: &Project, net: &Net, ends: &BTreeMap<usize, Arc<PageEnds>>) -> Option<Vec<PinRef>> {
    let symbols = prj.symbol_table();
    let mut parts: BTreeMap<usize, &Part> = BTreeMap::new();
    for (pi, id) in &net.wires {
        if let Entry::Vacant(e) = parts.entry(*pi) {
            let on = ends.get(pi)?;
            e.insert(&on.parts[*on.of.get(id)?]);
        }
    }
    let mut tagged = 0;
    for p in &net.pins {
        let s = &prj.pages[p.page].symbols[p.sym];
        if symbols.get(&s.sym).is_none_or(|d| !s.func(&d).has_tag()) {
            continue;
        }
        tagged += 1;
        // Without a wire on the page: connection points that touch each other, or joined by a name.
        if let Entry::Vacant(e) = parts.entry(p.page) {
            e.insert(ends.get(&p.page)?.with_pin((p.sym, p.pin))?);
        }
    }
    // Which of several definition points placed by hand comes first is measured along the wires.
    if parts.values().any(|p| p.drawn) || parts.values().map(|p| p.points).sum::<usize>() > 1 {
        return None;
    }
    let out: Vec<PinRef> = parts.iter().flat_map(|(&page, part)| part.pins.iter().map(move |&(sym, pin)| PinRef { page, sym, pin })).collect();
    // Another number: an ID repeated on another page.
    (out.len() == tagged).then_some(out)
}

/// Whether each definition point of `page` lies on the wire it is bound to.
fn on_line(page: &Page) -> Vec<bool> {
    if page.conn_defs.is_empty() {
        return Vec::new();
    }
    let mut wires: HashMap<u64, Vec<&Wire>> = HashMap::new();
    for w in &page.wires {
        wires.entry(w.id).or_default().push(w);
    }
    page.conn_defs.iter().map(|c| c.line != 0 && wires.get(&c.line).is_some_and(|on| on.iter().any(|w| c.lies_on(w)))).collect()
}

/// `page` without where its symbols, wires and definition points are drawn, for a reader that asks only what they are:
/// every wire runs the same way, and a definition point lies on its wire or far from it, as drawn.
pub(super) fn undrawn(page: &Page) -> Page {
    let on = on_line(page);
    let mut out = page.clone();
    out.symbols.iter_mut().for_each(crate::panel::undraw);
    for w in &mut out.wires {
        (w.a, w.b, w.bend, w.core_offset, w.cable_offset) = (crate::geom::p(0.0, 0.0), crate::geom::p(1.0, 0.0), None, None, None);
        w.labels.clear();
    }
    for (c, on) in out.conn_defs.iter_mut().zip(on) {
        c.pos = if on { crate::geom::p(0.5, 0.0) } else { crate::geom::p(0.0, 100.0) };
        c.t = 0.0;
    }
    out.junctions.clear();
    out.cable_defs.clear();
    out.texts.clear();
    out.moved_lines.clear();
    out
}
