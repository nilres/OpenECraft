//! Connection tracking: the connections of a project in the order a hand follows them, from device to device through
//! terminals, splices, busbars, coupled plugs, poles and contacts, whether they are open or closed.

use crate::functions;
use crate::model::{plugs, Project, SymbolInst};
use crate::netlist::{Connection, Netlist, PinRef};
use crate::potentials::potential_partner;
use crate::parts::FnKind;
use crate::symbols::{ContactKind, Func};
use std::collections::{HashMap, HashSet, VecDeque};

/// A connection on the way: from `from` to `to`, which may be against its own direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Index of the connection.
    pub connection: usize,
    pub from: PinRef,
    pub to: PinRef,
}

/// The places the way goes on at: the connection points of one terminal, of a pin of coupled plugs, or of one pole.
struct Places {
    parent: Vec<usize>,
    of: HashMap<PinRef, usize>,
}

impl Places {
    fn at(&mut self, pin: PinRef) -> usize {
        let i = *self.of.entry(pin).or_insert_with(|| {
            self.parent.push(self.parent.len());
            self.parent.len() - 1
        });
        self.root(i)
    }

    fn root(&self, mut i: usize) -> usize {
        while self.parent[i] != i {
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: PinRef, b: PinRef) {
        let (a, b) = (self.at(a), self.at(b));
        self.parent[a] = b;
    }
}

/// What a terminal or a plug pin is, on whichever symbol it is drawn.
fn feedthrough(prj: &Project, mates: &[(String, String)], pin: PinRef) -> Option<(String, String)> {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    match prj.symbol(&s.sym)?.func {
        Func::Terminal => Some((s.tag.clone(), prj.terminal_key(s))),
        Func::Plug(_) => {
            let tag = mates.iter().find(|(_, b)| *b == s.tag).map_or(&s.tag, |(a, _)| a);
            Some((tag.clone(), s.label.clone()))
        }
        _ => None,
    }
}

/// The splice, line connector or busbar `pin` is a point of; the netlist tells which of its points are joined.
fn joint(prj: &Project, pin: PinRef) -> Option<(String, String)> {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    match prj.symbol(&s.sym)?.func {
        Func::Splice => Some((s.tag.clone(), format!("\0{}", s.id))),
        // Drawn in several places, one conductor.
        Func::Busbar if !s.tag.is_empty() => Some((s.tag.clone(), "\0bar".into())),
        _ => None,
    }
}

/// The connection points the way goes on at behind `pin` of the function `s`: the pole that passes the potential on,
/// else the other side of a contact, open or closed (relays, buttons, switches and sensors of two wires).
pub(crate) fn through(prj: &Project, s: &SymbolInst, pin: usize) -> Vec<usize> {
    if let Some(other) = potential_partner(prj, s, pin) {
        return vec![other];
    }
    let Some(def) = prj.symbol(&s.sym) else { return Vec::new() };
    let of_hand = |k: FnKind| matches!(k, FnKind::PushbuttonNo | FnKind::PushbuttonNc | FnKind::SwitchNo | FnKind::SwitchNc | FnKind::Changeover | FnKind::Sensor | FnKind::SensorNc);
    let changeover = s.func(&def) == Func::Aux(ContactKind::Changeover) || functions::of_symbol(prj, s).is_some_and(|d| d.kind == FnKind::Changeover);
    let contact = matches!(s.func(&def), Func::Aux(_)) || functions::of_symbol(prj, s).is_some_and(|d| of_hand(d.kind));
    match def.pins.len() {
        2 if contact => vec![1 - pin],
        3 if changeover => (0..3).filter(|&p| p != pin).collect(),
        _ => Vec::new(),
    }
}

/// The connection points each terminal and plug pin joins, by every one of them that a connection ends at.
pub(crate) fn feedthroughs(prj: &Project, nl: &Netlist, connections: &[Connection]) -> HashMap<PinRef, Vec<PinRef>> {
    let mates = plugs::coupled(prj);
    let mut same: HashMap<(String, String, Option<usize>), Vec<PinRef>> = HashMap::new();
    let mut seen = HashSet::new();
    for pin in connections.iter().flat_map(|c| [c.a, c.b]).filter(|p| seen.insert(*p)) {
        if let Some((tag, name)) = feedthrough(prj, &mates, pin) {
            let s = &prj.pages[pin.page].symbols[pin.sym];
            same.entry((tag, name, nl.pin_net.get(&(s.id, pin.pin)).copied())).or_default().push(pin);
        }
    }
    same.into_values().flat_map(|all| all.iter().map(|p| (*p, all.clone())).collect::<Vec<_>>()).collect()
}

/// The ways through the project, each from its first connection to the last. Every connection is on one of them,
/// once: where a way branches, the first branch goes on and each further one is a way of its own from there; a loop
/// ends where it closes. `nl` has the terminals bridged, `connections` are those made from it.
pub fn tracks(prj: &Project, nl: &Netlist, connections: &[Connection]) -> Vec<Vec<Step>> {
    let mates = plugs::coupled(prj);
    let mut places = Places { parent: Vec::new(), of: HashMap::new() };
    let mut same: HashMap<(String, String, Option<usize>), PinRef> = HashMap::new();
    for pin in connections.iter().flat_map(|c| [c.a, c.b]) {
        places.at(pin);
        let s = &prj.pages[pin.page].symbols[pin.sym];
        if let Some((tag, name)) = feedthrough(prj, &mates, pin).or_else(|| joint(prj, pin)) {
            // Only what the netlist joins: two terminals of one designation are none otherwise.
            let first = *same.entry((tag, name, nl.pin_net.get(&(s.id, pin.pin)).copied())).or_insert(pin);
            places.join(first, pin);
        } else {
            for other in through(prj, s, pin.pin) {
                places.join(pin, PinRef { pin: other, ..pin });
            }
        }
    }
    let ends: Vec<(usize, usize)> = connections.iter().map(|c| (places.at(c.a), places.at(c.b))).collect();
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &(a, b)) in ends.iter().enumerate() {
        at.entry(a).or_default().push(i);
        if a != b {
            at.entry(b).or_default().push(i);
        }
    }
    let targets: HashSet<usize> = ends.iter().map(|e| e.1).collect();
    let mut left = vec![true; connections.len()];
    let mut out = Vec::new();
    // First from where connections only leave, then what is left: loops, and runs that meet.
    let sources = ends.iter().map(|e| e.0).filter(|a| !targets.contains(a));
    let starts: Vec<usize> = sources.chain(ends.iter().map(|e| e.0)).collect();
    for start in starts {
        let mut from = VecDeque::from([start]);
        while let Some(&place) = from.front() {
            let track = walk(place, connections, &ends, &at, &mut left);
            if track.is_empty() {
                from.pop_front();
                continue;
            }
            // Its branches, in the order of the way.
            from.extend(track.iter().map(|s| places.at(s.to)));
            out.push(track);
        }
    }
    out
}

/// The way from `place` over the connections not used yet, those that leave a place in their own direction first.
fn walk(mut place: usize, connections: &[Connection], ends: &[(usize, usize)], at: &HashMap<usize, Vec<usize>>, left: &mut [bool]) -> Vec<Step> {
    let mut track = Vec::new();
    let mut seen = HashSet::from([place]);
    loop {
        let here = at.get(&place).map(Vec::as_slice).unwrap_or_default();
        let next = here.iter().copied().filter(|&i| left[i]).min_by_key(|&i| ends[i].0 != place);
        let Some(i) = next else { return track };
        left[i] = false;
        let c = &connections[i];
        let along = ends[i].0 == place;
        let (from, to) = if along { (c.a, c.b) } else { (c.b, c.a) };
        track.push(Step { connection: i, from, to });
        place = if along { ends[i].1 } else { ends[i].0 };
        if !seen.insert(place) {
            return track;
        }
    }
}
