//! Assigning the connections of a cable to its cores by rule (roadmap F09.4): a protective
//! conductor on a protective core, a shield on a shield, a core of the pair a definition point names, and one that states the colour and
//! cross-section a connection asks for.

use crate::core_order::Sorter;
use crate::cablegen::{is_protective_core, protective};
use crate::geom::P;
use crate::model::connection::ConnectionKey;
use crate::model::released::Refusal;
use crate::model::*;
use crate::netlist::{connections, Connection, Netlist};
use crate::potentials::{normalize_color, Palette};
use crate::parts::Part;
use crate::production::cross_section_mm2;
use crate::{cabledef, ops, structure};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a connection is, and so which cores it may be on: never on one of another kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Conductor,
    Protective,
    Shield,
}

/// Why a connection is on no core that fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// The cable has no core of its kind.
    Kind,
    /// No core of its kind belongs to the pair a definition point names.
    Pair,
    /// No core of its kind states the colour it asks for.
    Color,
    /// No core of its kind states a cross-section that suffices.
    CrossSection,
    /// The cores that fit carry other connections.
    NoneFree,
}

/// A connection of the cable and its core before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: ConnectionKey,
    pub was: Option<String>,
    /// The core it gets; where nothing fits, the one it stays on.
    pub core: Option<String>,
    pub misfit: Option<Misfit>,
}

impl Place {
    pub fn moves(&self) -> bool {
        self.was != self.core
    }
}

fn is_shield(name: &str) -> bool {
    matches!(normalize_color(name).as_str(), "SH" | "SHIELD" | "SCREEN")
}

/// The kind of a core designation.
pub fn core_kind(name: &str) -> Kind {
    if is_protective_core(name) {
        Kind::Protective
    } else if is_shield(name) {
        Kind::Shield
    } else {
        Kind::Conductor
    }
}

/// What a connection asks of its core: only what its wires or its potential state, not what it
/// has from the core it is on.
struct Asks {
    kind: Kind,
    pair: String,
    color: String,
    cross_section: Option<f32>,
}

struct Core {
    name: String,
    kind: Kind,
    pair: String,
    color: String,
    cross_section: Option<f32>,
}

/// The pair index the definition points placed by hand on the connection name for its core ([`ConnDef::pair`]).
pub fn pair_asked(prj: &Project, c: &Connection) -> String {
    let points = |&(pi, id): &(usize, u64)| prj.pages.get(pi).into_iter().flat_map(move |pg| pg.conn_defs.iter().filter(move |d| d.line == id && !d.hidden));
    let asked = c.wires.iter().flat_map(points).find(|d| !d.pair.is_empty());
    asked.map(|d| d.pair.clone()).unwrap_or_default()
}

fn asks(prj: &Project, c: &Connection) -> Asks {
    let wires: Vec<&Wire> = c.wires.iter().filter_map(|&(pi, id)| prj.pages.get(pi)?.wires.iter().find(|w| w.id == id)).collect();
    let set = |of: fn(&Wire) -> &String| wires.iter().map(|w| of(w).as_str()).find(|t| !t.is_empty());
    let potential = [&c.potential, &c.net].into_iter().find_map(|n| prj.potential(n));
    let potential = potential.as_deref();
    let label = |at: crate::netlist::PinRef| prj.pages[at.page].symbols[at.sym].pins.get(at.pin).is_some_and(|l| is_shield(l));
    let kind = if protective(prj, c) {
        Kind::Protective
    } else if is_shield(&c.potential) || is_shield(&c.net) || label(c.a) || label(c.b) {
        Kind::Shield
    } else {
        Kind::Conductor
    };
    Asks {
        kind,
        pair: pair_asked(prj, c),
        // The colour of a potential is that of its single wires, not of a cable core.
        color: set(|w| &w.color).map(normalize_color).unwrap_or_default(),
        cross_section: set(|w| &w.cross_section).or(potential.map(|p| p.cross_section.as_str())).and_then(cross_section_mm2),
    }
}

fn cores(prj: &Project, c: &Cable) -> Vec<Core> {
    let palette = Palette::of(prj);
    c.core_list().into_iter().map(|name| {
        let row = c.core_row(&name);
        let own = |v: Option<&String>| v.filter(|t| !t.is_empty()).cloned();
        Core {
            kind: core_kind(&name),
            pair: c.pair_of(&name).to_string(),
            color: own(row.map(|r| &r.color)).or_else(|| palette.knows(&name).then(|| name.clone())).map(|t| normalize_color(&t)).unwrap_or_default(),
            cross_section: cross_section_mm2(&own(row.map(|r| &r.cross_section)).unwrap_or_else(|| c.cross_section.clone())),
            name,
        }
    }).collect()
}

/// The core states all the connection asks for. What the connection leaves open any core gives;
/// what the core leaves open is no answer to a connection that asks for it.
fn misfit(a: &Asks, c: &Core) -> Option<Misfit> {
    if a.kind != c.kind {
        return Some(Misfit::Kind);
    }
    if !a.pair.is_empty() && a.pair != c.pair {
        return Some(Misfit::Pair);
    }
    if !a.color.is_empty() && a.color != c.color {
        return Some(Misfit::Color);
    }
    // A hair of tolerance for values that differ only in their last digit.
    if a.cross_section.is_some_and(|need| c.cross_section.is_none_or(|own| own < need - 1e-4)) {
        return Some(Misfit::CrossSection);
    }
    None
}

/// The connections on no cable that run between the same two devices as a drawn one of the cable
/// `tag`, each once: no jumper and no wire of a harness.
pub fn alongside(prj: &Project, conns: &[Connection], tag: &str) -> Vec<ConnectionKey> {
    let devices = |c: &Connection| {
        let mut pair = [c.a, c.b].map(|at| prj.pages[at.page].symbols[at.sym].tag.as_str());
        pair.sort_unstable();
        (!pair[0].is_empty() && pair[0] != pair[1]).then_some(pair)
    };
    let wired = |c: &&Connection| c.joint.is_empty();
    let own: HashSet<[&str; 2]> = conns.iter().filter(wired).filter(|c| c.cable == tag).filter_map(devices).collect();
    let carried: HashSet<ConnectionKey> = prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).chain(conns.iter().filter(|c| !c.cable.is_empty()).map(|c| c.key)).collect();
    let mut seen = HashSet::new();
    conns.iter().filter(wired).filter(|c| c.harness.is_empty() && !carried.contains(&c.key) && devices(c).is_some_and(|d| own.contains(&d)) && seen.insert(c.key)).map(|c| c.key).collect()
}

/// The free cores of the cable `tag` for the connections `keys`, which are on no cable yet, by the
/// rules of [`plan`]. The connections the cable has already stay on their cores.
pub fn plan_new(prj: &Project, conns: &[Connection], tag: &str, keys: &[ConnectionKey]) -> Vec<Place> {
    let mut places = places(prj, conns, tag, true, Some(keys));
    places.retain(|p| keys.contains(&p.key));
    places
}

/// Where the connections of the cable `tag` go, in the order the project sets ([`Sorter`]); `keep`: one on a core
/// that fits stays there. One that fits nowhere stays on its core and is named. `conns`: the
/// connections of the project.
pub fn plan(prj: &Project, conns: &[Connection], tag: &str, keep: bool) -> Vec<Place> {
    places(prj, conns, tag, keep, None)
}

/// [`plan`]; with `new`, connections on no cable yet, only these get a core and the others keep theirs, or none.
fn places(prj: &Project, conns: &[Connection], tag: &str, keep: bool, new: Option<&[ConnectionKey]>) -> Vec<Place> {
    let Some(cable) = prj.cable(tag) else { return Vec::new() };
    let cores = cores(prj, cable);
    let at = |name: &str| cores.iter().position(|c| c.name == name);
    let joins = |c: &Connection| new.is_some_and(|n| n.contains(&c.key));
    let mut seen = HashSet::new();
    let mut on: Vec<&Connection> = conns.iter().filter(|c| (c.cable == tag || joins(c)) && c.joint.is_empty() && seen.insert(c.key)).collect();
    Sorter::new(prj).sort(Some(cable), &mut on);
    let was: Vec<Option<usize>> = on.iter().map(|c| at(&c.core)).collect();
    // Reserved cores, those of rows whose connection is not drawn now, and cores a wire names by
    // itself (parallel cores) are left alone.
    let rows: HashMap<ConnectionKey, &str> = cable.core_rows.iter().filter_map(|r| Some((r.connection?, r.name.as_str()))).collect();
    let fixed: Vec<bool> = on.iter().map(|c| (new.is_some() && !joins(c)) || (!c.core.is_empty() && !rows.contains_key(&c.key))).collect();
    let mut closed: HashSet<usize> = cable.core_rows.iter().filter(|r| r.spare || r.connection.is_some_and(|k| !seen.contains(&k))).filter_map(|r| at(&r.name)).collect();
    closed.extend((0..on.len()).filter(|&i| fixed[i]).filter_map(|i| was[i]));
    let asks: Vec<Asks> = on.iter().map(|c| asks(prj, c)).collect();
    let fits = |i: usize, k: usize| misfit(&asks[i], &cores[k]).is_none();
    let mut stays: Vec<bool> = fixed.clone();
    let taken = loop {
        // The connection on each core. One that has to give way moves on to another core that fits.
        let mut taken: BTreeMap<usize, usize> = BTreeMap::new();
        if keep {
            for i in (0..on.len()).filter(|&i| !stays[i]) {
                if let Some(k) = was[i].filter(|&k| !closed.contains(&k) && fits(i, k)) {
                    taken.entry(k).or_insert(i);
                }
            }
        }
        for i in (0..on.len()).filter(|&i| !stays[i]) {
            if !taken.values().any(|&t| t == i) {
                settle(i, cores.len(), &|i, k| !closed.contains(&k) && fits(i, k), &mut taken, &mut HashSet::new());
            }
        }
        // One without a core that fits keeps the one it has, which no other gets then.
        let left: Vec<usize> = (0..on.len()).filter(|&i| !stays[i] && was[i].is_some() && !taken.values().any(|&t| t == i)).collect();
        if left.is_empty() {
            break taken;
        }
        for i in left {
            stays[i] = true;
            closed.extend(was[i]);
        }
    };
    let new: HashMap<usize, usize> = taken.into_iter().map(|(k, i)| (i, k)).collect();
    on.iter().enumerate().map(|(i, c)| {
        let core = new.get(&i).copied().or(was[i]);
        let ok = core.is_some_and(|k| fits(i, k));
        let why = || {
            let all: Vec<Option<Misfit>> = cores.iter().map(|k| misfit(&asks[i], k)).collect();
            // The nearest a core comes to it.
            [None, Some(Misfit::CrossSection), Some(Misfit::Color), Some(Misfit::Pair)].into_iter().find(|m| all.contains(m)).map_or(Misfit::Kind, |m| m.unwrap_or(Misfit::NoneFree))
        };
        Place { key: c.key, was: was[i].map(|k| cores[k].name.clone()), core: core.map(|k| cores[k].name.clone()), misfit: (!ok).then(why) }
    }).collect()
}

/// Puts connection `i` on the first core that fits, moving the one there on when it has another.
fn settle(i: usize, cores: usize, fits: &dyn Fn(usize, usize) -> bool, taken: &mut BTreeMap<usize, usize>, seen: &mut HashSet<usize>) -> bool {
    let free = (0..cores).find(|k| fits(i, *k) && !taken.contains_key(k));
    if let Some(k) = free {
        taken.insert(k, i);
        return true;
    }
    for k in (0..cores).filter(|k| fits(i, *k)) {
        if !seen.insert(k) {
            continue;
        }
        let other = taken[&k];
        if settle(other, cores, fits, taken, seen) {
            taken.insert(k, i);
            return true;
        }
    }
    false
}

/// Moves the connections as [`plan`] says. Colour and cross-section stay with their cores.
pub fn apply(prj: &mut Project, tag: &str, plan: &[Place]) {
    let Some(index) = prj.cables.iter().position(|c| c.tag == tag) else { return };
    let moving: Vec<&Place> = plan.iter().filter(|p| p.moves()).collect();
    for r in &mut prj.cables[index].core_rows {
        r.connection = r.connection.filter(|k| !moving.iter().any(|p| p.key == *k));
    }
    for p in moving {
        let Some(core) = &p.core else { continue };
        let id = if prj.cables[index].core_row(core).is_some() { 0 } else { prj.new_id() };
        if let Some(r) = prj.cables[index].core_row_mut(core, || id) {
            r.connection = Some(p.key);
        }
    }
}

/// The cores of a cable beside those its part states ([`against_part`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgainstPart {
    /// For each core of the cable in its order, whether the part has it.
    pub in_part: Vec<bool>,
    /// The cores of the part the cable does not have.
    pub missing: Vec<String>,
}

/// The cores of `c` beside those of its part, a designation the part has twice counted twice. `None`: there is no
/// part or it states no cores, so that nothing can be said about them.
pub fn against_part(prj: &Project, c: &Cable) -> Option<AgainstPart> {
    let part = crate::parts::find_part(prj, None, &c.part).filter(|_| !c.part.is_empty())?;
    let mut left: Vec<String> = part.tech_value("Cores")?.split_whitespace().map(String::from).collect();
    if left.is_empty() {
        return None;
    }
    let in_part = c.core_list().iter().map(|core| left.iter().position(|l| l == core).map(|i| left.remove(i)).is_some()).collect();
    Some(AgainstPart { in_part, missing: left })
}

/// The cores of the cable `tag` that carry no connection and are no spares, in their order.
pub fn free_cores(prj: &Project, conns: &[Connection], tag: &str) -> Vec<String> {
    let Some(c) = prj.cable(tag) else { return Vec::new() };
    let drawn: HashSet<&str> = conns.iter().filter(|k| k.cable == tag).map(|k| k.core.as_str()).collect();
    let mut seen = HashSet::new();
    c.core_list().into_iter().filter(|n| !drawn.contains(n.as_str()) && c.core_row(n).is_none_or(|r| r.connection.is_none() && !r.spare) && seen.insert(n.clone())).collect()
}

/// A core to put on one connection ([`one`], [`put`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct One {
    pub key: ConnectionKey,
    pub core: String,
    /// The cable and core the connection leaves.
    pub from: Option<(String, String)>,
    /// Its wires that get the cable: those that carry no other connection (page index, wire id).
    wires: Vec<(usize, u64)>,
}

/// The core `core` of the cable `tag` for the connection that runs over the wire `wire` (page index, wire id), or
/// why it cannot have it. `replace`: also when the connection is on another core or cable. A core only goes on a
/// connection of its kind; colour and cross-section are the user's business.
pub fn one(prj: &Project, conns: &[Connection], tag: &str, core: &str, wire: (usize, u64), replace: bool) -> Result<One, String> {
    if prj.cable(tag).is_some_and(|c| c.media.is_fluid()) {
        return Err(tr_fmt!("Line {} carries hoses, not connections", tag));
    }
    if !free_cores(prj, conns, tag).iter().any(|n| n == core) {
        return Err(tr_fmt!("Core {} of cable {} is not free", core, tag));
    }
    let over = |c: &&Connection| c.joint.is_empty() && c.wires.contains(&wire);
    let mut on: Vec<&Connection> = conns.iter().filter(over).collect();
    on.dedup_by_key(|c| c.key);
    let c = match on[..] {
        [c] => c,
        [] => return Err(tr_fmt!("{}: this wire is part of no connection yet", tag)),
        _ => return Err(tr_fmt!("{}: several connections run over this wire; take a piece of wire that only one uses", tag)),
    };
    if !c.harness.is_empty() {
        return Err(tr_fmt!("The connection is a wire of harness {}", c.harness));
    }
    let row = prj.cables.iter().find_map(|k| Some((k.tag.clone(), k.core_of(c.key)?.name.clone())));
    let from = row.or_else(|| (!c.cable.is_empty() && !(c.cable == tag && c.core.is_empty())).then(|| (c.cable.clone(), c.core.clone())));
    if let Some((cable, old)) = from.as_ref().filter(|_| !replace) {
        return Err(tr_fmt!("The connection is on core {} of cable {} already", old, cable));
    }
    if asks(prj, c).kind != core_kind(core) {
        return Err(tr_fmt!("Core {} and this connection are not of the same kind (conductor, protective conductor or shield)", core));
    }
    let wires = wires_of(prj, conns, tag, &[c.key]);
    let released = Refusal::of(prj, wires.iter().map(|w| prj.pages[w.0].id));
    if !released.is_empty() {
        return Err(released.refuse());
    }
    Ok(One { key: c.key, core: core.to_string(), from, wires })
}

/// Puts the connection of `one` on its core of the cable `tag`.
pub fn put(prj: &mut Project, tag: &str, one: &One) {
    for r in prj.cables.iter_mut().flat_map(|c| &mut c.core_rows) {
        r.connection = r.connection.filter(|k| *k != one.key);
    }
    name(prj, tag, &one.wires);
    apply(prj, tag, &[Place { key: one.key, was: None, core: Some(one.core.clone()), misfit: None }]);
}

/// The wires of the connections `keys` that carry no other connection and do not name the cable `tag` yet
/// (page index, wire id).
fn wires_of(prj: &Project, conns: &[Connection], tag: &str, keys: &[ConnectionKey]) -> Vec<(usize, u64)> {
    let on = |c: &&Connection| keys.contains(&c.key);
    let shared: HashSet<(usize, u64)> = conns.iter().filter(|c| !on(c)).flat_map(|c| c.wires.iter().copied()).collect();
    let own: HashSet<(usize, u64)> = conns.iter().filter(on).flat_map(|c| c.wires.iter().copied()).filter(|w| !shared.contains(w)).collect();
    let wires = prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.wires.iter().map(move |w| (i, w)));
    wires.filter(|(i, w)| w.cable != tag && own.contains(&(*i, w.id))).map(|(i, w)| (i, w.id)).collect()
}

/// [`apply`] for connections new on the cable ([`plan_new`]): their wires name it, as those a definition line gives
/// a core do. `conns`: the connections of the project before.
pub fn apply_new(prj: &mut Project, conns: &[Connection], tag: &str, plan: &[Place]) {
    let keys: Vec<ConnectionKey> = plan.iter().filter(|p| p.moves()).map(|p| p.key).collect();
    let wires = wires_of(prj, conns, tag, &keys);
    name(prj, tag, &wires);
    apply(prj, tag, plan);
}

fn name(prj: &mut Project, tag: &str, wires: &[(usize, u64)]) {
    for (page, id) in wires {
        prj.pages[*page].wires.iter_mut().filter(|w| w.id == *id).for_each(|w| w.set_cable(tag));
    }
}

/// What [`insert`] made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inserted {
    /// The definition line.
    pub id: u64,
    pub cable: String,
    /// The connections it crosses and the cores they got; one that fits none has none.
    pub places: Vec<Place>,
}

/// A new cable of the part `part` with its definition line from `a` to `b` on the page `page`: the connections the
/// line crosses get the cores that fit ([`plan`]), those of another cable or a harness keep what they have. `tag`:
/// its tag, checked by the caller ([`ops::new_cable_problem`]); empty: the next free one. A part with a shield core
/// gets the line with a shield. `conns`: the connections of the project.
pub fn insert(prj: &mut Project, conns: &[Connection], page: usize, [a, b]: [P; 2], part: &Part, tag: &str) -> Inserted {
    let cable = if tag.is_empty() {
        ops::add_cable(prj, &structure::Dt::of_page(&prj.pages[page]).structure())
    } else {
        ops::add_cable_as(prj, tag);
        tag.to_string()
    };
    let mut shield = false;
    if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == cable) {
        ops::apply_cable_part(c, part);
        shield = c.is_shielded() || c.core_list().iter().any(|n| core_kind(n) == Kind::Shield);
    }
    let id = prj.new_id();
    let crossed = cabledef::crossed_wires(&prj.pages[page], a, b);
    prj.pages[page].cable_defs.push(CableDef { id, a, b, cable: cable.clone(), shield, ..Default::default() });
    let keys = uncabled(prj, conns, page, &crossed);
    let places = plan_new(prj, conns, &cable, &keys);
    apply_new(prj, conns, &cable, &places);
    Inserted { id, cable, places }
}

/// The connections of the wires `crossed` of the page `page` that are on no cable and in no harness.
fn uncabled(prj: &Project, conns: &[Connection], page: usize, crossed: &[u64]) -> Vec<ConnectionKey> {
    let single = |c: &&Connection| c.joint.is_empty() && c.cable.is_empty() && c.harness.is_empty() && c.wires.iter().any(|w| w.0 == page && crossed.contains(&w.1)) && c.wires.iter().all(|w| !prj.pages[w.0].locked);
    conns.iter().filter(single).map(|c| c.key).filter(|k| prj.cables.iter().all(|c| c.core_of(*k).is_none())).collect()
}

/// The standard cable of the project ([`WireSettings::standard_cable`]) with the cores it states.
pub fn standard_cable(prj: &Project) -> Option<&Part> {
    let number = Some(&prj.wire_settings.standard_cable).filter(|n| !n.is_empty())?;
    let part = prj.parts.iter().chain(crate::parts::catalog()).find(|p| p.number == *number)?;
    part.tech_value("Cores").is_some_and(|c| !c.trim().is_empty()).then_some(part)
}

/// Draws the cable definition line from `a` to `b` by hand and gives its id. Without a standard cable, or for a
/// cable the project has, as [`cabledef::add`]. With one, wires of a cable make the line one of the first cable it
/// crosses, whose free cores the other connections get; else a new cable `tag` (empty: the next free one) gets
/// those cores of the standard cable that fit a connection ([`plan`]), but neither its part nor its type.
pub fn draw(prj: &mut Project, page: usize, [a, b]: [P; 2], tag: &str) -> u64 {
    let Some(part) = standard_cable(prj).filter(|_| prj.cable(tag).is_none()).cloned() else { return cabledef::add(prj, page, a, b, tag) };
    let conns = connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false));
    let crossed = cabledef::crossed_wires(&prj.pages[page], a, b);
    let of_wire = |w: &u64| conns.iter().find(|c| !c.cable.is_empty() && prj.cable(&c.cable).is_some() && c.wires.contains(&(page, *w))).map(|c| c.cable.clone());
    let found = if tag.is_empty() { crossed.iter().find_map(of_wire) } else { None };
    let keys = uncabled(prj, &conns, page, &crossed);
    if found.is_none() && keys.is_empty() {
        // Hoses, wires of a harness or without two ends.
        return cabledef::add(prj, page, a, b, tag);
    }
    let new = found.is_none();
    let cable = match found {
        Some(cable) => cable,
        None if tag.is_empty() => ops::add_cable(prj, &structure::Dt::of_page(&prj.pages[page]).structure()),
        None => {
            ops::add_cable_as(prj, tag);
            tag.to_string()
        }
    };
    if let Some(c) = prj.cables.iter_mut().find(|c| new && c.tag == cable) {
        c.cores = part.tech_value("Cores").unwrap_or_default().to_string();
        c.set_pairs(part.tech_value("Core pairs").unwrap_or_default().split_whitespace());
        c.cross_section = part.tech_value("Cross-section").unwrap_or_default().to_string();
    }
    let places = plan_new(prj, &conns, &cable, &keys);
    let used = |core: &str| places.iter().any(|p| p.core.as_deref() == Some(core));
    if let Some(c) = prj.cables.iter_mut().find(|c| new && c.tag == cable) {
        let kept: Vec<String> = c.core_list().into_iter().filter(|n| used(n)).collect();
        c.order_cores(&kept);
        // A core whose partner is not taken is twisted with none.
        let pairs: Vec<&str> = kept.iter().map(|n| c.pair_of(n)).collect();
        let whole: Vec<String> = pairs.iter().map(|p| if pairs.iter().filter(|q| *q == p).count() > 1 { p.to_string() } else { String::new() }).collect();
        c.set_pairs(whole.iter().map(String::as_str));
    }
    apply_new(prj, &conns, &cable, &places);
    let shield = places.iter().filter_map(|p| p.core.as_deref()).any(|n| core_kind(n) == Kind::Shield);
    let id = prj.new_id();
    prj.pages[page].cable_defs.push(CableDef { id, a, b, cable, shield, ..Default::default() });
    id
}
