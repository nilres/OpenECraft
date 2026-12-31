//! Source and target of a cable (roadmap F09.6): the rules of the project
//! ([`WireSettings::cable_ends`]) applied to the first connection of the cable, turned round
//! where the cable asks for it ([`Cable::exchange_ends`]). The connections keep their own
//! source ([`crate::netlist::ends`]); lists of a cable show them from its source to its target.

use crate::model::cable_ends::{EndBy, EndRule};
use crate::model::structure::Aspect;
use crate::model::*;
use crate::netlist::{pin_designation, Connection, PinRef};
use crate::structure::{letters_of, Dt};
use crate::symbols::Func;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

fn symbol(prj: &Project, at: PinRef) -> &SymbolInst {
    &prj.pages[at.page].symbols[at.sym]
}

/// The device a cable leads to at an end on the device `tag`: the outermost one it is nested in where the
/// project says so ([`WireSettings::superior_ends`]), else `tag`.
pub fn target<'t>(prj: &Project, tag: &'t str) -> &'t str {
    if !prj.wire_settings.superior_ends {
        return tag;
    }
    // The levels of a tag start at its first `-` ([`Dt::parse`]).
    let levels = tag.find('-').map_or(tag.len(), |i| i + 1);
    tag[levels..].find('-').map_or(tag, |i| &tag[..levels + i])
}

/// The end of `[a, b]` the rule finds, 0 or 1.
fn found(prj: &Project, rule: &EndRule, [a, b]: [&SymbolInst; 2]) -> Option<usize> {
    let one = |f: &dyn Fn(&SymbolInst) -> bool| match (f(a), f(b)) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    };
    let first = |o: Ordering| match o {
        Ordering::Less => Some(0),
        Ordering::Equal => None,
        Ordering::Greater => Some(1),
    };
    match rule.by {
        EndBy::Terminal => one(&|s| s.is_piece() || prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Terminal | Func::Plug(_)))),
        EndBy::Letters => one(&|s| letters_of(&Dt::parse(&s.tag).name).is_some_and(|l| rule.letters.split_whitespace().any(|r| r.eq_ignore_ascii_case(&l)))),
        // A device without a tag has no place among the others.
        EndBy::Structure | EndBy::Tag if a.tag.is_empty() || b.tag.is_empty() => None,
        EndBy::Structure => {
            let (x, y) = (Dt::parse(&a.tag), Dt::parse(&b.tag));
            let order = prj.structures.identifier_order();
            // An identifier only one of them has says nothing about their order.
            let both = Aspect::ALL.into_iter().filter(|k| !x.get(*k).is_empty() && !y.get(*k).is_empty());
            first(both.map(|k| order.cmp(k, x.get(k), y.get(k))).find(|o| o.is_ne()).unwrap_or(Ordering::Equal))
        }
        EndBy::Tag => first(natural_cmp(&a.tag, &b.tag)),
    }
}

/// `pair` with the end first that the rules make the source; as it is where no rule decides.
pub fn by_rules(prj: &Project, pair: [PinRef; 2]) -> [PinRef; 2] {
    if turned(prj, pair.map(|at| symbol(prj, at))) { [pair[1], pair[0]] } else { pair }
}

/// Whether the rules make the second of `pair` the source; the symbols need not be on a page.
pub fn turned(prj: &Project, pair: [&SymbolInst; 2]) -> bool {
    let decided = prj.wire_settings.cable_ends.0.iter().find_map(|r| Some((found(prj, r, pair)?, r.end)));
    matches!(decided, Some((0, ConnectionEnd::Target) | (1, ConnectionEnd::Source)))
}

/// The ends of the connection `c` of `cable`, the source first: by the rules, exchanged where the cable says so.
pub fn of_connection(prj: &Project, cable: Option<&Cable>, c: &Connection) -> [PinRef; 2] {
    let [a, b] = by_rules(prj, [c.a, c.b]);
    if cable.is_some_and(|c| c.exchange_ends) { [b, a] } else { [a, b] }
}

/// The connections of the cable `tag` out of `conns`, each from the source of the cable to its
/// target: `a` is the end at the source. A connection between other devices follows the rules by itself.
pub fn connections_of<'a>(prj: &Project, conns: impl IntoIterator<Item = &'a Connection>, tag: &str) -> Vec<Connection> {
    let mut list: Vec<Connection> = conns.into_iter().filter(|c| c.cable == tag).cloned().collect();
    orient(prj, prj.cable(tag), &mut list);
    list
}

/// Turns the connections `list` of the cable `cable` (none: one still to be made) as [`connections_of`] gives them.
pub fn orient(prj: &Project, cable: Option<&Cable>, list: &mut [Connection]) {
    let Some(first) = list.first() else { return };
    let device = |at: PinRef| target(prj, &symbol(prj, at).tag);
    let [source, target] = of_connection(prj, cable, first).map(device);
    for c in list {
        let (a, b) = (device(c.a), device(c.b));
        let [from, to] = if b == source || a == target {
            [c.b, c.a]
        } else if a == source || b == target {
            [c.a, c.b]
        } else {
            of_connection(prj, cable, c)
        };
        (c.a, c.b) = (from, to);
    }
}

/// The ends of cables as lists of a cable show them: the connection points of the cable, or for a
/// cable with [`Cable::connected_devices`] what is connected behind the plugs there.
pub struct Shown<'a> {
    prj: &'a Project,
    /// The cables that ask for the devices.
    cables: HashSet<&'a str>,
    /// The connections at each plug pin (page, symbol); empty where no cable asks for them.
    at: HashMap<(usize, usize), Vec<&'a Connection>>,
}

impl<'a> Shown<'a> {
    pub fn new(prj: &'a Project, conns: &'a [Connection]) -> Self {
        let mut at: HashMap<(usize, usize), Vec<&Connection>> = HashMap::new();
        let cables: HashSet<&str> = prj.cables.iter().filter(|c| c.connected_devices).map(|c| c.tag.as_str()).collect();
        if !cables.is_empty() {
            for c in conns {
                for end in [c.a, c.b].into_iter().filter(|e| is_plug(prj, *e)) {
                    at.entry((end.page, end.sym)).or_default().push(c);
                }
            }
        }
        Shown { prj, cables, at }
    }

    /// What stands for the end `end` of the cable `cable`: the devices behind the plug there, through further plugs, or
    /// `end` itself where none is connected. Another cable ends the way: what it leads to is its own end.
    pub fn end(&self, cable: &str, end: PinRef) -> Vec<PinRef> {
        if !self.cables.contains(cable) || !is_plug(self.prj, end) {
            return vec![end];
        }
        let (mut plugs, mut found) = (vec![(end.page, end.sym)], Vec::new());
        let mut next = 0;
        while let Some(&here) = plugs.get(next) {
            next += 1;
            for c in self.at.get(&here).into_iter().flatten().filter(|c| c.cable.is_empty()) {
                for far in [c.a, c.b].into_iter().filter(|e| (e.page, e.sym) != here) {
                    if is_plug(self.prj, far) {
                        if !plugs.contains(&(far.page, far.sym)) {
                            plugs.push((far.page, far.sym));
                        }
                    } else if !symbol(self.prj, far).tag.is_empty() && !found.contains(&far) {
                        found.push(far);
                    }
                }
            }
        }
        if found.is_empty() { vec![end] } else { found }
    }

    /// What stands for the connection point `at` in a list of the points on a net, for the symbols `own` (page,
    /// index): [`Shown::end`] where one of the cables ends there, never `own` themselves.
    pub fn on_net(&self, at: PinRef, own: &[(usize, usize)]) -> Vec<PinRef> {
        let cable = self.at.get(&(at.page, at.sym)).into_iter().flatten().find(|c| (c.a == at || c.b == at) && self.cables.contains(c.cable.as_str()));
        let mut list = cable.map_or_else(|| vec![at], |c| self.end(&c.cable, at));
        list.retain(|p| !own.contains(&(p.page, p.sym)));
        if list.is_empty() { vec![at] } else { list }
    }

    /// The designations of [`Shown::end`].
    pub fn designation(&self, cable: &str, end: PinRef) -> String {
        let list: Vec<String> = self.end(cable, end).into_iter().map(|at| pin_designation(self.prj, at)).collect();
        list.join(", ")
    }

    /// The devices at the source and at the target of `cable`, each once in the order of its
    /// connections ([`connections_of`]).
    pub fn devices(&self, cable: &str, oriented: &[Connection]) -> [Vec<String>; 2] {
        let list = |end: fn(&Connection) -> PinRef| {
            let mut v: Vec<String> = Vec::new();
            for at in oriented.iter().flat_map(|c| self.end(cable, end(c))) {
                let t = target(self.prj, &symbol(self.prj, at).tag);
                if !v.iter().any(|x| x == t) {
                    v.push(t.to_string());
                }
            }
            v
        };
        [list(|c| c.a), list(|c| c.b)]
    }
}

pub(crate) fn is_plug(prj: &Project, at: PinRef) -> bool {
    let s = symbol(prj, at);
    prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Plug(_)))
}
