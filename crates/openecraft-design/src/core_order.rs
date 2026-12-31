//! The order the connections of a cable take its cores in (roadmap F09.10): that of the drawing, or of the devices
//! at one of its ends, a terminal strip or plug in its own order ([`WireSettings::core_order`]).

use crate::cable_ends;
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use std::collections::HashMap;

/// Sorts connections of cables, reading each strip and plug of the project once.
pub struct Sorter<'a> {
    prj: &'a Project,
    /// The places of the terminals and pins of a device (page, symbol) in its order.
    places: HashMap<&'a str, HashMap<(usize, usize), usize>>,
}

impl<'a> Sorter<'a> {
    pub fn new(prj: &'a Project) -> Self {
        Sorter { prj, places: HashMap::new() }
    }

    /// Sorts the connections `list` of one cable as the project says. `cable`: the cable, none for one still to be
    /// made; the connections need not name it.
    pub fn sort(&mut self, cable: Option<&Cable>, list: &mut Vec<&Connection>) {
        let prj = self.prj;
        list.sort_by_key(|c| drawn(prj, c));
        let order = prj.wire_settings.core_order;
        if order == CoreOrder::Drawing {
            return;
        }
        let mut oriented: Vec<Connection> = list.iter().map(|c| (*c).clone()).collect();
        cable_ends::orient(prj, cable, &mut oriented);
        let mut devices: Vec<&str> = Vec::new();
        let mut keyed: Vec<((usize, usize), &Connection)> = Vec::new();
        for (c, o) in list.iter().zip(&oriented) {
            let by_pins = order == CoreOrder::PlugPins && cable_ends::is_plug(prj, o.b) && !cable_ends::is_plug(prj, o.a);
            let at = if by_pins { o.b } else { o.a };
            let tag = prj.pages[at.page].symbols[at.sym].tag.as_str();
            let device = devices.iter().position(|d| *d == tag).unwrap_or_else(|| {
                devices.push(tag);
                devices.len() - 1
            });
            keyed.push(((device, self.place(tag, at)), c));
        }
        keyed.sort_by_key(|k| k.0);
        *list = keyed.into_iter().map(|k| k.1).collect();
    }

    /// The place of the terminal or pin `at` in the order of its strip or plug, 0 for another symbol.
    fn place(&mut self, tag: &'a str, at: PinRef) -> usize {
        let prj = self.prj;
        let places = self.places.entry(tag).or_insert_with(|| {
            let terminals = crate::strips::terminals(prj, tag).into_iter().map(|t| (t.page, t.sym));
            terminals.chain(crate::plugs::pins(prj, tag).into_iter().map(|p| (p.page, p.sym))).enumerate().map(|(i, at)| (at, i)).collect()
        });
        places.get(&(at.page, at.sym)).copied().unwrap_or(0)
    }
}

/// The place of a connection in the drawing: page, then left to right, top to bottom.
pub fn drawn(prj: &Project, c: &Connection) -> (usize, i64, i64) {
    let at = c.a.world(prj).unwrap_or_default();
    (c.a.page, (at.x * 10.0) as i64, (at.y * 10.0) as i64)
}
