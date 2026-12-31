//! The free cores of a cable between two terminal strips on spare terminals (roadmap F09.3): each core
//! gets a terminal on both strips, on no page yet ([`Project::unplaced_functions`]), and its row carries
//! the connection between them. Or the core goes on terminals of the strips that are free already, and at one
//! end on the connection points of a device. Placed later, the terminals keep their ids and so the core its
//! connection.

use crate::core_rules::{core_kind, Kind};
use crate::model::connection::ConnectionKey;
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::strips;
use crate::{cable_ends, line, panel, terminal_gen};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeSet, HashSet};

/// A free core and the terminals it gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpareCore {
    pub core: String,
    pub pe: bool,
    /// The designations of its terminals on [`Plan::strips`].
    pub terminals: [String; 2],
    /// The connection points (symbol id and pin) where they exist already; a new terminal otherwise.
    at: [Option<(u64, usize)>; 2],
}

/// A connection point a core can take: where, its designation, whether it is for a protective core.
struct Spot {
    at: (u64, usize),
    name: String,
    pe: bool,
}

/// Which terminals the cores get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Use {
    /// A new one on both strips.
    #[default]
    New,
    /// Terminals the strips have that are on no page and that nothing connects.
    Free,
}

/// What [`apply`] does for a cable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The strips at the source and at the target of the cable; one of them can be a device.
    pub strips: [String; 2],
    /// Whether the cable lands on the bottom side of the terminals of each strip.
    bottom: [bool; 2],
    pub cores: Vec<SpareCore>,
    /// Free shield cores: there is no shield terminal, so they stay free.
    pub shields: Vec<String>,
    /// Cores for which a strip has no free terminal of their kind ([`Use::Free`]) or the device no free
    /// connection point.
    pub without: Vec<String>,
}

/// The plan for the cable `tag`, or why it has none. `conns`: the connections of the project.
/// `strips`: from which strip to which it goes, for a cable that is not on two strips yet or on more than two;
/// otherwise its connections say so. One of them can be another device.
pub fn plan(prj: &Project, conns: &[Connection], tag: &str, strips: Option<[&str; 2]>, terminals: Use) -> Result<Plan, String> {
    let cable = prj.cable(tag).ok_or_else(|| tr_fmt!("No cable {}", tag))?;
    if cable.media.is_fluid() {
        return Err(tr_fmt!("Line {} carries hoses, not connections", tag));
    }
    let on = cable_ends::connections_of(prj, conns, tag);
    let known = between(prj, &on, tag);
    let tags = strips::strip_tags(prj);
    let same = |a: &[String; 2], b: [&str; 2]| a[0] == b[0] && a[1] == b[1];
    let (strips, bottom) = match (strips, &known[..]) {
        (Some(pair), _) => {
            let of_strip = pair.map(|s| tags.iter().any(|t| t == s));
            if let Some(missing) = (0..2).find(|&k| !of_strip[k] && !has_points(prj, pair[k])) {
                return Err(tr_fmt!("{} is neither a terminal strip nor a device with connection points", pair[missing]));
            }
            if of_strip == [false, false] {
                return Err(tr_fmt!("{}: one of its ends has to be a terminal strip", tag));
            }
            // As the cable lies there already; a new one leaves at the bottom and arrives at the top.
            let bottom = known.iter().find_map(|(k, side)| if same(k, pair) { Some(*side) } else { same(k, [pair[1], pair[0]]).then_some([side[1], side[0]]) });
            (pair.map(String::from), bottom.unwrap_or([true, false]))
        }
        (None, [one]) => one.clone(),
        (None, []) => return Err(tr_fmt!("{}: no core connects two terminal strips yet; draw one connection of the cable or name the two strips", tag)),
        (None, _) => return Err(tr_fmt!("{}: its cores run between several pairs of terminal strips", tag)),
    };
    let strips = [strips[0].as_str(), strips[1].as_str()];
    if strips[0] == strips[1] {
        return Err(tr_fmt!("{}: both ends are on the strip {}", tag, strips[0]));
    }
    let mut used: HashSet<&str> = on.iter().map(|c| c.core.as_str()).collect();
    used.extend(cable.core_rows.iter().filter(|r| r.connection.is_some()).map(|r| r.name.as_str()));
    let names = cable.core_list();
    let free: Vec<&String> = names.iter().filter(|n| used.insert(n.as_str())).collect();
    let (shields, free): (Vec<&String>, Vec<&String>) = free.into_iter().partition(|n| core_kind(n) == Kind::Shield);
    // What each end has to offer; a strip that gets new terminals has one for every core.
    let mut spots = [0, 1].map(|k| match terminals {
        _ if !tags.iter().any(|t| t == strips[k]) => Some(free_points(prj, conns, strips[k])),
        Use::Free => Some(free_terminals(prj, strips[k], bottom[k])),
        Use::New => None,
    });
    let (mut cores, mut without) = (Vec::new(), Vec::new());
    for n in free {
        let pe = core_kind(n) == Kind::Protective;
        let found = [0, 1].map(|k| spots[k].as_ref().map(|list| list.iter().position(|s| s.pe == pe)));
        if found.contains(&Some(None)) {
            without.push(n.clone());
            continue;
        }
        let taken = [0, 1].map(|k| Some(spots[k].as_mut()?.remove(found[k]??)));
        cores.push(SpareCore { core: n.clone(), pe, at: [0, 1].map(|k| taken[k].as_ref().map(|s| s.at)), terminals: taken.map(|s| s.map(|s| s.name).unwrap_or_default()) });
    }
    for k in (0..2).filter(|&k| spots[k].is_none()) {
        let numbers = next_numbers(prj, strips[k], cores.len());
        for (c, number) in cores.iter_mut().zip(numbers) {
            c.terminals[k] = number;
        }
    }
    Ok(Plan { strips: strips.map(String::from), bottom, cores, shields: shields.into_iter().cloned().collect(), without })
}

/// The pairs of strips the cable `tag` connects, each once, with whether it is on the bottom side of their
/// terminals: by its drawn connections `on`, then by its cores on terminals that are on no page yet.
fn between(prj: &Project, on: &[Connection], tag: &str) -> Vec<([String; 2], [bool; 2])> {
    let below = |s: &SymbolInst, pin: usize| prj.symbol(&s.sym).is_some_and(|d| d.side_pins(true).contains(&pin));
    let end = |s: &SymbolInst, pin: usize| (!s.tag.is_empty() && strips::is_terminal(prj, s)).then(|| (s.tag.clone(), below(s, pin)));
    let drawn = on.iter().map(|c| [c.a, c.b].map(|at| end(&prj.pages[at.page].symbols[at.sym], at.pin)));
    let off = line::unplaced(prj);
    let off = oriented(prj, &off, tag, on).into_iter().map(|(u, turned)| {
        let [a, b] = u.ends.map(|(id, pin)| find(prj, id).and_then(|s| end(s, pin)));
        if turned { [b, a] } else { [a, b] }
    });
    let mut out: Vec<([String; 2], [bool; 2])> = Vec::new();
    for (a, b) in drawn.chain(off).filter_map(|[a, b]| Some((a?, b?))) {
        let known = |k: &([String; 2], [bool; 2])| (k.0[0] == a.0 && k.0[1] == b.0) || (k.0[0] == b.0 && k.0[1] == a.0);
        if !out.iter().any(known) {
            out.push(([a.0, b.0], [a.1, b.1]));
        }
    }
    out
}

/// The symbol `id`, on a page or on none.
fn find(prj: &Project, id: u64) -> Option<&SymbolInst> {
    prj.unplaced_functions().chain(prj.pages.iter().flat_map(|pg| &pg.symbols)).find(|s| s.id == id)
}

/// The connection points the cores of all cables are on.
fn carried(prj: &Project) -> HashSet<(u64, usize)> {
    prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).flat_map(|k| k.ends()).collect()
}

/// The terminals of `strip` on no page that no core and no jumper connects, in strip order, with their connection
/// point on the side of the cable (`bottom`).
fn free_terminals(prj: &Project, strip: &str, bottom: bool) -> Vec<Spot> {
    let mut taken: HashSet<u64> = carried(prj).into_iter().map(|e| e.0).collect();
    taken.extend(prj.strips.get(strip).iter().flat_map(|d| &d.links).flat_map(|l| [l.a.symbol, l.b.symbol]));
    strips::unplaced_terminals(prj, strip).into_iter().filter(|t| !taken.contains(&t.id)).map(|t| {
        let s = strips::symbol_of(prj, &t);
        Spot { at: (t.id, side_pin(prj, s, bottom)), pe: strips::is_pe_symbol(prj, &s.sym), name: t.label }
    }).collect()
}

/// The first connection point of the terminal `s` on a side.
fn side_pin(prj: &Project, s: &SymbolInst, bottom: bool) -> usize {
    prj.symbol(&s.sym).and_then(|d| d.side_pins(bottom).first().copied()).unwrap_or(0)
}

/// The functions of the device `tag`: those on the analysed pages, then those on no page yet.
fn functions<'a>(prj: &'a Project, tag: &'a str) -> impl Iterator<Item = (Option<&'a Page>, &'a SymbolInst)> {
    let placed = prj.pages.iter().filter(|pg| prj.analysed(pg)).flat_map(|pg| pg.symbols.iter().map(move |s| (Some(pg), s)));
    placed.chain(prj.unplaced_functions().map(|s| (None, s))).filter(move |(_, s)| s.tag == tag && !tag.is_empty())
}

/// The connection points of `s` that have a designation; a drawn frame or a sign has none.
fn points(prj: &Project, s: &SymbolInst) -> Vec<usize> {
    let count = prj.symbol(&s.sym).map_or(0, |d| d.pins.len());
    (0..count).filter(|&i| s.pins.get(i).is_some_and(|l| !l.is_empty())).collect()
}

fn has_points(prj: &Project, tag: &str) -> bool {
    functions(prj, tag).any(|(_, s)| !points(prj, s).is_empty())
}

/// The connection points of the device `tag` that nothing connects, neither a wire nor a core, in the order of the
/// drawing and of its symbols.
fn free_points(prj: &Project, conns: &[Connection], tag: &str) -> Vec<Spot> {
    let mut taken = carried(prj);
    taken.extend(conns.iter().flat_map(|c| [c.a, c.b]).map(|at| (prj.pages[at.page].symbols[at.sym].id, at.pin)));
    let mut all: Vec<Spot> = Vec::new();
    // A point shown twice, in the schematic and in an overview, is one: used in one place it is in use.
    let mut used: HashSet<&str> = HashSet::new();
    for (page, s) in functions(prj, tag) {
        let Some(def) = prj.symbol(&s.sym) else { continue };
        for pin in points(prj, s) {
            // A wire that leads nowhere yet is no connection, but the point is in use.
            let at = def.pin_world(pin, s.pos, s.rot, s.mirror).key();
            let wired = page.is_some_and(|pg| pg.wires.iter().any(|w| w.a.key() == at || w.b.key() == at));
            if wired || taken.contains(&(s.id, pin)) {
                used.insert(&s.pins[pin]);
            } else if !all.iter().any(|o| o.name == s.pins[pin]) {
                all.push(Spot { at: (s.id, pin), pe: s.pins[pin] == "PE", name: s.pins[pin].clone() });
            }
        }
    }
    all.retain(|s| !used.contains(s.name.as_str()));
    all
}

/// The `count` designations after the highest number of `strip`.
fn next_numbers(prj: &Project, strip: &str, count: usize) -> Vec<String> {
    let taken: BTreeSet<String> = strips::all_terminals(prj, strip).into_iter().map(|t| t.label).collect();
    let number = |l: &String| l[..l.find(|c: char| !c.is_ascii_digit()).unwrap_or(l.len())].parse::<u32>().ok();
    let last = taken.iter().filter_map(number).max().unwrap_or(0);
    (u64::from(last) + 1..).map(|n| n.to_string()).filter(|n| !taken.contains(n)).take(count).collect()
}

/// Makes the terminals of `plan` that are new and puts the cores of the cable `tag` between them.
pub fn apply(prj: &mut Project, tag: &str, plan: &Plan) -> Result<(), String> {
    if plan.cores.is_empty() {
        return Ok(());
    }
    // The connection point of each core at both ends: the one there is, or that of its new terminal.
    let mut ends: [Vec<(u64, usize)>; 2] = [0, 1].map(|k| plan.cores.iter().filter_map(|c| c.at[k]).collect());
    for k in (0..2).filter(|&k| plan.cores[0].at[k].is_none()) {
        let strip = &plan.strips[k];
        let new: Vec<(String, bool)> = plan.cores.iter().map(|c| (c.terminals[k].clone(), c.pe)).collect();
        let ids = panel::refitting(prj, strip, |prj| terminal_gen::append(prj, strip, &new))?;
        ends[k] = ids.into_iter().map(|id| (id, prj.unplaced_functions().find(|s| s.id == id).map_or(0, |s| side_pin(prj, s, plan.bottom[k])))).collect();
    }
    let index = prj.cables.iter().position(|c| c.tag == tag).ok_or_else(|| tr_fmt!("No cable {}", tag))?;
    for (i, c) in plan.cores.iter().enumerate() {
        let id = if prj.cables[index].core_row(&c.core).is_some() { 0 } else { prj.new_id() };
        if let Some(row) = prj.cables[index].core_row_mut(&c.core, || id) {
            row.connection = Some(ConnectionKey::new(ends[0][i], ends[1][i]));
        }
    }
    Ok(())
}

/// The cores of the cable `tag` out of `unplaced`, each with whether its ends are to be exchanged to run from the
/// source of the cable to its target. `on`: its drawn connections ([`cable_ends::connections_of`]); without one the
/// rules of the project ([`cable_ends::turned`]) say it for the first core, as they will once it is drawn.
fn oriented<'a>(prj: &Project, unplaced: &'a [line::Unplaced], tag: &str, on: &[Connection]) -> Vec<(&'a line::Unplaced, bool)> {
    let device = |at: PinRef| prj.pages[at.page].symbols[at.sym].tag.as_str();
    let own: Vec<&line::Unplaced> = unplaced.iter().filter(|u| u.cable == tag).collect();
    let by_rules = || {
        let u = own.first()?;
        let pair = [find(prj, u.ends[0].0)?, find(prj, u.ends[1].0)?];
        let turned = cable_ends::turned(prj, pair) != prj.cable(tag).is_some_and(|c| c.exchange_ends);
        let [a, b] = [u.tags[0].as_str(), u.tags[1].as_str()];
        Some(if turned { [b, a] } else { [a, b] })
    };
    let ends = on.first().map(|c| [device(c.a), device(c.b)]).or_else(by_rules);
    own.into_iter().map(|u| (u, ends.is_some_and(|[a, b]| u.tags[1] == a || u.tags[0] == b))).collect()
}

/// The ends of the cores of the cable `tag` on terminals that are on no page yet, by core, from the
/// source of the cable to its target. `on`: its drawn connections ([`cable_ends::connections_of`]).
pub fn ends_of(prj: &Project, unplaced: &[line::Unplaced], tag: &str, on: &[Connection]) -> Vec<(String, [String; 2])> {
    oriented(prj, unplaced, tag, on).into_iter().map(|(u, turned)| {
        let [a, b] = u.names.clone();
        (u.core.clone(), if turned { [b, a] } else { [a, b] })
    }).collect()
}

/// The strips at the source and at the target of the cable `tag` by its cores on terminals that are on no page
/// yet, for a cable without a drawn connection.
pub fn devices(prj: &Project, unplaced: &[line::Unplaced], tag: &str) -> [Vec<String>; 2] {
    let mut out: [Vec<String>; 2] = Default::default();
    for (u, turned) in oriented(prj, unplaced, tag, &[]) {
        for k in [0, 1] {
            let strip = cable_ends::target(prj, &u.tags[if turned { 1 - k } else { k }]);
            if !out[k].iter().any(|t| t == strip) {
                out[k].push(strip.to_string());
            }
        }
    }
    out
}
