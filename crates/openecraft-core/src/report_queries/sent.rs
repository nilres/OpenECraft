//! The connections and nets as the host sends them to external plugins ([`Area::SentConnections`],
//! [`Area::SentNets`], `docs/plugins.md`): with the names of their ends, which the analysis keeps as places
//! in the project. They are compared as they are sent, so that a renamed device makes a kept result out of
//! date and an edit that changes nothing of them does not.
//!
//! [`Area::SentConnections`]: super::Area::SentConnections
//! [`Area::SentNets`]: super::Area::SentNets

use crate::analysis::Analysis;
use crate::model::Project;
use crate::netlist::{pin_designation, Netlist, PinRef};
use serde::Serialize;
use std::sync::{Arc, OnceLock};

/// The rows of one analysis, made once from the project it was built from: the checks and the reports compare and send
/// the same ones.
#[derive(Default)]
pub(crate) struct Made {
    connections: OnceLock<Arc<Vec<Connection>>>,
    nets: OnceLock<Arc<Vec<Net>>>,
}

impl Made {
    pub(crate) fn connections(&self, prj: &Project, an: &Analysis) -> &Arc<Vec<Connection>> {
        self.connections.get_or_init(|| Arc::new(connections(prj, &an.connections)))
    }

    pub(crate) fn nets(&self, prj: &Project, an: &Analysis) -> &Arc<Vec<Net>> {
        self.nets.get_or_init(|| Arc::new(nets(prj, &an.netlist)))
    }
}

/// A connection point of a placed symbol.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Point {
    /// The index of the page, as a plugin names one in its answers.
    pub page: usize,
    /// The id of the symbol, the `item` of an answer.
    pub symbol: u64,
    pub pin: usize,
    /// The tag of the device; empty for a potential and the like.
    pub device: String,
    /// The point with its device, as shown: `-K1:A1`.
    pub designation: String,
}

/// A wire drawn on a page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Wire {
    pub page: usize,
    pub id: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Connection {
    /// As `list_connections` gives it.
    pub key: String,
    pub from: Point,
    pub to: Point,
    pub net: String,
    pub potential: String,
    pub number: String,
    pub color: String,
    pub cross_section: String,
    pub wire_type: String,
    /// Part number of the wire, set by hand; empty: none.
    pub part: String,
    /// Length set by hand, in metres; 0: none.
    pub length: f32,
    /// Remark on it, set by hand.
    pub description: String,
    pub cable: String,
    pub core: String,
    pub harness: String,
    /// The code of the jumper that joins the ends; empty: a wire.
    pub joint: String,
    pub route_traced: bool,
    pub wires: Vec<Wire>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Net {
    pub name: String,
    /// Whether the name is that of a potential or an interruption point; otherwise it is a generated one (`N14`).
    pub named: bool,
    pub fluid: bool,
    /// Connects fluid ports with electrical connection points.
    pub mixed: bool,
    pub points: Vec<Point>,
    pub wires: Vec<Wire>,
}

/// None where the project has no such symbol any more.
fn point(prj: &Project, at: PinRef) -> Option<Point> {
    let symbol = prj.pages.get(at.page)?.symbols.get(at.sym)?;
    Some(Point { page: at.page, symbol: symbol.id, pin: at.pin, device: symbol.tag.clone(), designation: pin_designation(prj, at) })
}

fn drawn(wires: &[(usize, u64)]) -> Vec<Wire> {
    wires.iter().map(|&(page, id)| Wire { page, id }).collect()
}

fn connections(prj: &Project, connections: &[crate::netlist::Connection]) -> Vec<Connection> {
    let sent = |c: &crate::netlist::Connection| {
        Some(Connection {
            key: c.key.to_string(),
            from: point(prj, c.a)?,
            to: point(prj, c.b)?,
            net: c.net.clone(),
            potential: c.potential.clone(),
            number: c.number.clone(),
            color: c.color.clone(),
            cross_section: c.cross_section.clone(),
            wire_type: c.wire_type.clone(),
            part: c.part.clone(),
            length: c.length,
            description: c.description.clone(),
            cable: c.cable.clone(),
            core: c.core.clone(),
            harness: c.harness.clone(),
            joint: c.joint.to_string(),
            route_traced: c.route_traced,
            wires: drawn(&c.wires),
        })
    };
    connections.iter().filter_map(sent).collect()
}

/// The nets of the netlist with bridged terminals.
fn nets(prj: &Project, netlist: &Netlist) -> Vec<Net> {
    let sent = |n: &crate::netlist::Net| Net {
        name: n.name.clone(),
        named: n.named,
        fluid: n.fluid,
        mixed: n.mixed,
        points: n.pins.iter().filter_map(|&at| point(prj, at)).collect(),
        wires: drawn(&n.wires),
    };
    netlist.nets.iter().map(sent).collect()
}
