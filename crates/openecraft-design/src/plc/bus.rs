//! Bus connections drawn in the schematic (roadmap F10.3): a connection point of a device whose designation is a bus
//! port of the device is that port, and a line between two of them is a bus connection of the PLC hardware.
use crate::issue::{Issue, Severity};
use crate::plc_hw::BusKind;
use crate::model::plc_hw::{names_port, BusConnection, PortRef};
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::symbols::Func;
use std::collections::BTreeMap;

/// Two bus ports with a line between them.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnLink {
    pub a: PortRef,
    pub b: PortRef,
    /// Tag of the cable the line is a core of; empty: none, or one the project does not have.
    pub cable_tag: String,
    /// Page and symbol of the first port.
    pub at: (usize, u64),
}

/// The bus port a connection point stands for.
pub fn port_at(prj: &Project, pin: PinRef) -> Option<PortRef> {
    let s = prj.pages.get(pin.page)?.symbols.get(pin.sym)?;
    let def = prj.symbol(&s.sym)?;
    let designation = match def.func {
        Func::Potential | Func::Interruption | Func::Terminal => return None,
        Func::Plug(_) => s.label.as_str(),
        _ => s.pins.get(pin.pin)?.as_str(),
    };
    if s.tag.is_empty() || designation.is_empty() {
        return None;
    }
    // The longest name: `X1:P1` is a port of its own beside `X1`.
    if let Some(st) = prj.plc.stations.iter().find(|st| st.tag == s.tag) {
        let ports = crate::plc_hw::ports(prj, st);
        let port = ports.iter().filter(|p| names_port(designation, &p.name)).max_by_key(|p| p.name.len())?;
        return Some(PortRef::new(st.id, &port.name));
    }
    let port = prj.plc.ports.iter().filter(|p| p.device == s.tag && names_port(designation, &p.name)).max_by_key(|p| p.name.len())?;
    Some(PortRef::of_device(port.id))
}

fn same_ends(c: &BusConnection, l: &DrawnLink) -> bool {
    (c.a == l.a && c.b == l.b) || (c.a == l.b && c.b == l.a)
}

/// The bus connections the lines of the schematic draw, each pair of ports once however many cores join it.
pub fn drawn_links(prj: &Project, connections: &[Connection]) -> Vec<DrawnLink> {
    let mut found = BTreeMap::<(PortRef, PortRef), DrawnLink>::new();
    if prj.plc.stations.is_empty() && prj.plc.ports.is_empty() {
        return Vec::new();
    }
    for c in connections {
        let (Some(a), Some(b)) = (port_at(prj, c.a), port_at(prj, c.b)) else { continue };
        if a == b {
            continue;
        }
        let key = if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        let cable = prj.cable(&c.cable).map(|x| x.tag.to_string()).unwrap_or_default();
        let at = (c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id);
        let link = found.entry(key).or_insert_with(|| DrawnLink { a, b, cable_tag: String::new(), at });
        if link.cable_tag.is_empty() {
            link.cable_tag = cable;
        }
    }
    found.into_values().collect()
}

/// The kind of bus of a port, as its device or the description of its station has it.
fn kind_of(prj: &Project, p: &PortRef) -> Option<BusKind> {
    if let Some(row) = prj.plc.device_port(p) {
        return Some(prj.plc.bus(row.bus).map_or(row.kind, |n| n.kind));
    }
    let st = prj.plc.station_by_id(p.station)?;
    crate::plc_hw::ports(prj, st).into_iter().find(|x| x.name == p.port).map(|x| x.bus)
}

/// The bus system a port is on (0: none): that of its station only when the port is of its kind.
fn system_of(prj: &Project, p: &PortRef) -> u64 {
    prj.plc.bus(prj.plc.port_bus(p)).filter(|n| kind_of(prj, p).is_none_or(|k| k == n.kind)).map_or(0, |n| n.id)
}

/// How many cables a port of the connection takes.
fn limit_of(prj: &Project, l: &DrawnLink) -> usize {
    kind_of(prj, &l.a).or_else(|| kind_of(prj, &l.b)).map_or(1, BusKind::cables_per_port)
}

/// Why the rules of the bus systems forbid a drawn connection.
fn refusal(prj: &Project, l: &DrawnLink) -> Option<Issue> {
    let differ = |of_a: String, of_b: String| {
        let (a, b) = (crate::plc_hw::port_label(prj, &l.a), crate::plc_hw::port_label(prj, &l.b));
        crate::issue!(Severity::Warning, Some(l.at), "A line connects {} ({}) with {} ({}): ports of different bus systems", a, of_a, b, of_b)
    };
    let kinds = kind_of(prj, &l.a).zip(kind_of(prj, &l.b));
    if let Some((a, b)) = kinds.filter(|(a, b)| a != b) {
        return Some(differ(a.title().to_string(), b.title().to_string()));
    }
    let (a, b) = (system_of(prj, &l.a), system_of(prj, &l.b));
    (a != 0 && b != 0 && a != b).then(|| differ(prj.plc.bus_name(a).to_string(), prj.plc.bus_name(b).to_string()))
}

/// The drawn connections by what the PLC hardware makes of them: those it lacks, or has with another cable, and those
/// no connection can be made of, with the reason.
pub fn compare(prj: &Project, links: &[DrawnLink]) -> (Vec<DrawnLink>, Vec<Issue>) {
    let (mut missing, mut refused) = (Vec::new(), Vec::new());
    let mut on_port = BTreeMap::<&PortRef, usize>::new();
    // Those the hardware has already come first, so that a port that is full keeps them.
    let recorded = |l: &DrawnLink| prj.plc.connections.iter().find(|c| same_ends(c, l));
    let mut order: Vec<&DrawnLink> = links.iter().collect();
    order.sort_by_key(|l| recorded(l).is_none());
    for l in order {
        if let Some(why) = refusal(prj, l) {
            refused.push(why);
            continue;
        }
        let limit = limit_of(prj, l);
        if let Some(full) = [&l.a, &l.b].into_iter().find(|p| on_port.get(p).is_some_and(|n| *n >= limit)) {
            let full = crate::plc_hw::port_label(prj, full);
            refused.push(crate::issue!(Severity::Warning, Some(l.at), "More lines are drawn to port {} than the {} it takes", full, limit));
            continue;
        }
        for p in [&l.a, &l.b] {
            *on_port.entry(p).or_default() += 1;
        }
        if recorded(l).is_none_or(|c| !l.cable_tag.is_empty() && c.cable != l.cable_tag) {
            missing.push(l.clone());
        }
    }
    (missing, refused)
}

/// Enters the drawn connections the PLC hardware lacks. A connection that is not drawn gives way where its port is
/// full; every other one stays. Gives what was entered and why the rest was not.
pub fn connect_drawn(prj: &mut Project, links: &[DrawnLink]) -> Result<(Vec<DrawnLink>, Vec<Issue>), String> {
    let (missing, refused) = compare(prj, links);
    for l in &missing {
        // [`plc_hw::Hardware::connect_on`] takes the oldest from a full port: drawn ones become the youngest.
        prj.plc.connections.sort_by_key(|c| links.iter().any(|l| same_ends(c, l)));
        let bus = match system_of(prj, &l.a) {
            0 => system_of(prj, &l.b),
            id => id,
        };
        let limit = limit_of(prj, l);
        prj.plc.connect_on(l.a.clone(), l.b.clone(), &l.cable_tag, bus, limit)?;
    }
    Ok((missing, refused))
}

/// The check: lines between bus ports that are no bus connection of the PLC hardware.
pub fn problems(prj: &Project, connections: &[Connection]) -> Vec<Issue> {
    let (missing, mut v) = compare(prj, &drawn_links(prj, connections));
    for l in &missing {
        let (a, b) = (crate::plc_hw::port_label(prj, &l.a), crate::plc_hw::port_label(prj, &l.b));
        v.push(match prj.plc.connections.iter().any(|c| same_ends(c, l)) {
            true => crate::issue!(Severity::Warning, Some(l.at), "The line between the bus ports {} and {} is on cable {}, their bus connection is not", a, b, l.cable_tag),
            false => crate::issue!(Severity::Warning, Some(l.at), "A line connects the bus ports {} and {}, the PLC hardware has no such bus connection", a, b),
        });
    }
    v
}

#[cfg(test)]
mod tests;
