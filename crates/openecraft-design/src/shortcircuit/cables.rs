//! The cables between a protective device, the ends of its circuit and the devices downstream: which
//! of them lie in series ([`crate::beyond`]). Where the drawing does not tell the order (cables in
//! parallel or in a ring, a cable no wire is drawn for beside others), it is not known.

use crate::beyond::{Joints, Paths};
use crate::electrical::Circuit;
use crate::model::Project;
use crate::netlist::{Connection, Netlist, PinRef};
use crate::sizing::{conductor_partner, on_line_side, passes_current, through_partner};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What the current reaches at a connection point.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    /// A cable of the project.
    Cable(usize),
    /// The line side of a circuit downstream.
    Circuit(usize),
    /// The other side (page, symbol, pin) of a device the current passes.
    Through(usize, usize, usize),
}

/// The cables of a circuit (indices of the cables of the project) in the order of the current.
#[derive(Default)]
pub(super) struct Order {
    /// The cables before each cable of the circuit; `None`: not known.
    pub cables: BTreeMap<usize, Option<BTreeSet<usize>>>,
    /// The cables before each circuit downstream; `None`: not known.
    pub circuits: BTreeMap<usize, Option<BTreeSet<usize>>>,
}

/// What [`Orders::of`] reads for every circuit.
pub(super) struct Orders<'a> {
    prj: &'a Project,
    nl: &'a Netlist,
    turned: crate::sizing::FeedSides,
    joints: Joints,
    /// The cables with a core at each connection point.
    touching: HashMap<PinRef, BTreeSet<usize>>,
    /// The cables with a core over each wire.
    over: HashMap<(usize, u64), BTreeSet<usize>>,
    circuits: HashMap<&'a str, usize>,
}

impl<'a> Orders<'a> {
    pub fn new(prj: &'a Project, nl: &'a Netlist, conns: &[Connection], cs: &'a [Circuit]) -> Orders<'a> {
        let index: HashMap<&str, usize> = prj.cables.iter().enumerate().rev().map(|(i, c)| (c.tag.as_str(), i)).collect();
        let (mut touching, mut over) = (HashMap::<_, BTreeSet<usize>>::new(), HashMap::<_, BTreeSet<usize>>::new());
        for k in conns {
            let Some(&cable) = index.get(k.cable.as_str()) else { continue };
            for p in [k.a, k.b] {
                touching.entry(p).or_default().insert(cable);
            }
            for w in k.wires.iter() {
                over.entry(*w).or_default().insert(cable);
            }
        }
        let circuits = cs.iter().enumerate().map(|(i, c)| (c.device.as_str(), i)).collect();
        Orders { prj, nl, turned: crate::sizing::fed_at_even(prj, nl), joints: Joints::new(prj), touching, over, circuits }
    }

    /// The order of the cables behind the device `tag`.
    pub fn of(&self, tag: &str) -> Order {
        let symbols = self.prj.pages.iter().enumerate().filter(|(_, p)| self.prj.analysed(p)).flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s)));
        // The nets to go through: entered at, the cables before, their order is known.
        let mut todo: Vec<(PinRef, BTreeSet<usize>, bool)> = symbols
            .filter(|(_, _, s)| s.tag == tag)
            .flat_map(|(page, sym, s)| (0..s.pins.len()).filter(|&i| on_line_side(s, i, &self.turned) == Some(false)).map(move |pin| (PinRef { page, sym, pin }, BTreeSet::new(), true)))
            .collect();
        let mut before: BTreeMap<At, Option<BTreeSet<usize>>> = BTreeMap::new();
        let mut entered: HashMap<usize, (BTreeSet<usize>, Vec<At>)> = HashMap::new();
        while let Some((source, prefix, known)) = todo.pop() {
            let s = &self.prj.pages[source.page].symbols[source.sym];
            let Some(&n) = self.nl.pin_net.get(&(s.id, source.pin)) else { continue };
            if let Some((first, there)) = entered.get(&n) {
                // Entered at a second point: the order holds only where there is none within the net.
                if !known || *first != prefix || there.len() > 1 {
                    there.iter().for_each(|e| _ = before.insert(*e, None));
                }
                continue;
            }
            let (there, order) = self.net(n, source, tag);
            for (&e, own) in &order {
                let all = own.as_ref().filter(|_| known).map(|own| own | &prefix);
                // A core that comes back in the cable it left in.
                let all = all.filter(|all| !matches!(e, At::Cable(c) if all.contains(&c)));
                if let At::Through(page, sym, pin) = e {
                    todo.push((PinRef { page, sym, pin }, all.clone().unwrap_or_default(), all.is_some()));
                }
                before.entry(e).and_modify(|x| if *x != all { *x = None }).or_insert(all);
            }
            entered.insert(n, (prefix, there));
        }
        let mut out = Order::default();
        for (e, x) in before {
            match e {
                At::Cable(c) => _ = out.cables.insert(c, x),
                At::Circuit(c) => _ = out.circuits.insert(c, x),
                At::Through(..) => {}
            }
        }
        out
    }

    /// What the current reaches at the connection point `p` of a net behind the device `tag`.
    fn at(&self, p: PinRef, tag: &str) -> BTreeSet<At> {
        let mut out: BTreeSet<At> = self.touching.get(&p).into_iter().flatten().map(|&c| At::Cable(c)).collect();
        let s = &self.prj.pages[p.page].symbols[p.sym];
        let side = on_line_side(s, p.pin, &self.turned);
        if s.tag == tag || side == Some(false) {
            return out;
        }
        if passes_current(self.prj, s) || conductor_partner(self.prj, s, p.pin).is_some() {
            out.extend(through_partner(self.prj, s, p.pin).map(|j| At::Through(p.page, p.sym, j)));
        } else if side == Some(true) {
            out.extend(self.circuits.get(s.tag.as_str()).map(|&c| At::Circuit(c)));
        }
        out
    }

    /// What the current reaches in a net entered at `source`, and the cables of the net before each.
    fn net(&self, n: usize, source: PinRef, tag: &str) -> (Vec<At>, BTreeMap<At, Option<BTreeSet<usize>>>) {
        let net = &self.nl.nets[n];
        let at: HashMap<PinRef, BTreeSet<At>> = net
            .pins
            .iter()
            .map(|&p| {
                let own = p == source;
                (p, self.at(p, tag).into_iter().filter(|e| !own || matches!(e, At::Cable(_))).collect())
            })
            .collect();
        let there: Vec<At> = at.values().flatten().copied().collect::<BTreeSet<At>>().into_iter().collect();
        let mut order: BTreeMap<At, Option<BTreeSet<usize>>> = there.iter().map(|&e| (e, Some(BTreeSet::new()))).collect();
        let cables: Vec<usize> = there.iter().filter_map(|e| if let At::Cable(c) = e { Some(*c) } else { None }).collect();
        // Nothing but one cable, or no cable at all: there is nothing to order.
        if cables.is_empty() || there.len() == 1 {
            return (there, order);
        }
        let beyond = Paths::new(self.prj, &self.joints, net).beyond(source, |p| at.get(&p).cloned().unwrap_or_default(), |a, b| a.extend(b.iter().copied()));
        let wires: HashSet<(usize, u64)> = net.wires.iter().copied().collect();
        for c in cables {
            // The wires that are this cable alone: a trunk drawn for several is none of them.
            let mut own = wires.iter().filter(|w| self.over.get(w).is_some_and(|x| x.len() == 1 && x.contains(&c))).peekable();
            let found = own.peek().is_some();
            let reached: Option<BTreeSet<At>> = own.map(|w| beyond.get(w).cloned().flatten()).try_fold(BTreeSet::new(), |a, b| b.map(|b| &a | &b));
            match reached.filter(|_| found) {
                Some(reached) => {
                    for e in reached.into_iter().filter(|e| *e != At::Cable(c)) {
                        if let Some(Some(x)) = order.get_mut(&e) {
                            x.insert(c);
                        }
                    }
                }
                None => order.values_mut().for_each(|x| *x = None),
            }
        }
        // Each before the other: the drawing contradicts itself.
        let both: Vec<At> = order
            .iter()
            .filter(|(e, x)| matches!((e, x), (At::Cable(c), Some(x)) if x.iter().any(|o| order[&At::Cable(*o)].as_ref().is_some_and(|y| y.contains(c)))))
            .map(|(e, _)| *e)
            .collect();
        both.into_iter().for_each(|e| _ = order.insert(e, None));
        (there, order)
    }
}
