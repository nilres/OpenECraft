//! Wire numbers. A number belongs to a connection: a net with the terminal sides
//! kept apart (`Netlist::build(prj, false)`), so the wires on both sides of a
//! terminal get their own numbers, except at the terminals of a strip with
//! `StripData::same_number`, which pass the number on ([`through`]). All wire segments of
//! a connection carry it.
//! With `NumberPer::Wire` (project setting) every wire of a connection between two
//! device connection points ([`split`]) gets its own number instead.

use crate::model::*;
use crate::netlist::{Net, Netlist, PinRef};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

/// What carries one number: the connections of `open`, or with `NumberPer::Wire`
/// their wires ([`split`]).
pub fn units<'a>(prj: &Project, open: &'a Netlist) -> Vec<Cow<'a, Net>> {
    open.nets.iter().flat_map(|n| units_of(prj, n)).collect()
}

/// The parts of a connection that carry one number each (see [`units`]); hoses and
/// pipes stay whole.
pub fn units_of<'a>(prj: &Project, net: &'a Net) -> Vec<Cow<'a, Net>> {
    if prj.wire_numbering.per == NumberPer::Wire && !net.fluid {
        split(prj, net).into_iter().map(Cow::Owned).collect()
    } else {
        vec![Cow::Borrowed(net)]
    }
}

/// The part of its connection that carries the number of wire `id` (see [`units`]).
pub fn unit_of_wire(prj: &Project, open: &Netlist, id: u64) -> Option<Net> {
    let net = open.net_of_wire(id)?;
    units_of(prj, net).into_iter().find(|u| u.wires.iter().any(|w| w.1 == id)).map(Cow::into_owned)
}

/// Units of [`units`] that carry one number together: those on the sides of a terminal of a strip
/// with [`StripData::same_number`] (feed-through terminals), each still a connection of its own.
pub struct Through {
    /// The strip of the first such terminal.
    pub strip: String,
    /// Indices into the units, in their order.
    pub units: Vec<usize>,
}

/// The groups of `units` ([`units`]) joined by feed-through terminals ([`Through`]). A terminal
/// joins its sides when every connection point of it touches one unit; with `NumberPer::Wire` a
/// side looped on to another wire keeps its own numbers.
pub fn through(prj: &Project, units: &[Cow<Net>]) -> Vec<Through> {
    if !prj.strips.values().any(|d| d.same_number) {
        return Vec::new();
    }
    let pieces = prj.pieces();
    let all = prj.pages.iter().enumerate().filter(|_| !pieces.is_empty()).flat_map(|(pi, pg)| pg.symbols.iter().enumerate().map(move |(si, s)| (s.id, (pi, si))));
    let distributed: HashMap<u64, (usize, usize)> = all.filter(|(id, _)| pieces.contains_key(id)).collect();
    // (page, symbol) of a feed-through terminal -> the units at each of its connection points, those of its pieces too.
    let mut at: HashMap<(usize, usize), HashMap<PinRef, Vec<usize>>> = HashMap::new();
    for (u, unit) in units.iter().enumerate() {
        for p in &unit.pins {
            let Some(s) = prj.pages.get(p.page).and_then(|pg| pg.symbols.get(p.sym)) else { continue };
            if !prj.strips.get(&s.tag).is_some_and(|d| d.same_number) || !prj.symbol(&s.sym).is_some_and(|d| s.passes_on(&d)) {
                continue;
            }
            let terminal = distributed.get(&s.function).copied().filter(|_| s.is_piece()).unwrap_or((p.page, p.sym));
            let pin = at.entry(terminal).or_default().entry(*p).or_default();
            if !pin.contains(&u) {
                pin.push(u);
            }
        }
    }
    let mut parent: Vec<usize> = (0..units.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut strip_of: HashMap<usize, String> = HashMap::new();
    let mut terminals: Vec<_> = at.into_iter().collect();
    terminals.sort_by_key(|(k, _)| *k);
    for ((page, sym), pins) in terminals {
        if pins.len() < 2 || pins.values().any(|u| u.len() != 1) {
            continue;
        }
        let mut joined: Vec<usize> = pins.values().map(|u| u[0]).collect();
        joined.sort_unstable();
        for &u in &joined {
            strip_of.entry(u).or_insert_with(|| prj.pages[page].symbols[sym].tag.clone());
        }
        for w in joined.windows(2) {
            let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut groups: Vec<Through> = Vec::new();
    let mut of_root: HashMap<usize, usize> = HashMap::new();
    for u in 0..units.len() {
        let r = root(&mut parent, u);
        if r == u && !strip_of.contains_key(&u) {
            continue;
        }
        let g = *of_root.entry(r).or_insert_with(|| {
            groups.push(Through { strip: strip_of.get(&r).cloned().unwrap_or_default(), units: Vec::new() });
            groups.len() - 1
        });
        groups[g].units.push(u);
    }
    groups.retain(|g| g.units.len() > 1);
    groups
}

/// The wires of a connection as drawn: its wire segments split at the connection
/// points of devices, so a connection looped from A over B to C gives the wires A–B
/// and B–C. Segments meeting at a corner or a junction stay one wire, and so do those
/// at potentials and interruption points (the wire goes on on another page). Each
/// part keeps the connection points it touches, a looped device is in both.
pub fn split(prj: &Project, net: &Net) -> Vec<Net> {
    let wires: Vec<(usize, u64, &Wire)> =
        net.wires.iter().filter_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| (pi, id, w))).collect();
    // (pin, of a device, position)
    let pins: Vec<(PinRef, bool, _)> = net
        .pins
        .iter()
        .filter_map(|p| {
            let s = prj.pages.get(p.page)?.symbols.get(p.sym)?;
            let d = prj.symbol(&s.sym)?;
            Some((*p, s.func(&d).has_tag(), p.world(prj)?))
        })
        .collect();
    let touches = |w: &Wire, q| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
    let mut parent: Vec<usize> = (0..wires.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let join = |parent: &mut Vec<usize>, of: &[usize]| {
        for w in of.windows(2) {
            let (a, b) = (root(parent, w[0]), root(parent, w[1]));
            parent[a] = b;
        }
    };
    let device = |page: usize, q| pins.iter().any(|(p, dev, at)| *dev && p.page == page && at.same(q));
    // Wire ends and connecting junctions join the wires there, except at a device.
    let mut points: Vec<(usize, _)> = wires.iter().flat_map(|(pi, _, w)| [(*pi, w.a), (*pi, w.b)]).collect();
    for pi in wires.iter().map(|w| w.0).collect::<HashSet<_>>() {
        points.extend(prj.pages[pi].junctions.iter().filter(|j| j.connects()).map(|j| (pi, j.pos)));
    }
    let mut seen = HashSet::new();
    for (pi, q) in points {
        if !seen.insert((pi, q.key())) || device(pi, q) {
            continue;
        }
        let at: Vec<usize> = (0..wires.len()).filter(|&i| wires[i].0 == pi && touches(wires[i].2, q)).collect();
        join(&mut parent, &at);
    }
    let elsewhere: Vec<usize> = (0..wires.len()).filter(|&i| pins.iter().any(|(p, dev, q)| !dev && p.page == wires[i].0 && touches(wires[i].2, *q))).collect();
    join(&mut parent, &elsewhere);
    // A conductor that runs through a device is one wire on both sides of it.
    for pi in wires.iter().map(|w| w.0).collect::<HashSet<_>>() {
        for (a, b) in crate::netlist::junctions::passages(prj, &prj.pages[pi]) {
            let at: Vec<usize> = (0..wires.len()).filter(|&i| wires[i].0 == pi && (touches(wires[i].2, a) || touches(wires[i].2, b))).collect();
            join(&mut parent, &at);
        }
    }
    let mut groups: Vec<(usize, Net)> = Vec::new();
    for (i, &(pi, id, _)) in wires.iter().enumerate() {
        let r = root(&mut parent, i);
        let g = match groups.iter().position(|g| g.0 == r) {
            Some(g) => g,
            None => {
                groups.push((r, Net { name: net.name.clone(), named: net.named, fluid: net.fluid, mixed: net.mixed, ..Default::default() }));
                groups.len() - 1
            }
        };
        groups[g].1.wires.push((pi, id));
    }
    for (_, g) in &mut groups {
        g.pins = pins
            .iter()
            .filter(|(p, _, q)| wires.iter().any(|(pi, id, w)| *pi == p.page && g.wires.contains(&(*pi, *id)) && touches(w, *q)))
            .map(|x| x.0)
            .collect();
    }
    if groups.is_empty() {
        return vec![net.clone()];
    }
    groups.into_iter().map(|g| g.1).collect()
}

/// The connection points on the two sides of each stretch of wire `wire` of `net` between the
/// points where something meets it; `None` when some point of the connection is on neither side
/// (joined by its name only) or nothing meets the wire at two points.
pub fn cut(prj: &Project, net: &Net, wire: (usize, u64)) -> Option<Vec<(Vec<PinRef>, Vec<PinRef>)>> {
    let find = |&(pi, id): &(usize, u64)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| (pi, w));
    let (page, cut) = find(&wire)?;
    let wires: Vec<(usize, &Wire)> = net.wires.iter().filter(|w| **w != wire).filter_map(find).collect();
    let pins: Vec<(PinRef, _)> = net.pins.iter().filter_map(|p| Some((*p, p.world(prj)?))).collect();
    let touches = |w: &Wire, q| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
    // Groups of the other wires that meet; the last one is that of the potentials and interruption points, which join by name.
    let mut group: Vec<usize> = (0..=wires.len()).collect();
    let join = |group: &mut Vec<usize>, a: usize, b: usize| {
        let (a, b) = (group[a], group[b]);
        group.iter_mut().filter(|g| **g == a).for_each(|g| *g = b);
    };
    let mut points: Vec<(usize, _)> = pins.iter().map(|(p, q)| (p.page, *q)).collect();
    points.extend(wires.iter().copied().chain([(page, cut)]).flat_map(|(pi, w)| [(pi, w.a), (pi, w.b)]));
    for pi in wires.iter().map(|w| w.0).chain([page]).collect::<BTreeSet<_>>() {
        points.extend(prj.pages[pi].junctions.iter().filter(|j| j.connects()).map(|j| (pi, j.pos)));
    }
    let mut seen = HashSet::new();
    points.retain(|(pi, q)| seen.insert((*pi, q.key())));
    let at = |(pi, q): (usize, _)| -> Vec<usize> { (0..wires.len()).filter(|&i| wires[i].0 == pi && touches(wires[i].1, q)).collect() };
    for &point in &points {
        for two in at(point).windows(2) {
            join(&mut group, two[0], two[1]);
        }
    }
    let by_name = |p: &PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        prj.symbol(&s.sym).is_some_and(|d| s.func(&d).is_interruption() || !s.func(&d).has_tag())
    };
    for (p, q) in pins.iter().filter(|(p, _)| by_name(p)) {
        for i in at((p.page, *q)) {
            join(&mut group, i, wires.len());
        }
    }
    // What meets the wire, in its order: the groups and the connection points on it.
    let mut met: Vec<(f32, Vec<usize>, Vec<PinRef>)> = Vec::new();
    for &(pi, q) in points.iter().filter(|(pi, q)| *pi == page && touches(cut, *q)) {
        let groups: Vec<usize> = at((pi, q)).into_iter().map(|i| group[i]).chain(pins.iter().filter(|(p, x)| p.page == pi && x.same(q) && by_name(p)).map(|_| group[wires.len()])).collect();
        met.push((cut.a.dist(q), groups, pins.iter().filter(|(p, x)| p.page == pi && x.same(q)).map(|(p, _)| *p).collect()));
    }
    met.sort_by(|a, b| a.0.total_cmp(&b.0));
    let of = |met: &[(f32, Vec<usize>, Vec<PinRef>)]| -> Vec<PinRef> {
        let groups: BTreeSet<usize> = met.iter().flat_map(|m| m.1.iter().copied()).collect();
        let mut side: Vec<PinRef> = met.iter().flat_map(|m| m.2.iter().copied()).collect();
        for (p, q) in &pins {
            let named = by_name(p) && groups.contains(&group[wires.len()]);
            if (named || at((p.page, *q)).iter().any(|&i| groups.contains(&group[i]))) && !side.contains(p) {
                side.push(*p);
            }
        }
        side
    };
    let whole = of(&met);
    if met.len() < 2 || net.pins.iter().any(|p| !whole.contains(p)) {
        return None;
    }
    Some((1..met.len()).map(|i| (of(&met[..i]), of(&met[i..]))).collect())
}

/// The wire segments of a net, by ID.
pub fn wires_of<'a>(prj: &'a Project, net: &Net) -> Vec<&'a Wire> {
    let mut v: Vec<&Wire> = found(prj, &net.wires).collect();
    v.sort_by_key(|w| w.id);
    v
}

/// The wire segments `wires` of a net in its order. That is mostly the order on the pages, so that each is
/// looked for after the one before: a potential has wires on every page and is read in every frame.
pub(crate) fn found<'a, 'n>(prj: &'a Project, wires: &'n [(usize, u64)]) -> impl Iterator<Item = &'a Wire> + use<'a, 'n> {
    found_on(move |pi| &prj.pages[pi], wires)
}

/// [`found`] on the pages `page` gives by their index.
pub(crate) fn found_on<'a, 'n, F: Fn(usize) -> &'a Page>(page: F, wires: &'n [(usize, u64)]) -> impl Iterator<Item = &'a Wire> + use<'a, 'n, F> {
    let (mut on, mut next) = (usize::MAX, 0);
    wires.iter().filter_map(move |&(pi, id): &(usize, u64)| {
        if pi != on {
            (on, next) = (pi, 0);
        }
        let wires = &page(pi).wires;
        let at = (next.min(wires.len())..wires.len()).chain(0..next.min(wires.len())).find(|&i| wires[i].id == id)?;
        next = at + 1;
        Some(&wires[at])
    })
}

/// Number of a connection ([`crate::model::connection::effective`]).
pub fn number_of(prj: &Project, net: &Net) -> String {
    number_in(prj, &crate::model::connection::Index::new(prj, net.wires.iter().map(|w| w.0)), net)
}

/// Number of a connection with the definition points of `index` (built once for many).
pub fn number_in(prj: &Project, index: &crate::model::connection::Index, net: &Net) -> String {
    number_value_in(prj, index, net).text
}

/// The number the definition points of a connection give, with where it comes from.
pub fn number_value_in(prj: &Project, index: &crate::model::connection::Index, net: &Net) -> crate::model::connection::Value {
    let point = point_number(prj, index, net);
    // The wires of a potential are on every page: read only when no point gives the number.
    let wire = if point.text.is_empty() && !index.unnumbered { wire_number(prj, net) } else { String::new() };
    crate::model::connection::effective(&point, wire)
}

/// The number the definition points of a connection give.
fn point_number(prj: &Project, index: &crate::model::connection::Index, net: &Net) -> crate::model::connection::Value {
    crate::model::connection::values_of(&points_in(prj, index, net)).number
}

/// The definition points of a connection ([`crate::model::connection::definition_points_of`]):
/// of those placed by hand, on a connection between two connection points the one nearer
/// its source along the wires comes first, else the lowest ID (decision 7 of plan 2.20).
/// Only the wires on the page of the source count: a point on another page comes after
/// those on it, by ID.
pub fn points_in<'a>(prj: &Project, index: &crate::model::connection::Index<'a>, net: &Net) -> Vec<&'a ConnDef> {
    let mut v = crate::model::connection::definition_points_of(index, &net.wires);
    if v.iter().filter(|c| !c.hidden).count() > 1 {
        if let Some(far) = source_distances(prj, net) {
            let d = |c: &ConnDef| far.get(&c.line).map_or(f32::INFINITY, |&(da, db, len)| (da + c.t * len).min(db + (1.0 - c.t) * len));
            v.sort_by(|x, y| x.hidden.cmp(&y.hidden).then(d(x).total_cmp(&d(y))).then(x.id.cmp(&y.id)));
        }
    }
    v
}

/// For a connection between two connection points: each wire of the page of its source
/// ([`crate::netlist::source_of`]) by ID, with the length along the wires from the source
/// to its ends `a` and `b` (infinite where not reached) and its own drawn length.
fn source_distances(prj: &Project, net: &Net) -> Option<HashMap<u64, (f32, f32, f32)>> {
    let mut pins = net.pins.clone();
    // A potential definition point on the wire is no end of it.
    pins.retain(|p| !crate::netlist::on_definition_point(prj, *p));
    pins.sort_by_key(|p| (p.page, p.sym, p.pin));
    pins.dedup();
    let [a, b] = pins[..] else { return None };
    let src = crate::netlist::source_of(prj, net, [a, b]);
    let s = &prj.pages[src.page].symbols[src.sym];
    let q = prj.symbol(&s.sym).filter(|d| src.pin < d.pins.len())?.pin_world(src.pin, s.pos, s.rot, s.mirror);
    let wires: Vec<&Wire> = net.wires.iter().filter(|w| w.0 == src.page).filter_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| w.id == id)).collect();
    let length = |w: &Wire| w.drawn_points().windows(2).map(|s| s[0].dist(s[1])).sum::<f32>();
    let wires: Vec<(&Wire, f32)> = wires.into_iter().map(|w| (w, length(w))).collect();
    // shortcut: wires meet at their ends only (a T onto the middle of a wire is not followed); enough for two connection points.
    let mut dist: HashMap<(i64, i64), f32> = wires.iter().flat_map(|(w, _)| [w.a, w.b]).filter(|e| e.same(q)).map(|e| (e.key(), 0.0)).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for &(w, len) in &wires {
            for (x, y) in [(w.a, w.b), (w.b, w.a)] {
                let Some(&d) = dist.get(&x.key()) else { continue };
                let e = dist.entry(y.key()).or_insert(f32::INFINITY);
                if d + len < *e {
                    *e = d + len;
                    changed = true;
                }
            }
        }
    }
    let at = |k: (i64, i64)| dist.get(&k).copied().unwrap_or(f32::INFINITY);
    Some(wires.iter().map(|&(w, len)| (w.id, (at(w.a.key()), at(w.b.key()), len))).collect())
}

/// Whether the number of a connection is set by hand ([`ConnDef::fixes_number`]), by a
/// definition point of `index` or on a wire not read since (see [`wire_number`]).
#[allow(deprecated)]
pub fn fixed_in(prj: &Project, index: &crate::model::connection::Index, net: &Net) -> bool {
    crate::model::connection::definition_points_of(index, &net.wires).iter().any(|c| c.fixes_number())
        || wires_of(prj, net).iter().any(|w| w.number_fixed && !w.number.is_empty())
}

/// The first number found on the wires of a connection: the wires of a project only read
/// carry none, their numbers are on definition points ([`Project::normalize`]).
#[allow(deprecated)]
pub(crate) fn wire_number(prj: &Project, net: &Net) -> String {
    found(prj, &net.wires).filter(|w| !w.number.is_empty()).min_by_key(|w| w.id).map(|w| w.number.clone()).unwrap_or_default()
}

/// Different numbers of one connection (e.g. after joining two): those of its points
/// placed by hand, else those of its points placed for a number, and of its wires. `index`
/// has the definition points (built once for many).
#[allow(deprecated)]
pub fn numbers_in(prj: &Project, index: &crate::model::connection::Index, net: &Net) -> Vec<String> {
    let points = crate::model::connection::definition_points_of(index, &net.wires);
    let by_hand = points.iter().any(|c| !c.hidden && !c.number.is_empty());
    let mut v: Vec<String> = points.iter().filter(|c| c.hidden != by_hand).map(|c| c.number.clone()).chain(wires_of(prj, net).iter().map(|w| w.number.clone())).filter(|n| !n.is_empty()).collect();
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v
}

/// The number of every wire (by its ID) of the connections in `open`, of the page `page`
/// only when given; for what reads a wire alone (names in messages, search, lists).
pub fn wire_numbers(prj: &Project, open: &Netlist, page: Option<usize>) -> HashMap<u64, String> {
    let (nets, index): (Vec<&Net>, _) = match page {
        Some(p) => (open.nets_on(p).collect(), open.points_on(prj, p)),
        None => (open.nets.iter().collect(), crate::model::connection::Index::new(prj, open.nets.iter().flat_map(|n| n.wires.iter().map(|w| w.0)))),
    };
    let mut out = HashMap::new();
    for unit in nets.into_iter().flat_map(|n| units_of(prj, n)) {
        let number = number_in(prj, &index, &unit);
        if !number.is_empty() {
            out.extend(unit.wires.iter().filter(|w| page.is_none_or(|p| w.0 == p)).map(|w| (w.1, number.clone())));
        }
    }
    out
}

/// [`wire_numbers`] of every page (by page index) with each connection numbered once, not once
/// per page it runs over: for what reads the wires of all pages one page at a time.
pub fn wire_numbers_by_page(prj: &Project, open: &Netlist) -> Vec<HashMap<u64, String>> {
    let index = crate::model::connection::Index::all(prj);
    let mut out = vec![HashMap::new(); prj.pages.len()];
    for unit in open.nets.iter().flat_map(|n| units_of(prj, n)) {
        let number = number_in(prj, &index, &unit);
        if !number.is_empty() {
            for &(page, id) in &unit.wires {
                out[page].insert(id, number.clone());
            }
        }
    }
    out
}

/// The numbers of the connections on a page, each with the wire it stands on.
pub type NumbersDrawn = Vec<(u64, String)>;

/// The number of each connection on the page `page` (empty: it has none) in the order they are drawn,
/// with the wire it stands on ([`label_wire`]).
pub fn numbers_drawn(prj: &Project, open: &Netlist, page: usize) -> NumbersDrawn {
    let index = open.points_on(prj, page);
    let on = crate::model::lookup::of(prj, page);
    let drawn = |unit: Cow<Net>| Some((longest_wire(page, &unit, |id| on.wire(id))?.id, number_in(prj, &index, &unit)));
    open.nets_on(page).flat_map(|n| units_of(prj, n)).filter_map(drawn).collect()
}

/// [`numbers_drawn`] of every page (by page index) with each connection numbered once, not once
/// per page it runs over: for what draws all pages one after the other.
pub fn numbers_drawn_by_page(prj: &Project, open: &Netlist) -> Vec<NumbersDrawn> {
    let index = crate::model::connection::Index::all(prj);
    let mut out = vec![Vec::new(); prj.pages.len()];
    for unit in open.nets.iter().flat_map(|n| units_of(prj, n)) {
        let number = number_in(prj, &index, &unit);
        // The wires of the unit by page: `label_wire` looks at those of its page only.
        let mut on: std::collections::BTreeMap<usize, Net> = std::collections::BTreeMap::new();
        for &(page, id) in &unit.wires {
            on.entry(page).or_default().wires.push((page, id));
        }
        for (page, part) in on {
            if let Some(w) = label_wire(&prj.pages[page], page, &part) {
                out[page].push((w.id, number.clone()));
            }
        }
    }
    out
}

/// Where a connection starts: page, column (1-based) and row label.
/// Schematic order: page, column, top to bottom, left to right.
type Order = (usize, usize, i64, i64);

struct Start {
    net: usize,
    page: usize,
    /// Column (1-based) on its page: the numbers count per page and column.
    col: usize,
    /// The column as the numbers show it, continued after the numbering of the frame.
    shown_col: usize,
    row: String,
}

/// Connections that get a number (they have wires and connect something), in
/// schematic order (page, column, top to bottom), with the place where they start.
fn connections_in_order(prj: &Project, nets: &[Cow<Net>]) -> Vec<Start> {
    let mut v: Vec<(Order, usize, String)> = Vec::new();
    let offsets = crate::frame::column_offsets(prj);
    for (ni, net) in nets.iter().enumerate() {
        if net.wires.is_empty() || net.pins.is_empty() {
            continue;
        }
        let start = net
            .wires
            .iter()
            .filter_map(|(pi, id)| prj.pages[*pi].wires.iter().find(|w| w.id == *id).map(|w| (*pi, w)))
            .flat_map(|(pi, w)| {
                let frame = crate::frame::of_page(prj, pi);
                [w.a, w.b].map(|q| ((pi, frame.column_index(q) + 1, (q.y * 10.0) as i64, (q.x * 10.0) as i64), frame.row_of(q)))
            })
            .min_by(|a, b| a.0.cmp(&b.0));
        if let Some((start, row)) = start {
            v.push((start, ni, row));
        }
    }
    v.sort_by_key(|a| a.0);
    v.into_iter().map(|((page, col, _, _), net, row)| Start { net, page, col, shown_col: col + offsets[page], row }).collect()
}

/// The potential (bridged net) a connection belongs to.
pub fn potential_of<'a>(prj: &Project, net: &Net, bridged: &'a Netlist) -> Option<&'a Net> {
    let pin = net.pins[0];
    let sym = prj.pages[pin.page].symbols[pin.sym].id;
    bridged.pin_net.get(&(sym, pin.pin)).map(|&n| &bridged.nets[n])
}

/// Code of a potential kind in number formats.
pub fn kind_code(k: crate::model::potentials::PotentialKind) -> &'static str {
    use crate::model::potentials::PotentialKind as K;
    match k {
        K::L => "L",
        K::N => "N",
        K::Pe => "PE",
        K::DcPlus => "+",
        K::DcMinus => "-",
        K::Signal => "S",
        K::Other => "",
    }
}

/// Which connections a numbering run gives a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overwrite {
    /// Those without a number set by hand.
    #[default]
    Automatic,
    /// All, those set by hand too.
    All,
    /// Only those without a number: every number there is stays.
    None,
}

impl Overwrite {
    pub const KEYS: [&'static str; 3] = ["automatic", "all", "none"];

    pub fn from_key(key: &str) -> Option<Overwrite> {
        [Overwrite::Automatic, Overwrite::All, Overwrite::None].into_iter().zip(Overwrite::KEYS).find(|(_, k)| *k == key).map(|(o, _)| o)
    }

    pub fn key(self) -> &'static str {
        match self {
            Overwrite::Automatic => "automatic",
            Overwrite::All => "all",
            Overwrite::None => "none",
        }
    }
}

/// Which numbers [`remove`] takes away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Remove {
    #[default]
    Automatic,
    /// Those set by hand.
    Manual,
    All,
}

impl Remove {
    pub const KEYS: [&'static str; 3] = ["automatic", "manual", "all"];

    pub fn from_key(key: &str) -> Option<Remove> {
        [Remove::Automatic, Remove::Manual, Remove::All].into_iter().zip(Remove::KEYS).find(|(_, k)| *k == key).map(|(r, _)| r)
    }

    pub fn key(self) -> &'static str {
        match self {
            Remove::Automatic => "automatic",
            Remove::Manual => "manual",
            Remove::All => "all",
        }
    }
}

/// A numbering run: which connections it numbers, and from where it counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// Only the connections of these wires, with those joined to them by feed-through terminals;
    /// the numbers of all others stay and are taken. `None`: the whole project.
    pub wires: Option<HashSet<u64>>,
    pub overwrite: Overwrite,
    /// First counter and step of this run instead of the project's.
    pub start: Option<u32>,
    pub step: Option<u32>,
    /// Connections with a wire on a released page stay as they are.
    pub keep_released: bool,
}

/// The number of a connection before and after a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Its wires (page index, wire ID).
    pub wires: Vec<(usize, u64)>,
    pub old: String,
    pub new: String,
}

/// The wires of the pages `pages`, for the scope of a run: a connection that goes on on another
/// page belongs to both.
pub fn wires_on_pages(prj: &Project, pages: &[usize]) -> HashSet<u64> {
    pages.iter().filter_map(|&i| prj.pages.get(i)).flat_map(|pg| pg.wires.iter().map(|w| w.id)).collect()
}

/// Numbers all connections (or their wires, see [`units`]) according to the
/// project's settings; hoses and pipes
/// (fluid nets) are counted apart with the fluid prefix (`H1`, `H2` …). Manually set
/// numbers stay unless `overwrite_fixed`. Connections of skipped potential kinds lose
/// their automatic number. Returns the number of numbered connections.
pub fn renumber(prj: &mut Project, open: &Netlist, bridged: &Netlist, overwrite_fixed: bool) -> usize {
    let overwrite = if overwrite_fixed { Overwrite::All } else { Overwrite::Automatic };
    plan(prj, open, bridged, &Run { overwrite, ..Default::default() }).apply(prj)
}

/// [`renumber`] of the connections of the wires `wires` only (with those joined to them by feed-through terminals):
/// the numbers of all others stay and are taken.
pub fn renumber_only(prj: &mut Project, open: &Netlist, bridged: &Netlist, wires: &HashSet<u64>) -> usize {
    plan(prj, open, bridged, &Run { wires: Some(wires.clone()), ..Default::default() }).apply(prj)
}

/// The units (indices into `units`) outside a scope: not reached by the wires `wires` nor joined to
/// one that is, and with `keep_released` those with a wire on a released page, alone or behind a
/// feed-through terminal.
fn left_out(prj: &Project, units: &[Cow<Net>], group_of: &HashMap<usize, usize>, wires: Option<&HashSet<u64>>, keep_released: bool) -> HashSet<usize> {
    // The units `named` with those joined to them.
    let joined = |named: HashSet<usize>| -> HashSet<usize> {
        let groups: HashSet<usize> = named.iter().filter_map(|u| group_of.get(u).copied()).collect();
        (0..units.len()).filter(|u| named.contains(u) || group_of.get(u).is_some_and(|g| groups.contains(g))).collect()
    };
    let mut left = HashSet::new();
    if let Some(wires) = wires {
        let inside = joined((0..units.len()).filter(|&u| units[u].wires.iter().any(|w| wires.contains(&w.1))).collect());
        left.extend((0..units.len()).filter(|u| !inside.contains(u)));
    }
    if keep_released {
        left.extend(joined((0..units.len()).filter(|&u| units[u].wires.iter().any(|w| prj.pages[w.0].locked)).collect()));
    }
    left
}

/// The group of [`through`] of each unit that is in one.
fn groups_of(prj: &Project, units: &[Cow<Net>]) -> HashMap<usize, usize> {
    through(prj, units).iter().enumerate().flat_map(|(g, t)| t.units.iter().map(move |&u| (u, g))).collect()
}

/// What a run gives the connections; nothing is changed before [`Plan::apply`].
pub struct Plan<'a> {
    units: Vec<Cow<'a, Net>>,
    /// Units (by index) with the number they get.
    numbers: Vec<(usize, String)>,
    /// Units of a potential without numbers: they lose theirs.
    skipped: Vec<usize>,
    /// Units whose number set by hand goes onto one of their points.
    kept: Vec<(usize, String)>,
    /// Units whose point placed by hand overrides an automatic number.
    overridden: Vec<(usize, String)>,
}

impl Plan<'_> {
    /// The connections whose number changes, in schematic order; `prj` is the project planned for.
    pub fn changes(&self, prj: &Project) -> Vec<Change> {
        let points = crate::model::connection::Index::all(prj);
        let skipped = self.skipped.iter().map(|&u| (u, ""));
        self.numbers
            .iter()
            .map(|(u, n)| (*u, n.as_str()))
            .chain(skipped)
            .filter_map(|(u, new)| {
                let old = number_in(prj, &points, &self.units[u]);
                (old != new).then(|| Change { wires: self.units[u].wires.clone(), old, new: new.to_string() })
            })
            .collect()
    }

    /// Writes the numbers. Returns how many connections have one of the run.
    pub fn apply(&self, prj: &mut Project) -> usize {
        let units = &self.units;
        let mut all: Vec<(&[(usize, u64)], &str)> = self.numbers.iter().map(|(ni, n)| (units[*ni].wires.as_slice(), n.as_str())).collect();
        all.extend(self.skipped.iter().map(|ni| (units[*ni].wires.as_slice(), "")));
        crate::model::connection::set_numbers(prj, &all, false);
        let kept: Vec<(&[(usize, u64)], &str)> = self.kept.iter().map(|(ni, n)| (units[*ni].wires.as_slice(), n.as_str())).collect();
        crate::model::connection::set_numbers(prj, &kept, true);
        // Another connection may have got the automatic number a point placed by hand overrides.
        for (ni, given) in &self.overridden {
            crate::model::connection::remove_overridden(prj, &units[*ni].wires, given, false);
        }
        self.numbers.len()
    }
}

/// The numbers the run `run` gives by the project's settings (see [`renumber`]).
#[allow(clippy::too_many_lines)]
pub fn plan<'a>(prj: &Project, open: &'a Netlist, bridged: &Netlist, run: &Run) -> Plan<'a> {
    let settings = &prj.wire_numbering;
    let start = run.start.unwrap_or(settings.start);
    let step = run.step.unwrap_or(settings.step).max(1);
    let digits = settings.digits as usize;
    let count_text = |n: u32| format!("{n:0digits$}");
    let units = units(prj, open);
    let order = connections_in_order(prj, &units);
    // The connections joined by feed-through terminals take the number of the first of them.
    let group_of = groups_of(prj, &units);
    let mut group_number: HashMap<usize, String> = HashMap::new();
    let points = crate::model::connection::Index::all(prj);
    let def_of = |name: &str| prj.potential(name);
    // The numbers of the connections planned and not drawn yet are taken.
    let mut used: HashSet<String> = prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter(|c| c.planned().is_some() && !c.number.is_empty()).map(|c| c.number.clone()).collect();
    // The connections that stay out of it, with the numbers they have.
    let left = left_out(prj, &units, &group_of, run.wires.as_ref(), run.keep_released);
    used.extend(left.iter().map(|&u| number_in(prj, &points, &units[u])));
    let mut todo = Vec::new();
    let mut skipped = Vec::new();
    let mut kept = Vec::new();
    let mut overridden = Vec::new();
    for st in order.into_iter().filter(|st| !left.contains(&st.net)) {
        let net = &units[st.net];
        if run.overwrite == Overwrite::None {
            let number = number_in(prj, &points, net);
            if !number.is_empty() {
                if let Some(&g) = group_of.get(&st.net) {
                    group_number.entry(g).or_insert_with(|| number.clone());
                }
                used.insert(number);
                continue;
            }
        }
        let kind = potential_of(prj, net, bridged).filter(|p| p.named).and_then(|p| def_of(&p.name)).map(|d| d.kind);
        if run.overwrite != Overwrite::All && fixed_in(prj, &points, net) {
            let number = number_in(prj, &points, net);
            // A number set by hand on points placed for it, one on each wire of an older file,
            // goes onto one of them, unless a page of the connection is released.
            let on = crate::model::connection::definition_points_of(&points, &net.wires);
            let unlocked = net.wires.iter().all(|w| !prj.pages[w.0].locked);
            if unlocked && on.len() > 1 && on.iter().all(|c| c.hidden) && numbers_in(prj, &points, net).len() == 1 {
                kept.push((st.net, number.clone()));
            } else if unlocked && on.iter().any(|c| !c.hidden && c.number == number) {
                overridden.push((st.net, number.clone()));
            }
            if let Some(&g) = group_of.get(&st.net) {
                group_number.entry(g).or_insert_with(|| number.clone());
            }
            used.insert(number);
        } else if !net.fluid && kind.is_some_and(|k| settings.skip_kinds.contains(&k)) {
            skipped.push(st.net);
        } else {
            todo.push(st);
        }
    }
    let mut counter = start;
    let mut next_counted = |used: &HashSet<String>| loop {
        let n = format!("{}{}", settings.prefix, count_text(counter));
        counter += step;
        if !used.contains(&n) {
            return n;
        }
    };
    let mut groups: HashMap<String, u32> = HashMap::new();
    let mut per_column: HashMap<(usize, usize), u32> = HashMap::new();
    let mut numbers = Vec::new();
    let mut hoses = 0;
    let at_points = crate::plc_numbering::wire_texts(prj, &units, bridged);
    // Counted per text of the rest; without a counter the connections with the same text share it.
    let mut count = |base: String, used: &HashSet<String>| {
        if !base.contains("{n}") {
            return base;
        }
        let c = groups.entry(base.clone()).or_insert(start);
        loop {
            let n = base.replace("{n}", &count_text(*c));
            *c += step;
            if !used.contains(&n) {
                return n;
            }
        }
    };
    for st in todo {
        let net = &units[st.net];
        if let Some(number) = group_of.get(&st.net).and_then(|g| group_number.get(g)) {
            numbers.push((st.net, number.clone()));
            continue;
        }
        let number = match settings.scheme {
            _ if net.fluid => loop {
                hoses += 1;
                let n = format!("{}{hoses}", prj.fluid.prefix);
                if !used.contains(&n) {
                    break n;
                }
            },
            _ if at_points.contains_key(&st.net) => count(at_points[&st.net].clone(), &used),
            NumberScheme::Sequential => next_counted(&used),
            NumberScheme::PageColumn => loop {
                let k = per_column.entry((st.page, st.col)).or_insert(0);
                *k += 1;
                let n = format!("{}{}.{}.{k}", settings.prefix, prj.pages[st.page].name, st.shown_col);
                if !used.contains(&n) {
                    break n;
                }
            },
            NumberScheme::Potential => match potential_of(prj, net, bridged) {
                // Shared on purpose by all connections of the potential.
                Some(pot) if pot.named => pot.name.clone(),
                _ => next_counted(&used),
            },
            NumberScheme::Format => {
                let pot = potential_of(prj, net, bridged).filter(|p| p.named);
                let def = pot.and_then(|p| def_of(&p.name));
                let def = def.as_deref();
                let w = wires_of(prj, net);
                let color = w.iter().map(|w| w.color.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.color.as_str())).unwrap_or("");
                let cs = w.iter().map(|w| w.cross_section.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.cross_section.as_str())).unwrap_or("");
                let format = if settings.format.trim().is_empty() { "{n}" } else { settings.format.as_str() };
                let base = format
                    .replace("{page}", &prj.pages[st.page].name)
                    .replace("{column}", &st.shown_col.to_string())
                    .replace("{row}", &st.row)
                    .replace("{potential}", pot.map(|p| p.name.as_str()).unwrap_or(""))
                    .replace("{kind}", def.map(|d| kind_code(d.kind)).unwrap_or(""))
                    .replace("{color}", color)
                    .replace("{cross_section}", &cs.replace(' ', ""));
                count(format!("{}{base}", settings.prefix), &used)
            }
        };
        used.insert(number.clone());
        if let Some(&g) = group_of.get(&st.net) {
            group_number.insert(g, number.clone());
        }
        numbers.push((st.net, number));
    }
    Plan { units, numbers, skipped, kept, overridden }
}

/// The next number after `after` that no connection has, drawn or planned: its last digits
/// counted on, as wide as they are; without `after` the counted numbers of the numbering from
/// their start.
pub fn next_free(prj: &Project, open: &Netlist, after: &str) -> String {
    let points = crate::model::connection::Index::all(prj);
    let mut used: HashSet<String> = units(prj, open).iter().map(|u| number_in(prj, &points, u)).collect();
    used.extend(prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter(|c| c.planned().is_some()).map(|c| c.number.clone()));
    let settings = &prj.wire_numbering;
    let after = after.trim();
    let digits = after.len() - after.bytes().rev().take_while(u8::is_ascii_digit).count();
    let (head, count) = after.split_at(digits);
    let step = u64::from(settings.step.max(1));
    let (head, mut n, width) = match count.parse::<u64>() {
        _ if after.is_empty() => (settings.prefix.as_str(), u64::from(settings.start), usize::from(settings.digits)),
        Ok(n) => (head, n.saturating_add(step), count.len()),
        // No digits at the end, or more than count: a counter of its own behind it.
        Err(_) => (after, 1, 0),
    };
    loop {
        let number = format!("{head}{n:0width$}");
        if !used.contains(&number) || n == u64::MAX {
            return number;
        }
        n = n.saturating_add(step);
    }
}

/// The connections that have the number `from` and would take `to` when it is carried over after a change by hand
/// (roadmap F06.7), those of the wires `wires` only when given; and how many keep it because a wire of theirs is on a
/// released page. Connections the numbering gives no number by the kind of their potential are left alone.
pub fn carried(prj: &Project, open: &Netlist, bridged: &Netlist, from: &str, to: &str, wires: Option<&HashSet<u64>>) -> (Vec<Change>, usize) {
    let points = crate::model::connection::Index::all(prj);
    let skipped = |net: &Net| {
        // A loose wire has no connection point and so no potential.
        let potential = (!net.pins.is_empty()).then(|| potential_of(prj, net, bridged)).flatten();
        let kind = potential.filter(|p| p.named).and_then(|p| prj.potential(&p.name)).map(|d| d.kind);
        !net.fluid && kind.is_some_and(|k| prj.wire_numbering.skip_kinds.contains(&k))
    };
    let units = units(prj, open);
    let found = units.iter().filter(|u| wires.is_none_or(|ids| u.wires.iter().any(|w| ids.contains(&w.1))) && number_in(prj, &points, u) == from && !skipped(u));
    let (released, free): (Vec<_>, Vec<_>) = found.partition(|u| u.wires.iter().any(|w| prj.pages[w.0].locked));
    (free.into_iter().map(|u| Change { wires: u.wires.clone(), old: from.to_string(), new: to.to_string() }).collect(), released.len())
}

/// Sets the number of a connection, by hand when `fixed`: on its definition points, placing
/// one where it has none ([`crate::model::connection::set_number`]).
pub fn set(prj: &mut Project, net: &Net, number: &str, fixed: bool) {
    crate::model::connection::set_number(prj, &net.wires, number, fixed);
}

/// Removes wire numbers (manually set ones, those of definition points placed by hand
/// too, only with `include_fixed`), also those left on wires. Returns the number of points
/// and wires changed.
#[allow(deprecated)]
pub fn clear(prj: &mut Project, include_fixed: bool) -> usize {
    let mut n = 0;
    prj.pages.update(|pg| {
        let before = pg.conn_defs.len();
        pg.conn_defs.retain(|c| !c.hidden || c.number.is_empty() || (c.fixes_number() && !include_fixed));
        n += before - pg.conn_defs.len();
        for c in pg.conn_defs.iter_mut().filter(|c| include_fixed && !c.number.is_empty()) {
            c.number.clear();
            n += 1;
        }
        // A number an older clip or a project built in code left on a wire (see [`wire_number`]).
        for w in pg.wires.iter_mut().filter(|w| !w.number.is_empty() && (include_fixed || !w.number_fixed)) {
            w.clear_legacy_number();
            n += 1;
        }
    });
    n
}

/// Removes the numbers `which` from the connections of the wires `wires` (`None`: all), with those joined to
/// them by feed-through terminals; connections with a wire on a released page keep theirs. Returns the
/// connections whose number changed: one set by hand may leave an automatic one that it hid.
#[allow(deprecated)]
pub fn remove(prj: &mut Project, open: &Netlist, wires: Option<&HashSet<u64>>, which: Remove) -> Vec<Change> {
    let units = units(prj, open);
    let left = left_out(prj, &units, &groups_of(prj, &units), wires, true);
    let inside: Vec<&Net> = units.iter().enumerate().filter(|(u, _)| !left.contains(u)).map(|(_, n)| &**n).collect();
    let numbers = |prj: &Project| -> Vec<String> {
        let points = crate::model::connection::Index::all(prj);
        inside.iter().map(|n| number_in(prj, &points, n)).collect()
    };
    let old = numbers(prj);
    let lines: HashSet<(usize, u64)> = inside.iter().flat_map(|n| n.wires.iter().copied()).collect();
    let goes = |fixed: bool| match which {
        Remove::Automatic => !fixed,
        Remove::Manual => fixed,
        Remove::All => true,
    };
    for pi in lines.iter().map(|l| l.0).collect::<std::collections::BTreeSet<_>>() {
        let here = |line: u64| lines.contains(&(pi, line));
        let pg = &mut prj.pages[pi];
        pg.conn_defs.retain(|c| !(c.hidden && !c.number.is_empty() && here(c.line) && goes(c.fixed)));
        for c in pg.conn_defs.iter_mut().filter(|c| !c.hidden && !c.number.is_empty() && here(c.line) && goes(true)) {
            c.number.clear();
        }
        // A number an older clip or a project built in code left on a wire (see [`wire_number`]).
        for w in pg.wires.iter_mut().filter(|w| !w.number.is_empty() && here(w.id) && goes(w.number_fixed)) {
            w.clear_legacy_number();
        }
    }
    let new = numbers(prj);
    inside.iter().zip(old.into_iter().zip(new)).filter(|(_, (old, new))| old != new).map(|(n, (old, new))| Change { wires: n.wires.clone(), old, new }).collect()
}

/// Wire of a connection on a page that carries its label (the longest one).
pub fn label_wire<'a>(page: &'a Page, page_i: usize, net: &Net) -> Option<&'a Wire> {
    longest_wire(page_i, net, |id| page.wires.iter().find(|w| w.id == id))
}

/// [`label_wire`] with the wires of the page found by `wire`.
fn longest_wire<'a>(page_i: usize, net: &Net, wire: impl Fn(u64) -> Option<&'a Wire>) -> Option<&'a Wire> {
    net.wires
        .iter()
        .filter(|(pi, _)| *pi == page_i)
        .filter_map(|(_, id)| wire(*id))
        .filter(|w| !w.hide_labels)
        .max_by(|a, b| (a.b - a.a).len().total_cmp(&(b.b - b.a).len()).then(b.id.cmp(&a.id)))
}

#[cfg(test)]
mod tests;
