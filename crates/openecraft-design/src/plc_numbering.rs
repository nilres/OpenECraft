//! Numbering with the data of PLC points (roadmap F10.11): the terminals, pins and devices connected to an input or
//! output take its address, card or channel into their designation, by a scheme of the project
//! ([`crate::model::plc_hw::numbering`]). A device is numbered where the way from the point reaches its main function;
//! PLC cards, strips, plugs, cables and devices within others keep their tags.

use crate::functions;
use crate::member_numbers::{self, Change};
use crate::model::plc_hw::numbering::{components, Beyond, Extent, Format, Group, Numbered, PointNumbering, KIND};
use crate::model::*;
use crate::netlist::{Connection, Netlist, PinRef};
use crate::parts::FnKind;
use crate::plc::Point;
use crate::structure::Dt;
use crate::symbols::{ContactKind, Func};
use crate::{strips, tracking};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub use crate::model::plc_hw::numbering::{is_numbered, NUMBERED};
/// Set at a function the numbering goes on behind.
pub const BEYOND: &str = "function.plc_numbering_beyond";
/// Set at a PLC point that numbers nothing.
pub const NONE: &str = "plc.no_numbering";

/// Which designations a run replaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overwrite {
    #[default]
    All,
    /// Only those marked as numbered with PLC data ([`NUMBERED`]).
    Numbered,
    /// Only those still to be numbered (`-K1?`).
    Open,
}

impl Overwrite {
    pub const ALL: [Overwrite; 3] = [Overwrite::All, Overwrite::Numbered, Overwrite::Open];
    pub const KEYS: [&'static str; 3] = ["all", "numbered", "open"];

    pub fn parse(key: &str) -> Option<Overwrite> {
        Self::KEYS.iter().position(|k| *k == key.trim()).map(|i| Self::ALL[i])
    }
}

/// A designation a run gives or could not give.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub of: Numbered,
    /// Page and ID of the symbol the way reached.
    pub at: (usize, u64),
    /// The strip or plug; of a device its tag.
    pub tag: String,
    pub old: String,
    pub new: String,
    /// The address of the PLC point.
    pub address: String,
    /// Why it stays as it is; empty: it changes.
    pub refused: String,
}

/// The schemes of the project and its standards, by name.
pub fn schemes(prj: &Project) -> Vec<&PointNumbering> {
    let mut all = prj.resolved_items(KIND, |s| s.plc_numbering_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// Puts `scheme` in the place of the project's own scheme `name`, or adds it where there is none.
pub fn set_scheme(prj: &mut Project, name: &str, scheme: PointNumbering) -> Result<(), String> {
    if let Some(problem) = scheme.problem() {
        return Err(problem);
    }
    prj.refuse_shadowed(KIND, name)?;
    prj.refuse_shadowed(KIND, &scheme.name)?;
    let own = &mut prj.plc_numbering_schemes;
    if scheme.name != name && own.iter().any(|s| s.name == scheme.name) {
        return Err(openecraft_base::error_kind::coded(openecraft_base::error_kind::ErrorKind::NameConflict, tr_fmt!("Numbering scheme {} exists already", scheme.name)));
    }
    let renamed = scheme.name != name;
    match own.iter_mut().find(|s| s.name == name) {
        Some(s) => *s = scheme,
        None => own.push(scheme),
    }
    if renamed {
        prj.drop_general_pin(KIND, name);
    }
    Ok(())
}

/// Removes the project's own scheme `name`.
pub fn remove_scheme(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.plc_numbering_schemes.iter().position(|s| s.name == name).ok_or_else(|| openecraft_base::error_kind::coded(openecraft_base::error_kind::ErrorKind::NotFound, tr_fmt!("No numbering scheme {}", name)))?;
    prj.plc_numbering_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

fn on(prj: &Project, s: &SymbolInst, key: &str) -> bool {
    s.own(prj, key).is_some_and(|v| v.trim() == "true")
}

fn symbol(prj: &Project, pin: PinRef) -> &SymbolInst {
    &prj.pages[pin.page].symbols[pin.sym]
}

/// What a function is on the way from a PLC point.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Terminal,
    Pin,
    Device,
    /// Where every way ends: a potential, another PLC point.
    End,
}

fn place(prj: &Project, s: &SymbolInst) -> Place {
    let Some(def) = prj.symbol(&s.sym) else { return Place::End };
    match s.func(&def) {
        Func::Terminal => Place::Terminal,
        Func::Plug(_) => Place::Pin,
        Func::Main { .. } | Func::Aux(_) | Func::Auxiliary if !s.tag.is_empty() => Place::Device,
        _ => Place::End,
    }
}

/// Whether the function gives the signal of an input (a contact, a sensor), or takes that of an output.
fn is_target(prj: &Project, s: &SymbolInst, input: bool) -> bool {
    use FnKind::*;
    let contact = prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Aux(ContactKind::No | ContactKind::Nc | ContactKind::Changeover)));
    match functions::kind_of(prj, s) {
        Some(Breaker1 | Breaker2 | Breaker3 | Breaker4 | ResidualCurrent | MotorProtection | Overload | Fuse | Fuse3 | SurgeProtection | Disconnector3 | Disconnector4 | MainContact | MainContacts3 | MainContacts4) => input && contact,
        Some(Sensor | SensorNc | Transmitter | Thermistor | PushbuttonNo | PushbuttonNc | SwitchNo | SwitchNc | No | Nc | Changeover | NoOnDelay | NcOnDelay | NoOffDelay | NcOffDelay) => input,
        Some(Coil | Motor3 | Motor1 | MotorDc | Brake | FrequencyConverter | SoftStarter | Heater | Signal | Valve | Actuator | DirectionalValve | Cylinder | Pump) => !input,
        _ => contact == input,
    }
}

/// The connections by their ends, and the connection points a function joins.
struct Ways<'a> {
    prj: &'a Project,
    next: HashMap<PinRef, Vec<PinRef>>,
    /// The connection points of a terminal or plug pin, on whichever symbols it is drawn.
    joined: HashMap<PinRef, Vec<PinRef>>,
}

impl<'a> Ways<'a> {
    fn new(prj: &'a Project, nl: &Netlist, connections: &[Connection]) -> Ways<'a> {
        let mut next: HashMap<PinRef, Vec<PinRef>> = HashMap::new();
        for c in connections {
            next.entry(c.a).or_default().push(c.b);
            next.entry(c.b).or_default().push(c.a);
        }
        Ways { prj, next, joined: tracking::feedthroughs(prj, nl, connections) }
    }

    /// The connection points the way goes on at behind `pin`.
    fn behind(&self, pin: PinRef) -> Vec<PinRef> {
        match self.joined.get(&pin) {
            Some(all) => all.iter().copied().filter(|p| *p != pin).collect(),
            None => tracking::through(self.prj, symbol(self.prj, pin), pin.pin).into_iter().map(|p| PinRef { pin: p, ..pin }).collect(),
        }
    }

    /// The connection points the numbering of `group` reaches from the point at `start`, in the order of the way.
    fn reached(&self, start: PinRef, input: bool, extent: Extent, beyond: &[Beyond]) -> Vec<PinRef> {
        let mut out = Vec::new();
        let mut from: HashMap<PinRef, PinRef> = HashMap::new();
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(pin) = queue.pop_front() {
            let mut ends = self.next.get(&pin).cloned().unwrap_or_default();
            if extent == Extent::FirstTarget {
                ends.truncate(1);
            }
            for end in ends {
                if !seen.insert(end) {
                    continue;
                }
                let s = symbol(self.prj, end);
                let place = place(self.prj, s);
                if place == Place::End {
                    continue;
                }
                from.insert(end, pin);
                let further = on(self.prj, s, BEYOND);
                let target = place == Place::Device && is_target(self.prj, s, input);
                match extent {
                    Extent::FirstSensor if target => {
                        let mut way = vec![end];
                        while let Some(p) = way.last().and_then(|p| from.get(p)).filter(|p| **p != start) {
                            way.push(*p);
                        }
                        // The way back also names the connection points left at: the same functions.
                        out.extend(way.into_iter().rev());
                        if !further {
                            return out;
                        }
                    }
                    Extent::FirstSensor => {}
                    _ => out.push(end),
                }
                let passes = match extent {
                    Extent::FirstTarget => further,
                    Extent::Net => further || beyond.contains(&match place {
                        Place::Terminal => Beyond::Terminals,
                        Place::Pin => Beyond::Pins,
                        _ => Beyond::Contacts,
                    }),
                    Extent::FirstSensor | Extent::EachSensor => further || !target,
                };
                if extent != Extent::FirstTarget {
                    queue.push_back(end);
                }
                if passes {
                    for p in self.behind(end) {
                        if seen.insert(p) {
                            from.insert(p, end);
                            queue.push_back(p);
                        }
                    }
                }
            }
        }
        out
    }
}

/// What a field of a format is for a point and the function it numbers.
fn field(prj: &Project, point: &Point, target: (usize, usize), name: &str) -> String {
    let (counters, identifier) = components(&point.address);
    let counter = |i: usize| counters.get(i).map_or(String::new(), |c| (*c).to_string());
    let s = &prj.pages[target.0].symbols[target.1];
    let at = |page: usize, sym: usize| (page, prj.pages[page].symbols[sym].pos);
    let page_of = |page: usize| prj.pages[page].name.clone();
    let column = |(page, pos): (usize, crate::geom::P)| crate::frame::column_of(prj, page, pos);
    let row = |(page, pos): (usize, crate::geom::P)| crate::frame::of_page(prj, page).row_of(pos);
    match name {
        "address" => point.address.trim().to_string(),
        "bit" => counter(0),
        "byte" => counter(1),
        "slot" => counter(2),
        "participant" => counter(3),
        "line" => counter(4),
        "identifier" => identifier.to_string(),
        "symbolic" => point.symbolic.trim().to_string(),
        "card" => Dt::parse(&point.card).name.trim_start_matches('-').to_string(),
        "channel" => point.channel.clone(),
        "point" => point.terminal.clone(),
        "signal" => point.signal_type.clone(),
        "text" => point.function_text.trim().to_string(),
        "plc_page" => page_of(point.page),
        "plc_column" => column(at(point.page, point.sym)),
        "plc_row" => row(at(point.page, point.sym)),
        "letter" => Dt::parse(&s.tag).name.trim_start_matches('-').chars().take_while(|c| c.is_alphabetic()).collect(),
        "page" => page_of(target.0),
        "column" => column(at(target.0, target.1)),
        "row" => row(at(target.0, target.1)),
        _ => String::new(),
    }
}

/// The counter in a format of wire numbers, while the rest of it is read as a [`Format`].
const COUNTER: char = '\u{1}';

/// Reads the format of the wire numbers at PLC points: the placeholders of the point, at least one, and `{n}`.
pub fn wire_format(text: &str) -> Result<Format, String> {
    Format::parse(&text.replace("{n}", &COUNTER.to_string()), Numbered::Terminals)
}

/// The numbers the connections `units` at PLC inputs and outputs get by [`WireNumbering::plc_format`], by their index,
/// with `{n}` still in place of the counter. `bridged` has the terminals joined. None without a format that can be read.
pub fn wire_texts(prj: &Project, units: &[std::borrow::Cow<crate::netlist::Net>], bridged: &Netlist) -> HashMap<usize, String> {
    let settings = &prj.wire_numbering;
    let Some(format) = Some(&settings.plc_format).filter(|f| !f.trim().is_empty()).and_then(|f| wire_format(f).ok()) else { return HashMap::new() };
    let points = crate::plc::points(prj, bridged);
    let id_of = |pin: PinRef| (symbol(prj, pin).id, pin.pin);
    // The first point by its address counts where several are on one connection.
    let mut at: HashMap<(u64, usize), &Point> = HashMap::new();
    let mut on: HashMap<usize, &Point> = HashMap::new();
    for p in starting(prj, &points, &[], &[]) {
        let pin = id_of(signal_pin(prj, p));
        at.entry(pin).or_insert(p);
        if let Some(net) = bridged.pin_net.get(&pin) {
            on.entry(*net).or_insert(p);
        }
    }
    let point_of = |net: &crate::netlist::Net| match settings.plc_net {
        true => net.pins.first().and_then(|p| bridged.pin_net.get(&id_of(*p))).and_then(|n| on.get(n)),
        false => net.pins.iter().find_map(|p| at.get(&id_of(*p))),
    };
    let text = |p: &Point| format.fill(&|name| field(prj, p, (p.page, p.sym), name)).replace(COUNTER, "{n}");
    units.iter().enumerate().filter(|(_, u)| !u.fluid).filter_map(|(i, u)| Some((i, text(point_of(u)?)))).filter(|(_, t)| !t.is_empty()).collect()
}

/// Whether the numbering may rename the device of `s`: its main function is `s` (without one, `s` is the sensor or
/// actuator itself, not a contact passed on the way), and it is no card, strip or plug and is not within another device.
fn renamed_with(prj: &Project, s: &SymbolInst, input: bool) -> bool {
    let mains = crate::placements::main_candidates(prj, &s.tag);
    let nested = Dt::parse(&s.tag).name.trim_start_matches('-').contains('-');
    !nested && (mains.contains(&s.id) || (mains.is_empty() && is_target(prj, s, input))) && !crate::plc_hw::is_plc_device(prj, &s.tag) && !prj.strips.contains_key(&s.tag) && !prj.plugs.contains_key(&s.tag)
}

/// The PLC points a run starts from: digital and analog inputs and outputs with an address, on `pages` or of the IDs
/// `ids` (both empty: all), but none that numbers nothing ([`NONE`]).
fn starting<'p>(prj: &Project, points: &'p [Point], pages: &[usize], ids: &[u64]) -> Vec<&'p Point> {
    let chosen = |p: &Point| (pages.is_empty() && ids.is_empty()) || pages.contains(&p.page) || ids.contains(&p.id);
    points.iter().filter(|p| p.direction.is_some() && !p.address.trim().is_empty() && chosen(p) && !on(prj, &prj.pages[p.page].symbols[p.sym], NONE)).collect()
}

/// The connection point of the signal of a PLC point on its symbol.
fn signal_pin(prj: &Project, p: &Point) -> PinRef {
    let s = &prj.pages[p.page].symbols[p.sym];
    let named = (!p.terminal.is_empty()).then(|| s.pins.iter().position(|x| *x == p.terminal)).flatten();
    PinRef { page: p.page, sym: p.sym, pin: named.unwrap_or(0) }
}

/// What the scheme gives the functions at the PLC points of `pages` or the IDs `ids` (both empty: all of the project),
/// in the order of the addresses. A function several points reach takes the first; one whose designation is taken, or
/// that is on a released page, stays and says so.
pub fn plan(prj: &Project, nl: &Netlist, connections: &[Connection], scheme: &PointNumbering, pages: &[usize], ids: &[u64], overwrite: Overwrite) -> Result<Vec<Row>, String> {
    if let Some(problem) = scheme.problem() {
        return Err(problem);
    }
    let formats: Vec<(&Group, Format)> = scheme.groups.iter().map(|g| Format::parse(&g.format, g.of).map(|f| (g, f))).collect::<Result<_, _>>()?;
    let ways = Ways::new(prj, nl, connections);
    let points = crate::plc::points(prj, nl);
    let mut done: BTreeSet<(Numbered, String, String)> = BTreeSet::new();
    let mut out = Vec::new();
    for point in starting(prj, &points, pages, ids) {
        let input = point.direction == Some(true);
        for (group, format) in &formats {
            for pin in ways.reached(signal_pin(prj, point), input, group.extent, &scheme.beyond) {
                let s = symbol(prj, pin);
                let (old, of) = match place(prj, s) {
                    Place::Terminal => (s.label.clone(), Numbered::Terminals),
                    Place::Pin => (s.label.clone(), Numbered::Pins),
                    Place::Device if renamed_with(prj, s, input) => (s.tag.clone(), Numbered::Devices),
                    _ => continue,
                };
                let key = if of == Numbered::Terminals { prj.terminal_key(s) } else { old.clone() };
                if of != group.of || !done.insert((of, s.tag.clone(), key)) {
                    continue;
                }
                let wanted = match overwrite {
                    Overwrite::All => true,
                    Overwrite::Numbered => is_numbered(prj, s),
                    Overwrite::Open => old.contains('?'),
                };
                let text = format.fill(&|name| field(prj, point, (pin.page, pin.sym), name));
                let new = if of == Numbered::Devices { Dt { name: format!("-{text}"), ..Dt::parse(&old) }.tag() } else { text.clone() };
                if wanted && !text.is_empty() && new != old {
                    out.push(Row { of, at: (pin.page, s.id), tag: s.tag.clone(), old, new, address: point.address.clone(), refused: String::new() });
                }
            }
        }
    }
    refuse(prj, &mut out);
    Ok(out)
}

/// The functions numbered with PLC data ([`NUMBERED`]) behind the points with the symbols `ids`, as tag or tag and
/// designation: what no longer fits once the points are others.
pub fn numbered_behind(prj: &Project, nl: &Netlist, connections: &[Connection], ids: &[u64]) -> Vec<String> {
    let ways = Ways::new(prj, nl, connections);
    let points = crate::plc::points(prj, nl);
    let mut out = BTreeSet::new();
    for point in points.iter().filter(|p| ids.contains(&p.id)) {
        for pin in ways.reached(signal_pin(prj, point), point.input, Extent::Net, &[Beyond::Terminals, Beyond::Pins, Beyond::Contacts]) {
            let s = symbol(prj, pin);
            if is_numbered(prj, s) {
                out.insert(if place(prj, s) == Place::Device { s.tag.clone() } else { format!("{}:{}", s.tag, s.label) });
            }
        }
    }
    out.into_iter().collect()
}

/// Marks the rows that cannot be done: on a released page, or with a designation something else keeps or takes.
fn refuse(prj: &Project, rows: &mut [Row]) {
    let locked = |r: &Row| prj.pages.iter().filter(|pg| pg.locked).any(|pg| pg.symbols.iter().any(|s| s.tag == r.tag && (r.of == Numbered::Devices || s.label == r.old)));
    for r in rows.iter_mut().filter(|r| locked(r)) {
        r.refused = tr("It is on a released page").into();
    }
    // A row refused keeps its designation, which can refuse another: until none is left.
    loop {
        let leaving: BTreeSet<(Numbered, String, String)> = rows.iter().filter(|r| r.refused.is_empty()).map(|r| (r.of, scope(r), r.old.clone())).collect();
        let mut taken: BTreeSet<(Numbered, String, String)> = BTreeSet::new();
        for tag in prj.all_tags().into_iter().map(|t| t.to_string()).chain(prj.unplaced_tags().map(String::from)).chain(prj.cables.iter().map(|c| c.tag.to_string())) {
            taken.insert((Numbered::Devices, String::new(), tag));
        }
        for of in [Numbered::Terminals, Numbered::Pins] {
            for tag in rows.iter().filter(|r| r.of == of).map(|r| r.tag.clone()).collect::<BTreeSet<_>>() {
                let labels: Vec<String> = match of {
                    Numbered::Terminals => strips::all_terminals(prj, &tag).into_iter().map(|t| t.label).collect(),
                    _ => crate::plugs::pins(prj, &tag).into_iter().map(|p| p.label).collect(),
                };
                taken.extend(labels.into_iter().map(|l| (of, tag.clone(), l)));
            }
        }
        taken.retain(|t| !leaving.contains(t));
        let mut again = false;
        for r in rows.iter_mut().filter(|r| r.refused.is_empty()) {
            if !taken.insert((r.of, scope(r), r.new.clone())) {
                r.refused = tr_fmt!("{} is taken", r.new);
                again = true;
            }
        }
        if !again {
            return;
        }
    }
}

/// Where a designation has to be the only one: the strip or plug, the project for a device.
fn scope(r: &Row) -> String {
    if r.of == Numbered::Devices { String::new() } else { r.tag.clone() }
}

/// Gives the functions the designations of `rows` that are not refused; `mark`: they are marked as numbered with PLC
/// data ([`NUMBERED`]).
pub fn apply(prj: &mut Project, rows: &[Row], mark: bool) {
    let rows: Vec<&Row> = rows.iter().filter(|r| r.refused.is_empty()).collect();
    let mut changes: BTreeMap<(bool, &str), Vec<Change>> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.of != Numbered::Devices) {
        let terminal = r.of == Numbered::Terminals;
        let symbols: Vec<(usize, usize, u64)> = if terminal {
            strips::all_terminals(prj, &r.tag).into_iter().filter(|t| t.id == r.at.1).map(|t| (t.page, t.sym, t.id)).collect()
        } else {
            crate::plugs::pins(prj, &r.tag).into_iter().filter(|p| p.id == r.at.1 || (p.label == r.old && !r.old.contains('?'))).map(|p| (p.page, p.sym, p.id)).collect()
        };
        changes.entry((terminal, r.tag.as_str())).or_default().push(Change { symbols, old: r.old.clone(), new: r.new.clone() });
    }
    let mut marked: Vec<u64> = changes.values().flatten().flat_map(|c| c.symbols.iter().map(|s| s.2)).collect();
    for ((terminal, tag), changes) in &changes {
        if *terminal {
            member_numbers::put_terminals(prj, tag, changes, false);
        } else {
            member_numbers::put_pins(prj, tag, changes, false);
        }
    }
    // Through tags in between, so that swapped tags do not merge two devices.
    let devices: Vec<&&Row> = rows.iter().filter(|r| r.of == Numbered::Devices).collect();
    marked.extend(devices.iter().map(|r| r.at.1));
    for (i, r) in devices.iter().enumerate() {
        crate::ops::rename_device(prj, &r.old, &format!("\u{1}{i}"));
    }
    for (i, r) in devices.iter().enumerate() {
        crate::ops::rename_device(prj, &format!("\u{1}{i}"), &r.new);
        prj.numbering.record(allocation::DEVICE, &r.new, &r.new, None);
    }
    if mark {
        for id in marked {
            let id = prj.function_id(id).unwrap_or(id);
            prj.put_function_value(id, NUMBERED, "true");
        }
    }
}

#[cfg(test)]
mod tests;
