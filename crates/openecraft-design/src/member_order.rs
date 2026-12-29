//! Moving marked terminals or pins together and sorting a strip or plug by a criterion (roadmap
//! F08.12). The levels of a terminal block, and the symbols of a pin, stay together. The order is
//! written as keys on the symbols ([`SymbolInst::sort_key`]): a move changes the keys of what
//! moved, a sort is applied once and gives all of them new ones.

use openecraft_base::enum_keys;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::member_numbers::{sequence, Sequence};
use crate::model::*;
use crate::netlist::Connection;
use crate::{plugs, strips};
use std::cmp::Ordering;

/// What a strip or plug is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    /// The designations; the order made by hand is forgotten, so that new ones take their place by
    /// designation too.
    #[default]
    Designation,
    /// The first number of the designations; those without one come last.
    Numeric,
    /// The designations character by character (`10` before `2`).
    Alphanumeric,
    /// Page by page, from left to right.
    Page,
    /// The external cables and the order of their cores.
    Cable,
    /// The jumpers: the terminals of a jumper side by side, at the place of its first one.
    Jumper,
}

impl SortBy {
    pub const ALL: [SortBy; 6] = [SortBy::Designation, SortBy::Numeric, SortBy::Alphanumeric, SortBy::Page, SortBy::Cable, SortBy::Jumper];
    /// Those of a plug, which has no jumpers.
    pub const PLUG: [SortBy; 5] = [SortBy::Designation, SortBy::Numeric, SortBy::Alphanumeric, SortBy::Page, SortBy::Cable];
    pub const KEYS: [&'static str; Self::ALL.len()] = enum_keys!(Self);

    pub const fn key(self) -> &'static str {
        match self {
            SortBy::Designation => "designation",
            SortBy::Numeric => "numeric",
            SortBy::Alphanumeric => "alphanumeric",
            SortBy::Page => "page",
            SortBy::Cable => "cable",
            SortBy::Jumper => "jumper",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            SortBy::Designation => tr_const!("By designation"),
            SortBy::Numeric => tr_const!("By number"),
            SortBy::Alphanumeric => tr_const!("Alphanumerically (10 before 2)"),
            SortBy::Page => tr_const!("Page by page"),
            SortBy::Cable => tr_const!("By external cables"),
            SortBy::Jumper => tr_const!("By jumpers"),
        })
    }
}

/// Where marked terminals or pins go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Together before the one with this id (`None`: to the end).
    Before(Option<u64>),
    /// Each this many places on (negative: towards the start), so that gaps between them stay;
    /// at the ends they close up.
    Steps(i32),
}

/// The members of a strip or plug in units that stay together, in order.
pub(crate) struct Members {
    /// Page, symbol and id of each member.
    all: Vec<(usize, usize, u64)>,
    pub units: Vec<Vec<usize>>,
}

impl Members {
    pub fn terminals(prj: &Project, list: &[strips::Terminal]) -> Members {
        let bases = strips::block_bases(prj, list);
        let units = (0..list.len()).filter(|&i| bases[i] == i).map(|b| (0..list.len()).filter(|&i| bases[i] == b).collect()).collect();
        Members { all: list.iter().map(|t| (t.page, t.sym, t.id)).collect(), units }
    }

    fn pins(list: &[plugs::Pin]) -> Members {
        let mut units: Vec<Vec<usize>> = Vec::new();
        for (i, p) in list.iter().enumerate() {
            match units.iter_mut().find(|u| list[u[0]].label == p.label) {
                Some(u) => u.push(i),
                None => units.push(vec![i]),
            }
        }
        Members { all: list.iter().map(|p| (p.page, p.sym, p.id)).collect(), units }
    }

    fn unit_of(&self, id: u64) -> Option<usize> {
        self.units.iter().position(|u| u.iter().any(|&i| self.all[i].2 == id))
    }

    /// The symbols in the unit order `order` and whether each one's unit is among `moved`.
    fn placed(&self, order: &[usize], moved: &[bool]) -> (Vec<(usize, usize)>, Vec<bool>) {
        order.iter().flat_map(|&u| self.units[u].iter().map(move |&i| (u, i))).map(|(u, i)| ((self.all[i].0, self.all[i].1), moved[u])).unzip()
    }
}

/// The order of units after the `marked` ones went to `target`; `before`: the unit it names.
fn moved(marked: &[bool], target: Move, before: Option<usize>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..marked.len()).collect();
    match target {
        Move::Before(_) => {
            // Before a marked one: before the next that stays.
            let at = before.and_then(|b| (b..marked.len()).find(|&u| !marked[u]));
            let split = at.unwrap_or(marked.len());
            let stay = |from: usize, to: usize| (from..to).filter(|&u| !marked[u]).collect::<Vec<_>>();
            order = [stay(0, split), (0..marked.len()).filter(|&u| marked[u]).collect(), stay(split, marked.len())].concat();
        }
        Move::Steps(steps) => {
            for _ in 0..steps.unsigned_abs().min(marked.len() as u32) {
                if steps < 0 {
                    (1..order.len()).for_each(|i| if marked[order[i]] && !marked[order[i - 1]] { order.swap(i, i - 1) });
                } else {
                    (1..order.len()).rev().for_each(|i| if marked[order[i - 1]] && !marked[order[i]] { order.swap(i, i - 1) });
                }
            }
        }
    }
    order
}

/// Moves the units of the marked `ids`; the symbols that changed their place get new keys.
fn move_members(prj: &mut Project, members: &Members, ids: &[u64], target: Move, missing: impl Fn(u64) -> String) -> Result<(), String> {
    let mut marked = vec![false; members.units.len()];
    for id in ids {
        marked[members.unit_of(*id).ok_or_else(|| missing(*id))?] = true;
    }
    let before = match target {
        Move::Before(Some(id)) => Some(members.unit_of(id).ok_or_else(|| missing(id))?),
        _ => None,
    };
    let order = moved(&marked, target, before);
    if !order.is_sorted() {
        let (places, moving) = members.placed(&order, &marked);
        strips::store_order(prj, &places, &moving);
    }
    Ok(())
}

/// Moves the terminals `ids` of `strip`, each with its whole block. Nothing is renumbered.
pub fn move_terminals(prj: &mut Project, strip: &str, ids: &[u64], target: Move) -> Result<(), String> {
    let members = Members::terminals(prj, &strips::all_terminals(prj, strip));
    move_members(prj, &members, ids, target, |id| tr_fmt!("No terminal {} on strip {}", id, strip))
}

/// Makes terminal `id` of `strip` the main terminal of the area it stands in, in place of the one the area has, which
/// becomes an ordinary terminal (roadmap F08.5). The area keeps its terminals and its part; the new main terminal goes to
/// its start, with its whole block. Refused, and nothing changes, where no main terminal can be replaced
/// ([`strips::areas::main_before`]).
pub fn assign_main(prj: &mut Project, strip: &str, id: u64) -> Result<(), String> {
    let main = strips::areas::main_before(prj, strip, id)?;
    if main == id {
        return Ok(());
    }
    move_terminals(prj, strip, &[id], Move::Before(Some(main)))?;
    strips::areas::hand_over(prj, strip, main, id)
}

/// Moves the pins of `plug` that the symbols `ids` are, each with all its symbols.
pub fn move_pins(prj: &mut Project, plug: &str, ids: &[u64], target: Move) -> Result<(), String> {
    let members = Members::pins(&plugs::pins(prj, plug));
    move_members(prj, &members, ids, target, |id| tr_fmt!("No pin {} on plug {}", id, plug))
}

/// The first number of a designation (without leading zeros, so that any length compares) and
/// whether it has none.
fn number(label: &str) -> (bool, usize, &str) {
    let from = label.find(|c: char| c.is_ascii_digit()).unwrap_or(label.len());
    let to = label[from..].find(|c: char| !c.is_ascii_digit()).map_or(label.len(), |n| from + n);
    let digits = label[from..to].trim_start_matches('0');
    (from == label.len(), digits.len(), digits)
}

/// The units of `members` sorted by `by`; `labels`: the designations of the members, `jumpers`:
/// the number of the jumper of each (0: none).
fn sorted(prj: &Project, conns: &[Connection], members: &Members, labels: &[&str], jumpers: &[u32], by: SortBy) -> Vec<usize> {
    let mut order: Vec<usize> = (0..members.units.len()).collect();
    let first = |u: usize| labels[members.units[u][0]];
    let by_place = |of: Sequence| {
        let places: Vec<(usize, usize, u8)> = members.all.iter().map(|m| (m.0, m.1, 1)).collect();
        let mut rank = vec![0; places.len()];
        sequence(prj, conns, &places, of).into_iter().enumerate().for_each(|(n, i)| rank[i] = n);
        members.units.iter().map(|u| u.iter().map(|&i| rank[i]).min().unwrap_or_default()).collect::<Vec<_>>()
    };
    let compare: Box<dyn Fn(usize, usize) -> Ordering> = match by {
        SortBy::Designation => Box::new(|a, b| natural_cmp(first(a), first(b))),
        SortBy::Numeric => Box::new(|a, b| number(first(a)).cmp(&number(first(b))).then_with(|| natural_cmp(first(a), first(b)))),
        SortBy::Alphanumeric => Box::new(|a, b| first(a).cmp(first(b))),
        SortBy::Page | SortBy::Cable => {
            let rank = by_place(if by == SortBy::Page { Sequence::Page } else { Sequence::Cable });
            Box::new(move |a, b| rank[a].cmp(&rank[b]))
        }
        SortBy::Jumper => {
            // Units that share a jumper, also over a further one, are one group.
            let mut group: Vec<usize> = (0..members.units.len()).collect();
            let of = |u: usize| members.units[u].iter().map(|&i| jumpers[i]).filter(|j| *j > 0);
            for u in 0..group.len() {
                for j in of(u) {
                    for v in 0..u {
                        if group[v] != group[u] && of(v).any(|k| k == j) {
                            let (a, b) = (group[u].min(group[v]), group[u].max(group[v]));
                            group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
                        }
                    }
                }
            }
            Box::new(move |a, b| group[a].cmp(&group[b]))
        }
    };
    order.sort_by(|&a, &b| compare(a, b));
    order
}

/// Gives the symbols in the unit order `order` new keys.
fn store(prj: &mut Project, members: &Members, order: &[usize]) {
    let (places, _) = members.placed(order, &vec![true; members.units.len()]);
    for ((page, sym), key) in places.iter().zip(openecraft_model::sort_key::spread(places.len())) {
        strips::symbol_at_mut(prj, *page, *sym).sort_key = key;
    }
}

/// Sorts `strip` by `by`, blocks as a whole by their bottom terminal, or for a place or cable by
/// the first of their terminals.
pub fn sort_strip(prj: &mut Project, conns: &[Connection], strip: &str, by: SortBy) {
    if by == SortBy::Designation {
        return strips::set_order(prj, strip, &[]);
    }
    let list = strips::all_terminals(prj, strip);
    let members = Members::terminals(prj, &list);
    let numbers = strips::jumper_numbers(prj, strip);
    let jumpers: Vec<u32> = list.iter().map(|t| numbers.get(&t.key).copied().unwrap_or_default()).collect();
    let labels: Vec<&str> = list.iter().map(|t| t.label.as_str()).collect();
    let order = sorted(prj, conns, &members, &labels, &jumpers, by);
    store(prj, &members, &order);
}

/// Sorts the pins of `plug` by `by` ([`SortBy::PLUG`]).
pub fn sort_plug(prj: &mut Project, conns: &[Connection], plug: &str, by: SortBy) {
    if by == SortBy::Designation {
        return plugs::sort(prj, plug);
    }
    let list = plugs::pins(prj, plug);
    let members = Members::pins(&list);
    let labels: Vec<&str> = list.iter().map(|p| p.label.as_str()).collect();
    let order = sorted(prj, conns, &members, &labels, &vec![0; list.len()], by);
    store(prj, &members, &order);
}

#[cfg(test)]
mod tests;
