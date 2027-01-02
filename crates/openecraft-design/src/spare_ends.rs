//! The free cores of a cable between two terminal strips on spare terminals (roadmap F09.3): each core
//! gets a terminal on both strips, on no page yet ([`Project::unplaced_functions`]), and its row carries
//! the connection between them. Placed later, the terminals keep their ids and so the core its connection.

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
}

/// The plan for the cable `tag`, or why it has none. `conns`: the connections of the project.
pub fn plan(prj: &Project, conns: &[Connection], tag: &str) -> Result<Plan, String> {
    let cable = prj.cable(tag).ok_or_else(|| tr_fmt!("No cable {}", tag))?;
    if cable.media.is_fluid() {
        return Err(tr_fmt!("Line {} carries hoses, not connections", tag));
    }
    let on = cable_ends::connections_of(prj, conns, tag);
    let symbol = |at: PinRef| &prj.pages[at.page].symbols[at.sym];
    let strip = |at: PinRef| Some(symbol(at)).filter(|s| !s.tag.is_empty() && strips::is_terminal(prj, s)).map(|s| s.tag.as_str());
    let mut between: Vec<([&str; 2], &Connection)> = Vec::new();
    for (pair, c) in on.iter().filter_map(|c| Some(([strip(c.a)?, strip(c.b)?], c))) {
        if !between.iter().any(|b| b.0 == pair) {
            between.push((pair, c));
        }
    }
    let [(strips, first)] = between[..] else {
        return Err(if between.is_empty() {
            tr_fmt!("{}: no core connects two terminal strips yet; draw one connection of the cable first", tag)
        } else {
            tr_fmt!("{}: its cores run between several pairs of terminal strips", tag)
        });
    };
    if strips[0] == strips[1] {
        return Err(tr_fmt!("{}: both ends are on the strip {}", tag, strips[0]));
    }
    // The new terminals have their sides as the strip says: where the drawn one is swapped, they take the other side.
    let below = |at: PinRef| prj.symbol(&symbol(at).sym).is_some_and(|d| d.side_pins(true).contains(&at.pin)) != symbol(at).sides_swapped;
    let mut used: HashSet<&str> = on.iter().map(|c| c.core.as_str()).collect();
    used.extend(cable.core_rows.iter().filter(|r| r.connection.is_some()).map(|r| r.name.as_str()));
    let names = cable.core_list();
    let free: Vec<&String> = names.iter().filter(|n| used.insert(n.as_str())).collect();
    let (shields, free): (Vec<&String>, Vec<&String>) = free.into_iter().partition(|n| core_kind(n) == Kind::Shield);
    let numbers = strips.map(|s| next_numbers(prj, s, free.len()));
    let cores = free.iter().enumerate().map(|(i, n)| SpareCore { core: n.to_string(), pe: core_kind(n) == Kind::Protective, terminals: [0, 1].map(|k| numbers[k][i].clone()) }).collect();
    Ok(Plan { strips: strips.map(String::from), bottom: [below(first.a), below(first.b)], cores, shields: shields.into_iter().cloned().collect() })
}

/// The `count` designations after the highest number of `strip`.
fn next_numbers(prj: &Project, strip: &str, count: usize) -> Vec<String> {
    let taken: BTreeSet<String> = strips::all_terminals(prj, strip).into_iter().map(|t| t.label).collect();
    let number = |l: &String| l[..l.find(|c: char| !c.is_ascii_digit()).unwrap_or(l.len())].parse::<u32>().ok();
    let last = taken.iter().filter_map(number).max().unwrap_or(0);
    (u64::from(last) + 1..).map(|n| n.to_string()).filter(|n| !taken.contains(n)).take(count).collect()
}

/// Makes the terminals of `plan` and puts the cores of the cable `tag` between them.
pub fn apply(prj: &mut Project, tag: &str, plan: &Plan) -> Result<(), String> {
    let mut ends: [Vec<(u64, usize)>; 2] = Default::default();
    for (k, strip) in plan.strips.iter().enumerate() {
        let new: Vec<(String, bool)> = plan.cores.iter().map(|c| (c.terminals[k].clone(), c.pe)).collect();
        let ids = panel::refitting(prj, strip, |prj| terminal_gen::append(prj, strip, &new))?;
        let pin = |pe: bool| prj.symbol(if pe { strips::PE_SYMBOL } else { "term" }).and_then(|d| d.side_pins(plan.bottom[k]).first().copied()).unwrap_or(0);
        ends[k] = ids.into_iter().zip(&plan.cores).map(|(id, c)| (id, pin(c.pe))).collect();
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

/// The ends of the cores of the cable `tag` on terminals that are on no page yet, by core, from the
/// source of the cable to its target. `on`: its drawn connections ([`cable_ends::connections_of`]).
pub fn ends_of(prj: &Project, unplaced: &[line::Unplaced], tag: &str, on: &[Connection]) -> Vec<(String, [String; 2])> {
    let device = |at: PinRef| prj.pages[at.page].symbols[at.sym].tag.as_str();
    let turned = |u: &line::Unplaced| on.first().is_some_and(|c| u.tags[1] == device(c.a) || u.tags[0] == device(c.b));
    unplaced.iter().filter(|u| u.cable == tag).map(|u| {
        let [a, b] = u.names.clone();
        (u.core.clone(), if turned(u) { [b, a] } else { [a, b] })
    }).collect()
}
