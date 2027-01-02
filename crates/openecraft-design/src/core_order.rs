//! The order the connections of a cable take its cores in (roadmap F09.10): that of the drawing, or of the devices
//! at one of its ends, a terminal strip or plug in its own order ([`WireSettings::core_order`]).

use crate::cable_ends;
use crate::model::*;
use crate::netlist::Connection;
use std::cell::OnceCell;
use std::collections::HashMap;

/// Sorts connections of cables. The strips and plugs of the project are read once, when the first list needs them.
pub struct Sorter<'a> {
    prj: &'a Project,
    /// The places of the terminals and pins (page, symbol) in the order of their strip or plug.
    places: OnceCell<HashMap<(usize, usize), usize>>,
}

impl<'a> Sorter<'a> {
    pub fn new(prj: &'a Project) -> Self {
        Sorter { prj, places: OnceCell::new() }
    }

    /// Sorts the connections `list` of one cable as the project says. `cable`: the cable, none for one still to be
    /// made; the connections need not name it.
    pub fn sort(&self, cable: Option<&Cable>, list: &mut Vec<&Connection>) {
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
            // A symbol that is no terminal and no pin has no place of its own.
            let place = self.places.get_or_init(|| places(prj)).get(&(at.page, at.sym)).copied().unwrap_or(0);
            keyed.push(((device, place), c));
        }
        keyed.sort_by_key(|k| k.0);
        *list = keyed.into_iter().map(|k| k.1).collect();
    }
}

fn places(prj: &Project) -> HashMap<(usize, usize), usize> {
    let tags = crate::strips::strip_tags(prj);
    let _kept = crate::strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let mut out = HashMap::new();
    for tag in &tags {
        out.extend(crate::strips::terminals(prj, tag).iter().enumerate().map(|(i, t)| ((t.page, t.sym), i)));
    }
    for pins in crate::plugs::pins_by_plug(prj).values() {
        out.extend(pins.iter().enumerate().map(|(i, p)| ((p.page, p.sym), i)));
    }
    out
}

/// The place of a connection in the drawing: page, then left to right, top to bottom.
pub fn drawn(prj: &Project, c: &Connection) -> (usize, i64, i64) {
    let at = c.a.world(prj).unwrap_or_default();
    (c.a.page, (at.x * 10.0) as i64, (at.y * 10.0) as i64)
}
