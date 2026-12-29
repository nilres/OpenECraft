//! The loads behind a protective device and what lies beyond each wire to them.

use super::*;
use crate::beyond::{Joints, Paths};
use std::rc::Rc;

/// A load behind a protective device.
pub(super) struct Load {
    pub tag: String,
    pub kind: Option<FnKind>,
    /// The full-load current and where it is from.
    pub current: Option<(f32, String)>,
    /// The current on the nameplate of a motor: that of its part.
    pub nameplate: Option<f32>,
    pub hp: Option<f32>,
    pub volts: f32,
    /// A motor with both ends of its windings led out (wye-delta).
    pub open_windings: bool,
}

impl Load {
    fn new(prj: &Project, tables: &Tables, s: &SymbolInst, kind: Option<FnKind>) -> Load {
        let parts = device_parts(prj, &s.tag);
        let windings = |name: &str| s.pins.iter().any(|x| x.eq_ignore_ascii_case(name));
        Load {
            tag: s.tag.clone(),
            kind,
            // A coil draws next to nothing; the current of its part is that of the contacts.
            current: match kind {
                Some(FnKind::Coil) => Some((0.0, String::new())),
                // What a contact leads to is not followed: it counts as a load of an unknown current.
                Some(k) if contact(k) => None,
                _ => load_current(prj, tables, &s.tag, kind),
            },
            nameplate: parts.iter().filter_map(|p| parse_current(&p.current)).reduce(f32::max),
            hp: parts.iter().find_map(|p| power(p)),
            volts: parts.iter().find_map(|p| parse_voltage(&p.voltage)).unwrap_or(prj.electrical.supply.voltage),
            open_windings: windings("U2") && windings("W2"),
        }
    }

    pub fn motor(&self) -> bool {
        matches!(self.kind, Some(FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc))
    }

    /// The current of its part is what it draws, all of it over its feeding wires.
    pub fn plain(&self) -> bool {
        matches!(self.kind, Some(FnKind::Heater | FnKind::Signal | FnKind::Valve | FnKind::Brake | FnKind::Actuator))
    }

    /// Its circuit is a power circuit.
    pub fn power(&self) -> bool {
        self.kind.is_some_and(|k| crate::loads::MAINS_LOADS.contains(&k))
    }

    pub fn amps(&self) -> Option<f32> {
        self.current.as_ref().map(|c| c.0)
    }
}

/// A contact of a control circuit.
fn contact(kind: FnKind) -> bool {
    use FnKind as K;
    matches!(kind, K::No | K::Nc | K::Changeover | K::NoOnDelay | K::NcOnDelay | K::NoOffDelay | K::NcOffDelay | K::PushbuttonNo | K::PushbuttonNc | K::SwitchNo | K::SwitchNc)
}

/// The horsepower of a part that gives its power so.
fn power(p: &Part) -> Option<f32> {
    p.power.to_ascii_lowercase().contains("hp").then(|| horsepower(&p.power))?
}

/// Full-load current of a load and where it is from: of a motor by its horsepower after the table of
/// NFPA 70 (430.6), of a transformer or power supply its input current, otherwise the current of its part.
pub(in crate::sizing) fn load_current(prj: &Project, tables: &Tables, tag: &str, kind: Option<FnKind>) -> Option<(f32, String)> {
    let parts = device_parts(prj, tag);
    let phases = match kind {
        Some(FnKind::Motor3) => 3,
        Some(FnKind::Motor1) => 1,
        _ => 0,
    };
    let providing = |p: &&Cow<Part>| kind.is_some_and(|k| p.functions.iter().any(|f| f.kind == k));
    let chosen: Vec<&Cow<Part>> = if parts.iter().any(|p| providing(&p)) { parts.iter().filter(providing).collect() } else { parts.iter().collect() };
    let by_power = |p: &&Cow<Part>| {
        let volts = parse_voltage(&p.voltage).unwrap_or(prj.electrical.supply.voltage);
        tables.motor_current(phases, power(p)?, volts).map(|(i, table)| (i, format!("{}, {}", tables.rules().title(), crate::conductors::table_name(table))))
    };
    let input = chosen.iter().find_map(|p| p.tech_value("Input current").and_then(parse_current)).map(|i| (i, tr("input current of the part").to_string()));
    if matches!(kind, Some(FnKind::Transformer | FnKind::PowerSupply)) {
        // The current of the part is that of the output.
        let by_va = |p: &&Cow<Part>| Some(crate::electrical::value_with_unit(&p.power, "VA")? / parse_voltage(&p.voltage).filter(|u| *u > 0.0)?);
        return input.or_else(|| chosen.iter().find_map(by_va).map(|i| (i, tr("power and voltage of the part").to_string())));
    }
    let stated = || chosen.iter().filter_map(|p| parse_current(&p.current)).reduce(f32::max).map(|i| (i, tr("current of the part").to_string()));
    chosen.iter().find_map(by_power).or(input).or_else(stated)
}

/// A symbol: the page and its index there.
pub(super) type At = (usize, usize);

/// How a load is reached.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Way {
    /// The overload relay or motor protection switch in front of it; none where a way to it has none.
    pub relay: Option<At>,
    /// The last protective device before it.
    pub device: Option<At>,
    /// The tags of the contactors and switches in front of it.
    pub switches: BTreeSet<String>,
}

/// What is fed over a wire. Whatever the walk leaves out makes it [`Fed::unknown`], never "no load".
#[derive(Clone, Default, PartialEq)]
pub(super) struct Fed {
    /// Index into the loads, with the way to each.
    pub loads: BTreeMap<usize, Way>,
    /// The protective devices the wire leads to, not those behind them.
    pub devices: BTreeSet<At>,
    /// There may be more: a second way, another feed, something that cannot be followed.
    pub unknown: bool,
}

impl Fed {
    fn open() -> Fed {
        Fed { unknown: true, ..Fed::default() }
    }

    pub fn add(&mut self, other: &Fed) {
        for (i, w) in &other.loads {
            // Reached on two ways: protected only where both are.
            self.loads.entry(*i).and_modify(|x| {
                x.relay = x.relay.filter(|_| w.relay.is_some());
                x.switches.extend(w.switches.iter().cloned());
            }).or_insert_with(|| w.clone());
        }
        self.devices.extend(&other.devices);
        self.unknown |= other.unknown;
    }

    /// Some load is not behind a protective device of its own.
    pub fn direct(&self) -> bool {
        self.loads.values().any(|w| w.device.is_none())
    }
}

/// Switches the motors behind it on and off.
fn switching(kind: Option<FnKind>) -> bool {
    matches!(kind, Some(FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact | FnKind::Disconnector3 | FnKind::Disconnector4 | FnKind::No | FnKind::Nc))
}

/// The nets behind a protective device, through the protective devices after it too.
pub(super) struct Feed {
    pub loads: Vec<Load>,
    /// Where the current enters each net.
    entries: HashMap<usize, Vec<PinRef>>,
    /// What each connection point leads to.
    at: HashMap<PinRef, Fed>,
}

impl Feed {
    /// Behind symbol `sym` of page `page`, away from the supply.
    pub fn new(prj: &Project, nl: &Netlist, tables: &Tables, (page, sym): At, turned: &FeedSides) -> Feed {
        let s = &prj.pages[page].symbols[sym];
        let mut entries: HashMap<usize, Vec<PinRef>> = HashMap::new();
        for pin in (0..s.pins.len()).filter(|&i| on_line_side(s, i, turned) == Some(false)) {
            if let Some(&n) = nl.pin_net.get(&(s.id, pin)) {
                entries.entry(n).or_default().push(PinRef { page, sym, pin });
            }
        }
        let mut level: HashMap<usize, usize> = entries.keys().map(|n| (*n, 0)).collect();
        let mut order: Vec<usize> = level.keys().copied().collect();
        order.sort_unstable();
        let (mut loads, mut index): (Vec<Load>, HashMap<&str, usize>) = (Vec::new(), HashMap::new());
        let mut at: HashMap<PinRef, Fed> = HashMap::new();
        // The passages from net to net away from the device: the point, the net after it, the way.
        let mut passages: Vec<(usize, PinRef, Option<usize>, Way)> = Vec::new();
        let mut k = 0;
        while k < order.len() {
            let n = order[k];
            k += 1;
            for p in &nl.nets[n].pins {
                let other = &prj.pages[p.page].symbols[p.sym];
                // Where the current comes in, by the device itself or a passage already followed; another pole of
                // the device in parallel.
                if other.id == s.id || other.tag == s.tag && !s.tag.is_empty() || entries.get(&n).is_some_and(|e| e.contains(p)) {
                    continue;
                }
                let func = prj.symbol(&other.sym).map(|d| other.func(&d));
                let Some(func) = func else {
                    at.entry(*p).or_default().unknown = true;
                    continue;
                };
                if other.tag.is_empty() {
                    // Potentials and junctions feed nothing; a device nobody named may.
                    if func.has_tag() && !func.is_feedthrough() && !other.is_piece() {
                        at.entry(*p).or_default().unknown = true;
                    }
                    continue;
                }
                let kind = kind_of(prj, other);
                let protective = is_protective(prj, other) && !isolates_only(prj, &other.tag);
                let line = on_line_side(other, p.pin, turned) == Some(true);
                let through = if protective {
                    // The supply reaches a protective device at its line side; its load side is another feed.
                    line.then(|| partner_pin(prj, other, p.pin)).flatten()
                } else {
                    conductor_partner(prj, other, p.pin).or_else(|| passes_current(prj, other).then(|| partner_pin(prj, other, p.pin)).flatten())
                };
                let here = (p.page, p.sym);
                let way = Way { relay: matches!(kind, Some(FnKind::Overload | FnKind::MotorProtection)).then_some(here), device: protective.then_some(here), switches: if switching(kind) { BTreeSet::from([other.tag.clone()]) } else { BTreeSet::new() } };
                if let Some((j, m)) = through.and_then(|j| Some((j, *nl.pin_net.get(&(other.id, j))?))) {
                    let next = level[&n] + 1;
                    if let std::collections::hash_map::Entry::Vacant(e) = level.entry(m) {
                        e.insert(next);
                        order.push(m);
                    }
                    // Not back towards the supply, nor across to another phase (reversing contactors).
                    if level[&m] == next {
                        entries.entry(m).or_default().push(PinRef { pin: j, ..*p });
                        passages.push((level[&n], *p, Some(m), way));
                    } else if m != n {
                        // A second way to a net already reached: what it feeds from here is not known.
                        at.entry(*p).or_default().add(&Fed::open());
                    }
                    continue;
                }
                if protective {
                    if line {
                        passages.push((level[&n], *p, None, way));
                    }
                    // No way on from its line side, or met at its load side: it feeds the net too, or is fed from there.
                    at.entry(*p).or_default().unknown = true;
                    continue;
                }
                let feedthrough = other.is_piece() || func.is_feedthrough() || !func.has_tag();
                let idle = matches!(kind, Some(FnKind::Terminal | FnKind::PlugPin | FnKind::SurgeProtection | FnKind::Meter | FnKind::CurrentTransformer));
                if feedthrough || idle {
                    continue;
                }
                if passes_current(prj, other) || conductor_partner(prj, other, p.pin).is_some() {
                    // The current passes, but where to is not known.
                    at.entry(*p).or_default().unknown = true;
                    continue;
                }
                let i = *index.entry(&other.tag).or_insert_with(|| {
                    loads.push(Load::new(prj, tables, other, kind));
                    loads.len() - 1
                });
                at.entry(*p).or_default().loads.insert(i, Way::default());
            }
        }
        // From the loads towards the device: a point leads to all of the net after it.
        let mut feed = Feed { loads, entries, at };
        passages.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut whole: HashMap<usize, Fed> = HashMap::new();
        for (_, p, after, way) in passages {
            let mut fed = match after {
                Some(m) => whole.entry(m).or_insert_with(|| feed.net(nl, m)).clone(),
                None => Fed::default(),
            };
            for w in fed.loads.values_mut() {
                (w.relay, w.device) = (w.relay.or(way.relay), w.device.or(way.device));
                w.switches.extend(way.switches.iter().cloned());
            }
            if let Some(d) = way.device {
                fed.devices = BTreeSet::from([d]);
            }
            feed.at.entry(p).or_default().add(&fed);
        }
        feed
    }

    /// All that net `n` feeds.
    pub fn net(&self, nl: &Netlist, n: usize) -> Fed {
        let mut out = Fed::default();
        nl.nets[n].pins.iter().filter_map(|p| self.at.get(p)).for_each(|f| out.add(f));
        out
    }

    /// What is fed over each wire of net `n`; `None`: not known.
    pub fn wires(&self, n: usize, paths: &Paths) -> HashMap<(usize, u64), Option<Fed>> {
        let mut out: HashMap<(usize, u64), Option<Fed>> = HashMap::new();
        for source in self.entries.get(&n).into_iter().flatten() {
            for (wire, fed) in paths.beyond(*source, |p| self.at.get(&p).cloned().unwrap_or_default(), Fed::add) {
                match out.entry(wire) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(fed);
                    }
                    std::collections::hash_map::Entry::Occupied(mut e) => match (e.get_mut(), fed) {
                        (Some(x), Some(fed)) => x.add(&fed),
                        (x, _) => *x = None,
                    },
                }
            }
        }
        out
    }
}

/// The trees of the nets, kept for the devices one after the other.
#[derive(Default)]
pub(in crate::sizing) struct Trees {
    joints: Option<Joints>,
    nets: HashMap<usize, Rc<Paths>>,
}

impl Trees {
    pub fn of(&mut self, prj: &Project, nl: &Netlist, n: usize) -> Rc<Paths> {
        let joints = self.joints.get_or_insert_with(|| Joints::new(prj));
        self.nets.entry(n).or_insert_with(|| Rc::new(Paths::new(prj, joints, &nl.nets[n]))).clone()
    }
}
