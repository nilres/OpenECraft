//! The wires behind a protective device after NFPA 79 and NFPA 70. A wire has to carry the
//! rating of the device (or a rating one standard size below it), and small conductors have a
//! highest device of their own. In a motor circuit the device only protects against short
//! circuit and may be larger, up to a percentage of the motor current, where an overload relay
//! or a motor protection switch protects the motor and every current is known; the wires then
//! carry 125 % of the largest motor and the other loads. What these rules need and the project
//! does not say is not verified, and so is what is not covered here: taps to a smaller device,
//! drives, transformers, conductors inside a wye-delta connection.

use super::*;
use crate::conductors::{horsepower, Capacity, GroupProtection, Size, Tables};
use openecraft_i18n::tr;

mod feed;
mod limits;

pub(super) use feed::{load_current, Trees};
use feed::{Fed, Feed, Load, Way};
use limits::*;

/// What is not checked yet about a device of the kind: the conductors of a drive, the protection of
/// a transformer.
pub(super) fn unchecked(tag: &str, kind: Option<FnKind>) -> Option<IssueText> {
    match kind? {
        FnKind::FrequencyConverter | FnKind::SoftStarter => Some(IssueText::new(tr_const!("{}: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)"), &[&tag])),
        FnKind::Transformer => Some(IssueText::new(tr_const!("{}: not verified, the primary and secondary protection of transformers is not checked yet (NFPA 70, 450.5)"), &[&tag])),
        _ => None,
    }
}

/// What a cable has to carry for the loads `counted` on the conductor that carries most ([`draws::Found::highest`]): all of
/// them and 25 % more of the largest motor or drive (NFPA 70, 430.24), with where the currents are from.
pub(super) fn cable_need(tables: &Tables, found: &draws::Found, counted: &[(&Draw, f32)]) -> (Option<f32>, String) {
    let more = tables.motor_conductor.as_ref().map_or(1.0, |m| m.percent / 100.0);
    let motor = |d: &Draw| matches!(d.kind, FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc | FnKind::FrequencyConverter | FnKind::SoftStarter);
    let with = |largest: Option<&str>| found.highest(|d, i| if Some(d.tag) == largest { i * more } else { i }).1;
    let need = found.draws.iter().filter(|d| motor(d)).map(|d| with(Some(d.tag))).fold(with(None), f32::max);
    let of = |d: &Draw| {
        let source = tr_fmt!("current of {}: {}", d.tag, d.from);
        match tables.duty().filter(|_| matches!(d.kind, FnKind::Motor3 | FnKind::Motor1)) {
            Some(duty) => tr_fmt!("{}, starting duty {} assumed", source, duty),
            None => source,
        }
    };
    let source = counted.iter().map(|x| x.0).filter(|d| !d.from.is_empty()).map(of).collect::<Vec<_>>().join("; ");
    ((!counted.is_empty()).then_some(need), source)
}

/// Power supplies whose output leads to something without a protective device in between, with the
/// text about them.
pub(super) fn bare_supply(prj: &Project, nl: &Netlist, at: (usize, usize)) -> Option<IssueText> {
    let s = &prj.pages[at.0].symbols[at.1];
    if kind_of(prj, s) != Some(FnKind::PowerSupply) || s.tag.is_empty() {
        return None;
    }
    let named = |n: &usize| crate::electrical::net_kind(prj, &nl.nets[*n].name) == crate::potentials::PotentialKind::DcPlus;
    let plus = (0..s.pins.len()).filter_map(|i| Some((s.pins[i].trim(), nl.pin_net.get(&(s.id, i))?)));
    let plus = plus.filter(|(pin, n)| matches!(*pin, "L+" | "+" | "V+" | "24V" | "+24V") || named(n)).map(|x| x.1);
    // Behind the load side of a protective device it is the input of a converter.
    let fed = |n: &usize| nl.nets[*n].pins.iter().any(|p| {
        let other = &prj.pages[p.page].symbols[p.sym];
        is_protective(prj, other) && designation_number(other, p.pin).is_some_and(|d| d % 2 == 0)
    });
    let bare = plus.filter(|n| !fed(n)).flat_map(|&n| &nl.nets[n].pins).any(|p| {
        let other = &prj.pages[p.page].symbols[p.sym];
        let consumer = prj.symbol(&other.sym).is_none_or(|d| other.func(&d).has_tag() && !other.passes_on(&d));
        other.id != s.id && consumer && !is_protective(prj, other)
    });
    bare.then(|| IssueText::new(tr_const!("{}: not verified, wires on its output without a protective device are not checked"), &[&s.tag]))
}

/// The conductor is protected by a device of `rated` A without the rules for motors: the device is not
/// above its capacity, or is the next standard rating (NFPA 70, 240.4(B), not for several socket
/// outlets, and not below 14 AWG, where a device has a rating far above the capacity).
pub(super) fn protected(tables: &Tables, c: &Capacity, rated: f32, fuse: bool, sockets: bool) -> bool {
    let Some(r) = tables.rules().ratings.as_ref() else { return false };
    let up = if c.current <= r.next_size_up_to && !sockets && !below_14_awg(c.basis.size) { r.at_least(c.current, fuse).min(r.next_size_up_to) } else { 0.0 };
    c.small.is_none_or(|s| rated <= s + 0.01) && rated <= c.current.max(up) + 0.01
}

pub(super) fn below_14_awg(size: Size) -> bool {
    matches!(size, Size::Awg(g) if g > 14)
}

fn names<'a>(loads: impl Iterator<Item = &'a Load>) -> String {
    let mut tags: Vec<&str> = loads.map(|l| l.tag.as_str()).collect();
    tags.sort_unstable();
    tags.join(", ")
}

/// A current as text: 17.5, 20.
pub(super) fn amps(v: f32) -> String {
    format!("{}", (v * 10.0).round() / 10.0)
}

/// What is said about a wire.
enum Finding {
    /// Nothing.
    None,
    Open(IssueText),
    /// A branch thinner than the device asks for, right only under the rules for taps.
    Tap,
    /// Too thin.
    Wrong(IssueText),
}

/// A protective device with what it feeds.
struct Circuit<'a> {
    prj: &'a Project,
    tables: &'a Tables,
    symbol: &'a SymbolInst,
    rated: f32,
    /// The limit of its output, of an electronic circuit breaker whose part states it. It counts for
    /// the conductors alone, not for the rules of motor circuits.
    output: Option<f32>,
    loads: &'a [Load],
    all: Fed,
    fuse: bool,
    motor_switch: bool,
    /// Several socket outlets: the next standard rating is not allowed.
    sockets: bool,
    limit: Option<Limit>,
    /// Several motors: they run together or not, and it is stated at the device, not for the project.
    together: Option<(bool, bool)>,
    /// It is stated that they do not run together, but nothing switches them apart.
    contradicted: bool,
}

impl<'a> Circuit<'a> {
    fn new(prj: &'a Project, tables: &'a Tables, symbol: &'a SymbolInst, rated: f32, loads: &'a [Load], all: Fed) -> Circuit<'a> {
        let own = kind(prj, symbol);
        let count = |f: &dyn Fn(&Load) -> bool| all.loads.keys().filter(|&&i| f(&loads[i])).count();
        let motors = count(&Load::motor);
        // Motors behind the same switches always run together, whatever is stated.
        let ways: BTreeSet<&BTreeSet<String>> = all.loads.iter().filter(|(i, _)| loads[**i].motor()).map(|(_, w)| &w.switches).collect();
        let stated = if motors > 1 { together(prj, &symbol.tag) } else { None };
        let contradicted = stated.is_some_and(|t| !t.0) && ways.len() < 2;
        let parts = device_parts(prj, &symbol.tag);
        let electronic = parts.iter().any(|p| p.tech_value("Trip type").is_some_and(|t| t.to_ascii_lowercase().contains("electronic")));
        let limited = parts.iter().filter_map(|p| p.tech_value("Current limit").and_then(parse_current)).reduce(f32::max);
        let mut circuit = Circuit {
            prj,
            tables,
            symbol,
            rated,
            output: limited.filter(|l| electronic && matches!(own, Kind::Breaker(_)) && *l < rated),
            loads,
            fuse: matches!(own, Kind::Fuse(_)),
            motor_switch: matches!(own, Kind::MotorSwitch),
            sockets: count(&|l| l.kind == Some(FnKind::SocketOutlet)) > 1,
            limit: None,
            together: if contradicted { Some((true, true)) } else { stated },
            contradicted,
            all,
        };
        circuit.limit = circuit.limit_of(&circuit.all);
        circuit
    }

    fn tag(&self) -> &str {
        &self.symbol.tag
    }

    fn of<'f>(&'f self, fed: &'f Fed) -> impl Iterator<Item = &'f Load> {
        fed.loads.keys().map(|&i| &self.loads[i])
    }

    /// `fed` with the way from the device to each load: seen from a wire behind the overload relay
    /// the relay lies on the other side.
    fn with_ways(&self, mut fed: Fed) -> Fed {
        for (i, way) in &mut fed.loads {
            if let Some(whole) = self.all.loads.get(i) {
                way.clone_from(whole);
            }
        }
        fed
    }

    /// The highest device in front of the motors of `fed`.
    fn limit_of(&self, fed: &Fed) -> Option<Limit> {
        let motors = self.of(fed).filter(|l| l.motor()).count();
        // One motor with other loads: nothing is interlocked.
        let runs = if motors > 1 { self.together.map(|t| t.0) } else { Some(true) };
        if motors == 0 { None } else { device_limit(self.prj, self.tables, self.symbol, runs, self.loads, &fed.loads) }
    }

    fn need(&self, fed: &Fed) -> Option<Need> {
        let need = need(self.tables, self.loads, &fed.loads)?;
        // Two motors that do not run together, and nothing else: the larger one decides.
        let pair = self.together.is_some_and(|t| !t.0) && fed.loads.len() == 2 && self.of(fed).all(Load::motor);
        Some(if pair { Need { all: need.alone, ..need } } else { need })
    }

    fn carries(&self, c: &Capacity, fed: &Fed) -> bool {
        self.need(fed).is_none_or(|n| c.current + 0.01 >= n.all)
    }

    fn covered(&self, c: &Capacity) -> bool {
        protected(self.tables, c, self.output.unwrap_or(self.rated), self.fuse, self.sockets)
    }

    /// Why the device may not simply be larger than the wires to the motors of `fed`.
    fn open_motors(&self, fed: &Fed) -> Option<IssueText> {
        let blind = names(self.of(fed).filter(|l| l.current.is_none()));
        let bare = names(fed.loads.iter().filter(|(i, w)| self.loads[**i].motor() && w.relay.is_none() && !self.motor_switch).map(|(i, _)| &self.loads[*i]));
        let dc = names(self.of(fed).filter(|l| l.kind == Some(FnKind::MotorDc)));
        let tag = self.tag();
        match () {
            _ if !blind.is_empty() => Some(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&tag, &blind])),
            _ if !bare.is_empty() => Some(IssueText::new(tr_const!("{}: not verified, no overload protection found between it and {}"), &[&tag, &bare])),
            _ if !dc.is_empty() => Some(IssueText::new(tr_const!("{}: not verified, the rules for the DC motor {} are not checked"), &[&tag, &dc])),
            _ => None,
        }
    }

    /// The device may be larger than the wires to `fed` carry: motors with all that needs.
    fn motor_circuit(&self, c: &Capacity, fed: &Fed) -> bool {
        !below_14_awg(c.basis.size)
            && self.of(fed).any(Load::motor)
            && self.open_motors(fed).is_none()
            && (self.motor_switch || self.limit_of(fed).is_some_and(|l| self.rated <= l.sure + 0.01))
    }

    /// A conductor carries what it feeds, and the device may be in front of it.
    fn fits(&self, c: &Capacity, fed: &Fed) -> bool {
        self.carries(c, fed) && (self.covered(c) || self.motor_circuit(c, fed))
    }

    /// The highest device for a motor group by the size of the conductors (NFPA 79).
    fn group(&self, size: Size) -> Option<f32> {
        let table = self.tables.group_protection.as_ref()?;
        table.rows.iter().find(|r| r.key == size).and_then(|r| r.values[0])
    }

    /// The wire is a branch of what the device feeds.
    fn branch(&self, fed: &Fed) -> bool {
        fed.loads.len() < self.all.loads.len() || fed.devices.len() < self.all.devices.len()
    }

    /// A thinner branch may be right under rules not checked here: to protective devices, or to motors.
    fn tap(&self, c: &Capacity, fed: &Fed) -> bool {
        let to_devices = !fed.devices.is_empty() && !fed.direct();
        let motors = fed.loads.iter().any(|(i, w)| w.device.is_none() && self.loads[*i].motor());
        (to_devices && (self.branch(fed) || fed.devices.len() == 1))
            || (motors && self.branch(fed) && self.open_motors(fed).is_none() && (self.tables.group_protection.is_none() || self.group(c.basis.size).is_some_and(|most| self.rated <= most)))
    }

    /// The smallest size that is not too thin for `fed`.
    fn size(&self, fed: &Fed, cores: Option<u32>) -> Option<Size> {
        self.tables.smallest(self.prj, cores, |c| self.fits(c, fed) || (self.carries(c, fed) && self.tap(c, fed)))
    }

    /// Power conductors below 14 AWG: their highest load, the overload class, the kind of the device.
    fn small_power(&self, fed: &Fed, size: Size, cs: &str) -> Finding {
        let Some(table) = self.tables.small_power.as_ref().filter(|_| self.of(fed).any(Load::power)) else { return Finding::None };
        let Some(&[Some(other), Some(class_10), Some(class_20)]) = table.rows.iter().find(|r| r.key == size).map(|r| &r.values[..]) else { return Finding::None };
        let motor = self.of(fed).any(Load::motor);
        let most = if motor { class_10 } else { other };
        let total: Option<f32> = self.of(fed).map(Load::amps).sum();
        let (tag, source) = (self.tag(), self.tables.title());
        // The class of the relay, or of the motor protection switch the device itself is.
        let relay = |w: &Way| w.relay.map(|(p, s)| &self.prj.pages[p].symbols[s]).or(self.motor_switch.then_some(self.symbol));
        let class = |w: &Way| relay(w).and_then(|s| trip_class(self.prj, s));
        let highest = if total.is_some_and(|i| i > class_20 + 0.01) { 10 } else { 20 };
        match total {
            Some(i) if i > most + 0.01 => {
                return Finding::Wrong(IssueText::new(
                    tr_const!("Cross-section {} may feed {} A at most, {} behind {} takes {} A ({}, {})"),
                    &[&cs, &amps(most), &names(self.of(fed)), &tag, &amps(i), &source, &table.table],
                ));
            }
            Some(_) if motor && !fed.loads.iter().filter(|(i, _)| self.loads[**i].motor()).all(|(_, w)| class(w).is_some_and(|c| c <= highest)) => {
                return Finding::Open(IssueText::new(tr_const!("{}: not verified, {} on {} needs an overload relay of class {} at most ({}, {})"), &[&tag, &names(self.of(fed)), &cs, &highest, &source, &table.table]));
            }
            None if self.rated > most + 0.01 => {
                return Finding::Open(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&tag, &names(self.of(fed).filter(|l| l.current.is_none()))]));
            }
            _ => {}
        }
        let parts = device_parts(self.prj, tag);
        let label = size.label();
        let marked = parts.iter().any(|p| p.tech_value("Marked for").is_some_and(|m| m.split(',').any(|x| x.trim() == label)));
        let class = match kind(self.prj, self.symbol) {
            Kind::Fuse(keys) => keys.iter().any(|k| ["_cc", "_j", "_t"].iter().any(|c| k.ends_with(c))),
            _ => false,
        };
        if marked || class {
            return Finding::None;
        }
        let text = tr_const!("{}: not verified, in front of {} it has to be marked for that size or be a fuse of class CC, J, CF or T ({}, {})");
        Finding::Open(IssueText::new(text, &[&tag, &label, &source, &table.table]))
    }

    /// The statement about the motors a result rests on, as a further part of its basis.
    fn statement(&self) -> String {
        match self.together {
            _ if self.contradicted => String::new(),
            Some((true, true)) => tr_fmt!("; the motors run together, stated at {}", self.tag()),
            Some((false, true)) => tr_fmt!("; the motors do not all run together, stated at {}", self.tag()),
            Some((_, false)) => tr("; the motors run together, stated for the project").into(),
            None => String::new(),
        }
    }

    /// What the capacity of a wire to `fed` rests on.
    fn basis(&self, c: &Capacity, fed: &Fed) -> String {
        let mut basis = c.basis.text();
        if let Some((l, (_, from))) = self.of(fed).filter(|l| l.motor()).find_map(|l| l.current.as_ref().map(|c| (l, c))) {
            basis.push_str("; ");
            basis.push_str(&tr_fmt!("current of {}: {}", l.tag, from));
        }
        basis + &self.statement()
    }

    /// A wire that does not carry what it feeds.
    fn too_weak(&self, c: &Capacity, fed: &Fed, cs: &str, need: Need) -> Finding {
        let (tag, of, basis) = (self.tag(), names(self.of(fed)), self.basis(c, fed));
        if need.motors && c.current + 0.01 >= need.alone && self.together.is_none_or(|t| !t.0) && self.of(fed).filter(|l| l.motor()).count() > 1 {
            let text = tr_const!("{}: not verified, cross-section {} carries {} A: {} need {} A if they run together ({})");
            return Finding::Open(IssueText::new(text, &[&tag, &cs, &amps(c.current), &of, &amps(need.all), &basis]));
        }
        let open_windings = names(self.of(fed).filter(|l| l.open_windings));
        if !open_windings.is_empty() {
            return Finding::Open(IssueText::new(tr_const!("{}: not verified, conductors of the wye-delta connection of {}"), &[&tag, &open_windings]));
        }
        let rule = self.tables.motor_conductor.as_ref().map_or("", |m| if fed.loads.len() > 1 || !need.motors { &m.several } else { &m.table });
        Finding::Wrong(IssueText::new(
            tr_const!("Cross-section {} carries {} A, {} behind {} needs {} A ({} {}; {})"),
            &[&cs, &amps(c.current), &of, &tag, &amps(need.all), &self.tables.standard, &rule, &basis],
        ))
    }

    /// A wire that carries what it feeds behind a device too large for it.
    fn too_far(&self, c: &Capacity, fed: &Fed, cs: &str) -> Finding {
        let (tag, title, size) = (self.tag(), self.tables.title(), c.basis.size);
        let at_most = |most: f32, title: &str, table: &str| {
            Finding::Wrong(IssueText::new(tr_const!("Cross-section {} may be protected with {} A at most, {} has {} A ({} {})"), &[&cs, &amps(most), &tag, &amps(self.rated), &title, &table]))
        };
        if below_14_awg(size) {
            let text = tr_const!("{}: not verified, {} A in front of conductors below 14 AWG, {} carries {} A: only right if its output is limited to that (electronic circuit breaker, part data: Trip type and Current limit) or as a tapped control circuit");
            return Finding::Open(IssueText::new(text, &[&tag, &amps(self.rated), &size.label(), &amps(c.current.min(c.small.unwrap_or(f32::INFINITY)))]));
        }
        let motors = self.of(fed).any(Load::motor);
        if let Some(text) = motors.then(|| self.open_motors(fed)).flatten() {
            return Finding::Open(text);
        }
        if motors && !self.branch(fed) && self.limit.is_some() {
            // The device is above the limit of the motor circuit: said once, of the device.
            return Finding::None;
        }
        if self.tap(c, fed) {
            return match &self.tables.group_protection {
                Some(g) if fed.direct() => {
                    let text = tr_const!("{}: not verified, {} A for the motor group {}: the conditions of {}, {} are not checked");
                    let of = names(self.of(&self.all).filter(|l| l.motor()));
                    Finding::Open(IssueText::new(text, &[&tag, &amps(self.rated), &of, &title, &crate::conductors::table_name(&g.table)]))
                }
                _ => Finding::Tap,
            };
        }
        if motors && fed.direct() {
            if let (Some(g), Some(most)) = (&self.tables.group_protection, self.group(size)) {
                return at_most(most, &title, &crate::conductors::table_name(&g.table));
            }
        }
        if let Some(text) = self.of(fed).find_map(|l| unchecked(&l.tag, l.kind)) {
            return Finding::Open(text);
        }
        if fed.loads.is_empty() && fed.devices.is_empty() {
            return Finding::Open(IssueText::new(tr_const!("{}: not verified, what the wires {} behind it feed is not known"), &[&tag, &cs]));
        }
        if let Some(small) = c.small.filter(|x| self.rated > *x + 0.01) {
            let rules = self.tables.rules();
            return at_most(small, &rules.title(), rules.small_conductors.as_ref().map_or("", |t| &t.table));
        }
        Finding::Wrong(IssueText::new(tr_const!("Cross-section {} carries {} A, less than the {} A of {} ({})"), &[&cs, &amps(c.current), &amps(self.rated), &tag, &self.basis(c, fed)]))
    }

    /// What is wrong with a wire of the size `cs` that feeds `fed`.
    fn judge(&self, c: &Capacity, fed: &Fed, cs: &str) -> Finding {
        match self.need(fed).filter(|n| c.current + 0.01 < n.all) {
            Some(need) => self.too_weak(c, fed, cs, need),
            None if self.fits(c, fed) => self.small_power(fed, c.basis.size, cs),
            None => self.too_far(c, fed, cs),
        }
    }

    /// The device itself against its motors: too large (`Err`), or what is not known about it.
    /// `group`: NFPA 79 allows it for a motor group by the size of the conductors.
    fn too_large(&self, group: Option<&GroupProtection>) -> Result<Option<IssueText>, IssueText> {
        let (Some(l), Some(table)) = (self.limit, self.tables.motor_protection.as_ref()) else { return Ok(None) };
        if self.rated <= l.alone + 0.01 {
            return Ok(None);
        }
        // The duty is not in the project, and the columns differ by it.
        let name = |table: &str| {
            let name = crate::conductors::table_name(table);
            let name = self.tables.duty().map_or_else(|| name.clone(), |duty| tr_fmt!("{}, starting duty {} assumed", name, duty));
            name + &self.statement()
        };
        let (of, source, rated) = (names(self.of(&self.all).filter(|l| l.motor())), self.tables.title(), amps(self.rated));
        if self.rated <= l.sure + 0.01 {
            let text = tr_const!("{}: not verified, {} A for {}: {} A are allowed if they are interlocked, {} A if they run together ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.alone), &amps(l.sure), &source, &name(&table.table)])))
        } else if let Some(g) = group {
            let text = tr_const!("{}: not verified, {} A for the motor group {}: the conditions of {}, {} are not checked");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &source, &crate::conductors::table_name(&g.table)])))
        } else if self.rated > l.most.max(l.instantaneous.map_or(0.0, |i| i.1)) + 0.01 {
            let most = l.most.max(l.instantaneous.map_or(0.0, |i| i.1));
            Err(IssueText::new(tr_const!("{}: {} A is above the {} A allowed for {} ({}, {})"), &[&self.tag(), &rated, &amps(most), &of, &source, &name(&table.table)]))
        } else if let Some((all, some)) = l.instantaneous.filter(|_| self.rated > l.most + 0.01) {
            let text = if self.rated > all + 0.01 {
                tr_const!("{}: not verified, {} A for {}: only allowed as an instantaneous trip breaker in a listed combination controller, up to {} A for some motor designs ({}, {})")
            } else {
                tr_const!("{}: not verified, {} A for {}: only allowed as an instantaneous trip breaker in a listed combination controller, up to {} A ({}, {})")
            };
            let up_to = if self.rated > all + 0.01 { some } else { all };
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(up_to), &source, &name(&table.table)])))
        } else if l.doubt == Doubt::Class {
            let text = tr_const!("{}: not verified, {} A for {}: the fuse class is missing, {} A are allowed for every class ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.sure), &source, &name(&table.table)])))
        } else {
            let text = tr_const!("{}: not verified, {} A for {}: above {} A only if the motor does not start otherwise ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.sure), &source, &(table.starting_table.clone() + &self.statement())])))
        }
    }
}

/// The capacity of a wire of the size `cs`; what is missing is told.
fn capacity_of(prj: &Project, tables: &Tables, tag: &str, cs: &str, cores: Option<u32>, wire: (usize, u64), out: &mut Loading) -> Option<Capacity> {
    if cs.trim().is_empty() {
        out.not_verified(IssueText::new(tr_const!("{}: not verified, cross-section of wires behind it missing"), &[&tag]), wire);
        return None;
    }
    match Size::parse(cs).ok_or(Gap::Value).and_then(|size| tables.capacity(prj, size, cores)) {
        Ok(c) => return Some(c),
        Err(gap) if gap.setting() => out.undecided(gap, tag, wire),
        Err(gap) => out.not_verified(IssueText::new(tr_const!("{}: not verified, cross-section {} behind it: {}"), &[&tag, &cs, &gap.title()]), wire),
    }
    None
}

/// What the wires are read from.
pub(super) struct Wiring<'a> {
    pub nl: &'a Netlist,
    pub open: &'a Netlist,
    pub turned: &'a FeedSides,
    /// The cable each wire is a core of.
    pub cores: &'a crate::netlist::WireCores<'a>,
    /// The cores of the cables that may carry current.
    pub counts: &'a HashMap<&'a str, u32>,
}

/// The wires behind the protective symbol `sym` of page `page`, which has a rating of `rated` A.
pub(super) fn device(
    prj: &Project,
    tables: &Tables,
    wiring: &Wiring,
    ((page, sym), rated): ((usize, usize), f32),
    trees: &mut Trees,
    sections: &mut dyn FnMut(usize) -> Vec<((usize, u64), String)>,
    out: &mut Loading,
) {
    let (nl, turned) = (wiring.nl, wiring.turned);
    let s = &prj.pages[page].symbols[sym];
    let feed = Feed::new(prj, nl, tables, (page, sym), turned);
    let nets = protected_nets(prj, nl, page, sym, turned);
    let mut all = Fed::default();
    for n in (0..s.pins.len()).filter(|&i| on_line_side(s, i, turned) == Some(false)).filter_map(|i| nl.pin_net.get(&(s.id, i))).collect::<BTreeSet<_>>() {
        all.add(&feed.net(nl, *n));
    }
    out.behind.extend(all.devices.iter().map(|&(p, s)| prj.pages[p].symbols[s].id));
    let circuit = Circuit::new(prj, tables, s, rated, &feed.loads, all);
    let feeder = circuit.all.loads.values().any(|w| w.device.is_some());
    let motors = || circuit.of(&circuit.all).filter(|l| l.motor());
    let mut group = tables.group_protection.as_ref().filter(|_| !feeder && motors().count() > 1);
    let (mut first, mut thinner) = (None, None);
    // A feeder drawn without a trunk: its branches start at the device.
    let (mut trunk, mut thin_branch) = (false, None);
    // The thinnest branch right only as a tap, with its wire.
    let mut tap: Option<(f32, String, (usize, u64))> = None;
    let mut told: HashSet<&'static str> = HashSet::new();
    for n in nets {
        let ons: BTreeSet<usize> = nl.nets[n].wires.iter().filter_map(|w| wiring.open.wire_net.get(&w.1).copied()).collect();
        let whole = circuit.with_ways(feed.net(nl, n));
        let mut beyond = None;
        for (wire, cs) in ons.into_iter().flat_map(|on| all_wires(&wiring.open.nets[on], sections(on))) {
            first.get_or_insert(wire);
            let cores = wiring.cores.get(&wire).and_then(|c| wiring.counts.get(c.0)).copied();
            let Some(c) = capacity_of(prj, tables, &s.tag, &cs, cores, wire, out) else { continue };
            // Enough for all the net feeds: enough for the part beyond this wire.
            let fits_all = circuit.fits(&c, &whole);
            let of_wire = if fits_all && !whole.unknown && !below_14_awg(c.basis.size) && circuit.covered(&c) {
                Some(&whole)
            } else {
                beyond.get_or_insert_with(|| feed.wires(n, &trees.of(prj, nl, n)).into_iter().map(|(w, f)| (w, f.map(|f| circuit.with_ways(f)))).collect::<HashMap<_, _>>()).get(&wire).and_then(Option::as_ref)
            };
            let Some(fed) = of_wire else {
                // In a ring: what the whole net feeds is the most it can be.
                if !fits_all || whole.unknown {
                    out.not_verified(unknown(&s.tag, &cs), wire);
                } else {
                    match circuit.small_power(&whole, c.basis.size, &cs) {
                        Finding::Open(text) => out.not_verified(text, wire),
                        Finding::Wrong(_) => out.not_verified(unknown(&s.tag, &cs), wire),
                        Finding::None | Finding::Tap => {}
                    }
                }
                continue;
            };
            if fed.unknown {
                // What is known may be too much already; that it is enough is not known.
                match circuit.need(fed).filter(|n| c.current + 0.01 < n.alone) {
                    Some(need) if tables.undecided(prj, c.basis.size, cores, |c| circuit.carries(c, fed)).is_none() => {
                        if let Finding::Wrong(text) = circuit.too_weak(&c, fed, &cs, need) {
                            let (size, basis) = (circuit.size(fed, cores), circuit.basis(&c, fed));
                            out.thin.push(Overload { device: s.tag.clone(), rated: circuit.rated, cross_section: cs, ampacity: c.current, target: wire, wires: vec![wire], size, basis, text: Some(text) });
                            continue;
                        }
                    }
                    _ => {}
                }
                out.not_verified(unknown(&s.tag, &cs), wire);
                continue;
            }
            if fed.loads.iter().any(|(i, w)| w.device.is_none() && circuit.loads[*i].motor()) {
                group = group.filter(|_| circuit.group(c.basis.size).is_some_and(|most| circuit.rated <= most));
            }
            let covered = circuit.covered(&c);
            if !circuit.fits(&c, fed) {
                // A setting the project lacks decides.
                if let Some(gap) = tables.undecided(prj, c.basis.size, cores, |c| circuit.fits(c, fed)) {
                    out.undecided(gap, &s.tag, wire);
                    out.sizes.extend(circuit.size(fed, cores).map(|size| (wire, size)));
                    continue;
                }
            }
            let is_trunk = !circuit.branch(fed);
            trunk |= is_trunk;
            if !covered {
                if is_trunk { &mut thinner } else { &mut thin_branch }.get_or_insert(wire);
            }
            match circuit.judge(&c, fed, &cs) {
                Finding::None => {}
                Finding::Tap => {
                    if tap.as_ref().is_none_or(|t| c.basis.size.mm2() < t.0) {
                        tap = Some((c.basis.size.mm2(), cs, wire));
                    }
                }
                Finding::Open(text) => {
                    if !circuit.carries(&c, fed) {
                        out.sizes.extend(circuit.size(fed, cores).map(|size| (wire, size)));
                    }
                    // Once for the device, not for each size: 24 V wiring has many.
                    let again = below_14_awg(c.basis.size) && !covered && circuit.carries(&c, fed) && !told.insert("small");
                    if !again {
                        out.not_verified(text, wire);
                    }
                }
                Finding::Wrong(text) => match out.thin.iter_mut().find(|o| o.device == s.tag && o.cross_section == cs && o.text.as_ref() == Some(&text)) {
                    Some(o) => o.wires.push(wire),
                    None => {
                        let (size, basis) = (circuit.size(fed, cores), circuit.basis(&c, fed));
                        out.thin.push(Overload { device: s.tag.clone(), rated: circuit.rated, cross_section: cs, ampacity: c.current, target: wire, wires: vec![wire], size, basis, text: Some(text) });
                    }
                },
            }
        }
    }
    let Some(first) = first else { return };
    if let Some((_, cs, wire)) = tap {
        out.not_verified(
            IssueText::new(
                tr_const!("{}: not verified, wires for less than its {} A branch off to protective devices or motors, the thinnest {}: a person has to check the rules for taps, the length, the capacity against the device, the protection from damage and the device at the end (NFPA 70, 240.4(E) and 430.53(D))"),
                &[&s.tag, &amps(circuit.rated), &cs],
            ),
            wire,
        );
    }
    // 125 % of a motor whose current is not known is not checked, whatever the wires carry.
    let blind = names(motors().filter(|l| l.current.is_none()));
    if !blind.is_empty() {
        out.not_verified(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&s.tag, &blind]), first);
    }
    let relay_of = |way: &Way| way.relay.map(|(p, s)| &prj.pages[p].symbols[s]).or(circuit.motor_switch.then_some(s)).filter(|_| tables.rules().overload.is_some());
    let motor_ways = || circuit.all.loads.iter().filter(|(i, _)| circuit.loads[**i].motor());
    out.overloads.extend(motor_ways().filter_map(|(_, way)| relay_of(way)).map(|relay| relay.tag.clone()));
    let mut tell = |found: Result<Option<IssueText>, IssueText>, wire| match found {
        Err(text) if out.devices.iter().all(|d| d.0 != text) => out.devices.push((text, wire)),
        Ok(Some(text)) => out.not_verified(text, wire),
        _ => {}
    };
    for (i, way) in motor_ways() {
        if let Some(relay) = relay_of(way) {
            tell(overload(prj, tables, relay, &circuit.loads[*i]), first);
        }
    }
    // The device itself, once: that of a feeder may follow the capacity of its conductors (430.62(B)).
    let thin = if trunk { thinner } else { thin_branch };
    if let Some(wire) = if feeder { thin } else { Some(first) } {
        // With loads left out the limit is not known either.
        let found = if circuit.all.unknown { circuit.too_large(group).or_else(|text| Ok(Some(text))) } else { circuit.too_large(group) };
        match found {
            Ok(Some(_)) if circuit.all.unknown => tell(Ok(Some(IssueText::new(tr_const!("{}: not verified, whether its {} A are right for the motors: not all that it feeds is known"), &[&s.tag, &amps(circuit.rated)]))), wire),
            found => tell(found, wire),
        }
    }
    // What a result rests on that only a person can know.
    if circuit.contradicted {
        out.not_verified(IssueText::new(tr_const!("{}: stated that the motors behind it do not run together, but no contactor or switch separates them: they count together"), &[&s.tag]), first);
    } else if let Some((runs, at_device)) = circuit.together {
        let text = match (runs, at_device) {
            (true, true) => tr_const!("{}: the result rests on the statement at the device that the motors behind it run together"),
            (false, _) => tr_const!("{}: the result rests on the statement at the device that the motors behind it do not all run together"),
            (true, false) => tr_const!("{}: the result rests on the statement for the project that the motors behind a protective device run together"),
        };
        out.notes.push((IssueText::new(text, &[&s.tag]), first));
    }
    if let Some(limit) = circuit.output {
        out.notes.push((IssueText::new(tr_const!("{}: the result for its wires rests on the output limit of {} A its part states"), &[&s.tag, &amps(limit)]), first));
    }
    if circuit.motor_switch && any_motor(&circuit) {
        out.switches.push((s.id, s.tag.clone(), first));
    }
}

/// What a wire feeds is not known.
fn unknown(tag: &str, cs: &str) -> IssueText {
    IssueText::new(
        tr_const!("{}: not verified, what wires {} behind it feed is not known: a ring, parallel wires, a second way, another feed or a protective device fed from an unknown side"),
        &[&tag, &cs],
    )
}

/// The sizes of all wires of a connection, also of those without one.
fn all_wires(net: &Net, sized: Vec<((usize, u64), String)>) -> Vec<((usize, u64), String)> {
    let known: HashSet<(usize, u64)> = sized.iter().map(|w| w.0).collect();
    net.wires.iter().filter(|w| !known.contains(w)).map(|w| (*w, String::new())).chain(sized.iter().cloned()).collect()
}

fn any_motor(circuit: &Circuit) -> bool {
    circuit.of(&circuit.all).any(Load::motor)
}
