//! The material of a harness (roadmap 2.42): the terminals, seals and cavity plugs of its ends, its protections by the
//! length they cover, its fixings and its further parts. Its wires are no parts of it; the single wires whose definition
//! points name a part are material of the project ([`wire_material`]).

use super::{connectors, end_of, joined, Connector, Harness, PartKind, Wired};
use crate::model::{natural_cmp, Project};
use crate::netlist::{pin_designation, Connection};
use crate::parts::find_part;
use crate::production::{termination_of, Ends, Taken, Termination};
use crate::settings::HarnessMaterial;
use openecraft_i18n::tr;
use openecraft_parts::FnKind;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a line of the material is at the harness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Seal,
    CavityPlug,
    Protection,
    Fixing,
    Further(PartKind),
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Kind::Terminal => "terminal",
            Kind::Seal => "seal",
            Kind::CavityPlug => "cavity_plug",
            Kind::Protection => "protection",
            Kind::Fixing => "fixing",
            Kind::Further(kind) => kind.key(),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Terminal => tr("Wire end terminal"),
            Kind::Seal => tr("Seal"),
            Kind::CavityPlug => tr("Cavity plug"),
            Kind::Protection => tr("Protection"),
            Kind::Fixing => tr("Fixing"),
            Kind::Further(_) => tr("Further part"),
        }
    }
}

/// A part of the material of a harness.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub part: String,
    /// In metres of a part sold by the metre, otherwise pieces.
    pub quantity: f32,
    /// Some of it covers segments without a length: more than `quantity` is needed.
    pub unknown: bool,
}

/// Whether a part is counted in metres.
pub fn metered(prj: &Project, part: &str) -> bool {
    find_part(prj, None, part).is_some_and(|p| p.quantity_unit == "m")
}

/// The connection points the parts of `device` have: the cavities of its housing.
pub fn cavities(prj: &Project, device: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let plug = crate::plugs::plug_tags(prj).iter().any(|p| p == device);
    if plug {
        v.extend(crate::plugs::designations(prj, device));
    }
    for r in prj.devices.get(device).map_or(&[][..], |d| &d.parts).iter().filter(|r| !r.number.is_empty()) {
        if let Some(p) = find_part(prj, None, &r.number) {
            for func in p.functions.iter().filter(|f| !plug || f.kind == FnKind::PlugPin) {
                v.extend(func.pin_list());
            }
        }
    }
    v
}

/// How many cavities of a connector no wire of the harness uses.
fn unused(prj: &Project, con: &Connector) -> usize {
    let mut free = cavities(prj, &con.device);
    free.sort();
    free.dedup();
    free.retain(|c| !con.pins.iter().any(|(pin, _, _)| pin == c));
    free.len()
}

fn add(lines: &mut Vec<Line>, kind: Kind, part: &str, quantity: f32, unknown: bool) {
    if part.is_empty() {
        return;
    }
    match lines.iter_mut().find(|l| l.kind == kind && l.part == part) {
        Some(l) => {
            l.quantity += quantity;
            l.unknown |= unknown;
        }
        None => lines.push(Line { kind, part: part.to_string(), quantity, unknown }),
    }
}

/// The material of the harness `h`. Its wires and their twin ferrules are noted in `taken`: a twin ferrule shared with a
/// wire noted before is not counted again.
pub fn lines(prj: &Project, an: &dyn Wired, ends: &Ends, h: &Harness, taken: &mut Taken) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let wires = an.harness_wires(prj, h);
    let plugs = crate::plugs::plug_tags(prj);
    for w in wires.iter() {
        let (from, to) = (joined(&w.from), joined(&w.to));
        taken.wire(&from, &to);
        for (end, at, other) in [(&w.from, &from, &to), (&w.to, &to, &from)] {
            let set = end_of(h, &end.0, &end.1);
            if let Some(terminal) = set.map(|e| e.terminal.as_str()).filter(|t| !t.is_empty()) {
                add(&mut out, Kind::Terminal, terminal, 1.0, false);
            } else if termination_of(prj, at, other).is_some() || !plugs.contains(&end.0) {
                // A plug has contacts of its own, as KBL has it ([`super::end_parts`]).
                if let Some(t) = ends.end(prj, at, other, &w.cross_section) {
                    if t.kind != Termination::TwinFerrule || taken.twin(prj, ends, at, other) {
                        add(&mut out, Kind::Terminal, &t.part(), 1.0, false);
                    }
                }
            }
            if let Some(e) = set {
                add(&mut out, Kind::Seal, &e.seal, 1.0, false);
            }
        }
    }
    for con in connectors(&wires) {
        if let Some(e) = h.ends.iter().find(|e| e.device == con.device && e.pin.is_empty() && !e.cavity_plug.is_empty()) {
            let n = unused(prj, &con);
            if n > 0 {
                add(&mut out, Kind::CavityPlug, &e.cavity_plug, n as f32, false);
            }
        }
    }
    // The topology only where a length is asked for: a derived one reads the 3D routes.
    let mut topology = None;
    for p in h.protections.iter().filter(|p| !p.part.is_empty()) {
        if !metered(prj, &p.part) {
            add(&mut out, Kind::Protection, &p.part, 1.0, false);
            continue;
        }
        let t = topology.get_or_insert_with(|| an.harness_topology(prj, h));
        let covered = (p.end.clamp(0.0, 1.0) - p.start.clamp(0.0, 1.0)).abs();
        let segments = t.covered(&p.segment);
        let mm: f32 = segments.iter().map(|&s| t.segments[s].length * covered).sum();
        add(&mut out, Kind::Protection, &p.part, mm / 1000.0, segments.is_empty() || segments.iter().any(|&s| t.segments[s].length <= 0.0));
    }
    for l in out.iter_mut().filter(|l| l.kind == Kind::Protection) {
        // To the centimetre, as the ducts and rails of the layout.
        l.quantity = (l.quantity * 100.0 - 1e-3).ceil().max(0.0) / 100.0;
    }
    for f in &h.fixings {
        add(&mut out, Kind::Fixing, &f.part, 1.0, false);
    }
    for p in &h.parts {
        add(&mut out, Kind::Further(p.kind), &p.part, p.count.max(1) as f32, false);
    }
    out.sort_by(|a, b| a.kind.order().cmp(&b.kind.order()).then_with(|| natural_cmp(&a.part, &b.part)));
    out
}

/// The material of the harness in the row `row`, as the bill of materials counts it: those before it are gone through
/// first, as a twin ferrule two harnesses share is the first one's.
pub fn lines_of(prj: &Project, an: &dyn Wired, ends: &Ends, row: usize) -> Vec<Line> {
    let mut taken = Taken::default();
    let mut out = Vec::new();
    for h in prj.harnesses.iter().take(row + 1) {
        out = lines(prj, an, ends, h, &mut taken);
    }
    out
}

impl Kind {
    fn order(self) -> u8 {
        match self {
            Kind::Terminal => 0,
            Kind::Seal => 1,
            Kind::CavityPlug => 2,
            Kind::Protection => 3,
            Kind::Fixing => 4,
            Kind::Further(_) => 5,
        }
    }
}

/// The single wires needed of one part ([`wire_material`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireMaterial {
    /// Metres for a part sold by the metre, else one per connection.
    pub quantity: f32,
    /// A part sold by the metre has connections without a length: the quantity is not all of it.
    pub unknown: bool,
}

/// The parts of the single wires, as their definition points name them ([`Connection::part`]), by part
/// number. A connection is as long as its definition point says, else as it is routed in the panel
/// layout, else its length is not known. The cores of a cable, the wires of a harness whose part
/// the bill of materials has and the jumpers of a strip are material of those.
pub fn wire_material(prj: &Project, conns: &[Connection], wiring: &[crate::panel::RoutedWire]) -> BTreeMap<String, WireMaterial> {
    let mut out: BTreeMap<String, WireMaterial> = BTreeMap::new();
    let made: HashSet<&str> = prj.harnesses.iter().filter(|h| billed(prj, h).0).map(|h| h.tag.as_str()).collect();
    let wires = |c: &&Connection| !c.part.is_empty() && c.cable.is_empty() && c.joint.is_empty() && !made.contains(c.harness.as_str());
    // The routed lengths in mm by their ends, each for one of the parallel wires.
    let ends = |a: String, b: String| if a <= b { (a, b) } else { (b, a) };
    let mut routed: HashMap<(String, String), Vec<f32>> = HashMap::new();
    if conns.iter().any(|c| wires(&c)) {
        for w in wiring.iter().filter(|w| w.cable.is_empty() && w.length > 0.0) {
            routed.entry(ends(w.from.clone(), w.to.clone())).or_default().push(w.length);
        }
    }
    for c in conns.iter().filter(wires) {
        // Taken also where the point gives the length: this wire is that one of the parallel ones.
        let laid = routed.get_mut(&ends(pin_designation(prj, c.a), pin_designation(prj, c.b))).and_then(Vec::pop);
        let metres = if c.length > 0.0 { Some(c.length) } else { laid.map(|mm| mm / 1000.0) };
        let metered = metered(prj, &c.part);
        let m = out.entry(c.part.clone()).or_default();
        match metres {
            _ if !metered => m.quantity += 1.0,
            Some(l) => m.quantity += l,
            None => m.unknown = true,
        }
    }
    out
}

/// What the bill of materials has of the harness `h` by the setting of the project: whether its part, and whether its
/// material.
pub fn billed(prj: &Project, h: &Harness) -> (bool, bool) {
    let part = !h.part.is_empty();
    match crate::settings::harness_material(prj) {
        HarnessMaterial::Part => (part, !part),
        HarnessMaterial::Material => (false, true),
        HarnessMaterial::Both => (part, true),
    }
}
