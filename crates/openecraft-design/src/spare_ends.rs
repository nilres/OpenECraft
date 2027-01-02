//! The free cores of a cable between two terminal strips on spare terminals (roadmap F09.3): each core
//! gets a terminal on both strips, on no page yet ([`Project::unplaced_functions`]), and its row carries
//! the connection between them. Or the core goes on terminals of the strips that are free already. Placed later,
//! the terminals keep their ids and so the core its connection.

use crate::core_rules::{core_kind, Kind};
use crate::model::connection::ConnectionKey;
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::strips::{self, Terminal};
use crate::{line, panel, terminal_gen};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeSet, HashSet};

/// A free core and the terminals it gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpareCore {
    pub core: String,
    pub pe: bool,
    /// The designations of its terminals on [`Plan::strips`].
    pub terminals: [String; 2],
    /// The terminals by symbol id where they exist already ([`Use::Free`]).
    ids: Option<[u64; 2]>,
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
    /// The strips at the source and at the target of the cable.
    pub strips: [String; 2],
    /// Whether the cable lands on the bottom side of the terminals of each strip.
    bottom: [bool; 2],
    pub cores: Vec<SpareCore>,
    /// Free shield cores: there is no shield terminal, so they stay free.
    pub shields: Vec<String>,
    /// Cores for which a strip has no free terminal of their kind ([`Use::Free`]).
    pub without: Vec<String>,
}

/// The plan for the cable `tag`, or why it has none. `conns`: the connections of the project.
/// `strips`: from which strip to which it goes, for a cable that is not on two strips yet or on more than two;
/// otherwise its connections say so.
pub fn plan(prj: &Project, conns: &[Connection], tag: &str, strips: Option<[&str; 2]>, terminals: Use) -> Result<Plan, String> {
    let cable = prj.cable(tag).ok_or_else(|| tr_fmt!("No cable {}", tag))?;
    if cable.media.is_fluid() {
        return Err(tr_fmt!("Line {} carries hoses, not connections", tag));
    }
    let on = line::cable_connections(prj, conns, tag);
    let known = between(prj, &on, tag);
    let same = |a: &[String; 2], b: [&str; 2]| a[0] == b[0] && a[1] == b[1];
    let (strips, bottom) = match (strips, &known[..]) {
        (Some(pair), _) => {
            if let Some(missing) = pair.iter().find(|s| !strips::strip_tags(prj).iter().any(|t| t == *s)) {
                return Err(tr_fmt!("No terminal strip {}", missing));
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
    let mut without = Vec::new();
    let cores = match terminals {
        Use::New => {
            let numbers = strips.map(|s| next_numbers(prj, s, free.len()));
            free.iter().enumerate().map(|(i, n)| SpareCore { core: n.to_string(), pe: core_kind(n) == Kind::Protective, terminals: [0, 1].map(|k| numbers[k][i].clone()), ids: None }).collect()
        }
        Use::Free => {
            let [mut one, mut other] = strips.map(|s| free_terminals(prj, s));
            let mut cores = Vec::new();
            for n in free {
                let pe = core_kind(n) == Kind::Protective;
                let at = |list: &[(Terminal, bool)]| list.iter().position(|t| t.1 == pe);
                let (Some(i), Some(j)) = (at(&one), at(&other)) else {
                    without.push(n.clone());
                    continue;
                };
                let (a, b) = (one.remove(i).0, other.remove(j).0);
                cores.push(SpareCore { core: n.clone(), pe, terminals: [a.label, b.label], ids: Some([a.id, b.id]) });
            }
            cores
        }
    };
    Ok(Plan { strips: strips.map(String::from), bottom, cores, shields: shields.into_iter().cloned().collect(), without })
}

/// The pairs of strips the cable `tag` connects, each once, with whether it is on the bottom side of their
/// terminals: by its drawn connections `on`, then by its cores on terminals that are on no page yet.
fn between(prj: &Project, on: &[Connection], tag: &str) -> Vec<([String; 2], [bool; 2])> {
    let below = |s: &SymbolInst, pin: usize| prj.symbol(&s.sym).is_some_and(|d| d.side_pins(true).contains(&pin));
    let end = |s: &SymbolInst, pin: usize| (!s.tag.is_empty() && strips::is_terminal(prj, s)).then(|| (s.tag.clone(), below(s, pin)));
    let drawn = on.iter().map(|c| [c.a, c.b].map(|at| end(&prj.pages[at.page].symbols[at.sym], at.pin)));
    let find = |id: u64| prj.unplaced_functions().chain(prj.pages.iter().flat_map(|pg| &pg.symbols)).find(|s| s.id == id);
    let off = line::unplaced(prj);
    let off = oriented(prj, &off, tag, on).into_iter().map(|(u, turned)| {
        let [a, b] = u.ends.map(|(id, pin)| find(id).and_then(|s| end(s, pin)));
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

/// The terminals of `strip` on no page that no core and no jumper connects, in strip order, each with
/// whether it is a protective earth terminal.
fn free_terminals(prj: &Project, strip: &str) -> Vec<(Terminal, bool)> {
    let mut taken: HashSet<u64> = prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).flat_map(|k| k.ends()).map(|e| e.0).collect();
    taken.extend(prj.strips.get(strip).iter().flat_map(|d| &d.links).flat_map(|l| [l.a.symbol, l.b.symbol]));
    strips::unplaced_terminals(prj, strip).into_iter().filter(|t| !taken.contains(&t.id)).map(|t| {
        let pe = strips::is_pe_symbol(prj, &strips::symbol_of(prj, &t).sym);
        (t, pe)
    }).collect()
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
    // The terminals of each core on both strips: those there are, or new ones.
    let mut ids: [Vec<u64>; 2] = [0, 1].map(|k| plan.cores.iter().filter_map(|c| Some(c.ids?[k])).collect());
    if ids[0].is_empty() {
        for (k, strip) in plan.strips.iter().enumerate() {
            let new: Vec<(String, bool)> = plan.cores.iter().map(|c| (c.terminals[k].clone(), c.pe)).collect();
            ids[k] = panel::refitting(prj, strip, |prj| terminal_gen::append(prj, strip, &new))?;
        }
    }
    let ends = [0, 1].map(|k| ids[k].iter().map(|&id| {
        let sym = prj.unplaced_functions().find(|s| s.id == id).and_then(|s| prj.symbol(&s.sym));
        (id, sym.and_then(|d| d.side_pins(plan.bottom[k]).first().copied()).unwrap_or(0))
    }).collect::<Vec<_>>());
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
/// source of the cable to its target. `on`: its drawn connections ([`line::cable_connections`]); without one the
/// first core says which strip the source is.
fn oriented<'a>(prj: &Project, unplaced: &'a [line::Unplaced], tag: &str, on: &[Connection]) -> Vec<(&'a line::Unplaced, bool)> {
    let device = |at: PinRef| prj.pages[at.page].symbols[at.sym].tag.as_str();
    let own: Vec<&line::Unplaced> = unplaced.iter().filter(|u| u.cable == tag).collect();
    let first = own.first().map(|u| [u.tags[0].as_str(), u.tags[1].as_str()]);
    let ends = on.first().map(|c| [device(c.a), device(c.b)]).or(first);
    own.into_iter().map(|u| (u, ends.is_some_and(|[a, b]| u.tags[1] == a || u.tags[0] == b))).collect()
}

/// The ends of the cores of the cable `tag` on terminals that are on no page yet, by core, from the
/// source of the cable to its target. `on`: its drawn connections ([`line::cable_connections`]).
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
            let strip = &u.tags[if turned { 1 - k } else { k }];
            if !out[k].contains(strip) {
                out[k].push(strip.clone());
            }
        }
    }
    out
}
