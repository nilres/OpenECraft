//! Connection definition points: placed on a wire, they define the number, colour,
//! cross-section and connection class of the whole connection (the number of the wire
//! alone when the project numbers every wire) and the cable core of that wire. The wires
//! take the values when a point is placed, changed or applied again.

use crate::geom::P;
use crate::model::*;
use crate::netlist::{Net, Netlist};
use crate::issue::{Issue, Severity};

/// Wire of the page the point `q` lies on.
pub fn wire_at(page: &Page, q: P) -> Option<&Wire> {
    page.wires.iter().find(|w| w.distance_to(q) < ON_WIRE)
}

/// The wire of a point: its line while it lies on it, else the wire at its place.
pub fn wire_of<'a>(page: &'a Page, cd: &ConnDef) -> Option<&'a Wire> {
    page.wires.iter().find(|w| w.id == cd.line && cd.lies_on(w)).or_else(|| wire_at(page, cd.pos))
}

fn net_of<'a>(page: &Page, open: &'a Netlist, cd: &ConnDef) -> Option<&'a Net> {
    wire_of(page, cd).and_then(|w| open.net_of_wire(w.id))
}

/// A new point at `pos` that shows the current values of the connection there.
pub fn adopt(prj: &Project, open: &Netlist, page: usize, pos: P) -> ConnDef {
    adopt_on(prj, open, page, 0, pos)
}

/// [`adopt`] on the wire `line` where several run through `pos` (0: the first one there).
pub fn adopt_on(prj: &Project, open: &Netlist, page: usize, line: u64, pos: P) -> ConnDef {
    let pg = &prj.pages[page];
    let mut cd = ConnDef { pos, line, ..Default::default() };
    cd.bind(&pg.wires);
    if let Some(w) = wire_of(pg, &cd) {
        cd.color = w.color.clone();
        cd.cross_section = w.cross_section.clone();
        cd.class = w.class.clone();
        cd.set_cable(w.cable.clone());
        cd.core = w.core.clone();
        cd.number = w.number.clone();
        if let Some(unit) = crate::wirenum::unit_of_wire(prj, open, w.id) {
            cd.number = crate::wirenum::number_of(prj, &unit);
        }
    }
    cd
}

/// Values of the point that differ from its connection (empty values define nothing).
fn differs(prj: &Project, open: &Netlist, page: usize, cd: &ConnDef, net: &Net) -> bool {
    let pg = &prj.pages[page];
    let numbered = wire_of(pg, cd).and_then(|w| crate::wirenum::unit_of_wire(prj, open, w.id)).map(|u| u.wires).unwrap_or_default();
    let wires = net.wires.iter().filter_map(|(pi, id)| prj.pages[*pi].wires.iter().find(|w| w.id == *id).map(|w| (numbered.contains(&(*pi, *id)), w)));
    let mut differs = false;
    for (numbered, w) in wires {
        differs |= numbered && !cd.number.is_empty() && (w.number != cd.number || !w.number_fixed);
        differs |= !cd.color.is_empty() && w.color != cd.color;
        differs |= !cd.cross_section.is_empty() && w.cross_section != cd.cross_section;
        differs |= !cd.class.is_empty() && w.class != cd.class;
    }
    if let Some(w) = wire_of(pg, cd) {
        differs |= w.cable != cd.cable || (!cd.cable.is_empty() && w.core != cd.core);
    }
    differs
}

/// Gives the connection under point `id` its values. Returns the number of wires changed.
pub fn apply(prj: &mut Project, open: &Netlist, page: usize, id: u64) -> usize {
    let Some(cd) = prj.pages[page].conn_defs.iter().find(|c| c.id == id).cloned() else { return 0 };
    let Some(net) = net_of(&prj.pages[page], open, &cd).cloned() else { return 0 };
    let before = prj.clone();
    let numbered = wire_of(&prj.pages[page], &cd).and_then(|w| crate::wirenum::unit_of_wire(prj, open, w.id));
    if let Some(unit) = numbered.filter(|_| !cd.number.is_empty()) {
        crate::wirenum::set(prj, &unit, &cd.number, true);
    }
    for (pi, wid) in &net.wires {
        if let Some(w) = prj.pages[*pi].wires.iter_mut().find(|w| w.id == *wid) {
            if !cd.color.is_empty() {
                w.color = cd.color.clone();
            }
            if !cd.cross_section.is_empty() {
                w.cross_section = cd.cross_section.clone();
            }
            if !cd.class.is_empty() {
                w.class = cd.class.clone();
            }
        }
    }
    let at = wire_of(&prj.pages[page], &cd).map(|w| w.id);
    if let Some(w) = prj.pages[page].wires.iter_mut().find(|w| Some(w.id) == at) {
        w.set_cable(cd.cable.clone());
        w.core = if cd.cable.is_empty() { String::new() } else { cd.core.clone() };
    }
    count_changed(&before, prj)
}

fn count_changed(before: &Project, after: &Project) -> usize {
    before
        .pages
        .iter()
        .zip(&after.pages)
        .map(|(a, b)| a.wires.iter().zip(&b.wires).filter(|(x, y)| x != y).count())
        .sum()
}

/// Applies all connection definition points of the project. Returns the number of
/// wires changed.
pub fn apply_all(prj: &mut Project) -> usize {
    let open = Netlist::build(prj, false);
    let ids: Vec<(usize, u64)> = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.conn_defs.iter().map(move |c| (pi, c.id))).collect();
    let before = prj.clone();
    for (pi, id) in ids {
        apply(prj, &open, pi, id);
    }
    count_changed(&before, prj)
}

/// Text shown beside the point.
pub fn label(cd: &ConnDef) -> String {
    let mut parts: Vec<&str> = [&cd.number, &cd.class, &cd.color, &cd.cross_section].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    let core = if cd.cable.is_empty() { String::new() } else { format!("{}:{}", cd.cable, cd.core) };
    if !core.is_empty() {
        parts.push(&core);
    }
    parts.join("  ")
}

/// Several points on one connection that contradict each other, and points whose
/// values the wires do not have.
pub fn problems(prj: &Project, open: &Netlist) -> Vec<Issue> {
    let mut v = Vec::new();
    // (connection, page, point, wires with its number)
    type Seen = (usize, usize, u64, Vec<(usize, u64)>);
    let mut seen: Vec<Seen> = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for cd in &pg.conn_defs {
            let target = Some((pi, cd.id));
            // A point on no wire is an orphan ([`orphans`]).
            let Some(w) = wire_of(pg, cd) else { continue };
            let Some(&n) = open.wire_net.get(&w.id) else { continue };
            let numbered = crate::wirenum::unit_of_wire(prj, open, w.id).map(|u| u.wires).unwrap_or_default();
            if let Some((_, opi, oid, other_wires)) = seen.iter().find(|s| s.0 == n) {
                // Numbered per wire, points on different wires may give different numbers.
                let one_number = other_wires == &numbered;
                let other = prj.pages[*opi].conn_defs.iter().find(|c| c.id == *oid);
                let same = other.is_some_and(|o| (o.number == cd.number || !one_number) && o.color == cd.color && o.cross_section == cd.cross_section && o.class == cd.class);
                if !same {
                    v.push(crate::issue!(Severity::Warning, target, "Connection {} has contradicting connection definition points", crate::wirenum::number_of(prj, &open.nets[n])));
                }
            } else {
                seen.push((n, pi, cd.id, numbered));
            }
            if differs(prj, open, pi, cd, &open.nets[n]) {
                v.push(crate::issue!(Severity::Info, target, "Connection definition point on page {} is not applied to its connection", pg.name));
            }
        }
    }
    v
}

/// Points on no line: off their line with no wire under them to bind to, as when their
/// wire was deleted (check `orphan_definition_point`). A pre-planned point (on no line,
/// `from` / `to`) is none.
pub fn orphans(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for cd in pg.conn_defs.iter().filter(|c| c.from.is_none() && wire_of(pg, c).is_none()) {
            v.push(crate::issue!(Severity::Warning, Some((pi, cd.id)), "Connection definition point on page {} is not on a wire", pg.name));
        }
    }
    v
}

/// The pages of `prj` whose points are not bound as their wires are now, with the points as
/// they have to be ([`follow`]).
fn loose(prj: &Project, before: &Project, pages: Option<&[u64]>) -> Vec<(usize, Vec<ConnDef>)> {
    let mut out = Vec::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        if pg.conn_defs.is_empty() || pages.is_some_and(|ids| !ids.contains(&pg.id)) {
            continue;
        }
        let old = before.pages.get(i).filter(|o| o.id == pg.id).or_else(|| before.pages.iter().find(|o| o.id == pg.id));
        if old.is_some_and(|o| o.wires == pg.wires && o.conn_defs == pg.conn_defs) {
            continue;
        }
        let mut points = pg.conn_defs.clone();
        for c in points.iter_mut().filter(|c| c.from.is_none()) {
            let Some(old) = old.filter(|o| o.conn_defs.iter().any(|x| x.id == c.id && x.pos == c.pos && x.line == c.line)) else { continue };
            let line = |wires: &[Wire]| wires.iter().position(|w| w.id == c.line);
            let (Some(was), Some(now)) = (line(&old.wires), line(&pg.wires)) else { continue };
            let (was, now) = (&old.wires[was], &pg.wires[now]);
            // Its wire runs elsewhere now, not only shorter (cut, or with an end moved along it).
            let left = now.bend != was.bend || was.distance_to(now.a) >= ON_WIRE || was.distance_to(now.b) >= ON_WIRE;
            if left && c.lies_on(was) && !c.lies_on(now) {
                c.pos = now.at_share(was.share_at(c.pos));
            }
        }
        bind_points(&mut points, &pg.wires);
        if points != pg.conn_defs {
            out.push((i, points));
        }
    }
    out
}

/// The ids of the pages [`follow`] would change.
pub fn loose_pages(prj: &Project, before: &Project, pages: Option<&[u64]>) -> Vec<u64> {
    loose(prj, before, pages).into_iter().map(|(i, _)| prj.pages[i].id).collect()
}

/// After a change since `before` (one undo step): the points of the changed pages are bound to
/// the wires as they are now ([`bind_points`]), and a point beside its wire because that was
/// bent or stretched by an edit that places no points goes to the same share of its length.
/// `pages`: the change touched these pages only.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) {
    for (i, points) in loose(prj, before, pages) {
        prj.pages[i].conn_defs = points;
    }
}

#[cfg(test)]
mod tests;
