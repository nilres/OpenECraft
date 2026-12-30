//! Electrical sizing: current-carrying capacity of the wires behind protective
//! devices (IEC 60204-1, table 6, installation method B2, copper, PVC, 40 °C,
//! corrected for the installation conditions of the project) and the voltage drop of
//! cables to their loads. Rated currents come from the parts (`Current` field, e.g.
//! "16 A" or the setting range "2.5 - 4 A") unless one is set for the device ([`crate::ratings`]); fuse bases and
//! fuse switch disconnectors protect at the rated current of the fuse links put into them ([`FUSE_LINK`]). Every wire
//! counts with its own cross-section; what cannot be checked (no cross-section, one the table
//! does not have, no rated current, no length) is not verified, which is a warning.

use std::borrow::Cow;
use crate::electrical::{Conditions, ConditionsExt};
use openecraft_i18n::{tr_const, tr_fmt};
use crate::model::*;
pub use crate::units::{check_rating, output_voltage, parse_current, parse_voltage};
use crate::netlist::{Connection, Net, Netlist, PinRef};
use crate::functions::kind_of;
use crate::parts::{FnKind, Part};
use crate::potentials::{joined_net, short_between, Source};
use crate::ratings::{hand_set, keep_device_symbols, keep_symbols, main_part, settle, settled, OwnRatings};
pub use crate::functions::{declared_partner, primary_partner};
use crate::issue::{Issue, IssueText, Severity, Verdict};
use crate::symbols::{ContactKind, Func};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
pub use motors::{motor_overloads, overload_setting, relay_wires, MotorOverload};
use draws::{Draw, Open, Search};
pub use draws::Idle;
use parallel::{Parallel, Share};

#[cfg(test)]
thread_local! {
    /// How many connection points, connections and symbols the walks looked at on this thread.
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts them, for the tests.
#[cfg(test)]
fn step(n: usize) {
    STEPS.with(|s| s.set(s.get() + n));
}

mod draws;
mod joined;
mod motors;
mod parallel;
mod voltage;

/// Current-carrying capacity (A) per cross-section (mm²), IEC 60204-1 table 6, B2.
const AMPACITY: [(f32, f32); 14] = [
    (0.75, 7.6),
    (1.0, 10.4),
    (1.5, 13.5),
    (2.5, 18.3),
    (4.0, 25.0),
    (6.0, 32.0),
    (10.0, 44.0),
    (16.0, 60.0),
    (25.0, 77.0),
    (35.0, 97.0),
    (50.0, 117.0),
    (70.0, 149.0),
    (95.0, 180.0),
    (120.0, 208.0),
];

pub use crate::model::rules::VOLTAGE_DROP_LIMIT;

/// Current-carrying capacity of a copper cross-section; `None` above the table.
/// Smaller sections than the table are scaled down from 0.75 mm².
pub fn ampacity(mm2: f32) -> Option<f32> {
    if mm2 <= 0.0 {
        return None;
    }
    if mm2 < AMPACITY[0].0 {
        return Some(AMPACITY[0].1 * mm2 / AMPACITY[0].0);
    }
    AMPACITY.iter().rev().find(|(cs, _)| mm2 >= *cs - 0.001).filter(|_| mm2 <= AMPACITY[AMPACITY.len() - 1].0 + 0.001).map(|x| x.1)
}

/// The cross-sections of the table, mm².
pub fn sections() -> impl Iterator<Item = f32> {
    AMPACITY.iter().map(|x| x.0)
}

/// Current-carrying capacity under the installation conditions of the project.
pub fn capacity(prj: &Project, mm2: f32) -> Option<f32> {
    ampacity(mm2).map(|i| i * prj.electrical.conditions.factor())
}

/// A conductor of `mm2` carries `current` under the installation conditions of the project
/// (`None`: not known, the table ends below it and its last cross-section does not carry it).
pub fn carries(prj: &Project, mm2: f32, current: f32) -> Option<bool> {
    let enough = |iz: f32| iz + 0.01 >= current;
    match capacity(prj, mm2) {
        Some(iz) => Some(enough(iz)),
        // Above the table: it carries at least what the last cross-section does.
        None => (mm2 > 0.0 && capacity(prj, AMPACITY[AMPACITY.len() - 1].0).is_some_and(enough)).then_some(true),
    }
}

/// A part of the project or the built-in catalog, a variant resolved (roadmap 2.22).
pub fn part<'a>(prj: &'a Project, number: &str) -> Option<Cow<'a, Part>> {
    crate::parts::find_part(prj, None, number)
}

pub fn device_parts<'a>(prj: &'a Project, tag: &str) -> Vec<Cow<'a, Part>> {
    prj.devices.get(tag).map(|d| d.parts.iter().filter_map(|r| part(prj, &r.number)).collect()).unwrap_or_default()
}

pub(crate) const PROTECTIVE: [FnKind; 7] =
    [FnKind::Breaker1, FnKind::Breaker2, FnKind::Breaker3, FnKind::Breaker4, FnKind::MotorProtection, FnKind::Fuse, FnKind::Fuse3];

/// A protective device by its function definition ([`kind_of`]).
pub fn is_protective(prj: &Project, s: &SymbolInst) -> bool {
    kind_of(prj, s).is_some_and(|k| PROTECTIVE.contains(&k))
}

/// The current passes through these from one designation to the next (1 → 2).
pub fn passes_current(prj: &Project, s: &SymbolInst) -> bool {
    matches!(
        kind_of(prj, s),
        Some(FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact | FnKind::Overload | FnKind::Disconnector3 | FnKind::Disconnector4 | FnKind::ResidualCurrent)
    )
        || prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Aux(ContactKind::MainNo))
        || (is_protective(prj, s) && isolates_only(prj, &s.tag))
}

/// Subgroup of the fuse links (NH, D, cylindrical) put into fuse bases and fuse switch
/// disconnectors.
pub const FUSE_LINK: &str = "Fuse link";

/// Subgroup of the solid links put into fuse bases and fuse switch disconnectors in
/// place of fuse links: the device isolates (the isolation of a transformer metering),
/// it does not protect.
pub const SOLID_LINK: &str = "Solid link";

/// A fuse base or fuse switch disconnector fitted with solid links.
pub fn isolates_only(prj: &Project, tag: &str) -> bool {
    !tag.is_empty() && device_parts(prj, tag).iter().any(|p| p.subgroup == SOLID_LINK)
}

/// The fuse link of a device (the one with the highest rated current), if it has one. It cannot be set: a current set
/// for the device counts only where the link states none.
pub fn fuse_link<'a>(prj: &'a Project, tag: &str) -> Option<Cow<'a, Part>> {
    let link = link_of(prj, tag)?;
    Some(settled(link, FnKind::Fuse, hand_set(prj, tag))).filter(|p| parse_current(&p.current).is_some())
}

/// [`fuse_link`] as its part states it.
fn link_of<'a>(prj: &'a Project, tag: &str) -> Option<Cow<'a, Part>> {
    let current = |p: &Part| crate::ratings::stated_current(p).unwrap_or(0.0);
    device_parts(prj, tag).into_iter().filter(|p| p.subgroup == FUSE_LINK).max_by(|a, b| current(a).total_cmp(&current(b)))
}

/// Rated current of a protective device: that of its fuse links, otherwise the largest
/// rated current of its protective parts ([`named_parts`]).
pub fn protective_current(prj: &Project, tag: &str) -> Option<f32> {
    rated_current(prj, tag, None)
}

/// [`protective_current`] for a caller that holds the symbol of the device already.
fn rated_current(prj: &Project, tag: &str, symbol: Option<&SymbolInst>) -> Option<f32> {
    if isolates_only(prj, tag) {
        return None;
    }
    leading_part(prj, tag, symbol).and_then(|(p, _)| parse_current(&p.current))
}

/// The protective part a device counts with, its current the one that counts ([`crate::ratings::settle`]): the fuse
/// link, otherwise the part with the highest rated current. None where the current of one of them is not known for
/// the value set for the device, or none has one.
pub(crate) fn leading_part<'a>(prj: &'a Project, tag: &str, symbol: Option<&SymbolInst>) -> Option<(Cow<'a, Part>, FnKind)> {
    let set = hand_set(prj, tag);
    let parts = named_parts(prj, tag, symbol, set);
    if let Some(link) = fuse_link(prj, tag) {
        return Some((link, parts.first().map_or(FnKind::Fuse, |x| x.1)));
    }
    // The current of its base says nothing about a link whose own cannot be read.
    if link_of(prj, tag).is_some_and(|link| settle(&link, FnKind::Fuse, set).1.is_some_and(|c| c.is_open())) {
        return None;
    }
    if parts.iter().any(|(p, k)| settle(p, *k, set).1.is_some_and(|c| c.is_open())) {
        return None;
    }
    let current = |p: &Part| parse_current(&p.current);
    parts.into_iter().map(|(p, k)| (settled(p, k, set), k)).filter(|(p, _)| current(p).is_some()).reduce(|a, b| if current(&b.0) > current(&a.0) { b } else { a })
}

/// The parts a current set for the device `tag` has to fit, as they state it: its fuse link, otherwise the
/// [`named_parts`].
pub(crate) fn protecting_parts<'a>(prj: &'a Project, tag: &str, symbol: Option<&SymbolInst>) -> Vec<(Cow<'a, Part>, FnKind)> {
    match link_of(prj, tag) {
        Some(link) => vec![(link, FnKind::Fuse)],
        None => named_parts(prj, tag, symbol, hand_set(prj, tag)),
    }
}

/// The parts of the device `tag` that protect, with their protective function, chosen
/// for the device as a whole: the parts whose function templates name a protective
/// function. Only when none does, the main part of the device ([`main_part`]) if it has
/// no function templates at all, as parts of the EPLAN Data
/// Portal come, with the function of the protective symbol the device is drawn with
/// (`symbol`, else looked up by the tag). Accessories never protect this way, and fuse
/// bases are left out of it: without templates their links cannot be told from the base.
/// A rated current set for the device is that of these parts, and enough for a device
/// that has none. As the parts state themselves; what counts of `set`,
/// the one set by hand, [`crate::ratings::settle`] tells.
fn named_parts<'a>(prj: &'a Project, tag: &str, symbol: Option<&SymbolInst>, set: Option<f32>) -> Vec<(Cow<'a, Part>, FnKind)> {
    if tag.is_empty() {
        return Vec::new();
    }
    let templated: Vec<(Cow<Part>, FnKind)> =
        device_parts(prj, tag).into_iter().filter_map(|p| p.functions.iter().find(|f| PROTECTIVE.contains(&f.kind)).map(|f| f.kind).map(|k| (p, k))).collect();
    if !templated.is_empty() {
        return templated;
    }
    let main = main_part(prj, tag).filter(|p| p.functions.is_empty());
    if main.is_none() && set.is_none() {
        return Vec::new();
    }
    let fuse = |k: &FnKind| matches!(k, FnKind::Fuse | FnKind::Fuse3);
    let kinds: Vec<FnKind> = match symbol {
        Some(s) => kind_of(prj, s).into_iter().collect(),
        None => prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == tag).filter_map(|s| kind_of(prj, s)).collect(),
    };
    let protective = || kinds.iter().copied().filter(|k| PROTECTIVE.contains(k));
    let kind = protective().find(|k| !fuse(k) && main.is_some()).or_else(|| protective().next().filter(|_| set.is_some()));
    kind.map(|k| (main.unwrap_or_default(), k)).into_iter().collect()
}

/// Smallest cross-section of the table that carries `current` under the installation
/// conditions of the project (mm²); `None` above the table.
pub fn cross_section_for(prj: &Project, current: f32) -> Option<f32> {
    AMPACITY.iter().map(|x| x.0).find(|&a| capacity(prj, a).is_some_and(|iz| iz + 0.01 >= current))
}

/// Gives the wires behind protective devices that carry less than the device lets
/// through the smallest cross-section that carries it (wires of cables keep the
/// cross-section of their cable). Returns the number of wires changed.
pub fn size_wires(prj: &mut Project) -> usize {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    // The wires of a cable core, as their connections read them from the core rows.
    let connections = crate::netlist::cored(prj, &nl, &open);
    let mut needed: BTreeMap<(usize, u64), f32> = BTreeMap::new();
    for o in loading(prj, &nl, &open, &connections).0 {
        for w in o.wires {
            let rated = needed.entry(w).or_insert(0.0);
            *rated = rated.max(o.rated);
        }
    }
    let cabled: HashSet<(usize, u64)> = {
        let cores = crate::netlist::wire_cores(&connections);
        let wires = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().map(move |w| (pi, w)));
        wires.filter(|&(pi, w)| !crate::netlist::wire_core(&cores, pi, w).0.is_empty()).map(|(pi, w)| (pi, w.id)).collect()
    };
    let mut changed = 0;
    for ((pi, wid), rated) in needed {
        let Some(mm2) = cross_section_for(prj, rated) else { continue };
        if let Some(w) = prj.pages[pi].wires.iter_mut().find(|w| w.id == wid && !cabled.contains(&(pi, wid))) {
            w.cross_section = format!("{mm2} mm²");
            changed += 1;
        }
    }
    changed
}

/// The number of the connection point of a pole as IEC 60947-1 counts them, odd on one side and the even one
/// after it on the other: written as the number (`1`), as the conductor (`L1` / `T1`, `L1` / `L1'`) or as both (`1/L1`).
/// The one place that reads it, for every walk.
pub fn designation_number(s: &SymbolInst, pin: usize) -> Option<u32> {
    pole_number(s.pins.get(pin)?)
}

/// [`designation_number`] by the label of the symbol in the library, for designations that say nothing (`IN`, `A`).
/// A pole that is named the neutral one is not one of a phase. `key`: the shipped symbol it is or is a copy of.
fn label_number(key: &str, s: &SymbolInst, pin: usize) -> Option<u32> {
    if joined::neutral_pole(s, pin) {
        return None;
    }
    pole_number(crate::symbols::builtin(key)?.pins.get(pin)?.label)
}

/// The designation is that of a pole.
fn designated(text: &str) -> bool {
    pole_number(text).is_some()
}

fn pole_number(text: &str) -> Option<u32> {
    let one = |t: &str| {
        let t = t.trim();
        if let Ok(n) = t.parse::<u32>() {
            return Some(n).filter(|n| *n > 0);
        }
        // `1L1`, `2T1`: both numberings, where they agree.
        if let Some((n, pole)) = t.split_at_checked(1).and_then(|(n, pole)| Some((n.parse::<u32>().ok()?, pole))) {
            let (side, pole) = pole.split_at_checked(1)?;
            let pole = pole.parse::<u32>().ok().filter(|p| (1..=4).contains(p))?;
            return Some(n).filter(|n| (side == "L" && *n == 2 * pole - 1) || (side == "T" && *n == 2 * pole));
        }
        let (t, out) = t.strip_suffix('\'').map_or((t, false), |t| (t, true));
        let (outgoing, pole) = match t.split_at_checked(1)? {
            ("L", "") => (out, 1),
            ("L", n) => (out, n.parse().ok()?),
            ("T", n) if !out => (true, n.parse().ok()?),
            _ => return None,
        };
        (1..=9).contains(&pole).then(|| 2 * pole - u32::from(!outgoing))
    };
    text.split('/').find_map(one)
}

/// What connection points that do not tell the sides of a device mean for the checks.
pub(crate) const UNTOLD: &str = tr_const!("{}: not verified, its connection points do not tell its line side from its load side: what is behind it is not checked");

/// A protective or pass-through device with a connected pole whose designation tells no side or no other end: every
/// walk stops there. Not for the neutral, the protective conductor and the connection points of a coil or a release.
pub(crate) fn untold(prj: &Project, nl: &Netlist, s: &SymbolInst, turned: &FeedSides) -> bool {
    let protective = is_protective(prj, s) && !isolates_only(prj, &s.tag);
    if !protective && !passes_current(prj, s) {
        return false;
    }
    let beside = |t: &str| t.eq_ignore_ascii_case("PE") || ["A1", "A2", "C1", "C2", "D1", "D2", "S1", "S2"].contains(&t);
    (0..s.pins.len()).any(|i| {
        let connected = nl.pin_net.get(&(s.id, i)).map(|&n| &nl.nets[n]).is_some_and(|n| (n.pins.len() > 1 || !n.wires.is_empty()) && !crate::potentials::is_protective(prj, &n.name));
        let silent = through_partner(prj, s, i).is_none() || (protective && on_line_side(s, i, turned).is_none());
        connected && silent && !joined::neutral_pole(s, i) && !beside(s.pins[i].trim())
    })
}

/// The devices at a phase or a plus potential, over protective devices and contacts too, that a symbol of the project
/// stands for whose kind nothing tells: no walk knows whether they protect, pass the current on or draw it. A function
/// definition assigned settles it, a generic one too (the user says it is none of the kinds), and so does a stated
/// consumption: that is a load.
fn unknown_kinds(prj: &Project, nl: &Netlist) -> Vec<(IssueText, (usize, u64))> {
    let own = |s: &SymbolInst| {
        !s.tag.is_empty()
            && !s.is_placement()
            && prj.function_of(s).function_def.is_empty()
            && kind_of(prj, s).is_none()
            && prj.draws_own(s)
            && prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Main { .. }))
            && crate::ratings::consumption_at(prj, &s.tag, None).is_none()
    };
    let candidates: Vec<(usize, &SymbolInst)> =
        prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(|(pi, p)| p.symbols.iter().filter(|s| own(s)).map(move |s| (pi, s))).collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    let live = crate::electrical::live(prj, nl);
    let mut told = BTreeSet::new();
    candidates
        .into_iter()
        .filter(|(_, s)| (0..s.pins.len()).any(|i| nl.pin_net.get(&(s.id, i)).is_some_and(|n| live.contains_key(n))) && told.insert(s.tag.as_str()))
        .map(|(pi, s)| {
            let text = tr_const!("{}: not verified, neither its symbol nor a function definition tells what kind of device it is: the calculations do not know whether it protects, switches or draws a current");
            (IssueText::new(text, &[&s.tag]), (pi, s.id))
        })
        .collect()
}

/// The function definition of the symbol passes the current and has pairs of its own that
/// do not fit it ([`crate::functions::fitting_pairs`]): they are not used.
pub fn unfitting_pairs(prj: &Project, s: &SymbolInst) -> bool {
    crate::functions::meant_by(prj, s).is_some_and(|d| crate::functions::passes_through(d.kind) && !crate::functions::fitting_pairs(prj, d))
}

/// The conductor passes through from `pin` to this one, whatever the kind of the device:
/// the other end of the primary of a current transformer, a pair declared by the
/// function definition ([`declared_partner`]).
pub fn conductor_partner(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    primary_partner(prj, s, pin).or_else(|| declared_partner(prj, s, pin))
}

/// [`partner_pin`] with the pairs declared by the function definition first.
pub fn through_partner(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    conductor_partner(prj, s, pin).or_else(|| partner_pin(prj, s, pin))
}

/// Pin of the other side of a pass-through or protective device (1 ↔ 2, 3 ↔ 4 …),
/// the other end of the primary of a current transformer.
pub fn partner_pin(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    if let Some(j) = primary_partner(prj, s, pin) {
        return Some(j);
    }
    let origin = prj.origin_symbol(&s.sym);
    [false, true].into_iter().find_map(|by_label| {
        let number = |pin: usize| if by_label { label_number(origin, s, pin) } else { designation_number(s, pin) };
        let d = number(pin)?;
        let partner = if d % 2 == 1 { d + 1 } else { d - 1 };
        (0..s.pins.len()).find(|&j| number(j) == Some(partner))
    })
}

/// The side each device is fed at, which every walk that asks for it takes from here ([`on_line_side`]): made by
/// [`fed_at_even`] alone, so that none assumes the odd side.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedSides {
    even: BTreeSet<u64>,
    /// The symbols a potential feeds: of the others the side is only taken to be the odd one.
    fed: BTreeSet<u64>,
    /// The connection points (symbol, point) the potential reaches first and those behind them, whatever they are named.
    entered: BTreeSet<(u64, usize)>,
    left: BTreeSet<(u64, usize)>,
    /// The project's own symbols that are copies, with the keys of what they are copies of.
    copies: BTreeMap<String, String>,
}

impl FeedSides {
    /// Ids of the symbols fed at their even connection points.
    pub fn at_even(&self) -> &BTreeSet<u64> {
        &self.even
    }

    /// The symbol `key` is or is a copy of ([`Project::origin_symbol`]).
    fn origin<'a>(&'a self, key: &'a str) -> &'a str {
        self.copies.get(key).map_or(key, String::as_str)
    }

    /// The drawing tells the side this symbol is fed at.
    pub(crate) fn knows(&self, s: &SymbolInst) -> bool {
        self.fed.contains(&s.id)
    }

    /// The point faces the potential that feeds the device (`None`: the drawing does not tell).
    pub(crate) fn faces_supply(&self, s: &SymbolInst, pin: usize) -> Option<bool> {
        let at = (s.id, pin);
        on_line_side(s, pin, self).filter(|_| self.knows(s)).or_else(|| self.entered.contains(&at).then_some(true)).or_else(|| self.left.contains(&at).then_some(false))
    }
}

/// The connection point is the live output of a power supply: the plus where the symbol has one only, the second one
/// of a DC converter (`L+'`), the phase of an inverter; or that of a converter or a soft starter to its motor. A supply that works both ways (`psu_bidir`) does not tell.
pub(crate) fn supply_output(prj: &Project, s: &SymbolInst, pin: usize) -> bool {
    let name = |i: usize| s.pins[i].trim();
    let plus = |i: usize| matches!(name(i), "L+" | "+" | "V+" | "24V" | "+24V");
    let named = pin < s.pins.len() && (plus(pin) || matches!(name(pin), "L+'" | "L" | "U" | "V" | "W" | "T1" | "T2" | "T3" | "2T1" | "4T2" | "6T3"));
    if !named {
        return false;
    }
    match kind_of(prj, s) {
        Some(FnKind::FrequencyConverter) => return matches!(name(pin), "U" | "V" | "W"),
        Some(FnKind::SoftStarter) => return name(pin).contains('T'),
        Some(FnKind::PowerSupply) => {}
        _ => return false,
    }
    let second = (0..s.pins.len()).any(|i| name(i) == "L+'");
    match prj.origin_symbol(&s.sym) {
        "psu_bidir" => false,
        "psu_dcac" => name(pin) == "L",
        _ => name(pin) == "L+'" || (plus(pin) && !second && (0..s.pins.len()).filter(|&i| plus(i)).count() == 1),
    }
}

/// The connection point is the minus of a power supply: the return of what it feeds.
pub(crate) fn supply_minus(prj: &Project, s: &SymbolInst, pin: usize) -> bool {
    s.pins.get(pin).is_some_and(|p| matches!(p.trim(), "M" | "M'" | "-")) && kind_of(prj, s) == Some(FnKind::PowerSupply)
}

/// The keys of the project's own symbols with those of the symbols they are copies of.
fn copies_of(prj: &Project) -> BTreeMap<String, String> {
    prj.own_symbols().into_iter().map(|u| (u.key.clone(), prj.origin_symbol(&u.key).to_string())).filter(|(key, origin)| key != origin).collect()
}

/// Which symbols are fed at their even connection points (drawn with
/// the supply at 2, 4, 6, as a switch through which the power flows upwards): walking
/// breadth first from the phase and plus potentials through protective and pass-through
/// devices and the primaries of current transformers, each device is reached first
/// at the side that faces the supply.
pub fn fed_at_even(prj: &Project, nl: &Netlist) -> FeedSides {
    use crate::model::potentials::PotentialKind::{DcPlus, L};
    let phase = |name: &str| matches!(crate::potentials::net_kind(prj, name), L | DcPlus);
    let mut queue: VecDeque<usize> = nl.nets.iter().enumerate().filter(|(_, n)| n.named && phase(crate::potentials::common_name(prj, n).unwrap_or(&n.name))).map(|(i, _)| i).collect();
    // A power supply feeds what is behind it, also where no plus is drawn.
    let supplies = prj.pages.iter().flat_map(|p| &p.symbols).flat_map(|s| (0..s.pins.len()).filter(|&i| supply_output(prj, s, i)).filter_map(|i| nl.pin_net.get(&(s.id, i)).copied()));
    queue.extend(supplies.collect::<Vec<_>>());
    // Many supplies feed one net: each net once.
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    queue.retain(|&n| seen.insert(n));
    let mut out = FeedSides { even: BTreeSet::new(), fed: BTreeSet::new(), entered: BTreeSet::new(), left: BTreeSet::new(), copies: copies_of(prj) };
    while let Some(n) = queue.pop_front() {
        #[cfg(test)]
        step(nl.nets[n].pins.len());
        for p in &nl.nets[n].pins {
            let s = &prj.pages[p.page].symbols[p.sym];
            if !passes_current(prj, s) && !is_protective(prj, s) && conductor_partner(prj, s, p.pin).is_none() {
                continue;
            }
            let Some(j) = through_partner(prj, s, p.pin) else { continue };
            if let Some(d) = designation_number(s, p.pin).or_else(|| label_number(prj.origin_symbol(&s.sym), s, p.pin)) {
                if out.fed.insert(s.id) && d % 2 == 0 {
                    out.even.insert(s.id);
                }
            }
            if !out.left.contains(&(s.id, p.pin)) {
                out.entered.insert((s.id, p.pin));
                out.left.insert((s.id, j));
            }
            if let Some(&m) = nl.pin_net.get(&(s.id, j)) {
                if seen.insert(m) {
                    queue.push_back(m);
                }
            }
        }
    }
    out
}

/// The connection point `pin` is on the line side of its device (`None`: its designation does
/// not tell): the odd designations, the even ones of a device fed at them
/// (`turned`, [`fed_at_even`]). Without a number the label of the symbol tells it where a potential feeds the device.
pub fn on_line_side(s: &SymbolInst, pin: usize, turned: &FeedSides) -> Option<bool> {
    designation_number(s, pin).or_else(|| label_number(turned.origin(&s.sym), s, pin).filter(|_| turned.knows(s))).map(|d| (d % 2 == 1) != turned.even.contains(&s.id))
}

/// Nets (of the netlist with bridged terminals) behind a protective device symbol:
/// from its load side ([`on_line_side`]) through main contacts and overload relays.
pub fn protected_nets(prj: &Project, nl: &Netlist, page: usize, sym: usize, turned: &FeedSides) -> BTreeSet<usize> {
    let s = &prj.pages[page].symbols[sym];
    let mut todo: Vec<usize> =
        (0..s.pins.len()).filter(|&i| on_line_side(s, i, turned) == Some(false)).filter_map(|i| nl.pin_net.get(&(s.id, i)).copied()).collect();
    let mut seen = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        for p in &nl.nets[n].pins {
            let other = &prj.pages[p.page].symbols[p.sym];
            if other.id == s.id {
                continue;
            }
            if let Some(&m) = conductor_partner(prj, other, p.pin).and_then(|j| nl.pin_net.get(&(other.id, j))) {
                todo.push(m);
                continue;
            }
            if !passes_current(prj, other) {
                continue;
            }
            if let Some(&m) = partner_pin(prj, other, p.pin).and_then(|j| nl.pin_net.get(&(other.id, j))) {
                todo.push(m);
            }
        }
    }
    seen
}

/// A wire or cable whose cross-section carries less than its protective device lets through.
#[derive(Clone, Debug, PartialEq)]
pub struct Overload {
    pub device: String,
    pub rated: f32,
    pub cross_section: String,
    pub ampacity: f32,
    /// The first of `wires`.
    pub target: (usize, u64),
    /// The wires (page, id) of the connection that have this cross-section and are not protected otherwise.
    pub wires: Vec<(usize, u64)>,
}

/// The wires (page, id) of a connection with the cross-section each is made with: its own, that of
/// its cable core or cable, of its run, its connection class, its potential, the project default
/// ([`crate::potentials::net_values`]).
fn wire_sections(prj: &Project, nl: &Netlist, net: &Net, cores: &crate::netlist::WireCores, passed: &mut HashMap<usize, Option<String>>) -> Vec<((usize, u64), String)> {
    let mut values: HashMap<u64, crate::potentials::WireProps> = crate::potentials::net_values(prj, nl, net, passed).into_iter().collect();
    net.wires
        .iter()
        .filter_map(|&(pi, id)| {
            let mut props = values.remove(&id)?;
            // A core only its row in the cable names, not the wire.
            if let Some(&(cable, core)) = cores.get(&(pi, id)) {
                let w = prj.pages[pi].wires.iter().find(|w| w.id == id)?;
                if w.cable.is_empty() {
                    props = crate::potentials::core_props(prj, cable, core, Some(w), props);
                }
            }
            // A short circuit has no definition; the default is not what its wires are made with.
            if props.cross_section_source == Source::Default && joined_net(nl, &props.potential).is_some_and(|n| short_between(prj, n).is_some()) {
                props.cross_section.clear();
            }
            Some(((pi, id), props.cross_section))
        })
        .collect()
}

/// The rated current of the protective devices other than `tag` whose line side is among
/// `pins` of a connection (`None`: there is none): the conductor to them is protected
/// against overload at its end (IEC 60364-4-43, 433.2.2), as a tap from a busbar to a
/// circuit breaker is. Not when it feeds the line side of a contact or switch too, or
/// of a protective device without a rated current (a fuse switch with solid links,
/// which may be fed from either side, is neither). An overload relay counts with its setting, also
/// behind a contactor ([`motors::relay_ahead`]).
fn protected_at_end(prj: &Project, nl: &Netlist, pins: &[PinRef], tag: &str, turned: &FeedSides) -> Option<f32> {
    let mut rated: Option<f32> = None;
    for p in pins {
        let s = &prj.pages[p.page].symbols[p.sym];
        if s.tag == tag || on_line_side(s, p.pin, turned) != Some(true) {
            continue;
        }
        if let Some(set) = motors::relay_ahead(prj, nl, *p, turned, &mut BTreeSet::new()) {
            rated = Some(rated.map_or(set, |x| x.max(set)));
        } else if is_protective(prj, s) && !isolates_only(prj, &s.tag) && !s.tag.is_empty() {
            let r = rated_current(prj, &s.tag, Some(s))?;
            rated = Some(rated.map_or(r, |x| x.max(r)));
        } else if (passes_current(prj, s) || declared_partner(prj, s, p.pin).is_some()) && !is_protective(prj, s) {
            return None;
        }
    }
    rated
}

/// Wire `wire` of the connection `net` behind `tag` is protected against overload at its end: all
/// that is fed through it are protective devices of at most `iz` A ([`protected_at_end`]), or surge
/// protective devices alone, which draw no load current (a tap straight from a busbar to them). The
/// connection is cut at the wire, so that a tap is not taken as protected by a device another
/// branch leads to; where the drawing does not tell the sides, the whole connection counts.
fn protected_ahead(prj: &Project, nl: &Netlist, net: &Net, tag: &str, turned: &FeedSides, wire: (usize, u64), iz: f32) -> bool {
    let within = |pins: &[PinRef]| protected_at_end(prj, nl, pins, tag, turned).is_some_and(|r| r <= iz + 0.01);
    let surge = |p: &PinRef| kind_of(prj, &prj.pages[p.page].symbols[p.sym]) == Some(FnKind::SurgeProtection);
    // Most connections end at no smaller device at all.
    if !net.pins.iter().any(|p| surge(p) || within(&[*p])) {
        return false;
    }
    let Some(sides) = crate::wirenum::cut(prj, net, wire) else { return within(&net.pins) };
    let symbol = |p: &PinRef| &prj.pages[p.page].symbols[p.sym];
    // The current comes from the device, the load side of another or an unknown side of a pass-through device ...
    let feeds = |p: &PinRef| {
        let s = symbol(p);
        let through = passes_current(prj, s) || is_protective(prj, s) || conductor_partner(prj, s, p.pin).is_some();
        s.tag == tag || (through && on_line_side(s, p.pin, turned) != Some(true))
    };
    let known = net.pins.iter().any(feeds);
    // ... else over a terminal or from another page.
    let source = |p: &PinRef| if known { feeds(p) } else { prj.symbol(&symbol(p).sym).is_none_or(|d| symbol(p).func(&d).is_feedthrough() || !symbol(p).func(&d).has_tag()) };
    sides.iter().all(|(a, b)| [a, b].into_iter().any(|side| !side.iter().any(source) && (within(side) || (!side.is_empty() && side.iter().all(surge)))))
}

/// Connections behind protective devices with a cross-section too small for the
/// rated current of the device; not those protected at their end by a smaller device
/// ([`protected_ahead`]). A connection drawn with several cross-sections is checked at each.
pub fn overloads(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Overload> {
    loading(prj, nl, open, &crate::netlist::cored(prj, nl, open)).0
}

/// A check that is not verified and the wire (page, id) it is about.
pub type Unverified = (IssueText, (usize, u64));

/// What [`overloads`] cannot check, with the wire it is about: wires without a cross-section or with
/// one the table does not have, protective devices without a rated current.
pub fn unverified(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Unverified> {
    loading(prj, nl, open, &crate::netlist::cored(prj, nl, open)).1
}

/// [`overloads`] and [`unverified`]; `conns`: the connections of the project, those of the cables at least.
fn loading(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> (Vec<Overload>, Vec<Unverified>) {
    let _kept = keep_symbols(prj);
    let (mut out, mut unknown) = (Vec::new(), Vec::<Unverified>::new());
    let turned = fed_at_even(prj, nl);
    let cores = crate::netlist::wire_cores(conns);
    let (mut sections, mut passed) = (HashMap::new(), HashMap::new());
    let relays = motors::behind_relays(prj, nl, &turned);
    let parallel = Parallel::new(prj, conns);
    let mut told: HashSet<(String, String)> = HashSet::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        if crate::cancel::cancelled() {
            break;
        }
        for (si, s) in pg.symbols.iter().enumerate() {
            if !s.tag.is_empty() && untold(prj, nl, s, &turned) && told.insert((s.tag.clone(), UNTOLD.into())) {
                let wire = (0..s.pins.len()).filter_map(|i| nl.pin_net.get(&(s.id, i))).flat_map(|&n| &nl.nets[n].wires).next();
                unknown.extend(wire.map(|w| (IssueText::new(UNTOLD, &[&s.tag]), *w)));
            }
            if !is_protective(prj, s) || s.tag.is_empty() || isolates_only(prj, &s.tag) {
                continue;
            }
            // Each once for a device and a cross-section.
            let mut not_verified = |text: &'static str, cs: &str, wire: (usize, u64)| {
                if told.insert((s.tag.clone(), format!("{text}{cs}"))) {
                    let args: [&dyn std::fmt::Display; 2] = [&s.tag, &cs];
                    unknown.push((IssueText::new(text, &args[..if cs.is_empty() { 1 } else { 2 }]), wire));
                }
            };
            let nets = protected_nets(prj, nl, pi, si, &turned);
            let Some(rated) = rated_current(prj, &s.tag, Some(s)) else {
                if let Some(&wire) = nets.iter().flat_map(|&n| &nl.nets[n].wires).next() {
                    match crate::ratings::unsettled(prj, &s.tag) {
                        Some(text) => {
                            if told.insert((s.tag.clone(), String::new())) {
                                unknown.push((text, wire));
                            }
                        }
                        None => not_verified(tr_const!("{}: not verified, rated current missing: the wires behind it are not checked"), "", wire),
                    }
                }
                continue;
            };
            let mut checked: HashSet<usize> = HashSet::new();
            for n in nets {
                // Behind an overload relay its setting counts.
                let relay = relays.get(&n);
                let rated = relay.copied().flatten().map_or(rated, |set| set.min(rated));
                for (_, wid) in &nl.nets[n].wires {
                    let Some(&on) = open.wire_net.get(wid) else { continue };
                    if !checked.insert(on) {
                        continue;
                    }
                    let mut thin: Vec<Overload> = Vec::new();
                    for (wire, cs) in sections.entry(on).or_insert_with(|| wire_sections(prj, nl, &open.nets[on], &cores, &mut passed)).iter() {
                        let mm2 = crate::production::cross_section_mm2(cs);
                        match mm2.and_then(|a| carries(prj, a, rated)) {
                            Some(true) => {}
                            Some(false) => {
                                let iz = mm2.and_then(|a| capacity(prj, a)).unwrap_or(0.0);
                                if protected_ahead(prj, nl, &open.nets[on], &s.tag, &turned, *wire, iz) {
                                    continue;
                                }
                                if relay == Some(&None) {
                                    not_verified(tr_const!("{}: not verified, no setting of the overload relay in front of the wires of {} behind it"), cs, *wire);
                                    continue;
                                }
                                let iz = match parallel.wire(*wire) {
                                    Some(Share::Alike(n)) if iz * n as f32 + 0.01 >= rated => continue,
                                    Some(Share::Alike(n)) => iz * n as f32,
                                    None if !parallel::in_a_ring(prj, &open.nets[on], *wire) => iz,
                                    _ => {
                                        not_verified(tr_const!("{}: not verified, conductors of {} in parallel or in a ring behind it, how the current divides is not known"), cs, *wire);
                                        continue;
                                    }
                                };
                                match thin.iter_mut().find(|o| o.cross_section == *cs) {
                                    Some(o) => o.wires.push(*wire),
                                    None => thin.push(Overload { device: s.tag.clone(), rated, cross_section: cs.clone(), ampacity: iz, target: *wire, wires: vec![*wire] }),
                                }
                            }
                            None if cs.trim().is_empty() => not_verified(tr_const!("{}: not verified, cross-section of wires behind it missing"), "", *wire),
                            None => not_verified(tr_const!("{}: not verified, no current-carrying capacity known for the cross-section {} behind it"), cs, *wire),
                        }
                    }
                    out.extend(thin);
                }
            }
        }
    }
    (out, unknown)
}

/// Voltage drop of a cable to its load.
#[derive(Clone, Debug, PartialEq)]
pub struct CableDrop {
    pub cable: String,
    pub length: f32,
    pub cross_section: String,
    /// The loads behind it that count on the conductor that carries most; empty: none has a rated current.
    pub load: String,
    /// The same with their currents, A.
    pub loads: Vec<(String, f32)>,
    /// The socket outlets behind it, of which the largest counts, at most with what the protective device in front
    /// leaves beside the other loads.
    pub outlets: usize,
    /// Why nothing flows over it, for a cable without a load.
    pub idle: Option<Idle>,
    /// Only return conductors: what comes back over them is not added.
    pub returning: bool,
    /// A load at the cable's ends whose parts state no rated current.
    pub unrated: Option<String>,
    /// A load that does not state what it draws; one that states what its contacts carry only where that is more than
    /// the cable allows.
    pub unstated: Option<String>,
    /// The source of the cable, which gives more than the cable allows, where nothing else is known of its loads.
    pub source: Option<String>,
    /// Loads on both sides, more than the cable allows, and the drawing does not tell which of them it feeds.
    pub undirected: bool,
    /// No potential feeds it: the side it is fed at is taken from the designations of what it is connected to.
    pub assumed: bool,
    /// A protective device fed over it, or without a load at its ends a load that may be: what flows there is
    /// not known, also beside a load that is.
    pub behind: Option<String>,
    /// Loads of a stated coil power without the voltage of the coil or its circuit.
    pub no_voltage: Option<String>,
    /// Loads at a higher voltage than their rated one: name, rated and connected voltage, V.
    pub above: Vec<(String, u16, u16)>,
    /// Loads on phases whose voltage, V, does not fit the supply of the project ([`Self::supply`]).
    pub against_supply: Vec<(String, u16)>,
    /// The voltage of the supply of the project, V.
    pub supply: f32,
    /// Terminals drawn several times and fed apart: with the loads at their other drawings it would be too much.
    pub apart: Option<String>,
    /// The drawing does not tell what it connects ([`joined::Joined::untraced`]).
    pub untraced: bool,
    pub current: Option<f32>,
    pub voltage: Option<f32>,
    pub three_phase: bool,
    /// Voltage drop in V and in % of the voltage.
    pub drop: Option<(f32, f32)>,
    /// Current-carrying capacity, of the cables in parallel together.
    pub ampacity: Option<f32>,
    /// It is in parallel with cables of another cross-section or length, or with some cores only: how the
    /// current divides is not known.
    pub uneven: bool,
    /// The cable carries the current of the load ([`carries`]).
    pub carries: Option<bool>,
}

impl CableDrop {
    /// Only its length is missing for the voltage drop.
    fn lacks_length(&self) -> bool {
        self.current.is_some() && !self.uneven && self.length <= 0.0
    }

    /// The data the checks need and nobody gave; nothing for a cable without a load.
    pub fn missing(&self) -> Vec<IssueText> {
        let mut out = Vec::new();
        if self.untraced {
            out.push(IssueText::new(tr_const!("{}: not verified, the drawing does not tell which connections it has"), &[&self.cable]));
            return out;
        }
        if self.unrated.as_deref() == Some("") {
            out.push(IssueText::new(tr_const!("{}: not verified, a load behind it has no designation, its rated current is not known"), &[&self.cable]));
        } else if let Some(load) = &self.unrated {
            out.push(IssueText::new(tr_const!("{}: not verified, rated current of the load {} missing"), &[&self.cable, load]));
        }
        if let Some(behind) = &self.behind {
            out.push(IssueText::new(tr_const!("{}: voltage drop not verified, {} may be fed over it, the current is not known"), &[&self.cable, behind]));
        }
        if let Some(load) = &self.unstated {
            out.push(IssueText::new(tr_const!("{}: not verified, what {} draws is not stated"), &[&self.cable, load]));
        }
        if self.returning {
            out.push(IssueText::new(tr_const!("{}: not verified, only return conductors run in it: the currents that come back over them are not added"), &[&self.cable]));
        }
        if let Some(coil) = &self.no_voltage {
            out.push(IssueText::new(tr_const!("{}: not verified, the voltage of {} is missing: its power alone gives no current"), &[&self.cable, coil]));
        }
        for (tag, rated, at) in &self.above {
            out.push(IssueText::new(tr_const!("{}: not verified, {} is rated for {} V, but connected to {} V"), &[&self.cable, tag, rated, at]));
        }
        for (tag, stated) in &self.against_supply {
            out.push(IssueText::new(tr_const!("{}: not verified, the voltage of {} is not known: its phases state {} V, the supply of the project is set to {} V"), &[&self.cable, tag, stated, &self.supply]));
        }
        if let Some(terminal) = &self.apart {
            out.push(IssueText::new(tr_const!("{}: not verified, {} has a terminal drawn several times, each fed by itself: if they are one, the loads at the others count too"), &[&self.cable, terminal]));
        }
        if let Some(source) = &self.source {
            out.push(IssueText::new(tr_const!("{}: not verified, what {} feeds over it is not known"), &[&self.cable, source]));
        }
        if self.undirected {
            out.push(IssueText::new(tr_const!("{}: not verified, the drawing does not tell from which side it is fed"), &[&self.cable]));
        }
        if self.current.is_none() {
            return out;
        }
        if self.uneven {
            out.push(IssueText::new(tr_const!("{}: not verified, in parallel with cables of another cross-section or length"), &[&self.cable]));
            return out;
        }
        if crate::production::cross_section_mm2(&self.cross_section).is_none() {
            out.push(IssueText::new(tr_const!("{}: not verified, cross-section missing or unreadable"), &[&self.cable]));
        } else if self.carries.is_none() {
            out.push(IssueText::new(tr_const!("{}: not verified, no current-carrying capacity known for its cross-section {}"), &[&self.cable, &self.cross_section]));
        }
        if self.lacks_length() {
            out.push(IssueText::new(NO_LENGTH, &[&self.cable]));
        }
        if self.voltage.is_none_or(|u| u <= 0.0) {
            out.push(IssueText::new(tr_const!("{}: voltage drop not verified, voltage of the load {} missing"), &[&self.cable, &self.load]));
        }
        out
    }

    /// The result with the voltage drop limit `limit` (%); `None` without a load.
    pub fn verdict(&self, limit: f32) -> Option<Verdict> {
        if self.current.is_none() && self.unrated.is_none() && self.unstated.is_none() && self.source.is_none() && !self.undirected && self.behind.is_none() && self.no_voltage.is_none() && self.above.is_empty() && self.against_supply.is_empty() && self.apart.is_none() && !self.returning && !self.untraced {
            return None;
        }
        let failed = self.carries == Some(false) || self.drop.is_some_and(|d| d.1 > limit);
        Some(Verdict::of(failed, !self.missing().is_empty()))
    }
}

const NO_LENGTH: &str = tr_const!("{}: voltage drop not verified, length missing");

/// Devices by name, the first few of many.
fn shortened(tags: &[&str]) -> String {
    let shown = tags.iter().take(if tags.len() > 6 { 5 } else { 6 }).copied().collect::<Vec<_>>().join(", ");
    if tags.len() > 6 { format!("{shown}, … ({})", tags.len()) } else { shown }
}

/// Voltage drop and current-carrying capacity of every cable. The loads behind it are added per conductor, all
/// running at once; the diversity factor of the project is not applied.
pub fn cable_drops(prj: &Project, conns: &[Connection]) -> Vec<CableDrop> {
    let nl = Netlist::build(prj, true);
    drops_on(prj, &nl, &Netlist::build(prj, false), conns, &fed_at_even(prj, &nl))
}

/// [`cable_drops`] with the netlists there already, with bridged terminals and without.
fn drops_on(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection], turned: &FeedSides) -> Vec<CableDrop> {
    // Every load asks for the symbols of its device.
    let _kept = keep_device_symbols(prj);
    let mut out = Vec::new();
    let parallel = Parallel::new(prj, conns);
    let joined = joined::Joined::new(prj, conns);
    let limit = crate::rules::limits(prj).voltage_drop;
    let search = Search::new(prj, conns, &joined, turned, nl, open);
    for cable in &prj.cables {
        // The loads of every cable are searched.
        if crate::cancel::cancelled() {
            break;
        }
        let on = search.conns(&cable.tag);
        let untraced = joined.untraced(cable, on);
        // Which loads are behind it is not told: what a search along the common potential finds means nothing.
        let mut found = if untraced { draws::Found::default() } else { search.behind(&cable.tag, on) };
        let of_cable = search.live_cores(&cable.tag) >= 3;
        let potential = search.potential(&cable.tag);
        let mm2 = crate::production::cross_section_mm2(&cable.cross_section);
        let (alike, uneven) = match parallel.cable(on) {
            Some(Share::Alike(n)) => (n as f32, false),
            Some(Share::Uneven) => (1.0, true),
            None => (1.0, false),
        };
        let uneven = uneven || untraced;
        let evaluate = |found: &draws::Found| {
            let (counted, sum) = found.highest(|_, i| i);
            // Three-phase where the cable and the cable at its load are (a single-phase load
            // behind a junction box on a five-core feeder draws on one phase).
            let on_three = |d: &Draw| of_cable && if d.by == cable.tag { d.cores.len() >= 3 } else { search.live_cores(d.by) >= 3 };
            let voltage_of = |d: &Draw| d.voltage;
            let largest = counted.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|x| x.0);
            let voltage = if counted.iter().all(|(d, _)| voltage_of(d).is_some()) { largest.map_or(potential, voltage_of) } else { None };
            let current = (!counted.is_empty()).then_some(sum);
            let drop = match (current, voltage, mm2) {
                (Some(_), Some(u), Some(a)) if cable.length > 0.0 && !uneven => {
                    // The part of each load, of its own voltage, added on the conductor that carries most.
                    let part = |d: &Draw, i: f32| if on_three(d) { 3f32.sqrt() } else { 2.0 } * i / alike * cable.length * prj.electrical.conditions.rho_hot() / a / voltage_of(d).unwrap_or(u);
                    let share = found.highest(part).1;
                    Some((share * u, share * 100.0))
                }
                _ => None,
            };
            let found = CableDrop {
                cable: cable.tag.clone(),
                length: cable.length,
                cross_section: cable.cross_section.clone(),
                load: shortened(&counted.iter().map(|x| x.0.tag).collect::<Vec<_>>()),
                loads: counted.iter().map(|(d, i)| (d.tag.to_string(), *i)).collect(),
                outlets: found.draws.iter().filter(|d| d.outlet).count(),
                idle: None,
                returning: false,
                unrated: found.named(Open::Unrated),
                unstated: None,
                source: None,
                undirected: false,
                assumed: found.assumed && !counted.is_empty(),
                behind: found.named(Open::Behind),
                no_voltage: found.named(Open::Voltage),
                above: found.above(),
                against_supply: found.against_supply(),
                apart: None,
                supply: prj.electrical.supply.voltage,
                current,
                voltage,
                three_phase: of_cable && counted.iter().all(|(d, _)| on_three(d)),
                drop,
                ampacity: mm2.and_then(|a| capacity(prj, a)).map(|iz| iz * alike),
                uneven,
                untraced,
                carries: mm2.zip(current).filter(|_| !uneven).and_then(|(a, i)| carries(prj, a, i / alike)),
            };
            let bound: Vec<(String, bool)> = counted.iter().filter(|(d, _)| d.bound).map(|(d, _)| (d.tag.to_string(), d.source)).collect();
            (found, bound)
        };
        let fails = |d: &CableDrop| d.carries == Some(false) || d.drop.is_some_and(|d| d.1 > limit);
        let idle = found.idle().filter(|_| !on.is_empty() && !untraced);
        // What a load can draw at most is enough to pass, not to fail: there it is left out and named.
        let (mut unstated, mut source): (BTreeSet<String>, BTreeSet<String>) = (found.open.iter().filter(|o| o.0 == Open::Unstated).map(|o| o.1.to_string()).collect(), BTreeSet::new());
        // The side it is fed at is only taken from the designations: enough for the loads of the other one too?
        let against = draws::Found { draws: std::mem::take(&mut found.against), ahead: found.ahead.clone(), ..Default::default() };
        let mut undirected = !against.draws.is_empty() && fails(&evaluate(&against).0);
        let checked = loop {
            let (d, bound) = evaluate(&found);
            let failed = fails(&d);
            if failed && found.undirected {
                // The loads of the wrong side may be the ones that fail.
                undirected = true;
                found.draws.clear();
                found.undirected = false;
                continue;
            }
            if !failed || bound.is_empty() {
                break d;
            }
            // Where its voltages contradict each other, that is the message.
            let told: Vec<String> = found.above().into_iter().map(|x| x.0).chain(found.against_supply().into_iter().map(|x| x.0)).collect();
            bound.into_iter().filter(|(tag, _)| !told.contains(tag)).for_each(|(tag, feeds)| _ = if feeds { &mut source } else { &mut unstated }.insert(tag));
            found.draws.retain(|d| !d.bound);
        };
        // A terminal drawn several times and fed apart: enough for the loads at its other drawings too?
        let mut both = found.draws.clone();
        both.extend(found.elsewhere.iter().filter(|d| !found.draws.iter().any(|x| x.tag == d.tag)).cloned());
        let all = draws::Found { draws: both, ahead: found.ahead.clone(), ..Default::default() };
        let too_much = !found.apart.is_empty() && !fails(&checked) && (found.unclear || fails(&evaluate(&all).0));
        let apart = too_much.then(|| shortened(&found.apart.iter().copied().collect::<Vec<_>>()));
        let named = |tags: BTreeSet<String>| (!tags.is_empty()).then(|| shortened(&tags.iter().map(String::as_str).collect::<Vec<_>>()));
        let (unstated, source) = (named(unstated), named(source));
        out.push(CableDrop { unstated, source, undirected, apart, idle, returning: found.returning, ..checked });
    }
    out
}

/// The cables with a load and the protective devices no potential feeds, in one message: the side they are fed at is
/// assumed.
fn assumed_feed(prj: &Project, nl: &Netlist, cables: &[CableDrop], turned: &FeedSides) -> Option<IssueText> {
    let connected = |s: &SymbolInst| (0..s.pins.len()).any(|i| nl.pin_net.get(&(s.id, i)).is_some_and(|&n| nl.nets[n].pins.len() > 1));
    let symbols = prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols);
    let devices = symbols.filter(|s| !s.tag.is_empty() && is_protective(prj, s) && !turned.knows(s) && !isolates_only(prj, &s.tag) && connected(s)).map(|s| s.tag.as_str());
    let tags: BTreeSet<&str> = cables.iter().filter(|d| d.assumed).map(|d| d.cable.as_str()).chain(devices).collect();
    let text = tr_const!("No potential is drawn that feeds {}: the feed side is assumed, for a protective device the odd connection points");
    (!tags.is_empty()).then(|| IssueText::new(text, &[&shortened(&tags.into_iter().collect::<Vec<_>>())]))
}

/// The installation conditions the current-carrying capacities rest on while they are still the ones a
/// new project has.
pub fn assumed_conditions(prj: &Project) -> Option<IssueText> {
    let (c, preset) = (&prj.electrical.conditions, Conditions::default());
    (c.ambient == preset.ambient && c.grouped == preset.grouped)
        .then(|| IssueText::new(tr_const!("Current-carrying capacities: the preset {} °C ambient temperature and {} loaded circuit without others beside it are assumed"), &[&c.ambient, &c.grouped]))
}

/// Check messages: wires and cables too thin (errors), voltage drops above the limit and what is not verified.
pub fn problems(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Vec<Issue> {
    let limits = crate::rules::limits(prj);
    let mut v = Vec::new();
    let mut issue = |error: bool, message: String, target| v.push(Issue::plain(if error { Severity::Error } else { Severity::Warning }, message, target));
    let (thin, unknown) = loading(prj, nl, open, conns);
    for o in thin {
        let message = tr_fmt!(
            "Cross-section {} carries {} A, less than the {} A of {}",
            o.cross_section,
            format!("{:.1}", o.ampacity),
            format!("{}", o.rated),
            o.device
        );
        issue(true, message, Some(o.target));
    }
    let turned = fed_at_even(prj, nl);
    let cables = drops_on(prj, nl, open, conns, &turned);
    for d in &cables {
        if let (Some(i), Some(iz), false) = (d.current, d.ampacity, d.uneven) {
            if iz + 0.01 < i {
                issue(true, if d.loads.len() > 1 {
                    tr_fmt!("{}: {} carries {} A, the loads {} taken as running together need {} A", d.cable, d.cross_section, format!("{iz:.1}"), d.load, format!("{i:.1}"))
                } else {
                    tr_fmt!("{}: {} carries {} A, the load {} needs {} A", d.cable, d.cross_section, format!("{iz:.1}"), d.load, format!("{i}"))
                }, None);
            }
        }
        if let Some((du, pct)) = d.drop.filter(|x| x.1 > limits.voltage_drop) {
            issue(false, tr_fmt!("{}: voltage drop {} V ({} %) above {} %", d.cable, format!("{du:.1}"), format!("{pct:.1}"), limits.voltage_drop), None);
        }
    }
    v.extend(unknown.into_iter().map(|(text, wire)| text.issue(Severity::Warning, Some(wire))));
    // Early in a project no cable has a length: one message for all of them.
    let short: Vec<&str> = cables.iter().filter(|d| d.lacks_length()).map(|d| d.cable.as_str()).collect();
    let told = |text: &IssueText| short.len() < 2 || !matches!(text, IssueText::Template { key, .. } if *key == NO_LENGTH);
    v.extend(cables.iter().flat_map(CableDrop::missing).filter(told).map(|text| text.issue(Severity::Warning, None)));
    if short.len() > 1 {
        v.push(IssueText::new(tr_const!("Voltage drop not verified for {} cables, length missing: {}"), &[&short.len(), &shortened(&short)]).issue(Severity::Warning, None));
    }
    for d in cables.iter().filter(|d| d.loads.len() > 1) {
        let sum = format!("{:.1}", d.current.unwrap_or(0.0));
        v.push(IssueText::new(tr_const!("{}: {} A, the loads {} are added, taken as running together; no diversity factor is applied"), &[&d.cable, &sum, &d.load]).issue(Severity::Info, None));
    }
    for d in cables.iter().filter(|d| d.outlets > 1 || (d.outlets == 1 && d.loads.len() > 1)) {
        v.push(IssueText::new(tr_const!("{}: its socket outlets count once, with the largest, and at most with what the protective device in front leaves beside the other loads"), &[&d.cable]).issue(Severity::Info, None));
    }
    v.extend(assumed_feed(prj, nl, &cables, &turned).map(|text| text.issue(Severity::Info, None)));
    v.extend(unknown_kinds(prj, nl).into_iter().map(|(text, target)| text.issue(Severity::Warning, Some(target))));
    v.extend(motors::problems(prj, nl).into_iter().map(|(severity, text, target)| text.issue(severity, Some(target))));
    if prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).any(|s| is_protective(prj, s)) || cables.iter().any(|d| d.current.is_some()) {
        v.extend(assumed_conditions(prj).map(|text| text.issue(Severity::Info, None)));
    }
    v
}
