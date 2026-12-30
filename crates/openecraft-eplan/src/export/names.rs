//! The names of the connection points: from the texts beside them, from the list of connections and, where a function
//! has as many names as points, by their order.

use super::page::{middle, Draft};
use super::{terminal, Export, Named, FUNCTION};
use openecraft_import::sort::natural;
use openecraft_import::model::{LossKind, Node};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How far from its point the text with its name may be.
const BESIDE: f64 = 6.0;
/// Rounds in which names found settle others.
const ROUNDS: usize = 6;

/// A connection point of a sheet: the symbol and the index.
type Pin = (usize, usize);

/// Points of one device, with one name without its plug or none, in one net.
type Alike = (String, Option<String>, usize);

/// The names the functions of a symbol still have to give.
#[derive(Default)]
struct Free {
    of: HashMap<usize, Vec<String>>,
    /// Groups whose names only the connections know: which point has which is not a matter of order.
    listed: HashSet<usize>,
    /// The number of the function itself, no name of a point of it.
    number: HashMap<usize, String>,
}

/// The name of a point without the plug in front of it.
fn short(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn behind_plug(name: &str, short: &str) -> bool {
    name.strip_suffix(short).is_some_and(|plug| plug.ends_with(':'))
}

impl Draft<'_> {
    fn pins(&self) -> Vec<Pin> {
        self.points.iter().flat_map(|(&h, p)| (0..p.len()).map(move |i| (h, i))).collect()
    }

    fn net_of(&mut self, pin: Pin) -> usize {
        self.net(self.points[&pin.0][pin.1].at)
    }

    /// Points from the top down, from left to right.
    fn in_order(&self, pins: &mut [Pin]) {
        let tenth = |v: f64| (v * 10.0).round() as i64;
        pins.sort_by_key(|p| {
            let at = self.points[&p.0][p.1].at;
            (-tenth(at[1]), tenth(at[0]))
        });
    }
}

impl Export<'_> {
    pub(super) fn name_points(&self, draft: &mut Draft) {
        let mut free = self.names_from_texts(draft);
        self.names_from_connections(draft, &mut free);
        for _ in 0..4 {
            if !self.names_with_plugs(draft) {
                break;
            }
        }
        // What is left, by its order.
        for h in draft.heads.clone() {
            let mut open: Vec<Pin> = draft.pins().into_iter().filter(|p| p.0 == h && !draft.names.contains_key(p)).collect();
            draft.in_order(&mut open);
            for pin in open {
                let group = draft.points[&h][pin.1].group;
                if let Some(names) = free.of.get_mut(&group).filter(|n| !n.is_empty() && !free.listed.contains(&group)) {
                    draft.names.insert(pin, names.remove(0));
                }
            }
        }
        // A point without a name in the net of just one of the same device is its other side.
        let mut named: HashMap<(String, usize), BTreeSet<String>> = HashMap::new();
        for (pin, name) in draft.names.clone() {
            if let Some(device) = self.device_at(draft, pin.0) {
                named.entry((device, draft.net_of(pin))).or_default().insert(name);
            }
        }
        for pin in draft.pins().into_iter().filter(|p| !draft.names.contains_key(p)).collect::<Vec<_>>() {
            let Some(device) = self.device_at(draft, pin.0) else { continue };
            if let Some(names) = named.get(&(device, draft.net_of(pin))).filter(|n| n.len() == 1) {
                draft.names.insert(pin, names.iter().next().cloned().unwrap_or_default());
            }
        }
    }

    fn device_at(&self, draft: &Draft, symbol: usize) -> Option<String> {
        self.function(draft.svg.groups[symbol].id).map(|f| f.device.clone()).filter(|d| !d.is_empty())
    }

    /// The names of the functions, and those of points beside which a text says it.
    fn names_from_texts(&self, draft: &mut Draft) -> Free {
        let mut free = Free::default();
        for &h in draft.heads.iter().filter(|&&h| draft.svg.groups[h].id.0 == FUNCTION) {
            for &g in &draft.parts[&h] {
                let Some(f) = self.function(draft.svg.groups[g].id) else { continue };
                let mut names = f.points.clone();
                if names.is_empty() && !f.terminal.is_empty() {
                    names = vec![f.terminal.clone(); 2];
                } else if let Some(listed) = self.only_listed.get(&f.device).filter(|_| names.is_empty()) {
                    names = listed.iter().cloned().collect();
                    free.listed.insert(g);
                } else if names.len() > 1 && !f.terminal.is_empty() {
                    free.number.insert(g, f.terminal.clone());
                }
                let plug = f.tag.strip_prefix(f.device.as_str()).filter(|_| !f.device.is_empty()).and_then(|t| t.strip_prefix(':')).unwrap_or_default();
                if !plug.is_empty() && !names.iter().any(|n| n == plug) && plug != f.terminal && f.definition[0] != super::TERMINAL {
                    names.iter_mut().for_each(|n| *n = format!("{plug}:{n}"));
                }
                free.of.insert(g, names);
            }
            let mut near: Vec<(f64, usize, usize, String)> = Vec::new();
            for (i, point) in draft.points.get(&h).into_iter().flatten().enumerate() {
                for g in draft.chain(point.group).filter(|g| draft.parts[&h].contains(g)) {
                    let Some(names) = free.of.get(&g) else { continue };
                    for t in &draft.svg.groups[g].drawing.texts {
                        let text = t.text.trim();
                        let Some(name) = names.iter().find(|n| *n == text || behind_plug(n, text)).filter(|_| free.number.get(&g).is_none_or(|n| n != text)) else { continue };
                        let at = middle(t);
                        let distance = (at[0] - point.at[0]).hypot(at[1] - point.at[1]);
                        if distance <= BESIDE {
                            near.push((distance, i, g, name.clone()));
                        }
                    }
                }
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| (a.1, &a.3).cmp(&(b.1, &b.3))));
            for (_, i, g, name) in near {
                let Some(at) = free.of.get(&g).and_then(|n| n.iter().position(|n| *n == name)).filter(|_| !draft.names.contains_key(&(h, i))) else { continue };
                free.of.get_mut(&g).map(|n| n.remove(at));
                draft.names.insert((h, i), name);
            }
        }
        free
    }

    /// A connection whose one end is on the sheet leads in the same net to the point with the name of the other.
    fn names_from_connections(&self, draft: &mut Draft, free: &mut Free) {
        let mut of_device: HashMap<&str, Vec<usize>> = HashMap::new();
        for &h in draft.heads.iter().filter(|h| draft.points.contains_key(h) && draft.svg.groups[**h].id.0 == FUNCTION) {
            if let Some(f) = self.function(draft.svg.groups[h].id) {
                of_device.entry(&f.device).or_default().push(h);
            }
        }
        let mut known: HashMap<Named, Vec<Pin>> = HashMap::new();
        for (pin, name) in &draft.names {
            if let Some(f) = self.function(draft.svg.groups[pin.0].id) {
                known.entry((f.device.clone(), name.clone())).or_default().push(*pin);
            }
        }
        for _ in 0..3 {
            let mut found = false;
            for (x, y) in self.ends.iter().flatten().flat_map(|[a, b]| [(a, b), (b, a)]) {
                let Some(partners) = known.get(y).filter(|_| !known.contains_key(x)) else { continue };
                let nets: HashSet<usize> = partners.clone().into_iter().map(|p| draft.net_of(p)).collect();
                let candidates: Vec<Pin> = of_device.get(x.0.as_str()).into_iter().flatten().flat_map(|&h| (0..draft.points[&h].len()).map(move |i| (h, i))).filter(|p| !draft.names.contains_key(p)).collect();
                for pin in candidates {
                    if !nets.contains(&draft.net_of(pin)) {
                        continue;
                    }
                    // The name may be that of another function of the device in the same symbol.
                    let own = draft.points[&pin.0][pin.1].group;
                    let from = std::iter::once(&own).chain(&draft.parts[&pin.0]).copied().find(|g| free.of.get(g).is_some_and(|n| n.contains(&x.1)));
                    let Some(names) = from.and_then(|g| free.of.get_mut(&g)) else { continue };
                    names.retain({
                        let mut first = true;
                        move |n| *n != x.1 || !std::mem::take(&mut first)
                    });
                    draft.names.insert(pin, x.1.clone());
                    known.insert(x.clone(), vec![pin]);
                    found = true;
                    break;
                }
            }
            if !found {
                break;
            }
        }
    }

    /// Names without a plug (`1`) the connections know only with one (`X10:1`): that of the connection whose other end
    /// is in the same net. True if there are new ones.
    fn names_with_plugs(&self, draft: &mut Draft) -> bool {
        let mut nets: HashMap<Named, HashSet<usize>> = HashMap::new();
        let mut taken: HashSet<Named> = HashSet::new();
        let mut alike: BTreeMap<Alike, Vec<Pin>> = BTreeMap::new();
        for pin in draft.pins() {
            let Some(f) = self.function(draft.svg.groups[pin.0].id).filter(|_| draft.svg.groups[pin.0].id.0 == FUNCTION) else { continue };
            let net = draft.net_of(pin);
            let name = draft.names.get(&pin);
            if let Some(name) = name {
                nets.entry((f.device.clone(), name.clone())).or_default().insert(net);
                taken.insert((f.device.clone(), name.clone()));
            }
            if let Some(t) = terminal(f) {
                nets.entry(t).or_default().insert(net);
            }
            let Some(listed) = self.listed.get(&f.device) else { continue };
            if name.is_none_or(|n| !listed.contains(n) && listed.iter().any(|l| behind_plug(l, n))) {
                alike.entry((f.device.clone(), name.cloned(), net)).or_default().push(pin);
            }
        }
        let mut found = false;
        for (device, _, net) in alike.keys().filter(|a| a.1.is_none()).cloned().collect::<Vec<_>>() {
            for pin in alike.remove(&(device.clone(), None, net)).unwrap_or_default() {
                let fits = |n: &&String| {
                    let point = (device.clone(), n.to_string());
                    !taken.contains(&point) && self.partners.get(&point).into_iter().flatten().any(|p| nets.get(p).is_some_and(|n| n.contains(&net)))
                };
                let mut names = self.listed[&device].iter().filter(fits);
                if let (Some(name), None) = (names.next(), names.next()) {
                    draft.names.insert(pin, name.clone());
                    taken.insert((device.clone(), name.clone()));
                    nets.entry((device.clone(), name.clone())).or_default().insert(net);
                    found = true;
                }
            }
        }
        for ((device, name, net), pins) in &alike {
            let Some(name) = name else { continue };
            let there = |p: &Named| nets.get(p).is_some_and(|n| n.contains(net)) || self.beside(&alike, p, device, name, net);
            let mut names: Vec<String> = self.listed[device].iter().filter(|n| behind_plug(n, name)).cloned().collect();
            names.retain(|n| {
                let point = (device.clone(), n.clone());
                !taken.contains(&point) && self.partners.get(&point).into_iter().flatten().any(there)
            });
            let mut pins = pins.clone();
            draft.in_order(&mut pins);
            for (pin, name) in pins.into_iter().zip(names) {
                draft.names.insert(pin, name.clone());
                taken.insert((device.clone(), name));
                found = true;
            }
        }
        found
    }

    /// The other end of a connection inside a device is itself still without its plug in the net.
    fn beside<P>(&self, alike: &BTreeMap<Alike, Vec<P>>, partner: &Named, device: &str, name: &str, net: &usize) -> bool {
        let other = short(&partner.1);
        let there = alike.get(&(device.to_string(), Some(other.to_string()), *net)).map_or(0, Vec::len);
        partner.0 == device && there > usize::from(other == name)
    }

    /// The points of a terminal in the order of their numbers: the drawing has them in that of the wires. The connection
    /// `-X1:3:2` whose other end is in the net of a point says which one it is.
    pub(super) fn order_terminals(&mut self, draft: &mut Draft) {
        let mut at: HashMap<usize, HashSet<Named>> = HashMap::new();
        let mut terminals = Vec::new();
        for pin in draft.pins() {
            let Some(f) = self.function(draft.svg.groups[pin.0].id).filter(|f| f.class == FUNCTION) else { continue };
            let name = match terminal(f) {
                Some(t) => {
                    if pin.1 == 1 {
                        terminals.push((pin.0, f, t.clone()));
                    }
                    Some(t)
                }
                None => draft.names.get(&pin).map(|n| (f.device.clone(), n.clone())),
            };
            if let Some(name) = name {
                at.entry(draft.net_of(pin)).or_default().insert(name);
            }
        }
        for (h, f, own) in terminals {
            let points = &draft.points[&h];
            let count = points.len();
            let nets: Vec<usize> = points.iter().map(|p| super::key(p.at)).collect::<Vec<_>>().iter().map(|k| draft.nets.root(k)).collect();
            // The numbers of its points that connections name, with their other ends.
            let named: Vec<(&str, &Named)> = self.m.connections.iter().zip(&self.ends).filter_map(|(c, ends)| Some((c, ends.as_ref()?))).flat_map(|(c, [a, b])| [(c.from.trim(), b), (c.to.trim(), a)]).filter_map(|(end, other)| Some((end.strip_prefix(f.tag.as_str())?.strip_prefix(':')?, other))).collect();
            let mut numbers: Vec<Option<&str>> = nets.iter().map(|net| {
                let here: BTreeSet<&str> = named.iter().filter(|(_, other)| **other != own && at.get(net).is_some_and(|n| n.contains(*other))).map(|n| n.0).collect();
                here.first().copied().filter(|_| here.len() == 1)
            }).collect();
            if let [a, b] = &mut numbers[..] {
                let other = |n: &str| match n {
                    "1" => Some("2"),
                    "2" => Some("1"),
                    _ => None,
                };
                (*a, *b) = (a.or(b.and_then(other)), b.or(a.and_then(other)));
            }
            let mut order: Vec<(usize, usize)> = numbers.iter().enumerate().filter_map(|(i, n)| Some((n.as_ref()?.parse().ok()?, i))).collect();
            order.sort_unstable();
            if order.iter().map(|o| o.0).eq(1..=count) {
                let points = draft.points.get_mut(&h).expect("its points");
                *points = order.iter().map(|o| points[o.1]).collect();
            } else {
                let mut stated: Vec<&str> = named.iter().map(|n| n.0).filter(|n| !n.contains(':')).collect();
                stated.sort_by_cached_key(|n| natural(n));
                stated.dedup();
                let stated = if stated.is_empty() { String::new() } else { format!(" ({})", stated.join(", ")) };
                self.report.find(LossKind::Ambiguous, "terminal of which the source does not say which side has which point", format!("{}{stated}", f.tag));
            }
        }
    }

    /// Points whose names no connection has, by what the drawing joins over all sheets.
    pub(super) fn names_across_sheets(&mut self) {
        let mut pins: Vec<(Node, usize, usize)> = Vec::new();
        for (page, sheet) in self.out.pages.iter().enumerate() {
            for (q, placement) in sheet.placements.iter().enumerate() {
                pins.extend((0..placement.pin_names.len()).map(|i| ((placement.id.clone(), i), page, q)));
            }
        }
        for _ in 0..ROUNDS {
            let mut nets: HashMap<Named, HashSet<usize>> = HashMap::new();
            for (name, nodes) in &self.places {
                nets.insert(name.clone(), nodes.iter().map(|n| self.joined.root(n)).collect());
            }
            type Same = (String, Option<String>, usize);
            let mut alike: BTreeMap<Same, Vec<usize>> = BTreeMap::new();
            for (i, (node, page, q)) in pins.iter().enumerate() {
                let q = &self.out.pages[*page].placements[*q];
                let name = &q.pin_names[node.1];
                if self.listed.get(&q.tag).is_some_and(|l| !l.contains(name)) {
                    alike.entry((q.tag.clone(), (!name.starts_with('?')).then(|| name.clone()), self.joined.root(node))).or_default().push(i);
                }
            }
            let mut renamed: Vec<(usize, String)> = Vec::new();
            for ((device, name, net), same) in &alike {
                let there = |p: &Named| {
                    let other = short(&p.1);
                    let beside = || alike.get(&(device.clone(), Some(other.to_string()), net.clone())).map_or(0, Vec::len);
                    nets.get(p).is_some_and(|n| n.contains(net)) || (p.0 == *device && beside() > usize::from(name.as_deref() == Some(other)))
                };
                let names: Vec<&String> = self.listed[device].iter().filter(|n| name.as_ref().is_none_or(|short| behind_plug(n, short))).filter(|n| {
                    let point = (device.clone(), n.to_string());
                    nets.get(&point).is_none_or(|n| n.is_empty() || n.contains(net)) && self.partners.get(&point).into_iter().flatten().any(there)
                }).collect();
                if let [only] = names[..] {
                    // All of them are in one net: the same point of the source.
                    renamed.extend(same.iter().map(|&i| (i, only.clone())));
                } else if name.is_some() && same.len() > 1 {
                    renamed.extend(same.iter().zip(names).map(|(&i, n)| (i, n.clone())));
                }
            }
            if renamed.is_empty() {
                break;
            }
            for (i, name) in renamed {
                self.rename(&pins[i], name);
            }
        }
        let mut named: HashMap<(String, usize), BTreeSet<String>> = HashMap::new();
        let mut open = Vec::new();
        for (i, (node, page, q)) in pins.iter().enumerate() {
            let q = &self.out.pages[*page].placements[*q];
            let of = (q.tag.clone(), self.joined.root(node));
            match &q.pin_names[node.1] {
                name if name.starts_with('?') => open.push((i, of)),
                name => drop(named.entry(of).or_default().insert(name.clone())),
            }
        }
        for (i, of) in open {
            if let Some(name) = named.get(&of).filter(|n| n.len() == 1).and_then(|n| n.first()) {
                self.rename(&pins[i], name.clone());
            }
        }
        for (node, page, q) in &pins {
            let sheet = &self.out.pages[*page];
            if sheet.placements[*q].pin_names[node.1].starts_with('?') {
                self.report.find(LossKind::Missing, "name of a connection point the source does not say, given a number", format!("{} ({})", sheet.placements[*q].tag, sheet.full_name()));
            }
        }
    }

    fn rename(&mut self, (node, page, q): &(Node, usize, usize), name: String) {
        let q = &mut self.out.pages[*page].placements[*q];
        let old = std::mem::replace(&mut q.pin_names[node.1], name.clone());
        if let Some(nodes) = self.places.get_mut(&(q.tag.clone(), old)) {
            nodes.retain(|n| n != node);
        }
        self.places.entry((q.tag.clone(), name)).or_default().push(node.clone());
    }
}
