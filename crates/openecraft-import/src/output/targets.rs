//! The nets whose connections the program may read from the drawn wires.

use super::junctions::on;
use crate::union::Union;
use super::{key, At, Writer};
use crate::model::Function;
use std::collections::{HashMap, HashSet};

#[derive(Clone, PartialEq, Eq, Hash)]
enum Part {
    Net(usize),
    At(usize, At),
    Point(String, String),
    Name(String),
    Wire(u64),
}

impl Writer<'_> {
    /// Sets the wires of a net to be followed where each connection of the source has wires of its own from one of its
    /// connection points to the other on their sheet, and no free place is touched by the wires of two connections. A
    /// net is here all the program could join, rather too much than too little.
    pub(super) fn follow_drawn_nets(&mut self) {
        let mut joined = Union::default();
        let mut points: Vec<HashSet<At>> = vec![HashSet::new(); self.pages.len()];
        for node in &self.pins {
            let (page, q) = self.pin_at[node];
            points[page].insert(q);
            let net = self.nets.root(node.clone());
            joined.join(Part::Net(net), Part::At(page, q));
            if let Some((tag, name)) = self.point_name(node) {
                joined.join(Part::Net(net), Part::Point(tag, name));
            }
        }
        for id in &self.order {
            let label = &self.placed[id].placement.label;
            let Some(d) = self.definition(id).filter(|d| matches!(d.function, Function::Potential | Function::Interruption) && !label.is_empty()) else { continue };
            for i in 0..d.pins.len() {
                let net = self.nets.root((id.to_string(), i));
                joined.join(Part::Net(net), Part::Name(label.clone()));
            }
        }
        let net_of: HashMap<&str, usize> = self.src.connections.iter().map(|c| (c.id.as_str(), self.nets.root(c.a.clone()))).collect();
        let mut wires_of: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let mut unfit = Vec::new();
        for (page, written) in self.pages.iter().enumerate() {
            for s in written.symbols.iter().filter(|s| s.sym == crate::symbols::key(super::INTERRUPTION)) {
                joined.join(Part::At(page, key(s.pos)), Part::Name(s.label.clone()));
            }
            for (i, w) in written.wires.iter().enumerate() {
                for q in [key(w.a), key(w.b)].into_iter().chain(points[page].iter().copied().filter(|&q| on(q, w.a, w.b))) {
                    joined.join(Part::Wire(w.id), Part::At(page, q));
                }
                match self.wire_source.get(&w.id).and_then(|c| net_of.get_key_value(c.as_str())) {
                    Some((&c, &net)) => {
                        joined.join(Part::Wire(w.id), Part::Net(net));
                        wires_of.entry(c).or_default().push((page, i));
                    }
                    None => unfit.push(Part::Wire(w.id)),
                }
            }
            let mut free: HashMap<At, HashSet<Option<&String>>> = HashMap::new();
            for w in &written.wires {
                for q in [key(w.a), key(w.b)].into_iter().filter(|q| !points[page].contains(q)) {
                    free.entry(q).or_default().insert(self.wire_source.get(&w.id));
                }
            }
            unfit.extend(free.into_iter().filter(|(_, of)| of.len() > 1).map(|(q, _)| Part::At(page, q)));
        }
        for c in &self.src.connections {
            if !self.placed.contains_key(c.a.0.as_str()) && !self.placed.contains_key(c.b.0.as_str()) {
                continue;
            }
            let ends = (self.pin_at.get(&c.a), self.pin_at.get(&c.b));
            let own = wires_of.get(c.id.as_str()).map_or(&[][..], |w| w);
            let whole = match ends {
                (Some((page, _)), Some((other, _))) if page == other && !own.is_empty() && own.iter().all(|(on, _)| on == page) => {
                    let mut ends: HashMap<At, usize> = HashMap::new();
                    for &(page, i) in own {
                        let w = &self.pages[page].wires[i];
                        for q in [key(w.a), key(w.b)] {
                            *ends.entry(q).or_default() += 1;
                        }
                    }
                    ends.iter().all(|(q, &n)| n > 1 || points[*page].contains(q))
                }
                _ => false,
            };
            if !whole {
                unfit.push(Part::Net(net_of[c.id.as_str()]));
            }
        }
        let unfit: HashSet<usize> = unfit.into_iter().map(|p| joined.root(p)).collect();
        for w in self.pages.iter_mut().flat_map(|p| &mut p.wires) {
            if !unfit.contains(&joined.root(Part::Wire(w.id))) {
                w.explicit_junctions = Some(true);
            }
        }
    }
}
