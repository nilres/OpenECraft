//! What a placed symbol is for the simulation: the paths between its connection
//! points (switching poles, loads, sources) and what moves its device.

use crate::model::{Project, SymbolInst};
use crate::parts::{kind_of_symbol, FnKind};
use crate::symbols::{self, ContactKind, Func, SymbolDef};

/// What sets the state of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Drive {
    /// Nothing: a load, a source, contacts without their coil.
    None,
    /// Operated by hand: push buttons, selector and key switches.
    Hand,
    /// Position, pressure, level and proximity switches: set by the plant.
    Sensor,
    /// Overload relay: on while it has tripped.
    Overload,
    /// Circuit breakers, fuses, motor protection switches and disconnectors: on
    /// (closed) until they are switched off or trip.
    Protection,
    /// Relays, contactors, timers and valves: on while the coil is energised.
    Coil,
}

/// How a function follows the state of its device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    Direct,
    /// Trip contacts of a protective device: actuated while it is off.
    Inverse,
    /// Actuated the time setting after the device went on.
    OnDelay,
    /// Released the time setting after the device went off.
    OffDelay,
}

/// A path between connection points of a symbol (pin indices).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Path {
    /// Closed while the function is actuated (`closes`) or while it is not.
    Pole { a: usize, b: usize, closes: bool },
    /// Always conducting.
    Link { a: usize, b: usize },
    Load { a: usize, b: usize },
    /// Loads from each connection point to a common point (motor in star).
    Star(Vec<usize>),
    Source { plus: usize, minus: usize },
    /// Power supply: the input draws what the output delivers.
    Converter { input: (usize, usize), output: (usize, usize) },
    Transformer { primary: (usize, usize), secondary: (usize, usize) },
}

pub(super) struct Shape {
    pub kind: FnKind,
    pub paths: Vec<Path>,
    pub follow: Follow,
    pub drive: Drive,
    /// Stays where it was put (hand-operated devices).
    pub latching: bool,
    /// Contact of a protective device that signals its tripping.
    pub trip: bool,
}

fn contact_fn(kind: ContactKind) -> FnKind {
    match kind {
        ContactKind::No => FnKind::No,
        ContactKind::Nc => FnKind::Nc,
        ContactKind::Changeover => FnKind::Changeover,
        ContactKind::MainNo => FnKind::MainContact,
        ContactKind::NoOnDelay => FnKind::NoOnDelay,
        ContactKind::NcOnDelay => FnKind::NcOnDelay,
        ContactKind::NoOffDelay => FnKind::NoOffDelay,
        ContactKind::NcOffDelay => FnKind::NcOffDelay,
    }
}

/// The function kind of a placed symbol: of the function definition assigned to it,
/// otherwise of its symbol.
pub(super) fn kind_of(prj: &Project, s: &SymbolInst, def: &SymbolDef) -> Option<FnKind> {
    let assigned = if s.function_def.is_empty() { None } else { crate::functions::get(prj, &s.function_def).map(|d| d.kind).filter(|k| *k != FnKind::Generic) };
    assigned.or_else(|| kind_of_symbol(&s.sym)).or(match def.func {
        Func::Aux(k) => Some(contact_fn(k)),
        _ => None,
    })
}

/// Designation of a connection point: of the placed symbol, otherwise of its definition.
pub(super) fn designation<'a>(s: &'a SymbolInst, def: &'a SymbolDef, pin: usize) -> &'a str {
    match s.pins.get(pin).map(|d| d.trim()).filter(|d| !d.is_empty()) {
        Some(d) => d,
        None => def.pins.get(pin).map(|p| p.label).unwrap_or(""),
    }
}

fn is_pe(name: &str) -> bool {
    name.eq_ignore_ascii_case("PE") || name.eq_ignore_ascii_case("PEN")
}

/// The poles of a symbol: its connection points in pairs, one above the other.
pub(super) fn pairs(def: &SymbolDef) -> Vec<(usize, usize)> {
    if def.pins.len() == 2 {
        return vec![(0, 1)];
    }
    let same = |i: usize, j: usize| (def.pins[i].pos.x - def.pins[j].pos.x).abs() < 0.01;
    let mut out = Vec::new();
    for i in 0..def.pins.len() {
        let column: Vec<usize> = (0..def.pins.len()).filter(|&j| same(i, j)).collect();
        if let [a, b] = column[..] {
            if a == i && def.pins[a].pos.y != def.pins[b].pos.y {
                out.push(if def.pins[a].pos.y < def.pins[b].pos.y { (a, b) } else { (b, a) });
            }
        }
    }
    out
}

fn poles(def: &SymbolDef, closes: bool) -> Vec<Path> {
    pairs(def).into_iter().map(|(a, b)| Path::Pole { a, b, closes }).collect()
}

/// Common, normally closed and normally open connection of a changeover contact.
fn changeover() -> Vec<Path> {
    vec![Path::Pole { a: 0, b: 1, closes: false }, Path::Pole { a: 0, b: 2, closes: true }]
}

fn contact(def: &SymbolDef, kind: ContactKind) -> Vec<Path> {
    match kind.base() {
        ContactKind::Changeover if def.pins.len() >= 3 => changeover(),
        ContactKind::Nc => poles(def, false),
        _ => poles(def, true),
    }
}

/// Contact of a switch: a single or several poles, a changeover or the crossed blades
/// of an intermediate switch.
fn switch(s: &SymbolInst, def: &SymbolDef, nc: bool) -> Vec<Path> {
    let named = |name: &str| (0..def.pins.len()).find(|&i| designation(s, def, i).eq_ignore_ascii_case(name));
    if let (Some(a), Some(b), true) = (named("BN"), named("BK"), def.pins.len() > 2) {
        return vec![Path::Pole { a, b, closes: !nc }];
    }
    match def.pins.len() {
        3 => changeover(),
        4 if symbols::iec_equivalent(&s.sym).unwrap_or(&s.sym) == "co_inter" => vec![
            Path::Pole { a: 0, b: 3, closes: false },
            Path::Pole { a: 1, b: 2, closes: false },
            Path::Pole { a: 0, b: 2, closes: true },
            Path::Pole { a: 1, b: 3, closes: true },
        ],
        _ => poles(def, !nc),
    }
}

/// The connection points of a load that carry current: not the protective conductor.
fn conductors(s: &SymbolInst, def: &SymbolDef) -> Vec<usize> {
    (0..def.pins.len()).filter(|&i| !is_pe(designation(s, def, i))).collect()
}

/// A load between two connection points, between three phases (star) or of three
/// windings with both ends brought out.
fn load(s: &SymbolInst, def: &SymbolDef) -> Vec<Path> {
    let pins = conductors(s, def);
    if let [a, b] = pins[..] {
        return vec![Path::Load { a, b }];
    }
    let phases: Vec<usize> = pins.iter().copied().filter(|&i| !designation(s, def, i).eq_ignore_ascii_case("N")).collect();
    match phases.len() {
        3 => vec![Path::Star(phases)],
        6 => pairs(def).into_iter().filter(|(a, b)| phases.contains(a) && phases.contains(b)).map(|(a, b)| Path::Load { a, b }).collect(),
        _ => Vec::new(),
    }
}

const PLUS: [&str; 6] = ["L+", "+", "V+", "24V", "+24V", "DC+"];
const MINUS: [&str; 6] = ["M", "-", "V-", "0V", "L-", "DC-"];

/// A power supply: an input of two or three conductors and one direct voltage output.
/// Chargers, inverters and solar charge controllers (several inputs and outputs, a
/// direct voltage input) are not simulated.
fn converter(s: &SymbolInst, def: &SymbolDef) -> Vec<Path> {
    let find = |names: &[&str]| (0..def.pins.len()).find(|&i| names.contains(&designation(s, def, i)));
    let (Some(plus), Some(minus)) = (find(&PLUS), find(&MINUS)) else { return Vec::new() };
    let input: Vec<usize> = conductors(s, def).into_iter().filter(|&i| i != plus && i != minus).collect();
    let direct = input.iter().any(|&i| designation(s, def, i).ends_with(['+', '-']));
    match input[..] {
        [a, b] | [a, b, _] if !direct => vec![Path::Converter { input: (a, b), output: (plus, minus) }],
        _ => Vec::new(),
    }
}

fn links(def: &SymbolDef) -> Vec<Path> {
    pairs(def).into_iter().map(|(a, b)| Path::Link { a, b }).collect()
}

fn hand(s: &SymbolInst, def: &SymbolDef, kind: FnKind, nc: bool) -> Shape {
    let stays = matches!(kind, FnKind::SwitchNo | FnKind::SwitchNc | FnKind::Changeover) || symbols::latching(&s.sym);
    Shape { kind, paths: switch(s, def, nc), follow: Follow::Direct, drive: Drive::Hand, latching: stays, trip: false }
}

fn main_function(s: &SymbolInst, def: &SymbolDef, kind: FnKind) -> Option<Shape> {
    use FnKind as K;
    let shape = |paths: Vec<Path>, drive: Drive| Shape { kind, paths, follow: Follow::Direct, drive, latching: true, trip: false };
    Some(match kind {
        K::PushbuttonNo | K::SwitchNo | K::Changeover => hand(s, def, kind, false),
        K::PushbuttonNc | K::SwitchNc => hand(s, def, kind, true),
        K::Sensor => shape(switch(s, def, false), Drive::Sensor),
        K::SensorNc => shape(switch(s, def, true), Drive::Sensor),
        K::Disconnector3 | K::Breaker1 | K::Breaker2 | K::Breaker3 | K::Breaker4 | K::MotorProtection | K::Fuse | K::Fuse3 | K::ResidualCurrent => shape(poles(def, true), Drive::Protection),
        K::Overload => shape(links(def), Drive::Overload),
        K::FrequencyConverter | K::SoftStarter => shape(links(def), Drive::None),
        K::CurrentTransformer if def.pins.len() >= 2 => shape(vec![Path::Link { a: 0, b: 1 }], Drive::None),
        K::Meter if s.sym.starts_with("ammeter") => shape(vec![Path::Link { a: 0, b: 1 }], Drive::None),
        K::Meter if s.sym == "kwh3" => shape(links(def), Drive::None),
        K::Coil | K::Valve | K::Brake if def.pins.len() >= 2 => shape(vec![Path::Load { a: 0, b: 1 }], Drive::Coil),
        K::Signal | K::Heater | K::Motor1 | K::MotorDc | K::Motor3 => shape(load(s, def), Drive::None),
        K::PowerSupply => shape(converter(s, def), Drive::None),
        K::Transformer if def.pins.len() == 4 => shape(vec![Path::Transformer { primary: (0, 1), secondary: (2, 3) }], Drive::None),
        K::Battery | K::PvGenerator if def.pins.len() >= 2 => shape(vec![Path::Source { plus: 0, minus: 1 }], Drive::None),
        _ => return None,
    })
}

/// The paths and the drive of a placed symbol; `None` for symbols that take no part
/// (terminals and plugs are joined by the netlist, graphics have no connections).
pub(super) fn shape(prj: &Project, s: &SymbolInst, def: &SymbolDef) -> Option<Shape> {
    let kind = kind_of(prj, s, def);
    let shape = match def.func {
        Func::Aux(k) => {
            let follow = match k.delay() {
                Some(true) => Follow::OnDelay,
                Some(false) => Follow::OffDelay,
                None => Follow::Direct,
            };
            let key = symbols::iec_equivalent(&s.sym).unwrap_or(&s.sym);
            Shape { kind: kind.unwrap_or(contact_fn(k)), paths: contact(def, k), follow, drive: Drive::None, latching: true, trip: key == "ol_nc" }
        }
        Func::Main { .. } | Func::Auxiliary => main_function(s, def, kind?)?,
        _ => return None,
    };
    (!shape.paths.is_empty()).then_some(shape)
}
