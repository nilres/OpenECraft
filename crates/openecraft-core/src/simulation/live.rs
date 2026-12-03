//! What a page shows of a running simulation: the wires in the colour of their state,
//! the working loads and the actuated contacts, and the paths that conduct through
//! the devices. Drawn through `render::Draw`, so the canvas and the exports agree.

use super::{Kind, Run};
use crate::geom::P;
use crate::model::Project;
use crate::netlist::Netlist;
use crate::render::{Draw, Ink, WIRE_W};
use std::collections::HashMap;

/// Wire with a voltage against earth or against the reference of its circuit.
pub const LIVE: [u8; 3] = [214, 48, 49];
/// Wire connected to a source without a voltage of its own: the return path.
pub const RETURN: [u8; 3] = [38, 110, 214];
/// Wire no source reaches.
pub const DEAD: [u8; 3] = [150, 150, 150];
/// Load that works: the lamp is lit, the coil is energised, the motor runs.
pub const WORKING: [u8; 3] = [232, 150, 0];
/// Contact or switch that left its rest position.
pub const ACTUATED: [u8; 3] = [30, 150, 70];

/// Below this voltage a wire counts as the return path (V).
const NO_VOLTAGE: f64 = 0.5;

/// The live state of a page: the colours that replace the ones of its wires and
/// symbols, and the paths through its symbols that conduct.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub wires: HashMap<u64, Ink>,
    pub symbols: HashMap<u64, Ink>,
    /// From connection point to connection point, in the colour of the wire there.
    pub paths: Vec<(P, P, Ink)>,
}

/// The colour of whatever is connected to a node.
pub fn node_color(run: &Run, node: usize) -> [u8; 3] {
    if !run.fed(node) {
        DEAD
    } else if run.voltage(node).abs() < NO_VOLTAGE {
        RETURN
    } else {
        LIVE
    }
}

/// The live state of a page of the project the simulation was built from.
pub fn page(run: &Run, prj: &Project, nl: &Netlist, page_i: usize) -> Live {
    let c = run.circuit();
    let mut live = Live::default();
    let Some(page) = prj.pages.get(page_i) else { return live };
    for w in &page.wires {
        let Some(&net) = nl.wire_net.get(&w.id) else { continue };
        if !nl.nets[net].fluid {
            live.wires.insert(w.id, Ink::Color(node_color(run, c.net_node(net))));
        }
    }
    for (i, e) in c.elements.iter().enumerate().filter(|(_, e)| e.page == page_i) {
        let Some(s) = page.symbols.iter().find(|s| s.id == e.id) else { continue };
        let Some(def) = prj.symbol(&s.sym) else { continue };
        let pin = |i: usize| def.pin_world(i, s.pos, s.rot, s.mirror);
        let (mut loads, mut poles) = (false, false);
        for b in e.branches.clone() {
            let branch = &c.branches[b];
            match branch.kind {
                Kind::Load { .. } | Kind::Input { .. } => loads = true,
                Kind::Pole { .. } => poles = true,
                _ => {}
            }
            if let (Kind::Pole { .. } | Kind::Link, (from, Some(to))) = (branch.kind, branch.pins) {
                if run.conducts(b) {
                    live.paths.push((pin(from), pin(to), Ink::Color(node_color(run, branch.a))));
                }
            }
        }
        if loads && run.works(i) {
            live.symbols.insert(e.id, Ink::Color(WORKING));
        } else if poles && run.actuated(i) {
            live.symbols.insert(e.id, Ink::Color(ACTUATED));
        }
    }
    live
}

/// Draws the conducting paths over the page (the wires and the symbols take their
/// colours from `render::Opts`).
pub fn draw(d: &mut dyn Draw, live: &Live) {
    for (a, b, ink) in &live.paths {
        d.line(*a, *b, WIRE_W * 2.0, *ink, false);
    }
}

#[cfg(test)]
mod tests;
