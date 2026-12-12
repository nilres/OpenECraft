//! Potential definitions: kind, voltage, wire colour and cross-section of a named
//! potential (L1, N, PE, +24V …). Wires without their own colour / cross-section
//! take them from the wires drawn joined to them, else from the potential of their
//! net, otherwise from the project default.

use openecraft_i18n::{tr_const, tr_fmt};
use crate::model::*;
use crate::netlist::{Net, Netlist, PinRef};
use std::collections::{HashMap, HashSet};
pub use crate::model::potentials::{PotentialDef, PotentialKind, Preset, WireDefaults};

/// Wire colour codes of IEC 60757 with a display colour.
pub const COLORS: [(&str, &str, [u8; 3]); 15] = [
    ("BK", tr_const!("black"), [20, 20, 20]),
    ("BN", tr_const!("brown"), [120, 70, 30]),
    ("RD", tr_const!("red"), [210, 30, 30]),
    ("OG", tr_const!("orange"), [240, 130, 0]),
    ("YE", tr_const!("yellow"), [235, 205, 0]),
    ("GN", tr_const!("green"), [30, 150, 50]),
    ("BU", tr_const!("blue"), [30, 90, 210]),
    ("VT", tr_const!("violet"), [130, 50, 170]),
    ("GY", tr_const!("grey"), [130, 130, 130]),
    ("WH", tr_const!("white"), [205, 205, 205]),
    ("PK", tr_const!("pink"), [240, 140, 180]),
    ("GD", tr_const!("gold"), [200, 160, 40]),
    ("TQ", tr_const!("turquoise"), [40, 190, 190]),
    ("SR", tr_const!("silver"), [170, 170, 185]),
    ("GNYE", tr_const!("green-yellow"), [120, 180, 20]),
];

/// Colour code without separators and in upper case: `gn/ye` → `GNYE`.
pub fn normalize_color(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// Display colour of a colour code.
pub fn color_rgb(code: &str) -> Option<[u8; 3]> {
    let code = normalize_color(code);
    COLORS.iter().find(|c| c.0 == code).map(|c| c.2)
}

/// Display colours of a wire colour code: one, or two for two-colour codes such as
/// `GNYE` or `WHBU` (base colour first); empty for unknown codes.
pub fn color_parts(code: &str) -> Vec<[u8; 3]> {
    let code = normalize_color(code);
    if let Some(c) = color_rgb(&code).filter(|_| code != "GNYE") {
        return vec![c];
    }
    match (code.get(..2).and_then(color_rgb), code.get(2..).and_then(color_rgb)) {
        (Some(a), Some(b)) if code.len() == 4 => vec![a, b],
        _ => Vec::new(),
    }
}

/// Wire colour code per wire id, for drawing wires in their colour.
pub fn wire_colors(prj: &Project, nl: &Netlist, open: &Netlist) -> HashMap<u64, String> {
    let mut v = HashMap::new();
    for net in open.nets.iter().filter(|n| !n.wires.is_empty()) {
        let all = crate::wirenum::wires_of(prj, net);
        let runs = if all.iter().any(|w| !w.color.is_empty()) { runs(prj, net) } else { vec![net.clone()] };
        for run in &runs {
            let wires = crate::wirenum::wires_of(prj, run);
            let base = connection_props(prj, nl, run, &wires);
            for w in wires {
                let color = own_props(prj, w, base.clone()).color;
                if !color.is_empty() {
                    v.insert(w.id, color);
                }
            }
        }
    }
    v
}

/// Where a wire property comes from.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    None,
    /// Set on a wire of the connection.
    Manual,
    /// From the definition of this potential.
    Potential(String),
    /// From the project default.
    Default,
    /// From this cable: the colour of the core, the cross-section of the cable.
    Cable(String),
}

/// Colour and cross-section a connection is made with.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WireProps {
    pub color: String,
    pub color_source: Source,
    pub cross_section: String,
    pub cross_section_source: Source,
    /// Potential of the connection (from the netlist with bridged terminals).
    pub potential: String,
}

impl WireProps {
    /// Hint for an empty field of the wire properties: `auto: BU (potential N)`.
    pub fn hint(value: &str, source: &Source) -> String {
        match source {
            Source::Potential(p) => tr_fmt!("auto: {} (potential {})", value, p),
            Source::Default => tr_fmt!("auto: {} (project default)", value),
            Source::Cable(c) => tr_fmt!("auto: {} (cable {})", value, c),
            Source::Manual => tr_fmt!("{} (set on another wire of this connection)", value),
            Source::None => String::new(),
        }
    }
}

/// Name of the potential of a connection (`open` net) in the bridged netlist.
pub fn potential_of(nl: &Netlist, net: &Net) -> String {
    net.wires.iter().find_map(|(_, id)| nl.net_of_wire(*id)).filter(|n| n.named).map(|n| n.name.clone()).unwrap_or_default()
}

/// Colour and cross-section of a connection: set on one of its wires, else from the
/// definition of its potential, else the project default. A connection with cable
/// cores takes only what is set on its wires (the cables define the rest; a single
/// wire of it: [`props_of_wire`]); short circuits (`A / B`) take no potential.
pub fn props_of(prj: &Project, nl: &Netlist, net: &Net) -> WireProps {
    let wires = crate::wirenum::wires_of(prj, net);
    if wires.iter().any(|w| !w.cable.is_empty()) {
        return manual_props(potential_of(nl, net), wires.iter());
    }
    connection_props(prj, nl, net, &wires)
}

/// The values set on the first of `wires` that has one.
fn manual_props<'a>(potential: String, wires: impl Iterator<Item = &'a &'a Wire> + Clone) -> WireProps {
    let mut props = WireProps { potential, ..Default::default() };
    if let Some(w) = wires.clone().find(|w| !w.color.is_empty()) {
        props.color = w.color.clone();
        props.color_source = Source::Manual;
    }
    if let Some(w) = wires.clone().find(|w| !w.cross_section.is_empty()) {
        props.cross_section = w.cross_section.clone();
        props.cross_section_source = Source::Manual;
    }
    props
}

/// The values of a connection without its cable cores: those set on a wire that is
/// no core, else from the potential, else the project default.
fn connection_props(prj: &Project, nl: &Netlist, net: &Net, wires: &[&Wire]) -> WireProps {
    let potential = potential_of(nl, net);
    let mut props = manual_props(potential.clone(), wires.iter().filter(|w| w.cable.is_empty()));
    let def = prj.potential(&potential);
    if props.color.is_empty() {
        if let Some(d) = def.filter(|d| !d.color.is_empty()) {
            props.color = d.color.clone();
            props.color_source = Source::Potential(d.name.clone());
        } else if def.is_none() && !prj.wire_defaults.color.is_empty() && !is_pe_name(&potential) {
            props.color = prj.wire_defaults.color.clone();
            props.color_source = Source::Default;
        }
    }
    if props.cross_section.is_empty() {
        if let Some(d) = def.filter(|d| !d.cross_section.is_empty()) {
            props.cross_section = d.cross_section.clone();
            props.cross_section_source = Source::Potential(d.name.clone());
        } else if def.is_none() && !prj.wire_defaults.cross_section.is_empty() {
            props.cross_section = prj.wire_defaults.cross_section.clone();
            props.cross_section_source = Source::Default;
        }
    }
    props
}

/// The values of wire `w` of a connection with the values `props`: a cable core takes
/// what is set on it, else the colour its core designation names (`BN`, `GNYE`) and
/// the cross-section of its cable, else those of the connection. Other wires take
/// those of the connection.
fn core_props(prj: &Project, w: &Wire, mut props: WireProps) -> WireProps {
    if w.cable.is_empty() {
        return props;
    }
    let cable = prj.cable(&w.cable);
    if !w.color.is_empty() {
        props.color = w.color.clone();
        props.color_source = Source::Manual;
    } else if let Some(c) = cable.filter(|_| !color_parts(&w.core).is_empty()) {
        props.color = normalize_color(&w.core);
        props.color_source = Source::Cable(c.tag.clone());
    }
    if !w.cross_section.is_empty() {
        props.cross_section = w.cross_section.clone();
        props.cross_section_source = Source::Manual;
    } else if let Some(c) = cable.filter(|c| !c.cross_section.is_empty()) {
        props.cross_section = c.cross_section.clone();
        props.cross_section_source = Source::Cable(c.tag.clone());
    }
    props
}

/// The values of wire `w` of a connection (run) with the values `props`: a cable core
/// as [`core_props`], another wire what is set on it, else those of the connection.
fn own_props(prj: &Project, w: &Wire, mut props: WireProps) -> WireProps {
    if !w.cable.is_empty() {
        return core_props(prj, w, props);
    }
    if !w.color.is_empty() {
        (props.color, props.color_source) = (w.color.clone(), Source::Manual);
    }
    if !w.cross_section.is_empty() {
        (props.cross_section, props.cross_section_source) = (w.cross_section.clone(), Source::Manual);
    }
    props
}

/// Wire properties of a single wire (by id): what is set on the wire itself, else what
/// is set on a wire of its run ([`runs`]), else from the potential or the project
/// default; cable cores see [`core_props`].
pub fn props_of_wire(prj: &Project, nl: &Netlist, open: &Netlist, wire: u64) -> WireProps {
    let Some(net) = open.net_of_wire(wire) else { return WireProps::default() };
    let all = crate::wirenum::wires_of(prj, net);
    let set = all.iter().any(|w| w.id != wire && (!w.color.is_empty() || !w.cross_section.is_empty()));
    let run = set.then(|| runs(prj, net).into_iter().find(|r| r.wires.iter().any(|(_, id)| *id == wire))).flatten();
    let run = run.as_ref().unwrap_or(net);
    let wires = crate::wirenum::wires_of(prj, run);
    let props = connection_props(prj, nl, run, &wires);
    match wires.iter().find(|w| w.id == wire) {
        Some(w) => own_props(prj, w, props),
        None => props,
    }
}

/// Colour and cross-section of the connection between the connection points `ends` of
/// `net`: from the run ([`runs`]) at the first end that has one, so that a value set
/// on a wire elsewhere in the net (another branch of a potential, another page) is
/// not taken; else the net's ([`props_of`]). Nets with cable cores keep the net's.
pub fn props_at(prj: &Project, nl: &Netlist, net: &Net, ends: &[PinRef]) -> WireProps {
    let wires = crate::wirenum::wires_of(prj, net);
    if wires.iter().all(|w| w.color.is_empty() && w.cross_section.is_empty()) || wires.iter().any(|w| !w.cable.is_empty()) {
        return props_of(prj, nl, net);
    }
    let runs = runs(prj, net);
    let at = |p: &PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        let q = prj.symbol(&s.sym)?.pin_world(p.pin, s.pos, s.rot, s.mirror);
        runs.iter().find(|r| r.wires.iter().any(|&(pi, id)| pi == p.page && wires.iter().any(|w| w.id == id && (w.a.same(q) || w.b.same(q) || w.contact_inside(q)))))
    };
    match ends.iter().find_map(at) {
        Some(run) => props_of(prj, nl, run),
        None => props_of(prj, nl, net),
    }
}

/// The wires of a connection (`open` net) split into runs, the wires a colour or a
/// cross-section set on one of them applies to: wires on one page that meet at an end,
/// at an end on another wire or at a crossing or bridge, and wires continued through
/// interruption points. Potentials of the same name elsewhere (another branch, another
/// page) join the net but not the runs.
pub fn runs(prj: &Project, net: &Net) -> Vec<Net> {
    let wires: Vec<(usize, &Wire)> =
        net.wires.iter().filter_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| (pi, w))).collect();
    let mut parent: Vec<usize> = (0..wires.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let join = |parent: &mut Vec<usize>, of: &[usize]| {
        for w in of.windows(2) {
            let (a, b) = (root(parent, w[0]), root(parent, w[1]));
            parent[a] = b;
        }
    };
    let touches = |w: &Wire, q| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
    let mut points: Vec<(usize, _)> = wires.iter().flat_map(|(pi, w)| [(*pi, w.a), (*pi, w.b)]).collect();
    for pi in wires.iter().map(|w| w.0).collect::<HashSet<_>>() {
        points.extend(prj.pages[pi].junctions.iter().filter(|j| j.connects()).map(|j| (pi, j.pos)));
    }
    let mut seen = HashSet::new();
    for (pi, q) in points {
        if seen.insert((pi, q.key())) {
            let at: Vec<usize> = (0..wires.len()).filter(|&i| wires[i].0 == pi && touches(wires[i].1, q)).collect();
            join(&mut parent, &at);
        }
    }
    let interruptions: Vec<(usize, _)> = net
        .pins
        .iter()
        .filter_map(|p| {
            let s = &prj.pages[p.page].symbols[p.sym];
            prj.symbol(&s.sym).filter(|d| d.func.is_interruption()).map(|d| (p.page, d.pin_world(p.pin, s.pos, s.rot, s.mirror)))
        })
        .collect();
    let continued: Vec<usize> = (0..wires.len()).filter(|&i| interruptions.iter().any(|&(pi, q)| pi == wires[i].0 && touches(wires[i].1, q))).collect();
    join(&mut parent, &continued);
    let mut groups: Vec<(usize, Net)> = Vec::new();
    for (i, &(pi, w)) in wires.iter().enumerate() {
        let r = root(&mut parent, i);
        let g = match groups.iter().position(|g| g.0 == r) {
            Some(g) => g,
            None => {
                groups.push((r, Net { name: net.name.clone(), named: net.named, fluid: net.fluid, mixed: net.mixed, ..Default::default() }));
                groups.len() - 1
            }
        };
        groups[g].1.wires.push((pi, w.id));
    }
    if groups.is_empty() {
        return vec![net.clone()];
    }
    groups.into_iter().map(|g| g.1).collect()
}

fn is_pe_name(name: &str) -> bool {
    matches!(name, "PE" | "PEN")
}

/// Kind of the potential of a net: as defined, otherwise from its name (L1, N, PE …).
pub fn net_kind(prj: &Project, name: &str) -> PotentialKind {
    if let Some(d) = prj.potential(name) {
        return d.kind;
    }
    match name {
        "L" | "L1" | "L2" | "L3" | "L1'" | "L2'" | "L3'" => PotentialKind::L,
        "N" | "N'" => PotentialKind::N,
        "PE" | "PEN" => PotentialKind::Pe,
        _ => PotentialKind::Other,
    }
}

/// The potential is a protective conductor: defined as PE, or named PE / PEN.
pub fn is_protective(prj: &Project, name: &str) -> bool {
    match prj.potential(name) {
        Some(d) => d.kind == PotentialKind::Pe,
        None => is_pe_name(name),
    }
}
